//! Capstone (Mix > Capstone…): a song mastered so its loudness, frequency balance, peak level
//! and stereo width follow a reference track (Logic: the Mastering Assistant's idea of starting
//! from a sound you like). The work is `prowave_engine::capstone`, run on a background thread
//! with progress and Cancel.
//!
//! The window takes a target and a reference (audio files), the finish (limiter or not, the
//! ceiling, the file's depth), and shows what the match did: the loudness of the target, the
//! reference and the result, the true peak of the result, and the matching EQ it made (mid and
//! side). The result is written to a WAV file, or written and put on a new track.
//!
//! Not here yet: hearing the original and the result against each other at equal loudness,
//! and mastering the selected region or the whole project without a file first.

use crate::i18n::{tr, trf};
use crate::{egui_edge::ContextWaker, model::Project};
use egui::{pos2, vec2, Align2, Color32, RichText, Sense, Stroke};
use prowave_engine::capstone::{
    self as cap, lufs_reading as lufs, Ceiling, Config, Depth, Finish, Input, MatchError, Matched,
    Stereo,
};
use prowave_engine::AudioFile;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// The ceilings offered: the sample peak at the original's -0.016 dBFS, then true-peak ones.
const CEILINGS: [Option<f64>; 5] = [None, Some(-0.1), Some(-0.3), Some(-0.5), Some(-1.0)];
const DEPTHS: [Depth; 3] = [Depth::Pcm16, Depth::Pcm24, Depth::Float32];
/// The curve is drawn from 20 Hz to 20 kHz, from -18 to +18 dB.
const CURVE_DB: f64 = 18.0;

/// The finish and the file, as the window is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub limiter: bool,
    pub normalize: bool,
    /// Index into [`CEILINGS`].
    pub ceiling: usize,
    /// Index into [`DEPTHS`].
    pub depth: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            limiter: true,
            normalize: true,
            ceiling: 0,
            depth: 1,
        }
    }
}

impl Settings {
    fn finish(&self) -> Finish {
        Finish {
            limiter: self.limiter,
            normalize: self.normalize,
            ceiling: match CEILINGS[self.ceiling.min(CEILINGS.len() - 1)] {
                None => Ceiling::SamplePeak,
                Some(db) => Ceiling::TruePeak(db),
            },
        }
    }
}

/// Where a running job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Stage {
    Reading = 0,
    Matching = 1,
    Finishing = 2,
}

/// A match (or only its finish) running on its thread.
struct Job {
    progress: Arc<AtomicU32>,
    stage: Arc<AtomicU8>,
    cancel: Arc<AtomicBool>,
    rx: Receiver<Result<Outcome, String>>,
}

impl Job {
    fn fraction(&self) -> f32 {
        f32::from_bits(self.progress.load(Ordering::Relaxed))
    }

    fn stage(&self) -> Stage {
        match self.stage.load(Ordering::Relaxed) {
            0 => Stage::Reading,
            1 => Stage::Matching,
            _ => Stage::Finishing,
        }
    }
}

enum Outcome {
    /// A whole match.
    Matched(Box<Done>),
    /// A new finish of the match there is.
    Finished(Finished),
}

/// A finished result and what is measured on it.
struct Finished {
    result: Arc<Stereo>,
    lufs: Option<f64>,
    true_peak_db: f64,
}

/// A match that is done.
struct Done {
    matched: Arc<Matched>,
    target_lufs: Option<f64>,
    reference_lufs: Option<f64>,
    finished: Finished,
    /// The target file's name, for the result's.
    stem: String,
}

/// A file panel to open on the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Target,
    Reference,
    Save { add: bool },
}

/// A file being written, and whether it then goes on a new track.
struct Saving {
    path: PathBuf,
    rx: Receiver<Result<(), String>>,
    add: bool,
}

