use super::*;
use crate::{NoteDoc, RegionDoc, TempoChangeDoc, TrackDoc, TrackKindDoc};
use roxmltree::{Document, Node, ParsingOptions};
use std::{collections::HashMap, fs::File, io::Read};
use zip::ZipArchive;

type N<'a, 'i> = Node<'a, 'i>;
fn child<'a, 'i>(n: N<'a, 'i>, tag: &str) -> Option<N<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(tag))
}
fn attr(n: N<'_, '_>, key: &str) -> Result<f64> {
    n.attribute(key)
        .ok_or_else(|| format!("missing {key}"))?
        .parse::<f64>()
        .map_err(|_| format!("invalid {key}"))
}
fn maybe(n: N<'_, '_>, key: &str, default: f64) -> Result<f64> {
    if n.attribute(key).is_some() {
        attr(n, key)
    } else {
        Ok(default)
    }
}
fn boolean(n: N<'_, '_>, key: &str, default: bool) -> Result<bool> {
    match n.attribute(key) {
        None => Ok(default),
        Some("true" | "1") => Ok(true),
        Some("false" | "0") => Ok(false),
        _ => Err(format!("invalid boolean {key}")),
    }
}
fn signature(n: N<'_, '_>) -> Result<(u8, u8)> {
    let parse = |k| {
        n.attribute(k)
            .and_then(|v| v.parse::<u8>().ok())
            .ok_or_else(|| format!("invalid meter {k}"))
    };
    let sig = (parse("numerator")?, parse("denominator")?);
    sig_len(sig)?;
    Ok(sig)
}
fn beats(n: N<'_, '_>, key: &str) -> bool {
    n.attribute(key).is_none_or(|u| u == "beats")
}
fn color(n: N<'_, '_>) -> Option<[u8; 3]> {
    let hex = n.attribute("color")?.strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    Some([
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ])
}
fn gain(n: N<'_, '_>) -> Result<f64> {
    match n.attribute("unit") {
        Some("linear") => bounded(attr(n, "value")?, 0.0, 1.0e6, "gain"),
        Some("decibel") => {
            Ok(10.0_f64.powf(bounded(attr(n, "value")?, -600.0, 120.0, "volume dB")? / 20.0))
        }
        _ => Err("unrecognized volume unit".into()),
    }
}
fn transport(root: N<'_, '_>, doc: &mut ProjectDoc) -> Result<()> {
    if let Some(t) = child(root, "Transport") {
        if let Some(n) = child(t, "Tempo") {
            if n.attribute("unit") != Some("bpm") {
                return Err("unsupported tempo unit".into());
            }
            doc.tempo = bounded(attr(n, "value")?, 5.0, 990.0, "tempo")? as f32;
        }
        if let Some(n) = child(t, "TimeSignature") {
            doc.sig = signature(n)?;
        }
    }
    let Some(a) = child(root, "Arrangement") else {
        return Ok(());
    };
    if let Some(n) = child(a, "TempoAutomation") {
        if !beats(n, "timeUnit") || !n.attribute("unit").is_none_or(|u| u == "bpm") {
            return Err("tempo automation must be in beats and BPM".into());
        }
        let mut last = -1.0;
        for p in n.children().filter(|p| p.has_tag_name("RealPoint")) {
            let beat = bounded(attr(p, "time")?, 0.0, MAX_BEATS, "tempo point")?;
            if beat <= last {
                return Err("unordered or duplicate tempo points".into());
            }
            let bpm = bounded(attr(p, "value")?, 5.0, 990.0, "tempo")? as f32;
            let ramp = match p.attribute("interpolation").unwrap_or("hold") {
                "hold" => false,
                "linear" => true,
                _ => return Err("unsupported tempo interpolation".into()),
            };
            if beat == 0.0 {
                doc.tempo = bpm;
                doc.tempo_ramp = ramp;
            } else {
                doc.tempo_changes.push(TempoChangeDoc { beat, bpm, ramp });
            }
            last = beat;
        }
    }
    if let Some(n) = child(a, "TimeSignatureAutomation") {
        if !beats(n, "timeUnit") {
            return Err("meter automation must be in beats".into());
        }
        let (mut last, mut bar, mut len) = (0.0, 1.0, sig_len(doc.sig)?);
        let mut first = true;
        for p in n
            .children()
            .filter(|p| p.has_tag_name("TimeSignaturePoint"))
        {
            let at = bounded(attr(p, "time")?, 0.0, MAX_BEATS, "meter point")?;
            let sig = signature(p)?;
            if at == 0.0 && first {
                doc.sig = sig;
            } else {
                let delta = (at - last) / len;
                if delta <= 0.0 || (delta - delta.round()).abs() > 1e-6 {
                    return Err("meter change falls inside a bar or is unordered".into());
                }
                bar += delta.round();
                bounded(bar, 2.0, MAX_BARS, "meter bar")?;
                doc.sig_changes.push(SigChangeDoc {
                    bar: bar as u32,
                    num: sig.0,
                    den: sig.1,
                });
            }
            last = at;
            first = false;
            len = sig_len(sig)?;
        }
    }
    Ok(())
}

