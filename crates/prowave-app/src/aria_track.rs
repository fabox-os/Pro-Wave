//! The Aria window; the sound is made by [`prowave_studio::aria_track`].
pub(crate) use prowave_studio::aria_track::*;

use crate::aria_voice;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;

/// Window > Aria: the words and the voice of the selected region.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.aria.open {
        return;
    }
    let mut open = true;
    let target = selected(p, s);
    let busy = !s.aria.renders.is_empty();
    egui::Window::new(tr("Aria"))
        .open(&mut open)
        .default_width(420.0)
        .show(ctx, |ui| {
            let Some((t, r)) = target else {
                ui.label(tr(
                    "Select a region of an Aria track to write its words and shape its voice.",
                ));
                return;
            };
            let region = &mut p.tracks[t].regions[r];
            let notes = region.notes.len();
            let Some(a) = region.aria.as_mut() else { return };
            let before = a.clone();
            ui.label(egui::RichText::new(&region.name).strong());
            ui.label(
                egui::RichText::new(trf(
                    "{} notes. One word to a note; + sings the word's next syllable, - holds the vowel.",
                    &[&notes],
                ))
                .weak(),
            );
            ui.add(
                egui::TextEdit::multiline(&mut a.lyrics)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text(tr("la la la")),
            );
            if a.lyrics.chars().count() > aria_voice::MAX_LYRIC_CHARS {
                a.lyrics = a.lyrics.chars().take(aria_voice::MAX_LYRIC_CHARS).collect();
            }
            ui.add_space(6.0);
            let v = &mut a.voice;
            egui::Grid::new("aria_voice")
                .num_columns(2)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    let row = |ui: &mut egui::Ui, name: &str, x: &mut f32, lo: f32, hi: f32, unit: &str| {
                        ui.label(name);
                        ui.add(egui::Slider::new(x, lo..=hi).suffix(unit));
                        ui.end_row();
                    };
                    row(ui, tr("Female"), &mut v.female, 0.0, 100.0, " %");
                    row(ui, tr("Child"), &mut v.child, 0.0, 100.0, " %");
                    row(ui, tr("Vibrato Depth"), &mut v.vibrato_depth, 0.0, 100.0, " cents");
                    row(ui, tr("Vibrato Rate"), &mut v.vibrato_rate, 3.0, 9.0, " Hz");
                    row(ui, tr("Breathiness"), &mut v.breathiness, 0.0, 100.0, " %");
                    row(ui, tr("Brightness"), &mut v.brightness, 0.0, 100.0, " %");
                    row(ui, tr("Ring"), &mut v.ring, 0.0, 100.0, " %");
                });
            ui.add_space(4.0);
            let text = if busy {
                tr("Singing…")
            } else if notes == 0 {
                tr("No notes yet: draw some in the Piano Roll.")
            } else {
                tr("Ready")
            };
            ui.label(egui::RichText::new(text).weak());
            if *a != before {
                p.song_rev += 1;
            }
        });
    if !open {
        s.aria.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aria_voice::AriaPart;
    use crate::model::{Note, Region, RegionParams, TrackKind};

    fn region(notes: &[(f32, f32, u8)], lyrics: &str) -> Region {
        Region {
            name: "Verse".into(),
            start_bar: 1.0,
            len_bars: 2.0,
            notes: notes
                .iter()
                .map(|&(start, len, pitch)| Note {
                    start,
                    len,
                    pitch,
                    vel: 90,
                    ..Default::default()
                })
                .collect(),
            controls: Vec::new(),
            folder: None,
            audio: None,
            auto: Default::default(),
            params: RegionParams::default(),
            generated: None,
            aria: Some(AriaPart {
                lyrics: lyrics.into(),
                ..AriaPart::default()
            }),
            extra: Default::default(),
        }
    }

    fn project_with(r: Region) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        let ti = p.add_track(TrackKind::Aria);
        p.tracks[ti].regions.push(r);
        p
    }

    #[test]
    fn the_window_draws_with_and_without_a_selected_region() {
        let mut p = project_with(region(&[(0.0, 1.0, 60)], "la"));
        let mut s = UiState::new();
        s.aria.open = true;
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        s.tracks.selected = Some((0, 0));
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert!(s.aria.open);
    }
}
