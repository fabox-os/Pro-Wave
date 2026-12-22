//! The Event list's toolbar (its Edit, Functions and View menus and Catch Playhead) and the
//! Quantize box above the columns.
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Stroke, Ui};

use crate::event_edit::{At, Source};
use crate::event_ops;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::note_edit::GRIDS;
use crate::widgets::{menu_title, BLUE, TEXT, TEXT_DIM};
use crate::UiState;

const TOOLBAR_BG: Color32 = Color32::from_rgb(55, 55, 55);

/// What a menu entry or a key asks of the selected events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Invert,
    DeselectAll,
    Quantize,
    DeleteDuplicates,
    RemoveOverlaps,
    Legato,
    Transform,
}

/// Runs `command`. `rows` are the events the list shows of the selected region (or track).
pub fn run(p: &mut Project, s: &mut UiState, command: Command, rows: &[At]) {
    let selected = s.lists.selected.clone();
    let target = crate::sysex::target(p, s.tracks.selected);
    // The regions a command on whole regions works in.
    let regions = || {
        let mut of: Vec<(usize, usize)> = selected.iter().map(|at| at.0).collect();
        of.sort_unstable();
        of.dedup();
        if of.is_empty() {
            of.extend(target);
        }
        of
    };
    let mut changed = 0;
    match command {
        Command::Cut | Command::Copy => {
            if !selected.is_empty() {
                s.lists.clipboard = event_ops::copy(p, &selected);
            }
            if command == Command::Cut {
                changed = event_ops::delete(p, &selected);
                s.lists.selected.clear();
            }
        }
        Command::Paste => {
            if let Some(into) = target {
                let at = p.position_beats;
                s.lists.selected = event_ops::paste(p, into, at, &s.lists.clipboard);
                changed = s.lists.selected.len();
            }
        }
        Command::Delete => {
            changed = event_ops::delete(p, &selected);
            s.lists.selected.clear();
        }
        Command::SelectAll => s.lists.selected = rows.to_vec(),
        Command::Invert => {
            s.lists.selected = rows
                .iter()
                .copied()
                .filter(|at| !selected.contains(at))
                .collect();
        }
        Command::DeselectAll => s.lists.selected.clear(),
        Command::Quantize => {
            let grid = GRIDS[s.lists.quantize.min(GRIDS.len() - 1)].1;
            let which = if selected.is_empty() { rows } else { &selected };
            changed = event_ops::quantize(p, which, grid);
            s.status = Some(trf("Quantized {} events", &[&changed]));
        }
        Command::DeleteDuplicates => {
            for of in regions() {
                changed += event_ops::delete_duplicates(p, of);
            }
            // Indices have moved.
            s.lists.selected.clear();
            s.status = Some(trf("Deleted {} duplicate events", &[&changed]));
        }
        Command::RemoveOverlaps => {
            for of in regions() {
                changed += event_ops::remove_overlaps(p, of);
            }
            s.status = Some(trf("{} notes changed", &[&changed]));
        }
        Command::Legato => {
            let which = if selected.is_empty() { rows } else { &selected };
            changed = event_ops::legato(p, which);
            s.status = Some(trf("{} notes changed", &[&changed]));
        }
        Command::Transform => {
            // The window works on the Piano Roll's selection.
            if let Some(of) = target {
                s.piano.selected = selected
                    .iter()
                    .filter_map(|&(r, source)| match source {
                        Source::Note(i) if r == of => Some(i),
                        _ => None,
                    })
                    .collect();
            }
            s.transform.open_with(None);
        }
    }
    if changed > 0 {
        p.song_rev += 1;
    }
}

