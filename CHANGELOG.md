# Changelog

What changed in each Pro Wave release. The release workflow copies the section of the version
being released into the GitHub Release notes, so keep one `## <version>` heading per release.

## Unreleased

### New

✅ **Tideswing, an auto-pan (Audio FX > Modulation):** the sound swings from side to side on a slow wave, like a tide coming in and going out. **Rate** is the swings per second (0.05 to 20 Hz), **Depth** how far from the middle it swings (100 % reaches the hard left and right), **Shape** the wave (Sine, Triangle or Soft Square, which stays on a side for a while and then moves), **Offset** moves the middle of the swing to a side, and **Mix** blends with the unswung sound. The pan law is equal power with the middle at unity (a sound in the middle is untouched, a sound on one side is 3 dB louder), so the loudness stays the same as it moves; the pan follows over about 4 ms, so turning Depth or Offset never clicks, and with Depth and Offset at zero the sound passes through unchanged. Written for Pro Wave. Not here yet: following the project's tempo (Rate is in hertz), and a picture of the swing (the window has the sliders).

✅ **Riptide, a frequency shifter (Audio FX > Pitch):** every frequency in the sound is moved by the same number of hertz, not the same ratio, so a note's harmonics stop being whole multiples of it: small shifts make a slow, swirling phase, large ones make bells and robots (a 440 Hz sound shifted by +100 Hz comes out at 540 Hz). **Shift** is -1000 to +1000 Hz, **Feedback** (0 to 90 %) sends the shifted sound round again and again, a rising or falling barber-pole of repeats, and **Mix** and **Output** blend and set the level. It makes a pair of signals 90 degrees apart with a 255-tap Hilbert filter and turns the pair by a rotating angle. The filter delays the sound by 127 samples (about 2.7 ms at 48 kHz), which the mixer compensates for like any look-ahead. Measured here at 48 kHz: a shifted sine comes out at the new pitch with its mirror image and the original both more than 55 dB below it, from 1 to 5 kHz. **Limit:** below about 200 Hz the filter is not accurate and a weaker mirrored copy is heard, so Riptide is meant for the middle and high range of a sound, not for bass. Written for Pro Wave. Not here yet: a picture of the shifted spectrum, and shifting the left and right sides apart from each other.


✅ **Ebbtide and Swell, more from the Fade tool:** with the **Fade Tool** (Tool menu) chosen, **Ebbtide** adds two things: a drag on a *selected* audio region sets the same fade on every selected audio region (a region that is not selected is dragged alone), and **Option-click** (Alt-click) on a fade, or on a crossfade, removes it. **Swell** changes a fade's shape: **Control-Shift-drag** up or down on a fade steps its curve through the three shapes the Region Inspector's **Curve** offers, in order of how much level the fade keeps (S-Curve, Linear, Equal Power; 16 points of pointer per step; up bulges the fade more); every selected audio region takes the shape, and a region has one shape for its fade in and its fade out, as the Inspector shows. Written for Pro Wave. Not done: a drag across the place where two audio regions touch to make a crossfade there, and drawing the fade lines in the shape of their curve.

✅ **Semaphore, an open control interface for other programs (Help > Allow Control by Other Programs):** other programs (the software of a hardware control surface, a script) can now read and drive a running Pro Wave over a local socket, with a protocol that is **open and documented** in `docs/SEMAPHORE.md` (version 1). It is **off until you turn it on** (**Help > Allow Control by Other Programs**; the choice is kept for the next start; `PROWAVE_CONTROL=1` turns it on for one run, `PROWAVE_NO_CONTROL=1` keeps it off). It speaks lines of JSON over TCP on `127.0.0.1` only (never the network), the same on macOS, Windows and Linux; the app writes a new port and a new token to `semaphore.json` in its settings folder (for the user alone where the system has such a mode) and a client's first request must give the token. Requests run on the thread that draws the window through the same functions the menus and the mixer use, so a call does what the click does (Undo works, the project is marked as changed, the engine follows) and nothing reaches the audio thread. Methods: `rpc.ping`, `rpc.hello`, `rpc.methods`, `state.get` (the project, its tracks with name, colour, level, pan, mute and solo, and its markers), `transport.play`, `transport.stop`, `transport.locate`, `track.set` (level, pan, mute, solo, by track number or name; everything is checked before anything changes) and `menu.invoke` (entries that need nobody at the window; those that open one, and the File commands, are refused). A client can subscribe to **events** pushed as things change: `transport`, `tracks` and `meters`, at most 20 a second per topic. Written for Pro Wave: the protocol is its own design and uses nothing from any other company's product or protocol. Not done: regions and notes, effects and plug-in parameters, sends, automation, and opening and saving projects.


✅ **Tidemark, recovery copies of unsaved work:** while the project has unsaved changes, Pro Wave writes a recovery copy of it every two minutes, in a folder of its own in the settings folder (`tidemark`), on a thread of its own and without copying the audio, so it costs almost nothing however long the project is. The copy is never your project file: saving, opening or starting another project removes it. If Pro Wave ends in a crash or a power cut, the next start asks **Recover the project … as it was on …?**: Recover opens it as an unsaved project of the file it came from (a new copy is written at once), Discard deletes the copy with the recordings of that session. The audio of a crashed session (recordings, and audio unpacked from the projects it opened) is kept until the copy is answered. Closing the window, **Quit Pro Wave** included, with unsaved changes now asks **Save**, **Don't Save** or **Cancel** first; before, it closed at once and the changes were lost. Not done: the copy waits while a recording or a bounce runs and is written again two minutes after; on Linux the audio of a crashed session sits in the temp folder, which some systems empty at start-up (the recovery then opens with a *missing media* warning for it).

✅ **A face for Plumbline:** the effect's window is now its own design instead of the generic effect window: a title bar with the lamp, the **preset** menu (Hard Tune (trap), Natural, Subtle, Formant Up, Robot, or Custom when the settings are none of them), **Bypass** and **Reset**; four groups of knobs, **Pitch Core** (Root Key, Scale, Retune Speed, Flex-Tune), **Dynamics** (Humanize, Vibrato), **Formant & Voice** (Transpose, Formant, Throat Size, Vibrato Rate) and **Output Master** (Dry / Wet, and a new **Output Gain** from -24 to +12 dB); in the middle a live graph, swept from left to right, of the pitch the effect hears (gold) and the pitch it makes (cyan), each as its distance from the note aimed at so the corrected pitch lies along the middle, with how much the correction moved the pitch in bars behind them, the note it aims at and how far the singing is from it, and the range of the chosen voice; and below it the twelve notes of the key and scale as a keyboard: a lit key is a note the correction may use, and **a click locks or unlocks a note** (the scale then becomes Custom). Knobs turn by dragging up and down (Shift for fine steps), with the mouse wheel, and go back to their default with a double-click, and every one is automatable. Add Vibrato, Voice and Amount have no knob in this design; they keep their values (and stay automatable). The engine now reports, for each strip, what its pitch corrector hears, makes and aims at, for the graph.
✅ **New faces for the Channel EQ, Tape Delay, Compressor and Chorus:** each effect's window is now its own design instead of the generic effect window, and each keeps working the way the other effect windows do (every knob can be automated and shows its lane while one plays, turns by dragging up and down, Shift for fine steps, the mouse wheel, double-click for the default, and Bypass and Reset as before). The **Channel EQ** shows the response over 20 Hz to 20 kHz with a node for each band that can be dragged (up and down for the gain, the middle node also along for its frequency) above the Low, Mid, Mid Freq, Mid Q and High knobs. The **Tape Delay** draws the dry sound on a glowing line with a tap for each repeat, labelled with where it falls in milliseconds and fainter as the Feedback fades it, above the Time, Feedback, Tone, Ping-Pong and Mix knobs. The **Compressor** draws its transfer curve with the threshold marked and the unity line faint, a meter of the gain reduction that is happening, and the Threshold, Ratio, Attack, Release and Make-up knobs. The **Chorus** draws the two voices of its sweep, parting as far as the Depth says and as fast as the Rate says, above the Speed, Depth and Blend knobs (its Rate, Depth and Mix; the value of a knob shows when the pointer rests on it). Written for Pro Wave and checked with pictures of the running app; not clicked through by hand on macOS or Windows. The other effects (the other EQs, the other compressors, Phaser and the rest) keep the generic window for now.
✅ **Onyx Drum Vault, kits from folders onto the Drum Machine (Window > Onyx Drum Vault):** open a folder of drum samples, however deep, and the Vault sorts every file by what it is, from its name and the folders it is in: kick, snare, clap, closed and open hat, rim, low, mid and high tom, percussion, shaker, crash, ride, 808 bass, effect, or loop (a loop is a loop wherever the path says so). It knows the short codes of drum machines (BD, SD, HH, CP, LT, CY...) as whole words, the names of real kits ("snaaar", "haaatt", "Snap" as a clap) and that a word inside another is not a drum ("what" is not a hat). The window counts the samples of each kind (a click on a kind lists only those), lists them in the order people sort names (Kick 2 before Kick 10), and shows the sixteen pads as the kit would fill them before anything is changed: each pad of the General MIDI layout (keys 36 to 51) takes the first sample of its kind, a missing clap takes a snare, a missing open hat a closed hat, a missing crash a ride, and so on; what is left over (percussion, shakers, 808s, effects) fills the pads still empty; loops are never placed. **Load Kit onto Drum Machine** puts the samples on the pads of the selected instrument track (which becomes a Drum Machine if it is not one) and opens the Drum Machine window; a pad whose sample cannot be read or is longer than 20 seconds keeps its drum and is counted in the message. Written for Pro Wave; the sorting rules are checked against about a hundred real file names. Not here yet: hearing a sample from the list, kits that come with a definition file (SFZ, Hydrogen, DrumGizmo), a remembered library of folders with search and favourites, and the channel-rack style step grid with a sample per channel (the Step Sequencer and the Drum Machine cover the same ground for now).

