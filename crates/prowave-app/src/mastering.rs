//! Non-destructive mastering assistant: a bounded copy of the real project is rendered twice.
//! The recommendation is deliberately conservative; measured preview is not a guarantee of
//! whole-song loudness or peak when only the beginning or cycle range was analysed.
use crate::{
    bounce, file_commands, hosted_plugins,
    i18n::tr,
    model::{Insert, Project},
};
use prowave_engine::{
    sample_file::SampleData,
    tidegauge::{Reading, Tidegauge},
    Engine, FxKind, MAX_INSERTS,
};
use prowave_project::ProjectDoc;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const RATE: u32 = bounce::OFFLINE_RATE;
const MAX_SECONDS: f64 = 30.0;
/// Full analysis of a conventional song is useful, but never allocate unbounded audio.
/// Ten minutes is at most 230.4 MB of interleaved stereo before Vec capacity rounding.
/// Discard the first render after extracting its short audition and recommendations.
const FULL_SECONDS: f64 = 600.0;
const TIME_LIMIT: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Scope {
    #[default]
    Excerpt,
    Full,
}
impl Scope {
    fn label(self) -> &'static str {
        match self {
            Self::Excerpt => tr("Excerpt (up to 30 seconds or cycle)"),
            Self::Full => tr("Full arrangement (up to 10 minutes)"),
        }
    }
}

const SLOTS: usize = 4;
const TARGET: f32 = -14.0;
const ACCENT: egui::Color32 = egui::Color32::from_rgb(0xf5, 0xb0, 0x42);
const ORIGINAL: egui::Color32 = egui::Color32::from_rgb(0x88, 0xa5, 0xbe);
const WARNING: egui::Color32 = egui::Color32::from_rgb(0xef, 0x71, 0x60);

#[derive(Default)]
pub struct Assistant {
    pub open: bool,
    scope: Scope,
    job: Option<Job>,
    report: Option<Report>,
    message: Option<String>,
    audition: bool,
}
struct Job {
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU64>,
    total: u64,
    started: Instant,
    task: Option<JoinHandle<Result<Report, String>>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
struct Report {
    original: ProjectDoc,
    scope: Scope,
    before: Reading,
    after: Reading,
    plan: [Insert; SLOTS],
    a: SampleData,
    b: SampleData,
    seconds: f64,
    start: f64,
}

fn span(p: &Project, scope: Scope) -> Result<(f64, u64), &'static str> {
    let end = p
        .tracks
        .iter()
        .flat_map(|t| &t.regions)
        .map(|r| p.region_end_beats(r))
        .fold(0.0, f64::max);
    let start = if scope == Scope::Excerpt && p.cycle {
        p.cycle_start.max(0.0)
    } else {
        0.0
    };
    let end = if scope == Scope::Excerpt && p.cycle {
        end.min(p.cycle_end)
    } else {
        end
    };
    let frames = bounce::frames_between(p, start, end, RATE);
    if frames < u64::from(RATE) / 2 {
        return Err("The mix needs at least half a second of material.");
    }
    let full_cap = (FULL_SECONDS * f64::from(RATE)) as u64;
    match scope {
        Scope::Full if frames > full_cap => Err(tr(
            "Full analysis is limited to 10 minutes. Choose an excerpt instead.",
        )),
        Scope::Full => Ok((start, frames)),
        Scope::Excerpt => Ok((start, frames.min((MAX_SECONDS * f64::from(RATE)) as u64))),
    }
}

fn measure(samples: &[f32], cancel: &AtomicBool) -> Result<Reading, String> {
    let mut meter = Tidegauge::new(RATE);
    for chunk in samples.chunks(8192) {
        if cancel.load(Ordering::Acquire) {
            return Err("Analysis cancelled.".into());
        }
        for f in chunk.as_chunks::<2>().0 {
            meter.push(f[0], f[1]);
        }
    }
    Ok(meter.reading())
}

