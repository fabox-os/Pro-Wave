use super::command::{commands, find, Action, Scope};
use super::dispatch::{self, Dispatched, Press, Presses};
use super::keymap::{self, Keymap};
use super::window;
use super::*;
use crate::model::{Project, TrackKind};
use crate::ViewState;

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
fn no_two_commands_of_a_section_have_the_same_name() {
    let mut seen = std::collections::HashSet::new();
    for c in commands() {
        assert!(seen.insert((c.group, c.name())), "{} {}", c.group, c.name());
    }
}

/// Runs the commands of `pressed` with nothing else holding the keyboard.
fn keys(pressed: &[Press], p: &mut Project, s: &mut ViewState) -> Dispatched {
    let pressed = pressed.to_vec();
    dispatch::dispatch(
        p,
        s,
        &Presses {
            pressed,
            in_text: false,
            modal_open: false,
        },
    )
}

fn press(key: Key, modifiers: Modifiers) -> Press {
    Press::new(key, modifiers)
}

#[test]
fn keys_run_transport_track_and_region_commands() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    s.chooser = None;
    keys(&[press(Key::Space, Modifiers::NONE)], &mut p, &mut s);
    assert!(p.playing);
    let cycle = p.cycle;
    keys(&[press(Key::C, Modifiers::NONE)], &mut p, &mut s);
    assert_ne!(p.cycle, cycle);
    let ti = p.add_track(TrackKind::Instrument);
    p.selected_track = ti;
    let done = keys(&[press(Key::M, Modifiers::NONE)], &mut p, &mut s);
    assert!(p.tracks[ti].mute);
    assert_eq!(done.taken, [0]);

    let (t, r) = p
        .tracks
        .iter()
        .enumerate()
        .find_map(|(t, tr)| (!tr.regions.is_empty()).then_some((t, 0)))
        .expect("a region");
    s.tracks.select_only(t, r);
    keys(&[press(Key::ArrowUp, Modifiers::ALT)], &mut p, &mut s);
    assert_eq!(p.tracks[t].regions[r].params.transpose, 1);
    keys(&[press(Key::L, Modifiers::NONE)], &mut p, &mut s);
    assert!(p.tracks[t].regions[r].params.loop_beats > 0.0);
    let regions = p.tracks[t].regions.len();
    keys(&[press(Key::R, Modifiers::COMMAND)], &mut p, &mut s);
    assert_eq!(p.tracks[t].regions.len(), regions + 1);
    s.tracks.select_only(t, r);
    keys(&[press(Key::C, Modifiers::COMMAND)], &mut p, &mut s);
    assert!(!s.region_clip.is_empty());
}

#[test]
fn a_text_field_and_musical_typing_keep_their_keys() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    s.chooser = None;
    s.typing.open = true;
    keys(&[press(Key::C, Modifiers::NONE)], &mut p, &mut s);
    let cycle = p.cycle;
    keys(&[press(Key::C, Modifiers::NONE)], &mut p, &mut s);
    assert_eq!(p.cycle, cycle, "C is a note with Musical Typing open");
    keys(&[press(Key::Space, Modifiers::NONE)], &mut p, &mut s);
    assert!(p.playing, "Space still plays");
    s.typing.open = false;
    let typing = Presses {
        pressed: vec![press(Key::Space, Modifiers::NONE)],
        in_text: true,
        modal_open: false,
    };
    dispatch::dispatch(&mut p, &mut s, &typing);
    assert!(p.playing, "a text field keeps Space");
}

#[test]
fn a_changed_key_runs_the_command_and_the_menus_print_it() {
    let mut p = Project::demo();
    let mut s = ViewState::new();
    s.chooser = None;
    let mut map = Keymap::default();
    let beginning = find("Go to Beginning").expect("command");
    map.assign(beginning, keymap::from_text("Alt+B").expect("key"), false);
    keymap::set_current(map);
    p.position_beats = 9.0;
    keys(&[press(Key::Enter, Modifiers::NONE)], &mut p, &mut s);
    assert_eq!(p.position_beats, 9.0);
    keys(&[press(Key::B, Modifiers::ALT)], &mut p, &mut s);
    assert_eq!(p.position_beats, 0.0);
    assert_eq!(shortcut_of("Go to Beginning").map(|k| k.key), Some(Key::B));
    keymap::set_current(Keymap::default());
}

#[test]
fn learning_a_key_in_the_window_saves_it() {
    let dir = tempfile::tempdir().expect("dir");
    let mut s = ViewState::new();
    s.key_commands.dir = Some(dir.path().to_path_buf());
    s.key_commands.open = true;
    s.key_commands.learn_next("Join");
    s.key_commands.capture(&[press(Key::J, Modifiers::ALT)]);
    assert!(!s.key_commands.is_learning());
    let saved = Keymap::read(&keymap::settings_file(dir.path())).expect("saved");
    assert_eq!(saved.changes["Join"], ["Alt+J"]);
    keymap::set_current(Keymap::default());
}

#[test]
fn the_default_keys_are_the_ones_the_menus_print() {
    assert_eq!(
        shortcut_of("Split at Playhead"),
        Some(Shortcut::new(Modifiers::COMMAND, Key::T))
    );
    assert_eq!(
        shortcut_of("Undo"),
        Some(Shortcut::new(Modifiers::COMMAND, Key::Z))
    );
    assert!(shortcut_of("Bounce and Join").is_none());
}

#[test]
fn no_two_commands_start_with_the_same_key_on_either_system() {
    for mac in [true, false] {
        let mut used: Vec<(&super::command::Command, Shortcut)> = Vec::new();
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
fn the_search_finds_by_name_section_and_key() {
    let map = Keymap::default();
    let ids = |needle: &str| -> Vec<&str> {
        window::listed(&map, needle, &|k| keymap::to_text(&k))
            .iter()
            .flat_map(|(_, list)| list.iter().map(|c| c.id))
            .collect()
    };
    assert!(ids("split at").contains(&"Split at Playhead"));
    assert!(ids("cmd+t").contains(&"Split at Playhead"));
    assert!(ids("transport").contains(&"transport.cycle"));
    assert!(ids("zzzz").is_empty());
    assert_eq!(ids("").len(), commands().len(), "every command is listed");
}
