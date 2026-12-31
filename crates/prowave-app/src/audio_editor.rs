//! Contextual Audio Track Editor: view the audio region's waveform and actual playback span,
//! select exact source frames in playback order, trim or split without copying the recording,
//! and set native region gain/fades/reverse. Flex and Smart Tempo share their existing editors.
use crate::i18n::tr;
use crate::model::{Project, RegionParams, TrackKind, MAX_REGION_GAIN, MIN_REGION_GAIN};
use crate::{Bottom, UiState};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Ui};
use std::path::PathBuf;

const CYAN: Color32 = Color32::from_rgb(114, 184, 199);
const INK: Color32 = Color32::from_rgb(26, 26, 29);

fn group_label(ui: &mut Ui, caption: &str) {
    ui.label(RichText::new(caption).color(CYAN).strong().small());
    ui.separator();
}

/// The selected region, or the first recorded region of the selected audio track when the
/// user opens the editor with just the track selected.
pub fn target_region(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    if let Some((t, r)) = s.tracks.selected.filter(|(t, _)| *t == p.selected_track) {
        return p
            .tracks
            .get(t)
            .filter(|t| t.kind == TrackKind::Audio)
            .and_then(|t| t.regions.get(r))
            .filter(|r| r.audio.is_some())
            .map(|_| (t, r));
    }
    let t = p.selected_track;
    p.tracks
        .get(t)
        .filter(|t| t.kind == TrackKind::Audio)?
        .regions
        .iter()
        .position(|r| r.audio.is_some())
        .map(|r| (t, r))
}

/// The toolbar's Editors button chooses the appropriate editor for the current selection.
pub fn contextual_bottom(p: &Project, s: &UiState) -> Bottom {
    if target_region(p, s).is_some()
        || p.tracks
            .get(p.selected_track)
            .is_some_and(|t| t.kind == TrackKind::Audio)
    {
        Bottom::AudioEditor
    } else {
        Bottom::PianoRoll
    }
}

/// Keep range selections on their original clip, not on a different region left behind by a
/// reorder, media change or Undo. Gain/fades are deliberately excluded from this identity.
#[derive(Clone, Debug, PartialEq)]
struct Target {
    track: usize,
    region: usize,
    track_name: String,
    name: String,
    path: PathBuf,
    file_frames: u64,
    rate: u32,
    start_frame: u64,
    len: u64,
    start_bar: f32,
    len_bars: f32,
    reverse: bool,
}

impl Target {
    fn of(p: &Project, t: usize, r: usize) -> Option<Self> {
        let track = p.tracks.get(t)?;
        let reg = track.regions.get(r)?;
        let audio = reg.audio.as_ref()?;
        let (start_frame, len) = audio.part();
        (len > 0 && audio.file.sample_rate > 0).then(|| Self {
            track: t,
            region: r,
            track_name: track.name.clone(),
            name: reg.name.clone(),
            path: audio.file.path.clone(),
            file_frames: audio.file.frames,
            rate: audio.file.sample_rate,
            start_frame,
            len,
            start_bar: reg.start_bar,
            len_bars: reg.len_bars,
            reverse: reg.params.reverse,
        })
    }

    fn beat(&self, p: &Project, offset: u64) -> f64 {
        let origin = p.region_start_beats(&p.tracks[self.track].regions[self.region]);
        let map = p.tempo_map();
        map.beat_at(map.seconds_at(origin) + offset.min(self.len) as f64 / f64::from(self.rate))
    }
}

pub struct AudioEditorView {
    target: Option<Target>,
    range: (u64, u64),
    cursor: u64,
    anchor: Option<u64>,
    zoom: f64,
    scroll: f64,
    seen: RegionParams,
    draft: RegionParams,
    dirty: bool,
}

impl Default for AudioEditorView {
    fn default() -> Self {
        Self {
            target: None,
            range: (0, 0),
            cursor: 0,
            anchor: None,
            zoom: 1.0,
            scroll: 0.0,
            seen: RegionParams::default(),
            draft: RegionParams::default(),
            dirty: false,
        }
    }
}

impl AudioEditorView {
    fn select_target(&mut self, target: &Target, params: RegionParams) {
        if self.target.as_ref() != Some(target) {
            self.target = Some(target.clone());
            self.range = (0, 0);
            self.cursor = 0;
            self.anchor = None;
            self.zoom = 1.0;
            self.scroll = 0.0;
            self.seen = params;
            self.draft = params;
            self.dirty = false;
        } else if self.seen != params {
            // Undo or another editor changed the region. Never apply a stale draft over it.
            self.seen = params;
            self.draft = params;
            self.dirty = false;
        }
    }

    fn view_span(&self, total: u64) -> (u64, u64) {
        let visible = ((total as f64 / self.zoom.max(1.0)).ceil() as u64).clamp(1, total.max(1));
        let from =
            ((total.saturating_sub(visible)) as f64 * self.scroll.clamp(0.0, 1.0)).round() as u64;
        (from, from + visible)
    }

