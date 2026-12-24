//! Space Designer's window, driven as a user drives it. The tests named as the egui app's check
//! what those check there.

mod support;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{point, px, Entity, Pixels, Point, Task, TestAppContext, VisualTestContext};
use prowave_document::model::{AutoMode, AutoTarget, Insert};
use prowave_engine::{sd, FxKind};
use prowave_gpui::shell::{PickFile, Shell};
use prowave_studio::mixer::MASTER_STRIP;
use prowave_studio::space_designer_ui::{mastering_preset, preset_params};
use support::banks::*;
use support::lanes::{click_at, double_click_at, drag};
use support::*;

fn get(shell: &Entity<Shell>, cx: &mut VisualTestContext, p: usize) -> f32 {
    param(shell, cx, p)
}

fn press(cx: &mut VisualTestContext, name: &str) {
    click(cx, name);
    cx.run_until_parked();
}

fn open_reverb(
    cx: &mut TestAppContext,
    insert: Insert,
) -> (Entity<Shell>, u32, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    let key = open_face(&shell, cx, insert);
    (shell, key, cx)
}

fn reverb() -> Insert {
    Insert::new(FxKind::Reverb)
}

/// A point of the plot, as fractions of it.
fn in_plot(cx: &mut VisualTestContext, key: u32, x: f32, y: f32) -> Point<Pixels> {
    let plot = bounds(cx, &format!("fx{key}-plot"));
    plot.origin + point(plot.size.width * x, plot.size.height * y)
}

#[gpui::test]
fn the_space_designer_face_draws_every_control_and_changes_nothing(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_reverb(cx, reverb());
    for part in [
        "tab0",
        "tab1",
        "volume-env",
        "volume-env-power",
        "filter-env",
        "filter-env-power",
        "ir",
        "output-eq",
        "output-eq-power",
        "response",
        "plot",
        "handle-InitLevel",
        "handle-Attack",
        "handle-EndLevel",
        "curve0",
        "curve1",
        "quality",
        "reverse",
        "input-meter",
    ] {
        assert!(drawn(cx, &format!("fx{key}-{part}")), "{part}");
    }
    for p in [sd::INPUT, sd::DRY, sd::WET, sd::XOVER] {
        assert!(drawn(cx, &format!("fx{key}-fader{p}")), "fader {p}");
    }
    for p in [
        sd::PREDELAY,
        sd::LENGTH,
        sd::SIZE,
        sd::LO_SPREAD,
        sd::HI_SPREAD,
    ] {
        assert!(drawn(cx, &format!("fx{key}-knob{p}")), "knob {p}");
    }
    for p in [
        sd::INIT_LEVEL,
        sd::ATTACK,
        sd::DECAY,
        sd::END_LEVEL,
        sd::IR_OFFSET,
    ] {
        assert!(drawn(cx, &format!("fx{key}-box{p}")), "box {p}");
    }
    // Output EQ is off, and the response is a sampled one.
    assert!(!drawn(cx, &format!("fx{key}-box{}", sd::DENSITY)));
    assert_eq!(insert(&shell, cx), reverb());
}

#[gpui::test]
fn the_tabs_and_the_envelope_buttons_switch_what_shows(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_reverb(cx, reverb());
    let steps = undo_steps(&shell, cx);
    press(cx, &format!("fx{key}-tab1"));
    assert_eq!(get(&shell, cx, sd::IR_TYPE), 1.0);
    assert!(drawn(cx, &format!("fx{key}-box{}", sd::DENSITY)));
    press(cx, &format!("fx{key}-tab1"));
    assert_eq!(undo_steps(&shell, cx), steps + 1, "already there");
    for p in [sd::DENSITY, sd::DIFFUSE, sd::EARLY] {
        let before = get(&shell, cx, p);
        drag_up(cx, &format!("fx{key}-box{p}"), -30.0);
        assert!(get(&shell, cx, p) < before, "{p}");
    }
    press(cx, &format!("fx{key}-tab0"));
    assert_eq!(get(&shell, cx, sd::IR_TYPE), 0.0);

    // The Filter Env button shows its envelope without switching it on.
    press(cx, &format!("fx{key}-filter-env"));
    assert_eq!(get(&shell, cx, sd::FILTER_ENV), 0.0);
    assert!(drawn(cx, &format!("fx{key}-handle-FilterStart")));
    assert!(!drawn(cx, &format!("fx{key}-handle-Attack")));
    assert!(drawn(cx, &format!("fx{key}-box{}", sd::RESONANCE)));
    press(cx, &format!("fx{key}-filter-env-power"));
    assert_eq!(get(&shell, cx, sd::FILTER_ENV), 1.0);
    press(cx, &format!("fx{key}-volume-env"));
    assert!(drawn(cx, &format!("fx{key}-handle-Attack")));
    // Switched off, the Volume Envelope has no handles.
    let on = get(&shell, cx, sd::VOLUME_ENV);
    press(cx, &format!("fx{key}-volume-env-power"));
    assert_eq!(get(&shell, cx, sd::VOLUME_ENV), 1.0 - on);
    assert_eq!(drawn(cx, &format!("fx{key}-handle-Attack")), on == 0.0);
}

