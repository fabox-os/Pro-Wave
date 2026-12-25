//! File > Bounce > Tracks in Place… (Logic's Bounce Track in Place, also in the Mix menu):
//! renders each selected track to audio on a new audio track below it, and leaves, mutes or
//! deletes the original. The render is offline; nothing changes unless every file was written.
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::model::Region;
use crate::model::Track;
pub use crate::model::TrackKind;
use crate::render_queue::{self, End, Job, RenderQueue};
use crate::waker::Waker;
use crate::{export_tracks, ViewState};
use prowave_export::Normalize;
use std::path::{Path, PathBuf};

const LABELS: &[&str] = &["Tracks in Place…"];

#[derive(Default)]
pub struct State {
    pub dialog: Option<Options>,
    pub running: Option<(RenderQueue, Plan)>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some() || self.running.is_some()
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }
}

/// What happens to the track that was bounced.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Leave,
    Mute,
    Delete,
}

#[derive(Clone)]
pub struct Options {
    /// The new track's name; used when one track is bounced.
    pub name: String,
    pub source: Source,
    pub bypass_effects: bool,
    pub automation: bool,
    /// Render on until what rings after the last region has died away.
    pub tail: bool,
    pub normalize: Normalize,
}

pub struct Plan {
    pub options: Options,
    pub tracks: Vec<Planned>,
}

pub struct Planned {
    pub index: usize,
    pub name: String,
    /// What the track held, to see at the end that it still does.
    pub regions: Vec<crate::bounce::RegionContent>,
    pub start_beat: f64,
}

/// The selected tracks that can be rendered.
pub fn selected(p: &Project, s: &ViewState) -> Vec<usize> {
    s.tracks
        .selected_tracks(p)
        .into_iter()
        .filter(|&i| {
            p.tracks.get(i).is_some_and(|t| {
                !t.regions.is_empty()
                    && !matches!(
                        t.kind,
                        TrackKind::Vca
                            | TrackKind::Folder
                            | TrackKind::Aux
                            | TrackKind::ExternalMidi
                    )
            })
        })
        .collect()
}

pub fn options_for(p: &Project, tracks: &[usize]) -> Options {
    let name = match tracks {
        [one] => format!("{}_bip", p.tracks[*one].name),
        _ => String::new(),
    };
    Options {
        name,
        source: Source::Mute,
        bypass_effects: false,
        automation: true,
        tail: true,
        normalize: Normalize::Off,
    }
}

fn span(p: &Project, t: &Track) -> (f64, f64) {
    let start = t
        .regions
        .iter()
        .map(|r| p.region_start_beats(r))
        .fold(f64::MAX, f64::min);
    let end = t
        .regions
        .iter()
        .map(|r| p.region_end_beats(r))
        .fold(0.0, f64::max);
    (start, end)
}

/// The copy of the project that plays what goes into the new track's file. Whatever the new
/// track takes over from the original is left out of it, so nothing applies twice.
fn printed(p: &Project, track: usize, options: &Options) -> Project {
    let mut copy = export_tracks::alone(
        p,
        track,
        export_tracks::Options {
            bypass_effects: options.bypass_effects,
            automation: options.automation,
            ..export_tracks::Options::default()
        },
    );
    if let Some(t) = copy.tracks.get_mut(track) {
        t.mute = false;
        t.output = 0;
        t.vca = None;
        if options.bypass_effects {
            t.sends.clear();
        }
        if !options.automation {
            t.volume_db = 0.0;
            t.pan = 0.0;
        }
    }
    copy
}

/// Starts rendering the selected tracks into `folder`.
pub fn start(p: &Project, s: &mut ViewState, options: Options, folder: &Path) {
    if let Err(e) = std::fs::create_dir_all(folder) {
        s.status = Some(trf("Bounce failed: {}", &[&e]));
        return;
    }
    let mut taken: Vec<PathBuf> = Vec::new();
    let (mut jobs, mut tracks) = (Vec::new(), Vec::new());
    for i in selected(p, s) {
        let t = &p.tracks[i];
        let (start_beat, end_beat) = span(p, t);
        let stem = format!("{}_bip", render_queue::file_stem(&t.name));
        let path = render_queue::free_file(folder, &stem, "wav", &taken);
        taken.push(path.clone());
        let mut output = crate::bounce_output::Output::for_path(&path);
        output.normalize = options.normalize;
        jobs.push(Job {
            project: printed(p, i, &options),
            start_beat,
            end_beat,
            tail: options.tail,
            output,
            path,
        });
        tracks.push(Planned {
            index: i,
            name: t.name.clone(),
            regions: t
                .regions
                .iter()
                .map(crate::bounce::RegionContent::of)
                .collect(),
            start_beat,
        });
    }
    if jobs.is_empty() {
        return;
    }
    let queue = RenderQueue::new(jobs, render_queue::sample_rate(s));
    s.file_menu.in_place.running = Some((queue, Plan { options, tracks }));
}

