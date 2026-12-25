//! The Drummer Editor: the pad of busyness and loudness, the drummer, style and variation,
//! swing, fills, the pieces that play and the track followed; and a lane for each piece.

use gpui::{
    div, Bounds, Context, Div, InteractiveElement, MouseButton, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, Window,
};
use prowave_document::drummers;
use prowave_document::i18n::{tr, trf};
use prowave_document::pattern::{parts, DrumStyle, DrummerParams};
use prowave_studio::native_popup::Item;
use prowave_studio::piano_roll::Area as Rect;
use prowave_studio::session::Session;
use prowave_studio::step_editor::drummer::{self, Lanes};
use prowave_studio::step_editor::{part_name, style_name};
use prowave_ui_kit::{dp, Button, DpStyled, MenuButton, Slider, Taper, Target, Theme};

use super::super::canvas::{alpha, Area, Canvas, WHITE};
use super::super::choices::say;
use super::super::parts::caption;
use super::super::Look;
use super::{name_of, shown, Content};
use crate::shell::editors::Surface;
use crate::shell::editors::{self, Mouse, On, Part, Press};
use crate::shell::Shell;

/// The width of the controls, and the size of the pad, as in the egui app.
const PANEL_W: f32 = 330.0;
const PAD: (f32, f32) = (176.0, 128.0);
/// The room a lane's name takes.
const NAME_W: f32 = 92.0;

