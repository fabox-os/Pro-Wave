//! A drag in a plug-in window: a knob, a slider, a value box or a node of a graph. It moves the
//! setting as the egui app's windows do, automation included, and is one undo step.

use gpui::{Context, Window};
use prowave_document::hosted_plugins;
use prowave_document::instrument_automation::Lanes;
use prowave_fx::channel_eq::{index, FREQ, GAIN};
use prowave_studio::automation;
use prowave_studio::fx_curves::{band_has_gain, CHANNEL_EQ_DB};
use prowave_studio::fx_ui::{self, Edit};
use prowave_studio::fxp_common::Values;
use prowave_studio::mixer::MASTER_STRIP;
use prowave_studio::plugin_history::Settings;
use prowave_studio::session::Session;
use prowave_ui_kit::NodeEdit;

use super::insert_of;
use super::memory::follow_curve;
use crate::shell::Shell;

/// Moves parameter `param` of the effect of the window `key` to `value`, during a gesture or,
/// with `ended`, as its end.
fn apply(session: &mut Session, key: u32, param: usize, value: Option<f32>, ended: bool) {
    let Some(shown) = session.ui.mixer.plugin_windows.get(key) else {
        return;
    };
    let (strip, slot) = (shown.strip, shown.slot);
    let p = &mut session.project;
    let Some(insert) = insert_of(p, strip, slot) else {
        return;
    };
    let beat = p.position_beats;
    if insert.hosted == 0 {
        let Some(value) = value.or_else(|| {
            // Let go: the value it came to.
            let track = match strip {
                MASTER_STRIP => None,
                _ => p.tracks.get(strip),
            };
            let kept = insert.params.get(param).copied();
            track.map_or(kept, |track| {
                Some(
                    Values {
                        insert,
                        track,
                        slot,
                        beat,
                    }
                    .value(param),
                )
            })
        }) else {
            return;
        };
        let edit = [Edit {
            param,
            value,
            ended,
        }];
        fx_ui::apply_effect(p, strip, slot, insert, insert, &edit);
        // Smoothing moves Match EQ's curve.
        follow_curve(session, strip, slot);
        return;
    }
    let Some(instance) = hosted_plugins::instance(insert.hosted) else {
        return;
    };
    let lanes = match strip {
        MASTER_STRIP => Lanes::None,
        _ => p
            .tracks
            .get(strip)
            .map_or(Lanes::None, |t| Lanes::Effect(t, slot)),
    };
    let lane = lanes
        .of(param)
        .map(|(t, target)| automation::shown_value(t, target, beat));
    match lane {
        Some(shown_value) => {
            let edit = [Edit {
                param,
                value: value.unwrap_or(shown_value),
                ended,
            }];
            fx_ui::apply_hosted_edits(p, strip, slot, &edit);
        }
        None => {
            if let Some(value) = value {
                instance.set_param(param, value);
            }
        }
    }
}

pub(crate) fn set_param(session: &mut Session, key: u32, param: usize, value: f32) {
    apply(session, key, param, Some(value), false);
}

/// The control was let go: automation stops writing.
pub(crate) fn release_param(session: &mut Session, key: u32, param: usize) {
    apply(session, key, param, None, true);
}

impl Shell {
    /// A gesture starts in the window `key`: its Undo goes back to what is there now.
    pub(crate) fn plugin_grabbed(&mut self, key: u32) {
        self.focus_plugin(key);
        let settings = self.plugin(key).map(|(_, i)| Settings::of(&i));
        self.plugins.before = settings.map(|s| (key, s));
    }

    /// The gesture in the window is over.
    pub(crate) fn plugin_released(&mut self) {
        let Some((key, before)) = self.plugins.before.take() else {
            return;
        };
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        if insert.hosted == 0 {
            let windows = &mut self.session.ui.mixer.plugin_windows;
            if let Some(w) = windows.get_mut(key) {
                w.history.record(before, Settings::of(&insert));
            }
        }
    }

    /// Moves a parameter of a hosted plug-in in one go.
    pub(super) fn set_hosted(&mut self, key: u32, param: usize, value: f32) {
        set_param(&mut self.session, key, param, value);
        release_param(&mut self.session, key, param);
    }

    /// The node of a band of the Channel EQ's graph, dragged: its frequency across, its gain up
    /// and down.
    pub(crate) fn plugin_node(
        &mut self,
        key: u32,
        band: usize,
        edit: NodeEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (freq, gain) = (index(band, FREQ), index(band, GAIN));
        match edit {
            NodeEdit::Begin => {
                self.driver.dragging = true;
                self.plugin_grabbed(key);
            }
            NodeEdit::Move { x, y } => {
                let hz = prowave_studio::fx_curves::hz_at(x);
                let db = (0.5 - y) * 2.0 * CHANNEL_EQ_DB;
                set_param(&mut self.session, key, freq, hz);
                if band_has_gain(band) {
                    set_param(&mut self.session, key, gain, db);
                }
                self.tick(window, cx);
            }
            NodeEdit::End => {
                release_param(&mut self.session, key, freq);
                if band_has_gain(band) {
                    release_param(&mut self.session, key, gain);
                }
                self.driver.dragging = false;
                self.plugin_released();
                self.acted(window, cx);
            }
        }
    }
}

/// [`Shell::plugin_node`] as a face's graph calls it.
pub(crate) fn node(
    shell: &gpui::Entity<Shell>,
    key: u32,
    band: usize,
) -> impl Fn(&NodeEdit, &mut Window, &mut gpui::App) + 'static {
    let shell = shell.clone();
    move |&edit, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.plugin_node(key, band, edit, window, cx);
        });
    }
}
