//! What a face remembers of its effect that is no setting of it: the view of Delay Designer and
//! its selected tap, the envelope Space Designer shows and the response it drew, what Match EQ
//! is learning, whether Hornet is folded and the pitches Plumbline has seen. It goes with the insert, so a window opened again shows it as it was left, and
//! it is what a tick keeps going while a window is open.

use gpui::{Context, Window};
use prowave_document::model::{Insert, InsertId};
use prowave_engine::FxKind;
use prowave_fx::match_eq;
use prowave_studio::fx_curves::Analyzer;
use prowave_studio::fx_ui;
use prowave_studio::fxp_delay_designer::{TapField, View as TapView};
use prowave_studio::fxp_match_eq::{recompute, Learn};
use prowave_studio::mixer::MASTER_STRIP;
use prowave_studio::plugin_windows::PluginWindow;
use prowave_studio::plumbline_ui::Ring;
use prowave_studio::session::Session;
use prowave_studio::space_designer_ui::Preview;

use super::{insert_of, view_of, View};
use crate::shell::Shell;

/// The sizes Space Designer's window can have, in percent, as its View pop-up offers them.
pub(crate) const ZOOMS: [u32; 4] = [75, 100, 125, 150];

/// A tap being dragged on Delay Designer's display.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grabbed {
    pub tap: usize,
    /// The time at the display's right edge when it was pressed: it stays while dragging, so
    /// that the display does not run away from under the pointer.
    pub span: f32,
    /// Whether it has moved, which is when its undo step began.
    pub moved: bool,
}

#[derive(Clone)]
pub(crate) struct Memory {
    pub tap_view: TapView,
    pub tap: usize,
    pub grabbed: Option<Grabbed>,
    /// The number of the selected tap being typed.
    pub typing: Option<TapField>,
    /// The display of Space Designer edits the Filter Envelope, not the Volume Envelope.
    pub filter_view: bool,
    pub zoom: u32,
    pub preview: Option<Preview>,
    pub learn: Option<Learn>,
    /// The Hornet's faceplate shows its title row only.
    pub folded: bool,
    /// The pitches Plumbline's graph shows, one more each tick.
    pub pitch: Option<Ring>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            tap_view: TapView::default(),
            tap: 0,
            grabbed: None,
            typing: None,
            filter_view: false,
            zoom: 100,
            preview: None,
            learn: None,
            folded: false,
            pitch: None,
        }
    }
}

/// What the faces remember, by insert.
#[derive(Default)]
pub(crate) struct Memories(Vec<(InsertId, Memory)>);

impl Memories {
    pub fn of(&self, id: InsertId) -> Memory {
        let found = self.0.iter().find(|(known, _)| known.same(id));
        found.map(|(_, m)| m.clone()).unwrap_or_default()
    }

    pub fn of_mut(&mut self, id: InsertId) -> &mut Memory {
        let at = self.0.iter().position(|(known, _)| known.same(id));
        let at = at.unwrap_or_else(|| {
            self.0.push((id, Memory::default()));
            self.0.len() - 1
        });
        &mut self.0[at].1
    }
}

/// Makes the curve of the Match EQ in `slot` of `strip` again from its learned spectra, as
/// Smoothing now has it: a change of the setting, or its automation, moves the curve.
pub(super) fn follow_curve(session: &mut Session, strip: usize, slot: usize) {
    let p = &mut session.project;
    let Some(insert) = insert_of(p, strip, slot) else {
        return;
    };
    if insert.kind != FxKind::MatchEq || insert.hosted != 0 {
        return;
    }
    let mut bank = prowave_document::fx_banks::of(insert.kind, insert.bank);
    let stand_in;
    let track = match p.tracks.get(strip) {
        Some(track) if strip != MASTER_STRIP => track,
        _ => {
            stand_in = fx_ui::stand_in_track();
            &stand_in
        }
    };
    let smoothing = prowave_studio::fxp_common::Values {
        insert,
        track,
        slot,
        beat: p.position_beats,
    }
    .value(match_eq::idx::SMOOTHING);
    if recompute(&mut bank, smoothing) {
        let bank = Some(prowave_document::fx_banks::intern(&bank));
        fx_ui::apply_effect(p, strip, slot, insert, Insert { bank, ..insert }, &[]);
    }
}

