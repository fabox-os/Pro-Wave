//! Time signatures, and the positions in bars and in time that follow from them.
use super::*;

/// `sig` with one half moved by `steps`: the numerator runs 1-99, the denominator through the
/// powers of two 1-64; both stop at their ends.
fn stepped_signature(sig: (u8, u8), part: SigPart, steps: i32) -> (u8, u8) {
    match part {
        SigPart::Numerator => ((i32::from(sig.0) + steps).clamp(1, 99) as u8, sig.1),
        SigPart::Denominator => {
            let at = SIGNATURE_DENOMINATORS
                .iter()
                .position(|d| *d == sig.1)
                .unwrap_or(2);
            let last = SIGNATURE_DENOMINATORS.len() as i32 - 1;
            let to = (at as i32 + steps).clamp(0, last) as usize;
            (sig.0, SIGNATURE_DENOMINATORS[to])
        }
    }
}

/// A time-signature change on the Signature track: `num/den` from the start of the 1-based
/// `bar` (always 2 or later; bar 1 is [`Project::sig`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SigChange {
    pub bar: u32,
    pub num: u8,
    pub den: u8,
}

/// The signature track seen from outside the [`Project`]: the first bar's signature and the
/// changes after it, with the bar maths. Copy it from [`Project::sigs`]; [`SigRef::to_owned`]
/// gives a copy that does not borrow the project.
#[derive(Clone, Copy)]
pub struct SigRef<'a> {
    pub first: (u8, u8),
    pub changes: &'a [SigChange],
}

/// [`SigRef`] that owns its changes, to move into closures while the project is edited.
#[derive(Clone, Debug, PartialEq)]
pub struct SigOwned {
    pub first: (u8, u8),
    pub changes: Vec<SigChange>,
}

impl SigOwned {
    pub fn as_ref(&self) -> SigRef<'_> {
        SigRef {
            first: self.first,
            changes: &self.changes,
        }
    }
}

impl SigRef<'_> {
    pub fn to_owned(self) -> SigOwned {
        SigOwned {
            first: self.first,
            changes: self.changes.to_vec(),
        }
    }

    pub fn signature_of_bar(self, bar0: u32) -> (u8, u8) {
        let n = self.changes.partition_point(|c| c.bar <= bar0 + 1);
        n.checked_sub(1)
            .map_or(self.first, |i| (self.changes[i].num, self.changes[i].den))
    }

    pub fn bar_len(self, bar0: u32) -> f64 {
        let (num, den) = self.signature_of_bar(bar0);
        num.max(1) as f64 * unit_of(den)
    }

    pub fn bar_to_beats(self, bar0: f64) -> f64 {
        let bar0 = bar0.max(0.0);
        let (mut beats, mut at, mut len) = (0.0, 0.0, self.bar_len(0));
        for c in self.changes {
            let start = (c.bar - 1) as f64;
            if start >= bar0 {
                break;
            }
            beats += (start - at) * len;
            at = start;
            len = c.num.max(1) as f64 * unit_of(c.den);
        }
        beats + (bar0 - at) * len
    }

    pub fn beats_to_bar(self, beats: f64) -> f64 {
        let beats = beats.max(0.0);
        let (mut at_beats, mut at, mut len) = (0.0, 0.0, self.bar_len(0));
        for c in self.changes {
            let start = (c.bar - 1) as f64;
            let start_beats = at_beats + (start - at) * len;
            if start_beats > beats {
                break;
            }
            at_beats = start_beats;
            at = start;
            len = c.num.max(1) as f64 * unit_of(c.den);
        }
        at + (beats - at_beats) / len
    }

    pub fn beat_unit_at(self, beats: f64) -> f64 {
        unit_of(self.signature_of_bar(self.beats_to_bar(beats) as u32).1)
    }

    pub fn bar_len_at(self, beats: f64) -> f64 {
        self.bar_len(self.beats_to_bar(beats) as u32)
    }

    pub fn bar_start(self, beats: f64) -> f64 {
        self.bar_to_beats(self.beats_to_bar(beats).floor())
    }

    pub fn next_bar_start(self, beats: f64) -> f64 {
        self.bar_to_beats(self.beats_to_bar(beats).floor() + 1.0)
    }

    /// The bar line nearest to `beats`.
    pub fn nearest_bar_line(self, beats: f64) -> f64 {
        self.bar_to_beats(self.beats_to_bar(beats).round())
    }

    pub fn bars_in(self, from: f64, to: f64) -> Vec<BarInfo> {
        let first = self.beats_to_bar(from.max(0.0)).floor() as u32;
        let mut out = Vec::new();
        for bar0 in first..first.saturating_add(4096) {
            let start = self.bar_to_beats(bar0 as f64);
            if start > to {
                break;
            }
            let (num, den) = self.signature_of_bar(bar0);
            out.push(BarInfo {
                bar0,
                start,
                num,
                unit: unit_of(den),
            });
        }
        out
    }
}

