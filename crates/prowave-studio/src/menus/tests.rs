use super::*;
use crate::file_commands::content;
use crate::i18n::tr;
use crate::menus::recent_label;

fn state(p: &Project, s: &crate::ViewState) -> String {
    format!(
        "{:?}",
        (
            content(p) == content(&Project::demo()),
            p.tracks.len(),
            p.position_beats,
            p.recording,
            (
                s.show_mixer,
                s.show_library,
                s.show_inspector,
                s.show_lists,
                s.browser.project_audio.open
            ),
            (
                s.update_check,
                s.update_auto,
                s.show_midi_fx,
                s.settings_tab
            ),
            (
                s.capture_cmd,
                s.show_quick_help,
                s.show_toolbar,
                s.show_notes,
                s.browser.open
            ),
            s.bottom == Bottom::Mixer,
            (
                s.file_cmd,
                s.chooser.is_some(),
                s.undo_cmd,
                s.midi_cmd,
                s.bounce_cmd,
                s.mixer.auto_editor.track,
                (s.file_menu.summary(), s.status.clone()),
                // (a tuple holds twelve at most to print)
                (
                    s.show_undo_history,
                    s.reveal_cmd,
                    s.import_audio_cmd,
                    s.export_xml_cmd,
                    s.open_band_cmd,
                    s.import_cmd,
                    s.inkwave.pick,
                ),
            ),
            (
                s.ui_scale,
                s.tracks.bar_w,
                s.tracks.selected,
                s.region_clip.len(),
                s.tracks.extra.len(),
                p.show_master_track,
                // What the View menu and the global tracks show, and the windows that
                // modules' entries open.
                (
                    &s.view,
                    s.arrangement.shown,
                    s.chords.shown,
                    s.toolbar.customizing,
                    s.window_command,
                    s.goto.is_some(),
                    s.show_about,
                    s.remote.open,
                ),
                p.header_hidden.len(),
                s.track_dialog.is_some(),
                p.tracks.get(p.selected_track).is_some_and(|t| t.rec),
                (
                    s.show_groups,
                    s.typing.open,
                    s.show_plugin_manager,
                    s.lantern.open,
                    s.shelf.open,
                    s.ripple.open,
                    s.show_colors,
                    s.key_commands.open,
                    s.control_on,
                    s.capstone.open,
                    s.quick_access.open,
                    (
                        s.tidegauge.open,
                        s.chartroom.open,
                        s.skimmer.open,
                        s.crest.open,
                        s.auto_lanes.shown,
                        s.pre_fader_metering,
                        s.mastering.open,
                        s.stems.is_open()
                    )
                )
            ),
            (
                s.tracks.show_tempo,
                s.tracks.show_markers,
                s.tracks.show_signatures
            ),
            (
                i18n::chosen(),
                i18n::current(),
                (s.movie.pick, s.movie.window, s.movie.track_shown),
                s.editors.score,
                s.editors.steps,
                s.editors.audio,
                s.rec.mpe(),
                s.step_lanes.open,
                s.mixer_window.open,
                s.aria.open,
                s.live.open,
            ),
        )
    )
}

#[test]
fn view_menu_checks_follow_the_panels() {
    let mut s = crate::ViewState::new();
    let mut p = Project::demo();
    assert!(checked("Show Library", &p, &s) && checked("Show Mixer", &p, &s));
    apply("Show Library", &mut p, &mut s);
    assert!(!s.show_library && !checked("Show Library", &p, &s));
    apply("Show Piano Roll", &mut p, &mut s);
    assert!(checked("Show Piano Roll", &p, &s) && !checked("Show Mixer", &p, &s));
    apply("Show Mixer", &mut p, &mut s);
    assert!(checked("Show Mixer", &p, &s));
}

#[test]
fn the_edit_groups_entry_is_available_and_opens_its_window() {
    let mut s = crate::ViewState::new();
    let mut p = Project::demo();
    assert!(enabled("Edit Groups…", &p, &s), "usable even with no group");
    apply("Edit Groups…", &mut p, &mut s);
    assert!(s.show_groups);
}

#[test]
fn file_entries_queue_their_command() {
    let mut s = crate::ViewState::new();
    apply("Save As…", &mut Project::demo(), &mut s);
    assert_eq!(s.file_cmd, Some(FileCmd::SaveAs));
    assert!(shortcut("Show Library").is_some() && shortcut("Bounce").is_none());

    for (label, cmd) in [
        ("Save A Copy As…", FileCmd::SaveCopy),
        ("Revert to Saved", FileCmd::Revert),
    ] {
        assert!(all_entries().contains(&label), "{label} is in the menus");
        apply(label, &mut Project::demo(), &mut s);
        assert_eq!(s.file_cmd.take(), Some(cmd));
    }
}

