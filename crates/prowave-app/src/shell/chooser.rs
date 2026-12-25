//! Project Chooser, shown by File > New from Template…: it covers the window with New Project,
//! Recent and Project Templates, as Logic's does, until a choice opens a project or Cancel
//! goes back to the open one.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    div, AnyElement, App, ClickEvent, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, UniformListScrollHandle,
    Window,
};
use prowave_document::i18n::tr;
use prowave_document::track_icons::IconKind;
use prowave_studio::file_commands::FileCmd;
use prowave_studio::start_screen::{choice, choose, Chooser, Section, Template};
use prowave_ui_kit::{dp, virtual_list, Button, DpStyled, Theme};

use super::choices::say;
use super::tracks::icons;
use super::{Look, Shell};

const SIDEBAR_W: f32 = 220.0;
const TILE: (f32, f32) = (190.0, 170.0);
const GAP: f32 = 18.0;
const PADDING: f32 = 28.0;
const RECENT_H: f32 = 44.0;
const ICON: f32 = 56.0;

/// What the grid shows for a template.
struct Tile {
    icon: IconKind,
    name: SharedString,
    about: SharedString,
}

/// The built-in templates of the section, then the saved ones.
fn tiles(c: &Chooser) -> Vec<Tile> {
    let builtin: &[Template] = if c.section == Section::NewProject {
        &[Template::Empty]
    } else {
        &Template::ALL
    };
    let mut out: Vec<Tile> = builtin
        .iter()
        .map(|t| Tile {
            icon: t.icon(),
            name: say(t.name()),
            about: say(t.about()),
        })
        .collect();
    if c.section == Section::Templates {
        out.extend(c.user.iter().map(|path| Tile {
            icon: IconKind::Note,
            name: stem(path),
            about: say("Saved template."),
        }));
    }
    out
}

fn stem(path: &std::path::Path) -> SharedString {
    let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("?");
    name.to_string().into()
}

impl Shell {
    fn chooser_section(&mut self, section: Section, cx: &mut Context<Self>) {
        if let Some(c) = self.session.ui.chooser.as_mut() {
            if c.section != section {
                (c.section, c.selected) = (section, 0);
                cx.notify();
            }
        }
    }

    /// A click selects; a double-click chooses.
    fn chooser_click(
        &mut self,
        at: usize,
        twice: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(c) = self.session.ui.chooser.as_mut() {
            c.selected = at;
            cx.notify();
        }
        if twice {
            self.chooser_choose(window, cx);
        }
    }

    /// Opens what is selected. The chooser stays until the File command has opened a project,
    /// so a cancelled "save changes?" question lands back on it.
    fn chooser_choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ui = &mut self.session.ui;
        let Some(c) = ui.chooser.as_ref() else { return };
        if let Some(chosen) = choice(c, ui.recent.paths()) {
            choose(chosen, ui);
            self.acted(window, cx);
        }
    }

    /// Return chooses and Escape goes back to the open project. Returns whether it took `key`.
    pub(super) fn chooser_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.session.ui.chooser.is_none() {
            return false;
        }
        match key {
            "enter" => self.chooser_choose(window, cx),
            "escape" => {
                self.session.ui.chooser = None;
                self.acted(window, cx);
            }
            _ => return false,
        }
        true
    }
}

