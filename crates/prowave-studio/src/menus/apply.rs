//! What picking a menu entry does.
use super::*;

/// Track numbers shifted, so a remembered region or note selection may point at another track.
pub(super) fn forget_region_selection(s: &mut crate::ViewState) {
    s.tracks.clear_selection();
    s.piano.selected.clear();
}

/// Runs a menu entry (File entries are queued in `ViewState::file_cmd` for the interface).
pub fn apply(label: &str, p: &mut Project, s: &mut crate::ViewState) {
    if let Some(f) = menu_features::of(label) {
        (f.apply)(label, p, s);
        return;
    }
    if let Some(lang) = Lang::from_native_name(label) {
        i18n::choose(lang);
        return;
    }
    if crate::note_select::menu(label, s) {
        return;
    }
    match label {
        _ if SettingsTab::from_menu(label).is_some() => {
            s.settings_tab = SettingsTab::from_menu(label)
        }
        "Rename Track"
        | "Assign Track Color…"
        | "Assign Track Icon…"
        | "Configure Track Header…" => {
            s.track_dialog = track_dialogs::open_for(label, p);
        }
        "Show Master Track" => p.show_master_track = !p.show_master_track,
        "Edit Groups…" => s.show_groups = true,
        // Window > Show Musical Typing (Cmd+K): the computer keyboard plays the selected
        // instrument; closing it lets go of every key.
        "Show Musical Typing" => {
            s.typing.open = !s.typing.open;
            if !s.typing.open {
                s.typing.release_all();
            }
        }
        "Plugin Manager" => s.show_plugin_manager = true,
        "Tidegauge" => crate::tidegauge_ui::toggle(&mut s.tidegauge),
        "Chartroom" => crate::chartroom::toggle(&mut s.chartroom),
        "Skimmer" => crate::skimmer_ui::toggle(&mut s.skimmer),
        // The ports are listed again whenever the window is opened.
        "Capstone…" => crate::capstone_ui::toggle(s),
        "Onyx Drum Vault" => s.shelf.open = !s.shelf.open,
        "Ripplegrid" => crate::ripplegrid::toggle(s),
        "Lantern" => {
            s.lantern.open = true;
            s.lantern.refresh_ports();
        }
        "Select All" => s.tracks.select_all(p),
        "Show Colors" => s.show_colors = !s.show_colors,
        "Color Regions by Track Color" => crate::tinge::color_by_track(p, s),
        "Join" => crate::region_edit::join_selected(p, &mut s.tracks),
        "Show Mixer" => {
            s.show_mixer = !(s.show_mixer && s.bottom == Bottom::Mixer);
            s.bottom = Bottom::Mixer;
        }
        "Show Library" => s.show_library = !s.show_library,
        "Show Inspector" => s.show_inspector = !s.show_inspector,
        "Show List Editors" => s.show_lists = !s.show_lists,
        "Show Quick Help" | "Quick Help" => s.show_quick_help = !s.show_quick_help,

        "Logic-style Key Commands…" => s.key_commands.open = !s.key_commands.open,

        "Allow Control by Other Programs" => {
            s.control_on = !s.control_on;
            crate::semaphore::remember(s.control_on);
        }

        "Show Flex Editor" => crate::crest::toggle(p, s),
        "Show Toolbar" => s.show_toolbar = !s.show_toolbar,
        "Show Project Notes" => s.show_notes = !s.show_notes,
        "Show Media Browser" => s.browser.toggle(crate::file_browser::Tab::Files),
        "Capture Recording" => s.capture_cmd = true,
        "Check for Updates…" => s.update_check = true,
        "Check for Updates Automatically" => {
            s.update_auto = !s.update_auto;
            crate::updater::set_auto_enabled(s.update_auto);
        }
        "Show Tempo Track" => s.tracks.show_tempo = !s.tracks.show_tempo,
        "Show Marker Track" => s.tracks.show_markers = !s.tracks.show_markers,
        "Show Signature Track" => s.tracks.show_signatures = !s.tracks.show_signatures,
        // Logic: Create Marker puts it at the playhead, rounded to the nearest bar.
        "Create Marker" => {
            let bar = p.beats_to_bar(p.position_beats).round();
            p.add_marker(p.bar_to_beats(bar));
            s.tracks.show_markers = true;
        }
        "Delete Marker" => {
            if let Some(i) = p.marker_at(p.position_beats) {
                p.markers.remove(i);
            }
        }
        "Go to Next Marker" => {
            if let Some(b) = p.next_marker(p.position_beats) {
                p.position_beats = b;
            }
        }
        "Go to Previous Marker" => {
            if let Some(b) = p.previous_marker(p.position_beats) {
                p.position_beats = b;
            }
        }
        // Logic's Window > Open Piano Roll, where the interface has floating windows.
        "Piano Roll" if s.piano_windows => s.editors.piano = !s.editors.piano,
        "Show Piano Roll" | "Piano Roll" => {
            s.bottom = if s.bottom == Bottom::PianoRoll {
                Bottom::Mixer
            } else {
                Bottom::PianoRoll
            }
        }
        "New from Template…" => s.chooser = Some(crate::start_screen::Chooser::templates()),
        // Track > New: a software instrument track, as the + button above the tracks adds.
        "New" => {
            p.add_track(TrackKind::Instrument);
        }
        "New VCA Track" => {
            p.add_track(TrackKind::Vca);
        }
        "New External MIDI Track" => {
            p.add_track(TrackKind::ExternalMidi);
        }
        "MIDI FX…" => s.show_midi_fx = !s.show_midi_fx,
        // Mix > Space Designer > Show: the window of the selected track's Space Designer.
        "Show" => {
            let ti = p.selected_track;
            if let Some(t) = p.tracks.get_mut(ti) {
                show_space_designer(&mut t.inserts, s, ti, None);
            }
        }
        // The mastering presets: a Space Designer on Stereo Out, set to the preset.
        "Mastering Glue - Small Room" | "Mastering Plate - Vocal Sheen" | "Mastering Wide Hall" => {
            let preset = crate::space_designer_ui::MASTERING_PRESETS
                .iter()
                .position(|n| *n == label);
            show_space_designer(&mut p.master_inserts, s, crate::mixer::MASTER_STRIP, preset);
        }
        "MIDI File…" => s.midi_cmd = Some(crate::midi_file::MidiCmd::Import),
        "Audio File…" => s.import_audio_cmd = true,
        "Paint Image to Audio…" => s.inkwave.pick = true,
        "MusicXML Score…" => s.import_cmd = Some(crate::score_import::ImportCmd::MusicXml),
        "Guitar Pro…" => s.import_cmd = Some(crate::score_import::ImportCmd::GuitarPro),
        "Hydrogen Song…" => s.import_cmd = Some(crate::score_import::ImportCmd::Hydrogen),
        "REX Loop…" => s.import_cmd = Some(crate::score_import::ImportCmd::Rex),
        "LogicX Project (Preview)…" => {
            s.import_cmd = Some(crate::score_import::ImportCmd::LogicX)
        }
        "Other Projects…" => s.open_band_cmd = true,
        "Selection as MIDI File…" => s.midi_cmd = Some(crate::midi_file::MidiCmd::Export),
        "Score as MusicXML…" => s.export_xml_cmd = true,
        "Record Toggle" => p.recording = !p.recording,
        "Record Enable" => {
            if let Some(t) = p.tracks.get_mut(p.selected_track) {
                t.rec = !t.rec;
            }
        }
        "Record Project Settings" => s.settings_tab = Some(SettingsTab::Recording),
        "Show in File Manager" => s.reveal_cmd = true,
        "New Pattern Region" | "New Drummer Region" => {
            // On the selected track, at the bar the playhead is in.
            let bar = p.beats_to_bar(p.position_beats).floor() as f32 + 1.0;
            let track = p.selected_track;
            if let Some(ri) = p.add_generated_region(track, label == "New Drummer Region", bar) {
                s.tracks.select_only(track, ri);
            }
        }
        "New Aux Track" => {
            p.add_track(TrackKind::Aux);
        }
        "Undo" => s.undo_cmd = Some(UndoCmd::Undo),
        "Show Automation" => s.mixer.auto_editor.track = Some(p.selected_track),
        "Delete Automation" => {
            if let Some(t) = p.tracks.get_mut(p.selected_track) {
                let shown = t.auto.shown;
                t.auto.lane_mut(shown).clear();
                t.auto.prune();
            }
        }
        "Record / Record Repeat" => {
            // Record Repeat starts again where the cycle starts.
            if p.cycle {
                p.position_beats = p.cycle_start;
            }
            p.recording = true;
        }
        "Undo History…" => s.show_undo_history = true,
        "Redo" => s.undo_cmd = Some(UndoCmd::Redo),
        "Delete Undo History" => s.undo_cmd = Some(UndoCmd::Clear),
        "Delete" if s.tracks.marquee.active().is_some() => {
            crate::waterline::delete(p, &mut s.tracks);
        }
        "Delete" => crate::tracks_area::delete_selected(p, &mut s.tracks),
        "Copy" if s.tracks.marquee.active().is_some() => {
            crate::waterline::copy(p, &s.tracks, &mut s.region_clip);
        }
        "Copy" => {
            crate::region_edit::copy_selected(p, &s.tracks, &mut s.region_clip);
        }
        "Cut" if s.tracks.marquee.active().is_some() => {
            crate::waterline::cut(p, &mut s.tracks, &mut s.region_clip);
        }
        "Cut" => crate::region_edit::cut_selected(p, &mut s.tracks, &mut s.region_clip),
        "Paste" => crate::region_edit::paste_at_playhead(p, &mut s.tracks, &s.region_clip),
        "Paste Replace" => crate::region_edit::paste_replace(p, &mut s.tracks, &s.region_clip),
        "Split at Playhead" if s.tracks.marquee.active().is_some() => {
            crate::waterline::split(p, &mut s.tracks);
        }
        "Split at Playhead" => crate::region_edit::split_at_playhead(p, &mut s.tracks),
        "Shuffle Left within Selection" => crate::undertow::shuffle_selected(p, &s.tracks, false),
        "Shuffle Right within Selection" => crate::undertow::shuffle_selected(p, &s.tracks, true),
        "Deselect All" => s.tracks.clear_selection(),
        "Go to End" => {
            p.position_beats = p
                .tracks
                .iter()
                .flat_map(|t| t.regions.iter())
                .map(|r| p.region_end_beats(r))
                .fold(0.0, f64::max);
        }
        "Move Locators Forward by Cycle Length" => crate::whirlpool::move_by_length(p, true),
        "Move Locators Backward by Cycle Length" => crate::whirlpool::move_by_length(p, false),
        "Go to Left Locator" => p.position_beats = p.cycle_start,
        "Go to Right Locator" => p.position_beats = p.cycle_end,
        "Go to Next Region" => {
            let at = p.position_beats + 1e-6;
            if let Some(b) = region_starts(p).into_iter().find(|b| *b > at) {
                p.position_beats = b;
            }
        }
        "Go to Previous Region" => {
            let at = p.position_beats - 1e-6;
            if let Some(b) = region_starts(p).into_iter().rev().find(|b| *b < at) {
                p.position_beats = b;
            }
        }
        "Zoom In" => s.tracks.bar_w = (s.tracks.bar_w * 1.25).min(600.0),
        "Zoom Out" => s.tracks.bar_w = (s.tracks.bar_w / 1.25).max(6.0),
        "Zoom to Fit" => {
            let w = s.tracks.lanes_w;
            crate::tracks_area::zoom_to_fit(p, &mut s.tracks, w);
        }
        // Track > Create Track Stack…: the dialog asks which kind, for the selected tracks.
        "Create Track Stack…" => s.stack_dialog.open(),
        "Bigger Interface" | "Smaller Interface" | "Actual Interface Size" => {
            let dir = match label {
                "Bigger Interface" => 1,
                "Smaller Interface" => -1,
                _ => 0,
            };
            s.ui_scale = crate::ui_scale::step(s.ui_scale, dir);
            crate::ui_scale::save(s.ui_scale);
        }
        "Delete Track" => {
            if p.delete_track(p.selected_track) {
                forget_region_selection(s);
            }
        }
        "Release Track Stack" => {
            if p.release_track_stack(p.selected_track) {
                forget_region_selection(s);
            }
        }
        "Go to Beginning" => p.position_beats = 0.0,
        "Record" => p.recording = !p.recording,
        _ => {
            if let Some(cmd) = FileCmd::from_menu(label) {
                s.file_cmd = Some(cmd);
            }
        }
    }
}
