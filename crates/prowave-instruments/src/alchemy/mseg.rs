//! The multi-stage envelope: up to eight points joined by straight lines, with a sustain
//! point it holds (or loops back from) while the key is down.

/// A point: seconds after the one before it, and its level.
pub type Point = (f32, f32);

/// The level `age` seconds into a note whose key came up after `released` seconds (0 while
/// it is held). `sustain` is the index of the point held; `looped` goes back to the first
/// segment from there while held.
pub fn level(points: &[Point], sustain: usize, looped: bool, age: f32, released: f32) -> f32 {
    let Some(&(_, first)) = points.first() else {
        return 0.0;
    };
    let sustain = sustain.min(points.len() - 1);
    if released > 0.0 {
        let at_release = held(points, sustain, looped, released, first);
        let mut t = age - released;
        let mut from = at_release;
        for &(time, to) in &points[sustain + 1..] {
            if t < time {
                return from + (to - from) * (t / time);
            }
            t -= time;
            from = to;
        }
        return from;
    }
    held(points, sustain, looped, age, first)
}

/// While the key is down.
fn held(points: &[Point], sustain: usize, looped: bool, mut t: f32, first: f32) -> f32 {
    let span: f32 = points[1..=sustain].iter().map(|p| p.0).sum();
    if looped && sustain >= 1 && t > span {
        let lead = points[1].0;
        let cycle = span - lead;
        if cycle > 0.0 {
            t = lead + (t - lead) % cycle;
        }
    }
    let mut from = first;
    for &(time, to) in &points[1..=sustain] {
        if t < time {
            return from + (to - from) * (t / time);
        }
        t -= time;
        from = to;
    }
    from
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: [Point; 4] = [(0.0, 0.0), (1.0, 1.0), (1.0, 0.5), (2.0, 0.0)];

    #[test]
    fn it_walks_the_points_and_holds_the_sustain_point() {
        assert_eq!(level(&P, 2, false, 0.5, 0.0), 0.5);
        assert_eq!(level(&P, 2, false, 1.5, 0.0), 0.75);
        assert_eq!(level(&P, 2, false, 9.0, 0.0), 0.5);
        assert_eq!(level(&P, 2, false, 6.0, 5.0), 0.25);
        assert_eq!(level(&P, 2, false, 30.0, 5.0), 0.0);
    }

    #[test]
    fn looping_repeats_the_segments_before_the_sustain_point() {
        // From point 1 (t = 1) to point 2 (t = 2), again and again.
        assert_eq!(level(&P, 2, true, 2.5, 0.0), 0.75);
        assert_eq!(level(&P, 2, true, 3.5, 0.0), 0.75);
    }
}
