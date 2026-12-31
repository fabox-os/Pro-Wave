//! Scene Launcher: arrangement scenes and persistent reusable clip cells.
//! Compatible plain cells support independent rolling phases, clip-end/beat/bar starts,
//! lead-safe cancellation, and capture of completed instances or clean MIDI prefixes.
//! Audio and sustaining MIDI end safely; an aligned successor can intentionally leave a gap.
//! MIDI FX/controllers/groove/crossfades or mismatched audio tempo retain compatible-cycle
//! playback when possible, not arbitrary independent cuts. Transient transport overlays
//! never change saved cycle locators or arrangement; only explicit Append edits the project.
use crate::i18n::{tr, trf};
use crate::model::Project;
use prowave_project::CellLaunchQuantization as LaunchQuantization;

const MAX_SCENES: usize = 128;
const MAX_BEAT: f64 = 1_000_000.0;
const MAX_LENGTH: f64 = 16_384.0;
const MIN_LENGTH: f64 = 0.25;
const EPS: f64 = 1.0e-6;

#[derive(Clone, Debug, PartialEq)]
struct Scene {
    name: String,
    start: f64,
    end: f64,
}

fn valid_range(start: f64, end: f64) -> bool {
    start.is_finite()
        && end.is_finite()
        && start >= 0.0
        && end <= MAX_BEAT
        && (MIN_LENGTH..=MAX_LENGTH).contains(&(end - start))
}

/// A marker's range ends at the next marker; the last ends at the arrangement's actual end.
/// Skip invalid, duplicate and zero-length ranges. With no markers, use the manual range UI.
fn marker_scenes(p: &Project) -> Vec<Scene> {
    let end = p
        .tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| p.region_end_beats(r))
        .filter(|b| b.is_finite() && *b <= MAX_BEAT)
        .fold(0.0, f64::max);
    let mut markers: Vec<_> = p
        .markers
        .iter()
        .filter(|m| m.beat.is_finite() && (0.0..=MAX_BEAT).contains(&m.beat))
        .take(4096)
        .collect();
    markers.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    markers.dedup_by(|a, b| (a.beat - b.beat).abs() <= EPS);
    markers
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let stop = markers.get(i + 1).map_or(end, |next| next.beat);
            valid_range(m.beat, stop).then(|| Scene {
                name: if m.name.trim().is_empty() {
                    tr("Marker").into()
                } else {
                    m.name.chars().take(80).collect()
                },
                start: m.beat,
                end: stop,
            })
        })
        .take(MAX_SCENES)
        .collect()
}

#[derive(Clone, Debug)]
struct Pending {
    scene: Scene,
    boundary: f64,
    previous: f64,
    /// When no next bar exists before a cycle wraps, launch at that next cycle edge.
    wrap: Option<(f64, f64)>,
}

/// A performance grid is ephemeral; committing copies regions into the native arrangement.
struct GridPlan {
    tracks: std::cell::RefCell<Vec<Vec<crate::model::Region>>>,
    start: f64,
    end: f64,
    revision: u64,
    rolling: bool,
}

/// Check the entire piecewise tempo envelope, not just equal total duration. A reversed
/// accelerando/ritardando can have the same endpoints but move internal beats off-grid.
fn same_audio_timing(
    p: &Project,
    map: &prowave_engine::TempoMap,
    a: f64,
    b: f64,
    length: f64,
) -> bool {
    if (a - b).abs() <= EPS {
        return true;
    }
    let mut breaks = vec![0.0, length];
    if p.tempo_changes.len() > 4096 {
        return false;
    }
    for t in &p.tempo_changes {
        for origin in [a, b] {
            let rel = t.beat - origin;
            if rel > EPS && rel < length - EPS {
                breaks.push(rel);
            }
        }
    }
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|a, b| (*a - *b).abs() <= EPS);
    let (a0, b0) = (map.seconds_at(a), map.seconds_at(b));
    let aligned = |offset| {
        ((map.seconds_at(a + offset) - a0) - (map.seconds_at(b + offset) - b0)).abs() <= 0.002
    };
    breaks.iter().copied().all(aligned)
        && breaks.windows(2).all(|x| {
            let span = x[1] - x[0];
            // Two interior samples establish equality of each piecewise linear tempo segment.
            [0.25, 0.75].into_iter().all(|f| {
                let t = x[0] + span * f;
                aligned(t) && (map.tempo_at(a + t) - map.tempo_at(b + t)).abs() <= 0.001
            })
        })
}

/// Region playback does not inherently clip overhanging notes or controller timestamps.
/// Reject malformed grid cells instead of letting those events escape a repeating clip.
fn bounded_midi(r: &crate::model::Region, length: f64) -> bool {
    let q = r.params.quantize;
    if q.is_some_and(|q| !q.is_finite() || q <= 0.) {
        return false;
    }
    r.notes.iter().all(|n| {
        let start = q.map_or(n.start, |q| (n.start / q).round() * q);
        n.start.is_finite()
            && n.len.is_finite()
            && n.start >= 0.
            && n.len > 0.
            && n.pitch <= 127
            && n.vel <= 127
            && f64::from(n.start + n.len) <= length + EPS
            && start.is_finite()
            && start >= 0.
            && f64::from(start + n.len) <= length + EPS
    }) && r.controls.iter().all(|c| {
        c.start.is_finite()
            && c.start >= 0.
            && f64::from(c.start) < length
            && match c.num {
                0..=127 | crate::model::CHANNEL_PRESSURE => c.val <= 127,
                crate::model::PITCH_BEND => c.val <= 16383,
                crate::model::SYSEX_BYTE => c.val <= 255,
                _ => false,
            }
    })
}

fn grid_plan_inner(
    p: &Project,
    picks: &[Option<usize>],
    origin: f64,
    bars: u8,
    allow_silence: bool,
) -> Result<GridPlan, &'static str> {
    use crate::model::TrackKind;
    let start_bar = p.beats_to_bar(origin);
    let end = p.bar_to_beats(start_bar + f64::from(bars));
    if !valid_range(origin, end) {
        return Err("Invalid scene range");
    }
    let mut tracks = vec![Vec::new(); p.tracks.len()];
    let map = p.tempo_map();
    let mut count = 0usize;
    let mut notes = 0usize;
    for (ti, pick) in picks.iter().enumerate() {
        let Some(ri) = pick else { continue };
        let track = p.tracks.get(ti).ok_or("Clip selection changed")?;
        let source = track.regions.get(*ri).ok_or("Clip selection changed")?;
        if !matches!(
            track.kind,
            TrackKind::Instrument | TrackKind::Drummer | TrackKind::Audio
        ) || source.folder.is_some()
            || source.generated.is_some()
        {
            return Err("Choose plain MIDI or audio clips");
        }
        let length = p.region_len_beats(source);
        if !length.is_finite() || length < MIN_LENGTH {
            return Err("Invalid scene range");
        }
        if !bounded_midi(source, length) {
            return Err("Choose plain MIDI or audio clips");
        }
        if source
            .audio
            .as_ref()
            .and_then(|a| a.flex.as_ref())
            .is_some_and(|f| !f.is_neutral() && f.rendered != f.fingerprint())
        {
            return Err("Choose plain MIDI or audio clips");
        }
        let repeats = (end - origin) / length;
        if repeats < 1.0 - EPS || (repeats - repeats.round()).abs() > 0.00001 || repeats > 128.0 {
            return Err("Clip lengths must fit the scene exactly");
        }
        let source_start = p.region_start_beats(source);
        for n in 0..repeats.round() as usize {
            let at = origin + n as f64 * length;
            if let Some(audio) = source.audio.as_ref() {
                let (_, frames) = audio.part();
                let seconds = frames as f64 / f64::from(audio.file.sample_rate.max(1));
                let span = map.seconds_at(at + length) - map.seconds_at(at);
                if !same_audio_timing(p, &map, source_start, at, length)
                    || (span - seconds).abs() > 0.02
                {
                    return Err("Audio clips need matching tempo and full duration");
                }
            }
            count += 1;
            notes = notes
                .saturating_add(source.notes.len())
                .saturating_add(source.controls.len());
            if count > 256 || notes > 100_000 {
                return Err("Scene clip limit reached");
            }
            let mut r = source.clone();
            let at_bar = p.beats_to_bar(at);
            r.start_bar = (at_bar + 1.0) as f32;
            r.len_bars = (p.beats_to_bar(at + length) - at_bar) as f32;
            tracks[ti].push(r);
        }
    }
    if count == 0 && !allow_silence {
        return Err("Choose plain MIDI or audio clips");
    }
    Ok(GridPlan {
        tracks: std::cell::RefCell::new(tracks),
        start: origin,
        end,
        revision: p.song_rev,
        rolling: false,
    })
}

fn grid_plan(
    p: &Project,
    picks: &[Option<usize>],
    origin: f64,
    bars: u8,
) -> Result<GridPlan, &'static str> {
    grid_plan_inner(p, picks, origin, bars, false)
}

// Non-tiling cells run on a continuous musical timeline, independent of the other tracks.
// A rolling window is pre-staged off the realtime callback; no shared cycle wrap resets phase.
const LINEAR_LOOKAHEAD: f64 = 8.0;
const LINEAR_REFILL: f64 = 3.0;
const LINEAR_HISTORY: f64 = 2.0;
#[derive(Clone, Copy)]
struct LinearPhase {
    pick: Option<usize>,
    next: f64,
}
struct LinearChange {
    track: usize,
    pick: Option<usize>,
    boundary: f64,
    cancel_before: f64,
    previous_phase: LinearPhase,
    previous_regions: Vec<crate::model::Region>,
}
struct LinearState {
    phases: Vec<LinearPhase>,
    pending: Vec<LinearChange>,
    capture_start: Option<f64>,
    capture_index: Option<usize>,
}

fn linear_source(
    p: &Project,
    ti: usize,
    ri: usize,
) -> Result<(&crate::model::Region, f64), &'static str> {
    use crate::model::TrackKind;
    let t = p.tracks.get(ti).ok_or("Clip selection changed")?;
    let r = t.regions.get(ri).ok_or("Clip selection changed")?;
    let len = p.region_len_beats(r);
    // These can emit events outside an ordinary clip or depend on neighbors. Keep their
    // established arrangement/common-cycle path, never pretend a clipped note was heard.
    if r.params.crossfade
        || !r.controls.is_empty()
        || t.midi_fx.iter().any(|f| f.on)
        || t.params.follow_groove
        || t.params.groove
        || p.spotlight.is_some()
    {
        return Err(
            "Independent launch unavailable with MIDI processing, Groove, Spotlight or crossfades",
        );
    }
    if r.audio
        .as_ref()
        .and_then(|a| a.flex.as_ref())
        .is_some_and(|f| !f.is_neutral() && f.rendered != f.fingerprint())
    {
        return Err("Wait for Flex rendering before launching the clip");
    }
    if !matches!(
        t.kind,
        TrackKind::Audio | TrackKind::Instrument | TrackKind::Drummer
    ) || r.audio.is_some() != (t.kind == TrackKind::Audio)
        || r.folder.is_some()
        || r.generated.is_some()
        || !len.is_finite()
        || !(MIN_LENGTH..=MAX_LENGTH).contains(&len)
        || !bounded_midi(r, len)
    {
        return Err("Choose plain MIDI or audio clips");
    }
    Ok((r, len))
}

fn fill_linear_track(
    p: &Project,
    ti: usize,
    phase: &mut LinearPhase,
    horizon: f64,
    regions: &mut Vec<crate::model::Region>,
) -> Result<(), &'static str> {
    let Some(ri) = phase.pick else {
        return Ok(());
    };
    let (source, length) = linear_source(p, ti, ri)?;
    let map = p.tempo_map();
    let source_start = p.region_start_beats(source);
    while phase.next < horizon - EPS {
        let at = phase.next;
        if !valid_range(at, at + length) || regions.len() >= 256 {
            return Err("Scene clip limit reached");
        }
        if let Some(audio) = source.audio.as_ref() {
            let (_, frames) = audio.part();
            let seconds = frames as f64 / f64::from(audio.file.sample_rate.max(1));
            let span = map.seconds_at(at + length) - map.seconds_at(at);
            if !same_audio_timing(p, &map, source_start, at, length)
                || (span - seconds).abs() > 0.02
            {
                return Err("Audio clips need matching tempo and full duration");
            }
        }
        let mut r = source.clone();
        let bar = p.beats_to_bar(at);
        r.start_bar = (bar + 1.) as f32;
        r.len_bars = (p.beats_to_bar(at + length) - bar) as f32;
        // Avoid silently losing musical phase when the project coordinate's f32 precision
        // is insufficient at extremely distant timeline positions.
        if (p.region_start_beats(&r) - at).abs() > 0.0001
            || (p.region_end_beats(&r) - (at + length)).abs() > 0.0001
        {
            return Err("Invalid scene range");
        }
        regions.push(r);
        phase.next = at + length;
    }
    Ok(())
}
fn linear_fits(tracks: &[Vec<crate::model::Region>]) -> bool {
    tracks.iter().map(Vec::len).sum::<usize>() <= 256
        && tracks
            .iter()
            .flatten()
            .map(|r| r.notes.len() + r.controls.len())
            .sum::<usize>()
            <= 100_000
}
fn audition_grid_plan(
    p: &Project,
    picks: &[Option<usize>],
    origin: f64,
    bars: u8,
) -> Result<GridPlan, &'static str> {
    match grid_plan(p, picks, origin, bars) {
        Err("Clip lengths must fit the scene exactly") => {}
        result => return result,
    }
    let horizon = (origin + LINEAR_LOOKAHEAD).min(MAX_BEAT);
    if !valid_range(origin, horizon) {
        return Err("Invalid scene range");
    }
    let mut tracks = vec![vec![]; p.tracks.len()];
    for (ti, &pick) in picks.iter().enumerate() {
        let regions = tracks.get_mut(ti).ok_or("Clip selection changed")?;
        let mut phase = LinearPhase { pick, next: origin };
        fill_linear_track(p, ti, &mut phase, horizon, regions)?;
    }
    if !linear_fits(&tracks) {
        return Err("Scene clip limit reached");
    }
    Ok(GridPlan {
        tracks: std::cell::RefCell::new(tracks),
        start: origin,
        end: horizon,
        revision: p.song_rev,
        rolling: true,
    })
}

const CLIP_SLOTS: usize = 4;
/// Hash a plain clip's musical content, excluding placement. Audio uses bounded source-byte
/// hashing so archive extraction and Flex cache filenames don't change identity.
fn clip_fingerprint(r: &crate::model::Region) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    if r.folder.is_some() || r.generated.is_some() || r.notes.len() + r.controls.len() > 100_000 {
        return None;
    }
    let mut h = Sha256::new();
    h.update(r.len_bars.to_bits().to_le_bytes());
    h.update((r.notes.len() as u64).to_le_bytes());
    for n in &r.notes {
        h.update([n.pitch, n.vel]);
        h.update(n.start.to_bits().to_le_bytes());
        h.update(n.len.to_bits().to_le_bytes());
    }
    h.update((r.controls.len() as u64).to_le_bytes());
    for c in &r.controls {
        h.update(c.start.to_bits().to_le_bytes());
        h.update([c.num]);
        h.update(c.val.to_le_bytes());
    }
    let q = r.params;
    h.update([
        q.mute as u8,
        q.transpose as u8,
        q.velocity as u8,
        q.reverse as u8,
        q.crossfade as u8,
    ]);
    h.update(q.quantize.map_or(u32::MAX, f32::to_bits).to_le_bytes());
    for v in [q.gain_db, q.fade_in, q.fade_out] {
        h.update(v.to_bits().to_le_bytes());
    }
    h.update(format!("{:?}", q.fade_curve).as_bytes());
    if let Some(a) = r.audio.as_ref() {
        let original = a.flex.as_ref().map_or(&a.file, |f| &f.original);
        let mut file = std::fs::File::open(&original.path).ok()?;
        let len = file.metadata().ok()?.len();
        // Full-file identity for bounded loop sources, not a path or a partial hash.
        // Larger recordings remain auditionable but cannot be registered as persistent cells.
        if len > 16 * 1024 * 1024 {
            return None;
        }
        let mut buf = [0u8; 8192];
        let mut remaining = len;
        while remaining > 0 {
            let n = remaining.min(buf.len() as u64) as usize;
            file.read_exact(&mut buf[..n]).ok()?;
            h.update(&buf[..n]);
            remaining -= n as u64;
        }
        h.update(len.to_le_bytes());
        h.update(a.start_frame.to_le_bytes());
        h.update(a.len_frames.unwrap_or(u64::MAX).to_le_bytes());
        if let Some(f) = a.flex.as_ref() {
            h.update(f.mode.name());
            h.update([f.keep_formants as u8]);
            h.update((f.markers.len() as u64).to_le_bytes());
            h.update((f.pitch.len() as u64).to_le_bytes());
            for m in &f.markers {
                h.update(m.src.to_bits().to_le_bytes());
                h.update(m.dst.to_bits().to_le_bytes());
            }
            for p in &f.pitch {
                h.update(p.start.to_bits().to_le_bytes());
                h.update(p.end.to_bits().to_le_bytes());
                h.update(p.semitones.to_bits().to_le_bytes());
            }
            // Preserve gain-free fingerprints of already saved clip banks.
            if !f.gain.is_empty() {
                h.update(b"flex-gain");
                h.update((f.gain.len() as u64).to_le_bytes());
                for g in &f.gain {
                    h.update(g.start.to_bits().to_le_bytes());
                    h.update(g.end.to_bits().to_le_bytes());
                    h.update(g.db.to_bits().to_le_bytes());
                }
            }
        }
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
fn track_identity(t: &crate::model::Track) -> String {
    format!("{:?}", t.kind)
}
type CellFingerprints = std::collections::HashMap<(usize, usize), Option<String>>;
fn resolve_cell_cached(
    p: &Project,
    c: &prowave_project::ClipCellDoc,
    cache: &mut CellFingerprints,
) -> Option<(usize, usize)> {
    if !c.valid() {
        return None;
    }
    let mut tracks = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.name == c.track && track_identity(t) == c.kind);
    let (ti, t) = tracks.next()?;
    if tracks.next().is_some() {
        return None;
    }
    let mut matched = None;
    for (ri, r) in t
        .regions
        .iter()
        .enumerate()
        .filter(|(_, r)| r.name == c.region)
    {
        let fingerprint = cache.entry((ti, ri)).or_insert_with(|| clip_fingerprint(r));
        if fingerprint.as_deref() == Some(c.fingerprint.as_str())
            && matched.replace((ti, ri)).is_some()
        {
            return None;
        }
    }
    matched
}
fn resolve_cell(p: &Project, c: &prowave_project::ClipCellDoc) -> Option<(usize, usize)> {
    resolve_cell_cached(p, c, &mut CellFingerprints::new())
}
type BankSlots = Vec<[Option<usize>; CLIP_SLOTS]>;
type ResolvedCells = Vec<Option<(usize, usize)>>;

fn resolve_bank_entries(p: &Project) -> (BankSlots, ResolvedCells) {
    let mut slots = vec![[None; CLIP_SLOTS]; p.tracks.len()];
    let mut seen = std::collections::HashSet::new();
    let mut cache = CellFingerprints::new();
    // One content hash per candidate per refresh, even if several cells reference it.
    let resolved: Vec<_> = p
        .clip_bank
        .iter()
        .map(|c| resolve_cell_cached(p, c, &mut cache))
        .collect();
    for (c, resolved) in p.clip_bank.iter().zip(&resolved) {
        if let Some((ti, ri)) = *resolved {
            let slot = usize::from(c.slot);
            if seen.insert((ti, slot)) {
                slots[ti][slot] = Some(ri);
            } else {
                slots[ti][slot] = None;
            }
        }
    }
    (slots, resolved)
}
/// Revalidate identity when the user actually launches a saved cell. The cached index
/// is only for drawing; an external audio-file replacement must not play stale content.
fn resolve_slot(p: &Project, ti: usize, slot: usize) -> Option<usize> {
    let t = p.tracks.get(ti)?;
    let kind = track_identity(t);
    let mut matching = p
        .clip_bank
        .iter()
        .filter(|c| c.track == t.name && c.kind == kind && usize::from(c.slot) == slot);
    let cell = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    let (resolved, ri) = resolve_cell(p, cell)?;
    (resolved == ti).then_some(ri)
}

