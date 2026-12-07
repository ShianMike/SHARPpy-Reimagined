pub(super) struct Viewport {
    pub origin: [f64; 2],
    pub scale: f64,
}

pub(super) fn fit_winds(
    winds: &[[f64; 2]],
    anchor: Option<[f64; 2]>,
    [width, height]: [f64; 2],
    locator: Option<[f64; 4]>,
) -> Viewport {
    let mut lower = winds.first().copied().unwrap_or([0.; 2]);
    let mut upper = lower;
    for &wind in winds {
        for axis in 0..2 {
            lower[axis] = lower[axis].min(wind[axis]);
            upper[axis] = upper[axis].max(wind[axis]);
        }
    }
    let center =
        anchor.unwrap_or_else(|| [lower[0].midpoint(upper[0]), lower[1].midpoint(upper[1])]);
    let half_knots = [0, 1].map(|axis| {
        (upper[axis] - center[axis])
            .abs()
            .max((lower[axis] - center[axis]).abs())
            .max(20.)
    });
    let in_area = |[left, top, right, bottom]: [f64; 4]| {
        let area = [right - left, bottom - top];
        let scale = (0..2)
            .map(|axis| {
                // A 40-kt minimum span prevents overzoom and the gutter leaves room for labels.
                let half_pixels = area[axis] * 0.5 - 42.0_f64.min(area[axis] * 0.15);
                half_pixels / half_knots[axis]
            })
            .fold(f64::INFINITY, f64::min);
        Viewport {
            origin: [
                left.midpoint(right) - center[0] * scale,
                top.midpoint(bottom) + center[1] * scale,
            ],
            scale,
        }
    };
    let full = in_area([0., 0., width, height]);
    let Some([left, top, right, bottom]) = locator else {
        return full;
    };
    let gap = 10.;
    let [x, y] = full.origin;
    let k = full.scale;
    // A fit whose wind envelope clears the inset also clears it between samples.
    if x + lower[0] * k > right + gap
        || x + upper[0] * k < left - gap
        || y - upper[1] * k > bottom + gap
        || y - lower[1] * k < top - gap
    {
        return full;
    }
    // Both candidates leave the entire trace on one side of the inset. Take
    // the one that retains more magnification with the selected wind as center.
    let beside = in_area([right + gap.min((width - right) * 0.5), 0., width, height]);
    let below = in_area([0., bottom + gap.min((height - bottom) * 0.5), width, height]);
    if beside.scale >= below.scale {
        beside
    } else {
        below
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_extent_zooms_out_and_keeps_the_selected_wind_at_the_center() {
        let low = [[10., 0.], [20., 15.]];
        let deep = [[10., 0.], [20., 15.], [135., 90.]];
        let size = [640., 360.];
        let short = fit_winds(&low, None, size, None);
        let long = fit_winds(&deep, None, size, None);
        assert!(long.scale < short.scale);
        let anchored = fit_winds(&deep, Some([20., 15.]), size, None);
        let [x, y] = anchored.origin;
        assert_eq!(
            [x + 20. * anchored.scale, y - 15. * anchored.scale],
            [320., 180.]
        );
        assert!(deep.into_iter().all(|[u, v]| {
            (0. ..640.).contains(&(x + u * anchored.scale))
                && (0. ..360.).contains(&(y - v * anchored.scale))
        }));
        assert!(fit_winds(&[], None, size, None).scale.is_finite());
    }

    #[test]
    fn locator_keeps_both_the_trace_and_the_anchor_in_the_largest_clear_area() {
        let winds = [[0., 0.], [-40., 40.], [40., -40.]];
        let anchor = Some([0., 0.]);
        for (size, inset, expected_center) in [
            ([400., 300.], [1., 1., 150., 130.], [280., 150.]),
            ([300., 400.], [1., 1., 130., 150.], [150., 280.]),
        ] {
            let full = fit_winds(&winds, anchor, size, None);
            assert!(full.origin[0] - 40. * full.scale < inset[2]);
            assert!(full.origin[1] - 40. * full.scale < inset[3]);
            let clear = fit_winds(&winds, anchor, size, Some(inset));
            assert_eq!(clear.origin, expected_center);
            assert!(winds.into_iter().all(|[u, v]| {
                let x = clear.origin[0] + u * clear.scale;
                let y = clear.origin[1] - v * clear.scale;
                x > inset[2] || y > inset[3]
            }));
        }
    }

    #[test]
    fn locator_leaves_a_clear_full_fit_unchanged() {
        let winds = [[10., 10.], [15., 15.]];
        let size = [640., 360.];
        let full = fit_winds(&winds, None, size, None);
        let with_map = fit_winds(&winds, None, size, Some([1., 1., 200., 150.]));
        assert_eq!(full.origin, with_map.origin);
        assert_eq!(full.scale, with_map.scale);
    }
}