/// Changes the settings of region `at` as `change` says, and makes its notes again.
fn set(session: &mut Session, at: (usize, usize), change: impl FnOnce(&mut DrummerParams)) {
    let p = &mut session.project;
    if let Some(mut d) = drummer::drummer_of(p, at) {
        change(&mut d);
        drummer::commit(p, at, d);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Drummer,
    Style,
    Follow,
}

#[derive(Clone)]
enum Pick {
    Drummer(u8),
    Style(DrumStyle),
    Follow(Option<String>),
}

impl Shell {
    fn open_drummer_menu(
        &mut self,
        at: (usize, usize),
        menu: Menu,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &self.session.project;
        let Some(d) = drummer::drummer_of(p, at) else {
            return;
        };
        let items: Vec<Item<Pick>> = match menu {
            Menu::Drummer => (0u8..)
                .zip(drummers::DRUMMERS.iter())
                .map(|(i, who)| Item::checked(who.name, d.drummer == i, Pick::Drummer(i)))
                .collect(),
            Menu::Style => DrumStyle::ALL
                .into_iter()
                .map(|s| Item::checked(style_name(s), d.style == s, Pick::Style(s)))
                .collect(),
            Menu::Follow => {
                let none = Item::checked(tr("None"), d.follow.is_none(), Pick::Follow(None));
                let tracks = drummer::followable(p, at.0).into_iter().map(|name| {
                    let on = d.follow.as_ref() == Some(&name);
                    Item::checked(name.clone(), on, Pick::Follow(Some(name)))
                });
                std::iter::once(none).chain(tracks).collect()
            }
        };
        self.editor_menu(
            items,
            target,
            true,
            move |session, pick| {
                set(session, at, |d| match pick {
                    Pick::Drummer(i) => drummers::pick(d, i),
                    Pick::Style(style) => drummer::set_style(d, style),
                    Pick::Follow(who) => d.follow = who,
                });
            },
            window,
            cx,
        );
    }

    /// A press on the pad: the busyness and loudness follow the pointer until it is let go.
    pub(in crate::shell) fn pad_mouse(
        &mut self,
        surface: Surface,
        mouse: Mouse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = match mouse {
            Mouse::Down {
                at,
                button: MouseButton::Left,
                clicks,
                ..
            } => {
                let press = Press {
                    part: Part::DrummerPad,
                    surface,
                    button: MouseButton::Left,
                    origin: at,
                    last: at,
                    moved: false,
                    clicks,
                    on: On::Nothing,
                };
                if !self.begin_press(press) {
                    return;
                }
                self.driver.dragging = true;
                at
            }
            Mouse::Move { at, pressed, .. } => {
                if self
                    .move_press(Part::DrummerPad, surface, at, pressed, window, cx)
                    .is_none()
                {
                    return;
                }
                at
            }
            Mouse::Up { button, .. } => {
                if self.end_press(Part::DrummerPad, surface, button).is_some() {
                    self.driver.dragging = false;
                    self.acted(window, cx);
                }
                return;
            }
            _ => return,
        };
        let (p, s) = (&self.session.project, &self.session.ui);
        let Some(Content::Drummer(t, r)) = shown(p, s, surface) else {
            return;
        };
        let Some(mut d) = drummer::drummer_of(p, (t, r)) else {
            return;
        };
        if drummer::set_pad(&mut d, at.0 / PAD.0, at.1 / PAD.1) {
            drummer::commit(&mut self.session.project, (t, r), d);
            self.tick(window, cx);
        }
    }

    fn paint_pad(
        &mut self,
        surface: Surface,
        area: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = *cx.global::<Theme>();
        let (p, s) = (&self.session.project, &self.session.ui);
        let Some(Content::Drummer(ti, ri)) = shown(p, s, surface) else {
            return;
        };
        let Some(d) = drummer::drummer_of(p, (ti, ri)) else {
            return;
        };
        let mut c = Canvas::new(window, cx, area.origin);
        let (w, h) = PAD;
        let face = Area::new(0.0, 0.0, w, h);
        c.framed(face, 4.0, t.audio_ruler, alpha(WHITE, 0.2));
        for k in 1..4 {
            let at = k as f32 / 4.0;
            c.rect(Area::new(w * at, 1.0, 1.0, h - 2.0), alpha(WHITE, 0.07));
            c.rect(Area::new(1.0, h * at, w - 2.0, 1.0), alpha(WHITE, 0.07));
        }
        c.text(5.0, 10.0, 10.5, t.text_dim, tr("Loud"));
        c.text(5.0, h - 10.0, 10.5, t.text_dim, tr("Soft"));
        let x = w * f32::from(d.complexity.min(100)) / 100.0;
        let y = h - h * f32::from(d.loudness.min(100)) / 100.0;
        let dot = Area::new(x - 7.0, y - 7.0, 14.0, 14.0);
        c.framed(dot, 7.0, t.step_note, WHITE);
    }

    fn paint_lanes_of_drummer(
        &mut self,
        surface: Surface,
        area: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = *cx.global::<Theme>();
        let (p, s) = (&self.session.project, &self.session.ui);
        let Some(Content::Drummer(ti, ri)) = shown(p, s, surface) else {
            return;
        };
        let Some(d) = drummer::drummer_of(p, (ti, ri)) else {
            return;
        };
        let mut canvas = Canvas::new(window, cx, area.origin);
        let c = &mut canvas;
        let (w, h) = (
            f32::from(area.size.width) / c.point,
            f32::from(area.size.height) / c.point,
        );
        let body = Rect::new(8.0, 8.0, (w - 8.0).max(0.0), (h - 8.0).max(0.0));
        let Lanes {
            lanes,
            bars,
            notes,
            playhead,
            bottom,
        } = drummer::lanes(p, (ti, ri), body, NAME_W);
        for &(part, lane) in &lanes {
            let lane = Area::new(lane.x, lane.y, lane.w.max(0.0), lane.h);
            c.round(lane, 3.0, alpha(WHITE, 0.07));
            let ink = if d.parts & part != 0 {
                t.text
            } else {
                t.text_dim
            };
            c.text(
                lane.x + 8.0,
                lane.y + lane.h / 2.0,
                12.0,
                ink,
                part_name(part),
            );
        }
        let grid = Area::new(body.x + NAME_W, body.y, body.w - NAME_W, body.h);
        c.clip(grid, |c| {
            for &x in &bars {
                c.rect(
                    Area::new(x, body.y, 1.0, bottom - body.y),
                    alpha(WHITE, 0.18),
                );
            }
            for &(note, velocity) in &notes {
                let color = super::super::canvas::colour(
                    prowave_studio::piano_color::velocity_color(velocity),
                );
                c.round(Area::new(note.x, note.y, note.w, note.h), 1.0, color);
            }
            if let Some(x) = playhead {
                c.rect(Area::new(x, body.y, 1.0, bottom - body.y), WHITE);
            }
        });
    }
}

/// The editor of the Drummer region `at`.
pub(super) fn view(look: &Look, surface: Surface, at: (usize, usize)) -> Div {
    let selector = name_of(surface, "drummer-lanes");
    let lanes = editors::surface(
        look,
        Part::DrummerLanes,
        surface,
        move |shell, area, window, cx| {
            shell.paint_lanes_of_drummer(surface, area, window, cx);
        },
    );
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .children(panel(look, surface, at))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .debug_selector(move || selector.to_string())
                .child(lanes),
        )
}

