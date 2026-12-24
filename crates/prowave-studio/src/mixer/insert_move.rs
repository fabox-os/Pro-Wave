//! A plug-in dragged from one Audio FX slot to another, as in Logic: it moves, or with Option
//! held a copy of it goes there.
use super::edit::strip_inserts;
use super::{MixerView, MASTER_STRIP};
use crate::model::{Automation, Insert, Project};

/// An Audio FX slot: the strip (a track, or [`MASTER_STRIP`]) and the row.
pub type InsertAt = (usize, usize);

/// Whether dropping the effect of `from` on `to` would do anything.
pub fn can_drop(p: &Project, from: InsertAt, to: InsertAt, copy: bool) -> bool {
    let source = strip_inserts(p, from.0);
    if from.1 >= source.len() || (to.0 != MASTER_STRIP && to.0 >= p.tracks.len()) {
        return false;
    }
    let held = strip_inserts(p, to.0).len();
    if from.0 == to.0 && !copy {
        // Within a strip it only changes places.
        to.1.min(held - 1) != from.1
    } else {
        held < prowave_engine::MAX_INSERTS
    }
}

/// The effects of a strip and, for a track, its automation.
type Chain<'a> = (&'a mut Vec<Insert>, Option<&'a mut Automation>);

fn inserts_mut(p: &mut Project, strip: usize) -> Option<Chain<'_>> {
    if strip == MASTER_STRIP {
        Some((&mut p.master_inserts, None))
    } else {
        let t = p.tracks.get_mut(strip)?;
        Some((&mut t.inserts, Some(&mut t.auto)))
    }
}

/// A copy of `insert` of its own: a hosted plug-in is a second instance with the same settings.
fn copy_of(insert: Insert) -> Insert {
    let mut copy = insert;
    copy.id = crate::model::InsertId::new();
    if copy.hosted != 0 {
        if let Some(again) = crate::hosted_plugins::again(copy.hosted) {
            copy.hosted = again;
        }
    }
    copy
}

/// Puts the effect of `from` in the row of `to`, the later ones moving down. Within a strip the
/// automation of the effects goes with them; a move to another strip leaves its own behind.
/// Returns whether anything changed.
pub fn drop_insert(
    p: &mut Project,
    v: &mut MixerView,
    from: InsertAt,
    to: InsertAt,
    copy: bool,
) -> bool {
    if !can_drop(p, from, to, copy) {
        return false;
    }
    let taken = strip_inserts(p, from.0)[from.1];
    let insert = if copy {
        copy_of(taken)
    } else {
        // The window of a moved effect follows it.
        taken
    };
    let open = !copy && v.fx_window == Some(from);
    if !copy && from.0 != to.0 {
        remove(p, v, from);
    }
    let Some((inserts, mut auto)) = inserts_mut(p, to.0) else {
        return false;
    };
    let mut at = if from.0 == to.0 && !copy {
        from.1
    } else {
        inserts.push(insert);
        inserts.len() - 1
    };
    let target = to.1.min(inserts.len() - 1);
    // One place at a time, so that the automation lanes keep to their effects.
    while at != target {
        let next = if at < target { at + 1 } else { at - 1 };
        inserts.swap(at, next);
        if let Some(auto) = auto.as_mut() {
            auto.insert_swapped(at, next);
        }
        if let Some((strip, slot)) = v.fx_window {
            if strip == to.0 && slot == next {
                v.fx_window = Some((strip, at));
            }
        }
        at = next;
    }
    if open {
        v.fx_window = Some((to.0, target));
    }
    true
}

fn remove(p: &mut Project, v: &mut MixerView, (strip, slot): InsertAt) {
    super::edit::apply_insert(p, v, strip, slot, super::edit::InsertAct::Remove);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AutoTarget, TrackKind};
    use prowave_engine::FxKind;

    fn project(kinds: &[FxKind]) -> Project {
        let mut p = Project::empty();
        p.add_track(TrackKind::Audio);
        p.tracks[0].inserts = kinds.iter().map(|&k| Insert::new(k)).collect();
        p
    }

    fn kinds(p: &Project, strip: usize) -> Vec<FxKind> {
        strip_inserts(p, strip).iter().map(|i| i.kind).collect()
    }

    const THREE: [FxKind; 3] = [FxKind::ChannelEq, FxKind::Compressor, FxKind::Delay];

    #[test]
    fn within_a_strip_it_changes_places_and_takes_its_automation_and_window() {
        let mut p = project(&THREE);
        let mut v = MixerView {
            fx_window: Some((0, 0)),
            ..MixerView::default()
        };
        p.tracks[0]
            .auto
            .set_point(AutoTarget::Fx { slot: 0, param: 0 }, 0.0, 0.5);
        assert!(drop_insert(&mut p, &mut v, (0, 0), (0, 2), false));
        assert_eq!(
            kinds(&p, 0),
            [FxKind::Compressor, FxKind::Delay, FxKind::ChannelEq]
        );
        assert_eq!(p.tracks[0].auto.fx[0].slot, 2);
        assert_eq!(v.fx_window, Some((0, 2)));
        // Past the end is the end, and onto itself is nothing.
        assert!(!drop_insert(&mut p, &mut v, (0, 2), (0, 7), false));
        assert!(!drop_insert(&mut p, &mut v, (0, 1), (0, 1), false));
        assert!(drop_insert(&mut p, &mut v, (0, 2), (0, 0), false));
        assert_eq!(kinds(&p, 0), THREE);
        assert_eq!(p.tracks[0].auto.fx[0].slot, 0);
    }

    #[test]
    fn to_another_strip_it_moves_or_copies_and_a_full_strip_refuses() {
        let mut p = project(&THREE);
        let mut v = MixerView::default();
        assert!(drop_insert(
            &mut p,
            &mut v,
            (0, 1),
            (MASTER_STRIP, 0),
            false
        ));
        assert_eq!(kinds(&p, 0), [FxKind::ChannelEq, FxKind::Delay]);
        assert_eq!(kinds(&p, MASTER_STRIP), [FxKind::Compressor]);
        assert!(drop_insert(&mut p, &mut v, (0, 1), (MASTER_STRIP, 0), true));
        assert_eq!(kinds(&p, MASTER_STRIP), [FxKind::Delay, FxKind::Compressor]);
        assert_eq!(
            kinds(&p, 0),
            [FxKind::ChannelEq, FxKind::Delay],
            "a copy stays"
        );
        // A copy on its own strip is a second one.
        assert!(drop_insert(&mut p, &mut v, (0, 0), (0, 1), true));
        assert_eq!(
            kinds(&p, 0),
            [FxKind::ChannelEq, FxKind::ChannelEq, FxKind::Delay]
        );
        p.tracks[0].inserts = vec![Insert::new(FxKind::Delay); prowave_engine::MAX_INSERTS];
        assert!(!can_drop(&p, (MASTER_STRIP, 0), (0, 0), false));
        assert!(!drop_insert(
            &mut p,
            &mut v,
            (MASTER_STRIP, 0),
            (0, 0),
            false
        ));
        assert!(!can_drop(&p, (9, 0), (0, 0), false), "no such effect");
    }
}
