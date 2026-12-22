# How fast Pro Wave is

Measurements of 2026-12-22 on a four-core x86-64 virtual machine with 15 GB of memory. Another
computer gives other numbers; what carries over is the comparison. Logic Pro runs on macOS only
and has not been compared.

## Against REAPER

REAPER 7.86 (Linux, evaluation) and Pro Wave render the same songs offline to a 24-bit WAVE file
at 48 kHz:

- **plain:** one stereo file per audio track, all at unity;
- **effects:** the same, with an EQ (three bands), a compressor and a send on every track, and a
  reverb on the bus. Pro Wave uses Channel EQ, Compressor and ChromaVerb; REAPER uses ReaEQ,
  ReaComp and ReaVerbate. They are comparable, not the same: REAPER's are light, and the two
  outputs differ by about 1 dB in level.

Time to render (best of 3 to 5 runs). For Pro Wave it is the render alone. REAPER is timed from
outside: its run minus its run of an empty song, so that starting it is not counted, but opening
the song is.

| Song | Pro Wave | REAPER | Pro Wave takes |
|---|---|---|---|
| 16 tracks of 60 s, plain | 1.18 s | 1.05 s | about the same |
| 16 tracks of 60 s, effects | 9.22 s (6.5 times real time) | 1.44 s (42 times) | 6.4 times as long |
| 64 tracks of 30 s, plain | 2.30 s | 1.50 s | 1.5 times as long |
| 64 tracks of 30 s, effects | 17.49 s (1.7 times real time) | 2.39 s (12.5 times) | 7.3 times as long |

The plain songs come out with the same peak and RMS level in both programs, so the two did the
same work.

With effects Pro Wave is far behind, for two reasons. It renders the whole mix on **one thread**;
REAPER spreads the tracks over the four processors. And it uses about **2.3 to 2.7 times the
processor time** (16 tracks: 10.8 s against 4.6 s; 64 tracks: 20.9 s against 7.9 s; both counts
are of the whole run, and Pro Wave's includes reading the files and writing the result).

To repeat it, get REAPER from reaper.fm, unpack it outside the repository and run:

```sh
cargo xtask reaper-bench --reaper /path/to/REAPER/reaper --tracks 16 --seconds 60 --runs 5
```

Without a display, put `xvfb-run -a` in front. Linux only. The command builds the release
program, makes the source files in `target/reaper-bench`, builds the REAPER song with a script
and prints both results.

## Where the time goes

Instruction counts (Callgrind) of the 16-track songs above, and `cargo xtask dsp-bench`:

- **Effects dominate** a song that has them: of all instructions, the compressor takes 17 %,
  the reverb 12 %, the sends 11 % and the EQ 10 %.
- **The mixer is small.** 16 tracks of audio with no effects render at 50 to 60 times real time,
  and about a third of that is reading the files.
- **The instruments are small.** 48 synthesizer voices on 16 tracks take about 5 % of one
  processor.

So the mixer's per-frame loop and the instruments were not vectorised: they work one sample at
a time, and rewriting them in blocks would gain little. The convolution reverb, the effects'
FFT and Breakwater's filters are written so that the compiler vectorises them, on stable Rust
with no `unsafe`.

## In the browser

One thread does everything there ([`WEB.md`](WEB.md) has the playback measurements). The build
turns on WebAssembly's 128-bit vector instructions. The engine alone, rendering 20 s of the
16-track song with effects in Chromium, took a median of 3.8 s with them and 4.3 s without (six
runs each, 3.2 to 4.8 s against 3.8 to 4.9 s): about a tenth faster, with identical peaks.
