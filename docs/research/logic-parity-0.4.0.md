# Pro Wave 0.4.0: functional parity review

This is a release-oriented comparison, not a claim that Pro Wave is Logic Pro. The target is an independently implemented Rust DAW. No Apple executable, proprietary content library, samples, UI assets or decompiled implementation are required or redistributed.

References:
- Pro Wave's `ROADMAP.md`, `CHANGELOG.md` and the current application/engine sources.
- The separate LP-RS Rust experiment (local `logicpro/Downloads (2)` workspace, its `ROADMAP.md`, `LEDGER.md` and Rust modules). Its resource inventory is not an implemented feature count.
- [Logic Pro User Guide](https://support.apple.com/guide/logicpro/welcome-lgcpe355f8be/mac), [Logic Pro release notes](https://support.apple.com/en-by/109503). The public workflows are functional references, not source material for copying implementation.

## Avoid duplication

| Area | Already in Pro Wave | 0.4.0 work or remaining gap |
|---|---|---|
| Transport and synchronization | Playback, recording, cycle, tempo/signature tracks, metronome, MIDI Clock and MTC | Existing synchronization tools do not need a duplicate port. Hardware timing needs real-device validation. |
| MIDI/expression | Piano Roll, note selection/transform, groove templates, sequencing, MIDI FX, MIDI import/export | Regression fixes for group moves, selection, velocity, preview, cursor zoom and undo/redo; full per-note expression/MPE coverage remains incomplete. |
| Mixing | Channel strips, volume/pan, groups, sends, aux buses, VCA, automation, PDC, built-in effects | Refined fader, centered Channel EQ, 30 native and 113 bundled specialized effect editors; do not reimplement the mixer or audio graph. |
| Effects | Existing EQ, compression, reverb, delay, chorus, phaser, filter, saturation, pitch correction, metering and more | Six different native effects identified: Gain, Tremolo, Sample Delay, Stereo Spread, Expander, De-Esser. No duplicate of the global Test Oscillator or existing multi-band EQs. |
| Bounce | Offline/realtime bounce, export, split stereo, true-peak limiting | Implemented a separate opt-in peak-normalization step, preserving stereo ratio and existing bounce-in-place behavior. |
| Logic/GarageBand project files | Logic bundle/arrangement readers; bundle verification/copy/metadata editing functions; limited GarageBand audio import | Modern GarageBand arrangement path, iOS ZIP recovery, recognized embedded ProjectData, timing and standalone MIDI; expose the existing Logic verification/copy tools. Legacy region formats and unrecognized records remain partial until tested with real files. |
| Instruments | Internal synth infrastructure, SoundFonts, SFZ/EXS sampler, Drum Machine and Drummer regions, Hydrogen import | Do not copy Apple instrument libraries. Broader instrument/preset compatibility and hosted plug-in instruments require more work. |
| Third-party effects | CLAP, VST3, LADSPA and macOS Audio Unit effect paths | Verify discovery and regression-resistant scanning/state; actual third-party devices and platform-specific editor hosting need real-world checks. |
| Hardware | Ctlra and Edisyn integration already in the local 0.4.0 source (issue #285) | No duplicate integration; physical hardware and Edisyn runtime are not verified here. |
| AI control | Existing Pro Wave musical tools/model | Implemented opt-in local MCP for user-configured clients to query/edit the project through bounded operations and normal undo. No built-in subscription, external model upload, or automatic publishing. |

## High-value remaining work

- A limited, explicitly approved VST3 instrument track beta now passes synthetic note/track/project tests. VST3i bounded state capture/restore and initial exposed parameter configuration are implemented; live editor/automation and crash isolation, CLAP/AU instrument hosting and commercial plug-in compatibility remain open.
- Arrangement Scene Launcher beta now launches real marker/custom ranges with next-bar/edge scheduling. A per-track compatible clip grid now auditions and commits to the arrangement; independent arbitrary live triggering (issue #147) and performance recording remain open.
- Extend the implemented DAWproject MIDI interchange (issue #249) to audio, complex automation and device states; the current import/export warns about unsupported data.
- More complete Flex Pitch, per-note expression/MPE, advanced automation and score export; existing editors need improvement, not replacement.
- Stem separation and mastering-assistant workflows require licensed processing/models and measured audio quality. The existing Skimmer/loudness tools are not stem separation.
- Platform verification: Linux builds and automated tests; Windows/macOS cross-checks where toolchains permit. Real Windows/macOS GUI, plug-ins and devices require native validation. The app is Rust, not a separate Swift project.

Each addition must have tests for its functional behavior, data persistence and UI interaction where relevant; keep unsupported items explicitly marked. This document does not authorize distribution of Apple resources or label the entire public Logic feature set as implemented.

Additional release work: asynchronous Open/import dialogs (issue #295), polished known hosted parameter wrappers, and Markdown/OpenDocument project notes export. See CHANGELOG.md for the release scope.


## Workflow-level follow-up (2026-12-30)

Compared against the official [main window overview](https://support.apple.com/guide/logicpro/logic-pro-main-window-lgcp2a07a994/10.7/mac/11.0), [All Files Browser](https://support.apple.com/en-jo/guide/logicpro/lgcpc788e736/12.3/mac/15.6), [Loop Browser](https://support.apple.com/en-by/guide/logicpro/lgcp4b716bce/12.3/mac/15.6), [Live Loops](https://support.apple.com/en-gb/102113), [Smart Controls](https://support.apple.com/en-sa/guide/logicpro/lgcp7e59f24b/mac), and [track vs region automation](https://support.apple.com/en-au/guide/logicpro/lgcp967649d0/mac).

| Workflow | Local evidence | Difference / acceptance test |
|---|---|---|
| Locate and arrange | transport.rs, tracks_area.rs, menus.rs; tempo, markers, signatures, region edits, marquee | Go to Position now validates mixed-meter input and seek, including cancel and bounds. Chord/Arrangement tracks need persisted event/section models. |
| Edit MIDI | piano_roll.rs, note_edit.rs, event_list.rs, transform.rs, pattern.rs | Note Repeat and Note Colors are now functional; full MPE needs channel/per-note expression propagation, save/restore and import/export tests. |
| Record and edit audio | audio_rec.rs, recorder.rs, takes.rs, flex_edit.rs, smart_tempo.rs | Existing Flex/comp workflows need real-media fidelity checks; multi-track Smart Tempo, advanced transient/pitch analysis, and complete take management remain gaps. |
| Mix | mixer.rs, automation.rs, routing_matrix.rs, hardware_fx_ui.rs | Verify stereo pan/balance, region/trim automation and sample-accurate hosted automation, rather than relabeling the existing controls. |
| Play instruments | library.rs, patches.rs, sampler_load.rs, drum_machine_ui.rs | Library source switching/Revert and 100 retained patches now pass audible-signal tests; missing Quick Sampler content placeholders and one duplicate are hidden. VST3i beta now routes actual notes and audio with latency compensation; bounded opaque state now restores from the project; native vendor editor and crash isolation remain. Smart Controls edits real mapped parameters with custom ranges; multi-target mapping remains; instrument presets and audio libraries must be independently sourced. |
| Find and import media | file_browser.rs, apple_loops.rs, file_picker.rs | Both browsers belong in Pro Wave. Keep general folder navigation in All Files; Loop Browser should be a selected library with metadata search, explicit preview, useful filters and optional tempo/key matching. 0.4.0 now scopes loops to their selected library, opens project bundles instead of navigating their internals, and uses the async folder picker. Explicit monitor-only audio preview and known-CAF-metadata tempo-map/key matching now work at audition/import time; later tempo/key retargeting, indexed multi-folder catalogue and broader formats remain future work. See [Loop Browser workflow](../LOOP_BROWSER.md). |
| Perform and arrange live | pattern.rs, ripplegrid.rs, engine scheduling | Scene Launcher beta plays actual arrangement ranges and can queue at the next bar or cycle edge; a compatible per-track clip grid can audition and append with dedicated native engine tests; arbitrary independent triggering and performance capture remain. |
| Save, exchange and master | project_io.rs, dawproject_ui.rs, bounce.rs, bounce_finish.rs, score_export.rs | Native round-trip tests pass; 16/24-bit PCM WAV and optional TPDF dither now complement normalization including integrated loudness targeting. Add broader DAWproject audio/device interchange, export-all tracks and advanced mastering in scoped increments. |
| Platforms and hardware | hosted_plugins.rs, controllers.rs, mcp.rs, CI workflow | Native Windows/macOS GUI and device checks, MCP client tests, VST3 instrument fixtures, and a fresh GitHub Actions run on the actual new commit. |

Avoid treating a dimmed menu or an effect title as proof of feature parity. Prioritize a correct everyday workflow over a cosmetic toggle.