fn resolve_bank(p: &Project) -> Vec<[Option<usize>; CLIP_SLOTS]> {
    resolve_bank_entries(p).0
}
fn clear_missing_cells(p: &mut Project) {
    let (slots, resolved) = resolve_bank_entries(p);
    let mut entries = resolved.into_iter();
    p.clip_bank.retain(|c| {
        entries
            .next()
            .flatten()
            .is_some_and(|(ti, ri)| slots[ti][usize::from(c.slot)] == Some(ri))
    });
}
fn assign_cell(
    p: &mut Project,
    ti: usize,
    slot: usize,
    pick: Option<usize>,
) -> Result<(), &'static str> {
    let t = p.tracks.get(ti).ok_or("Clip selection changed")?;
    let track = t.name.clone();
    let kind = track_identity(t);
    if p.tracks
        .iter()
        .filter(|t| t.name == track && track_identity(t) == kind)
        .count()
        != 1
    {
        return Err("Clip selection changed");
    }
    if slot >= CLIP_SLOTS {
        return Err("Clip selection changed");
    }
    let new = if let Some(ri) = pick {
        let r = t.regions.get(ri).ok_or("Clip selection changed")?;
        let c = prowave_project::ClipCellDoc {
            track: track.clone(),
            kind: kind.clone(),
            slot: slot as u8,
            region: r.name.clone(),
            fingerprint: clip_fingerprint(r).ok_or("Clip selection changed")?,
            launch_quantization: p
                .clip_bank
                .iter()
                .find(|c| c.track == track && c.kind == kind && usize::from(c.slot) == slot)
                .map_or(LaunchQuantization::Scene, |c| c.launch_quantization),
        };
        if resolve_cell(p, &c) != Some((ti, ri)) {
            return Err("Clip selection changed");
        }
        Some(c)
    } else {
        None
    };
    if new.is_some()
        && p.clip_bank.len() >= 512
        && !p
            .clip_bank
            .iter()
            .any(|c| c.track == track && c.kind == kind && usize::from(c.slot) == slot)
    {
        return Err("Scene clip limit reached");
    }
    p.clip_bank
        .retain(|c| !(c.track == track && c.kind == kind && usize::from(c.slot) == slot));
    if let Some(c) = new {
        p.clip_bank.push(c);
    }
    Ok(())
}

fn cell_quantization(p: &Project, ti: usize, slot: usize) -> LaunchQuantization {
    let Some(t) = p.tracks.get(ti) else {
        return LaunchQuantization::Scene;
    };
    p.clip_bank
        .iter()
        .find(|c| c.track == t.name && c.kind == track_identity(t) && usize::from(c.slot) == slot)
        .map_or(LaunchQuantization::Scene, |c| c.launch_quantization)
}
fn set_cell_quantization(
    p: &mut Project,
    ti: usize,
    slot: usize,
    q: LaunchQuantization,
) -> Result<(), &'static str> {
    let t = p.tracks.get(ti).ok_or("Clip selection changed")?;
    let kind = track_identity(t);
    let mut matching = p
        .clip_bank
        .iter()
        .enumerate()
        .filter(|(_, c)| c.track == t.name && c.kind == kind && usize::from(c.slot) == slot);
    let (index, cell) = matching.next().ok_or("Clip selection changed")?;
    if matching.next().is_some() || resolve_cell(p, cell).is_none() {
        return Err("Clip selection changed");
    }
    p.clip_bank[index].launch_quantization = q;
    Ok(())
}
fn quantization_name(q: LaunchQuantization) -> &'static str {
    match q {
        LaunchQuantization::Scene => tr("Use scene setting"),
        LaunchQuantization::ClipEnd => tr("Clip end"),
        LaunchQuantization::Beat => tr("Beat"),
        LaunchQuantization::Bar => tr("Bar"),
    }
}
fn effective_quantization(q: LaunchQuantization, scene: LaunchQuantization) -> LaunchQuantization {
    if q == LaunchQuantization::Scene {
        scene
    } else {
        q
    }
}

const MAX_CAPTURE_CYCLES: usize = 32;
struct CapturedCycle {
    start: f64,
    end: f64,
    tracks: Vec<Vec<crate::model::Region>>,
}
struct MidiSwitch {
    track: usize,
    clip: Option<usize>,
    boundary: f64,
    steady: Vec<crate::model::Region>,
    previous: Vec<crate::model::Region>,
    previous_capture: Option<Vec<crate::model::Region>>,
}
struct GridCapture {
    revision: u64,
    cycles: Vec<CapturedCycle>,
    recording: bool,
    armed: bool,
}

fn arrangement_append_start(p: &Project) -> f64 {
    let end = p
        .tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| p.region_end_beats(r))
        .filter(|x| x.is_finite())
        .fold(0.0, f64::max);
    p.bar_to_beats(p.beats_to_bar(end).ceil())
}

/// Arrangement copies are new regions, not ambiguous duplicates of registered cells.
fn append_named(track: &mut crate::model::Track, regions: Vec<crate::model::Region>) {
    let mut names: std::collections::HashSet<String> =
        track.regions.iter().map(|r| r.name.clone()).collect();
    for (i, mut r) in regions.into_iter().enumerate() {
        if names.contains(&r.name) {
            let base = r.name.clone();
            let mut n = i + 1;
            loop {
                r.name = format!("{} ({})", base, n);
                if !names.contains(&r.name) {
                    break;
                }
                n += 1;
            }
        }
        names.insert(r.name.clone());
        track.regions.push(r);
    }
}

fn commit_grid(p: &mut Project, plan: GridPlan) -> bool {
    if p.song_rev != plan.revision || p.playing || p.recording {
        return false;
    }
    for (track, regions) in p.tracks.iter_mut().zip(plan.tracks.into_inner()) {
        append_named(track, regions);
    }
    p.song_rev = p.song_rev.wrapping_add(1);
    true
}

pub struct SceneState {
    pub open: bool,
    quantize: bool,
    active: Option<Scene>,
    pending: Option<Pending>,
    selected: Option<Scene>,
    manual: (f64, f64),
    initialized: bool,
    marker_tab: bool,
    grid: Option<GridPlan>,
    linear: Option<LinearState>,
    picks: Vec<Option<usize>>,
    grid_bars: u8,
    grid_error: Option<&'static str>,
    slots: Vec<[Option<usize>; CLIP_SLOTS]>,
    live_picks: Vec<Option<usize>>,
    queued_picks: Option<Vec<Option<usize>>>,
    grid_epoch: u64,
    grid_previous: Option<f64>,
    engine_clock: Option<(u64, u64)>,
    engine_wraps: Option<u64>,
    engine_seek: bool,
    expected_seek: Option<f64>,
    earlier_midi: bool,
    launch_quantization: LaunchQuantization,
    midi_switches: Vec<MidiSwitch>,
    cycle_regions: Option<Vec<Vec<crate::model::Region>>>,
    capture: Option<GridCapture>,
    slots_revision: Option<u64>,
}

impl Default for SceneState {
    fn default() -> Self {
        Self {
            open: false,
            quantize: true,
            active: None,
            pending: None,
            selected: None,
            manual: (0.0, 4.0),
            initialized: false,
            marker_tab: false,
            grid: None,
            linear: None,
            picks: Vec::new(),
            grid_bars: 4,
            grid_error: None,
            slots: Vec::new(),
            live_picks: Vec::new(),
            queued_picks: None,
            grid_epoch: 0,
            grid_previous: None,
            engine_clock: None,
            engine_wraps: None,
            engine_seek: false,
            expected_seek: None,
            earlier_midi: true,
            launch_quantization: LaunchQuantization::ClipEnd,
            midi_switches: Vec::new(),
            cycle_regions: None,
            capture: None,
            slots_revision: None,
        }
    }
}

fn blocked(p: &Project, busy: bool) -> bool {
    busy || p.recording || p.counting_in || p.mtc_in.is_some() || p.midi_clock_in.is_some()
}

impl SceneState {
    /// Clear transport overrides and stale selection when replacing/reopening the project.
    /// No project/transport mutation; safe during recording/bounce handoff.
    pub fn clear(&mut self) {
        self.active = None;
        self.pending = None;
        self.selected = None;
        self.initialized = false;
        self.grid = None;
        self.linear = None;
        self.picks.clear();
        self.slots.clear();
        self.slots_revision = None;
        self.live_picks.clear();
        self.queued_picks = None;
        self.grid_previous = None;
        self.engine_clock = None;
        self.engine_wraps = None;
        self.engine_seek = false;
        self.expected_seek = None;
        self.midi_switches.clear();
        self.cycle_regions = None;
        self.capture = None;
        self.grid_error = None;
    }

    fn cycle(&self, p: &Project) -> Option<(f64, f64)> {
        if self.linear.is_some() {
            return None;
        }
        self.active.as_ref().map(|s| (s.start, s.end)).or_else(|| {
            (p.cycle && valid_range(p.cycle_start, p.cycle_end))
                .then_some((p.cycle_start, p.cycle_end))
        })
    }

    fn execute(&mut self, p: &mut Project, scene: Scene) {
        self.grid = None;
        self.linear = None;
        self.queued_picks = None;
        self.grid_previous = None;
        self.midi_switches.clear();
        self.cycle_regions = None;
        if let Some(c) = self.capture.as_mut() {
            c.recording = false;
        }
        p.position_beats = scene.start;
        p.playing = true;
        self.active = Some(scene);
        self.pending = None;
    }

    fn launch(&mut self, p: &mut Project, scene: Scene, busy: bool) -> bool {
        if blocked(p, busy) || !valid_range(scene.start, scene.end) {
            return false;
        }
        if self.quantize && p.playing && p.position_beats.is_finite() && p.position_beats >= 0.0 {
            let next = p.next_bar_start(p.position_beats);
            if next.is_finite() && next > p.position_beats + EPS {
                let wrap = self.cycle(p).filter(|(s, e)| {
                    p.position_beats >= *s - EPS && p.position_beats < *e && next >= *e - EPS
                });
                self.pending = Some(Pending {
                    scene,
                    boundary: wrap.map_or(next, |(_, end)| end),
                    previous: p.position_beats,
                    wrap,
                });
                return true;
            }
        }
        self.execute(p, scene);
        true
    }

    /// User Stop: stop only launcher-controlled playback, not unrelated arrangement playback
    /// when merely cancelling a queued launch.
    fn stop(&mut self, p: &mut Project) {
        if self.active.take().is_some() && !p.recording {
            p.playing = false;
        }
        self.pending = None;
        self.grid = None;
        self.linear = None;
        self.queued_picks = None;
        self.grid_previous = None;
        self.midi_switches.clear();
        self.cycle_regions = None;
        if let Some(c) = self.capture.as_mut() {
            c.recording = false;
        }
    }

    fn start_grid(&mut self, p: &mut Project, plan: GridPlan) {
        let scene = Scene {
            name: tr("Clip Grid").into(),
            start: plan.start,
            end: plan.end,
        };
        self.execute(p, scene);
        self.cycle_regions = (!plan.rolling).then(|| plan.tracks.borrow().clone());
        self.linear = plan.rolling.then(|| LinearState {
            phases: plan
                .tracks
                .borrow()
                .iter()
                .enumerate()
                .map(|(ti, regs)| LinearPhase {
                    pick: self.picks.get(ti).copied().flatten(),
                    next: regs.last().map_or(plan.start, |r| p.region_end_beats(r)),
                })
                .collect(),
            pending: vec![],
            capture_start: None,
            capture_index: None,
        });
        self.grid = Some(plan);
        self.live_picks = self.picks.clone();
        self.queued_picks = None;
        self.grid_epoch = self.grid_epoch.wrapping_add(1);
        self.grid_previous = Some(p.position_beats);
        self.expected_seek = Some(p.position_beats);
        self.engine_wraps = self.engine_clock.map(|_| 0);
        self.engine_seek = false;
    }

    /// Schedule a change in the future timeline, before the engine reaches a compatible
    /// clip boundary. Unchanged streams/voices are retained by the engine's clip update.
    fn stage_midi(&mut self, p: &Project, ti: usize, clip: Option<usize>, next: &GridPlan) -> bool {
        if !self.earlier_midi || self.midi_switches.iter().any(|q| q.track == ti) {
            return false;
        }
        let Some(track) = p.tracks.get(ti) else {
            return false;
        };
        if !matches!(
            track.kind,
            crate::model::TrackKind::Instrument
                | crate::model::TrackKind::Drummer
                | crate::model::TrackKind::Audio
        ) || track.midi_fx.iter().any(|s| s.on)
            || track.params.follow_groove
            || track.params.groove
            || p.spotlight.is_some()
        {
            return false;
        }
        let Some(grid) = self.grid.as_ref() else {
            return false;
        };
        let (steady, hybrid, boundary) = {
            let old_tracks = grid.tracks.borrow();
            let new_tracks = next.tracks.borrow();
            let Some(old) = old_tracks.get(ti) else {
                return false;
            };
            let Some(new) = new_tracks.get(ti) else {
                return false;
            };
            let safe = |r: &crate::model::Region| {
                let len = p.region_len_beats(r);
                // Audio uses its exact original span, validated against destination tempo
                // by grid_plan. A crossfade depends on the neighboring clip, so it remains
                // on the conservative common-cycle path for now.
                !r.params.crossfade
                    && r.controls.is_empty()
                    && r.params.quantize.is_none()
                    && r.notes
                        .iter()
                        .all(|n| n.start >= 0.0 && f64::from(n.start + n.len) <= len + EPS)
            };
            let is_audio = track.kind == crate::model::TrackKind::Audio;
            if !old
                .iter()
                .chain(new.iter())
                .all(|r| safe(r) && r.audio.is_some() == is_audio)
            {
                return false;
            }
            let now = p.position_beats;
            let lead = (f64::from(p.tempo_at(now)) / 600.0).max(0.125);
            let candidates: Vec<f64> = if new.is_empty() {
                old.iter().map(|r| p.region_end_beats(r)).collect()
            } else {
                new.iter().map(|r| p.region_start_beats(r)).collect()
            };
            let Some(boundary) = candidates.into_iter().find(|b| {
                *b > now + lead
                    && *b < grid.end - lead
                    && (old.is_empty()
                        || old.iter().any(|r| (p.region_end_beats(r) - *b).abs() < EPS))
            }) else {
                return false;
            };
            let steady = new.clone();
            let hybrid: Vec<_> = old
                .iter()
                .filter(|r| p.region_end_beats(r) <= boundary + EPS)
                .cloned()
                .chain(
                    new.iter()
                        .filter(|r| p.region_start_beats(r) >= boundary - EPS)
                        .cloned(),
                )
                .collect();
            (steady, hybrid, boundary)
        };
        // A hybrid can contain more regions/events than either full plan on its own.
        let fits = |tracks: &[Vec<crate::model::Region>], replacement: &[crate::model::Region]| {
            let mut count = replacement.len();
            let mut events = replacement
                .iter()
                .map(|r| r.notes.len() + r.controls.len())
                .sum::<usize>();
            for (i, t) in tracks.iter().enumerate() {
                if i != ti {
                    count += t.len();
                    events += t
                        .iter()
                        .map(|r| r.notes.len() + r.controls.len())
                        .sum::<usize>();
                }
            }
            count <= 256 && events <= 100_000
        };
        if !fits(&grid.tracks.borrow(), &hybrid) {
            return false;
        }
        let previous = grid.tracks.borrow()[ti].clone();
        let previous_capture = self.cycle_regions.as_ref().map(|h| h[ti].clone());
        let snapshot_count = self
            .midi_switches
            .iter()
            .map(|q| q.previous.len() + q.previous_capture.as_ref().map_or(0, Vec::len))
            .sum::<usize>()
            + previous.len()
            + previous_capture.as_ref().map_or(0, Vec::len);
        let events = |r: &crate::model::Region| r.notes.len() + r.controls.len();
        let snapshot_events = self
            .midi_switches
            .iter()
            .flat_map(|q| q.previous.iter().chain(q.previous_capture.iter().flatten()))
            .map(events)
            .sum::<usize>()
            + previous
                .iter()
                .chain(previous_capture.iter().flatten())
                .map(events)
                .sum::<usize>();
        if snapshot_count > 512 || snapshot_events > 200_000 {
            return false;
        }
        if let Some(history) = self.cycle_regions.as_mut() {
            let actual: Vec<_> = history[ti]
                .iter()
                .filter(|r| p.region_end_beats(r) <= boundary + EPS)
                .cloned()
                .chain(
                    hybrid
                        .iter()
                        .filter(|r| p.region_start_beats(r) >= boundary - EPS)
                        .cloned(),
                )
                .collect();
            if !fits(history, &actual) {
                return false;
            }
            history[ti] = actual;
        }
        grid.tracks.borrow_mut()[ti] = hybrid;
        self.midi_switches.push(MidiSwitch {
            track: ti,
            clip,
            boundary,
            steady,
            previous,
            previous_capture,
        });
        self.grid_epoch = self.grid_epoch.wrapping_add(1);
        true
    }

    fn align_launch(p: &Project, at: f64, q: LaunchQuantization) -> f64 {
        match q {
            LaunchQuantization::Beat => (at - EPS).ceil(),
            LaunchQuantization::Bar => {
                let bar = p.bar_start(at);
                if (bar - at).abs() <= EPS {
                    at
                } else {
                    p.next_bar_start(at)
                }
            }
            _ => at,
        }
    }

    /// A clean partial MIDI region may end at a beat/bar before the natural clip end
    /// only when no already sounding note straddles the cut. Native voice ends then
    /// remain correct without a forced note-off or globally seeking the transport.
    fn clean_midi_prefix(
        p: &Project,
        r: &crate::model::Region,
        boundary: f64,
    ) -> Option<crate::model::Region> {
        let start = p.region_start_beats(r);
        let cut = boundary - start;
        if r.audio.is_some()
            || !r.controls.is_empty()
            || r.params.quantize.is_some()
            || !valid_range(start, boundary)
            || boundary >= p.region_end_beats(r) - EPS
            || r.notes
                .iter()
                .any(|n| f64::from(n.start) < cut - EPS && f64::from(n.start + n.len) > cut + EPS)
        {
            return None;
        }
        let mut prefix = r.clone();
        prefix
            .notes
            .retain(|n| f64::from(n.start) < cut - EPS && f64::from(n.start + n.len) <= cut + EPS);
        let bar = p.beats_to_bar(start);
        prefix.len_bars = (p.beats_to_bar(boundary) - bar) as f32;
        ((p.region_end_beats(&prefix) - boundary).abs() < 0.0001).then_some(prefix)
    }

