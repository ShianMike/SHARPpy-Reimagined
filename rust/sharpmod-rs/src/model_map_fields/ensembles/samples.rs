//! Optional offline verification against provider files for 2026-12-30 00Z F006.
use super::{sources::Field, *};
use crate::grib::ensemble_grid::{decode, Record};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "needs SHARPMOD_ENSEMBLE_SAMPLES and SHARPMOD_ECCODES_LIBRARY"]
fn ensemble_provider_files() {
    let dir = PathBuf::from(std::env::var_os("SHARPMOD_ENSEMBLE_SAMPLES").unwrap());
    let library = PathBuf::from(std::env::var_os("SHARPMOD_ECCODES_LIBRARY").unwrap());
    let run = OffsetDateTime::from_unix_timestamp(1798588800).unwrap();
    let mut errors = Vec::new();
    for m in ALL {
        let s = Selection {
            model: m,
            run,
            hour: 6,
        };
        let mut fields = match m {
            Gefs | Aigefs | Hgefs | Naefs => vec![
                (
                    "-avg",
                    Record::Data(super::parameters::Variable::Temperature, Field::Mean),
                ),
                (
                    "-spr",
                    Record::Data(super::parameters::Variable::Temperature, Field::Spread),
                ),
            ],
            Icon | IconEu | IconD2 => vec![
                ("-CLAT", Record::Latitude),
                ("-CLON", Record::Longitude),
                (
                    "",
                    Record::Data(super::parameters::Variable::Temperature, Field::Member(1)),
                ),
            ],
            Reps => vec![(
                "",
                Record::Data(super::parameters::Variable::Temperature, Field::Mean),
            )],
            Mogreps | MogrepsUk => {
                let grid = if m == Mogreps {
                    sharpmod_weather::mogreps::Grid::Global
                } else {
                    sharpmod_weather::mogreps::Grid::Uk
                };
                let data = fs::read(dir.join(format!("{}.nc", m.key()))).unwrap();
                let data = sharpmod_weather::mogreps::Forecast {
                    grid,
                    parameter: sharpmod_weather::mogreps::Parameter::Temperature,
                    reference_time: run.unix_timestamp(),
                    forecast_hour: 6,
                }
                .surface(data)
                .unwrap()
                .values;
                let (nx, ny, n) = grid.dimensions();
                assert_eq!(data.len(), nx * ny * n);
                assert!(data.iter().any(|v| (250.0..=310.0).contains(v)));
                continue;
            }
            Pearp => continue,
        };
        if matches!(m, Gefs | Aigefs) {
            fields.push((
                "-00",
                Record::Data(super::parameters::Variable::Temperature, Field::Member(0)),
            ));
        }
        for (suffix, record) in fields {
            let name = format!("{}{suffix}.grib2", m.key());
            let data = fs::read(dir.join(&name)).unwrap();
            match decode(&library, &data, s, record) {
                Ok(d) => {
                    assert_eq!(d.members.len(), if m == Reps { 21 } else { 1 });
                    let v = &d.members[0].1;
                    let min = v.iter().copied().fold(f32::INFINITY, f32::min);
                    let max = v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                    println!("{name} {min} to {max}");
                    assert!(min.is_finite() && max > min);
                    let wrong = Selection {
                        run: run + time::Duration::days(1),
                        ..s
                    };
                    assert!(decode(&library, &data, wrong, record).is_err());
                    if record == Record::Data(super::parameters::Variable::Temperature, Field::Mean)
                        && m.published_stats()
                    {
                        assert!(decode(
                            &library,
                            &data,
                            s,
                            Record::Data(super::parameters::Variable::Temperature, Field::Spread)
                        )
                        .is_err());
                    }
                }
                Err(e) => errors.push(format!("{name} {e}")),
            }
        }
    }
    assert!(errors.is_empty(), "{errors:?}");
}
