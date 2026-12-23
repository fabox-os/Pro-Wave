//! The Chord track (Logic Pro: Global Tracks > Chord), shown above the tracks with Track > Show
//! Chord Track.
//!
//! - **+** in its header, or a double-click on an empty spot: the key's chord there, one bar
//!   long.
//! - Double-click a chord (or right-click > Edit Chord…): its name, root, quality and bass.
//! - Drag a chord to move it, drag its right edge to make it longer or shorter.
//! - Delete removes the selected chord.
//! - Right-click > Create MIDI Region from Chords writes the chords on the selected track.
//!
//! The Score editor writes the chord names above its staves.
use crate::chords::{self, note_name, Quality, MIN_LEN};
use crate::i18n::tr;
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::widgets::{context_menu, TEXT_DIM};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

/// Height of the Chord track, in points.
pub const HEIGHT: f32 = 24.0;
/// The width of the handle at a chord's right edge.
const EDGE: f32 = 6.0;

const BG: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
const HEADER_BG: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
const BLOCK: Color32 = Color32::from_rgb(0x2e, 0x7d, 0x7a);
const BLOCK_SELECTED: Color32 = Color32::from_rgb(0x46, 0xa8, 0xa4);

#[derive(Clone, Copy)]
struct Drag {
    chord: usize,
    /// The right edge is held (the chord keeps its start).
    resize: bool,
    /// Where in the chord it was grabbed, in quarter notes.
    grab: f64,
}

#[derive(Default)]
pub struct ChordTrack {
    pub shown: bool,
    pub(crate) selected: Option<usize>,
    /// The chord whose editor is open.
    pub(crate) editing: Option<usize>,
    /// What is typed in the editor's name field.
    text: String,
    /// The name field takes the keyboard when the editor opens.
    focus: bool,
    drag: Option<Drag>,
}

impl ChordTrack {
    fn edit(&mut self, p: &Project, i: usize) {
        if let Some(c) = p.chords.get(i) {
            self.selected = Some(i);
            self.editing = Some(i);
            self.text = c.name(p.spells_flats());
            self.focus = true;
        }
    }

    fn delete(&mut self, p: &mut Project, i: usize) {
        if i < p.chords.len() {
            p.chords.remove(i);
        }
        self.selected = None;
        self.editing = None;
        self.drag = None;
    }
}

/// The entries run here.
const LABELS: &[&str] = &["Show Chord Track"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.chords.shown,
    apply: |_, _, s| s.chords.shown = !s.chords.shown,
    window: Some(WindowId::ChordEditor),
    ..Feature::NONE
};

enum Action {
    Edit(usize),
    Delete(usize),
    Clear,
    MakeRegion,
}

