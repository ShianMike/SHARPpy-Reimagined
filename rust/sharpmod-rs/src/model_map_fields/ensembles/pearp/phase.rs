//! PEARP precipitation codes describe an interval. Apply the masks on each
//! native member grid before averaging rates or interpolating the raster.
use super::super::Selection;
use super::*;
use crate::grib::ensemble_grid::{Grid, Record};

pub(super) const BANDS: [Variable; 4] = [
    Pe(PhaseRate(0)),
    Pe(PhaseRate(1)),
    Pe(PhaseRate(2)),
    Pe(PhaseRate(3)),
];

// Météo-France, Correspondances_type_precip_ARPEGE_AROME.csv
// https://www.data.gouv.fr/api/1/datasets/r/5e0dc6fd-0991-46e3-8fdf-fe1e4485dae1
pub(super) const TYPES: [(u8, &str); 17] = [
    (0, "#000000"),
    (1, "#20b461"),
    (3, "#eb2c45"),
    (5, "#4e97fa"),
    (6, "#2042cc"),
    (7, "#067877"),
    (8, "#9748ca"),
    (9, "#ffda14"),
    (10, "#ef8019"),
    (11, "#74da65"),
    (12, "#ff928c"),
    (193, "#242b84"),
    (201, "#a7dbad"),
    (205, "#fa92d3"),
    (206, "#dd34b8"),
    (207, "#24d8ca"),
    (213, "#b75894"),
];

// Packing yields e.g. 0.9992 for rain and 192.9984 for wet snow. Reject
// out-of-table and non-integral values beyond rounding noise.
fn code(value: f32) -> Option<u8> {
    let n = value.round();
    ((0.0..=254.).contains(&n) && (value - n).abs() <= 0.01).then_some(n as u8)
}

pub(in super::super) fn category(value: f32) -> Option<usize> {
    let n = code(value)?;
    TYPES.binary_search_by_key(&n, |&(id, _)| id).ok()
}

/// A categorical field has a mode, not an arithmetic mean. Require the
/// same complete set of members as continuous products and mask ties.
#[derive(Clone, Default)]
pub(in super::super) struct Votes([u8; TYPES.len()]);
impl Votes {
    pub(in super::super) fn add(&mut self, value: f32) {
        if let Some(slot) = category(value) {
            self.0[slot] += 1;
        }
    }
    pub(in super::super) fn result(&self) -> f32 {
        if usize::from(self.0.iter().sum::<u8>()) != MEMBERS {
            return f32::NAN;
        }
        let max = *self.0.iter().max().unwrap();
        let mut winners = self.0.iter().enumerate().filter(|&(_, v)| *v == max);
        let winner = winners.next().unwrap().0;
        if winners.next().is_some() {
            f32::NAN
        } else {
            f32::from(TYPES[winner].0)
        }
    }
}

fn band(value: f32) -> Option<usize> {
    match code(value)? {
        1 | 11 | 201 => Some(0),
        5 | 6 | 193 | 205 | 206 | 213 => Some(1),
        3 | 12 => Some(2),
        8 => Some(3),
        // Mixed rain/snow, graupel and hail have their own native map.
        _ => None,
    }
}

impl Download<'_> {
    pub(super) fn member_grid(
        &self,
        id: u8,
        var: Variable,
        bytes: &[u8],
    ) -> Result<(Grid, Vec<f32>), Error> {
        let data = self.grib(bytes, Record::Data(var, Field::Member(id)))?;
        Ok((
            data.grid,
            data.members.into_iter().next().expect("decoded member").1,
        ))
    }

    pub(super) fn push_phase(
        &self,
        id: u8,
        bytes: &[u8],
        earlier: Option<&[u8]>,
        stats: &mut [Accumulator],
    ) -> Result<(), Error> {
        let (grid, codes) = self.member_grid(id, Pe(Phase), bytes)?;
        let mut amount = vec![0.; codes.len()];
        let data = |d: &Download<'_>, var, packet| -> Result<Vec<f32>, Error> {
            let (other, v) = d.member_grid(id, var, packet)?;
            if other != grid {
                return Err(Error::Invalid(
                    "Inconsistent PEARP precipitation grids".into(),
                ));
            }
            Ok(v)
        };
        for &var in records(&Precipitation) {
            let end = data(self, var, bytes)?;
            let start = if let Some(packet) = earlier {
                let previous = Selection {
                    hour: self.selection.hour - 3,
                    ..self.selection
                };
                Some(data(
                    &Download {
                        selection: previous,
                        ..*self
                    },
                    var,
                    packet,
                )?)
            } else {
                None
            };
            for (i, (v, total)) in end.into_iter().zip(&mut amount).enumerate() {
                let before = start.as_ref().map_or(0., |s| s[i]);
                *total += if var.valid(v) && var.valid(before) {
                    batch::change(v, before)
                } else {
                    f32::NAN
                };
            }
        }
        let codes: Vec<_> = codes.into_iter().map(band).collect();
        let mut values = vec![0.; amount.len()];
        for (i, acc) in stats.iter_mut().enumerate() {
            for ((v, &code), &mm) in values.iter_mut().zip(&codes).zip(&amount) {
                *v = if !mm.is_finite() {
                    f32::NAN
                } else if code == Some(i) {
                    mm / 3.
                } else {
                    0.
                };
            }
            acc.push(grid, id, &values)?;
        }
        Ok(())
    }
}

#[test]
fn reads_packed_french_codes_without_turning_mixed_precip_into_sleet() {
    for code in [0., 7., 9., 10., 207.0011, 255., 1.4, f32::NAN] {
        assert_eq!(band(code), None);
    }
    for (code, expected) in [
        (0.9992, 0),
        (11.0016, 0),
        (200.9989, 0),
        (4.9995, 1),
        (5.9987, 1),
        (192.9984, 1),
        (204.9992, 1),
        (205.9984, 1),
        (212.9998, 1),
        (3.0011, 2),
        (12.0008, 2),
        (8.0005, 3),
    ] {
        assert_eq!(band(code), Some(expected));
    }
}

#[test]
fn ties_missing_members_and_unknown_codes_are_masked() {
    let mut v = Votes::default();
    for _ in 0..17 {
        v.add(0.9992);
        v.add(193.);
    }
    assert!(v.result().is_nan());
    v.add(194.);
    assert!(v.result().is_nan());
    let mut tie = v.clone();
    tie.add(6.);
    assert!(tie.result().is_nan());
    v.add(192.9984);
    assert_eq!(v.result(), 193.);
}