    fn queue_linear(
        p: &Project,
        grid: &mut GridPlan,
        linear: &mut LinearState,
        track: usize,
        clip: Option<usize>,
        quantize: bool,
        launch: LaunchQuantization,
    ) -> Result<(), &'static str> {
        if linear.pending.iter().any(|q| q.track == track) {
            return Err("Clip switch already queued");
        }
        if let Some(ri) = clip {
            linear_source(p, track, ri)?;
        }
        let now = p.position_beats;
        let lead = (f64::from(p.tempo_at(now)) / 600.).max(0.125);
        let mut schedule = grid.tracks.borrow().clone();
        let regions = schedule.get_mut(track).ok_or("Clip selection changed")?;
        let phase = linear.phases.get(track).ok_or("Clip selection changed")?;
        let previous_phase = *phase;
        let previous_regions = regions.clone();
        let count = linear
            .pending
            .iter()
            .map(|q| q.previous_regions.len())
            .sum::<usize>()
            + previous_regions.len();
        let events = |r: &crate::model::Region| r.notes.len() + r.controls.len();
        let count_events = linear
            .pending
            .iter()
            .flat_map(|q| q.previous_regions.iter())
            .map(events)
            .sum::<usize>()
            + previous_regions.iter().map(events).sum::<usize>();
        if count > 256 || count_events > 100_000 {
            return Err("Scene clip limit reached");
        }
        let earliest = now + lead;
        let desired = match launch {
            LaunchQuantization::Beat => earliest.ceil(),
            LaunchQuantization::Bar => p.next_bar_start(earliest),
            _ => {
                if quantize {
                    p.next_bar_start(earliest)
                } else {
                    earliest.ceil()
                }
            }
        };
        let mut prefix = None;
        let (exit, boundary) = if phase.pick.is_some() {
            let natural = regions
                .iter()
                .map(|r| p.region_end_beats(r))
                .find(|&at| at > earliest)
                .ok_or("Scene clip limit reached")?;
            if matches!(launch, LaunchQuantization::Beat | LaunchQuantization::Bar) {
                if desired < natural - EPS {
                    prefix = regions
                        .iter()
                        .find(|r| {
                            p.region_start_beats(r) < desired - EPS
                                && p.region_end_beats(r) > desired + EPS
                        })
                        .and_then(|r| Self::clean_midi_prefix(p, r, desired));
                }
                let exit = if prefix.is_some() { desired } else { natural };
                // For audio or a sounding MIDI note, preserve the complete outgoing clip;
                // align the successor to the selected grid, intentionally leaving any gap.
                let boundary = if clip.is_none() {
                    exit
                } else {
                    Self::align_launch(p, exit, launch)
                };
                (exit, boundary)
            } else {
                (natural, natural)
            }
        } else {
            (desired, desired)
        };
        if !boundary.is_finite() || boundary <= earliest - EPS || boundary > MAX_BEAT {
            return Err("Invalid scene range");
        }
        regions.retain(|r| p.region_end_beats(r) <= exit + 0.0001);
        if let Some(prefix) = prefix {
            regions.push(prefix);
        }
        let mut phase = LinearPhase {
            pick: clip,
            next: boundary,
        };
        // A long currently playing cell may have its next boundary beyond the rolling
        // window. Stage its successor now so it is ready even without a GUI refresh.
        let horizon = grid.end.max(boundary + MIN_LENGTH);
        fill_linear_track(p, track, &mut phase, horizon, regions)?;
        if !linear_fits(&schedule) {
            return Err("Scene clip limit reached");
        }
        *grid.tracks.borrow_mut() = schedule;
        linear.phases[track] = phase;
        linear.pending.push(LinearChange {
            track,
            pick: clip,
            boundary,
            cancel_before: exit,
            previous_phase,
            previous_regions,
        });
        Ok(())
    }

    /// Migrate a compatible playing cycle to continuous independent phase when a user
    /// launches a non-tiling cell. Preserve the current and all existing future streams;
    /// the first rolling update disables the shared cycle before its next wrap.
    fn convert_to_linear(
        &mut self,
        p: &Project,
        track: usize,
        clip: Option<usize>,
        launch: LaunchQuantization,
    ) -> Result<(), &'static str> {
        let old = self.grid.as_ref().ok_or("Invalid scene range")?;
        let now = p.position_beats;
        let lead = (f64::from(p.tempo_at(now)) / 600.).max(0.125);
        if !self.midi_switches.is_empty()
            || self
                .queued_picks
                .as_ref()
                .is_some_and(|q| q != &self.live_picks)
            || old.end - now <= lead
        {
            return Err("Clip switch already queued");
        }
        let mut grid = GridPlan {
            tracks: std::cell::RefCell::new(old.tracks.borrow().clone()),
            start: old.start,
            end: old.end.max(now + LINEAR_LOOKAHEAD),
            revision: old.revision,
            rolling: true,
        };
        let mut linear = LinearState {
            phases: self
                .live_picks
                .iter()
                .copied()
                .map(|pick| LinearPhase {
                    pick,
                    next: old.end,
                })
                .collect(),
            pending: vec![],
            capture_start: None,
            capture_index: None,
        };
        {
            let mut tracks = grid.tracks.borrow_mut();
            for (ti, phase) in linear.phases.iter_mut().enumerate() {
                fill_linear_track(p, ti, phase, grid.end, &mut tracks[ti])?;
            }
        }
        Self::queue_linear(
            p,
            &mut grid,
            &mut linear,
            track,
            clip,
            self.quantize,
            launch,
        )?;
        self.queued_picks = Some(linear.phases.iter().map(|p| p.pick).collect());
        self.grid = Some(grid);
        self.linear = Some(linear);
        self.cycle_regions = None;
        // A common cycle that has not finished cannot be reconstructed as a complete
        // recorded part. Preserve already complete captures and end the old capture.
        self.invalidate_capture();
        self.grid_epoch = self.grid_epoch.wrapping_add(1);
        Ok(())
    }

    /// Capture only fully performed independent clip instances, with original offsets
    /// from a shared monotonic performance start. Do not copy planned future repetitions.
    fn capture_linear(&mut self, p: &Project, now: f64) {
        let (Some(grid), Some(linear), Some(c)) = (&self.grid, &mut self.linear, &mut self.capture)
        else {
            return;
        };
        if !c.recording {
            linear.capture_start = None;
            linear.capture_index = None;
            return;
        }
        if !c.armed || linear.capture_start.is_none() {
            linear.capture_start = Some(if c.armed { grid.start } else { now });
            linear.capture_index = None;
            c.armed = true;
        }
        let start = linear.capture_start.unwrap();
        let mut new = vec![vec![]; p.tracks.len()];
        for (ti, regions) in grid.tracks.borrow().iter().enumerate() {
            let previous = linear
                .capture_index
                .and_then(|i| c.cycles.get(i))
                .and_then(|cycle| cycle.tracks[ti].last())
                .map_or(start, |r| p.region_end_beats(r));
            for r in regions {
                if p.region_start_beats(r) >= previous - 0.0001
                    && p.region_start_beats(r) >= start - 0.0001
                    && p.region_end_beats(r) <= now + EPS
                {
                    new[ti].push(r.clone());
                }
            }
        }
        if new.iter().all(Vec::is_empty) {
            return;
        }
        let count = c
            .cycles
            .iter()
            .flat_map(|x| &x.tracks)
            .map(Vec::len)
            .sum::<usize>()
            + new.iter().map(Vec::len).sum::<usize>();
        let events = c
            .cycles
            .iter()
            .flat_map(|x| &x.tracks)
            .flatten()
            .map(|r| r.notes.len() + r.controls.len())
            .sum::<usize>()
            + new
                .iter()
                .flatten()
                .map(|r| r.notes.len() + r.controls.len())
                .sum::<usize>();
        if count > 4096 || events > 250_000 || now - start > MAX_LENGTH {
            c.recording = false;
            return;
        }
        let i = if let Some(i) = linear.capture_index {
            i
        } else {
            if c.cycles.len() >= MAX_CAPTURE_CYCLES {
                c.recording = false;
                return;
            }
            c.cycles.push(CapturedCycle {
                start,
                end: start,
                tracks: vec![vec![]; p.tracks.len()],
            });
            let i = c.cycles.len() - 1;
            linear.capture_index = Some(i);
            i
        };
        let cycle = &mut c.cycles[i];
        for (to, from) in cycle.tracks.iter_mut().zip(new) {
            for r in &from {
                cycle.end = cycle.end.max(p.region_end_beats(r));
            }
            to.extend(from);
        }
    }

    fn poll_linear(&mut self, p: &mut Project) {
        let now = p.position_beats;
        if !now.is_finite()
            || self.engine_wraps.take().is_some_and(|w| w != 0)
            || self.grid_previous.is_some_and(|prev| now < prev - EPS)
            || self.grid.as_ref().is_none_or(|g| now > g.end + EPS)
        {
            self.invalidate_capture();
            self.stop(p);
            return;
        }
        self.grid_previous = Some(now);
        self.capture_linear(p, now);
        let (Some(grid), Some(linear)) = (&mut self.grid, &mut self.linear) else {
            return;
        };
        linear.pending.retain(|q| {
            if now >= q.boundary - EPS {
                self.live_picks[q.track] = q.pick;
                false
            } else {
                true
            }
        });
        if linear.pending.is_empty() {
            self.queued_picks = None;
        } else {
            self.queued_picks = Some(linear.phases.iter().map(|p| p.pick).collect());
        }
        let refill = now + LINEAR_REFILL >= grid.end;
        let prune = grid
            .tracks
            .borrow()
            .iter()
            .flatten()
            .any(|r| p.region_end_beats(r) < now - LINEAR_HISTORY);
        if !refill && !prune {
            return;
        }
        let mut tracks = grid.tracks.borrow().clone();
        for t in &mut tracks {
            t.retain(|r| p.region_end_beats(r) >= now - LINEAR_HISTORY);
        }
        let mut phases = linear.phases.clone();
        let horizon = if refill {
            (now + LINEAR_LOOKAHEAD).min(MAX_BEAT)
        } else {
            grid.end
        };
        let result = if refill {
            phases.iter_mut().enumerate().try_for_each(|(ti, phase)| {
                fill_linear_track(p, ti, phase, horizon, &mut tracks[ti])
            })
        } else {
            Ok(())
        };
        if let Err(e) = result {
            self.grid_error = Some(e);
            self.invalidate_capture();
            self.stop(p);
            return;
        }
        if !linear_fits(&tracks) || horizon <= now + EPS {
            self.grid_error = Some("Scene clip limit reached");
            self.invalidate_capture();
            self.stop(p);
            return;
        }
        *grid.tracks.borrow_mut() = tracks;
        grid.end = horizon;
        linear.phases = phases;
        self.grid_epoch = self.grid_epoch.wrapping_add(1);
    }

    fn pending_track(&self, track: usize) -> bool {
        self.linear
            .as_ref()
            .is_some_and(|l| l.pending.iter().any(|q| q.track == track))
            || self.midi_switches.iter().any(|q| q.track == track)
            || self
                .queued_picks
                .as_ref()
                .is_some_and(|q| q.get(track) != self.live_picks.get(track))
    }
    fn cancel_clip(&mut self, p: &Project, track: usize) -> Result<(), &'static str> {
        if !self.pending_track(track) {
            return Err("Clip selection changed");
        }
        let grid = self.grid.as_mut().ok_or("Invalid scene range")?;
        if grid.revision != p.song_rev {
            return Err("Clip selection changed");
        }
        let now = p.position_beats;
        let lead = (f64::from(p.tempo_at(now)) / 600.).max(0.125);
        if !now.is_finite() {
            return Err("Invalid scene range");
        }
        if let Some(linear) = self.linear.as_mut() {
            let index = linear
                .pending
                .iter()
                .position(|q| q.track == track)
                .ok_or("Clip selection changed")?;
            let q = &linear.pending[index];
            // During an intentional audio alignment gap the old cell already ended.
            // Do not retroactively restore unheard audio or invalidate the captured prefix.
            if q.cancel_before <= now + lead + EPS {
                return Err("Clip change is too close to cancel");
            }
            let mut phase = q.previous_phase;
            let mut regions = q.previous_regions.clone();
            regions.retain(|r| p.region_end_beats(r) >= now - LINEAR_HISTORY);
            fill_linear_track(p, track, &mut phase, grid.end, &mut regions)?;
            let mut schedule = grid.tracks.borrow().clone();
            schedule[track] = regions;
            if !linear_fits(&schedule) {
                return Err("Scene clip limit reached");
            }
            *grid.tracks.borrow_mut() = schedule;
            linear.phases[track] = phase;
            linear.pending.remove(index);
            self.queued_picks = (!linear.pending.is_empty())
                .then(|| linear.phases.iter().map(|p| p.pick).collect());
            self.grid_epoch = self.grid_epoch.wrapping_add(1);
            return Ok(());
        }
        if let Some(index) = self.midi_switches.iter().position(|q| q.track == track) {
            let q = &self.midi_switches[index];
            if q.boundary <= now + lead + EPS {
                return Err("Clip change is too close to cancel");
            }
            let q = self.midi_switches.remove(index);
            grid.tracks.borrow_mut()[track] = q.previous;
            if let (Some(history), Some(previous)) = (&mut self.cycle_regions, q.previous_capture) {
                history[track] = previous;
            }
            self.grid_epoch = self.grid_epoch.wrapping_add(1);
        } else if grid.end <= now + lead + EPS {
            return Err("Clip change is too close to cancel");
        }
        if let Some(queued) = self.queued_picks.as_mut() {
            queued[track] = self.live_picks[track];
            if queued == &self.live_picks {
                self.queued_picks = None;
            }
        }
        Ok(())
    }

    fn queue_clip(
        &mut self,
        p: &Project,
        track: usize,
        clip: Option<usize>,
    ) -> Result<(), &'static str> {
        self.queue_clip_with_quantization(p, track, clip, self.launch_quantization)
    }
    fn queue_clip_with_quantization(
        &mut self,
        p: &Project,
        track: usize,
        clip: Option<usize>,
        q: LaunchQuantization,
    ) -> Result<(), &'static str> {
        if self.pending_track(track) {
            return Err("Clip switch already queued");
        }
        let current = self.live_picks.get(track).ok_or("Clip selection changed")?;
        if *current == clip {
            return Ok(());
        }
        let launch = effective_quantization(q, self.launch_quantization);
        if let Some(linear) = self.linear.as_mut() {
            let grid = self.grid.as_mut().ok_or("Invalid scene range")?;
            Self::queue_linear(p, grid, linear, track, clip, self.quantize, launch)?;
            self.queued_picks = Some(linear.phases.iter().map(|p| p.pick).collect());
            self.grid_epoch = self.grid_epoch.wrapping_add(1);
            return Ok(());
        }
        // A requested beat/bar grid is never silently downgraded to a common-cycle
        // retrigger. Migrate to independent mode or report that the cell cannot do so.
        if matches!(launch, LaunchQuantization::Beat | LaunchQuantization::Bar) {
            return self.convert_to_linear(p, track, clip, launch);
        }
        // A cell may divide the old scene yet have a different natural length/phase.
        // If safe, start it at the outgoing cell's own boundary rather than waiting for
        // a phase aligned with the old scene's origin. If migration is temporarily unsafe
        // (e.g. another transition pending), keep the established compatible-cycle path.
        let different_lengths = self
            .live_picks
            .get(track)
            .copied()
            .flatten()
            .zip(clip)
            .is_some_and(|(old, new)| {
                p.tracks
                    .get(track)
                    .and_then(|t| t.regions.get(old).zip(t.regions.get(new)))
                    .is_some_and(|(a, b)| {
                        (p.region_len_beats(a) - p.region_len_beats(b)).abs() > EPS
                    })
            });
        if self.earlier_midi
            && different_lengths
            && self.convert_to_linear(p, track, clip, launch).is_ok()
        {
            return Ok(());
        }
        let grid = self.grid.as_ref().ok_or("Invalid scene range")?;
        let mut picks = self
            .queued_picks
            .clone()
            .unwrap_or_else(|| self.live_picks.clone());
        let target = picks.get_mut(track).ok_or("Clip selection changed")?;
        *target = clip;
        if self.midi_switches.iter().any(|q| q.track == track) {
            return Err("Clip switch already queued");
        }
        let plan = match grid_plan_inner(p, &picks, grid.start, self.grid_bars, true) {
            Err("Clip lengths must fit the scene exactly") if self.earlier_midi => {
                return self.convert_to_linear(p, track, clip, launch)
            }
            result => result?,
        };
        self.stage_midi(p, track, clip, &plan);
        self.queued_picks = Some(picks);
        Ok(())
    }

    fn grid_boundary(&mut self, p: &mut Project) {
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        if let Some(c) = self.capture.as_mut().filter(|c| c.recording) {
            if c.armed && c.cycles.len() < MAX_CAPTURE_CYCLES {
                if let Some(tracks) = self.cycle_regions.as_ref() {
                    let events = |tracks: &Vec<Vec<crate::model::Region>>| {
                        tracks
                            .iter()
                            .flatten()
                            .map(|r| r.notes.len() + r.controls.len())
                            .sum::<usize>()
                    };
                    let total = c
                        .cycles
                        .iter()
                        .map(|cycle| events(&cycle.tracks))
                        .sum::<usize>()
                        + events(tracks);
                    let regions = c
                        .cycles
                        .iter()
                        .flat_map(|cycle| cycle.tracks.iter())
                        .map(Vec::len)
                        .sum::<usize>()
                        + tracks.iter().map(Vec::len).sum::<usize>();
                    if total <= 250_000 && regions <= 4096 {
                        c.cycles.push(CapturedCycle {
                            start: grid.start,
                            end: grid.end,
                            tracks: tracks.clone(),
                        });
                    } else {
                        c.recording = false;
                    }
                }
            }
            c.armed = true;
            if c.cycles.len() >= MAX_CAPTURE_CYCLES {
                c.recording = false;
            }
        }
        self.midi_switches.clear();
        if let Some(picks) = self
            .queued_picks
            .take()
            .filter(|picks| picks != &self.live_picks)
        {
            match grid_plan_inner(p, &picks, grid.start, self.grid_bars, true) {
                Ok(plan) => {
                    // The GUI observes the wrap after the audio block. Rewind to the grid
                    // start with the changed plan so a MIDI note at beat zero cannot be
                    // skipped by the engine's next-note cursor. This is intentionally a
                    // common-cycle retrigger, not a sample-accurate independent clock.
                    p.position_beats = plan.start;
                    self.expected_seek = Some(plan.start);
                    self.grid_previous = Some(plan.start);
                    self.cycle_regions = Some(plan.tracks.borrow().clone());
                    self.grid = Some(plan);
                    self.live_picks = picks;
                    self.grid_epoch = self.grid_epoch.wrapping_add(1);
                    self.grid_error = None;
                }
                Err(e) => self.grid_error = Some(e),
            }
        }
        if let Some(grid) = self.grid.as_ref() {
            self.cycle_regions = Some(grid.tracks.borrow().clone());
        }
    }

    /// If an engine update could not be accepted, the planned and heard performance may
    /// disagree. Preserve completed cycles, but never record the uncertain remainder.
    pub fn invalidate_capture(&mut self) {
        if let Some(c) = self.capture.as_mut() {
            c.recording = false;
            c.armed = false;
        }
    }

    /// Read the actual engine transport event serials before polling the scene. The native
    /// engine makes a cycle edge observable even after a stalled GUI frame. In the absence
    /// of an engine we keep the conservative local clock path.
    pub fn observe_engine(&mut self, state: Option<&prowave_engine::EngineState>) {
        let Some(state) = state else {
            self.engine_clock = None;
            self.engine_wraps = None;
            self.engine_seek = false;
            return;
        };
        let previous = self
            .engine_clock
            .replace((state.cycle_wraps, state.transport_seeks));
        let (wraps, seeks) = previous.map_or((0, 0), |(w, s)| {
            (
                state.cycle_wraps.wrapping_sub(w),
                state.transport_seeks.wrapping_sub(s),
            )
        });
        self.engine_wraps = Some(wraps);
        self.engine_seek = false;
        if self.grid.is_some() && seeks != 0 {
            let expected = self
                .expected_seek
                .take()
                .is_some_and(|b| (b - state.last_seek_beat).abs() <= EPS);
            // EngineSync initialization and the first grid sync may both enqueue the same
            // locator before the first audio callback. This is still the expected launch,
            // not a user seek. Multiple seeks during capture are ambiguous, so keep the
            // grid but conservatively disarm capture rather than invent a cycle.
            self.engine_seek = !expected;
            if expected {
                if seeks != 1 {
                    self.invalidate_capture();
                }
                self.engine_wraps = Some(0);
            }
        } else if let Some(target) = self.expected_seek {
            if state.playing && state.position_beats > target + 0.125 {
                self.expected_seek = None;
            }
        }
    }

    fn poll_grid(&mut self, p: &mut Project) {
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        let now = p.position_beats;
        let tolerance = ((grid.end - grid.start) * 0.4).clamp(EPS, 1.0);
        // A ruler seek must never create a phantom completed cycle. Stop capture and discard
        // pending cell transitions; retain previous completed cycles for append/undo.
        if self.engine_seek {
            self.engine_seek = false;
            if let Some(c) = self.capture.as_mut() {
                c.recording = false;
                c.armed = false;
            }
            // Explicit seek changes performance phase. Stop the overlay rather than trying
            // to reconstruct a hybrid timeline that may no longer correspond to playback.
            self.stop(p);
            return;
        }
        if self.linear.is_some() {
            self.poll_linear(p);
            return;
        }
        let inferred_wrap = self.grid_previous.is_some_and(|prev| {
            now < prev - EPS
                && prev >= grid.end - tolerance
                && now >= grid.start - EPS
                && now <= grid.start + tolerance
        });
        self.grid_previous = Some(now);
        let wraps = self.engine_wraps.take();
        // If multiple edges passed while the GUI was stalled, don't invent a recording of
        // unknown transitions. Keep already completed clips and stop capture safely.
        if wraps.is_some_and(|w| w > 1) {
            if let Some(c) = self.capture.as_mut() {
                c.recording = false;
                c.armed = false;
            }
        }
        if wraps.map_or(inferred_wrap, |w| w > 0) {
            self.grid_boundary(p);
        } else {
            let mut changed = false;
            self.midi_switches.retain(|q| {
                if now >= q.boundary - EPS {
                    grid.tracks.borrow_mut()[q.track] = q.steady.clone();
                    self.live_picks[q.track] = q.clip;
                    changed = true;
                    false
                } else {
                    true
                }
            });
            if changed {
                self.grid_epoch = self.grid_epoch.wrapping_add(1);
            }
        }
    }

    fn append_capture(&mut self, p: &mut Project) -> Result<(), &'static str> {
        let capture = self.capture.as_ref().ok_or("No completed cycles")?;
        if capture.recording || capture.cycles.is_empty() {
            return Err("No completed cycles");
        }
        if p.playing || p.recording || p.song_rev != capture.revision {
            return Err("Clip selection changed");
        }
        let mut origin = arrangement_append_start(p);
        let mut result = vec![Vec::new(); p.tracks.len()];
        let mut count = 0usize;
        let mut notes = 0usize;
        let map = p.tempo_map();
        for cycle in &capture.cycles {
            if !valid_range(origin, origin + cycle.end - cycle.start) {
                return Err("Invalid scene range");
            }
            let mut moved = cycle.tracks.clone();
            for track in &mut moved {
                for r in track {
                    let source = p.region_start_beats(r);
                    let length = p.region_len_beats(r);
                    let at = origin + source - cycle.start;
                    if r.audio.is_some() && !same_audio_timing(p, &map, source, at, length) {
                        return Err("Audio clips need matching tempo and full duration");
                    }
                    let bar = p.beats_to_bar(at);
                    r.start_bar = (bar + 1.0) as f32;
                    r.len_bars = (p.beats_to_bar(at + length) - bar) as f32;
                }
            }
            origin += cycle.end - cycle.start;
            for (to, from) in result.iter_mut().zip(moved) {
                count += from.len();
                notes += from
                    .iter()
                    .map(|r| r.notes.len() + r.controls.len())
                    .sum::<usize>();
                if count > 4096 || notes > 250_000 {
                    return Err("Scene clip limit reached");
                }
                to.extend(from);
            }
        }
        if count == 0 {
            return Err("No completed cycles");
        }
        for (t, r) in p.tracks.iter_mut().zip(result) {
            append_named(t, r);
        }
        p.song_rev = p.song_rev.wrapping_add(1);
        self.capture = None;
        Ok(())
    }

    /// Before sync on every frame. Quantization follows the actual playhead, not wall time.
    /// Engine cycles can jump backwards before a queued next bar; use the next cycle edge
    /// in that case. Stop, recording, bounce, and externally chased transport release it.
    pub fn poll(&mut self, p: &mut Project, busy: bool) {
        if self.grid.as_ref().is_some_and(|g| g.revision != p.song_rev) {
            self.stop(p);
            return;
        }
        if blocked(p, busy) || !p.playing {
            self.grid = None;
            self.linear = None;
            self.queued_picks = None;
            self.grid_previous = None;
            self.midi_switches.clear();
            self.cycle_regions = None;
            if let Some(c) = self.capture.as_mut() {
                c.recording = false;
            }
            self.active = None;
            self.pending = None;
            return;
        }
        if !self.open {
            self.stop(p);
            return;
        }
        self.poll_grid(p);
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        let now = p.position_beats;
        if !now.is_finite() {
            self.pending = None;
            return;
        }
        let wrapped = pending.wrap.is_some_and(|(start, end)| {
            // A normal cycle jump returns near its start, from near its end. A backward seek
            // elsewhere instead cancels the queued scene. Allow some GUI-frame jitter.
            let tolerance = ((end - start) * 0.4).clamp(EPS, 1.0);
            now < pending.previous - EPS
                && now >= start - EPS
                && now <= start + tolerance
                && pending.previous >= end - tolerance
                && pending.previous < end + EPS
        });
        if now >= pending.boundary - EPS || wrapped {
            let scene = pending.scene.clone();
            self.execute(p, scene);
        } else if now < pending.previous - EPS {
            self.pending = None;
        } else {
            pending.previous = now;
        }
    }

    /// Override only during EngineSync, leaving the baseline cycle untouched before/after.
    /// A drop guard restores locators even if the caller unwinds.
    pub fn with_cycle<R>(&self, p: &mut Project, sync: impl FnOnce(&mut Project) -> R) -> R {
        let Some(scene) = self.active.as_ref() else {
            return sync(p);
        };
        struct Restore<'a> {
            p: &'a mut Project,
            baseline: (bool, f64, f64),
            revision: u64,
            grid: Option<std::cell::RefMut<'a, Vec<Vec<crate::model::Region>>>>,
        }
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                (self.p.cycle, self.p.cycle_start, self.p.cycle_end) = self.baseline;
                if let Some(grid) = self.grid.as_mut() {
                    for (t, r) in self.p.tracks.iter_mut().zip(grid.iter_mut()) {
                        std::mem::swap(&mut t.regions, r);
                    }
                    self.p.song_rev = self.revision;
                }
            }
        }
        let baseline = (p.cycle, p.cycle_start, p.cycle_end);
        let revision = p.song_rev;
        let mut guard = Restore {
            p,
            baseline,
            revision,
            grid: self.grid.as_ref().map(|g| g.tracks.borrow_mut()),
        };
        if let Some(grid) = guard.grid.as_mut() {
            for (t, r) in guard.p.tracks.iter_mut().zip(grid.iter_mut()) {
                std::mem::swap(&mut t.regions, r);
            }
            guard.p.song_rev = revision ^ (1u64 << 63) ^ self.grid_epoch.rotate_left(27);
        }
        (guard.p.cycle, guard.p.cycle_start, guard.p.cycle_end) =
            (self.linear.is_none(), scene.start, scene.end);
        sync(&mut *guard.p)
    }

    /// Preserve usable transport when the app has no audio device. The native engine's
    /// normal sample-accurate cycle wrap is the production path.
    pub fn advance_without_engine(&self, p: &mut Project, dt: f64) {
        if !p.playing || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let map = p.tempo_map();
        let mut next = map.advance(p.position_beats, dt);
        if let Some((start, end)) = self.cycle(p) {
            if next >= end {
                let s = map.seconds_at(start);
                let e = map.seconds_at(end);
                if e > s {
                    next = map.beat_at(s + (map.seconds_at(next) - e).rem_euclid(e - s));
                }
            }
        }
        p.position_beats = next;
    }
}