/// The window's state.
#[derive(Default)]
pub struct Capstone {
    pub open: bool,
    target: Option<PathBuf>,
    reference: Option<PathBuf>,
    settings: Settings,
    pick: Option<Pick>,
    job: Option<Job>,
    done: Option<Done>,
    /// The last failure, shown until the next match.
    error: Option<String>,
    saving: Option<Saving>,
    /// What the last save did.
    note: Option<String>,
}

impl Capstone {
    fn busy(&self) -> bool {
        self.job.is_some() || self.saving.is_some()
    }
}

/// Opens or closes the window (the menu entry).
pub fn toggle(s: &mut crate::UiState) {
    s.capstone.open = !s.capstone.open;
}

/// The words for what stopped a match.
fn error_words(e: &MatchError) -> String {
    match e {
        MatchError::TargetTooLong => tr("The target is longer than 15 minutes").into(),
        MatchError::TargetTooShort => tr("The target is too short").into(),
        MatchError::ReferenceTooLong => tr("The reference is longer than 15 minutes").into(),
        MatchError::ReferenceTooShort => tr("The reference is too short").into(),
        MatchError::TargetChannels => tr("The target has more than two channels").into(),
        MatchError::ReferenceChannels => tr("The reference has more than two channels").into(),
        MatchError::TargetEqualsReference => tr("The target and the reference are the same").into(),
        MatchError::Cancelled => "cancelled".into(),
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Reads `path`: its channels (one or two; more are refused with an empty error), at its rate,
/// at most a little over 15 minutes (a longer file is then refused by the checks).
fn read(path: &Path, progress: &mut dyn FnMut(f32) -> bool) -> Result<Input, String> {
    let file =
        AudioFile::open(path).map_err(|e| trf("Cannot read {}: {}", &[&file_name(path), &e]))?;
    if file.channels > 2 {
        return Err(String::new());
    }
    let max = Config::default().max_length + 1.0;
    let st = file
        .read_stereo_up_to(max, |p, _| progress(p))
        .map_err(|e| trf("Cannot read {}: {}", &[&file_name(path), &e]))?
        .ok_or_else(|| "cancelled".to_string())?;
    let mut l = Vec::with_capacity(st.len() / 2);
    let mut r = Vec::with_capacity(st.len() / 2);
    for [a, b] in st.as_chunks::<2>().0 {
        l.push(f64::from(*a));
        r.push(f64::from(*b));
    }
    drop(st);
    let channels = if file.channels == 1 {
        vec![l]
    } else {
        vec![l, r]
    };
    Ok(Input {
        channels,
        rate: file.sample_rate,
    })
}

fn measure(s: &Stereo, rate: u32) -> Option<f64> {
    lufs::integrated_lufs(&[&s.l, &s.r], rate)
}

/// Finishes `m` and measures the result.
fn finish_and_measure(
    m: &Matched,
    how: Finish,
    cfg: &Config,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<Finished, String> {
    let result =
        cap::finish(m, &how, cfg, &mut |x| progress(x * 0.8)).map_err(|e| error_words(&e))?;
    let rate = cfg.internal_sample_rate;
    let lufs_result = measure(&result, rate);
    let true_peak_db = lufs::db(lufs::true_peak(&[&result.l, &result.r]));
    if !progress(1.0) {
        return Err("cancelled".into());
    }
    Ok(Finished {
        result: Arc::new(result),
        lufs: lufs_result,
        true_peak_db,
    })
}

fn spawn_job(
    name: &str,
    run: impl FnOnce(&dyn Fn(f32) -> bool, &AtomicU8) -> Result<Outcome, String> + Send + 'static,
    stage: Stage,
) -> Result<Job, String> {
    let progress = Arc::new(AtomicU32::new(0));
    let stage = Arc::new(AtomicU8::new(stage as u8));
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = channel();
    let (p, st, c) = (progress.clone(), stage.clone(), cancel.clone());
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let set = |x: f32| {
                p.store(x.to_bits(), Ordering::Relaxed);
                !c.load(Ordering::Relaxed)
            };
            let _ = tx.send(run(&set, &st));
        })
        .map_err(|e| e.to_string())?;
    Ok(Job {
        progress,
        stage,
        cancel,
        rx,
    })
}

/// Starts matching `target` to `reference`.
fn start_match(c: &mut Capstone, target: PathBuf, reference: PathBuf) {
    let how = c.settings.finish();
    let stem = target
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let run = move |set: &dyn Fn(f32) -> bool, stage: &AtomicU8| -> Result<Outcome, String> {
        let cfg = Config::default();
        let words = |e: String, which: MatchError| {
            if e.is_empty() {
                error_words(&which)
            } else {
                e
            }
        };
        let t_in = read(&target, &mut |x| set(0.1 * x))
            .map_err(|e| words(e, MatchError::TargetChannels))?;
        let r_in = read(&reference, &mut |x| set(0.1 + 0.1 * x))
            .map_err(|e| words(e, MatchError::ReferenceChannels))?;
        stage.store(Stage::Matching as u8, Ordering::Relaxed);
        let (t, r, _) = cap::prepare(t_in, r_in, &cfg).map_err(|e| error_words(&e))?;
        if !set(0.25) {
            return Err("cancelled".into());
        }
        let rate = cfg.internal_sample_rate;
        let target_lufs = measure(&t, rate);
        let reference_lufs = measure(&r, rate);
        let matched = cap::match_to(&t, &r, &cfg, &mut |x| set(0.25 + 0.55 * x))
            .map_err(|e| error_words(&e))?;
        drop(r);
        stage.store(Stage::Finishing as u8, Ordering::Relaxed);
        let finished = finish_and_measure(&matched, how, &cfg, &mut |x| set(0.8 + 0.2 * x))?;
        Ok(Outcome::Matched(Box::new(Done {
            matched: Arc::new(matched),
            target_lufs,
            reference_lufs,
            finished,
            stem,
        })))
    };
    match spawn_job("prowave-capstone", run, Stage::Reading) {
        Ok(job) => {
            c.job = Some(job);
            c.error = None;
            c.note = None;
        }
        Err(e) => c.error = Some(e),
    }
}

/// Finishes the match there is again with the window's settings.
fn start_finish(c: &mut Capstone) {
    let Some(done) = c.done.as_ref() else {
        return;
    };
    let how = c.settings.finish();
    let matched = done.matched.clone();
    let run = move |set: &dyn Fn(f32) -> bool, _: &AtomicU8| {
        finish_and_measure(&matched, how, &Config::default(), &mut |x| set(x))
            .map(Outcome::Finished)
    };
    if let Ok(job) = spawn_job("prowave-capstone-finish", run, Stage::Finishing) {
        c.job = Some(job);
    }
}

/// Writes the result to `path` on a thread; `add`: then put it on a new track.
fn start_save(c: &mut Capstone, path: PathBuf, add: bool) {
    let Some(done) = c.done.as_ref() else {
        return;
    };
    let result = done.finished.result.clone();
    let depth = DEPTHS[c.settings.depth.min(DEPTHS.len() - 1)];
    let rate = Config::default().internal_sample_rate;
    let (tx, rx) = channel();
    let to = path.clone();
    let spawned = std::thread::Builder::new()
        .name("prowave-capstone-save".into())
        .spawn(move || {
            let _ = tx.send(cap::write_wav(&to, &result, rate, depth).map_err(|e| e.to_string()));
        });
    if spawned.is_ok() {
        c.saving = Some(Saving { path, rx, add });
    }
}

/// Takes in what the threads have finished, and opens the file panels asked for. Call once a
/// frame, with the project (a saved result may go on a new track).
pub fn frame(c: &mut Capstone, p: &mut Project, ctx: &egui::Context) {
    if let Some(job) = &c.job {
        match job.rx.try_recv() {
            Ok(Ok(Outcome::Matched(done))) => {
                c.done = Some(*done);
                c.job = None;
            }
            Ok(Ok(Outcome::Finished(f))) => {
                if let Some(done) = c.done.as_mut() {
                    done.finished = f;
                }
                c.job = None;
            }
            Ok(Err(e)) => {
                if e != "cancelled" {
                    c.error = Some(e);
                }
                c.job = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint(),
            Err(TryRecvError::Disconnected) => c.job = None,
        }
    }
    if let Some(saving) = &c.saving {
        match saving.rx.try_recv() {
            Ok(result) => {
                let (path, add) = (saving.path.clone(), saving.add);
                c.saving = None;
                c.note = Some(match result {
                    Err(e) => trf("Cannot write {}: {}", &[&file_name(&path), &e]),
                    Ok(()) if add => match crate::import::import_audio(p, &path, &ctx.waker()) {
                        Ok(()) => trf("Added {} as a new track", &[&file_name(&path)]),
                        Err(e) => trf("Cannot read {}: {}", &[&file_name(&path), &e]),
                    },
                    Ok(()) => trf("Saved {}", &[&file_name(&path)]),
                });
            }
            Err(TryRecvError::Empty) => ctx.request_repaint(),
            Err(TryRecvError::Disconnected) => c.saving = None,
        }
    }
    if !c.open {
        return;
    }
    show(ctx, c);
    // The panels block until closed, so they open after the window is drawn.
    match c.pick.take() {
        Some(Pick::Target) => {
            if let Some(f) = audio_dialog(tr("Choose the target")) {
                c.target = Some(f);
            }
        }
        Some(Pick::Reference) => {
            if let Some(f) = audio_dialog(tr("Choose the reference")) {
                c.reference = Some(f);
            }
        }
        Some(Pick::Save { add }) => {
            let stem = c
                .done
                .as_ref()
                .map(|d| format!("{} {}", d.stem, tr("Capstone")))
                .unwrap_or_default();
            let dialog = rfd::FileDialog::new()
                .add_filter("WAV", &["wav"])
                .set_file_name(format!("{}.wav", stem.trim()));
            if let Some(path) = dialog.save_file() {
                start_save(c, path.with_extension("wav"), add);
            }
        }
        None => {}
    }
}

fn audio_dialog(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(
            tr("Audio Files"),
            &["wav", "aif", "aiff", "flac", "mp3", "ogg", "m4a", "caf"],
        )
        .pick_file()
}

fn db_text(v: Option<f64>, unit: &str) -> String {
    match v {
        Some(v) if v.is_finite() => format!("{v:.1} {unit}"),
        _ => "–".to_string(),
    }
}

fn show(ctx: &egui::Context, c: &mut Capstone) {
    let mut open = true;
    egui::Window::new(tr("Capstone"))
        .open(&mut open)
        .default_width(520.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr(
                    "Masters a song so its loudness, frequency balance, peak level and stereo width follow a reference track.",
                ))
                .weak(),
            );
            ui.add_space(6.0);
            egui::Grid::new("capstone_files")
                .num_columns(3)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    file_row(ui, tr("Target"), c.target.as_deref(), !c.busy(), || {
                        c.pick = Some(Pick::Target);
                    });
                    file_row(
                        ui,
                        tr("Reference"),
                        c.reference.as_deref(),
                        !c.busy(),
                        || c.pick = Some(Pick::Reference),
                    );
                });
            ui.add_space(6.0);
            finish_section(ui, c);
            ui.add_space(6.0);
            let ready = c.target.is_some() && c.reference.is_some() && !c.busy();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(ready, egui::Button::new(tr("Match")))
                    .clicked()
                {
                    if let (Some(t), Some(r)) = (c.target.clone(), c.reference.clone()) {
                        start_match(c, t, r);
                    }
                }
                if let Some(job) = &c.job {
                    let words = match job.stage() {
                        Stage::Reading => tr("Reading"),
                        Stage::Matching => tr("Matching"),
                        Stage::Finishing => tr("Finishing"),
                    };
                    ui.add(
                        egui::ProgressBar::new(job.fraction())
                            .text(words)
                            .desired_width(240.0),
                    );
                    if ui.button(tr("Cancel")).clicked() {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                }
            });
            if let Some(e) = &c.error {
                ui.colored_label(Color32::from_rgb(0xd0, 0x50, 0x40), e);
            }
            if c.done.is_some() {
                ui.separator();
                results(ui, c);
            }
            if let Some(n) = &c.note {
                ui.label(n);
            }
        });
    if !open {
        c.open = false;
    }
}

