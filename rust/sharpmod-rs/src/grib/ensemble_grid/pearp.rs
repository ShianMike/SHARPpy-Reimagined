//! Discover PE-ARPEGE records in bounded ranges. This only provides seek
//! hints. ecCodes checks the complete message and grid before use.
use super::{Field, GribError, Message, Model, Record, Variable};
use crate::model_map_fields::ensembles::parameters::{PearpField, Period};
use memchr::memmem;
use std::ops::Range;

pub(crate) const PEARP_HEADER: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PearpKey {
    discipline: u8,
    category: u8,
    number: u8,
    surface: u8,
    scale: u8,
    level: u32,
    top: Option<u32>,
    period: Period,
}

pub(super) fn record_discipline(var: Variable) -> u8 {
    if let Variable::Pe(extra) = var {
        extra.discipline()
    } else {
        0
    }
}

fn layer_top(var: Variable) -> Option<u32> {
    match var {
        Variable::UnstableCape => Some(3000),
        Variable::Pe(PearpField::Inhibition | PearpField::LayerCape) => Some(5500),
        _ => None,
    }
}

impl PearpKey {
    pub(crate) fn new(var: Variable) -> Result<Self, GribError> {
        let (category, number, surface, value) =
            Record::Data(var, Field::Member(0)).descriptor(Model::Pearp)?;
        let level = u32::from(value.unwrap_or_default());
        let (scale, level) = match surface {
            100 => (0, level * 100),
            109 => (9, level),
            106 if var == Variable::Pe(PearpField::SoilTemp) => (2, 10),
            106 => (2, 250),
            197 | 198 => (2, level * 100 + 15),
            _ => (0, level),
        };
        Ok(Self {
            discipline: record_discipline(var),
            category: category as u8,
            number: number as u8,
            surface: surface as u8,
            scale,
            level,
            top: layer_top(var),
            period: Period::for_var(var),
        })
    }
}

pub(super) fn start_step(
    msg: &Message<'_>,
    var: Variable,
    hour: u32,
) -> Result<Option<u32>, GribError> {
    let key = PearpKey::new(var)?;
    if msg.int(b"scaleFactorOfFirstFixedSurface\0")? != super::c_long::from(key.scale)
        || msg.int(b"scaledValueOfFirstFixedSurface\0")? as u32 != key.level
    {
        return Ok(None);
    }
    if let Some(top) = key.top {
        if msg.int(b"typeOfSecondFixedSurface\0")? != 103
            || msg.int(b"scaleFactorOfSecondFixedSurface\0")? != 0
            || msg.int(b"scaledValueOfSecondFixedSurface\0")? as u32 != top
        {
            return Ok(None);
        }
    } else if msg.int(b"typeOfSecondFixedSurface\0")? != 255 {
        return Ok(None);
    }
    let template = msg.int(b"productDefinitionTemplateNumber\0")?;
    let Some((stat, length)) = key.period.interval(hour) else {
        return Ok((template == 1).then_some(hour));
    };
    if template != 11
        || msg.int(b"typeOfStatisticalProcessing\0")? != super::c_long::from(stat)
        || msg.int(b"numberOfTimeRange\0")? != 1
        || msg.int(b"indicatorOfUnitForTimeRange\0")? != 1
        || msg.int(b"lengthOfTimeRange\0")? as u32 != length
    {
        return Ok(None);
    }
    Ok(hour.checked_sub(length))
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes[..4].try_into().unwrap())
}

