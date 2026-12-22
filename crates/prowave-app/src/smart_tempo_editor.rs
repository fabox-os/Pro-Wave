//! The Smart Tempo Editor: the beats found in a region (or in several tracks heard together)
//! over the waveform, with the tempo curve under it. A click adds a beat, a drag moves one, a
//! right-click deletes one and a double-click makes one the downbeat; ×2 ÷2 fix a tempo read
//! as twice or half. The project (or the region) is then made to follow the beats.
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::smart_tempo::{self, audio_of, fit_tempo};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};
use prowave_engine::{Analysis, STRENGTH_RATE};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

/// How near the pointer has to be to take hold of a beat, in points.
const GRAB: f32 = 5.0;
/// Two beats are never nearer than this, in seconds.
const MIN_GAP: f64 = 0.05;
/// Most beats the editor holds.
const MAX_BEATS: usize = 20_000;

/// Beats as the analysis found them and as they were fixed by hand.
#[derive(Default, Clone)]
pub struct Beats {
    /// The beats, in seconds.
    pub(crate) beats: Vec<f64>,
    /// 1: the beats as found; 2: twice as many (the tempo was read as half); -2: every other.
    pub(crate) scale: i8,
    /// Which beat is the first downbeat (the beats before it are a pickup).
    pub(crate) downbeat: usize,
}

impl Beats {
    pub(crate) fn new(beats: Vec<f64>) -> Self {
        Self {
            beats,
            scale: 1,
            downbeat: 0,
        }
    }

    /// Every beat, doubled or halved.
    fn scaled(&self) -> Vec<f64> {
        match self.scale {
            2 => {
                let mut v = Vec::with_capacity(self.beats.len() * 2);
                for w in self.beats.windows(2) {
                    v.push(w[0]);
                    v.push((w[0] + w[1]) / 2.0);
                }
                v.extend(self.beats.last());
                v
            }
            -2 => self.beats.iter().step_by(2).copied().collect(),
            _ => self.beats.clone(),
        }
    }

    /// The beats as edited: doubled or halved, from the downbeat on.
    pub fn edited(&self) -> Vec<f64> {
        self.scaled().into_iter().skip(self.downbeat).collect()
    }

    /// The tempo of the edited beats (from their median spacing).
    pub fn tempo(&self) -> Option<f64> {
        let beats = self.edited();
        let mut gaps: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.sort_by(f64::total_cmp);
        gaps.get(gaps.len() / 2)
            .filter(|g| **g > 0.0)
            .map(|g| 60.0 / g)
    }

    /// The tempo from each beat to the next.
    pub fn curve(&self) -> Vec<(f64, f64)> {
        self.edited()
            .windows(2)
            .filter(|w| w[1] > w[0])
            .map(|w| (w[0], 60.0 / (w[1] - w[0])))
            .collect()
    }

    /// Makes the doubling or halving part of the list, so single beats can be edited.
    fn bake(&mut self) {
        self.beats = self.scaled();
        self.scale = 1;
    }

    /// Adds a beat at `at`, unless one is already there.
    pub fn add(&mut self, at: f64) -> Option<usize> {
        self.bake();
        if !(at.is_finite() && at >= 0.0) || self.beats.len() >= MAX_BEATS {
            return None;
        }
        let i = self.beats.partition_point(|b| *b < at);
        let near = |k: usize| self.beats.get(k).is_some_and(|b| (b - at).abs() < MIN_GAP);
        if near(i) || i.checked_sub(1).is_some_and(near) {
            return None;
        }
        self.beats.insert(i, at);
        Some(i)
    }

    /// Moves beat `i` (of the list after doubling or halving), keeping it between its
    /// neighbours.
    pub fn move_to(&mut self, i: usize, at: f64) {
        self.bake();
        if !at.is_finite() || i >= self.beats.len() {
            return;
        }
        let low = i.checked_sub(1).map_or(0.0, |k| self.beats[k] + MIN_GAP);
        let high = self.beats.get(i + 1).map_or(f64::MAX, |b| b - MIN_GAP);
        if low <= high {
            self.beats[i] = at.clamp(low, high);
        }
    }

    pub fn remove(&mut self, i: usize) {
        self.bake();
        if i < self.beats.len() {
            self.beats.remove(i);
        }
    }