#[test]
fn every_enabled_entry_does_something() {
    // An entry that is enabled must be handled by `apply` (or open a file command):
    // a click must never silently do nothing.
    let (p, mut s) = (Project::demo(), crate::ViewState::new());
    s.can_undo = true;
    s.can_redo = true;
    s.tracks.select_only(0, 0);
    for label in all_entries() {
        if !enabled(label, &p, &s) {
            continue;
        }
        let (mut p2, mut s2) = (Project::demo(), crate::ViewState::new());
        s2.tracks.select_only(0, 0);
        let before = state(&p2, &s2);
        apply(label, &mut p2, &mut s2);
        // These two may already be where they would take you.
        // These may already be where they would take you.
        let may_stay = [
            "Go to Next Region",
            "Actual Interface Size",
            "English (Default)",
            // Nothing else of the kind may be there to add.
            "Select Similar Regions",
            "Select Equal Regions",
            "Select Same Colored Regions",
        ]
        .contains(&label);
        assert!(
            before != state(&p2, &s2) || may_stay,
            "{label} is enabled but does nothing"
        );
    }
    // And unimplemented ones are greyed, like the ones from the GitHub report.
    for label in ["Export", "Stem Splitter…"] {
        assert!(!enabled(label, &p, &s), "{label}");
    }
}

#[test]
fn track_new_adds_an_instrument_track() {
    let (mut p, mut s) = (Project::demo(), crate::ViewState::new());
    let n = p.tracks.len();
    apply("New", &mut p, &mut s);
    assert_eq!(p.tracks.len(), n + 1);
    assert_eq!(p.tracks[n].kind, TrackKind::Instrument);
}

#[test]
fn undo_entries_follow_the_history_and_queue_their_command() {
    let (p, mut s) = (Project::demo(), crate::ViewState::new());
    assert!(!enabled("Undo", &p, &s) && !enabled("Redo", &p, &s));
    s.can_undo = true;
    assert!(enabled("Undo", &p, &s) && enabled("Delete Undo History", &p, &s));
    apply("Undo", &mut Project::demo(), &mut s);
    assert_eq!(s.undo_cmd, Some(UndoCmd::Undo));
}

#[test]
fn region_navigation_jumps_between_region_starts() {
    let (mut p, mut s) = (Project::demo(), crate::ViewState::new());
    p.position_beats = 0.0;
    apply("Go to End", &mut p, &mut s);
    assert_eq!(
        p.position_beats,
        12.0 * 4.0,
        "the demo's regions end at bar 13"
    );
    apply("Go to Previous Region", &mut p, &mut s);
    assert_eq!(p.position_beats, 0.0);
}

#[test]
fn space_designer_entries_open_its_window_and_the_mastering_presets_set_it() {
    use prowave_engine::{sd, FxKind};
    let (mut p, mut s) = (Project::demo(), crate::ViewState::new());
    p.selected_track = 1;
    assert!(enabled("Show", &p, &s));
    let before_inserts = p.tracks[1].inserts.len();
    apply("Show", &mut p, &mut s);
    let slot = p.tracks[1]
        .inserts
        .iter()
        .position(|i| i.kind == FxKind::Reverb);
    assert!(
        slot.is_some(),
        "Show adds a Space Designer when there is none"
    );
    assert_eq!(s.mixer.fx_window, slot.map(|k| (1, k)));
    // A mastering preset goes on Stereo Out and sets the whole effect: a quiet wet level,
    // the dry sound at 0 dB.
    for (i, label) in crate::space_designer_ui::MASTERING_PRESETS
        .iter()
        .enumerate()
    {
        assert!(enabled(label, &p, &s));
        apply(label, &mut p, &mut s);
        assert_eq!(p.master_inserts.len(), 1, "one Space Designer, reused");
        assert_eq!(s.mixer.fx_window, Some((crate::mixer::MASTER_STRIP, 0)));
        let params = p.master_inserts[0].params;
        assert_eq!(params, crate::space_designer_ui::mastering_preset(i));
        assert!(
            params[sd::WET] <= -18.0 && params[sd::DRY] == 0.0,
            "{label}"
        );
    }
    assert_eq!(
        p.tracks[1].inserts.len(),
        before_inserts + 1,
        "tracks are left alone"
    );
}

#[test]
fn new_aux_track_adds_an_aux_track() {
    let (mut p, mut s) = (Project::demo(), crate::ViewState::new());
    assert!(TRACK.contains(&"New Aux Track"));
    let n = p.tracks.len();
    apply("New Aux Track", &mut p, &mut s);
    assert_eq!(p.tracks.len(), n + 1);
    assert_eq!(p.tracks[n].kind, TrackKind::Aux);
    assert_eq!(p.selected_track, n);
}

