# MIDI keyboards and hardware controllers

## Play from the computer keyboard

Select an instrument, Drummer or External MIDI track. In the Piano Roll, choose **View > Show Musical Typing**, or use **Window > Show Musical Typing** (`Ctrl+K` / `Cmd+K`). The white keys are A S D F G H J K L ; ', and the upper row supplies sharps/flats. Z/X change octave, C/V change velocity, 1/2 bend, 3–8 set modulation, Tab holds sustain. Click the displayed keys with the mouse as well. Keyboard handling follows physical key positions, releases held notes on focus loss/close, and leaves text editing and command shortcuts alone. Notes play the selected track and enter MIDI recordings normally.

## Connect MIDI hardware

In **Project Settings > MIDI Input**, **All MIDI Inputs** (the default) opens up to 32 usable system MIDI sources, including compatible USB keyboards, digital pianos, DIN MIDI via a system-supported interface, and virtual MIDI ports. Selecting one named port instead restricts input to it and waits for it when disconnected. System MIDI Through, the app's own ports and the dedicated timecode input are excluded from automatic selection to avoid feedback. Connected and disconnected sources are rescanned automatically; open **Window > Lantern** to inspect observed MIDI messages and ports.

Multiple devices and all 16 MIDI channels are merged in Omni mode into the selected instrument or MIDI recording target. The merger tracks note ownership by source/channel, sustains notes from a pedal until release, handles Note On velocity zero, Note Off, pitch bend, channel pressure, modulation and ordinary CC 0–119. All Notes Off/All Sound Off and disconnect release held notes for the affected source/channel. The existing external MIDI and SoundFont control paths receive their supported live controllers; input events are recorded into editable native MIDI regions. Internal instruments implement different controller subsets; VST3i currently handles note events and named host parameter automation, not arbitrary MIDI CC-to-parameter learning. This is not yet independent input-channel/per-track routing or full MPE/MIDI 2.0 UMP.

## MIDI Learn for Smart Controls

Open Smart Controls, add a Custom Control and choose its real mixer, effect, send or supported instrument target. Press **MIDI Learn**, then move a physical CC knob/fader. The learned number appears beside the control; subsequent messages move its mapped targets using independent ranges and existing automation modes. Use **Add Mapping** to map a single knob/CC to up to eight mixer, send, native effect or supported VST3i targets, with optional inversion per target. **Clear MIDI CC** removes the assignment. One ordinary CC is assigned to one mapped control per track; pedal CC64 is reserved. The binding is saved in native projects, works when the Smart Controls window is closed, and does not also send the mapped CC to the instrument. Different input channels/devices are currently merged in Omni mode; dedicated hardware-port and channel-specific binding remain pending. Each target has independent automation write state; stale bus/effect mappings and undo clear obsolete gestures. CC from a different armed recording target is not consumed by the selected track’s MIDI Learn.

## Driver and library compatibility

ProWave uses the existing open-source [midir](https://github.com/boddlnagg/midir) Rust library, not a bespoke kernel driver. The current build uses its default system backends: ALSA sequencer on Linux, [Core MIDI](https://developer.apple.com/documentation/CoreMIDI) on macOS and WinMM on Windows. The OS or hardware manufacturer's driver must expose a working MIDI endpoint first. Linux's upstream [ALSA USB audio/MIDI driver](https://github.com/torvalds/linux/blob/master/sound/usb/Kconfig) handles class-compliant USB MIDI hardware; compatible routing systems/bridges can present virtual ports. JACK MIDI is a possible future explicit backend or system bridge, not newly bundled here ([JACK](https://github.com/jackaudio/jack2)).

On Windows, class-compliant hardware and compatible vendor drivers are supported by the system; Microsoft's open-source [Windows MIDI Services](https://microsoft.github.io/MIDI/overview/) provides additional MIDI infrastructure, including legacy API compatibility. Native MIDI 2.0/UMP-specific integration is still future work. On macOS, Core MIDI/Audio MIDI Setup exposes supported devices. Some proprietary controllers require a manufacturer driver or firmware; do not install unrelated drivers indiscriminately.

The existing [OpenAV Ctlra](https://github.com/openAVproductions/openAV-Ctlra) integration covers its supported hardware control-surface models, with Edisyn integration for supported synth editor workflows. Neither guarantees every proprietary USB HID controller. No additional device drivers were installed, and no third-party code or device firmware was copied or rebranded.

## Validation

The new multi-input tests verify overlapping notes, pedal and disconnect semantics, direct engine routing, and two real virtual ALSA MIDI ports generating and releasing notes on Linux. No physical MIDI keyboard was attached/verified in this run. Musical Typing has actual egui input tests for physical keys, non-QWERTY layout and releases. Windows/macOS builds are cross-checked from Linux where toolchains permit; native device tests require those systems and real hardware. Compatibility is determined by the system MIDI endpoint and the instrument's supported messages, not a claim that every device works without verification.

### Extended compatibility verification (2026-12-31)

The Linux native ALSA test was re-run with `PROWAVE_REQUIRE_NATIVE_MIDI=1`, so it could not silently skip. Two OS-visible virtual keyboards sent overlapping notes all the way to audible engine output, ordinary CC and sustain, note-on velocity zero, disconnect/reconnect, explicit port selection and panic release. All 14 MIDI-input tests passed, including exhaustive 16-channel MIDI 1.0 pitch, bend, controller and pressure parsing and a 32-device / 16-channel / 128-note ownership stress test (65,536 held keys).

The broader MIDI-related application suite then passed **80 tests, zero failures** with the native ALSA test required. Formatting, strict Linux Clippy and Windows GNU Clippy for the app including tests passed.

Native CI now requests the same virtual keyboard test on macOS Core MIDI. On Windows WinMM, the native test initializes and enumerates input/output endpoints; it does not pretend a physical keyboard exists. On Linux CI the ALSA test is required when the sequencer device is exposed; lack of access is reported explicitly. Actual Windows/macOS runner results await the published commit. This extends automated coverage without installing drivers or changing the release executable.

For physical verification, test a class-compliant USB MIDI keyboard or digital piano (note on/off, pedal, bend), a USB/DIN MIDI interface, multiple devices, hot unplug/replug, and a hardware control surface using its documented OS/vendor driver. No specific manufacturer/model is certified without a device test.
