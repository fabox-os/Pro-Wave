//! Window > Onyx Drum Vault: a folder of drum samples sorted by what each one is, the kit they
//! make on the sixteen pads, and the button that puts it on the Drum Machine of the selected
//! track. It keeps the egui app's look, which is its own and not Logic's.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    div, AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled,
};
use prowave_document::i18n::{tr, trf};
use prowave_engine::drum_machine::key_of;
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::inspector::number::note_name;
use prowave_studio::shelf_kit::{counts, pads, ShelfSample, MAX_SAMPLES};
use prowave_studio::shelf_sort::PAD_KINDS;
use prowave_studio::shelf_ui::{self, Shelf};
use prowave_ui_kit::{dp, virtual_list, DpStyled, Theme};

use crate::shell::choices::say;
use crate::shell::panel_view::ShellPanel;
use crate::shell::Look;

/// The height of a sample's row, and the characters of a name a pad shows.
const SAMPLE_H: f32 = 30.0;
const PAD_NAME: usize = 16;

/// A rounded button: filled while it is on, a dark pill with an edge otherwise.
fn pill(theme: &Theme, id: impl Into<SharedString>, text: SharedString, on: bool) -> Stateful<Div> {
    let id: SharedString = id.into();
    let selector = id.clone();
    let fill = if on {
        theme.vault_accent
    } else {
        theme.vault_chip
    };
    let edge = if on {
        theme.vault_accent
    } else {
        theme.vault_line
    };
    let hover = theme.vault_line;
    let pill = div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex_shrink_0()
        .px(dp(12.0))
        .py(dp(4.0))
        .rounded(dp(12.0))
        .bg(fill)
        .border_dp(1.0)
        .border_color(edge)
        .text_size(dp(12.5))
        .child(text);
    if on {
        pill
    } else {
        pill.hover(move |style| style.bg(hover))
    }
}

fn heading(theme: &Theme, text: &str) -> Div {
    div()
        .flex_shrink_0()
        .text_size(dp(14.0))
        .text_color(theme.vault_accent)
        .child(SharedString::from(tr(text).to_uppercase()))
}

/// "17 SAMPLES" and the chips that keep the list to one kind.
fn chips(look: &Look, shelf: &Shelf) -> [Div; 2] {
    let t = look.theme;
    let total = shelf.listing.samples.len();
    let count = div()
        .flex_shrink_0()
        .text_color(t.vault_accent)
        .text_size(dp(16.0))
        .child(SharedString::from(
            trf("{} samples", &[&total]).to_uppercase(),
        ));
    let all = pill(&t, "vault-kind:All", say("All"), shelf.filter.is_none()).on_click({
        let shell = look.shell.clone();
        move |_, _, cx| {
            shell.update(cx, |shell, cx| {
                shell.session.ui.shelf.filter = None;
                cx.notify();
            });
        }
    });
    let kinds = counts(&shelf.listing.samples).into_iter().map(|(kind, n)| {
        let on = shelf.filter == Some(kind);
        let shell = look.shell.clone();
        let tag = kind.tag();
        pill(
            &t,
            format!("vault-kind:{tag}"),
            format!("{tag} {n}").into(),
            on,
        )
        .on_click(move |_, _, cx| {
            shell.update(cx, |shell, cx| {
                let filter = &mut shell.session.ui.shelf.filter;
                *filter = (!on).then_some(kind);
                cx.notify();
            });
        })
    });
    [
        count,
        div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .gap(dp(6.0))
            .child(all)
            .children(kinds),
    ]
}

/// "a_very_long…" for a name that does not fit a pad.
fn file_name(sample: &ShelfSample) -> String {
    let name = sample
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    shelf_ui::crop(&name, PAD_NAME)
}

