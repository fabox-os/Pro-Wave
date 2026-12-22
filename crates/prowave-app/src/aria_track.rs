//! Aria tracks (Window > New Track > Voice): a sung line. A region of an Aria track holds notes,
//! as a software instrument's does, and words (one line of text, the words going to the notes
//! in time order); the voice, Cantor, sings them.
//!
//! The sound is made in the background and played as an audio region, like a Flex edit's: the
//! region keeps its notes, words and voice, and `region.audio` is the sound made for them.
//! Every change to the notes, the words, the voice or the tempo gives the region a new
//! fingerprint; once it has stopped changing for a moment the sound is made again, and until it
//! is ready the region plays what it played before. The sound is kept in a folder in the
//! configuration folder (it is not saved in the project: opening the project makes it again).
//!
//! The Aria window (Window > Aria) edits the words and the voice of the selected region.
use crate::aria_voice::{self, AriaNote, AriaPart, AriaVoice};
use crate::i18n::{tr, trf};
use crate::model::{Project, Region, TrackKind};
use crate::UiState;
use prowave_engine::AudioFile;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;
use web_time::Instant;

/// A note this short (seconds) is as short as one can be sung.
const MIN_NOTE: f64 = 0.03;
/// How long the notes, words and voice must stay as they are before the sound is made.
const SETTLE: Duration = Duration::from_millis(400);
/// Sounds made at once: each one is a voice simulated at twice the sample rate.
const MAX_RENDERS: usize = 2;
/// How long a sound is kept after it was last made, in days.
const CACHE_DAYS: u64 = 14;

/// A sound being made.
struct Render {
    fingerprint: u64,
    result: Receiver<Result<AudioFile, String>>,
}

/// Aria's state in [`UiState`].
#[derive(Default)]
pub struct AriaState {
    /// The Aria window (Window > Aria).
    pub open: bool,
    renders: Vec<Render>,
    /// Per region (track, region): the fingerprint last seen and since when.
    seen: HashMap<(usize, usize), (u64, Instant)>,
}

fn cache_dir() -> PathBuf {
    crate::recent_files::config_dir()
        .map(|d| d.join("aria-cache"))
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("prowave-aria-{}", std::process::id()))
        })
}

/// The line a region sings: its notes in time order as the voice takes them (one at a time: a
/// note that overlaps the next one ends where it starts, and of notes that start together the
/// highest sings), in seconds from the region's start, with their words.
pub fn line_of(p: &Project, ti: usize, r: &Region) -> Vec<AriaNote> {
    let Some(track) = p.tracks.get(ti) else {
        return Vec::new();
    };
    let map = p.tempo_map();
    let origin = p.region_start_beats(r);
    let at = |beat: f64| map.seconds_at(origin + beat) - map.seconds_at(origin);
    let shift = i32::from(r.params.transpose) + i32::from(track.params.transpose);
    let mut notes: Vec<&crate::model::Note> = r.notes.iter().collect();
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(b.pitch.cmp(&a.pitch)));
    // Of notes that start together, the highest.
    notes.dedup_by(|b, a| (a.start - b.start).abs() < 1e-4);
    let lyrics = r.aria.as_ref().map_or("", |a| a.lyrics.as_str());
    let words = aria_voice::words_for(lyrics, notes.len());
    let mut line: Vec<AriaNote> = Vec::with_capacity(notes.len());
    for (k, n) in notes.iter().enumerate() {
        let start = at(f64::from(n.start));
        let mut end = at(f64::from(n.start + n.len));
        if let Some(next) = notes.get(k + 1) {
            end = end.min(at(f64::from(next.start)));
        }
        let pitch = (i32::from(n.pitch) + shift).clamp(0, 127) as u8;
        line.push(AriaNote {
            start,
            dur: (end - start).max(MIN_NOTE),
            pitch,
            lyric: words[k].clone(),
        });
    }
    line
}

/// What the sound of region `r` of track `ti` is named by.
fn fingerprint_of(p: &Project, ti: usize, r: &Region) -> Option<u64> {
    let a = r.aria.as_ref()?;
    let line = line_of(p, ti, r);
    (!line.is_empty()).then(|| aria_voice::fingerprint(&line, &a.voice))
}