fn sidebar(look: &Look, c: &Chooser) -> Div {
    let t = look.theme;
    let sections = Section::ALL.into_iter().enumerate().map(|(i, section)| {
        let on = c.section == section;
        let shell = look.shell.clone();
        let row = div()
            .id(("chooser-section", i))
            .debug_selector(move || format!("chooser-section:{i}"))
            .flex()
            .items_center()
            .h(dp(28.0))
            .px(dp(12.0))
            .rounded(dp(6.0))
            .text_size(dp(13.5))
            .role(Role::Tab)
            .aria_selected(on)
            .aria_label(SharedString::from(section.label()))
            .child(SharedString::from(section.label()))
            .on_click(move |_, _, cx| {
                shell.update(cx, |shell, cx| shell.chooser_section(section, cx));
            });
        if on {
            row.bg(t.chooser_accent)
        } else {
            row.hover(move |s| s.bg(t.chooser_tile))
        }
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(SIDEBAR_W))
        .gap(dp(4.0))
        .px(dp(10.0))
        .bg(t.chooser_side)
        .child(
            div()
                .flex()
                .items_center()
                .h(dp(56.0))
                .px(dp(10.0))
                .text_size(dp(18.0))
                .child("Pro Wave"),
        )
        .children(sections)
}

fn tile(shell: &Entity<Shell>, i: usize, shown: &Tile, selected: bool, cx: &App) -> AnyElement {
    let t = *cx.global::<Theme>();
    let shell = shell.clone();
    let edge = if selected {
        t.chooser_accent
    } else {
        t.chooser_tile
    };
    div()
        .id(("chooser-tile", i))
        .debug_selector(move || format!("chooser-tile:{i}"))
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .w(dp(TILE.0))
        .h(dp(TILE.1))
        .pt(dp(22.0))
        .px(dp(8.0))
        .gap(dp(8.0))
        .rounded(dp(8.0))
        .bg(t.chooser_tile)
        .border_dp(2.0)
        .border_color(edge)
        .role(Role::ListBoxOption)
        .aria_selected(selected)
        .aria_label(shown.name.clone())
        .child(div().size(dp(ICON)).child(icons::icon(shown.icon, ICON)))
        .child(
            div()
                .w_full()
                .flex()
                .justify_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .pt(dp(10.0))
                .text_size(dp(14.0))
                .child(shown.name.clone()),
        )
        .child(
            div()
                .text_center()
                .text_size(dp(11.0))
                .text_color(t.text_dim)
                .child(shown.about.clone()),
        )
        .on_click(move |event: &ClickEvent, window, cx| {
            let twice = event.click_count() >= 2;
            shell.update(cx, |shell, cx| shell.chooser_click(i, twice, window, cx));
        })
        .into_any_element()
}

/// The grid of templates, a row of the list for each row of tiles.
fn grid(look: &Look, c: &Chooser, width: f32, scroll: &UniformListScrollHandle) -> AnyElement {
    let tiles = Rc::new(tiles(c));
    let per_row = (((width + GAP) / (TILE.0 + GAP)).floor() as usize).max(1);
    let shell = look.shell.clone();
    let selected = c.selected;
    let rows = tiles.len().div_ceil(per_row);
    virtual_list("chooser-grid", rows, scroll, move |range, _, cx| {
        range
            .map(|row| {
                let first = row * per_row;
                let shown = tiles.iter().enumerate().skip(first).take(per_row);
                div()
                    .flex()
                    .gap(dp(GAP))
                    .pb(dp(GAP))
                    .h(dp(TILE.1 + GAP))
                    .children(shown.map(|(i, one)| tile(&shell, i, one, selected == i, cx)))
                    .into_any_element()
            })
            .collect()
    })
    .into_any_element()
}

fn recent(look: &Look, c: &Chooser, scroll: &UniformListScrollHandle) -> AnyElement {
    let paths: Rc<Vec<PathBuf>> = Rc::new(look.view().recent.paths().to_vec());
    if paths.is_empty() {
        return div()
            .text_size(dp(13.0))
            .text_color(look.theme.text_dim)
            .child(say(
                "No recent projects. Start one from New Project or Project Templates.",
            ))
            .into_any_element();
    }
    let shell = look.shell.clone();
    let selected = c.selected;
    virtual_list(
        "chooser-recent",
        paths.len(),
        scroll,
        move |range, _, cx| {
            let t = *cx.global::<Theme>();
            range
                .filter_map(|i| {
                    let path = paths.get(i)?;
                    let folder = path.parent().map(|d| d.display().to_string());
                    let shell = shell.clone();
                    let row = div()
                        .id(("chooser-recent", i))
                        .debug_selector(move || format!("chooser-recent:{i}"))
                        .flex()
                        .flex_col()
                        .w_full()
                        .justify_center()
                        .h(dp(RECENT_H - 4.0))
                        .px(dp(12.0))
                        .rounded(dp(6.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .role(Role::ListBoxOption)
                        .aria_selected(selected == i)
                        .aria_label(stem(path))
                        .child(div().text_size(dp(14.0)).child(stem(path)))
                        .child(
                            div()
                                .text_size(dp(11.0))
                                .text_color(if selected == i { t.text } else { t.text_dim })
                                .child(SharedString::from(folder.unwrap_or_default())),
                        )
                        .on_click(move |event: &ClickEvent, window, cx| {
                            let twice = event.click_count() >= 2;
                            shell.update(cx, |shell, cx| shell.chooser_click(i, twice, window, cx));
                        });
                    let row = if selected == i {
                        row.bg(t.chooser_accent)
                    } else {
                        row.hover(move |s| s.bg(t.chooser_tile))
                    };
                    Some(div().h(dp(RECENT_H)).child(row).into_any_element())
                })
                .collect()
        },
    )
    .into_any_element()
}

/// Open an existing project… on the left; Cancel and Choose on the right.
fn footer(look: &Look, c: &Chooser) -> Div {
    let t = look.theme;
    let can = choice(c, look.view().recent.paths()).is_some();
    let open = Button::new("chooser-open")
        .text(tr("Open an existing project…"))
        .min_width(180.0)
        .height(24.0)
        .on_click(look.act(|s| s.ui.file_cmd = Some(FileCmd::Open)));
    let cancel = Button::new("chooser-cancel")
        .text(tr("Cancel"))
        .width(80.0)
        .height(24.0)
        .on_click(look.act(|s| s.ui.chooser = None));
    let choose = Button::new("chooser-choose")
        .text(tr("Choose"))
        .width(80.0)
        .height(24.0)
        .lit(t.chooser_accent)
        .on(true)
        .disabled(!can)
        .on_click(look.on_shell(|shell, window, cx| shell.chooser_choose(window, cx)));
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(56.0))
        .px(dp(24.0))
        .border_t_dp(1.0)
        .border_color(t.chooser_tile)
        .child(open)
        .child(div().flex_1())
        .child(cancel)
        .child(choose)
}

/// The chooser, filling the window under the menu bar, while it is up. `width` is the
/// window's, in points.
pub(super) fn screen(look: &Look, width: f32, scroll: &UniformListScrollHandle) -> Option<Div> {
    let c = look.view().chooser.as_ref()?;
    let room = width - SIDEBAR_W - 2.0 * PADDING;
    let body = match c.section {
        Section::Recent => recent(look, c, scroll),
        _ => grid(look, c, room, scroll),
    };
    Some(
        div()
            .debug_selector(|| "chooser".to_string())
            .flex()
            .flex_1()
            .min_h_0()
            .bg(look.theme.chooser_bg)
            .child(sidebar(look, c))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .px(dp(PADDING))
                            .pt(dp(24.0))
                            .gap(dp(18.0))
                            .child(
                                div()
                                    .text_size(dp(20.0))
                                    .child(SharedString::from(c.section.label())),
                            )
                            .child(div().flex_1().min_h_0().child(body)),
                    )
                    .child(footer(look, c)),
            ),
    )
}
