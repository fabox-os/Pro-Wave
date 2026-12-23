//! The Step Input Keyboard: a window and key commands that write notes into a MIDI region at the
//! playhead, one step at a time.
use super::common::span;
use super::Reg;
use crate::i18n::{tr, trf};
use crate::keys::command::{Command, Scope};
use crate::keys::{Key, Modifiers};
use crate::model::{Note, Project, TrackKind};
use crate::UiState;

const GROUP: &str = "Step Input Keyboard";
const SHIFT: Modifiers = Modifiers::SHIFT;
const PLAIN: Modifiers = Modifiers::NONE;

/// What the keyboard writes next.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct StepInput {
    pub open: bool,
    /// The octave of the letter keys: 3 is Logic's C3, MIDI note 60.
    pub octave: i8,
    /// The note value: 1, 2, 4, 8, 16, 32, 64 or 128.
    pub value: u16,
    pub triplet: bool,
    pub dotted: bool,
    pub velocity: u8,
    /// Notes stay at the playhead, to build a chord.
    pub chord: bool,
    /// The semitone Next Note Will Be Sharp (or Flat) adds to one note.
    pub accidental: i8,
    /// Note starts go to the note value's grid.
    pub quantize: bool,
    /// The note just written, for the window to sound.
    pub sound: Option<u8>,
}

impl Default for StepInput {
    fn default() -> Self {
        Self {
            open: false,
            octave: 3,
            value: 16,
            triplet: false,
            dotted: false,
            velocity: 80,
            chord: false,
            accidental: 0,
            quantize: false,
            sound: None,
        }
    }
}

impl StepInput {
    /// The length of one step, in quarter notes.
    pub(crate) fn step_beats(&self) -> f64 {
        let mut beats = 4.0 / f64::from(self.value.max(1));
        if self.triplet {
            beats *= 2.0 / 3.0;
        }
        if self.dotted {
            beats *= 1.5;
        }
        beats
    }
}

const NOTES: [(&str, &str, Key); 12] = [
    ("step.c", "Note C", Key::A),
    ("step.c_sharp", "Note C#", Key::W),
    ("step.d", "Note D", Key::S),
    ("step.d_sharp", "Note D#", Key::E),
    ("step.e", "Note E", Key::D),
    ("step.f", "Note F", Key::F),
    ("step.f_sharp", "Note F#", Key::T),
    ("step.g", "Note G", Key::G),
    ("step.g_sharp", "Note G#", Key::Y),
    ("step.a", "Note A", Key::H),
    ("step.a_sharp", "Note A#", Key::U),
    ("step.b", "Note B", Key::J),
];
const VALUES: [u16; 8] = [1, 2, 4, 8, 16, 32, 64, 128];
const NUMBERS: [Key; 8] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
];
/// Logic's velocities ppp to fff and their keys.
const VELOCITIES: [(&str, u8, &str, Key); 8] = [
    ("step.ppp", 16, "Velocity 16 (ppp)", Key::C),
    ("step.pp", 32, "Velocity 32 (pp)", Key::V),
    ("step.p", 48, "Velocity 48 (p)", Key::B),
    ("step.mp", 64, "Velocity 64 (mp)", Key::N),
    ("step.mf", 80, "Velocity 80 (mf)", Key::M),
    ("step.f_velocity", 96, "Velocity 96 (f)", Key::Comma),
    ("step.ff", 112, "Velocity 112 (ff)", Key::Period),
    ("step.fff", 127, "Velocity 127 (fff)", Key::Slash),
];

pub(super) fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::StepInput);
    notes(&mut reg);
    settings(&mut reg);
}

