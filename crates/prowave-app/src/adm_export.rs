//! File > Export > Project as ADM BWF…: the Dolby Atmos master of the song, a 7.1.2 bed and
//! the objects with their positions, as `prowave_export::adm` writes it.

use crate::atmos::ObjectSource;
use crate::bounce;
use crate::export_job::{ExportJob, Progress};
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::render_queue;
use crate::UiState;
use prowave_engine::spatial::{Role, BED_CHANNELS, MAX_OBJECTS};
use prowave_engine::{SpatialCapture, CAPTURE_PER_OBJECT};
use prowave_export::adm::{self, Move, Object, Programme, Report};
use prowave_export::Dither;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const LABELS: &[&str] = &["Project as ADM BWF…"];

#[derive(Default)]
pub(crate) struct State {
    dialog: Option<Options>,
    job: Option<ExportJob>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some() || self.job.is_some()
    }

    pub(crate) fn running(&self) -> bool {
        self.job.is_some()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Options {
    rate: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self { rate: 48_000 }
    }
}

/// The end of the bar after the last region, as Share does it: what rings on is in the file.
fn end_beat(p: &Project) -> f64 {
    let end = render_queue::song_end(p);
    p.bar_to_beats((p.beats_to_bar(end) - 1e-6).ceil() + 1.0)
}

/// Folder for the samples while the file is put together; removed with it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(beside: &Path) -> std::io::Result<Self> {
        let mut name = beside.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.channels", std::process::id()));
        let dir = beside.with_file_name(name);
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The copy that is rendered: a muted track takes no object.
fn master_copy(p: &Project) -> Project {
    let mut copy = p.clone();
    for i in 0..copy.tracks.len() {
        if p.is_muted(i) {
            copy.tracks[i].params.spatial.role = Role::Stereo;
        }
    }
    copy
}

fn object_name(p: &Project, source: ObjectSource) -> String {
    let name = &p.tracks[source.track].name;
    match (source.paired, source.side) {
        (false, _) => name.clone(),
        (true, 0) => format!("{name} L"),
        (true, _) => format!("{name} R"),
    }
}

/// The frames of the capture, sorted into a file of samples and the objects' moves.
struct Master {
    samples: BufWriter<std::fs::File>,
    moves: Vec<Vec<Move>>,
    frame: u64,
    /// Positions are read this often: every 10 ms, under the profile's 20.
    every: u64,
}

impl Master {
    fn take(&mut self, block: &[f32]) -> std::io::Result<()> {
        for frame in block.chunks_exact(SpatialCapture::width(self.moves.len())) {
            let (bed, objects) = frame.split_at(BED_CHANNELS);
            for v in bed {
                self.samples.write_all(&v.to_le_bytes())?;
            }
            let at = self.frame;
            let objects = objects.as_chunks::<CAPTURE_PER_OBJECT>().0;
            for (o, moves) in objects.iter().zip(&mut self.moves) {
                self.samples.write_all(&o[0].to_le_bytes())?;
                let position = [o[1], o[2], o[3]];
                if at.is_multiple_of(self.every)
                    && moves.last().is_none_or(|m| m.position != position)
                {
                    moves.push(Move {
                        frame: at,
                        position,
                    });
                }
            }
            self.frame += 1;
        }
        Ok(())
    }
}

/// Renders and writes; runs on the export's thread. Returns the channels of the file and what
/// the writer found, or `None` when cancelled.
fn export(
    p: &Project,
    options: Options,
    path: &Path,
    progress: &Progress,
) -> Result<Option<(usize, Report)>, String> {
    if !p.atmos.on {
        return Err(tr("Dolby Atmos is off: the track plays in stereo.").into());
    }
    let copy = master_copy(p);
    let sources = crate::atmos::objects(&copy);
    debug_assert!(sources.len() <= MAX_OBJECTS);
    let scratch = Scratch::new(path).map_err(|e| e.to_string())?;
    let raw = scratch.0.join("samples.f32");
    let mut master = Master {
        samples: BufWriter::new(std::fs::File::create(&raw).map_err(|e| e.to_string())?),
        moves: vec![Vec::new(); sources.len()],
        frame: 0,
        every: u64::from(options.rate / 100),
    };
    let frames = bounce::capture_master(
        copy,
        end_beat(p),
        options.rate,
        sources.len(),
        &mut |block| master.take(block).map_err(|e| e.to_string()),
        &progress.rendered,
        &progress.cancel,
    )?;
    let Some(frames) = frames else {
        return Ok(None);
    };
    master.samples.flush().map_err(|e| e.to_string())?;
    let objects = sources
        .iter()
        .zip(std::mem::take(&mut master.moves))
        .map(|(&source, moves)| Object {
            name: object_name(p, source),
            size: p.tracks[source.track].params.spatial.size,
            moves,
        })
        .collect();
    let programme = Programme {
        sample_rate: options.rate,
        frames,
        objects,
        created: web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    };
    let mut samples = BufReader::new(std::fs::File::open(&raw).map_err(|e| e.to_string())?);
    let mut bytes = Vec::new();
    let report = adm::write(
        path,
        &programme,
        &mut |out| {
            bytes.resize(out.len() * 4, 0);
            samples.read_exact(&mut bytes)?;
            for (v, b) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *v = f32::from_le_bytes(*b);
            }
            Ok(())
        },
        Dither::Tpdf,
    )
    .map_err(|e| e.to_string())?;
    Ok(Some((programme.channels(), report)))
}

