//! The sheets of Export > All Tracks as Audio Files…, Project as AAF File…, Project as ADM
//! BWF… and Share.

use gpui::{Context, Div, ParentElement, Styled, Window};
use prowave_document::i18n::{tr, trf};
use prowave_studio::bounce_encode;
use prowave_studio::bounce_output::{Output, Resolution};
use prowave_studio::{aaf_export, adm_export, export_tracks, share_song, ViewState};
use prowave_ui_kit::dp;

use super::super::choices::say;
use super::super::dialogs::widgets::{check, line, row};
use super::super::{Look, Shell};
use super::bounce::output_rows;
use super::questions::Field;
use super::widgets::{self, button, buttons, cancel, choice, frame, heading, warning, weak};

fn tracks_output(s: &mut ViewState) -> Option<&mut Output> {
    s.file_menu.export.dialog.as_mut().map(|o| &mut o.output)
}

pub(super) fn tracks_sheet(look: &Look) -> Option<Div> {
    let options = look.view().file_menu.export.dialog?;
    let count = export_tracks::tracks(look.project()).len();
    let body = frame(look, "export-tracks", 520.0)
        .child(heading(tr("All Tracks as Audio Files")))
        .child(trf("{} tracks will be exported.", &[&count]));
    let body = output_rows(look, body, "export", options.output, false, tracks_output);
    let bypass = check(
        look,
        "export-bypass",
        say("Bypass effect plug-ins"),
        options.bypass_effects,
        true,
        |s, on| {
            if let Some(o) = &mut s.ui.file_menu.export.dialog {
                o.bypass_effects = on;
            }
        },
    );
    let automation = check(
        look,
        "export-automation",
        say("Include volume/pan automation"),
        options.automation,
        true,
        |s, on| {
            if let Some(o) = &mut s.ui.file_menu.export.dialog {
                o.automation = on;
            }
        },
    );
    let ready = bounce_encode::blocked(&options.output).is_none();
    let go = button(
        look,
        "export-go",
        "Choose Folder…",
        ready,
        Shell::export_tracks,
    );
    Some(
        body.child(line().child(bypass))
            .child(line().child(automation))
            .child(buttons().child(cancel(look, "export-cancel")).child(go)),
    )
}

pub(super) fn aaf_sheet(look: &Look) -> Option<Div> {
    let options = look.view().file_menu.aaf.dialog?;
    let rates = aaf_export::RATES.map(|rate| {
        choice(
            look,
            format!("aaf-rate-{rate}"),
            format!("{rate} Hz"),
            options.rate == rate,
            true,
            move |s| {
                if let Some(o) = &mut s.file_menu.aaf.dialog {
                    o.rate = rate;
                }
            },
        )
    });
    let resolutions =
        [(Resolution::Int16, "16-bit"), (Resolution::Int24, "24-bit")].map(|(resolution, text)| {
            choice(
                look,
                format!("aaf-resolution-{text}"),
                say(text),
                options.resolution == resolution,
                true,
                move |s| {
                    if let Some(o) = &mut s.file_menu.aaf.dialog {
                        o.resolution = resolution;
                    }
                },
            )
        });
    let mix = check(
        look,
        "aaf-mix",
        say("Include volume and pan"),
        options.mix,
        true,
        |s, on| {
            if let Some(o) = &mut s.ui.file_menu.aaf.dialog {
                o.mix = on;
            }
        },
    );
    let go = button(look, "aaf-go", "Export…", true, Shell::export_aaf);
    Some(
        frame(look, "export-aaf", 520.0)
            .child(heading(tr("Project as AAF File")))
            .child(row("Sample Rate").gap(dp(4.0)).children(rates))
            .child(row("Resolution").gap(dp(4.0)).children(resolutions))
            .child(line().child(mix))
            .child(weak(look, aaf_export::note()))
            .child(buttons().child(cancel(look, "aaf-cancel")).child(go)),
    )
}