#[gpui::test]
fn the_handles_of_the_envelopes_are_dragged(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_reverb(cx, reverb());
    if get(&shell, cx, sd::VOLUME_ENV) < 0.5 {
        press(cx, &format!("fx{key}-volume-env-power"));
    }
    let steps = undo_steps(&shell, cx);
    let from = center(cx, &format!("fx{key}-handle-InitLevel"));
    let to = in_plot(cx, key, 0.0, 0.5);
    drag(cx, from, to);
    let level = get(&shell, cx, sd::INIT_LEVEL);
    assert!((level - 50.0).abs() < 2.0, "{level}");
    assert_eq!(undo_steps(&shell, cx), steps + 1);

    let attack = get(&shell, cx, sd::ATTACK);
    let from = center(cx, &format!("fx{key}-handle-Attack"));
    let to = in_plot(cx, key, 0.2, 1.0);
    drag(cx, from, to);
    assert!(get(&shell, cx, sd::ATTACK) > attack);
    let (decay, end) = (get(&shell, cx, sd::DECAY), get(&shell, cx, sd::END_LEVEL));
    let from = center(cx, &format!("fx{key}-handle-EndLevel"));
    let to = in_plot(cx, key, 0.5, 0.3);
    drag(cx, from, to);
    assert_ne!(get(&shell, cx, sd::DECAY), decay);
    let now = get(&shell, cx, sd::END_LEVEL);
    assert!((now - 70.0).abs() < 2.0 && now != end, "{now}");
    assert_eq!(undo_steps(&shell, cx), steps + 3, "two settings, one step");

    press(cx, &format!("fx{key}-filter-env"));
    for (handle, p) in [
        ("FilterStart", sd::FILTER_START),
        ("FilterEnd", sd::FILTER_END),
    ] {
        let from = center(cx, &format!("fx{key}-handle-{handle}"));
        let to = in_plot(
            cx,
            key,
            if handle == "FilterStart" { 0.0 } else { 1.0 },
            0.5,
        );
        drag(cx, from, to);
        let hz = get(&shell, cx, p);
        assert!((hz / (100.0 * 200f32.powf(0.5)) - 1.0).abs() < 0.05, "{hz}");
    }
}

#[gpui::test]
fn the_figures_under_the_display_are_dragged(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_reverb(cx, reverb());
    for p in [sd::INIT_LEVEL, sd::END_LEVEL] {
        let before = get(&shell, cx, p);
        drag_up(
            cx,
            &format!("fx{key}-box{p}"),
            if before > 50.0 { -40.0 } else { 40.0 },
        );
        assert_ne!(get(&shell, cx, p), before, "{p}");
    }
    for p in [sd::ATTACK, sd::DECAY, sd::IR_OFFSET] {
        let before = get(&shell, cx, p);
        drag_up(cx, &format!("fx{key}-box{p}"), 40.0);
        assert!(get(&shell, cx, p) > before, "{p}");
    }
    let exp = get(&shell, cx, sd::CURVE);
    press(cx, &format!("fx{key}-curve{}", 1 - exp as u8));
    assert_eq!(get(&shell, cx, sd::CURVE), 1.0 - exp);
    press(cx, &format!("fx{key}-reverse"));
    assert_eq!(get(&shell, cx, sd::REVERSE), 1.0);
    press(cx, &format!("fx{key}-quality"));
    choose(cx, &["Low"]);
    assert_eq!(get(&shell, cx, sd::QUALITY), 0.0);

    press(cx, &format!("fx{key}-filter-env"));
    for p in [sd::FILTER_START, sd::FILTER_END, sd::RESONANCE] {
        let before = get(&shell, cx, p);
        drag_up(
            cx,
            &format!("fx{key}-box{p}"),
            if p == sd::RESONANCE { 40.0 } else { -40.0 },
        );
        assert_ne!(get(&shell, cx, p), before, "{p}");
    }
    // Off, the Output EQ has no figures.
    if get(&shell, cx, sd::OUTPUT_EQ) >= 0.5 {
        press(cx, &format!("fx{key}-output-eq-power"));
    }
    assert!(!drawn(cx, &format!("fx{key}-box{}", sd::OUT_LO)));
    press(cx, &format!("fx{key}-output-eq-power"));
    for p in [sd::OUT_LO, sd::OUT_HI] {
        let default = get(&shell, cx, p);
        drag_up(cx, &format!("fx{key}-box{p}"), 40.0);
        assert!(get(&shell, cx, p) > default, "{p}");
        let at = center(cx, &format!("fx{key}-box{p}"));
        double_click_at(cx, at);
        assert_eq!(get(&shell, cx, p), default, "double click for the default");
    }
}

