//! All Files, as Logic's File Browser: Back, the enclosing folder, Computer and Home, the
//! folder's path, a search, and the folder in columns. A click opens a folder or plays a
//! sound, a double click adds a file, a drag puts it on the Tracks area.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    div, AnyElement, App, ClickEvent, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    UniformListScrollHandle, Window,
};
use prowave_document::i18n::trf;
use prowave_studio::file_browser::files_pane::{self, FilesPane};
use prowave_studio::file_browser::scan::{Entry, Sort};
use prowave_studio::file_browser::{computer, home};
use prowave_ui_kit::{dp, icon, tooltip, virtual_list, DpStyled, Icon, MenuButton, Theme};

use super::drag;
use super::rows::{self, cell, cut};
use crate::shell::choices::say;
use crate::shell::{Look, Shell};

const ICON_W: f32 = 16.0;
const SIZE_W: f32 = 58.0;
const KIND_W: f32 = 50.0;

/// What the list was worked out for: the folder and order listed, its length and the search.
type Key = (Option<(PathBuf, Sort)>, usize, String);

#[derive(Default)]
pub(in crate::shell) struct List {
    key: Option<Key>,
    shown: Rc<Vec<usize>>,
    scroll: UniformListScrollHandle,
    /// The file last clicked: only a second click on the same one is a double click.
    last: Option<PathBuf>,
}

impl List {
    pub(super) fn shown(&self) -> &[usize] {
        &self.shown
    }

    pub(super) fn refresh(&mut self, v: &FilesPane) {
        let same = self
            .key
            .as_ref()
            .is_some_and(|k| k.0 == v.listed && k.1 == v.entries.len() && k.2 == v.search);
        if same {
            return;
        }
        let folder = |of: &Option<(PathBuf, Sort)>| of.as_ref().map(|(d, _)| d.clone());
        if self
            .key
            .as_ref()
            .is_some_and(|k| folder(&k.0) != folder(&v.listed))
        {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.shown = Rc::new(v.shown());
        self.key = Some((v.listed.clone(), v.entries.len(), v.search.clone()));
    }
}

impl Shell {
    fn file_clicked(
        &mut self,
        path: &Path,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = &self.session.ui.browser.files.entries;
        let Some(entry) = entries.iter().find(|e| e.path == path).cloned() else {
            return;
        };
        let again = clicks == 2 && self.browse.files.last.as_deref() == Some(path);
        let s = &mut self.session.ui;
        let moved = files_pane::clicked(s, &entry);
        if again {
            files_pane::double_clicked(s, &entry);
        }
        self.browse.files.last = (!moved).then(|| entry.path.clone());
        self.acted(window, cx);
    }

    /// Back, Enclosing Folder, Computer and Home.
    fn go_folder(&mut self, to: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let v = &mut self.session.ui.browser.files;
        match to {
            Some(to) => v.go(to),
            None => v.back(),
        }
        self.browse.files.last = None;
        self.acted(window, cx);
    }

    fn sort_files(&mut self, sort: Sort, window: &mut Window, cx: &mut Context<Self>) {
        self.session.ui.browser.files.sort = sort;
        self.acted(window, cx);
    }
}

fn places(look: &Look) -> Div {
    let v = &look.view().browser.files;
    let dir = v.dir.clone().unwrap_or_default();
    let parent = dir.parent().map(Path::to_path_buf);
    let back = rows::tool("files-back", Icon::ChevronLeft, "Back")
        .disabled(v.history.is_empty())
        .on_click(look.on_shell(|shell, window, cx| shell.go_folder(None, window, cx)));
    let up = rows::tool("files-up", Icon::UpFolder, "Enclosing Folder")
        .disabled(parent.is_none())
        .on_click(look.on_shell(move |shell, window, cx| {
            if let Some(parent) = parent.clone() {
                shell.go_folder(Some(parent), window, cx);
            }
        }));
    let top = rows::tool("files-computer", Icon::Computer, "Computer").on_click(look.on_shell(
        |shell, window, cx| {
            shell.go_folder(Some(computer()), window, cx);
        },
    ));
    let house = rows::tool("files-home", Icon::Home, "Home")
        .disabled(home().is_none())
        .on_click(look.on_shell(|shell, window, cx| {
            if let Some(home) = home() {
                shell.go_folder(Some(home), window, cx);
            }
        }));
    let chosen = v.sort;
    let shell = look.shell.clone();
    let sort = MenuButton::pull_down(
        "files-sort",
        SharedString::from(format!(
            "{}: {}",
            prowave_document::i18n::tr("Sort by"),
            files_pane::sort_name(chosen)
        )),
    )
    .on_open(move |target, window, cx| {
        shell.update(cx, |shell, cx| shell.open_sort_menu(target, window, cx));
    });
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .px(dp(8.0))
        .pb(dp(6.0))
        .child(back)
        .child(up)
        .child(top)
        .child(house)
        .child(div().flex_1())
        .child(sort)
}

impl Shell {
    fn open_sort_menu(
        &mut self,
        target: prowave_ui_kit::Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use prowave_ui_kit::{Anchoring, MenuEntry, MenuSpec};
        let chosen = self.session.ui.browser.files.sort;
        let entries = Sort::ALL
            .iter()
            .enumerate()
            .map(|(i, &sort)| {
                MenuEntry::item(i.to_string(), files_pane::sort_name(sort)).checked(sort == chosen)
            })
            .collect();
        let spec = MenuSpec::new(entries, Anchoring::Below(target));
        self.show(
            spec,
            |shell, id, window, cx| {
                if let Some(&sort) = id.parse::<usize>().ok().and_then(|i| Sort::ALL.get(i)) {
                    shell.sort_files(sort, window, cx);
                }
            },
            window,
            cx,
        );
    }
}

/// The folder's name, its whole path and how many it shows.
fn path_box(look: &Look, count: usize) -> gpui::Stateful<Div> {
    let t = look.theme;
    let v = &look.view().browser.files;
    let dir = v.dir.clone().unwrap_or_default();
    let name: SharedString = dir
        .file_name()
        .map_or_else(
            || dir.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
        .into();
    let whole: SharedString = dir.display().to_string().into();
    let line = |text: SharedString| {
        div()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text)
    };
    div()
        .id("files-path")
        .debug_selector(|| "files-path".to_string())
        .flex()
        .flex_col()
        .flex_shrink_0()
        .mx(dp(8.0))
        .mb(dp(6.0))
        .px(dp(6.0))
        .py(dp(3.0))
        .rounded(dp(4.0))
        .bg(t.browser_list)
        .child(
            div()
                .flex()
                .items_center()
                .gap(dp(5.0))
                .child(icon(Icon::Folder, 12.0, t.browser_tab))
                .child(line(name).flex_1().min_w_0()),
        )
        .child(
            line(whole.clone())
                .text_size(dp(10.0))
                .text_color(t.text_dim),
        )
        .child(
            div()
                .text_size(dp(10.0))
                .text_color(t.text_dim)
                .child(trf("{} items", &[&count])),
        )
        .tooltip(tooltip(whole))
}

fn headings(look: &Look) -> Div {
    let t = look.theme;
    let sort = look.view().browser.files.sort;
    let shell = &look.shell;
    let head = |id: &'static str, text: &str, by: Sort, width: Option<f32>| {
        let shell = shell.clone();
        let column = match width {
            Some(width) => cell(&t, width, say(text)),
            None => cut(say(text)),
        };
        column
            .id(id)
            .debug_selector(move || id.to_string())
            .when(sort == by, |d| d.text_color(t.text))
            .on_click(move |_, window, cx| {
                shell.update(cx, |shell, cx| shell.sort_files(by, window, cx));
            })
    };
    rows::headings(&t)
        .child(div().w(dp(ICON_W)).flex_shrink_0())
        .child(head("files-by-name", "Name", Sort::Name, None))
        .child(head("files-by-size", "Size", Sort::Size, Some(SIZE_W)))
        .child(head("files-by-kind", "Kind", Sort::Kind, Some(KIND_W)))
}

