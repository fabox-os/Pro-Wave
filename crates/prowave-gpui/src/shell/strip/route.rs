//! Where a strip goes and what it belongs to: its output, its group, its automation mode and
//! its track icon.

use gpui::{canvas, div, Div, ParentElement, Rgba, Styled};
use prowave_document::i18n::trf;
use prowave_document::model::{AutoMode, TrackKind};
use prowave_studio::mixer::{menus, slot_menus};
use prowave_ui_kit::{dp, DpStyled, Icon, Painter, Slot, SlotTone};

use super::{blank, color, row, track, Ids, AUTO_H, GROUP_H, ICON_H, OUTPUT_H};
use crate::shell::tracks::icons;
use crate::shell::{choices, Look, SlotKind};

pub(super) fn output(look: &Look, ids: Ids) -> Div {
    let area = row(OUTPUT_H);
    let Some((_, t)) = track(look, ids.key) else {
        return area;
    };
    let text = match t.output {
        0 if ids.inspector() => choices::say("Stereo Out").to_string(),
        0 => choices::say("St Out").to_string(),
        bus => trf("Bus {}", &[&bus]),
    };
    area.child(
        ids.slot("output", "Output")
            .text(text)
            .tone(SlotTone::Output)
            // An Aux strip always goes to Stereo Out.
            .disabled(t.kind == TrackKind::Aux)
            .on_event(look.slot(ids.key, SlotKind::Output)),
    )
}

/// The mix group, or the VCA.
pub(super) fn group(look: &Look, ids: Ids) -> Div {
    let area = row(GROUP_H);
    let Some((i, _)) = track(look, ids.key) else {
        // The Stereo Out belongs to no group: the inspector still names the place.
        let place = blank(look, look.theme.slot_empty).text_color(look.theme.text_dim);
        return area.child(if ids.inspector() {
            place.child(choices::say("Group"))
        } else {
            place
        });
    };
    let name = slot_menus::group_name(look.project(), i);
    let mut slot = ids
        .slot("group", "Group")
        .on_event(look.slot(ids.key, SlotKind::Group));
    if !name.is_empty() {
        slot = slot.text(name).tone(SlotTone::Input);
    }
    area.child(slot)
}

fn mode_colour(look: &Look, mode: AutoMode, held: bool) -> Rgba {
    let t = look.theme;
    match mode {
        AutoMode::Off => t.text_dim,
        AutoMode::Read => t.auto_read,
        AutoMode::Touch | AutoMode::Latch if held => t.auto_touch_held,
        AutoMode::Touch | AutoMode::Latch => t.auto_touch,
        AutoMode::Write => t.auto_write,
    }
}

/// The Automation slot: the mode, in its colour.
pub(super) fn automation(look: &Look, ids: Ids) -> Div {
    let area = row(AUTO_H);
    let Some((_, t)) = track(look, ids.key) else {
        // The outputs' automation is not editable yet.
        let slot = blank(look, look.theme.slot_empty)
            .border_dp(1.0)
            .border_color(look.theme.auto_output_line)
            .text_color(look.theme.auto_output);
        return area.child(slot.child(choices::say("Read")));
    };
    let mode = t.auto.mode;
    let held = t.auto.held.is_some();
    let mut slot = Slot::new(ids.id("auto"), choices::say("Automation"))
        .text(choices::say(mode.label()))
        .tone(SlotTone::Field)
        .ink(mode_colour(look, mode, held))
        .on_event(look.slot(ids.key, SlotKind::Automation));
    // A mark: this strip has automation.
    if !t.auto.volume.is_empty() || !t.auto.pan.is_empty() {
        slot = slot.mark(Icon::Automation);
    }
    area.child(slot)
}

/// Five bars stand for the waveform of an output, which has no track icon.
fn wave_bars(ink: Rgba) -> impl gpui::IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            const HEIGHTS: [f32; 5] = [0.4, 0.8, 1.0, 0.6, 0.9];
            let mut p = Painter::new(window, bounds);
            let (w, h) = p.size();
            for (n, height) in HEIGHTS.iter().enumerate() {
                let x = w / 2.0 + (n as f32 - 2.0) * 3.0;
                let half = (h - 8.0) * height / 2.0;
                p.line((x, h / 2.0 - half), (x, h / 2.0 + half), 1.6, ink);
            }
        },
    )
    .size_full()
}

/// The track icon in a square of the track's colour, and on a Drum Machine's main strip the
/// triangle that shows its pads.
pub(super) fn icon_row(look: &Look, ids: Ids) -> Div {
    let square = div()
        .flex()
        .items_center()
        .justify_center()
        .size(dp(22.0))
        .rounded(dp(4.0))
        .bg(color(look, ids.key));
    let square = match track(look, ids.key) {
        Some((_, t)) => square.child(icons::icon(
            prowave_document::track_icons::track_icon(t),
            16.0,
        )),
        None => square.child(wave_bars(look.theme.text)),
    };
    let triangle = track(look, ids.key).and_then(|(i, _)| {
        let shown = menus::pad_triangle(look.project(), i)?;
        let icon = if shown {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        let button = prowave_ui_kit::Button::new(ids.id("pads"))
            .look(prowave_ui_kit::ButtonLook::Plain)
            .icon(icon, 10.0)
            .width(16.0)
            .label(choices::say("Show or hide the strips of the pads"))
            .tooltip(choices::say("Show or hide the strips of the pads"))
            .on_click(look.act(move |session| menus::toggle_pads(&mut session.project, i)));
        Some(div().absolute().left(dp(2.0)).child(button))
    });
    row(ICON_H).relative().child(square).children(triangle)
}
