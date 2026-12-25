//! Mix > Capstone…: a song mastered to follow a reference track.

use std::path::Path;
use std::sync::atomic::Ordering;

use gpui::{canvas, div, App, Bounds, Div, ParentElement, Pixels, Styled, Window};
use prowave_studio::capstone_ui::{
    self as capstone, ceiling_name, depth_name, eq_points, file_name, readings, stage_name,
    Capstone, Done, Pick, Settings, CEILINGS, CURVE_DB, DEPTHS,
};
use prowave_ui_kit::{dp, hex, scroll_area, ScrollAxes};

use super::{alarm, button, check, column, line, pop_up, progress, rule, weak};
use crate::shell::canvas::{Area, Canvas};
use crate::shell::choices::say;
use crate::shell::{Look, Shell};

const CURVE: (f32, f32) = (480.0, 120.0);

fn file_row(look: &Look, label: &str, id: &'static str, file: Option<&Path>, pick: Pick) -> Div {
    let name = match file {
        Some(f) => div().child(file_name(f)),
        None => weak(look, say("None")),
    };
    let free = !look.view().capstone.busy();
    line()
        .child(div().w(dp(80.0)).flex_shrink_0().child(say(label)))
        .child(name.flex_1().min_w_0().truncate())
        .child(button(look, id, "Choose…", free, move |shell| {
            shell.session.ui.capstone.pick = Some(pick);
        }))
}

/// Changes the finish, and finishes the match there is again.
fn change(shell: &mut Shell, change: impl FnOnce(&mut Settings)) {
    let c = &mut shell.session.ui.capstone;
    let before = c.settings;
    change(&mut c.settings);
    capstone::refinish(c, before);
}

fn finish(look: &Look, c: &Capstone) -> [Div; 2] {
    let settings = c.settings;
    let boxes = line()
        .child(check(
            look,
            "capstone-limiter",
            "Limiter",
            (settings.limiter, true),
            |shell, on| change(shell, |s| s.limiter = on),
        ))
        .child(check(
            look,
            "capstone-normalize",
            "Normalize",
            (settings.normalize, !settings.limiter),
            |shell, on| change(shell, |s| s.normalize = on),
        ));
    let ceiling = pop_up(
        look,
        "capstone-ceiling",
        "Peak ceiling",
        CEILINGS.iter().map(|&c| ceiling_name(c)).collect(),
        settings.ceiling.min(CEILINGS.len() - 1),
        190.0,
        |shell, i| change(shell, |s| s.ceiling = i),
    );
    let depth = pop_up(
        look,
        "capstone-depth",
        "File",
        (0..DEPTHS.len())
            .map(|i| depth_name(i).to_string())
            .collect(),
        settings.depth,
        110.0,
        |shell, i| change(shell, |s| s.depth = i),
    );
    let lists = line()
        .child(say("Peak ceiling"))
        .child(ceiling)
        .child(say("File"))
        .child(depth);
    [boxes, lists]
}

fn matching(look: &Look, c: &Capstone) -> Div {
    let ready = c.target.is_some() && c.reference.is_some() && !c.busy();
    let start = button(look, "capstone-match", "Match", ready, |shell| {
        let c = &mut shell.session.ui.capstone;
        if let (Some(target), Some(reference)) = (c.target.clone(), c.reference.clone()) {
            capstone::start_match(c, target, reference);
        }
    });
    let running = c.job.as_ref().map(|job| {
        let words = stage_name(job.stage()).to_string();
        let cancel = button(look, "capstone-cancel", "Cancel", true, |shell| {
            if let Some(job) = &shell.session.ui.capstone.job {
                job.cancel.store(true, Ordering::Relaxed);
            }
        });
        line()
            .child(progress(look, job.fraction(), words))
            .child(cancel)
    });
    line().child(start).children(running)
}

/// The EQ the match made, mid in one colour and side in another, on a log frequency axis.
fn curve(look: &Look, done: &Done) -> impl gpui::IntoElement {
    let curves = [
        (eq_points(&done.matched.mid.smoothed), hex(0x4fa3ff)),
        (eq_points(&done.matched.side.smoothed), hex(0xffa040)),
    ];
    let (well, faint) = (look.theme.plugin_well, look.theme.text_dim);
    let legend = format!("{}  {}", say("Mid"), say("Side"));
    let (w, h) = CURVE;
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
            let mut c = Canvas::new(window, cx, bounds.origin);
            c.round(Area::new(0.0, 0.0, w, h), 3.0, well);
            let zero = h / 2.0;
            c.rect(Area::new(0.0, zero, w, 1.0), faint);
            let y_of =
                |db: f64| zero - (db.clamp(-CURVE_DB, CURVE_DB) / CURVE_DB) as f32 * (zero - 4.0);
            for (points, colour) in &curves {
                let points: Vec<_> = points.iter().map(|&(t, db)| (t * w, y_of(db))).collect();
                if points.len() > 1 {
                    c.line(&points, 1.5, *colour);
                }
            }
            c.text(4.0, 9.0, 10.0, faint, &format!("+{CURVE_DB:.0} dB"));
            c.text_right(w - 4.0, 9.0, 11.0, faint, &legend);
        },
    )
    .w(dp(w))
    .h(dp(h))
    .flex_shrink_0()
}

fn results(look: &Look, c: &Capstone, done: &Done) -> Div {
    let rows = readings(done).map(|(name, value)| {
        line()
            .child(div().w(dp(150.0)).child(name))
            .child(div().child(value))
    });
    let free = !c.busy();
    let save = |id, text, add| {
        button(look, id, text, free, move |shell| {
            shell.session.ui.capstone.pick = Some(Pick::Save { add });
        })
    };
    div()
        .flex()
        .flex_col()
        .gap(dp(4.0))
        .children(rows)
        .child(div().pt(dp(4.0)).child(say("Matching EQ")))
        .child(curve(look, done))
        .child(
            line()
                .child(save("capstone-save", "Save…", false))
                .child(save("capstone-add", "Add to Project…", true)),
        )
}

pub(super) fn content(look: &Look, cx: &App) -> Div {
    let c = &look.view().capstone;
    let [boxes, lists] = finish(look, c);
    let body = column()
        .w_full()
        .child(weak(
            look,
            say("Masters a song so its loudness, frequency balance, peak level and stereo width follow a reference track."),
        ))
        .child(file_row(
            look,
            "Target",
            "capstone-target",
            c.target.as_deref(),
            Pick::Target,
        ))
        .child(file_row(
            look,
            "Reference",
            "capstone-reference",
            c.reference.as_deref(),
            Pick::Reference,
        ))
        .child(boxes)
        .child(lists)
        .child(matching(look, c))
        .children(c.error.clone().map(alarm))
        .children(c.done.as_ref().map(|_| rule(look)))
        .children(c.done.as_ref().map(|done| results(look, c, done)))
        .children(c.note.clone().map(|note| div().child(note)));
    div().size_full().child(scroll_area(
        "capstone-rows",
        &look.scrolls.mappings,
        ScrollAxes::Vertical,
        body,
        cx,
    ))
}
