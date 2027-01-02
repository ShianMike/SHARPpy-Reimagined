//! Sample both movers once so changing the hodograph never needs another ascent.
use super::{height_grid, storm_relative_wind, streamwiseness, GridSpec, KTS_TO_MS};

pub(crate) type Sample = (f64, Option<f64>, Option<f64>);

pub(crate) struct MoverProfiles {
    pub streamwise: Vec<Sample>,
    pub relative: Vec<Sample>,
}

fn paired(sets: [Option<(Vec<f64>, Vec<f64>)>; 2]) -> Vec<Sample> {
    // Both directions use the same height mask. A missing mover leaves a
    // gap for that series even if the other direction is available.
    let Some((height, _)) = sets.iter().flatten().next() else {
        return Vec::new();
    };
    height
        .iter()
        .enumerate()
        .map(|(i, &z)| {
            let at = |set: &Option<(Vec<f64>, Vec<f64>)>| {
                set.as_ref()?.1.get(i).copied().filter(|v| v.is_finite())
            };
            (z, at(&sets[0]), at(&sets[1]))
        })
        .collect()
}

pub(crate) fn mover_profiles(
    height: &[f64],
    u: &[f64],
    v: &[f64],
    surface: usize,
    knots: [Option<[f64; 2]>; 2],
) -> MoverProfiles {
    let motions = knots.map(|wind| wind.map(|uv| uv.map(|k| k * KTS_TO_MS)));
    let stream = GridSpec {
        maximum: 6000.,
        step: 100.,
    };
    let flow = height_grid(
        height,
        surface,
        GridSpec {
            maximum: 12000.,
            step: 250.,
        },
    );
    MoverProfiles {
        streamwise: paired(motions.map(|wind| {
            let samples = streamwiseness(height, u, v, surface, wind?, stream)?;
            Some((samples.height, samples.signed))
        })),
        relative: paired(motions.map(|wind| {
            let grid = flow.as_ref()?;
            let speed = storm_relative_wind(grid, u, v, wind?)?;
            Some((grid.samples.iter().map(|z| z / 1000.).collect(), speed))
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_retain_only_measured_depth_and_respect_edited_movers_in_knots() {
        let z = [1200., 1700., 2200.];
        let u = [10.; 3];
        let v = [0., 5., 10.];
        let result = mover_profiles(&z, &u, &v, 0, [Some([20., 0.]), Some([0., 0.])]);
        assert_eq!(result.streamwise.len(), 11);
        assert_eq!(result.streamwise[0], (0., Some(100.), Some(-100.)));
        assert_eq!(result.relative.len(), 5);
        assert_eq!(result.relative[0], (0., Some(10.), Some(10.)));
        assert_eq!(result.relative[4].0, 1.);
        let missing = mover_profiles(&z, &u, &v, 1, [None, Some([10., 5.])]);
        assert_eq!(missing.relative[0], (0., None, Some(0.)));
        assert_eq!(missing.streamwise[0], (0., None, None));
        assert_eq!(missing.streamwise.last().unwrap().0, 0.5);
        let calm = mover_profiles(&z, &u, &[0.; 3], 0, [Some([10., 0.]), None]);
        assert!(calm.streamwise.is_empty());
        assert_eq!(calm.relative[0], (0., Some(0.), None));
    }
}