fn file_row(
    ui: &mut egui::Ui,
    label: &str,
    file: Option<&Path>,
    enabled: bool,
    mut pick: impl FnMut(),
) {
    ui.label(RichText::new(label).strong());
    match file {
        Some(f) => ui.label(file_name(f)),
        None => ui.label(RichText::new(tr("None")).weak()),
    };
    if ui
        .add_enabled(enabled, egui::Button::new(tr("Choose…")))
        .clicked()
    {
        pick();
    }
    ui.end_row();
}

fn finish_section(ui: &mut egui::Ui, c: &mut Capstone) {
    let before = c.settings;
    ui.horizontal(|ui| {
        ui.checkbox(&mut c.settings.limiter, tr("Limiter"));
        ui.add_enabled_ui(!c.settings.limiter, |ui| {
            ui.checkbox(&mut c.settings.normalize, tr("Normalize"));
        });
    });
    ui.horizontal(|ui| {
        ui.label(tr("Peak ceiling"));
        let shown = match CEILINGS[c.settings.ceiling.min(CEILINGS.len() - 1)] {
            None => tr("Sample peak (-0.016 dBFS)").to_string(),
            Some(db) => format!("{db:.1} dBTP"),
        };
        egui::ComboBox::from_id_salt("capstone_ceiling")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (i, ceiling) in CEILINGS.iter().enumerate() {
                    let text = match ceiling {
                        None => tr("Sample peak (-0.016 dBFS)").to_string(),
                        Some(db) => format!("{db:.1} dBTP"),
                    };
                    ui.selectable_value(&mut c.settings.ceiling, i, text);
                }
            });
        ui.label(tr("File"));
        let depth = |d: usize| match DEPTHS[d.min(DEPTHS.len() - 1)] {
            Depth::Pcm16 => tr("16-bit"),
            Depth::Pcm24 => tr("24-bit"),
            Depth::Float32 => tr("32-bit float"),
        };
        egui::ComboBox::from_id_salt("capstone_depth")
            .selected_text(depth(c.settings.depth))
            .show_ui(ui, |ui| {
                for i in 0..DEPTHS.len() {
                    ui.selectable_value(&mut c.settings.depth, i, depth(i));
                }
            });
    });
    // A new finish of the match there is: no new match needed.
    let finish_changed = (before.limiter, before.normalize, before.ceiling)
        != (c.settings.limiter, c.settings.normalize, c.settings.ceiling);
    if finish_changed && c.done.is_some() && !c.busy() {
        start_finish(c);
    }
}