/// Back, Edit / Functions / View and Catch Playhead, in the strip from `y` down.
pub fn toolbar(
    ui: &mut Ui,
    g: &Painter,
    area: Rect,
    y: f32,
    p: &mut Project,
    s: &mut UiState,
    rows: &[At],
) {
    let bar = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 28.0));
    g.rect_filled(bar, 0.0, TOOLBAR_BG);
    let st = Stroke::new(1.4, Color32::from_gray(0xc8));
    let cb = pos2(bar.left() + 16.0, bar.center().y);
    g.line_segment([cb + vec2(3.0, -4.0), cb + vec2(-2.0, 0.0)], st);
    g.line_segment([cb + vec2(-2.0, 0.0), cb + vec2(3.0, 4.0)], st);

    let id = |name: &str| egui::Id::unique(("event_list", "menu", name));
    let cy = bar.center().y;
    let mut x = bar.left() + 44.0;
    let mut command = None;
    let any = !s.lists.selected.is_empty();

    let (edit, w) = menu_title(ui, g, x, cy, tr("Edit"), id("edit"));
    x += w + 2.0;
    let mut undo = None;
    egui::Popup::menu(&edit).show(|ui| {
        ui.set_min_width(190.0);
        crate::widgets::undo_items(ui, s.can_undo, s.can_redo, &mut undo);
        ui.separator();
        let can_paste = !s.lists.clipboard.is_empty();
        for (label, what, on) in [
            (tr("Cut"), Command::Cut, any),
            (tr("Copy"), Command::Copy, any),
            (tr("Paste"), Command::Paste, can_paste),
            (tr("Delete"), Command::Delete, any),
            (tr("Select All"), Command::SelectAll, true),
            (tr("Invert Selection"), Command::Invert, true),
            (tr("Deselect All"), Command::DeselectAll, any),
        ] {
            if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                command = Some(what);
                ui.close();
            }
        }
    });
    if undo.is_some() {
        s.undo_cmd = undo;
    }

    let (functions, w) = menu_title(ui, g, x, cy, tr("Functions"), id("functions"));
    x += w + 2.0;
    egui::Popup::menu(&functions).show(|ui| {
        ui.set_min_width(210.0);
        for (label, what) in [
            (tr("Quantize"), Command::Quantize),
            (tr("Delete Duplicate Events"), Command::DeleteDuplicates),
            (tr("Remove Overlaps"), Command::RemoveOverlaps),
            (tr("Legato"), Command::Legato),
            (tr("MIDI Transform…"), Command::Transform),
        ] {
            if ui.button(label).clicked() {
                command = Some(what);
                ui.close();
            }
        }
    });

    let (view, _) = menu_title(ui, g, x, cy, tr("View"), id("view"));
    egui::Popup::menu(&view).show(|ui| {
        ui.set_min_width(230.0);
        ui.checkbox(&mut s.lists.follow, tr("Catch Playhead"));
        ui.checkbox(&mut s.lists.time_positions, tr("Show Positions as Time"));
        ui.checkbox(
            &mut s.lists.end_positions,
            tr("Show Lengths as End Positions"),
        );
    });

    let catch = Rect::from_center_size(pos2(bar.right() - 54.0, cy), vec2(28.0, 20.0));
    let resp = ui.interact(
        catch,
        egui::Id::unique(("event_list", "catch")),
        Sense::click(),
    );
    if resp.clicked() {
        s.lists.follow = !s.lists.follow;
    }
    let fill = if s.lists.follow {
        BLUE
    } else {
        Color32::from_gray(0x58)
    };
    g.rect_filled(catch, 4.0, fill);
    g.text(
        catch.center(),
        Align2::CENTER_CENTER,
        ">T<",
        FontId::proportional(11.0),
        Color32::WHITE,
    );
    if let Some(command) = command {
        run(p, s, command, rows);
    }
}

/// The Quantize box and its Q button at the right of the list's header.
pub fn quantize_box(
    ui: &mut Ui,
    g: &Painter,
    head: Rect,
    p: &mut Project,
    s: &mut UiState,
    rows: &[At],
) {
    g.text(
        pos2(head.right() - 110.0, head.center().y),
        Align2::RIGHT_CENTER,
        tr("Quantize:"),
        FontId::proportional(11.5),
        TEXT_DIM,
    );
    let qbox = Rect::from_min_size(
        pos2(head.right() - 104.0, head.top() + 4.0),
        vec2(74.0, 18.0),
    );
    let resp = ui.interact(
        qbox,
        egui::Id::unique(("event_list", "quantize")),
        Sense::click(),
    );
    g.rect_filled(qbox, 3.0, Color32::from_gray(0x25));
    let font = FontId::proportional(11.0);
    let name = tr(GRIDS[s.lists.quantize.min(GRIDS.len() - 1)].0);
    let name = crate::mixer::elide(g, name, &font, qbox.width() - 18.0);
    g.text(
        qbox.left_center() + vec2(4.0, 0.0),
        Align2::LEFT_CENTER,
        name,
        font,
        TEXT,
    );
    let tip = qbox.right_center() - vec2(9.0, 0.0);
    let line = Stroke::new(1.2, TEXT_DIM);
    g.line_segment([tip + vec2(-3.0, -1.5), tip + vec2(0.0, 1.5)], line);
    g.line_segment([tip + vec2(0.0, 1.5), tip + vec2(3.0, -1.5)], line);
    let mut run_it = false;
    egui::Popup::menu(&resp).show(|ui| {
        for (i, (label, _)) in GRIDS.iter().enumerate() {
            if ui
                .selectable_label(s.lists.quantize == i, tr(label))
                .clicked()
            {
                s.lists.quantize = i;
                run_it = true;
                ui.close();
            }
        }
    });
    let q = Rect::from_center_size(pos2(head.right() - 16.0, head.center().y), vec2(20.0, 18.0));
    let button = ui.interact(q, egui::Id::unique(("event_list", "q")), Sense::click());
    let shade = if button.hovered() { 0x4a } else { 0x33 };
    g.rect_filled(q, 3.0, Color32::from_gray(shade));
    g.text(
        q.center(),
        Align2::CENTER_CENTER,
        "Q",
        FontId::proportional(11.5),
        TEXT,
    );
    if run_it || button.clicked() {
        run(p, s, Command::Quantize, rows);
    }
}
