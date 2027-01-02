//! Public Météo-France PE-ARPEGE GLOB025. Each lead is a single unindexed
//! GRIB2 object. Never mix byte ranges from different versions of that object.
use super::{
    download::{Cancel, Download, FileCache},
    parameters::{PearpField::*, Variable, Variable::*},
    sources::Field,
    statistics::{Accumulator, Values},
    Model::Pearp,
};
use crate::grib::ensemble_grid::{PearpKey, PEARP_HEADER};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use sharpmod_weather::model_http::{Error, ModelClient, ObjectIdentity};
use std::{cell::Cell, ops::Range, sync::Arc};

pub(super) mod batch;
pub(crate) mod fields;
pub(super) mod index;
pub(super) mod phase;
pub(super) mod products;
pub(super) mod style;

const CHUNK: usize = 12 << 20;
const MEMBERS: usize = Pearp.members();
// Bound the search separately for each required field, including all members.
const MAX_TRANSFER: u64 = 384 << 20;

pub(super) struct Archive<'a> {
    url: String,
    identity: ObjectIdentity,
    index: Arc<index::Index>,
    timeout: f64,
    hour: u32,
    transferred: Cell<u64>,
    retried: Cell<bool>,
    stop: &'a Cancel<'a>,
}

fn records(var: &Variable) -> &[Variable] {
    match *var {
        Pe(Phase) => &[
            Pe(ConvRain),
            Pe(ConvSnow),
            Pe(LargeRain),
            Pe(LargeSnow),
            Pe(Phase),
        ],
        Precipitation => &[Pe(ConvRain), Pe(ConvSnow), Pe(LargeRain), Pe(LargeSnow)],
        Gust => &[Pe(GustEast(1)), Pe(GustNorth(1))],
        Pe(Gust3) => &[Pe(GustEast(3)), Pe(GustNorth(3))],
        _ => std::slice::from_ref(var),
    }
}

impl Download<'_> {
    pub(super) async fn pearp_archive(&self) -> Result<Archive<'_>, Error> {
        self.archive_at(self.selection).await
    }
    async fn archive_at(&self, selection: super::Selection) -> Result<Archive<'_>, Error> {
        let url = selection.url(Field::Mean)?;
        let identity = ModelClient::shared()
            .identity(&url, self.timeout, self.stop)
            .await?
            .ok_or_else(|| Error::Invalid("PEARP source has no stable version".into()))?;
        Ok(Archive {
            index: index::Index::get(&url, &identity),
            url,
            identity,
            timeout: self.timeout,
            stop: self.stop,
            hour: selection.hour,
            transferred: Cell::new(0),
            retried: Cell::new(false),
        })
    }

    pub(super) async fn pearp_fields(
        &self,
        files: &Arc<FileCache>,
        var: Variable,
        field: Field,
        archive: &Archive<'_>,
        prior: Option<&Archive<'_>>,
        parallel: usize,
    ) -> Result<Vec<(Variable, Values)>, Error> {
        let quantities = match var {
            Precipitation => records(&var),
            Pe(Phase) => &phase::BANDS,
            _ => std::slice::from_ref(&var),
        };
        let mut stats: Vec<_> = quantities
            .iter()
            .map(|&v| Accumulator::new(Pearp, field, v))
            .collect();
        let mut push = |id, bytes: &[u8], earlier: Option<&[u8]>| -> Result<(), Error> {
            if var == Pe(Phase) {
                return self.push_phase(id, bytes, earlier, &mut stats);
            }
            if matches!(var, Gust | Pe(Gust3)) {
                // Take the magnitude per member so opposite gusts cannot cancel.
                let pair = records(&var);
                let (grid, mut east) = self.member_grid(id, pair[0], bytes)?;
                let (other, north) = self.member_grid(id, pair[1], bytes)?;
                if grid != other {
                    return Err(Error::Invalid("Inconsistent PEARP gust grids".into()));
                }
                for (u, v) in east.iter_mut().zip(north) {
                    *u = u.hypot(v);
                }
                stats[0].push(grid, id, &east)?;
            } else {
                for (acc, &v) in stats.iter_mut().zip(quantities) {
                    let (grid, values) = self.member_grid(id, v, bytes)?;
                    acc.push(grid, id, &values)?;
                }
            }
            Ok(())
        };
        let file_key = |id| {
            (
                self.selection,
                Field::Member(id),
                Some((var, archive.identity.clone())),
            )
        };
        let fetch = |id| async move {
            let (bytes, earlier) = tokio::try_join!(archive.packet(id, var), async {
                if let Some(previous) = prior {
                    previous.packet(id, Precipitation).await.map(Some)
                } else {
                    Ok(None)
                }
            })?;
            Ok::<_, Error>((id, bytes, earlier))
        };
        if let Field::Member(id) = field {
            let ticket = files.reserve(Some(file_key(id)));
            if ticket.leader {
                let (_, bytes, earlier) = fetch(id).await?;
                push(id, &bytes, earlier.as_deref())?;
                let size = bytes.len();
                ticket.complete(Ok(bytes), size);
            } else {
                let bytes = ticket
                    .wait(self.stop)
                    .map_err(super::download::wait_error)?;
                let earlier = if let Some(archive) = prior {
                    Some(archive.packet(id, Precipitation).await?)
                } else {
                    None
                };
                push(id, &bytes, earlier.as_deref())?;
            }
        } else {
            // Anchor the two ends and a sparse set of interior members before
            // interpolation. The control has a separate record order.
            let last = (MEMBERS - 1) as u8;
            let (anchors, interior): (Vec<_>, Vec<_>) = (2..last).partition(|id| id % 4 == 0);
            let ids = [0, 1, last].into_iter().chain(anchors).chain(interior);
            let mut pending = stream::iter(ids)
                .map(fetch)
                .buffered(parallel.clamp(4, if prior.is_some() { 6 } else { 10 }));
            while let Some((id, bytes, earlier)) = pending.try_next().await? {
                push(id, &bytes, earlier.as_deref())?;
                let ticket = files.reserve(Some(file_key(id)));
                if ticket.leader {
                    let size = bytes.len();
                    ticket.complete(Ok(bytes), size);
                }
            }
            #[cfg(test)]
            eprintln!(
                "PEARP {var:?}: {} of {} bytes requested",
                archive.transferred.get(),
                archive.identity.length
            );
        }
        quantities
            .iter()
            .copied()
            .zip(stats)
            .map(|(v, acc)| Ok((v, acc.finish()?)))
            .collect()
    }
}

