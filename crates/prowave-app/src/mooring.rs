//! Mooring, the grid settings beside the Snap mode of the Tracks area (Snap menu): Snap to Grid
//! on or off (Command-G), the length of a division (a whole note divided by 4 to 192, the
//! triplet ones among them), and whether a dragged region snaps by its start (Absolute Value) or
//! keeps its distance from the grid (Relative Value, the default).
//!
//! With Snap to Grid off, a drag, the Pencil and every other place in the Tracks area that snaps
//! goes to the tick (1/960 of a quarter note), as with the Ticks mode.
use crate::tracks_area::Snap;

/// The finest place anything goes to: a tick, 1/960 of a quarter note.
pub(crate) const TICK: f64 = 1.0 / 960.0;

/// The divisions the Snap menu offers: a whole note divided by this (1/4 to 1/192).
pub(crate) const DIVISIONS: [u16; 11] = [4, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mooring {
    /// Snap to Grid (Command-G). Off: everything goes to the tick.
    pub on: bool,
    /// The division: a whole note divided by this (16: sixteenth notes).
    pub division: u16,
    /// A dragged region that is off the grid keeps its distance from it. Off: its start goes to
    /// the grid.
    pub relative: bool,
}

impl Default for Mooring {
    fn default() -> Self {
        Self {
            on: true,
            division: 16,
            relative: true,
        }
    }
}

impl Mooring {
    /// One division in quarter notes (0.25 for sixteenth notes).
    pub(crate) fn division_beats(&self) -> f64 {
        4.0 / f64::from(self.division.max(1))
    }

    /// Whether lines `len` quarter notes apart are at least 12 points apart at `beat_px`.
    fn wide(beat_px: f32, len: f64) -> bool {
        f64::from(beat_px) * len >= 12.0
    }

    /// The step everything in the Tracks area snaps to under Snap mode `snap`, at `beat_px`
    /// points per quarter note, in a bar of `bpb` quarter notes whose beat is `unit`. Off: the
    /// tick. Division is this grid's division; Smart takes the finest of the division, the beat
    /// and the bar whose lines are at least 12 points apart.
    pub(crate) fn step(&self, snap: Snap, beat_px: f32, bpb: f64, unit: f64) -> f64 {
        if !self.on {
            return TICK;
        }
        let division = self.division_beats();
        match snap {
            Snap::Smart if Self::wide(beat_px, division) => division,
            Snap::Smart if Self::wide(beat_px, unit) => unit,
            Snap::Smart | Snap::Bar => bpb,
            Snap::Beat => unit,
            Snap::Division => division,
            Snap::Ticks => TICK,
        }
    }

    /// Whether snapping goes to bar lines (which follow the signatures, so are no fixed step).
    pub(crate) fn snaps_to_bars(&self, snap: Snap, beat_px: f32, unit: f64) -> bool {
        self.on
            && match snap {
                Snap::Bar => true,
                Snap::Smart => {
                    !Self::wide(beat_px, self.division_beats()) && !Self::wide(beat_px, unit)
                }
                _ => false,
            }
    }

    /// Where a dragged region whose start was `grabbed` lands when the pointer puts its start at
    /// `raw`, `snap` being the grid. Relative: it moves by whole grid steps from where it was;
    /// Absolute: its start goes to the grid.
    pub(crate) fn region_start(&self, raw: f64, grabbed: f64, snap: impl Fn(f64) -> f64) -> f64 {
        if self.relative {
            let off = grabbed - snap(grabbed);
            (snap(raw - off) + off).max(0.0)
        } else {
            snap(raw)
        }
    }
}

/// A division as the menu prints it ("1/16").
pub(crate) fn division_label(n: u16) -> String {
    format!("1/{n}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapped(step: f64) -> impl Fn(f64) -> f64 {
        move |b| (b / step).round() * step
    }

    #[test]
    fn a_division_is_a_whole_note_divided() {
        let mut m = Mooring::default();
        assert_eq!(m.division_beats(), 0.25);
        m.division = 192;
        assert!((m.division_beats() - 1.0 / 48.0).abs() < 1e-12);
        m.division = 12;
        assert!((m.division_beats() - 1.0 / 3.0).abs() < 1e-12, "a triplet");
        assert_eq!(division_label(4), "1/4");
        assert!(DIVISIONS.contains(&16) && DIVISIONS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn the_step_follows_the_mode_the_division_and_snap_to_grid() {
        let mut m = Mooring::default();
        // 4/4, 20 points a quarter note: a sixteenth is 5 points, a beat 20.
        assert_eq!(m.step(Snap::Smart, 20.0, 4.0, 1.0), 1.0);
        assert_eq!(m.step(Snap::Division, 20.0, 4.0, 1.0), 0.25);
        assert_eq!(m.step(Snap::Bar, 20.0, 4.0, 1.0), 4.0);
        assert!(!m.snaps_to_bars(Snap::Smart, 20.0, 1.0));
        assert!(m.snaps_to_bars(Snap::Smart, 5.0, 1.0));
        assert_eq!(
            m.step(Snap::Smart, 60.0, 4.0, 1.0),
            0.25,
            "zoomed in: the division"
        );
        // A coarser division is wide enough sooner.
        m.division = 4;
        assert_eq!(m.step(Snap::Smart, 20.0, 4.0, 1.0), 1.0);
        assert_eq!(m.step(Snap::Division, 20.0, 4.0, 1.0), 1.0);
        m.division = 8;
        assert_eq!(m.step(Snap::Smart, 30.0, 4.0, 1.0), 0.5);
        // Off: the tick, whatever the mode.
        m.on = false;
        for snap in Snap::ALL {
            assert_eq!(m.step(snap, 20.0, 4.0, 1.0), TICK);
            assert!(!m.snaps_to_bars(snap, 20.0, 1.0));
        }
    }

    #[test]
    fn relative_keeps_an_off_grid_region_off_the_grid_and_absolute_puts_it_on() {
        let snap = snapped(1.0);
        let mut m = Mooring::default();
        // A region at 2.3 dragged to where the pointer puts its start at 5.4: it moves by whole
        // steps and keeps its 0.3.
        let landed = m.region_start(5.4, 2.3, &snap);
        assert!((landed - 5.3).abs() < 1e-9, "{landed}");
        m.relative = false;
        assert_eq!(m.region_start(5.4, 2.3, &snap), 5.0);
        // Never before the start of the song.
        m.relative = true;
        assert!(m.region_start(-3.0, 2.3, &snap) >= 0.0);
    }
}
