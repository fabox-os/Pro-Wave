//! What the clicks on the grid do: which cell of each row plays, which one is queued and at
//! what beat it takes over.
use super::cell;
use super::Mode;
pub use crate::model::Project;
use prowave_engine::live::Remix;

/// The time before a grid point in which a click is too late for it, in seconds: the command
/// still has to reach the engine.
const MARGIN_SECONDS: f64 = 0.03;

/// What a row is queued to do, and when (in beats).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Queued {
    Start { scene: u8, at: f64 },
    Stop { at: f64 },
}

impl Queued {
    fn at(self) -> f64 {
        match self {
            Queued::Start { at, .. } | Queued::Stop { at } => at,
        }
    }
}

/// One track's row.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Row {
    /// The scene playing and the beat it started at.
    pub playing: Option<(u8, f64)>,
    pub queued: Option<Queued>,
    /// The track plays the grid, not its regions.
    pub owned: bool,
}

/// What the engine is to be told.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Launch { row: usize, scene: u8, at: f64 },
    Stop { row: usize, at: f64 },
    Release { row: usize },
}

/// A change in what a row plays, for the performance recording: from beat `at` on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Change {
    pub row: usize,
    pub scene: Option<u8>,
    pub at: f64,
}

impl Row {
    /// The cell waiting to start, as `playing` holds it.
    pub fn queued_start(&self) -> Option<(u8, f64)> {
        match self.queued {
            Some(Queued::Start { scene, at }) => Some((scene, at)),
            _ => None,
        }
    }
}

/// The state of the grid while the app runs.
#[derive(Default)]
pub struct State {
    pub open: bool,
    pub rows: Vec<Row>,
    /// Commands not yet with the engine.
    pub ops: Vec<Op>,
    /// What started and stopped since the recording last looked.
    pub changes: Vec<Change>,
    /// The cell whose button is held.
    pub held: Option<(usize, u8)>,
    pub remix: Remix,
    /// A pad keeps its effect when the button is released.
    pub latch: bool,
    /// The scene the key commands work on (the column lit in the grid).
    pub focus: u8,
    /// Cells drawn twice as wide.
    pub wide: bool,
    /// Audio files being made ready for cells.
    pub jobs: Vec<super::add::CellJob>,
    pub feed: super::feed::Feed,
    pub take: Option<super::record::Take>,
}

impl State {
    pub fn row(&self, track: usize) -> Row {
        self.rows.get(track).copied().unwrap_or_default()
    }

    fn row_mut(&mut self, track: usize) -> &mut Row {
        if self.rows.len() <= track {
            self.rows.resize(track + 1, Row::default());
        }
        &mut self.rows[track]
    }

    /// Whether any row plays or is about to.
    pub fn running(&self) -> bool {
        self.rows
            .iter()
            .any(|r| r.playing.is_some() || r.queued.is_some())
    }

    /// Whether any track plays the grid instead of its regions.
    pub fn owns_tracks(&self) -> bool {
        self.rows.iter().any(|r| r.owned)
    }

    /// With the grid hidden nothing is held, and no pad stays on.
    pub fn let_go(&mut self, p: &Project) {
        self.release(p);
        self.remix = Default::default();
    }

    /// Forgets what plays (another project was opened): the engine is told to let go.
    pub fn reset(&mut self) {
        let owned = self.rows.iter().enumerate().filter(|(_, r)| r.owned);
        let ops = owned.map(|(row, _)| Op::Release { row }).collect();
        *self = Self {
            open: self.open,
            ops,
            feed: std::mem::take(&mut self.feed),
            ..Self::default()
        };
    }

    /// A new audio engine knows nothing of what was sent to the last one.
    pub fn engine_changed(&mut self) {
        self.feed = super::feed::Feed::default();
        self.rows.clear();
        self.ops.clear();
    }

    /// The beat a change asked for now takes effect.
    fn at(p: &Project) -> f64 {
        let now = p.position_beats;
        let margin = if p.playing {
            MARGIN_SECONDS * f64::from(p.tempo_at(now)) / 60.0
        } else {
            0.0
        };
        p.live.quantize.next(p, now + margin)
    }

