//! The Quick Sampler window (Logic: Quick Sampler): one sound dragged, loaded or recorded in,
//! trimmed on its waveform and played Classic, One Shot or cut into Slices. The window of a Drum
//! Machine pad (`pad_quick.rs`) is the same one on the pad's Quick Sampler.
use super::mapping::note_in_name;
use super::quick::QuickDef;
use super::quick_wave;
use super::record::Recording;
pub use crate::model::Project;
use crate::model::SamplerUse;
use crate::sampler_load::SamplerSource;
use crate::ViewState;
use std::path::Path;

/// What a window remembers that is not part of the instrument.
pub struct View {
    pub recording: Option<Recording>,
    pub drag: Option<quick_wave::Handle>,
    pub by_beat: bool,
    pub sensitivity: f32,
    /// The slice length in quarter notes.
    pub beats: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            recording: None,
            drag: None,
            by_beat: false,
            sensitivity: 0.7,
            beats: 1.0,
        }
    }
}

/// Whose Quick Sampler a window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// A track's instrument.
    Track(usize),
    /// Pad `pad` of the Drum Machine on track `track`.
    Pad { track: usize, pad: usize },
}

impl Host {
    pub fn view(self) -> fn(&mut ViewState) -> &mut View {
        match self {
            Host::Track(_) => |s| &mut s.instruments.quick_view,
            Host::Pad { .. } => |s| &mut s.instruments.pad_quick_view,
        }
    }

    /// The track whose keys play what the window shows: a pad's own track.
    pub fn played_on(self, p: &Project) -> usize {
        match self {
            Host::Track(track) => track,
            Host::Pad { track, pad } => p.pad_track(track, pad).unwrap_or(track),
        }
    }

    pub fn load(self, p: &mut Project, s: &mut ViewState, path: &Path) {
        match self {
            Host::Track(track) => load(p, s, track, path),
            Host::Pad { track, pad } => super::pad_quick::load(p, s, track, pad, path),
        }
    }
}

/// Makes track `ti`'s Sampler play the sound at `path` as a Quick Sampler, keeping the mode
/// and the dials. The trim, loop and slices start again.
pub fn load(p: &mut Project, s: &mut ViewState, ti: usize, path: &Path) {
    let Some(t) = p.tracks.get(ti) else { return };
    let mut sampler = t
        .sampler
        .clone()
        .unwrap_or_else(|| SamplerUse::new(SamplerSource::Custom(String::new())));
    let mut q = match &sampler.source {
        SamplerSource::Quick(q) => (**q).clone(),
        _ => QuickDef::new(""),
    };
    q.path = path.to_path_buf();
    (q.start, q.end, q.loop_start, q.loop_end) = (0, 0, 0, 0);
    q.slices.clear();
    q.reverse = false;
    q.root = note_in_name(path).unwrap_or(60);
    sampler.source = SamplerSource::Quick(Box::new(q));
    sampler.edit = None;
    super::set_sampler(p, ti, sampler);
    s.instruments.waves.forget(path);
    s.instruments.error = None;
}
