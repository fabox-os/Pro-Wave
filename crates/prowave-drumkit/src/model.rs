//! What a kit is: its pieces, their keys, their settings, the microphones and the presets.

/// Pieces of a kit.
pub const PIECES: usize = 8;
/// Models of every piece.
pub const MODELS: usize = 3;

/// A piece of the kit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Kick,
    Snare,
    HiHat,
    HighTom,
    MidTom,
    FloorTom,
    Crash,
    Ride,
}

impl Piece {
    pub const ALL: [Piece; PIECES] = [
        Piece::Kick,
        Piece::Snare,
        Piece::HiHat,
        Piece::HighTom,
        Piece::MidTom,
        Piece::FloorTom,
        Piece::Crash,
        Piece::Ride,
    ];

    /// The name shown.
    pub fn name(self) -> &'static str {
        match self {
            Piece::Kick => "Kick",
            Piece::Snare => "Snare",
            Piece::HiHat => "Hi-Hat",
            Piece::HighTom => "High Tom",
            Piece::MidTom => "Mid Tom",
            Piece::FloorTom => "Floor Tom",
            Piece::Crash => "Crash Cymbal",
            Piece::Ride => "Ride Cymbal",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// The key that previews the piece's first articulation.
    pub fn key(self) -> u8 {
        match self {
            Piece::Kick => 36,
            Piece::Snare => 38,
            Piece::HiHat => 42,
            Piece::HighTom => 48,
            Piece::MidTom => 45,
            Piece::FloorTom => 43,
            Piece::Crash => 49,
            Piece::Ride => 51,
        }
    }

    /// How many ways the piece can be struck.
    pub(crate) fn articulations(self) -> usize {
        match self {
            Piece::Snare | Piece::HiHat => 3,
            Piece::Ride => 2,
            _ => 1,
        }
    }
}

/// The names of the three models of `piece`.
pub fn model_names(piece: Piece) -> [&'static str; MODELS] {
    match piece {
        Piece::Kick => ["Deep", "Punchy", "Open"],
        Piece::Snare => ["Steel", "Wood", "Piccolo"],
        Piece::HiHat => ["Thin", "Heavy", "Crisp"],
        Piece::HighTom | Piece::MidTom | Piece::FloorTom => ["Maple", "Birch", "Vintage"],
        Piece::Crash => ["Thin", "Medium", "Dark"],
        Piece::Ride => ["Ping", "Dark", "Bright"],
    }
}

/// The piece and articulation a key plays (the General MIDI drum keys).
///
/// Articulations: snare 0 centre, 1 side stick, 2 rim shot; hi-hat 0 closed, 1 pedal, 2 open;
/// ride 0 bow, 1 bell; every other piece has one.
pub fn map_key(key: u8) -> Option<(Piece, usize)> {
    Some(match key {
        35 | 36 => (Piece::Kick, 0),
        38 => (Piece::Snare, 0),
        37 => (Piece::Snare, 1),
        40 => (Piece::Snare, 2),
        42 => (Piece::HiHat, 0),
        44 => (Piece::HiHat, 1),
        46 => (Piece::HiHat, 2),
        48 | 50 => (Piece::HighTom, 0),
        45 | 47 => (Piece::MidTom, 0),
        41 | 43 => (Piece::FloorTom, 0),
        49 | 57 => (Piece::Crash, 0),
        51 | 59 => (Piece::Ride, 0),
        53 => (Piece::Ride, 1),
        _ => return None,
    })
}

/// One piece's settings. The model is heard after the kit is rebuilt; the rest act at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PieceSettings {
    /// 0 to 2, see [`model_names`].
    pub model: u8,
    /// The close microphone's level, -60 to 6 dB.
    pub level_db: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,
    /// Semitones, -6 to 6.
    pub tune: f32,
    /// 0 (rings freely) to 1 (heavily muffled).
    pub damping: f32,
    pub mute: bool,
}

/// The microphones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MicSettings {
    /// Levels in dB, -60 (off) to 6.
    pub close_db: f32,
    pub overhead_db: f32,
    pub room_db: f32,
    pub bleed_db: f32,
    /// The room, 0 (tiny and dead) to 1 (large and live).
    pub room_size: f32,
    /// How high the overheads are, 0 to 1: later and wider.
    pub overhead_height: f32,
}

