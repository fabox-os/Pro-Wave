//! The Mixer in a test window: the egui app's tests of it, under their names, and what only
//! this Mixer does (dragging an effect, the floating window, many strips).

mod support;

use gpui::{
    point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
};
use prowave_document::model::{AutoMode, AutoTarget, Insert, Project, SendSlot, TrackKind};
use prowave_engine::{FxKind, InputSource};
use prowave_gpui::shell::{PanelKind, Shell, MASTER_STRIP};
use prowave_studio::mixer::components::Part;
use support::*;

/// An active window, so that its keys and fields hear of the focus.
fn activate(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

/// A project with an Instrument track and an Aux track.
fn mixer_project(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        let p = &mut s.project;
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Aux);
        p.selected_track = 0;
    });
    (shell, cx)
}

fn project<T>(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    look: impl Fn(&Project) -> T,
) -> T {
    read(shell, cx, |s| look(&s.project))
}

fn edit(shell: &Entity<Shell>, cx: &mut VisualTestContext, with: impl FnOnce(&mut Project)) {
    change(shell, cx, |s| with(&mut s.project));
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, up: f32) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    for part in 1..=4 {
        let to = point(from.x, from.y - px(up * part as f32 / 4.0));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    }
    let to = point(from.x, from.y - px(up));
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
}

fn bounds(cx: &mut VisualTestContext, name: &str) -> gpui::Bounds<Pixels> {
    let name: &'static str = Box::leak(name.to_string().into_boxed_str());
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing drawn called {name}"))
}

/// Picks in the plug-in menu of slot `slot` of strip `strip`.
fn pick_plugin(cx: &mut VisualTestContext, slot: &str, path: &[&str]) {
    click(cx, slot);
    cx.run_until_parked();
    choose(cx, path);
}

fn kinds(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<FxKind> {
    project(shell, cx, |p| {
        p.tracks[0].inserts.iter().map(|x| x.kind).collect()
    })
}

#[gpui::test]
fn the_fader_moves_the_level_unless_the_strip_plays_its_automation(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    let before = undo_steps(&shell, cx);
    drag_up(cx, "mixer-t0-fader", 40.0);
    let level = project(&shell, cx, |p| p.tracks[0].volume_db);
    assert!(level > 0.5, "{level}");
    assert_eq!(undo_steps(&shell, cx), before + 1, "one step a drag");

    // Read mode with a lane: the fader shows the lane and cannot be moved.
    edit(&shell, cx, |p| {
        p.tracks[0].volume_db = -6.0;
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(AutoTarget::Volume, 0.0, -6.0);
    });
    drag_up(cx, "mixer-t0-fader", 40.0);
    assert_eq!(project(&shell, cx, |p| p.tracks[0].volume_db), -6.0);

    // Touch: the same drag holds the control for its length and lets go after.
    edit(&shell, cx, |p| p.tracks[0].auto.mode = AutoMode::Touch);
    let at = center(cx, "mixer-t0-fader");
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    let to = point(at.x, at.y - px(30.0));
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    let held = project(&shell, cx, |p| p.tracks[0].auto.held);
    assert_eq!(held, Some(AutoTarget::Volume));
    assert!(project(&shell, cx, |p| p.tracks[0].volume_db) > -6.0);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(project(&shell, cx, |p| p.tracks[0].auto.held), None);
}

#[gpui::test]
fn sends_on_faders_set_the_send_to_the_bus_and_a_fader_at_the_bottom_takes_it_away(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = mixer_project(cx);
    change(&shell, cx, |s| s.ui.mixer.sends_on_faders = Some(2));
    drag_up(cx, "mixer-t0-fader", 40.0);
    let sends = project(&shell, cx, |p| p.tracks[0].sends.clone());
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].bus, Some(2));
    assert!(sends[0].level > 0.3, "{}", sends[0].level);
    // The track's own level was not touched.
    assert_eq!(project(&shell, cx, |p| p.tracks[0].volume_db), 0.0);
    drag_up(cx, "mixer-t0-fader", -900.0);
    assert_eq!(project(&shell, cx, |p| p.tracks[0].sends[0].level), 0.0);
}

