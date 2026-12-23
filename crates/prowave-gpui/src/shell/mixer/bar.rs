//! The Mixer's menu bar: its menus, Sends on Faders, which strips show and how wide.

use gpui::{div, Div, ParentElement, Styled};
use prowave_studio::mixer::MixerMode;
use prowave_ui_kit::{dp, Button, ButtonLook, Icon};

use crate::shell::choices::{say, Choice};
use crate::shell::parts::{caption, spacer, tool, toolbar};
use crate::shell::toolbars::Toolbar;
use crate::shell::Look;

/// The filter buttons of the menu bar, in the order of the view's filters.
pub(in crate::shell) const FILTERS: [&str; 8] = [
    "Audio",
    "Inst",
    "Aux",
    "Bus",
    "Input",
    "Output",
    "Master/VCA",
    "MIDI",
];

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

/// The menu bar of a Mixer `width` points wide. What does not fit goes, or moves into a menu.
pub(super) fn bar(look: &Look, width: f32) -> Div {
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
            .text(say(text))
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
                    .text(say(text));
                row.child(look.toggle(button, v.filters[i], move |s, on| {
                    s.ui.mixer.filters[i] = on;
                }))
            });
    let power = tool("sends-on-faders", Icon::Power, "Sends on Faders");
    let power = look.toggle(power, v.sends_on_faders.is_some(), |s, on| {
        s.ui.mixer.sends_on_faders = on.then_some(1);
    });
    let strips = [
        (
            "strips-narrow",
            Icon::StripsNarrow,
            "Narrow Channel Strips",
            false,
        ),
        ("strips-wide", Icon::StripsWide, "Wide Channel Strips", true),
    ]
    .into_iter()
    .fold(div().flex().gap(dp(1.0)), |row, (id, icon, text, wide)| {
        let button = tool(id, icon, text);
        row.child(look.toggle(button, v.wide == wide, move |s, _| s.ui.mixer.wide = wide))
    });
    toolbar(look)
        .child(tool("mixer-up", Icon::BackUp, "Back").disabled(true))
        .child(look.pull_down("mixer-edit", "Edit", Toolbar::MixerEdit))
        .child(look.pull_down("mixer-options", "Options", Toolbar::MixerOptions))
        .child(look.pull_down("mixer-view", "View", Toolbar::MixerView))
        .children((width >= 1400.0).then(|| caption(look, "Sends on Faders:")))
        .children((width >= 1400.0).then_some(power))
        .children((width >= 1400.0).then(|| {
            look.pop_up("sends-bus", Choice::SendsOnFaders)
                .width(90.0)
                .label(say("Sends on Faders"))
        }))
        .child(spacer())
        .child(mode)
        .child(spacer())
        .children((width >= 1060.0).then_some(filters))
        // Not enough room for a button per strip type: one menu with a check for each.
        .children(
            (width < 1060.0).then(|| look.pull_down("mixer-show", "Show", Toolbar::MixerShow)),
        )
        .child(strips)
}
