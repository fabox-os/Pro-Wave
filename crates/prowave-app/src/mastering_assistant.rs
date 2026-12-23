//! Mix > Create Mastering Track and Mastering (Logic Pro: the mastering track and the Mastering
//! Assistant on the Stereo Out). The assistant renders the mix offline on a worker thread,
//! measures it and suggests a Channel EQ, a Compressor and a Limiter that reach a loudness
//! target (see `prowave_engine::mastering` for the rules).
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::{Insert, Project};
use crate::UiState;
use prowave_engine::mastering::{master, MasterSettings, Mastered, Measure, DEFAULT_TARGET_LUFS};
use prowave_engine::{FxKind, MAX_INSERTS};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    window: Some(WindowId::Mastering),
    ..Feature::NONE
};

const LABELS: &[&str] = &["Create Mastering Track", "Mastering"];

/// The effects the assistant owns on the Stereo Out, in the order they play.
/// The gains of the Channel EQ's shelves.
const LOW_GAIN: usize = prowave_fx::channel_eq::index(1, prowave_fx::channel_eq::GAIN);
const HIGH_GAIN: usize = prowave_fx::channel_eq::index(6, prowave_fx::channel_eq::GAIN);
const MASTERING: [FxKind; 3] = [FxKind::ChannelEq, FxKind::Compressor, FxKind::Limiter];
/// The rate the mix is rendered at for analysis.
const RATE: u32 = 48_000;
/// The master fader while the mix is rendered, so that a hot mix is not clipped on the way.
const HEADROOM: f32 = 0.25;

/// The Mastering window.
pub struct Mastering {
    pub open: bool,
    /// Target loudness in LUFS.
    target: f32,
    /// How much of the EQ's suggestion is taken, 0 to 1.
    eq_amount: f32,
    job: Option<Job>,
    result: Option<Result<Mastered, String>>,
}

impl Default for Mastering {
    fn default() -> Self {
        Self {
            open: false,
            target: DEFAULT_TARGET_LUFS,
            eq_amount: 1.0,
            job: None,
            result: None,
        }
    }
}

struct Job {
    handle: JoinHandle<Result<Option<Mastered>, String>>,
    cancel: Arc<AtomicBool>,
    rendered: Arc<AtomicU64>,
    /// Progress of the analysis after the render, in thousandths.
    analyzed: Arc<AtomicU32>,
    frames: u64,
}

impl Job {
    fn progress(&self) -> f32 {
        let render = self.rendered.load(Ordering::Relaxed) as f64 / self.frames.max(1) as f64;
        let analyze = f64::from(self.analyzed.load(Ordering::Relaxed)) / 1000.0;
        (0.5 * render.min(1.0) + 0.5 * analyze) as f32
    }
}

