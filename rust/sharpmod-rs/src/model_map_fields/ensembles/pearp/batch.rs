//! PEARP uses a versioned object per lead. Share both the version lookup and
//! the bounded index across the components of a map, including prior totals.
use super::super::{
    download::{wait_error, FieldCache, FileCache},
    parameters::Product,
    projection, Selection,
};
use super::*;
use numpy::ndarray::Array2;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct Revision(pub ObjectIdentity, pub Option<ObjectIdentity>);

impl Archive<'_> {
    fn for_field<'a>(&self, stop: &'a Cancel<'a>) -> Archive<'a> {
        Archive {
            url: self.url.clone(),
            identity: self.identity.clone(),
            index: self.index.clone(),
            transferred: Cell::new(0),
            retried: Cell::new(false),
            timeout: self.timeout,
            hour: self.hour,
            stop,
        }
    }
}

impl Download<'_> {
    pub(in super::super) async fn pearp_map(
        &self,
        fields: &Arc<FieldCache>,
        files: &Arc<FileCache>,
        product: Product,
        field: Field,
        size: (usize, usize),
    ) -> Result<HashMap<Variable, Array2<f32>>, Error> {
        let source = if field == Field::Spread {
            Field::Mean
        } else {
            field
        };
        let selection = self.selection;
        let phase = product.inputs[0] == Pe(Phase);
        let interval = if phase { 3 } else { product.window() };
        let (now, earlier) = tokio::try_join!(self.pearp_archive(), async {
            if interval == 0 || selection.hour == interval {
                return Ok(None);
            }
            let prior = Selection {
                hour: selection.hour - interval,
                ..selection
            };
            Ok(Some(self.archive_at(prior).await?))
        })?;
        let mut requests = Vec::new();
        let mut reserve = |var, archive: &Archive<'_>| {
            let sel = Selection {
                hour: archive.hour,
                ..selection
            };
            let before = if var == Pe(Phase) {
                earlier.as_ref().map(|a| a.identity.clone())
            } else {
                None
            };
            let revision = Revision(archive.identity.clone(), before);
            requests.push((
                var,
                sel,
                fields.reserve(Some((sel, source, var, Some(revision)))),
            ));
        };
        for var in product.components(Pearp) {
            reserve(var, &now);
            if var == Precipitation {
                if let Some(prior) = &earlier {
                    reserve(var, prior);
                }
            }
        }
        // Wait for followers only after all our producer tickets are fulfilled.
        // Otherwise concurrent height/wind and lapse-rate requests can deadlock.
        let leaders = requests.iter().filter(|(_, _, t)| t.leader).count();
        let limit = if matches!(source, Field::Member(_)) {
            4
        } else {
            3
        };
        let parallel = 14 / limit.min(leaders).max(1);
        stream::iter(requests.iter().filter(|(_, _, t)| t.leader))
            .map(|&(var, sel, ref ticket)| {
                let archive = if sel == selection {
                    &now
                } else {
                    earlier.as_ref().unwrap()
                };
                let earlier = earlier.as_ref();
                async move {
                    let stop = || Ok((self.stop)()? && !ticket.shared());
                    let d = Download {
                        selection: sel,
                        stop: &stop,
                        ..*self
                    };
                    let archive = archive.for_field(&stop);
                    let prior = earlier
                        .filter(|_| var == Pe(Phase))
                        .map(|a| a.for_field(&stop));
                    let result = d
                        .pearp_fields(files, var, source, &archive, prior.as_ref(), parallel)
                        .await;
                    match result {
                        Ok(data) => {
                            let bytes = data
                                .iter()
                                .map(|(_, v)| {
                                    v.values.len() + v.spread.as_ref().map_or(0, Vec::len)
                                })
                                .sum::<usize>()
                                * size_of::<f32>();
                            ticket.complete(Ok(data), bytes);
                            Ok(())
                        }
                        Err(error) => {
                            if error != Error::Cancelled {
                                ticket.complete(Err(format!("{error:?}")), 0);
                            }
                            Err(error)
                        }
                    }
                }
            })
            .buffer_unordered(limit)
            .try_collect::<Vec<_>>()
            .await?;

        let mut frames = HashMap::new();
        for (var, sel, ticket) in &requests {
            if *sel != selection {
                continue;
            }
            let data = ticket.wait(self.stop).map_err(wait_error)?;
            let prior = if *var == Precipitation {
                requests
                    .iter()
                    .find(|(_, s, _)| *s != selection)
                    .map(|(_, _, prev)| prev.wait(self.stop).map_err(wait_error))
                    .transpose()?
            } else {
                None
            };
            for (component, values) in data.iter() {
                let delta;
                let input = if field == Field::Spread {
                    values.spread.as_ref().expect("PEARP temperature spread")
                } else if let Some(before) = &prior {
                    let (_, a) = before
                        .iter()
                        .find(|(v, _)| v == component)
                        .filter(|(_, b)| {
                            b.grid == values.grid && b.values.len() == values.values.len()
                        })
                        .ok_or_else(|| {
                            Error::Invalid("Incompatible PEARP accumulation grids".into())
                        })?;
                    delta = values
                        .values
                        .iter()
                        .zip(&a.values)
                        .map(|(&end, &start)| change(end, start))
                        .collect::<Vec<_>>();
                    &delta
                } else {
                    &values.values
                };
                let sampling = if matches!(component, Pe(PhaseType(_))) {
                    projection::Sampling::Nearest
                } else {
                    projection::Sampling::Linear
                };
                frames.insert(
                    *component,
                    projection::reproject(values.grid, input, sampling, size, Pearp.domain().1)?,
                );
            }
        }
        Ok(frames)
    }
}

pub(super) fn change(end: f32, start: f32) -> f32 {
    // Independent GRIB packing can cause tiny decreases in dry cells.
    let delta = end - start;
    if delta.is_finite() {
        delta.max(0.)
    } else {
        f32::NAN
    }
}
