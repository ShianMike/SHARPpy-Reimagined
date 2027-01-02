//! Adjacent live minutes often select the same immutable NOAA object. Recheck
//! the listing each minute, but reuse its rendering until a new scan arrives.
use super::{Bounds, SatelliteFrame};
use std::{collections::VecDeque, sync::Mutex};

const MAX_ENTRIES: usize = 4;
const MAX_BYTES: usize = 16 * 1024 * 1024;
static RECENT: Mutex<VecDeque<SatelliteFrame>> = Mutex::new(VecDeque::new());

fn matches(frame: &SatelliteFrame, url: &str, bounds: Bounds, channel: &str) -> bool {
    frame.source_url == url
        && frame.product == channel
        && frame.bounds.west == bounds.west
        && frame.bounds.east == bounds.east
        && frame.bounds.north == bounds.north
        && frame.bounds.south == bounds.south
}

pub(super) fn find(url: &str, bounds: Bounds, channel: &str) -> Option<SatelliteFrame> {
    RECENT
        .lock()
        .ok()?
        .iter()
        .find(|frame| matches(frame, url, bounds, channel))
        .cloned()
}

pub(super) fn remember(frame: &SatelliteFrame) {
    if frame.png_bytes.len() > MAX_BYTES {
        return;
    }
    let Ok(mut recent) = RECENT.lock() else {
        return;
    };
    recent.retain(|old| !matches(old, &frame.source_url, frame.bounds, &frame.product));
    let mut bytes = recent
        .iter()
        .map(|scan| scan.png_bytes.len())
        .sum::<usize>()
        + frame.png_bytes.len();
    while recent.len() >= MAX_ENTRIES || bytes > MAX_BYTES {
        bytes -= recent.pop_front().expect("cache not empty").png_bytes.len();
    }
    recent.push_back(frame.clone());
}
