use super::*;
use crate::mixer::edit::silenced_by_solo;
use crate::waker::Waker;
use crate::ViewState;

use super::display_amp;

use crate::i18n::{tr_in, Lang};

#[test]
fn volume_slider_round_trips_and_puts_unity_two_thirds_up() {
    assert_eq!(db_to_slider(0.0), SLIDER_UNITY);
    assert_eq!(db_to_slider(-60.0), 0.0);
    assert_eq!(db_to_slider(6.0), 1.0);
    for db in [-60.0, -30.0, -12.5, -0.1, 0.0, 2.0, 6.0] {
        assert!((slider_to_db(db_to_slider(db)) - db).abs() < 1e-3, "{db}");
    }
}

#[test]
fn the_toolbar_drops_its_least_used_items_first_when_narrow() {
    const SNAP_W: f32 = 204.0;
    const DRAG_W: f32 = 160.0;
    const TOOLS_W: f32 = 92.0;
    const WAVE_W: f32 = 62.0;
    let fit = |free| fit_toolbar(free, [SNAP_W, DRAG_W, TOOLS_W, WAVE_W]);
    let all = SNAP_W + DRAG_W + TOOLS_W + WAVE_W;
    let f = fit(all);
    assert!(f.snap && f.drag && f.tools && f.wave);
    let f = fit(all - 1.0);
    assert!(
        f.snap && f.drag && f.tools && !f.wave,
        "waveform buttons go first"
    );
    let f = fit(SNAP_W + DRAG_W);
    assert!(f.snap && f.drag && !f.tools && !f.wave);
    let f = fit(SNAP_W);
    assert!(f.snap && !f.drag);
    assert_eq!(
        fit(-50.0),
        ToolbarFit {
            snap: false,
            drag: false,
            tools: false,
            wave: false
        }
    );
}

#[test]
fn fake_waveforms_are_tied_to_the_region_not_the_screen() {
    // Same place in the region, same height, however the view is scrolled.
    assert_eq!(fake_level(7, 3.25), fake_level(7, 3.25));
    let levels: Vec<f32> = (0..64).map(|k| fake_level(7, k as f32 / 16.0)).collect();
    assert!(levels.iter().all(|l| (0.0..=1.0).contains(l)));
    assert!(
        levels.windows(2).any(|w| w[0] != w[1]),
        "the waveform varies"
    );
    assert_ne!(
        fake_level(5, 1.0),
        fake_level(6, 1.0),
        "each track has its own"
    );
}

#[test]
fn rows_follow_each_tracks_height() {
    let mut p = Project::demo();
    p.tracks.truncate(3);
    p.tracks[1].height = 2.0;
    p.tracks[2].height = 0.5;
    let rows = row_layout(&p, 56.0);
    assert_eq!(rows, vec![(0.0, 56.0), (56.0, 112.0), (168.0, 28.0)]);
    assert_eq!(row_at(&rows, 0.0), Some(0));
    assert_eq!(row_at(&rows, 167.9), Some(1));
    assert_eq!(row_at(&rows, 168.0), Some(2));
    assert_eq!(row_at(&rows, 196.0), None);
    assert_eq!(row_at(&rows, -1.0), None);
}

#[test]
fn the_tracks_of_a_folded_folder_take_no_room() {
    let mut p = Project::demo();
    p.tracks.truncate(4);
    let folder = p.create_track_stack(&[1], false); // wraps track 1: [t0, F, t1, t2, t3]
    assert_eq!(folder, Some(1));
    let open = row_layout(&p, 56.0);
    assert_eq!(open.len(), 5);
    assert!(open.iter().all(|&(_, h)| h == 56.0));

    p.tracks[1].folded = true;
    let folded = row_layout(&p, 56.0);
    assert_eq!(folded[2].1, 0.0, "the wrapped track is hidden");
    assert_eq!(
        folded[3],
        (112.0, 56.0),
        "the next track moves up under the folder"
    );
    assert_eq!(row_at(&folded, 100.0), Some(1));
    assert_eq!(row_at(&folded, 112.0), Some(3), "hidden rows are never hit");
}

