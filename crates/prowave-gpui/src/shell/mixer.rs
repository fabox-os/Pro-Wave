//! The Mixer pane: its menu bar, the column of row labels and the strips.

use gpui::{div, App, Div, InteractiveElement, ParentElement, Styled};
use prowave_document::fader::db_to_frac;
use prowave_document::model::{Project, TrackKind, MAX_SENDS};
use prowave_studio::keys::command::Scope;
use prowave_studio::mixer::components::Part;
use prowave_studio::mixer::{strip_keys, MixerMode};
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, scroll_area, Button, ButtonLook, DpStyled, Icon, Metrics, ScrollAxes};

use super::choices::Choice;
use super::parts::{caption, spacer, tool, toolbar};
use super::strip::{strip, Rows, ARM_H, DB_H, GROUP_H, INPUT_H, MUTE_H, OUTPUT_H, PAN_H, SENDS_H};
use super::toolbars::Toolbar;
use super::{Look, StripKey};

/// The dB figures beside the faders, after Logic.
const FIGURES: [(f32, &str); 9] = [
    (6.0, "6"),
    (3.0, "3"),
    (0.0, "0"),
    (-3.0, "-3"),
    (-6.0, "-6"),
    (-10.0, "-10"),
    (-20.0, "-20"),
    (-40.0, "-40"),
    (-60.0, "∞"),
];

/// The filter buttons of the menu bar, in the order of the view's filters.
pub(super) const FILTERS: [&str; 8] = [
    "Audio",
    "Inst",
    "Aux",
    "Bus",
    "Input",
    "Output",
    "Master/VCA",
    "MIDI",
];

/// The Audio FX and send rows that show all of every strip.
fn wanted(p: &Project, keys: &[StripKey]) -> (usize, usize) {
    keys.iter()
        .fold((0, 0), |(inserts, sends), &key| match key {
            StripKey::Track(i) => p.tracks.get(i).map_or((inserts, sends), |t| {
                let own = !matches!(t.kind, TrackKind::Aux | TrackKind::Vca);
                let room = |used: usize, most: usize| (used + 1).min(most);
                (
                    inserts.max(room(t.inserts.len(), prowave_engine::MAX_INSERTS)),
                    sends.max(if own {
                        room(t.sends.len(), MAX_SENDS)
                    } else {
                        0
                    }),
                )
            }),
            StripKey::StereoOut => {
                let used = (p.master_inserts.len() + 1).min(prowave_engine::MAX_INSERTS);
                (inserts.max(used), sends)
            }
            StripKey::Master => (inserts, sends),
        })
}

/// How much taller than usual the Mixer has to be to show every effect and send.
pub(super) fn extra_height(session: &Session, m: &Metrics) -> f32 {
    let p = &session.project;
    let (inserts, sends) = wanted(p, &strip_keys(p, &session.ui.mixer));
    inserts.saturating_sub(5) as f32 * m.slot_pitch + sends.saturating_sub(1) as f32 * SENDS_H
}

