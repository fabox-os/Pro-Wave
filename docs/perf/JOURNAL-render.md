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