/// Draws the Chord track's `header` and `lane` and handles its editing.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    header: Rect,
    lane: Rect,
    x_of: impl Fn(f64) -> f32,
    beat_of: impl Fn(f32) -> f64,
    snap: &dyn Fn(f64) -> f64,
) {
    let st = &mut s.chords;
    if st.selected.is_some_and(|i| i >= p.chords.len()) {
        st.selected = None;
    }
    let flats = p.spells_flats();
    let mut action = None;

    // ---- header
    let gh = ui.painter_at(header);
    gh.rect_filled(header, 0.0, HEADER_BG);
    gh.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x22)),
    );
    gh.text(
        pos2(header.left() + 12.0, header.center().y),
        Align2::LEFT_CENTER,
        tr("Chord"),
        FontId::proportional(13.0),
        Color32::from_gray(0xdc),
    );
    if header.width() > 80.0 {
        let plus = Rect::from_center_size(
            pos2(header.right() - 18.0, header.center().y),
            vec2(18.0, 16.0),
        );
        let resp = ui
            .interact(plus, egui::Id::unique("chord_track_add"), Sense::click())
            .on_hover_text(tr("Add Chord"));
        if resp.hovered() {
            gh.rect_filled(plus, 3.0, Color32::from_gray(0x66));
        }
        gh.text(
            plus.center(),
            Align2::CENTER_CENTER,
            "+",
            FontId::proportional(15.0),
            Color32::from_gray(0xdc),
        );
        if resp.clicked() {
            let bar = p.beats_to_bar(p.position_beats).floor();
            if let Some(i) = p.add_chord(p.bar_to_beats(bar)) {
                st.edit(p, i);
            }
        }
        if let Some(i) = p.chord_at(p.position_beats) {
            gh.text(
                pos2(plus.left() - 8.0, header.center().y),
                Align2::RIGHT_CENTER,
                p.chords[i].name(flats),
                FontId::proportional(11.0),
                TEXT_DIM,
            );
        }
    }

    // ---- lane
    let g = ui.painter_at(lane);
    g.rect_filled(lane, 0.0, BG);
    let empty = ui.interact(lane, egui::Id::unique("chord_track_lane"), Sense::click());
    if empty.clicked() {
        st.selected = None;
    }
    if empty.double_clicked() {
        if let Some(pt) = empty.interact_pointer_pos() {
            // The bar that was double-clicked, or the grid line before it when that is taken.
            let at = beat_of(pt.x);
            let bar = p.bar_to_beats(p.beats_to_bar(at).floor());
            let beat = if p.chord_at(bar).is_some() {
                snap(at)
            } else {
                bar
            };
            if let Some(i) = p.add_chord(beat) {
                st.edit(p, i);
            }
        }
    }
    context_menu(&empty, |ui| {
        if ui
            .add_enabled(
                chords::can_write_region(p, p.selected_track),
                egui::Button::new(tr("Create MIDI Region from Chords")),
            )
            .clicked()
        {
            action = Some(Action::MakeRegion);
            ui.close();
        }
        if ui
            .add_enabled(
                !p.chords.is_empty(),
                egui::Button::new(tr("Delete All Chords")),
            )
            .clicked()
        {
            action = Some(Action::Clear);
            ui.close();
        }
    });

    for i in 0..p.chords.len() {
        let c = p.chords[i];
        let (x0, x1) = (x_of(c.beat), x_of(c.end()));
        if x1 < lane.left() || x0 > lane.right() {
            continue;
        }
        let block = Rect::from_min_max(pos2(x0, lane.top() + 2.0), pos2(x1, lane.bottom() - 2.0));
        let resp = ui.interact(
            block.intersect(lane),
            egui::Id::unique(("chord", i)),
            Sense::click_and_drag(),
        );
        let on_edge = |x: f32| x >= x1 - EDGE.min((x1 - x0) / 3.0);
        if resp.hover_pos().is_some_and(|pt| on_edge(pt.x)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.clicked() || resp.drag_started() {
            st.selected = Some(i);
        }
        if resp.clicked() {
            p.position_beats = c.beat;
        }
        if resp.double_clicked() {
            action = Some(Action::Edit(i));
        }
        if resp.drag_started() {
            // Dragging can reorder the chords under an open editor.
            st.editing = None;
            if let Some(pt) = ui
                .input(|i| i.pointer.press_origin())
                .or(resp.interact_pointer_pos())
            {
                st.drag = Some(Drag {
                    chord: i,
                    resize: on_edge(pt.x),
                    grab: beat_of(pt.x) - c.beat,
                });
            }
        }
        context_menu(&resp, |ui| {
            if ui.button(tr("Edit Chord…")).clicked() {
                action = Some(Action::Edit(i));
                ui.close();
            }
            if ui.button(tr("Delete Chord")).clicked() {
                action = Some(Action::Delete(i));
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(
                    chords::can_write_region(p, p.selected_track),
                    egui::Button::new(tr("Create MIDI Region from Chords")),
                )
                .clicked()
            {
                action = Some(Action::MakeRegion);
                ui.close();
            }
        });
        let fill = if st.selected == Some(i) {
            BLOCK_SELECTED
        } else {
            BLOCK
        };
        g.rect_filled(block, 3.0, fill);
        g.line_segment(
            [block.left_top(), block.left_bottom()],
            Stroke::new(1.5, Color32::from_gray(0xe0)),
        );
        g.with_clip_rect(block.shrink(1.0).intersect(lane)).text(
            pos2(x0.max(lane.left()) + 5.0, block.center().y),
            Align2::LEFT_CENTER,
            c.name(flats),
            FontId::proportional(12.0),
            Color32::WHITE,
        );
    }

    // ---- dragging: a chord follows the pointer, and takes its place when let go
    if let Some(d) = st.drag {
        let down = ui.input(|i| i.pointer.primary_down());
        let pos = ui.input(|i| i.pointer.interact_pos());
        if let (Some(pt), Some(&c)) = (pos, p.chords.get(d.chord)) {
            let c_new = &mut p.chords[d.chord];
            if d.resize {
                let end = snap(beat_of(pt.x));
                c_new.len = (end - c.beat).max(MIN_LEN);
            } else {
                c_new.beat = snap((beat_of(pt.x) - d.grab).max(0.0));
            }
        }
        if !down {
            st.drag = None;
            if d.chord < p.chords.len() {
                st.selected = Some(p.settle_chord(d.chord));
            }
        }
    }

    // ---- Delete removes the selected chord (and nothing else); a click elsewhere lets go
    if ui.input(|i| i.pointer.any_pressed())
        && !ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pt| lane.contains(pt) || header.contains(pt))
        && st.editing.is_none()
    {
        st.selected = None;
    }
    if let Some(i) = st.selected {
        if !ui.ctx().egui_wants_keyboard_input() && take_delete(ui) {
            action = Some(Action::Delete(i));
        }
    }

    match action {
        Some(Action::Edit(i)) => st.edit(p, i),
        Some(Action::Delete(i)) => st.delete(p, i),
        Some(Action::Clear) => {
            p.chords.clear();
            st.delete(p, 0);
        }
        Some(Action::MakeRegion) => {
            let ti = p.selected_track;
            if let Some(ri) = chords::write_region(p, ti) {
                s.tracks.select_only(ti, ri);
            }
        }
        None => {}
    }

    let x = x_of(p.position_beats);
    if x >= lane.left() && x <= lane.right() {
        g.line_segment(
            [pos2(x, lane.top()), pos2(x, lane.bottom())],
            Stroke::new(1.0, Color32::WHITE),
        );
    }
    g.line_segment(
        [lane.left_bottom(), lane.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x1a)),
    );
}