#[test]
fn dragging_the_playhead_follows_the_pointer_and_stops_at_the_start() {
    // Lanes start at x = 100, scrolled by 50 px, 20 px per beat.
    assert_eq!(playhead_beat(150.0, 100.0, 50.0, 20.0), 5.0);
    assert_eq!(playhead_beat(100.0, 100.0, 0.0, 20.0), 0.0);
    // Dragged left of the lanes: pinned to the beginning of the song.
    assert_eq!(playhead_beat(20.0, 100.0, 0.0, 20.0), 0.0);
}

#[test]
fn solo_silences_every_other_track_until_released() {
    let mut p = Project::demo();
    assert!((0..p.tracks.len()).all(|i| !silenced_by_solo(&p, i)));
    p.tracks[2].solo = true;
    assert!(!silenced_by_solo(&p, 2));
    assert!((0..p.tracks.len())
        .filter(|&i| i != 2)
        .all(|i| silenced_by_solo(&p, i)));
    // Soloing a second track adds it to what plays.
    p.tracks[4].solo = true;
    assert!(!silenced_by_solo(&p, 4) && silenced_by_solo(&p, 0));
    p.tracks[2].solo = false;
    p.tracks[4].solo = false;
    assert!((0..p.tracks.len()).all(|i| !silenced_by_solo(&p, i)));
}

#[test]
fn beat_snap_follows_the_signature_beat() {
    // 4/4: a beat is a quarter note, as before.
    assert_eq!(snap_step(Snap::Beat, 20.0, 4.0, 1.0), 1.0);
    assert_eq!(snap_step(Snap::Smart, 20.0, 4.0, 1.0), 1.0);
    assert_eq!(snap_step(Snap::Bar, 20.0, 4.0, 1.0), 4.0);
    // 6/8: a beat is an eighth (0.5 quarter notes), a bar 3 quarter notes.
    assert_eq!(snap_step(Snap::Beat, 20.0, 3.0, 0.5), 0.5);
    assert_eq!(snap_step(Snap::Bar, 20.0, 3.0, 0.5), 3.0);
    // Smart snaps to eighths once an eighth is at least 12 px wide, else to bars.
    assert_eq!(snap_step(Snap::Smart, 24.0, 3.0, 0.5), 0.5);
    assert_eq!(snap_step(Snap::Smart, 20.0, 3.0, 0.5), 3.0);
    // Divisions are 16th notes in any signature.
    assert_eq!(snap_step(Snap::Division, 20.0, 3.0, 0.5), 0.25);
    assert_eq!(snap_step(Snap::Smart, 60.0, 3.0, 0.5), 0.25);
}

