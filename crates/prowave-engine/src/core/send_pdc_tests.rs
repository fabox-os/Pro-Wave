//! Sends and pad sends wait for the bus they play into.

use super::*;
use crate::drum_machine::{default_kit, DrumMachine, NO_CHANNEL, PADS};
use crate::fx::{Chain, Fx, FxKind};
use crate::{Pdc, SendDelays, SendTap};
use std::sync::Arc;

struct Rig {
    core: EngineCore,
    tx: Producer<Command>,
}

impl Rig {
    fn new(tracks: usize) -> Self {
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let (gtx, grx) = rtrb::RingBuffer::new(64);
        // The replaced state is kept until the test ends.
        std::mem::forget(grx);
        let mut rig = Self {
            core: EngineCore::new(48_000, rx, gtx, Arc::new(Shared::new())),
            tx,
        };
        let song = Song::new(vec![], vec![TrackMix::default(); tracks]);
        rig.send(Command::SetSong(Box::new(song)));
        rig
    }

    fn send(&mut self, command: Command) {
        assert!(self.tx.push(command).is_ok());
    }

    fn route(&mut self, track: u16, route: Route) {
        self.send(Command::SetRoute { track, route });
    }

    fn pdc(&mut self, track: u16, pdc: Pdc) {
        self.send(Command::SetPdc {
            track,
            pdc: Box::new(pdc),
        });
    }

    /// The left side of the Stereo Out for one click into the strips of `tracks` at frame 0.
    fn click(&mut self, tracks: &[usize]) -> Vec<f64> {
        self.core.drain_commands();
        let core = &mut self.core;
        (0..600)
            .map(|frame| {
                if frame == 0 {
                    for &t in tracks {
                        core.in_l[t] = 0.25;
                        core.in_r[t] = 0.25;
                        core.touched[t] = true;
                        core.dirty.push(t as u16);
                    }
                }
                assert_no_alloc::assert_no_alloc(|| core.mix_strips().0)
            })
            .collect()
    }
}

fn to_bus(bus: u16) -> [SendSpec; MAX_SENDS] {
    let mut sends = [SendSpec::default(); MAX_SENDS];
    sends[0] = SendSpec {
        bus,
        level: 0.75,
        pre: false,
        tap: Default::default(),
    };
    sends
}

