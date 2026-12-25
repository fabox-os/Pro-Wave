//! File > Bounce > Regions in Place…, Record > Bounce In Place and the region menu (Logic's
//! Bounce Regions in Place): renders each selected region to audio, on a new audio track below
//! its own or, for audio regions, back in its place. Edit > Bounce and Join renders the selected
//! regions of one track into one. The renders are offline; nothing changes unless every file
//! was written and the regions are still the ones rendered.
use crate::bounce::RegionContent;
use crate::bounce_tracks::Source;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::model::Region;
pub use crate::model::TrackKind;
pub use crate::render_queue::Job;
use crate::render_queue::{self, End, RenderQueue};
use crate::tracks_area::TracksView;
use crate::waker::Waker;
use crate::ViewState;
use prowave_export::Normalize;
use std::path::Path;

use crate::i18n::{tr, trf};

mod place;
use std::path::PathBuf;
const LABELS: &[&str] = &["Regions in Place…", "Bounce In Place", "Bounce and Join"];
const JOIN: &str = "Bounce and Join";

#[derive(Default)]
pub struct State {
    /// The region menu asked for the window.
    pub asked: bool,
    pub dialog: Option<Options>,
    pub running: Option<(RenderQueue, Plan)>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.asked || self.dialog.is_some() || self.running.is_some()
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Destination {
    NewTrack,
    /// The audio region takes the region's place (audio tracks only).
    SameTrack,
}

#[derive(Clone)]
pub struct Options {
    /// The new region's name; used when one region is bounced.
    pub name: String,
    pub destination: Destination,
    pub source: Source,
    pub bypass_effects: bool,
    pub automation: bool,
    /// Render on until what still sounds has died away.
    pub tail: bool,
    pub normalize: Normalize,
}

/// What a render stands for: some regions of one track, from `start_beat` to `end_beat`.
pub struct Planned {
    pub track: usize,
    pub track_name: String,
    /// Each region's index and what it held, to see at the end that it still does.
    pub regions: Vec<(usize, RegionContent)>,
    pub start_beat: f64,
    end_beat: f64,
    pub name: String,
}

pub enum Plan {
    InPlace {
        options: Options,
        regions: Vec<Planned>,
    },
    Join(Planned),
}

/// Whether region `r` of track `t` sounds, so that it can be rendered.
fn renders(p: &Project, t: usize, r: usize) -> bool {
    p.tracks.get(t).is_some_and(|track| {
        !matches!(
            track.kind,
            TrackKind::Vca
                | TrackKind::Folder
                | TrackKind::Aux
                | TrackKind::Bus
                | TrackKind::Output
                | TrackKind::ExternalMidi
        ) && track
            .regions
            .get(r)
            .is_some_and(|r| !r.params.mute && (r.audio.is_some() || !r.notes.is_empty()))
    })
}

/// The selected regions that can be rendered, as (track, region), in track order.
pub fn targets(p: &Project, area: &TracksView) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = area
        .selected
        .into_iter()
        .chain(area.extra.iter().copied())
        .filter(|&(t, r)| renders(p, t, r))
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The regions Bounce and Join takes: those of the selected region's track.
fn join_targets(p: &Project, area: &TracksView) -> Vec<(usize, usize)> {
    let Some((track, _)) = area.selected else {
        return Vec::new();
    };
    let mut all = targets(p, area);
    all.retain(|&(t, _)| t == track);
    all
}

pub fn options_for(p: &Project, regions: &[(usize, usize)]) -> Options {
    let name = match regions {
        [(t, r)] => format!("{}_bip", p.tracks[*t].regions[*r].name),
        _ => String::new(),
    };
    Options {
        name,
        destination: Destination::NewTrack,
        source: Source::Mute,
        bypass_effects: false,
        automation: true,
        tail: true,
        normalize: Normalize::Off,
    }
}

/// What the new region takes over instead of having it rendered into its file.
#[derive(Clone, Copy)]
pub struct Kept {
    /// The track's plug-ins and sends (on a new track) are not in the file.
    effects: bool,
    /// The track's level, pan and their automation are not in the file.
    mix: bool,
    /// The region's own automation is not in the file.
    region_automation: bool,
}

impl Kept {
    pub fn of(options: &Options) -> Self {
        match options.destination {
            Destination::NewTrack => Self {
                effects: options.bypass_effects,
                mix: !options.automation,
                region_automation: !options.automation,
            },
            // The region stays on its track, whose strip processes it as before.
            Destination::SameTrack => Self::DRY,
        }
    }

