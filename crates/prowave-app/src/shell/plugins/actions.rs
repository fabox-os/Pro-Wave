//! What the buttons and menus of a plug-in window do, each one undo step.

use std::path::PathBuf;

use gpui::{Context, Pixels, Point, Window};
use prowave_document::hosted_plugins::{self, settings};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::Insert;
use prowave_document::recent_files;
use prowave_engine::FxKind;
use prowave_studio::fx_curves::Analyzer;
use prowave_studio::fx_ui::{self, Edit};
use prowave_studio::fxp_common::{choices, name_of, side_chain_param, value_text};
use prowave_studio::native_popup::Item;
use prowave_studio::plugin_history::{factory_preset, factory_presets, preset_of, Settings};
use prowave_studio::plugin_settings::Ask;
use prowave_studio::plugin_ui_prefs::PluginUiMode;
use prowave_studio::plugin_windows::{LinkMode, PluginWindow};
use prowave_ui_kit::{Anchoring, MenuSpec, Target};

use super::memory::{follow_curve, ZOOMS};
use super::{face, insert_of, view_of, View};
use crate::shell::{choices as menus, Shell};

/// What a button or a menu entry of the window `key` asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Bypass,
    /// The built-in effect's defaults.
    Reset,
    /// A factory preset.
    Preset(usize),
    Compare,
    Copy,
    Paste,
    Undo,
    Redo,
    /// The bus that feeds the side chain, 0 for none.
    Side(u16),
    /// Controls or Editor.
    View(PluginUiMode),
    Link(LinkMode),
    /// The Link button: between Off and Single.
    ToggleLink,
    /// A setting of a parameter, a whole gesture.
    Set(usize, f32),
    /// A hosted plug-in's parameters back to their defaults.
    ResetParameters,
    /// A saved setting of a hosted plug-in.
    Load(String),
    /// The setting before (-1) or after (1) the current one.
    Step(i8),
    /// Opens or closes the name field of Save As.
    SaveAs,
    Save(String),
    Delete,
    /// A fresh copy of a plug-in that stopped working.
    Reload,
    /// What the Channel EQ's analyzer shows.
    Analyzer(Analyzer),
    /// The size of Space Designer's window, in percent.
    Zoom(u32),
}

impl Shell {
    /// Uses `dir` for the saved settings of hosted plug-ins, in tests and scenes.
    pub fn set_plugin_config(&mut self, dir: PathBuf) {
        self.plugins.config = Some(dir);
    }

    pub(in crate::shell) fn plugin_config(&self) -> Option<PathBuf> {
        let dir = self.plugins.config.clone();
        dir.or_else(recent_files::config_dir)
    }

    /// The window `key` with its insert.
    pub(super) fn plugin(&self, key: u32) -> Option<(PluginWindow, Insert)> {
        let window = self.session.ui.mixer.plugin_windows.get(key)?.clone();
        let insert = insert_of(&self.session.project, window.strip, window.slot)?;
        Some((window, insert))
    }