/// One bar of the song, for drawing grids and rulers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarInfo {
    /// 0-based bar number.
    pub bar0: u32,
    /// Where it starts, in quarter notes.
    pub start: f64,
    /// Beats in the bar (the signature's numerator).
    pub num: u8,
    /// Quarter notes in one beat of the bar.
    pub unit: f64,
}

/// The last bar a signature change may start at.
pub const MAX_SIG_BAR: u32 = 9999;

/// Length of one signature beat in quarter notes: 1 for x/4, 0.5 for x/8, 2 for x/2. An
/// invalid denominator counts as 4.
fn unit_of(den: u8) -> f64 {
    match den {
        d @ (1 | 2 | 4 | 8 | 16 | 32 | 64) => 4.0 / d as f64,
        _ => 1.0,
    }
}

/// `den` if a time signature can have it, else 4.
fn valid_denominator(den: u8) -> u8 {
    if SIGNATURE_DENOMINATORS.contains(&den) {
        den
    } else {
        4
    }
}

/// The beat lengths a time signature can have (its denominator), as Logic offers them.
pub const SIGNATURE_DENOMINATORS: [u8; 7] = [1, 2, 4, 8, 16, 32, 64];

/// One half of a time signature.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SigPart {
    Numerator,
    Denominator,
}