    const DRY: Self = Self {
        effects: true,
        mix: true,
        region_automation: true,
    };
}

pub fn planned(p: &Project, track: usize, regions: &[usize], name: String) -> Option<Planned> {
    let t = p.tracks.get(track)?;
    let held: Vec<(usize, &Region)> = regions
        .iter()
        .filter_map(|&r| Some((r, t.regions.get(r)?)))
        .collect();
    let start_beat = held
        .iter()
        .map(|(_, r)| p.region_start_beats(r))
        .fold(f64::MAX, f64::min);
    let end_beat = held
        .iter()
        .map(|(_, r)| p.region_loop_end_beats(r))
        .fold(0.0, f64::max);
    (end_beat > start_beat).then(|| Planned {
        track,
        track_name: t.name.clone(),
        regions: held
            .iter()
            .map(|(i, r)| (*i, RegionContent::of(r)))
            .collect(),
        start_beat,
        end_beat,
        name,
    })
}

/// Edit > Bounce and Join: one audio region from the selected regions of a track, covering the
/// span from the earliest to the latest (the gaps included). The strip processes it as it did
/// the regions, so the file holds neither plug-ins nor level.
pub fn join(p: &Project, s: &mut ViewState, folder: &Path) {
    let regions = join_targets(p, &s.tracks);
    let Some(&(track, _)) = regions.first() else {
        return;
    };
    let indices: Vec<usize> = regions.iter().map(|&(_, r)| r).collect();
    let earliest = indices
        .iter()
        .filter_map(|&r| p.tracks[track].regions.get(r))
        .min_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
    let Some(name) = earliest.map(|r| r.name.clone()) else {
        return;
    };
    let Some(one) = planned(p, track, &indices, name) else {
        return;
    };
    let mut taken = Vec::new();
    let jobs = vec![job(
        p,
        &one,
        Kept::DRY,
        Normalize::Off,
        true,
        folder,
        &mut taken,
    )];
    run(s, jobs, Plan::Join(one), folder);
}

pub fn run(s: &mut ViewState, jobs: Vec<Job>, plan: Plan, folder: &Path) {
    if jobs.is_empty() {
        return;
    }
    if let Err(e) = std::fs::create_dir_all(folder) {
        s.status = Some(trf("Bounce failed: {}", &[&e]));
        return;
    }
    let queue = RenderQueue::new(jobs, render_queue::sample_rate(s));
    s.file_menu.in_regions.running = Some((queue, plan));
}

pub fn open(p: &Project, s: &mut ViewState) {
    let regions = targets(p, &s.tracks);
    if !regions.is_empty() {
        s.file_menu.in_regions.dialog = Some(options_for(p, &regions));
    }
}

/// Whether every one of `regions` is on an audio track, so that each can take its own place.
pub fn all_audio(p: &Project, regions: &[(usize, usize)]) -> bool {
    regions.iter().all(|&(t, r)| {
        p.tracks
            .get(t)
            .is_some_and(|t| t.kind == TrackKind::Audio && t.regions.get(r).is_some())
    })
}

/// Starts rendering the selected regions into `folder`.
pub fn start(p: &Project, s: &mut ViewState, options: Options, folder: &Path) {
    let regions = targets(p, &s.tracks);
    let typed = options.name.trim().to_string();
    let planned: Vec<Planned> = regions
        .iter()
        .filter_map(|&(t, r)| {
            let name = if regions.len() == 1 && !typed.is_empty() {
                typed.clone()
            } else {
                format!("{}_bip", p.tracks[t].regions[r].name)
            };
            planned(p, t, &[r], name)
        })
        .collect();
    let mut options = options;
    if !all_audio(p, &regions) {
        options.destination = Destination::NewTrack;
    }
    let mut taken = Vec::new();
    let (kept, normalize, tail) = (Kept::of(&options), options.normalize, options.tail);
    let jobs = planned
        .iter()
        .map(|one| job(p, one, kept, normalize, tail, folder, &mut taken))
        .collect();
    let plan = Plan::InPlace {
        options,
        regions: planned,
    };
    run(s, jobs, plan, folder);
}

/// How many bars `file` lasts when it starts at `start_beat`.
pub fn bars_of(p: &Project, start_beat: f64, file: &prowave_engine::AudioFile) -> f32 {
    let tempo = p.tempo_map();
    let seconds = file.frames as f64 / f64::from(file.sample_rate.max(1));
    let end_beat = tempo.beat_at(tempo.seconds_at(start_beat) + seconds);
    (p.beats_to_bar(end_beat) - p.beats_to_bar(start_beat)).max(1.0 / 64.0) as f32
}

/// Moves the renders on and, once they are done, puts their files in the project.
pub fn poll(p: &mut Project, s: &mut ViewState, waker: &Waker) {
    let Some(end) = s
        .file_menu
        .in_regions
        .running
        .as_mut()
        .and_then(|(queue, _)| queue.poll())
    else {
        return;
    };
    let Some((_, plan)) = s.file_menu.in_regions.running.take() else {
        return;
    };
    s.status = Some(match end {
        End::Done(files) => match place::place(p, &plan, &files, waker) {
            Ok(added) => {
                s.tracks.clear_selection();
                s.tracks.selected = added.first().copied();
                s.tracks.extra = added.iter().skip(1).copied().collect();
                if let Some(&(t, _)) = added.first() {
                    p.selected_track = t;
                }
                s.piano.selected.clear();
                match &plan {
                    Plan::Join(one) => trf("Bounced {} in place", &[&one.name]),
                    Plan::InPlace { regions, .. } => match regions.as_slice() {
                        [one] => trf("Bounced {} in place", &[&one.name]),
                        _ => trf("bounced {} regions in place", &[&regions.len()]),
                    },
                }
            }
            Err(e) => trf("Bounce failed: {}", &[&e]),
        },
        End::Cancelled => tr("Bounce cancelled.").into(),
        End::Failed(e) => trf("Bounce failed: {}", &[&e]),
    });
}

/// Cancel in the progress window: dropping the queue stops the render.
pub fn cancel(s: &mut ViewState) {
    if s.file_menu.in_regions.running.take().is_some() {
        s.status = Some(tr("Bounce cancelled.").into());
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |label, p, s| {
        let some = if label == JOIN {
            !join_targets(p, &s.tracks).is_empty()
        } else {
            !targets(p, &s.tracks).is_empty()
        };
        // Not while loops are still being matched to a new tempo or key.
        !s.bouncing && !s.file_menu.rendering() && !s.browser.follow.busy() && some
    },
    apply: |label, p, s| {
        if label == JOIN {
            join(p, s, &crate::project_io::bounces_dir());
        } else {
            open(p, s);
        }
    },
    window: Some(WindowId::BounceRegions),
    ..Feature::NONE
};

pub fn job(
    p: &Project,
    planned: &Planned,
    kept: Kept,
    normalize: Normalize,
    tail: bool,
    folder: &Path,
    taken: &mut Vec<PathBuf>,
) -> Job {
    let stem = render_queue::file_stem(&planned.name);
    let path = render_queue::free_file(folder, &stem, "wav", taken);
    taken.push(path.clone());
    let indices: Vec<usize> = planned.regions.iter().map(|(i, _)| *i).collect();
    let mut output = crate::bounce_output::Output::for_path(&path);
    output.normalize = normalize;
    Job {
        project: printed(p, planned.track, &indices, kept),
        start_beat: planned.start_beat,
        end_beat: planned.end_beat,
        tail,
        output,
        path,
    }
}

/// The copy of the project that plays what goes into a file: only `regions` of `track`.
fn printed(p: &Project, track: usize, regions: &[usize], kept: Kept) -> Project {
    let mut copy = crate::export_tracks::alone(
        p,
        track,
        crate::export_tracks::Options {
            bypass_effects: kept.effects,
            automation: !kept.mix,
            ..crate::export_tracks::Options::default()
        },
    );
    if let Some(t) = copy.tracks.get_mut(track) {
        let mut i = 0;
        t.regions.retain(|_| {
            i += 1;
            regions.contains(&(i - 1))
        });
        if kept.region_automation {
            t.regions
                .iter_mut()
                .for_each(|r| r.auto = Default::default());
        }
        t.mute = false;
        t.output = 0;
        t.vca = None;
        if kept.effects {
            t.sends.clear();
        }
        if kept.mix {
            t.volume_db = 0.0;
            t.pan = 0.0;
        }
    }
    copy
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
