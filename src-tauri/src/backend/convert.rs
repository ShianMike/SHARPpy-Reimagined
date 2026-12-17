//! Bridge payloads to public DTOs: the one place where snake_case becomes
//! camelCase. Station records are re-validated here, because Rust is the trust
//! boundary in front of the webview.

use std::collections::HashSet;

use crate::dto::health::{
    AppInfo, BackendHealth, BridgeStatus, PythonInfo, ScientificBackendStatus,
};
use crate::dto::stations::{
    check_record, AvailabilityBasis, CatalogOrigin, Station, StationAvailability, StationCatalog,
};
use crate::python::protocol::{BridgeOrigin, BridgeScientificBackend, CatalogResult, HelloResult};

/// Converts a `stations.catalog` result. Records that fail the record rule, or
/// repeat an earlier id, are dropped, logged, and added to `droppedCount`.
pub fn catalog(result: CatalogResult) -> StationCatalog {
    let mut seen = HashSet::with_capacity(result.stations.len());
    let mut dropped = result.dropped_count;
    let mut stations = Vec::with_capacity(result.stations.len());
    for record in result.stations {
        let verdict = check_record(
            &record.id,
            &record.name,
            record.lat,
            record.lon,
            &record.src,
        )
        .and_then(|()| {
            if seen.contains(&record.id) {
                Err("duplicate id")
            } else {
                Ok(())
            }
        });
        if let Err(reason) = verdict {
            log::warn!(
                "station catalogue: dropped record {:?}: {reason}",
                record.id
            );
            dropped = dropped.saturating_add(1);
            continue;
        }
        seen.insert(record.id.clone());
        stations.push(Station {
            id: record.id,
            name: record.name,
            latitude: record.lat,
            longitude: record.lon,
            source: record.src,
            availability: StationAvailability::Unknown,
        });
    }
    StationCatalog {
        stations,
        origin: match result.origin {
            BridgeOrigin::Bundled => CatalogOrigin::Bundled,
            BridgeOrigin::SeedFallback => CatalogOrigin::SeedFallback,
        },
        availability_basis: AvailabilityBasis::CatalogOnly,
        dropped_count: dropped,
    }
}

/// Converts the bridge `health` payload's scientific backend.
pub fn scientific_backend(backend: BridgeScientificBackend) -> ScientificBackendStatus {
    match backend {
        BridgeScientificBackend::Ok {
            requested_backend,
            active_backend,
            rust_installed,
            rust_version,
            fallback_reason,
        } => ScientificBackendStatus::Ok {
            requested_backend,
            active_backend,
            rust_installed,
            rust_version,
            fallback_reason,
        },
        BridgeScientificBackend::Unavailable { code, message } => {
            ScientificBackendStatus::Unavailable { code, message }
        }
    }
}

/// Python facts from the cached `hello`; the executable is reported only in
/// debug builds (`include_executable`).
pub fn python_info(hello: &HelloResult, include_executable: bool) -> PythonInfo {
    PythonInfo {
        version: hello.python_version.clone(),
        executable: include_executable.then(|| hello.python_executable.clone()),
        sharpmod_version: hello.sharpmod_version.clone(),
    }
}

/// Assembles the health DTO. `python` and `scientificBackend` are reported
/// only while the bridge is `up`.
pub fn health(
    app: AppInfo,
    bridge: BridgeStatus,
    hello: Option<&HelloResult>,
    backend: Option<ScientificBackendStatus>,
    checked_at: String,
    include_executable: bool,
) -> BackendHealth {
    let up = matches!(bridge, BridgeStatus::Up { .. });
    BackendHealth {
        app,
        python: hello
            .filter(|_| up)
            .map(|h| python_info(h, include_executable)),
        scientific_backend: backend.filter(|_| up),
        bridge,
        checked_at,
    }
}

const SHRF_FIXED: usize = 12;

/// Decodes canonical standard base64 with SIMD acceleration, falling back to
/// `base64` only on malformed input to preserve byte-offset error diagnostics.
pub(crate) fn decode_standard_base64(encoded: &str) -> Result<Vec<u8>, base64::DecodeError> {
    use base64::Engine as _;
    match base64_simd::STANDARD.decode_to_vec(encoded) {
        Ok(bytes) => Ok(bytes),
        Err(_) => base64::engine::general_purpose::STANDARD.decode(encoded),
    }
}

fn shrf_header_prefix<H: serde::Serialize>(
    header: &H,
    body_capacity: usize,
) -> Result<(Vec<u8>, usize), String> {
    let mut json = serde_json::to_vec(header).map_err(|e| format!("header: {e}"))?;
    while !(SHRF_FIXED + json.len()).is_multiple_of(8) {
        json.push(b' ');
    }
    let length = u32::try_from(json.len()).map_err(|_| "header too large".to_owned())?;
    let mut out = Vec::with_capacity(SHRF_FIXED + json.len() + body_capacity);
    out.extend_from_slice(b"SHRF");
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(&json);
    let body_offset = out.len();
    Ok((out, body_offset))
}

