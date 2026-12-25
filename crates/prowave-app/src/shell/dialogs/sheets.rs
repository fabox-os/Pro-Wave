//! The + above the track headers opens New Tracks, and Track > Create Track Stack its own
//! sheet. Return creates, Escape cancels.

use gpui::{
    div, AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, Window,
};
use prowave_document::i18n::tr;
use prowave_document::model::TrackKind;
use prowave_studio::native_popup::Item;
use prowave_studio::new_track_dialog::{self, families, Family, Glyph};
use prowave_studio::stack_dialog::{self, StackChoice};
use prowave_ui_kit::{dp, icon, Button, ButtonLook, DpStyled, Icon};

use super::super::canvas::colour;
use super::super::choices::say;
use super::super::prompts::cover;
use super::super::{Look, Shell};
use super::widgets::{check, figure, line, pop_up, Figure, Typing};

const NEW_TRACKS_W: f32 = 560.0;
const STACK_W: f32 = 420.0;

impl Shell {
    pub(in crate::shell) fn sheet_open(&self) -> bool {
        let s = &self.session.ui;
        s.new_track.open || s.stack_dialog.open
    }

    pub(super) fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typing_figure = None;
        self.session.ui.new_track.open = false;
        self.session.ui.stack_dialog.open = false;
        let home = self.home_focus(window).clone();
        window.focus(&home, cx);
        self.acted(window, cx);
    }

    pub(super) fn create_from_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typing_figure = None;
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        if s.new_track.open {
            new_track_dialog::create(p, s);
        } else if s.stack_dialog.open {
            stack_dialog::create(p, s);
        }
        let home = self.home_focus(window).clone();
        window.focus(&home, cx);
        self.acted(window, cx);
    }
}

fn frame(look: &Look, id: &'static str, width: f32) -> Div {
    let t = look.theme;
    div()
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .gap(dp(12.0))
        .w(dp(width))
        .p(dp(16.0))
        .rounded(dp(10.0))
        .bg(t.inspector)
        .border_dp(1.0)
        .border_color(t.split)
}

fn buttons(look: &Look) -> Div {
    let cancel = Button::new("sheet-cancel")
        .text(say("Cancel"))
        .min_width(90.0)
        .on_click(look.on_shell(Shell::close_sheet));
    let create = Button::new("sheet-create")
        .text(say("Create"))
        .min_width(90.0)
        .on(true)
        .on_click(look.on_shell(Shell::create_from_sheet));
    div()
        .flex()
        .justify_end()
        .gap(dp(8.0))
        .child(cancel)
        .child(create)
}

/// The line that folds the Details panel away and back.
fn details(look: &Look, closed: bool, fold: fn(&mut prowave_studio::ViewState)) -> Div {
    let chevron = if closed {
        Icon::ChevronRight
    } else {
        Icon::ChevronDown
    };
    let button = Button::new("sheet-details")
        .look(ButtonLook::Plain)
        .icon(chevron, 10.0)
        .text(say("Details"))
        .on_click(look.act(move |s| fold(&mut s.ui)));
    line().child(button)
}

/// A family of tracks: its picture, name and choices.
fn card(look: &Look, family: Family) -> Div {
    let chosen = look.view().new_track.choice;
    let selected = family.entries.iter().any(|e| e.choice == Some(chosen));
    let tint = colour(family.color);
    let glyph = match family.glyph {
        Glyph::Note => Icon::Note,
        Glyph::Wave => Icon::Waveform,
    };
    let choices = family.entries.into_iter().enumerate().map(|(i, entry)| {
        let id = SharedString::from(format!("new-track-{}-{i}", family.name));
        let choice = Button::new(id)
            .text(SharedString::from(entry.label))
            .width(NEW_TRACKS_W / 2.0 - 56.0)
            .height(28.0)
            .lit(tint)
            .disabled(entry.choice.is_none())
            .on(entry.choice == Some(chosen));
        match entry.choice {
            Some(kind) => choice.on_click(look.act(move |s| s.ui.new_track.choice = kind)),
            None => choice,
        }
    });
    let circle = div()
        .flex()
        .items_center()
        .justify_center()
        .w(dp(56.0))
        .h(dp(56.0))
        .rounded(dp(28.0))
        .bg(tint)
        .child(icon(glyph, 30.0, gpui::white().into()));
    let card = div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .gap(dp(8.0))
        .p(dp(12.0))
        .min_h(dp(232.0))
        .rounded(dp(10.0))
        .bg(look.theme.field)
        .border_dp(2.0)
        .child(circle)
        .child(div().text_size(dp(17.0)).child(family.name))
        .children(choices);
    if selected {
        card.border_color(tint)
    } else {
        card.border_color(look.theme.split)
    }
}