/// The sixteen pads as the kit would fill them, four to a row.
fn grid(look: &Look, shelf: &Shelf, fill: &[Option<usize>]) -> Div {
    let t = look.theme;
    let pad = |i: usize| {
        let sample = fill.get(i).copied().flatten();
        let found = sample.and_then(|i| shelf.listing.samples.get(i));
        let name = found.map_or_else(|| "—".to_string(), file_name);
        let text = format!("{} {}: {name}", note_name(key_of(i)), PAD_KINDS[i].tag());
        div()
            .debug_selector(move || format!("vault-pad:{i}"))
            .flex_1()
            .min_w_0()
            .px(dp(8.0))
            .py(dp(5.0))
            .rounded(dp(8.0))
            .bg(t.vault_chip)
            .border_dp(1.0)
            .border_color(t.vault_line)
            .text_size(dp(11.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(if found.is_some() {
                t.text
            } else {
                t.vault_faint
            })
            .child(text)
    };
    let rows = (0..PAD_KINDS.len() / 4).map(|row| {
        div()
            .flex()
            .gap(dp(6.0))
            .children((row * 4..row * 4 + 4).map(pad))
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(6.0))
        .children(rows)
}

/// "1:05" for 65 seconds, nothing while it is not known.
fn length(shelf: &Shelf, sample: &ShelfSample) -> String {
    let seconds = shelf.lengths.get(&sample.path).copied().flatten();
    seconds.map_or_else(String::new, shelf_ui::clock)
}

fn sample_row(theme: Theme, at: usize, shelf: &Shelf, sample: &ShelfSample) -> AnyElement {
    let root = shelf.folder.clone().unwrap_or_default();
    div()
        .debug_selector(move || format!("vault-sample:{at}"))
        .flex()
        .w_full()
        .h(dp(SAMPLE_H))
        .pb(dp(3.0))
        .child(
            div()
                .flex()
                .size_full()
                .items_center()
                .gap(dp(10.0))
                .px(dp(10.0))
                .rounded(dp(7.0))
                .bg(theme.vault_chip)
                .border_dp(1.0)
                .border_color(theme.vault_line)
                .child(
                    div()
                        .w(dp(64.0))
                        .flex_shrink_0()
                        .text_color(theme.vault_accent)
                        .child(sample.kind.tag()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(SharedString::from(sample.shown(&root))),
                )
                .child(
                    div()
                        .text_color(theme.vault_faint)
                        .child(length(shelf, sample)),
                ),
        )
        .into_any_element()
}

/// The Sample Library: every sample the chips let through, only the rows in view built.
fn library(look: &Look, panel: &ShellPanel, shown: Vec<usize>) -> Div {
    let shown = Rc::new(shown);
    let shell = look.shell.clone();
    let list = virtual_list(
        "vault-list",
        shown.len(),
        &panel.rows,
        move |range, _, cx: &mut App| {
            let theme = *cx.global::<Theme>();
            let shelf = &shell.read(cx).session().ui.shelf;
            range
                .filter_map(|at| {
                    let sample = shelf.listing.samples.get(*shown.get(at)?)?;
                    Some(sample_row(theme, at, shelf, sample))
                })
                .collect()
        },
    );
    div().flex_1().min_h(dp(SAMPLE_H * 3.0)).child(list)
}

/// Open Folder… and the folder that is open.
fn folder(look: &Look, open: Option<&PathBuf>) -> Div {
    let t = look.theme;
    let choose = pill(&t, "vault-open", say("Open Folder…"), false).on_click({
        let shell = look.shell.clone();
        move |_, window, cx| {
            shell.update(cx, |shell, cx| {
                let spec = FileDialogSpec::new(Picker::OpenFolder);
                shell.pick_then(spec, window, cx, |shell, folder, _, _| {
                    shell.session.ui.shelf.read(folder);
                });
            });
        }
    });
    let shown = match open {
        Some(f) => div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(SharedString::from(f.display().to_string())),
        None => div()
            .text_color(t.vault_faint)
            .child(say("Choose a folder of drum samples.")),
    };
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(10.0))
        .child(choose)
        .child(shown)
}

/// Load Kit onto Drum Machine, lit while there is a kit and a track that takes one.
fn load_button(look: &Look, can: bool) -> Stateful<Div> {
    let t = look.theme;
    let fill = if can { t.browser_tab } else { t.vault_line };
    let ink = if can { t.text } else { t.vault_faint };
    let button = div()
        .id("vault-load")
        .debug_selector(|| "vault-load".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(dp(300.0))
        .h(dp(32.0))
        .rounded(dp(16.0))
        .bg(fill)
        .text_color(ink)
        .text_size(dp(13.0))
        .child(say("Load Kit onto Drum Machine"));
    if !can {
        return button;
    }
    button.on_click({
        let shell = look.shell.clone();
        move |_, window, cx| {
            shell.update(cx, |shell, cx| {
                let session = &mut shell.session;
                if let Some(ti) =
                    shelf_ui::load_selected(&mut session.project, &mut session.ui.shelf)
                {
                    session.ui.show_drum_machine = Some(ti);
                }
                shell.acted(window, cx);
            });
        }
    })
}

pub(in crate::shell) fn content(look: &Look, panel: &ShellPanel) -> Div {
    let t = look.theme;
    let shelf = &look.view().shelf;
    let body = div()
        .flex()
        .flex_col()
        .size_full()
        .gap(dp(8.0))
        .p(dp(12.0))
        .bg(t.vault_bg)
        .child(folder(look, shelf.folder.as_ref()));
    if shelf.reading.is_some() {
        return body.child(div().child(say("Reading the folder…")));
    }
    if shelf.folder.is_none() {
        return body;
    }
    let fill = pads(&shelf.listing.samples);
    let takes = shelf_ui::target(look.project()).is_some();
    let can = takes && fill.iter().any(Option::is_some);
    let note = |text: SharedString| div().flex_shrink_0().text_color(t.label).child(text);
    let cut = shelf
        .listing
        .cut
        .then(|| trf("Only the first {} samples are listed.", &[&MAX_SAMPLES]));
    body.children(chips(look, shelf))
        .child(heading(&t, "Pads"))
        .child(grid(look, shelf, &fill))
        .child(div().flex().justify_center().child(load_button(look, can)))
        .children((!takes).then(|| note(say("Select an instrument track first."))))
        .children(shelf.note.clone().map(|text| note(text.into())))
        .children(cut.map(|text| note(text.into())))
        .child(heading(&t, "Sample Library"))
        .child(library(look, panel, shelf.shown()))
}
