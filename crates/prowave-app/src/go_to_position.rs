//! Navigate to a validated bar/beat/division/tick position using the project's signature map.
use crate::{i18n::tr, model::Project};

#[derive(Default)]
pub struct GoToPosition {
    pub open: bool,
    text: String,
    fresh: bool,
}

impl GoToPosition {
    pub fn open(&mut self, p: &Project) {
        let (bar, beat, division, tick) = p.bbdt(p.position_beats);
        self.text = format!("{bar} {beat} {division} {tick}");
        self.open = true;
        self.fresh = true;
    }
}

/// All four fields are one-based; omitted fields default to one. Accept either whitespace
/// or dot-separated LCD positions, and do not silently clamp out-of-meter beats.
fn locate(p: &Project, text: &str) -> Option<f64> {
    let parts: Vec<_> = text
        .split(|c: char| c.is_whitespace() || c == '.')
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut value = [1u32; 4];
    for (i, part) in parts.iter().enumerate() {
        value[i] = part.parse().ok()?;
    }
    let [bar, beat, div, tick] = value;
    if !(1..=1_000_000).contains(&bar) || !(1..=240).contains(&tick) {
        return None;
    }
    let (num, den) = p.signature_of_bar(bar - 1);
    let unit = 4.0 / f64::from(den.max(1));
    let divisions = (unit * 4.0).max(1.0);
    if !(1..=u32::from(num)).contains(&beat) || !(1..=divisions.round() as u32).contains(&div) {
        return None;
    }
    let local = f64::from(beat - 1) * unit
        + (f64::from(div - 1) + f64::from(tick - 1) / 240.0) * unit / divisions;
    Some(p.bar_to_beats(f64::from(bar - 1)) + local)
}

pub fn show(ctx: &egui::Context, p: &mut Project, state: &mut GoToPosition) {
    if !state.open {
        return;
    }
    let mut result = None;
    let modal = egui::Modal::new(egui::Id::unique("go_to_position")).show(ctx, |ui| {
        ui.set_width(300.0);
        ui.heading(tr("Go to Position…"));
        ui.label(tr("Position"));
        let field = ui.add(
            egui::TextEdit::singleline(&mut state.text)
                .hint_text("001 1 1 001")
                .desired_width(280.0),
        );
        if state.fresh {
            field.request_focus();
            state.fresh = false;
        }
        let valid = locate(p, &state.text);
        if valid.is_none() {
            ui.colored_label(egui::Color32::LIGHT_RED, tr("Invalid position"));
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Cancel")).clicked() {
                result = Some(None);
            }
            if ui
                .add_enabled(valid.is_some(), egui::Button::new(tr("OK")))
                .clicked()
                || valid.is_some() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                result = Some(valid);
            }
        });
    });
    if modal.should_close() && result.is_none() {
        result = Some(None);
    }
    if let Some(result) = result {
        state.open = false;
        if let Some(beat) = result {
            // EngineSync detects the changed position and seeks without changing playback state.
            p.position_beats = beat;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locates_bar_beat_division_and_tick_in_mixed_meter() {
        let mut p = Project::empty();
        p.set_signature_from(2, (6, 8));
        assert_eq!(locate(&p, "2"), Some(4.0));
        assert_eq!(locate(&p, "2 4"), Some(5.5));
        assert_eq!(locate(&p, "2.4.2.1"), Some(5.75));
        assert!(locate(&p, "2 7").is_none());
        assert!(locate(&p, "2 4 3").is_none());
        assert!(locate(&p, "0").is_none());
        assert!(locate(&p, "1 1 1 241").is_none());
        assert!(locate(&p, "1000001").is_none());
        assert!(locate(&p, "1 xx").is_none());
    }
    #[test]
    fn opening_does_not_change_position_or_transport() {
        let mut p = Project::demo();
        p.position_beats = 4.25;
        p.playing = true;
        let mut view = GoToPosition::default();
        view.open(&p);
        assert!(view.open);
        assert_eq!(locate(&p, &view.text), Some(4.25));
        assert!(p.playing);
    }
}
