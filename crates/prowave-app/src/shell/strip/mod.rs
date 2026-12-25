//! A channel strip, the same in the Mixer and the inspector: which rows it has, how tall they
//! are, and its frame. The rows themselves are in the modules beside this one.

mod bottom;
mod inserts;
mod route;
mod top;

use gpui::{div, Div, InteractiveElement, MouseButton, ParentElement, Rgba, SharedString, Styled};
use prowave_document::fader::{db_to_frac, frac_to_db};
use prowave_document::model::{Track, TrackKind};
use prowave_studio::mixer::components::{Hidden, Part};
use prowave_studio::mixer::edit;
use prowave_ui_kit::{dp, DpStyled, Metrics, Slot, Taper};

use super::choices::say;
use super::{rename, Look, StripKey};

/// The height of each row, so that the Mixer's labels line up with the strips.
pub(super) const SETTING_H: f32 = 18.0;
pub(super) const GR_H: f32 = 10.0;
pub(super) const EQ_H: f32 = 28.0;
pub(super) const MIDI_H: f32 = 18.0;
pub(super) const INPUT_H: f32 = 18.0;
pub(super) const SENDS_H: f32 = 18.0;
pub(super) const OUTPUT_H: f32 = 18.0;
pub(super) const GROUP_H: f32 = 18.0;
pub(super) const AUTO_H: f32 = 18.0;
pub(super) const ICON_H: f32 = 26.0;
pub(super) const PAN_H: f32 = 40.0;
pub(super) const DB_H: f32 = 18.0;
pub(super) const ARM_H: f32 = 16.0;
pub(super) const MUTE_H: f32 = 20.0;
/// The room between the M and S buttons and the name.
const NAME_GAP: f32 = 3.0;
/// The shortest fader and meter a strip is laid out for, as in the egui app.
pub(super) const MIN_FADER_H: f32 = 72.0;
/// The Audio FX slots a strip shows where there is room, as Logic's does.
const FULL_SLOTS: usize = 5;
/// The room a fader keeps before empty slots take more.
const ROOMY_FADER_H: f32 = 140.0;

/// Which rows a strip has, shared by the strips and the Mixer's labels.
#[derive(Clone, Copy)]
pub(super) struct Rows {
    pub inserts: usize,
    pub sends: usize,
    /// View > Channel Strip Components.
    pub hidden: Hidden,
    /// The track icon: the inspector's strips have none.
    pub icon: bool,
}

impl Rows {
    pub(super) fn shows(self, part: Part) -> bool {
        !self.hidden.has(part) && (part != Part::Icon || self.icon)
    }

    /// The height of a row, 0 when it is not shown.
    pub(super) fn height(self, part: Part, m: &Metrics) -> f32 {
        if !self.shows(part) {
            return 0.0;
        }
        match part {
            Part::Setting => SETTING_H,
            Part::GainReduction => GR_H,
            Part::Eq => EQ_H,
            Part::MidiFx => MIDI_H,
            Part::Input => INPUT_H,
            Part::AudioFx => self.inserts as f32 * m.slot_pitch,
            Part::Sends => self.sends as f32 * SENDS_H,
            Part::Output => OUTPUT_H,
            Part::Group => GROUP_H,
            Part::Automation => AUTO_H,
            Part::Icon => ICON_H,
            Part::Pan => PAN_H,
        }
    }

    /// The height of everything above the dB figures.
    pub(super) fn above(self, m: &Metrics) -> f32 {
        Part::ALL.iter().map(|&part| self.height(part, m)).sum()
    }

    /// The height of R I, M S and the name under the fader.
    pub(super) fn below(m: &Metrics) -> f32 {
        ARM_H + MUTE_H + NAME_GAP + m.name_block_h
    }

    /// The height of a whole strip with the shortest fader.
    pub(super) fn need(self, m: &Metrics) -> f32 {
        self.above(m) + DB_H + MIN_FADER_H + Self::below(m)
    }

