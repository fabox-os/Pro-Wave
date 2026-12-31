# Optional AI / MCP control

ProWave includes a **local**, opt-in Model Context Protocol (MCP) server. It lets an
MCP client such as Claude Desktop read an active project and propose native MIDI
arrangements, tracks, tempo, mixer settings and built-in effects. It is not a
cloud model, a model subscription, a music generator, or a plugin host.

1. Launch the release build of ProWave and open or create your project. Stop playback
   or recording.
2. Select **Window > AI / MCP Control**. The checkmark and status label indicate that
   local AI clients can read and edit this project. It is off by default, resets when
   you open a different project, and can be disabled at any time.
3. In your MCP client's local stdio server configuration, add this example. Replace
   the command with the actual absolute executable path; there is no shell command.

```json
{
  "mcpServers": {
    "prowave": {
      "command": "/absolute/path/to/prowave",
      "args": ["--mcp"]
    }
  }
}
```

On Windows use a JSON-escaped path such as `C:\\Program Files\\ProWave\\prowave.exe`.
On macOS, if installed as an app bundle, use its actual executable under
`ProWave.app/Contents/MacOS/`. On Linux use the installed binary or
`target/release/prowave` in a source checkout. In Claude Desktop, use the local
MCP configuration available under developer settings, then restart the client if
needed. Other local clients use the same command and arguments.

The model can first call `get_project` to see the revision, zero-based track
indices, tempo, regions, built-in effects and available patches. The result is
paginated for large projects. It can then call `edit_project` with that revision
and up to 32 edits as a single transaction. Supported edits:

* `add_track`: add an instrument, audio, or drummer track; an optional exact
  built-in library patch name sets the sound of the new instrument.
* `add_midi_region`: append a new MIDI region on an instrument or drummer track,
  with exact MIDI pitch, velocity, start and duration (in quarter-note beats
  relative to the region). Region positions are one-based bars.
* `set_tempo`: set initial project tempo (20–300 BPM). Later tempo changes
  remain unchanged.
* `set_track_mix`: set initial track volume in dB (-60 to +6) and/or pan (-1 to +1).
* `add_effect`: append a built-in effect at its default settings.

Example: ask the AI to create an original four-bar MIDI study for piano and bass
at 100 BPM, add an EQ and reverb, then let you edit the resulting notes. Keep the
request to original music or exact notes that you provide. The model supplies
the notes; ProWave provides the editing tools. No audio or external model/API
credentials are sent by ProWave.

Every batch is validated before committing, makes one Undo step, and refuses edits
if the project has changed since the latest read. No arbitrary files, shell
commands, network endpoints, deletion, saving, plugin installations or playback
are exposed. Review the arrangement and save it yourself. Disable AI / MCP
Control when finished. Do not enable it for a private project unless you trust
the local client and understand what data that client may send to its own model.

The server process uses newline-delimited UTF-8 JSON-RPC over MCP stdio.
Internally the GUI uses an ephemeral IPv4 loopback port and an OS-random token
in a per-user configuration directory (0700 directory / 0600 file on Unix;
per-user application data on Windows). No LAN listener is opened. Local
processes running as your user are trusted; this is not a sandbox against
malware in your account. Only one enabled ProWave GUI instance is allowed per
user. If a crash leaves an endpoint file behind, close all ProWave instances
before manually removing the stale `prowave/mcp/endpoint.json` file from the
user config directory and reopening. The file is never intended for sharing.

This first implementation does not generate audio samples, automate all
instrument parameters, configure external plug-ins, or edit notes in an
existing region. It is built with cross-platform Rust APIs; a native GUI and
MCP-client integration test is still required on Windows and macOS.
