//! Navigate > Go to Position… (key command `/`): puts the playhead on a bar position
//! (bar, beat, division, tick) or on a SMPTE time. The field typed in last is the one used.
use crate::i18n::tr;
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::UiState;

/// The furthest bar that can be asked for.
const MAX_BAR: u32 = 100_000;

#[derive(Debug)]
pub struct GotoDialog {
    /// "bar beat division tick"
    position: String,
    /// "hh:mm:ss:ff.ss"
    time: String,
    by_time: bool,
    /// The position field takes the keyboard on the next frame (so the `/` that opened the
    /// window is not typed into it).
    focus: bool,
    opened_at: u64,
}

/// The entries run here. The key command is in `keys/defaults.rs`.
const LABELS: &[&str] = &["Go to Position…"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, p, s| s.goto = Some(GotoDialog::at(p)),
    window: Some(WindowId::GotoPosition),
    ..Feature::NONE
};

impl GotoDialog {
    fn at(p: &Project) -> Self {
        let (bar, beat, div, tick) = p.bbdt(p.position_beats);
        Self {
            position: format!("{bar} {beat} {div} {tick}"),
            time: p.timecode(),
            by_time: false,
            focus: true,
            opened_at: 0,
        }
    }

    /// Where the dialog sends the playhead; `None` when the field cannot be read.
    fn target(&self, p: &Project) -> Option<f64> {
        if self.by_time {
            parse_time(p, &self.time)
        } else {
            parse_position(p, &self.position)
        }
    }
}

/// The numbers in `text`, which spaces, dots, colons, semicolons or bars separate.
fn numbers(text: &str, most: usize) -> Option<Vec<u32>> {
    let parts: Vec<u32> = text
        .split([' ', '.', ':', ';', '|'])
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().ok())
        .collect::<Option<_>>()?;
    (1..=most).contains(&parts.len()).then_some(parts)
}

/// The position "bar beat division tick", in quarter notes. Each counts from 1 and the last
/// ones may be left out. Values past the end of a bar or beat carry into the next.
pub(crate) fn parse_position(p: &Project, text: &str) -> Option<f64> {
    let parts = numbers(text, 4)?;
    let part = |i: usize| parts.get(i).copied().unwrap_or(1);
    let (bar, beat, div, tick) = (part(0), part(1), part(2), part(3));
    if bar > MAX_BAR || [bar, beat, div, tick].contains(&0) {
        return None;
    }
    let bar0 = bar - 1;
    let start = p.bar_to_beats(f64::from(bar0));
    let unit = p.beat_unit_at(start);
    // As `Project::bbdt` counts them: sixteenths, or the whole beat when a beat is shorter.
    let division = unit / (unit * 4.0).max(1.0);
    Some(
        start
            + f64::from(beat - 1) * unit
            + f64::from(div - 1) * division
            + f64::from(tick - 1) / 240.0 * division,
    )
}

/// The position of the SMPTE time "hh:mm:ss:ff.ss" (subframes of 80), in quarter notes; the
/// last parts may be left out. A time before the start of the project is its start.
pub(crate) fn parse_time(p: &Project, text: &str) -> Option<f64> {
    let parts = numbers(text, 5)?;
    let part = |i: usize| parts.get(i).copied().unwrap_or(0);
    let (h, m, s, f, sub) = (part(0), part(1), part(2), part(3), part(4));
    if h > 23 || m > 59 || s > 59 || f > 59 || sub > 79 {
        return None;
    }
    let time = prowave_engine::Smpte {
        h: h as u8,
        m: m as u8,
        s: s as u8,
        f: f as u8,
        // The display counts 80 subframes to a frame, the tempo map 100.
        subframe: ((sub * 100 + 40) / 80) as u8,
    };
    let beat = p
        .tempo_map()
        .beat_at_smpte(time, p.smpte_rate, p.smpte_offset_frames());
    Some(beat.max(0.0))
}

