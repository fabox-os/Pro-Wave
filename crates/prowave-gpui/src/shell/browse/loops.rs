//! The Loop Browser, as Logic lays it out: the keywords of instruments or genres as buttons, a
//! search, and the loops in columns. A click plays a loop, a double click adds it at the
//! playhead, a drag puts it on the Tracks area.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    div, AnyElement, App, ClickEvent, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    UniformListScrollHandle, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_studio::file_browser::loops_pane::{line, LoopsPane};
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_ui_kit::{dp, icon, tooltip, virtual_list, Button, DpStyled, Icon, Theme};

use super::drag;
use super::rows::{self, cell, cut};
use crate::shell::choices::say;
use crate::shell::{Look, Shell};

/// The keyword buttons on a row, and the rows of them shown at once.
const ACROSS: usize = 3;
const WORD_ROWS: usize = 4;
const WORD_H: f32 = 21.0;
/// The columns right of the name: beats, tempo and key.
const COLUMNS: [(&str, f32); 3] = [("Beats", 36.0), ("Tempo", 40.0), ("Key", 34.0)];
const KIND_W: f32 = 16.0;

/// Which keywords the buttons show.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Keywords {
    #[default]
    Instrument,
    Genre,
}

/// What the list was worked out for: the folder, how many loops it has and whether more are
/// coming, and what narrows it.
type Key = (Option<PathBuf>, usize, bool, String, String, String);

#[derive(Default)]
pub(in crate::shell) struct List {
    key: Option<Key>,
    shown: Rc<Vec<usize>>,
    instruments: Rc<Vec<SharedString>>,
    genres: Rc<Vec<SharedString>>,
    pub tab: Keywords,
    pub scroll: UniformListScrollHandle,
    words: UniformListScrollHandle,
}

impl List {
    pub(super) fn shown(&self) -> &[usize] {
        &self.shown
    }

    /// Works the list out again when what it depends on has changed.
    pub(super) fn refresh(&mut self, v: &LoopsPane) {
        let same = self.key.as_ref().is_some_and(|k| {
            k.0 == v.scanned
                && k.1 == v.found.len()
                && k.2 == v.scan.is_some()
                && k.3 == v.search
                && k.4 == v.instrument
                && k.5 == v.genre
        });
        if same {
            return;
        }
        // Another folder starts at its top.
        if self.key.as_ref().is_some_and(|k| k.0 != v.scanned) {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.shown = Rc::new(
            (0..v.found.len())
                .filter(|&i| v.shows(&v.found[i]))
                .collect(),
        );
        let words = |mut set: std::collections::BTreeSet<String>, chosen: &str| {
            // The word chosen keeps its button, to be let go of, in a folder without it.
            if !chosen.is_empty() {
                set.insert(chosen.to_string());
            }
            Rc::new(set.into_iter().map(SharedString::from).collect::<Vec<_>>())
        };
        self.instruments = words(v.choices(|t| &t.category), &v.instrument);
        self.genres = words(v.choices(|t| &t.genre), &v.genre);
        self.key = Some((
            v.scanned.clone(),
            v.found.len(),
            v.scan.is_some(),
            v.search.clone(),
            v.instrument.clone(),
            v.genre.clone(),
        ));
    }
}

impl Shell {
    /// A click on a loop: it plays or stops, and the second of a double click adds it.
    fn loop_clicked(
        &mut self,
        path: PathBuf,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = &mut self.session.ui;
        s.browser.preview.toggle(&path);
        if clicks == 2 {
            s.loop_pick = Some(path);
        }
        self.acted(window, cx);
    }

    /// Choose Folder…: asks for one and lists it from now on.
    pub(super) fn choose_loop_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = FileDialogSpec::new(Picker::OpenFolder);
        self.pick_then(spec, window, cx, |shell, folder, _, _| {
            shell.session.ui.browser.loops.choose(folder);
        });
    }

    /// The buttons under the Instrument or the Genre tab.
    pub fn show_keywords(&mut self, tab: Keywords, cx: &mut Context<Self>) {
        self.browse.loops.tab = tab;
        cx.notify();
    }

