//! The interface of [`prowave_studio::keys::cmds::step_input`].
pub(crate) use prowave_studio::keys::cmds::step_input::*;

use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;

/// Once per frame: the window while it is open, and the sound of the note just written.
pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    sound(ctx, p, s);
    if !s.key_commands.memory.step_input.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("Step Input Keyboard"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| window(ui, p, s));
    s.key_commands.memory.step_input.open &= open;
}

fn window(ui: &mut egui::Ui, p: &mut Project, s: &mut UiState) {
    let mut run = None;
    ui.horizontal(|ui| {
        for (i, (_, title, _)) in NOTES.iter().enumerate() {
            let name = title.trim_start_matches("Note ");
            if ui.button(name).clicked() {
                run = Some(i as i32);
            }
        }
    });
    if let Some(semitone) = run {
        note(p, s, semitone);
    }
    ui.horizontal(|ui| {
        let st = settings_of(s);
        for value in VALUES {
            ui.selectable_value(&mut st.value, value, format!("1/{value}"));
        }
    });
    ui.horizontal(|ui| {
        let st = settings_of(s);
        ui.toggle_value(&mut st.triplet, tr("Triplet"));
        ui.toggle_value(&mut st.dotted, tr("Dotted"));
        ui.toggle_value(&mut st.chord, tr("Chord Mode"));
        ui.toggle_value(&mut st.quantize, tr("Quantize"));
        ui.label(tr("Velocity"));
        ui.add(egui::DragValue::new(&mut st.velocity).range(1..=127));
        ui.label(tr("Octave"));
        ui.add(egui::DragValue::new(&mut st.octave).range(-2..=8));
    });
    let (bar, beat, division, tick) = p.bbdt(p.position_beats);
    let at = format!("{bar} {beat} {division} {tick}");
    ui.label(trf("Next note at {}", &[&at]));
}

/// Plays the note just written for a moment.
fn sound(ctx: &egui::Context, p: &Project, s: &mut UiState) {
    let now = ctx.input(|i| i.time);
    if let Some((pitch, until)) = s.key_commands.memory.sounding {
        if now >= until || s.key_commands.memory.step_input.sound.is_some() {
            s.audition.push(crate::piano_roll::Audition::Off { pitch });
            s.key_commands.memory.sounding = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
    if let Some(pitch) = s.key_commands.memory.step_input.sound.take() {
        let vel = s.key_commands.memory.step_input.velocity;
        let track = p.selected_track.min(usize::from(u16::MAX)) as u16;
        s.audition
            .push(crate::piano_roll::Audition::On { pitch, vel, track });
        s.key_commands.memory.sounding = Some((pitch, now + SOUND_SECONDS));
        ctx.request_repaint();
    }
}
