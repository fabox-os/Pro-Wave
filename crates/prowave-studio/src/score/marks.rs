//! What the Score draws, as shapes in points: each interface paints them with its own colours.
use crate::piano_roll::Area;

/// What a mark is, so that each interface gives it a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// Notes, clefs, signatures and signs.
    Note,
    /// Staff and bar lines.
    Staff,
    /// Bar numbers and the hint.
    Dim,
    /// The names of the Chord track.
    Chord,
    Playhead,
    /// The ground of a page's ruler, and what is written on it.
    Ruler,
    RulerTick,
    RulerText,
}

/// Where a text sits against its point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    LeftCenter,
    Center,
    RightCenter,
    RightBottom,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Rect(Area),
    Line {
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
    },
    Polyline {
        points: Vec<(f32, f32)>,
        width: f32,
    },
    /// A cubic curve.
    Curve {
        points: [(f32, f32); 4],
        width: f32,
    },
    Circle {
        at: (f32, f32),
        radius: f32,
    },
    /// Filled, or an outline `stroke` points wide.
    Oval {
        at: (f32, f32),
        rx: f32,
        ry: f32,
        stroke: Option<f32>,
    },
    Text {
        at: (f32, f32),
        align: Align,
        size: f32,
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub shape: Shape,
    pub ink: Ink,
    /// Kept right of the clefs: it scrolls under them.
    pub clipped: bool,
}

/// The marks of a frame, in the order they are painted.
#[derive(Default)]
pub struct Marks {
    pub list: Vec<Mark>,
    /// Whether what is added now scrolls under the clefs.
    pub clipped: bool,
}

impl Marks {
    pub fn add(&mut self, shape: Shape, ink: Ink) {
        let clipped = self.clipped;
        self.list.push(Mark {
            shape,
            ink,
            clipped,
        });
    }

    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, ink: Ink) {
        self.add(Shape::Line { from, to, width }, ink);
    }

    pub fn curve(&mut self, points: [(f32, f32); 4], width: f32) {
        self.add(Shape::Curve { points, width }, Ink::Note);
    }

    pub fn dot(&mut self, at: (f32, f32), radius: f32) {
        self.add(Shape::Circle { at, radius }, Ink::Note);
    }

    pub fn text(&mut self, at: (f32, f32), align: Align, size: f32, text: String, ink: Ink) {
        self.add(
            Shape::Text {
                at,
                align,
                size,
                text,
            },
            ink,
        );
    }
}