const SCENE_ACCENT: egui::Color32 = egui::Color32::from_rgb(63, 209, 195);
const QUEUE_ACCENT: egui::Color32 = egui::Color32::from_rgb(246, 184, 82);
const MISSING_ACCENT: egui::Color32 = egui::Color32::from_rgb(230, 113, 112);

#[derive(Clone, Copy, PartialEq, Eq)]
enum PadState {
    Empty,
    Missing,
    Ready,
    Playing,
    Waiting,
    Queued,
}
impl PadState {
    fn label(self) -> &'static str {
        match self {
            Self::Empty => tr("Empty cell"),
            Self::Missing => tr("Missing source"),
            Self::Ready => tr("Ready"),
            Self::Playing => tr("Playing"),
            Self::Waiting => tr("Waiting"),
            Self::Queued => tr("Queued"),
        }
    }
    fn color(self, track: egui::Color32) -> egui::Color32 {
        match self {
            Self::Empty => crate::studio_panel::MUTED,
            Self::Missing => MISSING_ACCENT,
            Self::Ready => crate::painted_panel::mix(track, SCENE_ACCENT, 0.42),
            Self::Playing => SCENE_ACCENT,
            Self::Waiting | Self::Queued => QUEUE_ACCENT,
        }
    }
}

/// The playhead within the currently sounding instance, not a decorative animation.
fn pad_phase(p: &Project, state: &SceneState, track: usize) -> Option<f32> {
    if !p.playing {
        return None;
    }
    let grid = state.grid.as_ref()?;
    let regions = grid.tracks.borrow();
    let r = regions.get(track)?.iter().find(|r| {
        p.region_start_beats(r) <= p.position_beats + EPS
            && p.region_end_beats(r) > p.position_beats + EPS
    })?;
    let len = p.region_len_beats(r);
    (len.is_finite() && len > 0.)
        .then(|| ((p.position_beats - p.region_start_beats(r)) / len).clamp(0., 1.) as f32)
}

fn short_name(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.to_owned()
    } else {
        name.chars()
            .take(max.saturating_sub(1))
            .chain(std::iter::once('…'))
            .collect()
    }
}

/// Miniature preview is drawn from source MIDI events or the already loaded source peaks.
/// No invented waveform, fake meter, background media read, or expensive render on UI.
fn paint_pad_preview(
    ui: &egui::Ui,
    rect: egui::Rect,
    p: &Project,
    region: &crate::model::Region,
    color: egui::Color32,
) {
    use egui::{pos2, Stroke};
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3, crate::studio_panel::WELL);
    let ink = crate::painted_panel::mix(crate::studio_panel::MUTED, color, 0.7);
    if let Some(audio) = region.audio.as_ref() {
        let Some(peaks) = audio.peaks.get().filter(|v| !v.is_empty()) else {
            return;
        };
        if audio.file.frames == 0 {
            return;
        }
        let (start, len) = audio.part();
        if len == 0 {
            return;
        }
        let count = (rect.width() / 2.5).clamp(8., 64.) as usize;
        let map = |f: f64| ((f / audio.file.frames as f64) * peaks.len() as f64).floor() as usize;
        let center = rect.center().y;
        let half = rect.height() * 0.45;
        for i in 0..count {
            let frac = (i as f64 + 0.5) / count as f64;
            let frac = if region.params.reverse {
                1. - frac
            } else {
                frac
            };
            let index = map(start as f64 + frac * len as f64).min(peaks.len() - 1);
            let (lo, hi) = peaks[index];
            if !lo.is_finite() || !hi.is_finite() {
                continue;
            }
            let x = rect.left() + (i as f32 + 0.5) * rect.width() / count as f32;
            painter.line_segment(
                [
                    pos2(x, center - hi.clamp(-1., 1.) * half),
                    pos2(x, center - lo.clamp(-1., 1.) * half),
                ],
                Stroke::new(1.3, ink),
            );
        }
    } else if !region.notes.is_empty() {
        let duration = p.region_len_beats(region).max(MIN_LENGTH) as f32;
        let range = region
            .notes
            .iter()
            .take(128)
            .fold((127u8, 0u8), |(lo, hi), n| {
                (lo.min(n.pitch), hi.max(n.pitch))
            });
        let pitch_span = (range.1.saturating_sub(range.0)).max(8) as f32;
        // Beat ticks are timing references, not fake signal.
        for beat in 1..(duration.floor() as usize).min(16) {
            let x = rect.left() + rect.width() * beat as f32 / duration;
            painter.line_segment(
                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                Stroke::new(0.7, crate::studio_panel::EDGE),
            );
        }
        for n in region.notes.iter().take(128) {
            if !n.start.is_finite() || !n.len.is_finite() {
                continue;
            }
            let x = rect.left() + rect.width() * (n.start / duration).clamp(0., 1.);
            let end = rect.left() + rect.width() * ((n.start + n.len) / duration).clamp(0., 1.);
            let y = rect.bottom()
                - 3.
                - (rect.height() - 6.) * f32::from(n.pitch.saturating_sub(range.0)) / pitch_span;
            painter.rect_filled(
                egui::Rect::from_min_max(
                    pos2(x, y - 1.),
                    pos2(end.max(x + 1.5).min(rect.right()), y + 1.5),
                ),
                1,
                ink,
            );
        }
    }
}

struct PadView<'a> {
    track: usize,
    slot: usize,
    width: f32,
    region: Option<&'a crate::model::Region>,
    state: PadState,
    track_color: egui::Color32,
    phase: Option<f32>,
    enabled: bool,
}
fn draw_pad(ui: &mut egui::Ui, p: &Project, v: PadView<'_>) -> egui::Response {
    use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
    let (rect, _) = ui.allocate_exact_size(vec2(v.width, 82.), Sense::hover());
    let id = ui.make_persistent_id(("scene-pad", v.track, v.slot));
    let response = ui.interact(
        rect,
        id,
        if v.enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let color = v.state.color(v.track_color);
    let name = v.region.map_or(v.state.label(), |r| r.name.as_str());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let amount = if v.state == PadState::Playing {
            0.26
        } else if v.state == PadState::Queued {
            0.16
        } else {
            0.07
        };
        let fill = crate::painted_panel::mix(
            crate::studio_panel::FACE,
            color,
            amount
                + if response.hovered() && v.enabled {
                    0.12
                } else {
                    0.
                },
        );
        let border = crate::painted_panel::mix(
            crate::studio_panel::EDGE,
            color,
            if matches!(
                v.state,
                PadState::Playing | PadState::Queued | PadState::Missing
            ) {
                0.85
            } else {
                0.35
            },
        );
        painter.rect(
            rect,
            8,
            fill,
            Stroke::new(
                if v.state == PadState::Playing {
                    1.8
                } else {
                    1.0
                },
                border,
            ),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            Rect::from_min_size(rect.left_top() + vec2(8., 0.), vec2(rect.width() - 16., 2.)),
            1,
            color,
        );
        painter.text(
            rect.left_top() + vec2(9., 9.),
            Align2::LEFT_TOP,
            format!("{:02}", v.slot + 1),
            FontId::monospace(11.),
            color,
        );
        let title_rect = Rect::from_min_max(
            rect.left_top() + vec2(31., 4.),
            rect.right_top() + vec2(-24., 25.),
        );
        ui.painter_at(title_rect).text(
            title_rect.left_center(),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.5),
            crate::studio_panel::TEXT,
        );
        let icon = pos2(rect.right() - 13., rect.top() + 14.);
        match v.state {
            PadState::Queued => {
                painter.circle_stroke(icon, 5., Stroke::new(1.4, color));
                painter.line_segment([icon, icon + vec2(0., -3.)], Stroke::new(1.3, color));
                painter.line_segment([icon, icon + vec2(3., 1.)], Stroke::new(1.3, color));
            }
            PadState::Playing => {
                painter.circle_filled(icon, 4.5, color);
                painter.circle_stroke(icon, 7., Stroke::new(1., color));
            }
            PadState::Ready if v.enabled => {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        icon + vec2(-3.5, -5.),
                        icon + vec2(4.5, 0.),
                        icon + vec2(-3.5, 5.),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
            _ => {
                painter.circle_stroke(icon, 3.8, Stroke::new(1., color));
            }
        }
        let preview = Rect::from_min_max(
            rect.left_top() + vec2(9., 28.),
            rect.right_bottom() - vec2(9., 23.),
        );
        if let Some(r) = v.region {
            paint_pad_preview(ui, preview, p, r, color);
        } else {
            painter.rect_stroke(
                preview,
                3,
                Stroke::new(1., crate::studio_panel::EDGE),
                StrokeKind::Inside,
            );
        }
        if let Some(phase) = v.phase {
            let x = preview.left() + phase * preview.width();
            painter.line_segment(
                [pos2(x, preview.top()), pos2(x, preview.bottom())],
                Stroke::new(1.7, SCENE_ACCENT),
            );
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(preview.left(), preview.bottom() - 2.),
                    pos2(x, preview.bottom()),
                ),
                1,
                SCENE_ACCENT,
            );
        }
        painter.text(
            rect.left_bottom() + vec2(9., -7.),
            Align2::LEFT_BOTTOM,
            v.state.label(),
            FontId::proportional(11.),
            color,
        );
        if let Some(r) = v.region {
            let duration = format!("{:.1} {}", p.region_len_beats(r), tr("Beat"));
            let right = rect.right_bottom() - vec2(9., 7.);
            let label = ui.painter().layout_no_wrap(
                duration.clone(),
                FontId::monospace(10.),
                Color32::GRAY,
            );
            if label.size().x < rect.width() * 0.50 {
                painter.text(
                    right,
                    Align2::RIGHT_BOTTOM,
                    duration,
                    FontId::monospace(10.),
                    crate::studio_panel::MUTED,
                );
            }
        }
    }
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique(("scene-test-pad", v.track, v.slot)), rect));
    response.on_hover_text(format!(
        "{} · {}",
        name,
        if v.state == PadState::Queued {
            tr("Cancel queued clip")
        } else {
            v.state.label()
        }
    ))
}