    /// Carries out `act` in the window `key`, as one undo step.
    pub fn plugin_act(&mut self, key: u32, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some((shown, insert)) = self.plugin(key) else {
            return;
        };
        match act {
            Act::Bypass => {
                let bypass = !insert.bypass;
                self.edit_insert(&shown, insert, Insert { bypass, ..insert }, false);
            }
            Act::Reset => {
                let edited = Insert {
                    params: insert.kind.defaults(),
                    bank: None,
                    ..insert
                };
                self.edit_insert(&shown, insert, edited, false);
            }
            Act::Preset(index) => {
                let edited = factory_preset(insert, index);
                self.edit_insert(&shown, insert, edited, true);
            }
            Act::Compare | Act::Undo | Act::Redo | Act::Paste | Act::Copy => {
                self.history_act(&shown, insert, &act);
            }
            Act::Side(bus) if insert.hosted != 0 => {
                let fed = Insert {
                    side: bus,
                    ..insert
                };
                fx_ui::apply_plugin_window(
                    &mut self.session.project,
                    shown.strip,
                    shown.slot,
                    fed,
                    insert.bypass,
                    false,
                );
            }
            Act::Side(bus) => {
                if let Some(param) = side_chain_param(insert.kind) {
                    self.set_whole(&shown, insert, param, f32::from(bus));
                }
            }
            Act::View(mode) => {
                let windows = &mut self.session.ui.mixer.plugin_windows;
                if let Some(w) = windows.get_mut(key) {
                    w.view = Some(mode);
                    // Asked for again, the plug-in's own window is put up again.
                    fx_ui::forget_editor(&mut w.editor, None);
                }
            }
            Act::Link(mode) => self.session.ui.mixer.plugin_windows.link = mode,
            Act::ToggleLink => {
                let link = &mut self.session.ui.mixer.plugin_windows.link;
                *link = match link {
                    LinkMode::Off => LinkMode::Single,
                    LinkMode::Single | LinkMode::Multi => LinkMode::Off,
                };
            }
            Act::Set(param, value) if insert.hosted != 0 => self.set_hosted(key, param, value),
            Act::Set(param, value) => self.set_whole(&shown, insert, param, value),
            Act::ResetParameters => self.setting(insert, Ask::Reset),
            Act::Load(name) => self.setting(insert, Ask::Load(name)),
            Act::Step(way) => {
                let rows = &mut self.session.ui.mixer.plugin_settings;
                let row = rows.entry(insert.hosted).or_default();
                let (before, after) = row.neighbours();
                let to = if way < 0 { before } else { after };
                if let Some(name) = row.names.get(to).cloned() {
                    self.setting(insert, Ask::Load(name));
                }
            }
            Act::SaveAs => {
                let rows = &mut self.session.ui.mixer.plugin_settings;
                let row = rows.entry(insert.hosted).or_default();
                row.naming = match row.naming {
                    None => Some(row.current.clone().unwrap_or_default()),
                    Some(_) => None,
                };
            }
            Act::Save(name) => {
                if settings::file_name(&name).is_some() {
                    self.setting(insert, Ask::Save(name));
                }
            }
            Act::Delete => {
                let rows = &self.session.ui.mixer.plugin_settings;
                let current = rows.get(&insert.hosted).and_then(|r| r.current.clone());
                if let Some(name) = current {
                    self.setting(insert, Ask::Delete(name));
                }
            }
            Act::Analyzer(shows) => {
                let analyzers = &mut self.session.ui.mixer.eq_analyzers;
                analyzers.insert((shown.strip, shown.slot), shows);
            }
            Act::Zoom(zoom) => self.plugins.memories.of_mut(insert.id).zoom = zoom,
            Act::Reload => {
                fx_ui::apply_plugin_window(
                    &mut self.session.project,
                    shown.strip,
                    shown.slot,
                    insert,
                    insert.bypass,
                    true,
                );
            }
        }
        self.acted(window, cx);
    }

    /// A change of the window's effect, for its own Undo.
    pub(super) fn record_window(&mut self, shown: &PluginWindow, before: Insert, edited: Insert) {
        let windows = &mut self.session.ui.mixer.plugin_windows;
        if let Some(w) = windows.get_mut(shown.key) {
            w.history
                .record(Settings::of(&before), Settings::of(&edited));
        }
    }

    /// Replaces the settings of a built-in effect (or bypasses any) and remembers it for the
    /// window's Undo; `lanes` writes what changed to automation, as moving each knob would.
    pub(super) fn edit_insert(
        &mut self,
        shown: &PluginWindow,
        before: Insert,
        edited: Insert,
        lanes: bool,
    ) {
        let edits: Vec<Edit> = (0..before.kind.params().len())
            .filter(|&i| lanes && before.params[i] != edited.params[i])
            .map(|param| Edit {
                param,
                value: edited.params[param],
                ended: true,
            })
            .collect();
        if before.hosted == 0 {
            self.record_window(shown, before, edited);
        }
        fx_ui::apply_effect(
            &mut self.session.project,
            shown.strip,
            shown.slot,
            before,
            edited,
            &edits,
        );
        follow_curve(&mut self.session, shown.strip, shown.slot);
    }

    /// Moves one setting of a built-in effect in one go.
    fn set_whole(&mut self, shown: &PluginWindow, insert: Insert, param: usize, value: f32) {
        let mut edited = insert;
        let Some(info) = insert.kind.params().get(param) else {
            return;
        };
        edited.params[param] = value.clamp(info.min, info.max);
        self.edit_insert(shown, insert, edited, true);
    }

