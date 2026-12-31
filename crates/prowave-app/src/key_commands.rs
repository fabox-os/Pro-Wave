//! Local keyboard commands. Four view defaults can be replaced; all other built-ins stay unchanged.
//! Exact modified aliases are deliberately restricted to unused base keys: they cannot
//! shadow the application's legacy shortcuts (some of which accept extra modifiers).
use crate::{i18n::tr, menus, model::Project, UiState};
use egui::{Key, KeyboardShortcut, Modifiers};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::Path,
};

const FILE: &str = "key-commands.json";
const MAX_BYTES: u64 = 8192;
// Supported menu actions, not the entire aspirational menu catalog. Each goes through
// the existing enabled/apply implementation, so contextual availability is respected.
const ACTIONS: &[&str] = &[
    "New…",
    "Open…",
    "Save",
    "Save As…",
    "New from Template…",
    "Undo",
    "Redo",
    "Show Library",
    "Show Inspector",
    "Show List Editors",
    "Show Mixer",
    "Show Piano Roll",
    "Show Audio Editor",
    "Show Smart Controls",
    "Show Project Notes",
    "Show Media Browser",
    "Show Toolbar",
    "Show Quick Help",
    "Show Tempo Track",
    "Show Marker Track",
    "Show Signature Track",
    "Show Master Track",
    "Show Colors",
    "Scene Launcher",
    "Mastering",
    "Plugin Manager",
    "Audio Routing Matrix",
    "Chartroom",
    "Go to Beginning",
    "Go to End",
    "Go to Next Marker",
    "Go to Previous Marker",
    "Go to Left Locator",
    "Go to Right Locator",
    "Zoom to Fit",
    "Zoom In",
    "Zoom Out",
    "Bigger Interface",
    "Smaller Interface",
    "Actual Interface Size",
    "Create Marker",
    "Split at Playhead",
    "Join",
    "New Aux Track",
    "New VCA Track",
];
/// Only these defaults are global single-key view commands; none are native-menu
/// accelerators, editing shortcuts, transport, or Musical Typing controls.
const REBINDABLE: &[&str] = &[
    "Show Library",
    "Show Inspector",
    "Show List Editors",
    "Show Mixer",
];
// A,D,G,I,K,N,O,P,Q,R,S,X,Y,Z and num0 are reserved by existing app bindings,
// including non-exact contextual shortcuts. C/V/F/B/U are kept for editing; W/H/M
// for close/hide/minimize. All custom commands are additionally suspended in text fields
// and Musical Typing. Physical number keys avoid layout-specific Shift symbols.
const KEYS: &[(&str, Key)] = &[
    ("E", Key::E),
    ("J", Key::J),
    ("L", Key::L),
    ("T", Key::T),
    ("1", Key::Num1),
    ("2", Key::Num2),
    ("3", Key::Num3),
    ("4", Key::Num4),
    ("5", Key::Num5),
    ("6", Key::Num6),
    ("7", Key::Num7),
    ("8", Key::Num8),
    ("9", Key::Num9),
];
fn key_name(key: Key) -> Option<&'static str> {
    KEYS.iter().find(|(_, k)| *k == key).map(|(name, _)| *name)
}
fn key_for(name: &str) -> Option<Key> {
    KEYS.iter().find(|(n, _)| *n == name).map(|(_, key)| *key)
}
fn chord(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT, key)
}
fn exact_modifiers(m: Modifiers) -> bool {
    m.command
        && m.alt
        && m.shift
        && if cfg!(target_os = "macos") {
            m.mac_cmd && !m.ctrl
        } else {
            m.ctrl && !m.mac_cmd
        }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    action: String,
    key: String,
    #[serde(default)]
    replace_default: bool,
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bindings {
    bindings: Vec<Binding>,
}
impl Bindings {
    fn set(&mut self, action: &str, key: Key) -> Result<(), &'static str> {
        let name = key_name(key).ok_or("Key is reserved or already assigned")?;
        if !ACTIONS.contains(&action)
            || self
                .bindings
                .iter()
                .any(|b| b.key == name && b.action != action)
        {
            return Err("Key is reserved or already assigned");
        }
        let replace_default = self.replaces_default(action);
        self.clear(action);
        self.bindings.push(Binding {
            action: action.into(),
            key: name.into(),
            replace_default,
        });
        Ok(())
    }
    fn replaces_default(&self, action: &str) -> bool {
        REBINDABLE.contains(&action)
            && self
                .bindings
                .iter()
                .any(|b| b.action == action && b.replace_default)
    }
    fn set_replacement(&mut self, action: &str, replace: bool) -> Result<(), &'static str> {
        if !REBINDABLE.contains(&action) {
            return Err("Key is reserved or already assigned");
        }
        let b = self
            .bindings
            .iter_mut()
            .find(|b| b.action == action)
            .ok_or("Key is reserved or already assigned")?;
        b.replace_default = replace;
        Ok(())
    }
    fn clear(&mut self, action: &str) {
        self.bindings.retain(|b| b.action != action);
    }
    fn key(&self, action: &str) -> Option<Key> {
        self.bindings
            .iter()
            .find(|b| b.action == action)
            .and_then(|b| key_for(&b.key))
    }
    fn action(&self, key: Key) -> Option<&str> {
        let name = key_name(key)?;
        self.bindings
            .iter()
            .find(|b| b.key == name)
            .map(|b| b.action.as_str())
    }
    fn validate(self) -> Result<Self, &'static str> {
        if self.bindings.len() > KEYS.len() {
            return Err("Key is reserved or already assigned");
        }
        let mut clean = Self::default();
        for b in self.bindings {
            if clean.key(&b.action).is_some() {
                return Err("Key is reserved or already assigned");
            }
            clean.set(
                &b.action,
                key_for(&b.key).ok_or("Key is reserved or already assigned")?,
            )?;
            if b.replace_default {
                clean.set_replacement(&b.action, true)?;
            }
        }
        Ok(clean)
    }
}
fn load_from(dir: &Path) -> Result<Bindings, &'static str> {
    let file = match std::fs::File::open(dir.join(FILE)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Bindings::default()),
        Err(_) => return Err("Could not load key commands"),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not load key commands")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Could not load key commands");
    }
    serde_json::from_slice::<Bindings>(&bytes)
        .map_err(|_| "Could not load key commands")?
        .validate()
}
fn save_to(dir: &Path, bindings: &Bindings) -> Result<(), &'static str> {
    let save = || -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut temp, bindings)?;
        temp.write_all(b"\n")?;
        temp.as_file().sync_all()?;
        temp.persist(dir.join(FILE)).map_err(|e| e.error)?;
        Ok(())
    };
    save().map_err(|_| "Could not save key commands")
}
#[derive(Default)]
pub struct State {
    pub open: bool,
    query: String,
    category: Option<&'static str>,
    selected: Option<&'static str>,
    capturing: Option<&'static str>,
    bindings: Bindings,
    error: Option<&'static str>,
}
impl State {
    pub fn load() -> Self {
        let mut s = Self::default();
        if !cfg!(test) {
            if let Some(dir) = crate::recent_files::config_dir() {
                match load_from(&dir) {
                    Ok(b) => s.bindings = b,
                    Err(e) => s.error = Some(e),
                }
            }
        }
        s
    }
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.capturing = None;
        }
    }
    pub fn replaces_default(&self, action: &str) -> bool {
        self.bindings.replaces_default(action)
    }
    fn set_replacement(&mut self, action: &str, replace: bool) {
        let mut new = self.bindings.clone();
        match new.set_replacement(action, replace) {
            Ok(()) => self.commit(new),
            Err(e) => self.error = Some(e),
        }
    }
    pub fn custom_shortcut(&self, action: &str) -> Option<KeyboardShortcut> {
        self.bindings.key(action).map(chord)
    }
    fn commit(&mut self, new: Bindings) {
        if !cfg!(test) {
            let saved = crate::recent_files::config_dir()
                .ok_or("Could not save key commands")
                .and_then(|dir| save_to(&dir, &new));
            if let Err(e) = saved {
                self.error = Some(e);
                return;
            }
        }
        self.bindings = new;
        self.error = None;
    }
    fn assign(&mut self, action: &str, key: Key) {
        let mut new = self.bindings.clone();
        match new.set(action, key) {
            Ok(()) => self.commit(new),
            Err(e) => self.error = Some(e),
        }
    }
}
/// Resolve shifted number punctuation without masking a reserved logical letter.
fn event_key(key: &Key, physical_key: &Option<Key>) -> Key {
    if matches!(
        key,
        Key::Exclamationmark
            | Key::Questionmark
            | Key::Colon
            | Key::Quote
            | Key::OpenBracket
            | Key::CloseBracket
            | Key::OpenCurlyBracket
            | Key::CloseCurlyBracket
            | Key::Pipe
            | Key::Backslash
            | Key::Slash
            | Key::Comma
            | Key::Period
            | Key::Semicolon
            | Key::Backtick
    ) {
        physical_key
            .filter(|key| {
                matches!(
                    key,
                    Key::Num1
                        | Key::Num2
                        | Key::Num3
                        | Key::Num4
                        | Key::Num5
                        | Key::Num6
                        | Key::Num7
                        | Key::Num8
                        | Key::Num9
                )
            })
            .unwrap_or(*key)
    } else {
        *key
    }
}
/// Consume only exact, registered pressed events (including repeats, which never execute).
/// Text entry/Musical Typing and modal/busy project contexts are checked before this path.
fn pressed(ctx: &egui::Context, b: &Bindings) -> Option<String> {
    let mut found = None;
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if !exact_modifiers(*modifiers) {
                return true;
            }
            let key = event_key(key, physical_key);
            let Some(action) = b.action(key) else {
                return true;
            };
            if !repeat && found.is_none() {
                found = Some(action.to_owned());
            }
            false
        })
    });
    found
}
/// During explicit learning, consume the whole pressed-key frame, including invalid
/// chords, so a failed assignment cannot also trigger an old menu or transport command.
fn capture_events(ctx: &egui::Context, state: &mut State) {
    let Some(action) = state.capturing else {
        return;
    };
    let mut captured = None;
    ctx.input_mut(|input| {
        input.events.retain(|event| match event {
            egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } => {
                if !repeat && captured.is_none() {
                    captured = Some(if *key == Key::Escape {
                        None
                    } else if exact_modifiers(*modifiers) {
                        Some(Ok(event_key(key, physical_key)))
                    } else {
                        Some(Err("Key is reserved or already assigned"))
                    });
                }
                false
            }
            egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut => {
                false
            }
            _ => true,
        })
    });
    match captured {
        Some(None) => {
            state.capturing = None;
            state.error = None;
        }
        Some(Some(Ok(key))) => {
            let mut new = state.bindings.clone();
            match new.set(action, key) {
                Ok(()) => {
                    state.commit(new);
                    if state.error.is_none() {
                        state.capturing = None;
                    }
                }
                Err(e) => state.error = Some(e),
            }
        }
        Some(Some(Err(e))) => state.error = Some(e),
        None => {}
    }
}
/// True means an explicit capture occupied this frame; callers must not run legacy
/// bindings or the transport shortcut even if the capture has now completed.
pub fn handle_keys(ctx: &egui::Context, p: &mut Project, s: &mut UiState) -> bool {
    let busy = s.picker_busy
        || s.typing.open
        || s.chartroom.open
        || p.recording
        || s.rec.active()
        || s.audio_rec.active()
        || s.bouncing
        || s.vst3_snapshot_pending;
    if s.key_commands.capturing.is_some() {
        if busy || !s.key_commands.open || ctx.egui_wants_keyboard_input() {
            s.key_commands.capturing = None;
        } else {
            capture_events(ctx, &mut s.key_commands);
        }
        return true;
    }
    if busy || s.key_commands.open || s.chooser.is_some() || ctx.egui_wants_keyboard_input() {
        return false;
    }
    if let Some(action) = pressed(ctx, &s.key_commands.bindings) {
        if menus::enabled(&action, p, s) {
            menus::apply(&action, p, s);
        }
    }
    false
}
fn format(ctx: &egui::Context, s: Option<KeyboardShortcut>) -> String {
    s.map_or_else(|| tr("None").to_owned(), |k| ctx.format_shortcut(&k))
}
fn error_text(e: &str) -> &str {
    match e {
        "Key is reserved or already assigned" => tr("Key is reserved or already assigned"),
        "Could not load key commands" => tr("Could not load key commands"),
        "Could not save key commands" => tr("Could not save key commands"),
        _ => e,
    }
}
const KEY_ACCENT: egui::Color32 = egui::Color32::from_rgb(146, 171, 249);
const CAPTURE_ACCENT: egui::Color32 = egui::Color32::from_rgb(245, 180, 81);