fn recommend(
    samples: &[f32],
    r: Reading,
    master_vol: f32,
    cancel: &AtomicBool,
) -> Result<[Insert; SLOTS], String> {
    let loudness = r
        .integrated
        .filter(|v| v.is_finite())
        .ok_or("No measurable loudness in the selected mix.")?;
    // Two one-pole crossovers estimate low, mid and high energy. These are small, bounded
    // tonal corrections, not a claim that every programme should have a flat spectrum.
    let mut low = [0f64; 2];
    let mut upper = [0f64; 2];
    let coeff = |hz: f64| 1.0 - (-std::f64::consts::TAU * hz / f64::from(RATE)).exp();
    let (a, b) = (coeff(160.0), coeff(3000.0));
    let mut energy = [0.0f64; 3];
    for (i, frame) in samples.as_chunks::<2>().0.iter().enumerate() {
        if i.is_multiple_of(4096) && cancel.load(Ordering::Acquire) {
            return Err("Analysis cancelled.".into());
        }
        for c in 0..2 {
            let x = f64::from(frame[c]);
            low[c] += a * (x - low[c]);
            upper[c] += b * (x - upper[c]);
            energy[0] += low[c].powi(2);
            energy[1] += (upper[c] - low[c]).powi(2);
            energy[2] += (x - upper[c]).powi(2);
        }
    }
    let balance = |i: usize, target: f64| {
        let relative = 10.0 * ((energy[i] + 1e-12) / (energy[1] + 1e-12)).log10();
        ((target - relative) * 0.12).clamp(-2.0, 2.0) as f32
    };
    let mut eq = Insert::new(FxKind::ChannelEq);
    eq.params[0] = balance(0, -2.0);
    eq.params[4] = balance(2, -6.0);
    let fader_db = 20.0 * master_vol.max(0.001).log10();
    let mut comp = Insert::new(FxKind::Compressor);
    comp.params[0] = (r.true_peak - fader_db - 5.0).clamp(-48.0, -3.0);
    comp.params[1] = 1.5;
    comp.params[2] = 25.0;
    comp.params[3] = 150.0;
    let mut gain = Insert::new(FxKind::Gain);
    gain.params[0] = (TARGET - loudness).clamp(-18.0, 12.0);
    let mut limiter = Insert::new(FxKind::Limiter);
    // This is the native sample-peak limiter; actual oversampled true peak is measured in
    // the second render. Leave margin and report its real result rather than promising dBTP.
    limiter.params[1] = (-2.0 - fader_db.max(0.0)).clamp(-12.0, -2.0);
    Ok([eq, comp, gain, limiter])
}

fn audition(samples: &[f32]) -> SampleData {
    SampleData::new(
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .take((prowave_engine::MAX_PREVIEW_SECONDS * RATE as f32) as usize)
            .copied()
            .collect(),
        RATE,
    )
}

