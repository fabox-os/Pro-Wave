# GPUI port: plan and experiment results

Status: in progress, on the branch `gpui`. `main` stays as it is while the upstream pull request is open, so
nothing from this port is merged into it.

Done so far: N1 (own colour, waker and key types), N2 (the `prowave-document` crate), N3 (the
`prowave-studio` crate), N4 (the session; see "What N4 did"), G1 (the skeleton: `prowave-ui-kit`, the shell in
`prowave-gpui`, headless screenshots; see "What G1 built"), G2 (the controls; see "What G2 built"), G3 (menus
and tooltips; see "What G3 built"), G4 (the text field; see "What G4 built") and G5 (panels, scrolling, lists,
splitter and table; see "What G5 built").

## Scope: desktop only

Decided by Maxime: GPUI is for the desktop app, and the browser build does not matter. It goes away with egui
at the end of the port (`crates/prowave-wasm`, `xtask web` and `wasm-check`, `docs/WEB.md`, the CI job). The
Web Remote stays: the desktop app serves it. Read the plan below with that in mind: its web rules, the web
half of lot P3, experiment E1 and the web risks no longer apply, and nothing needs an in-window stand-in for
a native window except in tests.

## Experiments run so far

- **E0, workspace: passed with one constraint.** `gpui_platform` cannot sit beside egui: its web part pins
  `unicode-properties =0.1.3` and egui 0.37 needs 0.1.4. During coexistence, depend on `gpui` and on the
  per-system crates (`gpui_platform_linux`, `_macos`, `_windows`), as `crates/prowave-gpui` does. `cargo deny`
  passes; the lockfile goes from 635 to 916 packages while both interfaces exist. GPUI needs Rust 1.100.1
  (`gpui-macros` does not build on 1.97): `rust-toolchain.toml` pins it, and the workflows install the same
  version.
- **E1, web: passed for drawing and clicks.** A GPUI page built on stable `wasm32-unknown-unknown` runs in
  headless Chromium through the WebGL2 fallback, and a click is received. The browser gives GPUI no fonts:
  bundle them (`cx.text_system().add_fonts`). With one Latin font bundled, Latin, Greek, Cyrillic and Arabic
  draw; Chinese, Japanese, Korean and Hindi draw as boxes and need their own fonts. The probe page is 13.9 MB
  of wasm (4.1 MB gzipped). Not tried: Firefox, a real WebGPU adapter, file drop, IME, and loading beside the
  AudioWorklet (which cannot share a lockfile with egui: test it once egui is gone, or keep the audio module
  separate).
- **E2, pixels and speed: passed in part** (lot G1). Measured on a 4-core 2.1 GHz Xeon with lavapipe (Mesa
  25.2.8), no GPU.
  - Determinism: every scene at every size gives the same bytes rendered twice in one process and in two
    processes. Another Mesa version or another machine was not tried, so no golden picture is committed yet.
  - `dp` scaling: elements and canvas painters scale together at 100, 150 and 200 %, checked on pixels; the
    shell's panes are where the layout puts them at 100 and 200 %.
  - Time per frame, optimized build (release without LTO): the shell at 1920x1080 takes 1.1 ms to lay out and
    paint, 43 to 46 ms to rasterize on lavapipe and read back; 10,000 notes take 6.5 to 9 ms and 85 to 117 ms.
    The development build takes 5 to 10 ms and 16 to 43 ms for the shell, 31 to 50 ms and 60 to 110 ms for the
    notes. The raster figure is the CPU's, not a GPU's.
  - Memory: the tool peaks at 260 MB of resident memory. The first run on a machine spends about 0.3 s
    compiling shaders, which Mesa then caches.
  - Not done: a simulated drag, a strip compared with Logic pixel by pixel, frame times on a real GPU.
- **E3 (real macOS and Windows): not run yet.**

## What G1 built

- `crates/prowave-ui-kit`: theme and metrics as data (globals), `dp()`, `Painter` and `DpStyled` so that every
  length follows the interface scale, Inter Regular and SemiBold subset to Latin, Greek and Cyrillic (OFL,
  500 KB), our own SVG icons, and the headless harness (feature `headless`, Linux and FreeBSD).
  Inter has no ♯, ♭ or ♮: a view that needs them must draw them.
- `crates/prowave-gpui`: the empty main window (`cargo run -p prowave-gpui`, `--editor` for the editor pane).
  Each area is one file under `src/shell/`, ready to move to `prowave-ui`. `layout.rs` says what a window of a
  given size has room for.
- `cargo xtask shots [DIR] [--scene NAME] [--size WxH] [--scale S] [--check]`: the named scenes
  (`src/scenes.rs`) at 1920x1080, 1470x920, 1280x800 and 1024x700, into `target/shots`. It renders on lavapipe
  when Mesa has it, so that a GPU does not change the pictures. CI runs it on Linux with `--check`.
- `test-support` is turned on only for tests and the `shots` example, never for the program.

**Where the theme comes from.** The colours and most sizes were read on the Mixer and Tracks picture of
<https://www.apple.com/logic-pro/> (fetched 2026-12-23, kept out of git). That page may show a later release
than 11; its control bar is light grey, and the theme follows it. Sizes assume about 1.08 pixels per point (a
14-inch MacBook Pro screen), so they are good to 1 or 2 points. The inspector width, the Piano Roll, the grid
lines, the pane heights, radii and font sizes are estimates. `theme.rs` and `metrics.rs` mark each one.

G2 read the pan knob (a grey cap in a dark ring open at the bottom, about 29 points, on the narrow Mixer
picture of the same page), the instrument and bypassed slot colours and the look of the fader cap. The lit
colours of Mute, Solo, Record and Input Monitoring show on none of the pictures: they come from the egui
theme, as do the missing plug-in orange and the slider's proportions; the meters' yellow and red are
estimates.

## What G2 built

- `prowave-ui-kit/src/control/`: `Button` (also the toggle, with `on`), `Knob`, `Fader`, `Slider`, `DragValue`,
  `Slot`, `Meter` with `MeterBallistics` and `PeakReadout`. A control is built from the values it is given
  and keeps none. A value control reports `Edit::{Begin, Change, End}`: a press that changes nothing reports
  nothing, and `End` also comes when the control stops being drawn during a drag. A button, toggle or slot
  event is a whole gesture. All drags, keys, the wheel and screen reader actions go through
  `control/gesture.rs`.
- Behaviour kept from the egui app: pan 0.01 per point, send knob 0.01, effect knobs 0.6 % of the range per
  point, tempo 0.5 BPM per point, signature 10 points a step, double click for the default, the fader law
  of `prowave_document::fader`, a meter's hold line falling 12 dB per second, the held peak reset by a click,
  and the three parts of an effect slot. Shift makes steps five times finer on every value control (the egui
  app has it on effect and synth knobs only).
- Keyboard: every control is a Tab stop (the shell binds Tab and Shift-Tab). Arrows, Page Up and Down, Home,
  End and Backspace move a value control, one gesture per key press; Enter and Space work buttons and slots.
  A mouse press never takes the keyboard focus.
- The shell is interactive on its own demo state (`shell/demo.rs`), which groups a gesture into one undo step
  and feeds the meters a made-up signal while it plays. Lot S replaces it with the session.
- `cargo xtask shots DIR --scene controls` shows every control in every state. Gesture tests run on GPUI's
  test platform (`prowave-ui-kit/tests`, `prowave-gpui/tests/shell.rs`); `tests/states.rs` photographs live
  hover, press and drag on Linux (`Harness::shot_after`).

Not done, for later lots:

- GPUI 0.3 cannot hide the pointer while a value is dragged, as the egui app and Logic do.
- The pan knob's stereo width ring and its Balance / Stereo Pan menu, the Atmos panner knob, the gain
  reduction and EQ thumbnails of a strip, a Control-click context menu on anything but a slot.
- The meter beside a fader has ticks but no figures.
- The readout texts repeat `prowave-app/src/drag_feedback.rs` (`shell/texts.rs`): move both to
  `prowave-studio` with the area logic (N5).
- Screen reader actions are wired but no test can send one; macOS and Windows were not run.

New strings for the i18n lot: Mute, Solo, Record Enable, Input Monitoring, Dim, Volume, Pan, Send, Send level,
Sends, Audio FX, Input, Output, Peak level, Tempo, Beats per bar, Master volume, Velocity, Vertical Zoom,
Horizontal Zoom, and the names of the control bar and toolbar buttons (`shell/control_bar.rs`,
`shell/tracks.rs`, `shell/mixer.rs`).

## What N4 did

`prowave_studio::session::Session` owns what `App` owned: the project, the view state, the engine and its
sync, the bounce, the file and its saved content, the history, the recovery copies, the control interface and
the MIDI devices. `App` is the session plus what belongs to egui and the window (native menu, `--bench` and
the picture runs, the updater).

- **Two ways to drive it.** The plan said `Session::tick`. egui cannot use one call: its panels change the
  project between the engine sync and recording, the key commands and Undo. So a tick is a list of public
  stages; `tick` runs them in order, and `App::ui` calls the same stages between its panels. An interface
  that only draws (GPUI) calls `tick`.
- **Data in, data out.** `Input` holds the time, whether a button is down, Escape, the key presses, the keys
  as Musical Typing hears them and the dropped files. `Tick` returns the meters, which presses were used, and
  the commands that need a file dialog or the updater. Waking is asked of the `Waker`, as background jobs
  already do, not returned.
- **Gestures.** The interface calls `end_gesture` (egui: a release, a key, text, a key command), and
  `record_edits` records the edit. The fallback for edits that no gesture announces still counts ticks
  (`QUIET_TICKS`, 30), as the egui app counted frames.
- **Keys.** `keys::dispatch` takes `Press`es and says which it used; `app/keys/dispatch.rs` turns egui events
  into presses and removes the used ones. Key focus, learning a key and Musical Typing moved the same way.
  `key-commands.json` is unchanged.
- **More moved than planned**, because the tick or the session's state needs it: replacing, opening, saving,
  renaming and importing (the dialogs and prompts stay in the app), the recovery copies, the audio engine's
  restarts, the movie jobs, Aria's sound, the Normalize scan and the signature messages.

Within a frame the egui app keeps its order. Two things are now read earlier, with no visible effect: the
queued File, MIDI and Import commands are taken together after the key commands (none queues another), and
Musical Typing's keys are read before the stage that recording belongs to, not inside it.

For later lots:

- S: File commands are still dispatched by the app (`file_commands.rs`): it calls `Session::ask_before`, then
  the dialogs. A dropped file goes to an open instrument window in the app; only the rest reaches the session.
- S: `tick` expects to run at the frame rate while something moves. Idle, an edit with no gesture (a finished
  job) is recorded with the next gesture or after 30 ticks, whichever comes first.
- N5: polls that only a window calls are not part of the tick yet (Capstone, Skimmer, Inkwave, the stem
  splitter, bounce regions and tracks, the exports, consolidate).

## What G3 built

- `prowave-ui-kit/src/menu/`: menus as data (`MenuEntry`: item, submenu, separator, label; check mark, key
  command, greyed). `PopupMenu` draws one: at a point (context menu), under a button (pull-down) or with the
  chosen entry over the button (pop-up). `MenuHost` shows one at a time and gives the focus back.
  `MenuButton` is the pop-up and pull-down button, `MenuBar` the bar drawn in the window, `native.rs` the
  same tree as `gpui::Menu`s for macOS. `tooltip.rs` is the tooltip.
- Behaviour: arrows, Home, End, Page Up and Down, Enter, Space, Escape (one level), type-ahead; submenus open
  after 150 ms under the pointer; a press, drag and release picks; in the bar, the menu under the pointer
  opens and Left and Right go round. A menu flips or slides to stay in the window and scrolls when too tall.
  A click outside closes it, and so does leaving the window. F10 opens the bar.
- The shell shows the menu tree of `prowave-studio`'s tables (`shell/menubar.rs`), with their translations,
  key commands, check marks and greyed entries for a new project. The toolbar pop-ups and pull-down menus
  and the menus of the Audio FX, send, input and output slots are in `shell/choices.rs`. A slot's menu
  changes the demo state; a command only shows its name ("Chose: …") in the status line until lot S.
- On macOS the menus go to the system menu bar (`cx.set_menus`), with About and Quit in the application
  menu. Only keys held with Command are given to it, through a key context that never matches, so that the
  menu shows them and runs them without the window binding them. A greyed entry uses an action nothing
  handles.
- `cargo xtask shots DIR --scene menus` shows every kind of entry and button; `menu-bar-file`,
  `menu-bar-view`, `menu-plugins`, `menu-effect-slot`, `menu-send`, `menu-snap` and `tooltip` show the shell
  with a menu or a tooltip up. Tests: `prowave-ui-kit/tests/menus.rs`, `prowave-gpui/tests/menus.rs`.

**Where the look comes from.** Row height 24, separator 11, corner radius 8, padding 5, text inset 16, check
column 19 and text size 13 points, and the dark colours of a menu, were read on the pictures
"menus-groups-visual-treatment" and "menus-toggled-item" of Apple's Human Interface Guidelines
(developer.apple.com, fetched 2026-12-23, kept out of git). They show a later macOS than the one Logic Pro 11
was drawn for, which has smaller rows and corners. The menu bar height, the highlight's inset and radius,
the gap before a key command, the narrowest menu, the tooltip, the status colour and the submenu delay are
estimates; `theme.rs` and `metrics.rs` mark them.

Not done, for later lots:

- macOS was not run: the system menu bar, its key equivalents and its greyed entries are untested there.
- The plug-in menu lists the built-in effects only, without the LADSPA and hosted plug-in scan or the recent
  picks.
- The light menu look (Option-click on Smart Controls), which that button's tooltip mentions.
- No "safe triangle" towards an open submenu: crossing other rows for more than 150 ms switches it.
- The menu bar has no Alt access keys, and the toolbar menus have no check marks that follow real state.
- Stop and Solo in the control bar have no tooltip, as in the egui app.

New strings for the i18n lot: "Chose: {}" (the status line, gone with lot S). The menu titles and entries
use the existing translations; the accessibility names of the pop-up buttons are English.

## What G4 built

- `prowave-ui-kit/src/text_field/`: `TextField`, an entity of one line or several. Its owner keeps one, gives it
  the value with `set_text` and hears `TextFieldEvent::{Changed, Commit { text, by }, Cancel}`. `model.rs` is
  the text without GPUI (graphemes, words, lines, undo, the input method's marked text), `keys.rs` the key
  table of each platform, `ime.rs` the `EntityInputHandler`, `layout.rs` and `element.rs` the shaping and
  painting. Clicks: one puts the caret, two take a word, three a line; Shift extends.
- It ends an edit as the egui app's fields do: Return (single line), Tab, a press outside and losing the focus
  commit, Escape cancels, and a window that merely stops being active ends nothing. Return, Escape and a press
  outside give the focus back. The owner trims, refuses an empty name or parses the number.
- Key commands. A focused field adds the key context `ProWaveText`. A keystroke interceptor tests it with
  `in_text_field`, other code with `typing_in_field(window, cx)`. The field lets printable characters
  propagate (that is how X11 and the tests deliver them) and stops only its own command keys, so **lot S must
  ask one of the two before it takes a single letter, Space, Delete or an arrow**.
- A new dependency of the kit: `unicode-segmentation` (it was already in the lockfile).
- Tests: `tests/text_field.rs` and `tests/text_input.rs` (typing, marked text, selection, clipboard, focus),
  and the unit tests of `model.rs` and `keys.rs`. `cargo xtask shots DIR --scene fields` shows the states.

Not done, for later lots: on macOS the Edit menu's Undo, Cut, Copy and Paste are still the application's
commands, so clicking them there does not act on a field (the keys do); no context menu in a field; no
drag-and-drop of selected text; no accessibility role.

## What G5 built

- `panel.rs`, `panel/`: `Panels`, the panel host. `PanelMode::Windows` opens one native window per panel,
  `PanelMode::Overlay` draws them inside the window (tests and screenshots), with a title to drag, a close
  button and a resize grip. `PanelSpec` names, sizes and limits one; `PanelEvent::Closed` reports it.
  A panel's window stays in front of the window that opened it and opens over its middle (`panel/above.rs`
  sets the owner on Windows, where GPUI ignores `WindowKind::Floating`). Checked on X11 with Openbox;
  Wayland, Windows and macOS were not run.
