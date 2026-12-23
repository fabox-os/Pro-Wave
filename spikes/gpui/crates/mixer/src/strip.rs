//! One channel strip, laid out like Logic Pro X. The same function draws the Inspector strip
//! and the Mixer row.

use gpui::{
    canvas, div, point, px, rgb, Context, Div, InteractiveElement, MouseButton, ParentElement,
    PathBuilder, Styled,
};
use prowave_gpui_kit::theme::*;
use prowave_gpui_kit::widgets::{
    fader, knob, link_icon, meter, meter_scale, pill, shaded, track_icon,
};

use crate::model::{AutoMode, Kind, SEND_MIN_DB};
use crate::view::{MixerView, Target};

pub const ROW_H: f32 = 15.0;
pub const GAP: f32 = 2.0;
pub const GR_H: f32 = 5.0;
pub const EQ_H: f32 = 34.0;
pub const PAN_H: f32 = 34.0;
pub const ICON_H: f32 = 22.0;
pub const INSERT_ROWS: f32 = 4.0;

fn slot(label: &str, fill: u32, text: u32) -> Div {
    div()
        .h(px(ROW_H))
        .w_full()
        .px(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(rgb(0x47_4747))
        .bg(shaded(fill))
        .text_color(rgb(text))
        .text_size(px(9.))
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .truncate()
                .text_center()
                .child(label.to_string()),
        )
}

fn plugin_slot(label: &str, on: bool) -> Div {
    let (fill, edge) = if on {
        (PLUGIN_BLUE, PLUGIN_BLUE_EDGE)
    } else {
        (PLUGIN_OFF, 0x44_4444)
    };
    slot(label, fill, TEXT)
        .border_color(rgb(edge))
        .text_color(rgb(if on { 0xff_ffff } else { 0xb0_b0b0 }))
}

fn eq_thumb(on: bool) -> Div {
    let base = div().h(px(EQ_H)).w_full().rounded(px(2.)).bg(rgb(FIELD_BG));
    if !on {
        return base
            .bg(rgb(SLOT_DARK))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.))
            .text_color(rgb(0x8c_8c8c))
            .child("EQ");
    }
    base.child(
        canvas(
            |_, _, _| (),
            |b, _, window, _| {
                let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
                let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                let curve = |t: f32| 0.78 - (1.0 / (1.0 + (-(t - 0.18) * 16.0).exp())) * 0.5;
                let mut fillp = PathBuilder::fill();
                fillp.move_to(point(px(x), px(y + h)));
                let mut line = PathBuilder::stroke(px(1.3));
                for i in 0..=28 {
                    let t = i as f32 / 28.0;
                    let p = point(px(x + t * w), px(y + h * curve(t)));
                    fillp.line_to(p);
                    if i == 0 {
                        line.move_to(p)
                    } else {
                        line.line_to(p)
                    }
                }
                fillp.line_to(point(px(x + w), px(y + h)));
                fillp.close();
                if let Ok(path) = fillp.build() {
                    window.paint_path(path, rgb(0x3a_5f98));
                }
                if let Ok(path) = line.build() {
                    window.paint_path(path, rgb(0x5f_9bf2));
                }
            },
        )
        .size_full(),
    )
}

