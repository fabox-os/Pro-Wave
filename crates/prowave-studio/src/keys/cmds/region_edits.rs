//! Commands on the selected regions and tracks that need more than one step.
use super::common::selection;
use super::Reg;
use crate::arrangement_ripple::rearrange;
use crate::arrangement_ripple::Piece;
use crate::i18n::tr;
use crate::i18n::trf;
use crate::keys::command::Command;
use crate::keys::command::Scope;
pub use crate::model::Project;
use crate::model::Region;
use crate::project_audio::ops::write_part;
use crate::project_audio::Request;
use crate::ViewState;
use prowave_engine::AudioFile;
use prowave_engine::FlexMode;

/// Quieter than this (about -48 dB) is silence for Remove Silence.
const SILENCE: f32 = 0.004;
/// The shortest silence that splits a region, in seconds.
const MIN_GAP: f64 = 0.1;
/// The most pieces Remove Silence makes of one region.
const MOST_PIECES: usize = 512;
/// The longest region Remove Silence reads, in seconds.
const MOST_SECONDS: f64 = 3_600.0;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Regions", Scope::Tracks);
    reg.cmd(
        "transport.locators_rounded",
        "Set Rounded Locators by Selection and Enable Cycle",
        rounded_locators,
    );
    reg.cmd(
        "region.recorded_position",
        "Move Region to Recorded Position",
        recorded_position,
    );
    reg.cmd(
        "section.cut_selected",
        "Cut Sections of Selected Arrangement Markers",
        cut_section,
    );
    reg.cmd("track.flex", "Flex On/Off", toggle_flex);
    reg.cmd(
        "region.new_files",
        "Convert Regions to New Audio Files",
        new_files,
    );
    reg.cmd(
        "region.remove_silence",
        "Remove Silence from Audio Region",
        remove_silence,
    );
    reg.cmd("pool.reveal", "Show Audio File in File Manager", |p, s| {
        with_audio_file(p, s, Request::Reveal)
    });
    reg.cmd(
        "pool.external_editor",
        "Open in External Sample Editor",
        |p, s| with_audio_file(p, s, Request::OpenExternal),
    );
    reg.cmd("view.wave_in", "Waveform Vertical Zoom In", |_, s| {
        s.tracks.tools.step_wave(true)
    })
    .repeats();
    reg.cmd("view.wave_out", "Waveform Vertical Zoom Out", |_, s| {
        s.tracks.tools.step_wave(false)
    })
    .repeats();
    reg.cmd(
        "view.single_global",
        "Show Single Global Track On/Off",
        |_, s| crate::global_tracks::toggle_single(s),
    );
    reg.cmd("library.search", "Search in Library", |_, s| {
        s.show_library = true;
        s.library.focus_search = true;
    });
}

fn rounded_locators(p: &mut Project, s: &mut ViewState) {
    let picked = selection(p, s);
    let bars = |(t, r): (usize, usize)| {
        let region = &p.tracks[t].regions[r];
        (
            p.beats_to_bar(p.region_start_beats(region)),
            p.beats_to_bar(p.region_end_beats(region)),
        )
    };
    let span = picked.into_iter().map(bars);
    if let Some((from, to)) = span.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
        let (from, to) = ((from + 1e-4).floor(), (to - 1e-4).ceil());
        p.cycle_start = p.bar_to_beats(from);
        p.cycle_end = p.bar_to_beats(to);
        p.cycle = true;
    }
}

fn recorded_position(p: &mut Project, s: &mut ViewState) {
    let mut moved = false;
    for (t, r) in selection(p, s) {
        let region = &mut p.tracks[t].regions[r];
        if let Some(bar) = region.extra.recorded_bar {
            moved |= (region.start_bar - bar).abs() > 1e-4;
            region.start_bar = bar;
        }
    }
    if moved {
        p.song_rev += 1;
    } else {
        s.status = Some(tr("Nothing recorded to move back").into());
    }
}

fn cut_section(p: &mut Project, s: &mut ViewState) {
    let chosen = s.arrangement.selected.and_then(|i| p.arrangement.get(i));
    let Some((start, end)) = chosen.map(|x| (x.start_bar, x.end_bar())) else {
        s.status = Some(tr("Select an arrangement marker first").into());
        return;
    };
    rearrange(p, &[Piece(0, start)], end);
    s.arrangement.selected = None;
}

/// Flex Time on the selected track's audio regions, or off again when any has it.
fn toggle_flex(p: &mut Project, _: &mut ViewState) {
    let t = p.selected_track;
    let Some(track) = p.tracks.get(t) else { return };
    let audio: Vec<(usize, bool)> = track
        .regions
        .iter()
        .enumerate()
        .filter_map(|(r, region)| Some((r, region.audio.as_ref()?.flex.is_some())))
        .collect();
    let on = audio.iter().any(|&(_, flexed)| flexed);
    for (r, flexed) in audio {
        if !on {
            crate::flex_edit::set_mode(p, t, r, FlexMode::Monophonic);
        } else if flexed {
            crate::flex_edit::remove(p, t, r, &crate::waker::Waker::default());
        }
    }
}

/// The part of the file a plain audio region plays, or nothing for other regions.
fn plain_part(region: &Region) -> Option<(&std::path::Path, u64, u64)> {
    let a = region.audio.as_ref()?;
    let (start, len) = a.part();
    (a.flex.is_none() && region.folder.is_none()).then_some((a.file.path.as_path(), start, len))
}

