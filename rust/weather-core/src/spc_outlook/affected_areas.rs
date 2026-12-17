use super::OutlookArea;
use crate::place_names::conus_state_boundaries;
use i_overlay::core::{fill_rule::FillRule, overlay_rule::OverlayRule};
use i_overlay::float::single::SingleFloatOverlay;

// ANSI state codes stored on the bundled Census boundary rings.
const STATES: &[(u8, &str)] = &[
    (1, "Alabama"),
    (4, "Arizona"),
    (5, "Arkansas"),
    (6, "California"),
    (8, "Colorado"),
    (9, "Connecticut"),
    (10, "Delaware"),
    (11, "District of Columbia"),
    (12, "Florida"),
    (13, "Georgia"),
    (16, "Idaho"),
    (17, "Illinois"),
    (18, "Indiana"),
    (19, "Iowa"),
    (20, "Kansas"),
    (21, "Kentucky"),
    (22, "Louisiana"),
    (23, "Maine"),
    (24, "Maryland"),
    (25, "Massachusetts"),
    (26, "Michigan"),
    (27, "Minnesota"),
    (28, "Mississippi"),
    (29, "Missouri"),
    (30, "Montana"),
    (31, "Nebraska"),
    (32, "Nevada"),
    (33, "New Hampshire"),
    (34, "New Jersey"),
    (35, "New Mexico"),
    (36, "New York"),
    (37, "North Carolina"),
    (38, "North Dakota"),
    (39, "Ohio"),
    (40, "Oklahoma"),
    (41, "Oregon"),
    (42, "Pennsylvania"),
    (44, "Rhode Island"),
    (45, "South Carolina"),
    (46, "South Dakota"),
    (47, "Tennessee"),
    (48, "Texas"),
    (49, "Utah"),
    (50, "Vermont"),
    (51, "Virginia"),
    (53, "Washington"),
    (54, "West Virginia"),
    (55, "Wisconsin"),
    (56, "Wyoming"),
];

const CERT_MARGIN_SQ: f64 = 1.0e-5;

/// Certifies strict interior point membership away from all polygon edges for even-odd fill.
fn contains_strict_even_odd(contours: &[Vec<[f64; 2]>], [px, py]: [f64; 2]) -> bool {
    if !(-180.0..=180.0).contains(&px) || !(-90.0..=90.0).contains(&py) {
        return false;
    }
    let mut inside = false;
    for ring in contours {
        let len = ring.len();
        if len < 3 {
            continue;
        }
        let mut prev = ring[len - 1];
        for &curr in ring {
            let [ax, ay] = prev;
            let [bx, by] = curr;
            if !(-180.0..=180.0).contains(&ax)
                || !(-90.0..=90.0).contains(&ay)
                || !(-180.0..=180.0).contains(&bx)
                || !(-90.0..=90.0).contains(&by)
            {
                return false;
            }
            let dx = bx - ax;
            let dy = by - ay;
            let len_sq = dx * dx + dy * dy;
            if !len_sq.is_finite() {
                return false;
            }
            let t = if len_sq == 0.0 {
                0.0
            } else {
                (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0)
            };
            let cx = ax + t * dx;
            let cy = ay + t * dy;
            let dist_sq = (px - cx) * (px - cx) + (py - cy) * (py - cy);
            if !dist_sq.is_finite() || dist_sq < CERT_MARGIN_SQ {
                return false;
            }
            if (ay > py) != (by > py) {
                let x_intersect = ax + (py - ay) * dx / dy;
                if px < x_intersect {
                    inside = !inside;
                }
            }
            prev = curr;
        }
    }
    inside
}