/// `width` is the strip width, `fader_h` the height of the fader and meter area.
pub fn channel_strip(
    view: &MixerView,
    i: usize,
    width: f32,
    fader_h: f32,
    cx: &mut Context<MixerView>,
) -> Div {
    let s = &view.mixer.strips[i];
    let selected = view.mixer.selected == i;
    let audible = view.mixer.audible(i);
    let master = s.kind == Kind::Master;
    let outline = match s.kind {
        Kind::Bus => Some(OUT_PURPLE),
        Kind::Master => Some(MASTER_PINK),
        _ => None,
    };

    let mut col = div()
        .w(px(width))
        .flex()
        .flex_col()
        .gap(px(GAP))
        .p(px(2.))
        .rounded(px(3.))
        .bg(rgb(if selected { STRIP_SEL } else { STRIP_BG }))
        .border_1()
        .border_color(rgb(outline.unwrap_or(STRIP_BG)));

    col = col
        .child(slot("Setting", SLOT, TEXT_DIM))
        .child(gain_reduction(
            s.inserts
                .iter()
                .flatten()
                .any(|p| p.name == "Compressor" && p.on),
            s.level_db[0],
        ))
        .child(eq_thumb(s.eq));
    col = col.child(slot(
        if s.kind == Kind::Instrument {
            "MIDI FX"
        } else {
            ""
        },
        SLOT,
        TEXT,
    ));
    col = col.child(match (s.kind, s.source) {
        (Kind::Instrument, Some(n)) => plugin_slot(n, true),
        (Kind::Audio, Some(n)) => channel_mode(Some(n)),
        _ if s.kind == Kind::Bus => channel_mode(None),
        _ => slot("", SLOT_DARK, TEXT),
    });

    let mut inserts = div()
        .flex()
        .flex_col()
        .p(px(1.))
        .rounded(px(3.))
        .bg(rgb(SLOT_DARK));
    for (n, ins) in s.inserts.iter().enumerate() {
        let el = match ins {
            Some(p) => plugin_slot(p.name, p.on),
            None => slot("", SLOT_DARK, TEXT).border_color(rgb(SLOT_DARK)),
        };
        inserts = inserts.child(el.id(("insert", i * 8 + n)).cursor_pointer().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.mixer.strips[i].toggle_insert(n);
                cx.notify();
            }),
        ));
    }
    col = col.child(inserts);

    for (n, snd) in s.sends.iter().enumerate() {
        let (label, level) = match snd {
            Some(x) => (
                plugin_slot(x.bus, true),
                (x.level_db - SEND_MIN_DB) / -SEND_MIN_DB,
            ),
            None => (slot("Sends", SLOT, TEXT), 0.0),
        };
        col = col.child(
            div().flex().items_center().gap(px(3.)).child(label).child(
                div()
                    .id(("send", i * 8 + n))
                    .cursor_ns_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev, _, cx| this.begin(Target::Send(i, n), ev, cx)),
                    )
                    .child(knob(level, 14., false, 0x9c_9c9c)),
            ),
        );
    }
    col = col
        .child(slot(
            if master { "" } else { s.output },
            if master { SLOT_DARK } else { SLOT_OUT },
            0xff_ffff,
        ))
        .child(slot("Group", SLOT_DARK, 0x8c_8c8c))
        .child(
            auto_button(s.auto)
                .id(("auto", i))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        let m = &mut this.mixer.strips[i];
                        m.auto = m.auto.next();
                        cx.notify();
                    }),
                ),
        );
    col = col.child(
        div()
            .h(px(ICON_H))
            .flex()
            .items_center()
            .justify_center()
            .child(track_icon(s.kind == Kind::Audio, s.color)),
    );
    col = col.child(
        div()
            .h(px(PAN_H))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id(("pan", i))
                    .cursor_ns_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev, _, cx| this.begin(Target::Pan(i), ev, cx)),
                    )
                    .child(knob((s.pan + 1.0) / 2.0, 30., true, 0x2f_d45b)),
            ),
    );
    col = col.child(match s.vca {
        Some(v) => slot(v, SLOT_DARK, 0xb0_78ff),
        None => slot("", SLOT_DARK, TEXT).border_color(rgb(SLOT_DARK)),
    });
    let field = |text: String, color: u32| {
        div()
            .flex_1()
            .h(px(ROW_H))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(2.))
            .bg(rgb(FIELD_BG))
            .text_size(px(10.))
            .text_color(rgb(color))
            .child(text)
    };
    let peak = if s.peak_db <= -60.0 {
        String::new()
    } else {
        format!("{:.1}", s.peak_db)
    };
    col = col.child(
        div()
            .flex()
            .gap(px(3.))
            .child(field(s.db_text(), TEXT))
            .child(field(peak, 0x4c_d04c)),
    );

    let lit = if audible { s.level_db } else { [-90.0; 2] };
    col = col.child(
        div()
            .h(px(fader_h))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id(("fader", i))
                    .cursor_ns_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev, _, cx| this.begin(Target::Fader(i), ev, cx)),
                    )
                    .child(fader(s.db, fader_h)),
            )
            .child(meter_scale(fader_h))
            .child(
                div()
                    .flex()
                    .gap(px(1.))
                    .child(meter(lit[0], s.peak_db, fader_h))
                    .child(meter(lit[1], s.peak_db, fader_h)),
            ),
    );

    let toggle = |label: &'static str,
                  on: bool,
                  color: u32,
                  id: &'static str,
                  flip: fn(&mut crate::model::Strip)| {
        pill(label, on, color)
            .id((id, i))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    flip(&mut this.mixer.strips[i]);
                    cx.notify();
                }),
            )
    };
    let mut buttons = div().flex().gap(px(3.)).justify_center();
    buttons = buttons.child(toggle("M", s.mute, MUTE_ON, "mute", |s| s.mute ^= true));
    if !master {
        buttons = buttons.child(toggle("S", s.solo, SOLO_ON, "solo", |s| s.solo ^= true));
    }
    col = col.child(buttons);
    let extra = div().h(px(15.)).flex().gap(px(3.)).justify_center();
    col = col.child(match s.kind {
        Kind::Audio => extra
            .child(pill("R", s.rec, REC_RED))
            .child(pill("I", false, MUTE_ON)),
        Kind::Bus => extra.child(pill("Bnce", false, MUTE_ON)),
        _ => extra,
    });

    col.child(
        div()
            .id(("name", i))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.mixer.select(i);
                    cx.notify();
                }),
            )
            .h(px(18.))
            .w_full()
            .px(px(3.))
            .flex()
            .items_center()
            .rounded(px(2.))
            .bg(shaded(s.color))
            .text_size(px(10.))
            .text_color(rgb(0xff_ffff))
            .child(div().w_full().truncate().text_center().child(s.name)),
    )
}