/// A list that offers one thing only, as the dialog's input, instrument and output do.
fn only(look: &Look, id: &'static str, value: &'static str) -> impl IntoElement {
    pop_up(
        look,
        id,
        tr(value).to_string(),
        220.0,
        move |_| vec![Item::action(tr(value), ())],
        |_, ()| {},
    )
}

/// The Details panel of New Tracks.
fn options(look: &Look) -> Div {
    let new = &look.view().new_track;
    let audio = new.choice.kind() == TrackKind::Audio;
    let column = || div().flex().flex_col().flex_1().gap(dp(6.0));
    let greyed = |id: &'static str, text: &str| check(look, id, say(text), false, false, |_, _| {});
    let left = column()
        .child(say(if audio { "Audio Input:" } else { "Instrument:" }))
        .child(only(
            look,
            "new-track-source",
            if audio { "No Input" } else { "Studio Bass" },
        ))
        .children(audio.then(|| greyed("new-track-patch", "Load Default Patch")))
        .child(check(
            look,
            "new-track-library",
            say("Open Library"),
            new.open_library,
            true,
            |s, on| s.ui.new_track.open_library = on,
        ));
    let right = column()
        .child(say("Audio Output:"))
        .child(only(look, "new-track-output", "Output 1 + 2"))
        .children(audio.then(|| greyed("new-track-monitoring", "Input Monitoring")))
        .children(audio.then(|| {
            check(
                look,
                "new-track-record",
                say("Record Enable"),
                new.record_enable,
                true,
                |s, on| s.ui.new_track.record_enable = on,
            )
        }));
    div()
        .flex()
        .gap(dp(16.0))
        .p(dp(12.0))
        .rounded(dp(6.0))
        .bg(look.theme.field)
        .child(left)
        .child(right)
}

fn new_tracks(look: &Look, typing: Option<&Typing>) -> Div {
    let new = &look.view().new_track;
    let closed = new.details_closed;
    frame(look, "new-tracks", NEW_TRACKS_W)
        .child(
            div()
                .flex()
                .justify_center()
                .text_size(dp(14.0))
                .child(say("Create New Track")),
        )
        .child(
            div()
                .flex()
                .gap(dp(12.0))
                .children(families().map(|family| card(look, family))),
        )
        .child(details(look, closed, |s| {
            s.new_track.details_closed = !s.new_track.details_closed;
        }))
        .children((!closed).then(|| options(look)))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    line()
                        .child(say("Number of tracks to create:"))
                        .child(figure(look, typing, Figure::TrackCount, true)),
                )
                .child(buttons(look)),
        )
}

fn stack(look: &Look) -> Div {
    let dialog = &look.view().stack_dialog;
    let choices = StackChoice::ALL.into_iter().map(|kind| {
        let id = SharedString::from(format!("stack-{kind:?}"));
        let choice = Button::new(id)
            .look(ButtonLook::Plain)
            .text(SharedString::from(kind.title()))
            .on(dialog.choice == kind)
            .on_click(look.act(move |s| s.ui.stack_dialog.choice = kind));
        line().child(choice)
    });
    let description = (!dialog.details_closed).then(|| {
        div()
            .p(dp(12.0))
            .rounded(dp(6.0))
            .bg(look.theme.field)
            .child(SharedString::from(dialog.choice.description()))
    });
    frame(look, "track-stack", STACK_W)
        .child(
            div()
                .text_size(dp(14.0))
                .child(say("Which type of Track Stack do you want to create?")),
        )
        .child(div().flex().flex_col().gap(dp(4.0)).children(choices))
        .child(details(look, dialog.details_closed, |s| {
            s.stack_dialog.details_closed = !s.stack_dialog.details_closed;
        }))
        .children(description)
        .child(buttons(look))
}

/// The New Tracks sheet or the Track Stack sheet, whichever is open.
pub(in crate::shell) fn overlay(look: &Look, typing: Option<&Typing>) -> Option<AnyElement> {
    let s = look.view();
    let sheet = if s.new_track.open {
        new_tracks(look, typing)
    } else if s.stack_dialog.open {
        stack(look)
    } else {
        return None;
    };
    Some(
        cover(0.5)
            .flex()
            .items_center()
            .justify_center()
            .child(sheet)
            .into_any_element(),
    )
}