✅ **Capstone, mastering from a reference (Mix > Capstone…):** pick a target song and a reference track (audio files) and Capstone masters the target so its loudness, frequency balance, peak level and stereo width follow the reference (Logic: the idea of the Mastering Assistant, starting from a sound you like). It finds the loudest parts of both, brings the target's level to the reference's, builds a matching EQ for the middle and for the sides (the sides' EQ is what moves the stereo width) as a linear-phase filter, corrects the level again, and finishes with the **Ridgeline** brickwall limiter, or without a limiter (with or without normalising the peaks). **Peak ceiling** is the original's sample peak (-0.016 dBFS) or a true peak of -0.1 to -1 dBTP, and the finish can be changed after a match without matching again. The window shows the loudness of the target, the reference and the result (LUFS, ITU-R BS.1770-4), the result's true peak, and the matching EQ it made; **Save…** writes a 16-bit, 24-bit or 32-bit float WAV, **Add to Project…** writes it and puts it on a new track. It runs on a background thread with progress and Cancel, in double precision (a 15-minute song needs about 2 GB of memory), and a file longer than 15 minutes or with more than two channels is refused in words. Ported to Rust from a GPL-3.0 program (used under GPL-3.0-or-later; its notice is kept in `crates/prowave-engine/src/capstone/mod.rs`); its numerical routines are reproduced so the output lands on the original's (the original's own comparison test is not part of this repository, so that is not re-checked here). Not done yet: hearing the original and the result against each other at equal loudness, and mastering the selected region or the whole project without exporting it first.
✅ **Plumbline, pitch correction for a voice (Audio FX slot, Pitch):** a new effect (Logic: Pitch Correction) that moves a sung or spoken note to the nearest note of a key and scale, live. Pick the **Key** (C to B) and **Scale** (Major, Minor, Harmonic Minor, Major and Minor Pentatonic, Blues, Chromatic or Custom, whose twelve notes are the **Custom Notes** number), and the window shows which of the twelve notes are allowed. **Retune Speed** is how fast it moves to the note (0 ms is the hard-tuned sound of trap and pop; the pitch is 95 % of the way there in that time); **Humanize** slows the retune on a held note; **Flex-Tune** leaves alone a pitch that is far from any note (so a slide is not snapped); **Vibrato** keeps from 0 to 200 % of the singer's own movement around the note and **Add Vibrato** adds a steady one (**Vibrato Rate**); **Formant** and **Throat** change the character of the voice without changing its pitch; **Transpose** moves it by up to two octaves; **Voice** sets the range the pitch is looked for in; **Amount** and **Mix** blend the correction with the original. The pitch is found with a YIN tracker and moved with a PSOLA shifter that keeps the formants; a sound that is not a clear pitch (breath, consonants, noise) passes untouched. It delays the sound by 8 ms, which the mixer compensates for like any look-ahead, and nothing allocates on the audio thread. Measured on sung-like test tones: a note 30 cents flat comes out within 5 cents of the note. Written for Pro Wave. Not here yet: tuning to the notes of a MIDI track, a Pitch Override automation lane and the pitch meters, which need the app to feed the effect (the engine side is ready and tested), and the note-by-note Pitch Editor for recorded audio, which is the next step.

✅ **Aria, a singing-voice track (Create New Track > Voice > Aria):** a track whose regions hold notes, as an instrument track's do, and words that the Cantor voice sings. Draw or record notes in the Piano Roll (or paste a region of notes onto the track), then open **Window > Aria** with the region selected and write its words: one word to a note, in time order, with `+` for the word's next syllable and `-` to hold the vowel, and `la` for any note left without a word. English words go through a pronunciation dictionary, and Korean (Hangul), Russian (Cyrillic), pinyin with tone numbers and Chinese characters work too. The voice's **Female** and **Child** shares blend three vocal tracts, and **Vibrato Depth**, **Vibrato Rate**, **Breathiness**, **Brightness** and **Ring** shape how it sings. The sound is made in the background a moment after a change (the notes, the words, the voice or the tempo) and plays as audio, so the track has a channel strip, inserts and sends like any other; until the new sound is ready the region plays the one it had. The notes are not played as MIDI. A region shows its notes in the arrangement, copies and pastes with its words, and is saved as notes, words and voice: the sound is made again when the project opens, and kept in a cache folder in the meantime. Notes are sung one at a time: of notes that start together the highest sings, and a note that overlaps the next one ends where it starts. Checked here: a sung note lands at the pitch asked for, the same notes give the same sound twice, the words reach the notes in order, and a saved project brings the words and voice back. Not here yet: a lyric lane in the Piano Roll (the words are one text box for now), hearing the voice while notes are drawn, and tuning the voice's sound to other bodies than the three it blends.

✅ **Cantor, a singing-voice engine (`prowave-cantor`; the Aria track uses it):** a new crate, `prowave-cantor`, that makes a voice by simulating an airway (lungs, vocal folds, a moving tongue, lips and nose) instead of playing recordings, so it needs no sample library and no installed software. Give it notes and words and it sings: lyrics go through an English pronunciation dictionary, and Korean (Hangul), Russian (Cyrillic), pinyin with tone numbers and Chinese characters have their own front ends. The body is a blend of male, female and child anatomies, with vibrato, breathiness, brightness and a singer's ring as controls, and it also has beatbox sounds and animal voices (a songbird, a seal, an elephant, an alligator and other mammals). It is deterministic (the same notes give the same samples on every platform, wasm included), does no I/O, and its voices allocate nothing while they render. Checked here: a sung vowel lands within 40 cents of the note asked for, a higher note is higher, the same phrase gives identical samples twice, and four different bodies make finite, audible sound. Vendored from an MIT-licensed project (its licence and the licences of the two data files are kept in the crate).

✅ **Plug-ins follow the song's tempo and position:** hosted CLAP, VST3 and Audio Unit plug-ins are now told where the song is with every block: the tempo (the tempo map's, with its changes), the beat and seconds, the time signature, the bar, the cycle and whether the song plays. Tempo-synced delays, LFOs, arpeggiators and gates follow the project now. Until this, a VST3 plug-in always saw 120 BPM and a CLAP plug-in no transport at all. A CLAP plug-in gets a transport event with the block, a VST3 plug-in its `ProcessContext` (with the musical position, bar, cycle and the frames to the next MIDI clock), and an Audio Unit its host callbacks (beat and tempo, musical time location, transport state); a plug-in in its own process gets the position in the shared memory with the block. Checked with a real CLAP plug-in, in-process and in its own process, and against the VST3 and CLAP structure layouts. Not done: LV2 plug-ins (their time comes through an atom port) and the recording state (the engine does not know it yet). The Audio Unit callbacks are written for macOS and are compiled and unit-tested on CI's macOS runner, but have not been tried with a real Audio Unit on a Mac.
✅ **Lantern, a MIDI monitor (Window > Lantern):** every MIDI port on the computer and what goes through it, to watch and troubleshoot an external MIDI rig from inside Pro Wave. The **Output** and **Input** lists show each port, with a badge for the project's MIDI **Clock** or MTC output and the names of the tracks that send to it. **Clock** reads the tempo each port's MIDI Clock gives and how steady it is (the spread between ticks, in milliseconds), for the clock Pro Wave sends and the clock it receives. **Activity** lists the messages Pro Wave sends and receives, newest first, with the time, an arrow for the direction, the port and the message in words ("Note On C3 velocity 100, channel 1", "Controller 64 Sustain = 127", "Pitch Bend +1024", "System Exclusive, 6 bytes"); it can be paused and cleared, and clock ticks and Active Sensing are left out of it so they do not bury the rest. **Send Test Note** plays middle C on any output port and channel, and **All Notes Off** releases everything on a port, on all 16 channels. Checked with a real virtual MIDI port, in and out. In every language.
✅ **Slipstream, monitoring through the output's own audio thread (macOS, Windows and Linux; off by default):** with **Settings > Audio > Slipstream** on, the default output and the default input run in one audio thread, so a monitored input is read in the thread that renders the sound going out instead of waiting for a stream of its own. On **macOS** that is a single Core Audio callback of the default output device (input and output on one clock: no drift, no resampling). On **Linux** it is one ALSA thread that plays and records, on the sound server's `default` pair (PipeWire or PulseAudio) or, failing that, the first sound card that can do both: the playback and capture of a card are linked so they start together. On **Windows** it is the low-latency WASAPI output with the default input read in the same loop; Windows runs an input and an output as two streams, so two different devices still have their own clocks and the monitoring feed converts the rate if they differ. It serves monitoring only; recording still opens its input as before. It needs the default output (a chosen device uses the usual way), and if it cannot start (no input, a format it does not take) the usual output is used. Written from scratch. **Linux was tried on a real sound card** (a second of playing and recording at 256 frames, 48 kHz, with the recorded input arriving); **macOS and Windows were not tried on real hardware** (no Mac or Windows machine here): they are checked to compile and lint, and the block-level logic is tested, so please report what you hear.

✅ **Vortex Pulse, a compression sustainer pedal:** a new Audio FX slot effect (Logic: the compressor pedals of the Pedalboard) with its own pedal window. **Level**, **Tone**, **Attack** and **Sustain** are pots from 0 to 10 (noon is 5), as on the hardware, so published settings carry over. **Sustain** raises the gain and how hard it compresses; **Attack** trades how fast it reacts against how long it holds on (its release); **Tone** is a treble cut and boost, flat at noon; **VCA** switches between the 1986 part and the later one, which has a little more gain. A feedback detector follows the output, so 20 dB more input is only a few dB more out, and the low notes are compressed less than the high ones. The window is the pedal's face: the glass panel, the knobs with their ends, the VCA selector, the lamp (lit further as it compresses) and the footswitch, which bypasses. Ported to Rust from a GPL-2.0-or-later program (used under GPL-3.0-or-later; its notice is kept in the files) and checked against the original program on 14 cases (about -120 dB error). Measured against the Compressor and Hornet: it holds a plucked note's decay about as well, but it adds 2.6 % distortion at -20 dBFS and costs about 130 ns per stereo sample.

✅ **A faceplate for the Hornet Compressor:** its window is now its own design instead of the generic effect window. A title bar with the logo, the strip's name and the effect's name (the chevron folds the window to its header, the cross closes it); a breadcrumb with **Bypass** (outlined while on, filled while bypassed) and **Reset**; the compression curve with its glow, the area under it and the threshold marker (with its level), and a segmented **GR** meter that lights from the bottom as the gain reduction grows; and the seven dials in three groups: **Input & Drive** (Input, Mix), **Dynamics & Timing** (Attack, Release, Ratio) and **Output & Stereo** (Output, Stereo Link). Dials turn by dragging up and down (hold Shift for fine steps), go back to their default with a double-click, and are automatable like the other windows' (a dial whose lane plays is held and shows the lane's value). Ratio steps through its five settings, and Stereo Link is a switch: click it, or drag it up and down.

✅ **Hornet Compressor:** Pro Wave's FET-style peak compressor for any Audio FX slot (Logic: the Compressor's Vintage FET model). **Input** drives the sound into a fixed threshold, so more Input means more compression, and **Output** sets the level after it. **Attack** and **Release** are dials from 1 to 7, 7 the fastest: attack from 800 µs down to 20 µs, release from 1.1 s down to 50 ms. **Ratio** is 4:1, 8:1, 12:1, 20:1 or **All**, all the buttons in: a very hard, gritty limit. The detector listens after the gain cell and follows the peaks of the waveform, so at fast settings it ripples with low notes, and the gain cell adds a little second harmonic as it works harder: the bite these compressors are known for. **Mix** blends in the dry sound for parallel compression, and **Stereo Link** makes both channels move together, for buses. The window draws the curve and the gain reduction live. Against the plain Compressor at the same gain reduction, the fastest Hornet holds the first 2 ms of a drum hit about 2.7 dB lower and adds audible colour (2.8 % distortion on a 100 Hz tone at 4:1, 0.96 % at the middle dials). It costs about 55 ns a stereo sample. Written from scratch for Pro Wave from the published behaviour of such units; no code from elsewhere.

✅ **Keep Formants for Flex Pitch:** right-click an audio region with a Flex edit > Flex Pitch > **Keep Formants**, and pitch moves keep the formants of a voice where they were, so a voice moved up does not sound small and one moved down does not sound big (Logic: Flex Pitch's formants). **Let Formants Follow Pitch** turns it off again. It is off by default, as it suits voices: on a plain tone a big move down sounds worse with it. Saved with the project; older projects open with it off, sounding as before. In every language.

✅ **Flex Polyphonic and Flex Pitch use Tideway:** the Polyphonic Flex Time mode now stretches with Tideway's phase-locked vocoder instead of WSOLA, so the notes of a chord stay together and steady (in the test chord the level wobble of a note drops from about 10 % to under 5 %, and half of WSOLA's at most); Rhythmic, Monophonic and Tempophone keep WSOLA, whose attacks are sharper. Flex Pitch moves notes with Tideway in every mode, and can keep the formants of a voice in place (`shift_pitch_keeping`); the switch for it in the app comes next. Pitch moves of the same amount that overlap are made in one go, and an edit's total work is bounded, so even wild edits finish quickly.

✅ **Tideway time and pitch (in `prowave-stretch`):** a second way to stretch and pitch-shift audio next to WSOLA, for polyphonic material and pitch moves (Logic: Flex Time Polyphonic, Flex Pitch). **Tideway** streams, so it can run while a region plays, and the stretch and the pitch can change while it runs; its engine, **Undertow**, is a phase-locked vocoder that keeps the partials of a chord together; and **Vowel Anchor** keeps the formants of a voice in place when the pitch moves, so a voice shifted up does not sound smaller. Measured against the WSOLA stretcher Pro Wave uses now: on a chord of rich notes it leaves 3 to 5 dB less spurious energy and much less wobble in the notes' level, a voice shifted up a fourth keeps its formants within 1.3 dB (16.6 dB off without), and it runs about twice as fast; WSOLA keeps attacks about 2 dB cleaner, so it stays for Rhythmic and Monophonic. Ported to Rust from a GPL-2.0-or-later C++ library (used under GPL-3.0-or-later; its notice is kept in the files) and checked against the original: 14 cases agree to 70 to 105 dB. Not yet used by the Flex modes: that is the next step.

✅ **The ruler follows the zoom, as in Logic:** zoomed in, the beats of the Tracks area ruler get numbers, short ("2", "3", "4") and then in full ("5.2", "5.3"), and closer still the divisions (16th notes) get lines and then numbers ("5.2.3"); 6/8 bars split each eighth-note beat in two, and bars of 16th-note beats have no divisions. Zoomed out, bar numbers thin out to every 2nd, 4th, 8th… bar. Whether a row of numbers fits is decided by measuring its widest number, so numbers never run into each other at any zoom or interface size. The way the rows appear is adapted from the decade and year headings of the OpenTimeline renderer (MIT licence; the notice is kept in `ruler_marks.rs`).

✅ **Mosaic Decimator and Dustbowl Lo-Fi:** two built-in effects for any Audio FX slot, asked for in issue #183 (a decimator and a lo-fi plug-in, so nobody has to install one). **Mosaic Decimator** (Logic: Bitcrusher) rounds the sound to 1 to 24 **Bits** and holds it at a **Rate** of 500 Hz to 48 kHz (the ratio does not have to be whole, so the aliasing glides), with **Dither**, **Mix** and **Output**; at 24 bits and the full rate it passes the sound exactly. **Dustbowl Lo-Fi** is worn tape and a dusty record: **Wow** and **Flutter** bend the pitch by a few cents, **Drive** is tape-style saturation, **Hiss** and **Crackle** add noise and clicks, and **Low Cut** and **High Cut** make the narrow band of a cheap player, with **Mix** and **Output**. Both add no delay, are safe for any setting and are written from scratch for Pro Wave. They are listed under Distortion in the plug-in picker.