    /// Lights or lets go of a keyword, or of every one of them.
    fn keyword(&mut self, word: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.browse.loops.tab;
        let v = &mut self.session.ui.browser.loops;
        match word {
            None => {
                v.instrument.clear();
                v.genre.clear();
            }
            Some(word) => {
                let chosen = match tab {
                    Keywords::Instrument => &mut v.instrument,
                    Keywords::Genre => &mut v.genre,
                };
                *chosen = if *chosen == *word {
                    String::new()
                } else {
                    word.to_string()
                };
            }
        }
        self.acted(window, cx);
    }
}

fn head(look: &Look) -> Div {
    let choose = Button::new("loops-folder")
        .text(tr("Choose Folder…"))
        .min_width(90.0)
        .on_click(look.on_shell(|shell, window, cx| shell.choose_loop_folder(window, cx)));
    rows::title("Loops").child(choose)
}

/// The row of tabs: a button that lets go of every keyword, then Instrument and Genre.
fn tabs(look: &Look, tab: Keywords) -> Div {
    let t = look.theme;
    let v = &look.view().browser.loops;
    let none = v.instrument.is_empty() && v.genre.is_empty();
    let reset = rows::tool("loops-reset", Icon::Close, "Reset Keywords")
        .disabled(none)
        .on_click(look.on_shell(|shell, window, cx| shell.keyword(None, window, cx)));
    let one = |id: &'static str, text: &str, this: Keywords| {
        Button::new(id)
            .text(say(text))
            .grow()
            .height(26.0)
            .lit(t.browser_tab)
            .on(tab == this)
            .on_toggle({
                let shell = look.shell.clone();
                move |_, _, cx| shell.update(cx, |shell, cx| shell.show_keywords(this, cx))
            })
    };
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .px(dp(8.0))
        .pb(dp(6.0))
        .child(reset)
        .child(one(
            "loops-tab-instrument",
            "Instrument",
            Keywords::Instrument,
        ))
        .child(one("loops-tab-genre", "Genre", Keywords::Genre))
}

/// The keyword buttons, a few rows of them at once.
fn keywords(look: &Look, list: &List) -> Div {
    let v = &look.view().browser.loops;
    let (words, chosen) = match list.tab {
        Keywords::Instrument => (&list.instruments, &v.instrument),
        Keywords::Genre => (&list.genres, &v.genre),
    };
    let lines = words.len().div_ceil(ACROSS);
    let holder = div()
        .flex_shrink_0()
        .h(dp(lines.min(WORD_ROWS) as f32 * WORD_H))
        .mx(dp(8.0))
        .mb(dp(4.0));
    if lines == 0 {
        return holder;
    }
    let (words, chosen) = (words.clone(), SharedString::from(chosen.clone()));
    let shell = look.shell.clone();
    let fill = look.theme.browser_keyword;
    let lit = look.theme.browser_tab;
    holder.child(virtual_list(
        "loop-words",
        lines,
        &list.words,
        move |range, _, _| {
            range
                .map(|line| {
                    let from = line * ACROSS;
                    let buttons = (from..from + ACROSS).map(|i| match words.get(i) {
                        Some(word) => keyword(&shell, word, *word == chosen, fill, lit),
                        None => div().flex_1().into_any_element(),
                    });
                    div()
                        .flex()
                        .w_full()
                        .gap(dp(4.0))
                        .h(dp(WORD_H))
                        .pb(dp(3.0))
                        .children(buttons)
                        .into_any_element()
                })
                .collect()
        },
    ))
}

