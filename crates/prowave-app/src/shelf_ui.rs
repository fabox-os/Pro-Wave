//! The Drum Shelf (Window > Drum Shelf): a folder of drum samples, sorted by what each one is
//! (kick, snare, hats, toms...), and a button that puts the kit on the sixteen pads of the
//! Drum Machine of the selected track.
//!
//! The folder is read on a background thread (`shelf_kit.rs`). The window shows how many samples
//! of each kind there are (a click on a kind lists only those), every sample with its kind, and
//! the sixteen pads as the kit would fill them, before anything is changed.

use crate::drum_kit::DrumsUse;
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::shelf_kit::{counts, pads, read_folder, Listing};
use crate::shelf_sort::SoundKind;
use crate::UiState;
use egui::{Color32, RichText, ScrollArea};
use prowave_engine::drum_machine::{key_of, PadKind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// A folder being read.
struct Reading {
    rx: Receiver<Listing>,
    stop: Arc<AtomicBool>,
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The window's state.
#[derive(Default)]
pub struct Shelf {
    pub open: bool,
    folder: Option<PathBuf>,
    listing: Listing,
    reading: Option<Reading>,
    /// List only samples of this kind.
    filter: Option<SoundKind>,
    /// A folder panel to open on the next frame.
    pick: bool,
    /// What the last load did.
    note: Option<String>,
}

impl Shelf {
    /// Starts reading `folder`.
    pub fn read(&mut self, folder: PathBuf) {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (root, flag) = (folder.clone(), stop.clone());
        let spawned = std::thread::Builder::new()
            .name("prowave-shelf".into())
            .spawn(move || {
                let _ = tx.send(read_folder(&root, &flag));
            });
        if spawned.is_ok() {
            self.folder = Some(folder);
            self.listing = Listing::default();
            self.filter = None;
            self.note = None;
            self.reading = Some(Reading { rx, stop });
        }
    }
}

/// For pictures (`PROWAVE_SHOT_SCENE=shelf`): a folder of made-up, silent samples named as a
/// kit's are, opened in the window.
pub fn demo(shelf: &mut Shelf) {
    let root = std::env::temp_dir().join("Shelf Demo Kit");
    for f in [
        "Kicks/Kick 01.wav",
        "Kicks/Kick 02.wav",
        "Kicks/808 Sub Bass C.wav",
        "Snares/Snare 01.wav",
        "Snares/Snare 02.wav",
        "Claps/Clap 01.wav",
        "Hats/Closed Hat 01.wav",
        "Hats/Open Hat 01.wav",
        "Toms/Tom Low.wav",
        "Toms/Tom Mid.wav",
        "Toms/Tom High.wav",
        "Cymbals/Crash 01.wav",
        "Cymbals/Ride 01.wav",
        "Percussion/Shaker 01.wav",
        "Percussion/Cowbell.wav",
        "FX/Riser 01.wav",
        "Loops/Drum Loop 120bpm.wav",
    ] {
        let path = root.join(f);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let data = 4000u32 * 2;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        for x in [1u16, 1] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v.extend_from_slice(&44_100u32.to_le_bytes());
        v.extend_from_slice(&88_200u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        v.extend(std::iter::repeat_n(0u8, data as usize));
        let _ = std::fs::write(path, v);
    }
    shelf.open = true;
    shelf.read(root);
}

/// Puts the kit on the Drum Machine of `ti` (the track is given one if it has none): each pad
/// that has a sample takes it, and a sample that cannot be read leaves its pad as it was.
/// Returns how many pads took a sample and how many could not.
pub fn load_kit(p: &mut Project, ti: usize, listing: &Listing) -> (usize, usize) {
    let Some(track) = p.tracks.get_mut(ti) else {
        return (0, 0);
    };
    let kit = track.drums.get_or_insert_with(DrumsUse::new);
    let (mut put, mut failed) = (0, 0);
    for (pad, sample) in pads(&listing.samples).iter().enumerate() {
        let Some(sample) = sample.map(|i| &listing.samples[i]) else {
            continue;
        };
        if crate::drum_kit::check_sample(&sample.path).is_err() {
            failed += 1;
            continue;
        }
        kit.pads[pad].settings = PadKind::Sample.settings();
        kit.pads[pad].sample = Some(sample.path.clone());
        put += 1;
    }
    if put > 0 {
        track.sampler = None;
        track.epiano = None;
        track.soundfont = None;
        p.song_rev += 1;
    }
    (put, failed)
}

/// The track a kit goes on: the selected one if it plays MIDI notes.
fn target(p: &Project) -> Option<usize> {
    let t = p.tracks.get(p.selected_track)?;
    matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer).then_some(p.selected_track)
}

/// Window > Drum Shelf.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.shelf.open {
        return;
    }
    if let Some(r) = &s.shelf.reading {
        match r.rx.try_recv() {
            Ok(listing) => {
                s.shelf.listing = listing;
                s.shelf.reading = None;
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100))
            }
            Err(TryRecvError::Disconnected) => s.shelf.reading = None,
        }
    }
    let mut open = true;
    let mut load = false;
    egui::Window::new(tr("Drum Shelf"))
        .open(&mut open)
        .default_size([560.0, 520.0])
        .show(ctx, |ui| {
            let shelf = &mut s.shelf;
            ui.horizontal(|ui| {
                if ui.button(tr("Open Folder…")).clicked() {
                    shelf.pick = true;
                }
                match &shelf.folder {
                    Some(f) => ui.label(RichText::new(f.to_string_lossy()).weak()),
                    None => ui.label(RichText::new(tr("Choose a folder of drum samples.")).weak()),
                };
            });
            if shelf.reading.is_some() {
                ui.label(tr("Reading the folder…"));
                return;
            }
            let Some(root) = shelf.folder.clone() else {
                return;
            };
            let total = shelf.listing.samples.len();
            ui.label(trf("{} samples", &[&total]));
            // The kinds, as buttons that filter the list.
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(shelf.filter.is_none(), tr("All"))
                    .clicked()
                {
                    shelf.filter = None;
                }
                for (kind, n) in counts(&shelf.listing.samples) {
                    let on = shelf.filter == Some(kind);
                    if ui
                        .selectable_label(on, format!("{} {n}", kind.tag()))
                        .clicked()
                    {
                        shelf.filter = if on { None } else { Some(kind) };
                    }
                }
            });
            ui.separator();
            ui.label(RichText::new(tr("Pads")).strong());
            let fill = pads(&shelf.listing.samples);
            egui::Grid::new("shelf_pads")
                .num_columns(4)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    for (pad, sample) in fill.iter().enumerate() {
                        let key = crate::drum_machine_ui::key_name(key_of(pad));
                        let text = match sample.map(|i| &shelf.listing.samples[i]) {
                            Some(sm) => sm
                                .path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            None => "—".to_string(),
                        };
                        let kind = crate::shelf_sort::PAD_KINDS[pad].tag();
                        ui.label(
                            RichText::new(format!("{key} {kind}: {}", crop(&text, 18)))
                                .monospace()
                                .size(10.0)
                                .color(if sample.is_some() {
                                    Color32::LIGHT_GRAY
                                } else {
                                    Color32::DARK_GRAY
                                }),
                        );
                        if pad % 4 == 3 {
                            ui.end_row();
                        }
                    }
                });
            ui.horizontal(|ui| {
                let can = target(p).is_some() && fill.iter().any(Option::is_some);
                if ui
                    .add_enabled(can, egui::Button::new(tr("Load Kit onto Drum Machine")))
                    .clicked()
                {
                    load = true;
                }
                if target(p).is_none() {
                    ui.label(RichText::new(tr("Select an instrument track first.")).weak());
                }
            });
            if let Some(n) = &shelf.note {
                ui.label(n);
            }
            if shelf.listing.cut {
                ui.label(trf(
                    "Only the first {} samples are listed.",
                    &[&crate::shelf_kit::MAX_SAMPLES],
                ));
            }
            ui.separator();
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(
                    ui,
                    16.0,
                    shelf
                        .listing
                        .samples
                        .iter()
                        .filter(|sm| shelf.filter.is_none_or(|k| sm.kind == k))
                        .count(),
                    |ui, range| {
                        let rows: Vec<_> = shelf
                            .listing
                            .samples
                            .iter()
                            .filter(|sm| shelf.filter.is_none_or(|k| sm.kind == k))
                            .skip(range.start)
                            .take(range.len())
                            .collect();
                        for sm in rows {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(sm.kind.tag())
                                        .monospace()
                                        .size(9.5)
                                        .color(Color32::GRAY),
                                );
                                ui.label(sm.shown(&root));
                            });
                        }
                    },
                );
        });
    if s.shelf.pick {
        s.shelf.pick = false;
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            s.shelf.read(folder);
        }
    }
    if load {
        if let Some(ti) = target(p) {
            let (put, failed) = load_kit(p, ti, &s.shelf.listing);
            let mut text = trf(
                "Put {} samples on the pads of {}",
                &[&put, &p.tracks[ti].name],
            );
            if failed > 0 {
                text = format!("{text}. {}", trf("{} could not be read", &[&failed]));
            }
            s.shelf.note = Some(text);
            s.show_drum_machine = Some(ti);
        }
    }
    if !open {
        s.shelf.open = false;
    }
}