    /// Makes beat `i` the first of a bar of `num` beats.
    pub fn set_downbeat(&mut self, i: usize, num: usize) {
        self.downbeat = i % num.max(1);
    }
}

/// The multitrack analysis: tracks heard together.
#[derive(Default)]
pub struct Multi {
    /// Tracks left out.
    excluded: Vec<usize>,
    job: Option<Receiver<Result<Analysis, String>>>,
    /// The loudness curve of the tracks together, from the start of the song.
    strength: Vec<f32>,
    /// Beats in seconds from the start of the song.
    pub(crate) beats: Beats,
}

/// The Smart Tempo Editor.
#[derive(Default)]
pub struct Editor {
    /// The region shown, and the file it was analysed from.
    pub(crate) target: Option<(usize, usize, PathBuf)>,
    /// The beats found, in seconds into the file.
    pub(crate) found: Beats,
    pub(crate) confidence: f64,
    /// Whether the analysis is still running.
    pub(crate) waiting: bool,
    /// Shown in its own window (Window > Smart Tempo, or a region's menu).
    pub(crate) window: bool,
    /// Whether the editor shows the multitrack analysis.
    pub(crate) multitrack: bool,
    pub(crate) multi: Multi,
    /// Points per second; 0 fits everything.
    pub(crate) zoom: f32,
    /// The beat being dragged.
    pub(crate) drag: Option<usize>,
}

impl Editor {
    /// Whether the editor shows region `region` of track `track`, playing the file at `path`.
    pub fn shows(&self, track: usize, region: usize, path: &std::path::Path) -> bool {
        self.target
            .as_ref()
            .is_some_and(|(t, r, f)| (*t, *r) == (track, region) && f == path)
    }

    /// The beats of the region as edited.
    pub fn edited_beats(&self) -> Vec<f64> {
        self.found.edited()
    }
}

/// What a button of the editor asks for.
enum Action {
    AdaptProject,
    FollowProject,
    AnalyseTracks,
}

/// The Smart Tempo Editor window, when it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some((t, r, path)) = s.tracks.tempo_editor.target.clone() else {
        return;
    };
    if !s.tracks.tempo_editor.window {
        return;
    }
    // The region went away: the editor closes. It plays another file now (a Flex edit was
    // made): the editor reads that one.
    let Some(a) = audio_of(p, t, r) else {
        s.tracks.tempo_editor = Editor::default();
        return;
    };
    if a.file.path != path {
        smart_tempo::load(p, s, t, r);
        return;
    }
    let mut open = true;
    egui::Window::new(tr("Smart Tempo Editor"))
        .id(egui::Id::unique("smart_tempo_editor"))
        .open(&mut open)
        .default_size(vec2(680.0, 340.0))
        .collapsible(false)
        .show(ctx, |ui| contents(ui, p, s, t, r));
    if !open {
        s.tracks.tempo_editor.window = false;
        // The docked editor keeps what was read.
        if !crate::editor_pane::docked(s, crate::editor_pane::Pane::SmartTempo) {
            s.tracks.tempo_editor = Editor::default();
        }
    }
}

/// The editor of region `r` of track `t`, which must be the one loaded, in the window or the
/// docked pane.
pub fn contents(ui: &mut Ui, p: &mut Project, s: &mut UiState, t: usize, r: usize) {
    if audio_of(p, t, r).is_none() {
        return;
    }
    ui.horizontal(|ui| {
        let multi = &mut s.tracks.tempo_editor.multitrack;
        if ui.selectable_label(!*multi, tr("Region")).clicked() {
            *multi = false;
        }
        if ui.selectable_label(*multi, tr("Multitrack")).clicked() {
            *multi = true;
        }
        ui.separator();
        ui.label(tr("Zoom"));
        ui.add(
            egui::Slider::new(&mut s.tracks.tempo_editor.zoom, 0.0..=1000.0)
                .logarithmic(true)
                .show_value(false),
        );
    });
    let action = if s.tracks.tempo_editor.multitrack {
        multitrack_view(ui, p, s)
    } else {
        region_view(ui, p, s, t, r)
    };
    match action {
        Some(Action::AdaptProject) => {
            let editor = &s.tracks.tempo_editor;
            let beats: Vec<f64> = if editor.multitrack {
                editor.multi.beats.edited()
            } else {
                let region = &p.tracks[t].regions[r];
                let s0 = p.tempo_map().seconds_at(p.region_start_beats(region));
                editor.edited_beats().iter().map(|b| s0 + b).collect()
            };
            s.status = Some(match fit_tempo(p, &beats) {
                Some(bpm) => trf("Smart Tempo: the project tempo is now {} BPM", &[&bpm]),
                None => tr("Smart Tempo: no steady tempo found").to_string(),
            });
            // The region moved in bars; it is the same region.
            if let Some(a) = audio_of(p, t, r) {
                s.tracks.tempo_editor.target = Some((t, r, a.file.path.clone()));
            }
        }
        Some(Action::FollowProject) => {
            let beats = s.tracks.tempo_editor.edited_beats();
            crate::flex_edit::follow_beats(p, t, r, &beats);
            s.status = Some(tr("Flex: markers set").into());
            s.tracks.tempo_editor = Editor::default();
        }
        Some(Action::AnalyseTracks) => analyse_tracks(p, s),
        None => {}
    }
}