    /// The rows of strips `height` points tall: up to `inserts` and `sends` as far as there is
    /// room, then more empty Audio FX slots while the fader stays long.
    pub(super) fn fitting(
        height: f32,
        m: &Metrics,
        inserts: usize,
        sends: usize,
        hidden: Hidden,
        icon: bool,
    ) -> Self {
        let mut rows = Self {
            inserts: inserts.clamp(1, 2),
            sends: sends.min(1),
            hidden,
            icon,
        };
        while rows.sends < sends && rows.need(m) + SENDS_H <= height {
            rows.sends += 1;
        }
        while rows.inserts < inserts && rows.need(m) + m.slot_pitch <= height {
            rows.inserts += 1;
        }
        let roomy = height - (ROOMY_FADER_H - MIN_FADER_H);
        while rows.inserts < FULL_SLOTS && rows.need(m) + m.slot_pitch <= roomy {
            rows.inserts += 1;
        }
        rows
    }
}

/// The law of the fader and of the meter beside it.
pub(super) fn db_taper() -> Taper {
    Taper::mapped(db_to_frac, frac_to_db)
}

fn row(height: f32) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .h(dp(height))
        .px(dp(4.0))
}

/// A slot with nothing to ask of it.
fn blank(look: &Look, color: Rgba) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w_full()
        .h(dp(look.m.slot_h))
        .rounded(dp(look.m.radius - 1.0))
        .bg(color)
        .text_size(dp(10.5))
}

/// The ids of one strip's controls: the same strip is in the Mixer and in the inspector.
#[derive(Clone, Copy)]
pub(super) struct Ids {
    pub place: &'static str,
    pub key: StripKey,
}

impl Ids {
    pub(super) fn id(self, what: &str) -> SharedString {
        let strip = match self.key {
            StripKey::StereoOut => "out".into(),
            StripKey::Master => "master".into(),
            StripKey::Track(track) => format!("t{track}"),
        };
        format!("{}-{strip}-{what}", self.place).into()
    }

    /// The inspector's strips name their empty slots, and write "Stereo Out" in full.
    fn inspector(self) -> bool {
        self.place == "inspector"
    }

    /// An empty slot of this strip.
    fn slot(self, what: &str, placeholder: &'static str) -> Slot {
        Slot::new(self.id(what), say(placeholder)).captioned(self.inspector())
    }
}

/// The track of the strip, if it is a track's.
fn track<'a>(look: &Look<'a>, key: StripKey) -> Option<(usize, &'a Track)> {
    match key {
        StripKey::Track(i) => look.project().tracks.get(i).map(|t| (i, t)),
        _ => None,
    }
}

/// Whether the strip makes no sound.
fn inactive(look: &Look, key: StripKey) -> bool {
    track(look, key).is_some_and(|(i, _)| edit::silent(look.project(), i))
}

/// The colour of the name block and of the icon.
fn color(look: &Look, key: StripKey) -> Rgba {
    match track(look, key) {
        Some((_, t)) => {
            let [r, g, b] = [t.color.0, t.color.1, t.color.2].map(u32::from);
            gpui::rgb((r << 16) | (g << 8) | b)
        }
        None if key == StripKey::StereoOut => look.theme.strip_output,
        None => look.theme.strip_master,
    }
}

