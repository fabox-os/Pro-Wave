# The Web Remote

A page served by the desktop app, to drive its transport and mixer from a phone or tablet.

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

## What protects it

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
