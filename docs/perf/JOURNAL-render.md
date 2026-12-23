# Journal: render performance with effects

Append-only, one entry per iteration in the order they happened, failures included.

## Campaign frame

- Target: offline rendering with effects; the same engine for live playback.
- Metric (minimise): Pro Wave render seconds of `cargo xtask reaper-bench` on 16 tracks of 60 s
  and 64 tracks of 30 s, plain and effects. Verdict: the worst of the four.
- Noise: a difference under 5 % is noise.
- Guard rails: bit-identical output (the hash of the float mix printed by `--mix-bench`, and the
  24-bit file), audio-thread rules, the same output whatever the number of threads, wasm build,
  no new external dependency, 550 lines per file.
- Machine: 4 virtual cores, Intel Xeon 2.1 GHz with AVX2 and AVX-512 under KVM, 15 GB.

## Measurement

Core speed on this machine varies by up to 1.8 times between identical runs (nothing else
running, no steal time reported; pinning to a core does not help). So:

- parent and child runs are interleaved, and the best of each is compared;
- `screen`: 16x15 s and 64x8 s with effects, 15 pairs or more, built without LTO (incremental,
  `target/fast`), which is quick to make but is not the shipped profile;
- `Ir`: Callgrind instructions of 16 tracks of 5 s with effects, deterministic;
- the verdict of record is `reaper-bench` with the shipped release profile.

## 0. Baseline (commit a744f07), family: none

`reaper-bench`, best of 5, REAPER 7.86 under xvfb:

| Song | Pro Wave | REAPER | Ratio |
|---|---|---|---|
| 16x60 plain | 1.32 s | 1.07 s | 1.2 |
| 16x60 effects | 8.90 s | 1.46 s | 6.1 |
| 64x30 plain | 2.74 s | 1.53 s | 1.8 |
| 64x30 effects | 14.90 s | 2.01 s | 7.4 |

Spread of seven more runs of the same binary (best .. worst): 1.30 .. 2.04, 8.45 .. 9.93,
2.38 .. 3.62, 13.85 .. 19.58 s. Profile (instructions, effects song): the strips' own loop and
sends about 40 %, ChromaVerb 12 %, Compressor 10 %, Channel EQ 10 %; much of it values worked
out again at every sample. `Ir` = 10.04 G.

## 0b. Instrumentation, family: measure

`--mix-bench` prints `mix_hash`, the FNV-1a of the float mix, so that two builds are compared to
the last bit. Reference hashes: 16x60 plain d5539fb8b221e59b, effects 5a48df6738894435; 64x30
plain 7b9c508489bd8c7f, effects 285dcf4ce47e4a07.

## 1. Parent 0, family: stop working out the same value at every sample

Compressor: everything derived from the settings (filter coefficients by `exp`, rounded choices,
knee, ceiling) is worked out when they change; no logarithm for a level that is certainly under
the knee; no `powf` while there is no reduction, and once instead of three times otherwise.
Channel EQ: the Processing choice is rounded once. Oracle: the previous sample, kept in
`compressor_reference_tests.rs`, over every model.

- `Ir` 8.76 G (-13 %). Screen, 15 pairs: 16x15 1.904 → 1.735 s (1.09x), 64x8 3.659 → 2.827 s
  (1.29x). Hashes identical.
- The benchmark's tracks stay under the threshold, so the logarithm and the power are skipped
  for nearly every sample; on loud material only the coefficients are saved.

**Accepted.**

## 2. Parent 1, family: data layout — a segment at a time through each strip

The mixer worked a frame at a time across all strips: every frame it reloaded each strip's
route, gains, effects and filter memory. Now sources and plain strips are still played frame by
frame, but each strip with effects or sends runs over up to 256 frames at once
(`core/strip.rs`), effect after effect, and its sends and output are added afterwards in strip
order, so the float sums are the same (`core/segment.rs`).

A segment is cut to one frame where the sound needs it: an Atmos room, or a side chain whose
bus is still being fed by the keyed strip or a later one. An effect parameter moved by
automation ends the segment before its frame. Oracle: `scenario_tests.rs` renders one song with
all of these with segments of 1 and of 256 frames and odd callback sizes; before the change the
same song gave the same hashes as after it.