/// How many columns Space Designer's display has at `zoom` percent.
pub(crate) fn preview_bins(zoom: u32) -> usize {
    (super::faces::space_designer::PLOT_W * zoom as f32 / 100.0) as usize
}

impl Shell {
    /// What the face of the window `key` remembers, after `change`.
    pub(crate) fn remember(
        &mut self,
        key: u32,
        change: impl FnOnce(&mut Memory),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        change(self.plugins.memories.of_mut(insert.id));
        self.tick(window, cx);
    }

    /// Shows the Filter Envelope of the window in use at `zoom` percent, for a scene.
    pub(crate) fn show_filter_view(
        &mut self,
        zoom: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self.session.ui.mixer.plugin_windows.current() else {
            return;
        };
        let change = |m: &mut Memory| {
            m.filter_view = true;
            m.zoom = zoom;
        };
        self.remember(key, change, window, cx);
    }

    /// Fills the graph of the Plumbline window in use with a made-up voice, for a scene.
    pub(crate) fn show_pitches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.session.ui.mixer.plugin_windows.current() else {
            return;
        };
        let change = |m: &mut Memory| m.pitch = Some(Ring::seeded());
        self.remember(key, change, window, cx);
    }

    /// Before the window `shown` draws its face.
    pub(super) fn prepare_face(
        &mut self,
        shown: &PluginWindow,
        insert: Insert,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match insert.kind {
            FxKind::Reverb => {
                let memory = self.plugins.memories.of_mut(insert.id);
                let bins = preview_bins(memory.zoom);
                if Preview::follow(&mut memory.preview, &insert, bins) {
                    // Its file is made ready in the background: look again soon.
                    self.schedule(std::time::Duration::from_millis(60), window, cx);
                }
            }
            FxKind::MatchEq => follow_curve(&mut self.session, shown.strip, shown.slot),
            FxKind::Plumbline => {
                let heard = self.meters.pitch(shown.strip);
                let memory = self.plugins.memories.of_mut(insert.id);
                memory.pitch.get_or_insert_with(Ring::default).push(heard);
            }
            _ => {}
        }
    }

    /// The strip and slot of the window the engine's tap is for: a Match EQ that learns, else
    /// the Channel EQ used last that shows its analyzer.
    pub(super) fn analyzed(&self) -> Option<(usize, usize)> {
        let mixer = &self.session.ui.mixer;
        let preferred = mixer.preferred_plugin_ui;
        let windows = mixer.plugin_windows.windows();
        let face = |w: &PluginWindow, kind: FxKind| {
            insert_of(&self.session.project, w.strip, w.slot)
                .filter(|i| i.kind == kind && view_of(i, w, preferred) == View::Face)
        };
        let learning = windows.iter().rev().find(|w| {
            face(w, FxKind::MatchEq).is_some_and(|i| self.plugins.memories.of(i.id).learn.is_some())
        });
        let analyzing = || {
            windows.iter().rev().find(|w| {
                let on = mixer.eq_analyzers.get(&(w.strip, w.slot));
                on.is_some_and(|a| *a != Analyzer::Off) && face(w, FxKind::ChannelEq).is_some()
            })
        };
        learning.or_else(analyzing).map(|w| (w.strip, w.slot))
    }

    /// After a tick: what the tap heard goes to the Match EQ that learns from it.
    pub(crate) fn feed_learning(&mut self) {
        let Some((strip, slot)) = self.analyzed() else {
            return;
        };
        let Some(insert) = insert_of(&self.session.project, strip, slot) else {
            return;
        };
        if insert.kind != FxKind::MatchEq {
            return;
        }
        let side = insert.params[match_eq::idx::SIDE_CHAIN].round() >= 1.0;
        if let Some(learn) = self.plugins.memories.of(insert.id).learn {
            learn.listen(self.session.ui.fx_tap.fresh(), side);
        }
    }

    /// Takes `heard` as what the engine's tap delivered, for tests: there is no engine there.
    pub fn hear(&mut self, heard: &[[f32; 2]], window: &mut Window, cx: &mut Context<Self>) {
        for &frame in heard {
            self.session.ui.fx_tap.push(frame);
        }
        self.feed_learning();
        self.tick(window, cx);
    }
}
