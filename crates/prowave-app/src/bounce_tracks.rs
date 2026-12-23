//! File > Bounce > Tracks in Place… (Logic's Bounce Track in Place, also in the Mix menu):
//! renders each selected track to audio on a new audio track below it, and leaves, mutes or
//! deletes the original. The render is offline; nothing changes unless every file was written.
use crate::egui_edge::ContextWaker;
use crate::export_tracks;
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::{Project, Region, Track, TrackKind};
use crate::output_ui::normalize_name;
use crate::render_queue::{self, End, Job, RenderQueue};
use crate::waker::Waker;
use crate::UiState;
use prowave_export::Normalize;
use std::path::{Path, PathBuf};

const LABELS: &[&str] = &["Tracks in Place…"];

#[derive(Default)]
pub(crate) struct State {
    dialog: Option<Options>,
    running: Option<(RenderQueue, Plan)>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some() || self.running.is_some()
    }

    pub(crate) fn running(&self) -> bool {
        self.running.is_some()
    }
}

/// What happens to the track that was bounced.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Source {
    Leave,
    Mute,
    Delete,
}

#[derive(Clone)]
pub(crate) struct Options {
    /// The new track's name; used when one track is bounced.
    pub name: String,
    pub source: Source,
    pub bypass_effects: bool,
    pub automation: bool,
    /// Render on until what rings after the last region has died away.
    pub tail: bool,
    pub normalize: Normalize,
}

struct Plan {
    options: Options,
    tracks: Vec<Planned>,
}

struct Planned {
    index: usize,
    name: String,
    /// What the track held, to see at the end that it still does.
    regions: Vec<crate::bounce::RegionContent>,
    start_beat: f64,
}

