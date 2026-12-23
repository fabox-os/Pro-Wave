//! Window > Skimmer: cleans up the selected audio region (see `prowave_engine::skimmer`).
//!
//! Pick what to clean (DC offset, clicks, steady noise) and how hard, then **Clean Up**. The work
//! is done on a background thread: the region's file is read, cleaned and written as a new file
//! in the project's bounces folder (a file that is already there is never overwritten, because
//! Undo can still point at it), and the region is switched over to it when it is ready. The
//! original file is kept, and Undo brings it back. The region keeps its place, its length and
//! its parameters. A region made with Flex editing is refused: its sound comes from the edit.
use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::{AudioRegion, Project};
use crate::waker::Waker;
use crate::UiState;
use egui::{RichText, Slider};
use prowave_engine::skimmer::{clean, Report, Settings};
use prowave_engine::AudioFile;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

/// A cleaning that is running.
struct Job {
    /// The region it was started for, and the file that region had then.
    track: usize,
    region: usize,
    source: PathBuf,
    result: Receiver<Result<(AudioFile, Report), String>>,
}

#[derive(Default)]
pub struct Skimmer {
    pub open: bool,
    settings: Option<Settings>,
    job: Option<Job>,
}

/// Window > Skimmer.
pub fn toggle(k: &mut Skimmer) {
    k.open = !k.open;
}

/// The audio region the window works on: the selected one, when it has a file of its own (not
/// one made by Flex editing).
fn target(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    let (t, r) = s.tracks.selected?;
    p.tracks.get(t)?.regions.get(r)?.audio.as_ref()?;
    Some((t, r))
}

/// The cleaned file's name: the region's, then "cleaned".
fn stem_of(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| {
            !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()
        })
        .collect();
    let clean = clean.trim();
    let base = if clean.is_empty() { "Audio" } else { clean };
    format!("{base} cleaned")
}

/// A percentage of full scale, as text.
fn percent(v: f32) -> String {
    format!("{:.2} %", v * 100.0)
}

/// The report as one line.
fn summary(name: &str, r: &Report) -> String {
    let noise = r
        .noise_floor_db
        .map_or_else(|| "–".to_string(), |d| format!("{d:.1} dBFS"));
    trf(
        "Cleaned {}: offset {} / {}, clicks {}, noise {}",
        &[
            &name,
            &percent(r.dc[0]),
            &percent(r.dc[1]),
            &r.clicks,
            &noise,
        ],
    )
}

fn start(p: &Project, s: &mut UiState, track: usize, region: usize) {
    let Some(r) = p.tracks.get(track).and_then(|t| t.regions.get(region)) else {
        return;
    };
    let Some(audio) = r.audio.as_ref() else {
        return;
    };
    if audio.flex.is_some() {
        s.status = Some(tr("Flex-edited regions cannot be cleaned.").to_string());
        return;
    }
    let settings = s.skimmer.settings.unwrap_or_default();
    let file = audio.file.clone();
    let source = file.path.clone();
    let dir = crate::project_io::bounces_dir();
    let stem = stem_of(&r.name);
    let (tx, result) = channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-skimmer".into())
        .spawn(move || {
            let outcome = (|| {
                let mut samples = file.read_stereo().map_err(|e| e.to_string())?;
                let report = clean(&mut samples, file.sample_rate, &settings);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let path = crate::bounce::free_path(&dir, &stem);
                prowave_engine::write_wav(&path, &samples, file.sample_rate)
                    .map_err(|e| e.to_string())?;
                let cleaned = AudioFile::open(&path).map_err(|e| e.to_string())?;
                Ok((cleaned, report))
            })();
            let _ = tx.send(outcome);
        });
    if spawned.is_ok() {
        s.skimmer.job = Some(Job {
            track,
            region,
            source,
            result,
        });
    }
}

