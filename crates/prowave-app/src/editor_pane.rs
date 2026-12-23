//! The editors of the View and Window menus. View > Show … docks one where the Mixer and the
//! Piano Roll are; Window > … gives the Score Editor and the Step Sequencer a window of their
//! own (Smart Tempo, Aria and Video have their own windows). Each editor's menu entries are in
//! its own module; this one holds what they share: the dock, the windows and which region an
//! editor shows.
use crate::i18n::tr;
use crate::keys::command::Scope;
use crate::model::{Project, Region};
use crate::widgets::{TEXT, TEXT_DIM};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Id, LayerId, Order, Rect, Sense, Ui, UiBuilder};

const PANEL_BG: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
const HEADER_BG: Color32 = Color32::from_rgb(0x38, 0x38, 0x3a);
const HEADER_H: f32 = 22.0;

/// What the bottom panel shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bottom {
    Mixer,
    PianoRoll,
    /// An editor of the View menu (see `editor_pane`).
    Pane(Pane),
}

/// What the bottom panel can show besides the Mixer and the Piano Roll.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    SmartControls,
    Score,
    Steps,
    Session,
    Performers,
    SmartTempo,
    Movie,
    AudioEditor,
}

impl Pane {
    pub fn title(self) -> &'static str {
        match self {
            Pane::SmartControls => tr("Smart Controls"),
            Pane::Score => tr("Score Editor"),
            Pane::Steps => tr("Step Sequencer"),
            Pane::Session => tr("Session Player"),
            Pane::Performers => tr("Performers"),
            Pane::SmartTempo => tr("Smart Tempo Editor"),
            Pane::Movie => tr("Movie"),
            Pane::AudioEditor => tr("Audio Track Editor"),
        }
    }
}

/// Whether `pane` is the one docked.
pub fn docked(s: &UiState, pane: Pane) -> bool {
    s.bottom == Bottom::Pane(pane)
}

/// Docks `pane`, or hides it when it is already there.
pub fn toggle(s: &mut UiState, pane: Pane) {
    s.bottom = if docked(s, pane) {
        Bottom::Mixer
    } else {
        Bottom::Pane(pane)
    };
}

/// The Score Editor and Step Sequencer windows, each with its own view (scroll, gesture), so
/// that a window and the docked editor do not move each other.
#[derive(Default)]
pub struct Windows {
    pub score: bool,
    pub steps: bool,
    pub audio: bool,
    score_view: crate::score::ScoreView,
    step_view: crate::step_editor::StepView,
    raise: Option<Pane>,
}

/// Opens the window of `pane` (the Score Editor or the Step Sequencer) and brings it to the front.
pub fn open_window(s: &mut UiState, pane: Pane) {
    match pane {
        Pane::Score => s.editors.score = true,
        Pane::Steps => s.editors.steps = true,
        Pane::AudioEditor => s.editors.audio = true,
        _ => return,
    }
    s.editors.raise = Some(pane);
}

/// Draws the window of `pane` while it is open.
pub(crate) fn window(ctx: &egui::Context, p: &mut Project, s: &mut UiState, pane: Pane) {
    let mut open = match pane {
        Pane::Score => s.editors.score,
        Pane::Steps => s.editors.steps,
        Pane::AudioEditor => s.editors.audio,
        _ => false,
    };
    if !open {
        return;
    }
    let id = Id::unique(("editor_window", pane.title()));
    if s.editors.raise == Some(pane) {
        ctx.move_to_top(LayerId::new(Order::Middle, id));
        s.editors.raise = None;
    }
    swap_views(s);
    // The Step Sequencer's controls need the width to stay side by side.
    let narrowest = if pane == Pane::Steps { 920.0 } else { 520.0 };
    egui::Window::new(pane.title())
        .id(id)
        .open(&mut open)
        .default_size(vec2(920.0, 340.0))
        .min_width(narrowest)
        .show(ctx, |ui| {
            let area = ui.available_rect_before_wrap();
            ui.allocate_rect(area, Sense::hover());
            ui.painter_at(area).rect_filled(area, 0.0, PANEL_BG);
            let mut child = ui.new_child(UiBuilder::new().max_rect(area).id_salt("body"));
            child.set_clip_rect(area);
            draw(&mut child, p, s, pane);
        });
    swap_views(s);
    match pane {
        Pane::Score => s.editors.score = open,
        Pane::AudioEditor => s.editors.audio = open,
        _ => s.editors.steps = open,
    }
}

fn swap_views(s: &mut UiState) {
    std::mem::swap(&mut s.score, &mut s.editors.score_view);
    std::mem::swap(&mut s.steps, &mut s.editors.step_view);
}

