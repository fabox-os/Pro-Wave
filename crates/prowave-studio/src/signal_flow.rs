//! Logic Pro's View > Show Signal Flow Channel Strips: the Mixer keeps only the strips the
//! selected one's signal goes through (by its output and sends), and the ones that feed it.
pub use crate::model::Project;
pub use crate::model::TrackKind;

/// The buses track `i` plays or sends into.
fn outputs(p: &Project, i: usize) -> Vec<u16> {
    let t = &p.tracks[i];
    std::iter::once(t.output)
        .chain(t.sends.iter().filter_map(|s| s.bus))
        .filter(|&bus| bus != 0)
        .collect()
}

/// The buses track `i` takes its signal from.
fn inputs(p: &Project, i: usize) -> Vec<u16> {
    let t = &p.tracks[i];
    let bus = match (t.kind, t.input) {
        (TrackKind::Aux, _) => p.aux_bus_of(i),
        (TrackKind::Audio, prowave_engine::InputSource::Bus(bus)) => bus,
        _ => 0,
    };
    (bus != 0).then_some(bus).into_iter().collect()
}

/// The tracks on the signal path of track `from`, itself included.
pub fn path(p: &Project, from: usize) -> Vec<usize> {
    let count = p.tracks.len();
    if from >= count {
        return Vec::new();
    }
    let mut on = vec![false; count];
    on[from] = true;
    // Downstream, then upstream: each strip is followed once, so feedback loops end.
    let follow = |on: &mut Vec<bool>, leads: &dyn Fn(usize, usize) -> bool| {
        let mut seen = vec![false; count];
        let mut left = vec![from];
        seen[from] = true;
        while let Some(i) = left.pop() {
            for j in 0..count {
                if !seen[j] && leads(i, j) {
                    seen[j] = true;
                    on[j] = true;
                    left.push(j);
                }
            }
        }
    };
    let feeds = |a: usize, b: usize| inputs(p, b).iter().any(|bus| outputs(p, a).contains(bus));
    follow(&mut on, &|i, j| feeds(i, j));
    follow(&mut on, &|i, j| feeds(j, i));
    (0..count).filter(|&i| on[i]).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::SendSlot;

    #[test]
    fn the_path_runs_down_the_sends_and_outputs_and_up_to_what_feeds() {
        let mut p = Project::empty();
        p.tracks.clear();
        for _ in 0..3 {
            p.add_track(TrackKind::Audio);
        }
        let send = |bus| SendSlot {
            bus: Some(bus),
            level: 0.5,
            pre: false,
            tap: Default::default(),
        };
        p.tracks[0].sends.push(send(1));
        p.add_aux_for_bus(1);
        let reverb = 3;
        p.tracks[reverb].output = 2;
        p.add_aux_for_bus(2);
        let group = 4;
        p.tracks[1].output = 2;
        assert_eq!(p.aux_bus_of(reverb), 1);

        assert_eq!(path(&p, 0), [0, reverb, group]);
        assert_eq!(path(&p, reverb), [0, reverb, group]);
        assert_eq!(path(&p, group), [0, 1, reverb, group]);
        assert_eq!(path(&p, 2), [2]);
        // A loop back into the first bus ends.
        p.tracks[group].sends.push(send(1));
        assert_eq!(path(&p, group), [0, 1, reverb, group]);
    }
}