/// Gives the regions of Aria tracks the words and voice they need.
fn adopt(p: &mut Project) {
    for t in p.tracks.iter_mut().filter(|t| t.kind == TrackKind::Aria) {
        for r in &mut t.regions {
            if r.aria.is_none() && r.audio.is_none() {
                r.aria = Some(AriaPart::default());
            }
        }
    }
}

/// Starts the sounds that are wanted, and takes in the ones that are made. Call once a frame.
pub fn poll(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    adopt(p);
    poll_renders(ctx, p, s);
    start_renders(ctx, p, s);
}

fn start_renders(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    static CLEANED: std::sync::Once = std::sync::Once::new();
    let mut live: Vec<(usize, usize)> = Vec::new();
    let mut wanted: Vec<(usize, usize, u64)> = Vec::new();
    for (ti, t) in p.tracks.iter().enumerate() {
        if t.kind != TrackKind::Aria {
            continue;
        }
        for (ri, r) in t.regions.iter().enumerate() {
            let Some(a) = r.aria.as_ref() else { continue };
            live.push((ti, ri));
            let fp = fingerprint_of(p, ti, r);
            let Some(fp) = fp else {
                // Nothing to sing: no sound.
                if r.audio.is_some() {
                    wanted.push((ti, ri, 0));
                }
                continue;
            };
            let entry = s.aria.seen.entry((ti, ri)).or_insert((fp, Instant::now()));
            if entry.0 != fp {
                *entry = (fp, Instant::now());
            }
            if a.rendered == fp {
                continue;
            }
            if entry.1.elapsed() < SETTLE {
                ctx.request_repaint_after(SETTLE);
                continue;
            }
            wanted.push((ti, ri, fp));
        }
    }
    s.aria.seen.retain(|k, _| live.contains(k));
    for (ti, ri, fp) in wanted {
        if fp == 0 {
            // A region with no notes left makes no sound.
            if let Some(r) = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri)) {
                r.audio = None;
                if let Some(a) = r.aria.as_mut() {
                    a.rendered = 0;
                }
                p.song_rev += 1;
            }
            continue;
        }
        if s.aria.renders.iter().any(|j| j.fingerprint == fp) {
            continue;
        }
        if s.aria.renders.len() >= MAX_RENDERS {
            return;
        }
        let Some(r) = p.tracks.get(ti).and_then(|t| t.regions.get(ri)) else {
            continue;
        };
        let (line, voice) = (
            line_of(p, ti, r),
            r.aria.as_ref().map(|a| a.voice).unwrap_or_default(),
        );
        CLEANED.call_once(|| crate::flex_edit::clean_cache(&cache_dir(), CACHE_DAYS));
        let (tx, result) = channel();
        let spawned = std::thread::Builder::new()
            .name("prowave-aria".into())
            .spawn(move || {
                let _ = tx.send(render(&line, &voice, fp));
            });
        if spawned.is_ok() {
            s.aria.renders.push(Render {
                fingerprint: fp,
                result,
            });
        }
    }
}

/// Makes the sound of a line (or finds it already made).
fn render(line: &[AriaNote], voice: &AriaVoice, fingerprint: u64) -> Result<AudioFile, String> {
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{fingerprint:016x}.wav"));
    if let Ok(f) = AudioFile::open(&path) {
        return Ok(f);
    }
    let mono = aria_voice::sing(line, voice);
    let stereo: Vec<f32> = mono.iter().flat_map(|x| [*x, *x]).collect();
    prowave_engine::write_wav(&path, &stereo, aria_voice::RATE).map_err(|e| e.to_string())?;
    AudioFile::open(&path).map_err(|e| e.to_string())
}

fn poll_renders(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let mut done = Vec::new();
    s.aria.renders.retain(|job| match job.result.try_recv() {
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(100));
            true
        }
        Err(TryRecvError::Disconnected) => false,
        Ok(result) => {
            done.push((job.fingerprint, result));
            false
        }
    });
    for (fp, result) in done {
        let file = match result {
            Ok(f) => f,
            Err(e) => {
                s.status = Some(trf("Aria: cannot make the sound: {}", &[&e]));
                continue;
            }
        };
        let tracks: Vec<usize> = (0..p.tracks.len())
            .filter(|&ti| p.tracks[ti].kind == TrackKind::Aria)
            .collect();
        for ti in tracks {
            for ri in 0..p.tracks[ti].regions.len() {
                // Only a region that still wants this very sound gets it.
                let wants = fingerprint_of(p, ti, &p.tracks[ti].regions[ri]) == Some(fp);
                if !wants {
                    continue;
                }
                let region = &mut p.tracks[ti].regions[ri];
                region.audio = Some(crate::import::audio_region(file.clone(), ctx));
                if let Some(a) = region.aria.as_mut() {
                    a.rendered = fp;
                }
                p.song_rev += 1;
            }
        }
    }
}

