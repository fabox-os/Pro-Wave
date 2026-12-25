//! View > Show Live Loops: the grid of loops and the Remix FX pads, beside the Tracks area as
//! in Logic Pro, so that loops and files are dragged onto it from the browsers. What a click
//! does is the studio's, as in the egui app.

mod grid;
mod pads;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    div, App, Bounds, Context, Div, InteractiveElement, ParentElement, Pixels, Point, ScrollHandle,
    Styled, Window,
};
use prowave_document::i18n::tr;
use prowave_studio::live::{add, cell, cells, Mode, Quantize, MAX_SCENES};
use prowave_ui_kit::{
    dp, Anchoring, Button, ButtonLook, DpStyled, Edit, Grow, Icon, MenuButton, MenuEntry, MenuSpec,
    Splitter,
};

use super::browse::BrowserDrag;
use super::choices::say;
use super::layout::Layout;
use super::{tracks, Look, Shell};

/// The narrowest the grid is left, and the narrowest Tracks area beside it.
const LEAST_W: f32 = 300.0;
const LEAST_TRACKS_W: f32 = 200.0;
/// The scenes a grid shows from the start, where there is room.
const SCENES_SHOWN: f32 = 6.0;

/// What the grid keeps between frames, besides the session's view state.
#[derive(Default)]
pub(super) struct State {
    /// The width the grid was dragged to.
    width: Option<f32>,
    scroll: ScrollHandle,
    /// Where the cells were drawn at the last frame.
    cells: Rc<Cell<Bounds<Pixels>>>,
}

impl State {
    fn width(&self, main_w: f32) -> (f32, f32) {
        let most = (main_w - LEAST_TRACKS_W).max(LEAST_W);
        let usual = grid::width(SCENES_SHOWN as u8, false).min(main_w * 0.55);
        (self.width.unwrap_or(usual).clamp(LEAST_W, most), most)
    }
}

/// The Tracks area, with the grid beside it while it is shown.
pub(super) fn beside(look: &Look, cx: &App) -> Div {
    if !look.view().live.open {
        return tracks::tracks(look);
    }
    let main_w = look.layout.main_w;
    let (width, most) = look.tracks.live.width(main_w);
    let narrowed = Look {
        layout: Layout {
            main_w: (main_w - width).max(0.0),
            ..look.layout
        },
        shell: look.shell.clone(),
        ..*look
    };
    let shell = look.shell.clone();
    let divider = Splitter::new("live-divider", width, LEAST_W, most, Grow::Right)
        .label(say("Live Loops width"))
        .on_edit(move |edit, _, cx| {
            if let &Edit::Change(width) = edit {
                shell.update(cx, |shell, cx| {
                    shell.tracks.live.width = Some(width);
                    cx.notify();
                });
            }
        });
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .child(view(look, width, cx))
        .child(divider)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(tracks::tracks(&narrowed)),
        )
}

fn view(look: &Look, width: f32, cx: &App) -> Div {
    div()
        .debug_selector(|| "live-loops".to_string())
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(width))
        .min_h_0()
        .overflow_hidden()
        .bg(look.theme.mixer_bg)
        .child(header(look))
        .child(toolbar(look))
        .child(grid::grid(look, cx))
        .child(pads::pads(look, width))
}

fn header(look: &Look) -> Div {
    let close = Button::new("live-close")
        .look(ButtonLook::Plain)
        .text("×")
        .label(say("Close"))
        .height(18.0)
        .width(20.0)
        .on_click(look.act(|s| s.ui.live.open = false));
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h(dp(look.m.piano_tab_h))
        .px(dp(10.0))
        .bg(look.theme.toolbar)
        .border_b_dp(1.0)
        .border_color(look.theme.split)
        .child(say("Live Loops"))
        .child(close)
}

