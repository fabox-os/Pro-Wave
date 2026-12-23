//! The Track Inspector's MIDI In Port, MIDI In Channel and Flex Mode rows.

use crate::egui_edge::ContextWaker;
use crate::waker::Waker;
use egui::{pos2, vec2, Painter, Rect, Ui};
use prowave_engine::FlexMode;

use crate::i18n::tr;
use crate::inspector::{label, popup, ROW_H};
use crate::model::Project;
use crate::region_midi::Columns;

fn field(c: &Columns, y: f32) -> Rect {
    Rect::from_min_size(pos2(c.vx, y + 2.0), vec2(c.vw, ROW_H - 4.0))
}

/// The port and channel live notes must come from to play track `ti`.
pub(crate) fn midi_rows(
    ui: &Ui,
    g: &Painter,
    c: &Columns,
    y: &mut f32,
    p: &mut Project,
    ti: usize,
) {
    let t = &mut p.tracks[ti];
    label(g, c.left, *y, tr("MIDI In Port:"), true);
    let shown = t.midi_in_port.as_deref().unwrap_or_else(|| tr("All"));
    if let Some(resp) = popup(ui, g, field(c, *y), "midi_in_port", shown, true) {
        egui::Popup::menu(&resp).show(|ui| {
            if ui
                .selectable_label(t.midi_in_port.is_none(), tr("All"))
                .clicked()
            {
                t.midi_in_port = None;
                ui.close();
            }
            for name in crate::mtc_in::ports() {
                let on = t.midi_in_port.as_deref() == Some(&name);
                if ui.selectable_label(on, &name).clicked() {
                    t.midi_in_port = Some(name);
                    ui.close();
                }
            }
        });
    }
    *y += ROW_H;
    label(g, c.left, *y, tr("MIDI In Channel:"), true);
    let channel = &mut t.params.midi_in_channel;
    let shown = if *channel == 0 {
        tr("All").to_string()
    } else {
        channel.to_string()
    };
    if let Some(resp) = popup(ui, g, field(c, *y), "midi_in_channel", &shown, true) {
        egui::Popup::menu(&resp).show(|ui| {
            for n in 0..=16u8 {
                let text = if n == 0 {
                    tr("All").to_string()
                } else {
                    n.to_string()
                };
                if ui.selectable_label(*channel == n, text).clicked() {
                    *channel = n;
                    ui.close();
                }
            }
        });
    }
    *y += ROW_H;
}

/// Sets audio track `ti`'s Flex mode. A mode turns Flex on for its regions with that
/// algorithm. Off turns it off where nothing was edited; regions with Flex edits keep them.
pub(crate) fn set_flex_mode(p: &mut Project, ti: usize, mode: Option<FlexMode>, waker: &Waker) {
    let Some(t) = p.tracks.get_mut(ti) else {
        return;
    };
    t.params.flex_mode = mode;
    for r in 0..t.regions.len() {
        if let Some(mode) = mode {
            crate::flex_edit::set_mode(p, ti, r, mode);
            continue;
        }
        let Some(a) = p.tracks[ti].regions[r].audio.as_ref() else {
            continue;
        };
        let unedited = a
            .flex
            .as_ref()
            .is_some_and(|f| f.markers.is_empty() && f.pitch.is_empty() && f.shapes.is_empty());
        if !unedited {
            continue;
        }
        // `remove` goes back to the whole recording: keep the part the region plays.
        let part = (a.start_frame, a.len_frames);
        crate::flex_edit::remove(p, ti, r, waker);
        if let Some(a) = p.tracks[ti].regions[r].audio.as_mut() {
            (a.start_frame, a.len_frames) = part;
        }
    }
    p.song_rev += 1;
}

/// The Flex Mode row of an audio track.
pub(crate) fn flex_row(ui: &Ui, g: &Painter, c: &Columns, y: &mut f32, p: &mut Project, ti: usize) {
    let now = p.tracks[ti].params.flex_mode;
    label(g, c.left, *y, tr("Flex Mode:"), true);
    let shown = now.map_or_else(|| tr("Off"), crate::flex_edit::mode_label);
    if let Some(resp) = popup(ui, g, field(c, *y), "flex", shown, true) {
        egui::Popup::menu(&resp).show(|ui| {
            if ui.selectable_label(now.is_none(), tr("Off")).clicked() {
                set_flex_mode(p, ti, None, &ui.ctx().waker());
                ui.close();
            }
            for mode in FlexMode::ALL {
                let text = crate::flex_edit::mode_label(mode);
                if ui.selectable_label(now == Some(mode), text).clicked() {
                    set_flex_mode(p, ti, Some(mode), &ui.ctx().waker());
                    ui.close();
                }
            }
        });
    }
    *y += ROW_H;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn the_track_flex_mode_covers_its_regions_and_off_keeps_edited_ones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        prowave_engine::write_wav(&path, &vec![0.1; 9600], 48_000).unwrap();
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Audio);
        let audio = crate::audio_takes::region_of(file);
        for bar in [1.0, 3.0] {
            let r = crate::model::Region::from_audio("a", bar, 1.0, audio.clone());
            p.tracks[t].regions.push(r);
        }
        let waker = Waker::default();
        set_flex_mode(&mut p, t, Some(FlexMode::Slicing), &waker);
        let mode = |p: &Project, r: usize| {
            let audio = p.tracks[t].regions[r].audio.as_ref().unwrap();
            audio.flex.as_ref().map(|f| f.mode)
        };
        assert_eq!(mode(&p, 0), Some(FlexMode::Slicing));
        assert_eq!(p.tracks[t].params.flex_mode, Some(FlexMode::Slicing));
        let edited = p.tracks[t].regions[1].audio.as_mut().unwrap();
        let marker = prowave_engine::WarpPoint {
            src: 0.05,
            dst: 0.06,
        };
        edited.flex.as_mut().unwrap().markers.push(marker);
        set_flex_mode(&mut p, t, None, &waker);
        assert_eq!(mode(&p, 0), None);
        assert_eq!(mode(&p, 1), Some(FlexMode::Slicing));
    }

    #[test]
    fn the_project_file_keeps_the_tracks_inputs_and_flex_mode() {
        let mut p = Project::empty();
        p.tracks[0].midi_in_port = Some("Pads".into());
        p.tracks[0].params.midi_in_channel = 10;
        p.tracks[0].params.flex_mode = Some(FlexMode::Speed);
        let (doc, _) = crate::project_io::to_doc(&p);
        let here = std::path::Path::new(".");
        let (q, _) = crate::project_io::from_doc(&doc, here, &Waker::default());
        assert_eq!(q.tracks[0].midi_in_port.as_deref(), Some("Pads"));
        assert_eq!(q.tracks[0].params.midi_in_channel, 10);
        assert_eq!(q.tracks[0].params.flex_mode, Some(FlexMode::Speed));
    }
}
