//! The header of a plug-in window, its pop-ups, and how windows open, link and follow their
//! plug-ins.

mod support;
mod windows;

use gpui::{Entity, TestAppContext, VisualTestContext};
use prowave_document::model::Insert;
use prowave_engine::FxKind;
use prowave_gpui::shell::Shell;
use prowave_studio::plugin_windows::LinkMode;
use support::*;
use windows::*;

fn inserts(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<Insert> {
    read(shell, cx, |s| s.project.tracks[0].inserts.clone())
}

/// The window of the first of `kinds`, put on the first track.
fn open_on<'a>(
    cx: &'a mut TestAppContext,
    kinds: &[FxKind],
) -> (Entity<Shell>, &'a mut VisualTestContext, u32) {
    let (shell, cx) = open(cx);
    let new: Vec<Insert> = kinds.iter().copied().map(Insert::new).collect();
    change(&shell, cx, |s| s.project.tracks[0].inserts = new);
    let key = show(&shell, cx, 0, 0);
    (shell, cx, key)
}

fn windows_open(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> usize {
    read(shell, cx, |s| s.ui.mixer.plugin_windows.windows().len())
}

#[gpui::test]
fn the_header_bypasses_copies_pastes_undoes_redoes_and_compares(cx: &mut TestAppContext) {
    let (shell, cx, key) = open_on(cx, &[FxKind::Compressor]);
    let id = |what: &str| format!("fx{key}-{what}");
    let first = |shell: &Entity<Shell>, cx: &mut VisualTestContext| inserts(shell, cx)[0];

    click(cx, &id("power"));
    assert!(first(&shell, cx).bypass);
    click(cx, &id("power"));
    assert!(!first(&shell, cx).bypass);

    let steps = undo_steps(&shell, cx);
    click(cx, &id("copy"));
    assert_eq!(undo_steps(&shell, cx), steps, "copying changes nothing");
    drag_up(cx, &id("knob0"), 30.0);
    let moved = first(&shell, cx).params[0];
    assert!(moved > -18.0);

    // The window's own Undo and Redo.
    click(cx, &id("undo"));
    assert_eq!(first(&shell, cx).params[0], -18.0);
    click(cx, &id("redo"));
    assert_eq!(first(&shell, cx).params[0], moved);

    // Compare swaps with what the window opened with, and back.
    click(cx, &id("compare"));
    assert_eq!(first(&shell, cx).params[0], -18.0);
    click(cx, &id("compare"));
    assert_eq!(first(&shell, cx).params[0], moved);

    click(cx, &id("paste"));
    assert_eq!(first(&shell, cx).params[0], -18.0);
    assert_eq!(undo_steps(&shell, cx), steps + 6, "one step each");
}

#[gpui::test]
fn a_factory_preset_loads_from_the_settings_menu_and_the_arrows_step(cx: &mut TestAppContext) {
    let (shell, cx, key) = open_on(cx, &[FxKind::Reverb]);
    let presets = prowave_studio::plugin_history::factory_presets(FxKind::Reverb);
    assert!(presets.len() > 2);
    let chosen = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        read(shell, cx, |s| {
            prowave_studio::plugin_history::preset_of(&s.project.tracks[0].inserts[0])
        })
    };
    click(cx, &format!("fx{key}-setting"));
    choose(cx, &[presets[1]]);
    assert_eq!(chosen(&shell, cx), Some(1));
    click(cx, &format!("fx{key}-next"));
    assert_eq!(chosen(&shell, cx), Some(2));
    click(cx, &format!("fx{key}-previous"));
    assert_eq!(chosen(&shell, cx), Some(1));
    click(cx, &format!("fx{key}-setting"));
    choose(cx, &["Reset Parameters"]);
    assert_eq!(inserts(&shell, cx)[0].params, FxKind::Reverb.defaults());
}

