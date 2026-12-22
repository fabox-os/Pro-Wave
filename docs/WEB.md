# Pro Wave in a browser, and the Web Remote

Two separate things:

- **The browser build**: the app itself, compiled to WebAssembly. It runs on its own, with no
  server side.
- **The Web Remote**: a page served by the desktop app, to drive its transport and mixer from a
  phone or tablet.

## The browser build

```sh
# once: the tool must have the version Cargo.lock names (`cargo xtask web` says which)
cargo install wasm-bindgen-cli --version <version> --locked --root target/tools-root
export PATH="$PWD/target/tools-root/bin:$PATH"

cargo xtask web            # builds target/web
cargo xtask web --serve    # builds it and serves it on http://127.0.0.1:8080
```

The build uses WebAssembly's 128-bit vector instructions, which every current browser has
(Chrome and Edge 91, Firefox 89, Safari 16.4).

`target/web` is a static site. A server for it must use HTTPS (or `localhost`): browsers give
audio worklets and storage to secure pages only. With these two headers the audio thread reports
the playhead and meters through shared memory; without them it uses messages.

```
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

### How it works

The same module is loaded twice. The page runs the egui interface. An `AudioWorklet` runs the
engine and renders blocks of 128 frames. The page sends the project and the media files to the
worklet; the worklet sends back the position and the meters.

- **Storage.** Save writes a `.prowave` file, with its media, in the browser's private storage for
  the site (OPFS). Open lists those files. Clearing the site's data deletes them: **File > Save A
  Copy As** downloads a copy.
- **Settings.** The language, the interface size, the Toolbar, the key commands, the low latency
  and Quick Access choices and the Transform presets are kept in the page's local storage, so they
  survive a reload. A browser that blocks site data (some private windows) forgets them.
- **Bringing files in.** Drag an audio file or a `.prowave` file onto the window, or choose it:
  **File > Open** (**Choose a File…**) and **File > Import** (audio, MIDI, MusicXML, Guitar Pro,
  Hydrogen, REX, Logic) open the browser's file picker.
- **Bounce.** **File > Bounce > Project or Section…** renders in slices between frames, so the
  progress bar and Cancel work, and the browser downloads the file (WAVE, AIFF, CAF or FLAC).
  There is no MP3 or M4A there, and no real-time bounce.
- **Delay.** The browser is asked for its ordinary ("interactive") audio buffer. Adding
  `?latency=low` to the address asks for the smallest one: less delay, and clicks when the
  computer cannot keep up.

### What the browser build cannot do

The engine runs on one thread there, and a page has no access to most of the system:

- no recording, and no MIDI keyboards or controllers
- no third-party plug-ins
- no project signature (File > Project Signature is greyed)
- commands other than Open, Import and Bounce that choose a file (Export, loading samples from
  disk and the like) say so and do nothing
- of the bounces, only **Project or Section** was made to work; Bounce in Place, freezing and
  the other commands that render or analyse in the background have not been
- no update check, and no control by other programs
- effects cost much more than on the desktop, which has a whole processor for them

### What was tried, and what it measured

In Chromium (headless, Playwright) and Firefox 162 (under a virtual display, driven with
Puppeteer), both on a four-core x86-64 virtual machine with no sound hardware: the browser
played into its own silent device (Chromium) or a PulseAudio null sink (Firefox). In both, a
dropped audio file played and was bounced to the same 24-bit WAVE file; in Firefox a project
was also saved, the page reloaded and the project opened again.

Sixteen audio tracks were played for 19 s, plain and with an EQ, a compressor and a send to a
reverb on every track ("effects"):

| | Chromium plain | Chromium effects | Firefox plain | Firefox effects |
|---|---|---|---|---|
| Share of the audio thread's time used | 6 to 10 % | 22 to 32 % | 12 % | 36 to 39 % |
| Clicks Chromium reports, ordinary buffer | none | at most one, 10 ms | not reported | not reported |

Delay, as the browser reports it (buffer plus output), is **not** that of real hardware:

- Chromium: 42 ms with the ordinary buffer and 11 ms with `?latency=low`, which then lost
  0.05 to 2 % of the audio to clicks on this shared machine, more the busier it was.
- Firefox: 32 to 41 ms through PulseAudio, and no lower with `?latency=low`.

So the delay under 30 ms that the roadmap asks for was reached only with the low setting, on a
device that is not real. It has not been measured on a computer with a sound card, in Safari or
on Windows or macOS.

## The Web Remote

**Help > Web Remote…**, then tick **Let devices on this network control Pro Wave**. Open the
address the window shows on a device on the same network and type the pairing code.

It shows:

- the transport (go to beginning, rewind, stop, play, forward, record, cycle) and the position;
- for each track: volume, pan, mute, solo, meter and, on a track that takes regions, record
  enable;
- the Stereo Out fader and meter;
- with the arrow button, each track's sends to buses, as level sliders (a pre-fader send is
  named in green), with **Add Send** (a bus in use, or a new bus with its Aux) and a button that
  removes each;
- with the **Audio FX** button, the effects on the tracks and the Stereo Out. An effect opens a
  panel with its settings and Bypass. A setting that automation is playing cannot be moved.

It cannot open, save or edit, insert or remove a plug-in, or change an instrument's or a
third-party plug-in's own window.

Tried from Chromium on a second network host (a Linux network namespace with its own private
address, joined to the app's by a virtual Ethernet cable), and with Playwright's emulation of an
iPhone 13 (both ways up), an iPhone SE and an iPad. Emulation gives the screen size, pixel
density and touch events of a device, not its browser engine: it was not tried on a real phone or
tablet, in Safari, or over Wi-Fi.

### What protects it

- It is off until you tick the box, and off again at the next start.
- It listens on one local network address only (or on this computer alone when there is none),
  and refuses connections from public addresses.
- A device must give the six-digit code. Five wrong codes change the code and lock pairing for
  30 seconds.
- Requests are limited in size and rate, at most four devices are paired, and only the transport,
  record, mixer, send and effect-setting requests exist. Pages from other sites are refused (`Host` and `Origin` checks).

The connection is **not encrypted**: someone who can watch your network can read the code and
send requests. Use it on a network you trust, and turn it off when you are done.

For programs on the same computer, see the control interface in [`SEMAPHORE.md`](SEMAPHORE.md).