    /// Compare, Copy, Paste, Undo and Redo of the header.
    fn history_act(&mut self, shown: &PluginWindow, insert: Insert, act: &Act) {
        let current = Settings::of(&insert);
        let mixer = &mut self.session.ui.mixer;
        if *act == Act::Copy {
            mixer.plugin_clipboard = Some((insert.kind, current));
            return;
        }
        let clip = mixer.plugin_clipboard;
        let Some(w) = mixer.plugin_windows.get_mut(shown.key) else {
            return;
        };
        let to = match act {
            Act::Compare => Some(w.history.compare(current)),
            Act::Undo => w.history.undo(current),
            Act::Redo => w.history.redo(current),
            _ => {
                let to = clip.filter(|(kind, _)| *kind == insert.kind);
                if let Some((_, to)) = to {
                    w.history.record(current, to);
                }
                to.map(|(_, to)| to)
            }
        };
        let Some(to) = to else { return };
        let edited = to.on(insert);
        let edits: Vec<Edit> = (0..insert.kind.params().len())
            .filter(|&i| insert.params[i] != edited.params[i])
            .map(|param| Edit {
                param,
                value: edited.params[param],
                ended: true,
            })
            .collect();
        fx_ui::apply_effect(
            &mut self.session.project,
            shown.strip,
            shown.slot,
            insert,
            edited,
            &edits,
        );
        follow_curve(&mut self.session, shown.strip, shown.slot);
    }

    /// Uses the settings menu of a hosted plug-in.
    fn setting(&mut self, insert: Insert, ask: Ask) {
        let instance = hosted_plugins::instance(insert.hosted);
        let info = hosted_plugins::info(insert.hosted);
        let (Some(instance), Some(info), Some(config)) = (instance, info, self.plugin_config())
        else {
            return;
        };
        let folder = settings::folder(&config, &info);
        let rows = &mut self.session.ui.mixer.plugin_settings;
        let row = rows.entry(insert.hosted).or_default();
        row.carry_out(ask, &folder, &instance, &info);
        let now = 0.0;
        row.refresh(&folder, now);
    }

    /// The header's Settings pop-up: the factory presets of a built-in effect, or the saved
    /// settings of a hosted plug-in.
    pub(super) fn open_plugin_settings(
        &mut self,
        key: u32,
        under: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        let mut items: Vec<Item<Act>> = Vec::new();
        if insert.hosted != 0 {
            self.read_settings(insert, cx);
            let rows = &self.session.ui.mixer.plugin_settings;
            let row = rows.get(&insert.hosted).cloned().unwrap_or_default();
            items.push(Item::action(tr("Reset Parameters"), Act::ResetParameters));
            items.push(Item::Separator);
            for name in &row.names {
                let on = row.current.as_ref() == Some(name);
                items.push(Item::checked(name.clone(), on, Act::Load(name.clone())));
            }
        } else {
            items.push(Item::action(tr("Reset Parameters"), Act::Reset));
            let chosen = preset_of(&insert);
            let presets = factory_presets(insert.kind);
            if !presets.is_empty() {
                items.push(Item::Separator);
            }
            for (i, name) in presets.into_iter().enumerate() {
                items.push(Item::checked(name, chosen == Some(i), Act::Preset(i)));
            }
        }
        self.plugin_menu(key, items, Anchoring::Below(under), window, cx);
    }

    /// Reads the names of the saved settings, when the listing is old.
    pub(super) fn read_settings(&mut self, insert: Insert, cx: &mut Context<Self>) {
        let (Some(info), Some(config)) =
            (hosted_plugins::info(insert.hosted), self.plugin_config())
        else {
            return;
        };
        let now = self.seconds(cx);
        let rows = &mut self.session.ui.mixer.plugin_settings;
        let folder = settings::folder(&config, &info);
        rows.entry(insert.hosted).or_default().refresh(&folder, now);
    }