#[gpui::test]
fn select_audio_strips_paste_and_signal_flow_work_on_several_strips(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    edit(&shell, cx, |p| {
        p.add_track(TrackKind::Audio);
        p.add_track(TrackKind::Audio);
        p.tracks[0].volume_db = -6.0;
        p.tracks[0].pan = 0.5;
        p.selected_track = 0;
    });
    click(cx, "mixer-edit");
    choose(cx, &["Copy Channel Strip"]);
    click(cx, "mixer-edit");
    choose(cx, &["Select Audio Channel Strips"]);
    let selected = read(&shell, cx, |s| {
        (s.project.selected_track, s.ui.tracks.track_extra.clone())
    });
    assert_eq!(selected, (2, vec![3]));
    click(cx, "mixer-edit");
    choose(cx, &["Paste Channel Strip"]);
    let levels = project(&shell, cx, |p| {
        (p.tracks[2].volume_db, p.tracks[3].volume_db)
    });
    assert_eq!(levels, (-6.0, -6.0));
    assert_eq!(project(&shell, cx, |p| p.tracks[1].volume_db), 0.0);

    assert!(drawn(cx, "mixer-t3-fader"));
    edit(&shell, cx, |p| p.selected_track = 2);
    click(cx, "mixer-view");
    choose(cx, &["Show Signal Flow Channel Strips"]);
    assert!(drawn(cx, "mixer-t2-fader") && !drawn(cx, "mixer-t3-fader"));
}

#[gpui::test]
fn a_fader_moves_its_whole_group_by_the_same_amount(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    edit(&shell, cx, |p| {
        let second = p.add_track(TrackKind::Instrument);
        let group = p.add_group("Keys").expect("a group");
        p.assign_group(0, Some(group));
        p.assign_group(second, Some(group));
        p.tracks[second].volume_db = -10.0;
    });
    drag_up(cx, "mixer-t0-fader", 30.0);
    let (moved, second, aux) = project(&shell, cx, |p| {
        (
            p.tracks[0].volume_db,
            p.tracks[2].volume_db,
            p.tracks[1].volume_db,
        )
    });
    assert!(moved > 0.5, "{moved}");
    assert!((second - (-10.0 + moved)).abs() < 0.01, "{second} {moved}");
    assert_eq!(aux, 0.0, "the Aux strip is not in the group");
    // With Volume off in the group the others stay.
    edit(&shell, cx, |p| p.groups[0].volume = false);
    drag_up(cx, "mixer-t0-fader", -20.0);
    assert!(project(&shell, cx, |p| p.tracks[0].volume_db) < moved);
    assert_eq!(project(&shell, cx, |p| p.tracks[2].volume_db), second);
}

#[gpui::test]
fn the_slot_menus_add_replace_move_bypass_and_remove_effects(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    let before = undo_steps(&shell, cx);
    for (slot, path) in [
        ("mixer-t0-fx0", &["EQ", "Channel EQ", "Stereo"]),
        ("mixer-t0-fx1", &["Dynamics", "Compressor", "Stereo"]),
        ("mixer-t0-fx2", &["Reverb", "ChromaVerb", "Stereo"]),
    ] {
        pick_plugin(cx, slot, path);
        close_plugin(&shell, cx);
    }
    use FxKind::{ChannelEq, ChromaVerb, Compressor, Delay};
    assert_eq!(kinds(&shell, cx), [ChannelEq, Compressor, ChromaVerb]);
    assert_eq!(undo_steps(&shell, cx), before + 3, "one step each");

    // The context menu moves, bypasses and removes.
    right_click(cx, "mixer-t0-fx2");
    choose(cx, &["Move Up"]);
    assert_eq!(kinds(&shell, cx), [ChannelEq, ChromaVerb, Compressor]);
    // The left edge of a filled slot bypasses it.
    click(cx, "mixer-t0-fx1-bypass");
    assert!(project(&shell, cx, |p| p.tracks[0].inserts[1].bypass));
    // The right edge replaces it.
    pick_plugin(cx, "mixer-t0-fx1-menu", &["Delay", "Tape Delay", "Stereo"]);
    close_plugin(&shell, cx);
    assert_eq!(kinds(&shell, cx), [ChannelEq, Delay, Compressor]);
    right_click(cx, "mixer-t0-fx0");
    choose(cx, &["Remove"]);
    assert_eq!(kinds(&shell, cx), [Delay, Compressor]);
    // The middle opens the plug-in's window.
    click(cx, "mixer-t0-fx0-open");
    assert_eq!(project(&shell, cx, |p| p.tracks[0].inserts[0].kind), Delay);
    assert_eq!(read(&shell, cx, |s| s.ui.mixer.fx_window), Some((0, 0)));
}