fn summary(ui: &mut Ui, beats: &Beats, confidence: Option<f64>) {
    let Some(bpm) = beats.tempo() else {
        ui.label(tr("No beats found"));
        return;
    };
    ui.label(trf("Tempo: {} BPM", &[&format!("{bpm:.2}")]));
    let curve = beats.curve();
    let low = curve.iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let high = curve.iter().map(|x| x.1).fold(0.0, f64::max);
    if high - low > 2.0 {
        ui.label(trf(
            "Varies from {} to {} BPM",
            &[&format!("{low:.0}"), &format!("{high:.0}")],
        ));
    }
    if let Some(c) = confidence {
        ui.label(trf("(sure: {}%)", &[&((c * 100.0).round() as i64)]));
    }
}

fn beat_tools(ui: &mut Ui, beats: &mut Beats, ready: bool) {
    ui.horizontal(|ui| {
        ui.add_enabled_ui(ready, |ui| {
            if ui
                .button("×2")
                .on_hover_text(tr("Twice the tempo"))
                .clicked()
            {
                beats.scale = if beats.scale == -2 { 1 } else { 2 };
                beats.downbeat = 0;
            }
            if ui
                .button("÷2")
                .on_hover_text(tr("Half the tempo"))
                .clicked()
            {
                beats.scale = if beats.scale == 2 { 1 } else { -2 };
                beats.downbeat = 0;
            }
            ui.separator();
            ui.label(tr("Downbeat:"));
            if ui.button("◀").clicked() {
                beats.downbeat = beats.downbeat.saturating_sub(1);
            }
            if ui.button("▶").clicked() && beats.edited().len() > 2 {
                beats.downbeat += 1;
            }
        });
        ui.separator();
        ui.weak(tr(
            "Click adds a beat, drag moves it, right-click deletes it, double-click sets the downbeat.",
        ));
    });
}

fn region_view(
    ui: &mut Ui,
    p: &mut Project,
    s: &mut UiState,
    t: usize,
    r: usize,
) -> Option<Action> {
    let a = audio_of(p, t, r)?;
    let secs = a.file.duration_secs().max(1e-3);
    let peaks = a.peaks.get().cloned().unwrap_or_default();
    let name = p.tracks[t].regions[r].name.clone();
    let num = usize::from(p.sig.0.max(1));
    let mut action = None;
    let e = &mut s.tracks.tempo_editor;
    ui.horizontal(|ui| {
        ui.strong(&name);
        ui.separator();
        if e.waiting {
            ui.spinner();
            ui.label(tr("Analysing…"));
        } else {
            summary(ui, &e.found, Some(e.confidence));
        }
    });
    let ready = !e.waiting && e.found.beats.len() >= 2;
    beat_tools(ui, &mut e.found, ready);
    let picture = |x: f32| -> Option<(f32, f32)> {
        // `x` is the fraction of the way through the file.
        peaks.get((x * peaks.len() as f32) as usize).copied()
    };
    canvas(ui, &mut e.found, &mut e.drag, e.zoom, secs, num, &picture);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        let ready = ready && e.found.edited().len() >= 2;
        ui.add_enabled_ui(ready, |ui| {
            if ui
                .button(tr("Adapt Project Tempo"))
                .on_hover_text(tr("The project follows the beats of this region"))
                .clicked()
            {
                action = Some(Action::AdaptProject);
            }
            if ui
                .button(tr("Region Follows Project Tempo"))
                .on_hover_text(tr(
                    "Flex Time moves the beats of this region onto the project's",
                ))
                .clicked()
            {
                action = Some(Action::FollowProject);
            }
        });
        if ui
            .button(tr("Analyse All Audio Regions"))
            .on_hover_text(tr("Multitrack: the tempo of all the audio heard together"))
            .clicked()
        {
            e.multitrack = true;
            e.multi.excluded.clear();
            action = Some(Action::AnalyseTracks);
        }
    });
    action
}