fn heard_at(out: &[f64]) -> Vec<usize> {
    out.iter()
        .enumerate()
        .filter(|(_, x)| x.abs() > 1e-4)
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn a_send_waits_for_its_bus() {
    let mut rig = Rig::new(2);
    rig.route(
        0,
        Route {
            sends: to_bus(1),
            ..Route::default()
        },
    );
    rig.route(
        1,
        Route {
            bus_in: 1,
            ..Route::default()
        },
    );
    let delays = SendDelays {
        slots: [100, 0, 0, 0, 0, 0, 0, 0],
        pads: Vec::new(),
    };
    rig.pdc(0, Pdc::new(0, 0).with_sends(&delays));
    // Straight out at once, and through the send 100 samples later.
    assert_eq!(heard_at(&rig.click(&[0])), [0, 100]);
}

/// Track 0 feeds bus 1, which track 1 hears and passes on, 64 samples late, to bus 2; track 2
/// feeds bus 2 too. The compensation delays track 2's send and both arrive together.
#[test]
fn a_strip_fed_from_a_bus_that_feeds_another_is_lined_up() {
    let run = |wait: u32| {
        let mut rig = Rig::new(4);
        rig.route(
            0,
            Route {
                output: 1,
                ..Route::default()
            },
        );
        rig.route(
            1,
            Route {
                input_bus: 1,
                output: 2,
                ..Route::default()
            },
        );
        rig.route(
            2,
            Route {
                output: 2,
                ..Route::default()
            },
        );
        rig.route(
            3,
            Route {
                bus_in: 2,
                ..Route::default()
            },
        );
        // Track 1's look-ahead, standing in as a delay after its fader.
        rig.pdc(1, Pdc::new(0, 64));
        rig.pdc(2, Pdc::new(0, wait as usize));
        let out = rig.click(&[0, 2]);
        rig.core.measure_latency();
        (heard_at(&out), rig.core.latency.input[3])
    };
    assert_eq!(run(0).0, [0, 64], "apart without compensation");
    let (at, input) = run(64);
    assert_eq!(at, [64]);
    assert_eq!(input, 64, "the reader of bus 2 hears it 64 samples late");
}

/// The pad plays into strip 1, so its send is that strip's and waits as any send does.
#[test]
fn a_drum_pad_send_waits_with_the_other_paths() {
    let run = |wait: u32, mute: bool| {
        let mut rig = Rig::new(0);
        let machine = DrumMachine::new(default_kit(), std::array::from_fn(|_| None), 48_000.0);
        let mix = TrackMix {
            mute,
            ..TrackMix::default()
        };
        rig.send(Command::SetSong(Box::new(Song::new(
            vec![],
            vec![TrackMix::default(), mix, TrackMix::default()],
        ))));
        rig.send(Command::SetTrackSoundFont {
            track: 0,
            player: Some(Box::new(SfPlayer::drum_machine(machine))),
        });
        let mut channels = [NO_CHANNEL; PADS];
        channels[0] = 1;
        rig.send(Command::SetDrumChannels { track: 0, channels });
        // Only the send is left in the mix: the pad's strip plays into a bus nothing hears.
        rig.route(
            1,
            Route {
                output: 3,
                sends: to_bus(1),
                ..Route::default()
            },
        );
        rig.route(
            2,
            Route {
                bus_in: 1,
                ..Route::default()
            },
        );
        if wait > 0 {
            let mut delays = SendDelays::default();
            delays.slots[0] = wait;
            rig.pdc(1, Pdc::new(0, 0).with_sends(&delays));
        }
        rig.send(Command::NoteOn {
            pitch: 36,
            vel: 127,
            track: 0,
        });
        let mut out = vec![0.0f32; 4_800 * 2];
        let core = &mut rig.core;
        assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
        out.iter().step_by(2).copied().collect::<Vec<_>>()
    };
    let start = |x: &[f32]| x.iter().position(|v| v.abs() > 1e-5);
    let (dry, late) = (run(0, false), run(480, false));
    let (a, b) = (
        start(&dry).expect("the pad"),
        start(&late).expect("the pad"),
    );
    assert_eq!(b, a + 480);
    assert_eq!(dry[a..a + 1000], late[b..b + 1000]);
    assert_eq!(start(&run(480, true)), None, "a muted pad sends nothing");
}

/// What the Aux strip hears of a send of a strip panned hard left with its fader at -6 dB.
#[test]
fn a_send_is_taken_where_its_tap_says_and_can_have_its_own_pan() {
    let heard = |pre: bool, tap: SendTap| {
        let mut rig = Rig::new(0);
        let strip = TrackMix {
            gain_db: -6.0206,
            pan: -1.0,
            ..TrackMix::default()
        };
        rig.send(Command::SetSong(Box::new(Song::new(
            vec![],
            vec![strip, TrackMix::default()],
        ))));
        let mut sends = to_bus(1);
        // Unity.
        sends[0].level = std::f32::consts::FRAC_1_SQRT_2;
        sends[0].pre = pre;
        sends[0].tap = tap;
        rig.route(
            0,
            Route {
                output: 3,
                sends,
                ..Route::default()
            },
        );
        rig.route(
            1,
            Route {
                bus_in: 1,
                ..Route::default()
            },
        );
        rig.core.drain_commands();
        // Past the smoothing of the fader.
        for _ in 0..2_000 {
            for i in 0..2 {
                rig.core.next_gains(i);
            }
        }
        rig.core.in_l[0] = 0.25;
        rig.core.in_r[0] = 0.25;
        rig.core.touched[0] = true;
        rig.core.dirty.push(0);
        let (l, r) = rig.core.mix_strips();
        (l as f32, r as f32)
    };
    let near = |a: (f32, f32), l: f32, r: f32| {
        assert!((a.0 - l).abs() < 1e-3 && (a.1 - r).abs() < 1e-3, "{a:?}");
    };
    let plain = SendTap::default();
    let fader_only = SendTap {
        before_pan: true,
        pan: None,
    };
    let right = SendTap {
        before_pan: false,
        pan: Some(1.0),
    };
    // Balance hard left: the left side 3 dB up, the right one silent.
    let up = std::f32::consts::SQRT_2;
    near(heard(true, plain), 0.25, 0.25);
    near(heard(false, plain), 0.125 * up, 0.0);
    near(heard(false, fader_only), 0.125, 0.125);
    near(heard(false, right), 0.0, 0.125 * up);
    near(heard(true, right), 0.0, 0.25 * up);
}

#[test]
fn a_side_chain_is_heard_in_time_with_the_strip_it_compresses() {
    // What the Stereo Out hears of track 1, compressed by the burst track 0 keys bus 1 with,
    // when track 1 waits `keyed` samples and track 0 `source` samples before their faders.
    let run = |keyed: usize, source: usize| {
        let mut rig = Rig::new(3);
        rig.route(
            0,
            Route {
                output: 1,
                ..Route::default()
            },
        );
        rig.pdc(0, Pdc::new(source, 0));
        let mut params = FxKind::Compressor.defaults();
        params[0] = -30.0;
        let key = FxKind::Compressor.ext().and_then(|k| k.key_param());
        params[key.expect("a side chain")] = 1.0;
        let comp = Fx::new(FxKind::Compressor, params, false, 48_000.0);
        rig.send(Command::SetInserts {
            track: 1,
            chain: Box::new(Chain::new(vec![comp])),
        });
        rig.pdc(1, Pdc::new(keyed, 0));
        rig.core.drain_commands();
        rig.core.measure_latency();
        let core = &mut rig.core;
        (0..1_000)
            .map(|frame| {
                let burst = if (100..300).contains(&frame) {
                    0.8
                } else {
                    0.0
                };
                for (t, x) in [(0, burst), (1, 0.25)] {
                    core.in_l[t] = x;
                    core.in_r[t] = x;
                    core.touched[t] = true;
                    core.dirty.push(t as u16);
                }
                assert_no_alloc::assert_no_alloc(|| core.mix_strips().0) as f32
            })
            .collect::<Vec<_>>()
    };
    let same_but_late = |late: &[f32], by: usize, dry: &[f32]| {
        dry.iter()
            .zip(&late[by..])
            .all(|(a, b)| (a - b).abs() < 1e-6)
    };
    let dry = run(0, 0);
    assert!(dry[299] < dry[99] * 0.5, "the burst ducks the strip");
    assert!(same_but_late(&run(100, 100), 100, &dry));
    // The bus fills well before the strip is heard: the key waits for it.
    assert!(same_but_late(&run(200, 50), 200, &dry));
}

#[test]
fn a_side_chain_on_the_stereo_out_waits_for_the_mix() {
    let run = |late: usize| {
        let mut rig = Rig::new(3);
        rig.route(
            0,
            Route {
                output: 1,
                ..Route::default()
            },
        );
        let mut params = FxKind::Compressor.defaults();
        params[0] = -30.0;
        let key = FxKind::Compressor.ext().and_then(|k| k.key_param());
        params[key.expect("a side chain")] = 1.0;
        let comp = Fx::new(FxKind::Compressor, params, false, 48_000.0);
        rig.send(Command::SetMasterInserts(Box::new(Chain::new(vec![comp]))));
        // Every path to the Stereo Out is `late`; the key bus fills at once.
        rig.pdc(1, Pdc::new(late, 0));
        rig.core.drain_commands();
        rig.core.measure_latency();
        let core = &mut rig.core;
        let mut heard = Vec::new();
        for frame in 0..1_000 {
            let burst = if (100..300).contains(&frame) {
                0.8
            } else {
                0.0
            };
            for (t, x) in [(0, burst), (1, 0.25)] {
                core.in_l[t] = x;
                core.in_r[t] = x;
                core.touched[t] = true;
                core.dirty.push(t as u16);
            }
            let mix = assert_no_alloc::assert_no_alloc(|| core.mix_strips());
            let mut out = [mix.0 as f32, 0.0];
            if let Some(chain) = core.master_chain.as_mut() {
                out[0] = chain
                    .process_keyed(out[0], out[0], &core.key_l, &core.key_r)
                    .0;
            }
            heard.push(out[0]);
        }
        heard
    };
    let dry = run(0);
    assert!(dry[299] < dry[99] * 0.5, "the burst ducks the mix");
    let late = run(150);
    assert!(dry[..850]
        .iter()
        .zip(&late[150..])
        .all(|(a, b)| (a - b).abs() < 1e-6));
}