fn analyse(
    mut copy: Project,
    plugins: hosted_plugins::OfflinePlugins,
    original: ProjectDoc,
    selection: (Scope, f64, u64),
    progress: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<Report, String> {
    let (scope, start, frames) = selection;
    copy.cycle = false;
    copy.metronome = false;
    copy.counting_in = false;
    copy.recording = false;
    copy.playing = false;
    copy.spotlight = None;
    copy.position_beats = start;
    let render = |project: Project, offset: u64| {
        plugins
            .with(|| {
                bounce::render_with_offset(
                    project,
                    RATE,
                    frames,
                    &AtomicU64::new(0),
                    progress,
                    offset,
                    cancel,
                )
            })
            .and_then(|v| v.ok_or_else(|| "Analysis cancelled.".into()))
    };
    let before_audio = render(copy.clone(), 0)?;
    let before = measure(&before_audio, cancel)?;
    if cancel.load(Ordering::Acquire) {
        return Err("Analysis cancelled.".into());
    }
    let plan = recommend(&before_audio, before, copy.master_vol, cancel)?;
    let a = audition(&before_audio);
    drop(before_audio);
    if cancel.load(Ordering::Acquire) {
        return Err("Analysis cancelled.".into());
    }
    copy.master_inserts.extend(plan);
    let after_audio = render(copy, frames)?;
    let after = measure(&after_audio, cancel)?;
    if cancel.load(Ordering::Acquire) {
        return Err("Analysis cancelled.".into());
    }
    Ok(Report {
        original,
        scope,
        before,
        after,
        plan,
        a,
        b: audition(&after_audio),
        seconds: frames as f64 / f64::from(RATE),
        start,
    })
}

impl Report {
    fn apply(&self, p: &mut Project) -> Result<(), String> {
        if file_commands::content(p) != self.original {
            return Err("The project changed. Analyse again.".into());
        }
        if p.master_inserts.len() + SLOTS > MAX_INSERTS {
            return Err("Stereo Out needs four free insert slots.".into());
        }
        p.master_inserts.extend(self.plan);
        Ok(())
    }
}

impl Assistant {
    pub fn auditioning(&self) -> bool {
        self.audition
    }
    pub fn reset(&mut self) {
        self.open = false;
        self.report = None;
        self.message = None;
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Release);
        }
    }
    fn begin(&mut self, p: &Project) -> Result<(), String> {
        if self.job.is_some() {
            return Err("Analysis already running.".into());
        }
        if p.master_inserts.len() + SLOTS > MAX_INSERTS {
            return Err("Stereo Out needs four free insert slots.".into());
        }
        let scope = self.scope;
        let (start, frames) = span(p, scope)?;
        let original = file_commands::content(p);
        let mut copy = p.clone();
        let plugins = hosted_plugins::OfflinePlugins::capture(&mut copy);
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU64::new(0));
        let worker_cancel = Arc::clone(&cancel);
        let worker_progress = Arc::clone(&progress);
        let task = std::thread::Builder::new()
            .name("prowave-mastering-assistant".into())
            .spawn(move || {
                analyse(
                    copy,
                    plugins,
                    original,
                    (scope, start, frames),
                    &worker_progress,
                    &worker_cancel,
                )
            })
            .map_err(|e| e.to_string())?;
        self.report = None;
        self.message = None;
        self.job = Some(Job {
            cancel,
            progress,
            total: frames * 2,
            started: Instant::now(),
            task: Some(task),
        });
        Ok(())
    }

    /// QA screenshot fixture: analyse a real, bounded short excerpt without changing the
    /// provided project, live transport, recording or output. Not called by the product UI.
    pub(crate) fn prepare_studio_preview(&mut self, p: &Project) {
        if self.job.is_some() || p.master_inserts.len() + SLOTS > MAX_INSERTS {
            return;
        }
        let Ok((start, frames)) = span(p, Scope::Excerpt) else {
            return;
        };
        let mut copy = p.clone();
        let plugins = hosted_plugins::OfflinePlugins::capture(&mut copy);
        match analyse(
            copy,
            plugins,
            file_commands::content(p),
            (Scope::Excerpt, start, frames.min(4 * u64::from(RATE))),
            &AtomicU64::new(0),
            &AtomicBool::new(false),
        ) {
            Ok(report) => {
                self.scope = Scope::Excerpt;
                self.report = Some(report);
                self.message = None;
            }
            Err(message) => self.message = Some(message),
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        p: &mut Project,
        mut engine: Option<&mut Engine>,
        busy: bool,
        history: &mut crate::undo::History,
    ) {
        if self
            .job
            .as_ref()
            .and_then(|j| j.task.as_ref())
            .is_some_and(JoinHandle::is_finished)
        {
            let mut j = self.job.take().unwrap();
            let task = j.task.take().expect("finished analysis task");
            if !j.cancel.load(Ordering::Acquire) && self.open {
                match task.join() {
                    Ok(Ok(report)) => self.report = Some(report),
                    Ok(Err(message)) => self.message = Some(message),
                    Err(_) => self.message = Some("Mastering analysis failed.".into()),
                }
            }
        }
        // Preview is monitor only; never compete with transport/recording/browser preview.
        if self.audition
            && (!self.open || busy || p.playing)
            && engine.as_deref_mut().is_none_or(|e| e.stop_preview())
        {
            self.audition = false;
        }
        if self.audition && engine.as_ref().is_none_or(|e| !e.preview_active()) {
            self.audition = false;
        }
        if let Some(job) = self.job.as_ref().filter(|job| {
            !job.cancel.load(Ordering::Acquire) && job.started.elapsed() >= TIME_LIMIT
        }) {
            job.cancel.store(true, Ordering::Release);
            self.message =
                Some(tr("Mastering analysis timed out; choose a shorter excerpt.").into());
        }
        if self.job.is_some() || self.audition {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if !self.open {
            if let Some(j) = &self.job {
                j.cancel.store(true, Ordering::Release);
            }
            self.report = None;
            return;
        }
        let mut open = self.open;
        egui::Window::new(tr("Mastering"))
            .title_bar(false)
            .collapsible(false)
            .open(&mut open)
            .default_width(560.0_f32.min((ctx.content_rect().width() - 28.0).max(240.0)))
            .default_height(500.0)
            .max_height((ctx.content_rect().height() - 48.0).max(200.0))
            .default_pos(ctx.content_rect().center() - egui::vec2(280.0, 250.0))
            .constrain(true)
            .resizable(true)
            .frame(crate::studio_panel::frame(ACCENT))
            .show(ctx, |ui| {
                crate::studio_panel::style(ui, ACCENT);
                crate::studio_panel::window_header(
                    ui,
                    tr("Mastering"),
                    &format!("{} · −14 LUFS / −1 dBTP", tr("Stereo Out")),
                    ACCENT,
                );
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 120.0).max(160.0))
                    .show(ui, |ui| {
                        self.console(ui, p, engine, busy, history);
                    });
            });
        self.open = open;
    }
    /// Real analysis controls, result, audition and apply; return the Apply widget bounds
    /// for the harness. No placeholder measurement is drawn before the renderer finishes.
    fn console(
        &mut self,
        ui: &mut egui::Ui,
        p: &mut Project,
        mut engine: Option<&mut Engine>,
        busy: bool,
        history: &mut crate::undo::History,
    ) -> Option<egui::Rect> {
        use crate::studio_panel::{self, MUTED, TEXT};
        use egui::{Button, RichText};
        // Short engraved top module: scope and the one primary action are together.
        studio_panel::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr("Measured Analysis"))
                        .size(15.0)
                        .strong()
                        .color(TEXT),
                );
                let status = if self.job.is_some() {
                    tr("Rendering analysis / preview")
                } else if self.report.is_some() {
                    tr("Measured Analysis")
                } else {
                    tr("No results")
                };
                ui.label(RichText::new(status).size(11.0).color(
                    if self.job.is_some() || self.report.is_some() {
                        ACCENT
                    } else {
                        MUTED
                    },
                ));
            });
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(self.job.is_none() && !self.audition, |ui| {
                    egui::ComboBox::from_id_salt("mastering_scope")
                        .width((ui.available_width() - 135.0).clamp(170.0, 330.0))
                        .selected_text(self.scope.label())
                        .show_ui(ui, |ui| {
                            for scope in [Scope::Excerpt, Scope::Full] {
                                if ui
                                    .selectable_value(&mut self.scope, scope, scope.label())
                                    .changed()
                                {
                                    self.report = None;
                                }
                            }
                        });
                });
                if let Some(job) = &self.job {
                    let progress = (job.progress.load(Ordering::Relaxed) as f32 / job.total as f32)
                        .clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(progress)
                            .desired_width(100.0)
                            .fill(ACCENT)
                            .text(format!("{:.0}%", progress * 100.0)),
                    );
                    if ui.button(tr("Cancel")).clicked() {
                        job.cancel.store(true, Ordering::Release);
                        self.message = Some("Analysis cancelled.".into());
                    }
                } else {
                    let button = Button::new(
                        RichText::new(tr("Analyse"))
                            .strong()
                            .color(egui::Color32::from_gray(25)),
                    )
                    .fill(ACCENT)
                    .min_size(egui::vec2(108.0, 30.0));
                    if ui
                        .add_enabled(!busy && !p.playing && !self.audition, button)
                        .clicked()
                    {
                        if let Err(e) = self.begin(p) {
                            self.message = Some(e);
                        }
                    }
                }
            });
            ui.label(
                RichText::new(tr("Analyse Stereo Out. Existing inserts are preserved."))
                    .size(11.0)
                    .color(MUTED),
            );
        });
        // The chain is a real proposal of four native inserts, even when waiting for a
        // render. All numerical settings are deliberately unavailable until measured.
        studio_panel::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr("Mastering Chain"))
                        .size(14.0)
                        .strong()
                        .color(TEXT),
                );
                if self.report.is_none() {
                    ui.label(RichText::new(tr("Awaiting analysis")).small().color(MUTED));
                }
            });
            signal_chain(ui, self.report.as_ref().map(|r| &r.plan));
        });
        // Two calibrated comparison instruments, aligned horizontally on normal
        // screens; the same readouts remain legible as a vertical stack on narrow ones.
        studio_panel::card().show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            let r=self.report.as_ref();
            if let Some(r)=r {
                ui.label(RichText::new(format!("{} · {:.1} s · beat {:.2}",r.scope.label(),r.seconds,r.start+1.0)).monospace().size(11.0).color(MUTED));
            }
            let loud=[r.and_then(|r|r.before.integrated),r.and_then(|r|r.after.integrated)];
            let peak=[r.map(|r|r.before.true_peak),r.map(|r|r.after.true_peak)];
            if ui.available_width()>=410.0 {
                ui.columns(2,|cols|{
                    comparison_meter(&mut cols[0],tr("Integrated"),loud,(-50.0,0.0),TARGET,"LUFS");
                    comparison_meter(&mut cols[1],tr("True Peak"),peak,(-48.0,3.0),-1.0,"dBTP");
                });
            } else {
                comparison_meter(ui,tr("Integrated"),loud,(-50.0,0.0),TARGET,"LUFS");
                comparison_meter(ui,tr("True Peak"),peak,(-48.0,3.0),-1.0,"dBTP");
            }
            if let Some(r)=r {
                if let (Some(a),Some(b))=(r.before.integrated,r.after.integrated){
                    ui.label(RichText::new(format!("Δ {:+.1} LU · Δ {:+.1} dBTP",b-a,r.after.true_peak-r.before.true_peak)).monospace().size(11.0).color(ACCENT));
                }
                if r.after.true_peak > -1.0 {
                    ui.label(RichText::new(tr("Measured true peak exceeds −1 dBTP; adjust the mix or limiter before export.")).color(WARNING));
                }
            }
        });
        let mut apply_rect = None;
        let mut applied = false;
        if let Some(r) = &self.report {
            studio_panel::card().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(tr("A/B Preview"))
                        .strong()
                        .size(14.0)
                        .color(TEXT),
                );
                let allowed = !busy && !p.playing && engine.is_some();
                ui.horizontal_wrapped(|ui| {
                    for (label, sample, colour) in [
                        (tr("Listen original"), &r.a, ORIGINAL),
                        (tr("Listen mastered"), &r.b, ACCENT),
                    ] {
                        let button = Button::new(RichText::new(label).strong().color(colour))
                            .min_size(egui::vec2(112.0, 28.0));
                        if ui.add_enabled(allowed, button).clicked() {
                            if let Some(e) = engine.as_deref_mut() {
                                match e.preview(sample.clone(), 0.8) {
                                    Ok(()) => self.audition = true,
                                    Err(error) => self.message = Some(error.to_string()),
                                }
                            }
                        }
                    }
                    if ui
                        .add_enabled(
                            self.audition,
                            Button::new(tr("Stop Preview")).min_size(egui::vec2(90.0, 28.0)),
                        )
                        .clicked()
                        && engine.is_none_or(|e| e.stop_preview())
                    {
                        self.audition = false;
                    }
                    let button = Button::new(
                        RichText::new(tr("Apply"))
                            .strong()
                            .color(egui::Color32::BLACK),
                    )
                    .fill(ACCENT)
                    .min_size(egui::vec2(164.0, 30.0));
                    let response = ui.add_enabled(!busy && !p.playing && !self.audition, button);
                    apply_rect = Some(response.rect);
                    if response.clicked() {
                        history.record(p);
                        match r.apply(p) {
                            Ok(()) => {
                                history.record(p);
                                self.message = Some(
                                    tr("Mastering chain added to Stereo Out. Undo is available.")
                                        .into(),
                                );
                                applied = true;
                            }
                            Err(e) => self.message = Some(e),
                        }
                    }
                });
            });
        }
        if applied {
            self.report = None;
        }
        ui.label(
            RichText::new(tr(
                "Target: −14 LUFS. Preview is an excerpt, not a whole-project guarantee.",
            ))
            .size(10.5)
            .color(MUTED),
        );
        if let Some(message) = &self.message {
            studio_panel::card().show(ui, |ui| {
                ui.label(RichText::new(message).color(TEXT));
            });
        }
        apply_rect
    }
}