✅ **`prowave-dsp-kit`, a Rust port of the `dsp` audio processor (all 11 parts):** a new crate with the effects of Michael Barbour's `dsp` program (ISC licence; the notice is kept in the crate), written in Rust so it builds for Windows, macOS, Linux and the browser. It has the effect chain with channel selectors, latency alignment between channels and flushing of the effects' tails; the command-line argument parsing; all the biquad filters (first- and second-order low, high, band, notch, all-pass, peak and shelves, the Linkwitz transform, CD de-emphasis and a raw biquad); gain, mult and add; mid/side; crossfeed; channel remixing; noise; dither with noise shaping (flat, sloped, Lipshitz and Wannamaker curves); the all-pass decorrelator; and delay, with whole-sample delays that keep the channels aligned, fractional delays (all-pass and Thiran filters) and random modulation with polyphase interpolation; and, new in part 4, FIR filters by FFT convolution (`fir`) and without latency (`fir_p`, partitioned), windowed-sinc low-pass and high-pass (`sinc`, with Hann, Hamming, Blackman, Nuttall, Albrecht and Kaiser windows), the Hilbert transform and the sample-rate converter (`resample`); and, new in part 5, zero-phase reverse IIR filtering (`-r` on every biquad filter, by Vicanek's algorithm, with the chain merging neighbouring ones as the original does). New in part 6 is `matrix4`, the active matrix decoder that steers a stereo pair into front and surround channels (2/2 and 2/4 layouts, direct path, shelf and low-pass contour, phase flip). New in part 7 is `matrix4_mb`, the multiband version: 13 or 21 bands of all-pass crossovers (Butterworth, Chebyshev or elliptic), each band steered on its own, with an estimate of the delay between the channels (up to 1 ms, as from spaced microphones) that can line them up per band, a linear-phase correction filter, and optional crosstalk cancellation. New in part 8 are the meters `levels` (average and peak per channel, with the original's bar display) and `stats` (DC offset, minimum, maximum, peak, RMS, crest factor, peak count and position, with true-peak interpolation by `-i`), whose readings the chain returns, and the rest of the original's command-line syntax: effect blocks `{ … }` whose selectors count only the channels selected where the block starts, `!` for an effect allowed to fail and `\word` for arguments. New in part 9 is the rest of the chain's optimiser: neighbouring `gain` and `mult`, `add`, `delay`, biquad and `dither` effects are merged as the original merges them, biquads also across remixes (following the channels, in part when only some fit). This changes the sound, not only the rounding: two fractional delays become one all-pass, and merged dither effects draw from one noise generator as the original's do. New in part 10 are effects files: `@file` reads a file of effects (comments with `#`, quoted words, backslash escapes) as a block of the chain, its paths relative to the file that sources it, with `~/` and the `%r`, `%k` and `%c` substitutions; the host supplies the reading, so the crate itself still touches no files. `new_thread` is accepted too: it gives the same samples and keeps the optimiser from merging across it, as in the original. New in part 11, the last, is `watch` (Hot-Reload Rack): effects loaded from a file into a sub-chain that is replaced, with a 100 ms crossfade, when the file is loaded again; as in the original, effects with another output rate or channel count are refused, and `-e` requires an end-of-file marker. The host watches the file and calls the reload, so the audio thread never waits for a lock or frees memory. It is checked against the original program itself: 216 cases are run through both and match sample by sample, and the `stats` tables match its printout character by character. Every component also has a Pro Wave name with the same meaning (Lattice Low-Pass, Level Trim, Echo Dock Delay…). Not ported, on purpose: the zita-convolver and LADSPA host effects (native libraries; `fir_p` stands in for the first, as in the original without it) and the original's sound-card and file backends.

✅ **Kestrel EQ:** a console-style channel equaliser for any Audio FX slot (Logic: Vintage Console EQ), asked for in issue #192. A switched **HPF** (50, 80, 160 or 300 Hz, 12 dB per octave), a switched **Low** shelf (35, 60, 110 or 220 Hz, up to 16 dB), a switched **Mid** bell (0.36, 0.7, 1.6, 3.2, 4.8 or 7.2 kHz, up to 18 dB) and a **High** shelf at 12 kHz (up to 16 dB); every switch has an Off position. **Drive** is an input transformer before the EQ: soft saturation with a little even-order colour that keeps the level the same, so it changes the colour and not the loudness. **Input** and **Output** trims of 24 dB, a **Phase** switch, and a **Mode** that takes the EQ out of the circuit or works on the left and right, the mid or the side only. The window draws the curve the sound gets. Written from scratch for Pro Wave; it follows the published control layout of the console, so the curve is the layout's, not a measurement of a hardware unit.

## 0.3.3

A small release: Hydrogen drum kits make sound, and recording no longer ends empty because of the device delay. Everything in 0.3.2 is unchanged.

### Fixed

✅ **Less CPU while a project plays:** the window used to redraw at the screen's full refresh rate whenever the playhead or a level meter moved, which kept a small CPU (or a machine with no graphics driver, where the interface is drawn by the CPU) busy. It now redraws about 30 times a second while something moves, and about 15 times a second when the interface is drawn by the CPU. Mouse and keyboard input still redraw at once. Measured here playing a 60 second stereo file: 11 % of a core before, 6.5 % after; on software OpenGL the load halves.

✅ **Hydrogen drum kits play (issue #182):** a kit loaded but made no sound. The SoundFont Pro Wave builds from a kit put each sample's reference before the zone's attenuation, and a SoundFont reader takes a zone whose last setting is not the sample for a global zone, so a kit whose instruments had one layer each (most of them) played nothing. The order is now the standard one. Also: the notes of a kit's instruments are read from Hydrogen's own `midiOutNote` tag (only the older `midi_out_note` was read, so instruments on notes other than 36, 37, 38… were on the wrong key), a kit's name is read when `<drumkit_info>` is the file's root, and a layer's gain is now applied (it was ignored, and would have been ten times too quiet).

✅ **Musical Typing starts at the kit's pads on a drum track:** a drum kit has its pads from C1, and Musical Typing started at C3, so the keys played above the pads and nothing sounded. The first time a drum kit track (the Drum Machine, a Hydrogen kit or a SoundFont drum kit) is the selected track, the keyboard moves to C1; the octave keys still change it.

✅ **A take is never emptied by the input's delay, and a silent input is noticed:** a recording used to start that many frames late (the output delay plus the input's own delay, to line the take up with the song), and a delay that was wrong or longer than the take left a file with no audio and the message "no audio arrived from the input". The file now keeps everything from the moment you press record, and the region skips the delay inside it (the same alignment, but a wrong delay costs a little alignment, never the take; a take shorter than twice the delay is kept whole). An input that opens but sends no audio at all for two seconds is dropped for the system's default input, and if that is silent too the status line says so and names the input (check the system's input device and volume and, on Windows and macOS, the microphone permission). Choosing an input no longer fails when one of the audio systems on the computer (JACK, say) cannot list its inputs.

## 0.3.2

A small release: Italian, a fix for recordings that came out empty on some sound cards, and downloaded Hydrogen drum kits. Everything in 0.3.1 is unchanged.

### New

✅ **Italian:** *Help > Language* now has Italiano, with all 943 texts translated (thank you thelizardway). The longest labels in the Inspector and the Mixer were shortened so they fit. The wording has not been reviewed by a native speaker yet.

### Fixed

