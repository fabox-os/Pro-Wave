//! The Onyx Drum Vault (Window > Onyx Drum Vault; the Drum Shelf in the code): a folder of drum samples, sorted by what each one is
//! (kick, snare, hats, toms...), and a button that puts the kit on the sixteen pads of the
//! Drum Machine of the selected track.
//!
//! The folder is read on a background thread (`shelf_kit.rs`). The window shows how many samples
//! of each kind there are (a click on a kind lists only those), every sample with its kind, and
//! the sixteen pads as the kit would fill them, before anything is changed.
use crate::i18n::trf;
use crate::model::{Project, TrackKind};
use crate::shelf_kit::pads;
use crate::shelf_kit::read_folder;
use crate::shelf_kit::Listing;
use crate::shelf_sort::SoundKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

/// A folder being read.
pub struct Reading {
    pub rx: Receiver<Listing>,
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
    pub folder: Option<PathBuf>,
    pub listing: Listing,
    pub reading: Option<Reading>,
    /// List only samples of this kind.
    pub filter: Option<SoundKind>,
    /// A folder panel to open on the next frame.
    pub pick: bool,
    /// What the last load did.
    pub note: Option<String>,
    /// The length of each sample listed, once read (`None`: it could not be).
    pub lengths: std::collections::HashMap<PathBuf, Option<f64>>,
}

impl Shelf {
    /// Takes the listing when the folder has been read. Says whether it is still being read.
    pub fn poll(&mut self) -> bool {
        let Some(r) = &self.reading else {
            return false;
        };
        match r.rx.try_recv() {
            Ok(listing) => self.listing = listing,
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) => {}
        }
        self.reading = None;
        false
    }

    /// The samples the kind filter lets through, as places in the listing.
    pub fn shown(&self) -> Vec<usize> {
        let samples = &self.listing.samples;
        (0..samples.len())
            .filter(|&i| self.filter.is_none_or(|k| samples[i].kind == k))
            .collect()
    }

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
            self.lengths.clear();
            self.reading = Some(Reading { rx, stop });
        }
    }
}

/// For pictures (`PROWAVE_SHOT_SCENE=shelf`): a folder of made-up, silent samples named as a
/// kit's are, opened in the window.
pub fn demo(shelf: &mut Shelf) {
    let root = crate::host::temp_dir().join("Shelf Demo Kit");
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
    let Some(track) = p.tracks.get(ti) else {
        return (0, 0);
    };
    let mut kit = track.drums.clone().unwrap_or_default();
    let (mut put, mut failed) = (0, 0);
    for (pad, sample) in pads(&listing.samples).iter().enumerate() {
        let Some(sample) = sample.map(|i| &listing.samples[i]) else {
            continue;
        };
        if crate::drum_kit::check_sample(&sample.path).is_err() {
            failed += 1;
            continue;
        }
        kit.pads[pad].set_sound(pad, &sample.path);
        put += 1;
    }
    p.set_drums(ti, kit);
    if put > 0 {
        let track = &mut p.tracks[ti];
        track.sampler = None;
        track.epiano = None;
        track.soundfont = None;
        track.synth = None;
        track.acoustic = None;
        p.song_rev += 1;
    }
    (put, failed)
}

/// The track a kit goes on: the selected one if it plays MIDI notes.
pub fn target(p: &Project) -> Option<usize> {
    let t = p.tracks.get(p.selected_track)?;
    matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer).then_some(p.selected_track)
}

/// "1:05" for 65 seconds.
pub fn clock(seconds: f64) -> String {
    let n = seconds.round().max(0.0) as u64;
    format!("{}:{:02}", n / 60, n % 60)
}

/// `text` cut to `n` characters, with "…" where it was cut.
pub fn crop(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(n - 1).collect::<String>())
    }
}

/// Puts the kit of the folder on the Drum Machine of the selected track and says so in the
/// window's note. Returns that track; `None` when no track there takes a kit.
pub fn load_selected(p: &mut Project, shelf: &mut Shelf) -> Option<usize> {
    let ti = target(p)?;
    let (put, failed) = load_kit(p, ti, &shelf.listing);
    let mut text = trf(
        "Put {} samples on the pads of {}",
        &[&put, &p.tracks[ti].name],
    );
    if failed > 0 {
        text = format!("{text}. {}", trf("{} could not be read", &[&failed]));
    }
    shelf.note = Some(text);
    Some(ti)
}

/// How long the sound at `path` lasts, in seconds; `None` when it cannot be read.
pub fn length_of(path: &Path) -> Option<f64> {
    prowave_engine::AudioFile::open(path)
        .ok()
        .map(|f| f.duration_secs())
}

/// Reads how long each sample lasts on a thread, one after another, for an interface that
/// must not wait. The reading stops when the receiver is dropped.
pub fn measure(listing: &Listing) -> Receiver<(PathBuf, Option<f64>)> {
    let paths: Vec<PathBuf> = listing.samples.iter().map(|s| s.path.clone()).collect();
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-shelf-lengths".into())
        .spawn(move || {
            for path in paths {
                let length = length_of(&path);
                if tx.send((path, length)).is_err() {
                    break;
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!("cannot read the lengths of the samples: {e}");
    }
    rx
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