/// Draws the docked pane in the bottom panel.
pub fn dock(ui: &mut Ui, p: &mut Project, s: &mut UiState, pane: Pane) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let g = ui.painter_at(area);
    g.rect_filled(area, 0.0, PANEL_BG);
    let head = Rect::from_min_size(area.min, vec2(area.width(), HEADER_H));
    g.rect_filled(head, 0.0, HEADER_BG);
    g.text(
        pos2(head.left() + 10.0, head.center().y),
        Align2::LEFT_CENTER,
        pane.title(),
        FontId::proportional(12.5),
        TEXT,
    );
    let close =
        Rect::from_center_size(pos2(head.right() - 14.0, head.center().y), vec2(18.0, 18.0));
    let resp = ui.interact(close, Id::unique("close_pane"), Sense::click());
    g.text(
        close.center(),
        Align2::CENTER_CENTER,
        "×",
        FontId::proportional(15.0),
        if resp.hovered() { TEXT } else { TEXT_DIM },
    );
    if resp.clicked() {
        s.bottom = Bottom::Mixer;
        return;
    }
    let body = Rect::from_min_max(pos2(area.left(), head.bottom()), area.max);
    // The note editors own Delete and the other region keys while the pointer is over them.
    s.piano_focus = matches!(pane, Pane::Score | Pane::Steps | Pane::Session)
        && ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pt| area.contains(pt));
    let mut child = ui.new_child(UiBuilder::new().max_rect(body).id_salt("pane"));
    child.set_clip_rect(body);
    draw(&mut child, p, s, pane);
}

fn draw(ui: &mut Ui, p: &mut Project, s: &mut UiState, pane: Pane) {
    let scope = match pane {
        Pane::Score => Some(Scope::Score),
        Pane::Steps => Some(Scope::Steps),
        Pane::AudioEditor => Some(Scope::AudioEditor),
        _ => None,
    };
    if let Some(scope) = scope {
        crate::keys::focus::clicked(ui, s, scope);
    }
    match pane {
        Pane::SmartControls => crate::smart_controls::panel(ui, p, s),
        Pane::Score => crate::score_pane::draw(ui, p, s),
        Pane::Steps => crate::step_pane::draw(ui, p, s),
        Pane::Session => crate::session_player::draw(ui, p, s),
        Pane::Performers => crate::performers::draw(ui, p, s),
        Pane::SmartTempo => crate::smart_tempo_pane::draw(ui, p, s),
        Pane::Movie => crate::movie_view::pane(ui, p, s),
        Pane::AudioEditor => crate::audio_editor::draw(ui, p, s),
    }
}

/// The region an editor shows: the selected one when `fits` it, and with nothing selected the
/// first one of the selected track that does.
pub fn region_for(
    p: &Project,
    s: &UiState,
    fits: impl Fn(&Region) -> bool,
) -> Option<(usize, usize)> {
    if let Some((t, r)) = s.tracks.selected {
        if let Some(region) = p.tracks.get(t).and_then(|tr| tr.regions.get(r)) {
            return fits(region).then_some((t, r));
        }
    }
    let t = p.selected_track.min(p.tracks.len().checked_sub(1)?);
    let r = p.tracks[t].regions.iter().position(fits)?;
    Some((t, r))
}

/// A message in the middle of an editor that has nothing to show, with an optional button.
/// Returns whether the button was clicked.
pub fn empty(ui: &mut Ui, message: &str, button: Option<(&str, bool)>) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.35).max(8.0));
        ui.label(egui::RichText::new(message).color(TEXT_DIM));
        if let Some((text, enabled)) = button {
            ui.add_space(8.0);
            clicked = ui.add_enabled(enabled, egui::Button::new(text)).clicked();
        }
    });
    clicked
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn toggling_docks_and_hides_a_pane() {
        let mut s = UiState::new();
        toggle(&mut s, Pane::Score);
        assert!(docked(&s, Pane::Score));
        toggle(&mut s, Pane::Steps);
        assert!(docked(&s, Pane::Steps) && !docked(&s, Pane::Score));
        toggle(&mut s, Pane::Steps);
        assert!(s.bottom == Bottom::Mixer);
    }

    #[test]
    fn the_editors_show_the_selected_region_or_the_first_of_the_track() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_generated_region(t, false, 1.0).unwrap();
        p.selected_track = t;
        let pattern = |r: &Region| r.generated.is_some();
        assert_eq!(region_for(&p, &s, pattern), Some((t, r)));
        // A selected region that does not fit is not replaced by another one.
        s.tracks.select_only(0, 0);
        assert_eq!(region_for(&p, &s, pattern), None);
        s.tracks.select_only(t, r);
        assert_eq!(region_for(&p, &s, pattern), Some((t, r)));
    }

    /// The docked pane and the window of the same editor in one frame keep their own view and
    /// do not clash.
    #[test]
    fn a_window_and_the_dock_can_show_the_same_editor() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_generated_region(t, false, 1.0).unwrap();
        s.tracks.select_only(t, r);
        for pane in [Pane::Score, Pane::Steps] {
            s.bottom = Bottom::Pane(pane);
            open_window(&mut s, pane);
            let ctx = egui::Context::default();
            for _ in 0..3 {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    egui::Panel::bottom("b")
                        .exact_size(300.0)
                        .show(ui, |ui| dock(ui, &mut p, &mut s, pane));
                    window(ui.ctx(), &mut p, &mut s, pane);
                });
                out.textures_delta.clear();
            }
            assert!(s.editors.score || s.editors.steps);
        }
    }
}