#[gpui::test]
fn no_plug_in_removes_a_filled_slots_effect(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    edit(&shell, cx, |p| {
        p.tracks[0].inserts = vec![Insert::new(FxKind::Delay), Insert::new(FxKind::Reverb)];
    });
    pick_plugin(cx, "mixer-t0-fx0-menu", &["No Plug-in"]);
    assert_eq!(kinds(&shell, cx), [FxKind::Reverb]);
    pick_plugin(cx, "mixer-t0-fx1", &["No Plug-in"]);
    assert_eq!(
        kinds(&shell, cx),
        [FxKind::Reverb],
        "No Plug-in on the empty slot does nothing"
    );
}

#[gpui::test]
fn the_stereo_out_strip_takes_the_audio_fx_menu_like_a_track(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    pick_plugin(cx, "mixer-out-fx0", &["Reverb", "ChromaVerb", "Stereo"]);
    close_plugin(&shell, cx);
    pick_plugin(cx, "mixer-out-fx1", &["Dynamics", "Compressor", "Stereo"]);
    close_plugin(&shell, cx);
    let master = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        project(shell, cx, |p| {
            p.master_inserts
                .iter()
                .map(|x| (x.kind, x.bypass))
                .collect::<Vec<_>>()
        })
    };
    use FxKind::{ChromaVerb, Compressor};
    assert_eq!(
        master(&shell, cx),
        [(ChromaVerb, false), (Compressor, false)]
    );
    assert!(project(&shell, cx, |p| p.tracks[0].inserts.is_empty()));
    click(cx, "mixer-out-fx0-bypass");
    right_click(cx, "mixer-out-fx0");
    choose(cx, &["Move Down"]);
    assert_eq!(
        master(&shell, cx),
        [(Compressor, false), (ChromaVerb, true)]
    );
    right_click(cx, "mixer-out-fx0");
    choose(cx, &["Remove"]);
    assert_eq!(master(&shell, cx), [(ChromaVerb, true)]);
    assert!(drawn(cx, "mixer-out-fx1"), "one effect and an empty slot");
}

#[gpui::test]
fn rows_make_room_for_every_send_and_the_strip_draws_with_all_of_it(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    edit(&shell, cx, |p| {
        let send = |bus, pre| SendSlot {
            bus: Some(bus),
            level: 0.5,
            pre,
            tap: Default::default(),
        };
        p.tracks[0].sends = vec![send(1, true), send(2, false)];
        p.tracks[0].inserts = vec![
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::Compressor),
        ];
        p.tracks[0].auto.mode = AutoMode::Latch;
        p.tracks[0].auto.set_point(AutoTarget::Pan, 0.0, 0.5);
    });
    // Two sends and the empty slot that makes another.
    for name in ["mixer-t0-send", "mixer-t0-send1", "mixer-t0-send2"] {
        assert!(drawn(cx, name), "{name}");
    }
    assert!(drawn(cx, "mixer-t0-send1-level"));
    let (send, output) = (bounds(cx, "mixer-t0-send2"), bounds(cx, "mixer-t0-output"));
    assert!(send.bottom() <= output.top());
}

#[gpui::test]
fn rows_put_midi_fx_between_eq_and_input_and_the_icon_between_automation_and_pan(
    cx: &mut TestAppContext,
) {
    let (_, cx) = mixer_project(cx);
    let top = |cx: &mut VisualTestContext, name: &str| bounds(cx, name).top();
    let midi = top(cx, "mixer-t0-midi-fx");
    assert!(top(cx, "mixer-t0-setting") < midi);
    assert!(midi < top(cx, "mixer-t0-input"));
    let (auto, pan) = (bounds(cx, "mixer-t0-auto"), bounds(cx, "mixer-t0-pan"));
    assert!(pan.top() - auto.bottom() >= px(24.0), "the icon row");
    // The Inspector has no icon row: Pan sits right under Automation.
    let (auto, pan) = (
        bounds(cx, "inspector-t0-auto"),
        bounds(cx, "inspector-t0-pan"),
    );
    assert!(pan.top() - auto.bottom() < px(16.0));
}

