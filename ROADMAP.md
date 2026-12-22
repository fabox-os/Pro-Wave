# Pro Wave — Complete Logic Pro Clone Roadmap
**Codename: `prowave-studio` | Stack: Pure Rust + WebAssembly | Targets: macOS, Linux, Windows, Web**
> Pro Wave is an independent, clean-room DAW inspired by Apple Logic Pro. Logic Pro is a trademark of Apple Inc. No Apple code, assets, samples, or UI assets are reused. This document is a functional specification for re-implementation.

## 0. Goal

Build a 1:1 functional clone of Logic Pro 11 (as of 2024-2025) in pure Rust + WASM. Every menu, editor, instrument, effect, and workflow must be accounted for so an AI coding agent (Claude) can implement without guessing.

This roadmap is the single source of truth. If it's not in here, it doesn't get built.

---

## 1. Complete Logic Pro Feature Inventory — What We Must Clone

This is exhaustive. Based on Logic Pro 10.7 / 11.

### 1.1 Transport, Timeline & Project

- **Transport:** Play, Stop, Record, Play from Selection, Play from Last Locate, Pause, Cycle/Loop, Count-in, Metronome (Klopfgeist with custom sounds), Varispeed (Speed Only, Varispeed + Pitch)
- **Timeline:** Bars|Beats, Time (SMPTE, HMS, Samples), Tempo Track, Time Signature Track, Beat Mapping Track, Arrangement Track (Intro, Verse, Chorus markers with colors), Marker Track
- **Smart Tempo:** Adapt Project Tempo to imported audio, Adapt Region Tempo, Keep Project Tempo, Automatic, Aligned. Smart Tempo Editor (edit downbeats, beats). Multitrack Smart Tempo analysis
- **Project Management:** Alternatives (like git branches for arrangement), Backups, Project Clean Up, Consolidate, 1000 Audio Tracks, 1000 Software Instrument Tracks, 1000 Aux, 1000 External MIDI, Sample Rate 44.1-192kHz, 64-bit summing
- **Tuning:** Equal Tempered, Hermode Tuning (HMT), User Tuning (Scala .tun), A=440-446 variable, per-project

### 1.2 Track Types & Track Management

- **Audio Track:** Mono, Stereo, Input Monitoring, Record Enable, Input/Output assignment, Freeze, Track Stacks (Folder Stack = grouping, Summing Stack = submix bus with aux), Track Alternatives (playlists), Groove Track (master timing reference), Track Icon, Track Color
- **Software Instrument Track:** MIDI Channel, Layered, Multi-timbral (16 channels per instance)
- **Drummer Track:** Virtual drummer with 28+ drummers (Rock, Hip-Hop, EDM, etc.), X/Y pad Complexity/Loudness, Fill knob, Kit piece mutes, Follow Track (groove), Drum Kit Designer integration, Convert to MIDI region
- **External MIDI / Instrument Track:** Program Change, Bank, External synth routing
- **Aux / Channel Strip / Bus / VCA / Master:** Aux as destination for sends/busses, VCA faders
- **Folder Track:** Pack folders
- **Track Inspector:** Region inspector (Quantize, Velocity, Transpose, Gain, Flex) + Track Inspector (Instrument, MIDI FX, Audio FX chain, Sends, EQ thumbnail)
- **Library & Patches:** Patch = Channel Strip + MIDI FX + Instrument + FX. Full Library with categories (Synth, Piano, Guitar...). User patches

### 1.3 Audio Recording, Editing & Comping

- **Recording:** Punch-in/out, Autopunch, Replace mode, Take Folders (pack takes into folder), Quick Swipe Comping (swipe to select best parts of takes), Comp to new track, Crossfade Tool (equal power, equal gain, custom curve, S-curve), Fade Tool
- **Audio Regions:** Gain tool (clip gain +6/-24dB), Flex Time on region, Gain envelope, Reverse, Trim, Split at Playhead / Silence / Transient
- **Audio Editor:** Audio File Editor (destructive view of file), Audio Track Editor (non-destructive, Flex Time/Pitch), Transient Detection (Sensitivity slider), Strip Silence (threshold, min length)
- **Marquee Tool:** Marquee selection, Marquee + Selection-based processing (Gain, Normalize, Reverse, Silence)
- **File Management:** Project Audio Browser (all audio files), Audio File metadata, Convert sample rate, Copy/Convert to project, Optimize files

### 1.4 Flex Time & Flex Pitch (Critical)

- **Flex Time Modes:** Slicing (drums), Rhythmic, Monophonic (vocals/bass), Polyphonic (chords), Tempophone (creative), Speed (time stretch + pitch shift linked)
- **Flex Time Editing:** Flex markers, Quantize audio (like MIDI), Groove extraction, Move transients, Time stretch region by dragging
- **Flex Pitch:** Per-note pitch editing inside Audio Track Editor, like piano roll for audio. Pitch Drift, Fine Pitch, Gain per note, Vibrato, Formant shift. Scale quantize (snap to scale), Reference Tuning. Create MIDI from Flex Pitch

### 1.5 MIDI Sequencing & Editors

- **Piano Roll:** Quantize (with Swing, Strength, Q-Swing), Velocity tool, Brush tool (paint notes), Time Handles (stretch MIDI), Note Repeat, Humanize, Select Equal Positions/Color/Pitch, MIDI Draw (CC automation per region), Scale Quantize, Flam, Velocity Limiter, Note Color = Velocity/Pitch/Voice
- **Score Editor:** Full notation, Staff Styles (Piano, Guitar Tab, Drum), Score Sets, Brackets, Lyrics, Chord Symbols, Time/Key Signatures per staff, MIDI Meaning -> Notation, Print
- **Step Sequencer:** Pattern Regions, Step Sequencer Grid (like 808), per-step: Note, Velocity, Gate, Tie, Chance, Repeat, Loop direction (Forward, Backward, Ping-Pong, Random), Automation per row, Convert to MIDI region
- **Event List:** Raw MIDI event editor, SysEx
- **Step Editor (Hyper Editor):** Drum lane editor for CCs
- **MIDI Transform:** Fixed transforms (Crescendo, Humanize, Quantize, Transpose, Double Speed, etc.) + Custom Transform with conditions (Select and Operate)
- **MIDI FX Chain (pre-instrument, 4 slots):** Arpeggiator, Chord Trigger, Modulator (LFO/Env to MIDI CC), Note Repeater, Randomizer, Transposer, Scripter (JavaScript MIDI processing - we will use Rhai/WASM scripting in Rust), Velocity Processor
- **MIDI 2.0 & MPE:** MPE editing (per-note Pitch Bend, Pressure, Timbre), MIDI 2.0 High Resolution CC, Per-Note controllers

### 1.6 Instruments — Logic Pro has 40+ — We must clone all categories

**Sampler Family:**
- **Sampler (EXS24 successor):** Multisampled, Zones, Groups, Velocity layers, Round Robin, Filter, LFOs, ADSR, Mod Matrix (10 slots), Import EXS, SFZ, DLS. Visual mapping editor
- **Quick Sampler:** Drag-drop audio -> auto-slice (Transient, Beat, Equal), One-Shot, Classic, Slice mode with 8 slices, Record directly, Trim, Loop, Flex Time integration
- **Drum Machine Designer:** 16/24/48 pads, each pad = Quick Sampler + channel strip with inserts/sends. Pad mute/solo, Q-Sampler controls per pad
- **Drum Kit Designer:** Acoustic kits (20 kits), Producer Kits (multi-mic with bleed control, overhead/room mics), Drum Replacement (replace kit piece)

**Synths:**
- **Alchemy (Flagship):** 4 sources (VA, Additive, Spectral, Granular, Sampler), 3000+ presets, Morph pad X/Y, 16 LFOs, 16 Env, MSEG, Arp, Effects, Granular engine. For v1.0 we will build simplified version: Alchemy-Lite (2 sources, VA + Sampler)
- **ES2:** Vector synth, 3 oscillators, 1 filter, Vector Envelope, Planer Pad, Distortion, Modulation Router (10 slots) - Complex but must be cloned exactly
- **ES1, EFM1 (FM), ES P, ES E, ES M (Monophonic)** — simpler analog/FM synths
- **Vintage Series:** Vintage B3 Organ (drawbars, percussion, Leslie emulation), Vintage Clav (D6), Vintage Electric Piano (Rhodes/Wurli), Vintage Mellotron (Tape playback)
- **Sculpture:** Physical modeling (string, nylon, steel, glass), Object + Material model, Morphing
- **Retro Synth:** 4 engines in one: Analog, Sync, Wavetable, FM
- **Ultrabeat:** 25 voices drum synth (VA, FM, Sample, Model), Step Sequencer built-in
- **Vocal Synth (Vocal Transformer)**
- **Studio Strings, Studio Horns:** Orchestral with Articulation ID (key switching)
- **New Logic 11 Session Players:** Bass Player, Keyboard Player (like Drummer but for bass/keys)

**Implementation Plan for Instruments:** Build trait `Instrument: DspNode` with `nih-plug` compatible. All instruments share common `ModMatrix`, `Lfo`, `Adsr`.

### 1.7 Effects — Logic has 80+ effects — Clone by Category

**Must clone all, with identical controls for preset compatibility:**

**Dynamics:**
- Compressor: Models Platinum Digital, Studio VCA, Studio FET, Vintage VCA, Vintage FET (done as **Hornet Compressor**), Vintage Opto. Threshold, Ratio, Knee, Attack, Release, Auto Gain, Sidechain filter, Mix. Pedalboard compressor pedals: done as **Vortex Pulse**
- Limiter, Adaptive Limiter, Multipressor (4-band compressor), Enveloper (transient shaper), Noise Gate, Expander, DeEsser 2, Surround Compressor