/// What the status line says of a written file.
fn done_message(channels: usize, report: Report, path: &Path) -> String {
    let mut message = trf(
        "exported ADM BWF with {} channels to {}",
        &[&channels, &path.display()],
    );
    if report.clipped > 0 {
        message.push_str(". ");
        message.push_str(&trf(
            "{} samples past full scale were cut",
            &[&report.clipped],
        ));
    }
    message
}

/// A master of `p`, with Dolby Atmos on, in `dir`, for `export_samples_tests`.
#[cfg(test)]
pub(crate) fn samples(p: &Project, dir: &Path, name: &str) -> Result<(), String> {
    export(p, Options::default(), &dir.join(name), &Progress::default())?;
    Ok(())
}

fn start(p: &Project, s: &mut UiState, options: Options, path: PathBuf) {
    let seconds = p.tempo_map().seconds_at(end_beat(p));
    let total = (seconds * f64::from(options.rate)) as u64;
    let project = p.clone();
    let job = ExportJob::spawn(total, move |progress| {
        export(&project, options, &path, progress)
            .map(|done| done.map(|(channels, report)| done_message(channels, report, &path)))
    });
    match job {
        Ok(job) => s.file_menu.adm.job = Some(job),
        Err(e) => s.status = Some(trf("Export failed: {}", &[&e])),
    }
}

fn poll(ctx: &egui::Context, s: &mut UiState) {
    let Some(job) = s.file_menu.adm.job.as_mut() else {
        return;
    };
    match job.poll() {
        None => crate::export_job::window(&job, ctx, tr("Exporting ADM BWF")),
        Some(outcome) => {
            s.file_menu.adm.job = None;
            s.status = Some(match outcome {
                Ok(Some(message)) => message,
                Ok(None) => tr("Export cancelled.").into(),
                Err(e) => trf("Export failed: {}", &[&e]),
            });
        }
    }
}

/// The dialog's body. Returns whether Export and whether Cancel were clicked.
fn dialog(ui: &mut egui::Ui, p: &mut Project, o: &mut Options) -> (bool, bool) {
    ui.set_width(440.0);
    ui.heading(tr("Project as ADM BWF"));
    ui.add_space(6.0);
    if p.atmos.on {
        let used = crate::atmos::objects(&master_copy(p)).len();
        ui.label(trf("7.1.2 bed, {} of {} objects", &[&used, &MAX_OBJECTS]));
    } else {
        ui.label(tr(
            "Dolby Atmos is off. A master is made of the room's bed and objects.",
        ));
        p.atmos.on |= ui.button(tr("Turn On Dolby Atmos")).clicked();
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(tr("Sample Rate"));
        ui.radio_value(&mut o.rate, 48_000, "48000 Hz");
        ui.radio_value(&mut o.rate, 96_000, "96000 Hz");
        ui.label(tr("24-bit"));
    });
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(tr(
            "The file follows the Dolby Atmos Master ADM Profile. Dolby's own Atmos metadata (in the dbmd chunk) is not publicly documented and is not written, and no Dolby tool has checked the file.",
        ))
        .weak(),
    );
    ui.label(
        egui::RichText::new(tr(
            "The Stereo Out's effects and fader are heard in the monitoring, but are not in the ADM BWF file.",
        ))
        .weak(),
    );
    ui.add_space(10.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let export = egui::Button::new(tr("Export…"));
        let go = ui.add_enabled(p.atmos.on, export).clicked();
        (go, ui.button(tr("Cancel")).clicked())
    })
    .inner
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(ctx, s);
    let Some(mut o) = s.file_menu.adm.dialog else {
        return;
    };
    let modal =
        egui::Modal::new(egui::Id::unique("export-adm")).show(ctx, |ui| dialog(ui, p, &mut o));
    let (go, cancel) = modal.inner;
    s.file_menu.adm.dialog = Some(o);
    if cancel || modal.should_close() {
        s.file_menu.adm.dialog = None;
    } else if go {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ADM BWF", &["wav"])
            .set_file_name(format!("{}.wav", render_queue::file_stem(&p.name)))
            .save_file()
        {
            s.file_menu.adm.dialog = None;
            start(p, s, o, path.with_extension("wav"));
        }
    }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && render_queue::song_end(p) > 0.0,
    apply: |_, _, s| s.file_menu.adm.dialog = Some(Options::default()),
    window: Some(WindowId::AdmExport),
    ..Feature::NONE
};

#[cfg(test)]
mod tests;
