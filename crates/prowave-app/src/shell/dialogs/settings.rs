//! File > Project Settings: one tab each for General, Synchronization, Metronome, Recording,
//! Tuning, Audio and MIDI.

use gpui::{div, Div, InteractiveElement, ParentElement, SharedString, Styled};
use prowave_document::i18n::tr;
use prowave_document::model::DEFAULT_CLICK_DB;
use prowave_studio::native_popup::Item;
use prowave_studio::project_settings::SettingsTab;
use prowave_studio::sync_menu::{self, Sub};
use prowave_ui_kit::{dp, Button, ButtonLook};

use super::super::choices::say;
use super::super::panel_view::ShellPanel;
use super::super::Look;
use super::widgets::{
    body, button, check, figure, indented, line, pop_up, row, row_of, slider, Figure, Typing,
};
use super::{audio, DialogKind};

/// The reference pitch Reset goes back to.
const CONCERT_A: f32 = 440.0;

fn tabs(look: &Look, shown: SettingsTab) -> Div {
    SettingsTab::ALL.into_iter().fold(
        div().flex().flex_wrap().justify_center().gap(dp(2.0)),
        |tabs, tab| {
            let id = SharedString::from(format!("settings-tab-{tab:?}"));
            let choice = Button::new(id)
                .look(ButtonLook::Plain)
                .text(SharedString::from(tab.title()))
                .on(tab == shown)
                .on_click(look.act(move |s| s.ui.settings_tab = Some(tab)));
            tabs.child(choice)
        },
    )
}

fn general(panel: &ShellPanel) -> Div {
    let name = panel.fields.first().map(|(field, _)| field.clone());
    body().child(row("Project Name").child(div().w(dp(260.0)).children(name)))
}

fn synchronization(look: &Look) -> Div {
    let p = look.project();
    let sub = |sub: Sub| {
        let chooser = pop_up(
            look,
            format!("sync-{sub:?}"),
            sub.current(p),
            220.0,
            move |s| sub.items(&s.project),
            |s, pick| sync_menu::apply(&mut s.project, pick),
        );
        // The title is translated already.
        row_of(sub.title()).child(chooser)
    };
    let rule = div().h(dp(1.0)).my(dp(2.0)).bg(look.theme.split);
    body()
        .children(Sub::DISPLAY.map(sub))
        .child(rule)
        .children(Sub::SYNC.map(sub))
}

fn metronome(look: &Look, typing: Option<&Typing>) -> Div {
    let accent = look.project().click_accent;
    let reset = button("click-reset", "Reset")
        .on_click(look.act(|s| s.project.click_volume_db = DEFAULT_CLICK_DB));
    body()
        .child(
            row("Click Volume")
                .child(slider(look, Figure::ClickVolume, "Click Volume", true))
                .child(figure(look, typing, Figure::ClickVolume, true))
                .child(reset),
        )
        .child(indented().child(check(
            look,
            "click-accent",
            say("Accent First Beat of Each Bar"),
            accent,
            true,
            |s, on| s.project.click_accent = on,
        )))
}

fn recording(look: &Look, typing: Option<&Typing>) -> Div {
    let on = look.project().count_in;
    body()
        .child(
            row("Count-in Bars")
                .child(slider(look, Figure::CountInBars, "Count-in Bars", on))
                .child(figure(look, typing, Figure::CountInBars, on)),
        )
        .child(indented().child(check(
            look,
            "count-in",
            say("Count-in"),
            on,
            true,
            |s, on| s.project.count_in = on,
        )))
}

fn tuning(look: &Look, typing: Option<&Typing>) -> Div {
    let reset =
        button("tuning-reset", "Reset").on_click(look.act(|s| s.project.tuning_hz = CONCERT_A));
    body().child(
        row("Reference Pitch (A4)")
            .child(figure(look, typing, Figure::Tuning, true))
            .child(reset),
    )
}

/// Automatic and every MIDI input there is now.
fn inputs(chosen: &Option<String>) -> Vec<Item<Option<String>>> {
    let automatic = Item::checked(tr("Automatic"), chosen.is_none(), None);
    let ports = prowave_studio::mtc_in::ports().into_iter().map(|name| {
        let on = chosen.as_deref() == Some(&name);
        Item::checked(name.clone(), on, Some(name))
    });
    std::iter::once(automatic).chain(ports).collect()
}

fn midi(look: &Look) -> Div {
    let port = look.project().midi_in_port.clone();
    let shown = port.unwrap_or_else(|| tr("Automatic").to_string());
    let chooser = pop_up(
        look,
        "midi-input",
        shown,
        220.0,
        |s| inputs(&s.project.midi_in_port),
        |s, port| s.project.midi_in_port = port,
    );
    // Every note of every MIDI output the tracks use, on every channel.
    let panic =
        button("midi-panic", "Send MIDI Panic").on_click(look.act(|s| s.ui.midi_panic = true));
    body()
        .child(row("MIDI Input").child(chooser))
        .child(indented().child(panic))
        .child(
            line()
                .text_color(look.theme.text_dim)
                .child(say("Silences notes stuck on an external instrument.")),
        )
}

pub(super) fn content(look: &Look, typing: Option<&Typing>, panel: &ShellPanel) -> Div {
    let Some(tab) = look.view().settings_tab else {
        return div();
    };
    let page = match tab {
        SettingsTab::General => general(panel),
        SettingsTab::Synchronization => synchronization(look),
        SettingsTab::Metronome => metronome(look, typing),
        SettingsTab::Recording => recording(look, typing),
        SettingsTab::Tuning => tuning(look, typing),
        SettingsTab::Audio => audio::tab(look, typing),
        SettingsTab::Midi => midi(look),
    };
    div()
        .debug_selector(|| DialogKind::Settings.id().to_string())
        .flex()
        .flex_col()
        .size_full()
        .pt(dp(8.0))
        .child(tabs(look, tab))
        .child(div().h(dp(1.0)).mt(dp(8.0)).bg(look.theme.split))
        .child(page)
}