✅ **Recording no longer ends empty on some sound cards (issue: "no audio arrived from the input"):** a take was cut that much later than the delay the audio system reported for the input, and some systems report a capture time on another clock, which came out as a delay of hours, so no sample ever belonged to the recording. A delay above half a second is now taken as unknown (nothing is cut). If a take still holds nothing, the message names the input and says how many frames it ever delivered (0 means the system never sent any audio: check the input in the system's sound settings and that the microphone is allowed and not muted).

✅ **Downloaded Hydrogen drum kits can be chosen:** **Choose Hydrogen Drum Kit…** only listed `drumkit.xml` files, so a kit as it is downloaded, a `.h2drumkit` file, never showed in the file window. The window now lists `.h2drumkit` files too; Pro Wave unpacks the one you pick into its own folder (`drumkits` next to the settings) and plays it from there. Unpacking is careful with files from the internet: names that leave the folder, links and archives of more than 4096 files or 1 GB are refused. A kit you unpacked yourself is still chosen by its `drumkit.xml`.

## 0.3.1

A small release that fixes the plug-in menu and the Library's instrument names. Everything in 0.3.0 is unchanged.

### Fixed

✅ **The plug-in menu scrolls and stays open (issue #163):** a submenu with hundreds of plug-ins (one manufacturer's whole VST3 bundle, for example) ran off the bottom of the screen and could not be scrolled. Every list in the Audio FX menu (the categories, the manufacturers, the formats, LADSPA and the search results) now scrolls and is about as tall as the main menu, never more than three quarters of the window, and a submenu opens level with the name that opened it (its first row sat 7 points too low). Clicking the search field no longer closes the menu: the menu closes when you choose something or click outside it. The search used to show only the first 24 plug-ins it found; it now lists all of them.

✅ **More VST3 plug-ins found on Linux (issue #163):** a VST3 bundle whose library has another name than the bundle (for example `DejaVu.vst3` holding `libdejavu.so`) was skipped without a message; it is now listed.

✅ **The Library names only the instruments a track plays (issue #167):** the Library's Sampler, Vintage B3, Alchemy, ES2, E-Piano and similar entries named an instrument the track did not get, so the mixer's instrument slot showed one that the Inspector could not open. A Library patch now keeps the track's own instrument label and plays the patch's sound, a new software instrument names no instrument until one is chosen, and a Library drum kit still gets a drum pattern. Saved projects that name a Library instrument load with no label. Not done: a Vintage B3 panel and Sampler content for the Library; those patches still play as synth sounds and no window opens for them. The Sampler itself opens from the Inspector (**SoundFont > Sampler**).

✅ **Reverse Region works (issue #171):** Reverse Region in a region's right-click menu now changes what plays: the engine was not told to rebuild the song, so the clip kept playing forwards.

## 0.3.0

### All systems (Windows, macOS, Linux)

✅ **Pencil tool draws MIDI regions (issue #154):** the Pencil is now in the Tracks area's left-click tool menu, with its own icon. On a MIDI or instrument track, a click on an empty lane adds a one-bar empty region, and a drag sets its length; both snap to the grid. Audio tracks are not affected.
✅ **Piano Roll and Score follow the playhead (issue #150):** while playing or recording, the Piano Roll and the Score scroll with the playhead.

✅ **One plug-in system for LADSPA, CLAP, VST3 and Audio Unit:** every plug-in format now shares the same Audio FX slot, the same project file entry, the same picker menus and one **Window > Plugin Manager**, which lists all of them by manufacturer (a LADSPA library that could not be read is listed at the bottom with the scan folders). CLAP, VST3 and Audio Unit plug-ins keep their own settings and, on macOS and Linux, run in a process of their own; LADSPA effects keep their settings in the effect window. Every plug-in adds one 128-sample block of delay, which the mixer compensates for.

✅ **Import of more formats (File > Import):** MusicXML Score (`.musicxml`, `.xml`, `.mxl`), Guitar Pro (`.gp`), Hydrogen Song (`.h2song`, as a Drummer track) and REX Loop (`.rx2`, `.rex`, one region per slice, with the loop's tempo applied to an empty project) are in the menu and accept drops. MusicXML and Guitar Pro notes become instrument tracks. A file with no notes, or one that cannot be read, leaves the project as it was. Not done: the score's own tempo changes, and notation beyond the notes.

✅ **Vamp analysers in the Plugin Manager:** the Plugin Manager lists installed Vamp analysers, read in a child process with a time limit, and the folders it looks in (`VAMP_PATH`, or the system's). A library that fails three times is left alone until **Retry Failed Plug-ins**.

✅ **Bounce to FLAC:** **File > Bounce > Project or Section…** now offers a FLAC file next to WAV: pick FLAC in the file type list, or name the file `.flac`. The file is lossless 24-bit stereo and smaller than the WAV; Pro Wave already read FLAC, so a bounce can be dragged straight back in. The encoder is written in plain Rust (no extra libraries) and the tests decode what it writes. Track and region bounces still write WAV.

✅ **Audio output device and I/O buffer size:** Project Settings > Audio chooses the output device (System Default first, then the system's outputs) and the I/O buffer size (32 to 1024 samples, limited to what the device supports), as Logic's Settings > Audio does. The engine restarts on the new output at once: playback stops and the playhead stays where it was, and a recording or a bounce has to finish first. Output Latency shows the buffer's latency in ms, plus the device's reported output latency when the engine knows it. The choice is remembered between runs (`audio.txt`); if the saved device is gone, the system's default is used and the status line says so. Not done yet: choosing the sample rate, choosing the input device (inputs are still chosen on each audio track), aggregate and multi-channel outputs, and a round-trip latency figure.

✅ **Musical Typing (issue #100):** **Window > Show Musical Typing** (Ctrl+K, Cmd+K on macOS) turns the computer keyboard into a MIDI keyboard for the selected instrument track, with a window that looks and works like Logic's. The home row plays the white keys (A S D F G H J K L ; ' from C) and the row above plays the black keys (W E T Y U O P). **Z** and **X** change the octave (shown as C3 for middle C), **C** and **V** the velocity. **1** and **2** bend the pitch down and up (released, it springs back), **3** to **8** set the modulation from off to maximum, and **Tab** is the sustain pedal (held, released keys keep sounding). The keys can also be played with the mouse. The notes are the same live notes a MIDI keyboard makes, so they play any instrument (synth, SoundFont, Sampler, Drum Machine, Electric Piano or an external MIDI instrument) and are **recorded** into the region while recording, with the bend and modulation as controllers. Pitch bend and modulation are heard on SoundFont instruments and on external MIDI instruments; the other instruments ignore them (they are still recorded). While Musical Typing is open the letter keys are notes, so Y, I and X no longer toggle the Library, Inspector and Mixer; typing in a text field is never taken, and keys with Ctrl, Cmd or Alt are left to the app's own commands.

✅ **Drum Machine (issue #109):** a drum instrument with sixteen pads on the keys 36 to 51 (the General MIDI drum layout), for any instrument track: in the Inspector, **SoundFont > Drum Machine**, then **Edit Drum Machine…** opens a window with a 4 × 4 grid of pads you can click to play. Every drum can be **synthesized** (no samples): a Kick (a sine falling in pitch, with a click), Snare (two tuned bodies and noise), Clap, Closed and Open Hi-Hat (six metallic square oscillators), Tom, Cymbal, Cowbell and Rim Shot; or a pad can play a **Sample** you load (WAV, AIFF, FLAC, MP3, CAF, OGG or M4A, up to 20 seconds). Each pad has **Tune**, **Decay** (how long it rings; for a sample, how much of it plays), **Tone**, **Level**, **Pan** and a **Choke Group** (a closed hi-hat cuts an open one). The starting kit is a General MIDI kit, velocity changes the level and the punch, changes move while the kit plays, and the kit is saved in the project (samples by path). The **Step Sequencer** names its rows after the pads. 24 voices; synthesized drums use no memory and no allocation on the audio thread. Not done: per-pad filters and envelopes beyond Tone and Decay, pad outputs to separate mixer channels, a choke between a sample pad and a synthesized one that are in different engines (they choke within each kind only), and importing other drum-machine kits.

✅ **Sampler (issue #110):** a sample-playing instrument for any instrument track: in the Inspector, **SoundFont > Sampler** has **Load SFZ Instrument…**, **Load EXS Instrument…** and **Load Audio File (Quick Sampler)…** (one sound played across the keyboard, with its root key and a loop switch). Each zone is a sample with its key and velocity range, root key, tuning, level, pan, loop and amplitude envelope. Notes play the sample at the right pitch (4-point cubic resampling, any sample rate); velocity layers are chosen by the note's velocity and overlapping zones layer; loops are none, one-shot (drums ignore the key coming up), continuous, or sustain (loops while held, then plays the tail); SFZ **round robin** (`seq_length`, `seq_position`) takes turns for each key; **choke groups** (`group`, `off_by`, and EXS exclusive groups) cut an open hi-hat with the closed one. Dials: Level, and an Attack and Release that add to every zone's own. 32 voices. Samples are read and decoded in the background (WAV, AIFF, FLAC, MP3, CAF, OGG, M4A; up to 120 s each and 256 MB per instrument), and the instrument is saved in the project by its file path. Not done: the sample's own loop points (WAV `smpl` chunk) are not read, so a loop without points uses the whole sample; release triggers; filters and modulation; EXS round robin; an editor for zones.

✅ **Electric Piano (issue #117):** a physically modelled reed piano in the manner of the Wurlitzer 200A, as a track instrument: in the Inspector, **SoundFont > Electric Piano**. No samples: each note is a struck steel reed (seven bending modes with the beam's non-harmonic frequencies, the upper ones dying fast, softer blows exciting fewer of them), through an electrostatic pickup whose response is not linear (it makes harmonics that grow with the note's loudness), a saturating preamp and a small speaker. **Tremolo** changes the preamp's gain, so it moves the tone and not only the volume. Dials: Tremolo, Tremolo Rate, Bark, Tone, Decay and Level; they move while notes ring and are saved with the project. 32 voices, slight differences between reeds, no allocation on the audio thread. It was written from scratch; the free OpenWurli plug-in was only a reference for which stages matter.
✅ **Space Designer loads your own impulse responses (issue #111):** in the Space Designer window, the response menu has **Load Impulse Response File…** (WAV, AIFF, FLAC, MP3, CAF, OGG or M4A). A mono file is heard on both sides, a stereo file as it is, and a four-channel "true stereo" file uses its left-to-left and right-to-right responses; with more channels the first two. The file is read and resampled to the project's rate in the background (only its first 12 seconds, and files over 256 MB are refused), Length is set to the file's length, and Size, IR Offset, Reverse, the envelopes, the filter, X-Over and Output EQ all work on it. The display draws the file's response. The file is saved in the project by its path (like a SoundFont); if it is gone, the built-in response chosen by IR plays and the window says so. It works on the Stereo Out too.

✅ **LADSPA plug-ins in the Audio FX slots (issues #64, #115):** every Audio FX slot, the Stereo Out's included, now has **LADSPA Plug-ins** in its plug-in menu (and in the search), listing the effects found in `LADSPA_PATH` or the usual folders (`/usr/lib/ladspa`, `~/.ladspa`, the macOS and Windows equivalents). A plug-in shows its own controls, with their names and ranges, as knobs (toggles show On or Off, whole-number controls step), and every control can be automated like a built-in effect's. A mono plug-in runs once for each side, so the stereo image is kept; the delay a plug-in reports is made up for by delay compensation. The plug-in is saved in the project by file and name, and found again by file name on another machine; a project that names a plug-in this computer lacks opens with the sound passing through. **Window > Plugin Manager** lists what was found, the folders, and any library that failed. Libraries are read in a child process with a time limit (`prowave --scan-ladspa <file>`), so a plug-in that crashes or hangs while it is scanned does not close the program; after three failures a library is left alone (`quarantine.json`) until **Retry Failed Plug-ins**. Not done: DSSI synths, a plug-in's own window, and running plug-ins in a separate process while they play (a plug-in that crashes while processing still ends the program).

✅ **Fixed: knobs of effects on the Stereo Out strip did nothing:** the Stereo Out's effect windows ignored every knob except Space Designer's. They now move the setting.
✅ **Inspector channel strips:** the inspector is now as narrow as Logic's, so its two channel strips (the selected track's and Stereo Out's) are the width of a Mixer strip instead of half again as wide. Their empty slots are named as Logic names them (Audio FX, Sends, Group), and the Stereo Out strip has its Group slot.

✅ **Plug-ins (CLAP, VST3, Audio Units):** third-party audio effects now load in a channel strip's Audio FX slots, the Stereo Out strip's included. The slot's menu lists the installed plug-ins below Pro Wave's own effects, in a submenu for each format (Audio Units on macOS, CLAP, VST3) and then for each manufacturer; the search field finds them by name. Double-click a slot for the plug-in's **own window** (macOS), laid out as Logic's: a dark header with the blue power button (Bypass), the plug-in's interface, and its name along the bottom. The slot's menu also has **Controls**, Logic's other view: every parameter as a slider with the value in the plug-in's own wording (double-click a slider for its default); this is also what Windows and Linux show for now. Plug-in parameters can be **automated**: the first 256 of each plug-in are in the Automation editor's Parameter menu, lanes play them, and moving a slider of the Controls view in Touch, Latch or Write records it. Each plug-in runs in a **process of its own** (macOS and Linux): one that crashes or hangs while playing leaves the sound passing through its slot instead of taking Pro Wave down, and its Controls window says so and offers **Reload**, which starts it again with the settings it had a few seconds before. Plug-ins are saved in the project with their own state, a plug-in that is not installed on the computer that opens the project keeps its slot and its state, and a plug-in's delay is compensated like any effect's. **Window > Plugin Manager** (it was greyed out) lists every installed plug-in with its type and manufacturer, by manufacturer as in Logic, shows the delay of the ones in use, and scans again with Rescan. Each plug-in file is scanned in a separate process too. The scan runs at every start, as Logic's does: the list kept from the last run fills the menus at once, and plug-ins added, changed or removed since are picked up in the background. A plug-in a project uses that is not installed shows its slot in orange (hover for its manufacturer and format) and passes the sound through; it is loaded again, with its settings, when it is installed and found by the next scan. Not done yet: instruments (only effects are hosted); recording automation from the plug-in's own window (use the Controls view); Logic's preset menu, Compare, Copy and Paste in the plug-in window's header; the plug-ins' own windows on Windows and Linux; a process of its own for each plug-in on Windows (a plug-in that crashes there still takes Pro Wave with it); side-chain inputs and surround.
✅ **Pult EQ:** a Pultec-style tube equaliser for any Audio FX slot (Logic: the Vintage EQ family), asked for in issue #120. The **low band** has a corner of 20, 30, 60 or 100 Hz with a Boost and an Atten dial (up to 16 dB); with both turned up you get the "Pultec trick", lows that swell with the area above them tightened. The **high band** has a Boost bell at 3 to 16 kHz with a Bandwidth dial, and an Atten shelf starting at 5, 10 or 20 kHz. **Drive** adds tube saturation with a little even-order colour, anti-aliased without oversampling (so no added delay) and level-compensated, so it changes the tone and not the loudness. **Mode** switches the EQ off, or has it work on left and right, or on the mid or the side signal only. Input and Output trim, every dial automatable, no delay reported to delay compensation. It was written from scratch for Pro Wave; the layout follows the free Pult EQ plug-in.
✅ **UI tweaks (issue #118):** (1) the Editors (scissors) button no longer touches the Rewind button: the LCD and the transport move right when the window is narrow, and the squeeze is shared with the right-hand side when it cannot fit both. (2) **32 colours** in Track > Assign Track Color (16 new darker, softer and paler ones); clips use their track's colour. (3) **Tooltips:** hover a control bar button, or the M, S, R and I buttons of a track or mixer strip, and a box says what it does (translated into all 16 languages).
✅ **Quiet recordings no longer look flat (issue #119):** waveforms were drawn on a straight scale, so a microphone recording that peaks at 5 to 20 % showed as a thin line. They are now drawn on a soft logarithmic curve: silence is still a line and full scale is still full height, but quiet audio shows its shape. Only the picture changed, not the audio.

✅ **15 effects per strip and 8 sends:** an Audio FX chain now holds 15 effects and a channel strip 8 sends, Logic's limits (they were 8 and 4). Older projects load unchanged; the mixer grows the insert and send rows as they are filled.

✅ **Split and Join on audio, Pattern, Drummer and take-folder regions:** Edit > Split at Playhead and Join now work on every kind of region, as in Logic. An audio region splits into two regions that play the same file on: the right one starts reading the file at the cut, so the two sound like the one region (the fade is kept only on the outer edges). Join puts them back together when they are the next part of the same file, and an audio region can be split again. A Pattern or Drummer region keeps its settings on both sides, each with the notes it had on its side of the cut; Join keeps the settings when the pieces share them, and otherwise makes the joined region plain MIDI. A take folder splits into two folders, each take and the comp cut at the playhead, and joins take by take when both have the same number of takes. Each split and join is one undo step. Not done yet: Flex Time and Flex Pitch regions cannot be split or joined; a piece of a split audio region cannot take Flex, Smart Tempo or Normalize, which read the whole recording and say so; a MIDI note that crosses a cut ends there, so joining the pieces does not give its end back.
✅ **Vintage B3 organ:** the Library's Vintage B3 Organ patches now play an additive drawbar organ — nine drawbars (16' to 1'), percussion on the second or third harmonic, a key click and a Leslie rotor with chorale and tremolo speeds — instead of the two-oscillator approximation. Not done yet: a dedicated B3 panel, separate horn and rotor speeds, distortion, and drawbar automation.
✅ **Rename Project…:** **File > Project Management > Rename Project…** now opens Project Settings on its General tab, where the project's name is edited — the name the window title and a Save As default to. The entry used to be greyed out.
✅ **GarageBand projects (audio):** **File > Import > Other Projects…** takes a GarageBand `.band` bundle (the macOS folder) and adds an audio track for each of its audio files, read from the project's `Media/` folder. The project's tempo, signature and arrangement (MIDI regions, where each audio region sits) are not read yet — `GARAGEBAND-FORMAT-SPEC.md` has the plan — and an iPad/iPhone `.band` zip is recognised but says to unzip it first.

✅ **Logic Pro projects (`.logicx`):** **File > Import > Other Projects…** adds a Logic Pro project's tracks to the open project, and **File > Open** makes a new project from one (the bundle itself is never written). Instrument, audio and aux strips come with their names and pans; their **MIDI notes** (at Logic's 960 pulses per quarter note) and **audio regions**, placed where the project has them, come too. Their **Audio Unit plug-ins** come with the settings the project saved (loaded into FabFilter Pro-Q 4 as a check; not yet compared by ear with Logic). A plug-in that is not installed here keeps its settings and shows orange until it is installed. Channel EQ, Compressor and Space Designer become Pro Wave's effects with their default settings. A project with no regions yet takes its tempo and time signature. A window lists what was carried over and what was not. Not carried over yet, because the format is not known: volumes (the project stores a fader position whose curve is not documented, so tracks stay at 0 dB), mute, solo and plug-in bypass, the settings of stock Logic plug-ins (Sampler, Sample Delay and the rest), the Sampler's instrument files, and Audio Unit instruments.
✅ **Space D is now Logic's Space Designer:** a convolution reverb with its own window (light grey, dark top bar, Sampled IR and Synthesized IR tabs, the response drawn with its Volume Envelope, and the orange controls below). Open it from the Audio FX slot or with **Mix > Space Designer > Show**. It has six built-in impulse responses (03.0s Long Reverb is the default), Volume Env and Filter Env, Init Level, Attack, Decay with LIN or EXP, End Level (drag the three blue handles or the values), IR Offset, Reverse, Quality, Predelay, Length, Size, X-Over with Lo and Hi Spread, Input, Dry and Wet, Output EQ, Compare, Copy, Paste, Undo, Redo and View (75 to 150 %). The reverb reports its 512-sample delay for compensation.

✅ **Space Designer for mastering:** Length now cuts the response and Size stretches it, as in Logic. The Filter Env is a real low pass with a Start and End cut-off and Resonance (click its name to edit it in the display). Output EQ is a 100 Hz low shelf and a 10 kHz high shelf with their gains (-2 and -1 dB at first), on the reverb only. Hi Spread goes to 200 %. The Synthesized IR tab has Density, Diffuse and Early Reflections. The Input fader has a level meter. New responses: 01.2s Medium Hall, 00.5s Small Room, Plate, Church and 02.0s Hall. Three mastering presets (Glue - Small Room, Plate - Vocal Sheen, Wide Hall) are in the preset menu and in **Mix > Space Designer**. Projects with the old four-slider Space D open with the same balance of dry and reverb.

✅ **Effects on the Stereo Out strip (the master bus):** the Stereo Out strip now has real Audio FX slots, with the same menu as a track strip (add, replace, bypass, move, remove; double-click opens the window). The whole mix goes through them before the master fader, and they are saved with the project. **Mix > Space Designer > Mastering Glue - Small Room** (and the other two presets) puts a Space Designer there and opens it. Gain reduction and Space Designer input meters work for it. The master effects have no automation lanes yet.

✅ **Record menu:** three entries that were greyed out now work. **Record Toggle** starts and stops recording (the same as the control bar's button), **Record Enable** arms or disarms the selected track's R button, and **Record Project Settings** opens Project Settings on its Recording tab.

✅ **Mix > Edit Groups…:** a window with every mix group in one list, where each group can be renamed and its links chosen (Volume, Pan, Mute, Solo). It shows how many tracks each group has, adds groups (up to 64, numbered automatically) and deletes them; the mixer strip's Group popup stays the way to put a track into a group.

✅ **Offline bounce, much faster than real time:** every bounce now renders offline, as Logic's Offline bounce does: **File > Bounce > Project or Section…**, **Export > Track as Audio File…**, **Bounce In Place** (Regions in Place…) and **Bounce and Join**. The song plays through the engine with no sound card, as fast as the processor allows, on a background thread, and writes the same 32-bit float WAV. On the demo song it renders about 4.7 times faster than playback (release build, Apple M1: 24 s of song in about 5 s). Audio regions wait for their disk reads instead of playing silence, and a plug-in in its own process waits for every block, so a busy disk or a slow plug-in cannot drop sound. The bounce works on a copy of the project taken when it starts: the transport, the playhead and the solos are not touched, and editing while it runs does not change the file. Escape cancels it. Two runs give the same file, sample for sample. Not covered: a track that monitors a live input (the I button) is silent in an offline bounce, because there is no input; the real-time bounce stays available with `PROWAVE_BOUNCE_REALTIME=1`.

✅ **Bounce:** **File > Bounce > Project or Section…** plays the song — or the cycle section, when the cycle is on — through the engine and writes what is heard into a 32-bit float WAV. Every effect (the master bus's included), send, automation lane, audio region and instrument is in the file, because the engine hands over its finished master frames. A bounce renders offline by default (see the entry below); with `PROWAVE_BOUNCE_REALTIME=1` it plays at playing speed instead, puts the transport and the cycle back afterwards, and stopping the transport cancels it without writing a file.

✅ **Export > Track as Audio File…:** the selected track is bounced alone into a WAV. The other tracks are soloed off while it runs — the track keeps its effects, its sends and the buses they feed — and everyone's solo states are put back when it ends. It is bounced offline like the one above, so it does not take the song's length; a track with no regions is not exported.

✅ **Bounce in place:** **File > Bounce > Regions in Place…** (and **Record > Bounce In Place**) renders the selected MIDI region with its track's instrument, effects and sends, over the region's own span, and replaces the region with the audio where it was. It is one undo step, and the audio lives in the session's media folder until the project is saved, when it travels inside the `.prowave`.

✅ **Bounce and Join:** **Edit > Bounce and Join** renders all the selected regions of one track — from the earliest to the latest, the gaps included — and puts the audio back as one region, named after the earliest. Like Bounce in Place it is one undo step and the audio travels inside the `.prowave`.

✅ **Mix and Record menu entries:** **Mix > Show Automation** opens the Automation editor on the selected track, **Mix > Delete Automation** clears the lane it shows, and **Record > Record / Record Repeat** records from the cycle start when the cycle is on (otherwise from the playhead). All three were greyed out.

✅ **Hydrogen drum kits:** an instrument track can now play a free Hydrogen drum kit. In the Inspector, **Choose Hydrogen Drum Kit…** takes the kit's `drumkit.xml`; each instrument of the kit plays on its own MIDI note with its velocity layers and gain, and the samples (WAV, AIFF, FLAC or OGG) are read from the kit's folder. The kit is saved in the project by its path, like a SoundFont. Kits that name no note number their instruments from C1, as Hydrogen does.
✅ **Edit > Undo History…:** the Edit menu's entry opens a window listing the edits this session can go back to (Undo 1, Undo 2…) and the ones it can redo; click one to jump there. The entry was greyed out.

✅ **Send automation:** every send level now has an automation lane, like the fader, the pan knob and the effect parameters. Choose **Send 1**, **Send 2**… in the Automation editor's Parameter menu, draw its points there or record them in Write mode, and the lane plays back in Read and is saved in the project. Automation of the Output slot and two-handle Bezier curves are still to come.
✅ **Show in File Manager:** **File > Show in File Manager** (enabled once the project has been saved) opens Explorer with the project file selected, Finder with it revealed, or the folder that holds it with `xdg-open` on Linux.
✅ **File > Import > Audio File…:** the Import menu's audio entry now works — the same import that dropping a file on the window does. It adds a track with the file as a region at the playhead (WAV, AIFF, FLAC, MP3, CAF, OGG or M4A), computes the waveform in the background, and is one undo step.
✅ **SMPTE-timed MIDI files:** a MIDI file that counts time in SMPTE frames (24, 25, 29.97 or 30 frames a second, with its ticks a frame) now imports instead of being refused. Its absolute times become bars and beats at the project's tempo, so the recording lands where it sounds. Files with a broken frame rate or no ticks a frame are still refused.

✅ **MIDI markers:** a MIDI file's markers now import onto the Marker track at their bars, and exporting a project writes its markers back into the file. Names are kept up to 64 characters, and a file with more than 1024 markers keeps the first 1024.

✅ **The HD meter measures disk load:** the LCD's HD meter, empty until now, shows how much of the time the disk streaming thread spends decoding and copying audio regions (it turns red from 90 %, like the CPU meter). It reads zero when the project has no audio regions.
✅ **Command line help:** `prowave --help` now lists the options (`--play`, `--piano`, `--bench`, `--layout-shots`, `--version`) and `prowave --version` prints the version — both without opening a window. Previously the options were only in the source.

✅ **Multi-Band Compressor:** a new effect for any Audio FX slot. It splits the sound into Low, Mid and High with two Linkwitz-Riley crossovers (Low/Mid 250 Hz and Mid/High 3 kHz at first, both adjustable), and compresses each band with its own Threshold, Ratio and make-up Gain; Attack and Release are shared. With no band compressing the three bands add back to the original sound. The strip's gain-reduction meter shows the busiest band, and every parameter can be automated.
✅ **File > Export > Score as MusicXML…:** writes the project's notes as MusicXML 4.0, one part for each track that has notes, with measures following the time-signature map, the key, the starting tempo, chords, rests that fill each bar and ties for notes that cross a bar line. The entry is enabled when the project has notes. MusicXML import, beams and voices are not done.
✅ **MIDI program changes:** a MIDI file's program changes are kept. On import the last program of each channel goes to the track's MIDI Program; on export an External MIDI track writes its program at the start, so a round trip no longer loses it.
✅ **Edit > Paste Replace:** pastes the copied regions at the playhead like Paste, after removing the regions on the selected track that the pasted span covers. A region that only overlaps the span partly is removed whole. The entry was greyed out.

✅ **Track stacks (Folder and Summing):** select two or more tracks (Shift-click or Command-click their headers) and choose **Track > Create Track Stack…**. Logic's dialog asks for a **Folder Stack** or a **Summing Stack**, with a Details panel. A folder stack is a track named Folder 1 with the picked tracks indented under it: its arrow folds them away, its volume scales every track inside, its M and S buttons act on all of them, and its lane shows a band with its name at both ends. A summing stack is a sub-mix: an Aux strip named Sub 1 that the picked tracks send their output to over an internal bus, its own channel strip, fader, pan and output included, taken from the top of the 256 buses so your own sends keep the low numbers. Release Track Stack undoes either kind, and deleting the parent removes only the parent. The stacks are saved with the project, older files load unchanged, and each one is one undo step. Not done yet: the Summing Stack's "can be saved as a patch" and its recording controls, both described in its Details text; the Mixer shows each track's own level, not the level the folder adds; the folder icon is purple and the bands are drawn, but neither has been checked by eye on a screen.

✅ **Logic's Create New Track dialog and right-click MIDI regions:** the **+** above the track headers opens Create New Track, as in Logic: the four families (Software Instrument or External MIDI; Pattern or Pattern External MIDI; Drummer; Mic or Line or Guitar or Bass), a number of tracks, and Cancel and Create. Right-click an empty lane to **Create MIDI Region**, **Create Pattern Region** or **Create Drummer Region** where the menu was opened.

✅ **One window design for the stock effects:** every effect window has the same frame, in Logic's plug-in-window style: its name, a family chip (EQ, Dynamics, Space, Time, Drive, Filter), Bypass and Reset, one picture of what the effect does (the EQ curve, a compressor's transfer curve with live gain reduction, the delay taps, the phaser notches and so on) and a rack of automatable knobs.

✅ **Flex markers with the pointer:** on an audio region with Flex Time, drag a Flex marker to stretch the sound (the moment in the recording stays put and the moment it plays follows the pointer, between its neighbours), double-click the region to add a marker where the pointer is, and double-click a marker to remove it.

✅ **Safer auto-updater:** the updater skips pre-releases, refuses a download larger than its limit before starting it, accepts only absolute paths for its helper (and only `<target>.new` for a file or folder install), keeps the downloaded file and tells you the exact command when a `.deb` or `.rpm` install could not be done, and recovers when a swap is interrupted.

✅ **`prowave --screenshot <file.png>`:** opens the window without taking the focus, draws the demo song, saves one picture and exits. Measuring runs (`--bench`, `--layout-shots`, `--screenshot`) leave your settings alone.

✅ **A Wayland-only build:** the X11 backend and accessibility support are now optional features (`--no-default-features` builds without them), the first step of issue #79 (OpenBSD without X11). The normal build is unchanged.

### Fixed

✅ **Piano Roll and Score lose the playhead (issue #150):** while the transport plays or records, both views only scrolled when the user scrolled, so once the playhead left the visible range it was out of sight. They now page to the playhead when it leaves the view, keeping it near the left edge, as Logic does. Only the playhead inside the region being edited is followed.

✅ **Piano Roll no longer crashes when its panel is made very small:** the scrollbar thumbs were sized with a minimum larger than the bar, which stopped the program. They now keep their 24 px minimum when there is room and shrink to fit when there is not (thanks to Ethan Curtis).

✅ **Mixer on short windows:** on a 768-point-tall screen the Mixer panel was too short for a channel strip and cut off everything under the Pan knob. The panel is now never shorter than one whole strip (it follows the project's Audio FX slots and sends), and still no taller than the room there is.

### New libraries

These read or run a format and have tests. Some are in the app (see the entries above); the others have no menu or window yet.

✅ **REX2 loops, read:** the new `prowave-rex` crate opens a Propellerhead ReCycle/Reason `.rx2` (and `.rex`) loop: the IFF container, the preview and original tempo, the sample rate, channel count and frame count, the sliced waveform (the DWOP adaptive-predictor decoder), and each slice as a frame range with its mute, lock and selected flags. Damaged, truncated and hostile files are refused or reported in `warnings`; decoding stops when the bitstream ends instead of running on. The crate's writer produces files the reader decodes back, which is how both halves are tested (mono and stereo round trips, truncation at every offset, 2000 random inputs). `REX-FORMAT-SPEC.md` documents the layout and the codec. **Not yet:** an Import menu entry that puts a loop on a track (the crate is not wired into the app), and 24-bit files are decoded through the same 16-bit codec (the crate says so in `warnings`).

✅ **Time stretching and pitch shifting:** the new `prowave-stretch` crate changes a region's duration without changing its pitch (WSOLA with a waveform-similarity search and Hann overlap-add) and shifts pitch without changing duration (stretch by the pitch ratio, then resample back). It works on interleaved audio with any channel count, using one alignment for all channels so stereo stays in step. Tests cover length and pitch on sine tones, stereo channels, and bounded output. It is an offline algorithm for now; Flex Time and the app are not wired to it yet.

✅ **Compressed MusicXML (.mxl):** the new `prowave-mxl` crate opens a compressed MusicXML bundle, follows `META-INF/container.xml` to its root score (or falls back to the first XML entry), and returns the score text for `prowave-musicxml`. Entry count and uncompressed sizes are capped; UTF-16 scores are refused for now. It is the reader behind File > Import > MusicXML Score… for `.mxl` files.

✅ **Guitar Pro 7/8 scores (`prowave-guitarpro`):** reads a `.gp` file (a ZIP holding `score.gpif`): the score's metadata, tracks, measures and notes. Guitar Pro 6 `.gpx` is refused with a message asking for a `.gp` export, and the old binary `.gp3`, `.gp4` and `.gp5` are not read. Sizes and counts are capped and a damaged file is an error, never a crash (issue #71).

✅ **Hydrogen sessions (`prowave-hydrogen-import`):** reads a `.h2song` file into a song (name, tempo, the drum kit's name), its instruments and its patterns as notes, the part of issue #81 that the drum kits did not cover.

✅ **MusicXML scores (`prowave-musicxml`):** reads an uncompressed MusicXML `score-partwise` document into parts, measures (divisions, key, time signature, tempo) and notes (pitch, duration, voice, staff, chords and rests). The file is treated as untrusted input.

✅ **Logic Pro `.logicx` bundles (`prowave-logicx-import`):** the first part of Logic project support: it finds the bundle (a `.logicx` package, or a folder holding exactly one), reads the active alternative and the Logic version from its property lists, and reads the envelope of the `ProjectData` file. Its tracks, regions and plug-ins are imported by the Logic Pro entry above (see `LOGICX-FORMAT-SPEC.md`).

✅ **Vamp analysis plug-ins (`prowave-vamp`):** loads Vamp analysers (the open format for tempo, beat, key and pitch analysis, issue #69) and runs them over blocks of audio, with their parameters, programs and outputs. They are listed in Window > Plugin Manager; they are not run in tracks yet.

✅ **DSSI synths (`prowave-dssi`):** loads DSSI plug-in libraries and reads their metadata (issue #64). The loader that runs plug-in code is off unless the crate's `in-process` feature is on.

### Thank you

0.3.0 came from these people:

- **Fábio Soares (fabox-os)**: the project's lead; the engine, the app, the Pult EQ, Electric Piano, Sampler, Drum Machine, Musical Typing, Space Designer's own impulse responses, the LADSPA plug-in slots, FLAC bounce, the merges and the release.
- **resname**: GarageBand audio import, Hydrogen drum kits, the Multi-Band Compressor, the bounce and export menus, Edit Groups, send automation, the plug-in picker, the Vintage B3 organ, Flex markers, the LADSPA host library and the readers and hosts listed under New libraries.
- **Maxime Randazzo (RandazzoMaxime)**: CLAP, VST3 and Audio Unit plug-in hosting with the Plugin Manager, audio device and buffer size settings, and Split and Join with Track Stacks.
- **Ethan Curtis (basilicon)**: the Piano Roll crash fix.

And the people whose issues and reports shaped this release:

- **Reaper10**, who asked for the drum machine, sampler, typing keyboard, electric piano, Pult EQ, LADSPA and DSSI hosting, impulse responses, REX2, Vamp, Hydrogen sessions, time stretching, notation and many more (issues #63 to #120).
- **resname** (the plug-in picker, #90), **whodame** (OpenBSD and a pure Wayland build, #79) and **mernking** (Linux testing, #119).

### Still to do or test

❌ Not yet tried by hand on Windows and macOS: the Drum Machine window, the Sampler rows in the Inspector, Musical Typing, Split and Join, Track Stacks, the audio device and buffer settings, Bounce to FLAC and the plug-in hosting (LADSPA, CLAP, VST3, Audio Unit). Their tests run on all three systems, but the screens were checked on Linux only. On Windows a CLAP, VST3 or LADSPA plug-in that crashes takes Pro Wave down with it (macOS and Linux run CLAP, VST3 and Audio Unit plug-ins in a process of their own). Hosted plug-in instruments are not supported yet, only effects.

❌ GarageBand tempo, signature and arrangement (see `GARAGEBAND-FORMAT-SPEC.md`); Hydrogen kits and the new menu entries (Import Audio File, Show in File Manager, Undo History) were tested by automated tests on Linux only, not on Windows or macOS

❌ Space Designer: the four-channel (true stereo) cross responses (left-to-right and right-to-left) are not used; the six built-in responses are made in code, none is shipped as a WAV; tempo-synced Predelay (the note button is only drawn); Quality Low cuts the highs above 8 kHz and the silent tail, it does not run at half the sample rate

## 0.2.2

Tested on Ubuntu 26.04.1 LTS (x86-64, kernel 7.0.0-42): the full project check (formatting,
clippy with warnings as errors, all tests, real-time allocation check, miri, cargo-deny and the
wasm build), the layout screenshots, and the MIDI tests through real ALSA ports. No audio device
and no MIDI hardware were used. Windows and macOS builds are not tested in this release.

### New: instruments and effects

✅ **Amp Designer:** a guitar and bass amplifier in any Audio FX slot. Five models (Clean Combo, Tweed, British Crunch, Plexi Lead, Bass Amp), tone stack, three speaker cabinets or none, and a microphone position from the edge of the cone to its centre. It reports its delay to plug-in delay compensation.
✅ **SoundFont (.sf2) instruments:** an instrument track can play a preset from a SoundFont file (General MIDI and drum kits), chosen in the Inspector. Synthesis is pure Rust (no native library).
✅ **Apple Loops tags:** the Loop Browser reads the category, genre, key and beat count of Apple Loops (`.caf`) and shows them under each name; search finds loops by them.

### New: editing

✅ **Cut, Copy and Paste regions:** Edit menu. Paste puts a copy on the selected track at the playhead, keeping the distances between several regions. Audio regions paste only onto audio tracks.
✅ **Split at Playhead:** cuts every selected MIDI region under the playhead. A note that crosses the cut ends there.
✅ **Select All and Join:** Edit > Select All selects every region. Shift or Command click adds or removes one, and dragging a selected region moves the whole selection. Join merges the selected MIDI regions of one track into one region, keeping every note in place.
✅ **Functions menu:** Move to Playhead, Quantize (the notes of selected MIDI regions go to the region's Quantize grid, 1/16 when Off), and Folder (puts the selected track into a track stack).
✅ **Track menu:** Rename Track, Assign Track Color (16 swatches), Assign Track Icon (15 icons or Automatic), Configure Track Header (hide the number, icon, name, M/S/R/I buttons, volume slider or pan knob), and Show Master Track (a Master strip with the master fader under the tracks).

### New: project and transport

✅ **Project Settings** (File > Project Settings): General (project name), Synchronization (SMPTE frame rate, start time, MIDI Time Code and MIDI Clock ports), Metronome (click volume and accent of the first beat), Recording (1 to 4 bars of count-in), Tuning (reference pitch A4 from 427 to 453 Hz), Audio (output device and sample rate, read only), MIDI (input port for live notes, and Send MIDI Panic). All of it is saved with the project.
✅ **Follow MIDI Clock:** Synchronization > Follow MIDI Clock: the song starts, continues, stops and jumps where a MIDI clock input says, and its tempo is the clock's.

### New: MIDI

✅ **MIDI outputs:** an external MIDI track sends its bank and program when it is routed (Inspector: MIDI Program, MIDI Bank). Synchronization > Send MIDI Clock sends Start, Continue, Stop, Timing Clock and Song Position to a port. Send MIDI Panic silences every note on every output the tracks use.
✅ **Pitch bend, channel pressure and SysEx in regions:** a keyboard's pitch bend and channel pressure are recorded; MIDI files keep them and their SysEx messages, both ways; external MIDI tracks send them (bend at 14 bits, each SysEx message whole).
✅ **Event list:** shows pitch bend with its full value, channel pressure as Aftertouch, and each SysEx message as one row. **SysEx…** adds a message typed in hex at the playhead.

### New: metronome and tuning

✅ The metronome level and accent, the count-in bars and the reference pitch are now real engine settings (`SetClick`, `SetTuning`), not only displayed.

### Fixed

✅ **Denormal numbers on the audio thread** are flushed to zero on x86-64, so a fading reverb or filter tail no longer causes CPU spikes (contributed by SakaBoluwatife).
✅ **Missing interface texts:** ten texts of the Amp Designer, the Guitar Amp category and the SoundFont inspector were missing from every translation, so the translation test failed. Added to all 16 languages.
✅ **Stuck MIDI notes:** a note still sounding when its track was moved to another port or channel was never released; it is now released on the port it started on.
✅ **Missing clock port:** a followed MIDI clock port that is not there is looked for every few seconds, not every frame; clearing it no longer keeps its name for the next choice.
✅ **Capture Recording** keeps the sustain pedal, pitch bend and channel pressure (it used to drop the pedal).
✅ **Master strip** no longer shares a widget ID with the transport fader.

### Known limitations

❌ **Not tested with hardware:** no real MIDI synth, clock source, audio interface or plug-in was used. The MIDI tests use ALSA virtual ports.
❌ **Plug-ins:** CLAP, VST3 and AU hosting does not exist yet. The Plug-in Manager is greyed out.
❌ **Convert to New Sampler Track:** needs a sampler instrument, which the project does not have yet.
❌ **Chord and Arrangement tracks:** Show Chord Track and Show Arrangement Track need data that does not exist yet.
❌ **Audio settings:** the output device and buffer size cannot be chosen yet. Project Settings > Audio shows them read only.
❌ **Split and Join on audio, Pattern, Drummer and take-folder regions:** not done. Audio needs a start offset into the file in the engine.
❌ **Folder:** the Functions menu's Folder creates a track stack, our reading of Logic's "Folder".
❌ **MIDI:** poly aftertouch is not read; SysEx cannot be edited byte by byte and is not made for audio, Pattern or Drummer regions; pitch bend and SysEx do not reach the internal instruments; a seek while stopped sends no clock, and while playing it sends a Song Position; a MIDI clock output on the same device as the followed input would echo back.
❌ **Follow MIDI Clock:** the Play and Stop buttons still work next to a followed clock; a sudden tempo change takes about two beats to follow.
❌ **Master strip:** it has no automation lane yet.
❌ **Apple Loops:** the older AIFF-based loop format is not read; the tag reader was built from community notes on the format, not from Apple's files.
❌ **Translations:** the texts added in this release are machine-written and need a native-speaker review.
❌ **Linux graphics fallbacks:** still to be confirmed by a tester with an NVIDIA card; audio recording and sound on real Linux and macOS hardware.

## 0.2.1

### All systems (Windows, macOS, Linux)

✅ **More audio formats:** Pro Wave now opens Ogg Vorbis (`.ogg`, `.oga`), M4A and MP4 (AAC and ALAC) files, and ADPCM audio, besides WAV, AIFF, FLAC, MP3 and CAF.
✅ **Recording tells you when the input fails:** if the microphone or audio interface is unplugged or taken away by the system while you record, the take now says "Part of the recording was lost" instead of ending quietly.

### Linux

✅ **Graphics problems at launch:** when the window can't be drawn, Pro Wave now tries up to three more ways by itself before giving up: Vulkan, then the X11 window system when running under Wayland, then software OpenGL. This is for NVIDIA cards (reported on Ubuntu 26.04 with an RTX 5060) and other machines where OpenGL starts but can't draw to the window.
✅ **Wayland:** the window now has the same name as its menu entry (`prowave-studio`, or the Flatpak's own name inside a Flatpak), so the desktop shows Pro Wave's icon and groups its windows.

### Still to do or test

❌ Linux: the graphics fallbacks are written but not yet confirmed by a tester with an NVIDIA card; audio recording and sound on real Linux and macOS hardware
❌ Audio recording: cycle takes, punch in and out, amp and pedal effects for guitar and bass
❌ Apple Loops: reading their tags and tempo (the audio formats they use now open)

## 0.2.0

### All systems (Windows, macOS, Linux)

✅ **Audio recording:** record your voice or an instrument. Click the Input slot of an audio track's channel strip to pick the input (mono or a stereo pair) and, under *Input Device*, the audio interface or microphone. Press the track's R button (its meter then shows the input level), turn Record on and press Play: a red region grows while you record and becomes the waveform when you stop. Several armed tracks record their own inputs at the same time. The recording is saved inside the project, and it is lined up with the song by the audio delay the system reports.

✅ **Hear your input:** the I button on an audio track plays its input through the track's channel strip, with its effects. Use headphones to avoid feedback.
✅ **Count-in works:** with Count-in and Record on, Play gives one bar of clicks and then starts recording.
✅ **Capture Recording:** the button next to Record turns what you just played on a MIDI keyboard while the song was running into a region, without having recorded it.
✅ **The R button on instrument tracks** now picks the track MIDI records on.
✅ **Mixer:** the Setting slot copies, pastes or resets a channel strip, and the Output slot sends a track to Stereo Out or to a bus.
✅ **New panes:** Quick Help, a Toolbar, a Note Pad saved with the project, a Loop Browser for a folder of your choice, and All Files. Double-click a file in a browser to add it.
✅ **Window menu:** the Record entry is gone; it switched Record on instead of opening a window.

✅ **No more demo project:** Pro Wave now always starts with a clean project, and Demo Song is gone from Project Templates.

### Linux

✅ **Fixed a crash at launch** with the error "no graphics adapter can draw to this window", reported on Ubuntu 26.04 with an NVIDIA card: when OpenGL can't draw to the window, Pro Wave now restarts itself on Vulkan.

✅ **A project's audio file that is cut shorter while it plays** now carries on from the exact place, not from the start of the block it was in.

### Still to do or test

❌ Audio recording: cycle takes, punch in and out, amp and pedal effects for guitar and bass
❌ Mixer: automation of sends, Bezier curves with two handles, plug-in (CLAP / VST3 / AU) hosting, a multi-band compressor
❌ Flex Time: dragging Flex markers with the mouse, Flex Pitch per note (drift, vibrato, formant), Groove Track for audio tracks to follow
❌ Smart Tempo: Adapt Region Tempo while recording, a tempo that is not steady in the Editor's beat grid

## 0.1.10

### All systems (Windows, macOS, Linux)

✅ **Detect Tempo:** right-click an audio region > *Smart Tempo > Detect Tempo* says its tempo, *Adapt Project Tempo to Region* makes it the project's tempo. The file is read in the background and the onsets (where hits and notes start) are found along the way, ready for Flex Time.

✅ **Smart Tempo Editor:** right-click an audio region > *Smart Tempo > Smart Tempo Editor…* shows the beats found over the waveform; ×2 and ÷2 fix a tempo read at half or double, the arrows move the downbeat. *Adapt Project Tempo* makes the project follow the beats, including tempo changes inside the recording, and keeps every audio region at the same time. *Adapt Project Tempo to All Audio Regions* hears all the audio together (multitrack), and *Region Follows Project Tempo* moves the region's beats onto the project's.
✅ **Flex Time:** right-click an audio region > *Flex Time*: pick a mode (Slicing, Rhythmic, Monophonic, Polyphonic, Speed, Tempophone), *Quantize Audio to 1/16 or 1/8* puts every hit on the grid, *Remove Flex Edits* goes back. The recording is never changed; the edit is saved with the project.
✅ **Flex Pitch:** *Flex Pitch > Correct Pitch to Key* moves every note it hears to the nearest note of the project's key, and *Create MIDI Track from Flex Pitch* writes the notes it hears on a new software instrument track.
✅ **Groove Track:** right-click a track > *Set as Groove Track*, then *Follow Groove Track* on MIDI tracks: they take its timing (swing and push), from its notes or, for audio, from the hits in its recordings.

✅ **Real effects:** each Audio FX slot of a channel strip now holds an effect that changes the sound: Channel EQ, Compressor, Space D (reverb), Tape Delay, Chorus, Phaser, Overdrive and Filter. Click a slot to add, replace, move, bypass or remove one; double-click it for its window (sliders, the EQ curve, the compressor's gain reduction). The strip's EQ thumbnail and Gain Reduction meter show what the effects do.
✅ **256 buses:** the mixer has Logic's 256 buses (the engine had 8). A send, a strip's Output and an Aux strip take any of them; the Output menu lists the first 32, and the engine clears only the buses in use at each sample, so the unused ones cost nothing. The project format stores bus numbers as 16-bit numbers; older files load unchanged.

✅ **Buses and sends:** a strip has up to four sends (pre or post fader, with a level knob) to Bus 1-8, and Aux strips play the bus of their number (Aux 1 plays Bus 1). *Sends on Faders* makes the faders set the sends to one bus. *Edit > Copy/Paste Channel Strip*, and *Options > Create New Auxiliary Channel Strip* and *Create New VCA*.
✅ **Automation:** the strip's Automation slot picks Off, Read, Touch, Latch or Write for the fader and the pan. Move a control while the project plays to write it; Read plays it back (the fader moves by itself). *Show Automation* opens the editor: click to add a point, drag to move, double-click to delete. Saved in the project.

✅ **Noise Gate, Limiter and Multi-Band EQ:** three more effects for the Audio FX slots. The Limiter never passes its ceiling (it looks 2 ms ahead); the Multi-Band EQ has six bands (low shelf, four bells, high shelf) and draws its curve in its window and in the strip's EQ thumbnail; the Gain Reduction meter shows the Gate and the Limiter too.
✅ **Delay compensation:** an effect that looks ahead (the Limiter) no longer puts its track out of time: every other strip, and what is sent to buses, is delayed by the same amount.
✅ **Better sums:** the strips and the buses are added in 64 bits, so many tracks add up without losing quiet detail to rounding.
✅ **Automation of effect settings and curves:** move any slider of an effect while the project plays to write it (Touch, Latch, Write), and in Read mode it moves by itself; pick the setting in the Automation editor's *Parameter* menu. A handle in the middle of each stretch of a lane bends it (double-click to straighten).
✅ **Mix Groups:** the strip's Group slot makes or picks a group (*Options > Create Group…* too). Tracks in a group move their faders and pans together by the same amount, and Mute and Solo follow, as the group's settings say. Saved in the project.

### Still to do or test

❌ Mixer: automation of sends, the Output slot, Bezier curves with two handles, plug-in (CLAP / VST3 / AU) hosting, a multi-band compressor
❌ Flex Time: dragging Flex markers with the mouse, Flex Pitch per note (drift, vibrato, formant), Groove Track for audio tracks to follow
❌ Smart Tempo: Adapt Region Tempo while recording, a tempo that is not steady in the Editor's beat grid

## 0.1.9

### All systems (Windows, macOS, Linux)

✅ **Flatpak can reach the network:** Check for Updates failed with "failed to lookup address information" in the Flatpak, whose sandbox had no network access.
✅ **Close Project:** *File > Close Project* now closes the project (after asking about unsaved changes) and leaves a new, empty one.
✅ **Safer and lighter Flex and Smart Tempo:** the sounds Flex makes are kept in your own config folder (not a shared temporary one), cleared after two weeks, and made again if the recording was replaced; a project file can no longer ask for an unbounded number of Flex markers; at most four Flex sounds are made at once; the same loop used in many regions is analysed once.
✅ **Check for Updates on slow connections:** the check now tries three times, 30 seconds each, before it reports a timeout.

✅ **Several time signatures per song:** *Track > Show Signature Track*. Double-click to add a change at a bar, double-click a block to set it, drag it to another bar, right-click to delete it. The ruler, the grids, the Piano Roll, the Event list, the display and recording follow every change, and so does the engine (the metronome accents each bar). The display shows the signature at the playhead and edits it.
✅ **Fade tool and crossfades:** the *Fade Tool* in the tool menu: drag the left half of an audio region for a fade in, the right half for a fade out. *Drag: X-Fade* (or the Inspector's *X-Fade* box) crossfades a region with the audio region it overlaps.
✅ **VCA tracks:** *Track > New VCA Track*. A VCA moves the level of the tracks you give it in their *Group* slot, and its Mute and Solo reach them too.
✅ **External MIDI tracks:** *Track > New External MIDI Track*. Pick a MIDI port and channel in the Inspector and the track's regions, and notes you play, go out to your synthesizer.
✅ **MP3 and CAF audio:** drag them onto the window like WAV, AIFF and FLAC.
✅ **1000 tracks:** the engine plays 1000 tracks (1000 audio tracks streamed for 20 seconds with no dropouts on the test PC), and the interface stays quick with them.
✅ **Lower delay on Windows:** about 12 ms instead of 32 ms between Pro Wave and the speakers on the test PC (a sound card driver with smaller buffers can do better). If it cannot be used Pro Wave falls back to the old way by itself.
✅ **Smoother meters and playhead:** the engine hands the playhead, the transport and every meter to the interface together, after each block of sound.
✅ **Tempo curves:** right-click a point of the Tempo track > *Ramp to Next Tempo Change*. The tempo moves in a straight line to the next point, and the engine follows it.
✅ **SMPTE and MIDI Time Code:** the time in the control bar follows every tempo change and curve; right-click it to pick the frame rate (24, 25, 29.97, 29.97 drop frame, 30), the start time, a MIDI port to *send* MIDI Time Code to, or a port to *follow* it from (the transport starts, jumps and stops with it).
✅ **Pattern regions and Drummer regions:** *Track > New Pattern Region* and *New Drummer Region* (or double-click an empty stretch of a Drummer track). A pattern is a grid of steps with a velocity each; a Drummer plays Rock, Pop, Funk, Jazz, Hip Hop or Electronic, busier or calmer and louder or softer as you drag its pad, with fills and variations. *Convert to MIDI Region* makes them editable note by note.
✅ **Memory-mapped audio files:** WAV and AIFF files are read straight from memory (the same samples as before). 1000 tracks take about a fifth less memory of their own.
✅ **Step Sequencer extras:** each step of a pattern can have a *Chance*, a *Repeat* count and a *Tie*, and the pattern plays *Forward*, *Backward*, *Ping-Pong* or *Random*. The *Edit* box above the grid picks what a click sets.
✅ **MIDI files:** *File > Import > MIDI File…* (or drop a `.mid` on the window) and *File > Export > Selection as MIDI File…*. The tempo changes and signatures go along.
✅ **MIDI FX:** *Track > MIDI FX…*: Transposer, Velocity Processor, Scale Quantizer, Chord Trigger, Note Repeater, Arpeggiator, Randomizer, Modulator and Scripter, in a chain on the selected track.
✅ **Modulator:** a sine, triangle, saw or square wave (its cycle in beats or bars, its depth) that moves a MIDI controller (any number, or pitch bend) of an External MIDI track while the song plays.
✅ **Scripter:** write the processing of the notes yourself in a small script (Rhai). The script is checked as you type, runs in a sandbox and stops if it takes too long.
✅ **MIDI Transform:** *Functions > MIDI Transform…* in the Piano Roll: pick the notes (all of them, or by pitch, velocity, position or length) and what to do to them (transpose, set or add velocity, shift, change length, scale, randomize). Presets: Transpose, Fixed Velocity, Legato, Humanize and more.
✅ **Sustain pedal and controllers to your synthesizer:** the pedal of a MIDI region, and the Modulator, now go out to External MIDI tracks (and are let up when you stop).
✅ **Score:** the *Score* tab of the editor shows a MIDI region as notation, with the treble and bass clefs, the key signature (pick the key at the top; minor keys too), the time signature, accidentals that last to the end of the bar, rests, and ties for notes that cross a bar line or are not one note value long. Click to add a note (in the key), right-click a note to delete it.

✅ **Safer with odd files and devices:** a MIDI file with a huge number of notes, tempo changes or tracks, or with times far past the end of a song, no longer slows Pro Wave down or breaks it (files over 128 MB are refused), very long pattern regions and MIDI FX chains stop at a size limit instead of using all the memory, and a MIDI device that floods a port can no longer fill the memory. The interface does less work each frame for pattern and Drummer regions, the Score and the Tempo track.
✅ **Tested with the pointer:** the Pattern grid, the Drummer pad, the Score and the MIDI FX window are now tried in automatic tests that click, drag and right-click like a person would.

### Still to do or test

❌ Several signatures: the Event list's *Signature* tab
❌ MIDI Time Code has not been tried with real hardware; MIDI Machine Control is not there
❌ Drummer regions: following a Groove Track
❌ Score: beams, voices, chord symbols, printing and MusicXML; MIDI files: program changes, pitch bend and other controllers
❌ External MIDI with a real synthesizer (checked with automated tests only), MIDI clock and program changes
❌ VCA tracks: automation, and a VCA for the Master
❌ Crossfades: a region wholly inside another, and *No Overlap* trimming
❌ ASIO (built, but no ASIO driver to try it with)

## 0.1.8

### All systems (Windows, macOS, Linux)

✅ **Updates from inside Pro Wave:** it looks for a newer release on GitHub when it starts (at most every 6 hours; *Help > Check for Updates…* checks at once, *Check for Updates Automatically* turns it off). A window shows what's new with *Install update*, *Download page*, *Later* and *Skip this version*. Nothing about you is sent.
✅ **Installs the right package for how you installed it:** the Windows zip, the macOS app, the AppImage, the Linux tarball, and for `.deb` and `.rpm` installs that very package, installed with the system's package manager (the system asks for your password). A Flatpak bundle is downloaded and checked, and the command to install it is shown.
✅ **Closes, updates, opens again:** *Close and update* closes Pro Wave, puts the new version in place and opens it. The download is checked against the SHA-256 that GitHub publishes for it, the old version is kept until the new one has been used once, and a failed update goes back to the old one and tells you why.
✅ **MIDI recording:** play a MIDI keyboard with *Record* and *Play* on: a red region grows on the instrument track and the notes appear in it as you play. When you stop it turns into a normal region (the track's colour), ends on a bar line and plays back. The recording is one Undo step.
✅ **Sustain pedal:** recorded with the notes, saved with the project and shown in the Event list as *Control · Sustain*. Every recording starts with where the pedal was.
✅ **Take folders:** record with the Cycle on and every pass is a take. Two or more takes make a take folder: a yellow bar with the name and a triangle, and under it the comp, side by side, with a line where one take gives way to the next. Open it to see a row for each take (latest on top), drag on a take to play it in that stretch, click to pick the whole take. *Flatten Take Folder* turns the comp into an ordinary region. Saved with the project.
✅ **List Editors (Event list):** the icon at the top right, *View > Show List Editors* or **D**. It lists the MIDI events of the selected region: position, note, velocity and length, with the notes of the other regions of the track in grey. A line marks the playhead and moves down the list at the speed of the notes while the song plays. Red while recording.
✅ **Looks like Logic:**
- Regions use Logic's own colours (measured from Logic Pro); a selected region is deeper with a yellow-green outline, and the ruler over it turns gold.
- The playhead is yellow, and red while recording; the control bar's display turns red while recording too.
- Piano Roll: notes coloured by velocity with a light edge, the region bar in the track's colour, a gold ruler, a Logic-style inspector header with the region and track, and the velocity lane drawn as dots with a line along each note.
- Track volume sliders are a dark pill with a thumb that stays inside; the level meter shows inside it. 0 dB sits two thirds up, as in Logic.
- Tracks that make no sound (muted, or another track is soloed) show their instruments, plug-ins, sends and meters in grey.
✅ **The mixer keeps its size:** the mixer panel can no longer be stretched, which only stretched the faders and meters. The Piano Roll can still be made taller.
✅ **The demo project is shown once per version** (the first time you open each new version) and then Pro Wave starts clean.
✅ **Still light:** about 330–420 ms to start and 120 MB of memory at rest (Windows), 15.5 MB program (the update check adds about 1 MB)

### Still to do or test

❌ MIDI recording with real keyboards and the sustain pedal on other computers (checked by automated tests and a simulated recording only)
❌ The pedal is recorded and shown but the engine does not play it yet
❌ Take folders: editing notes needs *Flatten* first; making a take folder from existing regions, crossfades in the comp
❌ Event list: the Marker, Tempo and Signature tabs, event type filters and editing values
❌ The update install on a real Mac, a real Linux machine and with `pkexec`; only Windows was tried end to end
❌ Help > Language texts for the new messages checked by native speakers
❌ Region colours other than green, blue, yellow and purple are an estimate

## 0.1.7

### All systems (Windows, macOS, Linux)

✅ **Tempo track:** *Track > Show Tempo Track*. Double-click to add a tempo change, drag a point to change or move it, double-click or right-click to delete. Saved with the project and undoable; the control bar shows the tempo at the playhead.
✅ **Marker track:** *Track > Show Marker Track*. Name sections (Intro, Verse, Chorus...): double-click to add, click to jump there, drag to move, double-click to rename, right-click for colour or delete. *Navigate > Create Marker*, *Delete Marker*, *Go to Next / Previous Marker*.
✅ **Audio region edits:** Region Inspector *Gain*, *Fade In*, *Fade Out*, *Curve* (Equal Power, Linear, S-Curve) and *Reverse*; right-click *Normalize Region Gain* and *Reverse Region*. The audio file is never changed. Fades show on the region and the waveform follows gain and reverse. Saved with the project.
✅ **Compact menus like Logic:** each menu is as wide as its longest entry instead of stretching across the window. The File menu follows Logic, with ▸ submenus (Open Recent, Revert to, Import, Export, Bounce, Share...), also in the macOS menu bar. Entries that aren't built yet are greyed out.
✅ **24 tracks without dropouts:** 60 seconds of 24 stereo 48 kHz / 24-bit audio tracks: 0 dropouts, 1.6 % CPU (Windows)
✅ **Lighter audio regions:** the read-ahead buffer of each audio region follows the size of the song: at most 0.68 s per region and 8 MiB for all regions together (up to 128 regions), then 0.17 s each. Before it was a fixed 0.5 MB per region (about 12 MB for 24 tracks).
✅ **More efficient reverse playback:** reuses decoded audio between blocks to reduce repeated disk seeks; automated checks cover resampling and jumping within a reversed region
✅ **Playback during large imports:** the disk worker refills active regions between batches of new-file requests and skips canceled regions before opening their files
✅ **Lighter region playback:** reuses calculated region timing between edits and skips unnecessary fade-curve calculations outside the fade
✅ **Lighter mixer updates:** during playback, volume and pan edits recalculate gain targets for the changed channel while still updating mute and solo across channels
✅ **Steadier playback:** broken values (from a damaged project or a bad setting) can no longer make noise or stop the sound
✅ **No freeze when normalizing:** *Normalize Region Gain* reads the file in the background (a long recording used to freeze the window for seconds); the status line shows "Normalizing…".
✅ **SMPTE timecode fix:** a position exactly on a frame was shown one frame early (up to 8 % of frame-exact positions at 25 fps).
✅ **Lighter transport** when the song has tempo changes; tempo ramps avoid repeated logarithm calculations between tempo boundaries
✅ **17 languages:** *Help > Language*: English (default), 简体中文, 日本語, Français, Deutsch, Español, Português (Portugal), Português (Brasil), Filipino, Bahasa Indonesia, हिन्दी, Українська, Norsk, Svenska, Suomi, Polski, Lietuvių. Each language is listed in its own name; the choice switches the whole interface at once (menus, panels, dialogs, messages, also the macOS menu bar) and is kept for the next start. Chinese, Japanese and Hindi use the system's fonts.

✅ **Still light:** about 360 ms to start and 120 MB of memory at rest (Windows), 13 MB program

### Engine groundwork (not in the interface yet)

✅ Tempo ramps (gradual tempo changes)
✅ SMPTE timecode at 24, 25, 29.97 (drop / non-drop) and 30 fps
✅ Windows ASIO for low latency, as an optional build feature

### Still to do or test

❌ Region gain, fades and reverse heard on real recordings (checked by automated tests only)
❌ Dragging fades directly on a region (Fade tool) and crossfades
❌ Tempo ramps and SMPTE display in the interface
❌ Several time signatures in one song (Signature track)
❌ ASIO in the Windows download, and its latency measured on real hardware
❌ macOS menu bar submenus tried on a real Mac
❌ Translations checked by native speakers (written by the AI, verified by automated tests for completeness, placeholders and fonts)

## 0.1.4

### All systems (Windows, macOS, Linux)

✅ **Fixed: piano sounds going to `inf`.** Mellow Grand, the other grands and Chopped Vocal made the filter blow up (meter stuck on `inf`, red clipping). The filter stays stable now and meters always reset.
✅ **Undo / Redo:** Edit menu, ⌘Z / ⇧⌘Z (Ctrl+Z / Ctrl+Y on Windows & Linux), up to 100 steps
✅ **Track > New** now adds a track
✅ **Unfinished menu items are greyed out** instead of doing nothing
✅ **Newly working:** Edit > Delete / Deselect All, Go to End, Locators, Next / Previous Region, Zoom In / Out / to Fit
✅ **Right-click menus** on regions, track headers and empty lanes (Control-click on Mac)
✅ **Small screens (13" MacBook Air):** UI scales to fit, toolbars no longer overlap, View > Bigger / Smaller Interface (⌘ = / - / 0)
✅ **Lighter:** ~100 MB less memory, faster start
✅ **Benchmarks:** 320 ms start, 125 MB idle, 3.5 % CPU for 24 tracks (Windows)

### Windows & Linux

✅ **No title bar.** Minimize / maximize / close are in the menu bar. Drag the bar to move, double-click to maximize, drag the edges to resize.
✅ The tall GNOME / Wayland header on Linux is gone
✅ **Smooth maximize and resize:** the interface no longer rescales on every frame while the window changes size, so the animation stays fluid

### macOS

✅ Menu bar items greyed out when not available yet

### Still to test

❌ Piano meter fix on a real Mac
❌ macOS benchmark
❌ Windows maximized with an always-visible taskbar

## 0.1.3

### All systems (Windows, macOS, Linux)

- **Demo song on the first launch only.** The very first time Pro Wave starts it opens the demo
  song; every later start begins with a clean project (one empty instrument track).
- **Project Chooser.** *File > New from Template…* opens a chooser with New Project, your Recent
  projects and Project Templates: Empty Project, Songwriter, Electronic, Podcast and Demo Song.
- **Window title** is now just "Pro Wave", without the project name and "Tracks".
- **Fixed:** the waveforms of audio tracks without a recording (Electric Bass and Lead Vocal in
  the demo) stayed still while the Tracks area scrolled or zoomed. They now move with their
  regions.

### macOS

- **Menus in the macOS menu bar.** The menus now sit in the menu bar at the top of the screen
  instead of inside the window, with a Pro Wave menu (About, Hide, Quit ⌘Q), the ⌘N, ⌘O, ⌘S and
  ⇧⌘S key commands, check marks in the View menu and an Open Recent submenu. Errors and warnings
  show on a thin line at the top of the window.
- **Fixed:** the Dock icon switched from the Pro Wave icon on its rounded tile to the bare logo
  once the app had started. It now keeps the app's icon.

### Windows

- The README and these notes explain what to do when an antivirus (Norton, Avast, AVG, McAfee)
  blocks `prowave.exe` with "Windows cannot access the specified device, path or file".

### Linux

- No Linux-only changes: the .deb, .rpm, AppImage, Flatpak and tarball include all the changes
  listed under *All systems*.

## 0.1.2

- **Aux and Folder tracks.** *Track > New Aux Track*, and *Create Track Stack…* / *Release Track
  Stack* to group tracks in a folder that folds open and closed, with folder Mute and Solo.
  Routing audio through them needs audio engine work that is not done yet.
- **Editable time signature.** Drag the numerator or the denominator in the display up or down.
- **File menu:** Open Recent, Save A Copy As… and Revert to Saved.
- **Windows zip** added to the release downloads, with the Pro Wave icon on `prowave.exe`.
