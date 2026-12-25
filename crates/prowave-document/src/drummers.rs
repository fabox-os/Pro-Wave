//! The two drummers of a Drummer region and Follow Track: who plays (their start settings and
//! feel) and the kick drum following another track's rhythm, as Logic's Drummer can.
use crate::model::{Project, Region};
use crate::pattern::{drums, part_of, parts, DrumStyle, DrummerParams, Hit};

/// A drummer: the settings a region takes when they are picked, and how they play.
pub struct Drummer {
    pub name: &'static str,
    pub style: DrumStyle,
    pub complexity: u8,
    pub loudness: u8,
    pub fills: u8,
    /// How far behind the beat the snare sits, in quarter notes.
    pub lay_back: f64,
    /// The chance of a soft ghost note before or after a beat of the snare.
    pub ghosts: f32,
}

pub const DRUMMERS: [Drummer; 2] = [
    Drummer {
        name: "Marlo",
        style: DrumStyle::Rock,
        complexity: 50,
        loudness: 65,
        fills: 30,
        lay_back: 0.0,
        ghosts: 0.0,
    },
    Drummer {
        name: "Noor",
        style: DrumStyle::Funk,
        complexity: 55,
        loudness: 50,
        fills: 20,
        lay_back: 0.03,
        ghosts: 0.3,
    },
];

/// The drummer at `index`, or the first.
pub fn drummer(index: u8) -> &'static Drummer {
    DRUMMERS.get(usize::from(index)).unwrap_or(&DRUMMERS[0])
}

/// Hands the region to the drummer at `index`, with their settings.
pub fn pick(d: &mut DrummerParams, index: u8) {
    let who = drummer(index);
    d.drummer = index.min(DRUMMERS.len() as u8 - 1);
    d.style = who.style;
    d.swing = who.style.default_swing();
    d.complexity = who.complexity;
    d.loudness = who.loudness;
    d.fills = who.fills;
}

/// Makes the hits of a bar the drummer's: ghost notes, and the kick on `follow` (sixteenth
/// steps of the bar) when the followed track plays in it. `random` gives numbers in 0..1.
pub fn shape(
    hits: &mut Vec<Hit>,
    d: &DrummerParams,
    n16: usize,
    follow: &[usize],
    mut random: impl FnMut() -> f32,
) {
    let who = drummer(d.drummer);
    let vel = 30.0 + f32::from(d.loudness.min(100)) * 0.9;
    if who.ghosts > 0.0 && d.parts & parts::SNARE != 0 {
        for step in (3..n16).step_by(4) {
            let free = !hits
                .iter()
                .any(|h| h.step == step && part_of(h.pitch) == parts::SNARE);
            if free && random() < who.ghosts {
                hits.push(Hit {
                    step,
                    pitch: drums::SNARE,
                    vel: vel * 0.25,
                    len: 0.12,
                });
            }
        }
    }
    if !follow.is_empty() && d.parts & parts::KICK != 0 {
        hits.retain(|h| part_of(h.pitch) != parts::KICK);
        for &step in follow.iter().filter(|s| **s < n16) {
            hits.push(Hit {
                step,
                pitch: drums::KICK,
                vel: (vel + 4.0).min(127.0),
                len: 0.25,
            });
        }
    }
}

impl Project {
    /// The beats, from the start of region `r`, at which the track `d` follows starts a note
    /// while `r` plays. Empty when it follows none.
    pub fn follow_onsets(&self, r: &Region, d: &DrummerParams) -> Vec<f64> {
        let Some(name) = &d.follow else {
            return Vec::new();
        };
        let Some(track) = self.tracks.iter().find(|t| &t.name == name) else {
            return Vec::new();
        };
        let (from, len) = (self.region_start_beats(r), self.region_len_beats(r));
        let mut onsets: Vec<f64> = track
            .regions
            .iter()
            // A drummer does not follow a drummer, or two could follow each other for ever.
            .filter(|o| !o.params.mute && !is_drummer(o))
            .flat_map(|o| {
                let at = self.region_start_beats(o) - from;
                o.notes.iter().map(move |n| at + f64::from(n.start))
            })
            .filter(|b| *b > -0.125 && *b < len)
            .map(|b| b.max(0.0))
            .collect();
        onsets.sort_by(f64::total_cmp);
        onsets.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        onsets
    }
}

/// Whether the Drummer plays the region.
pub fn is_drummer(r: &Region) -> bool {
    matches!(
        r.generated.as_ref().map(|g| &g.source),
        Some(crate::model::Generator::Drummer(_))
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Generator, Note, TrackKind};

    fn drummer_region(p: &mut Project) -> (usize, usize) {
        let t = p.add_track(TrackKind::Drummer);
        let r = p.add_generated_region(t, true, 1.0).unwrap();
        (t, r)
    }

    fn set(p: &mut Project, t: usize, r: usize, change: impl FnOnce(&mut DrummerParams)) {
        let g = p.tracks[t].regions[r].generated.as_mut().unwrap();
        let Generator::Drummer(d) = &mut g.source else {
            panic!("not a drummer region");
        };
        change(d);
        p.regenerate(t, r);
    }

    fn kicks(p: &Project, t: usize, r: usize) -> Vec<f32> {
        p.tracks[t].regions[r]
            .notes
            .iter()
            .filter(|n| n.pitch == drums::KICK)
            .map(|n| n.start)
            .collect()
    }

    #[test]
    fn the_two_drummers_play_differently() {
        let mut p = Project::empty();
        let (t, r) = drummer_region(&mut p);
        let marlo = p.tracks[t].regions[r].notes.clone();
        set(&mut p, t, r, |d| pick(d, 1));
        let noor = &p.tracks[t].regions[r].notes;
        assert_ne!(&marlo, noor);
        // Noor lays the backbeat behind the beat.
        let late = |notes: &[Note]| {
            notes
                .iter()
                .any(|n| n.pitch == drums::SNARE && n.vel > 50 && (n.start - 1.03).abs() < 1e-3)
        };
        assert!(late(noor) && !late(&marlo));
    }

    #[test]
    fn the_kick_follows_the_tracks_notes_as_they_change() {
        let mut p = Project::empty();
        let bass = p.add_track(TrackKind::Instrument);
        p.tracks[bass].name = "Bass".into();
        let b = p.add_generated_region(bass, false, 1.0).unwrap();
        p.tracks[bass].regions[b].generated = None;
        let note = |start| Note {
            start,
            len: 0.25,
            pitch: 36,
            vel: 90,
            ..Note::default()
        };
        p.tracks[bass].regions[b].notes = vec![note(0.0), note(0.75), note(2.5)];
        let (t, r) = drummer_region(&mut p);
        set(&mut p, t, r, |d| d.follow = Some("Bass".into()));
        let first_bar: Vec<f32> = kicks(&p, t, r).into_iter().filter(|k| *k < 4.0).collect();
        assert_eq!(first_bar, [0.0, 0.75, 2.5]);
        // A bar the bass rests in keeps the drummer's own kick.
        assert!(kicks(&p, t, r).iter().any(|k| *k >= 4.0));
        // Editing the bass moves the kick.
        p.tracks[bass].regions[b].notes[1] = note(1.5);
        p.song_rev += 1;
        assert!(p.refresh_generated());
        assert_eq!(kicks(&p, t, r)[1], 1.5);
        // A followed track that is gone leaves the drummer on their own.
        set(&mut p, t, r, |d| d.follow = Some("Nobody".into()));
        // The own backbeat: the kick on the third beat.
        assert!(kicks(&p, t, r).contains(&2.0));
    }
}
