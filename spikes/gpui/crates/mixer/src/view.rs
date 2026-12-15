//! Inspector pair on the left, mixer row on the right, one shared `Mixer` model behind both.

use std::time::Duration;

use gpui::{
    div, px, rgb, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Render, Styled, Window,
};
use prowave_gpui_kit::fader_law::db_to_frac;
use prowave_gpui_kit::theme::*;

use crate::demo::demo_mixer;
use crate::model::Mixer;
use crate::strip::{channel_strip, EQ_H, GAP, GR_H, ICON_H, INSERT_ROWS, PAN_H, ROW_H};

pub const MIX_W: f32 = 72.0;
pub const INSPECTOR_W: f32 = 72.0;
pub const MIX_FADER_H: f32 = 260.0;
pub const INSPECTOR_FADER_H: f32 = 260.0;
const LABEL_W: f32 = 78.0;
const INSPECTOR_PANEL_W: f32 = 178.0;

#[derive(Clone, Copy)]
pub enum Target {
    Fader(usize),
    Pan(usize),
    Send(usize, usize),
}

struct Drag {
    target: Target,
    start_y: f32,
    start: f32,
    at: (f32, f32),
}

pub struct MixerView {
    pub mixer: Mixer,
    drag: Option<Drag>,
    phase: f32,
}

impl MixerView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(33))
                .await;
            if this.update(cx, |v, cx| v.tick(cx)).is_err() {
                break;
            }
        })
        .detach();
        Self {
            mixer: demo_mixer(),
            drag: None,
            phase: 0.0,
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.phase += 0.033;
        for (i, s) in self.mixer.strips.iter_mut().enumerate() {
            let t = self.phase * 2.1 + i as f32 * 1.3;
            let swing = 9.0 * t.sin() + 4.0 * (t * 2.7).sin();
            s.level_db = [s.db - 12.0 + swing, s.db - 12.0 + 9.0 * (t + 0.6).sin()];
        }
        for s in &mut self.mixer.strips {
            let top = s.level_db[0].max(s.level_db[1]);
            s.peak_db = if top > s.peak_db {
                top
            } else {
                (s.peak_db - 0.12).max(-90.0)
            };
        }
        cx.notify();
    }

    pub fn begin(&mut self, target: Target, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        if ev.click_count >= 2 {
            match target {
                Target::Fader(i) => self.mixer.strips[i].set_db(0.0),
                Target::Pan(i) => self.mixer.strips[i].set_pan(0.0),
                Target::Send(i, n) => self.mixer.strips[i].set_send_db(n, -12.0),
            }
            cx.notify();
            return;
        }
        let strips = &self.mixer.strips;
        let start = match target {
            Target::Fader(i) => db_to_frac(strips[i].db),
            Target::Pan(i) => strips[i].pan,
            Target::Send(i, n) => strips[i].sends[n].as_ref().map_or(0.0, |x| x.level_db),
        };
        self.drag = Some(Drag {
            target,
            start_y: f32::from(ev.position.y),
            start,
            at: (f32::from(ev.position.x), f32::from(ev.position.y)),
        });
        cx.notify();
    }

    fn drag_to(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(d) = &mut self.drag else { return };
        d.at = (f32::from(ev.position.x), f32::from(ev.position.y));
        let up = d.start_y - f32::from(ev.position.y);
        let fine = if ev.modifiers.shift { 0.2 } else { 1.0 };
        match d.target {
            Target::Fader(i) => {
                self.mixer.strips[i].set_fader_frac(d.start + fine * up / (MIX_FADER_H - 22.0));
            }
            Target::Pan(i) => self.mixer.strips[i].set_pan(d.start + fine * up / 60.0),
            Target::Send(i, n) => self.mixer.strips[i].set_send_db(n, d.start + fine * up * 0.5),
        }
        cx.notify();
    }
}