/// Starts hearing the chosen tracks together.
pub(crate) fn analyse_tracks(p: &Project, s: &mut UiState) {
    let multi = &mut s.tracks.tempo_editor.multi;
    if multi.job.is_some() {
        return;
    }
    let excluded = multi.excluded.clone();
    match smart_tempo::spawn_together(p, |t| !excluded.contains(&t)) {
        Some(job) => multi.job = Some(job),
        None => s.status = Some(tr("Smart Tempo: the project has no audio regions").into()),
    }
}

fn poll_tracks(ctx: &egui::Context, s: &mut UiState) {
    let multi = &mut s.tracks.tempo_editor.multi;
    let Some(job) = &multi.job else { return };
    match job.try_recv() {
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        Err(TryRecvError::Disconnected) => multi.job = None,
        Ok(found) => {
            multi.job = None;
            match found {
                Ok(found) => {
                    multi.beats = Beats::new(found.beats);
                    multi.strength = found.strength;
                }
                Err(e) => s.status = Some(trf("Smart Tempo: {}", &[&e])),
            }
        }
    }
}

fn multitrack_view(ui: &mut Ui, p: &mut Project, s: &mut UiState) -> Option<Action> {
    poll_tracks(ui.ctx(), s);
    let num = usize::from(p.sig.0.max(1));
    let mut action = None;
    let e = &mut s.tracks.tempo_editor;
    ui.horizontal_wrapped(|ui| {
        for (t, track) in p.tracks.iter().enumerate() {
            if track.kind != TrackKind::Audio || track.regions.iter().all(|r| r.audio.is_none()) {
                continue;
            }
            let mut on = !e.multi.excluded.contains(&t);
            if ui.checkbox(&mut on, &track.name).changed() {
                if on {
                    e.multi.excluded.retain(|x| *x != t);
                } else {
                    e.multi.excluded.push(t);
                }
            }
        }
    });
    ui.horizontal(|ui| {
        if ui.button(tr("Analyse Selected Tracks")).clicked() {
            action = Some(Action::AnalyseTracks);
        }
        if e.multi.job.is_some() {
            ui.spinner();
            ui.label(tr("Analysing…"));
        } else if !e.multi.beats.beats.is_empty() {
            summary(ui, &e.multi.beats, None);
        }
    });
    let ready = e.multi.job.is_none() && e.multi.beats.beats.len() >= 2;
    beat_tools(ui, &mut e.multi.beats, ready);
    let secs = (e.multi.strength.len() as f64 / STRENGTH_RATE).max(1e-3);
    let peak = e.multi.strength.iter().copied().fold(1e-9f32, f32::max);
    let strength = &e.multi.strength;
    let picture = |x: f32| -> Option<(f32, f32)> {
        let v = strength.get((x * strength.len() as f32) as usize)?;
        let v = (v / peak).clamp(0.0, 1.0);
        Some((-v, v))
    };
    canvas(
        ui,
        &mut e.multi.beats,
        &mut e.drag,
        e.zoom,
        secs,
        num,
        &picture,
    );
    ui.add_space(6.0);
    ui.add_enabled_ui(ready, |ui| {
        if ui
            .button(tr("Adapt Project Tempo"))
            .on_hover_text(tr("Multitrack: the tempo of all the audio heard together"))
            .clicked()
        {
            action = Some(Action::AdaptProject);
        }
    });
    action
}