fn write_square_wav(path: &std::path::Path, amp: f32) {
    let n = 22_050u32;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + n * 2).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&44_100u32.to_le_bytes());
    b.extend_from_slice(&88_200u32.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(n * 2).to_le_bytes());
    for i in 0..n {
        let s = if (i / 50) % 2 == 0 { amp } else { -amp };
        b.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

fn wait_for_normalize(p: &mut Project, s: &mut ViewState) {
    let waker = Waker::default();
    let began = std::time::Instant::now();
    while !s.tracks.normalize_jobs.is_empty() {
        assert!(began.elapsed().as_secs() < 10, "the scan never finished");
        poll_normalize(&waker, p, s);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn project_with_wav(amp: f32) -> (Project, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("take.wav");
    write_square_wav(&wav, amp);
    let mut p = Project::empty();
    crate::import::import_audio(&mut p, &wav, &Waker::default()).unwrap();
    (p, dir)
}

#[test]
fn normalize_reads_the_file_in_the_background_and_sets_the_gain() {
    let (mut p, _dir) = project_with_wav(0.25);
    let (t, mut s) = (p.tracks.len() - 1, ViewState::new());
    start_normalize(&p, &mut s, t, 0);
    assert_eq!(s.tracks.normalize_jobs.len(), 1);
    assert_eq!(s.status.as_deref(), Some("Normalizing…"));
    start_normalize(&p, &mut s, t, 0);
    assert_eq!(s.tracks.normalize_jobs.len(), 1, "one scan per region");
    wait_for_normalize(&mut p, &mut s);
    // A peak of 0.25 needs +12.04 dB to reach full scale.
    let gain = p.tracks[t].regions[0].params.gain_db;
    assert!((gain - 12.04).abs() < 0.05, "gain {gain}");
    assert_eq!(s.status, None, "the message goes away when it is done");
}

#[test]
fn normalize_reports_silence_and_regions_without_audio() {
    let (mut p, _dir) = project_with_wav(0.0);
    let (t, mut s) = (p.tracks.len() - 1, ViewState::new());
    start_normalize(&p, &mut s, t, 0);
    wait_for_normalize(&mut p, &mut s);
    assert_eq!(p.tracks[t].regions[0].params.gain_db, 0.0);
    assert_eq!(s.status.as_deref(), Some("Normalize: the region is silent"));
    // A MIDI region has nothing to scan.
    let mut s = ViewState::new();
    start_normalize(&Project::demo(), &mut s, 0, 0);
    assert!(s.tracks.normalize_jobs.is_empty());
    assert_eq!(
        s.status.as_deref(),
        Some("Normalize: this region has no recorded audio")
    );
}

#[test]
fn a_scan_for_a_region_that_has_gone_changes_nothing() {
    let (mut p, _dir) = project_with_wav(0.25);
    let (t, mut s) = (p.tracks.len() - 1, ViewState::new());
    start_normalize(&p, &mut s, t, 0);
    // The user deletes the region while the file is being read.
    p.tracks[t].regions.clear();
    wait_for_normalize(&mut p, &mut s);
    assert!(p.tracks[t].regions.is_empty());
    assert_eq!(s.status, None);
}

#[test]
fn the_tool_menu_lists_the_tools_in_logics_order() {
    assert_eq!(TrackTool::MENU[0].name(), "Pointer Tool");
    assert_eq!(TrackTool::MENU[1], TrackTool::Pencil);
    assert_eq!(TrackTool::MENU[9], TrackTool::Fade);
    assert_eq!(TrackTool::MENU[12], TrackTool::Marquee);
}

#[test]
fn reverse_region_tells_the_engine_to_rebuild_the_song() {
    let (mut p, _dir) = project_with_wav(0.5);
    let mut s = ViewState::new();
    let (ti, ri) = p
        .tracks
        .iter()
        .enumerate()
        .find_map(|(ti, t)| {
            t.regions
                .iter()
                .position(|r| r.audio.is_some())
                .map(|ri| (ti, ri))
        })
        .expect("the imported audio region");
    let rev = p.song_rev;
    apply_ctx(CtxAction::ToggleReverse(ti, ri), &mut p, &mut s, 1000.0);
    assert!(p.tracks[ti].regions[ri].params.reverse);
    assert_ne!(p.song_rev, rev, "the engine must hear the reversed clip");
    apply_ctx(CtxAction::ToggleReverse(ti, ri), &mut p, &mut s, 1000.0);
    assert!(
        !p.tracks[ti].regions[ri].params.reverse,
        "a second pick turns it off"
    );
}

#[test]
fn the_fade_tool_measures_from_the_edge_in_sixteenths() {
    // A region from beat 8, 4 beats long.
    assert_eq!(fade_for_drag(9.0, 8.0, 4.0, true), 1.0);
    assert_eq!(
        fade_for_drag(9.1, 8.0, 4.0, true),
        1.0,
        "snaps to 1/16 notes"
    );
    assert_eq!(fade_for_drag(9.2, 8.0, 4.0, true), 1.25);
    assert_eq!(fade_for_drag(11.0, 8.0, 4.0, false), 1.0, "from the end");
    assert_eq!(
        fade_for_drag(7.0, 8.0, 4.0, true),
        0.0,
        "not before the start"
    );
    assert_eq!(
        fade_for_drag(13.0, 8.0, 4.0, false),
        0.0,
        "not past the end"
    );
    assert_eq!(
        fade_for_drag(30.0, 8.0, 4.0, true),
        4.0,
        "not longer than the region"
    );
    assert_eq!(fade_for_drag(-5.0, 8.0, 4.0, false), 4.0);
}

#[test]
fn shift_click_adds_and_takes_out_and_the_primary_is_always_selected() {
    let mut v = TracksView::default();
    v.toggle(0, 0);
    assert_eq!(v.selected, Some((0, 0)), "the first one is primary");
    v.toggle(1, 2);
    v.toggle(0, 1);
    assert_eq!(v.selection(), vec![(0, 0), (0, 1), (1, 2)]);
    // Taking the primary out makes the most recent one primary.
    v.toggle(0, 0);
    assert_eq!(v.selected, Some((0, 1)));
    assert_eq!(v.selection(), vec![(0, 1), (1, 2)]);
    v.toggle(0, 1);
    v.toggle(1, 2);
    assert_eq!(v.selected, None);
    assert!(v.selection().is_empty());
}

#[test]
fn a_click_inside_a_selection_makes_that_region_primary_and_keeps_the_rest() {
    let mut v = TracksView::default();
    v.select_many(&[(0, 0), (0, 1), (1, 0)]);
    v.make_primary(1, 0);
    assert_eq!(v.selected, Some((1, 0)));
    assert_eq!(v.selection(), vec![(0, 0), (0, 1), (1, 0)]);
    // A region that is not selected is ignored here (the caller selects it alone instead).
    v.make_primary(5, 5);
    assert_eq!(v.selected, Some((1, 0)));
}

#[test]
fn select_many_keeps_the_first_as_primary_and_drops_repeats() {
    let mut v = TracksView::default();
    v.select_many(&[(2, 1), (0, 0), (2, 1)]);
    assert_eq!(v.selected, Some((2, 1)));
    assert_eq!(v.extra, vec![(0, 0)]);
    v.select_many(&[]);
    assert!(v.selected.is_none() && v.extra.is_empty());
}

#[test]
fn select_all_selects_every_region_of_every_track() {
    let mut p = Project::demo();
    let count: usize = p.tracks.iter().map(|t| t.regions.len()).sum();
    let mut v = TracksView::default();
    v.select_all(&p);
    assert_eq!(v.selection().len(), count);
    assert!(count > 1, "the demo project has several regions");
    // An empty project selects nothing.
    p.tracks.iter_mut().for_each(|t| t.regions.clear());
    v.select_all(&p);
    assert!(v.selected.is_none());
}

#[test]
fn prune_forgets_regions_that_are_gone() {
    let mut p = Project::demo();
    let mut v = TracksView::default();
    v.select_many(&[(0, 0), (1, 0), (99, 0)]);
    v.prune(&p);
    assert_eq!(
        v.selection(),
        vec![(0, 0), (1, 0)],
        "track 99 does not exist"
    );
    // The primary one goes: another selected region takes its place.
    p.tracks[0].regions.clear();
    v.prune(&p);
    assert_eq!(v.selected, Some((1, 0)));
    assert!(v.extra.is_empty());
}

#[test]
fn a_selected_region_is_drawn_as_selected() {
    let mut v = TracksView::default();
    v.select_many(&[(0, 1), (2, 0)]);
    assert!(v.is_selected(0, 1) && v.is_selected(2, 0));
    assert!(!v.is_selected(0, 0));
}

fn four() -> crate::model::Project {
    let mut p = crate::model::Project::empty();
    p.tracks = ["a", "b", "c", "d"]
        .iter()
        .map(|n| crate::model::Track::new(*n, crate::model::TrackKind::Instrument))
        .collect();
    p
}

#[test]
fn track_selection_by_click_shift_and_command() {
    let mut p = four();
    let mut v = TracksView::default();
    v.click_track(&mut p, 1, false, false);
    assert_eq!((p.selected_track, v.selected_tracks(&p)), (1, vec![1]));
    v.click_track(&mut p, 3, true, false);
    assert_eq!(
        v.selected_tracks(&p),
        vec![1, 2, 3],
        "Shift selects the range"
    );
    v.click_track(&mut p, 2, false, true);
    assert_eq!(v.selected_tracks(&p), vec![1, 3], "Command takes one out");
    v.click_track(&mut p, 0, false, true);
    assert_eq!(v.selected_tracks(&p), vec![0, 1, 3], "Command adds one");
    v.click_track(&mut p, 0, false, false);
    assert_eq!(
        v.selected_tracks(&p),
        vec![0],
        "a plain click selects one track"
    );
}

#[test]
fn a_stack_is_made_from_the_selected_tracks_in_order() {
    let mut p = four();
    let mut v = TracksView::default();
    v.click_track(&mut p, 0, false, false);
    v.click_track(&mut p, 3, false, true);
    let picked = v.selected_tracks(&p);
    assert_eq!(picked, [0, 3]);
    p.create_track_stack(&picked, false);
    assert_eq!(
        p.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["Folder 1", "a", "d", "b", "c"]
    );
}

#[test]
fn silence_stays_flat_and_full_scale_stays_full_height() {
    assert_eq!(display_amp(0.0), 0.0);
    assert!((display_amp(1.0) - 1.0).abs() < 1e-6);
    assert!((display_amp(-1.0) + 1.0).abs() < 1e-6);
}

#[test]
fn a_quiet_recording_is_drawn_tall_enough_to_see() {
    // A microphone that peaks at 0.05 used to be 5 % of the height (a flat line).
    assert!(display_amp(0.05) > 0.25, "{}", display_amp(0.05));
    assert!(display_amp(0.2) > 0.5);
    // Still in order: louder is taller, and the curve is symmetric.
    let mut last = 0.0;
    for i in 1..=100 {
        let v = display_amp(i as f32 / 100.0);
        assert!(v > last);
        last = v;
    }
    assert_eq!(display_amp(-0.3), -display_amp(0.3));
}

#[test]
fn bad_values_draw_as_silence_and_boosted_regions_stay_finite() {
    assert_eq!(display_amp(f32::NAN), 0.0);
    assert_eq!(display_amp(f32::INFINITY), 0.0);
    assert!(display_amp(100.0).is_finite() && display_amp(100.0) > 1.0);
}

#[test]
fn the_tool_menu_lists_logics_seventeen_tools_in_its_order() {
    let names: Vec<&str> = TrackTool::MENU.iter().map(|t| t.name()).collect();
    assert_eq!(
        names,
        [
            "Pointer Tool",
            "Pencil Tool",
            "Eraser Tool",
            "Text Tool",
            "Scissors Tool",
            "Glue Tool",
            "Solo Tool",
            "Mute Tool",
            "Zoom Tool",
            "Fade Tool",
            "Automation Select Tool",
            "Automation Curve Tool",
            "Marquee Tool",
            "Flex Tool",
            "Gain Tool",
            "Slide Tool",
            "Rotate Tool",
        ]
    );
}

#[test]
fn the_french_menu_has_logics_names() {
    let french: Vec<&str> = TrackTool::MENU
        .iter()
        .map(|t| tr_in(Lang::Fr, t.name()))
        .collect();
    assert_eq!(
        french,
        [
            "Outil Pointeur",
            "Outil Crayon",
            "Outil Gomme",
            "Outil Texte",
            "Outil Ciseaux",
            "Outil Relier",
            "Outil Solo",
            "Outil Mute",
            "Outil Zoom",
            "Outil Fondu",
            "Outil Sélection d’automation",
            "Outil Courbe d’automation",
            "Outil Sélecteur",
            "Outil Flex",
            "Outil Gain",
            "Outil Coulisser",
            "Outil Pivoter",
        ]
    );
}
