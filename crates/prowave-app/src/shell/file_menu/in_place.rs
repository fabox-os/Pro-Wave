//! The sheets of Bounce in Place, for tracks and for regions.

use gpui::{Context, Div, ParentElement, Styled, Window};
use prowave_document::i18n::{tr, trf};
use prowave_document::project_io::bounces_dir;
use prowave_studio::bounce_output::Normalize;
use prowave_studio::bounce_regions::{self, Destination};
use prowave_studio::bounce_tracks::{self, Source};
use prowave_studio::ViewState;
use prowave_ui_kit::dp;

use super::super::choices::say;
use super::super::dialogs::widgets::{check, line, row};
use super::super::{Look, Shell};
use super::bounce::normalize_pop_up;
use super::questions::Field;
use super::widgets::{self, button, buttons, cancel, choice, frame, heading};

/// Source: what becomes of what was bounced.
fn sources(
    look: &Look,
    name: &'static str,
    now: Source,
    enabled: bool,
    set: impl Fn(&mut ViewState, Source) + Copy + 'static,
) -> Div {
    let choices = [
        (Source::Leave, "Leave"),
        (Source::Mute, "Mute"),
        (Source::Delete, "Delete"),
    ];
    row("Source")
        .gap(dp(4.0))
        .children(choices.map(|(source, text)| {
            choice(
                look,
                format!("{name}-source-{text}"),
                say(text),
                now == source,
                enabled,
                move |s| set(s, source),
            )
        }))
}

pub(super) fn tracks_sheet(look: &Look, name: Option<&Field>) -> Option<Div> {
    let o = look.view().file_menu.in_place.dialog.as_ref()?;
    let count = bounce_tracks::selected(look.project(), look.view()).len();
    let body = frame(look, "bounce-in-place", 460.0).child(heading(tr("Bounce Tracks in Place")));
    let body = if count == 1 {
        body.child(row("Name").child(widgets::field(name, 240.0)))
    } else {
        body.child(trf("{} tracks will be bounced.", &[&count]))
    };
    let tick =
        |id: &'static str, text: &str, on: bool, set: fn(&mut bounce_tracks::Options, bool)| {
            line().child(check(look, id, say(text), on, true, move |s, on| {
                if let Some(o) = &mut s.ui.file_menu.in_place.dialog {
                    set(o, on);
                }
            }))
        };
    let normalize = normalize_pop_up(
        look,
        "in-place-normalize".into(),
        o.normalize,
        |s, n: Normalize| {
            if let Some(o) = &mut s.file_menu.in_place.dialog {
                o.normalize = n;
            }
        },
    );
    let go = button(
        look,
        "in-place-go",
        "OK",
        count > 0,
        Shell::bounce_tracks_in_place,
    );
    Some(
        body.child(sources(look, "in-place", o.source, true, |s, source| {
            if let Some(o) = &mut s.file_menu.in_place.dialog {
                o.source = source;
            }
        }))
        .child(tick(
            "in-place-bypass",
            "Bypass effect plug-ins",
            o.bypass_effects,
            |o, on| o.bypass_effects = on,
        ))
        .child(tick(
            "in-place-automation",
            "Include volume/pan automation",
            o.automation,
            |o, on| o.automation = on,
        ))
        .child(tick(
            "in-place-tail",
            "Include audio tail",
            o.tail,
            |o, on| o.tail = on,
        ))
        .child(row("Normalize").child(normalize))
        .child(buttons().child(cancel(look, "in-place-cancel")).child(go)),
    )
}

pub(super) fn regions_sheet(look: &Look, name: Option<&Field>) -> Option<Div> {
    let p = look.project();
    let o = look.view().file_menu.in_regions.dialog.as_ref()?;
    let regions = bounce_regions::targets(p, &look.view().tracks);
    let same_track = bounce_regions::all_audio(p, &regions);
    // Only audio regions can be bounced over themselves.
    let destination = if same_track {
        o.destination
    } else {
        Destination::NewTrack
    };
    let new_track = destination == Destination::NewTrack;
    let body = frame(look, "bounce-regions", 480.0).child(heading(tr("Bounce Regions in Place")));
    let body = if regions.len() == 1 {
        body.child(row("Name").child(widgets::field(name, 240.0)))
    } else {
        body.child(trf("{} regions will be bounced.", &[&regions.len()]))
    };
    let destinations = [
        (Destination::NewTrack, "New Track", true),
        (Destination::SameTrack, "Same Track", same_track),
    ]
    .map(|(to, text, enabled)| {
        choice(
            look,
            format!("regions-to-{text}"),
            say(text),
            destination == to,
            enabled,
            move |s| {
                if let Some(o) = &mut s.file_menu.in_regions.dialog {
                    o.destination = to;
                }
            },
        )
    });
    type Set = fn(&mut bounce_regions::Options, bool);
    let tick = |id: &'static str, text: &str, on: bool, enabled: bool, set: Set| {
        line().child(check(look, id, say(text), on, enabled, move |s, on| {
            if let Some(o) = &mut s.ui.file_menu.in_regions.dialog {
                set(o, on);
            }
        }))
    };
    let normalize = normalize_pop_up(
        look,
        "regions-normalize".into(),
        o.normalize,
        |s, n: Normalize| {
            if let Some(o) = &mut s.file_menu.in_regions.dialog {
                o.normalize = n;
            }
        },
    );
    let go = button(
        look,
        "regions-go",
        "OK",
        !regions.is_empty(),
        Shell::bounce_regions_in_place,
    );
    Some(
        body.child(row("Destination").gap(dp(4.0)).children(destinations))
            .child(sources(
                look,
                "regions",
                o.source,
                new_track,
                |s, source| {
                    if let Some(o) = &mut s.file_menu.in_regions.dialog {
                        o.source = source;
                    }
                },
            ))
            .child(tick(
                "regions-bypass",
                "Bypass effect plug-ins",
                o.bypass_effects,
                new_track,
                |o, on| o.bypass_effects = on,
            ))
            .child(tick(
                "regions-automation",
                "Include volume/pan automation",
                o.automation,
                new_track,
                |o, on| o.automation = on,
            ))
            .child(tick(
                "regions-tail",
                "Include audio tail",
                o.tail,
                true,
                |o, on| o.tail = on,
            ))
            .child(row("Normalize").child(normalize))
            .child(buttons().child(cancel(look, "regions-cancel")).child(go)),
    )
}

impl Shell {
    fn bounce_tracks_in_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&self.session.project, &mut self.session.ui);
        if let Some(options) = s.file_menu.in_place.dialog.take() {
            bounce_tracks::start(p, s, options, &bounces_dir());
        }
        self.close_file_sheet(window, cx);
    }

    fn bounce_regions_in_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (p, s) = (&self.session.project, &mut self.session.ui);
        if let Some(mut options) = s.file_menu.in_regions.dialog.take() {
            if !bounce_regions::all_audio(p, &bounce_regions::targets(p, &s.tracks)) {
                options.destination = Destination::NewTrack;
            }
            bounce_regions::start(p, s, options, &bounces_dir());
        }
        self.close_file_sheet(window, cx);
    }
}