/// The selected tracks that can be rendered.
fn selected(p: &Project, s: &UiState) -> Vec<usize> {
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

fn options_for(p: &Project, tracks: &[usize]) -> Options {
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

fn start(p: &Project, s: &mut UiState, options: Options, folder: &Path) {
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
pub(crate) fn new_track(source: &Track, name: String, region: Region, options: &Options) -> Track {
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
pub(crate) fn insert_below(p: &mut Project, i: usize, track: Track) {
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
fn place(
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
        let audio = crate::import::audio_region(audio, waker);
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

fn poll(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some((queue, _)) = s.file_menu.in_place.running.as_mut() else {
        return;
    };
    let end = queue.poll();
    let cancel =
        end.is_none() && crate::render_queue::window(&queue, ctx, tr("Bouncing tracks in place"));
    if cancel {
        s.file_menu.in_place.running = None;
        s.status = Some(tr("Bounce cancelled.").into());
        return;
    }
    let Some(end) = end else {
        return;
    };
    let Some((_, plan)) = s.file_menu.in_place.running.take() else {
        return;
    };
    s.status = Some(match end {
        End::Done(files) => match place(p, &plan, &files, &ctx.waker()) {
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

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(ctx, p, s);
    let Some(mut o) = s.file_menu.in_place.dialog.clone() else {
        return;
    };
    let count = selected(p, s).len();
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("bounce-in-place")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr("Bounce Tracks in Place"));
        ui.add_space(6.0);
        if count == 1 {
            ui.horizontal(|ui| {
                ui.label(tr("Name"));
                ui.text_edit_singleline(&mut o.name);
            });
        } else {
            ui.label(trf("{} tracks will be bounced.", &[&count]));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Source"));
            ui.radio_value(&mut o.source, Source::Leave, tr("Leave"));
            ui.radio_value(&mut o.source, Source::Mute, tr("Mute"));
            ui.radio_value(&mut o.source, Source::Delete, tr("Delete"));
        });
        ui.checkbox(&mut o.bypass_effects, tr("Bypass effect plug-ins"));
        ui.checkbox(&mut o.automation, tr("Include volume/pan automation"));
        ui.checkbox(&mut o.tail, tr("Include audio tail"));
        ui.horizontal(|ui| {
            ui.label(tr("Normalize"));
            normalize_combo(ui, &mut o.normalize);
        });
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui
                .add_enabled(count > 0, egui::Button::new(tr("OK")))
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.in_place.dialog = Some(o.clone());
    if cancel || modal.should_close() {
        s.file_menu.in_place.dialog = None;
    } else if go {
        s.file_menu.in_place.dialog = None;
        start(p, s, o, &crate::project_io::bounces_dir());
    }
}

/// The Normalize pop-up menu of the in-place windows.
pub(crate) fn normalize_combo(ui: &mut egui::Ui, normalize: &mut Normalize) {
    egui::ComboBox::from_id_salt("in-place-normalize")
        .selected_text(normalize_name(*normalize))
        .show_ui(ui, |ui| {
            for one in [Normalize::Off, Normalize::OverloadProtection, Normalize::On] {
                ui.selectable_value(normalize, one, normalize_name(one));
            }
        });
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && !selected(p, s).is_empty(),
    apply: |_, p, s| s.file_menu.in_place.dialog = Some(options_for(p, &selected(p, s))),
    window: Some(WindowId::BounceTracks),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::Note;

    fn song() -> Project {
        let mut p = Project::empty();
        let mut region = Region {
            name: "r".into(),
            start_bar: 2.0,
            len_bars: 1.0,
            notes: vec![Note {
                start: 0.0,
                len: 1.0,
                pitch: 60,
                vel: 100,
                ..Default::default()
            }],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: Default::default(),
            auto: Default::default(),
            generated: None,
            aria: None,
            extra: Default::default(),
        };
        p.tracks[0].regions = vec![region.clone()];
        p.tracks[0].name = "Keys".into();
        p.tracks[0].volume_db = -6.0;
        p.tracks[0].pan = 0.5;
        let t = p.add_track(TrackKind::Instrument);
        region.start_bar = 1.0;
        p.tracks[t].regions = vec![region];
        p.selected_track = 0;
        p
    }

    fn bounce(p: &mut Project, s: &mut UiState, options: Options, dir: &Path) {
        start(p, s, options, dir);
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        while s.file_menu.in_place.running() {
            h.frame(vec![], |ui| poll(&ui.ctx().clone(), p, s));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_new_audio_track_below_holds_the_bounce_and_the_source_is_muted() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = (song(), UiState::new());
        crate::menus::apply("Tracks in Place…", &mut p, &mut s);
        assert!(s.file_menu.in_place.is_open());
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        let mut options = options_for(&p, &[0]);
        assert_eq!(options.name, "Keys_bip");
        options.name = "Printed keys".into();
        bounce(&mut p, &mut s, options, dir.path());

        assert_eq!(p.tracks.len(), 3, "{:?}", s.status);
        let new = &p.tracks[1];
        assert_eq!(
            (new.name.as_str(), new.kind),
            ("Printed keys", TrackKind::Audio)
        );
        assert_eq!((new.volume_db, new.pan), (0.0, 0.0), "printed in the file");
        assert!(p.tracks[0].mute && p.selected_track == 1);
        let region = &new.regions[0];
        assert_eq!(region.start_bar, 2.0, "where the original region was");
        assert!(
            region.len_bars > 0.25 && region.len_bars < 2.0,
            "the region and its release: {}",
            region.len_bars
        );
        let audio = region.audio.as_ref().unwrap();
        assert!(audio.file.path.starts_with(dir.path()));
        let peak = audio
            .file
            .read_stereo()
            .unwrap()
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.001);
    }

    #[test]
    fn without_automation_the_fader_moves_to_the_new_track_and_the_source_can_go() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = (song(), UiState::new());
        s.tracks.track_extra = vec![1];
        assert_eq!(selected(&p, &s), [0, 1]);
        let mut options = options_for(&p, &[0, 1]);
        options.source = Source::Delete;
        options.automation = false;
        options.tail = false;
        options.normalize = Normalize::On;
        bounce(&mut p, &mut s, options, dir.path());

        assert_eq!(p.tracks.len(), 2, "{:?}", s.status);
        assert!(p.tracks.iter().all(|t| t.kind == TrackKind::Audio));
        assert_eq!(p.tracks[0].name, "Keys_bip");
        assert_eq!((p.tracks[0].volume_db, p.tracks[0].pan), (-6.0, 0.5));
        assert_eq!(
            p.tracks[0].regions[0].len_bars, 1.0,
            "cut at the region's end"
        );
        let audio = p.tracks[0].regions[0].audio.as_ref().unwrap();
        let samples = audio.file.read_stereo().unwrap();
        let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 1e-3, "normalized: {peak}");
        assert_eq!(s.tracks.selected_tracks(&p), [0, 1]);
    }

    #[test]
    fn a_track_changed_meanwhile_is_left_alone() {
        let (mut p, s) = (song(), UiState::new());
        let plan = Plan {
            options: options_for(&p, &[0]),
            tracks: vec![Planned {
                index: 0,
                name: "Keys".into(),
                regions: Vec::new(),
                start_beat: 0.0,
            }],
        };
        assert_eq!(selected(&p, &s), [0]);
        let files = [PathBuf::from("/nowhere.wav")];
        assert!(place(&mut p, &plan, &files, &Waker::default()).is_err());
        assert_eq!(p.tracks.len(), 2);
    }
}