/// Puts a finished cleaning into its region, if the region still has the file it was made from.
fn finish(waker: &Waker, p: &mut Project, s: &mut UiState) {
    let Some(job) = s.skimmer.job.as_ref() else {
        return;
    };
    let outcome = match job.result.try_recv() {
        Err(TryRecvError::Empty) => {
            waker.wake_after(Duration::from_millis(100));
            return;
        }
        Err(TryRecvError::Disconnected) => Err("the cleaning stopped".to_string()),
        Ok(outcome) => outcome,
    };
    let Some(job) = s.skimmer.job.take() else {
        return;
    };
    match outcome {
        Err(e) => {
            s.status = Some(trf("Skimmer: cannot clean this region: {}", &[&e]));
        }
        Ok((file, report)) => {
            let region = p
                .tracks
                .get_mut(job.track)
                .and_then(|t| t.regions.get_mut(job.region));
            let Some(region) = region else {
                return;
            };
            let same = region
                .audio
                .as_ref()
                .is_some_and(|a| a.file.path == job.source && a.flex.is_none());
            if !same {
                return;
            }
            let (start_frame, len_frames) = region
                .audio
                .as_ref()
                .map_or((0, None), |a| (a.start_frame, a.len_frames));
            let mut audio: AudioRegion = crate::import::audio_region(file, waker);
            audio.start_frame = start_frame;
            audio.len_frames = len_frames;
            region.audio = Some(audio);
            let name = region.name.clone();
            p.song_rev += 1;
            s.status = Some(summary(&name, &report));
        }
    }
}

pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    finish(&ctx.waker(), p, s);
    if !s.skimmer.open {
        return;
    }
    let pick = target(p, s);
    let name = pick.and_then(|(t, r)| p.tracks.get(t)?.regions.get(r).map(|r| r.name.clone()));
    let busy = s.skimmer.job.is_some();
    let mut settings = s.skimmer.settings.unwrap_or_default();
    let mut go = false;
    let mut open = true;
    egui::Window::new(tr("Skimmer"))
        .open(&mut open)
        .default_pos([440.0, 110.0])
        .default_width(340.0)
        .resizable(false)
        .show(ctx, |ui| {
            match &name {
                Some(n) => ui.label(RichText::new(n).strong()),
                None => ui.label(RichText::new(tr("Select an audio region to clean up.")).weak()),
            };
            ui.add_space(6.0);
            ui.checkbox(&mut settings.dc, tr("Remove DC Offset"));
            ui.checkbox(&mut settings.clicks, tr("Remove Clicks"));
            ui.add_enabled(
                settings.clicks,
                Slider::new(&mut settings.click_sensitivity, 1.0..=10.0)
                    .text(tr("Sensitivity"))
                    .fixed_decimals(1),
            );
            ui.checkbox(&mut settings.noise, tr("Reduce Noise"));
            ui.add_enabled_ui(settings.noise, |ui| {
                ui.add(
                    Slider::new(&mut settings.reduction_db, 0.0..=30.0)
                        .text(tr("Reduction"))
                        .suffix(" dB")
                        .fixed_decimals(0),
                );
                ui.add(
                    Slider::new(&mut settings.noise_sensitivity, 1.0..=10.0)
                        .text(tr("Sensitivity"))
                        .fixed_decimals(1),
                );
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let nothing = !(settings.dc || settings.clicks || settings.noise);
                let can = pick.is_some() && !busy && !nothing;
                let label = if busy {
                    tr("Cleaning…")
                } else {
                    tr("Clean Up")
                };
                if ui.add_enabled(can, egui::Button::new(label)).clicked() {
                    go = true;
                }
                if busy {
                    ui.spinner();
                }
            });
        });
    s.skimmer.settings = Some(settings);
    s.skimmer.open = open;
    if go {
        if let Some((t, r)) = pick {
            start(p, s, t, r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cleaned_file_is_named_after_the_region_without_path_characters() {
        assert_eq!(stem_of("Lead Vocal"), "Lead Vocal cleaned");
        assert_eq!(stem_of("a/b\\c:d"), "abcd cleaned");
        assert_eq!(stem_of("  "), "Audio cleaned");
        assert_eq!(stem_of(""), "Audio cleaned");
    }

    #[test]
    fn the_summary_names_what_was_done() {
        let r = Report {
            dc: [0.0123, -0.004],
            clicks: 7,
            noise_floor_db: Some(-61.25),
        };
        let line = summary("Take 3", &r);
        assert!(
            line.contains("Take 3") && line.contains("1.23 %") && line.contains("-0.40 %"),
            "{line}"
        );
        assert!(
            line.contains('7') && line.contains("-61.2 dBFS") || line.contains("-61.3 dBFS"),
            "{line}"
        );
        let none = summary("x", &Report::default());
        assert!(none.contains('–'), "{none}");
    }

    #[test]
    fn a_region_without_audio_is_not_a_target() {
        let p = Project::demo();
        let mut s = UiState::new();
        s.tracks.selected = Some((0, 0));
        // The first demo track is an instrument track: notes, no file.
        assert_eq!(target(&p, &s), None);
        s.tracks.selected = None;
        assert_eq!(target(&p, &s), None);
    }

    #[test]
    fn a_damaged_region_is_cleaned_in_the_background_and_keeps_its_place() {
        // Two seconds of a sine with an offset and two clicks, in a file of its own.
        let dir = std::env::temp_dir().join(format!("prowave-skimmer-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("damaged.wav");
        let rate = 44_100u32;
        let wave: Vec<f32> = (0..2 * rate as usize)
            .map(|i| 0.3 * (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin())
            .collect();
        let mut damaged: Vec<f32> = wave.iter().map(|v| v + 0.04).collect();
        damaged[20_000] += 0.7;
        damaged[60_000] -= 0.6;
        let stereo: Vec<f32> = damaged.iter().flat_map(|v| [*v, *v]).collect();
        prowave_engine::write_wav(&source, &stereo, rate).unwrap();

        let waker = Waker::default();
        let mut p = Project::demo();
        let file = AudioFile::open(&source).unwrap();
        let mut audio = crate::import::audio_region(file, &waker);
        audio.start_frame = 1_000;
        audio.len_frames = Some(50_000);
        p.tracks[0].regions[0].audio = Some(audio);
        let mut s = UiState::new();
        s.tracks.selected = Some((0, 0));
        s.skimmer.settings = Some(Settings::default());
        assert_eq!(target(&p, &s), Some((0, 0)));

        start(&p, &mut s, 0, 0);
        assert!(s.skimmer.job.is_some());
        for _ in 0..600 {
            finish(&waker, &mut p, &mut s);
            if s.skimmer.job.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(s.skimmer.job.is_none(), "the job finished");
        let region = p.tracks[0].regions[0].audio.as_ref().unwrap();
        assert_ne!(
            region.file.path, source,
            "the region plays the cleaned file"
        );
        assert!(region.file.path.to_string_lossy().contains("cleaned"));
        assert_eq!(
            (region.start_frame, region.len_frames),
            (1_000, Some(50_000))
        );
        assert!(source.exists(), "the original is kept");
        let cleaned = region.file.read_stereo().unwrap();
        assert_eq!(cleaned.len(), stereo.len());
        let worst = cleaned
            .iter()
            .step_by(2)
            .zip(&wave)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 0.02,
            "offset and clicks are gone: worst error {worst}"
        );
        let status = s.status.clone().unwrap();
        assert!(status.contains("clicks 4"), "{status}");
        std::fs::remove_dir_all(&dir).ok();
        let _ = std::fs::remove_file(&region.file.path);
    }

    #[test]
    fn a_cleaning_is_dropped_when_the_region_was_changed_meanwhile() {
        let waker = Waker::default();
        let mut p = Project::demo();
        let mut s = UiState::new();
        let (tx, result) = channel();
        let other = std::env::temp_dir().join("not-the-file.wav");
        s.skimmer.job = Some(Job {
            track: 0,
            region: 0,
            source: other,
            result,
        });
        let dir = std::env::temp_dir().join(format!("prowave-skimmer-drop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.wav");
        prowave_engine::write_wav(&path, &vec![0.1f32; 2 * 4_410], 44_100).unwrap();
        let file = AudioFile::open(&path).unwrap();
        tx.send(Ok((file, Report::default()))).unwrap();
        let rev = p.song_rev;
        finish(&waker, &mut p, &mut s);
        assert!(s.skimmer.job.is_none());
        assert_eq!(p.song_rev, rev, "nothing was swapped in");
        assert!(p.tracks[0].regions[0].audio.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn toggling_opens_and_closes() {
        let mut k = Skimmer::default();
        toggle(&mut k);
        assert!(k.open);
        toggle(&mut k);
        assert!(!k.open);
    }
}
