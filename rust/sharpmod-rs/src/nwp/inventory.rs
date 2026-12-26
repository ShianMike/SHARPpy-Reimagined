//! Find the GRIB and its index on the same mirror, then translate the
//! provider's levels and lengths to SHARPpy's inclusive range convention.

use oxidize_nwp::{Client, Inventory, Source};
use std::{sync::OnceLock, time::Duration};

pub(super) struct Indexed {
    pub source: Source,
    pub inventory: Inventory,
    pub archive_bytes: Option<u64>,
}

fn normalize(inventory: &Inventory, size: u64) -> Result<Inventory, String> {
    let mut fields = inventory.fields.clone();
    for field in &mut fields {
        // NOAA omits the length of the last physical message. All subfields
        // at that offset extend to the same EOF. ECMWF gives explicit lengths.
        let remaining = size
            .checked_sub(field.offset)
            .ok_or("GRIB offset past EOF")?;
        let length = field.length.get_or_insert(remaining);
        if *length == 0 || *length > remaining {
            return Err("GRIB message outside the probed object".into());
        }
        // oxidize-nwp represents ECMWF levelist + levtype as "975 pl".
        // Keep the existing level-aware sounding and ground expressions.
        let level = match field.level.strip_suffix(" pl") {
            Some(pressure) => format!("{pressure}:pl"),
            None => field.level.clone(),
        };
        field.description = format!(":{}:{level}:", field.variable);
    }
    Ok(Inventory { fields })
}

pub(super) async fn locate(sources: &[Source], timeout: Duration) -> Result<Indexed, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    let client = CLIENT
        .get_or_init(|| {
            Client::new(8)
                .map(|c| c.retries(0))
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let mut failures = Vec::new();
    for source in sources {
        let attempt = async {
            let object = client.probe(source).await.map_err(|e| e.to_string())?;
            let size = object.bytes.ok_or("missing GRIB object length")?;
            // NSSL stores one unindexed CONUS HREF member per object. Probe
            // only its size here. The decoder verifies the actual surface row.
            if source.name == "nssl" && source.index.is_none() {
                if !(16..=128 * 1024 * 1024).contains(&size) {
                    return Err(format!("unexpected HREF member size of {size} bytes"));
                }
                return Ok(Indexed {
                    source: source.clone(),
                    inventory: Inventory { fields: Vec::new() },
                    archive_bytes: Some(size),
                });
            }
            let (_, inventory) = client
                .inventory(std::slice::from_ref(source))
                .await
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(Indexed {
                source: source.clone(),
                inventory: normalize(&inventory, size)?,
                archive_bytes: None,
            })
        };
        match tokio::time::timeout(timeout, attempt).await {
            Ok(Ok(found)) => return Ok(found),
            Ok(Err(reason)) => failures.push(format!("{}: {reason}", source.name)),
            Err(_) => failures.push(format!("{}: timed out", source.name)),
        }
    }
    Err(format!(
        "no usable GRIB and inventory ({})",
        failures.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_planning::{build_ifs_search_str, build_noaa_search_str};

    #[test]
    fn shared_wind_messages_and_final_record_use_the_complete_object() {
        let raw = Inventory::parse(
            "1:0:d=2026102600:TMP:850 mb:anl:\n2.1:40:d=2026102600:UGRD:10 m above ground:\n2.2:40:d=2026102600:VGRD:10 m above ground:",
        ).unwrap();
        let index = normalize(&raw, 90).unwrap();
        let plan = index.plan(&build_noaa_search_str(&["TMP".into()])).unwrap();
        assert_eq!((plan.matches, plan.bytes), (3, Some(90)));
        assert_eq!(index.plan(":VGRD:").unwrap().ranges[0].end, Some(89));
        assert!(normalize(&raw, 40).is_err());
    }

    #[test]
    fn ecmwf_pressure_and_ground_are_distinct_and_lengths_are_inclusive() {
        let raw = Inventory::parse(
            r#"{"param":"z","levtype":"sfc","_offset":70,"_length":30}
{"param":"z","levtype":"pl","levelist":"975","_offset":40,"_length":30}
{"param":"t","levtype":"pl","levelist":975,"_offset":0,"_length":40}"#,
        )
        .unwrap();
        let index = normalize(&raw, 100).unwrap();
        let plan = index.plan(&build_ifs_search_str(&["t".into()])).unwrap();
        assert_eq!(plan.matches, 2);
        assert_eq!(plan.bytes, Some(70));
        assert_eq!(plan.ranges[0].end, Some(39));
        assert_eq!(plan.ranges[1].start, 70);
        assert_eq!(plan.ranges[1].end, Some(99));
        assert!(normalize(&raw, 99).is_err());
    }
}
