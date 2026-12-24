//! The browsers and the windows about sound files, over made-up folders: nothing here is read
//! from the computer the pictures are taken on.

use std::path::PathBuf;

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::apple_loops::LoopTags;
use prowave_document::model::Project;
use prowave_studio::file_browser::scan::{Entry, LoopEntry, Sort};
use prowave_studio::file_browser::Tab;
use prowave_studio::library::CATEGORIES;
use prowave_studio::session::Session;
use prowave_studio::shelf_kit::{Listing, ShelfSample};
use prowave_studio::shelf_sort::SoundKind;
use prowave_studio::sound_library::{Group, Item, Library};
use prowave_studio::start_screen::{Chooser, Section};

use super::session::over;
use super::tracks;
use crate::shell::Shell;

fn show(session: Session, window: &mut Window, cx: &mut App) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session, cx));
    shell.update(cx, |shell, cx| shell.focus(window, cx));
    shell.into()
}

/// The demo song with the Library open on its categories.
fn library() -> Session {
    let mut session = over(Project::demo());
    session.ui.show_library = true;
    session.project.selected_track = 1;
    let v = &mut session.ui.library;
    v.patch_dir = Some(PathBuf::from("patches"));
    v.category = CATEGORIES.iter().position(|c| !c.patches.is_empty());
    session
}

/// `count` loops as a folder of Apple Loops would list them.
fn loops_of(count: usize) -> Vec<LoopEntry> {
    const KINDS: [(&str, &str, &str, bool); 8] = [
        ("Drums", "Urban", "Boom Bap Beat", false),
        ("Bass", "Funk", "Rubber Bass", true),
        ("Keyboards", "Jazz", "Late Night Keys", true),
        ("Guitars", "Rock", "Crunch Riff", false),
        ("Percussion", "World", "Shaker Pattern", false),
        ("Strings", "Cinematic", "Slow Swell", true),
        ("Synths", "Electronic", "Pulse Arp", true),
        ("Vocals", "Urban", "Vocal Chop", false),
    ];
    (0..count)
        .map(|i| {
            let (category, genre, name, green) = KINDS[i % KINDS.len()];
            let name = format!("{name} {:02}.caf", i / KINDS.len() + 1);
            let tags = LoopTags {
                category: category.into(),
                genre: genre.into(),
                key: ["A", "C", "D", "G"][i % 4].into(),
                key_type: if i % 3 == 0 { "minor" } else { "major" }.into(),
                beats: Some(if i % 5 == 0 { 16 } else { 8 }),
                tempo: Some(80.0 + (i % 7) as f32 * 8.0),
                midi: green,
                ..LoopTags::default()
            };
            LoopEntry {
                path: PathBuf::from("Loops").join(&name),
                name,
                tags: Some(tags),
            }
        })
        .collect()
}

/// The Loop Browser over a made-up folder of `count` loops.
pub(super) fn loop_browser(count: usize) -> Session {
    let mut session = over(Project::demo());
    let v = &mut session.ui.browser;
    v.open = Some(Tab::Loops);
    v.loops.dir = Some(PathBuf::from("Loops"));
    v.loops.scanned = v.loops.dir.clone();
    v.loops.found = loops_of(count);
    session
}

fn file_browser() -> Session {
    let mut session = over(Project::demo());
    let dir = PathBuf::from("/Music/Samples");
    let entry = |name: &str, folder: bool, size: u64| Entry {
        path: dir.join(name),
        name: name.into(),
        folder,
        size,
        modified: None,
    };
    let mut entries: Vec<Entry> = ["Drum Loops", "Field Recordings", "One Shots", "Vocals"]
        .map(|name| entry(name, true, 0))
        .into();
    entries.extend((1..=24).map(|i| {
        let kind = ["wav", "aif", "mid", "caf"][i % 4];
        entry(&format!("Take {i:02}.{kind}"), false, 48_000 * i as u64 * 7)
    }));
    let v = &mut session.ui.browser;
    v.open = Some(Tab::Files);
    v.files.dir = Some(dir.clone());
    v.files.listed = Some((dir, Sort::Name));
    v.files.entries = entries;
    session
}

pub(super) fn library_view(window: &mut Window, cx: &mut App) -> AnyView {
    show(library(), window, cx)
}

pub(super) fn loops_view(window: &mut Window, cx: &mut App) -> AnyView {
    show(loop_browser(96), window, cx)
}

pub(super) fn files_view(window: &mut Window, cx: &mut App) -> AnyView {
    show(file_browser(), window, cx)
}

pub(super) fn project_audio(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = over(tracks::project());
    let view = &mut session.ui.browser.project_audio;
    view.open = true;
    view.expanded = prowave_studio::project_audio::ops::files(&session.project)
        .into_iter()
        .map(|f| f.path)
        .collect();
    show(session, window, cx)
}

pub(super) fn chartroom(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = over(Project::demo());
    session.ui.chartroom.open = true;
    session.ui.chartroom.fresh = true;
    show(session, window, cx)
}

pub(super) fn chooser(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = over(Project::demo());
    session.ui.chooser = Some(Chooser {
        section: Section::Templates,
        selected: 1,
        user: vec![PathBuf::from("Band Rehearsal.prowave")],
    });
    show(session, window, cx)
}

pub(super) fn drum_vault(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = over(Project::demo());
    let root = PathBuf::from("/Music/Drum Samples");
    let samples: Vec<ShelfSample> = (0..64)
        .map(|i| {
            let kind = [
                SoundKind::Kick,
                SoundKind::Snare,
                SoundKind::ClosedHat,
                SoundKind::OpenHat,
                SoundKind::Clap,
                SoundKind::TomLow,
                SoundKind::Ride,
                SoundKind::Crash,
            ][i % 8];
            let path = root.join(format!("Kit A/{} {:02}.wav", kind.tag(), i / 8 + 1));
            ShelfSample { path, kind }
        })
        .collect();
    let shelf = &mut session.ui.shelf;
    shelf.open = true;
    shelf.folder = Some(root);
    shelf.lengths = samples
        .iter()
        .enumerate()
        .map(|(i, s)| (s.path.clone(), Some(0.2 + i as f64 * 0.07)))
        .collect();
    shelf.listing = Listing {
        samples,
        cut: false,
    };
    session.project.selected_track = 1;
    show(session, window, cx)
}

pub(super) fn skimmer(window: &mut Window, cx: &mut App) -> AnyView {
    let project = tracks::project();
    let at = project
        .tracks
        .iter()
        .position(|t| t.regions.iter().any(|r| r.audio.is_some()));
    let mut session = over(project);
    if let Some(track) = at {
        session.ui.tracks.select_only(track, 0);
    }
    session.ui.skimmer.open = true;
    show(session, window, cx)
}

pub(super) fn sound_library(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = over(Project::demo());
    let group = |names: &[&str], dir: &str| Group {
        dir: Some(PathBuf::from(dir)),
        items: names
            .iter()
            .enumerate()
            .map(|(i, name)| Item {
                path: PathBuf::from(dir).join(name),
                bytes: (i as u64 + 1) * 7_340_032,
            })
            .collect(),
    };
    session.ui.file_menu.library.window = Some(Library {
        groups: [
            group(&["Audiophob", "Gimme A Hand", "TR808"], "kits"),
            group(
                &["Band Rehearsal.prowave", "Podcast Two.prowave"],
                "templates",
            ),
        ],
        removing: None,
    });
    show(session, window, cx)
}
