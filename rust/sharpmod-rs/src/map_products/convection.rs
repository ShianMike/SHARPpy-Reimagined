//! Forecast diagnostics selected from the models' published GRIB records.

use super::palettes::{cape03_stops, lcl_stops, CAPE03_TICKS, LCL_TICKS};
use pyo3::{
    prelude::*,
    types::{PyDict, PyTuple},
};

#[derive(Clone, Copy)]
enum Palette {
    Shared(&'static str),
    Cape03,
    Lcl,
}

#[derive(Clone, Copy)]
struct Product {
    key: &'static str,
    label: &'static str,
    chip: &'static str,
    category: &'static str,
    field: &'static str,
    variable: &'static str,
    level: &'static str,
    description: &'static str,
    palette: Palette,
}

const REFLECTIVITY: Product = Product {
    key: "refd-1km",
    label: "1 km AGL Reflectivity",
    chip: "1 km Refl.",
    category: "Radar",
    field: "refd1km",
    variable: "REFD",
    level: "1000 m above ground",
    description: "Instantaneous simulated reflectivity 1 km above ground, using the Composite Reflectivity scale in dBZ.",
    palette: Palette::Shared("PALETTE_REFLECTIVITY"),
};

const CAPE03: Product = Product {
    key: "cape-0-3km",
    label: "0-3 km AGL CAPE",
    chip: "0-3 km CAPE",
    category: "Instability",
    field: "cape03",
    variable: "CAPE",
    level: "0-3000 m above ground",
    description: "Convective available potential energy in the lowest 3 km above ground, in J/kg.",
    palette: Palette::Cape03,
};

const SBCIN: Product = Product {
    key: "sbcin",
    label: "Surface-Based CIN",
    chip: "SBCIN",
    category: "Instability",
    field: "sbcin",
    variable: "CIN",
    level: "surface",
    description: "Convective inhibition for a parcel lifted from the surface, in J/kg.",
    palette: Palette::Shared("PALETTE_CIN"),
};

const LCL: Product = Product {
    key: "lcl",
    label: "Surface-Based LCL Height",
    chip: "SBLCL",
    category: "Instability",
    field: "lcl",
    variable: "HGT",
    level: "level of adiabatic condensation from sfc",
    description: "Height above ground where a surface parcel first reaches saturation, in metres.",
    palette: Palette::Lcl,
};

fn published_products(model: &str) -> &'static [Product] {
    match model {
        "hrrr" | "rrfs-a" => &[REFLECTIVITY, CAPE03, SBCIN, LCL],
        "rap" => &[REFLECTIVITY, CAPE03, SBCIN],
        "nam" | "nam-3km-conus" => &[REFLECTIVITY, SBCIN, LCL],
        "gfs" => &[REFLECTIVITY, SBCIN],
        "gdps" | "rdps" | "refs" => &[SBCIN],
        // REFS members already have CIN and an LCL derived from 2 m thermodynamics.
        _ => &[],
    }
}

struct CachedSteppedPalettes {
    palette_cls: Py<PyAny>,
    cape03: Py<PyAny>,
    lcl: Py<PyAny>,
}

static STEPPED_PALETTES: std::sync::Mutex<Option<CachedSteppedPalettes>> =
    std::sync::Mutex::new(None);

fn cached_stepped_palette<'py>(
    catalogue: &Bound<'py, PyModule>,
    kind: Palette,
) -> PyResult<Bound<'py, PyAny>> {
    let py = catalogue.py();
    let palette_cls = catalogue.getattr(pyo3::intern!(py, "Palette"))?;
    {
        let guard = STEPPED_PALETTES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = guard.as_ref() {
            if cached.palette_cls.bind(py).is(&palette_cls) {
                let target = match kind {
                    Palette::Cape03 => &cached.cape03,
                    Palette::Lcl => &cached.lcl,
                    Palette::Shared(_) => unreachable!(),
                };
                return Ok(target.bind(py).clone());
            }
        }
    }
    let cape03 = stepped_palette(
        py,
        &palette_cls,
        cape03_stops(),
        &CAPE03_TICKS,
        "J/kg",
        Some(5.0),
    )?;
    let lcl = stepped_palette(py, &palette_cls, lcl_stops(), &LCL_TICKS, "m", None)?;
    let entry = CachedSteppedPalettes {
        palette_cls: palette_cls.unbind(),
        cape03: cape03.clone().unbind(),
        lcl: lcl.clone().unbind(),
    };
    let previous = {
        let mut guard = STEPPED_PALETTES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.replace(entry)
    };
    drop(previous);
    Ok(match kind {
        Palette::Cape03 => cape03,
        Palette::Lcl => lcl,
        Palette::Shared(_) => unreachable!(),
    })
}

