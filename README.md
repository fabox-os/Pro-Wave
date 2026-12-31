<p align="center"><img src="docs/logo.png" alt="Pro Wave logo" width="160"></p>

<h1 align="center">Pro Wave</h1>

<p align="center"><b>An open-source music production app in pure Rust, with the look and workflow of Logic Pro.</b></p>

<p align="center">Tracks, MIDI and audio, a Piano Roll, a Mixer with real effects and automation, and a lock-free real-time engine. Drawn with egui, played through cpal: no Electron, no JUCE.</p>

<p align="center">
  <a href="https://github.com/fabox-os/Pro-Wave/actions"><img src="https://img.shields.io/github/actions/workflow/status/fabox-os/Pro-Wave/ci.yml?branch=main&label=CI" alt="CI"></a>
  <a href="https://github.com/fabox-os/Pro-Wave/releases"><img src="https://img.shields.io/github/v/release/fabox-os/Pro-Wave?include_prereleases&label=release" alt="release"></a>
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="license GPL-3.0">
  <img src="https://img.shields.io/badge/rust-stable-orange" alt="rust">
</p>

<p align="center">
  <a href="https://www.opensourcealternatives.to"><img src="https://www.opensourcealternatives.to/badge-osa.svg" alt="As seen on Open Source Alternatives"></a>
</p>

<p align="center">
  <a href="https://fabox-os.github.io/Pro-Wave/">Website</a> •
  <a href="#downloads">Download</a> •
  <a href="#features">Features</a> •
  <a href="#building">Build from source</a> •
  <a href="#workspace">Architecture</a> •
  <a href="ROADMAP.md">Roadmap</a> •
  <a href="AGENTS.md">Contributing</a>
</p>

> 📌 **Project Status:** ProWave is currently in low-maintenance mode. Core development is on pause, but the project remains fully open-source. Community contributions, pull requests, and forks are warmly welcomed!

![Pro Wave: Tracks area with MIDI and audio regions, the Library, inspector and Mixer](docs/screenshots/tracks-and-mixer.webp)

### New in 0.4.0

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/piano-roll.webp" alt="Piano Roll with quantize and velocity lane"></td>
    <td width="50%"><img src="docs/screenshots/0.4.0/fx-channel-eq.webp" alt="Channel EQ"></td>
  </tr>
  <tr>
    <td align="center">Piano Roll with quantize and velocity lane</td>
    <td align="center">Channel EQ</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/0.4.0/scene-launcher.webp" alt="Scene Launcher: launch clips and scenes, capture and append them"></td>
    <td width="50%"><img src="docs/screenshots/0.4.0/mastering-analysis-result.webp" alt="Mastering Assistant: measured loudness and a suggested chain"></td>
  </tr>
  <tr>
    <td align="center">Scene Launcher: launch clips and scenes, capture and append them</td>
    <td align="center">Mastering Assistant: measured loudness and a suggested chain</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/0.4.0/native-synth.webp" alt="The two-oscillator and FM synthesizer"></td>
    <td width="50%"><img src="docs/screenshots/0.4.0/drawbar-organ.webp" alt="Drawbar Organ with registrations and rotor"></td>
  </tr>
  <tr>
    <td align="center">The two-oscillator and FM synthesizer</td>
    <td align="center">Drawbar Organ with registrations and rotor</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/0.4.0/fx-noise-gate.webp" alt="Adaptive Noise Gate"></td>
    <td width="50%"><img src="docs/screenshots/0.4.0/fx-tape-delay.webp" alt="Tape Delay"></td>
  </tr>
  <tr>
    <td align="center">Adaptive Noise Gate</td>
    <td align="center">Tape Delay</td>
  </tr>
</table>