/// The picture with the beats over it (every bar's first beat lit) and the tempo curve.
fn canvas(
    ui: &mut Ui,
    beats: &mut Beats,
    drag: &mut Option<usize>,
    zoom: f32,
    secs: f64,
    num: usize,
    picture: &dyn Fn(f32) -> Option<(f32, f32)>,
) {
    const WAVE_H: f32 = 110.0;
    const CURVE_H: f32 = 40.0;
    let visible = ui.available_width().max(50.0);
    let width = if zoom > 0.0 {
        ((secs * f64::from(zoom)) as f32).clamp(visible, 100_000.0)
    } else {
        visible
    };
    egui::ScrollArea::horizontal()
        .id_salt("tempo_canvas")
        .show(ui, |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(vec2(width, WAVE_H + CURVE_H), Sense::click_and_drag());
            let x_of = |t: f64| rect.left() + (t / secs) as f32 * rect.width();
            let t_of = |x: f32| f64::from((x - rect.left()) / rect.width()) * secs;
            let hit = |beats: &Beats, x: f32| {
                beats
                    .scaled()
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (i, (x_of(*b) - x).abs()))
                    .filter(|(_, d)| *d <= GRAB)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i)
            };
            if resp.drag_started() {
                *drag = ui
                    .input(|i| i.pointer.press_origin())
                    .and_then(|pt| hit(beats, pt.x));
            }
            if let (Some(i), Some(pt), true) = (*drag, resp.interact_pointer_pos(), resp.dragged())
            {
                beats.move_to(i, t_of(pt.x));
            }
            if resp.drag_stopped() {
                *drag = None;
            }
            if let Some(pt) = resp.interact_pointer_pos() {
                let at = hit(beats, pt.x);
                if resp.double_clicked() {
                    if let Some(i) = at {
                        beats.set_downbeat(i, num);
                    }
                } else if resp.clicked() && at.is_none() {
                    beats.add(t_of(pt.x));
                } else if resp.secondary_clicked() {
                    if let Some(i) = at {
                        beats.remove(i);
                    }
                }
            }
            paint(ui, rect, WAVE_H, beats, secs, num, picture);
        });
}