/// The controls on the left.
fn panel(look: &Look, surface: Surface, at: (usize, usize)) -> Option<gpui::Stateful<Div>> {
    let t = look.theme;
    let p = look.project();
    let d = drummer::drummer_of(p, at)?;
    let id = |name: &str| name_of(surface, &format!("drummer-{name}"));
    let menu = |name: &str, label: &'static str, text: String, width: f32, which: Menu| {
        let shell = look.shell.clone();
        MenuButton::pop_up(id(name), text)
            .width(width)
            .label(say(label))
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_drummer_menu(at, which, target, window, cx);
                });
            })
    };
    let button =
        |key: gpui::SharedString, text: gpui::SharedString, run: fn(&mut DrummerParams)| {
            Button::new(key)
                .text(text)
                .height(20.0)
                .min_width(24.0)
                .on_click(look.act(move |session| set(session, at, run)))
        };
    let pad_selector = id("pad");
    let pad = editors::surface(
        look,
        Part::DrummerPad,
        surface,
        move |shell, area, window, cx| {
            shell.paint_pad(surface, area, window, cx);
        },
    );
    let pad = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(3.0))
        .child(
            div()
                .debug_selector(move || pad_selector.to_string())
                .w(dp(PAD.0))
                .h(dp(PAD.1))
                .child(pad),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .w(dp(PAD.0))
                .text_size(dp(10.5))
                .text_color(t.text_dim)
                .child(say("Simple"))
                .child(say("Complex")),
        );
    let side = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(dp(6.0))
        .child(menu(
            "name",
            "Drummer",
            drummers::drummer(d.drummer).name.to_string(),
            112.0,
            Menu::Drummer,
        ))
        .child(menu(
            "style",
            "Style",
            style_name(d.style).to_string(),
            112.0,
            Menu::Style,
        ))
        .child(trf("Variation {}", &[&d.seed]))
        .child(button(
            id("variation"),
            say("New Variation"),
            drummer::new_variation,
        ));
    let slider = |name: &str, label: &'static str, value: u8, put: fn(&mut DrummerParams, u8)| {
        let control = Slider::new(id(name), f32::from(value), Taper::linear(0.0, 100.0))
            .width(150.0)
            .label(say(label))
            .format(|v| format!("{}", v.round()))
            .on_edit(look.figure(false, move |session, v| {
                set(session, at, |d| put(d, v.round().clamp(0.0, 100.0) as u8));
            }));
        div()
            .flex()
            .items_center()
            .gap(dp(8.0))
            .child(control)
            .child(format!("{value}"))
            .child(say(label))
    };
    let toggles = parts::LIST.into_iter().enumerate().map(|(i, part)| {
        Button::new(id(&format!("part-{i}")))
            .text(part_name(part))
            .height(20.0)
            .min_width(24.0)
            .on(d.parts & part != 0)
            .on_click(look.act(move |session| {
                set(session, at, |d| drummer::toggle_part(d, part));
            }))
    });
    let follow = d.follow.clone().unwrap_or_else(|| tr("None").to_string());
    let selector = id("panel");
    Some(
        div()
            .id(id("panel"))
            .debug_selector(move || selector.to_string())
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(dp(PANEL_W))
            .min_h_0()
            .overflow_y_scroll()
            .gap(dp(6.0))
            .px(dp(14.0))
            .py(dp(12.0))
            .bg(t.toolbar)
            .border_r_dp(1.0)
            .border_color(t.split)
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap(dp(12.0))
                    .child(pad)
                    .child(side),
            )
            .child(slider("swing", "Swing", d.swing, |d, v| d.swing = v))
            .child(slider("fills", "Fills", d.fills, |d, v| d.fills = v))
            .child(div().flex().flex_wrap().gap(dp(4.0)).children(toggles))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(6.0))
                    .child(caption(look, "Follow:"))
                    .child(menu("follow", "Follow", follow, 140.0, Menu::Follow)),
            )
            .child(
                div().flex().child(
                    Button::new(id("convert"))
                        .text(say("Convert to MIDI Region"))
                        .height(20.0)
                        .min_width(24.0)
                        .on_click(look.act(move |session| {
                            session.project.convert_to_midi_region(at.0, at.1);
                        })),
                ),
            ),
    )
}