fn gain_reduction(active: bool, level_db: f32) -> Div {
    let bar = div()
        .h(px(GR_H))
        .w_full()
        .rounded(px(1.))
        .bg(rgb(SLOT_DARK))
        .flex()
        .justify_end();
    if !active {
        return bar;
    }
    let width = ((level_db + 40.0) / 40.0).clamp(0.05, 0.9) * 0.5;
    bar.child(
        div()
            .h_full()
            .w(gpui::relative(width))
            .rounded(px(1.))
            .bg(rgb(0x9b_4ce8)),
    )
}

fn channel_mode(label: Option<&str>) -> Div {
    let base = div()
        .h(px(ROW_H))
        .w_full()
        .flex()
        .items_center()
        .gap(px(3.))
        .rounded(px(3.))
        .border_1()
        .border_color(rgb(0x47_4747))
        .bg(shaded(SLOT))
        .px(px(3.))
        .child(link_icon());
    match label {
        Some(n) => base.child(
            div()
                .flex_1()
                .text_size(px(9.))
                .text_color(rgb(TEXT))
                .truncate()
                .child(format!("In {n}")),
        ),
        None => base.justify_center(),
    }
}

fn auto_button(mode: AutoMode) -> Div {
    let (fill, text) = match mode {
        AutoMode::Off => (SLOT_DARK, 0x9a_9a9a),
        AutoMode::Read => (SLOT, READ_GREEN),
        AutoMode::Touch => (0x9c_8400, 0xff_ffff),
        AutoMode::Latch => (0xc9_650b, 0xff_ffff),
        AutoMode::Write => (0xc4_2f28, 0xff_ffff),
    };
    slot(mode.label(), fill, text)
}
