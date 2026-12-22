//! The Piano Roll's tools and lane, tried with a fed pointer.
use super::*;
use crate::model::{Note, Region, RegionParams, Track};
use crate::ui_test::Harness;
use egui::{pos2, PointerButton, Pos2, Rect};

struct Editor {
    h: Harness,
    p: Project,
    s: UiState,
}

impl Editor {
    fn new() -> Self {
        let mut p = Project::empty();
        let mut track = Track::new("Keys", TrackKind::Instrument);
        track.regions.push(Region {
            name: "r".into(),
            start_bar: 1.0,
            len_bars: 2.0,
            notes: vec![Note {
                len: 2.0,
                pitch: 60,
                vel: 80,
                ..Note::default()
            }],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
            aria: None,
            auto: Default::default(),
        });
        p.tracks = vec![track];
        p.selected_track = 0;
        let mut s = UiState::new();
        s.tracks.selected = Some((0, 0));
        let mut e = Self {
            h: Harness::new(1200.0, 520.0),
            p,
            s,
        };
        e.settle();
        e
    }

    fn settle(&mut self) {
        let (p, s) = (&mut self.p, &mut self.s);
        self.h.settle(|ui| show(ui, p, s));
    }

    fn rect(&self, name: &'static str) -> Rect {
        self.h.ctx.read_response(id(name)).expect(name).rect
    }

    /// The point of the grid at `beat` on the row of `pitch`.
    fn at(&self, beat: f32, pitch: i32) -> Pos2 {
        let (g, v) = (self.rect("grid"), &self.s.piano);
        pos2(
            g.left() + beat * v.beat_px - v.scroll_x,
            g.top() + ((127 - pitch) as f32 + 0.5) * v.key_h - v.scroll_y,
        )
    }

    fn drag(&mut self, path: &[Pos2], button: PointerButton) {
        let (p, s) = (&mut self.p, &mut self.s);
        self.h.drag(path, button, |ui| show(ui, p, s));
    }

    fn notes(&self) -> &[Note] {
        &self.p.tracks[0].regions[0].notes
    }
}

#[test]
fn the_brush_paints_along_the_drag() {
    let mut e = Editor::new();
    e.s.piano.tool = Tool::Brush;
    e.s.tracks.snap = Snap::Beat;
    let path = [e.at(0.1, 64), e.at(1.4, 64), e.at(3.5, 64)];
    e.drag(&path, PointerButton::Primary);
    let mut starts: Vec<f32> = e
        .notes()
        .iter()
        .filter(|n| n.pitch == 64)
        .map(|n| n.start)
        .collect();
    starts.sort_by(f32::total_cmp);
    assert_eq!(starts, [0.0, 1.0, 2.0, 3.0]);
}

#[test]
fn the_velocity_tool_drags_a_notes_velocity() {
    let mut e = Editor::new();
    e.s.piano.tool = Tool::Velocity;
    let from = e.at(1.0, 60);
    e.drag(&[from, from - vec2(0.0, 30.0)], PointerButton::Primary);
    assert_eq!(e.notes().len(), 1);
    assert_eq!((e.notes()[0].vel, e.notes()[0].pitch), (110, 60));
}

#[test]
fn a_controller_is_drawn_and_erased_in_the_lane() {
    let mut e = Editor::new();
    e.s.piano.lane.param = crate::piano_lane::LaneParam::Control(11);
    e.settle();
    let lane = e.rect("vel_lane");
    let x = |beat: f32, e: &Editor| e.at(beat, 60).x;
    let path = [
        pos2(x(0.1, &e), lane.bottom() - 1.0),
        pos2(x(1.0, &e), lane.center().y),
        pos2(x(2.0, &e), lane.top() + 1.0),
    ];
    let rev = e.p.song_rev;
    e.drag(&path, PointerButton::Primary);
    let values = |e: &Editor| -> Vec<u16> {
        e.p.tracks[0].regions[0]
            .controls
            .iter()
            .filter(|c| c.num == 11)
            .map(|c| c.val)
            .collect()
    };
    let drawn = values(&e);
    assert!(drawn.len() > 8, "{drawn:?}");
    assert!(drawn.windows(2).all(|w| w[0] <= w[1]), "a rising line");
    assert_eq!(drawn.last(), Some(&127));
    assert!(e.p.song_rev > rev, "the engine is told");
    let at = pos2(x(2.0, &e), lane.top() + 1.0);
    let (p, s) = (&mut e.p, &mut e.s);
    e.h.right_click(at, |ui| show(ui, p, s));
    assert!(values(&e).len() < drawn.len());
}

fn command_a() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }
}

impl Editor {
    fn key(&mut self, event: egui::Event) {
        let (p, s) = (&mut self.p, &mut self.s);
        self.h.modifiers = egui::Modifiers::COMMAND;
        self.h.frame(vec![event], |ui| show(ui, p, s));
        self.h.modifiers = egui::Modifiers::NONE;
    }

    fn add(&mut self, start: f32, pitch: u8) {
        self.p.tracks[0].regions[0].notes.push(Note {
            start,
            len: 1.0,
            pitch,
            vel: 80,
            ..Note::default()
        });
        self.settle();
    }
}

/// Command+A after a click in the Piano Roll selects its notes even once the pointer has left
/// it (Logic's key focus), and a click in the Tracks area gives the keys back.
#[test]
fn command_a_selects_every_note_after_a_click_in_the_editor() {
    let mut e = Editor::new();
    e.add(3.0, 67);
    let on_note = e.at(1.0, 60);
    let (p, s) = (&mut e.p, &mut e.s);
    e.h.click(on_note, |ui| show(ui, p, s));
    assert_eq!(e.s.piano.selected, [0]);
    let (p, s) = (&mut e.p, &mut e.s);
    e.h.move_to(pos2(-50.0, -50.0), |ui| show(ui, p, s));
    assert!(e.s.piano_focus, "the editor keeps key focus");
    e.key(command_a());
    assert_eq!(e.s.piano.selected, [0, 1]);
    // The menu bar's Edit entries act on the notes too.
    assert!(crate::menus::enabled("Deselect All", &e.p, &e.s));
    crate::menus::apply("Deselect All", &mut e.p, &mut e.s);
    e.settle();
    assert!(e.s.piano.selected.is_empty());
    crate::menus::apply("Select All", &mut e.p, &mut e.s);
    e.settle();
    assert_eq!(e.s.piano.selected, [0, 1]);
    assert!(e.s.tracks.selected.is_some());
}

#[test]
fn without_key_focus_command_a_is_left_to_the_tracks() {
    let mut e = Editor::new();
    let (p, s) = (&mut e.p, &mut e.s);
    e.h.move_to(pos2(-50.0, -50.0), |ui| show(ui, p, s));
    e.key(command_a());
    assert!(e.s.piano.selected.is_empty());
    assert!(!e.s.piano_focus);
    assert!(!crate::note_select::menu("Select All", &mut e.s));
}

#[test]
fn notes_are_copied_and_pasted_at_the_playhead() {
    let mut e = Editor::new();
    let on_note = e.at(1.0, 60);
    let (p, s) = (&mut e.p, &mut e.s);
    e.h.click(on_note, |ui| show(ui, p, s));
    e.key(egui::Event::Copy);
    e.p.position_beats = 4.0;
    e.key(egui::Event::Paste("Pro Wave".into()));
    assert_eq!(e.notes().len(), 2);
    assert_eq!((e.notes()[1].start, e.notes()[1].pitch), (4.0, 60));
    e.key(egui::Event::Cut);
    assert_eq!(e.notes().len(), 1);
}