    fn start(&mut self, p: &mut Project, track: usize, scene: u8, at: f64) {
        let row = self.row_mut(track);
        row.queued = Some(Queued::Start { scene, at });
        row.owned = true;
        self.ops
            .retain(|op| !matches!(op, Op::Launch { row, .. } if *row == track));
        self.ops.push(Op::Launch {
            row: track,
            scene,
            at,
        });
        // As in Logic, starting a cell starts the project.
        p.playing = true;
    }

    /// Stops a row at the next grid point.
    pub fn stop(&mut self, p: &Project, track: usize) {
        let row = self.row(track);
        if row.playing.is_none() && row.queued.is_none() {
            return;
        }
        let at = Self::at(p);
        self.row_mut(track).queued = Some(Queued::Stop { at });
        self.ops
            .retain(|op| !matches!(op, Op::Launch { row, .. } if *row == track));
        self.ops.push(Op::Stop { row: track, at });
    }

    /// The mouse button goes down on a cell.
    pub fn press(&mut self, p: &mut Project, track: usize, scene: u8) {
        let Some(mode) = cell(p, track, scene).map(|c| c.mode) else {
            return;
        };
        self.held = Some((track, scene));
        let row = self.row(track);
        let on = match row.queued {
            Some(Queued::Start { scene: queued, .. }) => queued == scene,
            Some(Queued::Stop { .. }) => false,
            None => row.playing.is_some_and(|(playing, _)| playing == scene),
        };
        if on && mode == Mode::StartStop {
            self.stop(p, track);
        } else {
            let at = Self::at(p);
            self.start(p, track, scene, at);
        }
    }

    /// The mouse button comes up again.
    pub fn release(&mut self, p: &Project) {
        let Some((track, scene)) = self.held.take() else {
            return;
        };
        if cell(p, track, scene).is_some_and(|c| c.mode == Mode::Momentary) {
            self.stop(p, track);
        }
    }

    /// Starts a column: every row with a cell in it starts that cell, the others stop.
    pub fn start_scene(&mut self, p: &mut Project, scene: u8) {
        // One beat for the whole column, taken before its first cell starts the transport.
        let at = Self::at(p);
        for track in 0..p.tracks.len() {
            if cell(p, track, scene).is_some() {
                self.start(p, track, scene, at);
            } else {
                self.stop(p, track);
            }
        }
    }

    pub fn stop_all(&mut self, p: &Project) {
        for track in 0..self.rows.len() {
            self.stop(p, track);
        }
    }

    /// Gives every track back to its regions, at once.
    pub fn back_to_tracks(&mut self, p: &Project) {
        let now = p.position_beats;
        for (track, row) in self.rows.iter_mut().enumerate() {
            if row.playing.is_some() {
                self.changes.push(Change {
                    row: track,
                    scene: None,
                    at: now,
                });
            }
            if row.owned {
                self.ops.push(Op::Release { row: track });
            }
            *row = Row::default();
        }
    }

    /// Takes effect what is due at the playhead, and ends the loops played once.
    pub fn advance(&mut self, p: &Project) {
        if !p.playing {
            return;
        }
        let now = p.position_beats;
        for (track, row) in self.rows.iter_mut().enumerate() {
            if let Some(queued) = row.queued.filter(|q| q.at() <= now + 1e-6) {
                row.queued = None;
                row.playing = match queued {
                    Queued::Start { scene, at } => Some((scene, at)),
                    Queued::Stop { .. } => None,
                };
                self.changes.push(Change {
                    row: track,
                    scene: row.playing.map(|(scene, _)| scene),
                    at: queued.at(),
                });
            }
            let Some((scene, at)) = row.playing else {
                continue;
            };
            let once = cell(p, track, scene)
                .filter(|c| c.mode == Mode::OneShot)
                .map(|c| at + c.beats);
            if let Some(end) = once.filter(|end| *end <= now) {
                row.playing = None;
                self.changes.push(Change {
                    row: track,
                    scene: None,
                    at: end,
                });
            }
        }
    }
}