fn results(ui: &mut egui::Ui, c: &mut Capstone) {
    let Some(done) = c.done.as_ref() else {
        return;
    };
    egui::Grid::new("capstone_readings")
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            ui.label(tr("Target loudness"));
            ui.monospace(db_text(done.target_lufs, "LUFS"));
            ui.end_row();
            ui.label(tr("Reference loudness"));
            ui.monospace(db_text(done.reference_lufs, "LUFS"));
            ui.end_row();
            ui.label(tr("Result loudness"));
            ui.monospace(db_text(done.finished.lufs, "LUFS"));
            ui.end_row();
            ui.label(tr("Result true peak"));
            ui.monospace(db_text(Some(done.finished.true_peak_db), "dBTP"));
            ui.end_row();
        });
    ui.add_space(4.0);
    ui.label(RichText::new(tr("Matching EQ")).strong());
    curve(ui, &done.matched);
    let busy = c.busy();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!busy, egui::Button::new(tr("Save…")))
            .clicked()
        {
            c.pick = Some(Pick::Save { add: false });
        }
        if ui
            .add_enabled(!busy, egui::Button::new(tr("Add to Project…")))
            .clicked()
        {
            c.pick = Some(Pick::Save { add: true });
        }
    });
}

/// The EQ the match made, mid in one colour and side in another, on a log frequency axis.
fn curve(ui: &mut egui::Ui, m: &Matched) {
    let (resp, painter) =
        ui.allocate_painter(vec2(ui.available_width().max(200.0), 120.0), Sense::hover());
    let r = resp.rect;
    let visuals = ui.visuals();
    painter.rect_filled(r, 3.0, visuals.extreme_bg_color);
    let zero = r.center().y;
    painter.line_segment(
        [pos2(r.left(), zero), pos2(r.right(), zero)],
        Stroke::new(1.0, visuals.weak_text_color()),
    );
    let rate = f64::from(Config::default().internal_sample_rate);
    let n = Config::default().fft_size as f64;
    let x_of = |hz: f64| {
        let t = (hz.ln() - 20f64.ln()) / (20_000f64.ln() - 20f64.ln());
        r.left() + (t.clamp(0.0, 1.0) as f32) * r.width()
    };
    let y_of = |db: f64| {
        zero - (db.clamp(-CURVE_DB, CURVE_DB) / CURVE_DB) as f32 * (r.height() / 2.0 - 4.0)
    };
    for (eq, colour) in [
        (&m.mid, Color32::from_rgb(0x4f, 0xa3, 0xff)),
        (&m.side, Color32::from_rgb(0xff, 0xa0, 0x40)),
    ] {
        let points: Vec<_> = eq
            .smoothed
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(|(i, g)| {
                let hz = i as f64 * rate / n;
                (20.0..=20_000.0)
                    .contains(&hz)
                    .then(|| pos2(x_of(hz), y_of(20.0 * g.max(1e-9).log10())))
            })
            .collect();
        if points.len() > 1 {
            painter.add(egui::Shape::line(points, Stroke::new(1.5, colour)));
        }
    }
    painter.text(
        pos2(r.left() + 4.0, r.top() + 2.0),
        Align2::LEFT_TOP,
        format!("+{CURVE_DB:.0} dB"),
        egui::FontId::monospace(10.0),
        visuals.weak_text_color(),
    );
    painter.text(
        pos2(r.right() - 4.0, r.top() + 2.0),
        Align2::RIGHT_TOP,
        format!("{}  {}", tr("Mid"), tr("Side")),
        egui::FontId::proportional(11.0),
        visuals.weak_text_color(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ceilings_and_depths_are_what_the_engine_takes() {
        let mut s = Settings::default();
        assert_eq!(s.finish().ceiling, Ceiling::SamplePeak);
        s.ceiling = 3;
        assert_eq!(s.finish().ceiling, Ceiling::TruePeak(-0.5));
        // An index past the end is the last one, not a panic.
        s.ceiling = 99;
        assert_eq!(s.finish().ceiling, Ceiling::TruePeak(-1.0));
    }

    #[test]
    fn readings_without_a_value_show_a_dash() {
        assert_eq!(db_text(None, "LUFS"), "–");
        assert_eq!(db_text(Some(f64::NEG_INFINITY), "LUFS"), "–");
        assert_eq!(db_text(Some(-9.04), "LUFS"), "-9.0 LUFS");
    }

    #[test]
    fn a_job_reports_progress_and_cancels() {
        let job = spawn_job(
            "capstone-test",
            |set, _| {
                set(0.5);
                Err("cancelled".to_string())
            },
            Stage::Reading,
        )
        .unwrap();
        assert!(job.rx.recv().is_ok());
        assert_eq!(job.fraction(), 0.5);
        job.cancel.store(true, Ordering::Relaxed);
    }

    /// Noise of `seconds` at 44.1 kHz whose level is `gain`, brighter when `bright`.
    fn noise(seconds: usize, gain: f64, bright: bool) -> Stereo {
        let mut x = 12345u64;
        let mut lp = 0.0;
        let mut out = Vec::with_capacity(seconds * 44_100);
        for _ in 0..seconds * 44_100 {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let white = ((x >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0;
            lp += 0.2 * (white - lp);
            out.push(gain * if bright { white } else { lp * 2.0 });
        }
        Stereo {
            l: out.clone(),
            r: out,
        }
    }

    #[test]
    fn a_match_runs_to_the_end_and_can_be_saved_onto_a_track() {
        let dir = tempfile::tempdir().unwrap();
        let (target, reference) = (dir.path().join("t.wav"), dir.path().join("r.wav"));
        cap::write_wav(&target, &noise(10, 0.05, false), 44_100, Depth::Float32).unwrap();
        cap::write_wav(&reference, &noise(10, 0.3, true), 44_100, Depth::Float32).unwrap();
        let ctx = egui::Context::default();
        let mut p = Project::demo();
        let tracks = p.tracks.len();
        let mut c = Capstone::default();
        start_match(&mut c, target, reference);
        let begun = std::time::Instant::now();
        while c.done.is_none() && c.error.is_none() {
            assert!(begun.elapsed().as_secs() < 120, "the match did not end");
            frame(&mut c, &mut p, &ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(c.error, None);
        let done = c.done.as_ref().unwrap();
        // The quiet, dull target is brought up to the loud, bright reference.
        let (before, after, goal) = (
            done.target_lufs.unwrap(),
            done.finished.lufs.unwrap(),
            done.reference_lufs.unwrap(),
        );
        assert!(after > before + 6.0, "{before} -> {after}");
        // It lands much nearer the reference than it started (the limiter and the matching
        // EQ keep it from being exact on noise).
        assert!(
            (after - goal).abs() < (before - goal).abs() / 2.0,
            "{after} vs {goal}"
        );
        assert!(done.finished.true_peak_db < 0.5);
        // The window draws with the result in it (the readings and the curve).
        c.open = true;
        let mut h = crate::ui_test::Harness::new(900.0, 700.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut c));
        }
        c.open = false;
        // Saving it onto a track writes the file and adds the track.
        let out = dir.path().join("out.wav");
        start_save(&mut c, out.clone(), true);
        while c.saving.is_some() {
            frame(&mut c, &mut p, &ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(out.exists(), "{:?}", c.note);
        assert_eq!(p.tracks.len(), tracks + 1);
    }

    #[test]
    fn a_target_that_is_too_short_is_refused_in_words() {
        let dir = tempfile::tempdir().unwrap();
        let (target, reference) = (dir.path().join("t.wav"), dir.path().join("r.wav"));
        let mut blip = noise(1, 0.1, true);
        blip.l.truncate(1000);
        blip.r.truncate(1000);
        cap::write_wav(&target, &blip, 44_100, Depth::Pcm16).unwrap();
        cap::write_wav(&reference, &noise(10, 0.3, true), 44_100, Depth::Pcm16).unwrap();
        let ctx = egui::Context::default();
        let mut p = Project::demo();
        let mut c = Capstone::default();
        start_match(&mut c, target, reference);
        while c.job.is_some() {
            frame(&mut c, &mut p, &ctx);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(c.error.as_deref(), Some("The target is too short"));
        assert!(c.done.is_none());
    }
}
