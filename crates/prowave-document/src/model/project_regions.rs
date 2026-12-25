//! Where the regions of a project lie, and making and remaking them.
use super::*;

impl Project {
    /// The fades region `ri` of track `ti` really has, in quarter notes: its own, or longer
    /// where it crosses another audio region. A region with `crossfade` that starts inside an
    /// earlier region fades in over the overlap, and that earlier region fades out over it
    /// (when the later one reaches at least as far).
    pub fn effective_fades(&self, ti: usize, ri: usize) -> (f32, f32) {
        let Some(track) = self.tracks.get(ti) else {
            return (0.0, 0.0);
        };
        let Some(r) = track.regions.get(ri) else {
            return (0.0, 0.0);
        };
        let (mut fade_in, mut fade_out) = (r.params.fade_in as f64, r.params.fade_out as f64);
        if track.kind == TrackKind::Audio {
            let (s, e) = (self.region_start_beats(r), self.region_end_beats(r));
            for (j, o) in track.regions.iter().enumerate() {
                if j == ri || o.params.mute || o.audio.is_none() {
                    continue;
                }
                let (os, oe) = (self.region_start_beats(o), self.region_end_beats(o));
                if r.params.crossfade && os < s && s < oe {
                    fade_in = fade_in.max(oe.min(e) - s);
                }
                if o.params.crossfade && s < os && os < e && oe >= e {
                    fade_out = fade_out.max(e - os);
                }
            }
        }
        (fade_in as f32, fade_out as f32)
    }

    /// The audio edits of region `ri` of track `ti` as the engine applies them: the region's
    /// own plus its crossfades.
    pub fn clip_edit_of(&self, ti: usize, ri: usize) -> prowave_engine::ClipEdit {
        let mut edit = self.tracks[ti].regions[ri].params.clip_edit();
        let (fade_in, fade_out) = self.effective_fades(ti, ri);
        edit.fade_in_beats = fade_in as f64;
        edit.fade_out_beats = fade_out as f64;
        edit
    }

    /// Where a region starts, in quarter notes.
    pub fn region_start_beats(&self, r: &Region) -> f64 {
        self.bar_to_beats(r.start_bar as f64 - 1.0)
    }

    /// Where a region ends, in quarter notes.
    pub fn region_end_beats(&self, r: &Region) -> f64 {
        self.bar_to_beats(r.start_bar as f64 - 1.0 + r.len_bars as f64)
    }

    /// Where a region's loop ends, in quarter notes: its own end when it does not loop.
    pub fn region_loop_end_beats(&self, r: &Region) -> f64 {
        self.region_end_beats(r) + f64::from(r.params.loop_beats.max(0.0))
    }

    /// The repeats of a looped region, each as the beat it starts at and how long of it plays in
    /// quarter notes: whole copies, then a shorter last one when the loop ends part way through
    /// a copy. Empty when the region does not loop.
    pub fn loop_repeats(&self, r: &Region) -> Vec<(f64, f64)> {
        const MOST: usize = 4096;
        let len = self.region_len_beats(r);
        let total = f64::from(r.params.loop_beats.max(0.0));
        let mut out = Vec::new();
        if len <= 1e-6 || total <= 1e-6 {
            return out;
        }
        let start = self.region_start_beats(r);
        let mut done = 0.0;
        while total - done > 1e-6 && out.len() < MOST {
            out.push((start + len + done, len.min(total - done)));
            done += len;
        }
        out
    }

    /// How long a region is, in quarter notes.
    pub fn region_len_beats(&self, r: &Region) -> f64 {
        self.region_end_beats(r) - self.region_start_beats(r)
    }

    /// The bars `r` covers, for making the notes of a generated region: each one's length in
    /// quarter notes and signature, the last cut off where the region ends.
    pub fn region_bars(&self, r: &Region) -> Vec<BarSpec> {
        let len = self.region_len_beats(r);
        let (mut at, mut covered) = (self.region_start_beats(r), 0.0f64);
        let mut bars = Vec::new();
        while covered < len - 1e-9 && bars.len() < MAX_GENERATED_BARS {
            let bar0 = self.beats_to_bar(at + 1e-9).floor().max(0.0) as u32;
            let (num, den) = self.signature_of_bar(bar0);
            let full = self.bar_len(bar0);
            bars.push(BarSpec {
                beats: full.min(len - covered),
                num,
                den,
            });
            covered += full;
            at += full;
        }
        bars
    }