<details>
<summary>More screenshots</summary>

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/0.4.0/fx-breakwater.webp" alt="Breakwater, a soft clipper"></td>
    <td width="50%"><img src="docs/screenshots/0.4.0/fx-vortex-pulse.webp" alt="Vortex Pulse, a compression pedal"></td>
  </tr>
  <tr>
    <td align="center">Breakwater, a soft clipper</td>
    <td align="center">Vortex Pulse, a compression pedal</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/0.4.0/drum-machine.webp" alt="Drum Machine"></td>
    <td width="50%"><img src="docs/screenshots/0.4.0/ripplegrid-step-sequencer.webp" alt="Ripplegrid, a step grid for the Drum Machine"></td>
  </tr>
  <tr>
    <td align="center">Drum Machine</td>
    <td align="center">Ripplegrid, a step grid for the Drum Machine</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/0.4.0/audio-track-editor.webp" alt="Audio Track Editor"></td>
    <td width="50%"><img src="docs/screenshots/0.4.0/lookout-spectrogram.webp" alt="Lookout, a spectrogram of any audio region"></td>
  </tr>
  <tr>
    <td align="center">Audio Track Editor</td>
    <td align="center">Lookout, a spectrogram of any audio region</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/0.4.0/smart-controls.webp" alt="Smart Controls"></td>
    <td width="50%"><img src="docs/screenshots/0.4.0/tidegauge-loudness-meter.webp" alt="Tidegauge, a loudness meter"></td>
  </tr>
  <tr>
    <td align="center">Smart Controls</td>
    <td align="center">Tidegauge, a loudness meter</td>
  </tr>
</table>

</details>

Everything that changed is in the [changelog](CHANGELOG.md); more pictures are in [`docs/screenshots/0.4.0`](docs/screenshots/0.4.0).

ProWave is an independent project. It is not affiliated with, sponsored by or endorsed by Apple
Inc. Logic Pro is a trademark of Apple Inc., used here only to describe the workflow ProWave
follows. ProWave contains no Apple code, artwork or sounds.

## Status

How much of the app works today, counted from the source: a menu entry is done when it can be
used, and a roadmap item when it is ticked in [`ROADMAP.md`](ROADMAP.md). Run `cargo xtask status`
to update this section.

<!-- status:start (made by `cargo xtask status`) -->
![Pro Wave status: menu entries and roadmap items, done and to do](docs/status.svg)

| | Done | Started | Total | Done % |
| --- | ---: | ---: | ---: | ---: |
| Menu entries | 162 | 0 | 238 | 68.07% |
| Roadmap items | 26 | 35 | 77 | 33.77% |
<!-- status:end -->

Pro Wave does a lot, and aims to do it the way Logic Pro does. It is a full DAW: arranging, recording, editing, mixing and bouncing in one window, on an engine built so the audio thread never waits.

> **Note:** Pro Wave is alpha software. Keep backups. The documented [VST3 instrument](docs/VST3_INSTRUMENTS.md), [CLAP instrument](docs/CLAP_INSTRUMENTS.md) supported paths and [Scene Launcher](docs/SCENE_LAUNCHER.md) have real tested playback, controls and persistence. Native non-qualified platform builds retain the VST3i Beta marker; full commercial plug-in compatibility, arbitrary independent Live Loops and much of Logic’s instrument list remain future work: [`ROADMAP.md`](ROADMAP.md) says what.

## Features