/// The strip of `key` at `place` ("mixer" or "inspector"), `width` points wide.
pub(super) fn strip(
    look: &Look,
    place: &'static str,
    key: StripKey,
    rows: Rows,
    width: f32,
) -> Div {
    let t = look.theme;
    let ids = Ids { place, key };
    let ui = look.view();
    let selected = place == "mixer"
        && matches!(key, StripKey::Track(i)
            if i == look.project().selected_track || ui.tracks.track_extra.contains(&i));
    let vca = track(look, key).is_some_and(|(_, t)| t.kind == TrackKind::Vca);
    let frame = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(width))
        .h_full()
        .overflow_hidden()
        .border_r_dp(1.0)
        .border_color(t.strip_line);
    let frame = if selected {
        frame.bg(t.control_bar)
    } else {
        frame
    };
    // Logic rings the Stereo Out's strip.
    let frame = if key == StripKey::StereoOut && place == "mixer" {
        frame.border_dp(1.0).border_color(t.auto_output_line)
    } else {
        frame
    };
    // A press that reaches the strip itself selects its track: the controls keep theirs.
    let frame = match key {
        StripKey::Track(i) => frame.on_mouse_down(MouseButton::Left, look_select(look, i)),
        _ => frame,
    };
    let frame = if vca {
        // A VCA strip is a fader with Mute and Solo: none of the channel strip's slots.
        Part::ALL
            .into_iter()
            .filter(|&part| rows.shows(part))
            .fold(frame, |frame, part| match part {
                Part::Setting => frame.child(row(rows.height(part, &look.m)).child(say("VCA"))),
                Part::Icon => frame.child(route::icon_row(look, ids)),
                _ => frame.child(row(rows.height(part, &look.m))),
            })
    } else {
        Part::ALL
            .into_iter()
            .filter(|&part| rows.shows(part))
            .fold(frame, |frame, part| match part {
                Part::Setting => frame.child(top::setting(look, ids)),
                Part::GainReduction => frame.child(top::gain_reduction(look, ids)),
                Part::Eq => frame.child(top::eq(look, ids)),
                Part::MidiFx => frame.child(top::midi_fx(look, ids)),
                Part::Input => frame.child(top::input(look, ids)),
                Part::AudioFx => frame.child(inserts::inserts(look, ids, rows)),
                Part::Sends => frame.child(inserts::sends(look, ids, rows)),
                Part::Output => frame.child(route::output(look, ids)),
                Part::Group => frame.child(route::group(look, ids)),
                Part::Automation => frame.child(route::automation(look, ids)),
                Part::Icon => frame.child(route::icon_row(look, ids)),
                Part::Pan => frame.child(bottom::pan(look, ids)),
            })
    };
    frame
        .child(bottom::readouts(look, ids))
        .child(div().flex_1().min_h_0().child(bottom::fader(look, ids)))
        .child(bottom::arm(look, ids))
        .child(bottom::mutes(look, ids))
        .child(
            row(look.m.name_block_h)
                .mt(dp(NAME_GAP))
                .bg(color(look, key))
                .text_size(dp(10.5))
                // Two lines, as Logic's strips have.
                .child(
                    rename::name(look, place, key)
                        .justify_center()
                        .text_center()
                        .whitespace_normal()
                        .text_ellipsis()
                        .line_clamp(2)
                        .line_height(dp(13.0)),
                ),
        )
}

/// Selects the track of a strip, alone, as a click on it does. The extra selection stays when
/// the track was already the selected one, as in the egui app.
fn look_select(
    look: &Look,
    track: usize,
) -> impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) {
    let act = look.act(move |session| {
        if session.project.selected_track != track {
            session.project.selected_track = track;
            session.ui.tracks.track_extra.clear();
        }
    });
    move |_, window, cx| act(window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taller_strip_has_more_rows_and_never_more_than_it_wants() {
        let m = Metrics::LOGIC;
        let rows = |height, inserts, sends| {
            Rows::fitting(height, &m, inserts, sends, Hidden::default(), true)
        };
        let least = rows(100.0, 8, 4);
        assert_eq!((least.inserts, least.sends), (2, 1));
        let tall = rows(2000.0, 8, 4);
        assert_eq!((tall.inserts, tall.sends), (8, 4));
        let few = rows(2000.0, 1, 0);
        assert_eq!((few.inserts, few.sends), (5, 0), "empty slots as Logic's");
        let wanted = rows(rows(2000.0, 8, 4).need(&m), 8, 4);
        assert_eq!((wanted.inserts, wanted.sends), (8, 4));
    }

    #[test]
    fn hidden_rows_take_no_room() {
        let m = Metrics::LOGIC;
        let mut hidden = Hidden::default();
        let all = Rows::fitting(2000.0, &m, 1, 1, hidden, true);
        hidden.toggle(Part::Eq);
        let less = Rows::fitting(2000.0, &m, 1, 1, hidden, false);
        assert_eq!(all.above(&m) - less.above(&m), EQ_H + ICON_H);
    }
}
