//! GRIB2 matching for additional ensemble planes. Fixed-surface type,
//! value and second boundary distinguish fields with identical short names.
use super::*;
use crate::model_map_fields::ensembles::native::{self, Step, Surface};

impl Message<'_> {
    fn surface_is(
        &self,
        first: bool,
        Surface(kind, scale, val): Surface,
    ) -> Result<bool, GribError> {
        let keys: [&[u8]; 3] = if first {
            [
                b"typeOfFirstFixedSurface\0",
                b"scaleFactorOfFirstFixedSurface\0",
                b"scaledValueOfFirstFixedSurface\0",
            ]
        } else {
            [
                b"typeOfSecondFixedSurface\0",
                b"scaleFactorOfSecondFixedSurface\0",
                b"scaledValueOfSecondFixedSurface\0",
            ]
        };
        if self.int(keys[0])? != c_long::from(kind) {
            return Ok(false);
        }
        let raw = self.int(keys[2])?;
        // NCEP encodes southern PV surfaces as sign-magnitude in an
        // unsigned octet field. ecCodes can return signed-32 or unsigned-32.
        let value = if kind == 109 && val < 0 && (raw as i64).unsigned_abs() > 1 << 30 {
            -((raw as u32 & 0x7fff_ffff) as c_long)
        } else {
            raw
        };
        if val == 0 {
            return Ok(value == 0 || value == i32::MAX as c_long);
        }
        let Ok(exponent @ -12..=12) = i8::try_from(self.int(keys[1])?) else {
            return Ok(false);
        };
        let actual = value as f64 * 10f64.powi(-i32::from(exponent));
        let wanted = f64::from(val) * 10f64.powi(-i32::from(scale));
        Ok((actual - wanted).abs() <= wanted.abs() * 1e-8)
    }

    fn distribution_matches(&self, stat: native::Statistic, step: Step) -> Result<bool, GribError> {
        use native::Statistic::*;
        let template = self.int(b"productDefinitionTemplateNumber\0")?;
        if self.int(b"centre\0")? != 54 {
            return Ok(false);
        }
        let instant = step == Step::Instant;
        Ok(match stat {
            Percentile(p) => {
                template == if instant { 6 } else { 10 }
                    && self.int(b"percentileValue\0")? == c_long::from(p)
            }
            Derived(d) => {
                template == if instant { 2 } else { 12 }
                    && self.int(b"derivedForecast\0")? == c_long::from(d)
                    && self.int(b"numberOfForecastsInEnsemble\0")? == 20
            }
            Threshold(scale, limit) => {
                if template != 9 {
                    return Ok(false);
                }
                let (kind, exp, raw): (c_long, &[u8], &[u8]) = if step == Step::Minimum {
                    (
                        4,
                        b"scaleFactorOfUpperLimit\0",
                        b"scaledValueOfUpperLimit\0",
                    )
                } else {
                    (
                        3,
                        b"scaleFactorOfLowerLimit\0",
                        b"scaledValueOfLowerLimit\0",
                    )
                };
                self.int(b"probabilityType\0")? == kind
                    && self.int(exp)? == c_long::from(scale)
                    && self.int(raw)? == limit as c_long
            }
        })
    }

    pub(super) fn native_matches(
        &self,
        s: Selection,
        field: &native::Field,
    ) -> Result<bool, GribError> {
        let Some(grib) = field.grib() else {
            return Err(GribError::new("Expected GRIB field"));
        };
        let [d, c, n] = grib.parameter;
        if self.int(b"discipline\0")? != c_long::from(d)
            || self.int(b"parameterCategory\0")? != c_long::from(c)
            || self.int(b"parameterNumber\0")? != c_long::from(n)
            || !self.surface_is(true, grib.first)?
            || match grib.second {
                Some(second) => !self.surface_is(false, second)?,
                None => self.int(b"typeOfSecondFixedSurface\0")? != 255,
            }
        {
            return Ok(false);
        }
        let instant = matches!(self.int(b"productDefinitionTemplateNumber\0")?, 1 | 2 | 6);
        if let native::Source::Distribution(_, _, _, _, stat) = field.source {
            if !self.distribution_matches(stat, grib.step)? {
                return Ok(false);
            }
        }
        let statistic = match grib.step {
            Step::Instant => None,
            Step::Mean => Some(0),
            Step::Accumulation => Some(1),
            Step::Maximum => Some(2),
            Step::Minimum => Some(3),
        };
        if instant != statistic.is_none() {
            return Ok(false);
        }
        if let Some(expected) = statistic {
            if self.int(b"typeOfStatisticalProcessing\0")? != expected {
                return Ok(false);
            }
        }
        let h = s.hour;
        let start_minutes = match (grib.step, field.source) {
            (Step::Instant, _) => h * 60,
            (_, native::Source::Distribution(_, _, _, period, _)) => h.saturating_sub(period) * 60,
            (_, native::Source::Noaa(..) | native::Source::Dwd("TMAX_2M" | "TMIN_2M", ..)) => {
                h.saturating_sub(1) / 6 * 360
            }
            (_, native::Source::Dwd("ECHOTOP", ..)) => (h * 60).saturating_sub(15),
            (Step::Minimum | Step::Maximum, native::Source::Dwd(..)) => h.saturating_sub(1) * 60,
            _ => 0,
        };
        self.time_matches(s, h, start_minutes)
    }

    pub(super) fn time_matches(
        &self,
        s: Selection,
        hour: u32,
        start_minutes: u32,
    ) -> Result<bool, GribError> {
        let date =
            s.run.year() * 10000 + i32::from(s.run.month() as u8) * 100 + i32::from(s.run.day());
        let minutes = match self.int(b"stepUnits\0")? {
            0 => 1,
            1 => 60,
            10 => 180,
            11 => 360,
            12 => 720,
            _ => return Ok(false),
        };
        if self.int(b"dataDate\0")? != date as c_long
            || self.int(b"dataTime\0")? != c_long::from(s.run.hour()) * 100
            || self.int(b"endStep\0")?.checked_mul(minutes) != Some((hour * 60) as c_long)
            || self.int(b"startStep\0")?.checked_mul(minutes) != Some(start_minutes as c_long)
        {
            return Err(GribError::new("Ensemble forecast time mismatch"));
        }
        Ok(true)
    }
}
