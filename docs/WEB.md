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
- **Bringing files in.** Drag an audio file or a `.prowave` file onto the window.

### What the browser build cannot do

The engine runs on one thread there, and a page has no access to most of the system:

- no recording, and no MIDI keyboards or controllers
- no third-party plug-ins
- no project signature (File > Project Signature is greyed)
- no file dialogs: bounce, export, MIDI, MusicXML and Logic imports, loading samples from disk
  and the other commands that choose a file say so and do nothing
- no update check, and no control by other programs
- heavy projects do not play in real time on one thread. On the (busy, four-core) test machine
  the six-track demo song took a quarter of real time, a 32-track copy of it about twice real
  time

Tried in Chromium only.

## The Web Remote

**Help > Web Remote…**, then tick **Let devices on this network control Pro Wave**. Open the
address the window shows on a device on the same network and type the pairing code.

It shows:

- the transport (go to beginning, rewind, stop, play, forward, record, cycle) and the position;
- for each track: volume, pan, mute, solo, meter and, on a track that takes regions, record
  enable;
- the Stereo Out fader and meter;
- with the arrow button, each track's sends to buses, as level sliders (a pre-fader send is
  named in green).

It cannot open, save or edit, add or remove a send, or control plug-ins.

Tried from Chromium on a second network host: a Linux network namespace with its own private
address, joined to the app's by a virtual Ethernet cable. Not tried on a real phone or over
Wi-Fi.

### What protects it

- It is off until you tick the box, and off again at the next start.
- It listens on one local network address only (or on this computer alone when there is none),
  and refuses connections from public addresses.
- A device must give the six-digit code. Five wrong codes change the code and lock pairing for
  30 seconds.
- Requests are limited in size and rate, at most four devices are paired, and only the transport,
  record and mixer requests exist. Pages from other sites are refused (`Host` and `Origin` checks).

The connection is **not encrypted**: someone who can watch your network can read the code and
send requests. Use it on a network you trust, and turn it off when you are done.

For programs on the same computer, see the control interface in [`SEMAPHORE.md`](SEMAPHORE.md).