#[test]
fn create_track_stack_needs_two_tracks_and_opens_the_dialog() {
    let (mut p, mut s) = (Project::demo(), crate::ViewState::new());
    assert!(TRACK.contains(&"Create Track Stack…") && TRACK.contains(&"Release Track Stack"));
    p.selected_track = 2;
    s.tracks.select_only(2, 0);
    assert!(
        !enabled("Create Track Stack…", &p, &s),
        "one track is not enough"
    );
    s.tracks.click_track(&mut p, 3, false, true);
    assert!(enabled("Create Track Stack…", &p, &s));
    apply("Create Track Stack…", &mut p, &mut s);
    assert!(s.stack_dialog.open, "the dialog asks which kind to make");
    // The dialog's Create makes the stack from the tracks (Folder Stack by default).
    let n = p.tracks.len();
    let picked = s.tracks.selected_tracks(&p);
    assert!(p.create_track_stack(&picked, false).is_some());
    assert_eq!(p.tracks.len(), n + 1);
    assert_eq!(p.tracks[2].kind, TrackKind::Folder);
    assert_eq!((p.tracks[3].indent, p.tracks[4].indent), (1, 1));
    apply("Release Track Stack", &mut p, &mut s);
    assert_eq!(p.tracks.len(), n);
    assert!(p
        .tracks
        .iter()
        .all(|t| t.indent == 0 && t.kind != TrackKind::Folder));
}

#[test]
fn recent_projects_are_listed_with_their_folder() {
    let label = recent_label(std::path::Path::new("/home/me/Music/Night Drive.prowave"));
    assert_eq!(label, "Night Drive  (Music)");
    assert_eq!(recent_label(std::path::Path::new("Solo.prowave")), "Solo");
}

#[test]
fn the_file_menu_follows_logic_with_submenus() {
    for title in ["Revert to", "Import", "Export", "Bounce", "Share"] {
        assert!(FILE.contains(&title), "{title}");
        assert!(submenu(title).is_some(), "{title} opens a submenu");
    }
    // Every submenu is reachable from a menu.
    for (title, _) in SUBMENUS {
        assert!(
            MENUS.iter().any(|(_, items)| items.contains(title)),
            "{title}"
        );
    }
    // Revert to > Revert to Saved is enabled, so its submenu opens.
    let (p, s) = (Project::demo(), crate::ViewState::new());
    assert!(submenu("Revert to")
        .unwrap()
        .iter()
        .any(|c| enabled(c, &p, &s)));
}

#[test]
fn markers_are_created_at_the_nearest_bar_and_navigated() {
    let (mut p, mut s) = (Project::empty(), crate::ViewState::new());
    assert!(!enabled("Go to Next Marker", &p, &s));
    p.position_beats = 5.0;
    apply("Create Marker", &mut p, &mut s);
    assert_eq!(p.markers[0].beat, 4.0, "bar 2 in 4/4");
    assert!(s.tracks.show_markers, "the Marker track opens to show it");
    p.position_beats = 15.0;
    apply("Create Marker", &mut p, &mut s);
    p.position_beats = 0.0;
    apply("Go to Next Marker", &mut p, &mut s);
    apply("Go to Next Marker", &mut p, &mut s);
    assert_eq!(p.position_beats, 16.0);
    apply("Go to Previous Marker", &mut p, &mut s);
    assert_eq!(p.position_beats, 4.0);
    apply("Delete Marker", &mut p, &mut s);
    assert_eq!(p.markers.len(), 1);
    assert_eq!(p.markers[0].beat, 16.0);
}

#[test]
fn help_language_lists_every_language_by_its_own_name() {
    let all: Vec<&str> = Lang::ALL.iter().map(|l| l.native_name()).collect();
    assert_eq!(LANGUAGE, all.as_slice());
    assert!(HELP.contains(&"Language") && submenu("Language").is_some());

    let (mut p, mut s) = (Project::demo(), crate::ViewState::new());
    assert!(
        checked("English (Default)", &p, &s),
        "English until another is picked"
    );
    apply("Deutsch", &mut p, &mut s);
    assert_eq!(i18n::current(), Lang::De);
    assert_eq!(i18n::chosen(), Some(Lang::De), "saved for the next start");
    assert!(checked("Deutsch", &p, &s) && !checked("English (Default)", &p, &s));
    assert_eq!(tr("Language"), "Sprache", "the menus switch at once");
    apply("English (Default)", &mut p, &mut s);
    assert!(checked("English (Default)", &p, &s));
}

#[test]
fn every_checkable_entry_is_in_a_menu() {
    for label in crate::menus::CHECKABLE {
        assert!(
            crate::menus::MENUS
                .iter()
                .any(|(_, items)| items.contains(label)),
            "{label}"
        );
    }
}
