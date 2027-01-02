use super::{
    split_availability, station_list::parse_launch_list, AvailabilityError, AvailabilityPayload,
    StationRecord,
};
use crate::http::{self, BodyError};
use reqwest::{header::RETRY_AFTER, Client, StatusCode, Url};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;
use time::{OffsetDateTime, UtcOffset};
use tokio::{sync::OnceCell, time::Instant};

const STATION_LIST_URL: &str = "https://weather.uwyo.edu/cgi-bin/sounding_json";
const MAX_LIST_BYTES: usize = 16 * 1024 * 1024;
// UWyo’s map service usually takes a few seconds. Leave time for a slow WSGI fallback.
const LIST_TIMEOUT: Duration = Duration::from_secs(110);
const MAP_TIMEOUT: Duration = Duration::from_secs(15);
const RETRY_DELAY: Duration = Duration::from_millis(500);
// Match the map's refresh interval and its eight most recent launch choices.
const LIST_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_LISTS: usize = 8;

struct StationList {
    saved: Instant,
    records: Arc<[StationRecord]>,
}

type ListSlot = Arc<OnceCell<Result<StationList, String>>>;

pub struct AvailabilityClient {
    client: Result<Client, String>,
    endpoint: Url,
    lists: Mutex<VecDeque<(OffsetDateTime, ListSlot)>>,
}

pub fn client() -> &'static AvailabilityClient {
    static CLIENT: OnceLock<AvailabilityClient> = OnceLock::new();
    CLIENT.get_or_init(AvailabilityClient::default)
}

impl Default for AvailabilityClient {
    fn default() -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Self {
            endpoint: Url::parse(STATION_LIST_URL).expect("static UWyo URL"),
            lists: Mutex::default(),
            client: Client::builder()
                .user_agent("SHARPpy-Reimagined")
                .connect_timeout(Duration::from_secs(8))
                .timeout(LIST_TIMEOUT)
                .retry(reqwest::retry::never())
                .build()
                .map_err(|error| error.to_string()),
        }
    }
}

impl AvailabilityClient {
    pub async fn fetch(
        &self,
        observation_time: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<AvailabilityPayload, AvailabilityError> {
        let utc = observation_time.to_offset(UtcOffset::UTC);
        if utc.minute() != 0 || utc.second() != 0 {
            return Err(AvailabilityError::Invalid(
                "observation_time must be on a whole hour".into(),
            ));
        }
        if utc > now + time::Duration::hours(1) {
            return Err(AvailabilityError::Invalid(
                "observation_time is in the future".into(),
            ));
        }
        let records = self
            .stations(utc, None)
            .await
            .map_err(AvailabilityError::Unavailable)?;
        Ok(split_availability(utc, records.to_vec()))
    }

    /// The bridge needs the records before splitting against its local catalogue.
    pub async fn stations(
        &self,
        observation_time: OffsetDateTime,
        budget: Option<Duration>,
    ) -> Result<Arc<[StationRecord]>, String> {
        let utc = observation_time.to_offset(UtcOffset::UTC);
        let budget = budget.unwrap_or(LIST_TIMEOUT);
        let slot = self.slot(utc);
        let listing = tokio::time::timeout(
            budget,
            slot.get_or_init(|| async {
                let records = self.download(utc, budget).await?;
                if !records.iter().any(StationRecord::is_valid) {
                    return Err("UWyo returned no usable stations for the requested time".into());
                }
                Ok(StationList {
                    saved: Instant::now(),
                    records: records.into(),
                })
            }),
        )
        .await
        .map_err(|_| {
            format!(
                "UWyo station list timed out after {}s",
                budget.as_secs_f64()
            )
        })?;
        listing
            .as_ref()
            .map(|list| Arc::clone(&list.records))
            .map_err(Clone::clone)
    }

    fn slot(&self, utc: OffsetDateTime) -> ListSlot {
        let mut lists = self.lists.lock().unwrap_or_else(PoisonError::into_inner);
        // Current waiters share a failure, but the next check can immediately try again.
        lists.retain(|(_, slot)| match slot.get() {
            Some(Ok(list)) => list.saved.elapsed() < LIST_TTL,
            Some(Err(_)) => false,
            None => Arc::strong_count(slot) > 1,
        });
        if let Some((_, slot)) = lists.iter().find(|(time, _)| *time == utc) {
            return Arc::clone(slot);
        }
        if lists.len() >= MAX_LISTS {
            lists.pop_front();
        }
        let slot = Arc::new(OnceCell::new());
        lists.push_back((utc, Arc::clone(&slot)));
        slot
    }

    async fn download(
        &self,
        utc: OffsetDateTime,
        budget: Duration,
    ) -> Result<Vec<StationRecord>, String> {
        let client = self.client.as_ref().map_err(Clone::clone)?;
        let mut url = self.endpoint.clone();
        let stamp = format!(
            "{:04}-{:02}-{:02} {:02}:00:00",
            utc.year(),
            u8::from(utc.month()),
            utc.day(),
            utc.hour()
        );
        url.query_pairs_mut().append_pair("datetime", &stamp);

        let started = Instant::now();
        let mut retried = false;
        loop {
            let mut request = client.get(url.clone());
            if !retried {
                request = request.timeout(MAP_TIMEOUT);
            }
            let (message, delay) = match request.send().await {
                Ok(response) if response.status() == StatusCode::OK => {
                    match http::read_body(response, MAX_LIST_BYTES).await {
                        Ok(body) => return parse_launch_list(&body, Some(&stamp)),
                        Err(BodyError::Read(error)) => (transfer_error(error), RETRY_DELAY),
                        Err(error) => return Err(error.to_string()),
                    }
                }
                Ok(response) => {
                    let status = response.status().as_u16();
                    let message = format!("UWyo station list returned HTTP {status}");
                    if !matches!(status, 408 | 429 | 500 | 502 | 503 | 504) {
                        return Err(message);
                    }
                    let delay = http::retry_after(response.headers().get(RETRY_AFTER))
                        .unwrap_or(RETRY_DELAY);
                    (message, delay)
                }
                Err(error) if error.is_redirect() || error.is_builder() => {
                    return Err(transfer_error(error))
                }
                Err(error) => (transfer_error(error), RETRY_DELAY),
            };
            if retried || delay >= budget.saturating_sub(started.elapsed()) {
                return Err(message);
            }
            url.set_path("/wsgi/sounding_json");
            retried = true;
            tokio::time::sleep(delay).await;
        }
    }
}

fn transfer_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "UWyo station list timed out".into()
    } else {
        format!("UWyo station list could not be reached ({error})")
    }
}

#[cfg(test)]
mod tests;
