//! What the File and Help menus open: the sheets of Bounce, the exports, Consolidate, Clean Up,
//! the small questions and Project Signature, over the main window; and the floating windows of
//! [`windows`]. What each does is `prowave-studio`'s; here it is drawn, its jobs are followed
//! and its fields are kept.

mod bounce;
mod export;
mod in_place;
mod manage;
mod progress;
mod questions;
mod signature;
mod update;
mod widgets;
mod windows;

use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, Window};
use prowave_studio::ViewState;

use super::prompts::cover;
use super::{Look, Shell};

pub(super) use questions::Field;
pub(super) use windows::content;
pub use windows::FileWindow;

/// The sheet on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sheet {
    /// Files are being rendered, with a count and Cancel.
    Rendering(progress::Render),
    /// The AAF or ADM file is being written.
    Writing(progress::Job),
    /// Consolidate is copying.
    Copying,
    Bounce,
    ExportTracks,
    Aaf,
    Adm,
    Share,
    TracksInPlace,
    RegionsInPlace,
    Consolidate,
    /// Delete Unused Files, the list.
    CleanUp,
    Question(questions::Question),
    Signature,
}

/// What the view state asks for: a job under way first, then a question, then a window.
pub(super) fn current(s: &ViewState) -> Option<Sheet> {
    let menu = &s.file_menu;
    if let Some(running) = progress::running(menu) {
        return Some(running);
    }
    if let Some(question) = questions::asked(menu) {
        return Some(Sheet::Question(question));
    }
    [
        (menu.bounce.window.is_some(), Sheet::Bounce),
        (menu.export.dialog.is_some(), Sheet::ExportTracks),
        (menu.aaf.dialog.is_some(), Sheet::Aaf),
        (menu.adm.dialog.is_some(), Sheet::Adm),
        (menu.share.dialog.is_some(), Sheet::Share),
        (menu.in_place.dialog.is_some(), Sheet::TracksInPlace),
        (menu.in_regions.dialog.is_some(), Sheet::RegionsInPlace),
        (menu.consolidate.choice.is_some(), Sheet::Consolidate),
        (menu.clean_up.window.is_some(), Sheet::CleanUp),
        (menu.signing.dialog.is_some(), Sheet::Signature),
    ]
    .into_iter()
    .find_map(|(open, sheet)| open.then_some(sheet))
}

/// What is kept for the sheets and windows between ticks.
#[derive(Default)]
pub(super) struct State {
    /// The one text field of the sheet on screen.
    pub(super) field: Option<Field>,
    /// What Project Signature says, read as the view state changes.
    signature: Option<signature::Shown>,
    pub(super) updater: update::Updates,
}

impl Shell {
    /// Keeps the jobs, the field and the windows in step with the session after a tick.
    pub(super) fn follow_file_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ui = &mut self.session.ui;
        prowave_studio::close_window::track(ui);
        // The egui app's windows settle and keep these as they are drawn.
        if let Some(open) = &mut ui.file_menu.bounce.window {
            open.choices.output.settle();
            ui.file_menu.bounce.last = Some(open.choices);
        }
        if let Some(options) = &mut ui.file_menu.export.dialog {
            options.output.settle();
        }
        if std::mem::take(&mut self.session.ui.file_menu.in_regions.asked) {
            let (p, s) = (&self.session.project, &mut self.session.ui);
            prowave_studio::bounce_regions::open(p, s);
        }
        self.follow_jobs(window, cx);
        self.follow_sheet_field(window, cx);
        self.follow_signature();
        self.follow_updater(window, cx);
    }

    /// Escape on a sheet: the same as its Cancel. Returns whether a sheet was there.
    pub(super) fn cancel_file_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(sheet) = current(&self.session.ui) else {
            return false;
        };
        let menu = &mut self.session.ui.file_menu;
        match sheet {
            Sheet::Rendering(render) => progress::cancel(render, &mut self.session.ui),
            // These have no way out but their end, or their own Cancel button.
            Sheet::Writing(_) | Sheet::Copying => return true,
            Sheet::Bounce => menu.bounce.window = None,
            Sheet::ExportTracks => menu.export.dialog = None,
            Sheet::Aaf => menu.aaf.dialog = None,
            Sheet::Adm => menu.adm.dialog = None,
            Sheet::Share => menu.share.dialog = None,
            Sheet::TracksInPlace => menu.in_place.dialog = None,
            Sheet::RegionsInPlace => menu.in_regions.dialog = None,
            Sheet::Consolidate => menu.consolidate.choice = None,
            Sheet::CleanUp => menu.clean_up.window = None,
            Sheet::Signature => menu.signing.dialog = None,
            Sheet::Question(question) => {
                self.answer_question(question, false, window, cx);
                return true;
            }
        }
        self.close_file_sheet(window, cx);
        true
    }

    /// A sheet was closed: the keyboard goes back to the window.
    pub(super) fn close_file_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.file.field = None;
        window.focus(&self.focus, cx);
        self.acted(window, cx);
    }
}

/// The sheet over the window, if one is open.
pub(super) fn overlay(look: &Look, state: &State) -> Option<AnyElement> {
    let sheet = current(look.view())?;
    let field = state.field.as_ref();
    let body = match sheet {
        Sheet::Rendering(render) => progress::rendering(look, render)?,
        Sheet::Writing(job) => progress::writing(look, job)?,
        Sheet::Copying => progress::copying(look),
        Sheet::Bounce => bounce::sheet(look)?,
        Sheet::ExportTracks => export::tracks_sheet(look)?,
        Sheet::Aaf => export::aaf_sheet(look)?,
        Sheet::Adm => export::adm_sheet(look)?,
        Sheet::Share => export::share_sheet(look, field)?,
        Sheet::TracksInPlace => in_place::tracks_sheet(look, field)?,
        Sheet::RegionsInPlace => in_place::regions_sheet(look, field)?,
        Sheet::Consolidate => manage::consolidate_sheet(look)?,
        Sheet::CleanUp => manage::clean_up_sheet(look)?,
        Sheet::Question(question) => questions::sheet(look, question, field),
        Sheet::Signature => signature::sheet(look, state.signature.as_ref()?, field)?,
    };
    Some(
        cover(0.5)
            .debug_selector(|| "file-sheet".to_string())
            .flex()
            .items_center()
            .justify_center()
            .child(body)
            .into_any_element(),
    )
}
