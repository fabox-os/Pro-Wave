//! Mix > Create Mastering Track and Mastering (Logic Pro: the mastering track and the Mastering
//! Assistant on the Stereo Out). The assistant renders the mix offline on a worker thread,
//! measures it and suggests a Channel EQ, a Compressor and a Limiter that reach a loudness
//! target (see `prowave_engine::mastering` for the rules).
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::model::Insert;
pub use crate::model::Project;
use crate::ViewState;
use prowave_engine::mastering::{master, MasterSettings, Mastered, Measure, DEFAULT_TARGET_LUFS};
use prowave_engine::FxKind;
use prowave_engine::MAX_INSERTS;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled,
    apply,
    window: Some(WindowId::Mastering),
    ..Feature::NONE
};

const LABELS: &[&str] = &["Create Mastering Track", "Mastering"];
pub const MASTERING: [FxKind; 3] = [FxKind::ChannelEq, FxKind::Compressor, FxKind::Limiter];

/// The Mastering window.
pub struct Mastering {
    pub open: bool,
    /// Target loudness in LUFS.
    pub target: f32,
    /// How much of the EQ's suggestion is taken, 0 to 1.
    pub eq_amount: f32,
    pub job: Option<Job>,
    pub result: Option<Result<Mastered, String>>,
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

pub struct Job {
    pub handle: JoinHandle<Result<Option<Mastered>, String>>,
    pub cancel: Arc<AtomicBool>,
    pub rendered: Arc<AtomicU64>,
    /// Progress of the analysis after the render, in thousandths.
    pub analyzed: Arc<AtomicU32>,
    pub frames: u64,
}

impl Job {
    pub fn progress(&self) -> f32 {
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

pub fn has_chain(p: &Project) -> bool {
    MASTERING
        .iter()
        .all(|kind| p.master_inserts.iter().any(|i| i.kind == *kind))
}

pub fn enabled(label: &str, p: &Project, _s: &ViewState) -> bool {
    label != "Create Mastering Track" || !(p.show_master_track && has_chain(p))
}

pub fn apply(label: &str, p: &mut Project, s: &mut ViewState) {
    match label {
        "Create Mastering Track" => create_track(p),
        _ => s.mastering.open = true,
    }
}

/// Shows the mastering (Stereo Out) track and gives it the effects it lacks, set so that they
/// change nothing yet.
pub fn create_track(p: &mut Project) {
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

/// The gains of the Channel EQ's shelves.
const LOW_GAIN: usize = prowave_fx::channel_eq::index(1, prowave_fx::channel_eq::GAIN);
const HIGH_GAIN: usize = prowave_fx::channel_eq::index(6, prowave_fx::channel_eq::GAIN);
/// The rate the mix is rendered at for analysis.
pub const RATE: u32 = 48_000;
/// The master fader while the mix is rendered, so that a hot mix is not clipped on the way.
const HEADROOM: f32 = 0.25;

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
pub fn put_on_master(p: &mut Project, settings: &MasterSettings) {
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

/// Renders the song on a thread and analyses it.
pub fn start(p: &Project, m: &Mastering) -> Result<Job, String> {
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
pub fn collect(m: &mut Mastering) {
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

/// The Analyze button.
pub fn analyze(p: &Project, m: &mut Mastering) {
    match start(p, m) {
        Ok(job) => m.job = Some(job),
        Err(e) => m.result = Some(Err(e)),
    }
}

/// The window closed: an analysis under way is stopped.
pub fn close(m: &mut Mastering) {
    m.open = false;
    m.job = None;
}

/// The figures before and after, by name.
pub fn report_rows(done: &Mastered) -> [(&'static str, String, String); 4] {
    let (a, b) = (&done.before, &done.after);
    let db = |v: f32| format!("{v:+.1} dB");
    [
        (tr("Loudness"), lufs(a), lufs(b)),
        (tr("True peak"), db(a.true_peak_db), db(b.true_peak_db)),
        (tr("Low end"), db(a.low_db), db(b.low_db)),
        (tr("High end"), db(a.high_db), db(b.high_db)),
    ]
}

/// What the suggestion does, in a sentence.
pub fn summary(s: &MasterSettings) -> String {
    trf(
        "EQ: low {} dB, high {} dB. Compressor: {} dB, {}:1. Limiter: +{} dB.",
        &[
            &format!("{:+.1}", s.eq[LOW_GAIN]),
            &format!("{:+.1}", s.eq[HIGH_GAIN]),
            &format!("{:.1}", s.comp[0]),
            &format!("{:.0}", s.comp[1]),
            &format!("{:.1}", s.limiter[0]),
        ],
    )
}

/// Whether all of the assistant's effects are bypassed.
pub fn bypassed(p: &Project) -> bool {
    p.master_inserts
        .iter()
        .filter(|i| MASTERING.contains(&i.kind))
        .all(|i| i.bypass)
}

/// Bypass mastering.
pub fn set_bypass(p: &mut Project, bypass: bool) {
    let owned = |i: &&mut Insert| MASTERING.contains(&i.kind);
    for insert in p.master_inserts.iter_mut().filter(owned) {
        insert.bypass = bypass;
    }
    p.song_rev += 1;
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