pub(crate) fn window(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(d) = s.goto.as_mut() else {
        return;
    };
    let frame = ctx.cumulative_frame_nr();
    if d.opened_at == 0 {
        d.opened_at = frame;
        ctx.request_repaint();
    }
    let mut open = true;
    let mut done = None;
    egui::Window::new(tr("Go to Position"))
        .id(egui::Id::unique("goto_position"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Grid::new("goto-fields")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label(tr("Position"));
                    let id = egui::Id::unique("goto_position_field");
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut d.position)
                            .id(id)
                            .desired_width(130.0)
                            .char_limit(32),
                    );
                    if d.focus && frame > d.opened_at {
                        d.focus = false;
                        field.request_focus();
                        crate::widgets::select_all_text(ui.ctx(), id, &d.position);
                    }
                    if field.changed() {
                        d.by_time = false;
                    }
                    ui.end_row();
                    ui.label(tr("Time"));
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut d.time)
                            .desired_width(130.0)
                            .char_limit(32),
                    );
                    if field.changed() {
                        d.by_time = true;
                    }
                    ui.end_row();
                });
            let target = d.target(p);
            ui.horizontal(|ui| {
                if ui.button(tr("Cancel")).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    done = Some(None);
                }
                if ui
                    .add_enabled(target.is_some(), egui::Button::new(tr("OK")))
                    .clicked()
                    || (target.is_some() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    done = Some(target);
                }
            });
        });
    if let Some(Some(beat)) = done {
        p.position_beats = beat;
        // Bring the playhead into view in the Tracks area.
        let v = &mut s.tracks;
        let beat_px = v.bar_w / p.bar_len(0) as f32;
        let x = beat as f32 * beat_px - v.scroll_x;
        if x < 0.0 || x > v.lanes_w - 30.0 {
            v.scroll_x = (beat as f32 * beat_px - v.lanes_w * 0.1).max(0.0);
        }
    }
    if done.is_some() || !open {
        s.goto = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};

    #[test]
    fn typing_a_position_and_return_moves_the_playhead() {
        let (mut p, mut s) = (Project::empty(), UiState::new());
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        (FEATURE.apply)("Go to Position…", &mut p, &mut s);
        let mut run = |ui: &mut egui::Ui| {
            crate::menu_features::draw(
                crate::menu_features::WindowId::GotoPosition,
                ui.ctx(),
                &mut p,
                &mut s,
            )
        };
        for _ in 0..3 {
            h.frame(vec![], &mut run);
        }
        // The position is selected, so typing replaces it.
        h.frame(vec![Event::Text("3".into())], &mut run);
        h.frame(
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            &mut run,
        );
        assert_eq!(p.position_beats, 8.0);
        assert!(s.goto.is_none(), "closed");
    }

    #[test]
    fn a_position_reads_back_what_the_display_shows() {
        let mut p = Project::empty();
        p.set_signature_from(3, (6, 8));
        for beat in [0.0, 1.0, 5.25, 8.0, 9.5, 12.0 + 1.0 / 960.0, 33.75] {
            let (bar, b, div, tick) = p.bbdt(beat);
            let text = format!("{bar} {b} {div} {tick}");
            let back = parse_position(&p, &text).unwrap();
            assert!((back - beat).abs() < 1e-6, "{text}: {back} != {beat}");
        }
        assert_eq!(parse_position(&p, "2"), Some(4.0));
        assert_eq!(parse_position(&p, "1.3"), Some(2.0));
        for bad in ["", "0", "1 0", "x", "1 1 1 1 1", "-2", "999999999"] {
            assert_eq!(parse_position(&p, bad), None, "{bad}");
        }
    }

    #[test]
    fn a_time_goes_through_the_tempo() {
        let mut p = Project::empty();
        p.tempo = 120.0;
        p.smpte_start = [1, 0, 0, 0];
        assert_eq!(p.timecode_at(0.0), "01:00:00:00.00");
        let at = |t: &str| parse_time(&p, t).unwrap();
        assert!((at("01:00:02") - 4.0).abs() < 1e-6, "2 s is a bar at 120");
        assert_eq!(at("00:59:00"), 0.0, "before the start of the project");
        for beat in [0.0, 7.0, 42.5] {
            let shown = p.timecode_at(beat);
            assert!((at(&shown) - beat).abs() < 2e-3, "{beat}");
        }
        for bad in ["", "25", "0:61", "0:0:0:0:80", "1:a"] {
            assert_eq!(parse_time(&p, bad), None, "{bad}");
        }
    }
}