pub(crate) fn pearp_headers(
    bytes: &[u8],
    hour: u32,
) -> impl Iterator<Item = (u8, PearpKey, Range<usize>)> + '_ {
    memmem::find_iter(bytes, b"GRIB").filter_map(move |start| {
        let header = &bytes[start..];
        if header.get(7)? != &2 || header.get(21..23)? != [0, 85] {
            return None;
        }
        let size = usize::try_from(u64::from_be_bytes(header[8..16].try_into().ok()?)).ok()?;
        if !(150..=8 << 20).contains(&size) {
            return None;
        }
        let mut offset = 16;
        for section in 1..=3 {
            let prefix = header.get(offset..offset + 5)?;
            if section == 2 && prefix[4] == 3 {
                continue;
            }
            let len = word(prefix) as usize;
            if prefix[4] != section || !(5..=PEARP_HEADER).contains(&len) {
                return None;
            }
            offset = offset.checked_add(len)?;
            if offset > PEARP_HEADER {
                return None;
            }
        }
        let len = word(header.get(offset..offset + 4)?) as usize;
        let end = offset.checked_add(len)?;
        if len < 37 || end > size.min(PEARP_HEADER) {
            return None;
        }
        let p = header.get(offset..end)?;
        if p[4] != 4
            || p[7] != 0
            || p[17] != 1
            || usize::from(p[35]) >= Model::Pearp.members()
            || usize::from(p[36]) != Model::Pearp.members()
        {
            return None;
        }
        let step = word(&p[18..]);
        let period = match p[8] {
            1 if step == hour => Period::Instant,
            11 if len >= 61 && p[44] == 1 && p[51] == 1 => {
                let duration = word(&p[52..]);
                if duration == 0 || step.checked_add(duration)? != hour {
                    return None;
                }
                match p[49] {
                    0 => Period::Average(duration.try_into().ok()?),
                    1 if step == 0 => Period::Accumulation,
                    2 => Period::Maximum(duration.try_into().ok()?),
                    3 => Period::Minimum(duration.try_into().ok()?),
                    _ => return None,
                }
            }
            _ => return None,
        };
        let top = match p[28] {
            255 => None,
            103 if p[29] == 0 => Some(word(&p[30..])),
            _ => return None,
        };
        let key = PearpKey {
            discipline: header[6],
            category: p[9],
            number: p[10],
            surface: p[22],
            scale: p[23],
            level: word(&p[24..]),
            top,
            period,
        };
        Some((p[35], key, start..start.checked_add(size)?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_map_fields::ensembles::parameters::Variable;

    fn header(member: u8) -> Vec<u8> {
        let mut b = vec![0u8; 146];
        b[0..4].copy_from_slice(b"GRIB");
        b[7] = 2;
        b[8..16].copy_from_slice(&783000_u64.to_be_bytes());
        b[16..21].copy_from_slice(&[0, 0, 0, 21, 1]);
        b[22] = 85;
        b[37..42].copy_from_slice(&[0, 0, 0, 72, 3]);
        b[109..114].copy_from_slice(&[0, 0, 0, 37, 4]);
        b[117] = 1;
        b[126] = 1;
        b[131] = 103;
        b[137] = 255;
        b[136] = 2;
        b[144] = member;
        b[145] = 35;
        b
    }

    fn pearp_record(bytes: &[u8], record: Record) -> Option<Range<usize>> {
        let Record::Data(var, Field::Member(id)) = record else {
            return None;
        };
        let key = PearpKey::new(var).unwrap();
        pearp_headers(bytes, 0).find_map(|(i, k, r)| (i == id && k == key).then_some(r))
    }

    #[test]
    fn distinguishes_minima_maxima_and_instantaneous_temperatures() {
        let mut b = header(3);
        b.resize(170, 0);
        let p = &mut b[109..];
        p[3] = 61;
        p[8] = 11;
        p[21] = 3;
        p[44] = 1;
        p[49] = 3;
        p[51] = 1;
        p[55] = 3;
        let found = |bytes: &[u8]| pearp_headers(bytes, 6).next().map(|(_, k, _)| k);
        assert_eq!(
            found(&b),
            Some(PearpKey::new(Variable::Pe(PearpField::MinTemp)).unwrap())
        );
        assert!(pearp_headers(&b, 3).next().is_none());
        b[158] = 2;
        assert_eq!(
            found(&b),
            Some(PearpKey::new(Variable::Pe(PearpField::MaxTemp)).unwrap())
        );
        for n in 0..b.len() {
            assert_eq!(found(&b[..n]), None);
        }
        b[160] = 0;
        assert_eq!(found(&b), None);
    }

    #[test]
    fn range_hint_skips_neighbours_extrema_and_invalid_headers() {
        let wanted = Record::Data(Variable::Temperature, Field::Member(23));
        let t = header(23);
        for n in 0..t.len() {
            assert!(pearp_record(&t[..n], wanted).is_none());
        }
        let mut sample = header(22);
        for (pos, wrong) in [
            (6, 1),
            (7, 1),
            (8, 255),
            (16, 255),
            (22, 7),
            (109, 255),
            (112, 36),
            (113, 3),
            (117, 11),
            (118, 1),
            (119, 6),
            (131, 100),
            (132, 1),
            (136, 10),
            (145, 34),
        ] {
            let mut bad = t.clone();
            bad[pos] = wrong;
            assert!(pearp_record(&bad, wanted).is_none());
            sample.extend(bad);
        }
        let start = sample.len();
        sample.extend(t);
        assert_eq!(pearp_record(&sample, wanted), Some(start..start + 783000));
        assert!(pearp_record(&sample, Record::Data(Variable::Temperature, Field::Mean)).is_none());
    }
}
