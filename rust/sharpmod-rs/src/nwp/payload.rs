//! Soundings that need a second indexed object or an unindexed archive member.

use super::{inventory::Indexed, NwpSource};
use crate::range_bindings::download_model_ranges;
use pyo3::{exceptions::PyValueError, prelude::*, types::PyDict};
use std::{path::PathBuf, sync::Arc};

// Only pressure levels. In particular, never replace the verified A surface
// with an unrelated surface or layer from the B file.
const GEFS_B: &str = r":(?:HGT|TMP|RH|SPFH|UGRD|VGRD|VVEL):\d+(?:\.\d+)? mb:";

pub(super) enum Supplement {
    None,
    Href(u64),
    Gefs(Indexed),
}

impl Supplement {
    pub(super) fn gefs(b: Indexed) -> PyResult<Self> {
        let selected = b
            .inventory
            .select(GEFS_B)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        crate::model_planning::choose_noaa_fields_from_names(
            selected.iter().map(|field| &field.variable),
        )
        .map_err(PyValueError::new_err)?;
        Ok(Self::Gefs(b))
    }

    pub(super) fn append_gefs(
        &self,
        py: Python<'_>,
        primary: PathBuf,
        directory: Option<PathBuf>,
        cancelled: Option<Py<PyAny>>,
        on_bytes: Option<Py<PyAny>>,
    ) -> PyResult<(PathBuf, String)> {
        let Self::Gefs(b) = self else {
            return Err(PyValueError::new_err("missing GEFS B inventory"));
        };
        let provider = Py::new(
            py,
            NwpSource {
                model: "gefs-b".into(),
                grib: b.source.url.clone(),
                inventory: Arc::clone(&b.inventory),
                nomads_url: None,
                supplement: Self::None,
                save_dir: directory,
            },
        )?;
        let api = py.import("sharpmod.tools.model_extract")?;
        let options = PyDict::new(py);
        options.set_item("cancelled", cancelled)?;
        options.set_item("on_bytes", on_bytes)?;
        let subset = api
            .getattr("download_indexed_subset")?
            .call((provider, GEFS_B), Some(&options))?;
        let output = primary.with_extension("gefs-ab.grib2");
        let combined = api.call_method1(
            "_combine_grib_payloads",
            ((primary, subset.get_item(0)?), output),
        )?;
        Ok((combined.extract()?, b.source.url.clone()))
    }
}

pub(super) fn open_href<'py>(
    source: &Bound<'py, NwpSource>,
    directory: Option<PathBuf>,
    cancelled: Option<Py<PyAny>>,
    on_bytes: Option<Py<PyAny>>,
    progress: Option<Py<PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = source.py();
    let (size, url, path) = {
        let mut member = source.borrow_mut();
        let Supplement::Href(size) = member.supplement else {
            return Err(PyValueError::new_err("missing HREF object size"));
        };
        member.save_dir = directory;
        (
            size,
            member.grib.clone(),
            member.subset_path(py, "href-member", None)?,
        )
    };
    let api = py.import("sharpmod.tools.model_extract")?;
    api.call_method1("_emit_progress", (progress, "downloading", size))?;
    let file = download_model_ranges(
        py,
        None,
        url,
        vec![(0, size - 1)],
        path,
        (10., 90.),
        256 * 1024,
        cancelled,
        None,
        on_bytes,
        1,
        None,
        2,
        0.25,
        None,
        None,
    )?;
    source.setattr("_sharpmod_transport", "nssl-href-archive")?;
    api.call_method1("_LocalGribDataset", (file,))
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxidize_nwp::{Inventory, Source};

    #[test]
    fn gefs_supplement_requires_isobaric_moisture_and_excludes_surface() {
        let mut index = String::from("1:0:d=2026122200:SPFH:2 m above ground:anl:\n");
        for (i, var) in ["HGT", "TMP", "UGRD", "VGRD"].iter().enumerate() {
            index.push_str(&format!(
                "{}:{}:d=2026122200:{var}:400 mb:anl:\n",
                i + 2,
                40 * (i + 1)
            ));
        }
        let parse = |index: &str| Indexed {
            inventory: Arc::new(Inventory::parse(index).unwrap()),
            source: Source::new("aws", "https://example.org/b"),
            archive_bytes: None,
        };
        assert!(Supplement::gefs(parse(&index)).is_err());
        index.push_str("6:200:d=2026122200:SPFH:400 mb:anl:\n");
        let b = parse(&index);
        assert_eq!(b.inventory.select(GEFS_B).unwrap().len(), 5);
        assert!(Supplement::gefs(b).is_ok());
    }
}
