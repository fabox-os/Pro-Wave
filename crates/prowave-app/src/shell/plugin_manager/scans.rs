//! The Plugin Manager's folded sections on the scans: how long one file may take, the blocked
//! list and the files that did not scan, and the LADSPA and Vamp libraries that could not be
//! read with the folders they are looked for in.

use std::path::PathBuf;

use gpui::{div, App, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window};
use prowave_document::i18n::{tr, trf};
use prowave_document::{hosted_plugins, plugins};
use prowave_studio::plugin_list::why;
use prowave_studio::vamp;
use prowave_ui_kit::{dp, scroll_area, Button, DragValue, Edit, ScrollAxes, TextFieldEvent, Theme};

use super::PluginManager;

/// The most height the sections take.
const MOST: f32 = 220.0;

/// Which sections are unfolded.
#[derive(Clone, Copy)]
pub(super) enum Section {
    Hosted,
    Ladspa,
    Vamp,
}

fn line() -> Div {
    div().flex().flex_shrink_0().items_center().gap(dp(6.0))
}

fn strong(text: &str) -> Div {
    div()
        .flex_shrink_0()
        .font_weight(gpui::FontWeight::BOLD)
        .child(text.to_string())
}

impl PluginManager {
    /// Reads the list again after a change to what may be used.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
        cx.notify();
    }

    /// Blocks what the field holds.
    pub(super) fn block_typed(&mut self, cx: &mut Context<Self>) {
        let draft = self.block.read(cx).text().to_string();
        if draft.trim().is_empty() {
            return;
        }
        hosted_plugins::block(&draft);
        self.block.update(cx, |field, cx| field.set_text("", cx));
        self.changed(cx);
    }

    pub(super) fn block_event(&mut self, event: &TextFieldEvent, cx: &mut Context<Self>) {
        if let TextFieldEvent::Commit { by, .. } = event {
            if *by == prowave_ui_kit::CommitBy::Enter {
                self.block_typed(cx);
            }
        }
        cx.notify();
    }

    fn button(
        &self,
        id: impl Into<SharedString>,
        text: &str,
        run: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        let view = cx.weak_entity();
        let width = 16.0 + text.chars().count() as f32 * 6.6;
        Button::new(id.into())
            .text(text.to_string())
            .width(width)
            .height(18.0)
            .on_click(move |_: &mut Window, cx: &mut App| {
                // The panel may be gone already.
                let _ = view.update(cx, |view, cx| run(view, cx));
            })
    }

    fn head(&self, section: Section, title: &str, cx: &mut Context<Self>) -> Div {
        let at = section as usize;
        let arrow = if self.unfolded[at] { "▾" } else { "▸" };
        line().child(self.button(
            format!("scan-section{at}"),
            &format!("{arrow} {title}"),
            move |view, cx| {
                view.unfolded[at] ^= true;
                cx.notify();
            },
            cx,
        ))
    }

    fn time_limit(&self, cx: &mut Context<Self>) -> Div {
        let view = cx.weak_entity();
        let seconds = hosted_plugins::scan_timeout_seconds();
        let field = DragValue::new(
            "scan-timeout",
            seconds as f32,
            hosted_plugins::MIN_TIMEOUT_SECONDS as f32,
            hosted_plugins::MAX_TIMEOUT_SECONDS as f32,
            0.25,
        )
        .step(1.0)
        .typed()
        .width(56.0)
        .height(18.0)
        .format(|v| format!("{v:.0} s"))
        .on_edit(move |edit, _: &mut Window, cx: &mut App| {
            if let Edit::Change(v) = *edit {
                hosted_plugins::set_scan_timeout_seconds(v.round() as u32);
                // The panel may be gone already.
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        });
        line().child(tr("Time limit for one file")).child(field)
    }

    /// The blocked list: a line for each, "Allow" to take it off, and a field to add one.
    fn blocked(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<Div> {
        let (lines, file) = hosted_plugins::blocked_list();
        let mut rows = vec![strong(tr("Blocked plug-ins"))];
        for (i, entry) in lines.into_iter().enumerate() {
            let name = entry.clone();
            let allow = self.button(
                format!("allow{i}"),
                tr("Allow"),
                move |view, cx| {
                    hosted_plugins::unblock(&entry);
                    view.changed(cx);
                },
                cx,
            );
            rows.push(line().child(allow).child(div().truncate().child(name)));
        }
        let block = self.button("block-typed", tr("Block"), Self::block_typed, cx);
        rows.push(
            line()
                .child(div().w(dp(260.0)).child(self.block.clone()))
                .child(block),
        );
        if let Some(file) = file {
            let text = trf("The list is kept in {}", &[&file.display()]);
            rows.push(div().text_color(theme.text_dim).child(text));
        }
        rows
    }

    fn failed(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<Div> {
        let failures = hosted_plugins::failures();
        if failures.is_empty() {
            return Vec::new();
        }
        let mut rows = vec![strong(tr("Did not scan"))];
        for (i, failure) in failures.into_iter().enumerate() {
            let reason = why(&failure);
            let path = failure.path.display().to_string();
            let again: PathBuf = failure.path.clone();
            let again = self.button(
                format!("try-again{i}"),
                tr("Try Again"),
                move |view, cx| {
                    hosted_plugins::forgive(&again);
                    view.changed(cx);
                },
                cx,
            );
            let blocked = failure.path;
            let block = self.button(
                format!("block-failed{i}"),
                tr("Block"),
                move |view, cx| {
                    hosted_plugins::block(&blocked.to_string_lossy());
                    view.changed(cx);
                },
                cx,
            );
            rows.push(
                line()
                    .child(again)
                    .child(block)
                    .child(div().text_color(theme.text_dim).child(reason))
                    .child(div().truncate().child(path)),
            );
        }
        rows
    }

    /// The three folded sections.
    pub(super) fn scans(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut column = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(dp(2.0))
            .p(dp(6.0))
            .child(self.head(Section::Hosted, tr("Plug-in scan"), cx));
        if self.unfolded[Section::Hosted as usize] {
            column = column
                .child(self.time_limit(cx))
                .children(self.blocked(theme, cx))
                .children(self.failed(theme, cx));
        }
        column = column.child(self.head(Section::Ladspa, tr("LADSPA scan"), cx));
        if self.unfolded[Section::Ladspa as usize] {
            let found = plugins::catalog();
            column = column.children(problems(
                theme,
                &found.failed,
                &found.skipped,
                plugins::search_paths(),
            ));
        }
        column = column.child(self.head(Section::Vamp, tr("Vamp scan"), cx));
        if self.unfolded[Section::Vamp as usize] {
            let found = vamp::catalog();
            column = column.children(problems(
                theme,
                &found.failed,
                &found.skipped,
                vamp::search_paths(),
            ));
        }
        // As high as its lines, up to a limit, then it scrolls.
        let rows = self.unfolded.iter().filter(|&&open| open).count();
        let height = if rows == 0 { 76.0 } else { MOST };
        div().flex_shrink_0().h(dp(height)).child(scroll_area(
            "scan-sections",
            &self.scan_scroll,
            ScrollAxes::Vertical,
            column,
            cx,
        ))
    }
}

/// The libraries that could not be read, and the folders looked in.
fn problems(
    theme: Theme,
    failed: &[(PathBuf, String)],
    skipped: &[PathBuf],
    folders: Vec<PathBuf>,
) -> Vec<Div> {
    let mut rows = Vec::new();
    if !failed.is_empty() {
        rows.push(strong(tr("Could not be read")));
        for (path, why) in failed {
            rows.push(div().child(format!("{} — {why}", path.display())));
        }
    }
    if !skipped.is_empty() {
        rows.push(strong(tr("Left alone after failing three times")));
        for path in skipped {
            rows.push(div().child(path.display().to_string()));
        }
    }
    rows.push(strong(tr("Plug-in folders")));
    for dir in folders {
        rows.push(
            div()
                .text_color(theme.text_dim)
                .child(dir.display().to_string()),
        );
    }
    rows
}