/// The strips area below the menu bar.
pub(super) fn mixer(look: &Look, cx: &App) -> Div {
    let t = look.theme;
    let height = look.layout.pane_h - look.m.toolbar_h;
    let keys = strip_keys(look.project(), &look.view().mixer);
    let (inserts, sends) = wanted(look.project(), &keys);
    let rows = Rows::fitting(height, look.m.slot_pitch, inserts, sends);
    let strips = div()
        .flex()
        .h_full()
        .children(keys.into_iter().map(|key| strip(look, "mixer", key, rows)));
    // The row names stay; the strips scroll sideways under the pointer.
    let area = div()
        .flex()
        .flex_1()
        .min_h_0()
        .child(labels(look, rows))
        .child(div().flex_1().min_w_0().h_full().child(scroll_area(
            "strips",
            &look.scrolls.mixer,
            ScrollAxes::Horizontal,
            strips,
            cx,
        )));
    let focus = look.on_shell(|shell, _, _| {
        shell.session.ui.key_commands.memory.focus = Some(Scope::Mixer);
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .h(dp(look.layout.pane_h))
        .bg(t.mixer_bg)
        .border_t_dp(1.0)
        .border_color(t.split)
        // The Mixer's own key commands come first from now on.
        .capture_any_mouse_down(move |_, window, cx| focus(window, cx))
        .child(bar(look))
        .child(area)
}

fn bar(look: &Look) -> Div {
    let w = look.layout.main_w;
    let v = &look.view().mixer;
    let mode = [
        ("Single", "single", MixerMode::Single),
        ("Tracks", "tracks", MixerMode::Tracks),
        ("All", "all", MixerMode::All),
    ]
    .into_iter()
    .fold(div().flex(), |row, (text, name, mode)| {
        let button = Button::new(name)
            .look(ButtonLook::Plain)
            .text(text)
            .width(52.0);
        row.child(look.toggle(button, v.mode == mode, move |s, _| s.ui.mixer.mode = mode))
    });
    let filters =
        FILTERS
            .into_iter()
            .enumerate()
            .fold(div().flex().gap(dp(1.0)), |row, (i, text)| {
                let button = Button::new(FILTER_IDS[i])
                    .look(ButtonLook::Plain)
                    .text(text);
                row.child(look.toggle(button, v.filters[i], move |s, on| {
                    s.ui.mixer.filters[i] = on;
                }))
            });
    let power = tool("sends-on-faders", Icon::Power, "Sends on Faders");
    let power = look.toggle(power, v.sends_on_faders.is_some(), |s, on| {
        s.ui.mixer.sends_on_faders = on.then_some(1);
    });
    toolbar(look)
        .child(tool("mixer-up", Icon::BackUp, "Back").disabled(true))
        .child(look.pull_down("mixer-edit", "Edit", Toolbar::MixerEdit))
        .child(look.pull_down("mixer-options", "Options", Toolbar::MixerOptions))
        .child(look.pull_down("mixer-view", "View", Toolbar::MixerView))
        .children((w >= 1400.0).then(|| caption(look, "Sends on Faders:")))
        .children((w >= 1400.0).then_some(power))
        .children((w >= 1400.0).then(|| {
            look.pop_up("sends-bus", Choice::SendsOnFaders)
                .width(90.0)
                .label("Sends on Faders")
        }))
        .child(spacer())
        .child(mode)
        .child(spacer())
        .children((w >= 1000.0).then_some(filters))
        // Not enough room for a button per strip type: one menu with a check for each.
        .children((w < 1000.0).then(|| look.pull_down("mixer-show", "Show", Toolbar::MixerShow)))
}

/// The ids of the filter buttons.
const FILTER_IDS: [&str; 8] = [
    "filter Audio",
    "filter Inst",
    "filter Aux",
    "filter Bus",
    "filter Input",
    "filter Output",
    "filter Master/VCA",
    "filter MIDI",
];

fn labels(look: &Look, rows: Rows) -> Div {
    let t = look.theme;
    let line = |text: &'static str, height: f32| {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_end()
            .h(dp(height))
            .pr(dp(6.0))
            .child(text)
    };
    let hidden = look.view().mixer.hidden;
    let shows = |part| !hidden.has(part);
    // A short Mixer has room for every other figure only.
    let step = if look.layout.pane_h < 420.0 { 2 } else { 1 };
    let figures = FIGURES.iter().step_by(step).fold(
        div().relative().flex_1().min_h_0(),
        |column, &(db, figure)| {
            // As the fader places its ticks: the ends are half a cap inside the area.
            let (cap, at) = (look.m.fader_cap_h, 1.0 - db_to_frac(db));
            column.child(
                div()
                    .absolute()
                    .right(dp(6.0))
                    .top(gpui::relative(at))
                    .mt(dp(cap / 2.0 - at * cap - 5.0))
                    .text_size(dp(8.0))
                    .line_height(dp(10.0))
                    .child(figure),
            )
        },
    );
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(look.m.mixer_label_w))
        .h_full()
        .border_r_dp(1.0)
        .border_color(t.split)
        .text_size(dp(10.0))
        .text_color(t.label)
        .children(shows(Part::Input).then(|| line("Input", INPUT_H)))
        .children(shows(Part::AudioFx).then(|| {
            let inserts = rows.inserts as f32 * look.m.slot_pitch;
            line("Audio FX", inserts - (look.m.slot_pitch - look.m.slot_h))
        }))
        .children(
            (shows(Part::Sends) && rows.sends > 0)
                .then(|| line("Sends", rows.sends as f32 * SENDS_H)),
        )
        .children(shows(Part::Output).then(|| line("Output", OUTPUT_H)))
        .children(shows(Part::Group).then(|| line("Group", GROUP_H)))
        .children(shows(Part::Pan).then(|| line("Pan", PAN_H)))
        .child(line("dB", DB_H))
        .child(figures)
        // R I, M S and the name block below the faders.
        .child(div().h(dp(ARM_H + MUTE_H + 3.0 + look.m.name_block_h)))
}