- Screen, 9 pairs: 16x15 effects 1.617 → 0.869 s (1.86x), 64x8 effects 3.368 → 1.792 s
  (1.87x). Full songs, 5 pairs, files bit-identical: 16x60 effects 5.95 → 3.61 s (1.64x),
  64x30 effects 9.98 → 6.50 s (1.53x); plain unchanged.
- `Ir` 8.76 → 6.47 G (-26 %); the plain song 17.52 → 17.37 G.
- The 64x8 plain screen read 9 % and then 19 % worse on its best run while its median and
  its instruction count were no worse: the noise of this machine on a 0.6 s render.

**Accepted.**

## 3. Parent 2, family: the strips on several threads

A user requirement on top of the campaign: the number of threads follows Logic's "Processing
Threads" (Settings > Audio: Automatic, then 1 to the number of cores), for live playback and
bounce; 1 is the single-thread path of entry 2. Strips whose buses are complete run on any
thread and are added in strip order, so the output does not depend on the count.

Four designs, screened on the full songs with effects (hashes equal to the baseline for all):

- **3a, a queue of two jobs per helper, fed one at a time by the audio thread.** 4 threads:
  0.70x (slower) on 16x15, 2 threads 1.04x. Rejected.
- **3b, a wave of strips shared out in advance by what each last took**, over single-producer
  rings. 4 threads no better than 1 (16x60 4.89 against 4.05 s, 64x30 6.80 against 6.50 s);
  helpers spinning longer did not settle it, nor did a fixed thread per strip. Timing inside
  showed about 2 s of 5 spent waiting: a helper the hypervisor has not scheduled holds up the
  strips dealt to it. Rejected.
- **3c, longer segments** (up to 512, 1024, 2048 frames with render blocks to match): no
  consistent gain at any thread count. Rejected.
- **3d, a wave left in slots that any thread takes from** (`core/pool.rs`, `core/slot.rs`): a
  late thread holds up only the strip it has. Each thread starts looking at its own place in
  the wave, so strips tend to stay on a core. **Accepted.**

The `unsafe` of 3d is one `Box` in an `AtomicPtr` (`core/slot.rs`, SAFETY notes, two tests,
also run under Miri). Portable: without threads (a browser, or the setting at 1) the serial
path runs and no slot is used.

Best of 5, interleaved with the parent, built without LTO:

| Song with effects | parent | 1 thread | 2 | 3 | 4 |
|---|---|---|---|---|---|
| 16x60 | 3.71 | 3.96 | 3.50 | 3.48 | 3.51 |
| 64x30 | 5.43 | 5.48 | 4.83 | 4.47 | 4.92 |

Songs without effects have no strip to share: 64x30 plain over 12 pairs, parent best 2.09 s,
one thread 2.06 s.

The gain is small, at the limit of the noise on 16 tracks. Two reasons, both measured:

- At one thread on 64x30, about half of the 6.3 s cannot be shared as the mixer stands: the
  sources played frame by frame (about 1.9 s), handing each strip its input and adding its
  output (0.6 s), and the reverb's Aux, which waits for every track (0.7 s).
- The four virtual cores are not four cores: four independent renders side by side each take
  1.25 to 1.4 times as long as one alone, and a small arithmetic loop scaled 1.8 times on four
  threads.

## 4. Parent 3, family: cheaper work per sample in the reverb

Timing each effect inside the 16-track song showed ChromaVerb as the largest, about a third of
the render, then Channel EQ and Compressor. In ChromaVerb the delay line reads dominate: 48
reads a sample, each turning two 64-bit unsigned numbers into or out of floats, which x86 has no
single instruction for. `Line` now keeps its longest delay as a float and goes through `i32`
(safe casts, the same values, NaN included).

- `Ir` 6.43 → 6.31 G (-2 %). Full songs, interleaved, files bit-identical: 16x60 effects best
  of 9 3.78 → 3.63 s in one series and 4.22 → 3.58 in another (1.04x to 1.27x), 64x30 effects
  best of 5 8.17 → 7.30 s (1.11x); the machine was slow during that last series.