/// Each selected audio region gets a file of its own, holding what it plays.
fn new_files(p: &mut Project, s: &mut ViewState) {
    let dir = crate::project_io::session_media_dir().join("converted");
    let mut done = 0;
    for (t, r) in selection(p, s) {
        let region = &p.tracks[t].regions[r];
        let Some((path, start, len)) = plain_part(region) else {
            continue;
        };
        let name = region.name.replace(['/', '\\'], "-");
        let Some(file) = write_part(path, &dir, &name, start, start + len) else {
            continue;
        };
        let fresh = crate::import::audio_region(file, &crate::waker::Waker::default());
        if let Some(a) = p.tracks[t].regions[r].audio.as_mut() {
            (a.file, a.peaks) = (fresh.file, fresh.peaks);
            (a.start_frame, a.len_frames, a.follow) = (0, None, None);
            done += 1;
        }
    }
    s.status = Some(trf("Converted {} regions", &[&done]));
    if done > 0 {
        p.song_rev += 1;
    }
}

/// The stretches of interleaved stereo `pcm` that are not silence, as `(first, end)` frames.
fn sounding(pcm: &[f32], rate: u32) -> Vec<(usize, usize)> {
    let window = (rate as usize / 100).max(1);
    let gap = (MIN_GAP * f64::from(rate)) as usize;
    let mut found: Vec<(usize, usize)> = Vec::new();
    for (i, block) in pcm.chunks(window * 2).enumerate() {
        if block.iter().all(|x| x.abs() < SILENCE) {
            continue;
        }
        let (first, end) = (i * window, i * window + block.len() / 2);
        let full = found.len() >= MOST_PIECES;
        match found.last_mut() {
            Some(last) if full || first < last.1 + gap => last.1 = end,
            _ => found.push((first, end)),
        }
    }
    found
}

/// Splits each selected audio region at its silences and leaves them out.
fn remove_silence(p: &mut Project, s: &mut ViewState) {
    let mut picked = selection(p, s);
    // Later regions first, so taking one out leaves the earlier places.
    picked.sort_unstable_by(|a, b| b.cmp(a));
    let mut made = 0;
    for (t, r) in picked {
        let region = p.tracks[t].regions[r].clone();
        let Some((path, start, len)) = plain_part(&region) else {
            continue;
        };
        let Ok(file) = AudioFile::open(path) else {
            continue;
        };
        let rate = file.sample_rate.max(1);
        let Ok(Some(pcm)) = file.read_stereo_up_to(MOST_SECONDS, |_, _| true) else {
            continue;
        };
        let frames = pcm.len() / 2;
        let from = usize::try_from(start).unwrap_or(frames).min(frames);
        let to = usize::try_from(start + len).unwrap_or(frames).min(frames);
        let pieces = sounding(&pcm[from * 2..to * 2], rate);
        if pieces == [(0, to - from)] || pieces.is_empty() {
            continue;
        }
        let map = p.tempo_map();
        let origin = map.seconds_at(p.region_start_beats(&region));
        let bar_of =
            |frame: usize| p.beats_to_bar(map.beat_at(origin + frame as f64 / f64::from(rate)));
        let cut: Vec<Region> = pieces
            .iter()
            .map(|&(first, end)| {
                let mut piece = region.clone();
                piece.extra = Default::default();
                let (at, until) = (bar_of(first), bar_of(end));
                (piece.start_bar, piece.len_bars) = (at as f32 + 1.0, (until - at) as f32);
                if let Some(a) = piece.audio.as_mut() {
                    a.start_frame = start + first as u64;
                    a.len_frames = Some((end - first) as u64);
                }
                piece
            })
            .collect();
        made += cut.len();
        p.tracks[t].regions.splice(r..=r, cut);
    }
    s.tracks.clear_selection();
    s.status = Some(trf("Remove Silence made {} regions", &[&made]));
    if made > 0 {
        p.song_rev += 1;
    }
}

/// Asks the Project Audio window for `request` on the file of the first selected audio region.
fn with_audio_file(p: &mut Project, s: &mut ViewState, request: Request) {
    let path = selection(p, s).into_iter().find_map(|(t, r)| {
        let a = p.tracks[t].regions[r].audio.as_ref()?;
        Some(crate::flex_edit::recording_path(a).to_path_buf())
    });
    match path {
        Some(path) => {
            s.browser.project_audio.selected = vec![path];
            s.browser.project_audio.request = Some(request);
        }
        None => s.status = Some(tr("Select an audio region first").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::waker::Waker;

    #[test]
    fn silence_is_found_between_the_sounds() {
        let mut pcm = vec![0.0; 16_000];
        pcm[..2_000].fill(0.5);
        pcm[10_000..12_000].fill(0.5);
        assert_eq!(sounding(&pcm, 8_000), [(0, 1_040), (4_960, 6_000)]);
    }

    #[test]
    fn a_region_is_cut_at_its_silences_and_gets_its_own_file() {
        let dir = std::env::temp_dir().join(format!("prowave-silence-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut pcm = vec![0.0f32; 48_000];
        pcm[..4_000].fill(0.5);
        pcm[40_000..].fill(0.5);
        let path = dir.join("two.wav");
        prowave_engine::write_wav(&path, &pcm, 8_000).unwrap();
        let mut p = Project::empty();
        let mut s = ViewState::new();
        crate::import::import_audio(&mut p, &path, &Waker::default()).unwrap();
        let t = p.tracks.len() - 1;
        s.tracks.select_only(t, 0);
        remove_silence(&mut p, &mut s);
        assert_eq!(p.tracks[t].regions.len(), 2);
        let second = &p.tracks[t].regions[1];
        assert_eq!(second.audio.as_ref().unwrap().start_frame, 20_000);
        assert!(second.start_bar > 2.0, "it starts 2.5 seconds later");
        s.tracks.select_only(t, 1);
        new_files(&mut p, &mut s);
        let a = p.tracks[t].regions[1].audio.as_ref().unwrap();
        assert_eq!((a.start_frame, a.file.frames), (0, 4_000));
    }
}