- `scroll.rs`: `Scrollbar`, `scrollbar` and `scroll_area`. `list.rs`: `virtual_list`, which builds only the
  rows in view. `control/splitter.rs`: `Splitter`, a value control like the others (drag, arrows, double click
  for the default) with `Grow` saying which way makes the pane larger.
- `table.rs`, `table/`: `Table`, with a header, columns (width, minimum, alignment, sortable, stretch),
  selection by pointer and keys, `SortBy` and `Delete` events, and an in-cell `TextField` (`Activate`, then
  `edit`; `Edited` carries the text). The owner keeps the rows and sorts them.
- In the shell, on demo data: the event and marker lists and the Note Pad beside the work area, the editor
  pane's divider, a track renamed in place (header, strip or inspector), tracks and timeline and strips that
  scroll, and a Plug-in Manager window with 2,000 invented plug-ins. `--tracks N` starts with more tracks.
- Tests: `prowave-ui-kit/tests/{panels,scroll_split,table}.rs` and `prowave-gpui/tests/panes.rs`. Scenes:
  `shell-lists`, `shell-editor-split` and `plugin-manager`.

Not done, for later lots: column widths cannot be dragged; rows are told apart by their index (an owner that
reorders them moves the selection itself); Tab in a cell commits but does not go to the next cell; the Tempo
and Signature tabs are empty; the Library, browsers and the other floating windows are not in the shell; the
row, selection and scroll bar colours and the scroll bar and row sizes are estimates.

New strings for the i18n lot: Position, Status, Ch, Num, Val, Length/Info, Name, Length, Event, Marker, Tempo,
Signature, Notes, Search, Type, Manufacturer, Latency, Done, Show All, Plugin Manager, "{} plug-ins
installed", Editor height, Close.

## What lot S built

The GPUI window runs the application. `shell::Shell` owns a `prowave_studio::session::Session`, and the
demo data is gone, with its `--tracks` and `--editor` flags: the program takes the egui app's arguments.

- **Time** (`shell/drive.rs`). A tick at the frame rate while something moves (transport, meters, a bounce, a
  MIDI keyboard or clock that has to be read), otherwise only when the session's `Waker` asks. A wake "now"
  from a job of its own also records an undo step once nothing more has changed for 600 ms; a later wake is
  one of the session's timers and records nothing.
- **Reading and writing.** Control bar and LCD, track headers, mixer strips (volume, pan, mute, solo, record,
  monitoring, instrument, effects, sends, input, output, group), inspector, event and marker lists, Note Pad,
  track rename, Plug-in Manager. An action is one undo step (`end_gesture`); a drag is one.
- **Keys** (`shell/keys.rs`) go through `keys::dispatch`, `key-commands.json` included. A focused text field
  takes them; a focused button keeps Enter and Space.
- **Menus** take their enabled and checked state from the session. File commands, the "save changes?",
  revert and recovery questions, closing, quitting, dropped files and the command line's flags work as in the
  egui app. File dialogs are `rfd`'s, behind `PickFile` so that tests answer them.
- **Windows that are not ported** (`shell/unported.rs`): asking for one says so in the status line and takes
  the request back. `tests/sweep.rs` picks every enabled menu entry and fails when one does nothing in
  silence.
- **Moved to `prowave-studio`**, and used by both apps: `launch`, `startup`, `file_dialog`, `list_text`,
  `plugin_list`, `mixer::{edit, slot_menus}`, and parts of `track_dialogs`, `alternatives_ui`, `ui_scale`.
- Tests: `prowave-gpui/tests/{shell,menus,panes,files,sweep}.rs` run against a real session without an audio
  device. Scenes build fixed projects.

Not drawn or not ported yet: the notes of the editors (lot V5); the Tempo and Signature lists; the Library,
browsers, effect and instrument windows, dialogs and Settings; the update check. The new-track dialog is a
pop-up of the track kinds. Keys pressed in a panel's own window do not reach the shell. The character a shifted
key makes is known for a US layout only, and the media keys' names are not checked on a real keyboard. File
dialogs were tried on Linux with a stand-in for `zenity`; they are not tried on Windows or macOS.

New strings for the i18n lot, shown in English in every language: "{} is not available in this version yet",
"Notes are not shown in this version yet", "This list is not shown in this version yet", "In use, not found:".

## What lots V2a and V2b built (the Tracks area)

`prowave-gpui/src/shell/tracks/`: the menu bar, ruler, headers, lanes and scrollbars, with the tools. The
editing each gesture does is in `prowave-studio::tracks_area` (and `prowave-document` for the model), which
both interfaces call: `apply_ctx`, delete, repeat, locators, normalize, the pointer gestures, the tool clicks,
the right-click menus, the rubber band, resize, copy-drag, moving across tracks, reordering, dropping files and
the track icons' art. Every gesture is one undo step.

- **Lanes** are one canvas under the scroll position, with only what shows painted: rows, grid, stack bands,
  regions (notes, waveforms from the file's overview one column a point, fades, gain, loops, mute, names,
  colours, take folders with their rows, track alternatives), the tools' boxes, the drop outline, the readouts
  and the playhead.
- **Frame cost** (`cargo run --release -p prowave-gpui --example shots`, layout and paint on the processor; this is not the time
  the graphics card takes): the `shell-tracks` song 2.8 to 3.6 ms; `shell-tracks-heavy` (33 tracks, 385
  regions, one of them a ten-minute recording) 9.8 ms at 1920x1080, 7.9 at 1470x920, 6.2 at 1280x800 and 5.2 at
  1024x700. Frame times in a real window were not measured.
- **Tests:** `tests/tracks.rs` and `tests/tracks_tools.rs` drive the area through GPUI's test context, with the
  egui tests' names where the behaviour is the same. The egui tests of the area that test the studio's
  functions stay where they are.

**New in the GPUI interface** (the egui app does not do it): dragging a region's ends to resize it (past the
last note the right end sets Clip Length and keeps the notes; the left end cuts as Split does); Option-drag to
copy; moving a region to another track of the same kind; dragging a header to reorder tracks or drop them into
a stack; the Pointer's rubber band; a file dropped on the lanes lands where it is dropped; the header column can
be widened (240 points to start: the 172 of the metrics is too narrow for the slider and the knob); the header's
volume is the track's level and ignores Sends on Faders. A Linux window manager may take Alt-drag for itself.

**Controls of the egui area.**

| egui control | GPUI |
|---|---|
| Back, Edit, Functions and View menus | there; Bounce in Place… is greyed (no window yet) |
| Configure Track Header… | there (lot V14); hidden parts are honoured |
| Live Loops, Tracks, Automation, Flex, Catch buttons | there; Automation shows or hides track automation (lot V2c; it does nothing in egui); Live Loops and Flex are as in the shell before |
| Tool and Command-click tool menus, with their icons | there |
| Snap and Drag menus, Waveform Zoom, Horizontal Auto Zoom, both zoom sliders | there; narrow bars drop them in the egui order |
| Add Track, Duplicate Track, Global Tracks buttons | there |
| Ruler: bars, cycle, punch, markers, playhead, red while recording | there |
| Header: number, icon, name and rename, fold, M S R I, volume with meter, pan, stack marks | there; rows under 46 points drop the buttons, as egui does |
| Header: click, Shift, Command selection; right-click menu; height by the lower edge, reset by double-click | there |
| Master Track strip | there |
| Lanes: click, Shift and Command selection, right-click menus, double-click for a Drummer region or the editor | there |
| Every tool: Pointer, Pencil, Eraser, Text, Scissors, Glue, Solo, Mute, Zoom, Fade, Marquee, Flex, Gain, Slide, Rotate | there |
| Automation Select and Automation Curve tools, automation lanes | there (lot V2c) |
| Take folders: open, swipe comping; track alternatives | there |
| Show Spectrogram, Smart Tempo Editor… and other entries that open a window | say the window is not available yet |
| Loops dragged from the Loop Browser | the browser is not ported; files dragged from outside are |
| Scroll, pinch and wheel zoom, scrollbars, auto-scroll while playing | there |

The global tracks and automation are lot V2c, below.

Seen in the egui app and left as it is: with the Slide or Rotate tool, each region's frame calls
`tools::content_to`, which takes the drag under way even when it is another region's, as the code did before the
move. From reading it, a drag then works only on the first region drawn (not reproduced by hand). The GPUI
interface calls it for the dragged region only.

New strings for the i18n lot: "Track header width".

## What lot V2c built (global tracks and automation)

- **Global tracks** (`shell/tracks/global/`): Arrangement, Marker, Movie, Chord, Signature and Tempo, between the
  ruler and the tracks, in the egui order. One canvas paints the lanes; only what shows is built. The chord editor
  (`shell/chord_editor.rs`) is a floating panel; the signature editor is a popup under its block; markers and
  sections are renamed in a field on the block.
- **Track and region automation** in the lanes (`shell/tracks/automation.rs`) and the Automation editor of
  Mix > Show Automation (`shell/automation_editor.rs`, a floating panel).
- **Moved into `prowave-studio`**, which the egui views now call: `tempo_track`, `marker_track`,
  `signature_track`, `automation_bezier`, `automation_editor`; the editing of `chord_track`, `arrangement_track`,
  `automation_lanes` and `automation_select`; `global_tracks::{GlobalView, delete_selected}`; the movie track's
  picture strip and `movie_view::{load, ready, picked}`; `tracks_tools::takes_up_automation`.
  `file_dialog` has `FileAsk::OpenMovie`, which both apps use.
- **View state.** What the egui global tracks kept in egui memory is typed, in `GlobalView`.
- **Sizes.** Arrangement, Marker, Chord and Signature are 24 points high, Movie 44, Tempo 46, with a 17-point
  header inset (`Metrics::global_*`). Measured, at about 1.8 pixels a point, from the global tracks picture of
  Apple's Logic Pro User Guide ("Show and hide global tracks", fetched 2026-12-24). The new colours of the theme
  are marked "estimated".
- **Crowded lanes.** A lane with more points in view than its width can tell apart is drawn as columns 1.5 points
  wide, each from the lowest to the highest value in it, without the dots.