/// The category is the actual containing menu, including its implemented submenu.
fn category(action: &str) -> Option<&'static str> {
    menus::MENUS.iter().find_map(|(menu, items)| {
        items
            .iter()
            .any(|&item| {
                item == action
                    || menus::submenu(item).is_some_and(|children| children.contains(&action))
            })
            .then_some(*menu)
    })
}
fn actions_matching(ctx: &egui::Context, s: &State) -> Vec<&'static str> {
    let query = s.query.trim().to_lowercase();
    ACTIONS
        .iter()
        .copied()
        .filter(|action| {
            if s.category.is_some() && s.category != category(action) {
                return false;
            }
            if query.is_empty() {
                return true;
            }
            let default = format(ctx, menus::shortcut(action));
            let custom = format(ctx, s.custom_shortcut(action));
            [tr(action), action, &default, &custom]
                .iter()
                .any(|text| text.to_lowercase().contains(&query))
                || category(action).is_some_and(|menu| {
                    tr(menu).to_lowercase().contains(&query) || menu.to_lowercase().contains(&query)
                })
                || (s.replaces_default(action) && tr("Replaced").to_lowercase().contains(&query))
        })
        .collect()
}

/// Keycaps display real formatted shortcuts, not placeholder key combinations.
fn keycap(ui: &mut egui::Ui, caption: &str, value: &str, assigned: bool, replaced: bool) {
    let color = if assigned {
        KEY_ACCENT
    } else {
        crate::studio_panel::MUTED
    };
    let edge = crate::painted_panel::mix(
        crate::studio_panel::EDGE,
        color,
        if assigned { 0.6 } else { 0.15 },
    );
    egui::Frame::new()
        .fill(crate::painted_panel::mix(
            crate::studio_panel::WELL,
            color,
            if assigned { 0.12 } else { 0.03 },
        ))
        .stroke(egui::Stroke::new(1., edge))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(caption)
                        .size(10.)
                        .color(crate::studio_panel::MUTED),
                );
                let mut key = egui::RichText::new(value)
                    .monospace()
                    .size(11.5)
                    .color(color);
                if replaced {
                    key = key.strikethrough();
                } else if assigned {
                    key = key.strong();
                }
                ui.label(key);
                if replaced {
                    ui.label(
                        egui::RichText::new(tr("Replaced"))
                            .size(10.)
                            .color(CAPTURE_ACCENT),
                    );
                }
            });
        });
}
fn caps(ui: &mut egui::Ui, ctx: &egui::Context, s: &State, action: &str) {
    ui.horizontal_wrapped(|ui| {
        keycap(
            ui,
            tr("Default"),
            &format(ctx, menus::shortcut(action)),
            false,
            s.replaces_default(action),
        );
        keycap(
            ui,
            tr("Custom"),
            &format(ctx, s.custom_shortcut(action)),
            s.custom_shortcut(action).is_some(),
            false,
        );
    });
}
fn editor_card(ui: &mut egui::Ui, ctx: &egui::Context, s: &mut State, can_capture: bool) {
    crate::studio_panel::card().show(ui, |ui| {
        let width = ui
            .available_width()
            .min((ctx.content_rect().width() - 110.).max(180.));
        ui.set_width(width);
        if let Some(action) = s.selected {
            ui.label(
                egui::RichText::new(category(action).map(tr).unwrap_or(tr("All")))
                    .size(11.)
                    .color(KEY_ACCENT),
            );
            ui.label(
                egui::RichText::new(tr(action))
                    .size(18.)
                    .strong()
                    .color(crate::studio_panel::TEXT),
            );
            caps(ui, ctx, s, action);
            ui.separator();
            let mut choice = None;
            ui.add_enabled_ui(s.capturing.is_none(), |ui| {
                ui.label(egui::RichText::new(tr("Custom")).strong());
                egui::ComboBox::from_id_salt("key-command-choice")
                    .width(ui.available_width().min(300.))
                    .truncate()
                    .selected_text(format(ctx, s.custom_shortcut(action)))
                    .show_ui(ui, |ui| {
                        for &(_, key) in KEYS {
                            let current = s.bindings.key(action) == Some(key);
                            let mut text = ctx.format_shortcut(&chord(key));
                            if let Some(owner) = s.bindings.action(key).filter(|o| *o != action) {
                                text.push_str(" · ");
                                text.push_str(tr(owner));
                            }
                            if ui.selectable_label(current, text).clicked() {
                                choice = Some(key);
                            }
                        }
                    });
                if ui
                    .add_enabled(
                        s.bindings.key(action).is_some(),
                        egui::Button::new(tr("Clear")),
                    )
                    .clicked()
                {
                    let mut new = s.bindings.clone();
                    new.clear(action);
                    s.commit(new);
                }
            });
            if let Some(key) = choice {
                s.assign(action, key);
                s.capturing = None;
            }
            if REBINDABLE.contains(&action) {
                let mut replace = s.replaces_default(action);
                if ui
                    .add_enabled(
                        s.bindings.key(action).is_some() && s.capturing.is_none(),
                        egui::Checkbox::new(&mut replace, tr("Replace default shortcut")),
                    )
                    .changed()
                {
                    s.set_replacement(action, replace);
                }
            }
            ui.add_space(4.);
            if s.capturing.is_some() {
                egui::Frame::new()
                    .fill(crate::painted_panel::mix(
                        crate::studio_panel::FACE,
                        CAPTURE_ACCENT,
                        0.12,
                    ))
                    .stroke(egui::Stroke::new(1.3, CAPTURE_ACCENT))
                    .corner_radius(7)
                    .inner_margin(egui::Margin::same(9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(egui::vec2(12., 12.), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 5., CAPTURE_ACCENT);
                            ui.label(
                                egui::RichText::new(tr("Record shortcut"))
                                    .strong()
                                    .color(CAPTURE_ACCENT),
                            );
                        });
                        ui.label(tr(
                            "Press Ctrl/Cmd+Alt+Shift and an available key, or Escape to cancel.",
                        ));
                        if ui.button(tr("Cancel")).clicked() {
                            s.capturing = None;
                            s.error = None;
                        }
                    });
            } else {
                let record = ui.add_enabled(
                    can_capture,
                    egui::Button::new(egui::RichText::new(tr("Record shortcut")).strong())
                        .fill(crate::painted_panel::mix(
                            crate::studio_panel::FACE,
                            KEY_ACCENT,
                            0.24,
                        ))
                        .stroke(egui::Stroke::new(1., KEY_ACCENT))
                        .min_size(egui::vec2(ui.available_width().min(width), 34.)),
                );
                #[cfg(test)]
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique("keys-test-record"), record.rect));
                if record.clicked() {
                    // Learning intentionally takes keyboard input; release any search field
                    // first. The next frame is consumed before global transport/shortcuts.
                    ctx.memory_mut(|m| {
                        if let Some(id) = m.focused() {
                            m.surrender_focus(id);
                        }
                    });
                    s.capturing = Some(action);
                    s.error = None;
                }
            }
        } else {
            ui.small(tr("No results"));
        }
        if let Some(e) = s.error {
            ui.colored_label(CAPTURE_ACCENT, error_text(e));
        }
    });
}
fn action_list(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    s: &mut State,
    matches: &[&'static str],
    height: f32,
) {
    crate::studio_panel::card().show(ui, |ui| {
        let width = ui
            .available_width()
            .min((ctx.content_rect().width() - 110.).max(180.));
        ui.set_width(width);
        egui::ScrollArea::vertical()
            .id_salt("key-command-categories")
            .max_width(width)
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (menu, _) in menus::MENUS {
                    let mut actions = matches
                        .iter()
                        .copied()
                        .filter(|action| category(action) == Some(menu))
                        .peekable();
                    if actions.peek().is_none() {
                        continue;
                    }
                    ui.add_space(3.);
                    ui.horizontal(|ui| {
                        let (strip, _) =
                            ui.allocate_exact_size(egui::vec2(3., 16.), egui::Sense::hover());
                        ui.painter().rect_filled(strip, 1, KEY_ACCENT);
                        ui.label(egui::RichText::new(tr(menu)).strong().color(KEY_ACCENT));
                    });
                    for action in actions {
                        let selected = s.selected == Some(action);
                        let fill = crate::painted_panel::mix(
                            crate::studio_panel::FACE,
                            KEY_ACCENT,
                            if selected { 0.13 } else { 0.015 },
                        );
                        egui::Frame::new()
                            .fill(fill)
                            .stroke(egui::Stroke::new(
                                1.,
                                if selected {
                                    KEY_ACCENT
                                } else {
                                    crate::studio_panel::EDGE
                                },
                            ))
                            .corner_radius(6)
                            .inner_margin(egui::Margin::same(5))
                            .show(ui, |ui| {
                                let response = ui.add_enabled(
                                    s.capturing.is_none(),
                                    egui::Button::selectable(
                                        selected,
                                        egui::RichText::new(tr(action)).strong(),
                                    )
                                    .min_size(egui::vec2(
                                        ui.available_width().min((width - 12.).max(100.)),
                                        24.,
                                    ))
                                    .wrap_mode(egui::TextWrapMode::Truncate),
                                );
                                #[cfg(test)]
                                ctx.data_mut(|d| {
                                    d.insert_temp(
                                        egui::Id::unique(("keys-test-row", action)),
                                        response.rect,
                                    )
                                });
                                if response.clicked() {
                                    s.selected = Some(action);
                                    s.error = None;
                                }
                                caps(ui, ctx, s, action);
                            });
                    }
                }
                if matches.is_empty() {
                    ui.label(tr("No results"));
                }
            });
    });
}
fn draw_studio(ui: &mut egui::Ui, ctx: &egui::Context, s: &mut State, can_capture: bool) {
    // The title-less floating scroll area can report a larger inner width than the
    // constrained window. Bound the editor itself on narrow displays so nested cards
    // and their whole-row buttons cannot negotiate an off-screen width.
    let content_limit = (ctx.content_rect().width() - 84.).max(228.);
    if ui.available_width() > content_limit {
        ui.set_width(content_limit);
    }
    crate::studio_panel::card().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(tr("Search")).strong());
            ui.add_enabled(
                s.capturing.is_none(),
                egui::TextEdit::singleline(&mut s.query)
                    .desired_width(ui.available_width().clamp(110., 260.)),
            );
            ui.add_enabled_ui(s.capturing.is_none(), |ui| {
                egui::ComboBox::from_id_salt("key-command-category")
                    .width(110.)
                    .selected_text(s.category.map_or(tr("All"), tr))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.category, None, tr("All"));
                        for (menu, _) in menus::MENUS {
                            if ACTIONS.iter().any(|a| category(a) == Some(menu)) {
                                ui.selectable_value(&mut s.category, Some(menu), tr(menu));
                            }
                        }
                    });
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(format!("{} {:02}", tr("Custom"), s.bindings.bindings.len()))
                    .monospace()
                    .color(KEY_ACCENT),
            );
            let replaced = s
                .bindings
                .bindings
                .iter()
                .filter(|b| b.replace_default)
                .count();
            ui.label(
                egui::RichText::new(format!("{} {:02}", tr("Replaced"), replaced))
                    .monospace()
                    .color(crate::studio_panel::MUTED),
            );
            if ui
                .add_enabled(
                    s.capturing.is_none() && (!s.bindings.bindings.is_empty() || s.error.is_some()),
                    egui::Button::new(tr("Reset")),
                )
                .clicked()
            {
                s.commit(Bindings::default());
            }
        });
    });
    let matches = actions_matching(ctx, s);
    if s.capturing.is_none() && s.selected.is_none_or(|action| !matches.contains(&action)) {
        s.selected = matches.first().copied();
    }
    if ui.available_width() >= 570. {
        let left = (ui.available_width() * 0.52).max(260.);
        let right = (ui.available_width() - left - ui.spacing().item_spacing.x).max(220.);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(left, 350.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    action_list(ui, ctx, s, &matches, 350.);
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(right, 350.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right);
                    editor_card(ui, ctx, s, can_capture);
                },
            );
        });
    } else {
        action_list(ui, ctx, s, &matches, 190.);
        editor_card(ui, ctx, s, can_capture);
    }
}
pub fn show(ctx: &egui::Context, s: &mut State, can_capture: bool) {
    if !s.open {
        return;
    }
    let mut open = s.open;
    let screen = ctx.content_rect();
    // egui's inner width plus the custom faceplate/frame margins must fit a small
    // viewport. Leave room for both side margins, not only the content width.
    let width = (screen.width() - 72.).clamp(236., 620.);
    let height = (screen.height() - 45.).clamp(220., 500.);
    let max_height = (screen.height() - 30.).max(220.);
    egui::Window::new(tr("Customize Key Commands…"))
        .title_bar(false)
        .collapsible(false)
        .movable(true)
        .id(egui::Id::unique("key_commands_window"))
        .open(&mut open)
        .frame(crate::studio_panel::frame(KEY_ACCENT))
        .default_width(width)
        .default_height(height)
        .min_width(width.min(330.))
        .max_width((screen.width() - 64.).max(236.))
        .max_height(max_height)
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, KEY_ACCENT);
            crate::studio_panel::window_header(
                ui,
                tr("Customize Key Commands…"),
                tr("Custom shortcuts can replace selected view defaults."),
                KEY_ACCENT,
            );
            let body_height = ui.available_height().clamp(90., max_height);
            egui::ScrollArea::vertical()
                .id_salt("key-command-body")
                .max_height(body_height)
                .auto_shrink([false, true])
                .show(ui, |ui| draw_studio(ui, ctx, s, can_capture));
        });
    s.open = open;
    if !open || !can_capture {
        s.capturing = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mods() -> Modifiers {
        Modifiers {
            alt: true,
            shift: true,
            command: true,
            ctrl: !cfg!(target_os = "macos"),
            mac_cmd: cfg!(target_os = "macos"),
        }
    }
    fn event(key: Key, modifiers: Modifiers, repeat: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat,
            modifiers,
        }
    }
    #[test]
    fn persisted_bindings_conflicts_and_reset_are_transactional() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Bindings::default();
        b.set("Show Mixer", Key::E).unwrap();
        b.set("Show Piano Roll", Key::J).unwrap();
        let before = b.clone();
        assert!(b.set("Show Inspector", Key::E).is_err());
        assert!(b.set("Show Inspector", Key::R).is_err());
        assert!(b.set("Not a menu command", Key::L).is_err());
        assert_eq!(b, before);
        save_to(dir.path(), &b).unwrap();
        assert_eq!(load_from(dir.path()).unwrap(), b);
        b.clear("Show Mixer");
        save_to(dir.path(), &b).unwrap();
        assert_eq!(load_from(dir.path()).unwrap(), b);
        save_to(dir.path(), &Bindings::default()).unwrap();
        assert!(load_from(dir.path()).unwrap().bindings.is_empty());
        std::fs::write(dir.path().join(FILE),r#"{"bindings":[{"action":"Show Mixer","key":"E"},{"action":"Show Inspector","key":"E"}]}"#).unwrap();
        assert!(load_from(dir.path()).is_err());
    }
    #[test]
    fn catalog_contains_actual_menu_actions_and_help_opens() {
        let mut p = Project::empty();
        let mut s = UiState::new();
        let labels: Vec<_> = menus::MENUS
            .iter()
            .flat_map(|(_, items)| {
                items.iter().flat_map(|&item| {
                    menus::submenu(item).map_or_else(|| vec![item], |children| children.to_vec())
                })
            })
            .collect();
        for action in ACTIONS {
            assert!(labels.contains(action), "missing menu action {action}");
        }
        assert!(menus::enabled("Customize Key Commands…", &p, &s));
        menus::apply("Customize Key Commands…", &mut p, &mut s);
        assert!(s.key_commands.open);
        menus::apply("Customize Key Commands…", &mut p, &mut s);
        assert!(!s.key_commands.open);
    }
    fn release(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: false,
            repeat: false,
            modifiers,
        }
    }
    #[test]
    fn actual_key_event_dispatch_uses_menu_action_and_blocks_contexts() {
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        let mut s = UiState::new();
        s.key_commands
            .bindings
            .set("Show Inspector", Key::E)
            .unwrap();
        let original = s.show_inspector;
        let mut send = |events: Vec<egui::Event>, s: &mut UiState| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    handle_keys(ui.ctx(), &mut p, s);
                },
            );
            frame.textures_delta.clear();
        };
        let tap = |key, modifiers| vec![event(key, modifiers, false), release(key, modifiers)];
        send(vec![event(Key::E, mods(), false)], &mut s);
        assert_ne!(s.show_inspector, original);
        let after = s.show_inspector;
        send(
            vec![event(Key::E, mods(), true), release(Key::E, mods())],
            &mut s,
        );
        assert_eq!(s.show_inspector, after);
        send(tap(Key::E, Modifiers::NONE), &mut s);
        assert_eq!(s.show_inspector, after);
        s.typing.open = true;
        send(tap(Key::E, mods()), &mut s);
        assert_eq!(s.show_inspector, after);
        s.typing.open = false;
        s.key_commands.open = true;
        send(tap(Key::E, mods()), &mut s);
        assert_eq!(s.show_inspector, after);
        s.key_commands.open = false;
        s.picker_busy = true;
        send(tap(Key::E, mods()), &mut s);
        assert_eq!(s.show_inspector, after);
        s.picker_busy = false;
        let mut text = String::new();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.text_edit_singleline(&mut text).request_focus()
        });
        frame.textures_delta.clear();
        assert!(ctx.egui_wants_keyboard_input());
        send(tap(Key::E, mods()), &mut s);
        assert_eq!(
            s.show_inspector, after,
            "focused text field must block aliases"
        );
        // Clear focus and prove a new deliberate tap reaches actual menu dispatch again.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        send(tap(Key::E, mods()), &mut s);
        assert_eq!(s.show_inspector, original);
        s.key_commands.bindings.clear("Show Inspector");
        send(tap(Key::E, mods()), &mut s);
        assert_eq!(s.show_inspector, original);
    }
    #[test]
    fn replacement_persists_legacy_profiles_load_and_clear_restores_default() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"bindings":[{"action":"Show Inspector","key":"E"}]}"#,
        )
        .unwrap();
        let mut b = load_from(dir.path()).unwrap();
        assert!(!b.replaces_default("Show Inspector"));
        b.set_replacement("Show Inspector", true).unwrap();
        b.set("Show Inspector", Key::J).unwrap();
        assert!(b.replaces_default("Show Inspector"));
        save_to(dir.path(), &b).unwrap();
        let mut loaded = load_from(dir.path()).unwrap();
        assert!(loaded.replaces_default("Show Inspector"));
        assert_eq!(loaded.key("Show Inspector"), Some(Key::J));
        loaded.set("Save", Key::E).unwrap();
        assert!(loaded.set_replacement("Save", true).is_err());
        loaded.clear("Show Inspector");
        assert!(!loaded.replaces_default("Show Inspector"));
        std::fs::write(
            dir.path().join(FILE),
            r#"{"bindings":[{"action":"Save","key":"E","replace_default":true}]}"#,
        )
        .unwrap();
        assert!(load_from(dir.path()).is_err());
    }

    #[test]
    fn actual_replacement_disables_old_default_and_clear_restores_dispatch() {
        let ctx = egui::Context::default();
        // macOS looks up the key symbols in the fonts, which the first frame loads.
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let mut p = Project::empty();
        let mut s = UiState::new();
        s.key_commands.assign("Show Inspector", Key::E);
        s.key_commands.set_replacement("Show Inspector", true);
        assert_eq!(
            menus::menu_key_hint(&ctx, "Show Inspector", Some(&s.key_commands)),
            Some(ctx.format_shortcut(&chord(Key::E)))
        );
        let original = s.show_inspector;
        let mut send = |key, modifiers, s: &mut UiState| {
            let events = vec![event(key, modifiers, false), release(key, modifiers)];
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    if !handle_keys(ui.ctx(), &mut p, s) {
                        menus::handle_keys(ui.ctx(), &mut p, s);
                    }
                },
            );
            frame.textures_delta.clear();
        };
        send(Key::I, Modifiers::NONE, &mut s);
        assert_eq!(s.show_inspector, original, "old default must be disabled");
        send(Key::E, mods(), &mut s);
        assert_ne!(s.show_inspector, original);
        let after = s.show_inspector;
        send(Key::I, Modifiers::NONE, &mut s);
        assert_eq!(s.show_inspector, after);
        let mut b = s.key_commands.bindings.clone();
        b.clear("Show Inspector");
        s.key_commands.commit(b);
        send(Key::I, Modifiers::NONE, &mut s);
        assert_eq!(
            s.show_inspector, original,
            "clear restores actual default dispatch"
        );
        send(Key::E, mods(), &mut s);
        assert_eq!(s.show_inspector, original);
    }

    #[test]
    fn capture_rejects_reserved_duplicate_and_unmodified_keys_without_dispatch_then_binds() {
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        let mut s = UiState::new();
        s.key_commands.assign("Show Mixer", Key::E);
        s.key_commands.open = true;
        s.key_commands.capturing = Some("Show Inspector");
        let original = s.show_inspector;
        let mut send = |key, modifiers, s: &mut UiState| {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    events: vec![event(key, modifiers, false), release(key, modifiers)],
                    ..Default::default()
                },
                |ui| {
                    let captured = handle_keys(ui.ctx(), &mut p, s);
                    assert!(captured, "capture mode owns the input frame");
                    // Even if a caller accidentally runs the old dispatch, consumed keys cannot apply.
                    menus::handle_keys(ui.ctx(), &mut p, s);
                },
            );
            frame.textures_delta.clear();
        };
        for (key, m) in [
            (Key::I, Modifiers::NONE),
            (Key::R, mods()),
            (Key::E, mods()),
        ] {
            send(key, m, &mut s);
            assert_eq!(s.key_commands.capturing, Some("Show Inspector"));
            assert!(s.key_commands.error.is_some());
            assert_eq!(s.show_inspector, original);
            assert_eq!(s.key_commands.bindings.key("Show Inspector"), None);
        }
        send(Key::J, mods(), &mut s);
        assert_eq!(s.key_commands.capturing, None);
        assert_eq!(s.key_commands.bindings.key("Show Inspector"), Some(Key::J));
        assert_eq!(s.show_inspector, original);
        s.key_commands.capturing = Some("Show Inspector");
        send(Key::Escape, Modifiers::NONE, &mut s);
        assert!(s.key_commands.capturing.is_none());
        assert_eq!(s.key_commands.bindings.key("Show Inspector"), Some(Key::J));
        s.key_commands.capturing = Some("Show Inspector");
        s.typing.open = true;
        send(Key::L, mods(), &mut s);
        assert!(s.key_commands.capturing.is_none());
        assert_eq!(s.key_commands.bindings.key("Show Inspector"), Some(Key::J));
    }
    #[test]
    fn designed_key_commands_category_row_records_actual_binding_and_compact_layout() {
        let mut p = Project::empty();
        let mut s = UiState::new();
        s.key_commands.open = true;
        s.key_commands.category = category("Show Inspector");
        s.key_commands.query = "Show".into();
        s.key_commands.selected = Some("Show Library");
        let mut h = crate::ui_test::Harness::new(1050., 790.);
        let draw = |ui: &mut egui::Ui, p: &mut Project, s: &mut UiState| {
            handle_keys(ui.ctx(), p, s);
            show(ui.ctx(), &mut s.key_commands, true);
        };
        h.settle(|ui| draw(ui, &mut p, &mut s));
        let row = h.ctx.data(|d| {
            d.get_temp::<egui::Rect>(egui::Id::unique(("keys-test-row", "Show Inspector")))
                .unwrap()
        });
        h.click(row.center(), |ui| draw(ui, &mut p, &mut s));
        assert_eq!(
            s.key_commands.selected,
            Some("Show Inspector"),
            "clicked {row:?}; now {:?}",
            h.ctx
                .data(|d| d
                    .get_temp::<egui::Rect>(egui::Id::unique(("keys-test-row", "Show Inspector"))))
        );
        h.settle(|ui| draw(ui, &mut p, &mut s));
        let record = h.ctx.data(|d| {
            d.get_temp::<egui::Rect>(egui::Id::unique("keys-test-record"))
                .unwrap()
        });
        h.click(record.center(), |ui| draw(ui, &mut p, &mut s));
        assert_eq!(s.key_commands.capturing, Some("Show Inspector"));
        h.frame(
            vec![event(Key::E, mods(), false), release(Key::E, mods())],
            |ui| draw(ui, &mut p, &mut s),
        );
        assert_eq!(s.key_commands.bindings.key("Show Inspector"), Some(Key::E));
        assert!(s.key_commands.capturing.is_none());
        s.key_commands.query = "Inspector".into();
        let mut compact = crate::ui_test::Harness::new(430., 620.);
        compact.settle(|ui| draw(ui, &mut p, &mut s));
        let row = compact.ctx.data(|d| {
            d.get_temp::<egui::Rect>(egui::Id::unique(("keys-test-row", "Show Inspector")))
                .unwrap()
        });
        let record = compact.ctx.data(|d| {
            d.get_temp::<egui::Rect>(egui::Id::unique("keys-test-record"))
                .unwrap()
        });
        assert!(
            record.top() > row.bottom(),
            "compact detail stacks below actual action rows"
        );
        assert!(
            row.left() >= 0.
                && row.right() <= 430.
                && record.left() >= 0.
                && record.right() <= 430.,
            "compact controls remain on screen: {row:?}, {record:?}"
        );
        assert_eq!(
            actions_matching(&compact.ctx, &s.key_commands),
            vec!["Show Inspector"]
        );
    }
}
