//! Where the files of [`super`] go: the rendered regions, on new tracks, in place of the ones
//! rendered, or joined into one.
use super::{bars_of, Destination, Options, Plan, Planned};
use crate::bounce_tracks::{self, Source};
use crate::i18n::tr;
use crate::model::{Project, Region};
use crate::waker::Waker;
use std::path::{Path, PathBuf};

fn unchanged(p: &Project, planned: &Planned) -> bool {
    p.tracks.get(planned.track).is_some_and(|t| {
        t.name == planned.track_name
            && planned
                .regions
                .iter()
                .all(|(i, content)| t.regions.get(*i).is_some_and(|r| content.matches(r)))
    })
}

/// The audio region that plays `file` from where `planned` started, as long as the file.
fn audio_region(
    p: &Project,
    planned: &Planned,
    file: &Path,
    waker: &Waker,
) -> Result<Region, String> {
    let audio = prowave_engine::AudioFile::open(file).map_err(|e| e.to_string())?;
    let len_bars = bars_of(p, planned.start_beat, &audio);
    let audio = prowave_document::import::audio_region(audio, waker);
    let start_bar = (p.beats_to_bar(planned.start_beat) + 1.0) as f32;
    let mut region = Region::from_audio(&planned.name, start_bar, len_bars, audio);
    let source = planned
        .regions
        .first()
        .and_then(|(i, _)| p.tracks.get(planned.track)?.regions.get(*i));
    region.params.color = source.and_then(|r| r.params.color);
    Ok(region)
}

fn sort_regions(regions: &mut [Region]) {
    regions.sort_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
}

/// Puts the rendered files where the plan says, and returns the new regions. All or nothing.
pub(super) fn place(
    p: &mut Project,
    plan: &Plan,
    files: &[PathBuf],
    waker: &Waker,
) -> Result<Vec<(usize, usize)>, String> {
    let planned: Vec<&Planned> = match plan {
        Plan::InPlace { regions, .. } => regions.iter().collect(),
        Plan::Join(one) => vec![one],
    };
    if files.len() != planned.len() || !planned.iter().all(|one| unchanged(p, one)) {
        return Err(tr("the tracks changed during the bounce; bounce again").to_string());
    }
    let made: Vec<Region> = planned
        .iter()
        .zip(files)
        .map(|(one, file)| audio_region(p, one, file, waker))
        .collect::<Result<_, _>>()?;
    let added = match plan {
        Plan::InPlace { options, .. } if options.destination == Destination::NewTrack => {
            on_new_tracks(p, options, &planned, made)
        }
        Plan::InPlace { .. } => {
            // Each takes the index of the one it was rendered from.
            let mut added = Vec::new();
            for (one, mut region) in planned.iter().zip(made) {
                let Some(index) = one.regions.first().map(|(i, _)| *i) else {
                    continue;
                };
                let slot = &mut p.tracks[one.track].regions[index];
                // Its automation was not rendered, so it stays.
                region.auto = slot.auto.clone();
                *slot = region;
                added.push((one.track, index));
            }
            added
        }
        Plan::Join(one) => {
            let auto = joined_automation(p, one);
            let t = &mut p.tracks[one.track];
            let mut gone: Vec<usize> = one.regions.iter().map(|(i, _)| *i).collect();
            gone.sort_unstable();
            for i in gone.into_iter().rev() {
                t.regions.remove(i);
            }
            let mut made = made;
            made.iter_mut().for_each(|r| r.auto = auto.clone());
            let start = made[0].start_bar;
            t.regions.extend(made);
            sort_regions(&mut t.regions);
            let at = t.regions.iter().position(|r| r.start_bar == start);
            at.map(|r| (one.track, r)).into_iter().collect()
        }
    };
    p.song_rev = p.song_rev.wrapping_add(1);
    Ok(added)
}

/// One new audio track below each source track, holding the bounces of its regions.
fn on_new_tracks(
    p: &mut Project,
    options: &Options,
    planned: &[&Planned],
    mut made: Vec<Region>,
) -> Vec<(usize, usize)> {
    let as_tracks = bounce_tracks::Options {
        name: String::new(),
        source: options.source,
        bypass_effects: options.bypass_effects,
        automation: options.automation,
        tail: options.tail,
        normalize: options.normalize,
    };
    // The plan is in track order: take the groups from the last track up, so that the indices
    // of those still to do do not move.
    let mut added: Vec<(usize, usize)> = Vec::new();
    let mut end = planned.len();
    while end > 0 {
        let track = planned[end - 1].track;
        let first = planned[..end]
            .iter()
            .position(|one| one.track == track)
            .unwrap_or(end - 1);
        let mut regions = made.split_off(first);
        for (one, region) in planned[first..end].iter().zip(&mut regions) {
            let source = one
                .regions
                .first()
                .and_then(|(i, _)| p.tracks[track].regions.get(*i));
            if let (false, Some(source)) = (options.automation, source) {
                region.auto = source.auto.clone();
            }
        }
        let mut indices: Vec<usize> = planned[first..end]
            .iter()
            .flat_map(|one| one.regions.iter().map(|(i, _)| *i))
            .collect();
        indices.sort_unstable();
        match options.source {
            Source::Leave => {}
            Source::Mute => {
                for &i in &indices {
                    p.tracks[track].regions[i].params.mute = true;
                }
            }
            Source::Delete => {
                for &i in indices.iter().rev() {
                    p.tracks[track].regions.remove(i);
                }
            }
        }
        sort_regions(&mut regions);
        let count = regions.len();
        let name = format!("{}_bip", planned[first].track_name);
        let mut rest = regions.into_iter();
        let Some(head) = rest.next() else {
            break;
        };
        let mut new = bounce_tracks::new_track(&p.tracks[track], name, head, &as_tracks);
        new.regions.extend(rest);
        bounce_tracks::insert_below(p, track, new);
        for (t, _) in &mut added {
            *t += 1;
        }
        added.splice(0..0, (0..count).map(|r| (track + 1, r)));
        end = first;
    }
    added
}

/// The automation of the regions that are joined, at their places in the joined one: it was
/// not rendered into the file.
fn joined_automation(
    p: &Project,
    one: &Planned,
) -> prowave_document::region_automation::RegionAuto {
    let mut sources: Vec<&Region> = one
        .regions
        .iter()
        .filter_map(|(i, _)| p.tracks.get(one.track)?.regions.get(*i))
        .collect();
    sources.sort_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
    let mut auto = prowave_document::region_automation::RegionAuto::default();
    for r in sources {
        auto.join(&r.auto, p.region_start_beats(r) - one.start_beat);
    }
    auto
}