fn unchanged(p: &Project, planned: &Planned) -> bool {
    p.tracks.get(planned.index).is_some_and(|t| {
        t.name == planned.name
            && t.regions.len() == planned.regions.len()
            && t.regions
                .iter()
                .zip(&planned.regions)
                .all(|(r, c)| c.matches(r))
    })
}

/// The audio track that stands in for `source`, playing `region`.
pub fn new_track(source: &Track, name: String, region: Region, options: &Options) -> Track {
    let mut t = Track::new(name, TrackKind::Audio);
    t.color = source.color;
    t.output = source.output;
    t.indent = source.indent;
    t.vca = source.vca;
    t.group = source.group;
    if options.bypass_effects {
        t.inserts.clone_from(&source.inserts);
        t.sends.clone_from(&source.sends);
    }
    if !options.automation {
        t.volume_db = source.volume_db;
        t.pan = source.pan;
        t.auto.volume.clone_from(&source.auto.volume);
        t.auto.pan.clone_from(&source.auto.pan);
    }
    t.regions.push(region);
    t
}

/// Puts `track` under track `i`, in the same VCA.
pub fn insert_below(p: &mut Project, i: usize, track: Track) {
    let vca = track.vca;
    p.tracks.insert(i + 1, track);
    p.vca_inserted(i + 1);
    // The shift above moved the new track's own entry too.
    p.tracks[i + 1].vca = match vca {
        Some(_) => p.tracks[i].vca,
        None => None,
    };
}

/// Puts the rendered files on new tracks. All or nothing.
pub fn place(
    p: &mut Project,
    plan: &Plan,
    files: &[PathBuf],
    waker: &Waker,
) -> Result<Vec<usize>, String> {
    if files.len() != plan.tracks.len() || !plan.tracks.iter().all(|t| unchanged(p, t)) {
        return Err(tr("the tracks changed during the bounce; bounce again").to_string());
    }
    let mut regions = Vec::new();
    for (planned, file) in plan.tracks.iter().zip(files) {
        let audio = prowave_engine::AudioFile::open(file).map_err(|e| e.to_string())?;
        let audio = prowave_document::import::audio_region(audio, waker);
        let start_bar = p.beats_to_bar(planned.start_beat);
        let len_bars = crate::bounce_regions::bars_of(p, planned.start_beat, &audio.file);
        let name = file
            .file_stem()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        regions.push(Region::from_audio(
            &name,
            (start_bar + 1.0) as f32,
            len_bars,
            audio,
        ));
    }
    // From the last track up, so the indices of those still to do do not move.
    let mut added = Vec::new();
    for (planned, region) in plan.tracks.iter().zip(regions).rev() {
        let i = planned.index;
        let typed = plan.options.name.trim();
        let name = if plan.tracks.len() == 1 && !typed.is_empty() {
            typed.to_string()
        } else {
            format!("{}_bip", planned.name)
        };
        let track = new_track(&p.tracks[i], name, region, &plan.options);
        insert_below(p, i, track);
        for a in &mut added {
            *a += 1;
        }
        let mut new_at = i + 1;
        match plan.options.source {
            Source::Leave => {}
            Source::Mute => p.tracks[i].mute = true,
            Source::Delete => {
                p.tracks.remove(i);
                p.vca_removed(i);
                for a in &mut added {
                    *a -= 1;
                }
                new_at = i;
            }
        }
        added.push(new_at);
    }
    added.reverse();
    p.selected_track = added.first().copied().unwrap_or(0);
    p.song_rev = p.song_rev.wrapping_add(1);
    Ok(added)
}

/// Moves the renders on and, once they are done, puts their files in the project.
pub fn poll(p: &mut Project, s: &mut ViewState, waker: &Waker) {
    let Some(end) = s
        .file_menu
        .in_place
        .running
        .as_mut()
        .and_then(|(queue, _)| queue.poll())
    else {
        return;
    };
    let Some((_, plan)) = s.file_menu.in_place.running.take() else {
        return;
    };
    s.status = Some(match end {
        End::Done(files) => match place(p, &plan, &files, waker) {
            Ok(added) => {
                s.tracks.clear_selection();
                s.tracks.track_extra = added.iter().skip(1).copied().collect();
                trf("bounced {} tracks in place", &[&added.len()])
            }
            Err(e) => trf("Bounce failed: {}", &[&e]),
        },
        End::Cancelled => tr("Bounce cancelled.").into(),
        End::Failed(e) => trf("Bounce failed: {}", &[&e]),
    });
}

/// Cancel in the progress window: dropping the queue stops the render.
pub fn cancel(s: &mut ViewState) {
    if s.file_menu.in_place.running.take().is_some() {
        s.status = Some(tr("Bounce cancelled.").into());
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && !selected(p, s).is_empty(),
    apply: |_, p, s| s.file_menu.in_place.dialog = Some(options_for(p, &selected(p, s))),
    window: Some(WindowId::BounceTracks),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod window_tests;
