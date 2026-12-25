//! The strips in the Atmos room, through the whole core.

use super::*;
use crate::routing::{AutoPoint, AutoTarget};
use prowave_spatial::{Monitor, Placement, Role, Setup, StripSetup};
use rtrb::Consumer;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

struct Rig {
    core: EngineCore,
    tx: Producer<Command>,
    /// What was replaced is kept until the test ends.
    _garbage: Consumer<Garbage>,
}

impl Rig {
    fn new(tracks: usize) -> Self {
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let (gtx, grx) = rtrb::RingBuffer::new(64);
        let mut rig = Self {
            core: EngineCore::new(48_000, rx, gtx, Arc::new(Shared::new())),
            tx,
            _garbage: grx,
        };
        let notes = (0..tracks)
            .map(|t| NoteEvent {
                track: t as u16,
                start_beat: 0.0,
                end_beat: 64.0,
                pitch: 57 + 4 * t as u8,
                vel: 100,
            })
            .collect();
        let song = Song::new(notes, vec![TrackMix::default(); tracks]);
        rig.send(Command::SetSong(Box::new(song)));
        rig
    }

    fn send(&mut self, command: Command) {
        assert!(self.tx.push(command).is_ok());
    }

    fn atmos(&mut self, monitor: Monitor, strips: Vec<StripSetup>) {
        let setup = Setup {
            active: true,
            monitor,
            strips,
        };
        self.send(Command::Spatial(SpatialCommand::Setup(Box::new(setup))));
    }

    /// A ring for the master of `objects` object channels.
    fn capture(&mut self, objects: usize, frames: usize) -> Consumer<f32> {
        let (tx, rx) = rtrb::RingBuffer::new(SpatialCapture::width(objects) * frames);
        let capture = SpatialCapture {
            frames: tx,
            objects,
            dropped: Arc::new(AtomicU64::new(0)),
        };
        self.send(Command::Spatial(SpatialCommand::Capture(Some(Box::new(
            capture,
        )))));
        rx
    }

    fn play(&mut self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        self.core.drain_commands();
        let core = &mut self.core;
        assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
        out
    }
}

fn object(first: u8, position: [f32; 3]) -> StripSetup {
    StripSetup {
        placement: Placement {
            role: Role::Object,
            position,
            stereo: false,
            ..Placement::default()
        },
        first_object: first,
    }
}

fn side_level(out: &[f32], side: usize) -> f32 {
    out.iter().skip(side).step_by(2).map(|v| v * v).sum::<f32>()
}

#[test]
fn strips_nobody_placed_sound_the_same_with_atmos_on() {
    let play = |atmos: bool| {
        let mut rig = Rig::new(2);
        if atmos {
            rig.atmos(Monitor::Stereo, Vec::new());
        }
        rig.send(Command::Play);
        rig.play(2048)
    };
    let (dry, room) = (play(false), play(true));
    assert!(side_level(&dry, 0) > 0.1);
    for (a, b) in dry.iter().zip(&room) {
        assert!((a - b).abs() < 1e-6);
    }
}

#[test]
fn a_placed_object_leaves_its_side_and_its_pan_knob_behind() {
    for monitor in [Monitor::Stereo, Monitor::Binaural] {
        let mut rig = Rig::new(1);
        rig.send(Command::SetStereoPan {
            track: 0,
            width: Some(1.0),
        });
        rig.send(Command::SetTrackMix {
            track: 0,
            mix: TrackMix {
                pan: -1.0,
                ..TrackMix::default()
            },
        });
        rig.atmos(monitor, vec![object(0, [1.0, 1.0, 0.0])]);
        rig.send(Command::Play);
        let out = rig.play(4096);
        let (l, r) = (side_level(&out, 0), side_level(&out, 1));
        // Around the head low notes reach both ears almost alike.
        let more = if monitor == Monitor::Stereo {
            100.0
        } else {
            1.05
        };
        assert!(r > 0.1 && r > l * more, "{monitor:?}: {l} {r}");
    }
}

#[test]
fn a_render_takes_the_bed_and_each_object_where_automation_moved_it() {
    let mut rig = Rig::new(2);
    rig.atmos(
        Monitor::Binaural,
        vec![StripSetup::default(), object(0, [-1.0, 1.0, 0.0])],
    );
    // One beat is half a second at 120 bpm: x sweeps from left to right over it.
    rig.send(Command::SetAutomation(vec![AutoLane {
        track: 1,
        target: AutoTarget::Position { axis: 0 },
        follow: true,
        offset: 0.0,
        points: vec![AutoPoint::new(0.0, -1.0), AutoPoint::new(1.0, 1.0)],
    }
    .sanitized()]));
    rig.send(Command::Play);
    let mut ring = rig.capture(1, 24_000);
    rig.play(24_000);
    let width = SpatialCapture::width(1);
    let mut frames = Vec::new();
    while let Ok(v) = ring.pop() {
        frames.push(v);
    }
    assert_eq!(frames.len(), width * 24_000);
    let x_at = |frame: usize| frames[frame * width + 11];
    assert!((x_at(0) + 1.0).abs() < 0.01);
    assert!(x_at(12_000).abs() < 0.01);
    assert!(x_at(23_999) > 0.99);
    // The first track is in the bed (L and R), the second only in its object.
    let energy = |at: usize| frames.chunks(width).map(|f| f[at] * f[at]).sum::<f32>();
    assert!(energy(0) > 1.0 && energy(1) > 1.0);
    assert!((2..10).all(|ch| energy(ch) == 0.0));
    assert!(energy(10) > 1.0);
}
