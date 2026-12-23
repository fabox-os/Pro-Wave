//! One song that uses every path of the mixer at once: audio clips, synth notes, effects,
//! sends before and after the fader and pan, buses, Aux strips in a chain, a strip that hears a
//! bus, a side chain, delay compensation, automation, the master bus and the transport moving.
//! The same song must give the same bits however it is rendered.

use super::strip::MAX_SEGMENT;
use super::*;
use crate::fx::{Chain, Fx, FxKind, Pdc};
use crate::routing::{AutoTarget, SendSpec, SendTap};
use crate::send_pdc::SendDelays;

const SR: u32 = 48_000;
const BLOCKS: usize = 48;
const CLIP_FRAMES: u64 = BLOCKS as u64 * 1024;

/// What the song holds beyond its audio tracks.
#[derive(Clone, Copy, Default)]
pub(super) struct Extras {
    /// Volume, pan, send and effect automation.
    pub automation: bool,
    /// A gate on a track keyed by a bus that later strips still feed.
    pub side_chain: bool,
    /// A gate on an Aux strip and a compressor on the master keyed by buses that are complete
    /// when they run.
    pub late_key: bool,
    /// An effect tap on this strip.
    pub tap: Option<u16>,
}

pub(super) struct Rig {
    pub core: EngineCore,
    pub tx: Producer<Command>,
    _trash: rtrb::Consumer<Garbage>,
    tapped: Option<rtrb::Consumer<[f32; 2]>>,
}

fn noise(seed: u32) -> impl FnMut() -> f32 {
    let mut x = seed.wrapping_mul(0x9e37_79b9) | 1;
    move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as f32 / u32::MAX as f32 - 0.5
    }
}

fn fx(kind: FxKind, set: &[(usize, f32)]) -> Fx {
    let mut p = kind.defaults();
    for &(i, v) in set {
        p[i] = v;
    }
    Fx::new(kind, p, false, SR as f32)
}

fn send(bus: u16, level: f32, pre: bool, tap: SendTap) -> SendSpec {
    SendSpec {
        bus,
        level,
        pre,
        tap,
    }
}

impl Rig {
    fn push(&mut self, command: Command) {
        assert!(self.tx.push(command).is_ok(), "the queue is full");
        self.core.take_commands();
    }