fn is_grid_track(t: &crate::model::Track) -> bool {
    matches!(
        t.kind,
        crate::model::TrackKind::Audio
            | crate::model::TrackKind::Instrument
            | crate::model::TrackKind::Drummer
    )
}
fn source_selector(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    t: &crate::model::Track,
    pick: &mut Option<usize>,
    width: f32,
) {
    let name = pick
        .and_then(|i| t.regions.get(i))
        .map_or(tr("None"), |r| r.name.as_str());
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .truncate()
        .selected_text(name)
        .show_ui(ui, |ui| {
            ui.selectable_value(pick, None, tr("None"));
            for (ri, r) in t.regions.iter().enumerate().take(256) {
                if r.folder.is_none() && r.generated.is_none() {
                    ui.selectable_value(pick, Some(ri), &r.name);
                }
            }
        });
}
fn quant_selector(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut LaunchQuantization,
    inherit: bool,
    width: f32,
) {
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .truncate()
        .selected_text(quantization_name(*value))
        .show_ui(ui, |ui| {
            if inherit {
                ui.selectable_value(
                    value,
                    LaunchQuantization::Scene,
                    quantization_name(LaunchQuantization::Scene),
                );
            }
            for q in [
                LaunchQuantization::ClipEnd,
                LaunchQuantization::Beat,
                LaunchQuantization::Bar,
            ] {
                ui.selectable_value(value, q, quantization_name(q));
            }
        });
}
fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(
        egui::RichText::new(label)
            .strong()
            .color(crate::studio_panel::TEXT),
    )
    .fill(crate::painted_panel::mix(
        crate::studio_panel::FACE,
        SCENE_ACCENT,
        0.29,
    ))
    .stroke(egui::Stroke::new(1., SCENE_ACCENT))
}
fn transport_panel(ui: &mut egui::Ui, p: &mut Project, state: &mut SceneState, unavailable: bool) {
    crate::studio_panel::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.small(tr("Beat"));
                ui.label(
                    egui::RichText::new(format!("{:07.2}", p.position_beats))
                        .monospace()
                        .size(22.)
                        .color(SCENE_ACCENT),
                );
            });
            ui.separator();
            ui.vertical(|ui| {
                if let Some(s) = state.active.as_ref() {
                    ui.label(
                        egui::RichText::new(trf("Active scene: {}", &[&s.name]))
                            .strong()
                            .color(SCENE_ACCENT),
                    );
                } else {
                    ui.label(egui::RichText::new(tr("Ready")).strong());
                }
                if let Some(q) = state.pending.as_ref() {
                    ui.colored_label(
                        QUEUE_ACCENT,
                        format!(
                            "{}  ·  {:.2}",
                            trf("Queued scene: {}", &[&q.scene.name]),
                            q.boundary
                        ),
                    );
                } else if state.grid.is_some() {
                    let a = state
                        .live_picks
                        .iter()
                        .enumerate()
                        .filter(|(ti, pick)| pick.is_some() && pad_phase(p, state, *ti).is_some())
                        .count();
                    let q = state
                        .live_picks
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| state.pending_track(*i))
                        .count();
                    ui.small(format!(
                        "{} {}   ·   {} {}",
                        tr("Playing"),
                        a,
                        tr("Queued"),
                        q
                    ));
                } else {
                    ui.small(tr("Scene playback leaves the project cycle unchanged."));
                }
            });
            if ui
                .add_enabled(
                    state.pending.is_some(),
                    egui::Button::new(tr("Cancel queued launch")),
                )
                .clicked()
            {
                state.pending = None;
            }
            if ui
                .add_enabled(
                    state.active.is_some(),
                    egui::Button::new(tr("Stop Scene"))
                        .stroke(egui::Stroke::new(1., MISSING_ACCENT)),
                )
                .clicked()
            {
                state.stop(p);
            }
        });
        if unavailable {
            ui.colored_label(
                QUEUE_ACCENT,
                tr("Unavailable while recording, bouncing or following external clock."),
            );
        }
    });
}
fn capture_panel(ui: &mut egui::Ui, p: &mut Project, state: &mut SceneState, unavailable: bool) {
    crate::studio_panel::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let recording = state.capture.as_ref().is_some_and(|c| c.recording);
        ui.horizontal_wrapped(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(10., 10.), egui::Sense::hover());
            let color = if recording {
                MISSING_ACCENT
            } else {
                crate::studio_panel::EDGE
            };
            ui.painter().circle_filled(r.center(), 4.4, color);
            ui.strong(tr("Capture Cycles"));
            ui.label(
                egui::RichText::new(format!(
                    "{:02}",
                    state.capture.as_ref().map_or(0, |c| c.cycles.len())
                ))
                .monospace()
                .color(if recording {
                    MISSING_ACCENT
                } else {
                    SCENE_ACCENT
                }),
            );
            if recording {
                ui.colored_label(MISSING_ACCENT, tr("Recording"));
            }
            if ui
                .add_enabled(
                    state.grid.is_some()
                        && !recording
                        && !unavailable
                        && state.capture.as_ref().is_none_or(|c| c.cycles.is_empty()),
                    primary(tr("Capture Cycles")),
                )
                .clicked()
            {
                state.capture = Some(GridCapture {
                    revision: p.song_rev,
                    cycles: Vec::new(),
                    recording: true,
                    armed: false,
                });
            }
            if ui
                .add_enabled(recording, egui::Button::new(tr("Stop Capture")))
                .clicked()
            {
                if let Some(c) = state.capture.as_mut() {
                    c.recording = false;
                }
            }
            if ui
                .add_enabled(
                    !p.playing
                        && !recording
                        && state.capture.as_ref().is_some_and(|c| !c.cycles.is_empty()),
                    egui::Button::new(tr("Append Capture")),
                )
                .clicked()
            {
                state.grid_error = state.append_capture(p).err();
            }
            if ui
                .add_enabled(
                    state.capture.is_some() && !recording,
                    egui::Button::new(tr("Discard Capture")),
                )
                .clicked()
            {
                state.capture = None;
            }
        });
    });
}
fn grid_controls(ui: &mut egui::Ui, p: &mut Project, state: &mut SceneState, unavailable: bool) {
    crate::studio_panel::card().show(ui,|ui| {
        ui.horizontal_wrapped(|ui|{
            ui.strong(tr("Clip Grid"));ui.label(tr("Bars"));ui.add_enabled(state.grid.is_none(),egui::DragValue::new(&mut state.grid_bars).range(1..=16));
            ui.label(tr("Launch quantization"));quant_selector(ui,"scene-launch-quantization",&mut state.launch_quantization,false,90.);
            ui.checkbox(&mut state.earlier_midi,tr("Earlier audio and MIDI clip boundaries"));
        });
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(!unavailable&&!p.playing,primary(tr("Audition Clip Grid"))).clicked(){let origin=p.bar_start(p.position_beats);match audition_grid_plan(p,&state.picks,origin,state.grid_bars){Ok(plan)=>{state.start_grid(p,plan);state.grid_error=None;},Err(e)=>state.grid_error=Some(e)}}
            if ui.add_enabled(!unavailable&&!p.playing,egui::Button::new(tr("Append Grid to Arrangement"))).clicked(){match grid_plan(p,&state.picks,arrangement_append_start(p),state.grid_bars){Ok(plan)=>{commit_grid(p,plan);state.grid_error=None;},Err(e)=>state.grid_error=Some(e)}}
        });
        ui.small(tr("Select one source clip per track; each repeats within the scene."));
        ui.collapsing(tr("Quick Help"),|ui|{
            ui.small(tr("During playback, beat/bar launches align after a safe clip end or a clean MIDI cut."));
            ui.small(tr("Independent launches need plain clips. MIDI processing and crossfades use the compatible clip-end cycle path."));
        });
    });
}
fn clip_matrix(ui: &mut egui::Ui, p: &mut Project, state: &mut SceneState, unavailable: bool) {
    let resolved = state.slots.iter().flatten().filter(|x| x.is_some()).count();
    let missing = p.clip_bank.len().saturating_sub(resolved);
    ui.horizontal_wrapped(|ui| {
        ui.strong(tr("Reusable clip slots"));
        if missing > 0 {
            ui.colored_label(QUEUE_ACCENT, trf("Missing clip cells: {}", &[&missing]));
            if ui.button(tr("Clear missing clip cells")).clicked() {
                clear_missing_cells(p);
                state.slots = resolve_bank(p);
            }
        }
    });
    let mut slot_launch = None;
    let mut assignments = Vec::new();
    let mut quantization_changes = Vec::new();
    let mut refresh = false;
    let max_height = (ui.ctx().content_rect().height() * 0.61).clamp(170., 620.);
    egui::ScrollArea::vertical()
        .id_salt("performance-matrix")
        .max_height(max_height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (ti, t) in p
                .tracks
                .iter()
                .enumerate()
                .take(128)
                .filter(|(_, t)| is_grid_track(t))
            {
                crate::studio_panel::card().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(4., 22.), egui::Sense::hover());
                        ui.painter().rect_filled(r, 2, t.color);
                        ui.label(egui::RichText::new(short_name(&t.name, 34)).strong())
                            .on_hover_text(&t.name);
                        ui.small(if t.kind == crate::model::TrackKind::Audio {
                            tr("Audio")
                        } else {
                            tr("MIDI")
                        });
                        ui.label(tr("Source"));
                        source_selector(ui, ("grid-source", ti), t, &mut state.picks[ti], 104.);
                        if state.pending_track(ti) {
                            if ui
                                .add_enabled(
                                    !unavailable,
                                    egui::Button::new(tr("Cancel queued clip")),
                                )
                                .clicked()
                            {
                                state.grid_error = state.cancel_clip(p, ti).err();
                            }
                        } else if ui
                            .add_enabled(
                                !unavailable
                                    && state.grid.is_some()
                                    && state.live_picks.get(ti).is_some_and(Option::is_some),
                                egui::Button::new(tr("Stop Track Clip")),
                            )
                            .clicked()
                        {
                            state.grid_error = state.queue_clip(p, ti, None).err();
                        }
                    });
                    let available = ui.available_width();
                    let columns = if available >= 620. {
                        4
                    } else if available >= 272. {
                        2
                    } else {
                        1
                    };
                    let width = ((available - ui.spacing().item_spacing.x * (columns - 1) as f32)
                        / columns as f32)
                        .max(112.);
                    for first in (0..CLIP_SLOTS).step_by(columns) {
                        ui.horizontal_top(|ui| {
                            for si in first..(first + columns).min(CLIP_SLOTS) {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(width, if width >= 155. { 132. } else { 156. }),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(width);
                                        let pick = state.slots[ti][si];
                                        let region = pick.and_then(|i| t.regions.get(i));
                                        let pending = state.pending_track(ti);
                                        let active = state.grid.is_some()
                                            && state.live_picks.get(ti) == Some(&pick)
                                            && pick.is_some();
                                        let queued = pending
                                            && pick.is_some()
                                            && state.queued_picks.as_ref().is_some_and(|q| {
                                                q.get(ti) == Some(&pick)
                                                    && q.get(ti) != state.live_picks.get(ti)
                                            });
                                        let phase =
                                            active.then(|| pad_phase(p, state, ti)).flatten();
                                        let has_ref = p.clip_bank.iter().any(|c| {
                                            c.track == t.name
                                                && c.kind == track_identity(t)
                                                && usize::from(c.slot) == si
                                        });
                                        let presentation = if queued {
                                            PadState::Queued
                                        } else if active && phase.is_some() {
                                            PadState::Playing
                                        } else if active {
                                            PadState::Waiting
                                        } else if region.is_some() {
                                            PadState::Ready
                                        } else if has_ref {
                                            PadState::Missing
                                        } else {
                                            PadState::Empty
                                        };
                                        let enabled = !unavailable
                                            && region.is_some()
                                            && (state.grid.is_some() || !p.playing)
                                            && (queued || !pending && !active);
                                        let mut quant = cell_quantization(p, ti, si);
                                        let old_quant = quant;
                                        let response = draw_pad(
                                            ui,
                                            p,
                                            PadView {
                                                track: ti,
                                                slot: si,
                                                width,
                                                region,
                                                state: presentation,
                                                track_color: t.color,
                                                phase,
                                                enabled,
                                            },
                                        );
                                        if response.clicked() && enabled {
                                            if queued {
                                                state.grid_error = state.cancel_clip(p, ti).err();
                                            } else if resolve_slot(p, ti, si) != pick {
                                                state.grid_error = Some("Clip selection changed");
                                                refresh = true;
                                            } else if state.grid.is_some() {
                                                state.grid_error = state
                                                    .queue_clip_with_quantization(
                                                        p, ti, pick, quant,
                                                    )
                                                    .err();
                                            } else {
                                                slot_launch = Some((ti, pick));
                                            }
                                        }
                                        let previous = state.slots[ti][si];
                                        let source =
                                            |ui: &mut egui::Ui,
                                             pick: &mut Option<usize>,
                                             w: f32| {
                                                ui.label(
                                                    egui::RichText::new(tr("Source"))
                                                        .size(10.)
                                                        .color(crate::studio_panel::MUTED),
                                                );
                                                source_selector(
                                                    ui,
                                                    ("slot-source", ti, si),
                                                    t,
                                                    pick,
                                                    (w - 5.).max(60.),
                                                );
                                            };
                                        let quantize =
                                            |ui: &mut egui::Ui,
                                             quant: &mut LaunchQuantization,
                                             pick: Option<usize>,
                                             w: f32| {
                                                ui.label(
                                                    egui::RichText::new(tr("Quantize"))
                                                        .size(10.)
                                                        .color(crate::studio_panel::MUTED),
                                                );
                                                ui.add_enabled_ui(pick.is_some(), |ui| {
                                                    quant_selector(
                                                        ui,
                                                        ("slot-quantization", ti, si),
                                                        quant,
                                                        true,
                                                        (w - 5.).max(60.),
                                                    )
                                                });
                                            };
                                        if width >= 155. {
                                            let half = (width - ui.spacing().item_spacing.x) * 0.5;
                                            ui.horizontal_top(|ui| {
                                                ui.allocate_ui_with_layout(
                                                    egui::vec2(half, 40.),
                                                    egui::Layout::top_down(egui::Align::Min),
                                                    |ui| {
                                                        ui.set_width(half);
                                                        source(ui, &mut state.slots[ti][si], half);
                                                    },
                                                );
                                                ui.allocate_ui_with_layout(
                                                    egui::vec2(half, 40.),
                                                    egui::Layout::top_down(egui::Align::Min),
                                                    |ui| {
                                                        ui.set_width(half);
                                                        quantize(
                                                            ui,
                                                            &mut quant,
                                                            state.slots[ti][si],
                                                            half,
                                                        );
                                                    },
                                                );
                                            });
                                        } else {
                                            source(ui, &mut state.slots[ti][si], width);
                                            quantize(ui, &mut quant, state.slots[ti][si], width);
                                        }
                                        if previous != state.slots[ti][si] {
                                            assignments.push((ti, si, state.slots[ti][si]));
                                        }
                                        if quant != old_quant {
                                            quantization_changes.push((ti, si, quant));
                                        }
                                    },
                                );
                            }
                        });
                    }
                });
                ui.add_space(3.);
            }
        });
    for (ti, slot, pick) in assignments {
        state.grid_error = assign_cell(p, ti, slot, pick).err();
        refresh = true;
    }
    if refresh {
        state.slots = resolve_bank(p);
    }
    for (ti, slot, q) in quantization_changes {
        state.grid_error = set_cell_quantization(p, ti, slot, q).err();
    }
    if let Some((ti, pick)) = slot_launch {
        state.picks[ti] = pick;
        match audition_grid_plan(
            p,
            &state.picks,
            p.bar_start(p.position_beats),
            state.grid_bars,
        ) {
            Ok(plan) => {
                state.start_grid(p, plan);
                state.grid_error = None;
            }
            Err(e) => state.grid_error = Some(e),
        }
    }
}
fn marker_panel(
    ui: &mut egui::Ui,
    p: &mut Project,
    state: &mut SceneState,
    scenes: &[Scene],
    busy: bool,
    unavailable: bool,
) {
    crate::studio_panel::card().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr("Marker Scenes"));
            ui.checkbox(&mut state.quantize, tr("Launch on next bar"));
        });
        if scenes.is_empty() {
            ui.small(tr("Add arrangement markers or choose a range below."));
        }
        egui::ScrollArea::vertical()
            .id_salt("marker-scenes")
            .max_height(240.)
            .show(ui, |ui| {
                for scene in scenes {
                    let active = state.active.as_ref() == Some(scene);
                    let queued = state.pending.as_ref().is_some_and(|q| q.scene == *scene);
                    let selected = state.selected.as_ref() == Some(scene);
                    let color = if active {
                        SCENE_ACCENT
                    } else if queued {
                        QUEUE_ACCENT
                    } else {
                        crate::studio_panel::EDGE
                    };
                    let text = format!("{}  ·  {:.2}–{:.2}", scene.name, scene.start, scene.end);
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(text).color(
                                if active || queued {
                                    color
                                } else {
                                    crate::studio_panel::TEXT
                                },
                            ))
                            .selected(selected)
                            .min_size(egui::vec2(ui.available_width(), 32.))
                            .stroke(egui::Stroke::new(1., color)),
                        )
                        .clicked()
                    {
                        state.selected = Some(scene.clone());
                    }
                }
            });
        if ui
            .add_enabled(
                !unavailable && state.selected.is_some(),
                primary(tr("Launch Scene")),
            )
            .clicked()
        {
            if let Some(s) = state.selected.clone() {
                state.launch(p, s, busy);
            }
        }
    });
    crate::studio_panel::card().show(ui, |ui| {
        ui.strong(tr("Custom Range (beats)"));
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Start:"));
            ui.add(
                egui::DragValue::new(&mut state.manual.0)
                    .range(0.0..=MAX_BEAT)
                    .speed(0.25)
                    .max_decimals(3),
            );
            ui.label(tr("End:"));
            ui.add(
                egui::DragValue::new(&mut state.manual.1)
                    .range(0.0..=MAX_BEAT)
                    .speed(0.25)
                    .max_decimals(3),
            );
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    valid_range(p.cycle_start, p.cycle_end),
                    egui::Button::new(tr("Use Cycle Range")),
                )
                .clicked()
            {
                state.manual = (p.cycle_start, p.cycle_end);
            }
            if ui
                .add_enabled(
                    !unavailable && valid_range(state.manual.0, state.manual.1),
                    primary(tr("Launch Range")),
                )
                .clicked()
            {
                state.launch(
                    p,
                    Scene {
                        name: tr("Custom Range (beats)").into(),
                        start: state.manual.0,
                        end: state.manual.1,
                    },
                    busy,
                );
            }
        });
    });
}
fn error_message(e: &str) -> &str {
    match e {
    "Invalid scene range"=>tr("Invalid scene range"),"Clip selection changed"=>tr("Clip selection changed"),"Choose plain MIDI or audio clips"=>tr("Choose plain MIDI or audio clips"),
    "Clip lengths must fit the scene exactly"=>tr("Clip lengths must fit the scene exactly"),"Audio clips need matching tempo and full duration"=>tr("Audio clips need matching tempo and full duration"),
    "Scene clip limit reached"=>tr("Scene clip limit reached"),"No completed cycles"=>tr("No completed cycles"),"Clip switch already queued"=>tr("Clip switch already queued"),
    "Clip change is too close to cancel"=>tr("Clip change is too close to cancel"),"Independent launch unavailable with MIDI processing, Groove, Spotlight or crossfades"=>tr("Independent launch unavailable with MIDI processing, Groove, Spotlight or crossfades"),
    "Wait for Flex rendering before launching the clip"=>tr("Wait for Flex rendering before launching the clip"),_=>e,
}
}
fn draw_console(
    ui: &mut egui::Ui,
    p: &mut Project,
    state: &mut SceneState,
    scenes: &[Scene],
    busy: bool,
) {
    let unavailable = blocked(p, busy);
    let paired = !state.marker_tab && ui.available_width() >= 680.;
    if paired {
        let left = (ui.available_width() * 0.52).max(340.);
        let right = (ui.available_width() - left - ui.spacing().item_spacing.x).max(300.);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(left, 78.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    transport_panel(ui, p, state, unavailable);
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(right, 78.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right);
                    capture_panel(ui, p, state, unavailable);
                },
            );
        });
    } else {
        transport_panel(ui, p, state, unavailable);
    }
    ui.horizontal(|ui| {
        let grid_tab = ui.selectable_label(!state.marker_tab, tr("Clip Grid"));
        let marker_tab = ui.selectable_label(state.marker_tab, tr("Marker Scenes"));
        #[cfg(test)]
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::unique("scene-test-grid-tab"), grid_tab.rect);
            d.insert_temp(egui::Id::unique("scene-test-marker-tab"), marker_tab.rect);
        });
        if grid_tab.clicked() {
            state.marker_tab = false;
        }
        if marker_tab.clicked() {
            state.marker_tab = true;
        }
    });
    if state.marker_tab {
        marker_panel(ui, p, state, scenes, busy, unavailable);
    } else {
        grid_controls(ui, p, state, unavailable);
        if !paired {
            capture_panel(ui, p, state, unavailable);
        }
        clip_matrix(ui, p, state, unavailable);
    }
    if let Some(e) = state.grid_error {
        crate::studio_panel::card().show(ui, |ui| {
            ui.colored_label(QUEUE_ACCENT, error_message(e));
        });
    }
}
/// Populate the built-in synthetic demo's real reusable cells for screenshot mode only.
/// The caller constructs that demo before calling; never touch playback or user media.
pub(crate) fn seed_studio_preview(p: &mut Project) {
    let choices: Vec<_> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| is_grid_track(t))
        .take(4)
        .flat_map(|(ti, t)| {
            t.regions
                .iter()
                .enumerate()
                .filter(|(_, r)| r.folder.is_none() && r.generated.is_none())
                .take(CLIP_SLOTS)
                .enumerate()
                .map(move |(slot, (ri, _))| (ti, slot, ri))
        })
        .collect();
    for (ti, slot, ri) in choices {
        let _ = assign_cell(p, ti, slot, Some(ri));
    }
}

