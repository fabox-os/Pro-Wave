# How fast Pro Wave is

Measurements of 2026-12-23 on a four-core x86-64 virtual machine with 15 GB of memory. Another
computer gives other numbers; what carries over is the comparison. Logic Pro runs on macOS only
and has not been compared. The speed of this machine varies by up to 1.8 times between identical
runs, so only numbers measured side by side compare well.

## Against REAPER

REAPER 7.86 (Linux, evaluation) and Pro Wave render the same songs offline to a 24-bit WAVE file
at 48 kHz:

- **plain:** one stereo file per audio track, all at unity;
- **effects:** the same, with an EQ (three bands), a compressor and a send on every track, and a
  reverb on the bus. Pro Wave uses Channel EQ, Compressor and ChromaVerb; REAPER uses ReaEQ,
  ReaComp and ReaVerbate. They are comparable, not the same: REAPER's are light, and the two
  outputs differ by about 1 dB in level.

Time to render (best of 5), Pro Wave with **Processing Threads** on Automatic (four). For Pro
Wave it is the render alone. REAPER is timed from outside: its run minus its run of an empty
song, so that starting it is not counted, but opening the song is.

| Song | Pro Wave | REAPER | Pro Wave takes |
|---|---|---|---|
| 16 tracks of 60 s, plain | 1.11 s | 0.95 s | 1.2 times as long |
| 16 tracks of 60 s, effects | 3.36 s (18 times real time) | 1.31 s (46 times) | 2.6 times as long |
| 64 tracks of 30 s, plain | 1.68 s | 1.28 s | 1.3 times as long |
| 64 tracks of 30 s, effects | 4.77 s (6.3 times real time) | 1.96 s (15 times) | 2.4 times as long |

The plain songs come out with the same peak and RMS level in both programs, so the two did the
same work.

What the mixer rewrite of December 2026 gained, the shipped build before and after run in turns
(best of 5; the output is the same to the last bit):

| Song | Before | After, Automatic | After, 1 thread |
|---|---|---|---|
| 16 tracks, plain | 1.24 s | 1.07 s | 1.07 s |
| 16 tracks, effects | 7.84 s | 2.93 s | 3.81 s |
| 64 tracks, plain | 2.10 s | 1.83 s | 1.96 s |
| 64 tracks, effects | 12.28 s | 4.72 s | 5.72 s |

The 1 thread column is from a second series, run after the first.

To repeat it, get REAPER from reaper.fm, unpack it outside the repository and run:

```sh
cargo xtask reaper-bench --reaper /path/to/REAPER/reaper --tracks 16 --seconds 60 --runs 5
```

`--threads N` sets Pro Wave's Processing Threads. Without a display, put `xvfb-run -a` in front.
Linux only. The command builds the release program, makes the source files in
`target/reaper-bench`, builds the REAPER song with a script and prints both results.
`prowave --mix-bench <folder> <tracks> <seconds> <plain|fx> [threads]` renders one song and also
prints a hash of the float mix, to compare two builds to the last bit.

## Processing Threads

**Settings > Audio > Processing Threads** says how many threads mix the tracks (Automatic: one
per core). The effects and sends of each track run on any of them; the sources, the sums and the
master bus stay on one, and an Aux waits for the tracks that feed it.

Songs with effects, median of 10 runs in turns:

| Song | 1 thread | 2 threads | 4 threads |
|---|---|---|---|
| 16 tracks | 3.98 s | 3.49 s | 3.51 s |
| 64 tracks | 5.64 s | 4.98 s | 4.88 s |

That is 1.13 to 1.16 times faster, for more processor time: a helper keeps looking for work
during a bounce, so that it is awake for the next segment. At 1 thread Pro Wave uses about as
much processor time as REAPER (16 tracks: 4.4 s against 4.6 s; 64 tracks: 8.2 s against 7.0 s);
at 4 threads it uses 13 s and 22 s. The four virtual cores of this machine also do less than four
cores: four renders side by side each take 1.25 to 1.4 times as long as one alone.

## Where the time goes

Instructions (Callgrind) of 16 tracks of 5 s with effects, at 1 thread:

| Part | Share |
|---|---|
| strips and mixer (sends, sums, the frame-by-frame sources) | 26 % |
| reading the audio files | 19 % |
| ChromaVerb | 15 % |
| Channel EQ | 13 % |
| around the effects (bypass, side chain, dispatch at every sample) | 9 % |
| Compressor | 8 % |
| the rest | 10 % |

- **The mixer works in segments.** Each track with effects or sends runs over up to 256 frames
  at once. The sources are still played frame by frame, and each effect still takes one sample at
  a time.
- **The instruments are small.** 48 synthesizer voices on 16 tracks take about 5 % of one
  processor.
- **The next gains** would be ChromaVerb and the effects in blocks, so that the compiler can
  vectorise them, and block reading of the sources. The convolution reverb, the effects' FFT and
  Breakwater's filters are already written that way, on stable Rust with no `unsafe`.

## In the browser

One thread does everything there, and Processing Threads is hidden ([`WEB.md`](WEB.md) has the
playback measurements). The browser figures below date from before the mixer worked in segments
and have not been measured again. The build
turns on WebAssembly's 128-bit vector instructions. The engine alone, rendering 20 s of the
16-track song with effects in Chromium, took a median of 3.8 s with them and 4.3 s without (six
runs each, 3.2 to 4.8 s against 3.8 to 4.9 s): about a tenth faster, with identical peaks.