fn label_column() -> impl IntoElement {
    let row = |text: &'static str, h: f32| {
        div()
            .h(px(h))
            .flex()
            .items_center()
            .justify_end()
            .pr(px(4.))
            .text_size(px(9.5))
            .text_color(rgb(0xb4_b4b4))
            .child(text)
    };
    let two = 2.0 * ROW_H + GAP;
    div()
        .w(px(LABEL_W))
        .flex()
        .flex_col()
        .gap(px(GAP))
        .py(px(2.))
        .child(row("Setting", ROW_H))
        .child(row("Gain Reduction", GR_H))
        .child(row("EQ", EQ_H))
        .child(row("Input", two))
        .child(row("Audio FX", INSERT_ROWS * ROW_H + 2.0))
        .child(row("Sends", ROW_H))
        .child(row("Output", ROW_H))
        .child(row("Group", ROW_H))
        .child(row("Automation", ROW_H))
        .child(row("", ICON_H))
        .child(row("Pan", PAN_H))
        .child(row("VCA", ROW_H))
        .child(row("dB", ROW_H))
}

fn header(text: String) -> gpui::Div {
    div()
        .h(px(16.))
        .px(px(6.))
        .flex()
        .items_center()
        .text_size(px(10.))
        .text_color(rgb(0xd8_d8d8))
        .child(text)
}

impl MixerView {
    fn drag_bubble(&self) -> Option<gpui::Div> {
        let d = self.drag.as_ref()?;
        let (name, value) = match d.target {
            Target::Fader(i) => ("Volume", format!("{} dB", self.mixer.strips[i].db_text())),
            Target::Pan(i) => ("Pan", self.mixer.strips[i].pan_text()),
            Target::Send(i, n) => {
                let db = self.mixer.strips[i].sends[n].as_ref()?.level_db;
                ("Send", format!("{db:.1} dB"))
            }
        };
        Some(
            div()
                .absolute()
                .left(px(d.at.0 + 16.0))
                .top(px(d.at.1 - 30.0))
                .px(px(7.))
                .py(px(3.))
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(0x8a_8a8a))
                .bg(rgb(0x1e_1e1e))
                .text_size(px(11.))
                .text_color(rgb(TEXT))
                .child(format!("{name}: {value}")),
        )
    }
}

impl Render for MixerView {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.mixer.strips.len();
        let sel = self.mixer.selected;
        let out = n - 2;
        let mut inspector = div().flex().gap(px(16.)).px(px(8.));
        for i in [sel, out] {
            inspector = inspector.child(channel_strip(self, i, INSPECTOR_W, INSPECTOR_FADER_H, cx));
        }
        let mut row = div().flex().gap(px(2.)).child(label_column());
        for i in 0..n {
            row = row.child(channel_strip(self, i, MIX_W, MIX_FADER_H, cx));
        }
        let chip = |t: &'static str| {
            div()
                .px(px(7.))
                .h(px(16.))
                .flex()
                .items_center()
                .rounded(px(3.))
                .text_size(px(10.))
                .bg(rgb(PLUGIN_BLUE))
                .text_color(rgb(TEXT))
                .child(t)
        };
        let bubble = self.drag_bubble();
        div()
            .size_full()
            .relative()
            .flex()
            .bg(rgb(MIXER_BG))
            .text_color(rgb(TEXT))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| this.drag_to(ev, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.drag = None),
            )
            .child(
                div()
                    .w(px(INSPECTOR_PANEL_W))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .bg(rgb(PANEL_BG))
                    .child(header(format!("Region: {} selected", n)).bg(rgb(0x57_5757)))
                    .child(
                        header(format!("Track: {}", self.mixer.strips[sel].name))
                            .bg(rgb(0x57_5757)),
                    )
                    .child(inspector),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .child(
                        div()
                            .h(px(26.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .bg(rgb(TOOLBAR_BG))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(TEXT_DIM))
                                    .mr(px(8.))
                                    .child("Single  Tracks  All"),
                            )
                            .child(chip("Audio"))
                            .child(chip("Inst"))
                            .child(chip("Aux"))
                            .child(chip("Bus"))
                            .child(chip("Output"))
                            .child(chip("Master/VCA")),
                    )
                    .child(div().p(px(6.)).child(row)),
            )
            .children(bubble)
    }
}