fn tracks(
    root: N<'_, '_>,
    doc: &mut ProjectDoc,
    w: &mut Warnings,
) -> Result<HashMap<String, usize>> {
    let mut ids = HashMap::new();
    let Some(s) = child(root, "Structure") else {
        return Ok(ids);
    };
    let master = s
        .descendants()
        .find(|n| n.has_tag_name("Channel") && n.attribute("role") == Some("master"));
    let master_id = master.and_then(|m| m.attribute("id"));
    if let Some(m) = master {
        if let Some(v) = child(m, "Volume") {
            let v = gain(v)?;
            if v > 2.0 {
                warn(w, "Master volume exceeds ProWave's range; clamped.");
            }
            doc.master_vol = v.min(2.0) as f32;
        }
        if child(m, "Devices").is_some_and(|x| x.children().any(|c| c.is_element())) {
            warn(w, "Plug-in state and devices were not imported.");
        }
        if child(m, "Mute").is_some_and(|x| x.attribute("value") == Some("true"))
            || child(m, "Pan").is_some_and(|x| {
                x.attribute("value")
                    .is_some_and(|v| v.parse::<f64>().ok() != Some(0.5))
            })
        {
            warn(w, "Master mute and pan were not imported.");
        }
    }
    for t in s.descendants().filter(|t| t.has_tag_name("Track")) {
        let c = child(t, "Channel");
        let role = c.and_then(|x| x.attribute("role")).unwrap_or("regular");
        if role == "master" {
            continue;
        }
        if t.ancestors().skip(1).any(|p| p.has_tag_name("Track")) || !matches!(role, "regular") {
            warn(
                w,
                "Track groups and alternate channel routing were flattened.",
            );
        }
        if c.is_none() && child(t, "Track").is_some() {
            continue;
        }
        if doc.tracks.len() >= MAX_TRACKS {
            return Err("too many tracks".into());
        }
        let ty = t.attribute("contentType").unwrap_or("");
        let kind = if ty.split_whitespace().any(|x| x == "notes") {
            TrackKindDoc::Instrument
        } else {
            TrackKindDoc::Audio
        };
        let mut track = TrackDoc {
            name: t.attribute("name").unwrap_or("Track").to_owned(),
            kind,
            ..TrackDoc::default()
        };
        if let Some(rgb) = color(t) {
            track.color = rgb;
        }
        if let Some(c) = c {
            if let Some(m) = child(c, "Mute") {
                track.mute = boolean(m, "value", false)?;
            }
            track.solo = boolean(c, "solo", false)?;
            if let Some(v) = child(c, "Volume") {
                let db = 20.0 * gain(v)?.log10();
                if !(-60.0..=6.0).contains(&db) {
                    warn(
                        w,
                        "Some track levels exceed ProWave's fader range; clamped.",
                    );
                }
                track.volume_db = db.clamp(-60.0, 6.0) as f32;
            }
            if let Some(p) = child(c, "Pan") {
                if p.attribute("unit") == Some("normalized") {
                    track.pan = (2.0 * bounded(attr(p, "value")?, 0.0, 1.0, "pan")? - 1.0) as f32;
                } else {
                    warn(w, "Unsupported pan unit was ignored.");
                }
            }
            if child(c, "Devices").is_some_and(|x| x.children().any(|n| n.is_element())) {
                warn(w, "Plug-in state and devices were not imported.");
            }
            if child(c, "Sends").is_some_and(|x| x.children().any(|n| n.is_element()))
                || c.attribute("destination")
                    .is_some_and(|x| Some(x) != master_id)
            {
                warn(w, "Sends and alternate channel routing were not imported.");
            }
        }
        if let Some(id) = t.attribute("id") {
            if ids.insert(id.into(), doc.tracks.len()).is_some() {
                return Err("duplicate track ID".into());
            }
        } else {
            warn(
                w,
                "Track with no ID could not be matched to arrangement lanes.",
            );
        }
        doc.tracks.push(track);
    }
    Ok(ids)
}

