//! Times the DSP inner loops that are written so the compiler can use SIMD: the convolution
//! reverb, the Breakwater clipper's oversampling filters and the FFT. Each figure is the best of several runs, which is what the code can do
//! when nothing else gets in the way. Run in release, or with `cargo xtask dsp-bench`:
//! `cargo run --release -p prowave-engine --example kernel_bench`
use prowave_engine::{Convolver, Fx, FxKind};
use prowave_fx::dsp::Fft;
use std::hint::black_box;
use std::time::Instant;

const SR: usize = 48_000;
const RUNS: usize = 15;

/// The shortest time `f` takes, in seconds.
fn best(mut f: impl FnMut()) -> f64 {
    (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64()
        })
        .fold(f64::MAX, f64::min)
}

fn noise(len: usize) -> Vec<f32> {
    let mut state = 0x2545_F491u32;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32 / u32::MAX as f32) - 0.5
        })
        .collect()
}

fn main() {
    let input = noise(2 * SR);
    println!("convolution reverb, stereo, {SR} Hz, share of one core in real time:");
    for seconds in [0.5f32, 2.0, 6.0] {
        let len = (seconds * SR as f32) as usize;
        let ir: Vec<[f32; 2]> = noise(len)
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let v = v * (1.0 - i as f32 / len as f32) / 100.0;
                [v, -v]
            })
            .collect();
        let mut conv = Convolver::new(&ir);
        let time = best(|| {
            for pair in input.chunks(2) {
                black_box(conv.tick(pair[0], pair[1]));
            }
        });
        let audio = input.len() as f64 / 2.0 / SR as f64;
        println!("  {seconds:>4} s response: {:6.2} %", time / audio * 100.0);
    }
    println!("Breakwater clipper (four times oversampled), stereo, share of one core:");
    let kind = FxKind::SoftClip;
    let mut clipper = Fx::new(kind, kind.defaults(), false, SR as f32);
    let time = best(|| {
        for pair in input.chunks(2) {
            black_box(clipper.process(pair[0], pair[1]));
        }
    });
    let audio = input.len() as f64 / 2.0 / SR as f64;
    println!("  one instance: {:6.2} %", time / audio * 100.0);
    println!("FFT, forward and inverse, microseconds:");
    for n in [256, 1024, 4096, 16_384] {
        let fft = Fft::new(n);
        let source = noise(n);
        let (mut re, mut im) = (source.clone(), vec![0.0; n]);
        let repeats = 400_000 / n;
        let time = best(|| {
            for _ in 0..repeats {
                re.copy_from_slice(&source);
                im.fill(0.0);
                fft.process(&mut re, &mut im, false);
                fft.process(&mut re, &mut im, true);
                black_box((&re, &im));
            }
        });
        println!("  {n:>5} points: {:8.2}", time / repeats as f64 * 1e6);
    }
}