**Frame cost.** `cargo run --release -p prowave-gpui --example frames`: release, layout and paint on the
processor (4 cores, lavapipe; not the graphics card's time, and not a frame of a real window), 1470x920. 33
tracks, every one showing its volume lane.

| Case | Idle, median (95th, most) | Playing, one tick: median (95th, most) |
|---|---|---|
| no automation | 7.8 ms (11.2, 11.9) | 7.5 ms (9.3, 15.4) |
| 500 points a lane | 10.3 ms (10.7, 14.4) | 10.9 ms (15.2, 21.9) |
| 5 000 points a lane | 16.4 ms (20.7, 23.6) | 16.5 ms (20.0, 34.1) |
| 5 000 points and the global tracks | 13.6 ms (21.2, 22.4) | 13.7 ms (15.9, 28.1) |

With the global tracks fewer track lanes are in view, hence the last row. Before crowded lanes were drawn as
columns, 500 points cost a median of 21 to 29 ms and 5 000 points 113 to 119 ms. The slowest tick of the 5 000
point case was over the 33 ms of a tick.

**Tests.** `tests/global.rs` and `tests/automation.rs`, with the egui tests' names where the behaviour is the
same, and a check of the lanes against the metrics. The egui tests of pure editing moved to the studio with the
code. Scenes: `tracks-global`, `chord-editor`, `signature-editor`, `tracks-automation`,
`tracks-automation-heavy` and `automation-editor`. The real program was tried under Xvfb with a null audio
device and the real pointer: global tracks shown, a tempo point added, moved and undone, a marker deleted, added
and named, automation shown, a point added and moved, a curve bent with the Curve tool, the Automation editor,
and playing.

**Controls of the egui areas.**

| egui control | GPUI |
|---|---|
| View > Show Global Tracks (G), Show Single Global Track, the corner button | there |
| Arrangement: "+", click, double-click an empty spot, move, resize, Option-drag to copy, Delete | there |
| Arrangement menu: Rename Section…, names, colours, Duplicate, Clear and Delete Section | there; colours are a Color submenu with names; the name is typed on the block, not in a window |
| Marker: double-click to add or rename, click to go there, drag, menu (rename, colours, delete) | there; colours are a submenu |
| Movie: the pictures, click and double-click, "No movie: click to open one", "Reading the movie…" | there; the movie does not open the Video window (V16) |
| Chord: "+", double-click to add or edit, click, drag, resize, Delete | there |
| Chord menus: Edit Chord…, Delete Chord, Create MIDI Region from Chords, Delete All Chords | there |
| Edit Chord window: Name, Root, Quality, Bass, Delete Chord, OK, Enter and Escape | there |
| Signature: double-click to add or edit, drag, menu, the editor (numerator, denominator, OK, Enter, Escape, click away) | there |
| Tempo: double-click to add, drag (beat and tempo), double-click to delete, menu (hold or ramp, delete), range and tempo figures | there |
| Transpose Chords and Create Time Signature Change key commands | there (the shared commands) |
| Track automation and region automation lanes, shown by View or the toolbar | there |
| Lane: parameter chooser (Volume, Pan, Send, each plug-in's parameters) | there |
| Lane: click to add, drag, double-click or right-click to remove, Shift-drag for two handles | there |
| Automation Select and Automation Curve tools, Delete of the selection | there |
| Pointer over a region's edge in lane view resizes the region | there |
| Automation editor: Mode, Parameter, zoom, back, forward, Clear Lane, canvas, point count, hint | there |
| Mix and View automation entries (Create, Convert, Delete, Hide All) | there (the shared commands) |
| Automation mode and Trim in the strip's Automation slot | there since V3 |
| Tempo and Signature lists | **not available yet** (V8); their tabs say so. The Marker list has been there since lot S |
| Movie window and Video menu window | **not available yet** (V16); asking for it says so |

**New in the GPUI interface** (the egui app does not do it): a "+" on the Signature header; Zoom and Marquee work
over automation lanes (egui's lanes edit points under them); the toolbar's Automation button works; Delete
removes the selection of a region lane wherever the pointer is.

**Seen in the egui app and left as it is.** A signature block is followed by its place in the list: from reading
the code, dragging one past another change goes on with the other change (not tried by hand). The GPUI interface
follows the bar of the change it took.

Not tried: opening a movie in the real window (a test does it with a generated one), trackpad gestures, macOS and
Windows.

New strings for the i18n lot: "Add Signature", "Numerator", and the colour names "Blue", "Green", "Yellow",
"Orange", "Red", "Pink", "Purple" and "Teal".

## What lots V3 and V4 built (the Mixer and the Inspector)

The two lots are one because they share the channel strip. With them went the Mixer's and the Inspector's part
of N5, and the Smart Controls, the Atmos windows and Edit Groups.

- **The strip** (`shell/strip/`) is one component, drawn by the Mixer and by the inspector. Its rows are those
  of `mixer::components`, so View > Channel Strip Components hides them in both.
- **The Mixer** (`shell/mixer/`) is the bottom pane or, from Window > Mixer, a panel of the kit's `Panels` host
  (a native window on the desktop). The pane grows until the strips are whole and leaves the Tracks area 100
  points. Only the strips in view are made; the others are empty room of their width.
- **The inspector** (`shell/inspector/`): the Region box with More, the Track box and the two strips.
- **Smart Controls** (`shell/smart/`), **Dolby Atmos** and the **3D Object Panner** (`shell/atmos.rs`) and
  **Edit Groups** (`shell/groups.rs`). `shell/panel_view.rs` is the one view of the floating windows, which take
  the key commands themselves (the Plug-in Manager's window still does not).
- **Moved out of the egui views**, which now call it: `inspector::{number, choices, instrument}` (with
  `use_sampler` and `use_soundfont_file`), `mixer::{insert_move, menus}`, `midi_fx_slot`, the Smart Controls'
  knobs and mapping, the panner's moves, `pan_puck`'s modes and `region_edit::loop_room`. `apply_insert`,
  `paste_strips` and the fader law were already there. `cargo tree` still shows no egui or gpui in the studio.
- **View state.** What the GPUI views keep between frames is in typed state: `InspectorView`, `MixerView`,
  `SmartState` and, for what only this interface needs, the shell (scroll positions, the name fields, the puck
  drag).

**Frame cost.** Release build, layout and paint on the processor (4 cores, lavapipe; not the graphics card's
time, and not a frame of a real window). The shell is one view, so this is what every tick costs while the
song plays, 30 times a second.

| Scene | 1470x920 | 1920x1080 |
|---|---|---|
| `shell-mixer` (the demo, six tracks) | 2.4 to 3.5 ms | 2.4 to 3.8 ms |
| `shell-console` (effects, sends, Aux strips) | 6.5 to 11 ms | 6.7 to 11 ms |
| `shell-console-64` (70 strips) | 16 to 31 ms, median 25 | 21 to 28 ms, median 23 |
| the same with every strip made | 38 to 45 ms | 44 to 61 ms |
| the same with the Mixer hidden | 9 to 10 ms | 9 to 22 ms |

With 64 tracks the strips in view cost about 15 ms, and a tick fits in its 33 ms without much to spare. If Q2
needs more room, the next step is to keep each strip as a cached view, so that a meter repaints its own strip.

**Tests:** `tests/{mixer,inspector,smart,spatial}.rs` drive the views through GPUI's test context, with the
egui tests' names where the behaviour is the same. The egui tests of pure functions stay where they are
(menu contents, the knobs' ranges, the colour of a missing plug-in, the sampler's names). Scenes:
`shell-console`, `shell-console-64`, `mixer-window`, `shell-smart`, `atmos-windows` and `groups-window`.
The real program was tried under Xvfb with a null audio device: a fader and Undo, an effect added and
bypassed, a send, the floating Mixer, a region's Transpose, and playing with the meters.

**New in the GPUI interface** (the egui app does not do it): dragging an effect to another slot or strip, with
Option to copy it; a strip's name takes two lines; the row labels' column widens for "Gain Reduction".

**Controls of the egui areas.**

| egui control | GPUI |
|---|---|
| Mixer bar: Edit, Options and View menus | there; Create New Output Channel Strip is greyed, as in egui |
| Sends on Faders, Single, Tracks, All, the filters or the Show menu, narrow and wide strips | there |
| Back chevron | greyed (it does nothing in egui either) |
| Strip: click to select, Setting menu, gain reduction, EQ thumbnail, MIDI FX slot and its menus | there |
| Input slot of every kind of strip and its menus; instrument slot; external MIDI port | there |
| Audio FX slots: add, bypass, replace, No Plug-in, move up and down, remove, +N, missing note | there; Open and Controls say the window is not available yet |
| Sends: slot menu, level knob (double-click for nothing), pre-fader eye, Sends on Faders | there |
| Output, Group (with Group Settings, VCA) and Automation menus; track icon; pads triangle | there |
| Pan knob (double-click), send pan, Stereo Pan ring and its menu, Atmos puck | there |
| dB figure, peak figure (click to reset), fader, meter, M S R I, Bnc, name | there; Bnc and the Master's D are greyed, as in egui |
| Pointer hidden while a fader or pan knob is dragged | **not there**: GPUI 0.3.0 has no cursor style for it |
| Inspector: Region, More and Track boxes, every row, the instrument menu and its file dialog | there |
| Inspector: the two strips | there; their faders show ticks without figures |
| Smart Controls: Track, Master, eight knobs (Shift is finer, double-click resets), Mapping | there |
| Mapping: name, Learn, Add Mapping, Clear, Automatic Mapping, Min, Max, Invert, remove | there |
| Dolby Atmos window and 3D Object Panner: every switch, menu, view and slider | there |
| Edit Groups: name, Volume, Pan, Mute, Solo, delete, New Group | there |
| Plug-in, instrument and MIDI FX windows | there: lots V10, V13 and V8 |

The egui app's colours that no Logic picture gave are in the theme marked "estimated".

## What lot V5 built (the Piano Roll)

With it went the Piano Roll's part of N5.

- **The editor** (`shell/piano/`) is the bottom pane or a floating window. It has the row of editor tabs, the
  bar, the inspector, and the roll: ruler, region strip with the Time Handles, keyboard, grid, velocity or
  controller lane, scrollbars and playhead. The Step Input Keyboard is a floating window too.
- **The floating window is new.** The egui app has none. View > Show Piano Roll (P) docks the editor, and
  Window > Piano Roll (Command+4) opens or closes the window, as Logic's Open Piano Roll does. The window has
  its own zoom, scroll, tool and lane (`piano_roll::swap_views` puts its view where the gestures look), and
  shares the selection and the clipboard with the pane.
- **Moved into `prowave-studio`**, which the egui views now call: `piano_roll::{layout, view, gesture, edit,
  keys, content}` and what was in the egui `piano_lane`, `piano_handles`, `piano_quantize`, `note_select`,
  `piano_extras` and the Step Input Keyboard's sounding. A gesture no longer indexes a note that a key has
  deleted under it. From reading it, the egui code stopped the program there (not tried in the egui app).
- **Gestures.** A press to its release is one undo step. A drag begins 3 points from the press. A key that
  closes the editor during a drag ends the drag.
- **Keys.** The editor with the keyboard (the pointer over it, or pressed last) takes its own keys before the
  key commands. While the Step Input Keyboard is open, the key commands come first.
- **The roll is painted with the rest of the window**, so every tick of the playing transport paints its
  notes again. It was a cached view for a while (see below).

**Frame cost.** `cargo run --release -p prowave-gpui --example frames`: release without LTO, layout and paint on
the processor (4 cores, no graphics card; not the time of a real window). One region of 5 000 notes, 1470x920,
90 frames a run, six runs alternating the two builds. Medians of a run, lowest to highest over the runs. They
were taken before the cache was removed, the second column from a build with it switched off; the code as it
is now was not measured again.

| Case | Roll cached (removed) | Roll painted each tick (as now) |
|---|---|---|
| 5 000 notes over 64 bars, playing, one tick | 3.7 to 5.8 ms | 4.1 to 6.1 ms |
| the same, the whole window drawn again | 4.0 to 6.0 ms | 3.9 to 6.0 ms |
| 5 000 notes over 16 bars, all in view, playing | 8.9 to 13.5 ms | 10.2 to 17.5 ms |
| the same, the whole window drawn again | 10.5 to 16.5 ms | 9.6 to 17.5 ms |

The same project with the editor closed cost about 2.5 ms, so the roll in view is most of a dense frame. The
slowest single ticks were about 35 ms in both builds, over the 33 ms of a tick. A note's body and edge are one
quad and only notes in view are painted; the effect of the one quad could not be told apart from the noise.

**Why the cache was dropped.** The roll was a cached `AnyView`, told to draw again on a tick of the clock only
when a hand-written fingerprint of what it shows had changed. It worked (two roll renders in 90 playing ticks)
and gained nothing that could be told apart from the noise, and anything the roll came to draw without being
added to the fingerprint would have stayed stale on screen. GPUI 0.3.0 inserts every primitive of a cached view
into the next frame's scene again (`Scene::replay`): the cache saves layout and the painting code, not the
primitives, and the primitives are the cost of thousands of notes.

**What a real gain would need.** Either the notes as one picture, drawn again only on a change, a scroll or a
zoom (as `picture::Picture` holds the egui app's textures), or a GPUI that keeps a cached view's primitives
from one frame to the next. Neither was tried. The same limit applies to caching the Mixer's strips (lots V3
and V4 above): it would save their layout, not their primitives.

**Tests.** `tests/piano.rs` has the egui `piano_roll_tests` under their names, and tests of each gesture as one
undo step, the keys, the menus, the inspector, the Time Handles, the wheel, the metrics, the tabs, the floating
window and the Step Input Keyboard. Scenes: `shell-editor` (no region), `piano-roll`, `piano-controllers`,
`piano-heavy`, `piano-window` and `step-input`. The real program was tried under Xvfb with a null audio device:
a note drawn and undone, moved and resized, a rubber band, velocities in the lane and with the Velocity tool,
the Q button, the floating window, and playing.

**Controls of the egui areas.**

| egui control | GPUI |
|---|---|
| Tab Piano Roll | there |
| Tab Score | switches as in egui; the pane says the Score Editor is not available yet (V6) |
| Tabs Step Sequencer, Drummer Editor, Smart Tempo | labels, as in egui. A pattern or Drummer region's pane shows its editor (V7) |
| Back chevron | greyed (it does nothing in egui either) |
| Edit menu: Undo, Redo, Cut, Copy, Paste, Delete, Select All, the Select submenu, Quantize | there |
| Functions menu: Scale Quantize, Note Repeat, Articulation | there |
| Functions menu: MIDI Transform…, Transpose…, Legato, Humanize…, Fixed Velocity…, Velocity Limiter… | there; the window says it is not available yet (V8) |
| View menu: Zoom In, Zoom Out, Zoom to Fit, Note Colors, Time Handles, Show MIDI FX Changes | there |
| Pointer, Pencil, Brush and Velocity tools | there |
| Snap, vertical and horizontal zoom sliders | there |
| Inspector: region and track name | there |
| Inspector: the small square button by the name, the grey button by Region | **not there**: both do nothing in egui |
| Time Quantize grid with the groove templates, Make Groove Template, Q, Strength, Swing, Q-Flam, Q-Range, groove Velocity and Length | there; a slider is one line |
| Scale Quantize: root, mode, Q | there |
| Velocity slider (the selection, or new notes) | there |
| Automation/MIDI: power and Region (no effect in egui), the lane's parameter with All Controllers | there |
| Ruler with bar numbers, region strip, dimming outside the region, playhead | there; the ruler is Logic's grey, not gold over the region |
| Keys: press to play, glissando, C labels, the sounding key lit | there |
| Grid: click to add, select, Shift, rubber band, move, resize, right-click delete, Pencil, Brush, Velocity with its value | there |
| Note audition, with the note's articulation | there (the events are sent; not listened to) |
| Velocity lane; controller lane drawing and right-button erase; the lane's menu from its name | there |
| Wheel, Shift+wheel, Command+wheel, pinch, scrollbars, following the playhead | there; the pinch was not tried |
| Keys: delete, select all, quantize, tools, transpose, octave, nudge, copy, cut, paste | there |
| Step Input Keyboard window | there |

Neither app has a scale highlight or a fold mode, only Scale Quantize, and neither moves the playhead from the
Piano Roll's ruler.

## What lot V10 built (the plug-in windows)

A slot of an effect opens its window: in the Mixer and the inspector strip (the floating Mixer draws the same
slots; not tried there), and from the slot menu's Open entry (and Controls, for a hosted plug-in). Instrument and MIDI FX windows are lots V13 and V8.

**The frame** (`crates/prowave-gpui/src/shell/plugins.rs` and `plugins/`). Each window is a panel of the kit
(a window of the desktop; a box over the main window in tests and screenshots), titled with the strip's name.
Its header has power (Bypass), a Setting pop-up (Reset Parameters, then the factory presets of a built-in
effect, or the saved settings of a hosted plug-in), the arrows, and Compare, Copy, Paste, Undo and Redo for a
built-in effect, or Save As… and Delete for a hosted one. The second row has Side Chain (only for an effect
that has one), View (Controls or Editor) and Logic's Link button: a click switches Off and Single, a right
click offers Off, Single and Multi. The plug-in's name is at the foot, with its maker and format.

**Windows.** Which windows are open is view state (`MixerView::plugin_windows`), followed after every tick. A
window follows its insert (by an identity of the insert, `model::InsertId`, not saved) when it moves to another
slot or strip, and closes when the insert goes. With Link Single (the default, as the egui app behaves) there is
one window that shows what was opened last; with Off each plug-in gets its own; with Multi a window stays on
its slot's row and shows the selected track's plug-in there. V hides and shows them. A hosted plug-in's own
window (Editor) runs in the plug-in's process, as in egui; while it is up no window of ours is drawn, and
closing it or pressing its power button does what it does in egui.

**Controls view.** Every parameter as a row (name, slider, pop-up or switch, value), for any plug-in. A hosted
plug-in's rows are searched and only those in view are built. A LADSPA plug-in's rows are its own controls. A
crashed hosted plug-in shows the message and Reload.

**Faces.** A face is what the window shows under the header for one kind of effect (View: Editor).

| Effects | Face |
|---|---|
| Channel EQ | its own, laid out as Logic's: a switch over each band, analyzer (Off, Pre, Post), the response with a node per band (drag for frequency and gain, wheel for Q), values under each band, output gain |
| Compressor | its own: models, transfer curve and gain reduction, the knobs and lists |
| Amp Designer | its own: faceplate with six knobs, amplifier, cabinet and microphone |
| Ensemble, Flanger, Tremolo, AutoFilter, Ringshifter, Distortion II, Bitcrusher, Exciter, SubBass, Voice Transformer, Echo, ChromaVerb | grouped controls (ChromaVerb with its decay display) |
| Multi-Band Compressor, Phaser, Overdrive, Filter, Noise Gate, Limiter, Multi-Band EQ, Pult EQ, Kestrel EQ | the egui app's graph over one control per parameter |
| Mosaic Decimator, Dustbowl Lo-Fi, Tideswing, Riptide, Breakwater, Whitecap, LADSPA | one control per parameter |
| Delay Designer, Pedalboard, Match EQ, Space Designer (the slot says "Space D") | their own, from V11a (below) |
| Tape Delay, Chorus, Hornet Compressor, Vortex Pulse, Plumbline | their own, from V11b (below). Plumbline's factory presets are in the header |

**How a face plugs in** (for V11 and V12). Add a file under `shell/plugins/faces/` with two functions,
`size(&Insert) -> (f32, f32)` and `draw(&Face) -> AnyElement`, and name them in `face::face_of`. The frame
keeps everything else: the header, the window, undo, automation and the engine. A face only lays things out.
`Face` gives it:

- `values`: the settings as automation plays them (`value`, `free`, `automated`), and `id(what)` for names
  (`fx{key}-…`), which the tests use.
- Controls that already move their parameter, one undo step per gesture: `knob`, `knob_cell`, `choice`,
  `switch`, `control` (whichever suits the parameter), `value_box`, or any kit control given `edit(param)`.
  `act(Act::…)` for what a button does.
- `graph::graph(name, size, paint, children)`: a canvas in points with `well`, `grid`, `curve`, `area_under`
  and `reduction_bar`, and the kit's `Node` for a handle dragged in two directions (`plugins::node` moves a
  Channel EQ band).
- `accent`, `theme`, `reduction` (the strip's gain reduction in dB), `tap` and `analyzer` (the effect's
  sound).

Not there yet, to add when a face needs it: the pitch (`session::Levels` has it; `shell/meters.rs` keeps the
reductions and the input levels).

**Moved into `prowave-studio`**, which the egui windows now call: `fx_ui` (apply an edit to an effect or a
hosted plug-in, follow a hosted window), `fxp_common` (values, groups), `fx_curves` (the graphs' maths,
Channel EQ spectrum and nodes), `plugin_history` (Compare, Copy, Paste, Undo, Redo and factory presets, from
Space Designer's window), `plugin_settings` (the saved settings row) and `plugin_windows`. The egui app keeps
its one window and behaves as before.

**Judgment calls.**

- Compare, Copy, Paste, Undo and Redo are on every built-in effect, as in Logic's header; egui has them on
  Space Designer only. They are the window's own history; Command+Z stays the project's undo.
- A Controls view for built-in effects is new (egui has none).
- A list is a pop-up where egui's generic window shows a knob, and Reset is "Reset Parameters" in the Setting
  pop-up. Bypass is the power button, the side chain is in the header for every effect that has one.
- Built-in effects cannot save settings of their own (egui cannot either).
- New texts without a translation yet (they show in English): "Link", "Multi", "Factory Default", "Gain".

**What GPUI cannot do.** A hosted plug-in's own window cannot be put inside a GPUI window: GPUI 0.3.0 has no
way to embed another process's window. It does not need to: the plug-in's process shows it, as for egui.

**Frame cost.** `cargo run --release -p prowave-gpui --example frames` (release without LTO, layout and paint
on the processor, 4 cores, no graphics card; not the time of a real window). The demo song at 1470x920 with a
Channel EQ, a Compressor and ChromaVerb on one track, the transport playing, medians of one tick over six
runs, lowest to highest (the machine varied from run to run):

| Plug-in windows open (Link Off) | One playing tick |
|---|---|
| none | 10.2 to 15.6 ms |
| the Channel EQ | 11.8 to 19.9 ms |
| all three | 16.5 to 26.5 ms |

Filling the graphs' areas as one path each, not one quad per step, took most of the Channel EQ's cost away.
The analyzer's transform is not in these figures (there is no audio, so no sound to measure). As in V5, no
cached view was added.

**Tests.** `tests/plugins.rs` has the egui `fx_ui` effect window tests under their names and the Channel EQ's
gestures; `tests/plugin_header.rs` the header, pop-ups, link modes, following and the metrics;
`tests/plugins_hosted.rs` the hosted window on the host crate's C test effect (skipped without a C compiler),
including typing a setting's name in a window of the desktop. Scenes: `plugin-channel-eq`,
`plugin-compressor`, `plugin-amp`, `plugin-grouped`, `plugin-rack`, `plugin-controls`, `plugin-two`. The real
program was tried under Xvfb with a null audio device and the real pointer: a window opened from a Mixer and an
inspector slot, a knob and a node dragged and undone, a preset, bypass, Compare, Controls, a side chain, the
gain reduction and the analyzer while playing, two windows with Link Off, and the test effect (a setting saved
and stepped to, its crash and Reload). The egui app was compared on the same project.

**Controls of the egui areas.**

| egui control | GPUI |
|---|---|
| Effect windows: title, close button | the window's own |
| Bypass (button or power) | the power button |
| Reset | Setting pop-up: Reset Parameters |
| Generic window knobs, double-click default, drag up and down | there (knobs; lists as pop-ups); Shift drags finer |
| Graphs of the EQs, dynamics, Multi-Band, Phaser, Overdrive, Filter, gain-reduction meter | there |
| Plumbline, Tape Delay and Chorus graphs | there (V11b) |
| "Drag a knob to adjust" hint | on the Compressor and Channel EQ only |
| Side Chain list | the header |
| Space Designer: Compare, Copy, Paste, Undo, Redo, View, presets | there, in the header (View chooses Controls or Editor, and the size) |
| Channel EQ: analyzer Off, Pre, Post | an Analyzer button (on, off) and a Pre or Post button |
| Channel EQ: band switches, value boxes, nodes, wheel, Output Gain, Gain-Q Couple, Processing, hint | there; Output Gain is a fader and a box |
| Compressor: models, knobs, limiter, auto gain, detector, distortion, curve | there |
| Amp Designer: faceplate knobs, Amp, Cabinet, Mic, Mic Type, Distance | there; the Mic slider's hover text is **not there** |
| Delay Designer's taps, the pedals, Match EQ's learning | there (V11a) |
| Hornet and Vortex faceplates | there (V11b) |
| Hosted: power, name and maker, Editor and Controls buttons | there (View pop-up; maker at the foot) |
| Hosted: Previous and Next Setting, Settings list, Reset Parameters, Save As… and name field, Delete, errors | there |
| Hosted: Side Chain, Search, parameter rows, "No plug-ins match", "Loading…", crash message and Reload | there |
| Hosted instrument's window, outputs | there (V13) |

## What lot V11a built (faces for what is kept in a bank, and Space Designer)

Delay Designer, Pedalboard and Match EQ keep their taps, pedals and learnt curves in the insert's bank, so
Controls could not edit them. They and Space Designer (`FxKind::Reverb`, "Space D" in a slot) now have faces
under `shell/plugins/faces/`, with every control of the egui windows. There are no "Main" and "Details"
views in the egui app or in Apple's guide: the face is the whole egui window.

| Face | What it does |
|---|---|
| Delay Designer | Logic's layout: the view buttons, Sync, Grid and Ref Tempo, the taps (click to add, drag, right-click to remove), Feedback Tap, Feedback, Dry, Wet, Spread and Transpose, and the selected tap's bar (drag or double-click to type each figure, Mute, Delete) |
| Pedalboard | Input, Output and Macros A to H, the row of pedals (move, remove, footswitch, knobs, macro targets, change the pedal), Add Pedal |
| Match EQ | the curves, the Apply fader, Learn Current, Learn Reference, Clear, Smoothing, Output |
| Space Designer | the Sampled and Synthesized tabs, the envelope buttons, the response list and Load Impulse Response, the envelope handles and figures, Quality, IR Offset, Reverse, the synthesized settings, the input meter, the faders and knobs, Output EQ. View sets 75, 100, 125 or 150 % |

**What the shell gained.** A face writes a bank through `Shell::plugin_bank`: one gesture is one undo step
and one step of the window's own Undo. What a window keeps of its own (view, selected tap, zoom, response
picture, a running Learn) is in `plugins/memory.rs`, by insert, so it outlasts the window. The session's
effect tap feeds a running Learn after each tick. `meters.rs` keeps the input levels. The kit has `Pad`, a
rectangle that reports presses, drags and releases in its own points, for the displays and the faders.

**Moved into `prowave-studio`**, which the egui windows now call: `fxp_delay_designer` (the plot and the tap
figures), `fxp_pedalboard`, `fxp_match_eq` (learning and the curves) and `space_designer_ui::editor`.

**Judgment calls.**

- Delay Designer keeps its time scale while a tap is dragged. The egui app rescales under the pointer, so a
  tap dragged right runs away.
- Its view buttons are in Logic's order. A tap's figures are typed after a double click (egui: one click).
- A double click on a Space Designer figure gives the parameter's default (egui gives the minimum).
- Space Designer's View sizes are entries of the header's View pop-up.
- Match EQ's side chain is in the header only. A running Learn belongs to the insert (egui: to the slot
  number, whatever the track). One Match EQ window gets the tap at a time.
- The routing marks and the note button of Space Designer do nothing, as in egui. Its cog signs are not
  drawn.

**A related fix.** In a window of the desktop, the chord editor and the floating Mixer's track name lost the
keyboard before they were drawn, so typing ran key commands. Both keep it now (`tests/global.rs`).

**Frame cost.** `cargo run --release -p prowave-gpui --example frames` (release without LTO, layout and
paint on the processor, 4 cores, other builds running, no graphics card). Demo song, 1470x920, playing,
median of one tick: 8.3 ms with no window; 9.4 ms with Delay Designer's, 11.3 ms with Pedalboard's, 9.1 ms
with Match EQ's, 10.0 ms with Space Designer's. There is no sound in the harness, so the Learn transform and a
moving meter are not in these figures.

**Tests.** `tests/delay_designer.rs`, `tests/pedalboard.rs`, `tests/match_eq.rs` and
`tests/space_designer.rs`. Scenes: `plugin-delay-designer`, `plugin-pedalboard`, `plugin-match-eq`,
`plugin-space-designer`, `plugin-space-filter`. The real program was tried under Xvfb with a null audio device
and a real pointer: taps dragged, added, removed and typed, a pedal knob, footswitch and Add Pedal, a Learn
of both sounds while playing, Space Designer's handles, faders and input meter. The egui app was compared on
the same project. Loading an impulse response was not tried there (tests answer the file dialog). Sizes and
colours were estimated from the figures of Apple's guide, not measured in Logic.

## What lot V11b built (the last effect faces)

Tape Delay, Chorus, Hornet Compressor, Vortex Pulse and Plumbline have faces under `shell/plugins/faces/`.
No effect is left with the Controls only. Each is drawn on the design grid of its egui window, at the same
scale, with the same knobs, graphs and gestures (drag, Shift for fine steps, double click for the default,
the wheel where egui has it, the automation dot and lock).

| Face | What it does |
|---|---|
| Tape Delay | the name, the line of the dry sound with a tap for each repeat, Time, Feedback, Tone, Ping-Pong, Mix |
| Chorus | the name, the two voices of the sweep, Speed, Depth, Blend (a figure shows on hover) |
| Hornet Compressor | the title row with the fold chevron (the window shrinks to it), the curve with its threshold, the segmented gain reduction meter, seven dials in three groups; Ratio steps, Stereo Link is flipped by a click or set by a drag |
| Vortex Pulse | the pedal: four knobs, the VCA selector (switch, arrows, names), the lamp, the footswitch (Bypass) |
| Plumbline | four groups of knobs, the pitch heard and made over the last seconds, the twelve keys (a click locks or unlocks a note and sets the scale to Custom) |

`stage.rs` has what design-grid faces share (the grid, shapes, a click area, the automation dot). `Face`
gained the strip's name, `meters.rs` keeps the pitch readings, and a window's memory holds the Hornet's fold
and Plumbline's history, which gets one reading each tick.

**Moved into `prowave-studio`**, which the egui windows now call: `tape_delay_ui`, `chorus_ui`, `hornet_ui`,
`vortex_ui` and `plumbline_ui` (layout tables, dial laws, repeats, sweep, history and graph, keyboard).

**Judgment calls.**

- The faces leave out their own title bar's close cross, Bypass and Reset: the window and its header have
  them (power, Setting: Reset Parameters). Plumbline's preset pop-up is the header's too, so its title bar is
  left out whole.
- Knobs are the kit's with each face's colours. The egui textures (brushing, facets, knurled rim) are not
  drawn, and the small capitals are not letter-spaced.
- Plumbline's curves now break where the sweep wraps round, in both apps; egui drew a line back across the
  graph.
- In Plumbline, ranges under 100 (Key, Scale, Vib Rate, Transpose, Output Gain) move a whole step per wheel
  notch or arrow key; egui's wheel does nothing on Transpose and Output Gain.
- Stereo Link acts past the kit's 6 point drag threshold, egui after about 25 points.

**Not done.** No new tests, and nothing was run (by decision, until the lots are assembled): the Hornet test
of `tests/plugins.rs` was updated for its face but not run. Scenes added: `plugin-tape-delay`,
`plugin-chorus`, `plugin-hornet`, `plugin-vortex`, `plugin-plumbline`; no pictures were made.

## What lot V12 built (the special tool windows)

`shell/special/`. Each is a floating window of the shell (`PanelKind::Tool`), and `follow_tools` does after
every tick what the egui window did each frame: it takes in the threads' results, asks for the files and opens
or drops the engine's meter tap, with the window open or not.

| In the egui app | In the GPUI shell |
|---|---|
| Lantern: ports, clocks, test note, All Notes Off, activity with Pause and Clear | there |
| Tidegauge: LUFS readings, range, peaks, level bar, goniometer, K-scales, correlation, Reset, Reset Peaks | there |
| Capstone: target and reference, finish, Match with progress and Cancel, readings, EQ curve, Save…, Add to Project… | there |
| Ripplegrid: step counts, pad banks, painting steps, wheel for velocity, Drum Machine button | there; one press and its drag are one Undo step |
| Show Spectrogram (a region's menu, and after Inkwave): axis, colours, range | there; the Range slider has no typed figure |
| Paint Image to Audio: preview, every option, Cancel, Paint, the new track | there; Length and the two frequencies are dragged or typed, the other figures are sliders |
| Mastering: target, Auto EQ, Analyze with progress and Cancel, report, Apply, Bypass mastering | there |
| Stem Splitter: the four stems, Split with progress and Cancel | there |
| Edit > Undo History… | there; no lot in the plan owned it |
| Help > Web Remote… | there; no lot in the plan owned it |
| Onyx Drum Vault (`shelf_ui`), Crest (Flex Editor) | built by lots V9 and V7 |
| Show Colors | built by lot V14 |

- **Moved into `prowave-studio`**, which the egui windows now call: Lantern's port list and lines,
  Tidegauge's tap and K-scale bands, Capstone's threads and file panels, Ripplegrid's painting, the
  Spectrogram's measurement and pixels, Inkwave's painting and figures, Mastering's render and Apply, and the
  Stem Splitter's split and placing.
- A track that Capstone, Inkwave or the Stem Splitter adds is one Undo step.

Not tried: the program itself and any test (the lots are tested once assembled). No GPUI tests or screenshot
scenes were written for these windows, so their sizes and layouts have not been looked at.

## What lot V1 built (the control bar and the Toolbar)

`shell/control_bar.rs` and `shell/control_bar/` (buttons, LCD, menus, reflow), `shell/toolbar_row.rs` and
`shell/tool_windows.rs`.

| In the egui app | In the GPUI shell |
|---|---|
| Library, Inspector, Quick Help, Toolbar buttons | there. The Library pane is not ported: the button says so |
| Smart Controls (Option-click: light or dark menus), Mixer, Editors | there |
| Rewind, Forward, Go to Beginning, Play, Record, Capture Recording, Cycle | there, and Stop (Logic's default bar has it) |
| Low Latency Mode, Tuner (dim), Count-in, Metronome | there, and Solo, which says "not available" as before |
| Master volume with the output meter | there; gone under about 1100 points, the Mixer's Stereo Out has it |
| List Editors, Note Pad, Loop and File Browser | there. The two browsers are not ported: their buttons say so |
| LCD: SMPTE and bar position, locators, tempo, signature, MIDI, CPU and HD, red while recording | there; tempo and the two signature figures drag, loads and signature have their hover texts |
| Right-click on the time: the synchronization menu | there |
| The LCD's chevron (does nothing) | opens Logic's display modes |
| Toolbar (View > Show Toolbar), with Undo and Redo dimmed | there, with icons; right-click: Customize Toolbar… |
| Customize Toolbar, Go to Position (`/`), Automation Quick Access, Quick Help | there, as floating windows |
| Tooltips of the buttons | there |

**Display modes** (the egui app has only the first): Custom, Beats & Project, Beats & Time, Beats, Time. The
choice is saved in `lcd.txt`.

**Reflow** (`control_bar/fit.rs`). The LCD drops MIDI, loads, locators and signature; then the gaps close;
then buttons move to a `>>` menu in a fixed order. At 1024 points the menu holds Go to Beginning, Capture
Recording, Tuner and Solo. The order is our choice: how Logic reflows its bar was not verified.

**Moved into `prowave-studio`**, which the egui app now calls: `control_bar` (pane buttons, Low Latency,
display modes), `sync_menu`, `quick_help`, Go to Position's jump, Quick Access's texts and actions, and the
Toolbar's saved choice.

**Measured and estimated.** Read from Apple's pictures (about one pixel a point): the bar's height of 59, the
capsules of 29, the transport buttons of 32, the LCD of 604 by 42 and its columns, the meter of 118 by 19,
the lit count-in purple. No public picture of Logic's Toolbar was found: its height of 44 and the icon over
a caption are estimates, as are the icons, the other lit colours and the large display modes.

**Judgment calls.**

- The Toolbar spans the window, as in Logic (egui: right of the inspector).
- Rewind and Forward use the shared key commands' code.
- Not there: the control bar's own customization dialog, Command-click Rewind and Forward for markers,
  Option-click Solo (Solo Lock), and the Giant displays. The egui app has none of them.
- On Linux, a window manager may take Alt-click, which is Option-click here.

New texts without a translation yet (they show in English): "Beats & Project", "Beats & Time", "Beats",
"Custom", "Inspector", "Toolbar", "Editors", "Note Pad", "Browsers" (names in the `>>` menu), "Master
volume", "Beats per bar", "Note value", "Display mode", "More controls" (screen reader names), and the
captions under the large figures.

**Frame cost.** A temporary example timed 300 playing ticks (release without LTO, layout and paint on the
processor, 4 cores, no graphics card), four alternating runs before and after. One track, no Mixer and no
inspector: 1.0 to 1.6 ms before, 1.2 to 1.3 ms after (the median of the medians rose by about 0.2 ms). Demo
song: 8.0 to 9.2 ms before, 8.4 to 8.9 ms after (about 0.4 ms more, within twice the spread of the runs).

**Tests.** `tests/control_bar.rs`, `tests/tool_windows.rs` and the tests in `control_bar/fit.rs`. Scenes:
`control-bar-lit`, `control-bar-beats`, `goto-position` and `customize-toolbar`. The real program was tried
under Xvfb with a null audio device and a real pointer: tooltips, play, a tempo drag, the synchronization and
display menus, the `>>` menu, Customize Toolbar and Go to Position in their own windows, recording. No window
manager ran, so the floating windows' title bars were not seen there.

## What lot V9 built (the browsers and the sound-file windows)

`shell/browse/` (Library, Loop Browser, All Files, dragging), `shell/media/` (Project Audio, Skimmer, Drum
Vault, Sound Library Manager), `shell/chooser.rs` and `shell/chartroom.rs`.

| In the egui app | In the GPUI shell |
|---|---|
| Library: the track's icon and name, Search Sounds, categories and patches, "No results", Revert, Delete, Save… with their questions, Search in Library | there; open when the program starts, as in egui |
| Loop Browser: Choose Folder…, All Instruments and All Genres, Search, Preview Volume, the folder, click to play, double-click to add, drag onto the lanes | there; the two menus are Logic's Instrument and Genre buttons, with ✕ to show everything |
| All Files: Back, Enclosing Folder, Home, Computer, Search, Sort by, Preview Volume, click, double-click, drag | there; a click on a column's name sorts too |
| Project Audio: its ten buttons, groups, files, their regions, the speaker, Command or Shift to select more, its key commands | there, as Logic's Audio File, Edit and View menus, with Show and Hide All Regions and the preview's level |
| Chartroom: typing, Up, Down, Return, Escape, a press outside, check marks and shortcuts | there |
| Project Chooser: New Project, Recent, Project Templates and the saved ones, double-click, Return, Escape, Open an existing project… | there |
| Skimmer: the three cleanings and their sliders, Clean Up | there; the cleaning is one Undo step |
| Onyx Drum Vault: Open Folder…, the kind chips, the sixteen pads, Load Kit, the sample list with lengths | there, in the window's standard title bar (egui draws its own with a logo) |
| Sound Library Manager: Show in File Manager, Delete… with its question, Install Drum Kit…, Rescan | there |
| Dragging onto the Live Loops grid | not there: the grid is not ported (V16) |

Loops and files are dragged with their name under the pointer; the lanes outline where they will land, and
Escape lets go.

**Moved into `prowave-studio`**, which the egui app now calls: the file and loop panes' clicks, lists and
texts; the Library's Save and Delete; Project Audio's file commands and their dialogs; Chartroom's ranking;
the Skimmer's start and finish; the Drum Vault's kit loading; the Sound Library's removal; the Chooser's
choice; and the check of a name that becomes a file name. Two things changed for the egui app too: a folder
listing leaves out what is not a regular file (a pipe named as a sound), and the remembered loop folder is
read up to 8 KiB only.

**Files are untrusted.** Folders are read on threads, the sizes and counts are the egui app's caps, and only
the rows in view are built. Nothing is written or removed without the button that says so. The Sound Library
Manager adds up its own folders' sizes on the interface's thread, as egui does.

**Measured and estimated.** Read from Apple's Logic Pro 11 user guide pictures: the rows of 20 (Library) and
22 (browsers), the search field of 22, and the colours of the panes, the selection, the loop tabs and the loop
squares. Estimated: the hover colour, the icons, the columns' widths, the browser's width of 300 and the
keyword buttons' layout. The Library's width of 290 is the egui app's (the guide's picture shows a wider one).
The Chooser and the Drum Vault keep the egui app's colours. Not there, and the egui app has none of them:
the Library's path bar and options menu, the Loop Browser's scale, signature, favourites, descriptors and
sound packs, and Project Audio's Info column and waveforms.

**Judgment calls.**

- With the Library or a browser open, the inspector stays while the Tracks area keeps 440 points.
- A loop's category is in its hover text, not on its row (egui: on a second line).
- Loading a kit from the Drum Vault opens the Drum Machine (lot V13).
- The Vault reads the samples' lengths, and Install Drum Kit unpacks, off the interface's thread.
- The Chartroom brings the main window forward, so that what is typed does not reach the song from a
  floating window.

New texts without a translation yet: "Show All Regions", "Hide All Regions", "Show Regions" (a screen reader
name) and "{} items".

**Frame cost** (`frames` example, release, layout and paint on the processor, 4 cores). The Loop Browser
costs the same with 100 loops and with 20 000: 10 to 12 ms for the whole window, idle or playing. A letter
typed in its search: median 12 ms with 100 loops, 24 ms (95th: 37 ms) with 20 000.

**Tests.** `tests/browsers.rs` and `tests/media.rs`. Scenes: `shell-library`, `shell-loops`, `shell-files`,
`project-audio`, `chartroom`, `project-chooser`, `drum-vault`, `skimmer` and `sound-library`. The program was
tried under Xvfb with a null audio device and a real pointer: a patch, a loop and a file dragged onto the
lanes, a double-click, Chartroom, the Chooser with the "save changes?" question. No window manager and no file
portal ran there, so the system's file dialogs and the floating windows' title bars were not tried, and
nothing was heard.

## What lot V6 built (the Score Editor)

`shell/score/` (the editor, its painting, the pointer and the bar's menus), `shell/print.rs` (Print and Page
Setup) and `shell/naming.rs` (the small window of the key commands that ask for a name or a number). The last
two are not the Score's alone: the renames and searches of other areas use the naming window too.

- **Where it shows.** The Score tab of the editor pane, View > Show Score Editor (N), and Window > Score Editor,
  which is a window of the desktop. The pane and the window have their own zoom and scroll and share the
  selected note.
- **One picture for both interfaces.** `prowave_studio::score::sheet::compose` makes a frame as a list of marks
  (lines, curves, ovals, texts) and what the pointer can hit; `egui` and GPUI paint that list. The layout, the
  signs, the pointer's gestures and printing moved into `prowave-studio` (`score::{view, systems, glyphs, signs,
  sheet, pointer}`, `score_pane::region`, `print_project`). The notation and engraving were there already.
- **Only what is in view** is laid on the sheet: lanes, systems, notes, stems, beams and chord names. A region's
  notation is worked out when it changes, not each frame.

| egui control | GPUI |
|---|---|
| Score tab, Piano Roll tab | there |
| View > Show Score Editor (N), the pane and its close button | there; the pane's top edge can be dragged |
| Window > Score Editor (floating) | there, a desktop window (egui: a window inside the app) |
| Key pop-up | there |
| Length pop-up of the selected note | there |
| Layout: Page View, Page Rulers, Instrument Names, Explode Polyphony, Explode Folders | there |
| Click to add or select a note (in the key, on the staff clicked), heard for a moment | there; the sound was not listened to |
| Right-click to delete a note or a sign | there |
| The selected note's duration bar, dragged | there; one drag is one Undo step |
| Delete or Backspace over the score | there; deletes the note, not the region |
| The Score Editor's key commands (arrows, transpose, nudge, lengths, staves, signs, layout, zoom) | there |
| Go to Page, Insert Score Text | there, in the naming window |
| Wheel, Command+wheel to zoom | there; Shift+wheel also scrolls sideways |
| Following the playhead | there |
| Linear and page view, page rulers, "Page 1 of 1" | there |
| Clefs, signatures, notes, rests, beams, ties, accidentals, fingering, chord names, signs | there, from the same marks |
| File > Print…, Save as PDF…, Page Setup… | there; sending to a printer was not tried |
| File > Export > Score as MusicXML… | was there before this lot |

**New in GPUI, not in egui:** the light paper of Logic, a zoom slider, scrollbars, tilted note heads, a brace
at each grand staff, the selected note head in blue, and notes that scroll under the key and time signature are
cut off there (egui draws them over the signatures).

**Neither app has** Logic's Score inspector, Part box, tool menus, symbol palette, multi-note selection,
dragging a note to another pitch or time, pinch to zoom, or the Score's own Edit, Functions and View menus.

**Frame cost.** `cargo run --release -p prowave-gpui --example frames` (release without LTO, layout and paint on
the processor, 4 cores, no graphics card), 1470x920, the whole window, 90 frames a case, one run.

| Score Editor with | Window drawn again: median (95th) | Playing, one tick: median (95th) |
|---|---|---|
| 5 000 notes over 250 bars | 3.1 ms (4.0) | 3.7 ms (4.7) |
| the same, page view | 3.9 ms (5.3) | 4.1 ms (5.6) |
| 5 000 notes over 64 bars | 4.8 ms (5.5) | 5.2 ms (7.4) |
| 200 notes over 64 bars | 2.4 ms (2.8) | 2.8 ms (3.8) |

**Measured and estimated.** Measured from the pictures of Apple's Logic Pro user guide: the paper (255, 255,
242), the ground around it (191, 191, 183), the staff lines (51, 51, 51), black ink and the playhead's light
green. Estimated: the chord names' colour, the selection blue, the duration bar's green, the rulers, the note
heads' shape and tilt, and the brace. The sizes of the staff and the spacing are the egui app's, not Logic's.

**Judgment calls.**

- The bar is Layout, Key, Length (Logic has its menus at the left); egui has Key, Length, Layout.
- A press on the duration bar's handle without a drag does nothing.
- The key commands act on the window's view while the window has the keys (egui: on the pane's).

**Tests.** `tests/score.rs` and `tests/print.rs`. Scenes: `score`, `score-pages`, `score-pane`, `score-window`,
`score-heavy`, `print` and `page-setup`. The program was tried under Xvfb with openbox, a null audio device and
a real pointer: a note selected, added and deleted, its length dragged and undone, the Layout menu, the wheel
and Command+wheel, the floating window with its keys, and playing.

## What lot V7 built (the Step Sequencer, audio and tempo editors)

`shell/steps/` (Step Sequencer and Drummer Editor), `shell/audio/` (Audio Track Editor, Flex Time, Flex Pitch
and the Flex Editor window), `shell/tempo/` (Smart Tempo), `shell/step_lanes.rs` (the Step Editor window) and
`shell/editors/` (what they share: the docked pane, the canvas and its pointer, and which editor has the keys).

- **Logic moved to `prowave-studio`** for both apps: the step grid's geometry and pointer, row edits, the
  Drummer's controls and lanes, the lane cells, the waveform's layout, hit test and gestures, the Flex settings
  and Flex Pitch figures, the pitch grid, the Smart Tempo picture and its actions. The egui files call them.
- **The Drummer Editor is in this lot.** The egui app has one (View > Show Session Player, and the pane of a
  Drummer region) and no other lot owned it.
- **Only what is in view** is painted: rows and steps of the grid, lanes and steps of the Step Editor, the
  waveform's columns, pitch notes and beat lines.

| egui control | GPUI |
|---|---|
| View > Show Step Sequencer, Show Session Player, Show Audio Editor, Show Flex Editor, Show Smart Tempo | there |
| Window > Step Sequencer, Step Editor, Smart Tempo, Audio Editor | there, desktop windows (egui: windows inside the app) |
| The pane of a Pattern or Drummer region in the Piano Roll, docked and floating | there |
| The editor tabs (only Piano Roll and Score can be clicked) | the same |
| Pane close button, the "select a region" messages and New Pattern or Drummer Region | there |
| Step Sequencer: Steps, Swing, Gate, Rate, Direction, Edit mode (all 12) | there; figures are dragged, they cannot be typed into (egui can) |
| Browser, Learn, Live Record, Mono, New Variation, Add Row, Convert to MIDI Region | there; Learn and Live Record were not tried with a MIDI device |
| Pattern Browser: factory patterns, My Patterns, My Templates, right-click Delete | there |
| Steps: click, drag to paint, right-click or right-drag to erase, velocity by height, the other edit modes | there |
| Shift-click selection, value lanes (subrows), loop, rate and direction of a row | there |
| Row names: drag for pitch (heard while held), right-click Delete Row, tooltip | there; the sound was not listened to |
| Playing step highlight, wheel to scroll the rows | there; the highlight is tested, not seen in the running app |
| Step Sequencer key commands, including Rename Row and Save Pattern | there |
| Drummer: the Loud and Soft, Simple and Complex pad, drummer and style pop-ups, New Variation | there |
| Drummer: Swing and Fills sliders, the six parts, Follow, Convert to MIDI Region, the lanes | there; the figure beside each slider is only a figure (in egui it can be dragged and typed into) |
| Audio: Track, Flex Time, Flex Pitch, Remove Flex Edits, Zoom | there |
| Track view: Gain, Reverse, Reset Trim, Edit Transients, the sensitivity − and + | there |
| Waveform: bar ruler, trim edges, selection, anchor, transient and Flex markers, resize cursor, scroll | there |
| Flex Time: mode, Loop Length, Loop Offset, Decay, Quantize (grids and Groove Track), Make Groove Template, Reset Markers | there; Groove Track was not tried with a groove track set |
| Flex Pitch: root, scale, strength, Correct Pitch to Scale, Keep Formants, Reset All Notes | there |
| Flex Pitch: a note's eight figures, Reset Note, drag, double click to snap, right-click to reset | there |
| Flex Editor window: the grid, drag, double click, right-click, the note count | there |
| Audio Track Editor key commands | there; not tried one by one |
| Smart Tempo: Region or Multitrack, Zoom, ×2, ÷2, the downbeat arrows | there |
| Smart Tempo: click to add, drag, right-click to delete, double click for the downbeat, scroll | there |
| Adapt Project Tempo, Region Follows Project Tempo, Analyse All Audio Regions, Analyse Selected Tracks | there |
| Step Editor: Add Lane (Note and the controllers), lane names, ×, click and drag to set, right-click to clear | there |

**Different from egui.**

- Bars wrap onto a second line when the window is narrow; egui cuts them off (at 1600 wide, egui's Add Row is
  under Convert to MIDI Region). New Variation keeps its room while hidden, so the grid does not move during a
  drag.
- The step grid has a scrollbar. Neither app scrolls it sideways.
- The waveform fills the pane (egui stops at 360 points).
- Row colours follow the drum piece, as in Logic's pictures; velocity shows as height (egui colours by velocity).
- The floating Step Sequencer has its own view (mode, Browser, scroll) and its keys act on it (egui: on the
  pane's). Learn and Live Record are shared by both.
- The lane names of the Step Editor line up with their lanes (in egui they drift).

**Fixed for both apps.** Flex notes found while no region was selected were thrown away, so the analysis started
again on every tick.

**Neither app has** Logic's inspectors for these editors, the Step Sequencer's Edit and Functions menus, or the
Audio File Editor's processing tools.

**Not in this lot.** View > Show Performers, which egui has and no lot in the plan owns; GPUI still says it is
not available.

**Frame cost.** `cargo run --release -p prowave-gpui --example frames -- editors` (release without LTO, layout
and paint on the processor, 4 cores, no graphics card), 1470x920, the whole window, 90 frames a case, one run.

| Editor with | Window drawn again: median (95th) | Playing, one tick: median (95th) |
|---|---|---|
| Step Sequencer: 16 rows of 64 steps, half with value lanes | 3.7 ms (4.4) | 3.9 ms (6.0) |
| Drummer Editor | 2.3 ms (3.2) | 2.7 ms (3.6) |
| Audio Track Editor: a 10-minute recording | 3.1 ms (3.6) | 3.5 ms (4.7) |
| the same zoomed to 400 points a second | 3.0 ms (3.7) | 2.7 ms (3.1) |
| Flex Pitch: 5 000 notes in 10 minutes | 4.0 ms (4.3) | 4.3 ms (4.6) |
| Smart Tempo: 1 200 beats in 10 minutes | 6.3 ms (6.6) | 6.5 ms (6.8) |
| Step Editor: 40 lanes over 256 bars | 4.6 ms (4.9) | 4.8 ms (5.5) |

**Measured and estimated.** Measured from the pictures of Apple's Logic Pro user guide: the grounds and the
kick, snare, hi-hat and tom colours of the Step Sequencer, the waveform and pitch grid of the Audio Track
Editor, the Smart Tempo picture, and the Step Editor's ground and bars. Estimated: the other row names' ground
and the colours of rows that are no drum piece. Taken from the egui app: the tempo curve, the figures in a step,
and all sizes (row height, step widths, lane height).

**Tests.** `tests/steps.rs` and `tests/audio.rs`, with the egui tests of these editors under their names where
they drive the interface; two more in `prowave-studio`. In `tests/piano.rs`,
`the_tabs_of_other_editors_say_they_are_not_here_yet` keeps its name and now checks that those tabs do nothing.
Scenes: `step-sequencer`, `step-sequencer-heavy`, `step-sequencer-window`, `drummer-editor`, `audio-editor`,
`flex-time`, `flex-pitch`, `flex-editor`, `smart-tempo` and `step-editor`. The program was tried under Xvfb with
openbox, a null audio device and a real pointer. The null device plays faster than real time, so nothing about
timing or sound was checked there.

## What lot V8 built (the List Editors, MIDI Transform, MIDI FX, Scripter, Performers)

`shell/lists.rs` and `shell/lists/` (the Event, Marker, Tempo and Signature tabs and their keys),
`shell/transform.rs`, `shell/midi_fx.rs` (with Scripter), `shell/sysex.rs` and `shell/performers.rs`. MIDI
Transform, MIDI FX and Add SysEx are windows of their own (desktop windows in the program, boxes in tests and
pictures).

- **Logic moved to `prowave-studio`** for both apps: the Event list's playhead row, catching scroll, value
  drag and + button; the Tempo and Signature lists' rows and cell texts; Performers; MIDI Transform's target,
  scope line and Apply, and its fields and operations (`transform_fields`); the MIDI FX settings and their
  choices (`midi_fx_fields`); Add SysEx's Insert. `prowave-document`'s `drummers::is_drummer` is public.
- **Added to the UI kit:** table columns that are dragged (`TableEvent::Drag`, `DragEnd`), a right-click event
  (`Menu`), a line across the table (`set_line`); `TextField::code()`; `DragValue::typed()`;
  `Button::fitted` (text cut with "…"). A multi-line field now measures its text in its own font (it used the
  window's).
- **Only what is in view** is painted: the four tables are virtual lists.

| egui control | GPUI |
|---|---|
| View > Show List Editors, its key, the control bar button; the four tabs | there |
| Event: the back button (always off), Edit, Functions and View menus, Catch Playhead `>T<` | there |
| Event: the eight type buttons | there |
| Event: +, the Notes title, SysEx…, the Quantize pop-up and Q | there |
| Event: columns L, ID, Position, Status, Ch, Num, Val, Length/Info; other regions' events in grey | there |
| Event: click, Shift and Command click, a drag on a value (every selected event follows), double-click to type | there |
| Event: Delete and Backspace, Command-A, C, X, V with the pointer over the rows | there |
| Event: the list's key commands (arrows, Shift-arrows, Shift-Home and End, Shift-D, Q, Alt-D, `\`, Shift-V) | there |
| Event: the playhead line, red while recording; the list pages along while playing | there |
| Marker: colour, position, name, length; the marker at the playhead selected; click to go there | there |
| Marker: double-click to rename, right-click Rename Marker and Delete Marker | there; Delete on the selected row also deletes (GPUI had this before) |
| Tempo and Signature: +, rows, drag a value, double-click a position or value, Delete | there |
| Tempo: the Step or Ramp button of every point but the last | there |
| Add SysEx: the hex field, both messages, Insert, Cancel | there |
| MIDI Transform (Edit menu, the Event list's Functions menu, their key commands): Presets, My Presets, the name field, Save Preset, × | there |
| Transform: the range of Pitch, Velocity, Length, Position, Channel; the five operations and their figures | there; laid out as Logic's (a column per field: Position, Channel, Pitch, Velocity, Length), not egui's rows |
| Transform: the scope line, Apply, the message for no MIDI region | there |
| Track > MIDI FX…, the strip's MIDI FX slot and its menus | there; the slot opens the window instead of saying it is not available |
| MIDI FX: the title with the track's name, the on box, ×, ↓, ↑, Add MIDI FX, settings off when bypassed | there; the window follows the selected track |
| MIDI FX: every list and figure of the nine effects, Major and Minor, New Variation, the note | there |
| Scripter: the code editor, the script's check, Start Over | there |
| Code editor: Tab, Shift-Tab, Escape, selection, clipboard, undo, wrapping, 20 000 characters | there; see below |
| Value boxes: drag, or click and type | there for Transform and MIDI FX |
| View > Show Performers: the rows, choosing one, New Drummer Region | there; choosing a singer selects the region and opens Aria (lot V13) |
| The collapse triangle of egui's windows | not there: the panel frame has none (no lot's windows do) |

**Scripter's editor** is the kit's multi-line `TextField` with `code()`. It has what egui's has: Tab types a
tab, Shift-Tab takes one level (a tab or four spaces) off the line, no automatic indent. The font is the
system's fixed-width one (Menlo, SF Mono, Consolas, DejaVu Sans Mono, Liberation Mono, Noto Sans Mono, Hack);
the program bundles none, so a system with none of these, and the headless pictures, show it in Inter. Neither
app has line numbers, highlighting or completion, which Logic's Script Editor has.

**Different from egui.**

- The Event list is in the interface's font, not a fixed-width one, with the parts of a position set apart.
- The list has a scrollbar.
- The script is checked when it changes, not on every frame.

**Neither app has** the Event list's arrangement level (the regions, behind the back button), the Marker
list's text area, key signatures in the Signature list, or the Script Editor's console.

**Frame cost.** `cargo run --release -p prowave-gpui --example frames -- lists` (release without LTO, layout
and paint on the processor, 4 cores, no graphics card), 1470x920, the whole window, 90 frames a case, one run.
The first two rows are controls, run with temporary cases that are not in the example. Measured before the
parts of a position were set apart (a few more elements per row) and not measured again.

| The window with | Window drawn again: median (95th) | Playing, one tick: median (95th) |
|---|---|---|
| no list, the 5 000 note song (control) | 8.5 ms (9.1) | 8.7 ms (9.5) |
| the Event list with 20 notes (control) | 11.0 ms (11.7) | 11.2 ms (12.1) |
| the Event list with 5 000 notes in the region | 13.0 ms (13.9) | 14.2 ms (15.6) |
| the Tempo list with 2 000 changes | 10.9 ms (11.8) | 11.1 ms (12.0) |

**Measured and estimated.** Looked at, from the pictures of Apple's Logic Pro user guide: the layout of the
Event list (tabs, menus, type buttons, header and columns) and of the MIDI Transform window, and the colours of
the list for the studio's choices. Taken from the egui app: column widths, row contents, steps per drag, the
texts and their order. Estimated: the sizes of the Transform and MIDI FX windows and their boxes, the code
editor's line height and its most lines (24) before it scrolls.

**Tests.** `tests/lists.rs` and `tests/midi_windows.rs`, with the egui tests of the Event list, the Transform
window, the MIDI FX window and Performers under their names where they drive the interface;
`tests/panes.rs` now reads the Tempo and Signature tables where it read the "not available" hint, and the Val
column at its new place. Kit: `tests/table_drag.rs`, `tests/code_field.rs`, and cases in `tests/table.rs` and
`tests/gestures.rs`. Scenes: `event-list`, `event-list-heavy`, `marker-list`, `tempo-list`, `signature-list`,
`midi-transform`, `midi-fx`, `sysex` and `performers`. The program was tried under Xvfb with openbox, a null
audio device and a real pointer. Nothing was listened to.

**Not run at the end.** On the user's instruction, tests and checks wait until all the lots are assembled.
`cargo test --workspace` passed (3277, 36 ignored) before two last small changes in the lists (a double click
on any cell of a marker renames it; the list keys are off while the Project Chooser covers the window). Those
two were only compiled. `cargo xtask shots --check` was stopped part way.

## What lot V14 built (Settings, Key Commands, track dialogs)

`shell/dialogs/`. Project Settings, Measure Recording Delay, Key Commands and the track windows are floating
windows of the shell (`PanelKind::Dialog`); New Tracks and Create Track Stack are sheets over the main window.

| In the egui app | In the GPUI shell |
|---|---|
| Project Settings: General, Synchronization, Metronome, Recording, Tuning, Audio, MIDI | there, every control; Synchronization's submenus are one pop-up each |
| Measure Recording Delay | there; a measurement was not tried (no device) |
| Key Commands: presets (choose, save, delete), Import…, Export…, Reset All, search, Learn, +, Clear, Reset, the question of a key in use, conflicts | there |
| New Tracks: the kinds, Details, number of tracks, Return and Escape | there; the kinds pop-up of lot S is gone |
| Create Track Stack: the two kinds, Details, Return and Escape | there; the pop-up of lot S is gone |
| Rename Track | typed in the header as before; a window when Configure Track Header hides the names |
| Assign Track Color, Assign Track Icon, Configure Track Header, View > Show Colors | there |

- **Moved into `prowave-studio`**, which the egui windows now call: the swatches and header parts
  (`track_dialogs`), `tinge::{current, give_color}`, the track families and Create of `new_track_dialog`, the
  stack's texts, the audio pop-ups' names (`project_settings`), the recording delay's texts, `sync_menu::Sub::current`
  and the Key Commands' presets and search (`keys::window`).
- **Typing a figure** takes a double click (egui: a click). A drag changes it, and the two sliders have their
  figure beside them.
- **Learning a key** takes the next key in any window of the program, before anything else sees it.

Not tried: the program itself and any test (the lots are tested once assembled), and macOS, where a Command key
that is also a system menu equivalent may not reach Learn. The Add SysEx window belongs to the Event List and is
not part of this lot.

## What lot V13 built (the instrument windows, the Plugin Manager, Musical Typing)

Every built-in instrument's window and the hosted instrument's view, Sampler, Quick Sampler (a track's and a
drum pad's), Drum Kit Designer, Drum Machine with its pad strip, Deepwater, Aria and Musical Typing are panels
of the kit (`crates/prowave-gpui/src/shell/instruments/`). The strip's and Inspector's instrument slot opens
them, the Drum Vault's Load Kit opens the Drum Machine, and files dropped while a window is open go into its
instrument. The Plugin Manager gains Sliders or Editor, Retry Failed Plug-ins and the three sections on the
scans.

**Shared logic** moved to `prowave-studio`, and the egui app calls it: which instrument windows are open (now
`instruments::State::windows`, not egui memory), the knob, drawbar and envelope figures (`synth_window::dials`),
the slider ranges (`instruments::sound_rows`), the Sampler's zone view and load buttons, the Quick Sampler's
handles, recording and slices, the Drum Machine's pads (`drum_kit::window`), the Deepwater dials, the plug-in
outputs, and dropped files.

**Judgment calls.**

- Musical Typing hears the letter a key prints, not its place: GPUI 0.3 tells no physical key. The platform
  lots put AZERTY and QWERTZ back in their places (below); egui used the place on every layout.
- A key held in Musical Typing comes up on its key-up, or when the window it was pressed in loses the
  keyboard.
- Add Samples… asks for several files with `rfd` directly, past the test's file dialog.
- A hosted instrument's automated slider shows the value at the playhead, also while stopped (egui: at the
  start of the song).
- Ripplegrid is a step tool, not an instrument: still "not available" (lot V12).

Nothing was run or listened to: on the user's instruction, tests and checks wait until all the lots are
assembled. `cargo check`, `cargo fmt` and `cargo xtask lines` pass.

## What lot V15 built (Bounce, exports, the questions, the updater)

`shell/file_menu/` draws what the File and Help menus open. The sheets are over the main window:
Bounce and Export Track, All Tracks, AAF, ADM BWF, Share, Bounce in Place (tracks and regions),
Consolidate, Delete Unused Files, Save as Template, Rename Project, the Alternatives questions,
Project Signature, and the progress of each job. The floating windows are Project Alternatives,
About, the Logic Pro import report and Update. The "save changes?", revert and recovery questions
were lot S's. Undo History and the Web Remote are lot V12's.

What these windows do is in `prowave-studio` (the copying of Consolidate in
`prowave-document`), so the egui app runs the same code and keeps only its drawing. The updater
moved there too; it reads the same releases.

The releases hold the egui app under the name `prowave`. A program under another name
(`prowave-gpui` today) checks only when asked, offers the download page and replaces nothing.
Built as `prowave`, it installs updates and checks at startup as the egui app does.

## What lot V16 built (Live Loops and the movie)

- **Live Loops** (`shell/live/`, View > Show Live Loops and the control bar's grid button): the grid is in the
  main window, left of the Tracks area, with a divider, as in Logic Pro. The egui app floats it; here it
  cannot be a panel, because nothing is dragged from one window of the desktop into another. It has the
  toolbar, the scene buttons, each track's name and stop button, the cells (painted on one canvas) with their
  menu, and the Remix FX pads with Latch.
- Loops and files from the browsers are dropped on a cell. So are audio files from the desktop, which the
  egui app imports to the Tracks area instead: several fill the next cells of the row.
- **The movie** (`shell/movie.rs`): the Video window (a `special::Tool`), the Movie pane (View > Show Movie),
  and File > Movie's Import Audio, Detect Cuts and Export. The Movie track was lot V2c's.
- In `prowave-studio`, for both apps: what a cell shows (`live/look.rs`), the pads' rule, the filmstrip's
  thread, the decoder's feed, the timecode and the export's dialog. A cell's file is now taken in by the
  session's tick (`live::add::poll`), not by the egui window.

Not done: nothing was run or tested, only compiled. A cell has no screen reader node (the scene and stop
buttons have one), and nothing marks the cell under a drag.

## What the platform lots built (P1 macOS, P2 Windows, P4 Linux and accessibility)

| What the egui app does | GPUI |
|---|---|
| Menus in the macOS menu bar, with About, Services, Hide, Hide Others, Show All, Quit, Minimize and Full Screen keys | there (`shell/system_bar.rs`). The keys are bound again when a key command changes, and taken off while Key Commands learns. The menus also run when a panel's window has the keyboard. About is an alert: GPUI has no About panel |
| Pop-up and context menus as `NSMenu`s (`muda`) | there, with their key commands (`prowave-ui-kit/src/menu/system.rs`). A menu with icons or colour patches is still drawn. `PROWAVE_DRAWN_MENUS` draws them all |
| Its own window buttons, drag, double-click and resize edges on Windows and Linux | there (`prowave-ui-kit/src/chrome.rs`): the menu bar ends in the buttons. Windows: hit testing by the system, so Snap Layouts work. Linux: only where the desktop leaves the decorations to the program; a panel window then gets a title bar too (GNOME on Wayland gave it none) |
| Starts maximized; app id `prowave-studio` or the Flatpak's; window icon; icon in `prowave.exe` | there (`platform/window.rs`, `build.rs`) |
| Relaunches on X11 when the window cannot be drawn under Wayland | there (`platform/relaunch.rs`). The other steps of `graphics.rs` have no counterpart: GPUI tries every adapter itself, software ones too, and ignores `WGPU_BACKEND` |
| `x11` feature; `--no-default-features` builds for Wayland alone | there |
| The macOS app check (`PROWAVE_MENU_REPORT`) | there; what reads AppKit moved to `prowave-studio::menu_report`. CI runs the script for both apps. No picture from inside the window |
| IME | nothing to add: GPUI's Windows backend turns the input method off unless a text field has the keyboard |
| Open without focus (`--screenshot` only) | **not ported**: the program has no `--screenshot` |

**Also fixed.** `gpui_platform_macos` was built without `font-kit`, which GPUI needs to draw any text on macOS.

**Musical Typing.** GPUI 0.3 gives no physical key (`Keystroke` has a name and a character, no code), but it
does give the layout's id. `shell/instruments/places.rs` maps the letters of AZERTY (French, Belgian, Apple's)
and QWERTZ (German, Swiss, central European) back to their places, and shows that layout's letters in the
window. Dvorak, BÉPO, Colemak and Neo still play by the letter. The layouts' ids and what each key prints on
Windows and macOS come from reading GPUI's sources, not from a keyboard.

**Accessibility.** GPUI exposes every text, and the kit's controls, menus, fields and tables have roles. The
Project Chooser's rows now have them too. **The shell's other clickable rows (about 190 click handlers) have
none**: a screen reader reads their text and cannot tell that it acts. Add `role` and `aria_label` in one pass
once the lots are assembled. No screen reader was tried.

**Also not done.**

- Behind a question or a file dialog, the window buttons the program draws are covered with the rest.
- The Window menu is registered with macOS only under its English name (GPUI looks for "Window").
- Nothing was run or tested. `cargo check` passes on Linux, and, with stand-ins for Apple's C and Metal
  compilers, type-checks for `aarch64-apple-darwin` and `x86_64-pc-windows-gnu`. Nothing for macOS or Windows
  was ever linked or run.

**To ship the GPUI program.** What lot Z was given to do, when the release still built the egui app.

- Name the binary `prowave` (`[[bin]]`, once the egui one is gone): the desktop file, `install.sh`, the
  `Info.plist`, the zip and package checks and the updater expect it.
- Give the crate the program's version: the packages read it from `crates/prowave-app/Cargo.toml`, the macOS
  bundle from `cargo pkgid -p prowave-app`, and the updater compares it.
- macOS: GPUI's shaders are built for macOS 12. `LSMinimumSystemVersion` and `MACOSX_DEPLOYMENT_TARGET` (11.0)
  must go up, and the runner needs Xcode's Metal compiler.
- Linux: `release.yml` and the `release-build` job need `libxkbcommon-x11-dev` and `libfontconfig1-dev`. The
  packages need a Vulkan loader or EGL. The Xvfb smoke tests set `WGPU_BACKEND=gl`, which GPUI ignores: give
  them Mesa's Vulkan driver.
- Windows: the runner needs the Windows SDK's `rc.exe` and `fxc.exe`.
- `cargo xtask bench`, `--bench`, `--layout-shots` and the CI `bench` job are the egui app's (lot Q2).
- The crash report (`human_panic`) is set up in the egui `main` only, and so is the updater's helper.
- About, the credits and the README still name egui, eframe and winit.

## What lot Q1 built (the 19 languages)

- The strings listed above as "for the i18n lot" or "without a translation yet", and others found by
  reading every literal of the GPUI code, go through `tr` and are in all 18 tables. A few were missing in
  the egui app too (the plug-in menu's categories, the Select Equal entries, Create … Region, Touch and Write).
- The GPUI views translated too little in places: the toolbar captions, the messages of an empty editor,
  the plug-in manager's columns, and screen reader names (the Inspector's fields read their internal ids).
- `prowave-ui-kit` knows no language. The shell gives it `set_translator`, which it uses for its own
  words, for column titles and for placeholders, at draw time, so they follow a change of language. Give
  `Column::new` and `placeholder` the English text.
- The completeness test (`prowave-app/src/i18n.rs`) now reads `prowave-gpui` and `prowave-ui-kit` too, and
  asks every language for every text any language has. It was not run.
- English on purpose, as in the egui app: plug-in names, their faces and parameter names; instrument,
  loop, patch and template names; MIDI message names; units, brands, CPU and HD.

Not done: the reasons inside error messages (the `Err` texts of `prowave-studio` and `prowave-document`)
are English in both apps. Nothing checks that a translation fits its place, or that the GPUI fonts have
every letter (the glyph test of `i18n.rs` asks egui's). No native speaker has read the new lines.

## What lot Z built (one program)

- `crates/prowave-app` (egui) and `crates/prowave-wasm` are deleted. `crates/prowave-gpui` took the name
  `prowave-app`, the binary name `prowave` and the app's version. The sections above that name `prowave-gpui`
  describe the work before this.
- The egui tests of shared behaviour moved to `prowave-studio` and `prowave-document`, with the completeness
  test of the translations. Tests of egui's own drawing and input went with it.
- `--bench` (`platform/bench.rs`, and `prowave-studio/src/bench.rs` for the DSP half), `--mix-bench` and the
  crash report are in the GPUI program. `--screenshot` and `--layout-shots` are not ported: the CI job no
  longer takes pictures on macOS and Windows.
- The browser build is gone: xtask's `web` and `wasm-check`, the CI job, the `wasm32` cfgs and `web-time`. The
  Web Remote stays ([`WEB-REMOTE.md`](WEB-REMOTE.md)). What the browser alone used and still compiles on the
  desktop is left for a later pass: `prowave_engine::memfs`, `Engine::pulled` and `DiskThread::inline`, and the
  bounce in slices (`bounce::Settings::in_frames`). Some tests use them.
- CI and the packages follow the list in "What lot P built". None of it has run.

Lot Z found three things the egui app had and the port did not: the warning past 1024 tracks, some hover
texts, and the interface shrinking in a narrow window. All three are back (next section).

## What the last pass did (run, test, restore)

The lots from V11b to Z had only been compiled. Running them found these faults, now fixed:

- **Keys with a resting pointer.** GPUI takes the pointer for gone once a key is pressed, until it moves.
  The Piano Roll, Score and Step editors asked its hover state, so with the pointer resting on one only the
  first key reached it. Their hover listeners now ignore the kind of the last input. A pinch on the roll was
  dropped the same way.
- Two tests mistranslated from egui (Zoom tool, Save), the Smart Tempo editor's hint without its
  translations, and the Live Loops grid sharing its selector with the button that opens it.

Restored:

- Past the engine's 1024 tracks, a warning stands after the menus, with its hover text.
- The interface shrinks to fit a window narrower than 1480 points (`shell/fit.rs`, `ui_scale::zoom_for`), in
  steps of 5 % and once the window has stopped changing size, as in egui. So the sizes in "What lot V1 built"
  and `layout.rs` are of the interface after that scale. Panel windows follow the main window's size. Tests
  and screenshots keep the size they are given.
- The hover texts of an automated parameter's dot, the Amp Designer's Mic slider, an inactive track
  alternative, the Automation editor's zoom buttons, the global tracks' add buttons, Show Global Tracks and
  the synth knobs.
- The egui tests of the drawing of the Hornet, Vortex Pulse, Plumbline and the control bar's layout
  (`tests/faces_drawn.rs`, `tests/control_bar.rs`).

Still without a test: Plumbline's pitch graph with a voice moving (a test cannot feed the meters).

Over its target: the Linux release program is 51.2 MB, and `cargo xtask bench` asks for under 50. The CI job
that runs it is macOS and Windows only; neither size was measured. `opt-level = "s"` for `prowave-app` alone
makes it bigger (54.6 MB). The other targets pass under Xvfb with a software renderer.

## What N3 did differently from the plan

- **More logic moved than "`ViewState`, commands and menu data".** Commands and the menus' `enabled` and
  `apply` call into each area's logic, so that logic had to move with them, along with what the plan lists for
  `prowave-studio`: engine sync, recorder, bounce, MIDI, the control interface. N5 has that much less to do.
- **A module with both halves** keeps its name in both crates: the logic is in `prowave-studio`, the drawing
  stays in `prowave-app`, which re-exports the studio module. A module with no drawing left moved out whole.
- **`ViewState`** is one struct (`view_state.rs`); each area's part of it is defined in that area's module, not
  in a file per area made for the purpose. `prowave-app` calls it `UiState`.
- **Pictures** the view state keeps between frames (textures) are held as `picture::Picture`, which the
  interface that made them reads back.
- **Windows.** A menu module names its window (`menu_features::WindowId`); the interface draws it.
- **`test-support`.** `cfg(test)` is not set in a library when its users' tests run, so `prowave-studio` has
  the feature `prowave-document` already has. It keeps tests out of the user's folder.

Left for later lots:

- N5: state kept in egui memory, and logic that only drawing code calls: editing such as
  `tracks_area::apply_ctx`, `mixer::{apply_insert, paste_strips}` and
  `inspector::{use_sampler, use_soundfont_file}`, and the flows that follow their own jobs from the window that
  shows them (bounce regions and tracks, the exports, consolidate, movie jobs).
- S: the command line's flags and the screenshot scenes, which drive the egui app.
- The browser build was not checked: it goes away with egui.

---

# Plan
  
  Unless stated otherwise, paths are under `crates/prowave-app/src/` and line counts are `wc -l`, tests included. Nothing was edited, built or run.
  
  ## 0. Decide before starting
  1. **Target Logic version.** I recommend Logic Pro 11 (as `AGENTS.md` says), with older versions used only to fill gaps. The spike theme was sampled from Logic Pro X, a lighter grey than the current app.
  2. **Reference images stay out of git**, because they are Apple artwork. Commit only measured sizes and colours.
  3. **Resizing.** `ui_scale.rs` zooms the whole UI below 1480 pt. Logic reflows panels instead. Replace the auto-zoom with reflow, and keep View > Bigger/Smaller.
  4. **Accepted losses**, unless someone wants to fund them:
     - OpenBSD/NetBSD builds (issue #79): `gpui_platform` only covers Linux and FreeBSD.
     - Screen reader support on web: none seen in `gpui_platform_web` `window.rs`.
  5. **Pixel-for-pixel limits.** SF Pro is only available on macOS. Elsewhere, bundle Inter (OFL). Icons are our own by design.
  
  ## 1. Inventory
  About 74k lines are in view-bearing files. 218 files (54k lines) never mention egui. About 1,460 tests exist.
  
  | Area (lines) | Surfaces and widgets | Files |
  |---|---|---|
  | Shell (5.0k) | Main layout, window chrome and resize edges, toolbar, Note Pad, Quick Help, Project Chooser, prompts | `main.rs` (2110; `App::ui` is around 1226-1610), `window_chrome`, `side_panes`, `start_screen`, `editor_pane`, `widgets`, `theme`, `ui_scale`, `customize_toolbar`, `tooltips`, `graphics` |
  | Menus (3.3k) | 9 menus, macOS system bar, native popups | `menus.rs` (1677), `menus/`, `native_menu` (483+397), `native_popup` (527), `menu_features` |
  | Control bar (2.2k) | Transport, LCD, meters, Go To, Quick Access, low latency | `transport.rs` (1208), `goto_position`, `quick_access` |
  | Tracks (13.8k) | Ruler, headers, regions, tools, global tracks (tempo, marker, signature, chord, arrangement, movie), automation, takes, track dialogs, Live Loops | `tracks_area.rs` (5296), `track_icons` (1021), `automation*.rs`, `*_track.rs`, `tracks_tools`, `new_track_dialog`, `stack_dialog`, `track_dialogs`, `live/window` |
  | Mixer (5.0k) | Strips, slots, fader, meter, pan, floating Mixer window, groups, Atmos panner | `mixer.rs` (3429), `mixer_window`, `group_editor`, `pan_puck`, `atmos/{panner,window}` |
  | Inspector (2.1k) | Region and track inspector, Smart Controls | `inspector.rs` (1421), `smart_controls`, `smart_mapping` |
  | Editors (11.6k) | Piano Roll, Score, Step Sequencer and lanes, Audio/Flex, Smart Tempo, Event/Tempo lists, Transform, MIDI FX and Scripter | `piano_roll.rs` (1852), `piano_*`, `score/`, `step_editor*`, `audio_editor*`, `smart_tempo_*`, `event_list`, `tempo_list`, `transform_ui`, `midi_fx_ui` |
  | Browsers (3.7k) | Library, Loop and File browsers, project audio, Chartroom (command search), Drum Vault, Skimmer | `library/`, `file_browser/`, `project_audio/window`, `chartroom`, `shelf_ui`, `skimmer_ui`, `sound_library` |
  | Effect windows (17.5k) | Plug-in frame, generic knobs and graphs, about 25 custom faces, Lantern, Tidegauge, Capstone, Crest and similar tools | `fx_ui.rs` (2561), `space_designer_ui` (1982), `plumbline_ui` (1350), `hornet_ui`, `vortex_ui`, `fxp_*`, `channel_eq_*`, `compressor_ui`, `chorus_ui`, `tape_delay_ui` |
  | Instruments (5.7k) | Synth views, Sampler, Quick Sampler, Drum Kit, Plugin Manager, Musical Typing, Aria | `synth_*`, `instruments/*_window`, `zone_ui`, `plugin_manager`, `musical_typing`, `aria_track` |
  | Dialogs (3.9k plus small ones) | Settings, bounce, export, page setup, Key Commands, updater, recovery and save prompts, Web Remote, undo history, About | `project_settings`, `bounce_dialog`, `keys/window`, `movie_view`, `updater.rs` (window from ~1209), `tidemark`, `export_*`, `consolidate`, `clean_up`, `signing`, `web_remote`, `web/page` |
  
  **Widget demand** (occurrences):
  
  | Widget | Count | Widget | Count |
  |---|---|---|---|
  | buttons | 234 | window sites (`Window`) | 71 |
  | selectable | 172 | combo boxes | 69 |
  | checkboxes | 82 | scroll areas | 48 |
  | drag values | 80 | grids | 38 |
  | hover texts | 77 | sliders | 38 |
  | context and menu buttons | 66 | text fields (4 multiline) | 34 |
  | painter lines in 71 files | 255 | modals | 20 |
  
  ### Non-UI code tangled with egui (what makes this hard)
  - **`App::ui` is the application's main loop** (`main.rs`). It does polling, engine sync, automation, group propagation, MIDI, recording, bounce, key dispatch and undo. `track_history` finds the end of a gesture from egui pointer events. GPUI has no per-frame call, so this must become `Session::tick`.
  - **`UiState`** (`main.rs:332`) is used by 218 files, including all key commands. Its parts are view types defined inside view files: `TracksView`, `MixerView`, `PianoView`, `Meters`, `Audition`, `Bottom`.
  - **`Color32` in the data model**: `model.rs`, `project_io.rs`, `import.rs`, `semaphore.rs` (1557 uses in 114 files overall).
  - **`egui::Context` used as a waker** by background jobs: `import.rs`, `flex_edit`, `smart_tempo`, `loops/*`, `audio_rec`, `hosted_plugins`, `web_remote` (431 uses in 159 files).
  - **State kept in egui memory** (`data_mut` 54, `get_temp` 32, `insert_temp` 44): mostly `marker_track`, `signature_track`, `hornet_ui`, `plumbline_ui` (pitch history), `channel_eq_ui`, and the "key command ran" flag in `keys/dispatch.rs`.
  - **Keys.** `keys/{command,keymap,defaults,layouts,dispatch}` use `egui::Key` and `Modifiers`. Users' `key-commands.json` stores egui key names, so the neutral key type must keep those names exactly.
  - **`menu_features::Feature.show`** has the type `fn(&egui::Context, …)`. This ties menu logic to window drawing.
  - **Editing logic inside view files**:
    - `tracks_area`: `apply_ctx`, delete, repeat, locators, normalize.
    - `mixer`: fader law, `apply_insert`, `paste_strips`.
    - `inspector`: `use_sampler`, `use_soundfont_file`.
    - `fx_ui`: parameter text formatting, also used by `web_remote/plugins.rs`.
  
  ## 2. Target architecture
  
  | Crate | Content | Depends on |
  |---|---|---|
  | `prowave-document` | model, `project_io`, import/export, region and note editing, undo, `Rgb`, i18n and locales, plug-in and asset registries | engine, project, format readers; no UI |
  | `prowave-studio` | `Session` (tick), `ViewState` (one file per area), commands, keymap, menu tables, enabled/apply, engine sync, recorder, bounce, MIDI, remote, semaphore, shot scenes, CLI flags | document; no UI |
  | `prowave-ui-kit` | theme and metrics, scale, controls, popups, text field, panel host, scroll and list, icons | gpui |
  | `prowave-ui` | one directory per area | studio, kit |
  | `prowave-gpui` (binary) | platform glue | ui |
  
  - **Coexistence: two binaries, not cargo features.** `prowave-app` (egui) keeps working on the same studio crate, and `prowave-gpui` grows beside it. At the end, delete the egui code, give the new binary the `prowave-app` name and binary `prowave`, so CI, `dist/` and xtask keep working.
  - **Line budget trap.** `xtask/line-budget.txt` is keyed by path, so a moved file over 550 lines counts as new and fails. `model.rs` (2416 counted), `project_io.rs` (3011) and `engine_sync.rs` (1665) must be split in the same lot that moves them.
  - **Status trap.** `xtask/src/status/menus.rs` reads the menu tables as text, now `crates/prowave-studio/src/menus.rs` and `menus/`.
  
  ### Platform rules
  | Topic | Approach |
  |---|---|
  | Scale | GPUI has no app-wide zoom. From day one, all sizes go through rem-based `dp()`, painters included. |
  | Keyboard | Keep our own dispatcher, fed by a root keystroke interceptor. Use GPUI actions only for menus (`RunCommand{id}`). |
  | Menus | macOS: `cx.set_menus`, replacing `muda` for the bar; keep `muda` for popups only if native NSMenu context menus are wanted. Elsewhere, draw them: Linux only stores menus, and web is a no-op. |
  | Windows and dialogs | One `PanelHost`: native window on desktop, in-window overlay on web (one window only) and in tests. |
  | Plug-in editors | Already separate windows in the plug-in process (`prowave-plugin-host/src/{mac,x11,win32}.rs`). Only focus and key behaviour need checking. |
  | File dialogs | Keep `rfd` and its `prowave_wasm` stand-in. GPUI's file prompts fail on web. |
  | Drag and drop | GPUI `ExternalPaths` on desktop. On web, write our own DOM listener. |
  | Fonts | Bundle Latin and Cyrillic. Use system fallback for CJK and Hindi. Web uses the browser canvas fallback. |
  | Text input | GPUI has no widget. Write one on `EntityInputHandler`, starting from `gpui-0.3.0/examples/input.rs`. Add no third-party widget library. |
  | Screenshot flags | `render_to_image` is `test-support` only, so `--screenshot` and `--layout-shots` need a dev feature or tool binary. |
  | Web Remote | Server and page are toolkit-free (`prowave-remote`, `web_remote/`). Only the desktop window and the tick move. |
  
  ### How screenshots work today
  - There are no golden tests.
  - `bench.rs` offers `--layout-shots` (1920×1080, 1470×920, 1280×800, 1024×700) and `--screenshot`.
  - `PROWAVE_SHOT_SCENE` scenes (`main.rs`, `screenshot_scenes.rs`) apply only under `--layout-shots`.
  - CI only uploads the pictures from macOS and Windows.
  - UI behaviour tests feed egui events (`ui_test.rs`, `read_response(id)`). About 400 tests sit in files that do this (upper bound).
  
  ## 3. Lots (one agent each)
  
  **Rules for parallel work**
  - Only the integrator edits `Cargo.toml`, `Cargo.lock`, `line-budget.txt`, the root view and `lib.rs`.
  - The skeleton lot creates every module stub, so view lots touch only their own directory, view-state file and goldens.
  - New strings go in a list for the i18n lot.
  - Lots merge into `port/gpui`, followed by one final PR.
  
  **Standard proofs**
  - **N (neutral lots):** `cargo xtask check`; egui layout shots before and after match within tolerance; `cargo tree` shows no egui or gpui in document or studio.
  - **V (view lots):**
    - The egui tests of that area, ported under the same names (`VisualTestContext` with `debug_selector`/`debug_bounds`).
    - A control checklist: every egui control of the area exists.
    - Headless goldens of its scenes at the 4 sizes.
    - Measured-geometry asserts against the Logic metrics table.
    - A side-by-side review against the egui shot and the Logic reference.
  
  | Lot | Content | After | Parallel | Proof |
  |---|---|---|---|---|
  | E0-E3 | Experiments (section 4) | - | yes | go/no-go note |
  | N1 | `Rgb`, `Waker`, neutral key types (touches ~114 files) | E | serial | N, plus a key-file compatibility test |
  | N2 | Create document crate, split big files | N1 | serial | N, plus project round-trips |
  | N3 | Create studio crate, `ViewState`, commands, menu data, `Feature.show` replaced by a window registry | N2 | serial | N, `keys/does.rs`, `xtask status` unchanged |
  | N4 | `Session::tick` and explicit gesture end for undo | N3 | serial | N, plus new tick and undo tests |
  | N5a-e | Per area (tracks, mixer, editors, fx, instruments and dialogs): move logic and egui-memory state out | N4 | 5 in parallel | N |
  | G1 | Skeleton, theme and metrics, `dp`, fonts, icons, headless harness, `cargo xtask shots` | E | with N lots | same golden byte-identical twice; runs on lavapipe in CI |
  | G2 | Button, toggle, knob, fader, meter, drag value, slot | G1 | G2-G5 | gesture tests and state gallery goldens |
  | G3 | Menu, context menu, combo, tooltip, menu bar | G1 | | keyboard navigation and clipping tests |
  | G4 | Text field, single and multiline, IME, clipboard | G1 | | marked-text and selection tests |
  | G5 | Panel host, scroll, virtual list, splitter, table | G1 | | resize and focus tests |
  | S | Shell: layout and reflow, key routing, tick driver, chrome, close and save, drop, CLI flags | N4, G2-G5 | serial | key table test through GPUI; resize goldens |
  | V1 | Control bar and toolbar | S, N5 | all V in parallel | V |
  | V2a, V2b, V2c | Tracks: ruler and headers; regions and tools; global tracks and automation (split the files first) | | | V |
  | V3 | Mixer | | | V |
  | V4 | Inspector and Smart Controls | | | V |
  | V5 | Piano Roll | | | V |
  | V6 | Score | | | V |
  | V7 | Step, Audio/Flex, Smart Tempo editors | | | V |
  | V8 | Lists, Transform, MIDI FX, Scripter | | | V |
  | V9 | Library, browsers, chooser, Chartroom | | | V |
  | V10 | Plug-in frame, generic controls and graphs | first of the fx lots | | V |
  | V11a, b, c | Custom effect faces in three batches | V10 | | V |
  | V12 | Special tool windows (Lantern, Shelf, Capstone, Crest and others) | V10 | | V |
  | V13 | Instrument windows, Plugin Manager, Musical Typing | | | V, including key-up tests |
  | V14 | Settings, Key Commands, track dialogs | | | V |
  | V15 | Bounce, export, prompts, updater, recovery | | | V |
  | V16 | Live Loops and movie | | | V |
  | P1 | macOS: menu bar, `muda` popups, icon, open-without-focus | V | P in parallel | port `.github/scripts/macos_app_check.sh`; Mac CI shots |
  | P2 | Windows: build, chrome, IME | V | | Windows CI and bench |
  | P3 | Web and Web Remote | V | | `xtask wasm-check` and `web`; Playwright on Chromium and Firefox repeating `docs/WEB.md` (drop, play, bounce, OPFS reload); remote tests |
  | P4 | Linux X11 and Wayland, accessibility | V | | Xvfb and Wayland smoke tests |
  | Q1 | 19 languages | V | | overflow and missing-glyph tests (replaces the one in `i18n.rs`) |
  | Q2 | Fidelity pass and performance | P | | full golden set, `cargo xtask bench` limits |
  | Z | Delete egui, `eframe`, `winit` and old tests; rename; update CI, xtask, `deny.toml`, docs | all | serial | `cargo tree` has no egui; all checks on 3 operating systems and web |
  
  ## 4. Risks and experiments
  
  ### Checked in the local 0.3.0 sources
  - Headless screenshots are supported: `HeadlessAppContext` plus `WgpuHeadlessRenderer`, which accepts software adapters.
  - `CosmicTextSystem::new_without_system_fonts` allows deterministic fonts.
  - IME hooks and AccessKit are present.
  - There is no text input widget.
  - Gradients are linear with two stops and there is no radial gradient, so glossy knobs need layered quads or our own SVG art.
  - `paint_svg` is a tinted mask, so colour art goes through `img`.
  - Images in the atlas (movie frames, spectrograms) must be released explicitly.
  - Goldens made on Linux (cosmic-text and wgpu) do not prove the macOS look (CoreText and Metal). Windows uses D3D11, so `graphics.rs` fallback logic no longer applies.
  
  ### Web, from docs.rs (`gpui_platform_web` 0.3.0 is not in the local registry)
  - One window only; no menus; file prompts return errors.
  - File drop is swallowed (`preventDefault` only).
  - IME is partial: the candidate window is not positioned.
  - WebGPU with WebGL2 fallback.
  - The default `multithreaded` feature must be off.
  - It enables `parking_lot/nightly`. I believe this only matters with wasm atomics, but that is unverified.
  - GPUI appends its own canvas to `body`, while `crates/prowave-wasm/web/index.html` provides `#prowave`.
  
  macOS and Windows backend behaviour was not checked: those sources are not local.
  
  ### Experiments, before committing
  - **E0 workspace (cheap, do first).** Add gpui beside eframe on Rust 1.100.1; local default is 1.97, so pin it in `rust-toolchain.toml`. Check resolution (wgpu 30 and 31, two accesskit versions), `cargo deny`, new clippy lints, build time and binary size against the 50 MB limit.
  - **E1 web (biggest kill risk).** A GPUI canvas and text field on stable `wasm32`, inside the current page plus AudioWorklet double instantiation. GPUI registers actions with `inventory`, so check that constructors run and the worklet still instantiates. Also check CJK and Hindi text, WebGL2 and our own file drop. If it fails, the choice is to keep egui for web or drop the single-UI goal.
  - **E2 pixels and speed.** A headless channel strip plus a 10k-note Piano Roll on lavapipe: determinism, simulated drag, `dp` scaling, frame time and memory. Compare one strip against a Logic reference.
  - **E3 desktop, on real macOS and Windows (CI at least).** Build (Metal shaders, `fxc`), 238 menu entries with check, disabled and accelerators without double-firing, non-US layouts (AZERTY, Cyrillic), Japanese IME, a second window, a plug-in editor focused over the app, and a `muda` popup from a GPUI window.
  
  ### Other risks
  - N1 to N4 are serial and touch most of the crate. Freeze UI work on `main` while they run.
  - A single PR of this size cannot really be reviewed. The per-lot proofs are the review.
  - Test porting is large. Do not delete an egui test until its GPUI twin passes.
  
  ### Critical Files for Implementation
  - crates/prowave-app/src/main.rs
  - crates/prowave-app/src/model.rs
  - crates/prowave-app/src/keys/dispatch.rs
  - crates/prowave-app/src/menu_features.rs
  - xtask/src/lines.rs