fn paint(
    ui: &Ui,
    rect: Rect,
    wave_h: f32,
    beats: &Beats,
    secs: f64,
    num: usize,
    picture: &dyn Fn(f32) -> Option<(f32, f32)>,
) {
    let g = ui.painter_at(rect.intersect(ui.clip_rect()));
    g.rect_filled(rect, 4.0, Color32::from_rgb(0x22, 0x22, 0x26));
    let wave = Rect::from_min_size(rect.min, vec2(rect.width(), wave_h));
    let x_of = |t: f64| rect.left() + (t / secs) as f32 * rect.width();
    let mid = wave.center().y;
    let h = wave.height() * 0.45;
    let mut x = rect.left().max(ui.clip_rect().left()).floor();
    while x < rect.right().min(ui.clip_rect().right()) {
        if let Some((lo, hi)) = picture(((x - rect.left()) / rect.width()).max(0.0)) {
            g.line_segment(
                [pos2(x, mid - hi * h), pos2(x, mid - lo * h)],
                Stroke::new(1.0, Color32::from_rgb(0x6a, 0x9c, 0xe8)),
            );
        }
        x += 1.0;
    }
    for (k, b) in beats.scaled().iter().enumerate() {
        let x = x_of(*b);
        let counted = k.checked_sub(beats.downbeat);
        let bar = counted.is_some_and(|c| c % num == 0);
        let colour = if bar {
            Color32::from_rgb(0xff, 0xd0, 0x40)
        } else if counted.is_some() {
            Color32::from_white_alpha(70)
        } else {
            Color32::from_white_alpha(30)
        };
        g.line_segment(
            [pos2(x, wave.top()), pos2(x, wave.bottom())],
            Stroke::new(if bar { 1.5 } else { 1.0 }, colour),
        );
        if let Some(c) = counted.filter(|_| bar) {
            g.text(
                pos2(x + 3.0, wave.top() + 2.0),
                Align2::LEFT_TOP,
                format!("{}", c / num + 1),
                FontId::proportional(10.0),
                colour,
            );
        }
    }
    // The tempo curve, in a band under the waveform.
    let curve = beats.curve();
    let low = curve.iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let high = curve.iter().map(|x| x.1).fold(0.0, f64::max);
    if curve.is_empty() {
        return;
    }
    let (low, high) = (low - 5.0, high + 5.0);
    let y_of = |bpm: f64| {
        rect.bottom()
            - 4.0
            - ((bpm - low) / (high - low)) as f32 * (rect.bottom() - wave.bottom() - 8.0)
    };
    let green = Color32::from_rgb(0x6c, 0xd8, 0x7a);
    let mut points = Vec::with_capacity(curve.len() * 2);
    let ends = beats.edited();
    for (i, (at, bpm)) in curve.iter().enumerate() {
        let end = ends.get(i + 1).copied().unwrap_or(*at);
        points.push(pos2(x_of(*at), y_of(*bpm)));
        points.push(pos2(x_of(end), y_of(*bpm)));
    }
    g.add(egui::Shape::line(points, Stroke::new(1.5, green)));
    g.text(
        pos2(
            wave.left().max(ui.clip_rect().left()) + 4.0,
            wave.bottom() + 2.0,
        ),
        Align2::LEFT_TOP,
        format!("{:.0}–{:.0} BPM", low + 5.0, high - 5.0),
        FontId::proportional(9.5),
        green,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beats_are_added_moved_and_deleted_by_hand() {
        let mut b = Beats::new(vec![0.0, 0.5, 1.5, 2.0]);
        assert_eq!(b.add(1.0), Some(2));
        assert_eq!(b.add(1.02), None, "one is there");
        assert_eq!(b.add(f64::NAN), None);
        assert_eq!(b.beats, [0.0, 0.5, 1.0, 1.5, 2.0]);
        b.move_to(2, 9.0);
        assert!((b.beats[2] - 1.45).abs() < 1e-9, "stays before the next");
        b.remove(2);
        assert_eq!(b.beats, [0.0, 0.5, 1.5, 2.0]);
        // The fourth beat of the second bar of four is made a downbeat.
        b.set_downbeat(7, 4);
        assert_eq!(b.downbeat, 3);
        // Doubling becomes part of the list once a beat is edited.
        let mut b = Beats::new(vec![0.0, 1.0, 2.0]);
        b.scale = 2;
        b.remove(1);
        assert_eq!((b.scale, b.beats.clone()), (1, vec![0.0, 1.0, 1.5, 2.0]));
    }

    #[test]
    fn the_curve_shows_a_tempo_change() {
        let mut beats = vec![0.0];
        for k in 1..9 {
            beats.push(beats[k - 1] + if k <= 4 { 0.5 } else { 0.6 });
        }
        let curve = Beats::new(beats).curve();
        assert_eq!(curve.len(), 8);
        assert!((curve[0].1 - 120.0).abs() < 1e-6 && (curve[7].1 - 100.0).abs() < 1e-6);
    }

    #[test]
    fn the_tracks_chosen_are_heard_together() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        let mut s = UiState::new();
        for (name, times) in [("a.wav", 0.5), ("b.wav", 0.25)] {
            let wav = dir.path().join(name);
            let times: Vec<f64> = (1..20).map(|k| k as f64 * times).collect();
            crate::flex_edit::tests::write_clicks(&wav, &times, 10.0);
            crate::import::import_audio(&mut p, &wav, &ctx).unwrap();
        }
        let first = p.tracks.len() - 2;
        s.tracks.tempo_editor.multitrack = true;
        s.tracks.tempo_editor.multi.excluded = vec![first + 1];
        analyse_tracks(&p, &mut s);
        let began = std::time::Instant::now();
        while s.tracks.tempo_editor.multi.job.is_some() {
            poll_tracks(&ctx, &mut s);
            assert!(began.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let beats = &s.tracks.tempo_editor.multi.beats;
        let bpm = beats.tempo().unwrap_or(0.0);
        assert!((bpm - 120.0).abs() < 2.0, "only the first track: {bpm}");
        // Nothing chosen: said so.
        s.tracks.tempo_editor.multi.excluded = vec![first, first + 1];
        analyse_tracks(&p, &mut s);
        assert_eq!(
            s.status.as_deref(),
            Some("Smart Tempo: the project has no audio regions")
        );
    }

    #[test]
    fn clicking_the_editor_adds_a_beat() {
        let mut beats = Beats::new(vec![0.5, 1.0, 1.5]);
        let mut drag = None;
        let mut h = crate::ui_test::Harness::new(600.0, 200.0);
        let picture = |_: f32| None;
        let mut draw = |ui: &mut Ui| canvas(ui, &mut beats, &mut drag, 0.0, 3.0, 4, &picture);
        h.settle(&mut draw);
        h.click(pos2(450.0, 50.0), &mut draw);
        assert_eq!(beats.beats.len(), 4);
        assert!((beats.beats[3] - 2.25).abs() < 0.05, "{:?}", beats.beats);
    }
}
