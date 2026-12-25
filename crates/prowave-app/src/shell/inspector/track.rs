//! The Track Inspector.

use gpui::{div, Div, IntoElement, ParentElement, SharedString, Styled};
use prowave_document::model::{Track, TrackKind};
use prowave_studio::inspector::choices::channel_text;
use prowave_studio::inspector::instrument;
use prowave_studio::inspector::number::{SoundNum, TrackNum, PIANO_ROWS, SAMPLER_ROWS};
use prowave_ui_kit::dp;

use super::rows::{check, dim, head, line, number, popup, HEAD_H, ROW_H, VALUE_W};
use super::InspectorMenu;
use crate::shell::choices::say;
use crate::shell::controls::Param;
use crate::shell::tracks::icons;
use crate::shell::Look;

/// The room the track icon takes.
const ICON_ROW_H: f32 = 30.0;

struct Builder<'a, 'b> {
    look: &'a Look<'b>,
    track: usize,
    rows: Div,
    height: f32,
}

impl Builder<'_, '_> {
    fn row(&mut self, row: Div, height: f32) {
        self.rows = std::mem::replace(&mut self.rows, div()).child(row);
        self.height += height;
    }

    fn add(&mut self, label: &str, enabled: bool, field: impl IntoElement) {
        let row = line(self.look, label, enabled, field);
        self.row(row, ROW_H);
    }

    fn popup(
        &mut self,
        label: &str,
        id: &'static str,
        text: impl Into<SharedString>,
        menu: InspectorMenu,
    ) {
        let field = popup(self.look, id, label, text, true, menu);
        self.add(label, true, field);
    }

    fn dim(&mut self, label: &str, id: &'static str, text: impl Into<SharedString>) {
        self.add(label, false, dim(id, label, text));
    }

    fn sound(&mut self, label: &str, id: String, num: SoundNum, t: &Track) {
        let Some(n) = num.get(t) else {
            return;
        };
        let id = SharedString::from(id);
        let field = number(self.look, id, n, Param::Sound(self.track, num), VALUE_W);
        self.add(label, true, field);
    }

    fn play(&mut self, label: &str, id: &'static str, num: TrackNum, t: &Track) {
        let n = num.get(&t.params);
        let field = number(self.look, id, n, Param::TrackPlay(self.track, num), VALUE_W);
        self.add(label, true, field);
    }

