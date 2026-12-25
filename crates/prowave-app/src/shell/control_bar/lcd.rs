//! The LCD: the playhead, the project's tempo and signature, and in Logic's Custom display the
//! locators, the MIDI activity and the loads. The menu at its right end chooses what it shows.

use gpui::{
    div, Div, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, SharedString,
    Stateful, StatefulInteractiveElement, Styled,
};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::SIGNATURE_DENOMINATORS;
use prowave_studio::control_bar::LcdMode;
use prowave_ui_kit::{dp, tooltip, Button, ButtonLook, DragValue, Icon};

use super::super::choices::say;
use super::super::controls::{self, Param};
use super::super::Look;
use super::fit;

/// The colours of the display: normal, or red while recording.
#[derive(Clone, Copy)]
struct Ink {
    bg: Rgba,
    text: Rgba,
    label: Rgba,
    dim: Rgba,
}

impl Ink {
    fn of(look: &Look) -> Ink {
        let t = look.theme;
        if look.project().recording {
            Ink {
                bg: t.lcd_rec_bg,
                text: t.lcd_rec_text,
                label: t.lcd_rec_label,
                dim: t.lcd_rec_dim,
            }
        } else {
            Ink {
                bg: t.lcd_bg,
                text: t.lcd_text,
                label: t.lcd_label,
                dim: t.lcd_dim,
            }
        }
    }
}

/// A small text, `size` points high, in `color`.
fn small(text: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(dp(size))
        .line_height(dp(size * 1.2))
        .text_color(color)
        .child(text.into())
}

/// A number with its leading zeros dimmed, right aligned in `width` points.
fn number(value: u32, digits: usize, size: f32, width: f32, color: Rgba, dim: Rgba) -> Div {
    let text = format!("{value:0digits$}");
    let zeros = text.len() - value.to_string().len();
    let (zeros, figures) = text.split_at(zeros);
    div()
        .flex()
        .flex_shrink_0()
        .justify_end()
        .w(dp(width))
        .whitespace_nowrap()
        .text_size(dp(size))
        .line_height(dp(size * 1.15))
        .text_color(color)
        .children((!zeros.is_empty()).then(|| div().text_color(dim).child(zeros.to_string())))
        .child(figures.to_string())
}

/// "009 1 1 001": bar, beat, division and tick, `size` points high.
fn position(beats: f64, look: &Look, size: f32, color: Rgba, dim: Rgba) -> Div {
    let (bar, beat, division, tick) = look.project().bbdt(beats);
    // The figures of the font are about 0.6 of its size wide.
    let digit = size * 0.62;
    div()
        .flex()
        .flex_shrink_0()
        .gap(dp(size * 0.45))
        .child(number(bar, 3, size, digit * 3.2, color, dim))
        .child(number(beat, 1, size, digit * 1.1, color, dim))
        .child(number(division, 1, size, digit * 1.1, color, dim))
        .child(number(tick, 3, size, digit * 3.2, color, dim))
}

/// The same with its captions under each figure, as the large displays have them.
fn captioned_position(look: &Look, size: f32, parts: usize, ink: Ink) -> Div {
    let p = look.project();
    let (bar, beat, division, tick) = p.bbdt(p.position_beats);
    let digit = size * 0.62;
    let figures = [
        (bar, 3, digit * 3.3, "BAR"),
        (beat, 1, digit * 1.5, "BEAT"),
        (division, 1, digit * 1.5, "DIV"),
        (tick, 3, digit * 3.3, "TICK"),
    ];
    div()
        .flex()
        .flex_shrink_0()
        .items_end()
        .gap(dp(7.0))
        .children(
            figures
                .into_iter()
                .take(parts)
                .map(|(value, digits, width, caption)| {
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(number(value, digits, size, width, ink.text, ink.dim))
                        .child(small(say(caption), 7.5, ink.label))
                }),
        )
}

/// A column of the display, `width` points wide, its lines centred.
fn column(width: f32) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .overflow_hidden()
        .w(dp(width))
}

fn line(look: &Look) -> Div {
    div()
        .flex_shrink_0()
        .w(dp(1.0))
        .h(dp(30.0))
        .bg(look.theme.lcd_line)
}

/// A right click on `part` opens the synchronization menu.
fn sync_click(look: &Look, part: Stateful<Div>) -> Stateful<Div> {
    let shell = look.shell.clone();
    part.on_mouse_down(MouseButton::Right, move |event, window, cx| {
        let at = event.position;
        shell.update(cx, |shell, cx| shell.open_sync_menu(at, window, cx));
    })
}

/// The column of the time over the position, which has the synchronization menu.
fn time_and_position(look: &Look, ink: Ink) -> Stateful<Div> {
    let p = look.project();
    let part = column(fit::POSITION_W)
        .id("lcd-smpte")
        .debug_selector(|| "lcd-smpte".to_string())
        .tooltip(tooltip(tr(
            "Right-click for the SMPTE and synchronization settings",
        )))
        .child(small(p.timecode(), 16.0, ink.text))
        .child(
            div()
                .debug_selector(|| "lcd-position".to_string())
                .child(position(p.position_beats, look, 16.0, ink.text, ink.dim)),
        );
    sync_click(look, part)
}

