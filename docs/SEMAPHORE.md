# Semaphore: the Pro Wave control protocol

Semaphore lets another program read and drive a running Pro Wave: the software of a hardware
control surface, a script, an automation tool. The protocol is **open and documented here**. It
is Pro Wave's own design; nothing in it comes from another company's product or protocol, and
anyone may write a client for it.

Protocol version: **1**.

## What it is

- **Lines of JSON over TCP**, on the loopback address `127.0.0.1` only (never the network). The
  same on macOS, Windows and Linux.
- **Off until the user turns it on:** Help > Allow Control by Other Programs (the choice is kept
  for the next start). `PROWAVE_CONTROL=1` turns it on for one run; `PROWAVE_NO_CONTROL=1` keeps it
  off whatever was chosen.
- **A token:** the app picks a new port and a new token every time it starts and writes them to
  `semaphore.json` in its settings folder (readable by the user alone where the system has such a
  mode). A client's first request must give the token.
- **Run on the thread that draws the window**, one frame at a time, through the same functions
  the menus and the mixer use. A request does what the click does: Edit > Undo works, the project
  is marked as changed, the audio engine follows on the next frame. Nothing reaches the audio
  thread.

The settings folder is `%APPDATA%\prowave` on Windows, `~/Library/Application Support/prowave`
on macOS and `$XDG_CONFIG_HOME/prowave` (or `~/.config/prowave`) on Linux.

```json
{"port": 51234, "token": "0f3a…", "protocol": 1}
```

## Talking to it

Connect to the port, then send one JSON object per line (ending in `\n`). Every request gets one
answer, in order. A line is at most 64 KiB; a longer one ends the connection. At most 8 clients
at once.

**First request** (no other is accepted before it, and the connection is closed if it is wrong or
does not come within 5 seconds):

```json
{"id": 1, "method": "rpc.auth", "params": {"token": "0f3a…"}}
{"id": 1, "result": {"authenticated": true}}
```

**Requests and answers:**

```json
{"id": 7, "method": "track.set", "params": {"track": "Vox", "volume_db": -6.5}}
{"id": 7, "result": {"number": 2, "name": "Vox", "volume_db": -6.5, "…": "…"}}
{"id": 8, "method": "nope"}
{"id": 8, "error": {"code": -32601, "message": "no method nope"}}
```

`id` is yours (any JSON value) and comes back in the answer. `params` is an object.

**Errors:** `-32700` not JSON, `-32600` not a request, `-32601` no such method, `-32602` a wrong
parameter, `-32000` no answer in time (5 seconds), `-32001` the entry needs a person at the
window, `-32002` the entry cannot be chosen now, `401` the token is wrong.

## Methods

| Method | Parameters | Result |
|---|---|---|
| `rpc.ping` | | `{"pong": true}` |
| `rpc.hello` | | `app`, `version`, `protocol`, the number of `methods`, the event `topics` |
| `rpc.methods` | | the list of method names |
| `state.get` | | the project: `name`, `tempo`, `transport`, `selected_track`, `tracks`, `markers` |
| `transport.play` | | the transport |
| `transport.stop` | | the transport |
| `transport.locate` | `beat` (quarter notes from 0) **or** `bar` (from 1) | the transport |
| `track.set` | `track` (number from 1, or exact name) and any of `volume_db` (-60 to 6), `pan` (-1 to 1), `mute`, `solo` | the track |
| `menu.invoke` | `label` (a menu entry as the app names it) | `{"invoked": label}` |
| `events.subscribe` | `topics`: a list of topic names | the topics now subscribed |
| `events.unsubscribe` | `topics` | the topics still subscribed |

Everything in a request is checked before anything is changed: a wrong value changes nothing.

`menu.invoke` runs a menu entry that needs nobody at the window. Entries that open a window (their
names end in `…`) and the File commands are refused with `-32001`, because they would wait for a
person.

### The transport

```json
{"playing": false, "recording": false, "position_beats": 8.0,
 "cycle": {"on": true, "start_beats": 8.0, "end_beats": 16.0}}
```

### A track

```json
{"number": 2, "name": "Vox", "kind": "audio", "color": "#3f5fc0",
 "volume_db": -6.5, "pan": 0.25, "mute": false, "solo": false}
```

## Events

After `events.subscribe` the app pushes lines without an `id`:

```json
{"event": "transport", "data": {"playing": true, "…": "…"}}
```

| Topic | Sent when | `data` |
|---|---|---|
| `transport` | the transport changes | the transport |
| `tracks` | any track's name, colour, level, pan, mute or solo changes | `{"tracks": [ … ]}` |
| `meters` | the levels change | `{"master": [left, right], "tracks": [[left, right], …]}` (linear, 1.0 is full scale) |

A client gets the current event for a topic right after it subscribes. The answer to a request is always written before any event that follows from it; still, events can arrive at any time between other answers, so tell them apart from answers by the `event` key (answers have an `id`). An event is sent only when
it differs from the last one, and **at most 20 a second per topic**, so a client that cannot keep
up cannot be flooded. A client that cannot be written to is dropped.

If the app ends without closing (a crash, or it is killed), `semaphore.json` can be left behind; a refused connection to its port means the app is not running.

## For the author of a client

1. Read `semaphore.json`; connect to the port; send `rpc.auth`.
2. `state.get` for the whole picture, then `events.subscribe` for what changes.
3. Send `track.set` and `transport.*` to drive the app.

A program that only **talks this protocol** is its own program, outside Pro Wave; it can live in
any repository under any licence it chooses.

## signalman, a command-line client

`signalman` (the `prowave-signalman` crate in this repository) is a small program that talks the
protocol above from a terminal or a script: it reads `semaphore.json`, connects, authenticates and
makes the request. It is an ordinary Semaphore client; everything it does, any other program can do
the same way.

```
signalman ping                       signalman state
signalman play                       signalman stop
signalman locate --bar 3             signalman locate --beat 8.5
signalman track 2 --volume -6.5 --pan 0.25 --mute      (a number, or the track's name)
signalman menu "Go to Beginning"     signalman call track.set '{"track":"Vox","solo":true}'
signalman watch transport meters     (prints events, one JSON object a line, until stopped)
```

Answers are printed as JSON (`--compact` for one line). The exit status is 0 when the request was
done, 1 when Pro Wave refused it (the message is printed to the error output), and 2 for anything else
(a wrong command line, no `semaphore.json`, nothing listening). `--info FILE` reads another
`semaphore.json`; `--port` and `--token` together connect without the file. Build it with
`cargo build --release -p prowave-signalman`.

## What is not here yet

Regions and notes, effects and plug-in parameters, the mixer's sends, automation, opening and
saving projects. They will be added as new methods; a change
that breaks an existing one will raise the protocol number.