#[gpui::test]
fn every_kind_of_input_slot_draws_and_keeps_its_input(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    edit(&shell, cx, |p| {
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Aux);
        p.add_track(TrackKind::ExternalMidi);
        p.tracks[0].input = InputSource::Bus(22);
        p.tracks[1].instrument = None;
        p.tracks[3].midi_port = Some("Synth".into());
        p.selected_track = 0;
    });
    for t in 0..4 {
        assert!(drawn(cx, &format!("mixer-t{t}-input")), "{t}");
    }
    let kept = project(&shell, cx, |p| {
        (
            p.tracks[0].input,
            p.tracks[3].midi_port.clone(),
            p.aux_bus_of(2),
        )
    });
    assert_eq!(kept, (InputSource::Bus(22), Some("Synth".into()), 1));
    // The slot's menu changes it.
    click(cx, "mixer-t0-input");
    choose(cx, &["No Input"]);
    assert_eq!(
        project(&shell, cx, |p| p.tracks[0].input),
        InputSource::None
    );
}

#[gpui::test]
fn the_mixer_panel_keeps_a_whole_strip_visible_on_a_short_screen(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    edit(&shell, cx, |p| {
        let send = |bus| SendSlot {
            bus: Some(bus),
            level: 0.5,
            pre: false,
            tap: Default::default(),
        };
        p.tracks[0].sends = vec![send(1), send(2)];
    });
    cx.simulate_resize(gpui::size(px(1280.0), px(760.0)));
    cx.run_until_parked();
    let fader = bounds(cx, "mixer-t0-fader");
    assert!(fader.size.height >= px(72.0), "{:?}", fader.size);
    let name = bounds(cx, "name-mixer-0");
    assert!(name.bottom() <= px(760.0), "{name:?}");
    // The Tracks area keeps some room, however many rows the strips have.
    cx.simulate_resize(gpui::size(px(1024.0), px(560.0)));
    cx.run_until_parked();
    assert!(bounds(cx, "lanes").size.height > px(0.0));
}

/// The boxes of the Mixer's menu bar that are drawn, left to right.
fn bar_boxes(cx: &mut VisualTestContext, names: &[&str]) -> Vec<gpui::Bounds<Pixels>> {
    let mut boxes = Vec::new();
    for name in names {
        if drawn(cx, name) {
            boxes.push(bounds(cx, name));
        }
    }
    boxes
}

#[gpui::test]
fn toolbar_groups_never_overlap_and_give_way_in_order(cx: &mut TestAppContext) {
    let (_, cx) = mixer_project(cx);
    let names = [
        "mixer-edit",
        "mixer-options",
        "mixer-view",
        "sends-on-faders",
        "sends-bus",
        "single",
        "tracks",
        "all",
        "filter Audio",
        "filter MIDI",
        "mixer-show",
        "strips-narrow",
        "strips-wide",
    ];
    for width in [1920.0, 1470.0, 1280.0, 1024.0] {
        cx.simulate_resize(gpui::size(px(width), px(920.0)));
        cx.run_until_parked();
        let boxes = bar_boxes(cx, &names);
        for pair in boxes.windows(2) {
            assert!(
                pair[0].right() <= pair[1].left(),
                "{width}: {pair:?} overlap"
            );
        }
        assert!(boxes.last().is_some_and(|b| b.right() <= px(width)));
        let room = width - 180.0;
        // Sends on Faders goes first, then the filter buttons fold into one menu.
        assert_eq!(drawn(cx, "sends-bus"), room >= 1400.0, "{width}");
        assert_eq!(drawn(cx, "filter Audio"), room >= 1060.0, "{width}");
        assert_eq!(drawn(cx, "mixer-show"), room < 1060.0, "{width}");
    }
}