#[gpui::test]
fn the_knobs_and_faders_move_their_settings(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_reverb(cx, reverb());
    for p in [
        sd::PREDELAY,
        sd::LENGTH,
        sd::SIZE,
        sd::LO_SPREAD,
        sd::HI_SPREAD,
    ] {
        let before = get(&shell, cx, p);
        let steps = undo_steps(&shell, cx);
        let up = if p == sd::PREDELAY { 40.0 } else { -40.0 };
        drag_up(cx, &format!("fx{key}-knob{p}"), up);
        assert_ne!(get(&shell, cx, p), before, "{p}");
        assert_eq!(undo_steps(&shell, cx), steps + 1);
        let at = center(cx, &format!("fx{key}-knob{p}"));
        double_click_at(cx, at);
        assert_eq!(get(&shell, cx, p), reverb().params[p], "{p}");
    }
    for p in [sd::INPUT, sd::DRY, sd::WET, sd::XOVER] {
        // A press goes there, a drag follows, a double click is the default.
        let area = bounds(cx, &format!("fx{key}-fader{p}"));
        let steps = undo_steps(&shell, cx);
        let at = point(area.center().x, area.bottom() - px(3.0));
        click_at(cx, at);
        let low = get(&shell, cx, p);
        assert_eq!(low, FxKind::Reverb.params()[p].min, "{p}");
        assert_eq!(undo_steps(&shell, cx), steps + 1);
        let top = point(area.center().x, area.top() + px(1.0));
        drag(cx, at, top);
        assert_eq!(get(&shell, cx, p), FxKind::Reverb.params()[p].max, "{p}");
        assert_eq!(undo_steps(&shell, cx), steps + 2);
        double_click_at(cx, area.center());
        assert_eq!(
            get(&shell, cx, p),
            FxKind::Reverb.params()[p].default,
            "{p}"
        );
    }
}

#[gpui::test]
fn a_played_lane_locks_its_knob_and_fader(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_reverb(cx, reverb());
    for p in [sd::DRY, sd::SIZE] {
        let lane = AutoTarget::Fx {
            slot: 0,
            param: p as u8,
        };
        change(&shell, cx, |s| {
            s.project.tracks[0].auto.mode = AutoMode::Read;
            s.project.tracks[0].auto.set_point(lane, 0.0, 0.25);
        });
    }
    assert!(drawn(cx, &format!("fx{key}-auto{}", sd::DRY)));
    let area = bounds(cx, &format!("fx{key}-fader{}", sd::DRY));
    click_at(cx, point(area.center().x, area.top() + px(1.0)));
    drag_up(cx, &format!("fx{key}-knob{}", sd::SIZE), 40.0);
    for p in [sd::DRY, sd::SIZE] {
        assert_eq!(get(&shell, cx, p), reverb().params[p], "{p}");
    }
}

#[gpui::test]
fn the_view_pop_up_sets_the_size_of_the_window(cx: &mut TestAppContext) {
    let (shell, key, cx) = open_reverb(cx, reverb());
    let width =
        |cx: &mut VisualTestContext| f32::from(bounds(cx, &format!("fx{key}-response")).size.width);
    assert_eq!(width(cx), 760.0);
    let steps = undo_steps(&shell, cx);
    for (zoom, wide) in [("75 %", 570.0), ("150 %", 1140.0), ("100 %", 760.0)] {
        press(cx, &format!("fx{key}-view"));
        choose(cx, &[zoom]);
        cx.run_until_parked();
        assert_eq!(width(cx), wide, "{zoom}");
    }
    assert_eq!(undo_steps(&shell, cx), steps, "no change of the project");
}

#[gpui::test]
fn a_built_in_response_keeps_the_envelope(cx: &mut TestAppContext) {
    let mut insert = reverb();
    insert.params[sd::INIT_LEVEL] = 40.0;
    insert.params[sd::IR_TYPE] = 1.0;
    let (shell, key, cx) = open_reverb(cx, insert);
    press(cx, &format!("fx{key}-ir"));
    choose(cx, &[prowave_engine::IR_NAMES[1]]);
    assert_eq!(get(&shell, cx, sd::IR_INDEX), 1.0);
    assert_eq!(get(&shell, cx, sd::IR_TYPE), 0.0);
    assert_eq!(get(&shell, cx, sd::INIT_LEVEL), 40.0);
}