    /// What a generated region's notes are made for: a number that changes with the bars the
    /// region covers (their lengths and signatures), and so with its length, and with the notes
    /// a drummer follows.
    pub fn generated_key(&self, r: &Region) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |word: u64| {
            hash = (hash ^ word).wrapping_mul(0x0000_0100_0000_01b3);
        };
        for bar in self.region_bars(r) {
            mix(bar.beats.to_bits());
            mix(u64::from(bar.num) << 8 | u64::from(bar.den));
        }
        if let Some(Generator::Drummer(d)) = r.generated.as_ref().map(|g| &g.source) {
            for beat in self.follow_onsets(r, d) {
                mix(beat.to_bits());
            }
        }
        hash
    }

    /// Makes the notes of the generated region `ri` of track `ti` again from its settings and
    /// tells the engine.
    pub fn regenerate(&mut self, ti: usize, ri: usize) {
        let Some(r) = self.tracks.get(ti).and_then(|t| t.regions.get(ri)) else {
            return;
        };
        let Some(generated) = &r.generated else {
            return;
        };
        let notes = match &generated.source {
            Generator::Pattern(p) => p.notes(self.region_len_beats(r)),
            Generator::Drummer(d) => {
                drummer_notes(d, &self.region_bars(r), &self.follow_onsets(r, d))
            }
        };
        let key = self.generated_key(r);
        let region = &mut self.tracks[ti].regions[ri];
        region.notes = notes;
        if let Some(g) = region.generated.as_mut() {
            g.made_for = key;
        }
        self.song_rev += 1;
    }

    /// Makes the notes of every generated region whose bars changed (it was lengthened, or a
    /// signature changed under it). Returns whether any was.
    pub fn refresh_generated(&mut self) -> bool {
        let rev = self.song_rev;
        let (mut stale, mut fresh) = (Vec::new(), Vec::new());
        for (ti, t) in self.tracks.iter().enumerate() {
            for (ri, r) in t.regions.iter().enumerate() {
                let Some(g) = &r.generated else {
                    continue;
                };
                // The bars under a region only change when it is moved or resized (its own
                // numbers) or a signature changes (the song revision).
                let seen = (r.start_bar.to_bits(), r.len_bars.to_bits(), rev);
                if g.seen == seen {
                    continue;
                }
                if g.made_for != self.generated_key(r) {
                    stale.push((ti, ri));
                } else {
                    fresh.push((ti, ri, seen));
                }
            }
        }
        for (ti, ri, seen) in fresh {
            if let Some(g) = self.tracks[ti].regions[ri].generated.as_mut() {
                g.seen = seen;
            }
        }
        for &(ti, ri) in &stale {
            self.regenerate(ti, ri);
        }
        !stale.is_empty()
    }

    /// Notes the keys of the generated regions as they are, without making the notes again (a
    /// project was opened with the notes it was saved with).
    pub fn stamp_generated(&mut self) {
        let keys: Vec<(usize, usize, u64)> = self
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(ti, t)| {
                t.regions
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.generated.is_some())
                    .map(move |(ri, r)| (ti, ri, r))
            })
            .map(|(ti, ri, r)| (ti, ri, self.generated_key(r)))
            .collect();
        for (ti, ri, key) in keys {
            if let Some(g) = self.tracks[ti].regions[ri].generated.as_mut() {
                g.made_for = key;
            }
        }
    }

    /// Adds a Pattern or Drummer region of 4 bars to track `ti`, starting at the bar `at_bar`
    /// (1-based), with the notes its settings make. Returns its index; `None` for a track that
    /// holds no MIDI regions.
    pub fn add_generated_region(&mut self, ti: usize, drummer: bool, at_bar: f32) -> Option<usize> {
        let track = self.tracks.get_mut(ti)?;
        if !track.kind.has_regions() || track.kind == TrackKind::Audio {
            return None;
        }
        // A drum track: a Drummer track, a Drum Machine, or a Library drum kit.
        let drums = track.kind == TrackKind::Drummer
            || track.drums.is_some()
            || track.acoustic.is_some()
            || track.category.is_some_and(|c| c.contains("Drum"));
        let (name, source) = if drummer {
            (
                "Drummer",
                Generator::Drummer(DrummerParams::new(DrumStyle::Rock)),
            )
        } else {
            let made = self.extras.pattern_default.clone();
            let made = made.unwrap_or_else(|| PatternParams::factory(drums));
            ("Pattern", Generator::Pattern(made))
        };
        track.regions.push(Region {
            name: name.into(),
            start_bar: at_bar.max(1.0),
            len_bars: 4.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: Some(Generated::new(source)),
            aria: None,
            ..Default::default()
        });
        let ri = track.regions.len() - 1;
        self.regenerate(ti, ri);
        Some(ri)
    }

    /// Adds an empty MIDI region at `at_bar` (Logic: Create > MIDI Region), ready for the
    /// Piano Roll.
    pub fn add_empty_region(&mut self, ti: usize, at_bar: f32) -> Option<usize> {
        let track = self.tracks.get_mut(ti)?;
        if !track.kind.has_regions() || track.kind == TrackKind::Audio {
            return None;
        }
        track.regions.push(Region {
            name: "MIDI".into(),
            start_bar: at_bar.max(1.0),
            len_bars: 4.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
            aria: None,
            ..Default::default()
        });
        self.song_rev += 1;
        Some(track.regions.len() - 1)
    }

    /// Adds an empty MIDI region of `len_bars` bars to track `ti`, starting at the bar
    /// `start_bar` (1-based). This is what the Pencil tool draws on a MIDI track (Logic: Pencil
    /// tool, click or drag on an empty stretch of a software or external MIDI track); the notes
    /// are then drawn in the Piano Roll. Returns its index; `None` for a track that holds no
    /// MIDI regions or for a region with no length.
    pub fn add_midi_region(&mut self, ti: usize, start_bar: f32, len_bars: f32) -> Option<usize> {
        let track = self.tracks.get_mut(ti)?;
        if !track.kind.has_regions() || track.kind == TrackKind::Audio || len_bars <= 0.0 {
            return None;
        }
        track.regions.push(Region {
            name: track.name.clone(),
            start_bar: start_bar.max(1.0),
            len_bars,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
            aria: None,
            ..Default::default()
        });
        let ri = track.regions.len() - 1;
        self.song_rev += 1;
        Some(ri)
    }

    /// Turns a generated region into an ordinary MIDI region with the notes it has now, which
    /// can then be edited note by note.
    pub fn convert_to_midi_region(&mut self, ti: usize, ri: usize) {
        if let Some(r) = self.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri)) {
            if r.generated.take().is_some() {
                self.song_rev += 1;
            }
        }
    }
}