fn notes(reg: &mut Reg) {
    let writes: [fn(&mut Project, &mut UiState); 12] = [
        |p, s| note(p, s, 0),
        |p, s| note(p, s, 1),
        |p, s| note(p, s, 2),
        |p, s| note(p, s, 3),
        |p, s| note(p, s, 4),
        |p, s| note(p, s, 5),
        |p, s| note(p, s, 6),
        |p, s| note(p, s, 7),
        |p, s| note(p, s, 8),
        |p, s| note(p, s, 9),
        |p, s| note(p, s, 10),
        |p, s| note(p, s, 11),
    ];
    for ((id, title, key), write) in NOTES.into_iter().zip(writes) {
        reg.cmd(id, title, write).key(PLAIN, key);
    }
    reg.cmd("step.rest", "Rest", |p, s| {
        let by = settings_of(s).step_beats();
        p.position_beats += by;
    })
    .key(PLAIN, Key::Space)
    .repeats();
    reg.cmd("step.back", "Step Backward", |p, s| {
        let by = settings_of(s).step_beats();
        p.position_beats = (p.position_beats - by).max(0.0);
    })
    .key(PLAIN, Key::ArrowLeft)
    .repeats();
    reg.cmd("step.forward", "Step Forward", |p, s| {
        let by = settings_of(s).step_beats();
        p.position_beats += by;
    })
    .key(PLAIN, Key::ArrowRight)
    .repeats();
    reg.cmd("step.sustain", "Sustain Inserted Notes", sustain)
        .repeats();
    reg.cmd("step.delete", "Delete - Step Input", delete)
        .mac_key(Modifiers::CTRL, Key::Delete);
}

fn settings(reg: &mut Reg) {
    reg.cmd("step.sharp", "Next Note Will Be Sharp", |_, s| {
        settings_of(s).accidental = 1;
    })
    .key(SHIFT, Key::Num3);
    reg.cmd("step.flat", "Next Note Will Be Flat", |_, s| {
        settings_of(s).accidental = -1;
    })
    .key(SHIFT, Key::B);
    reg.cmd("step.chord", "Chord Mode", |p, s| {
        let st = settings_of(s);
        st.chord = !st.chord;
        // Leaving a chord moves past it.
        if !st.chord {
            p.position_beats += st.step_beats();
        }
    })
    .key(PLAIN, Key::Backtick);
    reg.cmd("step.octave_down_2", "Octave - 2", |_, s| octave(s, -2))
        .key(SHIFT, Key::Z);
    reg.cmd("step.octave_down", "Octave - 1", |_, s| octave(s, -1))
        .key(PLAIN, Key::Z);
    reg.cmd("step.octave_up", "Octave + 1", |_, s| octave(s, 1))
        .key(PLAIN, Key::X);
    reg.cmd("step.octave_up_2", "Octave + 2", |_, s| octave(s, 2))
        .key(SHIFT, Key::X);
    reg.numbered(
        "step.value_",
        "Step Input: 1/{} Note",
        VALUES,
        |n| n.to_string(),
        |_, s, n| settings_of(s).value = n,
    )
    .keys_for_last(&NUMBERS.map(|k| (PLAIN, k)));
    reg.cmd("step.triplet", "Triplets On/Off", |_, s| {
        let st = settings_of(s);
        st.triplet = !st.triplet;
    })
    .key(PLAIN, Key::Num9);
    reg.cmd("step.dotted", "Dotted Note Values On/Off", |_, s| {
        let st = settings_of(s);
        st.dotted = !st.dotted;
    })
    .key(PLAIN, Key::Num0);
    let sets: [fn(&mut Project, &mut UiState); 8] = [
        |_, s| velocity(s, 0),
        |_, s| velocity(s, 1),
        |_, s| velocity(s, 2),
        |_, s| velocity(s, 3),
        |_, s| velocity(s, 4),
        |_, s| velocity(s, 5),
        |_, s| velocity(s, 6),
        |_, s| velocity(s, 7),
    ];
    for ((id, _, title, key), set) in VELOCITIES.into_iter().zip(sets) {
        reg.cmd(id, title, set).key(PLAIN, key);
    }
    reg.cmd("step.quantize", "Quantize Note Starts On/Off", |_, s| {
        let st = settings_of(s);
        st.quantize = !st.quantize;
    })
    .key(PLAIN, Key::Q);
}

fn settings_of(s: &mut UiState) -> &mut StepInput {
    &mut s.key_commands.memory.step_input
}

fn octave(s: &mut UiState, by: i8) {
    let st = settings_of(s);
    st.octave = (st.octave + by).clamp(-2, 8);
}

fn velocity(s: &mut UiState, i: usize) {
    settings_of(s).velocity = VELOCITIES[i].1;
}

