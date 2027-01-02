//! Decode only the addressed ensemble records. Always verify the physical grid,
//! cycle, parameter, level and statistic before accepting a provider response.
use super::*;
use crate::model_map_fields::ensembles::{
    parameters::Variable, sources::Field, Model, Model::*, Selection,
};

mod dwd;
mod global;
mod native;
mod pearp;
pub(crate) use dwd::decode_icon;
pub(crate) use global::{decode_fields, Source};
pub(crate) use pearp::{pearp_headers, PearpKey, PEARP_HEADER};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Record {
    Data(Variable, Field),
    Latitude,
    Longitude,
}

impl Record {
    // GRIB2 parameter category/number, fixed surface and optional level in
    // ecCodes units (metres above ground or hPa on isobaric surfaces).
    fn descriptor(self, model: Model) -> Result<(c_long, c_long, c_long, Option<u16>), GribError> {
        use Variable::*;
        let Self::Data(var, _) = self else {
            return Ok((191, if self == Self::Latitude { 1 } else { 2 }, 0, None));
        };
        Ok(match var {
            Pe(extra) if model == Pearp => {
                let (category, number, surface, level) = extra.descriptor();
                (category.into(), number.into(), surface.into(), level)
            }
            UnstableCape if model == Pearp => (7, 6, 1, None),
            Temperature => (0, 0, 103, Some(2)),
            Dewpoint => (0, 6, 103, Some(2)),
            Humidity => (1, 1, 103, Some(2)),
            Pressure => (3, 0, 1, None),
            Mslp => (3, 1, 101, None),
            Speed => (2, 1, 103, Some(10)),
            Gust => (2, 22, 103, Some(10)),
            U(0) => (2, 2, 103, Some(10)),
            V(0) => (2, 3, 103, Some(10)),
            U(p) => (2, 2, 100, Some(p)),
            V(p) => (2, 3, 100, Some(p)),
            LevelRh(p) => (1, 1, 100, Some(p)),
            LevelQ(p) => (1, 0, 100, Some(p)),
            AirTemp(p) => (0, 0, 100, Some(p)),
            Terrain => (3, 5, 1, None),
            Omega(p) => (2, 8, 100, Some(p)),
            Height(p) => (
                3,
                if model.mesh().is_some() || model == Pearp {
                    4
                } else {
                    5
                },
                100,
                Some(p),
            ),
            Water if model == Gefs => (1, 3, 200, None),
            UnstableCape if model == Gefs => (7, 6, 108, None),
            Water => (1, 64, 1, None),
            SnowDepth => (1, 11, 1, None),
            Precipitation => (1, if model.mesh().is_some() { 52 } else { 8 }, 1, None),
            MixedCape => (7, 6, 192, None),
            MixedCin => (7, 7, 192, None),
            Reflectivity => (15, 1, 1, None),
            _ => return Err(GribError::new("Unsupported GRIB ensemble parameter")),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Grid {
    Global {
        width: usize,
        height: usize,
        lon: f64,
        lat: f64,
        dx: f64,
        dy: f64,
    },
    Rotated,
    Mesh,
    Uk,
}

impl Model {
    pub(crate) fn mesh(self) -> Option<(usize, &'static str)> {
        match self {
            Icon => Some((1_310_720, "49c340e2248d11e58105c12d5e3b00a4")),
            IconEu => Some((342_428, "f0e39c8238525790474a63af800a2dc0")),
            IconD2 => Some((542_040, "c6b12daa91ad64045b26c1b6452a2a20")),
            _ => None,
        }
    }
}

struct Message<'a> {
    api: &'a EccodesApi,
    ptr: *const c_void,
}

impl Message<'_> {
    fn int(&self, key: &[u8]) -> Result<c_long, GribError> {
        self.api.get_long_value(self.ptr, key)
    }
    fn real(&self, key: &[u8]) -> Result<f64, GribError> {
        self.api.get_double_value(self.ptr, key)
    }
    fn text(&self, key: &[u8]) -> Result<String, GribError> {
        self.api.get_string_value(self.ptr, key)
    }

    fn sample(&self, index: usize) -> Result<f64, GribError> {
        let value = self.api.get_element(self.ptr, index as c_int)?;
        Ok(if value == self.real(MISSING_VALUE_KEY)? {
            f64::NAN
        } else {
            value
        })
    }

    fn grid(&self, model: Model) -> Result<(Grid, usize), GribError> {
        self.geometry(
            model,
            if matches!(model, Gefs | Naefs) {
                0.5
            } else {
                0.25
            },
        )
    }

    fn geometry(&self, model: Model, spacing: f64) -> Result<(Grid, usize), GribError> {
        let points = self.int(NUMBER_OF_POINTS_KEY)? as usize;
        let kind = self.text(b"gridType\0")?;
        if let Some((n, uuid)) = model.mesh() {
            if kind != "unstructured_grid" || points != n || self.text(b"uuidOfHGrid\0")? != uuid {
                return Err(GribError::new("Unexpected ICON ensemble mesh"));
            }
            return Ok((Grid::Mesh, n));
        }
        let nx = self.int(b"Ni\0")? as usize;
        let ny = self.int(b"Nj\0")? as usize;
        let scan = self.int(b"scanningMode\0")?;
        let lat = self.real(FIRST_LATITUDE_KEY)?;
        let lon = self.real(FIRST_LONGITUDE_KEY)?;
        let dx = self.real(b"iDirectionIncrementInDegrees\0")?;
        let dy = self.real(b"jDirectionIncrementInDegrees\0")?;
        let near = |v: f64, expected: f64| (v - expected).abs() < 1e-5;
        if nx.checked_mul(ny) != Some(points) {
            return Err(GribError::new("Invalid ensemble dimensions"));
        }
        if model == Reps {
            if kind != "rotated_ll"
                || (nx, ny, scan) != (908, 960, 64)
                || !near(lat, -50.760002)
                || !near(lon.rem_euclid(360.), 312.289478)
                || !near(dx, 0.09)
                || !near(dy, 0.09)
                || !near(self.real(b"latitudeOfSouthernPoleInDegrees\0")?, -25.64728)
                || !near(
                    self.real(b"longitudeOfSouthernPoleInDegrees\0")?
                        .rem_euclid(360.),
                    269.555534,
                )
                || !near(self.real(b"angleOfRotationInDegrees\0")?, 0.)
            {
                return Err(GribError::new("Unexpected REPS rotated grid"));
            }
            return Ok((Grid::Rotated, points));
        }
        let width = (360. / spacing) as usize;
        if kind != "regular_ll"
            || !matches!(scan, 0 | 64)
            || (nx != width && nx != width + 1)
            || ny != width / 2 + 1
            || !near(dx, spacing)
            || !near(dy, spacing)
            || !lon.is_finite()
            || !near(lat, if scan == 0 { 90. } else { -90. })
        {
            return Err(GribError::new("Unexpected global ensemble grid"));
        }
        Ok((
            Grid::Global {
                width: nx,
                height: ny,
                lon,
                lat,
                dx,
                dy: if scan == 0 { -dy } else { dy },
            },
            points,
        ))
    }

    fn matches(&self, s: Selection, record: Record) -> Result<bool, GribError> {
        if let Record::Data(Variable::Native(q), _) = record {
            return self.native_matches(s, q);
        }
        let (category, number, surface, level) = record.descriptor(s.model)?;
        let discipline = match record {
            Record::Data(var, _) if s.model == Pearp => pearp::record_discipline(var),
            _ => 0,
        };
        if self.int(b"discipline\0")? != c_long::from(discipline)
            || self.int(b"parameterCategory\0")? != category
            || self.int(b"parameterNumber\0")? != number
            || (surface != 0 && self.int(b"typeOfFirstFixedSurface\0")? != surface)
        {
            return Ok(false);
        }
        if let Some(wanted) = level {
            if self.int(LEVEL_KEY)? != c_long::from(wanted) {
                return Ok(false);
            }
        }
        if matches!(record, Record::Data(Variable::UnstableCape, _))
            && s.model == Gefs
            && (self.int(b"scaleFactorOfFirstFixedSurface\0")? != 0
                || self.int(b"scaledValueOfFirstFixedSurface\0")? != 18000
                || self.int(b"typeOfSecondFixedSurface\0")? != 108
                || self.int(b"scaledValueOfSecondFixedSurface\0")? != 0)
        {
            return Ok(false);
        }
        let hour = if matches!(record, Record::Data(..)) {
            s.hour
        } else {
            0
        };
        let start = match record {
            Record::Data(var, _) if s.model == Pearp => {
                let Some(start) = pearp::start_step(self, var, hour)? else {
                    return Ok(false);
                };
                start
            }
            Record::Data(Variable::Precipitation, _) => {
                if self.int(b"typeOfStatisticalProcessing\0")? != 1 {
                    return Err(GribError::new("Expected accumulated precipitation"));
                }
                if matches!(s.model, Gefs | Aigefs | Hgefs) {
                    hour.saturating_sub(if s.model == Gefs && hour % 6 == 3 {
                        3
                    } else {
                        6
                    })
                } else {
                    0
                }
            }
            Record::Data(Variable::Gust, _) => {
                if self.int(b"typeOfStatisticalProcessing\0")? != 2 {
                    return Err(GribError::new("Expected maximum gust"));
                }
                hour.saturating_sub(1)
            }
            _ => hour,
        };
        self.time_matches(s, hour, start * 60)
    }

    fn member(&self, model: Model, record: Record) -> Result<u8, GribError> {
        if matches!(record,Record::Data(Variable::Native(q), Field::Mean) if q.distribution()) {
            return Ok(0);
        }
        let Record::Data(_, field) = record else {
            return Ok(0);
        };
        let template = self.int(b"productDefinitionTemplateNumber\0")?;
        if model == Pearp && self.int(b"centre\0")? != 85 {
            return Err(GribError::new("Expected a Météo-France PEARP member"));
        }
        let count = self.int(b"numberOfForecastsInEnsemble\0")?;
        // GEFS encodes only its perturbed members in this count.
        if model == Gefs && self.int(b"centre\0")? != 7 {
            return Err(GribError::new("Expected NOAA GEFS forecast"));
        }
        if let (Naefs, Field::Member(target)) = (model, field) {
            let (centre, source_id, size) = if target > 30 {
                (54, target - 30, 21)
            } else {
                (7, target, 30)
            };
            if !matches!(template, 1 | 11)
                || self.int(b"centre\0")? != centre
                || count != size
                || self.int(b"perturbationNumber\0")? != c_long::from(source_id)
            {
                return Err(GribError::new("Unexpected bias-corrected NAEFS member"));
            }
            return Ok(target);
        }
        // NAEFS publishes vertical velocity for the US contributors alone.
        let expected_count = if model == Gefs
            || (model == Naefs && matches!(record, Record::Data(Variable::Omega(_), _)))
        {
            30
        } else {
            model.members() as c_long
        };
        if count != expected_count {
            return Err(GribError::new("Unexpected ensemble size"));
        }
        if model.published_stats() && !matches!(field, Field::Member(_)) {
            let expected = match (field, model) {
                (Field::Spread, Naefs) => 4,
                (Field::Spread, _) => 2,
                _ => 0,
            };
            if !matches!(template, 2 | 12) || self.int(b"derivedForecast\0")? != expected {
                return Err(GribError::new("Incorrect published ensemble statistic"));
            }
            return Ok(0);
        }
        let id = u8::try_from(self.int(b"perturbationNumber\0")?)
            .map_err(|_| GribError::new("Invalid member number"))?;
        if !matches!(template, 1 | 11)
            || !model.member_range().contains(&id)
            || (model != Reps && field != Field::Member(id))
        {
            return Err(GribError::new("Unexpected ensemble member"));
        }
        Ok(id)
    }
}

pub(crate) struct Decoded {
    pub grid: Grid,
    pub members: Vec<(u8, Vec<f32>)>,
}

pub(crate) fn decode(
    library: &Path,
    bytes: &[u8],
    s: Selection,
    record: Record,
) -> Result<Decoded, GribError> {
    decode_at(library, bytes, s, record, None)
}

fn visit_records(
    library: &Path,
    bytes: &[u8],
    mut visit: impl FnMut(Message<'_>) -> Result<(), GribError>,
) -> Result<(), GribError> {
    let boundaries = scan_message_boundaries(bytes)?;
    if boundaries.is_empty()
        || boundaries.len() > 256
        || boundaries.iter().any(|b| b.edition != 2)
        || boundaries.iter().map(|b| b.length).sum::<usize>() != bytes.len()
    {
        return Err(GribError::new("Expected a complete GRIB2 ensemble file"));
    }
    let _lock = ECCODES_CALL_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let api = EccodesApi::cached(library)?;
    for b in boundaries {
        let message = &bytes[b.offset..b.offset + b.length];
        let mut cursor = message.as_ptr().cast_mut().cast::<c_void>();
        let mut remaining = message.len();
        let handle = api
            .next_multi_handle(message, &mut cursor, &mut remaining)?
            .ok_or_else(|| GribError::new("Missing GRIB2 ensemble record"))?;
        visit(Message {
            api,
            ptr: handle.as_ptr(),
        })?;
    }
    Ok(())
}

/// For point extractions, unpack only the selected cell, including its bitmap.
pub(crate) fn decode_at(
    library: &Path,
    bytes: &[u8],
    s: Selection,
    record: Record,
    point: Option<(Grid, usize)>,
) -> Result<Decoded, GribError> {
    let mut members = Vec::new();
    let mut grid = None;
    visit_records(library, bytes, |msg| {
        if !msg.matches(s, record)? {
            return Ok(());
        }
        let id = msg.member(s.model, record)?;
        if s.model == Reps && matches!(record,Record::Data(_,Field::Member(target)) if id!=target) {
            return Ok(());
        }
        let (geometry, count) = if s.model == Gefs
            && matches!(record,Record::Data(var,_) if var.gefs_bundle(s.hour)=="atmos.25")
        {
            msg.geometry(Gefs, 0.25)?
        } else {
            msg.grid(s.model)?
        };
        if grid.is_some_and(|g| g != geometry) || members.iter().any(|(prev, _)| *prev == id) {
            return Err(GribError::new("Duplicate or mismatched ensemble records"));
        }
        grid = Some(geometry);
        let scale = match record {
            Record::Data(Variable::Height(_), _) if geometry == Grid::Mesh || s.model == Pearp => {
                1. / 9.80665
            }
            Record::Data(Variable::U(_) | Variable::V(_), _) if geometry == Grid::Rotated => {
                if msg.int(b"uvRelativeToGrid\0")? != 1 {
                    return Err(GribError::new("Expected grid-relative REPS winds"));
                }
                1.
            }
            _ => 1.,
        };
        let mut values = if let Some((expected, index)) = point {
            if expected != geometry || index >= count {
                return Err(GribError::new("Mismatched ensemble point grid"));
            }
            vec![(msg.sample(index)? * scale) as f32]
        } else {
            icon_grid::values(msg.api, msg.ptr, count, scale)?
        };
        if matches!(record, Record::Data(Variable::MixedCin, _)) && s.model == IconD2 {
            // DWD encodes undefined CIN as -999.9, even with a valid bitmap bit.
            for v in &mut values {
                if (*v + 999.9).abs() < 0.001 {
                    *v = f32::NAN;
                }
            }
        }
        members.push((id, values));
        Ok(())
    })?;
    let grid = grid.ok_or_else(|| GribError::new("Requested ensemble field was absent"))?;
    Ok(Decoded { grid, members })
}