- **Real-time engine.** Sample-accurate transport with cycle, metronome, count-in and a tempo and signature map (any meter, including 6/8 and 7/8). A lock-free command queue between the UI and the audio thread, with no allocation, locks or disk access on the audio thread. 64-bit summing and plug-in delay compensation.
- **Tracks and regions.** Audio, Instrument, Drummer, Pattern, Aux, VCA, Folder and External MIDI tracks. Move, repeat, cut, copy, paste, split, join and delete regions with snapping; Paste Replace, Bounce in Place and Bounce and Join; undo with a jumpable history.
- **Recording.** MIDI and audio recording with count-in, cycle and takes. Follow or send MIDI clock and MIDI Time Code; MIDI output with program, bank, pitch bend and SysEx.
- **Play instruments and connect hardware.** Musical Typing from the Piano Roll or Ctrl/Cmd+K; multi-device MIDI inputs, hotplug discovery, pedal/key release and editable MIDI Learn bindings on Smart Controls. See [MIDI compatibility](docs/MIDI_COMPATIBILITY.md) for supported backends, shortcuts and hardware limits.
- **Piano Roll, Score and more editors.** Draw, select, move and resize notes; time and scale quantize with strength and swing; velocity lane, Event List, Step Sequencer and MIDI Transform. A Score view with clefs, key and time signatures, rests and ties, and **MusicXML export**.
- **Mixer and automation.** Channel strips with sends, buses, groups, VCA, pan, faders and meters. Automation for faders, pan, send levels and every effect parameter, with Read, Touch, Latch and Write modes.
- **Real effects.** Channel EQ, Multi-Band EQ, **Pult EQ** (Pultec-style tube EQ), **Kestrel EQ** (console-style EQ with an input transformer), **Mosaic Decimator** (bit and sample-rate reducer), **Dustbowl Lo-Fi** (worn tape and vinyl), Compressor, **Multi-Band Compressor**, Noise Gate, Limiter, **Space Designer** convolution reverb (Volume and Filter envelopes, X-Over, Output EQ, mastering presets), Tape Delay, Chorus, Phaser, Overdrive, Filter and the **Amp Designer** for guitar and bass. They work on any strip, **including the Stereo Out**.
- **Amps and pedals.** 113 preamps, amps, pedals and cabinets from Guitarix and Neural Amp Modeler, built in.
- **Plug-ins.** VST3 instruments (and CLAP instruments on Linux). LADSPA, LV2 (Linux), CLAP, VST3 and (on macOS) Audio Unit effects in any Audio FX slot, with their own windows (macOS, and CLAP/VST3 on Linux/X11), automation, state and delay compensation, and a Plugin Manager. Sliders are the portable default; Editor is opt-in. Each plug-in runs in a process of its own (macOS, Linux): one that crashes while playing does not take Pro Wave down.
- **Instruments and sounds.** A two-oscillator and FM synthesizer, a **Drawbar Organ**, the **Deepwater** sub bass, **Aria** (a track that sings your lyrics), a Drum Machine, a 48-voice synthesizer with drum-kit modes, **SoundFont (.sf2)** instruments, a physically modelled **Electric Piano**, **Hydrogen drum kits**, and Library patches that set a track's instrument and effects.
- **Flex Time, Flex Pitch and Smart Tempo.** Warp and re-pitch audio, detect tempo, and make a project follow a recording.
- **Audio regions.** WAV, AIFF, FLAC, MP3, CAF, OGG and M4A streamed from disk; region gain, fades, crossfades, reverse and normalize, never destructive.
- **Bounce and export.** Bounce the project or a cycle section to a 32-bit WAV, export one track, and write the selection as a MIDI file.
- **Open formats.** `.prowave` projects (a zip with `project.json` and the audio in `media/`), MIDI files (including SMPTE time and markers), audio files, and compatible Logic/GarageBand and embedded Audio/MIDI DAWproject sessions.
- **Light on resources.** A program of about 40 MB with everything built in, that starts in a few hundred milliseconds. See [`LINUX-MACOS-LIGHTWEIGHT.md`](LINUX-MACOS-LIGHTWEIGHT.md).
- **Command line.** `prowave --help`, `--play`, `--bench` and `--layout-shots`.
- **Linux, macOS and Windows.** Releases for all three, as .deb, .rpm, AppImage, Flatpak, a macOS app and a Windows zip.

## Downloads

