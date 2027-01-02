use super::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{advance, pause, resume, timeout};

const LAUNCH: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;
const LIST: &str = r#"{"datetime":"1970-01-01 00:00:00","stations":[{"stationid":"72357","lat":35.18,"lon":-97.44,"src":"FM35"}]}"#;

async fn local_provider() -> (AvailabilityClient, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = AvailabilityClient {
        endpoint: Url::parse(&format!(
            "http://{}{}",
            listener.local_addr().unwrap(),
            Url::parse(STATION_LIST_URL).unwrap().path()
        ))
        .unwrap(),
        ..AvailabilityClient::default()
    };
    (client, listener)
}

async fn request(listener: &TcpListener, hour: u8, route: &str) -> TcpStream {
    let (stream, _) = timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    assert_eq!(
        line,
        format!("GET /{route}/sounding_json?datetime=1970-01-01+{hour:02}%3A00%3A00 HTTP/1.1\r\n")
    );
    while line != "\r\n" {
        line.clear();
        assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
    }
    reader.into_inner()
}

async fn reply(mut stream: TcpStream, status: u16, body: &str) {
    let wire = format!(
        "HTTP/1.1 {status} Test\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(wire.as_bytes()).await.unwrap();
}

#[tokio::test]
async fn accepts_the_observed_88_second_response_without_restarting() {
    let (client, listener) = local_provider().await;
    let provider = async {
        reply(request(&listener, 0, "cgi-bin").await, 502, "gateway busy").await;
        let connection = request(&listener, 0, "wsgi").await;
        pause();
        advance(Duration::from_secs(88)).await;
        resume();
        reply(connection, 200, LIST).await;
        drop(listener);
    };
    let (result, ()) = tokio::join!(client.fetch(LAUNCH, LAUNCH), provider);
    assert_eq!(result.unwrap().listed_ids, ["72357"]);
}

#[tokio::test]
async fn concurrent_checks_share_one_retry_after_a_bad_gateway() {
    let (client, listener) = local_provider().await;
    let provider = async {
        reply(request(&listener, 0, "cgi-bin").await, 502, "gateway busy").await;
        reply(request(&listener, 0, "wsgi").await, 200, LIST).await;
        drop(listener);
    };
    let (first, second, ()) = tokio::join!(
        client.fetch(LAUNCH, LAUNCH),
        client.fetch(LAUNCH, LAUNCH),
        provider
    );
    let report = first.unwrap();
    assert_eq!(report.listed_ids, ["72357"]);
    assert_eq!(second.unwrap(), report);
    assert_eq!(client.fetch(LAUNCH, LAUNCH).await.unwrap(), report);
}

#[tokio::test]
async fn retries_a_stalled_first_request_within_the_same_check() {
    let (client, listener) = local_provider().await;
    let provider = async {
        let _stalled = request(&listener, 0, "cgi-bin").await;
        pause();
        advance(MAP_TIMEOUT + Duration::from_secs(1)).await;
        resume();
        reply(request(&listener, 0, "wsgi").await, 200, LIST).await;
    };
    let (result, ()) = tokio::join!(client.fetch(LAUNCH, LAUNCH), provider);
    assert_eq!(result.unwrap().listed_ids, ["72357"]);
}

#[tokio::test]
async fn retries_a_truncated_response_body() {
    let (client, listener) = local_provider().await;
    let provider = async {
        let mut broken = request(&listener, 0, "cgi-bin").await;
        broken
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 400\r\n\r\n{")
            .await
            .unwrap();
        drop(broken);
        reply(request(&listener, 0, "wsgi").await, 200, LIST).await;
    };
    let (result, ()) = tokio::join!(client.fetch(LAUNCH, LAUNCH), provider);
    assert_eq!(result.unwrap().listed_ids, ["72357"]);
}

#[tokio::test]
async fn two_stalled_attempts_share_one_deadline() {
    let (client, listener) = local_provider().await;
    let provider = async {
        let _first = request(&listener, 0, "cgi-bin").await;
        pause();
        advance(MAP_TIMEOUT + Duration::from_secs(1)).await;
        resume();
        let _second = request(&listener, 0, "wsgi").await;
        pause();
        advance(LIST_TIMEOUT - MAP_TIMEOUT).await;
        resume();
    };
    let (result, ()) = tokio::join!(client.fetch(LAUNCH, LAUNCH), provider);
    assert!(
        matches!(result, Err(AvailabilityError::Unavailable(msg)) if msg.contains(&format!("timed out after {}s", LIST_TIMEOUT.as_secs())))
    );
}

#[tokio::test]
async fn waiters_share_the_final_failure_and_a_manual_retry_can_succeed() {
    let (client, listener) = local_provider().await;
    let provider = async {
        for route in ["cgi-bin", "wsgi"] {
            reply(request(&listener, 0, route).await, 503, "busy").await;
        }
    };
    let check = || client.stations(LAUNCH, Some(Duration::from_secs(3)));
    let (first, second, ()) = tokio::join!(check(), check(), provider);
    for result in [first, second] {
        assert_eq!(result.unwrap_err(), "UWyo station list returned HTTP 503");
    }
    let provider = async { reply(request(&listener, 0, "cgi-bin").await, 200, LIST).await };
    let (retry, ()) = tokio::join!(check(), provider);
    assert_eq!(retry.unwrap()[0].id, "72357");
}

#[tokio::test]
async fn invalid_and_nonretryable_responses_do_not_poison_the_next_check() {
    let (client, listener) = local_provider().await;
    for (status, body, reason) in [
        (404, "not available", "HTTP 404"),
        (206, LIST, "HTTP 206"),
        (200, "<html>busy</html>", "not valid JSON"),
        (
            200,
            r#"{"datetime":"1970-01-01 12:00:00","stations":[{"stationid":"72357","lat":35.18,"lon":-97.44}]}"#,
            "requested UTC launch",
        ),
        (200, r#"{"stations":[]}"#, "no stations"),
        (
            200,
            r#"{"datetime":"1970-01-01 00:00:00","stations":[{"stationid":"72357","lat":100,"lon":0}]}"#,
            "no usable stations",
        ),
    ] {
        let provider = async { reply(request(&listener, 0, "cgi-bin").await, status, body).await };
        let (result, ()) = tokio::join!(
            client.stations(LAUNCH, Some(Duration::from_secs(2))),
            provider
        );
        assert!(result.unwrap_err().contains(reason));
    }
    let provider = async { reply(request(&listener, 0, "cgi-bin").await, 200, LIST).await };
    let (result, ()) = tokio::join!(client.fetch(LAUNCH, LAUNCH), provider);
    assert_eq!(result.unwrap().listed_ids, ["72357"]);
}

#[tokio::test]
async fn honors_retry_after_and_size_limits_without_a_second_download() {
    for (response, reason) in [
        (
            "429 Busy\r\nRetry-After: 120\r\nContent-Length: 0",
            "HTTP 429",
        ),
        ("200 OK\r\nContent-Length: 16777217", "byte budget"),
    ] {
        let (client, listener) = local_provider().await;
        let provider = async {
            request(&listener, 0, "cgi-bin")
                .await
                .write_all(format!("HTTP/1.1 {response}\r\n\r\n").as_bytes())
                .await
                .unwrap();
            drop(listener);
        };
        let (result, ()) = tokio::join!(
            client.stations(LAUNCH, Some(Duration::from_secs(2))),
            provider
        );
        assert!(result.unwrap_err().contains(reason));
    }
}

#[tokio::test]
async fn refreshes_only_the_requested_utc_launch_after_expiry() {
    let (client, listener) = local_provider().await;
    let other = LAUNCH + time::Duration::hours(12);
    let alternate = LIST.replace("72357", "72451");
    let other_launch = alternate.replace("00:00:00", "12:00:00");
    for (time, body, expected) in [
        (LAUNCH, LIST, "72357"),
        (other, other_launch.as_str(), "72451"),
    ] {
        let provider =
            async { reply(request(&listener, time.hour(), "cgi-bin").await, 200, body).await };
        let (result, ()) = tokio::join!(client.fetch(time, other), provider);
        assert_eq!(result.unwrap().listed_ids, [expected]);
    }
    let same_instant = LAUNCH.to_offset(UtcOffset::from_hms(-5, 0, 0).unwrap());
    pause();
    advance(Duration::from_secs(9 * 60)).await;
    resume();
    assert_eq!(
        timeout(Duration::from_secs(2), client.fetch(same_instant, other))
            .await
            .unwrap()
            .unwrap()
            .listed_ids,
        ["72357"]
    );
    pause();
    advance(Duration::from_secs(60)).await;
    resume();
    let provider = async { reply(request(&listener, 0, "cgi-bin").await, 200, &alternate).await };
    let (result, ()) = tokio::join!(client.fetch(LAUNCH, other), provider);
    assert_eq!(result.unwrap().listed_ids, ["72451"]);
}

#[tokio::test]
async fn checks_the_requested_hour_before_using_a_cached_list() {
    let (client, listener) = local_provider().await;
    let provider = async { reply(request(&listener, 0, "cgi-bin").await, 200, LIST).await };
    let (result, ()) = tokio::join!(client.fetch(LAUNCH, LAUNCH), provider);
    result.unwrap();
    drop(listener);
    for (when, now) in [
        (LAUNCH + time::Duration::minutes(15), LAUNCH),
        (LAUNCH, LAUNCH - time::Duration::hours(2)),
    ] {
        assert!(matches!(
            client.fetch(when, now).await,
            Err(AvailabilityError::Invalid(_))
        ));
    }
}