/// A compact pair of calibrated hardware-style meters. Each value belongs to the
/// original or proposed render; blank values are never represented as zero.
fn comparison_meter(
    ui: &mut egui::Ui,
    title: &str,
    values: [Option<f32>; 2],
    range: (f32, f32),
    target: f32,
    unit: &str,
) {
    use crate::studio_panel::{EDGE, FACE, MUTED, TEXT};
    use egui::{
        pos2, vec2, Align2, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind,
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(title).size(14.0).strong().color(TEXT));
        ui.label(
            RichText::new(format!("{target:.0} {unit}"))
                .monospace()
                .size(11.0)
                .color(ACCENT),
        );
    });
    let width = ui.available_width().max(120.0);
    for (value, label, colour) in [
        (values[0], tr("Original"), ORIGINAL),
        (values[1], tr("Mastered"), ACCENT),
    ] {
        let safe =
            value.filter(|value| value.is_finite() && *value > prowave_engine::tidegauge::FLOOR);
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(11.5).color(colour));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(unit).size(10.0).color(MUTED));
                ui.label(
                    RichText::new(safe.map_or("—".to_string(), |v| format!("{v:.1}")))
                        .size(24.0)
                        .monospace()
                        .strong()
                        .color(if unit == "dBTP" && safe.is_some_and(|v| v > target) {
                            WARNING
                        } else {
                            colour
                        }),
                );
            });
        });
        let (response, painter) = ui.allocate_painter(vec2(width, 16.0), Sense::hover());
        let bar = response.rect;
        painter.rect_filled(bar, CornerRadius::same(3), FACE);
        let at = |value: f32| {
            bar.left() + bar.width() * ((value - range.0) / (range.1 - range.0)).clamp(0.0, 1.0)
        };
        // Engraved meter cells and true target needle. Only measured cells light.
        let segments = 32;
        for i in 0..segments {
            let x0 = bar.left() + bar.width() * i as f32 / segments as f32 + 0.7;
            let x1 = bar.left() + bar.width() * (i + 1) as f32 / segments as f32 - 0.7;
            if x1 > x0 {
                painter.rect_filled(
                    Rect::from_min_max(pos2(x0, bar.top() + 3.0), pos2(x1, bar.bottom() - 3.0)),
                    CornerRadius::same(1),
                    if safe.is_some_and(|v| at(v) >= x1) {
                        colour
                    } else {
                        egui::Color32::from_gray(47)
                    },
                );
            }
        }
        let mark = at(target);
        painter.line_segment(
            [pos2(mark, bar.top()), pos2(mark, bar.bottom())],
            Stroke::new(1.7, TEXT),
        );
        painter.rect_stroke(
            bar,
            CornerRadius::same(3),
            Stroke::new(1.0, EDGE),
            StrokeKind::Inside,
        );
    }
    let (response, painter) = ui.allocate_painter(vec2(width, 18.0), Sense::hover());
    let rect = response.rect;
    for tick in [range.0, target, range.1] {
        let x =
            rect.left() + rect.width() * ((tick - range.0) / (range.1 - range.0)).clamp(0.0, 1.0);
        let align = if tick == range.0 {
            Align2::LEFT_TOP
        } else if tick == range.1 {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        painter.text(
            pos2(x, rect.top() + 2.0),
            align,
            format!("{tick:.0}"),
            FontId::monospace(10.0),
            if tick == target { ACCENT } else { MUTED },
        );
    }
}