#[gpui::test]
fn the_side_chain_is_chosen_from_the_header(cx: &mut TestAppContext) {
    use prowave_fx::compressor::idx;
    let (shell, cx, key) = open_on(cx, &[FxKind::Compressor]);
    click(cx, &format!("fx{key}-side"));
    choose(cx, &["Bus 2"]);
    assert_eq!(inserts(&shell, cx)[0].params[idx::SIDE_CHAIN], 2.0);
    click(cx, &format!("fx{key}-side"));
    choose(cx, &["Off"]);
    assert_eq!(inserts(&shell, cx)[0].params[idx::SIDE_CHAIN], 0.0);
    // An effect without one has no pop-up.
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts = vec![Insert::new(FxKind::Delay)];
    });
    let delay = window_key(&shell, cx);
    assert!(!drawn(cx, &format!("fx{delay}-side")));
}

#[gpui::test]
fn a_list_of_a_face_is_chosen_from_its_pop_up(cx: &mut TestAppContext) {
    use prowave_fx::compressor::idx;
    let (shell, cx, key) = open_on(cx, &[FxKind::Compressor]);
    click(cx, &format!("fx{key}-model1"));
    assert_eq!(inserts(&shell, cx)[0].params[idx::MODEL], 1.0);
    click(cx, &format!("fx{key}-choice{}", idx::DETECTOR));
    choose(cx, &["RMS"]);
    assert_eq!(inserts(&shell, cx)[0].params[idx::DETECTOR], 1.0);
    click(cx, &format!("fx{key}-switch{}", idx::LIMITER));
    assert_eq!(inserts(&shell, cx)[0].params[idx::LIMITER], 1.0);
}

#[gpui::test]
fn the_view_pop_up_shows_the_controls_and_their_sliders_work(cx: &mut TestAppContext) {
    let (shell, cx, key) = open_on(cx, &[FxKind::Compressor]);
    assert!(drawn(cx, &format!("fx{key}-curve")));
    click(cx, &format!("fx{key}-view"));
    choose(cx, &["Controls"]);
    assert!(!drawn(cx, &format!("fx{key}-curve")));
    let steps = undo_steps(&shell, cx);
    let slider = bounds(cx, &format!("fx{key}-slider1"));
    cx.simulate_click(
        gpui::point(slider.right() - gpui::px(1.0), slider.center().y),
        gpui::Modifiers::none(),
    );
    assert!(inserts(&shell, cx)[0].params[1] > 3.0);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    click(cx, &format!("fx{key}-view"));
    choose(cx, &["Editor"]);
    assert!(drawn(cx, &format!("fx{key}-curve")));
}

#[gpui::test]
fn the_link_button_keeps_one_window_or_opens_one_for_each(cx: &mut TestAppContext) {
    let (shell, cx, key) = open_on(cx, &[FxKind::Compressor, FxKind::Delay]);
    let link = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        read(shell, cx, |s| s.ui.mixer.plugin_windows.link)
    };
    assert_eq!(link(&shell, cx), LinkMode::Single);
    show(&shell, cx, 0, 1);
    assert_eq!(windows_open(&shell, cx), 1, "linked, the window follows");

    let key_now = window_key(&shell, cx);
    assert_eq!(key_now, key);
    click(cx, &format!("fx{key}-link"));
    assert_eq!(link(&shell, cx), LinkMode::Off);
    show(&shell, cx, 0, 0);
    assert_eq!(windows_open(&shell, cx), 2);
    for window in read(&shell, cx, |s| {
        s.ui.mixer
            .plugin_windows
            .windows()
            .iter()
            .map(|w| w.key)
            .collect::<Vec<_>>()
    }) {
        assert!(shell.read_with(cx, |s, cx| {
            s.panels().read(cx).is_open(&format!("plugin-{window}"))
        }));
    }
    let newest = window_key(&shell, cx);
    right_click(cx, &format!("fx{newest}-link"));
    choose(cx, &["Multi"]);
    assert_eq!(link(&shell, cx), LinkMode::Multi);
}