    pub(super) fn new(tracks: u16, extras: Extras) -> Self {
        let (tx, rx) = rtrb::RingBuffer::new(1024);
        let (gtx, trash) = rtrb::RingBuffer::new(1024);
        let mut core = EngineCore::new(SR, rx, gtx, Arc::new(Shared::new()));
        // Overs are kept: clipping would hide differences.
        core.keep_overs();
        let mut rig = Self {
            core,
            tx,
            _trash: trash,
            tapped: None,
        };
        let mut producers = Vec::new();
        let mut clips = Vec::new();
        for t in 0..tracks {
            let (producer, consumer) = rtrb::RingBuffer::new(BLOCKS + 1);
            producers.push((t, producer));
            clips.push(AudioClip::new(
                t,
                0.01 * f64::from(t % 5),
                CLIP_FRAMES,
                ClipEdit {
                    gain_db: -f32::from(t % 3),
                    fade_in_beats: 0.2,
                    ..ClipEdit::default()
                },
                consumer,
                Arc::new(ClipShared::default()),
            ));
        }
        // The last strips: two Aux strips in a chain, and a strip that hears bus 2.
        let strips = usize::from(tracks) + 3;
        let notes = (0..24)
            .map(|i| NoteEvent {
                start_beat: f64::from(i) * 0.11,
                end_beat: f64::from(i) * 0.11 + 0.3,
                pitch: 40 + (i * 7 % 40) as u8,
                vel: 90,
                track: (i % u32::from(tracks)) as u16,
            })
            .collect();
        let mix = (0..strips)
            .map(|t| TrackMix {
                gain_db: -2.0 - (t % 7) as f32,
                pan: (t % 5) as f32 * 0.4 - 0.8,
                ..TrackMix::default()
            })
            .collect();
        rig.push(Command::SetSong(Box::new(
            Song::new(notes, mix).with_clips(clips),
        )));
        for (t, producer) in &mut producers {
            let mut hiss = noise(u32::from(*t) + 7);
            let gen = rig.core.song.clips[usize::from(*t)].gen;
            for b in 0..BLOCKS {
                let mut data = [0.0; 2048];
                for (i, pair) in data.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let n = (b * 1024 + i) as f32;
                    let tone = (n * 0.01 * (1.0 + f32::from(*t))).sin();
                    // Loud and quiet by turns, so the compressors and the gate move.
                    let level = if (b + usize::from(*t)) % 4 < 2 {
                        0.4
                    } else {
                        0.02
                    };
                    pair[0] = level * (tone + hiss());
                    pair[1] = level * (tone + hiss());
                }
                let block = Block {
                    gen,
                    start: b as u64 * 1024,
                    frames: 1024,
                    data,
                };
                assert!(producer.push(block).is_ok());
            }
        }
        rig.strips(tracks, extras);
        rig
    }

    fn strips(&mut self, tracks: u16, extras: Extras) {
        let independent = SendTap {
            before_pan: false,
            pan: Some(0.6),
        };
        let before_pan = SendTap {
            before_pan: true,
            pan: None,
        };
        for t in 0..tracks {
            // One strip in seven stays plain: no effect, no send.
            if t % 7 == 6 {
                continue;
            }
            let mut inserts = vec![
                fx(FxKind::ChannelEq, &[(6, 3.0), (14, -4.0), (26, 2.0)]),
                fx(
                    FxKind::Compressor,
                    &[(0, -20.0), (6, f32::from(t % 6)), (4, 3.0)],
                ),
            ];
            if t == 1 {
                inserts.push(fx(FxKind::Delay, &[]));
                inserts.push(fx(FxKind::Reverb, &[]));
            }
            if t == 2 && extras.side_chain {
                inserts.push(fx(FxKind::Gate, &[(0, -30.0), (5, 3.0)]));
            }
            if t == 3 {
                inserts.push(fx(FxKind::Limiter, &[(0, 6.0)]));
                inserts.push(fx(FxKind::MultiComp, &[(0, -30.0), (1, 4.0)]));
            }
            self.push(Command::SetInserts {
                track: t,
                chain: Box::new(Chain::new(inserts)),
            });
            let mut route = Route::default();
            route.sends[0] = send(1, 0.3 + f32::from(t % 3) * 0.1, false, SendTap::default());
            if t % 2 == 0 {
                route.sends[1] = send(2, 0.5, true, SendTap::default());
            }
            if t % 3 == 0 {
                route.sends[2] = send(1, 0.2, false, independent);
                route.sends[3] = send(2, 0.25, false, before_pan);
            }
            if t % 5 == 4 {
                route.output = 3;
            }
            self.push(Command::SetRoute { track: t, route });
            if t % 4 == 1 {
                let mut delays = SendDelays::default();
                delays.slots[0] = 37;
                self.push(Command::SetPdc {
                    track: t,
                    pdc: Box::new(Pdc::new(11, 23).with_sends(&delays)),
                });
            }
        }
        self.push(Command::SetStereoPan {
            track: 3,
            width: Some(0.5),
        });
        // Aux from bus 1 into bus 3, an Aux from bus 3, and a strip that hears bus 2.
        let (first, second, hears) = (tracks, tracks + 1, tracks + 2);
        let mut reverb = vec![fx(FxKind::ChromaVerb, &[])];
        if extras.late_key {
            reverb.push(fx(FxKind::Gate, &[(0, -30.0), (5, 2.0)]));
        }
        self.push(Command::SetInserts {
            track: first,
            chain: Box::new(Chain::new(reverb)),
        });
        let mut route = Route {
            bus_in: 1,
            ..Route::default()
        };
        self.push(Command::SetRoute {
            track: first,
            route,
        });
        route.bus_in = 3;
        self.push(Command::SetRoute {
            track: second,
            route,
        });
        let mut route = Route {
            input_bus: 2,
            ..Route::default()
        };
        route.sends[0] = send(3, 0.4, false, SendTap::default());
        self.push(Command::SetRoute {
            track: hears,
            route,
        });
        let mut master = vec![fx(FxKind::ChannelEq, &[(10, 2.0)])];
        if extras.late_key {
            master.push(fx(FxKind::Compressor, &[(0, -30.0), (12, 1.0)]));
        }
        self.push(Command::SetMasterInserts(Box::new(Chain::new(master))));
        if let Some(track) = extras.tap {
            let (frames, tapped) = rtrb::RingBuffer::new(1 << 16);
            self.tapped = Some(tapped);
            let tap = FxTap {
                track,
                slot: u8::from(track != crate::MASTER_TRACK),
                sink: CaptureSink {
                    frames,
                    dropped: Arc::default(),
                },
            };
            self.push(Command::SetFxTap(Some(Box::new(tap))));
        }
        if extras.automation {
            let lane = |track, target, from: f32, to: f32| AutoLane {
                track,
                target,
                follow: true,
                offset: 0.0,
                points: vec![
                    AutoPoint::new(0.1, from),
                    AutoPoint::new(0.4, to),
                    AutoPoint::new(0.9, from),
                ],
            };
            let lanes = vec![
                lane(0, AutoTarget::Volume, -20.0, 2.0),
                lane(1, AutoTarget::Pan, -1.0, 1.0),
                lane(2, AutoTarget::Send { slot: 0 }, 0.0, 1.0),
                lane(4, AutoTarget::Fx { slot: 1, param: 0 }, 0.2, 0.9),
                lane(first, AutoTarget::Volume, -6.0, -30.0),
            ];
            self.push(Command::SetAutomation(lanes));
        }
    }

    /// Renders with callbacks of the sizes of `chunks` in turn, moving a fader, muting,
    /// jumping and clicking on the way.
    pub(super) fn render(&mut self, frames: usize, chunks: &[usize]) -> Vec<f32> {
        self.push(Command::SetMetronome { on: true });
        self.push(Command::Play);
        let mut out = vec![0.0; frames * 2];
        let mut done = 0;
        let mut turn = 0;
        let mut events = 0;
        while done < frames {
            // The changes happen at the same frames whatever the callback size.
            let next = (events + 1) * 8_192;
            if done == events * 8_192 + 8_192 {
                events += 1;
                self.event(events);
                continue;
            }
            let n = chunks[turn % chunks.len()]
                .min(frames - done)
                .min(next - done);
            turn += 1;
            self.core.process(&mut out[done * 2..(done + n) * 2]);
            done += n;
        }
        out
    }

    fn event(&mut self, at: usize) {
        match at {
            1 => self.push(Command::SetTrackMix {
                track: 0,
                mix: TrackMix {
                    gain_db: -9.0,
                    ..TrackMix::default()
                },
            }),
            2 => self.push(Command::SetTrackMix {
                track: 1,
                mix: TrackMix {
                    mute: true,
                    ..TrackMix::default()
                },
            }),
            3 => self.push(Command::SetTestTone {
                hz: 440.0,
                gain: 0.1,
            }),
            4 => self.push(Command::SetCycle {
                on: true,
                start_beat: 0.2,
                end_beat: 1.6,
            }),
            _ => {}
        }
    }
}

fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|s| s.to_bits()).collect()
}

/// What a render of the song puts out and what its tap heard, with segments of at most
/// `segment` frames, `threads` processing threads and callbacks of the sizes of `chunks`.
fn play(extras: Extras, segment: usize, threads: usize, chunks: &[usize]) -> (Vec<u32>, Vec<u32>) {
    let mut rig = Rig::new(20, extras);
    rig.core.segment.limit = segment;
    rig.push(Command::SetPool(Pool::new(threads, None)));
    let out = rig.render(40_000, chunks);
    let pool = rig.core.pool.as_ref().unwrap();
    assert_eq!(pool.threads(), threads);
    // Guards against a test that never leaves the audio thread. The early side chain makes
    // every segment one frame long, which is not shared.
    assert_eq!(
        pool.sent > 0,
        threads > 1 && segment > 1 && !extras.side_chain
    );
    let mut heard = Vec::new();
    while let Some(Ok(frame)) = rig.tapped.as_mut().map(|t| t.pop()) {
        heard.extend(frame);
    }
    (bits(&out), bits(&heard))
}

fn assert_segments_change_nothing(extras: Extras) {
    let (frame_by_frame, heard) = play(extras, 1, 1, &[512]);
    assert!(frame_by_frame.iter().any(|&s| s != 0));
    assert_eq!(extras.tap.is_some(), heard.iter().any(|&s| s != 0));
    for threads in [1, 2, 4] {
        for chunks in [&[512][..], &[480, 7, 1024, 256]] {
            let (out, tapped) = play(extras, MAX_SEGMENT, threads, chunks);
            let differs = out.iter().zip(&frame_by_frame).position(|(a, b)| a != b);
            assert_eq!(differs, None, "{threads} threads, chunks {chunks:?}");
            assert_eq!(tapped, heard, "tap, {threads} threads, chunks {chunks:?}");
        }
    }
}

#[test]
fn segments_mix_the_same_bits_as_single_frames() {
    assert_segments_change_nothing(Extras {
        tap: Some(1),
        ..Extras::default()
    });
}

#[test]
fn automation_moves_at_the_same_frame_in_segments() {
    assert_segments_change_nothing(Extras {
        automation: true,
        tap: Some(crate::MASTER_TRACK),
        ..Extras::default()
    });
}

#[test]
fn side_chains_hear_the_same_frames_in_segments() {
    for late_key in [false, true] {
        assert_segments_change_nothing(Extras {
            automation: true,
            side_chain: !late_key,
            late_key,
            ..Extras::default()
        });
    }
}

#[test]
fn sharing_the_strips_between_threads_does_not_allocate() {
    let mut rig = Rig::new(
        20,
        Extras {
            automation: true,
            ..Extras::default()
        },
    );
    rig.push(Command::SetPool(Pool::new(4, None)));
    rig.push(Command::Play);
    let mut out = vec![0.0; 1024];
    for _ in 0..64 {
        // The helpers check their own threads.
        assert_no_alloc::assert_no_alloc(|| rig.core.process(&mut out));
    }
    assert!(rig.core.pool.as_ref().is_some_and(|p| p.sent > 0));
}

#[test]
fn replacing_the_pool_sends_the_old_one_back() {
    let (mut tx, rx) = rtrb::RingBuffer::new(8);
    let (gtx, mut garbage) = rtrb::RingBuffer::new(8);
    let mut core = EngineCore::new(SR, rx, gtx, Arc::new(Shared::new()));
    for threads in [3, 1] {
        assert!(tx.push(Command::SetPool(Pool::new(threads, None))).is_ok());
        core.take_commands();
    }
    assert!(matches!(garbage.pop(), Ok(Garbage::Nothing)));
    assert!(matches!(garbage.pop(), Ok(Garbage::Pool(old)) if old.threads() == 3));
}
