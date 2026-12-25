//! The MIDI Transform window (Piano Roll > Functions > MIDI Transform…): pick which notes of
//! the region (ranges of pitch, velocity, length, position and MPE channel) and what to do to
//! each thing a note has, then Apply. It works on the selected notes, or on all of them when
//! none is selected, and one Undo takes it back. A setting can be kept as your own preset.
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::transform::{apply, Preset, Transform};
use crate::transform_presets::OwnPresets;
use crate::ViewState;

/// What the window remembers.
pub struct TransformView {
    pub open: bool,
    pub t: Transform,
    pub own: OwnPresets,
    /// The name typed for the next preset to save.
    pub name: String,
    /// Changes with every Apply, so a randomizing transform gives another take each time.
    pub seed: u32,
}

impl Default for TransformView {
    fn default() -> Self {
        Self {
            open: false,
            t: Preset::Transpose.transform(),
            own: OwnPresets::default(),
            name: String::new(),
            seed: 1,
        }
    }
}

impl TransformView {
    /// Opens the window with a ready-made transform, or as it was left (`None`).
    pub fn open_with(&mut self, preset: Option<Preset>) {
        if let Some(p) = preset {
            self.t = p.transform();
        }
        self.open = true;
    }
}

pub fn preset_name(p: Preset) -> &'static str {
    match p {
        Preset::Transpose => tr("Transpose"),
        Preset::FixedVelocity => tr("Fixed Velocity"),
        Preset::Legato => tr("Legato"),
        Preset::Humanize => tr("Humanize"),
        Preset::Quantize => tr("Quantize"),
        Preset::Crescendo => tr("Crescendo"),
        Preset::VelocityLimiter => tr("Velocity Limiter"),
        Preset::RandomVelocity => tr("Random Velocity"),
        Preset::RandomPitch => tr("Random Pitch"),
        Preset::ReversePitch => tr("Reverse Pitch"),
        Preset::ReversePosition => tr("Reverse Position"),
        Preset::DoubleSpeed => tr("Double Speed"),
        Preset::HalfSpeed => tr("Half Speed"),
        Preset::FixedLength => tr("Fixed Note Length"),
        Preset::MaximumLength => tr("Maximum Note Length"),
        Preset::MinimumLength => tr("Minimum Note Length"),
    }
}

/// The region the window works on: the Piano Roll's, unless its notes are generated or it is a
/// take folder.
pub fn target(p: &Project, s: &ViewState) -> Option<(usize, usize)> {
    crate::piano_roll::target_region(p, s).filter(|&(t, r)| {
        let region = &p.tracks[t].regions[r];
        region.generated.is_none() && region.folder.is_none()
    })
}

/// Which notes Apply changes, as the window says it.
pub fn scope_text(s: &ViewState) -> String {
    let selected = s.piano.selected.len();
    if selected > 0 {
        trf("{} selected notes", &[&selected])
    } else {
        tr("All notes of the region").to_string()
    }
}

/// Applies the window's transform to the region: the selected notes, or all of them.
pub fn apply_to(p: &mut Project, s: &mut ViewState, ti: usize, ri: usize) {
    let t = s.transform.t;
    let seed = s.transform.seed;
    s.transform.seed = seed.wrapping_add(1);
    let which: Option<Vec<usize>> =
        (!s.piano.selected.is_empty()).then(|| s.piano.selected.clone());
    let len = p.region_len_beats(&p.tracks[ti].regions[ri]) as f32;
    let notes = &mut p.tracks[ti].regions[ri].notes;
    let changed = apply(&t, notes, which.as_deref(), len, seed);
    if changed > 0 {
        lengthen(p, ti, ri);
        p.song_rev += 1;
    }
    s.status = Some(trf("{} notes changed", &[&changed]));
}

/// Makes the region long enough for notes that were stretched past its end.
fn lengthen(p: &mut Project, ti: usize, ri: usize) {
    let r = &p.tracks[ti].regions[ri];
    let end = r
        .notes
        .iter()
        .map(|n| n.start + n.len)
        .fold(0.0f32, f32::max);
    if f64::from(end) <= p.region_len_beats(r) + 1e-3 {
        return;
    }
    let last = p.region_start_beats(r) + f64::from(end);
    let bars = (p.beats_to_bar(last - 1e-6) - f64::from(r.start_bar - 1.0)).ceil() as f32;
    let r = &mut p.tracks[ti].regions[ri];
    r.len_bars = r.len_bars.max(bars);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
