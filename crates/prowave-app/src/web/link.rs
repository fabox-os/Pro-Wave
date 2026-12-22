//! What the interface and the audio worklet say to each other, and the interface's side of it.
//!
//! The interface sends [`ToWorklet`] messages as JSON (audio files go as bytes, apart). The
//! worklet answers with a block of numbers laid out as [`state`], which the page reads from
//! shared memory (or from messages, where shared memory is not allowed).
use crate::model::Project;
use crate::piano_roll::Audition;
use prowave_project::ProjectDoc;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The layout of the worklet's state: `f64` values at these places.
pub(crate) mod state {
    /// The number of the last transport message the worklet has taken.
    pub const ACK: usize = 0;
    pub const PLAYING: usize = 1;
    pub const POSITION_BEATS: usize = 2;
    pub const MASTER_L: usize = 3;
    pub const MASTER_R: usize = 4;
    /// How many tracks follow.
    pub const TRACKS: usize = 5;
    /// Frames rendered since the worklet started.
    pub const FRAMES: usize = 6;
    pub const UNDERRUNS: usize = 7;
    /// Then a left and a right peak per track.
    pub const PEAKS: usize = 8;
    /// Tracks whose meters are reported.
    pub const MAX_TRACKS: usize = 256;
    pub const LEN: usize = PEAKS + 2 * MAX_TRACKS;
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum ToWorklet {
    /// The whole project. `media` pairs each audio path of the document with the path its
    /// bytes were sent under; `rev` is the project's song revision.
    Project {
        doc: Box<ProjectDoc>,
        media: Vec<(String, PathBuf)>,
        rev: u64,
    },
    Seek {
        beat: f64,
        id: u32,
    },
    Play {
        playing: bool,
        id: u32,
    },
    NoteOn {
        pitch: u8,
        vel: u8,
        track: u16,
    },
    NoteOff {
        pitch: u8,
    },
    Control {
        track: u16,
        number: u8,
        value: u16,
    },
}

impl ToWorklet {
    pub fn audition(ev: &Audition) -> Self {
        match *ev {
            Audition::On { pitch, vel, track } => ToWorklet::NoteOn { pitch, vel, track },
            Audition::Off { pitch } => ToWorklet::NoteOff { pitch },
            Audition::Control {
                track,
                number,
                value,
            } => ToWorklet::Control {
                track,
                number,
                value,
            },
        }
    }
}

/// Something to send to the worklet.
pub(crate) enum Out {
    /// A file's bytes, sent once, before the project that names it.
    Media(PathBuf, Arc<[u8]>),
    Message(String),
}

/// How often the project is compared with what the worklet has, in seconds. A change of the
/// song's revision is sent at once.
const CHECK_EVERY: f64 = 0.04;

#[derive(Default)]
pub(crate) struct Link {
    sent_doc: String,
    sent_rev: Option<u64>,
    checked: f64,
    sent_media: HashSet<PathBuf>,
    /// The transport as last sent or heard, to tell what the user changed.
    playing: bool,
    position: f64,
    /// The number of the last transport message.
    sent_id: u32,
}

impl Link {
    fn message(out: &mut Vec<Out>, message: &ToWorklet) {
        match serde_json::to_string(message) {
            Ok(json) => out.push(Out::Message(json)),
            Err(e) => tracing::warn!("cannot tell the audio worklet: {e}"),
        }
    }

    /// What has changed since the last call. `now` is in seconds; `read` gives a media file's
    /// bytes.
    pub fn outgoing(
        &mut self,
        p: &Project,
        now: f64,
        read: impl Fn(&Path) -> Option<Arc<[u8]>>,
    ) -> Vec<Out> {
        let mut out = Vec::new();
        if self.sent_rev != Some(p.song_rev) || now - self.checked >= CHECK_EVERY {
            self.checked = now;
            // The worklet cannot follow a tempo: it gets the copies made here, as plain audio.
            let played = crate::loops::as_played(p);
            let (mut doc, media) = crate::project_io::to_doc(&played);
            // The worklet owns the playhead; a moving one is not a change of the project.
            doc.position_beats = 0.0;
            let json = serde_json::to_string(&doc).unwrap_or_default();
            if self.sent_rev != Some(p.song_rev) || json != self.sent_doc {
                for m in &media {
                    if !self.sent_media.contains(&m.source) {
                        if let Some(bytes) = read(&m.source) {
                            out.push(Out::Media(m.source.clone(), bytes));
                            self.sent_media.insert(m.source.clone());
                        }
                    }
                }
                let media = media.into_iter().map(|m| (m.zip_path, m.source)).collect();
                Self::message(
                    &mut out,
                    &ToWorklet::Project {
                        doc: Box::new(doc),
                        media,
                        rev: p.song_rev,
                    },
                );
                self.sent_rev = Some(p.song_rev);
                self.sent_doc = json;
            }
        }
        if p.position_beats != self.position {
            self.position = p.position_beats;
            self.sent_id = self.sent_id.wrapping_add(1);
            Self::message(
                &mut out,
                &ToWorklet::Seek {
                    beat: p.position_beats,
                    id: self.sent_id,
                },
            );
        }
        if p.playing != self.playing {
            self.playing = p.playing;
            self.sent_id = self.sent_id.wrapping_add(1);
            Self::message(
                &mut out,
                &ToWorklet::Play {
                    playing: p.playing,
                    id: self.sent_id,
                },
            );
        }
        out
    }

    /// Takes the worklet's state: the playhead moves, and a transport the worklet stopped
    /// stops here. Nothing is taken while the worklet has not seen the last transport message,
    /// or the user has moved on since it was read.
    pub fn incoming(&mut self, p: &mut Project, values: &[f64]) {
        if values.len() < state::PEAKS || values[state::ACK] != f64::from(self.sent_id) {
            return;
        }
        if p.position_beats == self.position && values[state::POSITION_BEATS].is_finite() {
            p.position_beats = values[state::POSITION_BEATS];
            self.position = p.position_beats;
        }
        if p.playing && self.playing && values[state::PLAYING] == 0.0 {
            p.playing = false;
            self.playing = false;
        }
    }

    /// The worklet's meters: each track's peaks and the master's.
    pub fn meters(values: &[f64], tracks: usize) -> (Vec<(f32, f32)>, (f32, f32)) {
        let at = |i: usize| values.get(i).copied().unwrap_or(0.0) as f32;
        let reported = (at(state::TRACKS) as usize).min(state::MAX_TRACKS);
        let peaks = (0..tracks)
            .map(|t| {
                if t < reported {
                    (at(state::PEAKS + 2 * t), at(state::PEAKS + 2 * t + 1))
                } else {
                    (0.0, 0.0)
                }
            })
            .collect();
        (peaks, (at(state::MASTER_L), at(state::MASTER_R)))
    }
}