Get the latest build from the [Releases page](https://github.com/fabox-os/Pro-Wave/releases)
(each version is a pre-release while Pro Wave is in early development):

| System | File |
|---|---|
| Windows 10/11 x64 | `prowave-windows-x86_64.zip`: unzip and run `prowave.exe` |
| macOS (Apple Silicon + Intel) | `prowave-macos-universal.zip` with `Pro Wave.app` (ad-hoc signed, not notarized) |
| Debian, Ubuntu, Mint | `.deb` |
| Fedora, openSUSE, RHEL 9+ | `.rpm` |
| Any Linux | AppImage, Flatpak bundle, or `prowave-linux-x86_64.tar.gz` with an `install.sh` |

The files are not code signed, so Windows SmartScreen and macOS Gatekeeper warn before running
them; the release notes say how to continue.
Linux install steps for every format, the libraries needed and troubleshooting are in
[`dist/README-linux.txt`](dist/README-linux.txt). The Linux and macOS packages have not been
tested on real hardware yet; reports are welcome.

Pushing a version tag such as `v0.1.2` runs the [Release builds](.github/workflows/release.yml)
workflow, which builds every package, test-installs the Linux ones and publishes the Release.
Running it by hand from the Actions tab builds the packages as workflow artifacts without
publishing.

## Run from source

```sh
cargo run --release -p prowave-app                  # the app
cargo run --release -p prowave-app -- song.prowave   # open a project
cargo run --release -p prowave-app -- drums.wav      # new project, import audio files
cargo run --release -p prowave-app -- --play         # start playing right away
cargo run --release -p prowave-app -- --piano        # open the Piano Roll on start
cargo run --release -p prowave-app -- --screenshot shot.png   # save one picture of the window, then exit
cargo run -p prowave-engine --example beep           # 440 Hz test tone, reports output latency
```

Linux uses Ctrl where macOS uses Cmd: Space plays and stops, Ctrl+N/O/S new, open and save,
Ctrl+R repeats a region, and Y, I and X toggle the Library, Inspector and Mixer.

## Building

Rust stable is required. On Linux, install the development files of ALSA, D-Bus and lilv (LV2 plug-in hosting) and `pkg-config` first:

| Distribution family | Packages |
|---|---|
| Debian, Ubuntu, Mint | `libasound2-dev libdbus-1-dev liblilv-dev pkg-config` |
| Fedora, RHEL | `alsa-lib-devel dbus-devel lilv-devel pkgconf-pkg-config` |
| Arch, Manjaro, EndeavourOS | `alsa-lib dbus lilv pkgconf` |

```sh
cargo build --release -p prowave-app   # the program is target/release/prowave
cargo xtask check                      # fmt, clippy -D warnings, tests, no-alloc check, cargo-deny, wasm check
```

### Wayland without X11

The app normally builds with winit's X11 and Wayland backends. For a Wayland-only desktop (and
as the starting point for issue #79's OpenBSD request), leave both X11 and the screen-reader
feature out — `accesskit_winit`'s defaults pull the X11 backend in on Linux:

```sh
cargo build --release -p prowave-app --no-default-features
```

That build has no X11 dependency (`cargo tree --no-default-features -e features | grep x11`
finds none) and uses the Wayland backend. It has not been tested on OpenBSD itself, which is
not a Rust tier-1 target; a report from a build there is welcome.

## Workspace

| Crate | What it is |
|---|---|
| [`crates/prowave-engine`](crates/prowave-engine) | Real-time audio engine: transport, tempo map, synth, mixer, disk streaming, cpal output |
| [`crates/prowave-app`](crates/prowave-app) | The desktop app (egui): every view and editor |
| [`crates/prowave-project`](crates/prowave-project) | The `.prowave` project file format |
| [`crates/prowave-hydrogen-import`](crates/prowave-hydrogen-import) | Hydrogen `.h2song` session reading: kit, instruments, patterns and sequence |
| [`crates/prowave-exs`](crates/prowave-exs) | EXS24 `.exs` sampler instrument reading: zones, groups, samples, loops and round-robin |
| [`crates/prowave-sfz`](crates/prowave-sfz) | SFZ sampler instrument reading: regions, groups, sample paths and loops |
| [`crates/prowave-plugin-host`](crates/prowave-plugin-host) | CLAP, VST3 and Audio Unit hosting: scanning, loading, parameters, state and the audio-thread processor |
| [`crates/prowave-logicx-import`](crates/prowave-logicx-import) | Logic Pro `.logicx` bundles: save shapes, active alternative, metadata plists and the ProjectData envelope |
| [`xtask`](xtask) | `cargo xtask check`, `wasm-check` and `rt-check` |
| [`dist/linux`](dist/linux) | Linux desktop entry, icon, MIME type, `install.sh` and the .deb, .rpm and Flatpak recipes |

## Documentation

| | |
|---|---|
| [`ROADMAP.md`](ROADMAP.md) | The Logic Pro feature inventory and the phased plan |
| [`resume.md`](resume.md) | Current status, phase by phase |
| [`AGENTS.md`](AGENTS.md) | Rules for contributors and AI agents: crate ownership, audio-thread rules, checks |
| [`dist/README-linux.txt`](dist/README-linux.txt) | Installing and troubleshooting on Linux |
| [`LOGICX-FORMAT-SPEC.md`](LOGICX-FORMAT-SPEC.md) | Notes for reading Logic Pro `.logicx` projects |
| [`GARAGEBAND-FORMAT-SPEC.md`](GARAGEBAND-FORMAT-SPEC.md) | Notes for reading GarageBand `.band` projects (plan for issue #35) |
| [`SECURITY.md`](SECURITY.md) | Reporting security problems |

## Pro Wave derived forks

Projects that grew out of Pro Wave and are developed on their own are listed in
[`DERIVED-FORKS.md`](DERIVED-FORKS.md).

## License

Copyright (C) 2026 the ProWave contributors.

ProWave is free software: you can redistribute it and/or modify it under the terms of the
[GNU General Public License](LICENSE) as published by the Free Software Foundation, either
version 3 of the License, or (at your option) any later version (GPL-3.0-or-later).
Contributions are licensed the same way.

ProWave is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without
even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
[`LICENSE`](LICENSE) file for details.