    /// The two ends of a range, side by side.
    fn limits(&mut self, label: &str, ends: [(&'static str, TrackNum); 2], t: &Track) {
        let half = (VALUE_W - 4.0) / 2.0;
        let fields = ends
            .into_iter()
            .fold(div().flex().gap(dp(4.0)), |row, (id, num)| {
                let n = num.get(&t.params);
                let param = Param::TrackPlay(self.track, num);
                row.child(number(self.look, id, n, param, half))
            });
        self.add(label, true, fields);
    }

    fn audio(&mut self, t: &Track) {
        self.dim("Freeze Mode:", "freeze", say("Pre Fader"));
        let qref = check(self.look, "qref", "Q-Reference:", true, false, |_| {});
        self.add("Q-Reference:", false, qref);
        let mode = match t.params.flex_mode {
            None => say("Off"),
            Some(mode) => prowave_studio::flex_edit::mode_label(mode).into(),
        };
        let menu = InspectorMenu::Flex(self.track);
        self.popup("Flex Mode:", "flex", mode, menu);
    }

    /// Where an External MIDI track's notes go: a port and a channel, and the sound asked of it.
    fn external(&mut self, t: &Track) {
        let port = t.midi_port.clone();
        let port = port.map_or_else(|| say("No Port"), SharedString::from);
        let menu = InspectorMenu::MidiOutPort(self.track);
        self.popup("MIDI Out Port:", "midi_out_port", port, menu);
        for (label, id, num) in [
            (
                "MIDI Out Channel:",
                "midi_out_channel",
                SoundNum::MidiChannel,
            ),
            ("MIDI Program:", "midi_out_program", SoundNum::MidiProgram),
            ("MIDI Bank:", "midi_out_bank", SoundNum::MidiBank),
        ] {
            self.sound(label, id.to_string(), num, t);
        }
    }

    /// The instrument, its dials under it.
    fn instrument(&mut self, t: &Track) {
        let shown = SharedString::from(instrument::shown(t));
        let menu = InspectorMenu::Instrument(self.track);
        self.popup("SoundFont:", "soundfont", shown, menu);
        for (row, &(dial, name, ..)) in PIANO_ROWS.iter().enumerate() {
            self.sound(name, format!("piano{dial}"), SoundNum::Piano(row), t);
        }
        for (row, &(dial, name, ..)) in SAMPLER_ROWS.iter().enumerate() {
            self.sound(name, format!("sampler{dial}"), SoundNum::Sampler(row), t);
        }
        self.sound("Root Key:", "sampler_root".into(), SoundNum::RootKey, t);
        self.sound("Loop:", "sampler_loop".into(), SoundNum::SampleLoop, t);
    }

    fn midi(&mut self, t: &Track) {
        let external = t.kind == TrackKind::ExternalMidi;
        if external {
            self.external(t);
        } else {
            self.instrument(t);
        }
        let port = t.midi_in_port.clone();
        let port = port.map_or_else(|| say("All"), SharedString::from);
        let menu = InspectorMenu::MidiInPort(self.track);
        self.popup("MIDI In Port:", "midi_in_port", port, menu);
        let channel = SharedString::from(channel_text(t.params.midi_in_channel));
        let menu = InspectorMenu::MidiInChannel(self.track);
        self.popup("MIDI In Channel:", "midi_in_channel", channel, menu);
        if !external {
            self.dim("MIDI Out Channel:", "out_channel", say("All"));
        }
        self.dim("Freeze Mode:", "freeze", say("Pre Fader"));
        self.play("Transpose:", "track_transpose", TrackNum::Transpose, t);
        self.play("Velocity:", "track_velocity", TrackNum::Velocity, t);
        let keys = [("key_lo", TrackNum::KeyLow), ("key_hi", TrackNum::KeyHigh)];
        self.limits("Key Limit:", keys, t);
        let velocities = [("vel_lo", TrackNum::VelLow), ("vel_hi", TrackNum::VelHigh)];
        self.limits("Vel Limit:", velocities, t);
        self.play("Delay:", "track_delay", TrackNum::Delay, t);
        for (label, id) in [("No Transpose:", "no_transpose"), ("No Reset:", "no_reset")] {
            let box_ = check(self.look, id, label, false, false, |_| {});
            self.add(label, false, box_);
        }
        self.dim("Staff Style:", "staff", say("Auto"));
        self.dim("Articulation Set:", "artic", "");
    }
}

/// The box of track `i` and its height in points.
pub(super) fn section(look: &Look, i: usize) -> (Div, f32) {
    let p = look.project();
    let t = &p.tracks[i];
    let open = look.view().inspector.track_open;
    let title = format!("{} {}", say("Track:"), t.name).into();
    let title = head(look, "track-head", title, open, |s| {
        s.ui.inspector.track_open = !s.ui.inspector.track_open;
    });
    let column = div().flex().flex_col().flex_shrink_0().child(title);
    if !open {
        return (column, HEAD_H);
    }
    let mut b = Builder {
        look,
        track: i,
        rows: div().flex().flex_col().flex_shrink_0(),
        height: 0.0,
    };
    let kind = prowave_document::track_icons::track_icon(t);
    let square = div()
        .flex()
        .items_center()
        .size(dp(26.0))
        .child(icons::icon(kind, 26.0));
    let row = line(look, "Icon:", true, square).h(dp(ICON_ROW_H));
    b.row(row, ICON_ROW_H);
    b.dim("Channel:", "channel", p.channel_name(i));
    if t.kind == TrackKind::Audio {
        b.audio(t);
    } else {
        b.midi(t);
    }
    let height = HEAD_H + b.height + 4.0;
    (column.child(b.rows).child(div().h(dp(4.0))), height)
}