fn locators(look: &Look, ink: Ink) -> Stateful<Div> {
    let p = look.project();
    column(fit::LOCATORS_W)
        .id("lcd-locators")
        .debug_selector(|| "lcd-locators".to_string())
        .child(position(p.cycle_start, look, 13.0, ink.label, ink.dim))
        .child(position(p.cycle_end, look, 13.0, ink.label, ink.dim))
}

/// The tempo and the signature, dragged up and down like Logic's.
fn lcd_value(look: &Look, value: DragValue, param: Param, size: f32, ink: Ink) -> DragValue {
    value
        .bare()
        .height(size * 1.2)
        .text_size(size)
        .ink(ink.text)
        .on_edit(look.edit(param))
}

/// The tempo at the playhead: with a Tempo track that is what a drag changes. `exact` shows its
/// four decimals, as the egui app and Logic's Custom display do.
fn tempo(look: &Look, ink: Ink, size: f32, width: f32, exact: bool) -> DragValue {
    let p = look.project();
    // Half a BPM a point, as in the egui app.
    let value = DragValue::new("lcd-tempo", p.tempo_at(p.position_beats), 5.0, 990.0, 0.5)
        .step(0.5)
        .width(width)
        .label(say("Tempo"))
        .format(move |bpm| {
            if exact {
                format!("{bpm:.4}")
            } else if bpm.fract() == 0.0 {
                format!("{bpm:.0}")
            } else {
                format!("{bpm:.1}")
            }
        });
    lcd_value(look, value, Param::Tempo, size, ink)
}

