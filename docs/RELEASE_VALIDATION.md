# Pro Wave 0.4.0 — extended Linux release validation

2026-12-31. The 19 default-ignored cases in the previous 1,862-test run were
reviewed rather than hidden. The deliberately manual benchmarks remain marked
ignored in the default suite so CI is deterministic; passing a manual test does
not imply it ran in every workspace test invocation.

The final integrated Linux suite passed **1,869 tests, zero failures, 16 deliberately default-ignored**. Eleven of the original optional checks were run independently (including synthetic-plugin validation), and the three stale mixer expectations were replaced with actual passing nonignored assertions. Five external-input checks remain unexecuted against their intended real inputs. Native MIDI, VST3 and CLAP fixture runs are required in the integrated suite. Strict workspace Clippy, formatting and cached dependency/license/advisory audit passed. The corrected optimized 0.4.0 executable built and opened at 11:19 UTC; actual release VST3/CLAP isolation and multi-output fixtures and MCP handshake/tools smoke passed.

## Actual optional checks executed

| Test | Result on this Linux PC |
|---|---|
| 24 stereo PCM24 tracks, 48 kHz, 256-frame blocks, 60s | **Pass**, 0 disk underruns, max sample error 0.000000001, 1.70% render load, max measured callback 1.04ms, no callbacks over the 5.33ms budget. |
| 1,000 stereo tracks, 20s | **Pass**, all 1,000 tracks meter, 0 disk underruns, 63.97% load; max callback 6.20ms, 8 callbacks over 5.33ms. This is a stress case, not certification of glitch-free real-device playback at 1,000 tracks. |
| Mapped/decoded 10-minute stereo read and 2,000 seeks | **Pass** (measurement), 247ms mapped vs 294ms decoded sequential; 61ms mapped vs 27ms decoded seeks. Not a universally faster-reader assertion. |
| Stretch 3 minutes stereo, 48kHz, 1.2× duration | **Pass**, 2.38s processing, 10,368,000 frames output. |
| Plumbline CPU, synthetic voice | **Pass**, average 32–54µs / 64-frame 1,333µs budget, max observed 496µs. |
| Plumbline measured delay, synthetic voice | **Pass** (measurement), about 8–8.5ms versus reported 8ms; envelope correlation is approximate. |
| Guitarix/NAM cost | **Pass** (measurement), 0.04–10.97% of a core for tested instances/configurations. |
| Offline render speed | **Pass** in the existing unoptimized debug test, 24s arrangement rendered in 47.08s. This is not a release-speed measurement. Correct audio/export is independently covered in the automated suite. |
| Pattern style print diagnostic | **Pass**, diagnostic prints only; no functional assertion. |
| Live updater against GitHub | **Pass**, read published v0.3.3 metadata, downloaded verified checksums, unpacked multiple platform archives and staged stand-ins only. 0.4.0 is not published by this check. |
| Installed plug-in processing harness | **Pass** for an explicitly selected original synthetic CLAP fixture in an isolated host, with nonzero audio, parameter changes, latency and state roundtrip; no real external plug-ins were present in configured/default Linux locations. |

## Functional fixes and always-running replacement coverage

- Capture Stop now drains the actual published ring data up to the exact stop
  boundary before finishing the WAV. Stopping immediately previously could
  discard final buffered audio frames. Changes to the chosen input during an
  active take are deferred rather than silently consumed.
- Synthetic device-independent recordings exercise the real callback, ring,
  disk writer, engine write/monitor and native save/reopen, including stereo/
  mono routing, peaks, count-in and exact sample lengths. These new automated
  checks do not capture a real microphone.
- Three stale ignored Logic mixer expectations were replaced with actual
  always-running original synthetic OCuA fixtures of the documented saved raw
  faders and signed pan bytes. Import maps hard right fully right; unknown
  fader-to-dB conversion remains explicitly reported rather than guessed. A new
  original synthetic .logicx import/edit/save/reopen checks MIDI, audio trim/
  placement, pan, manual fader editing, opaque unavailable AU state and embedded
  media surviving removal of the source file.
- Manual installed-plugin tests require explicit trusted paths, use bounded
  isolated scanning/processing on supported Unix effect paths and fail on zero
  matches/errors. External GUI verification still requires a genuine plugin.

## Not verified by this run

- The exact external real `Projet.logicx` project is unavailable; real file
  calibration is required for Logic's undocumented fader conversion. A synthetic
  integration test is not a substitute for that exact file.
- Two physical audio-input/output tests were not run. A synthetic path verifies capture software, not every hardware device.
- The real-vocal Plumbline measurement needs user-provided local stems
  (`PROWAVE_TUNE_STEMS`); no material was fetched or fabricated.
- The external native plugin editor test requires an actual trusted plugin
  with an editor; no installed plugin matched in this environment.
- Native Windows/macOS builds and hardware, commercial plugin compatibility,
  and absolute freedom from bugs remain outside this Linux validation.

Run the regular CI suite with `cargo test --workspace --offline`. Run each
manual benchmark explicitly with its documented `--ignored` selector on an
otherwise idle machine; keep the recording and external plugin checks opt-in.
