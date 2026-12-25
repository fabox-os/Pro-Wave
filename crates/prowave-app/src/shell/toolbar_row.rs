//! View > Show Toolbar: the row under the control bar with the entries chosen in Customize
//! Toolbar…, each an icon over its name. Every one is a menu entry, so it is greyed and runs as
//! in its menu. A narrow window scrolls it sideways.

use gpui::{div, App, Div, InteractiveElement, MouseButton, ParentElement, SharedString, Styled};
use prowave_document::i18n::tr;
use prowave_studio::menus;
use prowave_ui_kit::{dp, scroll_area, Button, ButtonLook, DpStyled, Icon, ScrollAxes};

use super::Look;

/// The picture of an entry the Toolbar can offer.
pub(super) fn icon_of(label: &str) -> Option<Icon> {
    Some(match label {
        "Undo" => Icon::Undo,
        "Redo" => Icon::Redo,
        "Undo History…" => Icon::History,
        "New" => Icon::NewFile,
        "Rename Track" => Icon::Rename,
        "Delete Track" => Icon::DeleteTrack,
        "Create Marker" => Icon::Marker,
        "Capture Recording" => Icon::Capture,
        "Cut" => Icon::Cut,
        "Copy" => Icon::Copy,
        "Paste" => Icon::Paste,
        "Split at Playhead" => Icon::Split,
        "Join" => Icon::Join,
        "Delete" => Icon::Trash,
        "Go to Beginning" => Icon::ToBeginning,
        "Go to Position…" => Icon::GoToPosition,
        "Save" => Icon::Save,
        "Audio File…" => Icon::AudioFile,
        "Zoom In" => Icon::ZoomIn,
        "Zoom Out" => Icon::ZoomOut,
        "Zoom to Fit" => Icon::ZoomFit,
        "Show Global Tracks" => Icon::GlobalTracks,
        "Show Colors" => Icon::Colors,
        _ => return None,
    })
}

/// The id of the button of an entry.
fn id_of(label: &str) -> SharedString {
    format!("toolbar:{label}").into()
}

fn item(look: &Look, label: &'static str) -> Button {
    let enabled = menus::enabled(label, look.project(), look.view());
    let mut button = Button::new(id_of(label))
        .look(ButtonLook::Plain)
        .stacked()
        .height(look.m.app_toolbar_h - 6.0)
        .min_width(44.0)
        .text(tr(label).to_string())
        .disabled(!enabled)
        .on_click(look.on_shell(move |shell, window, cx| shell.pick(label, window, cx)));
    if let Some(icon) = icon_of(label) {
        button = button.icon(icon, 16.0);
    }
    button
}

pub(super) fn toolbar_row(look: &Look, cx: &App) -> Div {
    let mut row = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(dp(look.m.app_toolbar_h))
        .px(dp(8.0))
        .gap(dp(2.0));
    for (i, group) in look.view().toolbar.groups().enumerate() {
        if i > 0 {
            let rule = div().flex_shrink_0().w(dp(1.0)).h(dp(28.0)).mx(dp(4.0));
            row = row.child(rule.bg(look.theme.split));
        }
        row = row.children(group.into_iter().map(|label| item(look, label)));
    }
    let shell = look.shell.clone();
    div()
        .debug_selector(|| "app-toolbar".to_string())
        .flex()
        .flex_shrink_0()
        .h(dp(look.m.app_toolbar_h))
        .bg(look.theme.toolbar)
        .border_b_dp(1.0)
        .border_color(look.theme.split)
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            let at = event.position;
            shell.update(cx, |shell, cx| shell.open_toolbar_context(at, window, cx));
        })
        .child(scroll_area(
            "app-toolbar-scroll",
            &look.scrolls.toolbar,
            ScrollAxes::Horizontal,
            row,
            cx,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_studio::customize_toolbar::CHOICES;

    #[test]
    fn every_entry_the_toolbar_can_offer_has_a_picture_of_its_own() {
        let labels: Vec<&str> = CHOICES.iter().copied().flatten().copied().collect();
        let pictures: Vec<Icon> = labels.iter().filter_map(|l| icon_of(l)).collect();
        assert_eq!(pictures.len(), labels.len());
        for (i, picture) in pictures.iter().enumerate() {
            assert!(!pictures[i + 1..].contains(picture), "{}", labels[i]);
        }
    }
}
