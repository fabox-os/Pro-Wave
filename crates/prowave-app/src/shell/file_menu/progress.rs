//! The sheets of work under way (renders with a count, the AAF and ADM files, Consolidate's
//! copying) and the following of that work after each tick.

use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui::{Context, Div, ParentElement, Window};
use prowave_document::i18n::{tr, trf};
use prowave_studio::file_menu::FileMenu;
use prowave_studio::render_queue::RenderQueue;
use prowave_studio::{
    aaf_export, adm_export, bounce_regions, bounce_tracks, consolidate, export_tracks, share_song,
    ViewState,
};

use super::super::choices::say;
use super::super::{Look, Shell};
use super::widgets::{bar, button, buttons, cancel as cancel_button, frame, heading};
use super::Sheet;

/// How often the work is looked at.
const LOOK: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Render {
    Export,
    Tracks,
    Regions,
    Share,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Job {
    Aaf,
    Adm,
}

fn queue(menu: &FileMenu, render: Render) -> Option<&RenderQueue> {
    match render {
        Render::Export => menu.export.queue.as_ref(),
        Render::Tracks => menu.in_place.running.as_ref().map(|(queue, _)| queue),
        Render::Regions => menu.in_regions.running.as_ref().map(|(queue, _)| queue),
        Render::Share => menu.share.queue.as_ref(),
    }
}

pub(super) fn running(menu: &FileMenu) -> Option<Sheet> {
    let renders = [
        Render::Export,
        Render::Tracks,
        Render::Regions,
        Render::Share,
    ];
    if let Some(render) = renders.into_iter().find(|&r| queue(menu, r).is_some()) {
        return Some(Sheet::Rendering(render));
    }
    if menu.aaf.job.is_some() {
        return Some(Sheet::Writing(Job::Aaf));
    }
    if menu.adm.job.is_some() {
        return Some(Sheet::Writing(Job::Adm));
    }
    menu.consolidate.job.is_some().then_some(Sheet::Copying)
}

pub(super) fn cancel(render: Render, s: &mut ViewState) {
    match render {
        Render::Export => export_tracks::cancel(s),
        Render::Tracks => bounce_tracks::cancel(s),
        Render::Regions => bounce_regions::cancel(s),
        Render::Share => share_song::cancel(s),
    }
}

impl Shell {
    /// Moves the renders, the exports and the copying on.
    pub(super) fn follow_jobs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = running(&self.session.ui.file_menu);
        if before.is_none() {
            return;
        }
        let waker = self.waker();
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        export_tracks::poll(s);
        bounce_tracks::poll(p, s, &waker);
        bounce_regions::poll(p, s, &waker);
        share_song::poll(s);
        aaf_export::poll(s);
        adm_export::poll(s);
        consolidate::poll(p, s);
        let after = running(&self.session.ui.file_menu);
        if after.is_some() {
            self.schedule(LOOK, window, cx);
        }
        if after != before {
            // What was placed in the project is one undo step, and what a job left to do
            // (Consolidate's Save) runs: after this tick.
            cx.defer_in(window, |shell, window, cx| shell.acted(window, cx));
        }
    }
}

pub(super) fn rendering(look: &Look, render: Render) -> Option<Div> {
    let queue = queue(&look.view().file_menu, render)?;
    let title = match render {
        Render::Export => tr("Exporting tracks"),
        Render::Tracks => tr("Bouncing tracks in place"),
        Render::Regions => tr("Bouncing regions in place"),
        Render::Share => tr("Sharing the song"),
    };
    let file = (queue.done.len() + 1).min(queue.total);
    Some(
        frame(look, "rendering", 320.0)
            .child(heading(title))
            .child(trf("File {} of {}", &[&file, &queue.total]))
            .child(bar(look, queue.progress()))
            .child(buttons().child(cancel_button(look, "rendering-cancel"))),
    )
}

pub(super) fn writing(look: &Look, job: Job) -> Option<Div> {
    let menu = &look.view().file_menu;
    let (title, running) = match job {
        Job::Aaf => (tr("Exporting AAF"), menu.aaf.job.as_ref()?),
        Job::Adm => (tr("Exporting ADM BWF"), menu.adm.job.as_ref()?),
    };
    let done = running.progress.rendered.load(Ordering::Relaxed);
    let share = (done as f64 / running.total as f64) as f32;
    let stop = button(
        look,
        "writing-cancel",
        "Cancel",
        true,
        move |shell, _, cx| {
            let menu = &shell.session.ui.file_menu;
            let running = match job {
                Job::Aaf => menu.aaf.job.as_ref(),
                Job::Adm => menu.adm.job.as_ref(),
            };
            if let Some(running) = running {
                running.progress.cancel.store(true, Ordering::Release);
            }
            cx.notify();
        },
    );
    Some(
        frame(look, "writing", 320.0)
            .child(heading(title))
            .child(bar(look, share))
            .child(buttons().child(stop)),
    )
}

pub(super) fn copying(look: &Look) -> Div {
    frame(look, "consolidating", 320.0).child(say("Copying files into the project…"))
}
