//! The track headers: number, icon, name and the buttons that record, mute and solo.

use gpui::{div, Div, InteractiveElement, MouseButton, ParentElement, SharedString, Styled};
use prowave_document::model::{HeaderPart, TrackKind};
use prowave_studio::mixer::edit;
use prowave_ui_kit::{dp, icon, Button, ButtonLook, DpStyled, Icon};

use super::{choices, rename, tracks, Look, StripKey};

/// How far each level of a track stack is set in.
const INDENT: f32 = 12.0;
/// Rows lower than this have no room for the buttons.
const COMPACT: f32 = 46.0;

/// M, S, R or I of a header: the same state as the strips'.
fn letter(look: &Look, track: usize, text: &'static str) -> Button {
    let t = look.theme;
    // The first track's buttons keep the plain names.
    let id = match track {
        0 => format!("track-{text}"),
        track => format!("track{track}-{text}"),
    };
    let button = Button::new(SharedString::from(id))
        .look(ButtonLook::Letter)
        .text(text)
        .width(18.0);
    let mut button = match text {
        "M" => button.lit(t.mute_on).label("Mute"),
        "S" => button.lit(t.solo_on).lit_ink(t.solo_ink).label("Solo"),
        "R" => button.lit(t.arm_on).label("Record Enable"),
        _ => button.lit(t.monitor_on).label("Input Monitoring"),
    };
    if let Some(tip) = choices::button_tip(text) {
        button = button.tooltip(tip);
    }
    let Some(channel) = look.project().tracks.get(track) else {
        return button;
    };
    let folder = channel.is_stack_parent();
    let on = match text {
        "M" => channel.mute,
        "S" => channel.solo,
        "R" => channel.rec,
        _ => channel.monitor,
    };
    look.toggle(button, on, move |session, on| {
        let p = &mut session.project;
        match text {
            // A stack's Mute and Solo reach the tracks inside it.
            "M" if folder => p.set_folder_flags(track, Some(on), None),
            "S" if folder => p.set_folder_flags(track, None, Some(on)),
            _ => {
                let Some(t) = p.tracks.get_mut(track) else {
                    return;
                };
                *match text {
                    "M" => &mut t.mute,
                    "S" => &mut t.solo,
                    "R" => &mut t.rec,
                    _ => &mut t.monitor,
                } = on;
            }
        }
    })
}

fn header(look: &Look, i: usize, height: f32) -> gpui::Stateful<Div> {
    let t = look.theme;
    let p = look.project();
    let track = &p.tracks[i];
    let folder = track.is_stack_parent();
    let shows = |part| !p.header_hidden.contains(&part);
    let selected = look.view().tracks.track_selected(p, i);
    let buttons = (height >= COMPACT && shows(HeaderPart::Buttons)).then(|| {
        let mut letters = vec!["M", "S"];
        // Aux and Folder tracks hold no regions: there is nothing to record into.
        if !folder && track.kind.has_regions() {
            letters.push("R");
        }
        if !folder && track.kind == TrackKind::Audio {
            letters.push("I");
        }
        div()
            .flex()
            .items_center()
            .gap(dp(1.0))
            .children(letters.into_iter().map(|l| letter(look, i, l)))
    });
    let fold = folder.then(|| {
        let arrow = if track.folded {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        };
        Button::new(SharedString::from(format!("fold-{i}")))
            .icon(arrow, 9.0)
            .width(14.0)
            .label("Show or hide the tracks inside")
            .on_click(look.act(move |s| {
                if let Some(t) = s.project.tracks.get_mut(i) {
                    t.folded = !t.folded;
                }
            }))
    });
    let ink = if edit::silent(p, i) {
        t.text_dim
    } else {
        t.text
    };
    let select = look.on_shell(move |shell, _, _| {
        shell.session.ui.key_commands.memory.focus = None;
    });
    let shell = look.shell.clone();
    div()
        .id(("track-header", i))
        .debug_selector(move || format!("track-header-{i}"))
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .px(dp(8.0))
        .h(dp(height))
        .overflow_hidden()
        .border_b_dp(1.0)
        .border_color(t.header_line)
        .bg(if selected { t.control_bar } else { t.header })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            select(window, cx);
            let keys = event.modifiers;
            shell.update(cx, |shell, cx| {
                let session = &mut shell.session;
                session.ui.tracks.click_track(
                    &mut session.project,
                    i,
                    keys.shift,
                    keys.secondary(cx),
                );
                shell.acted(window, cx);
            });
        })
        .children(shows(HeaderPart::Number).then(|| {
            div()
                .flex_shrink_0()
                .w(dp(16.0))
                .text_color(t.label)
                .child(format!("{}", i + 1))
        }))
        .child(
            div()
                .flex_shrink_0()
                .w(dp(f32::from(track.indent) * INDENT)),
        )
        .children(fold)
        .children(
            shows(HeaderPart::Icon)
                .then(|| icon(tracks::kind_icon(track.kind), 22.0, t.strip_audio)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(dp(3.0))
                .text_color(ink)
                .children(
                    shows(HeaderPart::Name)
                        .then(|| rename::name(look, "header", StripKey::Track(i))),
                )
                .children(buttons),
        )
}

pub(super) fn headers(look: &Look) -> Div {
    let t = look.theme;
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(look.m.header_w))
        .bg(t.header)
        .border_r_dp(1.0)
        .border_color(t.header_line)
        .children(
            tracks::rows(look.session)
                .into_iter()
                .map(|(i, _, height)| header(look, i, height)),
        )
}