pub fn show(ctx: &egui::Context, p: &mut Project, state: &mut SceneState, busy: bool) {
    if !state.open {
        return;
    }
    if !state.initialized {
        state.manual = if valid_range(p.cycle_start, p.cycle_end) {
            (p.cycle_start, p.cycle_end)
        } else {
            (
                p.bar_start(p.position_beats),
                p.next_bar_start(p.position_beats),
            )
        };
        state.initialized = true;
    }
    let scenes = marker_scenes(p);
    if state.selected.as_ref().is_some_and(|s| !scenes.contains(s)) {
        state.selected = None;
    }
    if state.slots_revision != Some(p.song_rev) {
        state.picks.clear();
        state.slots = resolve_bank(p);
        state.slots_revision = Some(p.song_rev);
    }
    state.picks.resize(p.tracks.len(), None);
    state.slots.resize(p.tracks.len(), [None; CLIP_SLOTS]);
    let mut open = true;
    let screen = ctx.content_rect();
    let width = (screen.width() - 42.).clamp(260., 740.);
    let height = (screen.height() - 55.).clamp(220., 590.);
    let max_height = (screen.height() - 30.).max(220.);
    egui::Window::new(tr("Scene Launcher"))
        .title_bar(false)
        .collapsible(false)
        .movable(true)
        .id(egui::Id::unique("scene_launcher_beta"))
        .open(&mut open)
        .frame(crate::studio_panel::frame(SCENE_ACCENT))
        .default_width(width)
        .default_height(height)
        .min_width(width.min(350.))
        .max_width((screen.width() - 20.).max(260.))
        .max_height(max_height)
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, SCENE_ACCENT);
            crate::studio_panel::window_header(
                ui,
                tr("Scene Launcher"),
                tr("Launch arrangement ranges or audition a clip grid."),
                SCENE_ACCENT,
            );
            // Keep the real close header outside scrollable performance controls.
            let body_height = ui.available_height().clamp(90., max_height);
            egui::ScrollArea::vertical()
                .id_salt("scene-console-body")
                .max_height(body_height)
                .auto_shrink([false, true])
                .show(ui, |ui| draw_console(ui, p, state, &scenes, busy));
        });
    if !open {
        state.open = false;
        state.stop(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene(start: f64, end: f64) -> Scene {
        Scene {
            name: "Test".into(),
            start,
            end,
        }
    }
    fn launcher() -> SceneState {
        SceneState {
            open: true,
            ..Default::default()
        }
    }

    #[test]
    fn grid_tiles_independent_midi_and_audio_and_commit_is_undoable_and_saved() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("test.wav");
        // Synthetic constant signal for an audio-path regression, not musical content.
        prowave_engine::write_wav(&audio, &vec![0.1; 48_000 * 2], 48_000).unwrap();
        let mut p = Project::empty();
        p.tempo = 120.0;
        let midi = 0;
        let r = p.add_midi_region(midi, 3.0, 1.0).unwrap();
        p.tracks[midi].regions[r].notes.push(crate::model::Note {
            pitch: 60,
            vel: 80,
            start: 0.0,
            len: 0.5,
        });
        crate::import::import_audio(&mut p, &audio, &egui::Context::default()).unwrap();
        let audio_track = p.selected_track;
        let picks = vec![Some(r), Some(0)];
        let before = crate::file_commands::content(&p);
        let plan = grid_plan(&p, &picks, 0.0, 2).unwrap();
        assert_eq!(plan.tracks.borrow()[midi].len(), 2);
        assert_eq!(plan.tracks.borrow()[audio_track].len(), 4);
        let mut scene = launcher();
        scene.execute(
            &mut p,
            Scene {
                name: "Grid".into(),
                start: plan.start,
                end: plan.end,
            },
        );
        scene.grid = Some(plan);
        let engine = prowave_engine::Engine::offline(48_000).unwrap();
        let mut sync = crate::engine_sync::EngineSync::new(engine, &p);
        let mut block = vec![0.0; 512 * 2];
        let mut peak = 0.0f32;
        for _ in 0..250 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut block).unwrap();
            peak = block.iter().fold(peak, |m, x| m.max(x.abs()));
        }
        assert!(peak > 0.01, "actual engine audition produced sound");
        assert_eq!(crate::file_commands::content(&p), before);
        scene.stop(&mut p);
        let origin = arrangement_append_start(&p);
        let mut h = crate::undo::History::new(&p);
        let plan = grid_plan(&p, &picks, origin, 2).unwrap();
        assert!(commit_grid(&mut p, plan));
        assert!(h.record(&p));
        assert_eq!(p.tracks[midi].regions.len(), 3);
        assert_eq!(p.tracks[audio_track].regions.len(), 5);
        let path = crate::project_io::save_project(&p, &dir.path().join("grid.prowave")).unwrap();
        let (q, warnings) =
            crate::project_io::open_project(&path, &egui::Context::default()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(q.tracks[midi].regions.len(), 3);
        assert_eq!(q.tracks[audio_track].regions.len(), 5);
        assert!(h.undo(&mut p));
        assert_eq!(crate::file_commands::content(&p), before);
    }

    #[test]
    fn individual_slot_switch_stop_and_capture_preserve_other_tracks_and_originals() {
        let mut p = Project::empty();
        let other = p.add_track(crate::model::TrackKind::Instrument);
        p.add_midi_region(0, 1.0, 1.0).unwrap();
        p.add_midi_region(0, 2.0, 1.0).unwrap();
        p.add_midi_region(other, 1.0, 1.0).unwrap();
        for (t, r, pitch) in [(0, 0, 60), (0, 1, 65), (other, 0, 48)] {
            p.tracks[t].regions[r].notes.push(crate::model::Note {
                pitch,
                vel: 90,
                start: 0.0,
                len: 0.5,
            });
        }
        let prior = crate::file_commands::content(&p);
        let mut state = launcher();
        state.grid_bars = 1;
        state.picks = vec![Some(0), Some(0)];
        let plan = grid_plan(&p, &state.picks, 0.0, 1).unwrap();
        state.start_grid(&mut p, plan);
        let rev0 = state.with_cycle(&mut p, |p| p.song_rev);
        state.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        state.queue_clip(&p, 0, Some(1)).unwrap();
        state.with_cycle(&mut p, |p| {
            assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 60)
        });
        p.position_beats = 3.98;
        state.poll(&mut p, false);
        p.position_beats = 0.01;
        state.poll(&mut p, false);
        state.with_cycle(&mut p, |p| {
            assert_ne!(p.song_rev, rev0);
            assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 65);
            assert_eq!(p.tracks[other].regions[0].notes[0].pitch, 48);
        });
        state.queue_clip(&p, 0, None).unwrap();
        p.position_beats = 3.99;
        state.poll(&mut p, false);
        p.position_beats = 0.02;
        state.poll(&mut p, false);
        state.with_cycle(&mut p, |p| {
            assert!(p.tracks[0].regions.is_empty());
            assert_eq!(p.tracks[other].regions[0].notes[0].pitch, 48);
        });
        p.position_beats = 3.99;
        state.poll(&mut p, false);
        p.position_beats = 0.02;
        state.poll(&mut p, false);
        assert_eq!(state.capture.as_ref().unwrap().cycles.len(), 3);
        state.stop(&mut p);
        assert_eq!(crate::file_commands::content(&p), prior);
        let mut h = crate::undo::History::new(&p);
        state.append_capture(&mut p).unwrap();
        assert!(h.record(&p));
        assert_eq!(p.tracks[0].regions.len(), 4);
        assert_eq!(p.tracks[other].regions.len(), 4);
        assert_eq!(p.tracks[0].regions[2].notes[0].pitch, 60);
        assert_eq!(p.tracks[0].regions[3].notes[0].pitch, 65);
        assert!(h.undo(&mut p));
        assert_eq!(crate::file_commands::content(&p), prior);
    }

    #[test]
    fn staged_midi_switch_plays_at_midcycle_boundary_and_capture_keeps_both_clips() {
        let mut p = Project::empty();
        p.tempo = 120.0;
        let other = p.add_track(crate::model::TrackKind::Instrument);
        p.tracks[0].pan = -1.0;
        p.tracks[other].pan = 1.0;
        for (t, r, pitch) in [(0, 0, 60), (0, 1, 65), (other, 0, 48)] {
            p.add_midi_region(t, (r + 1) as f32, 1.0).unwrap();
            p.tracks[t].regions[r].notes.push(crate::model::Note {
                pitch,
                vel: 100,
                start: 0.0,
                len: 1.0,
            });
        }
        let before = crate::file_commands::content(&p);
        let mut state = launcher();
        state.grid_bars = 2;
        state.picks = vec![Some(0), Some(0)];
        let plan = grid_plan(&p, &state.picks, 0.0, 2).unwrap();
        state.start_grid(&mut p, plan);
        let engine = prowave_engine::Engine::offline(48_000).unwrap();
        let mut sync = crate::engine_sync::EngineSync::new(engine, &p);
        let mut audio = [0.0; 1024];
        for _ in 0..20 {
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut audio).unwrap();
        }
        state.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        state.queue_clip(&p, 0, Some(1)).unwrap();
        assert_eq!(state.midi_switches[0].boundary, 4.0);
        state.with_cycle(&mut p, |p| {
            let notes = crate::engine_sync::song_notes_for_test(p);
            assert!(notes
                .iter()
                .any(|n| n.track == 0 && n.pitch == 60 && n.start_beat == 0.0));
            assert!(notes
                .iter()
                .any(|n| n.track == 0 && n.pitch == 65 && n.start_beat == 4.0));
            assert!(notes
                .iter()
                .any(|n| n.track == other as u16 && n.pitch == 48 && n.start_beat == 4.0));
        });
        let mut prev = sync.engine.state().position_beats;
        let mut heard = [0.0f32; 2];
        let mut switched = false;
        for _ in 0..380 {
            state.poll(&mut p, false);
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut audio).unwrap();
            let beat = sync.engine.state().position_beats;
            assert!(
                beat + EPS >= prev,
                "midcycle switch must not seek globally: {prev} to {beat}"
            );
            prev = beat;
            if (4.02..4.5).contains(&beat) {
                for frame in audio.as_chunks::<2>().0 {
                    heard[0] = heard[0].max(frame[0].abs());
                    heard[1] = heard[1].max(frame[1].abs());
                }
            }
            if beat > 4.5 {
                switched = true;
                break;
            }
        }
        assert!(
            switched && heard[0] > 0.01 && heard[1] > 0.01,
            "both tracks audible at scheduled boundary: {heard:?}"
        );
        assert_eq!(state.live_picks[0], Some(1));
        assert_eq!(
            state.cycle_regions.as_ref().unwrap()[0][0].notes[0].pitch,
            60
        );
        assert_eq!(
            state.cycle_regions.as_ref().unwrap()[0][1].notes[0].pitch,
            65
        );
        // Complete the current cycle using real engine transport.
        for _ in 0..500 {
            state.poll(&mut p, false);
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut audio).unwrap();
            if !state.capture.as_ref().unwrap().cycles.is_empty() {
                break;
            }
        }
        assert_eq!(state.capture.as_ref().unwrap().cycles.len(), 1);
        state.stop(&mut p);
        assert_eq!(crate::file_commands::content(&p), before);
        let mut h = crate::undo::History::new(&p);
        state.append_capture(&mut p).unwrap();
        assert!(h.record(&p));
        assert_eq!(p.tracks[0].regions[2].notes[0].pitch, 60);
        assert_eq!(p.tracks[0].regions[3].notes[0].pitch, 65);
        assert!(h.undo(&mut p));
        assert_eq!(crate::file_commands::content(&p), before);
    }

    #[test]
    fn independent_audio_switch_and_stop_preserve_midi_and_capture() {
        let dir = tempfile::tempdir().unwrap();
        let quiet = dir.path().join("quiet.wav");
        let loud = dir.path().join("loud.wav");
        // Two beats at 120 BPM. Synthetic non-musical DC makes the stream transition measurable.
        for (path, sample) in [(&quiet, 0.1), (&loud, 0.4)] {
            prowave_engine::write_wav(path, &vec![sample; 48_000 * 2], 48_000).unwrap();
        }
        let mut p = Project::empty();
        p.tempo = 120.0;
        let ctx = egui::Context::default();
        crate::import::import_audio(&mut p, &quiet, &ctx).unwrap();
        let ti = p.selected_track;
        crate::import::import_audio(&mut p, &loud, &ctx).unwrap();
        let second = p.tracks.pop().unwrap().regions.pop().unwrap();
        p.tracks[ti].regions.push(second);
        p.selected_track = 0;
        p.add_midi_region(0, 1.0, 2.0).unwrap();
        p.tracks[0].regions[0].notes.push(crate::model::Note {
            pitch: 60,
            vel: 100,
            start: 0.0,
            len: 7.5,
        });
        p.tracks[0].pan = 1.0;
        p.tracks[ti].pan = -1.0;
        assign_cell(&mut p, ti, 0, Some(0)).unwrap();
        let before = crate::file_commands::content(&p);
        let mut state = launcher();
        state.grid_bars = 2;
        state.picks = vec![Some(0), Some(0)];
        let plan = grid_plan(&p, &state.picks, 0., 2).unwrap();
        state.start_grid(&mut p, plan);
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        let mut audio = [0.; 1024];
        for _ in 0..20 {
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut audio).unwrap();
        }
        state.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        state.queue_clip(&p, ti, Some(1)).unwrap();
        assert_eq!(state.midi_switches[0].boundary, 2.0);
        let mut peaks = [0f32; 3];
        let mut sustained = 0f32;
        let mut previous = sync.engine.state().position_beats;
        let mut stop_queued = false;
        for _ in 0..900 {
            state.poll(&mut p, false);
            if p.position_beats > 2.3 && !stop_queued {
                assert_eq!(state.live_picks[ti], Some(1));
                state.queue_clip(&p, ti, None).unwrap();
                assert_eq!(state.midi_switches[0].boundary, 4.0);
                stop_queued = true;
            }
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut audio).unwrap();
            let beat = sync.engine.state().position_beats;
            if beat + EPS < previous {
                break;
            }
            previous = beat;
            let window = if (0.5..1.5).contains(&beat) {
                Some(0)
            } else if (2.1..3.9).contains(&beat) {
                Some(1)
            } else if (4.1..5.5).contains(&beat) {
                Some(2)
            } else {
                None
            };
            if let Some(i) = window {
                for f in audio.as_chunks::<2>().0 {
                    peaks[i] = peaks[i].max(f[0].abs());
                    if i == 2 {
                        sustained = sustained.max(f[1].abs());
                    }
                }
            }
        }
        // Poll the wrap observed by the previous render, then stop/capture.
        state.with_cycle(&mut p, |p| sync.sync(p));
        state.poll(&mut p, false);
        assert!(
            stop_queued
                && peaks[0] > 0.04
                && peaks[1] > peaks[0] * 2.0
                && peaks[2] < 0.001
                && sustained > 0.005,
            "{peaks:?}, MIDI sustained={sustained}"
        );
        assert_eq!(state.capture.as_ref().unwrap().cycles.len(), 1);
        let captured = &state.capture.as_ref().unwrap().cycles[0].tracks[ti];
        assert_eq!(captured.len(), 2);
        assert_eq!(captured[0].name, "quiet");
        assert_eq!(captured[1].name, "loud");
        state.stop(&mut p);
        assert_eq!(crate::file_commands::content(&p), before);
        let mut h = crate::undo::History::new(&p);
        state.append_capture(&mut p).unwrap();
        assert!(h.record(&p));
        assert_eq!(resolve_bank(&p)[ti][0], Some(0));
        let path =
            crate::project_io::save_project(&p, &dir.path().join("captured.prowave")).unwrap();
        let (q, warnings) = crate::project_io::open_project(&path, &ctx).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(resolve_bank(&q)[ti][0], Some(0));
        assert!(h.undo(&mut p));
        assert_eq!(crate::file_commands::content(&p), before);
    }

    #[test]
    fn queued_clips_play_their_first_note_after_real_engine_cycle_switch() {
        let mut p = Project::empty();
        p.tempo = 120.0;
        let other = p.add_track(crate::model::TrackKind::Instrument);
        p.tracks[0].pan = -1.0;
        p.tracks[other].pan = 1.0;
        for (t, r, pitch) in [(0, 0, 60), (0, 1, 65), (other, 0, 48)] {
            p.add_midi_region(t, (r + 1) as f32, 1.0).unwrap();
            p.tracks[t].regions[r].notes.push(crate::model::Note {
                pitch,
                vel: 100,
                start: 0.0,
                len: 1.0,
            });
        }
        let before = crate::file_commands::content(&p);
        let mut state = launcher();
        state.grid_bars = 1;
        state.picks = vec![Some(0), Some(0)];
        let plan = grid_plan(&p, &state.picks, 0.0, 1).unwrap();
        state.start_grid(&mut p, plan);
        let engine = prowave_engine::Engine::offline(48_000).unwrap();
        let mut sync = crate::engine_sync::EngineSync::new(engine, &p);
        let mut audio = [0.0; 512 * 2];
        // Simulate ordinary UI frames. Inspect signal directly after switching and after
        // stopping one cell; the right-panned other track must still play its own notes.
        let render_switch = |state: &mut SceneState,
                             p: &mut Project,
                             sync: &mut crate::engine_sync::EngineSync,
                             audio: &mut [f32; 1024]| {
            let epoch = state.grid_epoch;
            let mut heard = [0.0f32; 2];
            let mut blocks_after = 0;
            for _ in 0..500 {
                state.poll(p, false);
                state.with_cycle(p, |p| sync.sync(p));
                sync.engine.render_offline(audio).unwrap();
                if state.grid_epoch != epoch {
                    for frame in audio.as_chunks::<2>().0 {
                        heard[0] = heard[0].max(frame[0].abs());
                        heard[1] = heard[1].max(frame[1].abs());
                    }
                    blocks_after += 1;
                    if blocks_after == 20 {
                        return heard;
                    }
                }
            }
            panic!("queued clip did not switch on an actual engine wrap");
        };
        // Advance the engine to start the first clip before queueing replacement.
        for _ in 0..20 {
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut audio).unwrap();
        }
        state.queue_clip(&p, 0, Some(1)).unwrap();
        let switched = render_switch(&mut state, &mut p, &mut sync, &mut audio);
        assert!(
            switched[0] > 0.01 && switched[1] > 0.01,
            "both clips audible after switch: {switched:?}"
        );
        state.queue_clip(&p, 0, None).unwrap();
        let stopped = render_switch(&mut state, &mut p, &mut sync, &mut audio);
        // A block already rendered before the seek can contain old sound; the unchanged
        // right track must be audible. Render further to check the stopped track is silent.
        assert!(stopped[1] > 0.01, "other track audible: {stopped:?}");
        state.with_cycle(&mut p, |p| sync.sync(p));
        sync.engine.render_offline(&mut audio).unwrap();
        assert!(audio.as_chunks::<2>().0.iter().all(|f| f[0].abs() < 0.0001));
        assert_eq!(crate::file_commands::content(&p), before);
        state.stop(&mut p);
    }

    #[test]
    fn persisted_cells_reopen_move_reorder_undo_and_reject_ambiguity() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("cell.wav");
        prowave_engine::write_wav(&wav, &vec![0.05; 48_000 * 2], 48_000).unwrap();
        let mut p = Project::empty();
        p.tracks[0].name = "Keys Unique".into();
        p.add_midi_region(0, 1.0, 1.0).unwrap();
        p.tracks[0].regions[0].notes.push(crate::model::Note {
            pitch: 64,
            vel: 80,
            start: 0.0,
            len: 0.5,
        });
        crate::import::import_audio(&mut p, &wav, &egui::Context::default()).unwrap();
        p.tracks[1].name = "Audio Unique".into();
        let mut h = crate::undo::History::new(&p);
        assign_cell(&mut p, 0, 2, Some(0)).unwrap();
        assign_cell(&mut p, 1, 1, Some(0)).unwrap();
        assert!(h.record(&p));
        assert!(h.undo(&mut p));
        assert!(p.clip_bank.is_empty());
        assert!(h.redo(&mut p));
        let path = crate::project_io::save_project(&p, &dir.path().join("bank.prowave")).unwrap();
        let (mut q, w) = crate::project_io::open_project(&path, &egui::Context::default()).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(resolve_bank(&q)[0][2], Some(0));
        assert_eq!(resolve_bank(&q)[1][1], Some(0));
        q.tracks.swap(0, 1);
        q.tracks[1].regions[0].start_bar = 4.0;
        assert_eq!(resolve_bank(&q)[1][2], Some(0));
        assert_eq!(resolve_bank(&q)[0][1], Some(0));
        let duplicate = q.tracks[1].regions[0].clone();
        q.tracks[1].regions.push(duplicate);
        assert!(resolve_bank(&q)[1][2].is_none());
        clear_missing_cells(&mut q);
        assert_eq!(q.clip_bank.len(), 1);
    }

    #[test]
    fn audio_tempo_envelope_rejects_swapped_internal_beats_with_same_duration() {
        let mut p = Project::empty();
        p.tempo = 60.;
        p.tempo_changes = vec![
            crate::model::TempoPoint {
                beat: 2.,
                bpm: 120.,
                ramp: false,
            },
            crate::model::TempoPoint {
                beat: 4.,
                bpm: 120.,
                ramp: false,
            },
            crate::model::TempoPoint {
                beat: 6.,
                bpm: 60.,
                ramp: false,
            },
        ];
        let map = p.tempo_map();
        assert!((map.seconds_at(4.) - (map.seconds_at(8.) - map.seconds_at(4.))).abs() < EPS);
        assert!(!same_audio_timing(&p, &map, 0., 4., 4.));
        assert!(same_audio_timing(&p, &map, 0., 0., 4.));
    }

    #[test]
    fn grid_rejects_overhanging_quantized_notes_and_controls() {
        let mut p = Project::empty();
        p.add_midi_region(0, 1., 1.).unwrap();
        let r = &mut p.tracks[0].regions[0];
        r.notes.push(crate::model::Note {
            pitch: 60,
            vel: 100,
            start: 3.75,
            len: 0.5,
        });
        assert!(grid_plan(&p, &[Some(0)], 0., 1).is_err());
        let r = &mut p.tracks[0].regions[0];
        r.notes[0].len = 0.125;
        r.params.quantize = Some(1.0);
        assert!(grid_plan(&p, &[Some(0)], 0., 1).is_err());
        let r = &mut p.tracks[0].regions[0];
        r.params.quantize = None;
        r.controls.push(crate::model::Control {
            start: 4.,
            num: 64,
            val: 0,
        });
        assert!(grid_plan(&p, &[Some(0)], 0., 1).is_err());
        p.tracks[0].regions[0].controls[0].start = 3.75;
        assert!(grid_plan(&p, &[Some(0)], 0., 1).is_ok());
    }

    #[test]
    fn engine_cycle_serial_detects_stalled_ui_and_manual_seek_never_captures() {
        let mut p = Project::empty();
        p.tempo = 120.;
        p.add_midi_region(0, 1., 1.).unwrap();
        let mut state = launcher();
        state.grid_bars = 1;
        state.picks = vec![Some(0)];
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        state.observe_engine(Some(sync.engine.state()));
        let plan = grid_plan(&p, &state.picks, 0., 1).unwrap();
        state.start_grid(&mut p, plan);
        let mut out = [0.; 1024];
        for _ in 0..20 {
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            state.observe_engine(Some(sync.engine.state()));
            state.poll(&mut p, false);
        }
        state.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        let wraps = sync.engine.state().cycle_wraps;
        let seeks = sync.engine.state().transport_seeks;
        // Simulate a UI that did not poll near the cycle's end or its beginning.
        for _ in 0..190 {
            sync.engine.render_offline(&mut out).unwrap();
        }
        let engine = sync.engine.state();
        assert_eq!(engine.cycle_wraps, wraps + 1);
        assert_eq!(engine.transport_seeks, seeks);
        state.observe_engine(Some(engine));
        state.poll(&mut p, false);
        assert_eq!(state.capture.as_ref().unwrap().cycles.len(), 1);
        // A genuine explicit seek (including from end toward beginning) is not a wrap.
        assert!(sync
            .engine
            .send(prowave_engine::Command::SetPosition { beat: 0. }));
        sync.engine.render_offline(&mut out).unwrap();
        let engine = sync.engine.state();
        assert_eq!(engine.cycle_wraps, wraps + 1);
        assert_eq!(engine.transport_seeks, seeks + 1);
        state.observe_engine(Some(engine));
        state.poll(&mut p, false);
        assert!(!state.capture.as_ref().unwrap().recording);
        assert_eq!(state.capture.as_ref().unwrap().cycles.len(), 1);
        assert!(state.grid.is_none());
    }

    #[test]
    fn rolling_unequal_audio_midi_phases_switch_stop_launch_capture_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("three.wav");
        let b = dir.path().join("two.wav");
        prowave_engine::write_wav(&a, &vec![0.1; 72_000 * 2], 48_000).unwrap();
        prowave_engine::write_wav(&b, &vec![0.4; 48_000 * 2], 48_000).unwrap();
        let mut p = Project::empty();
        p.tempo = 120.;
        let ctx = egui::Context::default();
        crate::import::import_audio(&mut p, &a, &ctx).unwrap();
        let ti = p.selected_track;
        crate::import::import_audio(&mut p, &b, &ctx).unwrap();
        let second = p.tracks.pop().unwrap().regions.pop().unwrap();
        p.tracks[ti].regions.push(second);
        p.selected_track = 0;
        p.add_midi_region(0, 1., 1.).unwrap();
        p.tracks[0].regions[0].notes.push(crate::model::Note {
            pitch: 60,
            vel: 100,
            start: 0.,
            len: 3.5,
        });
        p.tracks[0].pan = 1.;
        p.tracks[ti].pan = -1.;
        assign_cell(&mut p, ti, 0, Some(0)).unwrap();
        assign_cell(&mut p, ti, 1, Some(1)).unwrap();
        let before = crate::file_commands::content(&p);
        let mut scene = launcher();
        scene.grid_bars = 2;
        scene.picks = vec![Some(0), Some(0)];
        let plan = audition_grid_plan(&p, &scene.picks, 0., 2).unwrap();
        assert!(plan.rolling);
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        scene.observe_engine(Some(sync.engine.state()));
        scene.start_grid(&mut p, plan);
        let mut block = [0.; 1024];
        for _ in 0..20 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut block).unwrap();
            scene.observe_engine(Some(sync.engine.state()));
            scene.poll(&mut p, false);
        }
        scene.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        scene.queue_clip(&p, ti, Some(1)).unwrap();
        assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 3.).abs() < EPS);
        let mut previous = sync.engine.state().position_beats;
        let mut peaks = [0f32; 4];
        let mut sustained = 0f32;
        let mut stop = false;
        let mut relaunched = false;
        for _ in 0..1300 {
            if p.position_beats > 3.2 && !stop {
                assert_eq!(scene.live_picks[ti], Some(1));
                scene.queue_clip(&p, ti, None).unwrap();
                assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 5.).abs() < EPS);
                stop = true;
            }
            if p.position_beats > 5.3 && !relaunched {
                assert_eq!(scene.live_picks[ti], None);
                scene.queue_clip(&p, ti, Some(0)).unwrap();
                assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 8.).abs() < EPS);
                relaunched = true;
            }
            scene.with_cycle(&mut p, |p| {
                assert!(!p.cycle);
                sync.sync(p);
            });
            sync.engine.render_offline(&mut block).unwrap();
            let engine = sync.engine.state();
            let beat = engine.position_beats;
            assert!(
                beat + EPS >= previous,
                "rolling grid must never rewind: {previous}→{beat}"
            );
            assert_eq!(engine.cycle_wraps, 0);
            previous = beat;
            scene.observe_engine(Some(engine));
            scene.poll(&mut p, false);
            let window = if (1.0..2.5).contains(&beat) {
                Some(0)
            } else if (3.1..3.4).contains(&beat) {
                Some(1)
            } else if (5.2..6.5).contains(&beat) {
                Some(2)
            } else if (8.2..10.5).contains(&beat) {
                Some(3)
            } else {
                None
            };
            if let Some(i) = window {
                for f in block.as_chunks::<2>().0 {
                    peaks[i] = peaks[i].max(f[0].abs());
                    if i == 1 {
                        sustained = sustained.max(f[1].abs());
                    }
                }
            }
            if beat > 12.2 {
                break;
            }
        }
        assert!(
            stop && relaunched
                && previous > 12.2
                && peaks[0] > 0.04
                && peaks[1] > peaks[0] * 2.
                && peaks[2] < 0.001
                && peaks[3] > 0.04
                && sustained > 0.005,
            "{peaks:?} MIDI {sustained}, beat {previous}"
        );
        assert!(
            scene.grid.as_ref().unwrap().end > 12.2,
            "rolling window extended"
        );
        let cap = &scene.capture.as_ref().unwrap().cycles[0];
        let clips: Vec<_> = cap.tracks[ti]
            .iter()
            .map(|r| (r.name.as_str(), p.region_start_beats(r)))
            .collect();
        assert_eq!(clips, vec![("three", 0.), ("two", 3.), ("three", 8.)]);
        let midi: Vec<_> = cap.tracks[0]
            .iter()
            .map(|r| p.region_start_beats(r))
            .collect();
        assert_eq!(midi, vec![0., 4., 8.]);
        scene.stop(&mut p);
        assert_eq!(crate::file_commands::content(&p), before);
        let mut history = crate::undo::History::new(&p);
        scene.append_capture(&mut p).unwrap();
        assert!(history.record(&p));
        assert_eq!(resolve_bank(&p)[ti][0], Some(0));
        assert_eq!(resolve_bank(&p)[ti][1], Some(1));
        let path =
            crate::project_io::save_project(&p, &dir.path().join("rolling.prowave")).unwrap();
        let (reopened, warnings) = crate::project_io::open_project(&path, &ctx).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(resolve_bank(&reopened)[ti][0], Some(0));
        assert!(history.undo(&mut p));
        assert_eq!(crate::file_commands::content(&p), before);
    }

    #[test]
    fn compatible_cycle_migrates_to_independent_unequal_length_without_rewind() {
        let mut p = Project::empty();
        p.tempo = 120.;
        p.add_midi_region(0, 1., 1.).unwrap();
        p.add_midi_region(0, 2., 0.75).unwrap();
        for (i, pitch) in [(0, 60), (1, 67)] {
            p.tracks[0].regions[i].notes.push(crate::model::Note {
                pitch,
                vel: 100,
                start: 0.,
                len: 0.5,
            });
        }
        let mut scene = launcher();
        scene.grid_bars = 2;
        scene.picks = vec![Some(0)];
        let plan = audition_grid_plan(&p, &scene.picks, 0., 2).unwrap();
        assert!(!plan.rolling);
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        scene.observe_engine(Some(sync.engine.state()));
        scene.start_grid(&mut p, plan);
        let mut out = [0.; 1024];
        for _ in 0..20 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            scene.observe_engine(Some(sync.engine.state()));
            scene.poll(&mut p, false);
        }
        scene.queue_clip(&p, 0, Some(1)).unwrap();
        assert!(scene.linear.is_some());
        assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 4.).abs() < EPS);
        let mut previous = sync.engine.state().position_beats;
        let mut heard = 0f32;
        for _ in 0..1000 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            let engine = sync.engine.state();
            let beat = engine.position_beats;
            assert!(beat + EPS >= previous);
            assert_eq!(engine.cycle_wraps, 0);
            previous = beat;
            scene.observe_engine(Some(engine));
            scene.poll(&mut p, false);
            if (7.02..7.5).contains(&beat) {
                for x in out {
                    heard = heard.max(x.abs());
                }
            }
            if beat > 9. {
                break;
            }
        }
        assert!(
            previous > 9. && heard > 0.01,
            "new 3-beat clip must repeat at 7, not old 4-beat phase"
        );
        assert_eq!(scene.live_picks[0], Some(1));
    }

    #[test]
    fn different_tiling_lengths_start_at_outgoing_phase_not_shared_origin() {
        let mut p = Project::empty();
        p.tempo = 120.;
        p.add_midi_region(0, 1., 0.5).unwrap();
        p.add_midi_region(0, 2., 1.).unwrap();
        for (i, pitch) in [(0, 60), (1, 67)] {
            p.tracks[0].regions[i].notes.push(crate::model::Note {
                pitch,
                vel: 100,
                start: 0.,
                len: 0.5,
            });
        }
        let mut scene = launcher();
        scene.grid_bars = 2;
        scene.picks = vec![Some(0)];
        let plan = audition_grid_plan(&p, &scene.picks, 0., 2).unwrap();
        assert!(!plan.rolling);
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        scene.observe_engine(Some(sync.engine.state()));
        scene.start_grid(&mut p, plan);
        let mut out = [0.; 1024];
        for _ in 0..20 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            scene.observe_engine(Some(sync.engine.state()));
            scene.poll(&mut p, false);
        }
        scene.queue_clip(&p, 0, Some(1)).unwrap();
        assert!(scene.linear.is_some());
        assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 2.).abs() < EPS);
        let mut previous = sync.engine.state().position_beats;
        let mut peaks = [0f32; 2];
        for _ in 0..800 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            let e = sync.engine.state();
            let beat = e.position_beats;
            assert!(beat + EPS >= previous);
            assert_eq!(e.cycle_wraps, 0);
            previous = beat;
            scene.observe_engine(Some(e));
            scene.poll(&mut p, false);
            let window = if (2.05..2.4).contains(&beat) {
                Some(0)
            } else if (6.05..6.4).contains(&beat) {
                Some(1)
            } else {
                None
            };
            if let Some(i) = window {
                for x in out {
                    peaks[i] = peaks[i].max(x.abs());
                }
            }
            if beat > 7. {
                break;
            }
        }
        assert!(
            previous > 7. && peaks.iter().all(|p| *p > 0.01),
            "new four-beat clip must sound at its own 2/6 phase: {peaks:?}"
        );
    }

    #[test]
    fn beat_quantized_clean_midi_cut_captures_only_the_performed_prefix() {
        let mut p = Project::empty();
        p.tempo = 120.;
        let other = p.add_track(crate::model::TrackKind::Instrument);
        p.add_midi_region(0, 1., 0.75).unwrap();
        p.add_midi_region(0, 2., 0.5).unwrap();
        p.add_midi_region(other, 1., 1.).unwrap();
        p.tracks[0].regions[0].notes.extend([
            crate::model::Note {
                pitch: 60,
                vel: 100,
                start: 0.,
                len: 0.5,
            },
            crate::model::Note {
                pitch: 62,
                vel: 100,
                start: 2.,
                len: 0.5,
            },
        ]);
        p.tracks[0].regions[1].notes.push(crate::model::Note {
            pitch: 67,
            vel: 100,
            start: 0.,
            len: 0.5,
        });
        p.tracks[other].regions[0].notes.push(crate::model::Note {
            pitch: 48,
            vel: 100,
            start: 0.,
            len: 3.5,
        });
        p.tracks[0].pan = -1.;
        p.tracks[other].pan = 1.;
        let mut unsafe_clip = p.tracks[0].regions[0].clone();
        unsafe_clip.notes[0].len = 1.5;
        assert!(
            SceneState::clean_midi_prefix(&p, &unsafe_clip, 1.).is_none(),
            "sounding notes are never forced off"
        );
        let before = crate::file_commands::content(&p);
        let mut scene = launcher();
        scene.grid_bars = 2;
        scene.picks = vec![Some(0), Some(0)];
        let plan = audition_grid_plan(&p, &scene.picks, 0., 2).unwrap();
        assert!(plan.rolling);
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        scene.observe_engine(Some(sync.engine.state()));
        scene.start_grid(&mut p, plan);
        let mut out = [0.; 1024];
        for _ in 0..20 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            scene.observe_engine(Some(sync.engine.state()));
            scene.poll(&mut p, false);
        }
        scene.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        scene.launch_quantization = LaunchQuantization::Beat;
        scene.queue_clip(&p, 0, Some(1)).unwrap();
        assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 1.).abs() < EPS);
        {
            let grid = scene.grid.as_ref().unwrap().tracks.borrow();
            assert!((p.region_len_beats(&grid[0][0]) - 1.).abs() < EPS);
            assert_eq!(grid[0][0].notes.len(), 1);
            assert!((p.region_start_beats(&grid[0][1]) - 1.).abs() < EPS);
        }
        let mut previous = sync.engine.state().position_beats;
        let mut peaks = [0f32; 2];
        for _ in 0..400 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            let e = sync.engine.state();
            let beat = e.position_beats;
            assert!(beat >= previous - EPS);
            assert_eq!(e.cycle_wraps, 0);
            previous = beat;
            scene.observe_engine(Some(e));
            scene.poll(&mut p, false);
            if (1.05..1.4).contains(&beat) {
                for f in out.as_chunks::<2>().0 {
                    peaks[0] = peaks[0].max(f[0].abs());
                    peaks[1] = peaks[1].max(f[1].abs());
                }
            }
            if beat > 3.2 {
                break;
            }
        }
        assert!(
            previous > 3.2 && peaks.iter().all(|p| *p > 0.01),
            "new clip and sustained other track {peaks:?}"
        );
        let cap = &scene.capture.as_ref().unwrap().cycles[0];
        assert_eq!(cap.tracks[0].len(), 2);
        assert_eq!(cap.tracks[0][0].notes.len(), 1);
        assert!((p.region_len_beats(&cap.tracks[0][0]) - 1.).abs() < EPS);
        scene.stop(&mut p);
        assert_eq!(crate::file_commands::content(&p), before);
        let mut h = crate::undo::History::new(&p);
        scene.append_capture(&mut p).unwrap();
        assert!(h.record(&p));
        assert!(h.undo(&mut p));
        assert_eq!(crate::file_commands::content(&p), before);
    }

    #[test]
    fn saved_cell_bar_override_aligns_after_complete_audio_and_keeps_gap() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("three.wav");
        let b = dir.path().join("two.wav");
        prowave_engine::write_wav(&a, &vec![0.1; 72_000 * 2], 48_000).unwrap();
        prowave_engine::write_wav(&b, &vec![0.4; 48_000 * 2], 48_000).unwrap();
        let mut p = Project::empty();
        p.tempo = 120.;
        let ctx = egui::Context::default();
        crate::import::import_audio(&mut p, &a, &ctx).unwrap();
        let ti = p.selected_track;
        crate::import::import_audio(&mut p, &b, &ctx).unwrap();
        let second = p.tracks.pop().unwrap().regions.pop().unwrap();
        p.tracks[ti].regions.push(second);
        p.selected_track = 0;
        p.add_midi_region(0, 1., 1.).unwrap();
        p.tracks[0].regions[0].notes.push(crate::model::Note {
            pitch: 48,
            vel: 100,
            start: 0.,
            len: 3.5,
        });
        p.tracks[0].pan = 1.;
        p.tracks[ti].pan = -1.;
        assign_cell(&mut p, ti, 0, Some(0)).unwrap();
        assign_cell(&mut p, ti, 1, Some(1)).unwrap();
        assert_eq!(cell_quantization(&p, ti, 1), LaunchQuantization::Scene);
        let old_json = serde_json::to_value(&p.clip_bank[1]).unwrap();
        assert!(old_json.get("launch_quantization").is_none());
        let mut history = crate::undo::History::new(&p);
        set_cell_quantization(&mut p, ti, 1, LaunchQuantization::Bar).unwrap();
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(cell_quantization(&p, ti, 1), LaunchQuantization::Scene);
        assert!(history.redo(&mut p));
        let path =
            crate::project_io::save_project(&p, &dir.path().join("quantized.prowave")).unwrap();
        let (reopened, warnings) = crate::project_io::open_project(&path, &ctx).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        p = reopened;
        assert_eq!(cell_quantization(&p, ti, 1), LaunchQuantization::Bar);
        let mut scene = launcher();
        scene.grid_bars = 2;
        scene.picks = vec![Some(0), Some(0)];
        let plan = audition_grid_plan(&p, &scene.picks, 0., 2).unwrap();
        assert!(plan.rolling);
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        scene.observe_engine(Some(sync.engine.state()));
        scene.start_grid(&mut p, plan);
        let mut out = [0.; 1024];
        for _ in 0..20 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            scene.observe_engine(Some(sync.engine.state()));
            scene.poll(&mut p, false);
        }
        scene.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        scene.launch_quantization = LaunchQuantization::Beat;
        scene
            .queue_clip_with_quantization(&p, ti, Some(1), cell_quantization(&p, ti, 1))
            .unwrap();
        assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 4.).abs() < EPS);
        let mut previous = sync.engine.state().position_beats;
        let mut peaks = [0f32; 3];
        for _ in 0..650 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            let e = sync.engine.state();
            let beat = e.position_beats;
            assert!(beat >= previous - EPS);
            assert_eq!(e.cycle_wraps, 0);
            previous = beat;
            scene.observe_engine(Some(e));
            scene.poll(&mut p, false);
            let w = if (2.1..2.9).contains(&beat) {
                Some(0)
            } else if (3.2..3.8).contains(&beat) {
                Some(1)
            } else if (4.1..5.9).contains(&beat) {
                Some(2)
            } else {
                None
            };
            if let Some(i) = w {
                for f in out.as_chunks::<2>().0 {
                    peaks[i] = peaks[i].max(f[0].abs());
                }
            }
            if beat > 6.2 {
                break;
            }
        }
        assert!(
            previous > 6.2 && peaks[0] > 0.04 && peaks[1] < 0.001 && peaks[2] > peaks[0] * 2.,
            "old complete audio, deliberate quantized gap, new clip {peaks:?}"
        );
        let cap = &scene.capture.as_ref().unwrap().cycles[0];
        assert_eq!(cap.tracks[ti].len(), 2);
        assert!((p.region_end_beats(&cap.tracks[ti][0]) - 3.).abs() < EPS);
        assert!((p.region_start_beats(&cap.tracks[ti][1]) - 4.).abs() < EPS);
    }

    #[test]
    fn cancel_staged_and_cycle_edge_switch_restores_actual_capture_not_planned_change() {
        let mut p = Project::empty();
        p.tempo = 120.;
        p.add_midi_region(0, 1., 1.).unwrap();
        p.add_midi_region(0, 2., 1.).unwrap();
        for (i, pitch) in [(0, 60), (1, 67)] {
            p.tracks[0].regions[i].notes.push(crate::model::Note {
                pitch,
                vel: 100,
                start: 0.,
                len: 0.5,
            });
        }
        let mut scene = launcher();
        scene.grid_bars = 2;
        scene.picks = vec![Some(0)];
        let plan = grid_plan(&p, &scene.picks, 0., 2).unwrap();
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        scene.observe_engine(Some(sync.engine.state()));
        scene.start_grid(&mut p, plan);
        let mut out = [0.; 1024];
        for _ in 0..20 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            scene.observe_engine(Some(sync.engine.state()));
            scene.poll(&mut p, false);
        }
        scene.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        scene.queue_clip(&p, 0, Some(1)).unwrap();
        assert_eq!(scene.midi_switches.len(), 1);
        assert_eq!(
            scene.cycle_regions.as_ref().unwrap()[0][1].notes[0].pitch,
            67
        );
        // Let the future plan actually reach the native engine, then withdraw it well before the boundary.
        scene.with_cycle(&mut p, |p| sync.sync(p));
        sync.engine.render_offline(&mut out).unwrap();
        scene.cancel_clip(&p, 0).unwrap();
        assert!(!scene.pending_track(0));
        assert_eq!(
            scene.cycle_regions.as_ref().unwrap()[0][1].notes[0].pitch,
            60
        );
        let mut previous = sync.engine.state().position_beats;
        let mut heard = 0f32;
        for _ in 0..900 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            let e = sync.engine.state();
            let beat = e.position_beats;
            scene.observe_engine(Some(e));
            scene.poll(&mut p, false);
            if (4.05..4.4).contains(&beat) {
                for x in out {
                    heard = heard.max(x.abs());
                }
            }
            if beat + EPS < previous {
                break;
            }
            previous = beat;
        }
        assert!(heard > 0.01);
        assert_eq!(scene.capture.as_ref().unwrap().cycles.len(), 1);
        assert!(scene.capture.as_ref().unwrap().cycles[0].tracks[0]
            .iter()
            .all(|r| r.notes[0].pitch == 60));
        scene.stop(&mut p);
        let mut short = launcher();
        short.grid_bars = 1;
        short.picks = vec![Some(0)];
        let plan = grid_plan(&p, &short.picks, 0., 1).unwrap();
        short.start_grid(&mut p, plan);
        short.queue_clip(&p, 0, Some(1)).unwrap();
        assert!(short.midi_switches.is_empty() && short.pending_track(0));
        short.cancel_clip(&p, 0).unwrap();
        assert!(!short.pending_track(0));
        p.position_beats = 3.98;
        short.poll(&mut p, false);
        p.position_beats = 0.01;
        short.poll(&mut p, false);
        assert_eq!(short.live_picks[0], Some(0));
    }

    #[test]
    fn rolling_cancel_restores_old_phase_and_refuses_after_safe_exit() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("three.wav");
        let b = dir.path().join("two.wav");
        prowave_engine::write_wav(&a, &vec![0.1; 72_000 * 2], 48_000).unwrap();
        prowave_engine::write_wav(&b, &vec![0.4; 48_000 * 2], 48_000).unwrap();
        let mut p = Project::empty();
        p.tempo = 120.;
        let ctx = egui::Context::default();
        crate::import::import_audio(&mut p, &a, &ctx).unwrap();
        let ti = p.selected_track;
        crate::import::import_audio(&mut p, &b, &ctx).unwrap();
        let second = p.tracks.pop().unwrap().regions.pop().unwrap();
        p.tracks[ti].regions.push(second);
        p.selected_track = 0;
        p.add_midi_region(0, 1., 1.).unwrap();
        p.tracks[0].pan = 1.;
        p.tracks[ti].pan = -1.;
        let mut scene = launcher();
        scene.grid_bars = 2;
        scene.picks = vec![Some(0), Some(0)];
        let plan = audition_grid_plan(&p, &scene.picks, 0., 2).unwrap();
        assert!(plan.rolling);
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48_000).unwrap(),
            &p,
        );
        scene.observe_engine(Some(sync.engine.state()));
        scene.start_grid(&mut p, plan);
        let mut out = [0.; 1024];
        for _ in 0..20 {
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            scene.observe_engine(Some(sync.engine.state()));
            scene.poll(&mut p, false);
        }
        scene.capture = Some(GridCapture {
            revision: p.song_rev,
            cycles: vec![],
            recording: true,
            armed: true,
        });
        scene
            .queue_clip_with_quantization(&p, ti, Some(1), LaunchQuantization::Bar)
            .unwrap();
        assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 4.).abs() < EPS);
        // Commit the staged engine update before cancel, to verify unchanged stream reuse.
        scene.with_cycle(&mut p, |p| sync.sync(p));
        sync.engine.render_offline(&mut out).unwrap();
        scene.cancel_clip(&p, ti).unwrap();
        assert!(!scene.pending_track(ti));
        let mut previous = sync.engine.state().position_beats;
        let mut peaks = [0f32; 3];
        let mut queued_again = false;
        let mut late = false;
        for _ in 0..1100 {
            if p.position_beats > 4.5 && !queued_again {
                scene
                    .queue_clip_with_quantization(&p, ti, Some(1), LaunchQuantization::Bar)
                    .unwrap();
                assert!((scene.linear.as_ref().unwrap().pending[0].boundary - 8.).abs() < EPS);
                queued_again = true;
            }
            if p.position_beats > 5.95 && queued_again && !late {
                assert_eq!(
                    scene.cancel_clip(&p, ti),
                    Err("Clip change is too close to cancel")
                );
                assert!(scene.pending_track(ti));
                late = true;
            }
            scene.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut out).unwrap();
            let e = sync.engine.state();
            let beat = e.position_beats;
            assert!(beat >= previous - EPS);
            assert_eq!(e.cycle_wraps, 0);
            previous = beat;
            scene.observe_engine(Some(e));
            scene.poll(&mut p, false);
            let window = if (4.1..4.4).contains(&beat) {
                Some(0)
            } else if (6.2..7.8).contains(&beat) {
                Some(1)
            } else if (8.1..9.8).contains(&beat) {
                Some(2)
            } else {
                None
            };
            if let Some(i) = window {
                for f in out.as_chunks::<2>().0 {
                    peaks[i] = peaks[i].max(f[0].abs());
                }
            }
            if beat > 10.2 {
                break;
            }
        }
        assert!(
            queued_again
                && late
                && previous > 10.2
                && peaks[0] > 0.04
                && peaks[1] < 0.001
                && peaks[2] > peaks[0] * 2.,
            "cancelled phase, deliberate gap, new clip {peaks:?}"
        );
        let cap = &scene.capture.as_ref().unwrap().cycles[0];
        let starts: Vec<_> = cap.tracks[ti]
            .iter()
            .map(|r| (r.name.as_str(), p.region_start_beats(r)))
            .collect();
        assert_eq!(starts, vec![("three", 0.), ("three", 3.), ("two", 8.)]);
    }

    #[test]
    fn saved_cell_reset_roundtrips_and_external_media_replacement_is_inert() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("saved.wav");
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 2], 48_000).unwrap();
        let mut p = Project::empty();
        let ctx = egui::Context::default();
        crate::import::import_audio(&mut p, &path, &ctx).unwrap();
        let ti = p.selected_track;
        assign_cell(&mut p, ti, 0, Some(0)).unwrap();
        set_cell_quantization(&mut p, ti, 0, LaunchQuantization::Beat).unwrap();
        assert_eq!(cell_quantization(&p, ti, 0), LaunchQuantization::Beat);
        set_cell_quantization(&mut p, ti, 0, LaunchQuantization::Scene).unwrap();
        assert!(serde_json::to_value(&p.clip_bank[0])
            .unwrap()
            .get("launch_quantization")
            .is_none());
        let file = crate::project_io::save_project(&p, &dir.path().join("reset.prowave")).unwrap();
        let (q, warnings) = crate::project_io::open_project(&file, &ctx).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(cell_quantization(&q, ti, 0), LaunchQuantization::Scene);
        assert_eq!(resolve_slot(&q, ti, 0), Some(0));
        assert_eq!(resolve_slot(&p, ti, 0), Some(0));
        let rev = p.song_rev;
        // Change source bytes without an arrangement edit or revision bump.
        prowave_engine::write_wav(&path, &vec![0.4; 48_000 * 2], 48_000).unwrap();
        assert_eq!(p.song_rev, rev);
        assert_eq!(resolve_slot(&p, ti, 0), None);
        assert!(set_cell_quantization(&mut p, ti, 0, LaunchQuantization::Bar).is_err());
        assign_cell(&mut p, ti, 0, Some(0)).unwrap();
        assert_eq!(resolve_slot(&p, ti, 0), Some(0));
        let duplicate = p.tracks[ti].regions[0].clone();
        p.tracks[ti].regions.push(duplicate);
        assert_eq!(resolve_slot(&p, ti, 0), None);
    }

    #[test]
    fn grid_rejects_non_tiling_selection_without_editing_project() {
        let mut p = Project::empty();
        p.add_midi_region(0, 1.0, 3.0).unwrap();
        let before = crate::file_commands::content(&p);
        assert!(grid_plan(&p, &[Some(0)], 0.0, 2).is_err());
        assert_eq!(crate::file_commands::content(&p), before);
    }

    #[test]
    fn actual_markers_define_bounded_scenes_and_last_arrangement_end() {
        let mut p = Project::empty();
        let t = p.add_track(crate::model::TrackKind::Instrument);
        p.add_midi_region(t, 1.0, 4.0).unwrap();
        for (name, beat) in [
            ("Verse", 4.0),
            ("Intro", 0.0),
            ("Chorus", 12.0),
            ("Invalid", f64::NAN),
            ("End", 16.0),
        ] {
            p.markers.push(crate::model::Marker {
                beat,
                name: name.into(),
                color: egui::Color32::WHITE,
            });
        }
        let got = marker_scenes(&p);
        assert_eq!(
            got.iter().map(|s| (s.start, s.end)).collect::<Vec<_>>(),
            vec![(0.0, 4.0), (4.0, 12.0), (12.0, 16.0)]
        );
        assert!(!valid_range(0.0, 0.01));
        assert!(!valid_range(0.0, f64::INFINITY));
        assert!(!valid_range(-1.0, 2.0));
    }

    #[test]
    fn launches_at_next_bar_in_current_meter_and_at_cycle_edge() {
        let mut p = Project::empty();
        p.sig = (3, 4);
        p.playing = true;
        p.position_beats = 1.5;
        let mut s = launcher();
        assert!(s.launch(&mut p, scene(8.0, 11.0), false));
        assert_eq!(s.pending.as_ref().unwrap().boundary, 3.0);
        p.position_beats = 2.9;
        s.poll(&mut p, false);
        assert!(s.active.is_none());
        p.position_beats = 3.0;
        s.poll(&mut p, false);
        assert_eq!(p.position_beats, 8.0);
        assert_eq!(s.active.as_ref().unwrap().end, 11.0);
        p.position_beats = 10.4;
        assert!(s.launch(&mut p, scene(18.0, 21.0), false));
        assert_eq!(s.pending.as_ref().unwrap().boundary, 11.0);
        p.position_beats = 10.9;
        s.poll(&mut p, false);
        p.position_beats = 8.02;
        s.poll(&mut p, false);
        assert!(s.pending.is_none());
        assert_eq!(p.position_beats, 18.0);
    }

    #[test]
    fn cancelled_pending_stops_nothing_and_recording_releases_overlay() {
        let mut p = Project::empty();
        p.playing = true;
        let mut s = launcher();
        s.launch(&mut p, scene(8.0, 12.0), false);
        s.stop(&mut p);
        assert!(p.playing);
        assert!(s.pending.is_none());
        s.quantize = false;
        p.recording = true;
        assert!(!s.launch(&mut p, scene(8.0, 12.0), false));
        assert!(p.recording);
        p.recording = false;
        assert!(s.launch(&mut p, scene(8.0, 12.0), false));
        p.recording = true;
        s.poll(&mut p, false);
        assert!(s.active.is_none());
        assert!(p.playing && p.recording);
        p.recording = false;
        p.midi_clock_in = Some("External".into());
        assert!(!s.launch(&mut p, scene(8.0, 12.0), false));
    }

    #[test]
    fn overlay_never_changes_saved_cycle_or_undo_content() {
        let mut p = Project::empty();
        (p.cycle, p.cycle_start, p.cycle_end) = (true, 1.0, 3.0);
        let before = crate::file_commands::content(&p);
        let mut s = launcher();
        assert!(s.launch(&mut p, scene(6.0, 8.0), false));
        s.with_cycle(&mut p, |p| {
            assert_eq!((p.cycle, p.cycle_start, p.cycle_end), (true, 6.0, 8.0))
        });
        assert_eq!(crate::file_commands::content(&p), before);
        p.position_beats = 7.95;
        s.advance_without_engine(&mut p, 0.1);
        assert!((p.position_beats - 6.15).abs() < 0.0001);
        s.stop(&mut p);
        assert!(!p.playing);
        assert_eq!(crate::file_commands::content(&p), before);
        s.with_cycle(&mut p, |p| {
            assert_eq!((p.cycle, p.cycle_start, p.cycle_end), (true, 1.0, 3.0))
        });
    }

    #[test]
    fn real_offline_engine_cycles_scene_and_restores_project_cycle() {
        let mut p = Project::empty();
        p.tempo = 120.0;
        (p.cycle, p.cycle_start, p.cycle_end) = (true, 0.0, 1.0);
        let before = crate::file_commands::content(&p);
        let engine = prowave_engine::Engine::offline(48_000).unwrap();
        let mut sync = crate::engine_sync::EngineSync::new(engine, &p);
        let mut state = launcher();
        assert!(state.launch(&mut p, scene(4.0, 5.0), false));
        let mut block = vec![0.0; 512 * 2];
        let mut previous = 0.0;
        let mut wrapped = false;
        for i in 0..110 {
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut block).unwrap();
            let beat = sync.engine.state().position_beats;
            assert!(
                (4.0 - EPS..5.0 + EPS).contains(&beat),
                "beat {beat} at block {i}"
            );
            wrapped |= beat < previous - EPS;
            previous = beat;
        }
        assert!(wrapped, "the native engine actually looped");
        assert_eq!(crate::file_commands::content(&p), before);
        state.stop(&mut p);
        state.with_cycle(&mut p, |p| sync.sync(p));
        sync.engine.render_offline(&mut block).unwrap();
        assert!(!sync.engine.state().playing);
        p.playing = true;
        p.position_beats = 0.94;
        for _ in 0..10 {
            state.with_cycle(&mut p, |p| sync.sync(p));
            sync.engine.render_offline(&mut block).unwrap();
        }
        let beat = sync.engine.state().position_beats;
        assert!(
            (0.0..0.5).contains(&beat),
            "original cycle restored: {beat}"
        );
    }
    #[test]
    fn designed_performance_pads_launch_and_cancel_via_real_pointer_and_reflow_compactly() {
        let mut p = Project::empty();
        p.tempo = 120.;
        p.tracks[0].name = "A long performance track title".into();
        for (i, pitch) in [(0, 60), (1, 67)] {
            p.add_midi_region(0, (i + 1) as f32, 1.).unwrap();
            p.tracks[0].regions[i].name = format!("Mapped source {} with a long clip name", i + 1);
            p.tracks[0].regions[i].notes.push(crate::model::Note {
                pitch,
                vel: 100,
                start: 0.,
                len: 0.5,
            });
            assign_cell(&mut p, 0, i, Some(i)).unwrap();
        }
        let mut state = launcher();
        state.grid_bars = 2;
        let mut h = crate::ui_test::Harness::new(1100., 850.);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut state, false));
        let rectangle = |h: &crate::ui_test::Harness, slot| {
            h.ctx.data(|d| {
                d.get_temp::<egui::Rect>(egui::Id::unique(("scene-test-pad", 0usize, slot)))
                    .unwrap()
            })
        };
        let first = rectangle(&h, 0usize);
        let fourth = rectangle(&h, 3usize);
        assert!(
            (first.top() - fourth.top()).abs() < 2.,
            "wide console uses four columns: {first:?}, {fourth:?}"
        );
        assert!(first.width() > 120. && fourth.right() <= 1100.);
        h.click(first.center(), |ui| {
            show(ui.ctx(), &mut p, &mut state, false)
        });
        assert!(
            state.grid.is_some() && p.playing && state.live_picks[0] == Some(0),
            "clicked {first:?}, now {:?}, open={} error={:?}",
            rectangle(&h, 0usize),
            state.open,
            state.grid_error
        );
        h.settle(|ui| show(ui.ctx(), &mut p, &mut state, false));
        let second = rectangle(&h, 1usize);
        h.click(second.center(), |ui| {
            show(ui.ctx(), &mut p, &mut state, false)
        });
        assert!(
            state.pending_track(0),
            "second mapped pad queues actual source"
        );
        h.settle(|ui| show(ui.ctx(), &mut p, &mut state, false));
        let queued = rectangle(&h, 1usize);
        h.click(queued.center(), |ui| {
            show(ui.ctx(), &mut p, &mut state, false)
        });
        assert!(!state.pending_track(0));
        assert_eq!(state.live_picks[0], Some(0));
        let tab = h.ctx.data(|d| {
            d.get_temp::<egui::Rect>(egui::Id::unique("scene-test-marker-tab"))
                .unwrap()
        });
        h.click(tab.center(), |ui| show(ui.ctx(), &mut p, &mut state, false));
        assert!(state.marker_tab);
        assert!(p.playing, "tab switch never stops performance");
        state.stop(&mut p);
        state.marker_tab = false;
        let mut compact = crate::ui_test::Harness::new(430., 620.);
        compact.settle(|ui| show(ui.ctx(), &mut p, &mut state, false));
        let a = rectangle(&compact, 0usize);
        let b = rectangle(&compact, 1usize);
        let c = rectangle(&compact, 2usize);
        let d = rectangle(&compact, 3usize);
        assert!(
            c.top() > a.top() + 60.,
            "compact console reflows cells to new rows: {a:?}, {c:?}"
        );
        for r in [a, b, c, d] {
            assert!(
                r.left() >= 0. && r.right() <= 430.,
                "compact cell stays within horizontal viewport: {r:?}"
            );
            assert!(r.width() >= 112.);
        }
        assert!(!p.playing);
    }
}