fn note_clip(c: N<'_, '_>, m: &Meter, w: &mut Warnings) -> Result<Option<RegionDoc>> {
    let Some(notes) = child(c, "Notes") else {
        warn(
            w,
            "Audio, nested clips, or other non-note clips were not imported.",
        );
        return Ok(None);
    };
    if !beats(c, "contentTimeUnit")
        || !beats(notes, "timeUnit")
        || c.attribute("reference").is_some()
    {
        warn(w, "Mixed time units or referenced clips were not imported.");
        return Ok(None);
    }
    let time = bounded(attr(c, "time")?, 0.0, MAX_BEATS, "clip start")?;
    let a = bounded(
        maybe(c, "playStart", 0.0)?,
        -MAX_BEATS,
        MAX_BEATS,
        "clip offset",
    )?;
    // DAWproject permits omitted duration if it can be inferred from its play range.
    let dur = if c.attribute("duration").is_some() {
        attr(c, "duration")?
    } else {
        attr(c, "playStop")? - a
    };
    let dur = bounded(dur, 0.0, MAX_BEATS, "clip duration")?;
    if maybe(c, "fadeInTime", 0.0)? != 0.0 || maybe(c, "fadeOutTime", 0.0)? != 0.0 {
        warn(w, "Clips with playback fades were not imported.");
        return Ok(None);
    }
    // Flatten simple clips only. A loop offset or wrap can change the audible sequence;
    // skipping that clip explicitly is safer than silently moving notes.
    let b = a + dur;
    if a < 0.0
        || !a.is_finite()
        || c.attribute("playStop")
            .is_some_and(|_| maybe(c, "playStop", b).ok().is_none_or(|p| p + 1e-6 < b))
        || c.attribute("loopStart")
            .is_some_and(|_| maybe(c, "loopStart", 0.0).ok().is_none_or(|p| p > a))
        || c.attribute("loopEnd")
            .is_some_and(|_| maybe(c, "loopEnd", b).ok().is_none_or(|p| p + 1e-6 < b))
    {
        warn(w, "Looped or irregular playback ranges were not imported.");
        return Ok(None);
    }
    let start = m.bar_at(time);
    let end = m.bar_at(time + dur);
    bounded(start, 1.0, MAX_BARS, "clip bar")?;
    bounded(end - start, 1.0 / 64.0, MAX_BARS, "clip length in bars")?;
    let mut region = RegionDoc {
        name: c.attribute("name").unwrap_or("MIDI Clip").into(),
        start_bar: start as f32,
        len_bars: (end - start) as f32,
        mute: !boolean(c, "enable", true)?,
        color: color(c),
        ..RegionDoc::default()
    };
    for n in notes.children().filter(|n| n.has_tag_name("Note")) {
        let t = bounded(attr(n, "time")?, -MAX_BEATS, MAX_BEATS, "note start")?;
        let len = bounded(attr(n, "duration")?, 0.0, MAX_BEATS, "note duration")?;
        if t + len <= a || t >= b {
            continue;
        }
        let start = t.max(a);
        let end = (t + len).min(b);
        if end - start < 1.0 / 960.0 {
            warn(w, "Notes shorter than the native minimum were skipped.");
            continue;
        }
        if t < a || t + len > b {
            warn(
                w,
                "Notes at trimmed clip edges were clipped to their audible interval.",
            );
        }
        let pitch = n
            .attribute("key")
            .and_then(|x| x.parse::<u8>().ok())
            .filter(|x| *x <= 127)
            .ok_or("invalid MIDI key")?;
        let vel = bounded(maybe(n, "vel", 1.0)?, 0.0, 1.0, "velocity")?;
        if vel == 0.0 {
            warn(w, "Zero-velocity notes were skipped.");
            continue;
        }
        if n.attribute("channel").is_some_and(|x| x != "0")
            || n.children().any(|x| x.is_element())
            || n.attribute("rel").is_some()
        {
            warn(
                w,
                "Per-note MIDI channel, release velocity and expressions were not preserved.",
            );
        }
        region.notes.push(NoteDoc {
            start: (start - a) as f32,
            len: (end - start) as f32,
            pitch,
            vel: (vel * 127.0).round().clamp(1.0, 127.0) as u8,
        });
    }
    Ok(Some(region))
}