/// A whole kit's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KitSettings {
    pub pieces: [PieceSettings; PIECES],
    pub mics: MicSettings,
}

/// The kits that come ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KitPreset {
    Studio,
    Rock,
    Jazz,
    Dry,
}

impl KitPreset {
    pub const ALL: [KitPreset; 4] = [
        KitPreset::Studio,
        KitPreset::Rock,
        KitPreset::Jazz,
        KitPreset::Dry,
    ];

    pub fn name(self) -> &'static str {
        match self {
            KitPreset::Studio => "Studio Kit",
            KitPreset::Rock => "Rock Kit",
            KitPreset::Jazz => "Jazz Kit",
            KitPreset::Dry => "Dry Kit",
        }
    }

    pub fn settings(self) -> KitSettings {
        // Where each piece sits from the drummer's point of view.
        const PAN: [f32; PIECES] = [0.0, -0.05, -0.45, -0.2, 0.15, 0.45, -0.6, 0.6];
        let mut pieces = PAN.map(|pan| PieceSettings {
            model: 0,
            level_db: 0.0,
            pan,
            tune: 0.0,
            damping: 0.15,
            mute: false,
        });
        let mut mics = MicSettings {
            close_db: 0.0,
            overhead_db: -6.0,
            room_db: -12.0,
            bleed_db: -18.0,
            room_size: 0.4,
            overhead_height: 0.5,
        };
        match self {
            KitPreset::Studio => {}
            KitPreset::Rock => {
                pieces[Piece::Kick.index()].model = 1;
                pieces[Piece::Snare.index()].model = 1;
                pieces[Piece::HiHat.index()].model = 1;
                pieces[Piece::Crash.index()].model = 1;
                for p in &mut pieces {
                    p.tune = -1.0;
                }
                (mics.room_db, mics.room_size, mics.bleed_db) = (-6.0, 0.75, -15.0);
            }
            KitPreset::Jazz => {
                pieces[Piece::Kick.index()].model = 2;
                pieces[Piece::Ride.index()].model = 1;
                pieces[Piece::HighTom.index()].model = 2;
                pieces[Piece::MidTom.index()].model = 2;
                pieces[Piece::FloorTom.index()].model = 2;
                for p in &mut pieces {
                    (p.tune, p.damping) = (2.0, 0.05);
                }
                pieces[Piece::Kick.index()].level_db = -4.0;
                (mics.overhead_db, mics.room_db, mics.room_size) = (-2.0, -10.0, 0.55);
            }
            KitPreset::Dry => {
                for p in &mut pieces {
                    p.damping = 0.6;
                }
                pieces[Piece::Snare.index()].model = 2;
                (mics.overhead_db, mics.room_db, mics.bleed_db) = (-12.0, -60.0, -40.0);
                mics.room_size = 0.1;
            }
        }
        KitSettings { pieces, mics }
    }
}

fn range(v: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        default
    }
}

impl PieceSettings {
    /// Put into range.
    pub fn clamped(self) -> Self {
        Self {
            model: self.model.min(MODELS as u8 - 1),
            level_db: range(self.level_db, -60.0, 6.0, 0.0),
            pan: range(self.pan, -1.0, 1.0, 0.0),
            tune: range(self.tune, -6.0, 6.0, 0.0),
            damping: range(self.damping, 0.0, 1.0, 0.15),
            mute: self.mute,
        }
    }
}

impl MicSettings {
    /// Put into range.
    pub fn clamped(self) -> Self {
        Self {
            close_db: range(self.close_db, -60.0, 6.0, 0.0),
            overhead_db: range(self.overhead_db, -60.0, 6.0, -6.0),
            room_db: range(self.room_db, -60.0, 6.0, -12.0),
            bleed_db: range(self.bleed_db, -60.0, 6.0, -18.0),
            room_size: range(self.room_size, 0.0, 1.0, 0.4),
            overhead_height: range(self.overhead_height, 0.0, 1.0, 0.5),
        }
    }
}

impl KitSettings {
    pub fn clamped(self) -> Self {
        Self {
            pieces: self.pieces.map(PieceSettings::clamped),
            mics: self.mics.clamped(),
        }
    }
}

impl Default for KitSettings {
    fn default() -> Self {
        KitPreset::Studio.settings()
    }
}
