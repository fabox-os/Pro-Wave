//! The Score Editor: its tab under the Tracks area, page view, its window, a long region, and
//! the Print and Page Setup sheets.

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::chords::{Chord, Quality};
use prowave_document::model::{Articulation, Note, Project, ScoreSign, SignKind, TrackKind};
use prowave_studio::editor_pane::Pane;
use prowave_studio::session::Session;
use prowave_studio::Bottom;

use super::session::over;
use crate::shell::Shell;

/// Eight bars in G major: a melody with beams, ties and accidentals over chords, with signs.
pub fn showcase() -> Project {
    let mut p = Project::empty();
    p.name = "Morning Song".into();
    p.key = "Gmaj";
    p.tracks.clear();
    let t = p.add_track(TrackKind::Instrument);
    p.tracks[t].name = "Piano".into();
    let r = p.add_midi_region(t, 0.0, 8.0).unwrap_or(0);
    let mut notes = Vec::new();
    let mut note = |start: f32, len: f32, pitch: u8| {
        notes.push(Note {
            start,
            len,
            pitch,
            vel: 90,
            ..Note::default()
        });
    };
    // The melody, bar by bar.
    for (start, len, pitch) in [
        (0.0, 1.0, 74),
        (1.0, 0.5, 71),
        (1.5, 0.5, 72),
        (2.0, 0.5, 74),
        (2.5, 0.5, 76),
        (3.0, 1.0, 78),
        (4.0, 1.5, 79),
        (5.5, 0.5, 78),
        (6.0, 0.25, 76),
        (6.25, 0.25, 74),
        (6.5, 0.25, 72),
        (6.75, 0.25, 71),
        (7.0, 2.0, 69),
        (9.0, 1.0, 73),
        (10.0, 1.0, 74),
        (11.0, 0.5, 77),
        (11.5, 0.5, 78),
        (12.0, 4.0, 79),
        (16.0, 1.0, 71),
        (17.0, 1.0, 74),
        (18.0, 2.0, 79),
        (20.0, 0.75, 76),
        (20.75, 0.25, 75),
        (21.0, 1.0, 76),
        (22.0, 2.0, 72),
        (24.0, 0.5, 71),
        (24.5, 0.5, 69),
        (25.0, 0.5, 67),
        (25.5, 0.5, 66),
        (26.0, 2.0, 67),
        (28.0, 4.0, 67),
    ] {
        note(start, len, pitch);
    }
    // The left hand: a chord or a bass line a bar.
    let bars: [&[(f32, f32, u8)]; 8] = [
        &[
            (0.0, 2.0, 43),
            (0.0, 2.0, 50),
            (2.0, 2.0, 47),
            (2.0, 2.0, 55),
        ],
        &[(0.0, 4.0, 48), (0.0, 4.0, 52)],
        &[
            (0.0, 1.0, 45),
            (1.0, 1.0, 52),
            (2.0, 1.0, 57),
            (3.0, 1.0, 55),
        ],
        &[(0.0, 2.0, 50), (2.0, 2.0, 38)],
        &[(0.0, 4.0, 43), (0.0, 4.0, 47), (0.0, 4.0, 50)],
        &[(0.0, 2.0, 48), (2.0, 2.0, 45)],
        &[
            (0.0, 0.5, 50),
            (0.5, 0.5, 54),
            (1.0, 0.5, 57),
            (1.5, 0.5, 54),
            (2.0, 2.0, 50),
        ],
        &[(0.0, 4.0, 43), (0.0, 4.0, 55), (0.0, 4.0, 59)],
    ];
    for (bar, chord) in bars.iter().enumerate() {
        for &(start, len, pitch) in chord.iter() {
            note(bar as f32 * 4.0 + start, len, pitch);
        }
    }
    notes[0].score.finger = 5;
    notes[1].score.finger = 2;
    let region = &mut p.tracks[t].regions[r];
    region.notes = notes;
    for (beat, len, kind) in [
        (0.0, 1.0, SignKind::Dynamic(4)),
        (4.0, 3.0, SignKind::Crescendo),
        (12.0, 1.0, SignKind::Dynamic(5)),
        (16.0, 2.0, SignKind::Slur),
        (20.0, 2.0, SignKind::Text("dolce".into())),
        (22.0, 1.0, SignKind::Articulation(Articulation::Accent)),
        (24.0, 3.0, SignKind::Decrescendo),
        (28.0, 4.0, SignKind::Articulation(Articulation::Fermata)),
    ] {
        region.extra.signs.push(ScoreSign { kind, beat, len });
    }
    for (bar, root, quality) in [
        (0, 7, Quality::Major),
        (1, 0, Quality::Major),
        (2, 9, Quality::Minor),
        (3, 2, Quality::Seventh),
        (4, 7, Quality::Major),
        (5, 0, Quality::Major),
        (6, 2, Quality::Major),
        (7, 7, Quality::Major),
    ] {
        p.chords.push(Chord {
            beat: f64::from(bar) * 4.0,
            len: 4.0,
            root,
            quality,
            bass: None,
        });
    }
    p.selected_track = t;
    p
}

/// The showcase with its region's Score tab open and one note chosen.
pub fn showcase_session() -> Session {
    let mut session = over(showcase());
    session.ui.tracks.selected = Some((0, 0));
    session.ui.bottom = Bottom::PianoRoll;
    session.ui.score_tab = true;
    session.ui.score.selected = Some(((0, 0), 4));
    session
}

/// The Score of one region of `count` notes over `bars` bars.
pub fn long_score(count: usize, bars: f32, page_view: bool) -> Session {
    let mut session = super::piano::song_of(count, bars, 30);
    session.project.extras.score.page_view = page_view;
    session.ui.score_tab = true;
    session
}

fn shell(session: Session, height: f32, window: &mut Window, cx: &mut App) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session, cx));
    shell.update(cx, |shell, cx| {
        shell.focus(window, cx);
        shell.set_editor_height(height, cx);
        shell.change(|_| {}, window, cx);
    });
    shell.into()
}

pub(super) fn docked(window: &mut Window, cx: &mut App) -> AnyView {
    shell(showcase_session(), 440.0, window, cx)
}

/// Page view, the pane pulled high.
pub(super) fn pages(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = showcase_session();
    session.project.extras.score.page_view = true;
    session.ui.score.selected = None;
    shell(session, 640.0, window, cx)
}

/// View > Show Score Editor with each voice on its own staff.
pub(super) fn pane(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = showcase_session();
    session.ui.bottom = Bottom::Pane(Pane::Score);
    session.ui.score.selected = None;
    session.project.extras.score.explode_polyphony = true;
    shell(session, 640.0, window, cx)
}

/// Window > Score Editor.
pub(super) fn floating(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = showcase_session();
    session.ui.bottom = Bottom::Mixer;
    session.ui.editors.score = true;
    shell(session, 300.0, window, cx)
}

/// A long region, many notes a bar.
pub(super) fn heavy(window: &mut Window, cx: &mut App) -> AnyView {
    shell(long_score(5_000, 250.0, false), 440.0, window, cx)
}

pub(super) fn print(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = showcase_session();
    session.ui.file_menu.print.dialog = Some(prowave_studio::print_project::Parts {
        arrangement: true,
        score: true,
    });
    shell(session, 440.0, window, cx)
}

pub(super) fn page_setup(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = showcase_session();
    session.ui.file_menu.page.dialog = Some(session.project.page);
    shell(session, 440.0, window, cx)
}