/// The region the Aria window edits: the selected one, if it is on an Aria track.
fn selected(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    let (t, r) = s.tracks.selected?;
    let region = p
        .tracks
        .get(t)
        .filter(|t| t.kind == TrackKind::Aria)?
        .regions
        .get(r)?;
    region.aria.as_ref().map(|_| (t, r))
}

/// Window > Aria: the words and the voice of the selected region.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.aria.open {
        return;
    }
    let mut open = true;
    let target = selected(p, s);
    let busy = !s.aria.renders.is_empty();
    egui::Window::new(tr("Aria"))
        .open(&mut open)
        .default_width(420.0)
        .show(ctx, |ui| {
            let Some((t, r)) = target else {
                ui.label(tr(
                    "Select a region of an Aria track to write its words and shape its voice.",
                ));
                return;
            };
            let region = &mut p.tracks[t].regions[r];
            let notes = region.notes.len();
            let Some(a) = region.aria.as_mut() else { return };
            let before = a.clone();
            ui.label(egui::RichText::new(&region.name).strong());
            ui.label(
                egui::RichText::new(trf(
                    "{} notes. One word to a note; + sings the word's next syllable, - holds the vowel.",
                    &[&notes],
                ))
                .weak(),
            );
            ui.add(
                egui::TextEdit::multiline(&mut a.lyrics)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text(tr("la la la")),
            );
            if a.lyrics.chars().count() > aria_voice::MAX_LYRIC_CHARS {
                a.lyrics = a.lyrics.chars().take(aria_voice::MAX_LYRIC_CHARS).collect();
            }
            ui.add_space(6.0);
            let v = &mut a.voice;
            egui::Grid::new("aria_voice")
                .num_columns(2)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    let row = |ui: &mut egui::Ui, name: &str, x: &mut f32, lo: f32, hi: f32, unit: &str| {
                        ui.label(name);
                        ui.add(egui::Slider::new(x, lo..=hi).suffix(unit));
                        ui.end_row();
                    };
                    row(ui, tr("Female"), &mut v.female, 0.0, 100.0, " %");
                    row(ui, tr("Child"), &mut v.child, 0.0, 100.0, " %");
                    row(ui, tr("Vibrato Depth"), &mut v.vibrato_depth, 0.0, 100.0, " cents");
                    row(ui, tr("Vibrato Rate"), &mut v.vibrato_rate, 3.0, 9.0, " Hz");
                    row(ui, tr("Breathiness"), &mut v.breathiness, 0.0, 100.0, " %");
                    row(ui, tr("Brightness"), &mut v.brightness, 0.0, 100.0, " %");
                    row(ui, tr("Ring"), &mut v.ring, 0.0, 100.0, " %");
                });
            ui.add_space(4.0);
            let text = if busy {
                tr("Singing…")
            } else if notes == 0 {
                tr("No notes yet: draw some in the Piano Roll.")
            } else {
                tr("Ready")
            };
            ui.label(egui::RichText::new(text).weak());
            if *a != before {
                p.song_rev += 1;
            }
        });
    if !open {
        s.aria.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Note, Region, RegionParams};

    fn region(notes: &[(f32, f32, u8)], lyrics: &str) -> Region {
        Region {
            name: "Verse".into(),
            start_bar: 1.0,
            len_bars: 2.0,
            notes: notes
                .iter()
                .map(|&(start, len, pitch)| Note {
                    start,
                    len,
                    pitch,
                    vel: 90,
                    ..Default::default()
                })
                .collect(),
            controls: Vec::new(),
            folder: None,
            audio: None,
            auto: Default::default(),
            params: RegionParams::default(),
            generated: None,
            aria: Some(AriaPart {
                lyrics: lyrics.into(),
                ..AriaPart::default()
            }),
            extra: Default::default(),
        }
    }

    fn project_with(r: Region) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        let ti = p.add_track(TrackKind::Aria);
        p.tracks[ti].regions.push(r);
        p
    }

    #[test]
    fn notes_become_a_line_in_seconds_with_their_words() {
        // At 120 BPM a beat is half a second.
        let p = project_with(region(&[(0.0, 1.0, 60), (2.0, 1.0, 64)], "hello world"));
        let line = line_of(&p, 0, &p.tracks[0].regions[0]);
        assert_eq!(line.len(), 2);
        assert_eq!((line[0].start, line[0].dur, line[0].pitch), (0.0, 0.5, 60));
        assert_eq!((line[1].start, line[1].pitch), (1.0, 64));
        assert_eq!(
            (line[0].lyric.as_str(), line[1].lyric.as_str()),
            ("hello", "world")
        );
    }

    #[test]
    fn overlapping_and_stacked_notes_are_sung_one_at_a_time() {
        // The first note runs into the second; two notes start together.
        let p = project_with(region(
            &[(0.0, 4.0, 60), (1.0, 1.0, 62), (1.0, 1.0, 67)],
            "",
        ));
        let line = line_of(&p, 0, &p.tracks[0].regions[0]);
        assert_eq!(line.len(), 2, "one of the stacked notes");
        assert_eq!(line[1].pitch, 67, "the highest sings");
        assert!(
            (line[0].dur - 0.5).abs() < 1e-9,
            "ends where the next starts"
        );
        assert!(line.iter().all(|n| n.lyric == "la"), "no words: la");
    }

    #[test]
    fn transposing_the_region_or_the_track_moves_what_is_sung() {
        let mut p = project_with(region(&[(0.0, 1.0, 60)], ""));
        p.tracks[0].regions[0].params.transpose = 5;
        p.tracks[0].params.transpose = -2;
        let line = line_of(&p, 0, &p.tracks[0].regions[0]);
        assert_eq!(line[0].pitch, 63);
    }

    #[test]
    fn the_sound_is_named_by_what_changes_it() {
        let mut p = project_with(region(&[(0.0, 1.0, 60)], "ah"));
        let a = fingerprint_of(&p, 0, &p.tracks[0].regions[0]).unwrap();
        assert_eq!(a, fingerprint_of(&p, 0, &p.tracks[0].regions[0]).unwrap());
        p.tracks[0].regions[0].aria.as_mut().unwrap().lyrics = "oh".into();
        let b = fingerprint_of(&p, 0, &p.tracks[0].regions[0]).unwrap();
        assert_ne!(a, b);
        p.tempo = 90.0;
        assert_ne!(b, fingerprint_of(&p, 0, &p.tracks[0].regions[0]).unwrap());
        // Nothing to sing: no name.
        p.tracks[0].regions[0].notes.clear();
        assert_eq!(fingerprint_of(&p, 0, &p.tracks[0].regions[0]), None);
    }

    #[test]
    fn a_region_of_an_aria_track_is_made_a_part_and_the_sound_is_made_and_played() {
        let ctx = egui::Context::default();
        let mut p = project_with(region(&[(0.0, 1.0, 57)], "ah"));
        p.tracks[0].regions[0].aria = None;
        let mut s = UiState::new();
        let begun = Instant::now();
        loop {
            poll(&ctx, &mut p, &mut s);
            if p.tracks[0].regions[0].audio.is_some() {
                break;
            }
            assert!(begun.elapsed().as_secs() < 60, "no sound was made");
            std::thread::sleep(Duration::from_millis(20));
        }
        let r = &p.tracks[0].regions[0];
        let a = r.aria.as_ref().expect("the region got its part");
        assert_eq!(Some(a.rendered), fingerprint_of(&p, 0, r));
        let file = &r.audio.as_ref().unwrap().file;
        assert_eq!(file.sample_rate, aria_voice::RATE);
        assert!(file.duration_secs() > 0.5);
        // The sound is played by the engine in place of the notes.
        assert!(crate::engine_sync::song_notes_for_test(&p).is_empty());
        // Changing the words makes it again; with no notes the sound goes.
        p.tracks[0].regions[0].notes.clear();
        let begun = Instant::now();
        while p.tracks[0].regions[0].audio.is_some() {
            poll(&ctx, &mut p, &mut s);
            assert!(begun.elapsed().as_secs() < 10);
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn the_window_draws_with_and_without_a_selected_region() {
        let mut p = project_with(region(&[(0.0, 1.0, 60)], "la"));
        let mut s = UiState::new();
        s.aria.open = true;
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        s.tracks.selected = Some((0, 0));
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert!(s.aria.open);
    }
}