/// `text` cut to `n` characters, with "…" where it was cut.
fn crop(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(n - 1).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;

    /// A mono 16-bit WAV of `frames` frames of silence.
    fn wav(path: &std::path::Path, frames: usize) {
        let data = frames as u32 * 2;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&44_100u32.to_le_bytes());
        v.extend_from_slice(&88_200u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        v.extend(std::iter::repeat_n(0u8, data as usize));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, v).unwrap();
    }

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tracks.push(Track::new("Beats", TrackKind::Instrument));
        p
    }

    #[test]
    fn a_kit_folder_is_read_and_put_on_the_pads_of_the_selected_track() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Kit");
        for f in [
            "Kick 1.wav",
            "Snare 1.wav",
            "Clap 1.wav",
            "Closed Hat.wav",
            "Open Hat.wav",
            "Loop 120bpm.wav",
        ] {
            wav(&root.join(f), 2000);
        }
        let mut shelf = Shelf::default();
        shelf.read(root);
        let begun = std::time::Instant::now();
        let mut s = UiState::new();
        s.shelf = shelf;
        s.shelf.open = true;
        let ctx = egui::Context::default();
        let mut p = project();
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        while s.shelf.reading.is_some() {
            assert!(begun.elapsed().as_secs() < 20, "the folder was not read");
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = ctx;
        assert_eq!(s.shelf.listing.samples.len(), 6);
        let listing = s.shelf.listing.clone();
        let (put, failed) = load_kit(&mut p, 0, &listing);
        assert_eq!((put, failed), (5, 0), "the loop is not put on a pad");
        let kit = p.tracks[0]
            .drums
            .as_ref()
            .expect("the track has a drum machine now");
        let name = |pad: usize| {
            kit.pads[pad]
                .sample
                .as_ref()
                .and_then(|f| f.file_name())
                .map(|n| n.to_string_lossy().into_owned())
        };
        assert_eq!(name(0).as_deref(), Some("Kick 1.wav"));
        assert_eq!(name(2).as_deref(), Some("Snare 1.wav"));
        assert_eq!(name(3).as_deref(), Some("Clap 1.wav"));
        assert_eq!(name(6).as_deref(), Some("Closed Hat.wav"));
        assert_eq!(name(10).as_deref(), Some("Open Hat.wav"));
        assert_eq!(kit.pads[0].settings.kind, PadKind::Sample);
        // A pad without a sample keeps its synthesized drum.
        assert_ne!(kit.pads[1].settings.kind, PadKind::Sample);
    }

    #[test]
    fn an_unreadable_sample_leaves_its_pad_alone_and_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Kit");
        wav(&root.join("Kick.wav"), 2000);
        std::fs::write(root.join("Snare.wav"), b"this is not audio").unwrap();
        let listing = crate::shelf_kit::read_folder(&root, &AtomicBool::new(false));
        let mut p = project();
        let (put, failed) = load_kit(&mut p, 0, &listing);
        assert_eq!((put, failed), (1, 1));
        let kit = p.tracks[0].drums.as_ref().unwrap();
        assert_ne!(
            kit.pads[2].settings.kind,
            PadKind::Sample,
            "the snare pad is as it was"
        );
    }

    #[test]
    fn the_window_draws_with_no_folder_and_with_a_kit() {
        let mut p = project();
        let mut s = UiState::new();
        s.shelf.open = true;
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        // A track that cannot play notes is not offered the kit.
        let mut p2 = Project::empty();
        p2.tracks.clear();
        p2.tracks.push(Track::new("Voice", TrackKind::Audio));
        assert_eq!(target(&p2), None);
        assert_eq!(target(&p), Some(0));
        assert_eq!(crop("a_very_long_sample_name.wav", 10), "a_very_lo…");
    }
}