    /// The View pop-up: Controls, and the Editor where there is one.
    pub(super) fn open_plugin_view(
        &mut self,
        key: u32,
        under: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((shown, insert)) = self.plugin(key) else {
            return;
        };
        let preferred = self.session.ui.mixer.preferred_plugin_ui;
        let view = view_of(&insert, &shown, preferred);
        let editor = match insert.hosted {
            0 => face::face_of(&insert).is_some(),
            plugin => hosted_plugins::instance(plugin).is_some_and(|i| i.has_editor()),
        };
        let items = vec![
            Item::checked(
                tr("Controls"),
                view == View::Controls,
                Act::View(PluginUiMode::Sliders),
            ),
            Item::checked(
                tr("Editor"),
                view != View::Controls,
                Act::View(PluginUiMode::Editor),
            )
            .enabled(editor),
        ];
        let mut items = items;
        if insert.kind == FxKind::Reverb && insert.hosted == 0 && view == View::Face {
            let now = self.plugins.memories.of(insert.id).zoom;
            items.push(Item::Separator);
            for zoom in ZOOMS {
                let text = format!("{zoom} %");
                items.push(Item::checked(text, zoom == now, Act::Zoom(zoom)));
            }
        }
        self.plugin_menu(key, items, Anchoring::Below(under), window, cx);
    }

    /// The Link button's shortcut menu.
    pub(super) fn open_plugin_link(
        &mut self,
        key: u32,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = self.session.ui.mixer.plugin_windows.link;
        let items = LinkMode::ALL
            .iter()
            .map(|&mode| Item::checked(tr(mode.name()), mode == link, Act::Link(mode)))
            .collect();
        self.plugin_menu(key, items, Anchoring::At(at), window, cx);
    }

    /// The Side Chain pop-up: Off, then every bus.
    pub(super) fn open_plugin_side(
        &mut self,
        key: u32,
        under: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        let current = match side_chain_param(insert.kind) {
            _ if insert.hosted != 0 => insert.side,
            Some(param) => insert.params[param].round().max(0.0) as u16,
            None => 0,
        };
        let line = |n: u16| {
            let name = match n {
                0 => tr("Off").to_string(),
                n => trf("Bus {}", &[&n]),
            };
            Item::checked(name, n == current, Act::Side(n))
        };
        let mut items = vec![line(0)];
        items.extend(prowave_studio::mixer::bus_pages(line));
        self.plugin_menu(key, items, Anchoring::Below(under), window, cx);
    }

    /// The list of a parameter's choices, over its button.
    pub(super) fn open_plugin_choice(
        &mut self,
        key: u32,
        param: usize,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((shown, insert)) = self.plugin(key) else {
            return;
        };
        let Some(info) = insert.kind.params().get(param) else {
            return;
        };
        let names: Vec<String> = match choices(insert.kind, info) {
            Some(names) => names.iter().map(|n| name_of(n)).collect(),
            None => face::named_choices(insert.kind, info).unwrap_or_else(|| {
                (info.min as u32..=info.max as u32)
                    .map(|i| {
                        let v = i as f32;
                        value_text(insert.kind, info, v).unwrap_or_else(|| i.to_string())
                    })
                    .collect()
            }),
        };
        let Some(track) = self.stand_in_or_track(shown.strip) else {
            return;
        };
        let values = prowave_studio::fxp_common::Values {
            insert,
            track: &track,
            slot: shown.slot,
            beat: self.session.project.position_beats,
        };
        let current = (values.value(param) - info.min).round().max(0.0) as usize;
        let items: Vec<Item<Act>> = names
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                Item::checked(name, i == current, Act::Set(param, info.min + i as f32))
            })
            .collect();
        let menu = menus::studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, current));
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(act) = menu.action(id) {
                    shell.plugin_act(key, act, window, cx);
                }
            },
            window,
            cx,
        );
    }

    fn stand_in_or_track(
        &self,
        strip: usize,
    ) -> Option<std::borrow::Cow<'_, prowave_document::model::Track>> {
        use std::borrow::Cow;
        if strip == prowave_studio::mixer::MASTER_STRIP {
            Some(Cow::Owned(fx_ui::stand_in_track()))
        } else {
            self.session.project.tracks.get(strip).map(Cow::Borrowed)
        }
    }

    fn plugin_menu(
        &mut self,
        key: u32,
        items: Vec<Item<Act>>,
        anchoring: Anchoring,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = menus::studio_menu(items);
        let spec = MenuSpec::new(menu.entries.clone(), anchoring);
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(act) = menu.action(id) {
                    shell.plugin_act(key, act, window, cx);
                }
            },
            window,
            cx,
        );
    }
}
