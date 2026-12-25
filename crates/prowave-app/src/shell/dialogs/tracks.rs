//! The windows about tracks: Rename Track (where the header cannot show the name), Assign
//! Track Color, Assign Track Icon, Configure Track Header, and the Colours window.

use gpui::{
    div, Context, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Window,
};
use prowave_document::model::HeaderPart;
use prowave_document::rgb::Rgb;
use prowave_document::track_icons::IconKind;
use prowave_studio::tinge;
use prowave_studio::track_dialogs::{
    part_label, rename_track, set_header_part, TrackDialog, TRACK_COLORS,
};
use prowave_ui_kit::{dp, Button, ButtonLook, CommitBy, DpStyled};

use super::super::canvas::colour;
use super::super::choices::say;
use super::super::panel_view::ShellPanel;
use super::super::tracks::icons::icon;
use super::super::{Look, Shell};
use super::widgets::{body, button, check, line};

/// OK and Return of Rename Track: an empty name is refused and the window stays.
fn rename_now(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(TrackDialog::Rename { track, name }) = &shell.session.ui.track_dialog else {
        return;
    };
    if rename_track(&mut shell.session.project, *track, name) {
        shell.session.ui.track_dialog = None;
        shell.acted(window, cx);
    }
}

/// What the rename field's text does.
pub(super) fn take_name(
    shell: &mut Shell,
    text: String,
    by: Option<CommitBy>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    if let Some(TrackDialog::Rename { name, .. }) = &mut shell.session.ui.track_dialog {
        *name = text;
    }
    if by == Some(CommitBy::Enter) {
        rename_now(shell, window, cx);
    }
}

pub(super) fn rename(look: &Look, panel: &ShellPanel) -> Div {
    let blank = match &look.view().track_dialog {
        Some(TrackDialog::Rename { name, .. }) => name.trim().is_empty(),
        _ => true,
    };
    let field = panel.fields.first().map(|(field, _)| field.clone());
    let ok = button("rename-track-ok", "OK")
        .disabled(blank)
        .on_click(look.on_shell(rename_now));
    let cancel =
        button("rename-track-cancel", "Cancel").on_click(look.act(|s| s.ui.track_dialog = None));
    body()
        .children(field)
        .child(line().justify_end().child(cancel).child(ok))
}

/// The 32 swatches, eight a row, the `current` one ringed. `pick` gets the colour clicked.
fn swatches(
    look: &Look,
    (width, height): (f32, f32),
    current: Option<Rgb>,
    pick: fn(&mut prowave_studio::session::Session, Rgb),
) -> Div {
    TRACK_COLORS.chunks(8).enumerate().fold(
        body().gap(dp(4.0)).items_center(),
        |rows, (r, chunk)| {
            let cells = chunk.iter().enumerate().map(|(i, &color)| {
                let n = r * 8 + i;
                let swatch = Button::new(SharedString::from(format!("swatch-{n}")))
                    .look(ButtonLook::Field)
                    .width(width)
                    .height(height)
                    .label(SharedString::from(format!(
                        "#{:02x}{:02x}{:02x}",
                        color.0, color.1, color.2
                    )))
                    .on(true)
                    .lit(colour(color))
                    .on_click(look.act(move |s| pick(s, color)));
                let ring = div().rounded(dp(5.0)).border_dp(2.0).child(swatch);
                if current == Some(color) {
                    ring.border_color(gpui::white())
                } else {
                    ring.border_color(gpui::transparent_black())
                }
            });
            rows.child(div().flex().gap(dp(2.0)).children(cells))
        },
    )
}

/// Assign Track Color: a click gives the colour and closes.
pub(super) fn color(look: &Look) -> Div {
    let current = match look.view().track_dialog {
        Some(TrackDialog::Color { track }) => look.project().tracks.get(track).map(|t| t.color),
        _ => None,
    };
    swatches(look, (26.0, 26.0), current, |s, color| {
        if let Some(TrackDialog::Color { track }) = s.ui.track_dialog {
            if let Some(t) = s.project.tracks.get_mut(track) {
                t.color = color;
            }
            s.ui.track_dialog = None;
        }
    })
}

/// View > Show Colors: the selected regions, or else the selected track, take the colour.
pub(super) fn colors(look: &Look) -> Div {
    let now = tinge::current(look.project(), look.view());
    swatches(look, (34.0, 22.0), now, |s, color| {
        tinge::give_color(&mut s.project, &s.ui, color);
    })
}

/// Gives the dialog's track `chosen` (`None`: the automatic icon) and closes.
fn give_icon(s: &mut prowave_studio::session::Session, chosen: Option<IconKind>) {
    if let Some(TrackDialog::Icon { track }) = s.ui.track_dialog {
        if let Some(t) = s.project.tracks.get_mut(track) {
            t.icon = chosen;
        }
        s.ui.track_dialog = None;
    }
}

pub(super) fn icons(look: &Look) -> Div {
    let chosen = match look.view().track_dialog {
        Some(TrackDialog::Icon { track }) => look.project().tracks.get(track).and_then(|t| t.icon),
        _ => None,
    };
    let automatic = Button::new("icon-automatic")
        .look(ButtonLook::Plain)
        .text(say("Automatic"))
        .on(chosen.is_none())
        .on_click(look.act(|s| give_icon(s, None)));
    let cells = IconKind::ALL.into_iter().map(|kind| {
        let id = SharedString::from(format!("icon-{}", kind.name()));
        let selector = id.clone();
        let click = look.act(move |s| give_icon(s, Some(kind)));
        let cell = div()
            .id(id)
            .debug_selector(move || selector.to_string())
            .flex()
            .items_center()
            .justify_center()
            .w(dp(40.0))
            .h(dp(40.0))
            .rounded(dp(4.0))
            .hover(|s| s.bg(look.theme.button))
            .on_click(move |_, window, cx| click(window, cx))
            .child(icon(kind, 32.0));
        if chosen == Some(kind) {
            cell.bg(look.theme.button)
        } else {
            cell
        }
    });
    body()
        .child(line().child(automatic))
        .child(div().flex().flex_wrap().gap(dp(4.0)).children(cells))
}

/// Configure Track Header: shows or hides each part of every header.
pub(super) fn header(look: &Look) -> Div {
    let hidden = &look.project().header_hidden;
    let parts = HeaderPart::ALL.into_iter().map(|part| {
        let id = SharedString::from(format!("header-part-{}", part.name()));
        let shown = !hidden.contains(&part);
        check(
            look,
            id,
            SharedString::from(part_label(part)),
            shown,
            true,
            move |s, shown| set_header_part(&mut s.project, part, shown),
        )
    });
    body().gap(dp(4.0)).children(parts)
}