#[gpui::test]
fn a_preset_sets_its_response_and_length_and_keeps_the_mix(cx: &mut TestAppContext) {
    let mut insert = reverb();
    insert.params[sd::DRY] = -3.0;
    insert.params[sd::WET] = -9.0;
    let (shell, key, cx) = open_reverb(cx, insert);
    press(cx, &format!("fx{key}-setting"));
    choose(cx, &[prowave_engine::IR_NAMES[4]]);
    let now = self::insert(&shell, cx).params;
    assert_eq!(now, preset_params(&insert.params, 4));
    assert_eq!((now[sd::DRY], now[sd::WET]), (-3.0, -9.0));
    press(cx, &format!("fx{key}-setting"));
    choose(
        cx,
        &[prowave_studio::space_designer_ui::MASTERING_PRESETS[0]],
    );
    assert_eq!(self::insert(&shell, cx).params, mastering_preset(0));
}

fn click_wav(frames: usize, at: usize) -> Vec<u8> {
    let data = frames as u32 * 4;
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&3u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&48_000u32.to_le_bytes());
    v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&32u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    for i in 0..frames {
        v.extend_from_slice(&(if i == at { 1.0f32 } else { 0.0 }).to_le_bytes());
    }
    v
}

/// Answers the file dialog with `answers`, in turn.
fn answer(shell: &Entity<Shell>, cx: &mut VisualTestContext, answers: Vec<Option<PathBuf>>) {
    let left = Rc::new(RefCell::new(answers));
    let pick: PickFile = Rc::new(move |spec, _, _| {
        assert_eq!(spec.filters[0].1[0], "wav");
        let mut left = left.borrow_mut();
        Task::ready(if left.is_empty() {
            None
        } else {
            left.remove(0)
        })
    });
    shell.update(cx, |shell, _| shell.set_file_dialogs(pick));
}

fn load(cx: &mut VisualTestContext, key: u32) {
    press(cx, &format!("fx{key}-ir"));
    choose(cx, &["Load Impulse Response File…"]);
    cx.run_until_parked();
}

#[gpui::test]
fn choosing_a_file_switches_the_response_sets_its_length_and_a_bad_file_changes_nothing(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().expect("temp dir");
    let good = dir.path().join("hall.wav");
    std::fs::write(&good, click_wav(48_000 * 3, 500)).expect("write");
    let junk = dir.path().join("junk.wav");
    std::fs::write(&junk, b"nope").expect("write");
    let (shell, key, cx) = open_reverb(cx, reverb());
    answer(
        &shell,
        cx,
        vec![None, Some(good.clone()), Some(junk), Some(good)],
    );
    let steps = undo_steps(&shell, cx);
    load(cx, key);
    assert_eq!(insert(&shell, cx), reverb(), "cancelled");
    load(cx, key);
    let now = insert(&shell, cx);
    assert_eq!(now.params[sd::IR_TYPE], 2.0);
    assert!(now.ir_file.is_some());
    assert!((now.params[sd::LENGTH] - 3.0).abs() < 0.01);
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    assert!(!drawn(cx, &format!("fx{key}-ir-error")));
    load(cx, key);
    assert_eq!(insert(&shell, cx), now);
    assert!(drawn(cx, &format!("fx{key}-ir-error")), "it says why");
    assert_eq!(undo_steps(&shell, cx), steps + 1);
    load(cx, key);
    assert!(!drawn(cx, &format!("fx{key}-ir-error")));
}

#[gpui::test]
fn the_window_draws_for_a_file_response_a_missing_one_and_the_kind_is_read_safely(
    cx: &mut TestAppContext,
) {
    let mut gone = reverb();
    gone.params[sd::IR_TYPE] = 2.0;
    gone.ir_file = Some(prowave_document::ir_files::intern(Path::new(
        "/nowhere/gone.wav",
    )));
    let mut hostile = reverb();
    hostile.params[sd::IR_TYPE] = 9.0;
    hostile.params[sd::LENGTH] = f32::NAN;
    hostile.params[sd::ATTACK] = 1e30;
    let (shell, cx) = open(cx);
    for insert in [gone, hostile] {
        let key = open_face(&shell, cx, insert);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert!(drawn(cx, &format!("fx{key}-response")));
        let now = self::insert(&shell, cx);
        assert_eq!(now.ir_file, insert.ir_file);
        assert_eq!(now.params[sd::IR_TYPE], insert.params[sd::IR_TYPE]);
    }
}

#[gpui::test]
fn the_stereo_outs_space_designer_moves_its_settings(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| s.project.master_inserts = vec![reverb()]);
    change(&shell, cx, |s| {
        s.ui.mixer.fx_window = Some((MASTER_STRIP, 0))
    });
    let key = read(&shell, cx, |s| {
        s.ui.mixer.plugin_windows.current().unwrap_or(0)
    });
    drag_up(cx, &format!("fx{key}-knob{}", sd::SIZE), 30.0);
    let size = read(&shell, cx, |s| s.project.master_inserts[0].params[sd::SIZE]);
    assert!(size > reverb().params[sd::SIZE], "{size}");
}