/// The signature at the playhead, each of its two figures dragged on its own.
fn signature(look: &Look, ink: Ink, size: f32) -> Stateful<Div> {
    let p = look.project();
    let (_, unit) = p.signature_of_bar(p.beats_to_bar(p.position_beats) as u32);
    let at = SIGNATURE_DENOMINATORS.iter().position(|&d| d == unit);
    // As wide as its figures, so that the two sit close to the stroke.
    let width = |figure: u8| figure.to_string().len() as f32 * size * 0.62 + 4.0;
    // Ten points of drag a step, as in the egui LCD.
    let beats = DragValue::new("lcd-beats", f32::from(controls::beats(p)), 1.0, 99.0, 0.1)
        .step(1.0)
        .width(width(controls::beats(p)))
        .label(say("Beats per bar"))
        .format(|beats| format!("{beats:.0}"));
    let last = (SIGNATURE_DENOMINATORS.len() - 1) as f32;
    let notes = DragValue::new("lcd-unit", at.unwrap_or(2) as f32, 0.0, last, 0.1)
        .step(1.0)
        .width(width(unit))
        .label(say("Note value"))
        .format(|at| {
            let at = at.round().max(0.0) as usize;
            let unit = SIGNATURE_DENOMINATORS.get(at).copied().unwrap_or(4);
            unit.to_string()
        });
    div()
        .id("lcd-signature")
        .debug_selector(|| "lcd-signature".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .tooltip(tooltip(tr("Drag to change the time signature")))
        .child(lcd_value(look, beats, Param::Beats, size, ink))
        .child(small("/", size, ink.text))
        .child(lcd_value(look, notes, Param::Unit, size, ink))
}

/// Whether notes come in or go out. Neither app follows the traffic yet.
fn midi(ink: Ink) -> Stateful<Div> {
    column(fit::MIDI_W)
        .id("lcd-midi")
        .debug_selector(|| "lcd-midi".to_string())
        .items_start()
        .child(small(tr("No In"), 12.0, ink.text))
        .child(small(tr("No Out"), 12.0, ink.text))
}

/// The audio callback's load and the disk streaming thread's, 0 to 1.
fn loads(look: &Look, ink: Ink) -> Div {
    let ui = look.view();
    let bar = |id: &'static str, label: &'static str, load: f32, hint: &str| {
        let load = load.clamp(0.0, 1.0);
        let fill = if load >= 0.9 {
            look.theme.load_high
        } else {
            ink.text
        };
        let tip = trf(hint, &[&format!("{:.0}", load * 100.0)]);
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .flex()
            .items_center()
            .gap(dp(4.0))
            .h(dp(16.0))
            .tooltip(tooltip(tip))
            .child(div().w(dp(18.0)).child(small(label, 7.0, ink.label)))
            .child(
                div()
                    .w(dp(40.0))
                    .h(dp(4.0))
                    .rounded(dp(1.0))
                    .bg(ink.dim)
                    .child(div().w(dp(40.0 * load)).h_full().rounded(dp(1.0)).bg(fill)),
            )
    };
    column(fit::LOADS_W)
        .child(bar("lcd-cpu", "CPU", ui.cpu_load, "Audio DSP load: {}%"))
        .child(bar("lcd-hd", "HD", ui.hd_load, "Disk streaming load: {}%"))
}

/// Logic's Custom display, which is the egui app's: it drops columns as it narrows.
fn custom(look: &Look, ink: Ink, width: f32) -> Vec<gpui::AnyElement> {
    // The columns that are always there, and those each step of room adds.
    let mut room = width - fit::POSITION_W - fit::TEMPO_W - fit::CHEVRON_W;
    let mut fits = |column: f32| {
        let fits = room >= column;
        room -= column;
        fits
    };
    let show_signature = fits(fit::SIGNATURE_W);
    let show_locators = fits(fit::LOCATORS_W);
    let show_loads = fits(fit::LOADS_W);
    let show_midi = fits(fit::MIDI_W);
    let mut columns = vec![time_and_position(look, ink).into_any_element()];
    if show_locators {
        columns.push(line(look).into_any_element());
        columns.push(locators(look, ink).into_any_element());
    }
    columns.push(line(look).into_any_element());
    columns.push(
        column(fit::TEMPO_W)
            .child(tempo(look, ink, 17.0, fit::TEMPO_W - 6.0, true))
            .child(small(tr("Keep Tempo"), 11.0, ink.text))
            .into_any_element(),
    );
    if show_signature {
        columns.push(line(look).into_any_element());
        columns.push(
            column(fit::SIGNATURE_W)
                .child(signature(look, ink, 16.0))
                .child(small("/16", 13.0, ink.text))
                .into_any_element(),
        );
    }
    if show_midi {
        columns.push(line(look).into_any_element());
        columns.push(midi(ink).into_any_element());
    }
    if show_loads {
        columns.push(loads(look, ink).into_any_element());
    }
    columns
}

/// The large display of the position with the tempo, signature and key beside it.
fn beats_and_project(look: &Look, ink: Ink) -> Vec<gpui::AnyElement> {
    let p = look.project();
    let shown = sync_click(look, column(116.0).id("lcd-position"))
        .debug_selector(|| "lcd-position".to_string())
        .child(captioned_position(look, 27.0, 2, ink));
    vec![
        shown.into_any_element(),
        line(look).into_any_element(),
        column(56.0)
            .child(tempo(look, ink, 12.5, 52.0, false))
            .child(small(say("KEEP"), 7.5, ink.text))
            .child(small(say("TEMPO"), 7.5, ink.label))
            .into_any_element(),
        line(look).into_any_element(),
        column(58.0)
            .child(signature(look, ink, 12.5))
            .child(small(p.key, 12.0, ink.text))
            .into_any_element(),
    ]
}

/// The time in hours, minutes, seconds and frames, with its caption.
fn time(look: &Look, ink: Ink, size: f32, width: f32) -> Stateful<Div> {
    let part = column(width)
        .id("lcd-smpte")
        .debug_selector(|| "lcd-smpte".to_string())
        .tooltip(tooltip(tr(
            "Right-click for the SMPTE and synchronization settings",
        )))
        .child(small(look.project().timecode(), size, ink.text))
        .child(small(say("TIME"), 7.5, ink.label));
    sync_click(look, part)
}

fn columns(look: &Look, mode: LcdMode, width: f32) -> Vec<gpui::AnyElement> {
    let ink = Ink::of(look);
    match mode {
        LcdMode::Custom => custom(look, ink, width),
        LcdMode::BeatsAndProject => beats_and_project(look, ink),
        LcdMode::Beats => vec![sync_click(look, column(180.0).id("lcd-position"))
            .debug_selector(|| "lcd-position".to_string())
            .child(captioned_position(look, 23.0, 4, ink))
            .into_any_element()],
        LcdMode::BeatsAndTime => vec![
            column(138.0)
                .debug_selector(|| "lcd-position".to_string())
                .child(captioned_position(look, 18.0, 4, ink))
                .into_any_element(),
            line(look).into_any_element(),
            time(look, ink, 17.0, 122.0).into_any_element(),
        ],
        LcdMode::Time => vec![time(look, ink, 24.0, 208.0).into_any_element()],
    }
}

/// The display, `width` points wide.
pub(super) fn lcd(look: &Look, width: f32) -> Stateful<Div> {
    let mode = look.view().lcd_mode;
    let ink = Ink::of(look);
    let choose = {
        let shell = look.shell.clone();
        Button::new("lcd-mode")
            .look(ButtonLook::Plain)
            .icon(Icon::ChevronDown, 10.0)
            .ink(ink.label)
            .width(fit::CHEVRON_W - 2.0)
            .height(look.m.lcd_h - 8.0)
            .label(say("Display mode"))
            .on_click(move |window, cx| {
                let at = window.mouse_position();
                shell.update(cx, |shell, cx| shell.open_lcd_menu(at, window, cx));
            })
    };
    div()
        .id("lcd")
        .debug_selector(|| "lcd".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .overflow_hidden()
        .w(dp(width))
        .h(dp(look.m.lcd_h))
        .rounded(dp(look.m.radius + 2.0))
        .bg(ink.bg)
        .text_color(ink.text)
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_between()
                .overflow_hidden()
                .children(columns(look, mode, width)),
        )
        .child(choose)
}
