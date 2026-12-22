//! The window of one insert effect on a Drum Machine pad. It is the effect window of a track's
//! slot, shown for a stand-in track that holds the pad's inserts: what it changes goes back to
//! the pad. A pad has no automation lanes and no analyzer tap, so those parts of a window stay
//! still.

use crate::i18n::trf;
use crate::mixer::Meters;
use crate::model::{Insert, Project};
use crate::UiState;

/// Which insert the window is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub track: usize,
    pub pad: usize,
    pub slot: usize,
}

/// Opens the window of `target` (one effect window at a time).
pub fn open(s: &mut UiState, target: Target) {
    s.mixer.fx_window = None;
    s.mixer.plugin_view_override = None;
    s.instruments.pad_fx = Some(target);
}

fn inserts(p: &mut Project, t: Target) -> Option<&mut Vec<Insert>> {
    let kit = p.tracks.get_mut(t.track)?.drums.as_mut()?;
    Some(&mut kit.pads.get_mut(t.pad)?.inserts)
}

/// Draws the window. Called by the effect window's own `show` while no track slot is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState, target: Target) {
    let Some(before) = inserts(p, target).filter(|i| target.slot < i.len()) else {
        s.instruments.pad_fx = None;
        return;
    };
    let before = before.clone();
    let mut stand_in = Project::empty();
    let Some(mut track) = stand_in.tracks.first().cloned() else {
        return;
    };
    let pad = p.tracks[target.track]
        .drums
        .as_ref()
        .map_or_else(String::new, |k| k.pad_label(target.pad));
    track.name = format!(
        "{} · {}",
        p.tracks[target.track].name,
        trf("Pad {}: {}", &[&(target.pad + 1).to_string(), &pad])
    );
    track.inserts = before.clone();
    stand_in.tracks = vec![track];
    stand_in.selected_track = 0;
    stand_in.position_beats = p.position_beats;

    let tap = std::mem::take(&mut s.fx_tap);
    s.instruments.pad_fx = None;
    s.mixer.fx_window = Some((0, target.slot));
    crate::fx_ui::show(ctx, &mut stand_in, s, &Meters::default());
    let open = s.mixer.fx_window == Some((0, target.slot));
    s.mixer.fx_window = None;
    s.fx_tap = tap;
    s.instruments.pad_fx = open.then_some(target);

    let Some(after) = stand_in.tracks.pop().map(|t| t.inserts) else {
        return;
    };
    if after != before {
        if let Some(slot) = inserts(p, target) {
            *slot = after;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::Harness;
    use prowave_engine::FxKind;

    #[test]
    fn a_pads_effect_opens_in_the_effect_window_and_closes_with_its_insert() {
        let mut p = Project::empty();
        let mut s = UiState::new();
        let mut kit = crate::drum_kit::DrumsUse::new();
        kit.pads[2].inserts = vec![Insert::new(FxKind::Gate)];
        p.tracks[0].drums = Some(kit);
        let target = Target {
            track: 0,
            pad: 2,
            slot: 0,
        };
        s.mixer.fx_window = Some((0, 3));
        open(&mut s, target);
        assert_eq!(s.mixer.fx_window, None);
        let before = p.tracks[0].drums.clone();
        let mut h = Harness::new(1200.0, 900.0);
        let meters = Meters::default();
        for _ in 0..3 {
            h.frame(vec![], |ui| {
                crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &meters)
            });
        }
        assert_eq!(s.instruments.pad_fx, Some(target), "it stays open");
        assert_eq!(s.mixer.fx_window, None, "and leaves the slot window shut");
        assert_eq!(p.tracks[0].drums, before, "drawing changes nothing");
        // Removing the insert closes the window.
        if let Some(k) = p.tracks[0].drums.as_mut() {
            k.pads[2].inserts.clear();
        }
        h.frame(vec![], |ui| {
            crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &meters)
        });
        assert_eq!(s.instruments.pad_fx, None);
    }
}
