//! Every key command does something: each is run in a few situations, and in at least one of
//! them it has to change the project or what the interface shows. A status message alone does
//! not count.
use super::command::{commands, Action, Command};
pub use crate::model::Project;
use crate::ViewState;

mod situations;
use situations::SITUATIONS;

/// What a command can change.
fn fingerprint(p: &Project, s: &ViewState) -> String {
    let doc = serde_json::to_string(&crate::project_io::to_doc(p).0).unwrap();
    let transport = format!(
        "{:?}",
        (
            p.position_beats,
            p.playing,
            p.recording,
            p.cycle,
            p.cycle_start,
            p.cycle_end,
            p.selected_track,
            p.groups_off,
            p.live.quantize,
            (s.live.rows.len(), s.live.ops.len()),
        )
    );
    let view = &s.tracks;
    let tracks = format!(
        "{:?}{:?}",
        (
            view.selection(),
            (view.bar_w, view.row_h, view.scroll_x, view.scroll_y),
        ),
        (
            view.snap,
            &view.mooring,
            view.drag_mode,
            view.tool,
            (
                view.catch,
                view.show_tempo,
                view.show_markers,
                view.show_signatures
            ),
            view.marquee.range,
        )
    );
    let windows = format!(
        "{:?}",
        (
            (s.show_mixer, s.show_library, s.show_inspector, s.show_lists),
            (s.show_toolbar, s.show_groups, s.bottom),
            (s.editors.score, s.editors.steps, s.editors.audio),
            (
                s.mixer_window.open,
                s.browser.open,
                s.transform.open,
                s.transform.t
            ),
            (
                s.show_drum_machine,
                s.drum_pad,
                s.key_commands.memory.pad_preview
            ),
            {
                let e = &s.tracks.tempo_editor;
                (
                    &e.found.beats,
                    e.found.scale,
                    e.found.downbeat,
                    &e.view,
                    e.zoom,
                )
            },
            s.chords.shown,
            (s.arrangement.selected, s.library.focus_search),
            (s.tracks.tools.wave_factor(4.0), s.view.single_global),
            (
                s.step_lanes.open,
                s.step_lanes.selected,
                s.step_lanes.auto_define,
                s.step_lanes.describe(),
            ),
            (
                &s.key_commands.memory.snapshots,
                s.key_commands.memory.snapshot_at,
                s.tracks.scroll_y,
            ),
        )
    );
    let lists = format!(
        "{:?}",
        (
            s.lists.tab,
            s.lists.follow,
            &s.lists.selected,
            s.lists.time_positions,
            s.lists.end_positions,
            s.lists.hidden_bits(),
        )
    );
    let editors = format!(
        "{:?}",
        (
            (
                s.piano.beat_px,
                s.piano.key_h,
                &s.piano.selected,
                s.piano.key_focus
            ),
            (
                s.piano.command,
                s.piano.clipboard.len(),
                s.piano.fits_next()
            ),
            (s.score.beat_px, s.score.selected),
            (
                s.audio_editor.view,
                s.audio_editor.zoom,
                s.audio_editor.edit_transients,
                &s.audio_editor.selection,
                s.audio_editor.lock_position,
                s.browser.preview.playing(),
                (
                    &s.browser.project_audio.selected,
                    s.browser.project_audio.open,
                    s.browser.project_audio.request,
                    &s.browser.project_audio.expanded,
                ),
            ),
            (s.audio_editor.selected_note, s.steps.mode),
            (s.steps.learn, s.steps.live, s.steps.browser),
            (s.flex.busy(), s.audition.len()),
        )
    );
    let strips = format!(
        "{:?}",
        p.tracks
            .iter()
            .map(|t| {
                let takes: Vec<bool> = t
                    .regions
                    .iter()
                    .filter_map(|r| r.folder.as_ref().map(|f| f.open))
                    .collect();
                let flex: Vec<u64> = t
                    .regions
                    .iter()
                    .filter_map(|r| r.audio.as_ref()?.flex.as_ref().map(|f| f.fingerprint()))
                    .collect();
                (
                    t.mute,
                    t.solo,
                    t.rec,
                    t.monitor,
                    t.folded,
                    t.group,
                    t.auto.shown,
                    takes,
                    flex,
                )
            })
            .collect::<Vec<_>>()
    );
    let mixer = format!(
        "{:?}",
        (
            (
                s.mixer.mode,
                s.mixer.filters,
                s.mixer.wide,
                s.mixer.signal_flow,
                s.mixer.hidden
            ),
            (
                s.mixer.sends_on_faders,
                s.mixer.copied.is_some(),
                s.mixer.fx_window
            ),
            (&s.tracks.track_extra, s.tracks.tools.wave_zoom),
            (s.auto_lanes.shown, s.auto_lanes.selection.range()),
            (s.midi_panic, s.new_track.open, s.lists.clipboard.len()),
            &s.live.rows,
            &s.live.ops,
            (s.live.open, s.live.focus, s.live.wide, s.live.recording()),
            p.tracks
                .iter()
                .map(|t| {
                    t.live
                        .iter()
                        .map(|c| c.as_ref().map(|c| c.region.name.clone()))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>(),
            s.tracks.normalize_jobs.len(),
        )
    );
    format!(
        "{doc}\n{transport}\n{tracks}\n{windows}\n{lists}\n{editors}\n{strips}\n{mixer}\n{}\n{}",
        memory(s),
        instruments(s)
    )
}

/// What the instrument windows show.
fn instruments(s: &ViewState) -> String {
    let i = &s.instruments;
    let editor = &i.editor;
    format!(
        "{:?}",
        (
            (i.sampler, i.quick, i.kit),
            (editor.tab, editor.group, editor.zone),
            &i.zone_clip,
            s.piano.extras.color.label(),
            &i.error,
            i.kit_view.piece,
        )
    )
}

fn memory(s: &ViewState) -> String {
    let m = &s.key_commands.memory;
    format!(
        "{:?}",
        (
            (&m.step_input, m.nudge, m.step, &m.row, m.random),
            (m.zooms, &m.naming, &m.solos),
            (m.screenset_tens, m.copied_screenset),
        )
    )
}

fn run(c: &Command, p: &mut Project, s: &mut ViewState) -> bool {
    match c.action {
        Action::Run(f) => f(p, s),
        Action::Arg(f, n) => f(p, s, n),
        Action::Menu | Action::Editor => return false,
    }
    true
}

fn demo() -> (Project, ViewState) {
    let mut s = ViewState::new();
    s.chooser = None;
    (Project::demo(), s)
}

#[test]
fn every_key_command_does_something() {
    let mut dead = Vec::new();
    for c in commands() {
        if matches!(c.action, Action::Menu | Action::Editor) {
            continue;
        }
        let works = SITUATIONS.iter().any(|arrange| {
            let (mut p, mut s) = demo();
            arrange(&mut p, &mut s);
            let before = fingerprint(&p, &s);
            run(c, &mut p, &mut s);
            before != fingerprint(&p, &s)
        });
        if !works {
            dead.push(c.id);
        }
    }
    assert!(dead.is_empty(), "{} do nothing: {dead:?}", dead.len());
}