/// Takes a press of Delete or Backspace out of the input, so nothing else acts on it.
pub(crate) fn take_delete(ui: &Ui) -> bool {
    ui.input_mut(|i| {
        let none = egui::Modifiers::NONE;
        let del = i.consume_key(none, egui::Key::Delete);
        let back = i.consume_key(none, egui::Key::Backspace);
        del || back
    })
}

/// The chord editor window.
pub(crate) fn editor(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let st = &mut s.chords;
    let Some(i) = st.editing else {
        return;
    };
    let flats = p.spells_flats();
    let Some(mut c) = p.chords.get(i).copied() else {
        st.editing = None;
        return;
    };
    let mut open = true;
    let mut done = false;
    let mut delete = false;
    egui::Window::new(tr("Edit Chord"))
        .id(egui::Id::unique("chord_editor"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            egui::Grid::new("chord-editor")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label(tr("Name"));
                    let id = egui::Id::unique("chord_name");
                    let typed = ui.add(
                        egui::TextEdit::singleline(&mut st.text)
                            .id(id)
                            .desired_width(110.0)
                            .char_limit(16),
                    );
                    if std::mem::take(&mut st.focus) {
                        typed.request_focus();
                        crate::widgets::select_all_text(ui.ctx(), id, &st.text);
                    }
                    if typed.changed() {
                        if let Some(read) = chords::Chord::parse(&st.text, c.beat, c.len) {
                            c = read;
                        }
                    }
                    ui.end_row();
                    let before = c;
                    ui.label(tr("Root"));
                    egui::ComboBox::from_id_salt("chord-root")
                        .selected_text(note_name(c.root, flats))
                        .show_ui(ui, |ui| {
                            for pc in 0..12 {
                                ui.selectable_value(&mut c.root, pc, note_name(pc, flats));
                            }
                        });
                    ui.end_row();
                    ui.label(tr("Quality"));
                    egui::ComboBox::from_id_salt("chord-quality")
                        .selected_text(quality_label(c.quality))
                        .show_ui(ui, |ui| {
                            for q in Quality::ALL {
                                ui.selectable_value(&mut c.quality, q, quality_label(q));
                            }
                        });
                    ui.end_row();
                    ui.label(tr("Bass"));
                    egui::ComboBox::from_id_salt("chord-bass")
                        .selected_text(c.bass.map_or(tr("None"), |pc| note_name(pc, flats)))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut c.bass, None, tr("None"));
                            for pc in 0..12 {
                                ui.selectable_value(&mut c.bass, Some(pc), note_name(pc, flats));
                            }
                        });
                    ui.end_row();
                    // A choice from a list rewrites the name field.
                    if (before.root, before.quality, before.bass) != (c.root, c.quality, c.bass) {
                        st.text = c.name(flats);
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tr("Delete Chord")).clicked() {
                    delete = true;
                }
                if ui.button(tr("OK")).clicked()
                    || ui.input(|i| {
                        i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)
                    })
                {
                    done = true;
                }
            });
        });
    p.chords[i] = c;
    if delete {
        st.delete(p, i);
    } else if done || !open {
        st.editing = None;
    }
}

/// How a quality is listed: by its suffix, "maj" for a major chord.
fn quality_label(q: Quality) -> &'static str {
    match q.suffix() {
        "" => "maj",
        s => s,
    }
}

/// Writes the names of the chords under a region (which starts at beat `origin` and lasts
/// `len`) above the Score's staves; `x_of` takes beats from the start of the region.
pub(crate) fn draw_symbols(
    g: &egui::Painter,
    p: &Project,
    origin: f64,
    len: f64,
    x_of: impl Fn(f32) -> f32,
    y: f32,
) {
    for c in &p.chords {
        if c.end() <= origin + 1e-6 || c.beat >= origin + len - 1e-6 {
            continue;
        }
        g.text(
            pos2(x_of((c.beat - origin).max(0.0) as f32), y),
            Align2::LEFT_CENTER,
            c.name(p.spells_flats()),
            FontId::proportional(13.0),
            Color32::from_rgb(0x8f, 0xd8, 0xd4),
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