fn member_window(length: u64, id: u8) -> Result<Range<u64>, Error> {
    let average = length / MEMBERS as u64;
    if id as usize >= MEMBERS || average == 0 || average > 144 << 20 {
        return Err(Error::Budget);
    }
    let pad = average / 6;
    let member = u64::from(id);
    let start = (average * member).saturating_sub(pad);
    let end = (average * (member + 1) + pad).min(length);
    Ok(start..end)
}

impl Archive<'_> {
    async fn fetch(&self, range: Range<u64>, fields: usize) -> Result<Vec<u8>, Error> {
        // The HTTP client retries before the headers, but an interrupted
        // response body still fails. Replay only that range on the same
        // ETag, charging both requests to the field's byte budget.
        loop {
            let total = self.transferred.get() + (range.end - range.start);
            if total > MAX_TRANSFER * fields as u64 {
                return Err(Error::Budget);
            }
            self.transferred.set(total);
            let result = ModelClient::shared()
                .fetch_version(
                    &self.url,
                    self.timeout,
                    CHUNK,
                    Some((range.start, range.end - 1)),
                    Some(&self.identity),
                    self.stop,
                )
                .await;
            match result {
                Err(Error::Offline(_)) if !self.retried.replace(true) => continue,
                other => return other,
            }
        }
    }

    pub(super) async fn column(&self, id: u8) -> Result<(Vec<u8>, bool, bool), Error> {
        let window = member_window(self.identity.length, id)?;
        let mut bytes = Vec::with_capacity((window.end - window.start) as usize);
        let mut pieces = stream::iter(window.clone().step_by(CHUNK))
            .map(|start| self.fetch(start..(start + CHUNK as u64).min(window.end), 1))
            .buffered(3);
        while let Some(piece) = pieces.try_next().await? {
            bytes.extend_from_slice(&piece);
        }
        Ok((bytes, window.start == 0, window.end == self.identity.length))
    }

    pub(super) async fn packet(&self, id: u8, var: Variable) -> Result<Vec<u8>, Error> {
        let window = member_window(self.identity.length, id)?;
        let mut data = Vec::new();
        let variables = records(&var);
        // Keep the current probe long enough to reuse adjacent records, e.g.
        // accumulated convective rain and snow often arrive in a single GET.
        let mut last: Option<(u64, Vec<u8>)> = None;
        for &v in variables {
            let key = PearpKey::new(v).map_err(|e| Error::Invalid(e.to_string()))?;
            let length = self.identity.length;
            let mut span = self.index.span(key, id);
            if span.is_none() {
                let hint = self.index.estimate(key, v, length, id, self.hour);
                for probe in search_ranges(window.clone(), hint) {
                    let bytes = self.fetch(probe.clone(), variables.len()).await?;
                    self.index.observe(self.hour, probe.start, &bytes, length);
                    span = self.index.span(key, id);
                    if span.is_some() {
                        last = Some((probe.start, bytes));
                        break;
                    }
                }
            }
            let Some(span) = span else {
                return Err(Error::Invalid(format!(
                    "Missing PEARP {v:?} for member {id:02}"
                )));
            };
            let mut start = span.start;
            if let Some((offset, probe)) = &last {
                let end = span.end.min(*offset + probe.len() as u64);
                if start >= *offset && start < end {
                    data.extend_from_slice(
                        &probe[(start - *offset) as usize..(end - *offset) as usize],
                    );
                    start = end;
                }
            }
            if start < span.end {
                data.extend_from_slice(&self.fetch(start..span.end, variables.len()).await?);
            }
        }
        Ok(data)
    }
}

fn search_ranges(window: Range<u64>, hint: u64) -> Vec<Range<u64>> {
    // Overlap just the headers. The body, when truncated, is completed by a
    // single exact range request. Stop at the sounding reader's member bounds.
    const HEADER: u64 = PEARP_HEADER as u64;
    let focus = hint.clamp(window.start, window.end);
    let mut left = focus.saturating_sub(1 << 20).max(window.start);
    let mut right = (focus + (2 << 20)).min(window.end);
    let mut ranges = Vec::with_capacity(20);
    ranges.push(left..right);
    let mut step = 5 << 19;
    while left > window.start || right < window.end {
        if right < window.end {
            let end = (right + step).min(window.end);
            ranges.push(right.saturating_sub(HEADER).max(window.start)..end);
            right = end;
        }
        if left > window.start {
            let start = left.saturating_sub(step).max(window.start);
            ranges.push(start..(left + HEADER).min(window.end));
            left = start;
        }
        step = (step * 2).min(CHUNK as u64 - HEADER);
    }
    ranges
}

#[cfg(test)]
mod tests;