- The times improve more than the instruction count; a long conversion sits on the path each
  read waits for, which may be why. Not checked further.

**Accepted.**

Not done, by size of the expected gain: ChromaVerb in block form (its delays are longer than a
block, so reads, the Hadamard mix and writes could work on eight samples at once); block
processing through `Processor`, so that effects keep their state in registers. Its tank filters
in lanes were looked at and left: they are 2 % of the instructions.

## 5. Parent 4, family: how long a helper looks for work before it sleeps

Full songs with effects, best of 6, in seconds at 2 and 4 threads:

| Turns | 16x60, 2 / 4 | 64x30, 2 / 4 | processor time, 16x60 at 4 |
|---|---|---|---|
| 1 000 | 4.11 / 4.07 | 5.43 / 5.27 | 7.4 s |
| 4 000 | 3.93 / 3.94 | 5.79 / 4.98 | 9.0 s |
| 40 000 | 3.54 / 3.80 | 5.14 / 4.71 | 14.3 s |

The long look is a little faster and costs processor time. A bounce keeps 40 000: it wants the
time. Playback now takes 2 000 (**accepted**, not measured): with 40 000 (some milliseconds) a
real-time helper would still be spinning when the next callback arrived, holding a core all the
time. Nothing here can measure live playback; it needs real audio hardware.

## 6. Verdict of record, shipped release profile (commit b337f2c)

`reaper-bench`, best of 5 (REAPER in brackets): 16x60 plain 1.11 s (0.95), 16x60 effects 3.36 s
(1.31), 64x30 plain 1.68 s (1.28), 64x30 effects 4.77 s (1.96).

Baseline and final binaries in turns, best of 5, all files and hashes identical:

| Song | baseline | final, Automatic (4) | final, 1 thread (second series) |
|---|---|---|---|
| 16x60 plain | 1.240 | 1.068 (1.16x) | 1.074 |
| 16x60 effects | 7.844 | 2.931 (2.67x) | 3.812 (2.03x) |
| 64x30 plain | 2.097 | 1.834 (1.14x) | 1.960 |
| 64x30 effects | 12.279 | 4.721 (2.60x) | 5.720 (2.41x) |

Worst of the grid: 1.14x (64x30 plain); the two effects songs 2.6x.

Threads in the final build, ten runs in turns, best / median:

| Song with effects | 1 | 2 | 4 |
|---|---|---|---|
| 16x60 | 3.58 / 3.98 | 3.23 / 3.49 | 2.89 / 3.51 |
| 64x30 | 5.43 / 5.64 | 4.64 / 4.98 | 4.48 / 4.88 |

Processor time of the whole program, one run each: 16x60 4.4 s at 1 thread, 8.0 at 2, 13.2 at 4
(baseline 9.2); 64x30 8.2, 12.4, 21.9 (baseline 15.4). One of these single runs had 4 threads
slower than 1 on 64x30 (5.84 against 5.29 s): with a gain this small and a machine this noisy,
a single run does not show it.

## Review by the coordinator (2026-12-23)

Parent: the final build above. Family: safety of live playback, not speed.

- Helpers asked for real-time priority on Linux only. On macOS and Windows the audio thread, which
  is real-time, could wait for a strip held by a helper of normal priority. Helpers now ask on the
  three systems (`audio_thread_priority`, already a dependency on Linux), and a live helper that is
  refused takes no strip: playback then mixes on the audio thread alone. Bouncing is unchanged.
  Verdict: accepted as a fix; no measurement of live playback is possible here (no sound card).
- Independent run of the baseline and this build in turns, best of 5 (best of 15 for 64x30 plain),
  Automatic (4 threads), files identical to the baseline's: 16x60 plain 1.41 -> 1.24 s,
  16x60 effects 9.74 -> 4.12 s, 64x30 plain 2.01 -> 1.84 s, 64x30 effects 13.83 -> 4.51 s.
  A first series of 5 had 64x30 plain at 0.88x; 15 runs gave 1.08x (1.16x on one thread): noise.