/// Four native stages laid out in signal order. The glyphs identify processor
/// types (not measured curves); the numerical settings reflect only the proposal.
fn signal_chain(ui: &mut egui::Ui, plan: Option<&[Insert; 4]>) {
    let count = if ui.available_width() >= 420.0 { 4 } else { 2 };
    let stages = [
        ("Channel EQ", 0),
        ("Compressor", 1),
        ("Gain", 2),
        ("Limiter", 3),
    ];
    for chunk in stages.chunks(count) {
        ui.columns(count, |columns| {
            for ((title, index), ui) in chunk.iter().zip(columns) {
                let lines = plan.map(|p| match *index {
                    0 => [
                        format!("LF {:+.1} dB", p[0].params[0]),
                        format!("HF {:+.1} dB", p[0].params[4]),
                    ],
                    1 => [
                        format!("{:.1} dB", p[1].params[0]),
                        format!("{:.1}:1 · {:.0}ms", p[1].params[1], p[1].params[2]),
                    ],
                    2 => [format!("{:+.1} dB", p[2].params[0]), String::new()],
                    _ => [
                        format!("{:.1} dBFS", p[3].params[1]),
                        format!("{:.0} ms", p[3].params[2]),
                    ],
                });
                effect_stage(ui, *index, title, lines.as_ref(), plan.map(|p| &p[*index]));
            }
        });
    }
}
fn effect_stage(
    ui: &mut egui::Ui,
    index: usize,
    title: &str,
    lines: Option<&[String; 2]>,
    settings: Option<&Insert>,
) {
    use crate::studio_panel::{EDGE, FACE, MUTED, TEXT};
    use egui::{pos2, vec2, Color32, Frame, Margin, Rect, RichText, Sense, Stroke};
    Frame::new()
        .fill(FACE)
        .corner_radius(4)
        .stroke(Stroke::new(1.0, EDGE))
        .inner_margin(Margin::same(5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{:02}", index + 1))
                        .monospace()
                        .size(10.0)
                        .color(ACCENT),
                );
                ui.label(RichText::new(title).size(12.0).strong().color(TEXT));
            });
            let (response, painter) =
                ui.allocate_painter(vec2(ui.available_width().max(44.0), 31.0), Sense::hover());
            let rect = response.rect;
            let well = Rect::from_min_max(rect.min, rect.max);
            painter.rect_filled(well, 3, Color32::from_gray(23));
            let p = |x: f32, y: f32| {
                pos2(
                    well.left() + well.width() * x,
                    well.top() + well.height() * y,
                )
            };
            let stroke = Stroke::new(1.5, if lines.is_some() { ACCENT } else { MUTED });
            let grid = Stroke::new(1.0, Color32::from_gray(55));
            painter.line_segment([p(0.08, 0.5), p(0.92, 0.5)], grid);
            // Once analysed, these miniature curves/indicator positions are derived
            // from the actual proposed parameter values. Before that, the static glyphs
            // only identify the module type and the numeric setting remains blank.
            if let Some(insert) = settings {
                match index {
                    0 => {
                        let frequencies: Vec<_> = (0..=32)
                            .map(|i| 20.0f32 * 1000.0f32.powf(i as f32 / 32.0))
                            .collect();
                        let response = prowave_engine::response_db(
                            FxKind::ChannelEq,
                            insert.params,
                            &frequencies,
                            RATE as f32,
                        );
                        painter.add(egui::Shape::line(
                            response
                                .iter()
                                .enumerate()
                                .map(|(i, db)| {
                                    p(
                                        0.06 + 0.88 * i as f32 / 32.0,
                                        (0.5 - *db / 12.0).clamp(0.08, 0.92),
                                    )
                                })
                                .collect(),
                            stroke,
                        ));
                    }
                    1 => {
                        let threshold = insert.params[0];
                        let ratio = insert.params[1].max(1.0);
                        let point = |input: f32| {
                            let output = if input > threshold {
                                threshold + (input - threshold) / ratio
                            } else {
                                input
                            };
                            p(
                                0.09 + 0.82 * ((input + 60.0) / 60.0).clamp(0.0, 1.0),
                                0.88 - 0.76 * ((output + 60.0) / 60.0).clamp(0.0, 1.0),
                            )
                        };
                        painter.add(egui::Shape::line(
                            vec![point(-60.0), point(threshold.clamp(-60.0, 0.0)), point(0.0)],
                            stroke,
                        ));
                    }
                    2 => {
                        let center = p(0.5, 0.5);
                        let angle = (insert.params[0] / 24.0).clamp(-1.0, 1.0) * 2.1;
                        painter.circle_stroke(center, 10.0, stroke);
                        painter.line_segment(
                            [center, center + vec2(angle.sin() * 7.0, -angle.cos() * 7.0)],
                            stroke,
                        );
                    }
                    _ => {
                        let ceiling = insert.params[1].clamp(-24.0, 0.0);
                        let point = |input: f32| {
                            p(
                                0.09 + 0.82 * ((input + 24.0) / 27.0).clamp(0.0, 1.0),
                                0.88 - 0.76 * ((input.min(ceiling) + 24.0) / 27.0).clamp(0.0, 1.0),
                            )
                        };
                        painter.add(egui::Shape::line(
                            vec![point(-24.0), point(ceiling), point(3.0)],
                            stroke,
                        ));
                    }
                }
            } else {
                match index {
                    0 => {
                        painter.add(egui::Shape::line(
                            vec![
                                p(0.08, 0.66),
                                p(0.22, 0.65),
                                p(0.33, 0.43),
                                p(0.42, 0.34),
                                p(0.52, 0.5),
                                p(0.68, 0.53),
                                p(0.81, 0.35),
                                p(0.92, 0.35),
                            ],
                            stroke,
                        ));
                    }
                    1 => {
                        painter.add(egui::Shape::line(
                            vec![p(0.13, 0.83), p(0.43, 0.47), p(0.90, 0.22)],
                            stroke,
                        ));
                        painter.line_segment([p(0.43, 0.47), p(0.43, 0.87)], grid);
                    }
                    2 => {
                        let center = p(0.5, 0.5);
                        let rad = 10.0;
                        painter.circle_stroke(center, rad, stroke);
                        painter.line_segment([center, center + vec2(0.0, -7.0)], stroke);
                    }
                    _ => {
                        painter.add(egui::Shape::line(
                            vec![p(0.09, 0.78), p(0.34, 0.32), p(0.90, 0.32)],
                            stroke,
                        ));
                        painter.line_segment([p(0.09, 0.32), p(0.91, 0.32)], grid);
                    }
                }
            }

            if let Some(lines) = lines {
                ui.label(RichText::new(&lines[0]).monospace().size(12.0).color(TEXT));
                if !lines[1].is_empty() {
                    ui.label(RichText::new(&lines[1]).monospace().size(10.0).color(MUTED));
                }
            } else {
                ui.label(RichText::new("—").monospace().size(12.0).color(MUTED));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        menus,
        model::{Note, TrackKind},
        undo::History,
    };

    fn test_project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        let i = p.add_midi_region(0, 1.0, 2.0).unwrap();
        p.tracks[0].regions[i].notes.push(Note {
            start: 0.0,
            len: 6.0,
            pitch: 69,
            vel: 100,
        });
        p.tracks[0].volume_db = -20.0;
        p.master_inserts.push(Insert::new(FxKind::Gain));
        p
    }

    fn result(p: &Project) -> Result<Report, String> {
        let (start, total) = span(p, Scope::Excerpt).unwrap();
        let mut copy = p.clone();
        let plugins = hosted_plugins::OfflinePlugins::capture(&mut copy);
        analyse(
            copy,
            plugins,
            file_commands::content(p),
            (Scope::Excerpt, start, total),
            &AtomicU64::new(0),
            &AtomicBool::new(false),
        )
    }

    #[test]
    fn redesigned_console_applies_real_report_by_pointer_after_layout() {
        let mut p = test_project();
        let original = file_commands::content(&p);
        let mut history = History::new(&p);
        let mut assistant = Assistant {
            open: true,
            report: Some(result(&p).unwrap()),
            ..Assistant::default()
        };
        let mut h = crate::ui_test::Harness::new(700.0, 1000.0);
        let mut apply = None;
        h.settle(|ui| {
            crate::studio_panel::style(ui, ACCENT);
            apply = assistant.console(ui, &mut p, None, false, &mut history);
        });
        let apply = apply.expect("the measured result has an Apply control");
        assert!(apply.width() >= 160.0);
        h.click(apply.center(), |ui| {
            crate::studio_panel::style(ui, ACCENT);
            assistant.console(ui, &mut p, None, false, &mut history);
        });
        assert_eq!(p.master_inserts.len(), 5);
        assert!(assistant.report.is_none());
        assert!(history.undo(&mut p));
        assert_eq!(file_commands::content(&p), original);
        // Long, narrow translated text and empty/no-render controls still lay out.
        let mut narrow = crate::ui_test::Harness::new(320.0, 550.0);
        narrow.settle(|ui| {
            crate::studio_panel::style(ui, ACCENT);
            egui::ScrollArea::vertical().show(ui, |ui| {
                assert!(assistant
                    .console(ui, &mut p, None, false, &mut history)
                    .is_none());
            });
        });
    }

    #[test]
    fn actual_mix_renders_before_and_after_and_undo_restores_existing_chain() {
        let mut p = test_project();
        let old = file_commands::content(&p);
        let mut history = History::new(&p);
        let r = result(&p).expect("both renders work");
        assert_eq!(file_commands::content(&p), old);
        assert!(r.before.integrated.is_some());
        assert!(r.after.integrated.unwrap() > r.before.integrated.unwrap());
        assert!(r.after.true_peak <= -1.0);
        assert_ne!(r.a.frames, r.b.frames);
        let mut ui = crate::UiState::new();
        menus::apply("Mastering", &mut p, &mut ui);
        assert!(ui.mastering.open);
        r.apply(&mut p).unwrap();
        assert_eq!(p.master_inserts.len(), 5);
        assert_eq!(p.master_inserts[0], Insert::new(FxKind::Gain));
        assert_eq!(p.master_inserts[1..], r.plan);
        history.record(&p);
        assert!(history.undo(&mut p));
        assert_eq!(file_commands::content(&p), old);
    }

    #[test]
    fn stale_report_and_full_chain_are_refused() {
        let mut p = test_project();
        let r = result(&p).unwrap();
        p.master_vol = 0.1;
        assert!(r.apply(&mut p).is_err());
        assert_eq!(p.master_inserts.len(), 1);
        p.master_inserts
            .resize(MAX_INSERTS, Insert::new(FxKind::Gain));
        assert!(Assistant::default().begin(&p).is_err());
    }

    #[test]
    fn full_arrangement_measures_late_material_and_ignores_cycle() {
        let mut p = test_project();
        // Short quiet first note, considerably louder material after the 30-second excerpt.
        let track = p.add_track(TrackKind::Instrument);
        let i = p.add_midi_region(track, 17.0, 2.0).unwrap();
        p.tracks[track].volume_db = 0.0;
        p.tracks[track].regions[i].notes.push(Note {
            start: 0.0,
            len: 6.0,
            pitch: 69,
            vel: 100,
        });
        p.cycle = true;
        p.cycle_start = 0.0;
        p.cycle_end = 8.0;
        let old = file_commands::content(&p);
        let excerpt = result(&p).unwrap();
        let (start, total) = span(&p, Scope::Full).unwrap();
        assert_eq!(start, 0.0);
        assert!(total > 30 * u64::from(RATE));
        let mut copy = p.clone();
        let plugins = hosted_plugins::OfflinePlugins::capture(&mut copy);
        let progress = AtomicU64::new(0);
        let full = analyse(
            copy,
            plugins,
            old.clone(),
            (Scope::Full, start, total),
            &progress,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(full.scope, Scope::Full);
        assert!(full.before.true_peak > excerpt.before.true_peak + 6.0);
        assert!(full.before.integrated.unwrap() > excerpt.before.integrated.unwrap() + 6.0);
        assert!(full.after.integrated.is_some());
        assert_eq!(progress.load(Ordering::Relaxed), total * 2);
        assert!(full.a.seconds() <= prowave_engine::MAX_PREVIEW_SECONDS);
        assert!(full.b.seconds() <= prowave_engine::MAX_PREVIEW_SECONDS);
        assert_eq!(file_commands::content(&p), old);
        p.tracks[track].regions[i].len_bars = 400.0;
        assert!(span(&p, Scope::Full).is_err());
        assert_eq!(span(&p, Scope::Excerpt).unwrap().1, 4 * u64::from(RATE));
        assert!(span(&Project::empty(), Scope::Full).is_err());
    }

    #[test]
    fn bounded_cycle_and_silence_cancel_safely() {
        let mut p = test_project();
        p.tracks[0].regions[0].len_bars = 300.0;
        assert_eq!(span(&p, Scope::Excerpt).unwrap().1, 30 * u64::from(RATE));
        p.cycle = true;
        p.cycle_start = 2.0;
        p.cycle_end = 4.0;
        assert_eq!(span(&p, Scope::Excerpt), Ok((2.0, u64::from(RATE))));
        let mut copy = p.clone();
        let plugins = hosted_plugins::OfflinePlugins::capture(&mut copy);
        assert!(analyse(
            copy,
            plugins,
            file_commands::content(&p),
            (Scope::Excerpt, 0.0, u64::from(RATE)),
            &AtomicU64::new(0),
            &AtomicBool::new(true)
        )
        .is_err());
        let silence = vec![0.0; RATE as usize * 2];
        let cancel = AtomicBool::new(false);
        assert!(recommend(&silence, measure(&silence, &cancel).unwrap(), 1.0, &cancel).is_err());
        assert!(measure(&silence, &AtomicBool::new(true)).is_err());
    }
}
