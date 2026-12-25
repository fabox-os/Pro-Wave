//! Logic Pro's Convert to New Sampler Track: the selected audio regions become the zones of a
//! Sampler on a new instrument track, one key each from C1 up, with a MIDI region that plays
//! them where the regions were. The audio regions stay, muted, so nothing sounds twice.
use crate::i18n::tr;
use crate::instruments::mapping::Mapping;
use crate::instruments::mapping::ZoneDef;
use crate::model::Note;
pub use crate::model::Project;
use crate::model::Region;
use crate::model::SamplerUse;
pub use crate::model::TrackKind;
use crate::sampler_load::SamplerSource;
use crate::tracks_area::TracksView;
use std::sync::Arc;

/// C1, where Logic puts the first slice.
const FIRST_KEY: u8 = 36;
/// The most regions that fit on the keys.
const MOST: usize = 128 - FIRST_KEY as usize;

/// The selected regions with audio, earliest first.
fn chosen(p: &Project, v: &TracksView) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = v
        .selection()
        .into_iter()
        .filter(|&(t, r)| {
            p.tracks
                .get(t)
                .and_then(|t| t.regions.get(r))
                .is_some_and(|r| r.audio.is_some())
        })
        .collect();
    let start = |&(t, r): &(usize, usize)| p.region_start_beats(&p.tracks[t].regions[r]);
    all.sort_by(|a, b| start(a).total_cmp(&start(b)));
    all.truncate(MOST);
    all
}

/// Whether there is anything to convert.
pub fn can_convert(p: &Project, v: &TracksView) -> bool {
    !chosen(p, v).is_empty()
}

/// The zone that plays what `region` plays, on `key`.
fn zone(region: &Region, key: u8) -> Option<ZoneDef> {
    let a = region.audio.as_ref()?;
    let (start, len) = a.part();
    let frame = |f: u64| u32::try_from(f).unwrap_or(u32::MAX);
    let mut zone = ZoneDef::new(a.file.path.clone());
    (zone.key_low, zone.key_high, zone.root_key) = (key, key, key);
    zone.pitch_track = false;
    zone.start = frame(start);
    zone.end = frame(start + len);
    zone.volume_db = region.params.gain_db;
    zone.reverse = region.params.reverse;
    Some(zone)
}

/// Makes the new track. Returns its index.
pub fn convert(p: &mut Project, v: &mut TracksView) -> Option<usize> {
    let from = chosen(p, v);
    let &(first_track, first) = from.first()?;
    let regions: Vec<Region> = from
        .iter()
        .map(|&(t, r)| p.tracks[t].regions[r].clone())
        .collect();
    let base = p.region_start_beats(&regions[0]);
    let end = regions
        .iter()
        .map(|r| p.region_end_beats(r))
        .fold(base, f64::max);
    let name = p.tracks[first_track].regions[first].name.clone();

    let mut mapping = Mapping::default();
    let mut notes = Vec::new();
    for (i, region) in regions.iter().enumerate() {
        let key = FIRST_KEY + i as u8;
        mapping.zones.extend(zone(region, key));
        notes.push(Note {
            start: (p.region_start_beats(region) - base) as f32,
            len: p.region_len_beats(region) as f32,
            pitch: key,
            vel: 127,
            ..Default::default()
        });
    }
    mapping.sanitize();
    let mut sampler = SamplerUse::new(SamplerSource::Custom(name.clone()));
    sampler.edit = Some(Arc::new(mapping));

    let t = p.add_track(TrackKind::Instrument);
    crate::instruments::set_sampler(p, t, sampler);
    p.tracks[t].name = format!("{name} {}", tr("Sampler"));
    let start_bar = p.beats_to_bar(base) as f32 + 1.0;
    let len_bars = (p.beats_to_bar(end) - p.beats_to_bar(base)) as f32;
    let r = p.add_midi_region(t, start_bar, len_bars)?;
    p.tracks[t].regions[r].notes = notes;
    p.tracks[t].regions[r].name = name;
    for (t, r) in from {
        p.tracks[t].regions[r].params.mute = true;
    }
    p.selected_track = t;
    v.select_only(t, r);
    p.song_rev += 1;
    Some(t)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn regions_become_zones_played_where_they_were() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("break.wav");
        prowave_engine::write_wav(&path, &vec![0.2; 48_000 * 2 * 2], 48_000).unwrap();
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        let mut audio = crate::audio_takes::region_of(file);
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Audio);
        let mut late = Region::from_audio("late", 3.0, 0.5, audio.clone());
        late.params.gain_db = -6.0;
        (audio.start_frame, audio.len_frames) = (12_000, Some(24_000));
        let early = Region::from_audio("early", 2.0, 0.25, audio);
        p.tracks[t].regions = vec![late, early];
        let mut v = TracksView::default();
        assert!(!can_convert(&p, &v));
        v.select_many(&[(t, 0), (t, 1)]);
        let new = convert(&mut p, &mut v).unwrap();

        let track = &p.tracks[new];
        let region = &track.regions[0];
        assert_eq!((region.start_bar, region.len_bars), (2.0, 1.5));
        let heard: Vec<(u8, f32, f32)> = region
            .notes
            .iter()
            .map(|n| (n.pitch, n.start, n.len))
            .collect();
        assert_eq!(heard, [(36, 0.0, 1.0), (37, 4.0, 2.0)]);
        let mapping = track.sampler.as_ref().unwrap().edit.as_ref().unwrap();
        let zones: Vec<(u8, u32, u32, f32)> = mapping
            .zones
            .iter()
            .map(|z| (z.root_key, z.start, z.end, z.volume_db))
            .collect();
        assert_eq!(zones, [(36, 12_000, 36_000, 0.0), (37, 0, 96_000, -6.0)]);
        assert!(p.tracks[t].regions.iter().all(|r| r.params.mute));
    }
}