/// Encode raw bytes into one SHRF v1 binary frame with an 8-byte aligned body.
pub fn shrf_frame_bytes<H: serde::Serialize>(header: &H, body: &[u8]) -> Result<Vec<u8>, String> {
    let (mut out, _) = shrf_header_prefix(header, body.len())?;
    out.extend_from_slice(body);
    Ok(out)
}

/// Decode into one binary frame; return its body offset for the caller's validation.
pub fn shrf_frame<H: serde::Serialize>(
    header: &H,
    encoded: &str,
) -> Result<(Vec<u8>, usize), String> {
    use base64::Engine as _;
    let (mut out, body_offset) =
        shrf_header_prefix(header, base64::decoded_len_estimate(encoded.len()))?;
    if base64_simd::STANDARD
        .decode_append(encoded, &mut out)
        .is_err()
    {
        // Preserve the bridge's detailed error and byte offset for malformed input.
        out.truncate(body_offset);
        base64::engine::general_purpose::STANDARD
            .decode_vec(encoded, &mut out)
            .map_err(|e| format!("base64: {e}"))?;
    }
    Ok((out, body_offset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::python::protocol::BridgeStation;

    #[test]
    fn shrf_preserves_large_bodies_and_reports_corruption_at_the_original_offset() {
        use base64::{engine::general_purpose::STANDARD, Engine};

        let data: Vec<u8> = (0..=255).cycle().take(65_537).collect();
        for length in [65_535, 65_536, 65_537] {
            let body = &data[..length];
            let encoded = STANDARD.encode(body);
            let (frame, offset) = shrf_frame(&"雷", &encoded).unwrap();
            assert_eq!(&frame[offset..], body);
            assert!(offset.is_multiple_of(8));
            for index in [0, 31, 32, 4095, encoded.len() - 4] {
                let mut invalid = encoded.clone();
                invalid.replace_range(index..=index, "!");
                let expected = STANDARD.decode(&invalid).unwrap_err();
                assert_eq!(
                    shrf_frame(&"雷", &invalid).unwrap_err(),
                    format!("base64: {expected}")
                );
                assert_eq!(decode_standard_base64(&invalid).unwrap_err(), expected);
            }
        }
        for len in 0..=131 {
            let slice = &data[..len];
            let encoded = STANDARD.encode(slice);
            assert_eq!(decode_standard_base64(&encoded).unwrap(), slice);
        }
        for noncanonical in [
            "!", "A", "AQ", "AQI", "AQ===", "AQ==AA==", "AA=A", "AB==", "AAB=", "AQID\n",
        ] {
            assert_eq!(
                decode_standard_base64(noncanonical).unwrap_err(),
                STANDARD.decode(noncanonical).unwrap_err(),
                "{noncanonical:?}"
            );
        }
    }

    fn station(id: &str, lat: f64) -> BridgeStation {
        BridgeStation {
            id: id.into(),
            name: "N".into(),
            lat,
            lon: 10.0,
            src: "FM35".into(),
        }
    }

    #[test]
    fn re_validates_records() {
        let result = CatalogResult {
            stations: vec![
                station("72357", 35.0),
                station("72357", 36.0),
                station("", 1.0),
                station(" 1 ", 1.0),
                station("x", f64::NAN),
                station("y", 90.5),
                station("72358", -90.0),
            ],
            origin: BridgeOrigin::SeedFallback,
            dropped_count: 2,
        };
        let catalog = catalog(result);
        let ids: Vec<_> = catalog.stations.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["72357", "72358"]);
        assert_eq!(catalog.dropped_count, 7);
        assert_eq!(catalog.origin, CatalogOrigin::SeedFallback);
        assert!(catalog
            .stations
            .iter()
            .all(|s| s.availability == StationAvailability::Unknown));
        assert!(catalog.validate().is_ok());
    }

    #[test]
    fn long_text_is_counted_in_characters() {
        let mut long = station("ß".repeat(16).as_str(), 1.0);
        long.name = "é".repeat(200);
        let result = CatalogResult {
            stations: vec![long],
            origin: BridgeOrigin::Bundled,
            dropped_count: 0,
        };
        assert_eq!(catalog(result).stations.len(), 1);
    }

    #[test]
    fn shrf_frame_bytes_aligns_every_header_length_to_8_bytes() {
        for pad in 0..8 {
            let header = "x".repeat(pad);
            let frame = shrf_frame_bytes(&header, b"PNG_DATA").unwrap();
            assert_eq!(&frame[..8], b"SHRF\x01\x00\x00\x00");
            let len = u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]) as usize;
            assert!((SHRF_FIXED + len).is_multiple_of(8), "pad={pad} len={len}");
            assert_eq!(&frame[SHRF_FIXED + len..], b"PNG_DATA");
            let decoded: String =
                serde_json::from_slice(&frame[SHRF_FIXED..SHRF_FIXED + len]).unwrap();
            assert_eq!(decoded, header);
        }
    }
}