struct ArrangementRead<'a> {
    meter: Meter,
    clock: Clock,
    media: Option<media::Reader<'a, File>>,
}

/// One unwarped embedded audio file at a beat-based clip position. Offsets and source length
/// use seconds, and actual headers (not asserted XML metadata) determine source frames.
fn audio_clip(
    c: N<'_, '_>,
    a: N<'_, '_>,
    ctx: &mut ArrangementRead<'_>,
    w: &mut Warnings,
) -> Result<Option<RegionDoc>> {
    let Some(reader) = ctx.media.as_mut() else {
        warn(
            w,
            "Audio media was not imported; this read did not request media extraction.",
        );
        return Ok(None);
    };
    if c.attribute("reference").is_some()
        || a.attribute("timeUnit").is_some_and(|u| u != "seconds")
        || c.attribute("contentTimeUnit")
            .is_some_and(|u| u != "seconds")
        || c.attribute("contentTimeUnit").is_none()
            && ["playStart", "playStop", "loopStart", "loopEnd"]
                .iter()
                .any(|key| {
                    c.attribute(*key)
                        .is_some_and(|value| value.parse::<f64>().ok() != Some(0.0))
                })
    {
        warn(
            w,
            "Audio clips with unsupported time units or references were skipped.",
        );
        return Ok(None);
    }
    let Some(file) = child(a, "File") else {
        warn(w, "Audio clip without an embedded file was skipped.");
        return Ok(None);
    };
    if boolean(file, "external", false)? {
        warn(
            w,
            "External audio references are never followed; embed audio before exporting.",
        );
        return Ok(None);
    }
    let Some(name) = file.attribute("path") else {
        warn(w, "Audio clip without a media path was skipped.");
        return Ok(None);
    };
    let time = bounded(attr(c, "time")?, 0.0, MAX_BEATS, "audio clip position")?;
    let offset = bounded(
        maybe(c, "playStart", 0.0)?,
        0.0,
        f64::from(u32::MAX),
        "audio source offset",
    )?;
    let start_seconds = ctx.clock.seconds_at(time);
    let duration = if c.attribute("duration").is_some() {
        attr(c, "duration")?
    } else if c.attribute("playStop").is_some() {
        let seconds = attr(c, "playStop")? - offset;
        bounded(seconds, 0.0, f64::from(u32::MAX), "audio play range")?;
        ctx.clock.beat_at(start_seconds + seconds) - time
    } else {
        warn(w, "Audio clip has no explicit playback duration.");
        return Ok(None);
    };
    let duration = bounded(duration, 0.0, MAX_BEATS, "audio clip duration")?;
    let end = bounded(time + duration, 0.0, MAX_BEATS, "audio clip end")?;
    let seconds = ctx.clock.seconds_at(end) - start_seconds;
    let play_stop = maybe(c, "playStop", offset + seconds)?;
    if !play_stop.is_finite()
        || play_stop <= offset
        || c.attribute("loopStart").is_some_and(|_| {
            maybe(c, "loopStart", 0.0)
                .ok()
                .is_none_or(|x| !x.is_finite() || x > offset)
        })
        || c.attribute("loopEnd").is_some_and(|_| {
            maybe(c, "loopEnd", offset + seconds)
                .ok()
                .is_none_or(|x| !x.is_finite() || x + 1e-6 < offset + seconds)
        })
    {
        warn(w, "Looped or irregular audio playback ranges were skipped.");
        return Ok(None);
    }
    let start_bar = m_bar(&ctx.meter, time)?;
    let len = bounded(
        ctx.meter.bar_at(end) - start_bar,
        1.0 / 64.0,
        MAX_BARS,
        "audio clip length",
    )?;
    let fade_in = maybe(c, "fadeInTime", 0.0)?;
    let fade_out = maybe(c, "fadeOutTime", 0.0)?;
    if !fade_in.is_finite() || !fade_out.is_finite() || fade_in < 0.0 || fade_out < 0.0 {
        warn(
            w,
            "Audio crossfades with negative clip offsets were skipped.",
        );
        return Ok(None);
    }
    let (fade_in, fade_out) = match c.attribute("fadeTimeUnit").unwrap_or("beats") {
        "beats" => (fade_in.min(duration), fade_out.min(duration)),
        "seconds" => (
            (ctx.clock.beat_at(start_seconds + fade_in.min(seconds)) - time).clamp(0.0, duration),
            (end - ctx
                .clock
                .beat_at(ctx.clock.seconds_at(end) - fade_out.min(seconds)))
            .clamp(0.0, duration),
        ),
        _ => {
            warn(w, "Unsupported audio fade time unit; clip was skipped.");
            return Ok(None);
        }
    };
    let Some(asset) = reader.get(name, w)? else {
        return Ok(None);
    };
    let info = asset.info;
    let rate = f64::from(info.rate);
    if a.attribute("sampleRate")
        .and_then(|v| v.parse::<u32>().ok())
        != Some(info.rate)
        || a.attribute("channels")
            .and_then(|v| v.parse::<usize>().ok())
            != Some(info.channels)
        || a.attribute("duration")
            .and_then(|v| v.parse::<f64>().ok())
            .is_none_or(|v| !v.is_finite() || (v - info.seconds()).abs() > 2.0 / rate)
    {
        warn(
            w,
            "Audio XML metadata differs from media headers; actual file metadata was used.",
        );
    }
    let start_frame = (offset * rate).round() as u64;
    if start_frame >= info.frames {
        warn(w, "Audio clip starts outside its source file; skipped.");
        return Ok(None);
    }
    let desired_frames = ((seconds.min(play_stop - offset)) * rate).round() as u64;
    let frames = desired_frames.min(info.frames - start_frame);
    if frames == 0 {
        warn(w, "Empty audio playback range skipped.");
        return Ok(None);
    }
    if (seconds * rate).round() as u64 > frames.saturating_add(1) {
        warn(w,"Audio clip extends beyond its playable source; trailing silence is retained in the arrangement.");
    }
    Ok(Some(RegionDoc {
        name: c.attribute("name").unwrap_or("Audio Clip").into(),
        start_bar: start_bar as f32,
        len_bars: len as f32,
        audio: Some(asset.archive_path),
        audio_start: start_frame,
        audio_frames: Some(frames),
        mute: !boolean(c, "enable", true)?,
        color: color(c),
        fade_in: fade_in as f32,
        fade_out: fade_out as f32,
        fade_curve: if fade_in > 0.0 || fade_out > 0.0 {
            "linear".into()
        } else {
            String::new()
        },
        ..RegionDoc::default()
    }))
}
fn m_bar(m: &Meter, beat: f64) -> Result<f64> {
    bounded(m.bar_at(beat), 1.0, MAX_BARS, "audio clip bar")
}

