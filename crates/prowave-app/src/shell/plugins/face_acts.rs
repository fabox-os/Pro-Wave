//! What a face changes beyond one parameter: the bank (taps, pedals, learnt curves), several
//! settings at once, the handles of Space Designer's display, its impulse response file and
//! Match EQ's learning. Each gesture is one undo step, and one step of the window's own Undo.

use std::path::Path;

use gpui::{Context, Window};
use prowave_document::fx_banks;
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_fx::match_eq;
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::fx_ui::{self, Edit as FxEdit};
use prowave_studio::fxp_match_eq::{press_learn, Learning};
use prowave_studio::space_designer_ui::{choose_ir_file, Handle, IR_EXTENSIONS};
use prowave_ui_kit::{Edit, NodeEdit};

use super::edit::{release_param, set_param};
use super::memory::follow_curve;
use crate::shell::Shell;

impl Shell {
    /// Replaces the bank of the window's effect, in one step.
    pub(crate) fn plugin_bank(
        &mut self,
        key: u32,
        bank: &[f32],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((shown, insert)) = self.plugin(key) else {
            return;
        };
        if fx_banks::of(insert.kind, insert.bank) == bank {
            return;
        }
        let edited = Insert {
            bank: Some(fx_banks::intern(bank)),
            ..insert
        };
        self.edit_insert(&shown, insert, edited, false);
        self.acted(window, cx);
    }

    /// The bank while a gesture moves something kept in it.
    fn bank_moved(&mut self, key: u32, change: impl FnOnce(&mut Vec<f32>)) {
        let Some((shown, insert)) = self.plugin(key) else {
            return;
        };
        let mut bank = fx_banks::of(insert.kind, insert.bank);
        let before = bank.clone();
        change(&mut bank);
        if bank != before {
            let bank = Some(fx_banks::intern(&bank));
            let edited = Insert { bank, ..insert };
            let p = &mut self.session.project;
            fx_ui::apply_effect(p, shown.strip, shown.slot, insert, edited, &[]);
        }
    }

    /// A gesture of a control of something kept in the bank; `change` puts the value there.
    pub(crate) fn plugin_bank_edit(
        &mut self,
        key: u32,
        gesture: Edit,
        change: impl FnOnce(&mut Vec<f32>, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match gesture {
            Edit::Begin => {
                self.driver.dragging = true;
                self.plugin_grabbed(key);
            }
            Edit::Change(value) => {
                self.bank_moved(key, |bank| change(bank, value));
                self.tick(window, cx);
            }
            Edit::End => {
                self.driver.dragging = false;
                self.plugin_released();
                self.acted(window, cx);
            }
        }
    }

    /// Moves several settings of a built-in effect in one step.
    pub(crate) fn plugin_set_many(
        &mut self,
        key: u32,
        values: &[(usize, f32)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((shown, insert)) = self.plugin(key) else {
            return;
        };
        let mut edited = insert;
        for &(param, value) in values {
            if let Some(info) = insert.kind.params().get(param) {
                edited.params[param] = value.clamp(info.min, info.max);
            }
        }
        self.edit_insert(&shown, insert, edited, true);
        self.acted(window, cx);
    }

    /// A handle of Space Designer's display, dragged over a response `seconds` long. It moves
    /// only the settings that are free to move.
    pub(crate) fn plugin_handle(
        &mut self,
        key: u32,
        handle: Handle,
        seconds: f32,
        edit: NodeEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match edit {
            NodeEdit::Begin => {
                self.driver.dragging = true;
                self.plugin_grabbed(key);
            }
            NodeEdit::Move { x, y } => {
                let Some((shown, insert)) = self.plugin(key) else {
                    return;
                };
                for (param, value) in handle.drag(&insert.params, seconds, (x, y)) {
                    let p = &self.session.project;
                    let stand_in = fx_ui::stand_in_track();
                    let track = p.tracks.get(shown.strip).unwrap_or(&stand_in);
                    let free = prowave_studio::fxp_common::Values {
                        insert,
                        track,
                        slot: shown.slot,
                        beat: p.position_beats,
                    }
                    .free(param);
                    let info = &insert.kind.params()[param];
                    if free {
                        let value = value.clamp(info.min, info.max);
                        set_param(&mut self.session, key, param, value);
                    }
                }
                self.tick(window, cx);
            }
            NodeEdit::End => {
                for &param in handle.params() {
                    release_param(&mut self.session, key, param);
                }
                self.driver.dragging = false;
                self.plugin_released();
                self.acted(window, cx);
            }
        }
    }

    /// Space Designer's Load Impulse Response File….
    pub(crate) fn plugin_load_ir(&mut self, key: u32, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking {
            return;
        }
        let spec = FileDialogSpec {
            picker: Picker::OpenFile,
            title: Some(tr("Load Impulse Response File…").to_string()),
            filters: vec![("Audio".to_string(), &IR_EXTENSIONS[..])],
            file_name: None,
        };
        self.asking = true;
        let answer = (self.pick_file.clone())(spec, window, cx);
        cx.spawn_in(window, async move |shell, cx| {
            let path = answer.await;
            // The window may be gone.
            let _ = shell.update_in(cx, |shell, window, cx| {
                shell.asking = false;
                if let Some(path) = path {
                    shell.load_ir(key, &path, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Plays the impulse response of the file at `path` in the window `key`.
    pub(crate) fn load_ir(
        &mut self,
        key: u32,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((shown, insert)) = self.plugin(key) else {
            return;
        };
        let mut edited = insert;
        let mut edits: Vec<FxEdit> = Vec::new();
        choose_ir_file(&mut edited, &mut edits, path);
        self.record_window(&shown, insert, edited);
        let p = &mut self.session.project;
        fx_ui::apply_effect(p, shown.strip, shown.slot, insert, edited, &edits);
        self.acted(window, cx);
    }

    /// Learn Reference and Learn Current.
    pub(crate) fn plugin_learn(
        &mut self,
        key: u32,
        what: Learning,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((shown, insert)) = self.plugin(key) else {
            return;
        };
        let mut bank = fx_banks::of(insert.kind, insert.bank);
        let before = bank.clone();
        let smoothing = insert.params[match_eq::idx::SMOOTHING];
        let rate = self.session.ui.fx_tap.rate();
        let learn = &mut self.plugins.memories.of_mut(insert.id).learn;
        press_learn(learn, what, &mut bank, smoothing, rate);
        if bank != before {
            self.plugin_bank(key, &bank, window, cx);
            follow_curve(&mut self.session, shown.strip, shown.slot);
        }
        self.tick(window, cx);
    }

    /// Match EQ's Clear: the curves of a new one, and no learning.
    pub(crate) fn plugin_clear_match(
        &mut self,
        key: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        self.plugins.memories.of_mut(insert.id).learn = None;
        let fresh = insert.kind.ext().map_or(Vec::new(), |k| k.default_bank());
        self.plugin_bank(key, &fresh, window, cx);
        self.tick(window, cx);
    }
}