#[gpui::test]
fn a_window_stays_with_its_plug_in_when_it_moves_and_closes_when_it_goes(cx: &mut TestAppContext) {
    let (shell, cx, key) = open_on(cx, &[FxKind::Compressor, FxKind::Delay]);
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts.swap(0, 1);
    });
    assert_eq!(window_at(&shell, cx), Some((0, 1)));
    assert!(drawn(cx, &format!("fx{key}-curve")), "still the Compressor");
    change(&shell, cx, |s| {
        s.project.tracks[0].inserts.remove(1);
    });
    assert_eq!(windows_open(&shell, cx), 0);
    assert!(!drawn(cx, &format!("fx{key}-body")));
}

#[gpui::test]
fn closing_the_panel_closes_the_window_and_v_hides_and_shows(cx: &mut TestAppContext) {
    let (shell, cx, key) = open_on(cx, &[FxKind::Compressor]);
    let id = format!("plugin-{key}");
    let view = prowave_gpui::shell::PanelKind::Plugin(key);
    assert!(shell.read_with(cx, |s, _| s.panel_view(view).is_some()));
    click(cx, &format!("panel:{id}:close"));
    assert_eq!(windows_open(&shell, cx), 0);
    assert_eq!(window_at(&shell, cx), None);
    assert!(shell.read_with(cx, |s, _| s.panel_view(view).is_none()));
    show(&shell, cx, 0, 0);
    key_press(cx, "v");
    assert_eq!(windows_open(&shell, cx), 0);
    key_press(cx, "v");
    assert_eq!(windows_open(&shell, cx), 1);
}

fn key_press(cx: &mut VisualTestContext, name: &'static str) {
    key(cx, name);
    cx.run_until_parked();
}

#[gpui::test]
fn the_window_measures_as_the_metrics_say(cx: &mut TestAppContext) {
    let (shell, cx, key) = open_on(cx, &[FxKind::Compressor, FxKind::ChannelEq]);
    let m = cx.update(|_, cx| *cx.global::<prowave_ui_kit::Metrics>());
    let id = |what: &str| format!("fx{key}-{what}");
    let near = |a: gpui::Pixels, b: f32| (f32::from(a) - b).abs() <= 0.5;
    for what in ["power", "compare", "copy", "undo", "link"] {
        let found = bounds(cx, &id(what));
        assert!(near(found.size.height, m.plugin_button_h), "{what}");
    }
    let view = bounds(cx, &id("view"));
    assert!(near(view.size.width, m.plugin_view_w));
    assert!(near(bounds(cx, &id("link")).size.width, m.plugin_link_w));
    // The face fills from the header to the foot.
    let body = bounds(cx, &id("body"));
    let foot = bounds(cx, &id("foot"));
    let panel = bounds(cx, &format!("panel:plugin-{key}"));
    assert!(near(foot.size.height, m.plugin_foot_h));
    assert!(near(foot.top() - body.bottom(), 0.0));
    // A box in the main window draws its border inside the content's last points.
    assert!(foot.bottom() <= panel.bottom() + gpui::px(1.0));
    let curve = bounds(cx, &id("curve"));
    assert!(curve.left() >= body.left() && curve.right() <= body.right());
    // The header's controls are in one line each, none over another.
    let row = [
        "power", "setting", "previous", "next", "compare", "copy", "paste", "undo", "redo",
    ];
    for pair in row.windows(2) {
        let (a, b) = (bounds(cx, &id(pair[0])), bounds(cx, &id(pair[1])));
        assert!(a.right() <= b.left(), "{} over {}", pair[0], pair[1]);
        assert!(near(a.center().y - b.center().y, 0.0), "{pair:?}");
    }
    let last = bounds(cx, &id("redo"));
    assert!(last.right() <= panel.right());

    // The Channel EQ's face is as wide as its window.
    let eq = show(&shell, cx, 0, 1);
    let body = bounds(cx, &format!("fx{eq}-body"));
    let display = bounds(cx, &format!("fx{eq}-display"));
    assert!(display.left() > body.left() && display.right() < body.right());
    assert!(display.bottom() < body.bottom());
}