#[gpui::test]
fn strips_follow_the_filter_buttons_and_folders_have_none(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    edit(&shell, cx, |p| {
        p.add_track(TrackKind::Folder);
    });
    assert!(drawn(cx, "mixer-t1-fader") && !drawn(cx, "mixer-t2-fader"));
    click(cx, "filter Inst");
    assert!(!drawn(cx, "mixer-t0-fader") && drawn(cx, "mixer-t1-fader"));
    click(cx, "filter Aux");
    assert!(!drawn(cx, "mixer-t1-fader"));
}

#[gpui::test]
fn a_dragged_effect_moves_and_with_option_a_copy_goes(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    edit(&shell, cx, |p| {
        p.tracks[0].inserts = vec![Insert::new(FxKind::Delay), Insert::new(FxKind::Gate)];
    });
    let before = undo_steps(&shell, cx);
    let drag_to = |cx: &mut VisualTestContext, from: &str, to: &str, modifiers: Modifiers| {
        let (from, to) = (center(cx, from), center(cx, to));
        cx.simulate_mouse_down(from, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(
            point(from.x + px(8.0), from.y),
            MouseButton::Left,
            modifiers,
        );
        cx.simulate_mouse_move(to, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
        cx.run_until_parked();
    };
    use FxKind::{Delay, Gate};
    drag_to(cx, "mixer-t0-fx0", "mixer-t0-fx1", Modifiers::none());
    assert_eq!(kinds(&shell, cx), [Gate, Delay]);
    drag_to(cx, "mixer-t0-fx0", "mixer-t1-fx0", Modifiers::none());
    assert_eq!(kinds(&shell, cx), [Delay]);
    let aux = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        project(shell, cx, |p| {
            p.tracks[1]
                .inserts
                .iter()
                .map(|x| x.kind)
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(aux(&shell, cx), [Gate]);
    drag_to(cx, "mixer-t0-fx0", "mixer-out-fx0", Modifiers::alt());
    assert_eq!(kinds(&shell, cx), [Delay], "the original stays");
    assert_eq!(
        project(&shell, cx, |p| p.master_inserts.len()),
        1,
        "and a copy goes"
    );
    assert_eq!(undo_steps(&shell, cx), before + 3);
    let _ = MASTER_STRIP;
}

#[gpui::test]
fn the_menu_entry_opens_and_closes_the_window(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    activate(cx);
    let floating = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, cx| shell.panels().read(cx).is_open("mixer"))
    };
    click(cx, "menubar:Window");
    click(cx, "menu:0:Mixer");
    cx.run_until_parked();
    assert!(read(&shell, cx, |s| s.ui.mixer_window.open));
    assert!(floating(&shell, cx));
    assert!(shell.read_with(cx, |s, _| s.panel_view(PanelKind::Mixer).is_some()));
    // The strips are in the window only, with one fader each.
    let fader = bounds(cx, "mixer-t0-fader");
    drag(cx, fader.center(), 30.0);
    assert!(project(&shell, cx, |p| p.tracks[0].volume_db) > 0.5);
    // Its menus open and its keys work.
    click(cx, "mixer-t0-output");
    choose(cx, &["Bus 1"]);
    assert_eq!(project(&shell, cx, |p| p.tracks[0].output), 1);
    key(cx, UNDO);
    assert_eq!(project(&shell, cx, |p| p.tracks[0].output), 0);
    click(cx, "panel:mixer:close");
    cx.run_until_parked();
    assert!(!read(&shell, cx, |s| s.ui.mixer_window.open));
    assert!(!floating(&shell, cx));
}

#[gpui::test]
fn the_strips_of_many_tracks_are_made_only_where_they_show(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    edit(&shell, cx, |p| {
        for _ in 0..62 {
            p.add_track(TrackKind::Audio);
        }
    });
    assert!(drawn(cx, "mixer-t0-fader"));
    assert!(!drawn(cx, "mixer-t40-fader"), "out of view");
    shell.update_in(cx, |shell, window, cx| {
        shell.scroll_to(0.0, 0.0, 69.0 * 40.0, window);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(drawn(cx, "mixer-t40-fader"));
    assert!(!drawn(cx, "mixer-t0-fader"));
}

#[gpui::test]
fn the_components_menu_hides_rows(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    click(cx, "mixer-view");
    choose(cx, &["Channel Strip Components", "Setting"]);
    assert!(read(&shell, cx, |s| s.ui.mixer.hidden.has(Part::Setting)));
    assert!(!drawn(cx, "mixer-t0-setting"));
    assert!(
        drawn(cx, "inspector-t0-setting"),
        "the Inspector keeps its rows"
    );
}

#[gpui::test]
fn the_slot_menu_adds_bypasses_and_removes(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    let chain = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        project(shell, cx, |p| {
            p.tracks[0]
                .midi_fx
                .iter()
                .map(|slot| slot.on)
                .collect::<Vec<_>>()
        })
    };
    click(cx, "mixer-t0-midi-fx");
    choose(cx, &["Arpeggiator"]);
    assert_eq!(chain(&shell, cx), [true]);
    right_click(cx, "mixer-t0-midi-fx");
    choose(cx, &["Arpeggiator", "Bypass"]);
    assert_eq!(chain(&shell, cx), [false]);
    right_click(cx, "mixer-t0-midi-fx");
    choose(cx, &["Arpeggiator", "Remove"]);
    assert!(chain(&shell, cx).is_empty());
}

#[gpui::test]
fn the_mixer_follows_the_metrics(cx: &mut TestAppContext) {
    let (shell, cx) = mixer_project(cx);
    let m = cx.update(|_, cx| *cx.global::<prowave_ui_kit::Metrics>());
    edit(&shell, cx, |p| {
        p.tracks[0].inserts = vec![Insert::new(FxKind::Delay), Insert::new(FxKind::Gate)];
    });
    let left = |cx: &mut VisualTestContext, name: &str| f32::from(bounds(cx, name).left());
    let strip = left(cx, "mixer-t1-output") - left(cx, "mixer-t0-output");
    assert_eq!(strip, m.strip_w);
    let (first, second) = (bounds(cx, "mixer-t0-fx0"), bounds(cx, "mixer-t0-fx1"));
    assert_eq!(f32::from(first.size.height), m.slot_h);
    assert_eq!(f32::from(second.top() - first.top()), m.slot_pitch);
    // The strips' column of controls stays inside its strip.
    let output = bounds(cx, "mixer-t0-output");
    assert!(f32::from(output.size.width) < m.strip_w);
    // The bar and the inspector beside the Mixer.
    let bar = bounds(cx, "mixer-edit");
    assert!(f32::from(bar.size.height) <= m.toolbar_h);
    // The inspector's width holds the line that parts it from the rest.
    let inspector = f32::from(bounds(cx, "inspector").size.width);
    assert_eq!(inspector + 1.0, m.inspector_w);
    click(cx, "mixer-view");
    choose(cx, &["Wide Channel Strips"]);
    let wide = left(cx, "mixer-t1-output") - left(cx, "mixer-t0-output");
    assert!((wide - m.strip_w * 1.4).abs() <= 0.5, "{wide}");
}

/// On the desktop the floating Mixer is a window of its own, which takes the keys itself.
#[gpui::test]
fn the_mixer_window_takes_the_key_commands(cx: &mut TestAppContext) {
    cx.update(prowave_ui_kit::init);
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let session = prowave_gpui::scenes::session();
        let shell = Shell::with_menu_bar(session, true, cx).native_panels(cx);
        shell.focus(window, cx);
        shell
    });
    cx.run_until_parked();
    change(&shell, cx, |s| s.ui.mixer_window.open = true);
    let panels = shell.read_with(cx, |shell, _| shell.panels().clone());
    let handle = panels
        .read_with(cx, |panels, _| panels.window("mixer"))
        .expect("a window of its own");
    let mut window = VisualTestContext::from_window(handle, cx);
    activate(&mut window);
    let level = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        project(shell, cx, |p| p.tracks[0].volume_db)
    };
    drag_up(&mut window, "mixer-t0-fader", 30.0);
    assert!(level(&shell, cx) > 0.5);
    key(&mut window, UNDO);
    assert_eq!(level(&shell, cx), 0.0);
    key(&mut window, "space");
    assert!(project(&shell, cx, |p| p.playing), "the transport starts");
    key(&mut window, "space");
}