fn kind_icon(e: &Entry, theme: &Theme) -> gpui::Svg {
    let (name, color) = if e.folder {
        (Icon::Folder, theme.browser_tab)
    } else if files_pane::is_sound(e) {
        (Icon::Waveform, theme.label)
    } else {
        (Icon::File, theme.label)
    };
    icon(name, 13.0, color)
}

/// The row of entry `i`, at place `at` of the list.
fn file_row(shell: &Entity<Shell>, at: usize, i: usize, cx: &App) -> Option<AnyElement> {
    let theme = *cx.global::<Theme>();
    let session = shell.read(cx).session();
    let e = session.ui.browser.files.entries.get(i)?;
    let playing = session.ui.browser.preview.is_on(&e.path);
    let (size, kind) = if e.folder {
        (String::new(), files_pane::kind(e))
    } else {
        (files_pane::size_text(e.size), files_pane::kind(e))
    };
    let folder = e.folder;
    let path = e.path.clone();
    let name = SharedString::from(e.name.clone());
    let row = rows::row(
        ("file", i),
        format!("file:{at}"),
        cx.global::<prowave_ui_kit::Metrics>().browser_row_h,
        playing.then_some(theme.browser_selected),
        theme,
    )
    .child(
        div()
            .w(dp(ICON_W))
            .flex_shrink_0()
            .child(kind_icon(e, &theme)),
    )
    .child(cut(name.clone()))
    .child(cell(&theme, SIZE_W, size))
    .child(cell(&theme, KIND_W, kind))
    .on_click({
        let shell = shell.clone();
        let path = path.clone();
        move |event: &ClickEvent, window, cx| {
            let (path, clicks) = (path.clone(), event.click_count());
            shell.update(cx, |shell, cx| {
                shell.file_clicked(&path, clicks, window, cx)
            });
        }
    })
    .tooltip(tooltip(name));
    Some(if folder {
        row.into_any_element()
    } else {
        drag::draggable(row, path, false).into_any_element()
    })
}

pub(in crate::shell) fn files(look: &Look, state: &super::State) -> Div {
    let t = look.theme;
    let list = &state.files;
    let v = &look.view().browser.files;
    let count = list.shown.len();
    let shown = list.shown.clone();
    let shell = look.shell.clone();
    let body: AnyElement = if v.listed.is_none() {
        rows::message(&t, "Reading the folder…").into_any_element()
    } else {
        virtual_list("files-list", count, &list.scroll, move |range, _, cx| {
            range
                .filter_map(|at| file_row(&shell, at, *shown.get(at)?, cx))
                .collect()
        })
        .into_any_element()
    };
    rows::pane(look, look.m.browser_w)
        .debug_selector(|| "file-browser".to_string())
        .border_l_dp(1.0)
        .child(rows::title("All Files"))
        .child(places(look))
        .child(path_box(look, count))
        .children(state.files_search.as_ref().map(|f| {
            div()
                .flex_shrink_0()
                .px(dp(8.0))
                .pb(dp(6.0))
                .child(rows::search(&f.field, &look.theme, look.m.search_h))
        }))
        .child(headings(look))
        .child(div().flex_1().min_h_0().bg(t.browser_list).child(body))
        .child(rows::footer(look, SharedString::default()))
}
