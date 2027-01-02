//! Collect a whole pressure column in one pass over a multi-parameter GRIB.
//! A centre's own member numbers and scan direction apply to its file.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Gefs,
    Geps,
    Ai,
    Pearp,
}

impl Source {
    fn check(
        self,
        msg: &Message<'_>,
        model: Model,
        record: Record,
        field: Field,
    ) -> Result<(), GribError> {
        let (centre, count) = match (self, field) {
            (Self::Ai, _) => {
                if msg.int(b"centre\0")? != 7 {
                    return Err(GribError::new("Expected NOAA AI forecast"));
                }
                return msg.member(model, record).map(|_| ());
            }
            (Self::Pearp, Field::Member(_)) => (85, 35),
            (Self::Pearp, _) => return Err(GribError::new("Expected a PEARP member")),
            (Self::Gefs, _) => (7, 30),
            (Self::Geps, Field::Member(_)) => (54, 21),
            (Self::Geps, _) => (54, 20),
        };
        let template = msg.int(b"productDefinitionTemplateNumber\0")?;
        if msg.int(b"centre\0")? != centre
            || msg.int(b"numberOfForecastsInEnsemble\0")? != count
            || !match field {
                Field::Mean => template == 2 && msg.int(b"derivedForecast\0")? == 0,
                Field::Member(id) => {
                    template == 1 && msg.int(b"perturbationNumber\0")? == c_long::from(id)
                }
                Field::Spread => false,
            }
        {
            return Err(GribError::new(format!(
                "Unexpected {self:?} ensemble identity"
            )));
        }
        Ok(())
    }
}

// For these GRIB templates physical RH is (reference + integer * 2^E) * 10^-D.
// The bin containing saturation can decode just above 100%. Limit corrections
// to half a bin, capped at each product's observed precision.
fn packed_rh(
    source: Source,
    template: c_long,
    rh: f64,
    binary_scale: f64,
    decimal_scale: f64,
) -> f64 {
    let max_step = match (source, template) {
        (Source::Pearp, 50002) => 0.025,
        (Source::Gefs, 3) => 0.1,
        _ => return rh,
    };
    let step = binary_scale.exp2() / 10_f64.powf(decimal_scale);
    if step <= max_step && rh > 100. && rh - 100. <= step / 2. {
        100.
    } else {
        rh
    }
}

pub(crate) fn decode_fields(
    library: &Path,
    bytes: &[u8],
    selection: Selection,
    source: Source,
    field: Field,
    (grid, index): (Grid, usize),
    variables: &[Variable],
) -> Result<HashMap<Variable, f64>, GribError> {
    let mut wanted = HashMap::with_capacity(variables.len());
    for &var in variables {
        wanted.insert(Record::Data(var, field).descriptor(selection.model)?, var);
    }
    let mut samples = HashMap::with_capacity(variables.len());
    visit_records(library, bytes, |msg| {
        if msg.int(b"discipline\0")? != 0 {
            return Ok(());
        }
        // The open PEARP object interleaves instantaneous fields and
        // period extrema. Byte windows can include neighbouring members.
        if let (Source::Pearp, Field::Member(id)) = (source, field) {
            if msg.int(b"productDefinitionTemplateNumber\0")? != 1
                || msg.int(b"perturbationNumber\0")? != c_long::from(id)
            {
                return Ok(());
            }
        }
        let surface = msg.int(b"typeOfFirstFixedSurface\0")?;
        let level = match surface {
            1 => None,
            100 | 103 => Some(
                u16::try_from(msg.int(LEVEL_KEY)?)
                    .map_err(|_| GribError::new("Invalid ensemble surface level"))?,
            ),
            _ => return Ok(()),
        };
        let key = (
            msg.int(b"parameterCategory\0")?,
            msg.int(b"parameterNumber\0")?,
            surface,
            level,
        );
        let Some(&var) = wanted.get(&key) else {
            return Ok(());
        };
        let record = Record::Data(var, field);
        if !msg.matches(selection, record)? {
            return Err(GribError::new("Invalid ensemble forecast step"));
        }
        source.check(&msg, selection.model, record, field)?;
        let Grid::Global { dx, .. } = grid else {
            return Err(GribError::new("Expected a global ensemble grid"));
        };
        let (geometry, len) = msg.geometry(selection.model, dx)?;
        if geometry != grid || index >= len {
            return Err(GribError::new("Unexpected ensemble point grid"));
        }
        if matches!(var, Variable::U(_) | Variable::V(_)) && msg.int(b"uvRelativeToGrid\0")? != 0 {
            return Err(GribError::new("Expected earth-relative ensemble winds"));
        }
        let mut value = msg.sample(index)?;
        if source == Source::Pearp && matches!(var, Variable::Height(_)) {
            value /= 9.80665; // PEARP stores geopotential in m²/s².
        }
        if matches!(source, Source::Pearp | Source::Gefs)
            && matches!(var, Variable::LevelRh(_))
            && value > 100.
        {
            value = packed_rh(
                source,
                msg.int(b"dataRepresentationTemplateNumber\0")?,
                value,
                msg.int(b"binaryScaleFactor\0")? as f64,
                msg.int(b"decimalScaleFactor\0")? as f64,
            );
        }
        if samples.insert(var, value).is_some() {
            return Err(GribError::new(format!("Duplicate {source:?} {var:?}")));
        }
        Ok(())
    })?;
    if let Some(var) = variables.iter().find(|v| !samples.contains_key(*v)) {
        return Err(GribError::new(format!("Missing {source:?} {var:?}")));
    }
    Ok(samples)
}

#[test]
fn only_correct_pearp_saturation_within_the_grib_rounding_interval() {
    let pearp_rh = |rh, e, d| packed_rh(Source::Pearp, 50002, rh, e, d);
    // Paris, 2026-12-31 00Z F006, realization 23, 500 hPa.
    let packed = 100.00095424475148;
    let t = -33.163842773437466;
    assert!(dewpoint_from_rh(t, packed) > t);
    assert_eq!(dewpoint_from_rh(t, pearp_rh(packed, -2., 1.)), t);
    assert_eq!(pearp_rh(100.00989437103271, -12., -2.), 100.);
    assert_eq!(pearp_rh(99.995, -2., 1.), 99.995);
    assert_eq!(pearp_rh(100.013, -2., 1.), 100.013);
    assert_eq!(pearp_rh(100.1, 0., 0.), 100.1);
    assert!(pearp_rh(f64::NAN, -2., 1.).is_nan());
}

#[test]
fn gefs_saturation_correction_is_specific_to_the_packing_step() {
    // 35 N 180 W, 2026-12-30 12Z F246, p08, 400 and 350 hPa.
    for (rh, t) in [(100.04537029266358, -22.05), (100.0433319091797, -30.15)] {
        assert!(dewpoint_from_rh(t, rh) > t);
        assert_eq!(
            dewpoint_from_rh(t, packed_rh(Source::Gefs, 3, rh, 0., 1.)),
            t
        );
        assert_eq!(packed_rh(Source::Gefs, 3, rh, 0., 2.), rh);
        assert_eq!(packed_rh(Source::Gefs, 3, rh, 0., 0.), rh);
        assert_eq!(packed_rh(Source::Gefs, 0, rh, 0., 1.), rh);
        assert_eq!(packed_rh(Source::Geps, 3, rh, 0., 1.), rh);
    }
    for rh in [99.995, 100.051, 101.] {
        assert_eq!(packed_rh(Source::Gefs, 3, rh, 0., 1.), rh);
    }
}
