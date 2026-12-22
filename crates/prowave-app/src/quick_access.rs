//! Mix > Automation Quick Access (Logic): one knob or fader of a MIDI controller, learned once,
//! moves whatever parameter the selected track's automation shows. In Touch, Latch and Write it
//! writes that parameter, as if its control on screen were held.

use std::path::PathBuf;
use std::time::Duration;
use web_time::Instant;

use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::model::{AutoTarget, Project};
use crate::UiState;

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &[],
    apply,
    show,
    ..Feature::NONE
};

const LABELS: &[&str] = &["Automation Quick Access…"];

/// A controller does not say when it is let go: the parameter counts as released this long
/// after its last message.
const RELEASE: Duration = Duration::from_millis(500);

/// A Control Change: channel (0 to 15), controller number, value (0 to 127).
pub type Controller = (u8, u8, u8);

/// The Control Change in a raw MIDI message. The sustain pedal is left to the instruments.
pub fn controller(msg: &[u8]) -> Option<Controller> {
    match *msg {
        [status, number, value, ..]
            if status & 0xf0 == 0xb0
                && number < 120
                && value < 128
                && number != crate::recorder::SUSTAIN =>
        {
            Some((status & 0x0f, number, value))
        }
        _ => None,
    }
}

#[derive(Default)]
pub struct QuickAccess {
    /// The channel and number of the learned controller.
    pub learned: Option<(u8, u8)>,
    /// The next controller that moves is learned.
    pub learning: bool,
    /// The setup window is open.
    pub open: bool,
    /// The parameter being moved, on which track, and when it last did.
    held: Option<(usize, AutoTarget, Instant)>,
}

impl QuickAccess {
    fn parse(text: &str) -> Option<(u8, u8)> {
        let (channel, number) = text.trim().strip_prefix("cc=")?.split_once(',')?;
        let (channel, number) = (channel.parse::<u8>().ok()?, number.parse::<u8>().ok()?);
        (channel < 16 && number < 120).then_some((channel, number))
    }

    /// The setup with the saved controller.
    pub fn load() -> Self {
        let learned = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|text| Self::parse(&text));
        Self {
            learned,
            ..Self::default()
        }
    }

    /// Best effort. Tests write nothing.
    fn save(&self) {
        if cfg!(test) {
            return;
        }
        let Some(file) = file() else { return };
        let text = self
            .learned
            .map_or_else(String::new, |(c, n)| format!("cc={c},{n}\n"));
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text));
        if let Err(e) = result {
            tracing::warn!("could not save the Automation Quick Access controller: {e}");
        }
    }

    /// Whether a parameter is held, so another frame is needed to let go of it.
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// Takes the controller messages of a frame and lets go of a parameter whose controller
    /// stopped moving.
    pub fn update(&mut self, p: &mut Project, events: &[Controller], now: Instant) {
        for &(channel, number, value) in events {
            if self.learning {
                self.learned = Some((channel, number));
                self.learning = false;
                self.save();
                continue;
            }
            if self.learned != Some((channel, number)) {
                continue;
            }
            let i = p.selected_track;
            let Some(t) = p.tracks.get_mut(i) else {
                continue;
            };
            let target = t.auto.shown;
            if !crate::automation::editable(t, target) {
                continue;
            }
            let to = crate::automation::value_of(target, f32::from(value) / 127.0);
            crate::automation::moved(t, target, to);
            if self
                .held
                .is_some_and(|(j, held, _)| (j, held) != (i, target))
            {
                self.release(p);
            }
            self.held = Some((i, target, now));
        }
        if self
            .held
            .is_some_and(|(_, _, at)| now.duration_since(at) >= RELEASE)
        {
            self.release(p);
        }
    }

    fn release(&mut self, p: &mut Project) {
        let Some((i, target, _)) = self.held.take() else {
            return;
        };
        let (beat, playing) = (p.position_beats, p.playing);
        if let Some(t) = p.tracks.get_mut(i) {
            crate::automation::released(t, target, beat, playing);
        }
    }
}

fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("quick_access.txt"))
}

fn apply(_label: &str, _p: &mut Project, s: &mut UiState) {
    s.quick_access.open = !s.quick_access.open;
    s.quick_access.learning = false;
}

fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let q = &mut s.quick_access;
    if !q.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("Automation Quick Access"))
        .id(egui::Id::unique("quick_access"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(match q.learned {
                Some((channel, number)) => trf(
                    "Controller {} on channel {}",
                    &[&number, &(u16::from(channel) + 1)],
                ),
                None => tr("No controller is assigned.").to_string(),
            });
            if q.learning {
                ui.label(tr("Move a knob or fader of your controller now."));
            }
            if let Some(t) = p.tracks.get(p.selected_track) {
                let name = crate::automation::lane_label(t, t.auto.shown);
                ui.weak(trf("It moves: {} – {}", &[&t.name, &name]));
            }
            ui.horizontal(|ui| {
                let text = if q.learning {
                    tr("Cancel")
                } else {
                    tr("Learn")
                };
                if ui.button(text).clicked() {
                    q.learning = !q.learning;
                }
                if ui
                    .add_enabled(q.learned.is_some(), egui::Button::new(tr("Forget")))
                    .clicked()
                {
                    q.learned = None;
                    q.save();
                }
            });
        });
    if !open {
        q.open = false;
        q.learning = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AutoMode;

    #[test]
    fn only_control_changes_are_controllers() {
        assert_eq!(controller(&[0xb2, 74, 100]), Some((2, 74, 100)));
        assert_eq!(controller(&[0x90, 74, 100]), None);
        assert_eq!(controller(&[0xb0, 64, 127]), None, "the sustain pedal");
        assert_eq!(controller(&[0xb0, 74]), None);
        assert_eq!(QuickAccess::parse("cc=2,74\n"), Some((2, 74)));
        assert_eq!(QuickAccess::parse("cc=99,74\n"), None);
    }

    #[test]
    fn the_learned_controller_moves_and_writes_the_shown_parameter() {
        let mut p = Project::empty();
        p.tracks[0].auto.mode = AutoMode::Touch;
        p.tracks[0].auto.shown = AutoTarget::Pan;
        p.tracks[0].auto.pan = vec![crate::model::AutoPoint::new(0.0, 0.0)];
        p.selected_track = 0;
        p.playing = true;
        p.position_beats = 4.0;
        let mut q = QuickAccess {
            learning: true,
            ..QuickAccess::default()
        };
        let start = Instant::now();
        q.update(&mut p, &[(0, 74, 10)], start);
        assert_eq!(q.learned, Some((0, 74)));
        assert_eq!(p.tracks[0].pan, 0.0, "learning moves nothing");
        q.update(&mut p, &[(0, 75, 127), (0, 74, 127)], start);
        assert_eq!(p.tracks[0].pan, 1.0);
        assert_eq!(p.tracks[0].auto.held, Some(AutoTarget::Pan));
        crate::automation::tick(&mut p);
        p.position_beats = 5.0;
        crate::automation::tick(&mut p);
        q.update(&mut p, &[], start + RELEASE);
        assert!(!q.holding());
        assert_eq!(p.tracks[0].auto.held, None);
        let written = prowave_engine::lane_value(&p.tracks[0].auto.pan, 4.5);
        assert_eq!(written, Some(1.0));
    }
}