    fn change_zoom(&mut self, total: u64, zoom: f64) {
        let (old_start, old_end) = self.view_span(total);
        let center = (old_start as f64 + old_end as f64) / 2.0;
        self.zoom = zoom.clamp(1.0, (total as f64 / 128.0).clamp(1.0, 100_000.0));
        let (_, visible) = Self {
            scroll: 0.0,
            zoom: self.zoom,
            ..Self::default()
        }
        .view_span(total);
        self.scroll = if total > visible {
            ((center - visible as f64 / 2.0) / (total - visible) as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    fn zoom_to_range(&mut self, total: u64) {
        let (from, to) = self.range;
        if to <= from {
            return;
        }
        self.change_zoom(total, total as f64 / (to - from) as f64);
        let (a, b) = self.view_span(total);
        let visible = b - a;
        self.scroll = if total > visible {
            (from as f64 / (total - visible) as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
}

/// Trim an untouched recording part to a playback-order frame range. The selected material
/// stays at the same song time; the new frame span works in reverse as well. Fades at newly
/// cut edges are removed, just like Split; retained exterior fades are bounded by the new span.
/// Flex-rendered regions cannot yet be split/trimmed because the persisted Flex model describes
/// the complete recording: refusing avoids silently dropping the edit when reopening.
fn trim_to_range(p: &mut Project, target: &Target, (from, to): (u64, u64)) -> bool {
    if Target::of(p, target.track, target.region).as_ref() != Some(target)
        || from >= to
        || to > target.len
        || (from == 0 && to == target.len)
    {
        return false;
    }
    let region = &p.tracks[target.track].regions[target.region];
    if region.audio.as_ref().is_none_or(|a| a.flex.is_some())
        || region.folder.is_some()
        || region.generated.is_some()
    {
        return false;
    }
    let (begin, end) = (target.beat(p, from), target.beat(p, to));
    let begin_bar = (p.beats_to_bar(begin) + 1.0) as f32;
    let end_bar = (p.beats_to_bar(end) + 1.0) as f32;
    let len = end_bar - begin_bar;
    if !(begin_bar.is_finite() && begin_bar >= 1.0 && len.is_finite() && len > 0.0 && end > begin) {
        return false;
    }
    let start_frame = if target.reverse {
        target.start_frame + target.len - to
    } else {
        target.start_frame + from
    };
    let region = &mut p.tracks[target.track].regions[target.region];
    let Some(audio) = &mut region.audio else {
        return false;
    };
    audio.start_frame = start_frame;
    audio.len_frames = Some(to - from);
    region.start_bar = begin_bar;
    region.len_bars = len;
    region.params.fade_in = if from == 0 {
        region.params.fade_in.min((end - begin) as f32)
    } else {
        0.0
    };
    region.params.fade_out = if to == target.len {
        region.params.fade_out.min((end - begin) as f32)
    } else {
        0.0
    };
    if from != 0 {
        region.params.crossfade = false;
    }
    p.position_beats = begin;
    p.song_rev = p.song_rev.wrapping_add(1);
    true
}

/// A cut inside an active fade would restart or shorten its envelope. The existing clip
/// model stores whole fade lengths, not an arbitrary envelope slice. Refuse those cuts
/// (and overlapping crossfades) rather than silently changing the unselected audio.
fn range_preserves_fades(p: &Project, target: &Target, (from, to): (u64, u64)) -> bool {
    if from >= to || to > target.len {
        return false;
    }
    if (from, to) == (0, target.len) {
        return true;
    }
    let track = &p.tracks[target.track];
    let region = &track.regions[target.region];
    let origin = p.region_start_beats(region);
    let end = p.region_end_beats(region);
    let (fade_in, fade_out) = p.effective_fades(target.track, target.region);
    if track.regions.iter().enumerate().any(|(i, other)| {
        i != target.region
            && other.audio.is_some()
            && !other.params.mute
            && (region.params.crossfade || other.params.crossfade)
            && p.region_start_beats(other) < end
            && p.region_end_beats(other) > origin
    }) {
        return false;
    }
    [from, to]
        .into_iter()
        .filter(|&frame| frame > 0 && frame < target.len)
        .all(|frame| {
            let beat = target.beat(p, frame);
            beat + 1e-6 >= origin + f64::from(fade_in) && beat - 1e-6 <= end - f64::from(fade_out)
        })
}

/// Split the original media span into up to three native regions in playback order. A muted
/// center is a recoverable region, not erased samples. Build the complete replacement before
/// publishing it so an unrepresentably short fragment cannot leave a partial edit.
fn split_selection(
    p: &mut Project,
    target: &Target,
    (from, to): (u64, u64),
    mute: bool,
) -> Option<usize> {
    if Target::of(p, target.track, target.region).as_ref() != Some(target)
        || from >= to
        || to > target.len
        || (!mute && (from, to) == (0, target.len))
    {
        return None;
    }
    let original = &p.tracks[target.track].regions[target.region];
    if original.audio.as_ref()?.flex.is_some()
        || original.folder.is_some()
        || original.generated.is_some()
        || !original.notes.is_empty()
        || !original.controls.is_empty()
    {
        return None;
    }
    if mute && (from, to) == (0, target.len) {
        if original.params.mute {
            return None;
        }
        p.tracks[target.track].regions[target.region].params.mute = true;
        p.song_rev = p.song_rev.wrapping_add(1);
        return Some(target.region);
    }
    // A region whose nominal bars no longer match its recorded extent may play truncated audio.
    // Avoid extending that region inadvertently. Require matching to within one sample (plus
    // the rounding error of stored f32 bar positions).
    let map = p.tempo_map();
    let source_end = target.beat(p, target.len);
    let region_end = p.region_end_beats(original);
    if (map.seconds_at(source_end) - map.seconds_at(region_end)).abs()
        > (1.0 / f64::from(target.rate)).max(0.0001)
    {
        return None;
    }
    if !range_preserves_fades(p, target, (from, to)) {
        return None;
    }
    let mut parts = Vec::with_capacity(3);
    let mut selected = 0;
    for (a, b, center) in [(0, from, false), (from, to, true), (to, target.len, false)] {
        if a == b {
            continue;
        }
        let begin = target.beat(p, a);
        let end = target.beat(p, b);
        let begin_bar = (p.beats_to_bar(begin) + 1.0) as f32;
        let end_bar = (p.beats_to_bar(end) + 1.0) as f32;
        if !(begin_bar.is_finite()
            && end_bar.is_finite()
            && begin_bar >= 1.0
            && end_bar > begin_bar
            && end > begin)
        {
            return None;
        }
        let mut part = original.clone();
        let audio = part.audio.as_mut()?;
        audio.start_frame = if target.reverse {
            target.start_frame + target.len - b
        } else {
            target.start_frame + a
        };
        audio.len_frames = Some(b - a);
        part.start_bar = begin_bar;
        part.len_bars = end_bar - begin_bar;
        if a != 0 {
            part.params.fade_in = 0.0;
            part.params.crossfade = false;
        }
        if b != target.len {
            part.params.fade_out = 0.0;
        }
        part.params.fade_in = part.params.fade_in.min((end - begin) as f32);
        part.params.fade_out = part.params.fade_out.min((end - begin) as f32);
        if center {
            selected = parts.len();
            if mute {
                part.params.mute = true;
            }
        }
        parts.push(part);
    }
    let regions = &mut p.tracks[target.track].regions;
    let tail = regions.len();
    let mut iter = parts.into_iter();
    regions[target.region] = iter.next()?;
    regions.extend(iter);
    p.song_rev = p.song_rev.wrapping_add(1);
    Some(if selected == 0 {
        target.region
    } else {
        tail + selected - 1
    })
}

fn frame_at(rect: Rect, from: u64, to: u64, x: f32) -> u64 {
    if !x.is_finite() {
        return from;
    }
    let f = f64::from((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
    from + ((to - from) as f64 * f).round() as u64
}

fn x_at(rect: Rect, from: u64, to: u64, frame: u64) -> f32 {
    rect.left() + ((frame as f64 - from as f64) / (to - from).max(1) as f64) as f32 * rect.width()
}

/// The displayed peak is an overview, limited to the currently audible source span and its
/// playback direction. Selection/crop uses actual frame indices, not this binned overview.
fn waveform_peak(peaks: &[(f32, f32)], target: &Target, from: u64, to: u64) -> Option<(f32, f32)> {
    if peaks.is_empty() || target.file_frames == 0 {
        return None;
    }
    let from = from.min(target.len.saturating_sub(1));
    let to = to.max(from + 1).min(target.len);
    let (a, b) = if target.reverse {
        (
            target.start_frame + target.len - to,
            target.start_frame + target.len - from,
        )
    } else {
        (target.start_frame + from, target.start_frame + to)
    };
    let bin = |frame: u64| frame as f64 / target.file_frames as f64 * peaks.len() as f64;
    let first = (bin(a).floor() as usize).min(peaks.len() - 1);
    let last = (bin(b).ceil() as usize).max(first + 1).min(peaks.len());
    Some(
        peaks[first..last]
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), (a, b)| {
                (lo.min(*a), hi.max(*b))
            }),
    )
}

fn paint_waveform(
    ui: &Ui,
    rect: Rect,
    p: &Project,
    target: &Target,
    view: &AudioEditorView,
    from: u64,
    to: u64,
) {
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 7.0, INK);
    let ruler = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 24.));
    let content = Rect::from_min_max(
        pos2(rect.left(), ruler.bottom()),
        pos2(rect.right(), rect.bottom() - 6.),
    );
    g.rect_filled(ruler, 0., Color32::from_rgb(28, 42, 59));
    g.line_segment(
        [ruler.left_bottom(), ruler.right_bottom()],
        Stroke::new(1., crate::studio_panel::EDGE),
    );
    let baseline = content.center().y;
    for fraction in [0.12, 0.28, 0.72, 0.88] {
        let y = content.top() + content.height() * fraction;
        g.line_segment(
            [pos2(content.left(), y), pos2(content.right(), y)],
            Stroke::new(1., Color32::from_rgb(34, 52, 68)),
        );
    }
    g.line_segment(
        [pos2(rect.left(), baseline), pos2(rect.right(), baseline)],
        Stroke::new(1.0, Color32::from_rgb(71, 97, 118)),
    );
    let reg = &p.tracks[target.track].regions[target.region];
    let Some(audio) = reg.audio.as_ref() else {
        return;
    };
    let ink = if view.draft.mute {
        Color32::from_gray(110)
    } else {
        CYAN
    };
    if let Some(peaks) = audio.peaks.get() {
        for x in 0..(rect.width().ceil() as usize).min(2500) {
            let px = rect.left() + x as f32;
            let frame = frame_at(rect, from, to, px);
            let end = frame_at(rect, from, to, px + 1.0);
            if let Some((lo, hi)) = waveform_peak(peaks, target, frame, end) {
                let gain = 10.0f32.powf(view.draft.gain_db / 20.0);
                let scale = content.height() * 0.45;
                g.line_segment(
                    [
                        pos2(px, baseline - (hi * gain).clamp(-1.0, 1.0) * scale),
                        pos2(px, baseline - (lo * gain).clamp(-1.0, 1.0) * scale),
                    ],
                    Stroke::new(1.0, ink),
                );
            }
        }
    } else {
        g.text(
            content.center(),
            Align2::CENTER_CENTER,
            tr("Waveform loading…"),
            FontId::proportional(12.0),
            Color32::LIGHT_GRAY,
        );
    }
    // Time marks and positions are in playback order relative to the selected region.
    let seconds = (to - from) as f64 / f64::from(target.rate);
    let ticks = (rect.width() / 90.).clamp(2., 12.) as f64;
    let order = (seconds / ticks).max(1e-6).log10().floor();
    let base = 10.0f64.powf(order);
    let step = [base, 2.0 * base, 5.0 * base, 10.0 * base]
        .into_iter()
        .find(|x| *x >= seconds / ticks)
        .unwrap_or(base);
    let mut time = ((from as f64 / f64::from(target.rate)) / step).ceil() * step;
    for _ in 0..20 {
        let f = (time * f64::from(target.rate)).round() as u64;
        if f > to {
            break;
        }
        let x = x_at(rect, from, to, f);
        g.line_segment(
            [pos2(x, ruler.top() + 15.), pos2(x, content.bottom())],
            Stroke::new(1.0, Color32::from_rgb(44, 63, 81)),
        );
        if x < rect.right() - 56. {
            g.text(
                pos2(x + 4.0, ruler.center().y - 2.),
                Align2::LEFT_CENTER,
                format!("{time:.3}s"),
                FontId::monospace(10.0),
                crate::studio_panel::MUTED,
            );
        }
        time += step;
    }
    // Real fade extents in playback-time frames. Show only the intervals defined
    // by the region's draft and effective existing crossfades.
    let origin = p.region_start_beats(reg);
    let end = p.region_end_beats(reg);
    let map = p.tempo_map();
    let (actual_in, actual_out) = p.effective_fades(target.track, target.region);
    let fade_in = if actual_in > reg.params.fade_in {
        actual_in.max(view.draft.fade_in)
    } else {
        view.draft.fade_in
    };
    let fade_out = if actual_out > reg.params.fade_out {
        actual_out.max(view.draft.fade_out)
    } else {
        view.draft.fade_out
    };
    let frame_at_beat = |b: f64| {
        ((map.seconds_at(b) - map.seconds_at(origin)).max(0.) * f64::from(target.rate)).round()
            as u64
    };
    let fi = if fade_in > 0. {
        frame_at_beat((origin + f64::from(fade_in)).min(end)).min(target.len)
    } else {
        0
    };
    let fo = if fade_out > 0. {
        frame_at_beat((end - f64::from(fade_out)).max(origin)).min(target.len)
    } else {
        target.len
    };
    for (a, b) in [(0, fi), (fo, target.len)] {
        if a < b && b > from && a < to {
            let fade = Rect::from_min_max(
                pos2(x_at(rect, from, to, a.max(from)), content.top()),
                pos2(x_at(rect, from, to, b.min(to)), content.bottom()),
            );
            g.rect_filled(fade, 0., Color32::from_rgba_unmultiplied(240, 166, 81, 28));
            let x = if a == 0 { fade.right() } else { fade.left() };
            g.line_segment(
                [pos2(x, content.top()), pos2(x, content.bottom())],
                Stroke::new(1., Color32::from_rgb(193, 143, 82)),
            );
        }
    }
    let (a, b) = view.range;
    if b > from && a < to && a < b {
        let selected = Rect::from_min_max(
            pos2(x_at(rect, from, to, a.max(from)), content.top()),
            pos2(x_at(rect, from, to, b.min(to)), content.bottom()),
        );
        g.rect_filled(
            selected,
            0.0,
            Color32::from_rgba_unmultiplied(44, 178, 221, 48),
        );
        g.rect_stroke(
            selected,
            0.0,
            Stroke::new(1.0, CYAN),
            egui::StrokeKind::Inside,
        );
    }
    // Draw the editor cursor and actual song playhead separately.
    if (from..=to).contains(&view.cursor) {
        let x = x_at(rect, from, to, view.cursor);
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_rgb(242, 192, 87)),
        );
    }
    let beat_secs = map.seconds_at(p.position_beats) - map.seconds_at(origin);
    if beat_secs >= 0.0 {
        let frame = (beat_secs * f64::from(target.rate)).round() as u64;
        if (from..=to).contains(&frame) {
            let x = x_at(rect, from, to, frame);
            g.line_segment(
                [pos2(x, rect.top()), pos2(x, rect.bottom())],
                Stroke::new(1.5, Color32::WHITE),
            );
        }
    }
    g.rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0, crate::studio_panel::EDGE),
        egui::StrokeKind::Inside,
    );
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    ui.scope(|ui| {
        crate::studio_panel::style(ui, CYAN);
        ui.spacing_mut().item_spacing = vec2(6., 4.);
        ui.spacing_mut().button_padding = vec2(7., 3.);
        crate::studio_panel::frame(CYAN)
            .inner_margin(egui::Margin::same(7))
            .show(ui, |ui| show_surface(ui, p, s));
    });
}