**EQ:**
- Channel EQ: 8-band parametric, Analyzer (FFT), Analyzer Pre/Post, Q-Couple, Gain-Q-Couple, 20Hz-20kHz, 4x oversampling
- Linear Phase EQ (same as Channel EQ but linear phase)
- Vintage EQs: Vintage Graphic EQ (API 560 style; to do), Vintage Tube EQ (Pultec; done as **Pult EQ**), Vintage Console EQ (Neve; done as **Kestrel EQ**, issue #192)
- Single Band EQs, Match EQ (EQ matching)

**Filter:**
- AutoFilter: LFO, Env Follower, Distortion

**Reverb & Space:**
- Space Designer: Convolution reverb, IRs (1000+ IRs), Length, Filter, Envelope, Direct/Rev
- ChromaVerb: Algorithmic reverb, 14 models (Hall, Room, Plate...), 3-band Decay EQ, Attack/Smooth/Spin
- SilverVerb, PlatinumVerb, EnVerb, Early Reflections

**Delay:**
- Delay Designer: Tap Delay Designer (visual tap programming, 26 taps, pitch/filter per tap)
- Tape Delay: Saturation, Flutter, LFO
- Echo, Stereo Delay, Sample Delay (sample-accurate delay for phase correction)

**Modulation:**
- Chorus, Ensemble, Flanger, Phaser, Tremolo, Auto Pan, Spreader, Microphaser, Ringshifter (frequency shifter), Scanner Vibrato (Leslie vibrato)

**Distortion & Overdrive:**
- Overdrive, Distortion, Bitcrusher, Clip Distortion, Phase Distortion, Distortion II

**Imaging & Panning:**
- Direction Mixer, Stereo Spread, Binaural Post-Processing, Gain (utility), MultiMeter, Loudness Meter, Correlation Meter, Tuner, Test Oscillator

**Pitch:**
- Pitch Correction (auto-tune like), Pitch Shifter

**Special / Utility:**
- Exciter, SubBass (bass synth), Voice Transformer (formant), Limiter, Spectral Gate, EnVerb

**Mastering:**
- Mastering Assistant (AI in Logic 11): Analyze track, suggest EQ, Dynamics, Stereo Spread, Loudness. We will clone as rule-based + ML (ONNX in Rust via `ort`)
- Stem Splitter (Logic 11): Split mix into Drums, Bass, Vocals, Other using ML (Demucs). We will use `tract` + Demucs model

**MIDI FX (already listed) + Audio FX from Logic's Pedalboard:** 35 guitar pedals (Delay, Distortion, Modulation pedals). Amp Designer: Amp + Cab + Mic modeling (100+ amps/cabs)

**Implementation:** All FX implement `DspNode` with latency reporting for PDC. Use `fundsp` + custom. Each FX must have preset serialization JSON compatible with Logic's .pst where possible.

### 1.8 Mixing, Automation & Metering

- **Mixer:** Tracks, Aux, Bus, Output, Master. Fader (0 to +6dB), Pan/Balance/Stereo Pan (with Stereo Pan for stereo tracks showing left/right position), Input, Sends (pre/post, 8 per channel), Inserts (15 per channel), EQ thumbnail (click to open Channel EQ), Sends on Fader, VCA assignment, Group (Mix groups with attributes: Volume, Pan, Mute, Solo, etc.), All Tracks vs Single Track view, Channel Strip Settings (Save/Load)
- **Automation:** Track Automation vs Region Automation (MIDI Draw). Modes: Read, Touch, Latch, Write. Trim. Automation curves: Linear, Exponential, Bezier with 2 handles. Automation Select Tool, Automation Snap, Relative/Absolute, Automation for every plugin parameter (sample-accurate), Automation Event List
- **Metering:** Pre/Post fader metering, Peak, RMS, Loudness (LUFS), True Peak, Clip Indicator, Peak Hold, Level Meter with scale (0dB = -12dBFS option)
- **Latency Compensation:** Plugin Delay Compensation (PDC) full, Low Latency Mode (bypass high-latency plugins when recording), Plug-in Manager showing latency

### 1.9 Browsing, Loops & Sound Library

- **Loop Browser:** Apple Loops (.aiff/.caf with metadata: key, tempo, style, instrument, category), Audio Loops (blue), MIDI Loops (green), Pattern Loops (yellow), Drag-Drop with auto-adaptation to project tempo/key
- **Sound Library:** Downloadable content (70GB), Relocate Sound Library, Logic Content (samples, IRs, Alchemy samples)
- **All Files Browser:** Finder-like browser, Audio files, Movies

### 1.10 Live Loops & Performance

- **Live Loops Grid:** Cells (loops), Scenes (columns), Trigger modes (Start/Stop, One Shot), Quantize Start (1 bar, 2 beats, etc.), Play From Here, Live Loops for Drummer, Step Sequencer patterns inside Live Loops
- **Performance Recording:** Record Live Loops performance into Tracks area (arrangement)
- **Remix FX:** DJ-style effects (Gate, Bitcrusher, Filter, Gater, Repeater, Reverse) with X/Y pad, applied to master or bus

### 1.11 Score, Video & Sync

- **Score Editor:** As above, plus Drum Notation, Tablature, Chord Track -> Score, Export MusicXML, Print
- **Video Track:** Movie Track, Show Movie (floating window), Filmstrip thumbnails, SMPTE Sync, Detect Cuts, Export Audio to Movie, Synchronization Settings (MTC, MMC)
- **Tempo & Time Signature List Editor:** Edit tempo events

### 1.12 Sharing, Bounce & Export

- **Bounce:** Bounce Project/Region/Track in Place, Offline/Real-time, Include/Exclude Automation, Normalize On/Off/Overload Protection, MP3/AAC/WAV/AIFF, 16/24/32-bit, Dither (Apogee UV22HR)
- **Export:** Export All Tracks as Audio Files, Export MIDI, Export Score, Export as AAF (for Pro Tools), Export as MusicXML
- **Share to:** GarageBand, Voice Memos, SoundCloud (deprecated, but we will do generic upload), Dolby Atmos ADM BWF

### 1.13 Control Surfaces & Hardware

- **Smart Controls:** Auto-mapped knobs for each instrument/effect (8 knobs), Mapping editor (Map knob to multiple parameters with range), Smart Controls for whole Patch
- **Controller Assignments:** Learn mode (MIDI Learn), Assignment for Fader, Pan, Plugin Params, Key Commands
- **Control Surface Support:** Mackie Control, Logic Remote (iPad app) - we will build Web Remote instead via WASM/WebSocket
- **Key Commands:** 1200+ key commands, Customizable, Presets (US, etc.), Search, Conflict detection

---

## 2. Technical Architecture for ProWave (Pure Rust + WASM)

```
[ UI Thread: egui ] --(rtrb SPSC: Command)--> [ Engine Thread: prowave-engine ]
         ^                                          |
         |----(rtrb SPSC: Metering/Events)----------|
                                                    v
                                           [ Audio Thread: 1-8ms deadline, no alloc ]
                                                    |
                                    cpal (native) / AudioWorklet (web)
```

**Workspace Structure:**
```
/crates
  /prowave-engine    # lock-free audio graph, transport, PDC
  /prowave-dsp       # all FX: Eq, Comp, Reverb, etc. trait DspNode
  /prowave-instruments # all instruments: Sampler, Quick Sampler, ES2, Sculpture, Vintage...
  /prowave-mixer     # summing, busses, VCA, groups
  /prowave-midi      # piano roll logic, score data, step seq, MPE, MIDI 2.0, MIDI FX
  /prowave-plugin-host # CLAP primary, VST3, AU, sandboxed process
  /prowave-project   # .prowave file (zip: project.json + media/ + irs/ + sampler instruments)
  /prowave-ui        # egui widgets: Tracks, Mixer, Piano Roll, Score, Loop Browser, Library
  /prowave-wasm      # wasm-bindgen glue + AudioWorklet entry + OPFS + Web Remote
/xtask
```

**Critical Rust Rules (for Claude):**
- Audio thread: `#![forbid(alloc)]` in process() path, use `assert_no_alloc`. No mutex, no `println!`, no `Vec::new()`
- All params: `AtomicF32` + 1-pole smoother (`ParamSmoother { target, current, coeff }`)
- Graph: Petgraph-like `AudioGraph { nodes: Vec<Node>, edges: Vec<Edge> }` sorted topologically each time graph changes (on engine thread, not audio thread)
- PDC: Each node reports `latency_samples()`. Engine computes max latency, adds delay compensation to other paths using `rubato` + delay lines
- State: Triple-buffer for UI->Engine. `Command` enum is only way UI mutates engine

---

## 3. Phased Roadmap — Implementation Order for Claude

### Current work split (updated 2026-10-20)

**Claude owns every crate** (`prowave-engine`, `prowave-app`, `prowave-project`, `xtask`,
workflows, docs): all feature work and all engine work. **ChatGPT 6 does small, separate
checks only** and never edits a crate's feature code. Each check ends in a short report and,
where something is wrong, a minimal fix with a test, in its own commit.

#### ChatGPT 6: small tasks (bug and exploit checks)

1. **Hostile project files.** Try to break `.prowave` opening (`prowave-project`,
   `project_io.rs`): zip bombs and huge declared sizes, `../` and absolute paths in media
   names, duplicate and very long names, NaN/inf/huge numbers in `project.json`, deeply nested
   folders, thousands of tracks/regions/notes. Expected: a clear error or clamped values, never
   a crash, a hang, a file written outside the project's media folder, or unbounded memory.
2. **Hostile audio files.** The same for `AudioFile::open` / streaming (`disk.rs`): truncated
   and zero-length files, header lying about its length, absurd sample rates and channel
   counts, 8/16/24/32-bit and float variants, AIFF and FLAC edge cases.
3. **Panic hunt.** Grep non-test code for `unwrap`, `expect`, `[..]` indexing, `as` casts and
   integer arithmetic that can panic or overflow on input from files or the UI; list each with
   the input that triggers it.
4. **`unsafe` and dependencies.** List every `unsafe` block with its safety argument, run
   `cargo deny` / `cargo audit`, and note new advisories.
5. **Translation files.** Read `crates/prowave-app/locales/*.txt` for wrong or unnatural
   wording (they were written by an AI); fix a line only with a reason, keep `{}` placeholders.

Rules: small diffs, `cargo xtask check` green, one commit per finding.

#### Claude: everything else, in this order

1. ✅ Tempo track, Marker track, Region gain / fades / reverse / normalize, compact menus,
   18 languages (17 until 0.3.2 added Italian; see the changelog).
   ✅ 0.1.8: MIDI keyboard recording (with the sustain pedal), take folders from Cycle
   recording, the Event list (List Editors), updates from GitHub (check and install for each
   kind of install), Logic-accurate colours (regions, playhead, Piano Roll, sliders).
2. Engine leftovers (Phase 0): ✅ triple buffer, ✅ Windows latency 32 -> 12 ms (IAudioClient3).
   Left: try ASIO on real hardware, `basedrop` or a documented reason to keep the garbage queue
   (kept for now). PipeWire/JACK: see Platform: Linux (2026-12-22).
3. ✅ (2026-10-21) Signature track, Fade tool, crossfades, VCA, External MIDI, MP3/CAF, 1000
   tracks. Tempo curves, SMPTE and MTC, Pattern and Drummer regions, memory-mapped streaming: ✅ (2026-10-21, see below).
   ✅ 0.1.9 (2026-10-21): all of the above plus MIDI Transform, Modulator, Scripter, sustain pedal
   and controllers to External MIDI, and the Score with clefs, key signatures, rests and ties.
   Also: Check for Updates retries on slow connections (3 tries of 30 s).
   Also: File > Close Project, and the Flatpak can reach the network (Check for Updates failed
   there with a name-resolution error).
   ⚠️ CI: `xtask check` fails on Ubuntu and macOS since the 0.1.9 commit (Windows passes); cause
   not found yet, the job logs need a GitHub login to read.
4. Flex / Smart Tempo (Phases 2-3), real effects, buses and automation (Phase 4), all started or done; next: the Sampler (Phase 5).
   ✅ 2026-10-24 (second part): Smart Tempo Editor, tempo changes inside a recording (beat tracking
   by dynamic programming), multitrack analysis, Flex Time (6 modes, WSOLA, quantize audio,
   follow the project tempo), Flex Pitch (YIN, correct to key, MIDI from audio) and Groove Track
   (MIDI followers). Flex markers by mouse (dragged to stretch the sound, added with a
   double-click, removed with another) done 2026-11-11. Not done: per-note Flex Pitch editing,
   audio followers. Polyphonic Flex Time and Flex Pitch moved to the Tideway vocoder on
   2026-11-29, with Keep Formants. Per-note Flex Pitch editing and audio followers done
   2026-12-22 (Phase 3 below).
   ✅ Hardening of that work (2026-10-24): the Flex sounds live in the user's config folder, are
   cleared after 14 days and keyed by the recording's size and date; a project file cannot ask
   for more than 4096 Flex markers or pitch moves; at most 4 Flex sounds are made at once; a file
   used in many regions is analysed once; the Flex result is capped at 10 minutes.
   ✅ Mixer, effects, buses and automation (2026-10-24): 8 real effects in the Audio FX slots
   (Channel EQ, Compressor, Space D reverb, Tape Delay, Chorus, Phaser, Overdrive, Filter;
   `fx.rs`, up to 8 per strip, made off the audio thread, no allocation while they play);
   the slot menu adds, replaces, moves, bypasses and removes them and double-click opens the
   effect's window (sliders, EQ curve, compressor gain reduction). Sends (4 per strip, pre or
   post fader, knob level) copy a strip to Bus 1-8; Aux strips listen to the bus of their number
   (`routing.rs`, `EngineCore::mix_strips`); Sends on Faders; the Gain Reduction meter and the
   EQ thumbnail are real. Automation of the fader and pan (Off, Read, Touch, Latch, Write): the
   engine plays the lanes (read every 32 samples, VCA level added), the Mixer writes them while
   playing, the Automation editor window adds, moves and deletes points. Copy/Paste Channel
   Strip, New Aux and New VCA from the Mixer's menus. Saved in `.prowave` (older files load).
   ✅ Mixer, second part (2026-10-24): the strips and buses are summed in 64 bits (a 1000 and a
   -1000 cancel and the quiet signal between them stays); Noise Gate, Limiter (2 ms look-ahead
   that never passes its ceiling) and a 6-band Multi-Band EQ (low shelf, four bells, high
   shelf; 16 settings, drawn curve in the window and the strip's thumbnail); delay compensation
   (PDC: an effect with a look-ahead delays every other strip so all stay in time, also the
   signal sent to buses and Aux strips; bypassing it takes the delay away); automation of
   every effect setting (a slider moved while playing writes its lane, in Read mode it moves by
   itself; lanes follow effects that move or go); curved stretches in every lane (a handle in
   the middle of each stretch bends it, double-click straightens it); Mix Groups (Group slot:
   new group, pick one, settings for Volume, Pan, Mute and Solo, delete; moving one fader or
   pan moves the group by the same amount, Mute and Solo follow from anywhere). Saved in
   `.prowave`. Tests: engine 123, app 321 (new ones for every item above).
   Not done: Bezier curves with two handles, automation of the Output slot, linear-phase EQ, CLAP / VST3 / AU plug-ins (a hosting
   task of its own: loading the library, its parameters and its window).
   ⚠️ Started 2026-10-24: onset detection and tempo estimation of audio files in the engine
   (`analysis.rs`: log energy of the first difference in 2.5 ms blocks, peaks over a moving
   threshold; tempo from the onset strength's autocorrelation, 60-200 BPM, with a check for
   the double tempo), and Detect Tempo / Adapt Project Tempo to Region on audio regions.
   Done since: Smart Tempo Editor, tempo maps from audio, Flex markers by mouse, and per-note
   Flex Pitch editing (2026-12-22).

Engine items already done by ChatGPT 6 and reviewed on 2026-10-20: region gain, fades and
reverse (`ClipEdit`), `peak_of`, tempo ramps, SMPTE, optional `asio` feature, the 24-track
streaming check, input hardening. Review fixes: SMPTE labels one frame early at frame-exact
positions (fixed, tested), prefetch size now follows the number of clips.

✅ Done 2026-11-06 (in three PRs, see the changelog): Edit > Cut, Copy, Paste and Split at Playhead
   on the selected region (`region_edit.rs`; the menu bar and the Tracks area's Edit menu). Paste puts
   a copy on the selected track at the playhead (audio regions only on audio tracks); Split cuts a MIDI
   region at the playhead and shortens a note that crosses the cut. Not done: splitting audio, Pattern
   and Drummer regions. Select All and Join were added in 2026-11-06 (see below).
✅ Done 2026-11-06: Project Settings window (`project_settings.rs`; File > Project Settings, one tab
   per group, saved in `.prowave`): General (project name), Synchronization (frame rate, start time,
   MIDI Time Code ports), Metronome (click volume and accent; engine `SetClick`), Recording (1-4 bars
   of count-in), Tuning (A4 427-453 Hz for software instruments; engine `SetTuning`), Audio (output
   device and sample rate, read only), MIDI (which input plays live notes). Not done: choosing the
   audio output device and buffer size, MIDI output ports, tuning for audio regions, Logic's other
   General options.

✅ Done 2026-11-06: Track menu. Rename Track, Assign Track Color (16 swatches), Assign Track Icon (15
   icons or Automatic), and Configure Track Header (hide the number, icon, name, M S R I buttons,
   volume slider or pan knob), all in `track_dialogs.rs`; Show Master Track adds a Master strip under
   the tracks with the master fader (no automation lane yet). Icons, colours, names, the master strip
   and hidden header parts are saved in `.prowave`.

✅ Done 2026-12-22: Show Chord Track and Show Arrangement Track (chords and sections saved in
   `.prowave`; moving, copying, swapping and deleting a section takes its content along), Show Track
   Header, Ruler, Grid, Markers, Global Tracks (G), Advanced Tools, Customize Toolbar, Enter Full
   Screen, Window > Minimize, Zoom and Bring All to Front, Go to Position and About Pro Wave.

✅ Done 2026-11-06: multi-region selection. Edit > Select All selects every region; Shift or Command
   click adds or removes a region; dragging a selected region moves the whole selection; Delete, Copy,
   Cut, Paste, Repeat, Split and Set Locators by Regions act on all of it. Join (menu bar and Tracks
   area) merges the selected MIDI regions of one track into one region, keeping every note where it
   was. `region_edit.rs`, `tracks_area.rs` (`TracksView::extra`). Not done: Join or Split on audio,
   Pattern, Drummer and take-folder regions; Bounce and Join.

✅ Done 2026-11-06: Tracks area Functions menu. Move to Playhead (the earliest selected region goes to
   the playhead, the others keep their distances), Quantize (the notes of selected MIDI regions go to
   the region's Quantize grid, 1/16 when Off; destructive), and Folder (the selected track goes into a
   track stack, as Track > Create Track Stack; this is our reading of Logic's "Folder"). Not done:
   Convert to New Sampler Track (needs a sampler track). Bounce in Place came later, with offline
   rendering (see "Since 0.2.2").

✅ Done 2026-11-06: MIDI outputs. The sender (`midi_out.rs`) now works on a `Sink` trait, so its logic is tested with recording ports and a real ALSA virtual port (midir creates it; the notes and the clock arrive). Fixes: a note that was sounding when its track was moved to another port or channel is now released on the port it started on (before, it stayed on). New: each external track sends a Bank Select and a Program Change when it is routed (Inspector: MIDI Program and MIDI Bank, Off at the top of each range); MIDI Clock (Timing Clock 24 per beat, Start, Continue, Stop, Song Position) to the port chosen under Synchronization > Send MIDI Clock, made on the audio clock (`clock.rs`, the engine); Project Settings > MIDI > Send MIDI Panic (All Sound Off and All Notes Off on all 16 channels of every output in use). Saved in `.prowave` (`midi_program`, `midi_bank`, `midi_clock_out`). Not done (the last two were done later, see the next entries): pitch bend, channel aftertouch and SysEx; following MIDI clock from an input; a seek while stopped sends nothing, and a seek while playing sends a Song Position; no test on a real hardware synth.

✅ Done 2026-11-06: pitch bend, channel pressure and SysEx in regions. A region's events
   (`Control`, value now 0-16383) take reserved kinds above 127: PITCH_BEND (128), CHANNEL_PRESSURE
   (129) and SYSEX_BYTE (130; one event per byte of a message, from F0 to F7, all at one start).
   Played live: pitch bend and channel pressure are recorded (the recorder and Capture Recording);
   MIDI files: they are imported and exported, and SysEx is read and written (a message the file
   leaves without F7 is completed; SysEx is kept with the first track of its MIDI track that has
   notes). External MIDI tracks send all three (`midi_out.rs`: 14-bit bend, a whole SysEx message at
   its F7). Tests: MIDI file round trips, live parsing, the sender with recording ports, engine
   events on time, and bytes through a real ALSA virtual port. Not done: entering SysEx by hand (only
   files and the live input supply it), SysEx and bend on the internal instruments, and poly
   aftertouch (not parsed).

✅ Done 2026-11-06: following MIDI clock from an input. Synchronization > Follow MIDI Clock picks an input
   port (`clock_in.rs`, midir). `clock_follow.rs` reads the Timing Clock (the tempo is the average of
   the last two beats, reported every quarter note and rounded to a tenth), Start (play from the
   beginning), Continue, Stop, and Song Position (the playhead jumps). The app applies them every frame.
   Saved in `.prowave` (`midi_clock_in`). Tests: the follower with exact timings (120 BPM comes back as
   120), the mapping to the project, and clock bytes read through a real ALSA virtual port. Not done:
   the tempo does not follow a clock that is not steady (it averages, so a sudden change takes two
   beats); the transport's own Play and Stop buttons still work next to it; a clock output on the same
   device would echo back; and testing with a real hardware clock source (not possible in this sandbox).

✅ Done 2026-11-06: event list fixes and SysEx entry. The list shows pitch bend with its full 14-bit
   value, channel pressure as Aftertouch, and each System Exclusive message as one row with its
   bytes in hex (it used to show a bend clamped to one byte and every SysEx byte as its own row).
   Event list > SysEx… types a message in hex (`sysex.rs`) and puts it in the selected MIDI region at
   the playhead (or the region under the playhead). Fixes: a followed clock port that is missing is
   looked for every three seconds, not on every frame; and clearing the followed port no longer keeps
   its name for the next choice. Not done: SysEx for audio, Pattern and Drummer regions; the list's
   other columns for SysEx (the Length column is empty).

## Status at release 0.2.2 (2026-11-06)

The items below marked done are in 0.2.2 (see CHANGELOG.md for the full list, and its known
limitations at the end of the section). Still open, in the order the work would take them:

- Plug-in hosting: CLAP, VST3 and Audio Unit effects load in the Audio FX slots (`prowave-plugin-host`, done 2026-11-14), with the Plugin Manager and a scan in a separate process. Each plug-in runs in a process of its own on macOS and Linux, shows its own window on macOS and (from 0.3.4) on Linux/X11 for CLAP and VST3, and its parameters can be automated. Fixed 2026-11-23 (#163): clicking the plug-in search no longer closes the menu, long lists scroll, and VST3 bundles whose library has another name are found. Not done: instruments, the process of its own on Windows, the plug-ins' own windows on Windows. (2026-12-22: those three are written, see Phase 7.)
- Audio output device and I/O buffer size in Project Settings > Audio (needs an engine stream restart).
- Convert to New Sampler Track (needs a sampler instrument).
- Split and Join on audio, Pattern and Drummer regions (audio needs a start offset into the file).
- Hardware tests of MIDI output, MIDI clock and SysEx; native-speaker review of the translations.
- Release 0.2.2 was tested on Ubuntu 26.04.1 LTS only; Windows and macOS builds are not tested for it.

## Releases after 0.3.0

- **0.3.1:** the Audio FX plug-in menu scrolls and keeps open on a click in its search field (issue #163),
  VST3 bundles whose library has another name are found on Linux, the Library names only the
  instruments a track plays (issue #167), Reverse Region works (issue #171).
  Not done from #167: Sampler content for the Library (the Vintage B3 and its panel came on 2026-12-22).
- **0.3.2:** Italian (18 languages), recordings that came out empty because of an absurd reported
  input delay, downloaded Hydrogen `.h2drumkit` kits can be chosen. Not tried on real input
  hardware here: if a take is still empty, the message names the input and its frame count.
- **0.3.3:** Hydrogen drum kits make sound (the SoundFont built from a kit had its sample reference
  in the wrong place, so kits with one layer per instrument were silent), Musical Typing starts at C1
  on a drum track, and a recorded take keeps every frame (the device delay is skipped by the
  region, so a wrong delay cannot empty a take) and a silent input is noticed. Recording is not
  tried on real Windows or macOS microphones here.
- **Next (not released yet):** Kestrel EQ (issue #192), the console-style EQ of Logic's Vintage EQ
  family: switched HPF, low shelf, mid bell, a 12 kHz high shelf and a transformer Drive. It has
  not been compared by ear with a hardware console. Vintage Graphic EQ (API 560 style) is still to do.
  Mosaic Decimator (bit and sample-rate reduction) and Dustbowl Lo-Fi (wow, flutter, drive, hiss,
  crackle, band limit) from issue #183, written as built-in effects instead of bundling LADSPA
  binaries; more names from that issue's list are to come.
- **`prowave-dsp-kit` (port of the `dsp` processor, in parts):** all 11 parts done (chain with
  latency alignment, draining and the effects' own tails, argument parsing, selectors, all
  biquads, gain/mult/add, mid/side, crossfeed, remix, noise, dither with noise shaping,
  decorrelate, delay with fractional all-pass and modulation, reverse IIR (`-r` of the biquads,
  with the chain optimiser that merges them), FIR by FFT convolution and
  partitioned (`fir`, `fir_p`), `sinc`, `hilbert`, the `resample` converter, the `matrix4` decoder, the multiband `matrix4_mb` (delay estimator,
  all-pass filter banks, crosstalk cancellation), the `levels` and `stats` meters (readings
  returned by `Chain::reports`), effect blocks `{ … }` with channel masks, `!` and `\word`, and the
  catalog of Pro Wave names, and the optimiser's merges of neighbouring gain/mult, add, delay,
  biquad and dither effects, following channels through remixes, effects files (`@file`, read
  through a host callback, with the original's comments, quoting and `%r %k %c ~/` paths) and
  `new_thread` (an optimiser barrier), and `watch` (a sub-chain from a file that the host
  reloads, with the original's 100 ms crossfade); 216 cases compared with the original sample by
  sample, the `stats` tables as text). Still to do in the app: watch the files of `watch`
  effects and call `WatchHandle::reload` when they change, and supply the `@file` reader. Filter files are not
  read by the port (`coefs:` lists and in-memory filters are); the file and sound-card backends,
  zita-convolver (it falls back to `fir_p`, as the original does without it) and the LADSPA
  frontend are not ported: Pro Wave has its own.
- **Tracks ruler, Tideway, Hornet and Vortex Pulse (not released yet; 2026-11-28 and 29):**
  - **Ruler (#217):** the Tracks area's ruler follows the zoom: bar numbers thin out when zoomed
    out; zoomed in the beats get lines and numbers (short, then in full, "5.2"), then the 16th-note
    divisions ("5.2.3"). A row of numbers shows only when its widest label fits.
  - **Tideway (#218, #219, #221):** a second time and pitch method in `prowave-stretch`
    next to WSOLA: **Undertow**, a phase-locked vocoder (streaming, factors changeable while it
    runs, mid/side stereo), **Vowel Anchor** (formant keeping) and **Tideway** (the streaming
    wrapper). Flex Time **Polyphonic** and every **Flex Pitch** move use it now (the other modes
    keep WSOLA, whose attacks are sharper); right-click a region > Flex Pitch > **Keep Formants**
    (saved with the project). A chord's note level wobbles under 5 % (WSOLA: up to 10 %) and a
    voice moved up a fourth keeps its formants within 1.3 dB (16.6 dB off without). Ported to
    Rust from a GPL-2.0-or-later library and compared with it on 14 cases. Not done: Flex Pitch
    gain, drift and vibrato per note, and a Formant control in the Flex Pitch editor itself
    (all done 2026-12-22 in the Audio Track Editor).
  - **Hornet Compressor (#222, #223):** a FET-style peak compressor (Logic: Vintage FET) written
    from scratch (a licence-free reference could not be ported): Input drives a fixed threshold,
    Attack and Release 1 to 7, Ratio 4/8/12/20/All, Mix, Stereo Link, with its own faceplate
    (curve, GR meter, three dial groups). Not done: Auto Gain, a sidechain filter and the other
    Compressor models (Platinum Digital, Studio VCA, Studio FET, Vintage VCA, Vintage Opto).
  - **Vortex Pulse (#224):** a compression sustainer pedal (Logic: the Pedalboard's compressor
    pedals): Level, Tone, Attack, Sustain and a 1986 / Later VCA switch, drawn as the pedal. Ported
    to Rust from a GPL-2.0-or-later program and compared with it on 14 cases (about -120 dB).
    It adds about 2.6 % distortion and costs about 120 ns per stereo sample.
  - **Song position for hosted plug-ins (not released yet; 2026-11-30):** CLAP, VST3 and Audio Unit
    plug-ins get the tempo, beat, time signature, bar, cycle and play state with every block
    (`prowave-plugin-host::SongPosition`; the engine works it out from the tempo map). Not done:
    LV2, the recording state, and a try on a real Audio Unit on a Mac. Further macOS work that
    is worth doing, not started: a resizable and full-screen plug-in window. AU and VST3 instruments are hosted since 2026-12-22 (the Audio
    Unit part never run on a Mac).
  - **Capstone (not released yet; 2026-11-30):** Mix > Capstone…, mastering from a reference
    track: loudness, frequency balance, peak level and stereo width follow the reference
    (`prowave-engine::capstone`, `prowave-app::capstone_ui`), with the Ridgeline limiter, LUFS
    and true-peak readings and the matching EQ shown. Not done: an A/B preview at equal loudness,
    mastering the selected region or the whole project directly, Logic's own Mastering
    Assistant analysis (no reference), and re-running the original program's comparison test.

  - **Plumbline (not released yet; 2026-11-30):** live pitch correction for a voice, an Audio FX
    in the Pitch category (`prowave-engine::plumbline`; Logic: Pitch Correction): key and scale,
    Retune Speed, Humanize, Flex-Tune, vibrato, formant and throat, transpose. Not done: the
    MIDI-track target, the Pitch Override lane and the meters (the engine has them; the app has
    to feed them), and the note-by-note Pitch Editor for recorded audio (needs a vocoder that
    separates pitch, formants and breath; the pure-Rust options are not chosen yet).
  - **Cantor and Aria (not released yet; 2026-11-30):** a physical-modelling singing voice
    (`prowave-cantor`, vendored under the MIT licence: notes and lyrics in, samples out; English,
    Korean, Russian and Mandarin front ends, three bodies, beatbox and animal voices) and the
    Aria track that sings with it (`prowave-app::aria_track`, `aria_voice`): notes plus one line of
    words, the sound made in the background and played as audio. Not done: a lyric lane in the
    Piano Roll, preview while drawing, a faster or lower-memory voice if many tracks prove heavy,
    and the beatbox and animal voices (the engine has them; Aria sings people only).
  - **Cantor (not released yet; 2026-11-30):** a physical-modelling singing voice as a library
    (`prowave-cantor`, vendored under the MIT licence): notes and lyrics in, samples out, English,
    Korean, Russian and Mandarin front ends, three bodies, beatbox and animal voices. Not done:
    the Singer track and its controls in the app (the engine needs a phrase renderer on a
    background thread, a lyric lane and a cache of sung phrases), and a faster or lower-memory
    path if the full voice proves heavy for many tracks.
  - **Effect faces (not released yet; 2026-11-30):** Plumbline, Channel EQ, Tape Delay, Compressor
    and Chorus have their own windows (`plumbline_ui`, `channel_eq_ui`, `tape_delay_ui`,
    `compressor_ui`, `chorus_ui`, each drawn on a fixed design grid scaled to the window and
    chosen by `fx_ui` for its effect). Not done: the same for the other effects (Multi-Band EQ,
    Linear and the vintage EQs, the other compressors, Phaser, Reverb and the rest), which keep
    the generic window; a serif title font as in the Compressor's design (the app has one font).
  - **Onyx Drum Vault (not released yet; 2026-11-30):** Window > Onyx Drum Vault: a folder of drum samples
    sorted by kind from the names (`prowave-app::shelf_sort`, `shelf_kit`, `shelf_ui`) and loaded
    onto the Drum Machine's sixteen pads in the General MIDI layout. Not done: audition from the
    list, kits with a definition file (SFZ, Hydrogen, DrumGizmo), a remembered library of folders
    with search and favourites, an 808 bass instrument, and a step grid with a sample per channel
    (ratchets and rolls inside a step).
  - **Slipstream (not released yet; 2026-11-30):** macOS, opt-in in Settings > Audio: one Core
    Audio callback for the default output and its input, so monitoring has no clock drift
    (`prowave-engine::slipstream`). Monitoring only (recording is unchanged), default output
    only, first stream interleaved float only. Not tried on real hardware yet.
  - **Lantern (not released yet; 2026-11-30):** a MIDI monitor, Window > Lantern: every MIDI port
    with its clock or MTC badge and the tracks sending to it, the tempo and steadiness of the MIDI
    Clock sent and received, a pausable log of the messages in words (Logic note names, C3 = 60),
    and Send Test Note and All Notes Off (`prowave-app::lantern`). Not done: sending arbitrary
    messages, saving the log, and a try with real hardware.
- **0.3.4:** Hosted CLAP and VST3 plug-ins render their own designed window on Linux/X11 when
  Editor is chosen in Plugin Manager (issue #189); Sliders stays the portable default and is still
  used when a plug-in has no editor. Native editors on Windows are still not hosted.

## Since 0.2.2 (2026-11-09; this is release 0.3.0)

Done and merged into `main` (CHANGELOG.md, section 0.3.0, has the details):

- **Space Designer** (convolution reverb, own window, six built-in impulse responses, Volume and
  Filter envelopes, X-Over with Spread, Output EQ, synthesized IR tab) and three mastering presets.
  Not done: tempo-synced Predelay.
- **Effects on the Stereo Out (master) strip**, saved with the project. No automation lanes for them yet.
- **Bounce:** Project or Section, Export Track as Audio File, Bounce in Place, Bounce and Join (WAV). Offline by default (faster than real time, on a background thread); the real-time bounce stays with `PROWAVE_BOUNCE_REALTIME=1`.
- **Menus that were greyed out and now work:** Record Toggle, Record Enable, Record Project Settings,
  Record / Record Repeat, Mix > Edit Groups, Show Automation, Delete Automation, Rename Project,
  Edit > Undo History, Paste Replace, File > Import > Audio File, Show in File Manager,
  Export > Score as MusicXML.
- **Send automation** (one lane for each send level), **HD meter** (disk load), **`--help` and `--version`**.
- **MIDI files:** SMPTE-timed files, markers (both ways), program changes (both ways).
- **Instruments and effects:** Hydrogen drum kits, Multi-Band Compressor.
- **GarageBand:** `GARAGEBAND-FORMAT-SPEC.md`, the `prowave-garageband-import` crate and
  File > Import > Other Projects… (audio files only; tempo, signature and arrangement are phase 2).
- **Logic Pro `.logicx` bundles:** the `prowave-logicx-import` crate finds the bundle in either
  save shape, follows the active alternative and reads `MetaData.plist` and
  `ProjectInformation.plist` (tempo, key, time signature, sample rate, channels, Logic version),
  with plist and ProjectData size caps and a symlink check. The `ProjectData` scan is imported by
  File > Import > Other Projects… and File > Open (tracks, MIDI and audio regions, Audio Unit plug-ins with their saved
  state). Not decoded yet: volumes, mute, solo, stock plug-in settings and instrument files (`LOGICX-FORMAT-SPEC.md`).

- **Import of more formats:** File > Import > MusicXML Score, Guitar Pro, Hydrogen Song, REX Loop and LogicX Project (Preview), with drops. Notes only; see the changelog.
- **Vamp analysers** are listed in the Plugin Manager (catalogue only, not run in tracks yet).
- **Piano Roll and Score follow the playhead** while playing or recording (issue #150).
- **Mixer** keeps whole channel strips visible on short windows.
- **Repo health:** the merges that left stray lines in `main` were redone (PR #65, #66); Windows and
  macOS tests compile again.

Still open before 0.3.0: redo the Loop Browser audition, region trimming, the instrument load
progress bar and the smoother-UI work (their PRs #29-#32 conflicted and were closed), and a local
test of all the features above on Windows and macOS.

### Phase 0: Foundation (Weeks 1-4)
- [x] `cargo xtask` setup, CI for mac/win/linux + wasm
  - Done: `cargo xtask check|wasm-check|rt-check` (fmt, clippy -D warnings, tests, no-alloc, cargo-deny, wasm32) passes on Windows.
  - CI: `.github/workflows/ci.yml` runs `cargo xtask check` on Ubuntu, Windows and macOS (plus the
    cross-target builds) on every push to `main`. Checked 2026-10-31: green on all three systems.
  - Linux: x86_64 release binary cross-builds from Windows (Zig + `cargo-zigbuild`, glibc 2.31+) and is packaged in `dist/prowave-linux-x86_64.tar.gz` with a full user README; audio thread asks for real-time priority (cpal `realtime`); window class set for desktop integration. Audio start falls back across devices/sample formats; the unsaved-changes prompt is in-app (no zenity); clippy `-D warnings` + test compilation pass for the Linux target; real DT_NEEDED is only libasound + libc. The release workflow ran on GitHub (v0.1.1) and the packaged binary stays up for 15 s under a virtual X display with software OpenGL (tarball and AppImage), but it has not been run on real Linux hardware: no audio device or GPU has been tried.
  - macOS: cannot be built on Windows (needs Apple's SDK). `.github/workflows/release.yml` builds a universal ad-hoc-signed `.app` on GitHub's macOS runner (built successfully for v0.1.1; never launched on a Mac).
  - Release packages (v0.1.1, all built and install-checked on GitHub): Linux tarball, `.deb` (installed and removed on Ubuntu), `.rpm` (installed and removed in a Fedora 41 container), AppImage, Flatpak bundle, macOS `.app`. They are workflow artifacts, not yet published as a GitHub Release.
  - Pending: a Windows build in the release workflow; publishing a GitHub Release page; macOS and real-Linux-hardware runs; native PipeWire/JACK back-ends.
- [x] Lock-free primitives: `rtrb` SPSC queue, triple-buffer (`basedrop` not used: the garbage queue is kept, see below)
  - Done: `rtrb` command queue + garbage queue (old songs freed off the audio thread); `assert_no_alloc` guard on `process()` in debug builds and tests.
  - Done (2026-10-21): triple buffer (`triple.rs`) for the engine -> UI state: playhead, transport, master and track meters, block size and output delay are published together after every audio block (`EngineState`, read with `Engine::state()`), so the UI never mixes two blocks. Tested for torn reads across threads and under miri (`cargo xtask check` now runs miri; CI installs nightly + miri).
  - `basedrop`: not used on purpose. The garbage queue returns old songs/notes/tempo maps to the UI thread to be freed, with a credit system so the queue can never overflow; it is tested in `state_reclamation` and `queue_tests`.
  - Checked 2026-10-21: Windows (`cargo xtask check`, all 7 steps; app start and 24-track bench); Linux x86_64 compiles (engine clippy `-D warnings`, whole app via `cargo zigbuild`) but tests/audio not run there; macOS only in CI.
- [x] Logging `tracing`, crash handler `human-panic`, `metrics` for DSP load
  - Done: `tracing` in the engine; `tracing-subscriber` in the app (`RUST_LOG`, default `warn,prowave=info`); `human-panic` crash reports (release builds).
  - DSP load: each audio callback is timed against its real-time budget and the peak is published through a lock-free atomic (`Shared::take_dsp_load`); the LCD CPU meter shows it (red at >=90%, % on hover). Atomics are used instead of the `metrics` crate (no exporter needed yet).
- [x] Basic `cpal` playback: sine wave, measure output latency. `prowave-engine` example `beep` (true round-trip latency still needs a loopback cable)
  - Done: `beep` plays 440 Hz through the engine and reports device output latency (output side only; true RTL needs a loopback).
- **DoD:** `cargo run -p prowave-engine --example beep` plays 440Hz <20ms on all OSes (Windows met; macOS and Linux not measured yet)
  - Status (2026-10-21): MET on Windows with the new low-latency path. Pro Wave opens its own WASAPI shared-mode stream through `IAudioClient3` (`wasapi.rs`, the smallest period the audio engine allows, MMCSS "Pro Audio" thread) and falls back to cpal if the device cannot do it (`PROWAVE_NO_LOW_LATENCY=1` forces cpal). On the development PC: 32 ms -> 12 ms reported output latency, 0 xruns (the driver's smallest period there is 480 frames, so a driver that supports 128 or less will do better). ASIO is still built but untested: no ASIO driver or SDK on the development PC. macOS/Linux not measured yet (Linux/ALSA should reach 128-frame buffers with real-time priority).

### Phase 1: Audio Engine Core + Track System (Weeks 5-10)
- [x] Transport: sample-accurate clock, tempo map (tempo + time signature automation), SMPTE sync
  - Done (engine): `prowave-engine/src/tempo_map.rs` — tempo events (5-990 BPM, quarter-note tempo like Logic) and signature events, beat<->seconds, bars/beats; the transport advances through tempo changes per sample, audio clips are positioned by real time, the metronome follows the signature (accent on bar 1). Sent with `Command::SetTempoMap` (old map freed off the audio thread).
  - App: the project has one tempo and one time signature, both saved in `.prowave`. The LCD edits them (drag the tempo, or the signature's numerator and denominator); bar/beat display, region placement, grid lines and snapping follow the signature in quarter notes, so 6/8 and 7/8 line up with the engine.
  - Tempo track (2026-10-20): Track > Show Tempo Track shows a global Tempo track above the tracks. Double-click adds a tempo change (snapped to the grid), drag a point to change its tempo or move it, double-click or right-click > Delete Tempo Change removes it. Saved in `.prowave` (`tempo_changes`, older files open with none), undoable, sent to the engine as a `TempoMap`; the LCD shows and edits the tempo at the playhead; imported audio gets its length from the tempo map.
  - Marker track (2026-10-20): Track > Show Marker Track; double-click to add, click to jump, drag to move, double-click to rename, right-click for colour and Delete. Navigate > Create Marker (at the nearest bar), Delete Marker, Go to Next / Previous Marker. Saved in `.prowave` (`markers`).
  - Signature track (2026-10-21): Track > Show Signature Track. Double-click adds a change at the nearest bar (with the signature in force there), double-click a block or right-click > Edit Signature… sets numerator and denominator, drag moves it to another bar, right-click > Delete Signature Change. The LCD shows and edits the signature at the playhead. Regions sit on bars and follow the changes (`Project::bar_to_beats` / `beats_to_bar`, tested against the engine's `TempoMap` for mixed signatures); the ruler, grids, Piano Roll bar lines, Event list positions, Go to Next Bar and recording follow them too. Saved in `.prowave` (`sig_changes`, older files open with none), undoable.
  - Tempo curves (2026-10-21): right-click a tempo point > Ramp to Next Tempo Change (or Hold Tempo Until Next Change); the line between the two points is straight and the engine integrates it (`TempoCurve::Linear`). A change added inside a curve continues it; the control bar's tempo shows the value at the playhead. Saved in `.prowave` (`ramp`, `tempo_ramp`).
  - SMPTE (2026-10-21): the control bar's time follows the whole tempo map (changes and curves), a frame rate (24, 25, 29.97, 29.97 drop frame, 30) and a start time (right-click the time). MIDI Time Code out: quarter frames from the audio clock plus a full frame when the playhead jumps, to a chosen MIDI port. Follow MIDI Time Code: the transport starts, jumps (full frame, or more than 0.06 s off) and stops with the time code arriving on a chosen input port ("chase": it is not sample-locked or resampled). Tested with generator-to-decoder round trips; not tried with real hardware. Not done: MIDI Machine Control, MTC with 29.97 non-drop labelled as such (it goes out as 30).
- [x] Pattern and Drummer regions (2026-10-21): Track > New Pattern Region / New Drummer Region, or double-click an empty stretch of a Drummer track. A Pattern region loops a grid of steps (1-64 steps, 1/4 to 1/32 and triplets, swing, gate, up to 16 rows, velocity per step) edited in the bottom panel's Step Sequencer tab. A Drummer region plays Rock, Pop, Funk, Jazz, Hip Hop or Electronic with a Complexity/Loudness pad, swing, fills, kit pieces on or off and variations; it follows any signature. Both make ordinary notes (the same settings give the same notes), remade when the region's length or the bars under it change; Convert to MIDI Region makes them editable in the Piano Roll. Not done: per-step Chance, Tie, Repeat and loop direction, the Drummer following a Groove Track, and per-bar Drummer edits. The Drummer is algorithmic and was judged by its printed grids and tests, not by ear.
- [x] Track types: Audio, Instrument, Aux, Master, VCA, Folder/Summing Stacks, External MIDI
  - VCA (2026-10-21): Track > New VCA Track. A VCA track is a fader with Mute and Solo (purple strip in the Mixer, filter Master/VCA); a track's Group slot picks the VCA that moves it. The engine gets each track's level plus its VCA's, and Mute/Solo from the track or its VCA (`Project::track_mix_of`). Assignments follow tracks that are inserted or deleted; saved in `.prowave` (`vca`).
  - External MIDI (2026-10-21): Track > New External MIDI Track. The track's regions send Note On/Off to a MIDI output port and channel chosen in the Inspector (`midir`, own sending thread, `MidiOutEvent` queue from the audio thread); the engine makes no sound for it, stopping or seeking releases held notes, and live keyboard notes go out too. Saved in `.prowave` (`midi_port`, `midi_channel`). Notes are sent when the thread sees them (about 1 ms after the audio block), not at their exact sample. Not tried with a real synthesizer yet. Controllers from the regions (the sustain pedal included) are sent; program and bank: see the MIDI outputs entry below.
- [x] Region system: Audio regions (backed by `symphonia` decoder wav/aiff/caf/mp3/flac), MIDI regions, Pattern regions, Drummer regions
  - Done (2026-10-21): MP3 and CAF decode like the other formats (an MP3 without a length in its header is measured by decoding it once); drag them onto the window. Tests use small files in `crates/prowave-engine/tests/fixtures`. Pattern and Drummer regions: see below.
- [x] Non-destructive editing: clip gain, fade in/out with curves (equal-power, linear, S-curve), crossfade, Reverse, Normalize (non-destructive) (2026-11-23, #171: Reverse Region in the region's menu now reaches the engine; the menu flipped the flag without rebuilding the song)
  - Done (engine, 2026-10-20): clip gain, beat-based fades, and reverse playback via `Engine::stream_clip_with`; `peak_of` for Normalize.
  - Region end timing is cached between song/map/transport changes; completed fades skip
    curve evaluation. Tests verify fade output after tempo and song changes without allocation.
  - Done (app, 2026-10-20): Region Inspector Gain, Fade In/Out (1/16-note steps, shown in ms), Curve, Reverse; right-click Normalize Region Gain (non-destructive, peak to 0 dBFS) and Reverse Region; waveform drawn with gain, reversed, fades shaded; saved in `.prowave`. Pending: none from this group (see below).
  - Done (2026-10-21): Fade tool (Tracks area tool menu): drag the left half of an audio region for a fade in, the right half for a fade out, in 1/16 notes. Crossfades: Drag: X-Fade (or the Inspector's X-Fade box): a region dropped on an earlier audio region fades in over the overlap while the earlier one fades out, with the region's curve (`Project::effective_fades`; the engine just plays the longer fades); drawn as fades on both regions; saved in `.prowave` (`crossfade`).
- [x] Disk streaming: memory-mapped + prefetch thread, 1000 tracks streaming test
  - Done (engine): one background decoder/prefetch thread and per-clip lock-free rings; ring
    capacity reduced to about 64 KiB (170 ms at 48 kHz) per clip, down from about 512 KiB.
  - Reverse streaming reuses decoded windows with 8,192 extra source frames of look-behind,
    avoiding decoder seeks on every output block; verified across cache boundaries and seeks
    at matching, higher, and lower output sample rates.
  - Disk registration work is limited to eight requests per worker pass so active streams
    get refills during import bursts; canceled requests are discarded before opening files.
  - Done (2026-10-21): `MAX_TRACKS = 1024` (track numbers are `u16`, per-track state on the heap). `cargo test --release -p prowave-engine --test thousand_tracks -- --ignored --nocapture`: 1000 stereo streams for 20 s on the development PC, 0 underruns, 37% render load (worst callback 3.6 ms of 5.3 ms); the app builds its interface for 1000 tracks in about 1.9 ms per frame (`PROWAVE_BENCH_TRACKS=1000 prowave --bench file`).
  - Memory-mapped PCM (2026-10-21): WAV and AIFF/AIFF-C with 16/24/32-bit integer or 32/64-bit float samples are read straight from a memory map (`mapped.rs`); everything else, and any file with an unusual or unfinished header, goes through the decoder. The samples are bit-identical to the decoder's (tested for every format). Measured on the development PC: no speed gain (10 minutes of 24-bit stereo read in 245 ms either way, random seeks 32 µs against 22 µs), but 1000 streaming tracks use 144 MB of private memory instead of 182 MB (the Windows working set also counts the mapped file pages, 3.8 GB for the test's files, which the system can drop). A clip with nothing to read lets go of its map after 1 s, so Windows lets other programs overwrite the file; a file that shrinks while mapped (a crash on Unix) is noticed within 250 ms and read by the decoder instead. `PROWAVE_NO_MMAP=1` turns it off. The 24-track/60-second stream check passes.
- [x] Project file `.prowave`: zip with `project.json`, `media/` (JSON instead of rkyv, so older
  files keep opening; no `bounces/` until Bounce exists). Open, Save, Save As, Save A Copy As and
  Revert to Saved work
- [~] Audio recording (2026-10-30; a failing input device marks the take as lost, 2026-10-31): input device and channel per track (mono or stereo pair, the
  mixer's Input slot), R arms and the meter shows the input, several tracks at once, red region
  while recording, files saved in the project, lined up by the delay the system reports. Input
  capture is `capture.rs`: lock-free ring, writer thread, 32-bit float WAV that stays readable
  after a crash.
  Tested on Windows with a real microphone (`cargo test -p prowave-app records_from_the_real_input
  -- --ignored`, and `cargo run -p prowave-engine --example record`). The I button hears the input
  through the track's strip (`monitor.rs`, resampled, a backlog is dropped); Count-in clicks one
  bar before recording; tracks can play into a bus (Output slot); Capture Recording makes a region
  of what was played on a MIDI keyboard. Not done: Linux and macOS runs and the monitoring delay
  - 2026-12-22: cycle recording makes take folders (one take per pass, swipe comping), Autopunch
    (punch in and out), inputs with more channels than the default format, and a Recording Delay
    setting with a built-in loopback measurement (Project Settings > Audio > Measure…). Tested
    with synthetic signals only. Not tried here, for lack of hardware: a real loopback cable, a
    multichannel interface. The Windows engine captures through its own WASAPI path while the
    measurement uses cpal, so its result there needs checking on a real machine.
  - 2026-12-22, Linux runs on virtual devices (`jackd -d dummy`, a private PipeWire with null
    sinks, and the default ALSA device on PipeWire): the app recorded a known signal end to end
    through each, and the file was compared with what went in. Input monitoring delay: JACK adds
    1 sample to the server's own period (64, 256 and 2048 frames); native PipeWire adds 1 sample,
    or one period and a sample (5.4 ms at 256), depending on the order the graph runs the input
    and the output in; through ALSA on PipeWire, input to output took 20–32 ms at 256 frames on
    a loaded machine. Still open: any run on macOS (needs a Mac), and a real interface, loopback
    cable and multichannel input (needs the hardware).
- **DoD:** Import 24 tracks 48k/24-bit, play without dropouts
  - 2026-12-22, run on Linux on virtual devices only: 24 stereo 48 kHz 24-bit files imported into
    the app and played for 32 s, the output recorded and compared sample by sample with the sum of
    the files. JACK (server in real-time mode) and native PipeWire, 256 frames: no period dropped.
    The default ALSA device through `pipewire-alsa`: none at the default buffer (a 512-frame
    period); at 256 frames, 3 short gaps on a quiet machine and 16 with other builds loading it
    (load ~6 on 4 cores), as cpal leaves the thread of an ALSA plug-in device at normal priority.
    Not run on macOS or on real hardware.

### Phase 2: MIDI & Sequencer (Weeks 11-18)
- [x] MIDI 1.0/2.0 parser, MPE, Articulation ID, SysEx
  - Standard MIDI Files (2026-10-21): File > Import > MIDI File… (or drop a `.mid` on the window) makes a track for each track and channel (channel 10 becomes a Drummer track) with one region of its notes and the sustain pedal, and takes the file's tempo and signature changes when the project has no regions yet. File > Export > Selection as MIDI File… writes the selected region, or all MIDI, as format 1: a tempo track (tempo curves as a step for each quarter note, signatures) and a track for each MIDI track, with what plays (region transpose, quantize, mute, MIDI FX). Reading and writing round-trip in tests, damaged files are refused without panicking. Since then: SMPTE-timed files, markers and program changes (2026-11-09). Not done: other controllers, lyrics, MPE, MIDI 2.0.
  - (2026-12-22) Done and tested: the parsers moved to the `prowave-midi` crate; controllers, poly aftertouch, program changes, lyrics, key signatures, MPE and MIDI 2.0 Clip Files (`.midi2`, UMP) import and export; MPE input from the Record menu; Articulation IDs and MPE channels on notes, saved in the project and set in the Piano Roll. SysEx as before (2026-11-09).
  - (2026-12-22) Per-note expression (bend, pressure, timbre) is heard on Pro Wave's own instruments, from regions and from a live MPE controller, and region controllers, pitch bend, pressure and the sustain pedal reach the built-in synth patches, samplers and SoundFonts; tested on rendered sound. Exceptions: the organ and drum instruments have no per-note expression, a SoundFont gets the member bend but not pressure or timbre, the Sampler hears timbre only with its filter on, and hosted plug-ins get no per-note expression. Still open: live input and output are MIDI 1.0 (the MIDI library, `midir` 0.11, has no UMP input or output, so MIDI 2.0 devices cannot be read or written), and nothing was tried with real MPE or MIDI 2.0 hardware.
  - (2026-12-22) Ticked: everything the line names is read, written and tested. Outside the line, and
    not done: MIDI 2.0 devices live (the MIDI library has no UMP ports) and trials with real MPE or
    MIDI 2.0 hardware. CLAP plug-ins now get per-note expression too.
- [~] Piano Roll: full Logic parity (Quantize, Velocity, Brush, Time Handles, MIDI Draw for CC, Scale Quantize, Humanize, Flam, Note Color)
  - (2026-12-22) Every tool in the list works and is tested (Quantize with strength and swing, Velocity and Brush tools, Time Handles, MIDI Draw of any controller, Scale Quantize, Humanize, Q-Flam, Note Colors), plus Note Repeat, Articulation IDs and outlines of the MIDI FX changes.
  - (2026-12-22) Also done and tested: Q-Velocity, Q-Length and Q-Range with quantizing to groove templates (Piano Roll and Region Inspector), Cut, Copy and Paste, the Select submenu with Select Equal, Following, Highest, Lowest and Invert, and the Velocity Limiter. Ctrl+A selected no notes after a click in the editor (it lost the keyboard); fixed, with a test, and checked in the running app. Drawn controllers are heard on the built-in synth patches, samplers and SoundFonts too. Unticked only because full parity is not claimed: the editor was not compared with Logic itself (not possible from here).
- [x] Score Editor v0: render notes with `staff` crate, basic printing, MusicXML export
  - (2026-12-22) Done and tested: beams, shared chord stems, two voices, setting and dragging note lengths, printing (File > Print) and MusicXML import with voices, ties and grace notes. The engraving is Pro Wave's own; the `staff` crate is not used. Not done: staff styles, lyrics and chord symbols on the page, tablature and drum notation.
  - Score v0 (2026-10-21): the editor's Score tab shows an ordinary MIDI region as notation on a grand staff (treble from middle C up, bass below), in C major with sharps, each note as the nearest plain or dotted note value with stem, flag, ledger lines and dots; click to add a quarter note at the nearest eighth, right-click a note to delete it. The clefs are the letters G and F, not the clef shapes (the bundled fonts have no music symbols). Upgraded the same day: drawn clefs, the key signature (a key picker, 30 keys), the time signature, accidentals that carry through a bar, rests, and ties for notes that cross a bar line or are not one note value long. MusicXML export (File > Export > Score as MusicXML…) was added 2026-11-09. Not done: beams, chords' stem sharing, voices, printing, MusicXML import, and editing notes' lengths.
- [x] Hardening pass (2026-10-21) of the newest features: MIDI file import is bounded (128 MB, 4096 tempo and 1024 signature changes, tracks up to the engine's 1024, regions inside bar 9999, note pairing in linear time), pattern regions stop at 250 000 notes and a MIDI FX chain at 1 000 000, MTC positions cannot overflow, the MIDI and MTC input queues are bounded, and generated regions are only compared with their bars when the region or the song changed. Tests: headless pointer tests for the Pattern grid, Drummer pad, Score and MIDI FX window (`ui_test.rs`), a hostile-file test, and Linux and macOS compile checks (the tests themselves run on Windows here and on all three in CI).
- [x] Step Sequencer: Pattern region with rows, per-step Chance, Repeat, Tie, Gate, Loop Direction
  - Done (2026-10-21): Pattern regions with rows, steps, rate, swing, gate and per-step velocity, Chance (percent, the same every time for a seed; New Variation changes it), Repeat (1-4 notes in a step, click to count up) and Tie (carries on the note before it, also over the loop), and a play direction (Forward, Backward, Ping-Pong, Random). The Edit box above the grid picks what a click sets. Pending: automation per row, per-row gate.
- [x] Event List, Step Editor, MIDI Transform (conditions + operations), MIDI FX chain (Arp, Chord Trigger, Scripter via Rhai)
  - (2026-12-22) Done and tested: the Event List selects, drags, deletes and adds events, filters by type and shows channels, poly aftertouch and program changes; Window > Step Editor; MIDI Transform conditions on position and MPE channel and your own presets; the MIDI FX slot in the channel strip with its menus; the Piano Roll shows the MIDI FX changes.
  - (2026-12-22) Done and tested: the Event List's Edit, Functions and View menus, its Tempo and Signature tabs, typing of positions, values and lengths, multiple selection with cut, copy and paste, and the further MIDI Transform operations and presets (Crescendo, Velocity Limiter, Random Velocity and Pitch, Reverse, Double and Half Speed, lengths). Differences from Logic that remain: the menus hold fewer commands than Logic's, and MIDI Transform works on the notes of one region (not on controllers, nor on several regions at once) with fewer operations than Logic (no Exponential or Use Map).
  - MIDI FX (2026-10-21): Track > MIDI FX… opens a chain of up to 8 effects for the selected track: Transposer, Velocity Processor, Scale Quantizer, Chord Trigger (8 chords), Note Repeater, Arpeggiator (Up, Down, Up and Down, Random, As Played; 1-4 octaves; gate) and Randomizer (pitch, velocity, timing; the same every time). Each can be switched off, moved and removed; they change the notes the engine plays (and what Export MIDI writes) and leave the regions as recorded. Saved in `.prowave`. Added later the same day: Modulator (sine, triangle, saw or square to a MIDI controller or pitch bend of an External MIDI track) and Scripter (Rhai script, sandboxed, with an operation limit). The sustain pedal and the controllers now go out to External MIDI tracks. Not done: the MIDI FX slot in the channel strip, and showing the changed notes in the Piano Roll.
  - MIDI Transform (2026-10-21): Piano Roll > Functions > MIDI Transform… selects notes by pitch, velocity, position or length and operates on them (transpose, velocity, position, length, scale, randomize), with presets (Transpose, Fixed Velocity, Legato, Humanize, ...). Not done: conditions on other regions' notes and saving your own presets.
- [x] Drummer Track v0: 2 drummers, Complexity/Loudness X/Y, Follow Track, Convert to MIDI
  - (2026-12-22) Done and tested: the drummers Marlo (Rock) and Noor (Funk, laid back with ghost notes), the pad, Follow (the kick takes the rhythm of a MIDI track, by its name) and Convert to MIDI Region. The drumming is algorithmic and was judged by tests and printed grids, not by ear; audio tracks cannot be followed.
- **DoD:** Create Drummer + Bass (MIDI) + Keys, quantize, bounce (2026-12-22: met in a test, `phase2_tests.rs`, with the engine's offline render)

### Phase 3: Flex & Smart Tempo (Weeks 19-24) — Logic's secret sauce
- [x] Smart Tempo Editor: detect tempo from audio, edit downbeats, multitrack analysis
  - Done (2026-12-22): steady and drifting tempo; beats added, moved and deleted by hand, the
    downbeat, double and half; the tracks you tick analysed together. Trimmed and split regions
    are not analysed. Tested on synthetic drum loops, not on real multitrack recordings.
- [x] Flex Time: the modes Slicing, Rhythmic, Monophonic, Polyphonic, Tempophone and Speed, with editable Flex markers
  - Done (2026-12-22): each mode with its settings, transient detection with a sensitivity,
    markers dragged and added, quantize to note values, the groove or a template. Pro Wave's own
    DSP (onset detection, WSOLA, the Tideway vocoder for Polyphonic) stands where the plan named
    `aubio` and `rubberband`/`signalsmith`. The sound has not been compared with Logic by ear.
- [x] Flex Pitch: pitch detection, per-note editing, Gain, Drift, Vibrato, Formant
  - Done (2026-12-22): YIN note detection; per note pitch, fine pitch, drift in and out, pitch
    drift, vibrato, formant and gain (TD-PSOLA, for one voice at a time); scale quantize. The
    editor does not draw the pitch curve inside a note as Logic does.
- [x] Groove Track: master track that other tracks follow (extract groove, apply)
  - Done (2026-12-22): MIDI and audio tracks follow the Groove Track; groove templates taken
    from a region and applied to Flex Time.
- [x] Audio Track Editor integration
  - Done (2026-12-22): View > Show Audio Editor: waveform, trim, region gain, reverse,
    transient markers, Flex Time and Flex Pitch.
- **DoD:** Import vocal, Flex Pitch correct to scale, Flex Time quantize to groove
  - Met (2026-12-22) on a synthetic sung line, by the test
    `a_vocal_is_put_on_a_scale_and_on_a_groove`; not yet tried on a recorded voice.

### Phase 4: Mixer & Channel Strip (Weeks 25-30)
- [x] Mixer UI: faders, pan, inserts (15 slots, Logic's limit, done), sends (8 slots, pre/post, done), VCA, Sends on Fader and Groups (done); stereo pan puck (done 2026-12-22: Balance or Stereo Pan per strip; Binaural Pan is not offered)
- [x] DSP: Channel EQ (8 bands with on/off, slopes, Gain-Q couple, Stereo/Left/Right/Mid/Side processing, FFT analyzer before or after the EQ), Compressor (6 models: Platinum Digital, Studio VCA, Studio FET, Vintage VCA, Vintage FET, Vintage Opto; knee, auto gain, detector, distortion, limiter, mix, filtered side chain), Gate (with side chain), Limiter, Overdrive. Done 2026-12-22 in `crates/prowave-fx`, tested on synthetic signals. Notes: the FFT is Pro Wave's own (no `rustfft`), a side chain is fed by a bus (not directly by a track or input), the Channel EQ does not oversample, and the models were not compared with Logic or the hardware by ear or measurement.
- [x] Automation (fader, pan and every effect setting with Read/Touch/Latch/Write, curved stretches: done; Track and Region automation with lanes on the tracks and conversion between them: done): Trim, two-handle Bezier curves, Automation Quick Access, Sample-accurate parameter automation
  - 2026-12-22: all four are built and tested. Pro Wave's fader, pan and sends move every
    sample and its effect settings every 16 samples; a hosted plug-in's block is played in parts
    of 32 samples where one of its parameters moves (tested with a test effect, not with a
    third-party plug-in). The settings of instrument plug-ins cannot be automated at all.
- [x] Bus summing: 64-bit double (done), PDC (done for effects, hosted plug-ins and instruments), Low Latency Mode
  - 2026-12-22: PDC covers the latency of hosted plug-ins, instruments, strips into buses,
    monitored bus inputs (also when they feed another bus) and Drum Machine pad inserts and pad
    sends, and side chains, checked by null tests and timing tests; Low Latency Mode is built.
    Left as they fall: a loop of buses through monitored strips (it has no time to line up at),
    and a side chain whose bus is later than its effect hears the strip (possible when a
    look-ahead effect follows it on the same strip).
- **DoD:** Mix 24 tracks with EQ/Comp on each, automation, PDC verified null test
  - Met (2026-12-22) offline, by the tests in `mix_dod`: a 24-track mix with a Channel EQ and a
    Compressor on each track and automation, and a PDC null test. Not measured: playback of that
    mix on real audio hardware.

### Phase 5: Instruments - Part 1 (Weeks 31-40)
- [~] Sampler (EXS24 clone): Zone/Group editor UI, Velocity layers, Round Robin, Mod Matrix 10 slots, Filter (LP/HP/BP), LFOs, Import SFZ/EXS (2026-12-22: done and tested: the Sampler window with a key/velocity map (drag zones and their edges), groups, velocity layers, round robin, choke groups, a 12/24 dB low/high/band-pass filter, three LFOs, two more envelopes with hold, controller-switched zones, the ten-slot matrix, `.pwsampler` patches; SFZ import with its groups, filter, pitch and filter envelopes and LFOs (one of each for the instrument: regions that disagree get none; the envelopes' delay, start level and velocity/controller variants are not read); EXS import with its groups' volume, pan, ranges, round robin and pedal switching, the filter, the envelopes, the LFOs and the matrix, following the published reverse-engineered layout. One instrument saved by Logic Pro X 10.6 (1759 zones, 20 groups) was read and mapped. Still open: how EXS stores each knob (times, cutoff, depths, LFO rates) is not verified against Logic and nothing was compared by ear; not imported from EXS: the envelope delay stage, release triggers, channel and articulation switching, velocity-to-volume sensitivity, master volume and pan)
- [x] Quick Sampler: drag-drop, Slice/One-Shot/Classic, auto-slice by transient/beat, Record, Trim (2026-12-22: all in the Quick Sampler window, with tests. Checked by hand on Linux (X11, Xvfb): a file dragged from the PCManFM file manager, with spaces and an accent in its name, lands in the sampler; **Record** captured a 1 kHz tone played into a PipeWire virtual device, saved at the same level and pitch without dropouts, and **Trim Silence** cut it to the tone. The instrument slot of the strip now opens the window. A file dropped anywhere on the program while the window is open goes into the sampler. Not tried: a physical microphone, and dragging on macOS or Windows)
- [x] Drum Machine Designer: 48 pads, each pad = Quick Sampler + strip (2026-12-22: as in Logic, the Drum Machine's track heads a track stack and every pad with a sound is a subtrack with a channel strip of its own, so it has EQ, effects with their gain-reduction meters and analyzers, automation, groups, any output and sends lined up by delay compensation like any track. A sample pad is a whole Quick Sampler (Classic, One Shot, Slice, LFOs, envelopes, modulation matrix, record, drop, **Slice to Pads**). Pads that are synthesized drums use Pro Wave's drum synth until a sample is loaded on them (Logic's Drum Synth pads); Apple's kits and samples are not included. Projects saved with the earlier pad strips open with their level, pan, sends and effects on the new tracks. Tested on synthetic signals and with UI tests; playing a pad, a compressor's gain reduction and volume automation on a pad strip, and the windows were checked under Xvfb)
- [x] Drum Kit Designer: acoustic kits with multi-mic (Close, Overhead, Room, Bleed controls) (2026-12-22: eight pieces with two or three models each, level, pan, tune, damping and mute, four kits, four microphone levels, room size and overhead height. The sounds are synthesised by Pro Wave; they were not compared by ear with Logic's recorded kits)
- [~] ES2: Vector synth clone - 3 osc (Saw, Pulse, Sine with FM), Filter, Distortion, Vector Envelope, Router 10 slots. Must match Logic presets byte-for-byte parameter wise (2026-12-22: the synth is done, with its window and saved with the project. The preset requirement cannot be met: Apple's presets are not available to this project and must not be copied, and the parameters are Pro Wave's own, so no Logic preset loads or matches)
- [x] Vintage Series: B3 Organ (drawbars 9 + percussion + Leslie with Horn/Rotor speed, distortion), Vintage Clav (D6 pickup), Vintage E-Piano (2026-12-22: the three instruments and their windows are done and saved with the project; all synthesized, not sampled. Since 2026-12-22 the Library patches of these names load them)
- [x] Retro Synth: 4 engines Analog/Sync/Wavetable/FM in one UI (2026-12-22)
- **DoD:** Load Sampler instrument, play with MIDI, patch saving (2026-12-22: met in tests: a saved patch loads again, and a MIDI region plays the loaded Sampler through the engine's offline render at the expected pitch. Not tried with a hardware MIDI keyboard or sound card)

### Phase 6: Instruments - Part 2 & FX Suite (Weeks 41-50)
- [x] Sculpture: physical modeling (string model with Object, Material, Pick, etc.) (2026-12-22)
- [x] Alchemy-Lite: 2 sources (VA + Sampler), Morph pad, MSEG, Arp, Granular basic (for v1.0) (2026-12-22: the sampler source plays one sample, loaded from a file or built in)
- [x] Ultrabeat: 25 voices drum synth, built-in step sequencer (2026-12-22: one pattern of up to 32 steps per track, synthesized voices only)
- [x] Studio Strings/Horns: Articulation ID system (key switch, channel, velocity) (2026-12-22: the ensembles are synthesized, not sampled; since 2026-12-22 a note's articulation is set in the Piano Roll)
- [x] Guitar and bass amp emulation (tester request, 2026-10-30; done 2026-11-03): *Amp Designer* in the Audio FX slots. Five amplifier models (Clean Combo, Tweed, British Crunch, Plexi Lead, Bass Amp), four valve stages with asymmetric soft clipping at twice the sample rate, a tone stack (Gain, Bass, Mid, Treble, Presence, Master), three speaker cabinets (1x12 Combo, 4x12 British, 4x10 Bass) or none, and a microphone position from the edge of the cone to its centre. Every setting is automatable; a *Guitar Amp* set of Library patches loads it. Since 2026-12-22: thirteen amplifiers, nine cabinets, three microphone types with distance, and the Pedalboard. Pending: impulse-response cabinets, and listening on real guitar recordings.
- [x] FX full suite: Space Designer (convolution reverb, six built-in impulse responses and your own files, issue #111), Multi-Band Compressor (Logic's Multipressor), ChromaVerb (14 room models), Delay Designer (visual tap editor, 26 taps, pitch and filter per tap), Tape Delay, Echo, Chorus, Ensemble, Flanger, Phaser, Tremolo, AutoFilter, Ringshifter, Distortion II, Bitcrusher, Overdrive, Pedalboard (38 pedals, 12 slots, 8 macros), Amp Designer (13 amps, 9 cabinets, 3 microphone types with position and distance), Match EQ, Exciter, SubBass, Voice Transformer. Done 2026-12-22, tested on synthetic signals. Notes: written for Pro Wave, not A/B-compared with Logic; the cabinets are filter models, not recordings; Delay Designer taps, pedal knobs and the Match EQ curve are saved but not automatable (the macros and global settings are); Match EQ learns only while its window is open.
- [x] Mastering Assistant: rule-based chain (EQ -> Comp -> Limiter) + LUFS targeting -14 LUFS (done: Mix > Mastering, measured with Pro Wave's own BS.1770 meter instead of the `ebur128` crate)
- **DoD:** A/B test Channel EQ curve vs Logic (within 0.5dB), Space Designer IR load

### Phase 7: Plugin Hosting & Sandboxing (Weeks 51-56)
- [x] CLAP host full (note, params, latency, state), VST3 host via `vst3-sys`, AU host on macOS via `coreaudio-sys` (2026-11-14: audio effects in all three formats with parameters, latency and state, in `prowave-plugin-host`; the three C interfaces are written out by hand, no SDK. the plug-in's own window on macOS; automation of the first 256 parameters.
  2026-12-22: instruments play in a track's instrument slot: notes, controllers, pitch bend and pressure at their frame, parameters, state, song position, delay compensation, offline bounce. Tried with a C test instrument (CLAP) and with the CLAP and VST3 builds of the DPF synths Kars and Nekobi. Plug-in windows: Linux/X11 for CLAP (now with `clap.timer-support` and `clap.posix-fd-support`, which many windows need) and VST3, seen with Nekobi under Xvfb; Windows written and tried only under Wine with the test plug-in.
  Also 2026-12-22: parameter moves reach CLAP, VST3 and Audio Unit plug-ins at their frame (LV2 holds one value a block); automation of an instrument's parameters; a side-chain bus for CLAP and VST3 effects; a CLAP or VST3 instrument's further stereo outputs (up to 16 pairs), each sent to a bus with its Aux strip; per-note bend, pressure and timbre (MPE) as CLAP note expressions, or as MIDI for plug-ins that take MPE; the settings of a plug-in saved, stepped through and deleted in its window. Tested with the test plug-ins built from C here. No multi-output VST3 plug-in was tried.
  Audio Units, 2026-12-22: tests against Apple's AULowpass, AUDelay and DLSMusicDevice (scan, parameters, state, measured output, a note, the same units in a process of their own with their window; `tests/audio_unit*.rs`) run in the macOS CI job and fail there if they cannot run. Not yet run when this was written.
  Not done or not verified: Audio Units on a real Mac, and until a CI run of those tests has passed, at all; real Windows; side chains and several outputs for Audio Units and LV2; VST3 note expression (a VST3 plug-in gets per-note bend and pressure only if it maps each MIDI channel to parameters of its own); the factory presets a plug-in ships (only settings saved from Pro Wave are listed); surround.)
  2026-12-22, Mac run: the Audio Unit tests passed on the CI's macOS runner, in this process and in a
  process of their own, so the item is ticked: the three formats load, play, save their state and
  report their latency. The interfaces are written by hand instead of `vst3-sys` and
  `coreaudio-sys` (no new dependency). Still not tried: a real Mac, real Windows, commercial
  plug-ins; the other limits above stand.
- [x] Out-of-process sandbox: separate process, SHM ring buffer (1ms latency overhead max), seccomp (Linux), seatbelt (macOS), AppContainer (Win). Heartbeat, crash isolation, auto-restart (2026-11-14: a process for each plug-in on macOS and Linux, the sound in shared memory with no added latency, a plug-in that crashes or hangs passes dry, Reload in its window.
  2026-12-22: the process of its own on Windows too; the processes may not start programs, and with `PROWAVE_PLUGIN_SANDBOX=strict` may not reach the network (seccomp on Linux, tested; a seatbelt profile on macOS, never run; on Windows a job object that only limits processes, desktop and session, not tried on real Windows, and Wine does not enforce its process limit); a dead or hung process is started again, at most 3 times a minute, with the last state. A test plug-in built by the tests crashes while it plays, loads or scans and hangs, and the app goes on.
  2026-12-22, later: a heartbeat also notices a plug-in process stuck while nothing plays (15 s without a sign of life, not counted while its window is open). Measured on a 4-core Linux virtual machine, 128 frames at 48 kHz: the sandbox adds no samples of latency, and a release build took 16 µs a block (99th percentile 52 µs) against 2.8 µs in process; a test keeps the median extra under 1 ms (debug builds: 44 to 63 µs, 99th percentile up to about 1 ms). The Windows build passes the plug-in host's tests under Wine, where the figures (median 0.23 ms, 95th percentile 4.6 ms) say nothing about real Windows.
  2026-12-22, AppContainer: with `PROWAVE_PLUGIN_SANDBOX=strict` Windows starts each plug-in process (and the scanning one) in an AppContainer with no capabilities and no right to start processes, so no network (loopback included) and none of the user's files but the program and the plug-in's own file or folder. Strict mode fails closed on all three systems. It is not the default: a plug-in that loads samples, presets or a licence from the user's folders would not find them.
  Tests run on the CI's Linux, Windows and macOS runners: the test plug-in tries to start a program, connect to a port and open a file (`tests/sandbox_restrict.rs`, `tests/sandbox_strict.rs`), renders, crashes and is restarted, and the median extra time of a block is printed and held under 1 ms (`tests/sandbox_latency.rs`). Passed here on Linux; under Wine, which has no AppContainer, strict mode refuses to load as it should. Not run on Windows or macOS when this was written.
  Not done or not verified: real Windows and macOS until those CI runs have passed; CI runners are virtual machines; no commercial plug-in was tried in either mode; a plug-in in strict mode has no list of further folders it may read.)
  2026-12-22, Mac run: `tests/sandbox_restrict.rs`, `sandbox_strict.rs` and `sandbox_latency.rs` passed
  on the CI's Linux, Windows and macOS runners, so the item is ticked. The sandbox adds no samples of
  latency; on macOS a block took 96 µs longer at the median (131 µs in strict mode), and 3.4 ms at
  the 99th percentile on that virtual machine. Not tried: real hardware, commercial plug-ins.
- [x] Plugin scanner with quarantine, timeout 5s per plugin, blacklist (2026-11-14: each file is scanned in a child process, and a file that crashes or hangs lists nothing; the result is cached until the file changes. 2026-12-22: the time limit is 5 s for a file and can be changed in the Plugin Manager; files that did not scan are listed with Try Again and Block; the blocked list is edited there and saved. CLAP, VST3 and LV2 files; LADSPA and Vamp keep their own scan and three-failures rule.)
- [x] Plug-in Manager UI showing latency, type, manufacturer
- **DoD:** Load Vital, Serum, Kontakt without crashing main DAW if plugin crashes

### Phase 8: UI - The Logic Look + Live Loops (Weeks 57-66)
- [x] Main window: Tracks area (with Track Headers, Track Inspector left, Library right), Mixer (separate window or bottom), Editors (Piano Roll bottom, Score, Audio Editor)
  - Done (2026-12-22): the Audio Track Editor and the Mixer in its own window (Window > Mixer,
    ⌘2) were the parts missing. The Library sits left of the Inspector, as in Logic. The separate
    window was tried on X11 without a window manager, not on macOS or Windows.
- [x] Library: Patches (Channel Strip + Instrument + FX), save/load, search (2026-12-22: a patch loads its instrument with its settings and its effects; **Save…** keeps the selected track's whole channel strip (level, pan, sends, effects, plug-ins, MIDI FX, instrument) as a `.pwpatch` of your own, **Delete** removes it, **Revert** restores what the track had, and the search finds factory and user patches. The B3, Clav, E-Piano, ES2, Alchemy, Retro Synth, Studio Strings and Horns, drum kit, Drum Machine, Quick Sampler and Sampler (tape keyboard, with sounds Pro Wave makes) entries load those instruments. Not done: the Bass, Guitar, Piano, Mallet, Percussion and World categories have no matching instrument and still play the built-in synth voice; a Track Stack cannot be saved as one patch; Logic's `.patch` files are not read)
- [x] Smart Controls: 8 knobs per patch, mapping editor (map knob to multiple params with range scaling), Learn (2026-12-22: View > Show Smart Controls; an automatic mapping of the instrument's dials, the effects and the channel strip, or your own, saved with the project for each track and the Stereo Out)
- [x] Key Commands: 1200+ commands, searchable, customizable, Presets, Conflict detection (2026-12-22: **Help > Logic-style Key Commands…** (Option-K) lists 1220 commands (254 at the start of the day, then 823 and 1085), 335 with a default key on Linux and Windows. Each runs a real action: a table-driven test (`keys/does.rs`) checks that running it changes something in at least one of its situations (status messages do not count), and `xtask` checks that menu entries have an action. Search, **Learn**, up to four keys, clear and reset, the conflict question, own presets, import and export work, screensets are saved with the project, and there are **French (AZERTY)** and **German (QWERTZ)** presets next to **Default** and **No Single-Letter Keys**. The last round added commands for the marquee, the Sampler's zones and groups (also in the window's **Edit** menu), the Quick Sampler, Drum Kit Designer, the Mixer's channel strip rows (**View > Channel Strip Components**), Piano Roll note colours, the track header's parts, Flex modes and time-stretching regions. **Honest limits:** a few older commands do the same thing under two names, as Logic lists them in two places (Reverse and Normalize of a region and of the audio editor, Stop and Pause, Rest and Step Forward, the two Set Locators commands), so about 1215 are distinct. Still not in Pro Wave, so without commands: the MIDI Environment, the score editor's settings pages and more tools in its tool menu, control surfaces, a Beat Mapping track, selection-based processing, Time and Pitch Machine, replace recording, region aliases and plug-in undo. No presets for other national layouts; the two layout presets were tested by their key tables, not typed on a French or German keyboard; keys Logic gives with Control work on macOS only, and nothing was tried on a Mac)
- [x] Live Loops: Grid (Cells, Scenes, Trigger modes, Quantize Start), Record Live Loops performance to Tracks, Remix FX (X/Y pad with Gate, Filter, Repeater, Reverse) — 2026-12-22: View > Show Live Loops; launcher and effects in `crates/prowave-live`, tested in the engine and the app and tried headless on Linux, not compared with Logic by ear. The grid is a window, not a split of the Tracks area; Remix FX act on the whole mix only; audio loops follow a tempo change by playing faster or slower, without time-stretch; Play From Here, editing and recording inside cells are not done.
- [~] Loop Browser: Apple Loops metadata parsing (key, tempo, style), drag-drop with auto tempo/key adaptation, All Files Browser
  - Started (2026-10-30): Loop Browser and All Files panes list a folder and add a file on
    double-click. No Apple Loops tags or tempo matching yet.
  - Done (2026-11-05): the Loop Browser reads the tags of CAF Apple Loops (category, genre, key,
    beat count, tempo from the beat count and duration) in the background, shows them under the
    file name and searches them. Tested with files built to match the format notes, not with real
    Apple Loops. Still missing: AIFF-based loops, drag-drop with auto tempo/key adaptation.
  - Done (2026-10-31): ALAC and AAC decoding are enabled (with Ogg Vorbis, M4A/MP4 and ADPCM),
    so the audio inside Apple Loops should open. Tried only with test files, not with real
    Apple Loops.
  - Done (2026-12-22): AIFF-based Apple Loops are read too (`basc` chunk; the texts of `cate` are
    recognised by name). Dragging a file from the browser onto the Tracks area, or
    double-clicking a loop, puts it on the bar, stretched to the project tempo and moved to the
    project key (drums are not transposed). All Files also opens MIDI files, movies, patches and
    projects. Pro Wave writes six loops of its own, which the Loop Browser shows until you choose
    a folder. Not ticked: no real Apple Loop was available to check against; a software
    instrument (green) Apple Loop is added as its audio, not as a MIDI region; a loop does not
    follow later tempo or key changes; no preview by clicking in the browser.
  - Done (2026-12-22, later): an audio loop in the song keeps following the project's tempo and
    key (stretched without a pitch change; the project saves the loop itself, so following makes
    no undo step), and the Region Inspector transposes it. A green loop with a MIDI chunk comes
    in as an editable MIDI region that follows the key, on a track with a Pro Wave instrument
    chosen from its category (an existing instrument track keeps its own). A click previews a
    loop at the project tempo and key, in time with the song. The Loop Browser lists subfolders
    and filters by instrument and genre; All Files has Back, Home, Computer, sorting and preview.
    Tested with loops and files that Pro Wave builds itself, and driven in the running app on Linux
    under a virtual display. Not ticked: no real Apple Loop was available, so the tags, the MIDI chunk
    (undocumented in AIFF, where it is searched for) and the fit of real loops are unverified.
    Also not done: the instrument and effect settings inside a green loop are not read; a looped
    region keeps its first pass's stretch across a tempo change; no key or scale filter or
    favorites in the Loop Browser.
- [x] Video Track: Movie Track with filmstrip, SMPTE, Detect Cuts, Export Audio to Movie
  - Done (2026-12-22): File > Movie, a movie that follows the playhead in the Video window and
    the Movie pane with the movie's timecode, Track > Show Movie Track (pictures at their places
    in the song), Import Audio from Movie (an audio track where the movie is), Detect Cuts (a
    marker at each change of scene) and Export Audio to Movie (the movie's pictures unchanged,
    with the song's mix as its sound), through the `ffmpeg` and `ffprobe` programs. Tested with
    movies made by ffmpeg, not with camera or film footage, and only on Linux. The cuts go to
    the Marker track, not to a separate list of scene markers.
- **DoD:** 5 Logic users can do basic tracking/mixing without manual

### Phase 9: WASM, Collaboration & Polish (Weeks 67-74)
- [x] Compile `prowave-engine` to WASM + AudioWorklet (128-sample blocks, SharedArrayBuffer + Atomics) (2026-12-22: `cargo xtask web`; the engine renders 128 frames a block in an `AudioWorklet` and reports the playhead and meters in shared memory with `Atomics`, by message when the page is not cross-origin isolated. Measured in Chromium: a 440 Hz test file comes out at 440 Hz and the expected level. Firefox and Safari not tried. It runs on one thread: a 32-track copy of the demo song took about twice real time on a busy four-core VM, so the 32-track target of section 6 is not met.)
- [x] `prowave-wasm`: OPFS for project storage, Web UI via `egui_web` (same egui code), Web Remote (like Logic Remote but via browser/WebSocket) (2026-12-22: the app's own egui code runs in the browser; Save and Open use OPFS; Bounce downloads the file; Open and Import use the browser's file picker (audio, MIDI and MusicXML tried in Chromium); the language, interface size and other settings are kept across reloads. In Firefox 162, dropping a file, playing, bouncing, saving, reloading and opening again were driven too. Help > Web Remote… serves transport, record, record enable, the mixer, adding and removing sends, effect settings and bypass, and the Stereo Out fader to a browser, off at start, local network only, pairing code; driven from a second network host (a Linux network namespace), where a record from the remote made a take in the app, and on Playwright's emulation of an iPhone 13, iPhone SE and iPad, which checks layout and touch but not Safari. Not done: the Web Remote was never tried on a real phone or tablet or over Wi-Fi, and cannot insert plug-ins or open their own windows. The browser version has no recording, MIDI devices, third-party plug-ins or update check, of the bounces only Project or Section works, and the other commands that choose a file do nothing; see [`docs/WEB.md`](docs/WEB.md).) Ticked: the three things the line names work. The phase's latency target is not met: see the Performance item.
- [x] Collaboration: Project file with Ed25519 signing, simple CRDT for arrangement (optional) (2026-12-22: File > Project Signature signs a saved `.prowave` with a key kept in the settings folder, shows who signed the open project and whether any part changed, and lets you trust a key; a file that does not match its signature says so as it opens. The signer's name is not verified, only the key. The optional CRDT merge is left out: tracks and regions have no identity that survives an edit in two copies, which a correct merge needs first.)
- [x] Export: Bounce Project/Region/Track in Place (offline rendering), normalize, dither, Export MIDI, MusicXML, AAF, ADM BWF (Atmos) (2026-12-22: the Bounce window writes WAVE, AIFF, CAF or FLAC in 16, 24 or 32-bit float, interleaved or split, with Normalize Off / Overload Protection Only / On and our own TPDF and noise-shaped dither. It, Track as Audio File and Share Song also write MP3 and M4A (AAC or Apple Lossless) through an installed `ffmpeg`, which is not shipped with Pro Wave: without it the window says so and the Bounce button stays off; the browser build does not offer the two formats. Bounce Regions in Place takes the selected regions of one or more tracks, to a new track or (audio) the same one; Tracks in Place bounces whole tracks; both offer effects, volume/pan automation, the audio tail, Normalize and what happens to the source. MIDI and MusicXML were checked with mido and music21; MusicXML no longer drops overlapping notes. AAF holds the audio tracks' clips with each track's volume and pan (automation as points), read back with pyaaf2 and LibAAF; Ardour 8.4 opens it with its tracks and clips but does not put the volume or pan on its mixer. It was never opened in Pro Tools, Logic or with the AAF SDK, and carries no MIDI, plug-ins or sends. ADM BWF is a Dolby Atmos master by the public Dolby Atmos Master ADM Profile v1.1: each track goes to L/R of a 7.1.2 bed, to a surround panner in the bed, or is one or two 3D objects (118 at most) with automated position (Mix > Dolby Atmos…, Mix > 3D Object Panner…), monitored binaurally (a head-shadow and delay model, not measured HRTFs) or in stereo; 24-bit at 48 or 96 kHz. Verified: our own checker of the profile's tables, MediaInfo's Atmos profile conformance check (no error; it does report errors planted in a copy), and the EBU ADM Renderer, in whose output a moving object crosses from left to centre to right. The EBU renderer refuses the file as written, because the profile wants both a channel and a pack reference in each stream format and ITU-R BS.2076 allows only one: it was rendered from a copy without the pack references. Not available: Dolby's own tools, so no Dolby product (nor Logic) has opened these files. The `dbmd` chunk holds only the Audio Info segment of EBU Tech 3285 Supplement 6; Dolby's Atmos segments are not publicly described and are not written, so a Dolby tool that needs them may refuse the file. The Stereo Out's effects and fader are heard in the monitoring but are not in the master. Not in this item's line and not done: Apogee UV22HR and POW-r, which are proprietary; `r8brain`.)
- [~] Performance: SIMD, benchmarks vs Logic/Reaper (2026-12-22: the convolution reverb, the effects' FFT and Breakwater's filters are written so the compiler vectorises them, on stable Rust with no `unsafe`; `cargo xtask dsp-bench` times them and a 16-track render. On a four-core x86-64 machine, best of 8 runs, share of a core for the reverb with a 0.5 / 2 / 6 s response went from 0.96 / 4.4 / 12.0 % to 0.32 / 1.2 / 3.3 %; an FFT there and back of 256 / 1024 / 4096 / 16384 points from 4.3 / 22 / 103 / 653 to 3.5 / 15 / 49 / 319 µs; one Breakwater from 1.10 to 0.60 %. `cargo xtask reaper-bench` renders the same songs offline here and in REAPER 7.86 ([`docs/BENCHMARKS.md`](docs/BENCHMARKS.md)): 16 audio tracks mix in about the same time (1.18 s and 1.05 s for 60 s of song), but with an EQ, a compressor and a send to a reverb Pro Wave takes 6 to 7 times as long, because it renders on one thread and uses 2.3 to 2.7 times the processor time with its heavier effects. The mixer's per-frame loop and the instruments were measured and left as they are: they are a small share of the time. The browser build uses WebAssembly SIMD, about a tenth faster there. The box stays open: no comparison with Logic is possible on Linux, and the mix does not run on several processors.)
- **DoD:** Open in Chrome/Firefox, play 16-track project <30ms latency, bounce to WAV
  (2026-12-22: in Chromium and in Firefox 162, on a virtual machine with no sound hardware, an audio file was dropped in, played and bounced to the same downloaded 24-bit WAVE, and 16 audio tracks played with and without an EQ, compressor and reverb send on each, using 6 to 39 % of the audio thread. **The delay under 30 ms is not met as the app ships:** the browsers report 32 to 42 ms on their silent test devices; with `?latency=low` Chromium reports 11 ms and lost 0.05 to 2 % of the audio to clicks on this shared machine. Not measured on a computer with a sound card, in Safari, or on Windows or macOS. See [`docs/WEB.md`](docs/WEB.md).)

### Platform: Linux
- [x] Release build in CI (x86_64)
- [x] Packages: tarball, `.deb`, `.rpm`, AppImage and Flatpak, install-checked in the release workflow
- [x] Starts under a virtual display with software OpenGL in the release workflow
- [x] Audio thread asks for real-time priority (not on a Linux ALSA device that is a plug-in, such as the default one over PipeWire: the audio library leaves that thread alone on purpose, as a real-time thread there can get the program killed. At 256 frames choose the PipeWire or JACK output.)
- [~] Runs on real machines: testers use it on Ubuntu. The graphics fallbacks for NVIDIA (Vulkan, then X11 under Wayland, then software OpenGL) are written but not confirmed by the tester who reported the crash
- [x] Wayland: the window's app id matches the menu entry (`prowave-studio`, the Flatpak id in a Flatpak)
- [x] Opens Ogg Vorbis, M4A/MP4 (AAC, ALAC) and ADPCM files besides WAV, AIFF, FLAC, MP3 and CAF
- [x] `cargo xtask check` passes in CI (checked 2026-10-31)
- [ ] Sound and audio recording confirmed on real hardware
- [ ] Output latency measured against the roadmap target (2026-12-22: `prowave-latency` measures the round trip through JACK, or PipeWire under `pw-jack`. Only virtual devices have been measured here, which gives the graph's delay, not a sound card's: needs real hardware and a cable.)
- [x] Native PipeWire and JACK back-ends (2026-12-22: "JACK" and "PipeWire" in the Output Device list, libraries loaded at run time, so neither is needed to start. Both play, monitor and record: with either as the output, the default input is the same server's (JACK's capture ports; PipeWire's default source, with all its channels). If the server stops, the transport stops, a take in progress is kept, and sound and input start again by themselves once it is back. Verified with real signals on `jackd -d dummy` and on a private PipeWire with null sinks: a tone recorded through each and checked for level and breaks, the monitoring delay measured with a click, and the server stopped and restarted under the tests and under the running app. Recording Delay > Measure… runs through JACK only (on PipeWire use `pw-jack prowave-latency`). Real hardware is the line above, not this one.)

### Platform: macOS
- [x] Universal `.app` release build in CI (Apple Silicon and Intel), ad-hoc signed
- [x] Microphone permission text in the app bundle
- [x] Menus in the system menu bar (2026-12-22: the CI job `macos-app` opened `Pro Wave.app` on macOS 26.7, read the system menu bar back from inside the app and through accessibility, picked View > Show Inspector and saw the app follow. The runner is a virtual machine on Apple hardware.)
- [x] `cargo xtask check` passes in CI (checked 2026-10-31)
- [~] Launched on a real Mac (2026-12-22: launched in CI on macOS 26.7: it stayed up with its window on screen and its menus in the system menu bar. That Mac is a GitHub virtual machine on Apple hardware, not a physical one, so the box stays open until someone opens it on a real Mac.)
- [ ] Sound and audio recording confirmed through CoreAudio
- [ ] Output latency measured against the roadmap target
- [ ] Signed with a Developer ID and notarized

---

## 3b. Controls that do nothing yet (checked 2026-11-23, updated 2026-12-22)

Everything here can be seen in the app but has no effect. All of it is greyed or dimmed, so a
click never silently does nothing. The controls that looked active and did nothing were built
on 2026-10-30: Count-in, Capture Recording, Quick Help, Toolbar, Note Pad, Loop Browser, All
Files, R on instrument tracks, I on audio tracks, and the mixer's Setting and Output slots.

- Menus: every entry of the menu bar works (since 2026-12-22; `cargo xtask status` counts them
  and a test in `menus.rs` checks that none is left without an action)
- Mixer: Create New Output Channel Strip (the engine's output is stereo only)
- Inspector: Channel (needs several tracks on one channel strip), Freeze Mode (no Freeze
  feature), Q-Reference (no group quantize), MIDI Out Channel on instrument tracks, and the No
  Transpose, No Reset, Staff Style and Articulation Set rows of the Track Inspector
- Control bar: Tuner

Built 2026-12-22: the Tracks area's tools, waveform zoom buttons and Functions entries; Select
Audio Channel Strips, Show Signal Flow and Copy Fader to Send; the send menu's Post Pan, Post
Fader, Independent Pan and Copy Pan to Send; the Track Inspector's Delay; Q-Velocity and
Q-Length; the Region Inspector's Loop and
MIDI rows; MIDI In Port and Channel and Flex Mode; Library Save and Delete.

---

## 4. Future Options / v2.0+ (Not in v1.0 but architect for it)

- **Dolby Atmos / Spatial Audio:** 7.1.4 beds, 128 objects, ADM BWF export, Binaural monitoring, 3D panner UI (like Logic's Atmos panner)
- **AI Session Players v2:** Bass Player, Keyboard Player, Drummer with style transfer (train small ONNX models in Rust via `burn` or `ort`)
- **Stem Splitter:** Demucs model via `tract` (separate Drums/Bass/Vocals/Other) — Logic 11 feature
- **AI Mastering Assistant v2:** Full AI chain with reference track matching
- **Cloud Collaboration:** Real-time collab with CRDT (y-crdt in Rust), comments, version history
- **Notation Pro:** Full engraving (like Dorico), MusicXML import/export advanced, tablature editor
- **MPE / MIDI 2.0 Full:** Per-note expression editing in Piano Roll, MIDI 2.0 Property Exchange
- **Modular Environment (Logic's Environment):** Visual patching environment for MIDI routing (like Max) — rebuild as node graph with `egui_nodes`
- **MainStage Integration:** Perform mode, Patch switching without glitch
- **Mobile / iPad:** iOS build via `winit` + Metal, touch-optimized UI, Apple Pencil for automation
- **Marketplace:** User patches, instruments, IRs sharing, with Rust-based package manager
- **Scripting:** User scripting via Rhai or WASM (like Scripter MIDI FX but for whole DAW)
- **ARA2 Support:** Celemony Melodyne-style integration for Flex Pitch

---

## 5. Acceptance Criteria for Claude

For each feature, Claude must produce:

1.  **Trait Impl:** `struct ChannelEq { ... } impl DspNode { fn process(&mut self, ...) { ... } fn latency(&self) -> usize { ... } }`
2.  **Param Layout:** Exactly match Logic's parameter names and ranges (e.g., Compressor Threshold -50 to 0 dB, Ratio 1:1 to 20:1). Use `nih-plug` params for compatibility
3.  **Preset Test:** Load Logic preset JSON (we will provide `logic-presets/` corpus) and verify output within 0.5dB or 1 cent pitch
4.  **No Alloc Test:** `#[test] fn no_alloc() { assert_no_alloc::assert_no_alloc(|| { let mut node = ChannelEq::new(); node.process(&inputs, &mut outputs); }); }`
5.  **WASM Build:** `cargo check -p prowave-dsp --target wasm32-unknown-unknown` must pass

---

## 6. Performance Targets

| Metric | Target |
|---|---|
| RTL @ 128 samples / 48kHz | macOS <8ms, Win ASIO <10ms, Linux JACK <8ms |
| 100 tracks + 200 plugins | CPU <70% on M1 Pro / i7-12700 |
| WASM | 32 tracks stereo in Chrome with Worklet |
| Engine alloc on audio thread | 0 per callback |
| PDC accuracy | Sample-accurate, null test -90dB |

---

Next step for Claude: Start Phase 0. `cargo new --lib crates/prowave-engine && cargo xtask init`
Then implement transport clock with `Transport { sample_rate: f64, tempo_map: TempoMap, position: SamplePosition }`


---

## 10. Official Logic Pro .logicx Support (New Requirement)

ProWave MUST open and save official Apple Logic Pro .logicx projects on Linux and macOS, while being super lightweight in pure Rust.

See `LOGICX_FORMAT_SPEC.md` for full byte-level spec for Claude.

**Summary:**
- .logicx is a macOS bundle (directory) with `Alternatives/000/ProjectData` binary blob (magic 23 47 C0 AB, reversed FourCC chunks like karT, gRuA, qeSM, GAME anchor for stock plugins, embedded JSON for Drummer)
- Parse via linear scan, no central header table, guard against false positives (printable ASCII, length caps)
- 5 record shapes: AU triple (3x FourCC), GAME (stock plugins), JSON (Drummer/Bass Player), Channel-strip records (16-byte name + 8-byte descriptor), Region records (0x61 0xFF + 24 NULs + u16 LE len)
- Write via seed synthesis method (from LogicProFormatWriter): embed 62KB donor seeds (audio_base.seed, mixed_base.seed, infra.json.gz), clone and patch records, don't hand-craft
- Linux: No AU, map Alchemy -> ProWave Alchemy-lite, Channel EQ -> ProWave EQ, etc. Show "replaced" UI
- macOS: AU hosting via coreaudio-sys, CoreAudio backend, Metal via wgpu
- Lightweight: <50MB binary, <150MB RAM idle, <400ms cold start vs Logic 1.2GB/1.5GB/3-4s, achieved via mimalloc + LTO + strip + lazy loading + rkyv zero-copy + memmap disk streaming

**Crate:** `crates/prowave-logicx-import` with public API `open_logicx(path) -> ProWaveProject` and `save_logicx(project, path)`

**Tests:** Empty project, Drummer project, audio+MIDI project, round-trip, fuzz
