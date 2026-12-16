//! Connected display paths for pressure, thickness and height contours.

use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher, RandomState};

use crate::contours::Segment;

#[derive(Clone, Copy)]
struct FastBuildHasher {
    seed: u64,
}

impl FastBuildHasher {
    fn new() -> Self {
        Self {
            seed: RandomState::new().hash_one(0u64),
        }
    }
}

struct FastHasher {
    hash: u64,
}

impl FastHasher {
    #[inline]
    fn mix(&mut self, value: u64) {
        self.hash = (self.hash.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks_exact(8) {
            self.mix(u64::from_ne_bytes(chunk.try_into().unwrap()));
        }
        let rem = bytes.chunks_exact(8).remainder();
        if !rem.is_empty() {
            let mut tail = 0u64;
            for (i, &b) in rem.iter().enumerate() {
                tail |= u64::from(b) << (i * 8);
            }
            self.mix(tail);
        }
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.mix(u64::from(i));
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.mix(i);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.mix(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }
}

impl BuildHasher for FastBuildHasher {
    type Hasher = FastHasher;

    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        FastHasher { hash: self.seed }
    }
}

const PARALLEL_CURVES_MIN_SEGMENTS: usize = 2_048;

type Point = [f64; 2];

// The input points are in the original grid. A row-major index identifies
// both sample intervals. Keep exact vertices distinct from crossings whose
// fraction rounds to zero or one, even at the end of a row.
fn point_key(point: Point, width: usize) -> (usize, u32, u32) {
    let [(col, fx), (row, fy)] = point.map(|coordinate| {
        let sample = coordinate.floor();
        let fraction = coordinate - sample;
        let tick = if fraction == 0.0 {
            0
        } else {
            1 + (fraction * 1e9).round() as u32
        };
        (sample as usize, tick)
    });
    (row * width + col, fx, fy)
}

struct Node {
    point: Point,
    degree: usize,
    incident: [usize; 2],
}

impl Node {
    fn attach(&mut self, edge: usize) {
        // Only degree-two nodes need adjacency to continue a path.
        if self.degree < 2 {
            self.incident[self.degree] = edge;
        }
        self.degree += 1;
    }
}

struct Trace {
    level: f64,
    points: Vec<Point>,
    ring: bool,
}

struct Curve {
    controls: [Point; 3],
    steps: usize,
}

impl Curve {
    fn point(&self, t: f64) -> Point {
        let [start, corner, end] = self.controls;
        let u = 1.0 - t;
        [0, 1].map(|axis| u * u * start[axis] + 2.0 * u * t * corner[axis] + t * t * end[axis])
    }
}

/// Connect and round display contours in their original sample-grid coordinates.
///
/// Input is the validated output of the display contour extractor (at most
/// 100,000 segments), with its original grid. The result has at most two vertices
/// per input segment, including repeated closing vertices. A corner remains
/// intact when it cannot be rounded within this budget or over finite samples.
/// Heights, widths, coordinates and levels stay in their original units.
pub(crate) fn smooth_paths(
    segments: &[(f64, Segment)],
    values: &[f64],
    height: usize,
    width: usize,
) -> Vec<(f64, Vec<[f64; 2]>)> {
    let mut nodes = Vec::with_capacity(segments.len());
    let mut edges: Vec<(f64, [usize; 2])> = Vec::with_capacity(segments.len());
    {
        let hasher = FastBuildHasher::new();
        let mut by_position = HashMap::with_capacity_and_hasher(segments.len(), hasher);
        let mut joins = HashSet::with_hasher(hasher);
        for &(level, (a, b)) in segments {
            let level_key = if level == 0.0 { 0 } else { level.to_bits() };
            let [a, b] = [[a.0, a.1], [b.0, b.1]].map(|point| {
                let key = (level_key, point_key(point, width));
                *by_position.entry(key).or_insert_with(|| {
                    let index = nodes.len();
                    nodes.push(Node {
                        point,
                        degree: 0,
                        incident: [0; 2],
                    });
                    index
                })
            });
            // Exact-level extrema can produce zero-length or duplicate segments.
            if a == b {
                continue;
            }
            // An edge introducing a node stays in that node's first incident
            // slot, even if it becomes a junction. Only edges joining two
            // already connected nodes need a separate duplicate check.
            if nodes[a].degree > 0 && nodes[b].degree > 0 {
                let first_a = edges[nodes[a].incident[0]].1;
                let first_b = edges[nodes[b].incident[0]].1;
                if first_a.contains(&b)
                    || first_b.contains(&a)
                    || !joins.insert((a.min(b), a.max(b)))
                {
                    continue;
                }
            }
            nodes[a].attach(edges.len());
            nodes[b].attach(edges.len());
            edges.push((level, [a, b]));
        }
    }

    let mut traces = Vec::new();
    let mut visited = vec![false; edges.len()];
    // Start with open paths and junctions; remaining components are rings.
    for open_only in [true, false] {
        for (index, &(level, [a, b])) in edges.iter().enumerate() {
            if visited[index] {
                continue;
            }
            let start = if nodes[a].degree != 2 {
                a
            } else if nodes[b].degree != 2 {
                b
            } else if open_only {
                continue;
            } else {
                a
            };
            let mut points = vec![nodes[start].point];
            let (mut node, mut edge) = (start, index);
            while !visited[edge] {
                visited[edge] = true;
                let [a, b] = edges[edge].1;
                node = if node == a { b } else { a };
                let next = &nodes[node];
                points.push(next.point);
                if next.degree != 2 {
                    break;
                }
                edge = if next.incident[0] == edge {
                    next.incident[1]
                } else {
                    next.incident[0]
                };
            }
            remove_collinear(&mut points);
            traces.push(Trace {
                level,
                points,
                // A path that returns to a junction still pins its endpoints.
                ring: node == start && nodes[start].degree == 2,
            });
        }
    }

    let compute_trace_curves = |trace: &Trace| -> (Vec<(usize, Curve)>, usize) {
        let Trace { points, ring, .. } = trace;
        let last = points.len() - 1;
        let mut trace_requested = 0usize;
        let trace_curves: Vec<_> = (usize::from(!ring)..last)
            .filter_map(|index| {
                let previous = if index == 0 { last - 1 } else { index - 1 };
                let curve = round_corner(
                    points[previous],
                    points[index],
                    points[index + 1],
                    values,
                    height,
                    width,
                )?;
                trace_requested += curve.steps;
                Some((index, curve))
            })
            .collect();
        (trace_curves, trace_requested)
    };
    let (curves, requested): (Vec<Vec<_>>, usize) =
        if segments.len() >= PARALLEL_CURVES_MIN_SEGMENTS && traces.len() >= 4 {
            let pairs: Vec<_> = traces.par_iter().map(compute_trace_curves).collect();
            let mut total_requested = 0usize;
            let mut all_curves = Vec::with_capacity(pairs.len());
            for (c, req) in pairs {
                total_requested += req;
                all_curves.push(c);
            }
            (all_curves, total_requested)
        } else {
            let mut total_requested = 0usize;
            let mut all_curves = Vec::with_capacity(traces.len());
            for trace in &traces {
                let (c, req) = compute_trace_curves(trace);
                total_requested += req;
                all_curves.push(c);
            }
            (all_curves, total_requested)
        };
    // A trace of E edges uses at most E+1 vertices. Keep every original path
    // within the existing wire budget and share the spare points among bends.
    let base_points = traces.iter().map(|trace| trace.points.len()).sum::<usize>();
    let extras = (2 * segments.len() - base_points).min(requested) as u64;
    let requested = requested as u64;
    let mut balance = requested / 2;
    let mut trace_balances = Vec::with_capacity(traces.len());
    for trace_curves in &curves {
        trace_balances.push(balance);
        if extras > 0 && requested > 0 && !trace_curves.is_empty() {
            for (_, curve) in trace_curves {
                balance = (balance + curve.steps as u64 * extras) % requested;
            }
        }
    }
    let build_trace = |(trace, (curves, mut balance)): (Trace, (Vec<(usize, Curve)>, u64))| {
        let Trace {
            level,
            points,
            ring,
        } = trace;
        if curves.is_empty() || extras == 0 {
            return (level, points);
        }
        let est_extra: usize = curves.iter().map(|(_, c)| c.steps).sum();
        let mut rounded = Vec::with_capacity(points.len() + est_extra.min(extras as usize));
        let mut start = 0;
        for (index, curve) in curves {
            balance += curve.steps as u64 * extras;
            let steps = (balance / requested) as usize;
            balance %= requested;
            rounded.extend_from_slice(&points[start..index]);
            if steps == 0 {
                rounded.push(points[index]);
            } else {
                rounded.extend((0..=steps).map(|step| curve.point(step as f64 / steps as f64)));
            }
            start = index + 1;
        }
        rounded.extend_from_slice(&points[start..points.len() - usize::from(ring)]);
        if ring {
            rounded.push(rounded[0]);
        }
        (level, rounded)
    };
    if segments.len() >= PARALLEL_CURVES_MIN_SEGMENTS && traces.len() >= 4 {
        traces
            .into_par_iter()
            .zip(curves.into_par_iter().zip(trace_balances.into_par_iter()))
            .map(build_trace)
            .collect()
    } else {
        traces
            .into_iter()
            .zip(curves.into_iter().zip(trace_balances))
            .map(build_trace)
            .collect()
    }
}

fn remove_collinear(points: &mut Vec<Point>) {
    let mut previous = points[0];
    let mut write = 1;
    let last = points.len() - 1;
    for i in 1..last {
        let current = points[i];
        let next = points[i + 1];
        let (dx, dy) = (current[0] - previous[0], current[1] - previous[1]);
        let (ex, ey) = (next[0] - current[0], next[1] - current[1]);
        // Only remove a point on a straight continuation, never a reversal.
        if dx * ey != dy * ex || dx * ex + dy * ey <= 0.0 {
            points[write] = current;
            write += 1;
        }
        previous = current;
    }
    points[write] = points[last];
    points.truncate(write + 1);
}

fn round_corner(
    a: Point,
    corner: Point,
    b: Point,
    values: &[f64],
    height: usize,
    width: usize,
) -> Option<Curve> {
    let (dx, dy) = (a[0] - corner[0], a[1] - corner[1]);
    let (ex, ey) = (b[0] - corner[0], b[1] - corner[1]);
    let (incoming, outgoing) = (dx.hypot(dy), ex.hypot(ey));
    if (dx * ey - dy * ex).abs() <= 1e-8 * incoming * outgoing {
        return None;
    }
    // Use equal cuts to bisect the bend. Even along an enlarged extraction
    // cell's edge, rounding stays within half an original sample of the corner.
    let cut = (0.45 * incoming.min(outgoing)).min(0.5);
    // The largest deviation of the quadratic from the bevel is at its midpoint.
    // Leave near-straight joins alone and spend vertices on the visible bends.
    let deviation =
        cut * (dx / incoming + ex / outgoing).hypot(dy / incoming + ey / outgoing) / 4.0;
    let steps = (deviation / 0.0125).sqrt().ceil() as usize;
    if steps <= 1 {
        return None;
    }
    let before = [
        corner[0] + dx * (cut / incoming),
        corner[1] + dy * (cut / incoming),
    ];
    let after = [
        corner[0] + ex * (cut / outgoing),
        corner[1] + ey * (cut / outgoing),
    ];
    if before == corner || after == corner || before == after {
        return None;
    }
    let left = before[0].min(after[0]).min(corner[0]).floor() as usize;
    let right = (before[0].max(after[0]).max(corner[0]).ceil() as usize).min(width - 1);
    let top = before[1].min(after[1]).min(corner[1]).floor() as usize;
    let bottom = (before[1].max(after[1]).max(corner[1]).ceil() as usize).min(height - 1);
    // Include all samples in cells touched by the cut's bounding footprint,
    // including those supporting the original corner. The cut limit keeps the
    // work per corner constant, independent of the grid's size.
    (top..=bottom)
        .all(|row| {
            values[row * width + left..=row * width + right]
                .iter()
                .all(|value| value.is_finite())
        })
        .then_some(Curve {
            controls: [before, corner, after],
            steps,
        })
}

#[cfg(test)]
mod tests;