fn show_surface(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let Some((t, r)) = target_region(p, s) else {
        ui.vertical_centered(|ui| {
            ui.heading(tr("Audio Track Editor"));
            ui.label(tr("Select an audio region to edit"));
        });
        return;
    };
    let Some(target) = Target::of(p, t, r) else {
        ui.label(tr("Select an audio region to edit"));
        return;
    };
    let params = p.tracks[t].regions[r].params;
    let len_beats = p.region_len_beats(&p.tracks[t].regions[r]).max(0.0) as f32;
    let flex = p.tracks[t].regions[r]
        .audio
        .as_ref()
        .is_some_and(|a| a.flex.is_some());
    let whole = p.tracks[t].regions[r]
        .audio
        .as_ref()
        .is_some_and(|a| !a.plays_part());
    let busy = p.recording || s.bouncing || s.picker_busy;
    let analysis_ready = !s.flex.busy();
    let shape_enabled = !busy && !p.playing && !flex;
    let height = (ui.available_height() - 248.0).clamp(90.0, 215.0);
    let mut trim = false;
    let mut range_edit = None;
    let mut split = false;
    let mut flex_pitch = false;
    let mut smart_tempo = false;
    let mut remove_flex = false;
    let mut normalize = false;
    let mut seek = None;
    let view = &mut s.audio_editor;
    view.select_target(&target, params);
    egui::ScrollArea::vertical()
        .id_salt("audio_editor_scroll")
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(crate::studio_panel::WELL)
                .stroke(Stroke::new(1., crate::studio_panel::EDGE))
                .corner_radius(6)
                .inner_margin(egui::Margin::same(7))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("PROWAVE").color(CYAN).monospace().strong());
                        ui.separator();
                        ui.label(RichText::new(tr("Audio Track Editor")).size(18.).strong());
                        ui.separator();
                        ui.strong(&target.name);
                        ui.label(
                            RichText::new(format!(
                                "{:.3}s · {} Hz · {} {}",
                                target.len as f64 / f64::from(target.rate),
                                target.rate,
                                target.len,
                                tr("Samples")
                            ))
                            .color(crate::studio_panel::MUTED)
                            .monospace()
                            .small(),
                        );
                    });
                });
            ui.horizontal_wrapped(|ui| {
                group_label(ui, tr("Zoom"));
                if ui.button(tr("Zoom Out")).clicked() {
                    view.change_zoom(target.len, view.zoom / 2.0);
                }
                if ui.button(tr("Zoom In")).clicked() {
                    view.change_zoom(target.len, view.zoom * 2.0);
                }
                if ui.button(tr("Zoom to Fit")).clicked() {
                    view.zoom = 1.0;
                    view.scroll = 0.0;
                }
                if ui
                    .add_enabled(
                        view.range.1 > view.range.0,
                        egui::Button::new(tr("Zoom to Selection")),
                    )
                    .clicked()
                {
                    view.zoom_to_range(target.len);
                }
            });
            ui.label(
                RichText::new(tr(
                    "Drag to select a playback range; click to move the playhead",
                ))
                .color(crate::studio_panel::MUTED)
                .small(),
            );
            let (from, to) = view.view_span(target.len);
            let (rect, resp) = ui.allocate_exact_size(
                vec2(ui.available_width().max(64.0), height),
                Sense::click_and_drag(),
            );
            #[cfg(test)]
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::unique("audio_editor_waveform"), rect));
            if !busy {
                if resp.drag_started() {
                    view.anchor = ui
                        .input(|i| i.pointer.press_origin())
                        .map(|pt| frame_at(rect, from, to, pt.x));
                }
                if resp.dragged() {
                    if let (Some(anchor), Some(pt)) = (view.anchor, resp.interact_pointer_pos()) {
                        let frame = frame_at(rect, from, to, pt.x);
                        view.range = (anchor.min(frame), anchor.max(frame));
                        view.cursor = frame;
                    }
                }
                if resp.drag_stopped() {
                    view.anchor = None;
                }
                if resp.clicked() {
                    if let Some(pt) = resp.interact_pointer_pos() {
                        let frame = frame_at(rect, from, to, pt.x);
                        view.cursor = frame;
                        view.range = (frame, frame);
                        seek = Some(target.beat(p, frame));
                    }
                }
            }
            paint_waveform(ui, rect, p, &target, view, from, to);
            if view.zoom > 1.0 {
                ui.add(egui::Slider::new(&mut view.scroll, 0.0..=1.0).show_value(false));
            }
            crate::studio_panel::card()
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        group_label(ui, tr("Time"));
                        ui.label(tr("Start:"));
                        ui.add_enabled(
                            !busy,
                            egui::DragValue::new(&mut view.range.0)
                                .range(0..=target.len)
                                .suffix(format!(" {}", tr("Samples"))),
                        );
                        ui.label(tr("End:"));
                        ui.add_enabled(
                            !busy,
                            egui::DragValue::new(&mut view.range.1)
                                .range(0..=target.len)
                                .suffix(format!(" {}", tr("Samples"))),
                        );
                        if view.range.0 > view.range.1 {
                            std::mem::swap(&mut view.range.0, &mut view.range.1);
                        }
                        ui.label(
                            RichText::new(format!(
                                "Δ {:.3}s",
                                (view.range.1 - view.range.0) as f64 / f64::from(target.rate)
                            ))
                            .color(CYAN)
                            .monospace(),
                        );
                        if ui.button(tr("Select All")).clicked() {
                            view.range = (0, target.len);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        group_label(ui, tr("Edit"));
                        let trim_button = ui.add_enabled(
                            shape_enabled
                                && view.range.0 < view.range.1
                                && view.range != (0, target.len),
                            egui::Button::new(tr("Trim to Selection")),
                        );
                        #[cfg(test)]
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::unique("audio_editor_trim"), trim_button.rect)
                        });
                        trim = trim_button.clicked();
                        let has_range = shape_enabled && view.range.0 < view.range.1;
                        let safe_fades = has_range && range_preserves_fades(p, &target, view.range);
                        let range_enabled = has_range && safe_fades;
                        if has_range && !safe_fades {
                            ui.label(tr("Move selection outside existing fades before splitting"));
                        }
                        let split_range = ui.add_enabled(
                            range_enabled && view.range != (0, target.len),
                            egui::Button::new(tr("Split Selection")),
                        );
                        #[cfg(test)]
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                egui::Id::unique("audio_editor_split_selection"),
                                split_range.rect,
                            )
                        });
                        if split_range.clicked() {
                            range_edit = Some(false);
                        }
                        let mute_range = ui.add_enabled(
                            range_enabled && !params.mute,
                            egui::Button::new(tr("Mute Selection")),
                        );
                        #[cfg(test)]
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                egui::Id::unique("audio_editor_mute_selection"),
                                mute_range.rect,
                            )
                        });
                        if mute_range.clicked() {
                            range_edit = Some(true);
                        }

                        let split_button = ui.add_enabled(
                            shape_enabled
                                && crate::region_edit::can_split_at_beat(p, t, r, p.position_beats),
                            egui::Button::new(tr("Split at Playhead")),
                        );
                        #[cfg(test)]
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::unique("audio_editor_split"), split_button.rect)
                        });
                        split = split_button.clicked();
                    });
                });
            if flex {
                ui.label(tr(
                    "Remove Flex edits before trimming or splitting this region",
                ));
            }
            crate::studio_panel::card()
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            group_label(ui, tr("Region"));
                            ui.label(tr("Gain:"));
                            let gain = ui.add(
                                egui::DragValue::new(&mut view.draft.gain_db)
                                    .range(MIN_REGION_GAIN..=MAX_REGION_GAIN)
                                    .speed(0.25)
                                    .fixed_decimals(1)
                                    .suffix(" dB"),
                            );
                            #[cfg(test)]
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(egui::Id::unique("audio_editor_gain"), gain.rect)
                            });
                            view.dirty |= gain.changed();
                            for (label, fade) in [
                                (tr("Fade In:"), &mut view.draft.fade_in),
                                (tr("Fade Out:"), &mut view.draft.fade_out),
                            ] {
                                ui.label(label);
                                view.dirty |= ui
                                    .add(
                                        egui::DragValue::new(fade)
                                            .range(0.0..=len_beats)
                                            .speed(0.05)
                                            .fixed_decimals(2)
                                            .suffix(format!(" {}", tr("beats"))),
                                    )
                                    .changed();
                            }
                            ui.label(tr("Curve:"));
                            egui::ComboBox::from_id_salt("audio_editor_curve")
                                .selected_text(
                                    crate::inspector::FADE_CURVES
                                        .iter()
                                        .find(|(_, c)| *c == view.draft.fade_curve)
                                        .map_or(tr("Equal Power"), |(s, _)| tr(s)),
                                )
                                .show_ui(ui, |ui| {
                                    for (name, curve) in crate::inspector::FADE_CURVES {
                                        view.dirty |= ui
                                            .selectable_value(
                                                &mut view.draft.fade_curve,
                                                curve,
                                                tr(name),
                                            )
                                            .changed();
                                    }
                                });
                            let mute = ui.checkbox(&mut view.draft.mute, tr("Mute"));
                            #[cfg(test)]
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    egui::Id::unique("audio_editor_mute_region"),
                                    mute.rect,
                                )
                            });
                            view.dirty |= mute.changed();
                            let reverse = ui.checkbox(&mut view.draft.reverse, tr("Reverse"));
                            #[cfg(test)]
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    egui::Id::unique("audio_editor_reverse"),
                                    reverse.rect,
                                )
                            });
                            view.dirty |= reverse.changed();
                            if ui
                                .add_enabled(
                                    whole && analysis_ready,
                                    egui::Button::new(tr("Normalize Region Gain")),
                                )
                                .clicked()
                            {
                                normalize = true;
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            group_label(ui, tr("Tools"));
                            flex_pitch = ui
                                .add_enabled(
                                    whole && analysis_ready,
                                    egui::Button::new(tr("Flex Pitch Editor…")),
                                )
                                .clicked();
                            smart_tempo = ui
                                .add_enabled(
                                    whole && analysis_ready,
                                    egui::Button::new(tr("Smart Tempo Editor")),
                                )
                                .clicked();
                            remove_flex = ui
                                .add_enabled(flex, egui::Button::new(tr("Remove Flex Edits")))
                                .clicked();
                        });
                    });
                });
        });
    if let Some(beat) = seek {
        p.position_beats = beat;
    }
    // A gain/fade drag rebuilds the actual audio stream just once, when released. Other
    // project fields remain untouched, and normal history can undo the committed edit.
    if view.dirty && !busy && !ui.input(|i| i.pointer.any_down()) {
        let reg = &mut p.tracks[t].regions[r];
        if reg.params != view.draft {
            reg.params = view.draft;
            p.song_rev = p.song_rev.wrapping_add(1);
        }
        view.seen = reg.params;
        view.dirty = false;
    }
    if trim {
        if trim_to_range(p, &target, view.range) {
            s.tracks.select_only(t, r);
            view.target = None;
        } else {
            s.status = Some(tr("Cannot trim this audio selection").to_owned());
        }
    } else if let Some(mute) = range_edit {
        if let Some(selected) = split_selection(p, &target, view.range, mute) {
            s.tracks.select_only(t, selected);
            view.target = None;
        } else {
            s.status = Some(tr("Cannot split this audio selection").to_owned());
        }
    } else if split {
        if let Some(right) = crate::region_edit::split_region(p, t, r, p.position_beats) {
            p.song_rev = p.song_rev.wrapping_add(1);
            s.tracks.select_only(t, right);
            view.target = None;
        }
    }
    if normalize {
        crate::tracks_area::start_normalize(p, s, t, r);
    }
    if flex_pitch {
        crate::flex_edit::start(p, s, t, r, crate::flex_edit::Command::PitchEditor);
    }
    if smart_tempo {
        crate::smart_tempo::open_editor(p, s, t, r);
    }
    if remove_flex {
        s.flex.remove_later(t, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig(dir: &std::path::Path) -> (Project, UiState, usize, PathBuf) {
        let wav = dir.join("audio-editor.wav");
        let samples: Vec<f32> = (0..48_000)
            .flat_map(|i| {
                let x = if i < 12_000 {
                    -0.1
                } else if i < 36_000 {
                    0.25
                } else {
                    -0.75
                };
                [x, x * 0.5]
            })
            .collect();
        prowave_engine::write_wav(&wav, &samples, 48_000).unwrap();
        let mut p = Project::empty();
        p.tempo = 120.0;
        crate::import::import_audio(&mut p, &wav, &egui::Context::default()).unwrap();
        let t = p.tracks.len() - 1;
        p.selected_track = t;
        let mut s = UiState::new();
        s.tracks.select_only(t, 0);
        s.bottom = Bottom::AudioEditor;
        (p, s, t, wav)
    }

    #[test]
    fn trim_is_sample_exact_in_playback_order_and_follows_variable_tempo() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _, t, wav) = rig(dir.path());
        p.add_tempo_change(0.5, 96.0);
        p.tracks[t].regions[0].params.reverse = true;
        p.tracks[t].regions[0].params.fade_in = 0.25;
        p.tracks[t].regions[0].params.fade_out = 0.4;
        p.tracks[t].regions[0].params.gain_db = -3.0;
        let target = Target::of(&p, t, 0).unwrap();
        let original = std::fs::read(&wav).unwrap();
        assert!(trim_to_range(&mut p, &target, (6000, 18000)));
        let reg = &p.tracks[t].regions[0];
        assert_eq!(reg.audio.as_ref().unwrap().part(), (30000, 12000));
        let map = p.tempo_map();
        assert!((map.seconds_at(p.region_start_beats(reg)) - 0.125).abs() < 0.00002);
        assert!((map.seconds_at(p.region_end_beats(reg)) - 0.375).abs() < 0.00002);
        assert_eq!(reg.params.fade_in, 0.0);
        assert_eq!(reg.params.fade_out, 0.0);
        assert_eq!(reg.params.gain_db, -3.0);
        assert!(reg.params.reverse);
        assert_eq!(std::fs::read(&wav).unwrap(), original);
        assert!(
            !trim_to_range(&mut p, &target, (0, 100)),
            "stale target rejected"
        );
        let cropped = Target::of(&p, t, 0).unwrap();
        assert!(!trim_to_range(&mut p, &cropped, (0, 0)));
        assert!(!trim_to_range(&mut p, &cropped, (0, cropped.len + 1)));
    }

    #[test]
    fn compact_audio_faceplate_keeps_sample_selection_and_split_in_view() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s, t, _) = rig(dir.path());
        let mut h = crate::ui_test::Harness::new(760., 620.);
        h.settle(|ui| show(ui, &mut p, &mut s));
        let wave = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_waveform")))
            .unwrap();
        assert!(wave.width() > 500. && wave.right() <= 760., "{wave:?}");
        let a = pos2(wave.left() + wave.width() * 0.25, wave.center().y);
        let b = pos2(wave.left() + wave.width() * 0.75, wave.center().y);
        h.drag(
            &[a, a.lerp(b, 0.5), b],
            egui::PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s),
        );
        let (from, to) = s.audio_editor.range;
        assert!(
            from.abs_diff(12000) < 2 && to.abs_diff(36000) < 2,
            "{from} {to}"
        );
        let split = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_split_selection")))
            .unwrap();
        assert!(split.right() < 760. && split.bottom() < 620., "{split:?}");
        h.click(split.center(), |ui| show(ui, &mut p, &mut s));
        assert_eq!(p.tracks[t].regions.len(), 3);
        assert_eq!(
            p.tracks[t].regions[1].audio.as_ref().unwrap().part(),
            (from, to - from)
        );
    }

    #[test]
    fn waveform_overview_reads_the_actual_part_and_playback_direction() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _, t, _) = rig(dir.path());
        let a = p.tracks[t].regions[0].audio.as_mut().unwrap();
        a.start_frame = 12_000;
        a.len_frames = Some(24_000);
        let mut target = Target::of(&p, t, 0).unwrap();
        let peaks = [(-0.2, 0.1), (-0.4, 0.3), (-0.6, 0.5), (-0.8, 0.7)];
        assert_eq!(waveform_peak(&peaks, &target, 0, 12000), Some(peaks[1]));
        target.reverse = true;
        assert_eq!(waveform_peak(&peaks, &target, 0, 12000), Some(peaks[2]));
        assert_eq!(waveform_peak(&peaks, &target, 0, 24000), Some((-0.6, 0.5)));
    }

    #[test]
    fn actual_waveform_selection_trim_plays_only_selected_source_and_roundtrips_with_undo() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s, t, wav) = rig(dir.path());
        let bytes = std::fs::read(&wav).unwrap();
        let mut history = crate::undo::History::new(&p);
        let mut h = crate::ui_test::Harness::new(1200.0, 520.0);
        h.settle(|ui| show(ui, &mut p, &mut s));
        let rect = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_waveform")))
            .unwrap();
        let a = pos2(rect.left() + rect.width() * 0.25, rect.center().y);
        let b = pos2(rect.left() + rect.width() * 0.75, rect.center().y);
        let rev = p.song_rev;
        h.drag(
            &[a, a.lerp(b, 0.5), b],
            egui::PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s),
        );
        let (from, to) = s.audio_editor.range;
        assert!(
            from.abs_diff(12000) < 2 && to.abs_diff(36000) < 2,
            "{from} {to}"
        );
        assert_eq!(p.song_rev, rev, "selection is not a document change");
        let trim = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_trim")))
            .unwrap();
        h.click(trim.center(), |ui| show(ui, &mut p, &mut s));
        assert_eq!(p.song_rev, rev + 1);
        assert_eq!(
            p.tracks[t].regions[0].audio.as_ref().unwrap().part(),
            (from, to - from)
        );
        assert_eq!(std::fs::read(&wav).unwrap(), bytes);
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(
            p.tracks[t].regions[0].audio.as_ref().unwrap().part(),
            (0, 48000)
        );
        assert!(history.redo(&mut p));
        assert_eq!(
            p.tracks[t].regions[0].audio.as_ref().unwrap().part(),
            (from, to - from)
        );
        let saved =
            crate::project_io::save_project(&p, &dir.path().join("editor.prowave")).unwrap();
        let (mut q, w) =
            crate::project_io::open_project(&saved, &egui::Context::default()).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(
            q.tracks[t].regions[0].audio.as_ref().unwrap().part(),
            (from, to - from)
        );
        // Real offline playback through EngineSync, not merely confirming document fields.
        q.position_beats = 0.0;
        q.playing = false;
        q.cycle = false;
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48000).unwrap(),
            &q,
        );
        let mut block = [0.0; 1024];
        for _ in 0..100 {
            let ready = sync.settle(&mut q);
            sync.engine.render_offline(&mut block).unwrap();
            if ready {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        q.playing = true;
        sync.sync(&mut q);
        let mut rendered = Vec::new();
        for _ in 0..100 {
            sync.engine.render_offline(&mut block).unwrap();
            rendered.extend_from_slice(&block);
        }
        let mono = |a: usize, b: usize| {
            rendered[a * 2..b * 2]
                .iter()
                .copied()
                .fold(0.0f32, |peak, x| peak.max(x.abs()))
        };
        assert!(mono(1000, 7000) < 0.0001, "silent before trimmed start");
        assert!(mono(18000, 30000) > 0.05, "selected audio genuinely plays");
        assert!(mono(39000, 46000) < 0.0001, "silent after trimmed end");
    }

    #[test]
    fn exact_range_split_on_reversed_audio_preserves_all_frames_and_undo() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _, t, _) = rig(dir.path());
        p.tracks[t].regions[0].params.reverse = true;
        p.tracks[t].regions[0].params.fade_in = 0.1;
        p.tracks[t].regions[0].params.fade_out = 0.2;
        p.add_tempo_change(0.5, 96.0);
        let map = p.tempo_map();
        p.tracks[t].regions[0].len_bars = p.beats_to_bar(map.beat_at(1.0)) as f32;
        let mut history = crate::undo::History::new(&p);
        let target = Target::of(&p, t, 0).unwrap();
        let selected = split_selection(&mut p, &target, (6000, 18000), false).unwrap();
        assert_eq!(selected, 1);
        let rows = &p.tracks[t].regions;
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].audio.as_ref().unwrap().part(), (42000, 6000));
        assert_eq!(rows[1].audio.as_ref().unwrap().part(), (30000, 12000));
        assert_eq!(rows[2].audio.as_ref().unwrap().part(), (0, 30000));
        assert!(rows.iter().all(|r| r.params.reverse));
        assert_eq!(rows[0].params.fade_in, 0.1);
        assert_eq!(rows[1].params.fade_in, 0.0);
        assert_eq!(rows[1].params.fade_out, 0.0);
        assert_eq!(rows[2].params.fade_out, 0.2);
        assert!((map.seconds_at(p.region_start_beats(&rows[1])) - 0.125).abs() < 0.00002);
        assert!((map.seconds_at(p.region_end_beats(&rows[1])) - 0.375).abs() < 0.00002);
        assert!((map.seconds_at(p.region_end_beats(&rows[2])) - 1.0).abs() < 0.00002);
        assert!(split_selection(&mut p, &target, (1, 100), false).is_none());
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks[t].regions.len(), 1);
        assert!(history.redo(&mut p));
        assert_eq!(p.tracks[t].regions.len(), 3);
    }

    #[test]
    fn actual_mute_selection_renders_silence_in_only_the_selected_range_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s, t, wav) = rig(dir.path());
        let bytes = std::fs::read(&wav).unwrap();
        let mut history = crate::undo::History::new(&p);
        let mut h = crate::ui_test::Harness::new(1450.0, 520.0);
        h.settle(|ui| show(ui, &mut p, &mut s));
        let rect = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_waveform")))
            .unwrap();
        let a = pos2(rect.left() + rect.width() * 0.25, rect.center().y);
        let b = pos2(rect.left() + rect.width() * 0.75, rect.center().y);
        h.drag(
            &[a, a.lerp(b, 0.5), b],
            egui::PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s),
        );
        let (from, to) = s.audio_editor.range;
        assert!(from.abs_diff(12000) < 2 && to.abs_diff(36000) < 2);
        let button = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_mute_selection")))
            .unwrap();
        let rev = p.song_rev;
        h.click(button.center(), |ui| show(ui, &mut p, &mut s));
        assert_eq!(p.song_rev, rev + 1);
        assert_eq!(p.tracks[t].regions.len(), 3);
        let rows = &p.tracks[t].regions;
        assert_eq!(rows[1].audio.as_ref().unwrap().part(), (from, to - from));
        assert!(rows[1].params.mute && !rows[0].params.mute && !rows[2].params.mute);
        assert_eq!(s.tracks.selected, Some((t, 1)));
        assert_eq!(std::fs::read(&wav).unwrap(), bytes);
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks[t].regions.len(), 1);
        assert!(history.redo(&mut p));
        let saved =
            crate::project_io::save_project(&p, &dir.path().join("muted-range.prowave")).unwrap();
        let (mut q, warnings) =
            crate::project_io::open_project(&saved, &egui::Context::default()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(q.tracks[t].regions[1].params.mute);
        assert_eq!(
            q.tracks[t].regions[1].audio.as_ref().unwrap().part(),
            (from, to - from)
        );
        q.position_beats = 0.0;
        q.playing = false;
        q.cycle = false;
        let mut sync = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48000).unwrap(),
            &q,
        );
        let mut block = [0.0; 1024];
        for _ in 0..100 {
            let ready = sync.settle(&mut q);
            sync.engine.render_offline(&mut block).unwrap();
            if ready {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        q.playing = true;
        sync.sync(&mut q);
        let mut rendered = Vec::new();
        for _ in 0..100 {
            sync.engine.render_offline(&mut block).unwrap();
            rendered.extend_from_slice(&block);
        }
        let peak = |a: usize, b: usize| {
            rendered[a * 2..b * 2]
                .iter()
                .copied()
                .fold(0.0f32, |m, x| m.max(x.abs()))
        };
        assert!(peak(1000, 8000) > 0.01, "left material plays");
        assert!(peak(18000, 30000) < 0.0001, "center is silent");
        assert!(peak(39000, 46000) > 0.01, "right material plays");
        // A muted selection is a regular region: the editor's visible mute checkbox
        // recovers it without needing to find another inspector or reload the media.
        q.playing = false;
        q.position_beats = 0.0;
        q.selected_track = t;
        let mut state = UiState::new();
        state.tracks.select_only(t, 1);
        let mut ui = crate::ui_test::Harness::new(1450.0, 520.0);
        ui.settle(|panel| show(panel, &mut q, &mut state));
        let checkbox = ui
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_mute_region")))
            .unwrap();
        ui.click(checkbox.center(), |panel| show(panel, &mut q, &mut state));
        assert!(!q.tracks[t].regions[1].params.mute);
        assert_eq!(
            q.tracks[t].regions[1].audio.as_ref().unwrap().part(),
            (from, to - from)
        );
        assert_eq!(std::fs::read(&wav).unwrap(), bytes);
        let mut reopened = crate::engine_sync::EngineSync::new(
            prowave_engine::Engine::offline(48000).unwrap(),
            &q,
        );
        for _ in 0..100 {
            let ready = reopened.settle(&mut q);
            reopened.engine.render_offline(&mut block).unwrap();
            if ready {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        q.playing = true;
        reopened.sync(&mut q);
        let mut recovered = Vec::new();
        for _ in 0..100 {
            reopened.engine.render_offline(&mut block).unwrap();
            recovered.extend_from_slice(&block);
        }
        assert!(
            recovered[36000..60000].iter().any(|x| x.abs() > 0.01),
            "center material restored"
        );
    }

    #[test]
    fn actual_range_split_disables_interior_fade_cuts_and_click_clears_old_selection() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s, t, _) = rig(dir.path());
        p.tracks[t].regions[0].params.fade_in = 0.3;
        p.tracks[t].regions[0].params.fade_out = 0.3;
        let mut h = crate::ui_test::Harness::new(1450.0, 580.0);
        h.settle(|ui| show(ui, &mut p, &mut s));
        let rect = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_waveform")))
            .unwrap();
        let at = |f: f32| pos2(rect.left() + rect.width() * f, rect.center().y);
        h.drag(
            &[at(0.05), at(0.15), at(0.5)],
            egui::PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s),
        );
        let unsafe_range = s.audio_editor.range;
        let target = Target::of(&p, t, 0).unwrap();
        assert!(!range_preserves_fades(&p, &target, unsafe_range));
        let rev = p.song_rev;
        let button = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_split_selection")))
            .unwrap();
        h.click(button.center(), |ui| show(ui, &mut p, &mut s));
        assert_eq!(p.song_rev, rev);
        assert_eq!(p.tracks[t].regions.len(), 1);
        assert!(split_selection(&mut p, &target, unsafe_range, true).is_none());
        h.click(at(0.5), |ui| show(ui, &mut p, &mut s));
        assert_eq!(s.audio_editor.range.0, s.audio_editor.range.1);
        h.drag(
            &[at(0.25), at(0.5), at(0.75)],
            egui::PointerButton::Primary,
            |ui| show(ui, &mut p, &mut s),
        );
        assert!(range_preserves_fades(&p, &target, s.audio_editor.range));
        let button = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_split_selection")))
            .unwrap();
        h.click(button.center(), |ui| show(ui, &mut p, &mut s));
        assert_eq!(p.song_rev, rev + 1);
        assert_eq!(p.tracks[t].regions.len(), 3);
        assert_eq!(p.tracks[t].regions[0].params.fade_in, 0.3);
        assert_eq!(p.tracks[t].regions[2].params.fade_out, 0.3);
        assert_eq!(s.tracks.selected, Some((t, 1)));
    }

    #[test]
    fn audio_range_split_refuses_invalid_or_flex_span_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _, t, _) = rig(dir.path());
        let target = Target::of(&p, t, 0).unwrap();
        assert!(split_selection(&mut p, &target, (0, target.len), false).is_none());
        assert!(split_selection(&mut p, &target, (5, 4), true).is_none());
        assert!(split_selection(&mut p, &target, (0, target.len + 1), true).is_none());
        crate::flex_edit::set_mode(&mut p, t, 0, prowave_engine::FlexMode::Monophonic);
        assert!(split_selection(&mut p, &target, (1, 100), true).is_none());
        assert_eq!(p.tracks[t].regions.len(), 1);
    }

    #[test]
    fn audio_editor_gain_drag_commits_once_reverse_and_split_work() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s, t, _) = rig(dir.path());
        let mut h = crate::ui_test::Harness::new(1200.0, 520.0);
        h.settle(|ui| show(ui, &mut p, &mut s));
        let gain = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_gain")))
            .unwrap()
            .center();
        let rev = p.song_rev;
        h.press(gain, egui::PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s)
        });
        h.move_to(gain + vec2(40.0, 0.0), |ui| show(ui, &mut p, &mut s));
        assert_eq!(p.song_rev, rev, "don't re-stream while dragging");
        h.release(gain + vec2(40.0, 0.0), egui::PointerButton::Primary, |ui| {
            show(ui, &mut p, &mut s)
        });
        assert_eq!(p.song_rev, rev + 1);
        assert!(p.tracks[t].regions[0].params.gain_db > 0.0);
        let reverse = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_reverse")))
            .unwrap()
            .center();
        h.click(reverse, |ui| show(ui, &mut p, &mut s));
        assert!(p.tracks[t].regions[0].params.reverse);
        let rect = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_waveform")))
            .unwrap();
        h.click(
            pos2(rect.left() + rect.width() * 0.25, rect.center().y),
            |ui| show(ui, &mut p, &mut s),
        );
        assert!((p.position_beats - 0.5).abs() < 0.001);
        let split = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("audio_editor_split")))
            .unwrap()
            .center();
        h.click(split, |ui| show(ui, &mut p, &mut s));
        assert_eq!(p.tracks[t].regions.len(), 2);
        let left = p.tracks[t].regions[0].audio.as_ref().unwrap().part();
        let right = p.tracks[t].regions[1].audio.as_ref().unwrap().part();
        assert!(left.1.abs_diff(12000) < 2);
        assert_eq!(left.0 + left.1, 48000);
        assert_eq!(right.0, 0);
        assert_eq!(right.1, left.0);
    }

    #[test]
    fn contextual_audio_editor_menu_and_flex_trim_refusal() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s, t, _) = rig(dir.path());
        assert!(contextual_bottom(&p, &s) == Bottom::AudioEditor);
        assert!(crate::menus::enabled("Show Audio Editor", &p, &s));
        crate::menus::apply("Show Audio Editor", &mut p, &mut s);
        assert!(s.bottom == Bottom::Mixer);
        crate::menus::apply("Show Audio Editor", &mut p, &mut s);
        assert!(s.bottom == Bottom::AudioEditor);
        crate::flex_edit::set_mode(&mut p, t, 0, prowave_engine::FlexMode::Monophonic);
        let target = Target::of(&p, t, 0).unwrap();
        assert!(!trim_to_range(&mut p, &target, (1000, 5000)));
        assert_eq!(
            p.tracks[t].regions[0].audio.as_ref().unwrap().part(),
            (0, 48000)
        );
    }
}
