use super::*;

#[test]
fn envelope_classes() {
    let ok = decode_envelope(b"{\"id\":7,\"result\":{}}\r\n").unwrap();
    assert_eq!(
        ok,
        Envelope::Result {
            id: 7,
            result: RawPayload::from_string("{}".to_owned())
        }
    );
    let null = decode_envelope(br#"{"id":null,"error":{"code":"BRIDGE_PROTOCOL"}}"#).unwrap();
    assert!(matches!(null, Envelope::Error { id: None, .. }));
    let literal =
        decode_envelope(br#"{"id":7,"result":{"$serde_json::private::RawValue":"not-json"}}"#)
            .unwrap();
    assert_eq!(
        literal,
        Envelope::Result {
            id: 7,
            result: RawPayload::from_string(
                r#"{"$serde_json::private::RawValue": "not-json"}"#.to_owned()
            ),
        }
    );
    let Envelope::Result {
        result: literal_payload,
        ..
    } = literal
    else {
        panic!("expected result envelope");
    };
    let decoded_literal =
        decode_payload::<sharpmod_weather::bridge_cache::LiteralValue>(literal_payload)
            .unwrap()
            .0;
    assert_eq!(
        decoded_literal,
        serde_json::json!({"$serde_json::private::RawValue": "not-json"})
    );
    for bad in [
        &b"not json"[..],
        br#"{}"#,
        br#"{"id":1,"result":NaN}"#,
        br#"{"id":1,"result":{},"error":{}}"#,
        br#"{"result":{},"error":{}}"#,
        br#"{"id":0,"result":{}}"#,
        br#"{"id":-1,"result":{}}"#,
        br#"{"id":-0,"result":{}}"#,
        br#"{"id":1.0,"result":{}}"#,
        br#"{"id":1e2,"result":{}}"#,
        br#"{"id":01,"result":{}}"#,
        br#"{"id":9007199254740992,"result":{}}"#,
        br#"{"id":99999999999999999999999999,"result":{}}"#,
        br#"{"id":null,"result":{}}"#,
        br#"{"id":"1","result":{}}"#,
        br#"{"id":1}"#,
        br#"{"id":1,"value":{}}"#,
        br#"{"id":1,"result":{},"extra":1}"#,
        br#"{"id":1,"result":{}} trailing"#,
        b"{\"id\":1,\"result\":\"bad\xffutf8\"}",
        br#"[1]"#,
        br#"{"$serde_json::private::RawValue":"{\"id\":7,\"result\":{}}"}"#,
        b"\xff\xfe",
    ] {
        assert!(
            decode_envelope(bad).is_err(),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
        assert!(
            decode_envelope_owned(bad.to_vec()).is_err(),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
    }
}

#[test]
fn rejects_malformed_payload_strings_and_numbers_before_routing() {
    for malformed in [
        &br#"{"id":1,"result":"\uD800"}"#[..],
        br#"{"id":1,"result":"\uDC00"}"#,
        br#"{"id":1,"result":"\uD800\u0041"}"#,
        br#"{"id":1,"result":{"nested":["ok","\uDBFF"]}}"#,
        br#"{"id":1,"result":1e400}"#,
        br#"{"id":1,"result":-1e400}"#,
        br#"{"id":1,"result":{"x":1e400}}"#,
        br#"{"id":1,"result":[0,1e400]}"#,
        br#"{"id":null,"error":{"code":"x","message":"\uD800"}}"#,
        br#"{"id":null,"error":{"code":"x","message":"m","details":1e400}}"#,
        br#"{"id":2,"error":{"code":"INTERNAL","message":"\uD800","retryable":false}}"#,
        br#"{"id":2,"error":{"code":"INTERNAL","message":"m","retryable":false,"details":{"n":1e400}}}"#,
        br#"{"id":1,"result":"\uD800","result":{}}"#,
        br#"{"id":1e400,"id":1,"result":{}}"#,
    ] {
        assert!(
            decode_envelope(malformed).is_err(),
            "expected corrupt frame for {:?}",
            String::from_utf8_lossy(malformed)
        );
        assert!(
            decode_envelope_owned(malformed.to_vec()).is_err(),
            "expected corrupt owned frame for {:?}",
            String::from_utf8_lossy(malformed)
        );
    }

    // Valid UTF-16 surrogate pairs decode cleanly.
    let pair = br#"{"id":3,"result":{"emoji":"\uD83D\uDE00"}}"#;
    match decode_envelope_owned(pair.to_vec()).unwrap() {
        Envelope::Result { id: 3, result } => {
            let parsed: Value = decode_payload(result).unwrap();
            assert_eq!(parsed["emoji"], "😀");
        }
        other => panic!("unexpected envelope: {other:?}"),
    }

    // Valid JSON with an incorrect DTO shape still passes stage-1 envelope decoding
    // and fails only on the per-request typed DTO decode path.
    let wrong_shape = br#"{"id":1,"result":{"wrong":123}}"#;
    for env in [
        decode_envelope(wrong_shape).unwrap(),
        decode_envelope_owned(wrong_shape.to_vec()).unwrap(),
    ] {
        match env {
            Envelope::Result { id: 1, result } => {
                assert!(decode_payload::<ShutdownResult>(result).is_err());
            }
            other => panic!("unexpected envelope: {other:?}"),
        }
    }
}

#[test]
fn owned_envelope_decodes_typed_payloads_escaped_keys_and_compacts_padded_buffers() {
    let spaced =
        b"  { \"\x5cu0069d\" : 9007199254740991 , \"\x5cu0072esult\" : { \"ok\" : true } } \r\n"
            .to_vec();
    let env = decode_envelope_owned(spaced).unwrap();
    match env {
        Envelope::Result { id, result } => {
            assert_eq!(id, MAX_REQUEST_ID);
            let decoded: ShutdownResult = decode_payload(result).unwrap();
            assert!(decoded.ok);
        }
        Envelope::Error { .. } => panic!("expected result envelope"),
    }

    // Deeply nested arrays and objects match serde_json's exact stage-1 recursion guard.
    for depth in 124..=130 {
        let mut deep_arr = Vec::from(&b"{\"id\":1,\"result\":"[..]);
        deep_arr.extend(std::iter::repeat_n(b'[', depth));
        deep_arr.extend(std::iter::repeat_n(b']', depth));
        deep_arr.push(b'}');
        let arr_dom_ok = serde_json::from_slice::<Map<String, Value>>(&deep_arr).is_ok();
        assert_eq!(
            decode_envelope(&deep_arr).is_ok(),
            arr_dom_ok,
            "array depth={depth}"
        );
        assert_eq!(
            decode_envelope_owned(deep_arr).is_ok(),
            arr_dom_ok,
            "array depth={depth}"
        );

        let mut deep_obj = Vec::from(&b"{\"id\":1,\"result\":"[..]);
        for _ in 0..depth {
            deep_obj.extend_from_slice(b"{\"a\":");
        }
        deep_obj.push(b'0');
        deep_obj.extend(std::iter::repeat_n(b'}', depth + 1));
        let obj_dom_ok = serde_json::from_slice::<Map<String, Value>>(&deep_obj).is_ok();
        assert_eq!(
            decode_envelope(&deep_obj).is_ok(),
            obj_dom_ok,
            "object depth={depth}"
        );
        assert_eq!(
            decode_envelope_owned(deep_obj).is_ok(),
            obj_dom_ok,
            "object depth={depth}"
        );
    }

    // Sparse payload inside a large whitespace-padded buffer compacts instead of retaining capacity.
    let mut padded = Vec::with_capacity(256 * 1024);
    padded.extend_from_slice(br#"{"id":5,"result":{"ok":false}}"#);
    padded.resize(200 * 1024, b' ');
    padded.push(b'\n');
    match decode_envelope_owned(padded).unwrap() {
        Envelope::Result { id, result } => {
            assert_eq!(id, 5);
            assert!(result.buf.capacity() < 1024);
            let decoded: ShutdownResult = decode_payload(result).unwrap();
            assert!(!decoded.ok);
        }
        Envelope::Error { .. } => panic!("expected result envelope"),
    }
}

#[test]
fn oversized_frame_is_corrupt() {
    let mut frame = br#"{"id":1,"result":""#.to_vec();
    frame.resize(MAX_FRAME_BYTES + 1, b'x');
    assert!(decode_envelope(&frame).is_err());
}

#[test]
fn requests_are_compact_lines() {
    let bytes = encode_request(3, "hello", serde_json::json!({"protocol_version": 1})).unwrap();
    assert_eq!(
        bytes,
        b"{\"id\":3,\"method\":\"hello\",\"params\":{\"protocol_version\":1}}\n"
    );

    let pretty_params: Value = serde_json::from_str(
        "{\n  \"note\": \"line 1\\nline 2\\r\\nline 3\",\n  \"nested\": {\n    \"items\": [\n      1,\n      2\n    ]\n  }\n}",
    )
    .unwrap();
    let encoded = encode_request_ref(9, "soundings.open\nfile", &pretty_params).unwrap();
    assert_eq!(encoded.last(), Some(&b'\n'));
    let body = &encoded[..encoded.len() - 1];
    assert!(!body.contains(&b'\n'));
    assert!(!body.contains(&b'\r'));
    let parsed: Value = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(parsed["id"], 9);
    assert_eq!(parsed["method"], "soundings.open\nfile");
    assert_eq!(parsed["params"], pretty_params);
}

#[test]
fn request_limit_counts_serialized_utf8_envelope() {
    let overhead = encode_request(
        1,
        "test",
        serde_json::json!({"name": "雷".repeat(255), "data": ""}),
    )
    .unwrap()
    .len()
        - 1;
    let exact = serde_json::json!({"name": "雷".repeat(255), "data": "x".repeat(MAX_FRAME_BYTES - overhead)});
    assert_eq!(
        encode_request(1, "test", exact).unwrap().len(),
        MAX_FRAME_BYTES + 1
    );
    let oversized = serde_json::json!({"name": "雷".repeat(255), "data": "x".repeat(MAX_FRAME_BYTES - overhead + 1)});
    assert!(encode_request(1, "test", oversized).is_err());
}

#[tokio::test]
async fn line_reader_splits_and_caps() {
    let data = b"{\"a\":1}\r\n{\"b\":2}\npartial".to_vec();
    let mut reader = tokio::io::BufReader::with_capacity(4, &data[..]);
    assert_eq!(
        read_line(&mut reader).await.unwrap(),
        LineRead::Line(b"{\"a\":1}\r\n".to_vec())
    );
    assert_eq!(
        read_line(&mut reader).await.unwrap(),
        LineRead::Line(b"{\"b\":2}\n".to_vec())
    );
    assert_eq!(read_line(&mut reader).await.unwrap(), LineRead::Eof);
    let mut terminated = vec![b'x'; MAX_FRAME_BYTES + 1];
    terminated.push(b'\n');
    assert_eq!(
        read_line(&mut &terminated[..]).await.unwrap(),
        LineRead::Oversized
    );
    terminated[MAX_FRAME_BYTES] = b'\r';
    let mut split = tokio::io::BufReader::with_capacity(MAX_FRAME_BYTES + 1, &terminated[..]);
    assert_eq!(
        read_line(&mut split).await.unwrap(),
        LineRead::Line(terminated)
    );
    let big = vec![b'x'; MAX_FRAME_BYTES + 8];
    let mut reader = tokio::io::BufReader::new(&big[..]);
    assert_eq!(read_line(&mut reader).await.unwrap(), LineRead::Oversized);
}
