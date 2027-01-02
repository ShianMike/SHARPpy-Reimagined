//! Open Météo-France PE-ARPEGE GLOB025. Each lead is a single unindexed
//! multi-gigabyte GRIB2 object, ordered by realization, with variable packing.
use super::*;
use memchr::memmem;

const PRESSURES: &[u16] = &[1000, 925, 850, 800, 700, 500, 400, 300, 250, 200];

fn whole_records(bytes: &[u8], first: bool, last: bool) -> Result<&[u8], Error> {
    let missing = || Error::Invalid("Incomplete PEARP member window".into());
    let start = if first {
        0
    } else {
        memmem::find(bytes, b"7777GRIB").ok_or_else(missing)? + 4
    };
    let end = if last {
        bytes.len()
    } else {
        memmem::rfind(bytes, b"7777GRIB").ok_or_else(missing)? + 4
    };
    bytes
        .get(start..end)
        .filter(|b| !b.is_empty())
        .ok_or_else(missing)
}

impl Download<'_> {
    pub(in super::super) async fn pearp_profile(
        &self,
        id: u8,
        lat: f64,
        lon: f64,
    ) -> Result<Profile, Error> {
        let archive = self.pearp_archive().await?;
        let (bytes, first, last) = archive.column(id).await?;
        let records = whole_records(&bytes, first, last)?;
        let cell = native_cell(Source::Pearp, lat, lon);
        let data = self.read_fields(
            records,
            Source::Pearp,
            Field::Member(id),
            cell,
            &rh_column(PRESSURES),
        )?;
        profile(cell, data, PRESSURES, Some(id.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_complete_messages_from_partial_windows() {
        let input = b"GRIBa7777GRIBb7777GRIBc7777";
        assert_eq!(
            whole_records(&input[2..24], false, false).unwrap(),
            b"GRIBb7777"
        );
        assert_eq!(
            whole_records(&input[..24], true, false).unwrap(),
            &input[..18]
        );
        assert_eq!(
            whole_records(&input[2..], false, true).unwrap(),
            &input[9..]
        );
        assert!(whole_records(&input[2..15], false, false).is_err());
    }
}