pub(super) fn adm_sheet(look: &Look) -> Option<Div> {
    let p = look.project();
    let options = look.view().file_menu.adm.dialog?;
    let mut body = frame(look, "export-adm", 520.0)
        .child(heading(tr("Project as ADM BWF")))
        .child(adm_export::room_text(p));
    if !p.atmos.on {
        let turn_on = button(
            look,
            "adm-atmos",
            "Turn On Dolby Atmos",
            true,
            |shell, window, cx| {
                shell.session.project.atmos.on = true;
                shell.acted(window, cx);
            },
        );
        body = body.child(line().child(turn_on));
    }
    let rates = adm_export::RATES.map(|rate| {
        choice(
            look,
            format!("adm-rate-{rate}"),
            format!("{rate} Hz"),
            options.rate == rate,
            true,
            move |s| {
                if let Some(o) = &mut s.file_menu.adm.dialog {
                    o.rate = rate;
                }
            },
        )
    });
    let go = button(look, "adm-go", "Export…", p.atmos.on, Shell::export_adm);
    Some(
        body.child(
            row("Sample Rate")
                .gap(dp(4.0))
                .children(rates)
                .child(say("24-bit")),
        )
        .children(adm_export::notes().map(|note| weak(look, note)))
        .child(buttons().child(cancel(look, "adm-cancel")).child(go)),
    )
}

pub(super) fn share_sheet(look: &Look, title: Option<&Field>) -> Option<Div> {
    let options = look.view().file_menu.share.dialog.as_ref()?;
    let kinds = share_song::kinds().map(|kind| {
        choice(
            look,
            format!("share-format-{}", kind.extension()),
            kind.name(),
            options.kind == kind,
            true,
            move |s| {
                if let Some(o) = &mut s.file_menu.share.dialog {
                    o.kind = kind;
                }
            },
        )
    });
    let blocked = options.blocked();
    let mut body = frame(look, "share-song", 460.0)
        .child(heading(options.heading()))
        .child(row("Title").child(widgets::field(title, 240.0)))
        .child(row("Format").gap(dp(4.0)).children(kinds))
        .children(blocked.map(|why| warning(look, why)));
    if options.mobile {
        body = body.child(say(
            "Connect the device, then choose its music folder in the next window.",
        ));
    }
    let go = button(
        look,
        "share-go",
        "Share…",
        blocked.is_none(),
        Shell::share_song,
    );
    Some(body.child(buttons().child(cancel(look, "share-cancel")).child(go)))
}

impl Shell {
    /// "Choose Folder…" of All Tracks as Audio Files.
    fn export_tracks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(options) = self.session.ui.file_menu.export.dialog else {
            return;
        };
        let spec = export_tracks::destination();
        self.pick_then(spec, window, cx, move |shell, folder, _, _| {
            let (p, s) = (&shell.session.project, &mut shell.session.ui);
            s.file_menu.export.dialog = None;
            export_tracks::start(p, s, options, &folder);
        });
    }

    fn export_aaf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(options) = self.session.ui.file_menu.aaf.dialog else {
            return;
        };
        let spec = aaf_export::destination(&self.session.project);
        self.pick_then(spec, window, cx, move |shell, path, _, _| {
            let (p, s) = (&shell.session.project, &mut shell.session.ui);
            s.file_menu.aaf.dialog = None;
            aaf_export::start(p, s, options, path.with_extension("aaf"));
        });
    }

    fn export_adm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(options) = self.session.ui.file_menu.adm.dialog else {
            return;
        };
        let spec = adm_export::destination(&self.session.project);
        self.pick_then(spec, window, cx, move |shell, path, _, _| {
            let (p, s) = (&shell.session.project, &mut shell.session.ui);
            s.file_menu.adm.dialog = None;
            adm_export::start(p, s, options, path.with_extension("wav"));
        });
    }

    fn share_song(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(options) = self.session.ui.file_menu.share.dialog.clone() else {
            return;
        };
        let spec = options.destination();
        self.pick_then(spec, window, cx, move |shell, chosen, _, _| {
            let (p, s) = (&shell.session.project, &mut shell.session.ui);
            s.file_menu.share.dialog = None;
            share_song::start(p, s, options.file_at(chosen));
        });
    }
}