/// The MIDI region under the playhead on the selected track.
fn region_at_playhead(p: &Project) -> Option<usize> {
    let at = p.position_beats;
    let t = p.selected_track;
    p.tracks.get(t)?.regions.iter().position(|r| {
        r.audio.is_none()
            && r.generated.is_none()
            && r.folder.is_none()
            && p.region_start_beats(r) <= at + 1e-6
            && at < p.region_end_beats(r) - 1e-6
    })
}

/// Writes semitone `semitone` of the current octave at the playhead, and moves past it.
fn note(p: &mut Project, s: &mut UiState, semitone: i32) {
    let t = p.selected_track;
    let holds_midi = p
        .tracks
        .get(t)
        .is_some_and(|x| x.kind.has_regions() && x.kind != TrackKind::Audio);
    if !holds_midi {
        s.status = Some(tr("Select a software instrument track for step input").into());
        return;
    }
    let st = settings_of(s).clone();
    let step = st.step_beats();
    if st.quantize {
        p.position_beats = (p.position_beats / step).round() * step;
    }
    let r = match region_at_playhead(p) {
        Some(r) => r,
        None => {
            let bar = p.beats_to_bar(p.position_beats).floor() as f32 + 1.0;
            let Some(r) = p.add_midi_region(t, bar, 1.0) else {
                return;
            };
            r
        }
    };
    let pitch = (i32::from(st.octave) + 2) * 12 + semitone + i32::from(st.accidental);
    let pitch = pitch.clamp(0, 127) as u8;
    let (start, end) = span(p, (t, r));
    let at = p.position_beats;
    // The region grows to hold the note, to the next bar line.
    if at + step > end + 1e-6 {
        let bar = p.next_bar_start(at + step - 1e-3);
        p.tracks[t].regions[r].len_bars = (p.beats_to_bar(bar) - p.beats_to_bar(start)) as f32;
    }
    let notes = &mut p.tracks[t].regions[r].notes;
    notes.push(Note {
        start: (at - start) as f32,
        len: step as f32,
        pitch,
        vel: st.velocity,
        ..Default::default()
    });
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    p.song_rev += 1;
    if !st.chord {
        p.position_beats += step;
    }
    let st = settings_of(s);
    st.accidental = 0;
    st.sound = Some(pitch);
}

/// Lengthens the notes that end at the playhead by one step, and moves past it.
fn sustain(p: &mut Project, s: &mut UiState) {
    let by = settings_of(s).step_beats();
    let t = p.selected_track;
    let end = p.position_beats;
    let Some(r) = p.tracks.get(t).and_then(|track| {
        track.regions.iter().position(|r| {
            let start = p.region_start_beats(r);
            r.notes
                .iter()
                .any(|n| (start + f64::from(n.start + n.len) - end).abs() < 1e-3)
        })
    }) else {
        return;
    };
    let start = p.region_start_beats(&p.tracks[t].regions[r]);
    // The region grows to hold the longer notes, to the next bar line.
    if end + by > p.region_end_beats(&p.tracks[t].regions[r]) + 1e-6 {
        let bar = p.next_bar_start(end + by - 1e-3);
        p.tracks[t].regions[r].len_bars = (p.beats_to_bar(bar) - p.beats_to_bar(start)) as f32;
    }
    for n in &mut p.tracks[t].regions[r].notes {
        if (start + f64::from(n.start + n.len) - end).abs() < 1e-3 {
            n.len += by as f32;
        }
    }
    p.position_beats += by;
    p.song_rev += 1;
}

/// Steps back and removes the notes that start there.
fn delete(p: &mut Project, s: &mut UiState) {
    let by = settings_of(s).step_beats();
    p.position_beats = (p.position_beats - by).max(0.0);
    let Some(r) = region_at_playhead(p) else {
        return;
    };
    let t = p.selected_track;
    let from = (p.position_beats - span(p, (t, r)).0) as f32;
    p.tracks[t].regions[r]
        .notes
        .retain(|n| (n.start - from).abs() > 1e-3);
    p.song_rev += 1;
}

/// How long the window sounds a note it writes.
const SOUND_SECONDS: f64 = 0.3;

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
