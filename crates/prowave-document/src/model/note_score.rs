//! How the Score Editor writes one note, where the user changed it from the automatic way.

/// A choice that is automatic until it is forced one way or the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Forced {
    #[default]
    Auto,
    Up,
    Down,
}

/// How a note is joined to its neighbours' beam.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Beaming {
    #[default]
    Default,
    Beamed,
    Unbeamed,
}

/// Which of the two names a black key is written with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Enharmonic {
    #[default]
    Default,
    Sharp,
    Flat,
}

/// What a score sign written over a region says.
#[derive(Clone, Debug, PartialEq)]
pub enum SignKind {
    Slur,
    Crescendo,
    Decrescendo,
    /// A dynamic mark such as `mf`: its index in [`DYNAMICS`].
    Dynamic(u8),
    Articulation(Articulation),
    Text(String),
}

/// The dynamic marks, soft to loud.
pub const DYNAMICS: [&str; 8] = ["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Articulation {
    Staccato,
    Accent,
    Tenuto,
    Marcato,
    Fermata,
}

/// A sign at `beat` beats from the region's start, `len` long for slurs and hairpins.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreSign {
    pub kind: SignKind,
    pub beat: f32,
    pub len: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct NoteScore {
    pub stem: Forced,
    pub tie: Forced,
    pub beam: Beaming,
    pub spelling: Enharmonic,
    /// Up forces syncopated writing (one tied value across beats), Down defeats it.
    pub syncopation: Forced,
    /// Up forces the played length to be read as a plain value, Down writes it as played.
    pub interpretation: Forced,
    /// Fingering, 1 to 5; 0 is none.
    pub finger: u8,
    /// Where the printed note sits from its place, in score points.
    pub dx: i8,
    pub dy: i8,
    /// Added to the stem's length, in score points.
    pub stem_len: i8,
}

impl NoteScore {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