pub(super) fn extend_catalogue(
    py: Python<'_>,
    model: &str,
    products: &mut Vec<Py<PyAny>>,
) -> PyResult<()> {
    let added = published_products(model);
    if added.is_empty() {
        return Ok(());
    }
    let catalogue = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
    let field_spec = catalogue.getattr(pyo3::intern!(py, "FieldSpec"))?;
    let product_type = catalogue.getattr(pyo3::intern!(py, "HrrrProduct"))?;
    let single = catalogue.getattr(pyo3::intern!(py, "_single"))?;
    let k_key = pyo3::intern!(py, "key");
    let k_label = pyo3::intern!(py, "label");
    let k_chip = pyo3::intern!(py, "chip");
    let k_category = pyo3::intern!(py, "category");
    let k_fields = pyo3::intern!(py, "fields");
    let k_derive = pyo3::intern!(py, "derive");
    let k_palette = pyo3::intern!(py, "palette");
    let k_description = pyo3::intern!(py, "description");
    let k_caveat = pyo3::intern!(py, "caveat");
    for product in added {
        let field = field_spec.call1((product.field, "sfc", product.variable, product.level))?;
        let palette = match product.palette {
            Palette::Shared(name) => catalogue.getattr(name)?,
            Palette::Cape03 | Palette::Lcl => cached_stepped_palette(&catalogue, product.palette)?,
        };
        let options = PyDict::new(py);
        options.set_item(k_key, product.key)?;
        options.set_item(k_label, product.label)?;
        options.set_item(k_chip, product.chip)?;
        options.set_item(k_category, product.category)?;
        options.set_item(k_fields, (field,))?;
        options.set_item(k_derive, single.call1((product.field,))?)?;
        options.set_item(k_palette, palette)?;
        options.set_item(k_description, product.description)?;
        if model == "refs" {
            options.set_item(
                k_caveat,
                "Uses NOAA's weighted ensemble mean of surface-based CIN.",
            )?;
        }
        products.push(product_type.call((), Some(&options))?.unbind());
    }
    Ok(())
}

fn stepped_palette<'py>(
    py: Python<'py>,
    palette_cls: &Bound<'py, PyAny>,
    stops: impl ExactSizeIterator<Item = (f64, &'static str)>,
    ticks: &[f64],
    units: &str,
    floor: Option<f64>,
) -> PyResult<Bound<'py, PyAny>> {
    let options = PyDict::new(py);
    options.set_item(pyo3::intern!(py, "stepped"), true)?;
    options.set_item(
        pyo3::intern!(py, "ticks"),
        PyTuple::new(py, ticks.iter().copied())?,
    )?;
    options.set_item(pyo3::intern!(py, "floor"), floor)?;
    palette_cls.call((PyTuple::new(py, stops)?, units), Some(&options))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_use_their_published_record_addresses() {
        let fields: Vec<_> = published_products("hrrr")
            .iter()
            .map(|product| (product.key, product.variable, product.level))
            .collect();
        assert_eq!(
            fields,
            [
                ("refd-1km", "REFD", "1000 m above ground"),
                ("cape-0-3km", "CAPE", "0-3000 m above ground"),
                ("sbcin", "CIN", "surface"),
                ("lcl", "HGT", "level of adiabatic condensation from sfc"),
            ],
        );
        for (model, keys) in [
            ("rrfs-a", &["refd-1km", "cape-0-3km", "sbcin", "lcl"][..]),
            ("rap", &["refd-1km", "cape-0-3km", "sbcin"][..]),
            ("nam", &["refd-1km", "sbcin", "lcl"][..]),
            ("nam-3km-conus", &["refd-1km", "sbcin", "lcl"][..]),
            ("gfs", &["refd-1km", "sbcin"][..]),
            ("gdps", &["sbcin"][..]),
            ("rdps", &["sbcin"][..]),
            ("refs", &["sbcin"][..]),
            ("refs-m1", &[][..]),
            ("openmeteo-icon-global", &[][..]),
        ] {
            let actual: Vec<_> = published_products(model)
                .iter()
                .map(|product| product.key)
                .collect();
            assert_eq!(actual, keys, "{model}");
        }
    }

    #[test]
    fn extend_catalogue_caches_stepped_palettes_and_invalidates_when_palette_changes() {
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let catalogue = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
            let orig_palette = catalogue.getattr("Palette")?;
            let locals = PyDict::new(py);
            locals.set_item("orig_palette", &orig_palette)?;
            py.run(
                pyo3::ffi::c_str!(
                    r#"
class CountingPalette:
    def __init__(self):
        self.calls = 0
    def __call__(self, *args, **kwargs):
        self.calls += 1
        return orig_palette(*args, **kwargs)
proxy = CountingPalette()
"#
                ),
                Some(&locals),
                Some(&locals),
            )?;

            let mut first = Vec::new();
            extend_catalogue(py, "hrrr", &mut first)?;
            let mut second = Vec::new();
            extend_catalogue(py, "hrrr", &mut second)?;
            assert_eq!(first.len(), 4);
            assert_eq!(second.len(), 4);
            // Both cape-0-3km (index 1) and lcl (index 3) reuse the exact cached Palette instances.
            assert!(first[1]
                .bind(py)
                .getattr("palette")?
                .is(second[1].bind(py).getattr("palette")?));
            assert!(first[3]
                .bind(py)
                .getattr("palette")?
                .is(second[3].bind(py).getattr("palette")?));

            let mut refs = Vec::new();
            extend_catalogue(py, "refs", &mut refs)?;
            assert_eq!(refs.len(), 1);
            assert!(refs[0]
                .bind(py)
                .getattr("caveat")?
                .extract::<Option<String>>()?
                .is_some());

            let proxy = locals.get_item("proxy")?.unwrap();
            catalogue.setattr("Palette", &proxy)?;
            let mut third = Vec::new();
            let call_res = extend_catalogue(py, "hrrr", &mut third);
            let restore = catalogue.setattr("Palette", &orig_palette);
            call_res?;
            restore?;

            assert_eq!(proxy.getattr("calls")?.extract::<usize>()?, 2);
            assert!(!first[1]
                .bind(py)
                .getattr("palette")?
                .is(third[1].bind(py).getattr("palette")?));
            assert!(!first[3]
                .bind(py)
                .getattr("palette")?
                .is(third[3].bind(py).getattr("palette")?));
            assert!(first[1]
                .bind(py)
                .getattr("palette")?
                .eq(third[1].bind(py).getattr("palette")?)?);
            Ok(())
        })
        .unwrap();
    }
}