fn keyword(
    shell: &Entity<Shell>,
    word: &SharedString,
    on: bool,
    fill: gpui::Rgba,
    lit: gpui::Rgba,
) -> AnyElement {
    let shell = shell.clone();
    let picked = word.clone();
    let name = format!("loop-word:{word}");
    div()
        .id(SharedString::from(name.clone()))
        .debug_selector(move || name.clone())
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .justify_center()
        .h_full()
        .px(dp(4.0))
        .rounded(dp(4.0))
        .bg(if on { lit } else { fill })
        .text_size(dp(11.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .child(word.clone())
        .on_click(move |_, window, cx| {
            let picked = picked.clone();
            shell.update(cx, |shell, cx| shell.keyword(Some(picked), window, cx));
        })
        .into_any_element()
}

fn headings(theme: &Theme) -> Div {
    let columns = COLUMNS.map(|(name, w)| cell(theme, w, say(name)));
    rows::headings(theme)
        .child(div().w(dp(KIND_W)).flex_shrink_0())
        .child(cut(say("Name")))
        .children(columns)
}

/// The square that says what a loop is: green with a note for software instrument loops,
/// blue with a wave for audio.
fn square(theme: &Theme, instrument: bool) -> Div {
    let (fill, name) = if instrument {
        (theme.loop_green, Icon::Note)
    } else {
        (theme.loop_blue, Icon::Waveform)
    };
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(dp(KIND_W))
        .rounded(dp(3.0))
        .bg(fill)
        .child(icon(name, 11.0, theme.text))
}

/// The row of loop `i` of the pane.
fn loop_row(shell: &Entity<Shell>, at: usize, i: usize, cx: &App) -> Option<AnyElement> {
    let theme = *cx.global::<Theme>();
    let session = shell.read(cx).session();
    let entry = session.ui.browser.loops.found.get(i)?;
    let tags = entry.tags.as_ref();
    let instrument = tags.is_some_and(|t| t.midi);
    let beats = tags
        .and_then(|t| t.beats)
        .map_or(String::new(), |b| b.to_string());
    let tempo = tags
        .and_then(|t| t.tempo)
        .map_or(String::new(), |t| format!("{t:.0}"));
    let key = tags.map_or(String::new(), |t| t.key_text());
    let about: SharedString = tags.map(line).unwrap_or_default().into();
    let playing = session.ui.browser.preview.is_on(&entry.path);
    let path = entry.path.clone();
    let name = SharedString::from(entry.name.clone());
    let row = rows::row(
        ("loop", i),
        format!("loop:{at}"),
        cx.global::<prowave_ui_kit::Metrics>().browser_row_h,
        playing.then_some(theme.browser_selected),
        theme,
    )
    .child(square(&theme, instrument))
    .child(cut(name))
    .children(
        COLUMNS
            .iter()
            .zip([beats, tempo, key])
            .map(|(&(_, w), text)| cell(&theme, w, text)),
    )
    .on_click({
        let shell = shell.clone();
        let path = path.clone();
        move |event: &ClickEvent, window, cx| {
            let (path, clicks) = (path.clone(), event.click_count());
            shell.update(cx, |shell, cx| shell.loop_clicked(path, clicks, window, cx));
        }
    });
    let row = if about.is_empty() {
        row
    } else {
        row.tooltip(tooltip(about))
    };
    Some(drag::draggable(row, path, instrument).into_any_element())
}

pub(in crate::shell) fn loops(look: &Look, state: &super::State) -> Div {
    let t = look.theme;
    let list = &state.loops;
    let v = &look.view().browser.loops;
    let count = list.shown.len();
    let shown = list.shown.clone();
    let shell = look.shell.clone();
    let body: AnyElement = if count == 0 {
        let text = if v.scan.is_some() {
            "Looking for loops…"
        } else {
            "No loops found"
        };
        rows::message(&t, text).into_any_element()
    } else {
        virtual_list("loops-list", count, &list.scroll, move |range, _, cx| {
            range
                .filter_map(|at| loop_row(&shell, at, *shown.get(at)?, cx))
                .collect()
        })
        .into_any_element()
    };
    let folder: SharedString = v
        .dir
        .as_ref()
        .map_or_else(String::new, |d| d.display().to_string())
        .into();
    let path = div()
        .id("loops-path")
        .debug_selector(|| "loops-path".to_string())
        .flex_shrink_0()
        .px(dp(8.0))
        .py(dp(3.0))
        .text_size(dp(10.0))
        .text_color(t.text_dim)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(folder.clone())
        .tooltip(tooltip(folder));
    rows::pane(look, look.m.browser_w)
        .debug_selector(|| "loop-browser".to_string())
        .border_l_dp(1.0)
        .child(head(look))
        .child(tabs(look, list.tab))
        .child(keywords(look, list))
        .children(state.loops_search.as_ref().map(|f| {
            div()
                .flex_shrink_0()
                .px(dp(8.0))
                .pb(dp(6.0))
                .child(rows::search(&f.field, &look.theme, look.m.search_h))
        }))
        .child(headings(&t))
        .child(div().flex_1().min_h_0().bg(t.browser_list).child(body))
        .child(path)
        .child(rows::footer(look, trf("{} items", &[&count]).into()))
}