impl Drop for Job {
    /// A job let go of (the window closed) stops at its next step.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

fn has_chain(p: &Project) -> bool {
    MASTERING
        .iter()
        .all(|kind| p.master_inserts.iter().any(|i| i.kind == *kind))
}

fn enabled(label: &str, p: &Project, _s: &UiState) -> bool {
    label != "Create Mastering Track" || !(p.show_master_track && has_chain(p))
}

fn apply(label: &str, p: &mut Project, s: &mut UiState) {
    match label {
        "Create Mastering Track" => create_track(p),
        _ => s.mastering.open = true,
    }
}

/// Shows the mastering (Stereo Out) track and gives it the effects it lacks, set so that they
/// change nothing yet.
fn create_track(p: &mut Project) {
    p.show_master_track = true;
    for kind in MASTERING {
        if p.master_inserts.len() < MAX_INSERTS && !p.master_inserts.iter().any(|i| i.kind == kind)
        {
            let mut insert = Insert::new(kind);
            match kind {
                FxKind::Compressor => insert.params[0] = 0.0,
                FxKind::Limiter => {
                    insert.params[0] = 0.0;
                    insert.params[1] = prowave_engine::mastering::CEILING_DB;
                }
                _ => {}
            }
            p.master_inserts.push(insert);
        }
    }
    p.song_rev += 1;
}

/// The Stereo Out's effects other than the ones the assistant owns.
fn other_inserts(p: &Project) -> Vec<Insert> {
    p.master_inserts
        .iter()
        .filter(|i| !MASTERING.contains(&i.kind))
        .take(MAX_INSERTS - MASTERING.len())
        .cloned()
        .collect()
}

/// Puts the suggestion on the Stereo Out: its EQ, Compressor, Limiter and fader.
fn put_on_master(p: &mut Project, settings: &MasterSettings) {
    let mut inserts = other_inserts(p);
    inserts.extend(settings.effects().into_iter().map(|(kind, params)| {
        let mut insert = Insert::new(kind);
        insert.params = params;
        insert
    }));
    p.master_inserts = inserts;
    p.master_vol = settings.fader;
    p.song_rev += 1;
}

fn start(p: &Project, m: &Mastering) -> Result<Job, String> {
    let (from, to) = crate::bounce::song_span(p);
    if to <= from {
        return Err(tr("Nothing to master: the song is empty").to_string());
    }
    let mut copy = p.clone();
    copy.master_inserts = other_inserts(p);
    copy.master_vol = HEADROOM;
    let tempo = copy.tempo_map();
    let seconds = tempo.seconds_at(to) - tempo.seconds_at(from);
    let frames = (seconds * f64::from(RATE)).max(0.0) as u64;
    let cancel = Arc::new(AtomicBool::new(false));
    let rendered = Arc::new(AtomicU64::new(0));
    let analyzed = Arc::new(AtomicU32::new(0));
    let (target, amount) = (m.target, m.eq_amount);
    let handle = {
        let (cancel, rendered, analyzed) = (cancel.clone(), rendered.clone(), analyzed.clone());
        std::thread::Builder::new()
            .name("prowave-mastering".into())
            .spawn(move || {
                let mix = crate::bounce::offline_mix(copy, from, to, RATE, &rendered, &cancel)?;
                let Some(mut mix) = mix else {
                    return Ok(None);
                };
                mix.iter_mut().for_each(|x| *x /= HEADROOM);
                let done = master(&mix, RATE, target, amount, |done| {
                    analyzed.store((done * 1000.0) as u32, Ordering::Relaxed);
                    !cancel.load(Ordering::Acquire)
                });
                if done.is_none() && !cancel.load(Ordering::Acquire) {
                    return Err(tr("Nothing to master: the mix is silent").to_string());
                }
                Ok(done)
            })
            .map_err(|e| e.to_string())?
    };
    Ok(Job {
        handle,
        cancel,
        rendered,
        analyzed,
        frames,
    })
}

/// Takes the result of a job that has ended.
fn collect(m: &mut Mastering) {
    if !m.job.as_ref().is_some_and(|j| j.handle.is_finished()) {
        return;
    }
    let Some(mut job) = m.job.take() else { return };
    let handle = std::mem::replace(&mut job.handle, std::thread::spawn(|| Ok(None)));
    match handle.join() {
        Ok(Ok(Some(done))) => m.result = Some(Ok(done)),
        Ok(Ok(None)) => {}
        Ok(Err(e)) => m.result = Some(Err(e)),
        Err(_) => m.result = Some(Err(tr("the analysis stopped unexpectedly").to_string())),
    }
}

fn lufs(m: &Measure) -> String {
    m.lufs
        .map_or_else(|| "—".into(), |v| format!("{v:.1} LUFS"))
}

fn report(ui: &mut egui::Ui, done: &Mastered) {
    egui::Grid::new("mastering_report")
        .num_columns(3)
        .spacing([18.0, 3.0])
        .show(ui, |ui| {
            let (a, b) = (&done.before, &done.after);
            ui.label("");
            ui.strong(tr("Before"));
            ui.strong(tr("After"));
            ui.end_row();
            let db = |v: f32| format!("{v:+.1} dB");
            for (name, before, after) in [
                (tr("Loudness"), lufs(a), lufs(b)),
                (tr("True peak"), db(a.true_peak_db), db(b.true_peak_db)),
                (tr("Low end"), db(a.low_db), db(b.low_db)),
                (tr("High end"), db(a.high_db), db(b.high_db)),
            ] {
                ui.label(name);
                ui.monospace(before);
                ui.monospace(after);
                ui.end_row();
            }
        });
    let s = &done.settings;
    ui.label(trf(
        "EQ: low {} dB, high {} dB. Compressor: {} dB, {}:1. Limiter: +{} dB.",
        &[
            &format!("{:+.1}", s.eq[LOW_GAIN]),
            &format!("{:+.1}", s.eq[HIGH_GAIN]),
            &format!("{:.1}", s.comp[0]),
            &format!("{:.0}", s.comp[1]),
            &format!("{:.1}", s.limiter[0]),
        ],
    ));
}

fn window(ui: &mut egui::Ui, p: &mut Project, m: &mut Mastering) {
    ui.add(
        egui::Slider::new(&mut m.target, -20.0..=-8.0)
            .step_by(0.5)
            .suffix(" LUFS")
            .text(tr("Target loudness")),
    );
    let mut percent = m.eq_amount * 100.0;
    ui.add(
        egui::Slider::new(&mut percent, 0.0..=100.0)
            .step_by(5.0)
            .suffix(" %")
            .text(tr("Auto EQ")),
    );
    m.eq_amount = percent / 100.0;
    if let Some(job) = &m.job {
        ui.add(egui::ProgressBar::new(job.progress()).show_percentage());
        if ui.button(tr("Cancel")).clicked() {
            m.job = None;
        }
        ui.ctx().request_repaint();
    } else if ui.button(tr("Analyze")).clicked() {
        match start(p, m) {
            Ok(job) => m.job = Some(job),
            Err(e) => m.result = Some(Err(e)),
        }
    }
    match &m.result {
        Some(Ok(done)) => {
            ui.separator();
            report(ui, done);
            ui.label(tr(
                "Apply replaces the Channel EQ, Compressor and Limiter of the Stereo Out and sets its fader.",
            ));
            if ui.button(tr("Apply")).clicked() {
                put_on_master(p, &done.settings);
            }
        }
        Some(Err(e)) => {
            ui.colored_label(egui::Color32::LIGHT_RED, e);
        }
        None => {}
    }
    if has_chain(p) {
        let owned = |i: &&mut Insert| MASTERING.contains(&i.kind);
        let mut bypass = p
            .master_inserts
            .iter()
            .filter(|i| MASTERING.contains(&i.kind))
            .all(|i| i.bypass);
        if ui.checkbox(&mut bypass, tr("Bypass mastering")).changed() {
            for insert in p.master_inserts.iter_mut().filter(owned) {
                insert.bypass = bypass;
            }
            p.song_rev += 1;
        }
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let m = &mut s.mastering;
    if !m.open {
        return;
    }
    collect(m);
    let mut open = true;
    egui::Window::new(tr("Mastering"))
        .id(egui::Id::unique("mastering_window"))
        .open(&mut open)
        .resizable(false)
        .default_width(420.0)
        .default_pos([440.0, 110.0])
        .show(ctx, |ui| window(ui, p, m));
    if !open {
        m.open = false;
        m.job = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn create_mastering_track_shows_the_master_with_a_neutral_chain_once() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        assert!(enabled("Create Mastering Track", &p, &s));
        apply("Create Mastering Track", &mut p, &mut s);
        assert!(p.show_master_track && has_chain(&p));
        assert_eq!(p.master_inserts.len(), 3);
        assert_eq!(p.master_inserts[2].params[0], 0.0, "no limiter gain yet");
        assert!(!enabled("Create Mastering Track", &p, &s));
    }

    #[test]
    fn the_assistant_analyzes_the_song_and_apply_puts_it_on_the_stereo_out() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        p.master_inserts = vec![Insert::new(FxKind::Delay), Insert::new(FxKind::Limiter)];
        apply("Mastering", &mut p, &mut s);
        let m = &mut s.mastering;
        assert!(m.open);
        p.cycle = true;
        p.cycle_start = 0.0;
        p.cycle_end = 8.0;
        m.job = Some(start(&p, m).unwrap());
        let until = Instant::now() + Duration::from_secs(120);
        while m.job.is_some() && Instant::now() < until {
            collect(m);
            std::thread::sleep(Duration::from_millis(20));
        }
        let done = m.result.clone().unwrap().unwrap();
        let after = done.after.lufs.unwrap();
        assert!((after - DEFAULT_TARGET_LUFS).abs() < 1.5, "{after}");
        put_on_master(&mut p, &done.settings);
        let kinds: Vec<FxKind> = p.master_inserts.iter().map(|i| i.kind).collect();
        assert_eq!(
            kinds,
            [
                FxKind::Delay,
                FxKind::ChannelEq,
                FxKind::Compressor,
                FxKind::Limiter
            ]
        );
        assert_eq!(p.master_vol, done.settings.fader);
    }

    #[test]
    fn an_empty_song_is_not_mastered() {
        let p = Project::empty();
        let m = Mastering::default();
        assert!(start(&p, &m).is_err());
    }

    #[test]
    fn the_window_draws_with_and_without_a_result() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        create_track(&mut p);
        s.mastering.open = true;
        let mut h = crate::ui_test::Harness::new(800.0, 600.0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        let measure = prowave_engine::mastering::measure(&vec![0.1; 96_000], RATE);
        let settings = MasterSettings {
            eq: FxKind::ChannelEq.defaults(),
            comp: FxKind::Compressor.defaults(),
            limiter: FxKind::Limiter.defaults(),
            fader: 1.0,
        };
        s.mastering.result = Some(Ok(Mastered {
            settings,
            before: measure,
            after: measure,
        }));
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.mastering.open);
    }
}