pub(super) fn highest_risk_states(areas: &[OutlookArea]) -> Vec<&'static str> {
    let Some(rank) = areas
        .iter()
        .filter(|area| !area.hatch)
        .map(|area| area.rank)
        .max()
    else {
        return Vec::new();
    };
    let boundaries = conus_state_boundaries();
    let mut affected = [false; u8::MAX as usize + 1];
    const PROBES: [[f64; 2]; 5] = [
        [0.5, 0.5],
        [0.25, 0.25],
        [0.75, 0.75],
        [0.25, 0.75],
        [0.75, 0.25],
    ];

    for area in areas.iter().filter(|area| !area.hatch && area.rank == rank) {
        let [west, east, south, north] = area.bounds;
        for boundary in boundaries {
            let state = usize::from(boundary.state);
            let [left, right, bottom, top] = boundary.bounds;
            if affected[state] || east <= left || west >= right || north <= bottom || south >= top {
                continue;
            }
            let ix0 = west.max(left);
            let ix1 = east.min(right);
            let iy0 = south.max(bottom);
            let iy1 = north.min(top);
            let fx = ix1 - ix0;
            let fy = iy1 - iy0;
            let certified = PROBES.into_iter().any(|[ux, uy]| {
                let pt = [ix0 + fx * ux, iy0 + fy * uy];
                contains_strict_even_odd(&area.rings, pt)
                    && contains_strict_even_odd(std::slice::from_ref(&boundary.points), pt)
            });
            // Even-odd clipping preserves holes and excludes line-only border contact.
            affected[state] = certified
                || !area
                    .rings
                    .overlay(&boundary.points, OverlayRule::Intersect, FillRule::EvenOdd)
                    .is_empty();
        }
    }
    STATES
        .iter()
        .filter_map(|&(id, name)| affected[usize::from(id)].then_some(name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spc_outlook::bounds_of;

    fn rectangle([west, east, south, north]: [f64; 4]) -> Vec<[f64; 2]> {
        vec![[west, south], [east, south], [east, north], [west, north]]
    }

    fn risk(rank: i64, hatch: bool, rings: Vec<Vec<[f64; 2]>>) -> OutlookArea {
        OutlookArea {
            bounds: bounds_of(&rings).unwrap(),
            rings,
            stroke: "#000000".into(),
            fill: "#FFFFFF".into(),
            label: String::new(),
            description: String::new(),
            rank,
            hatch,
            hatch_level: u8::from(hatch),
        }
    }

    #[test]
    fn includes_all_top_rank_polygons_without_lower_risk_or_hatching() {
        let florida = rectangle([-82.3, -81.7, 27.4, 28.0]);
        let plains = rectangle([-100.0, -97.0, 33.0, 36.0]);
        let washington = rectangle([-122.0, -121.0, 46.0, 47.0]);
        let areas = [
            risk(1, false, vec![washington.clone()]),
            risk(2, false, vec![florida]),
            risk(2, false, vec![plains.clone()]),
            risk(2, false, vec![plains]),
            risk(10_000, true, vec![washington]),
        ];
        assert_eq!(
            highest_risk_states(&areas),
            ["Florida", "Oklahoma", "Texas"]
        );
    }

    #[test]
    fn respects_holes_and_offshore_outlooks() {
        // Delaware lies completely inside an SPC polygon hole.
        let delmarva = risk(
            3,
            false,
            vec![
                rectangle([-77.0, -74.0, 38.0, 40.0]),
                rectangle([-75.85, -75.0, 38.4, 39.86]),
            ],
        );
        let states = highest_risk_states(&[delmarva]);
        assert!(states.contains(&"Maryland"));
        assert!(!states.contains(&"Delaware"));

        let gulf = risk(0, false, vec![rectangle([-91.0, -89.0, 26.0, 27.0])]);
        assert!(highest_risk_states(&[gulf]).is_empty());
        assert!(highest_risk_states(&[]).is_empty());
    }

    #[test]
    fn fast_interior_certificate_matches_holes_and_border_contact() {
        assert!(!contains_strict_even_odd(
            &[
                rectangle([-100.0, -96.0, 34.0, 38.0]),
                rectangle([-99.0, -97.0, 35.0, 37.0])
            ],
            [-98.0, 36.0]
        ));
        assert!(!contains_strict_even_odd(
            &[rectangle([-100.0, -96.0, 34.0, 38.0])],
            [-96.001, 36.0]
        ));
        assert!(contains_strict_even_odd(
            &[rectangle([-100.0, -96.0, 34.0, 38.0])],
            [-98.0, 36.0]
        ));

        // Horizontal ray hitting polygon vertices (ay == py) preserves even-odd parity.
        let diamond = vec![[-99.0, 36.0], [-98.0, 35.0], [-97.0, 36.0], [-98.0, 37.0]];
        assert!(contains_strict_even_odd(
            std::slice::from_ref(&diamond),
            [-98.0, 36.0]
        ));
        assert!(!contains_strict_even_odd(&[diamond], [-99.5, 36.0]));

        // Zero-length closing/repeated edge and out-of-range/non-finite coords are handled safely.
        let repeated = vec![
            [-99.0, 35.0],
            [-99.0, 35.0],
            [-97.0, 35.0],
            [-97.0, 37.0],
            [-99.0, 37.0],
        ];
        assert!(contains_strict_even_odd(&[repeated], [-98.0, 36.0]));
        assert!(!contains_strict_even_odd(
            &[vec![
                [-1e10, -1e10],
                [1e10, -1e10],
                [1e10, 1e10],
                [-1e10, 1e10]
            ]],
            [-98.0, 36.0]
        ));
        assert!(!contains_strict_even_odd(
            &[rectangle([-100.0, -96.0, 34.0, 38.0])],
            [f64::NAN, 36.0]
        ));

        // Line-only border contact strictly inside Oklahoma's bounding box exercises
        // contains_strict_even_odd + i_overlay fallback without short-circuiting.
        let ok_boundary = conus_state_boundaries()
            .iter()
            .find(|boundary| {
                STATES
                    .iter()
                    .any(|&(id, name)| id == boundary.state && name == "Oklahoma")
            })
            .unwrap();
        let panhandle_south = ok_boundary
            .points
            .iter()
            .filter(|&&[x, _]| (-102.6..=-100.4).contains(&x))
            .map(|&[_, y]| y)
            .fold(f64::INFINITY, f64::min);
        assert!(
            panhandle_south > ok_boundary.bounds[2] + 1.0
                && panhandle_south < ok_boundary.bounds[3]
        );
        let tx_panhandle = risk(
            1,
            false,
            vec![rectangle([
                -102.5,
                -100.5,
                panhandle_south - 0.5,
                panhandle_south,
            ])],
        );
        assert_eq!(highest_risk_states(&[tx_panhandle]), vec!["Texas"]);

        // Narrow sliver (< CERT_MARGIN) fails the fast certificate yet matches via i_overlay fallback.
        let sliver_ring = rectangle([-98.0, -97.999, 35.0, 35.5]);
        assert!(!contains_strict_even_odd(
            std::slice::from_ref(&sliver_ring),
            [-97.9995, 35.25]
        ));
        let sliver = risk(1, false, vec![sliver_ring]);
        assert_eq!(highest_risk_states(&[sliver]), vec!["Oklahoma"]);
    }
}