fn lanes(
    n: N<'_, '_>,
    track: Option<usize>,
    ids: &HashMap<String, usize>,
    doc: &mut ProjectDoc,
    ctx: &mut ArrangementRead<'_>,
    w: &mut Warnings,
    depth: usize,
) -> Result<()> {
    if depth > 64 {
        return Err("arrangement nesting exceeds limit".into());
    }
    if !beats(n, "timeUnit") {
        warn(w, "Seconds-based arrangement lanes were not imported.");
        return Ok(());
    }
    let track = if let Some(id) = n.attribute("track") {
        ids.get(id).copied()
    } else {
        track
    };
    for c in n.children().filter(|c| c.is_element()) {
        match c.tag_name().name() {
            "Lanes" => lanes(c, track, ids, doc, ctx, w, depth + 1)?,
            "Clips" => {
                if !beats(c, "timeUnit") {
                    warn(w, "Seconds-based arrangement lanes were not imported.");
                    continue;
                }
                if let Some(i) = c
                    .attribute("track")
                    .map(|id| ids.get(id).copied())
                    .unwrap_or(track)
                {
                    for clip in c.children().filter(|x| x.has_tag_name("Clip")) {
                        let region = if let Some(audio) = child(clip, "Audio") {
                            audio_clip(clip, audio, ctx, w)?
                        } else {
                            note_clip(clip, &ctx.meter, w)?
                        };
                        if let Some(region) = region {
                            doc.tracks[i].regions.push(region);
                        }
                    }
                } else if c.children().any(|x| x.has_tag_name("Clip")) {
                    warn(w, "Clips with unknown track references were skipped.");
                }
            }
            "Points" => warn(w, "Track automation was not imported."),
            _ => warn(w, "Unsupported arrangement lane content was not imported."),
        }
    }
    Ok(())
}

