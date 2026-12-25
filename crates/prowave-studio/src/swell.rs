//! Swell, the shape of a fade, changed with the Fade tool (Control-Shift-drag on a fade; the
//! Region Inspector's Curve does the same).
//!
//! A region has one of three shapes (`prowave_engine::FadeCurve`), the ones the Region
//! Inspector's Curve offers, and they are what the engine plays. A drag steps through them in
//! the order of how much level the fade keeps along the way: up, the fade bulges more (S-Curve,
//! then Linear, then Equal Power); down, less. One region has one shape for its fade in and its
//! fade out, as the Inspector shows.
pub use crate::model::Project;
use prowave_engine::FadeCurve;

/// The shapes in order of how much level the fade keeps along the way.
pub const ORDER: [FadeCurve; 3] = [FadeCurve::SCurve, FadeCurve::Linear, FadeCurve::EqualPower];

/// How far the pointer goes (points) for one step to the next shape.
pub const STEP: f32 = 16.0;

/// A Swell drag in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    /// The regions whose curve it sets.
    pub targets: Vec<(usize, usize)>,
    /// The shape the dragged fade had (an index in [`ORDER`]).
    pub from: usize,
    /// Where the pointer began, in points down the screen.
    pub y0: f32,
}

/// The index of `c` in [`ORDER`].
fn index_of(c: FadeCurve) -> usize {
    ORDER.iter().position(|x| *x == c).unwrap_or(1)
}

/// A drag begins at height `y` on region `at`, the dragged region's curve being the start; every
/// region in `targets` then takes the shape.
pub fn begin(
    p: &Project,
    targets: Vec<(usize, usize)>,
    at: (usize, usize),
    y: f32,
) -> Option<Drag> {
    let curve = p.tracks.get(at.0)?.regions.get(at.1)?.params.fade_curve;
    Some(Drag {
        targets,
        from: index_of(curve),
        y0: y,
    })
}

/// The shape for a pointer `dy` points up from where the drag began (negative: down).
pub fn shape_for(d: &Drag, dy: f32) -> FadeCurve {
    let steps = (dy / STEP).round() as i32;
    let i = (d.from as i32 + steps).clamp(0, ORDER.len() as i32 - 1);
    ORDER[i as usize]
}

/// The pointer is at height `y`: sets the shape of every target. Returns it.
pub fn drag_to(p: &mut Project, d: &Drag, y: f32) -> FadeCurve {
    let shape = shape_for(d, d.y0 - y);
    for &(t, r) in &d.targets {
        if let Some(reg) = p.tracks.get_mut(t).and_then(|x| x.regions.get_mut(r)) {
            reg.params.fade_curve = shape;
        }
    }
    shape
}

/// Which of region `(t, r)`'s fades (in, out) is at `at` (quarter notes): `Some(true)` for the
/// fade in, crossfades included. `None` when `at` is on neither.
pub fn fade_at(p: &Project, (t, r): (usize, usize), at: f64) -> Option<bool> {
    let reg = p.tracks.get(t)?.regions.get(r)?;
    let (start, end) = (p.region_start_beats(reg), p.region_end_beats(reg));
    let (fade_in, fade_out) = p.effective_fades(t, r);
    if fade_in > 0.0 && at >= start - 1e-9 && at <= start + f64::from(fade_in) + 1e-9 {
        Some(true)
    } else if fade_out > 0.0 && at <= end + 1e-9 && at >= end - f64::from(fade_out) - 1e-9 {
        Some(false)
    } else {
        None
    }
}

/// The level (0 to 1) of a fade in of shape `c` a fraction `x` of the way along it (the engine's
/// own curves; here to check the order the shapes are stepped in).
#[cfg(any(test, feature = "test-support"))]
fn level(c: FadeCurve, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    match c {
        FadeCurve::Linear => x,
        FadeCurve::EqualPower => (x * std::f32::consts::FRAC_PI_2).sin(),
        FadeCurve::SCurve => 0.5 - 0.5 * (x * std::f32::consts::PI).cos(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drag(from: FadeCurve) -> Drag {
        Drag {
            targets: Vec::new(),
            from: index_of(from),
            y0: 100.0,
        }
    }

    #[test]
    fn up_bulges_the_fade_more_and_down_less_and_it_stops_at_the_ends() {
        let d = drag(FadeCurve::Linear);
        assert_eq!(shape_for(&d, 0.0), FadeCurve::Linear);
        assert_eq!(shape_for(&d, STEP), FadeCurve::EqualPower);
        assert_eq!(shape_for(&d, -STEP), FadeCurve::SCurve);
        assert_eq!(shape_for(&d, 10.0 * STEP), FadeCurve::EqualPower);
        assert_eq!(shape_for(&d, -10.0 * STEP), FadeCurve::SCurve);
        // Less than half a step does not change it.
        assert_eq!(shape_for(&d, STEP * 0.4), FadeCurve::Linear);
    }

    #[test]
    fn the_shapes_keep_more_level_in_the_order_they_are_stepped() {
        for x in [0.2_f32, 0.4, 0.6, 0.8] {
            let levels: Vec<f32> = ORDER.iter().map(|c| level(*c, x)).collect();
            if x < 0.5 {
                assert!(
                    levels[0] < levels[1] && levels[1] < levels[2],
                    "{x}: {levels:?}"
                );
            }
        }
        for c in ORDER {
            assert_eq!(level(c, 0.0), 0.0);
            assert!((level(c, 1.0) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn a_drag_sets_the_shape_of_every_target() {
        use crate::model::TrackKind;
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        let a = p.add_empty_region(0, 1.0).unwrap();
        let b = p.add_empty_region(0, 3.0).unwrap();
        p.tracks[0].regions[a].params.fade_curve = FadeCurve::Linear;
        let d = begin(&p, vec![(0, a), (0, b)], (0, a), 100.0).unwrap();
        assert_eq!(drag_to(&mut p, &d, 100.0 - STEP), FadeCurve::EqualPower);
        assert_eq!(
            p.tracks[0].regions[a].params.fade_curve,
            FadeCurve::EqualPower
        );
        assert_eq!(
            p.tracks[0].regions[b].params.fade_curve,
            FadeCurve::EqualPower
        );
        assert_eq!(drag_to(&mut p, &d, 100.0 + 2.0 * STEP), FadeCurve::SCurve);
        assert_eq!(p.tracks[0].regions[b].params.fade_curve, FadeCurve::SCurve);
    }
}
