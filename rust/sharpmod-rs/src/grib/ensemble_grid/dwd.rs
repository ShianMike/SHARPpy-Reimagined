//! A deterministic ICON complement must be on the finer, single-run grid.
//! Match the forecast, not the EPS geometry or its member number.
use super::*;

pub(crate) fn decode_icon(
    library: &Path,
    bytes: &[u8],
    s: Selection,
    record: Record,
    index: Option<usize>,
) -> Result<Vec<f32>, GribError> {
    let (n, uuid) = match s.model {
        Icon => (icon_grid::CELLS, icon_grid::GRID_UUID),
        IconEu => (768_608, "832c1507fbc73eb384139890094d2c60"),
        _ => return Err(GribError::new("No deterministic ICON complement")),
    };
    let mut values = None;
    visit_records(library, bytes, |msg| {
        if values.is_some()
            || !msg.matches(s, record)?
            || msg.int(b"centre\0")? != 78
            || msg.int(b"productDefinitionTemplateNumber\0")? != 0
            || msg.int(NUMBER_OF_POINTS_KEY)? != n as c_long
            || msg.text(b"gridType\0")? != "unstructured_grid"
            || msg.text(b"uuidOfHGrid\0")? != uuid
        {
            return Err(GribError::new("Incorrect deterministic ICON field or grid"));
        }
        values = Some(match (record, index) {
            (Record::Latitude | Record::Longitude, None) => {
                icon_grid::values(msg.api, msg.ptr, n, 1.)?
            }
            (Record::Data(var, _), Some(i)) if i < n => {
                let value = msg.sample(i)?;
                let scaled = if matches!(var, Variable::Height(_)) {
                    value / 9.80665
                } else {
                    value
                };
                vec![scaled as f32]
            }
            _ => return Err(GribError::new("Mismatched deterministic ICON point")),
        });
        Ok(())
    })?;
    values.ok_or_else(|| GribError::new("Missing deterministic ICON field"))
}