fn parse_xml(xml: &str, name: &str, media: Option<media::Reader<'_, File>>) -> Result<Imported> {
    let opts = ParsingOptions {
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let parsed =
        Document::parse_with_options(xml, opts).map_err(|e| format!("invalid project.xml: {e}"))?;
    let root = parsed.root_element();
    if !root.has_tag_name("Project") || root.attribute("version") != Some("1.0") {
        return Err("not a DAWproject 1.0 document".into());
    }
    let mut doc = ProjectDoc {
        name: name.into(),
        master_vol: 1.0,
        ..ProjectDoc::default()
    };
    let mut w = Warnings::new();
    transport(root, &mut doc)?;
    let mut ctx = ArrangementRead {
        meter: Meter::new(doc.sig, &doc.sig_changes)?,
        clock: Clock::new(&doc)?,
        media,
    };
    let ids = tracks(root, &mut doc, &mut w)?;
    if let Some(a) = child(root, "Arrangement") {
        if let Some(l) = child(a, "Lanes") {
            lanes(l, None, &ids, &mut doc, &mut ctx, &mut w, 0)?;
        }
        if child(a, "Markers").is_some_and(|x| x.children().any(|c| c.is_element())) {
            warn(&mut w, "Arrangement markers were not imported.");
        }
    }
    if child(root, "Scenes").is_some_and(|x| x.children().any(|c| c.is_element())) {
        warn(&mut w, "Clip launcher scenes were not imported.");
    }
    // ProWave uses separate audio and MIDI tracks; mixed-content tracks are split, with the
    // static mixer state copied to each sibling instead of placing inaccessible regions.
    let mut siblings = Vec::new();
    for t in &mut doc.tracks {
        let has_audio = t.regions.iter().any(|r| r.audio.is_some());
        let has_notes = t.regions.iter().any(|r| r.audio.is_none());
        if has_audio && has_notes {
            let mut audio = Vec::new();
            let mut midi = Vec::new();
            for r in std::mem::take(&mut t.regions) {
                if r.audio.is_some() {
                    audio.push(r);
                } else {
                    midi.push(r);
                }
            }
            let mut sibling = t.clone();
            sibling.name = format!("{} (Audio)", t.name);
            sibling.kind = TrackKindDoc::Audio;
            sibling.regions = audio;
            t.kind = TrackKindDoc::Instrument;
            t.regions = midi;
            siblings.push(sibling);
            warn(
                &mut w,
                "Mixed-content tracks were split into separate MIDI and audio tracks.",
            );
        } else if has_audio {
            t.kind = TrackKindDoc::Audio;
        } else if has_notes {
            t.kind = TrackKindDoc::Instrument;
        }
    }
    if doc.tracks.len().saturating_add(siblings.len()) > MAX_TRACKS {
        return Err("mixed-content track split exceeds track limit".into());
    }
    doc.tracks.extend(siblings);
    Ok(Imported {
        doc,
        warnings: w.into_iter().collect(),
    })
}

/// Reads only the arrangement, for callers that do not provide a media destination.
pub fn read(path: &Path) -> Result<Imported> {
    read_inner(path, None)
}

/// Extract referenced embedded audio into a new caller-owned directory. Only generated safe
/// names are used; remove the new destination on failure, never an existing directory.
pub fn read_with_media(path: &Path, dir: &Path) -> Result<Imported> {
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir(dir).map_err(|e| e.to_string())?;
    let result = (|| {
        std::fs::create_dir(dir.join("media")).map_err(|e| e.to_string())?;
        read_inner(path, Some(dir))
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(dir);
    }
    result
}
fn read_inner(path: &Path, dir: Option<&Path>) -> Result<Imported> {
    let mut zip =
        ZipArchive::new(File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if zip.len() > MAX_ENTRIES {
        return Err("too many ZIP entries".into());
    }
    let mut count = 0;
    for name in zip.file_names() {
        if name.map_err(|e| e.to_string())?.as_ref() == "project.xml" {
            count += 1;
        }
    }
    if count != 1 {
        return Err("DAWproject must have one project.xml".into());
    }
    let mut e = zip.by_name("project.xml").map_err(|e| e.to_string())?;
    if !e.is_file() || e.size() > MAX_XML {
        return Err("project.xml exceeds size limit or is not a file".into());
    }
    let mut xml = String::new();
    (&mut e)
        .take(MAX_XML + 1)
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
    if xml.len() as u64 > MAX_XML {
        return Err("project.xml exceeds size limit".into());
    }
    let name = path
        .file_stem()
        .and_then(|x| x.to_str())
        .unwrap_or("Imported DAWproject");
    drop(e);
    parse_xml(&xml, name, dir.map(|dir| media::Reader::new(&mut zip, dir)))
}