fn toolbar(look: &Look) -> Div {
    let p = look.project();
    let live = &look.view().live;
    let shell = look.shell.clone();
    let quantize = MenuButton::pop_up("live-quantize", p.live.quantize.shown().to_string())
        .label(say("Quantize Start:"))
        .width(76.0)
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                let now = shell.session.project.live.quantize;
                let entries = Quantize::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, q)| {
                        MenuEntry::item(i.to_string(), q.shown().to_string()).checked(*q == now)
                    })
                    .collect();
                let chosen = Quantize::ALL.iter().position(|&q| q == now).unwrap_or(0);
                let spec = MenuSpec::new(entries, Anchoring::Over(target, chosen));
                shell.show(
                    spec,
                    |shell, id, window, cx| {
                        let picked = id.parse().ok().and_then(|i: usize| Quantize::ALL.get(i));
                        if let Some(&quantize) = picked {
                            shell.session.project.live.quantize = quantize;
                            shell.acted(window, cx);
                        }
                    },
                    window,
                    cx,
                );
            });
        });
    let text = |id: &'static str, label: &str| {
        Button::new(id)
            .text(say(label))
            .height(20.0)
            .min_width(56.0)
    };
    let record = text("live-record", "Record Performance")
        .lit(look.theme.record_on)
        .on(live.recording())
        .on_click(look.act(|s| cells::toggle_recording(&mut s.project, &mut s.ui)));
    let stop =
        text("live-stop-all", "Stop All").on_click(look.act(|s| s.ui.live.stop_all(&s.project)));
    let back = text("live-back", "Back to Tracks")
        .disabled(!live.owns_tracks())
        .on_click(look.act(|s| s.ui.live.back_to_tracks(&s.project)));
    let add = text("live-add-scene", "Add Scene")
        .disabled(p.live.scenes >= MAX_SCENES)
        .on_click(look.act(|s| cells::add_scene(&mut s.project)));
    div()
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .px(dp(8.0))
        .py(dp(4.0))
        .border_b_dp(1.0)
        .border_color(look.theme.split)
        .child(say("Quantize Start:"))
        .child(quantize)
        .child(record)
        .child(stop)
        .child(back)
        .child(add)
}

/// The square stop button of a track's row.
fn stop_button(look: &Look, track: usize) -> Button {
    Button::new(("live-stop", track))
        .icon(Icon::Stop, 9.0)
        .width(22.0)
        .height(22.0)
        .label(say("Stop Track"))
        .tooltip(tr("Stop Track").to_string())
        .on_click(look.act(move |s| s.ui.live.stop(&s.project, track)))
}

impl Shell {
    /// After a tick: with the grid hidden nothing is held, and no pad stays on.
    pub(super) fn follow_live(&mut self) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        if !s.live.open {
            s.live.let_go(p);
        }
    }

    /// The right-click menu of a cell, at `at`.
    fn cell_menu(
        &mut self,
        (track, scene): (usize, u8),
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (p, s) = (&self.session.project, &self.session.ui);
        let can_add = add::selected_region(p, s).is_some();
        let mut entries = vec![
            MenuEntry::item("add", say("Add Selected Region")).enabled(can_add),
            MenuEntry::item("file", say("Add Loop or Audio File…")),
        ];
        if let Some(now) = cell(p, track, scene).map(|c| c.mode) {
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::label(say("Play Mode")));
            entries.extend(Mode::ALL.iter().enumerate().map(|(i, mode)| {
                MenuEntry::item(format!("mode-{i}"), say(mode.label())).checked(*mode == now)
            }));
            entries.push(MenuEntry::separator());
            entries.push(MenuEntry::item("clear", say("Clear Cell")));
        }
        let spec = MenuSpec::new(entries, Anchoring::At(at));
        self.show(
            spec,
            move |shell, id, window, cx| shell.cell_pick(id, (track, scene), window, cx),
            window,
            cx,
        );
    }

    fn cell_pick(
        &mut self,
        id: &str,
        (track, scene): (usize, u8),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        match id {
            "add" => add::add_selected(p, s, track, scene),
            "file" => {
                return self.pick_then(add::dialog(), window, cx, move |shell, path, _, _| {
                    let (p, s) = (&shell.session.project, &mut shell.session.ui);
                    add::add_file(p, s, track, scene, &path);
                });
            }
            "clear" => prowave_studio::live::set_cell(p, track, scene, None),
            _ => {
                let mode = id.strip_prefix("mode-").and_then(|i| i.parse().ok());
                if let Some(&mode) = mode.and_then(|i: usize| Mode::ALL.get(i)) {
                    cells::set_mode(p, track, scene, mode);
                }
            }
        }
        self.acted(window, cx);
    }

    /// A loop or a file dragged from a browser onto the cell under the pointer.
    fn drop_on_cell(&mut self, dragged: &BrowserDrag, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_files(std::slice::from_ref(&dragged.path), window, cx);
    }

    /// Files dropped on the grid: the first goes to the cell under the pointer and each of the
    /// others to the next one of its row. What is no audio opens as on the Tracks area.
    fn drop_files(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        if self.asking || self.prompting() {
            return;
        }
        let Some((track, first)) = self.cell_under(window.mouse_position(), window) else {
            return;
        };
        let (p, s) = (&self.session.project, &mut self.session.ui);
        let mut scene = first;
        for path in paths {
            if !prowave_document::import::is_audio_path(path) {
                s.open_paths.push(path.clone());
            } else if scene < MAX_SCENES {
                add::add_file(p, s, track, scene, path);
                scene += 1;
            }
        }
        self.acted(window, cx);
    }
}