impl Project {
    /// The signature track as a borrowed view with the bar maths on it.
    pub fn sigs(&self) -> SigRef<'_> {
        SigRef {
            first: self.sig,
            changes: &self.sig_changes,
        }
    }

    /// Time signature of the 0-based bar `bar0`.
    pub fn signature_of_bar(&self, bar0: u32) -> (u8, u8) {
        self.sigs().signature_of_bar(bar0)
    }

    /// Quarter notes in the 0-based bar `bar0`: 4 for 4/4, 3 for 6/8 and 3/4, 3.5 for 7/8.
    pub fn bar_len(&self, bar0: u32) -> f64 {
        self.sigs().bar_len(bar0)
    }

    /// Quarter notes from the start of the song to the start of the 0-based bar `bar0`, which
    /// may be fractional (half a bar in is `bar0 = n + 0.5`). Positions ("beats" elsewhere in
    /// the app) are quarter notes, as in the engine's tempo map and Logic, whatever the
    /// signature.
    pub fn bar_to_beats(&self, bar0: f64) -> f64 {
        self.sigs().bar_to_beats(bar0)
    }

    /// The 0-based bar (with a fraction) that the position `beats` is in; the inverse of
    /// [`Project::bar_to_beats`].
    pub fn beats_to_bar(&self, beats: f64) -> f64 {
        self.sigs().beats_to_bar(beats)
    }

    /// Every bar that overlaps `from..=to` (quarter notes), in order. At most 4096 are given,
    /// so a huge range cannot hang a screen redraw.
    pub fn bars_in(&self, from: f64, to: f64) -> Vec<BarInfo> {
        self.sigs().bars_in(from, to)
    }

    /// Length of one signature beat (in quarter notes) at the position `beats`: 1 in x/4, 0.5
    /// in x/8, 2 in x/2.
    pub fn beat_unit_at(&self, beats: f64) -> f64 {
        self.sigs().beat_unit_at(beats)
    }

    /// Quarter notes in the bar the position `beats` is in.
    pub fn bar_len_at(&self, beats: f64) -> f64 {
        self.sigs().bar_len_at(beats)
    }

    /// Start of the bar that holds `beats`.
    pub fn bar_start(&self, beats: f64) -> f64 {
        self.sigs().bar_start(beats)
    }

    /// Start of the bar after the one that holds `beats`.
    pub fn next_bar_start(&self, beats: f64) -> f64 {
        self.sigs().next_bar_start(beats)
    }

    /// Sets the signature from the 1-based `bar` on and returns whether anything changed. Bar 1
    /// is the song's own signature. Regions sit on bars, so this moves them in time: the song
    /// revision is bumped to have the engine reposition them.
    pub fn set_signature_from(&mut self, bar: u32, sig: (u8, u8)) -> bool {
        let bar = bar.clamp(1, MAX_SIG_BAR);
        let sig = (sig.0.clamp(1, 99), valid_denominator(sig.1));
        let before = (self.sig, self.sig_changes.clone());
        let change = SigChange {
            bar,
            num: sig.0,
            den: sig.1,
        };
        if bar == 1 {
            self.sig = sig;
        } else {
            match self.sig_changes.binary_search_by_key(&bar, |c| c.bar) {
                Ok(i) => self.sig_changes[i] = change,
                Err(i) => self.sig_changes.insert(i, change),
            }
        }
        self.tidy_signatures();
        let changed = (self.sig, self.sig_changes.clone()) != before;
        if changed {
            self.song_rev += 1;
        }
        changed
    }

    /// Removes the signature change that starts at the 1-based `bar` (not bar 1 itself).
    pub fn remove_signature_at(&mut self, bar: u32) -> bool {
        let before = self.sig_changes.len();
        self.sig_changes.retain(|c| c.bar != bar);
        let changed = self.sig_changes.len() != before;
        if changed {
            self.song_rev += 1;
        }
        changed
    }

    /// Sorts the signature changes, fixes invalid values, and drops any at bar 1 or beyond
    /// [`MAX_SIG_BAR`] or a second one on the same bar.
    pub fn tidy_signatures(&mut self) {
        self.sig = (self.sig.0.clamp(1, 99), valid_denominator(self.sig.1));
        self.sig_changes
            .retain(|c| (2..=MAX_SIG_BAR).contains(&c.bar));
        self.sig_changes.sort_by_key(|c| c.bar);
        self.sig_changes.dedup_by_key(|c| c.bar);
        for c in &mut self.sig_changes {
            c.num = c.num.clamp(1, 99);
            c.den = valid_denominator(c.den);
        }
    }

    /// Moves one half of the time signature by `steps` (up is positive) and returns whether it
    /// changed. The numerator runs 1-99, the denominator through the powers of two 1-64; both
    /// stop at their ends. Regions sit on bars, so a change moves them in time: the song
    /// revision is bumped to have the engine reposition them.
    pub fn step_signature(&mut self, part: SigPart, steps: i32) -> bool {
        self.set_signature_from(1, stepped_signature(self.sig, part, steps))
    }

    /// [`Project::step_signature`] for the signature in force at the 0-based bar `bar0`: the
    /// change that holds there (or the song's own) is the one that moves.
    pub fn step_signature_at(&mut self, bar0: u32, part: SigPart, steps: i32) -> bool {
        let from = self
            .sig_changes
            .iter()
            .rev()
            .find(|c| c.bar <= bar0 + 1)
            .map_or(1, |c| c.bar);
        let now = self.signature_of_bar(bar0);
        self.set_signature_from(from, stepped_signature(now, part, steps))
    }

    /// Logic-style position for a beat: (bar, beat, division, tick), all 1-based, where
    /// "beat" is the signature's beat (an eighth in 6/8), divisions are 16th notes and there
    /// are 240 ticks per division.
    pub fn bbdt(&self, beats: f64) -> (u32, u32, u32, u32) {
        let beats = beats.max(0.0);
        let bar0 = self.beats_to_bar(beats) as u32;
        let unit = unit_of(self.signature_of_bar(bar0).1);
        let bar = bar0 + 1;
        let in_beats = (beats - self.bar_to_beats(bar0 as f64)).max(0.0) / unit;
        let beat = in_beats as u32 + 1;
        let divs = (unit * 4.0).max(1.0);
        let sixteenths = in_beats.fract() * divs;
        let div = sixteenths as u32 + 1;
        let tick = (sixteenths.fract() * 240.0) as u32 + 1;
        (bar, beat, div, tick)
    }

    pub fn bar_beat_tick(&self) -> (u32, u32, u32) {
        let beats = self.position_beats.max(0.0);
        let bar0 = self.beats_to_bar(beats) as u32;
        let unit = unit_of(self.signature_of_bar(bar0).1);
        let bar = bar0 + 1;
        let in_beats = (beats - self.bar_to_beats(bar0 as f64)).max(0.0) / unit;
        let beat = in_beats as u32 + 1;
        let tick = (in_beats.fract() * 960.0) as u32;
        (bar, beat, tick)
    }

    /// The project start time, in frames of the SMPTE frame rate.
    pub fn smpte_offset_frames(&self) -> i64 {
        let [h, m, s, f] = self.smpte_start;
        self.smpte_rate.frames_of(prowave_engine::Smpte {
            h,
            m,
            s,
            f,
            subframe: 0,
        })
    }

    /// The SMPTE time of `beat` as Logic's display shows it: `hh:mm:ss:ff.ss`, 80 subframes
    /// to a frame, with a `;` before the frames in drop frame. It follows every tempo change
    /// and curve.
    pub fn timecode_at(&self, beat: f64) -> String {
        let rate = self.smpte_rate;
        let frames =
            self.tempo_map()
                .smpte_frames_at(beat.max(0.0), rate, self.smpte_offset_frames());
        let t = rate.smpte_of_frames(frames);
        // The same rounding the label got, so a position on a frame shows `.00`.
        let whole = (frames * 1e6).round() / 1e6;
        let sub = ((whole - whole.floor()) * 80.0) as u32;
        let sep = if rate.is_drop_frame() { ';' } else { ':' };
        format!("{:02}:{:02}:{:02}{sep}{:02}.{sub:02}", t.h, t.m, t.s, t.f)
    }

    /// [`Project::timecode_at`] the playhead.
    pub fn timecode(&self) -> String {
        self.timecode_at(self.position_beats)
    }
}
