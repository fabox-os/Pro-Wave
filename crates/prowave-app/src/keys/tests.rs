use super::command::{commands, Action, Scope};
use super::keymap::{self, Keymap};
use super::*;
use crate::model::{Project, TrackKind};
use crate::UiState;
use egui::{Context, Event, Key, Modifiers, RawInput};

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs one frame with `events` and the dispatcher at its end.
fn frame(ctx: &Context, events: Vec<Event>, p: &mut Project, s: &mut UiState) {
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        dispatch(ui.ctx(), p, s, false);
    });
    out.textures_delta.clear();
}

fn command() -> Modifiers {
    Modifiers {
        ctrl: !cfg!(target_os = "macos"),
        mac_cmd: cfg!(target_os = "macos"),
        command: true,
        ..Modifiers::NONE
    }
}

#[test]
fn every_command_has_a_unique_id_and_a_translated_name() {
    let mut seen = std::collections::HashSet::new();
    for c in commands() {
        assert!(seen.insert(c.id), "{} twice", c.id);
        assert!(!c.title.is_empty() && !c.group.is_empty());
        if matches!(c.action, Action::Menu) {
            assert!(crate::menus::all_entries().contains(&c.id), "{}", c.id);
        }
        if matches!(c.action, Action::Editor) {
            assert_eq!(c.scope, Scope::PianoRoll, "{}", c.id);
        }
    }
    // The count reported in the roadmap; change it on purpose.
    assert!(commands().len() >= 1220, "{}", commands().len());
}

#[test]
fn keys_run_transport_track_and_region_commands() {
    let ctx = Context::default();
    let mut p = Project::demo();
    let mut s = UiState::new();
    s.chooser = None;
    frame(
        &ctx,
        vec![press(Key::Space, Modifiers::NONE)],
        &mut p,
        &mut s,
    );
    assert!(p.playing);
    let cycle = p.cycle;
    frame(&ctx, vec![press(Key::C, Modifiers::NONE)], &mut p, &mut s);
    assert_ne!(p.cycle, cycle);
    let ti = p.add_track(TrackKind::Instrument);
    p.selected_track = ti;
    frame(&ctx, vec![press(Key::M, Modifiers::NONE)], &mut p, &mut s);
    assert!(p.tracks[ti].mute);
    assert!(ran(&ctx));
    assert!(!ran(&ctx));

    let (t, r) = p
        .tracks
        .iter()
        .enumerate()
        .find_map(|(t, tr)| (!tr.regions.is_empty()).then_some((t, 0)))
        .expect("a region");
    s.tracks.select_only(t, r);
    frame(
        &ctx,
        vec![press(Key::ArrowUp, Modifiers::ALT)],
        &mut p,
        &mut s,
    );
    assert_eq!(p.tracks[t].regions[r].params.transpose, 1);
    frame(&ctx, vec![press(Key::L, Modifiers::NONE)], &mut p, &mut s);
    assert!(p.tracks[t].regions[r].params.loop_beats > 0.0);
    let regions = p.tracks[t].regions.len();
    frame(&ctx, vec![press(Key::R, command())], &mut p, &mut s);
    assert_eq!(p.tracks[t].regions.len(), regions + 1);
    // Cmd+C and Cmd+V come as clipboard events.
    s.tracks.select_only(t, r);
    frame(&ctx, vec![Event::Copy], &mut p, &mut s);
    assert!(!s.region_clip.is_empty());
}

#[test]
fn a_text_field_and_musical_typing_keep_their_keys() {
    let ctx = Context::default();
    let mut p = Project::demo();
    let mut s = UiState::new();
    s.chooser = None;
    s.typing.open = true;
    frame(&ctx, vec![press(Key::C, Modifiers::NONE)], &mut p, &mut s);
    let cycle = p.cycle;
    frame(&ctx, vec![press(Key::C, Modifiers::NONE)], &mut p, &mut s);
    assert_eq!(p.cycle, cycle, "C is a note with Musical Typing open");
    frame(
        &ctx,
        vec![press(Key::Space, Modifiers::NONE)],
        &mut p,
        &mut s,
    );
    assert!(p.playing, "Space still plays");
    s.typing.open = false;
    let input = RawInput {
        events: vec![press(Key::Space, Modifiers::NONE)],
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| dispatch(ui.ctx(), &mut p, &mut s, true));
    out.textures_delta.clear();
    assert!(p.playing, "a text field keeps Space");
}

#[test]
fn a_changed_key_runs_the_command_and_the_menus_print_it() {
    let ctx = Context::default();
    let mut p = Project::demo();
    let mut s = UiState::new();
    s.chooser = None;
    let mut map = Keymap::default();
    let beginning = find("Go to Beginning").expect("command");
    map.assign(beginning, keymap::from_text("Alt+B").expect("key"), false);
    keymap::set_current(map);
    p.position_beats = 9.0;
    frame(
        &ctx,
        vec![press(Key::Enter, Modifiers::NONE)],
        &mut p,
        &mut s,
    );
    assert_eq!(p.position_beats, 9.0);
    frame(&ctx, vec![press(Key::B, Modifiers::ALT)], &mut p, &mut s);
    assert_eq!(p.position_beats, 0.0);
    assert_eq!(
        crate::menus::shortcut_of("Go to Beginning").map(|k| k.logical_key),
        Some(Key::B)
    );
    keymap::set_current(Keymap::default());
}

#[test]
fn learning_a_key_in_the_window_saves_it() {
    let dir = tempfile::tempdir().expect("dir");
    let ctx = Context::default();
    let mut s = UiState::new();
    s.key_commands.dir = Some(dir.path().to_path_buf());
    s.key_commands.open = true;
    s.key_commands.learn_next("Join");
    let input = RawInput {
        events: vec![press(Key::J, Modifiers::ALT)],
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| capture(ui.ctx(), &mut s));
    out.textures_delta.clear();
    assert!(!s.key_commands.is_learning());
    let saved = Keymap::read(&keymap::settings_file(dir.path())).expect("saved");
    assert_eq!(saved.changes["Join"], ["Alt+J"]);
    keymap::set_current(Keymap::default());
}

#[test]
fn the_default_keys_are_the_ones_the_menus_print() {
    assert_eq!(
        crate::menus::shortcut_of("Split at Playhead"),
        Some(egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::T))
    );
    assert_eq!(
        crate::menus::shortcut_of("Undo"),
        Some(egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Z))
    );
    assert!(crate::menus::shortcut_of("Bounce and Join").is_none());
}

/// The built-in preset test sees only this system's keys: the Control keys of a Mac and the
/// other systems' extra ones are checked here.
#[test]
fn no_two_commands_start_with_the_same_key_on_either_system() {
    for mac in [true, false] {
        let mut used: Vec<(&super::command::Command, egui::KeyboardShortcut)> = Vec::new();
        let mut clashes = Vec::new();
        for c in commands() {
            for key in super::defaults::keys_on(c, mac) {
                for (other, _) in used.iter().filter(|(o, k)| *k == key && o.id != c.id) {
                    if other.scope.overlaps(c.scope) {
                        clashes.push(format!("{mac} {key:?}: {} and {}", other.id, c.id));
                    }
                }
                used.push((c, key));
            }
        }
        assert!(clashes.is_empty(), "{clashes:#?}");
    }
}

#[test]
fn no_two_commands_of_a_section_have_the_same_name() {
    let mut seen = std::collections::HashSet::new();
    for c in commands() {
        assert!(seen.insert((c.group, c.name())), "{} {}", c.group, c.name());
    }
}
