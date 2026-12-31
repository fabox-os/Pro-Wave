use super::*;
use crate::{RegionDoc, TrackKindDoc};
use std::{
    fmt::Write as _,
    fs::{File, OpenOptions},
    io::{Read, Write as _},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

fn esc(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&apos;".into(),
            '\t' => "&#9;".into(),
            '\r' => "&#13;".into(),
            '\n' => "&#10;".into(),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => "�".into(),
            _ => c.to_string(),
        })
        .collect()
}
fn rgb(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}
fn interpolation(ramp: bool) -> &'static str {
    if ramp {
        "linear"
    } else {
        "hold"
    }
}
fn region_xml(
    out: &mut String,
    r: &RegionDoc,
    m: &Meter,
    clock: &Clock,
    media: &mut media::Writer<'_>,
    w: &mut Warnings,
) -> Result<()> {
    if let Some(path) = &r.audio {
        let Some(asset) = media.get(path, w)? else {
            return Ok(());
        };
        let info = asset.info;
        let start_frame = r.audio_start.min(info.frames);
        let frames = r
            .audio_frames
            .unwrap_or(info.frames - start_frame)
            .min(info.frames - start_frame);
        if frames == 0 {
            warn(w, "Empty audio regions were not exported.");
            return Ok(());
        }
        if r.flex.is_some()
            || r.reverse
            || r.crossfade
            || r.gain_db != 0.0
            || (!r.fade_curve.is_empty()
                && r.fade_curve != "linear"
                && (r.fade_in > 0.0 || r.fade_out > 0.0))
        {
            warn(w,"Audio Flex/pitch, reverse, clip gain, crossfades and custom fade curves are not translated; original audio media is embedded.");
        }
        let bar = bounded(f64::from(r.start_bar), 1.0, MAX_BARS, "audio region bar")?;
        let len = bounded(
            f64::from(r.len_bars),
            1.0 / 64.0,
            MAX_BARS,
            "audio region length",
        )?;
        let start = m.beat_at(bar);
        let nominal_end = m.beat_at(bar + len);
        let rate = f64::from(info.rate);
        let offset = start_frame as f64 / rate;
        let play_stop = (start_frame + frames) as f64 / rate;
        let audio_end = clock.beat_at(clock.seconds_at(start) + frames as f64 / rate);
        let end = bounded(nominal_end.max(audio_end), 0.0, MAX_BEATS, "audio clip end")?;
        if (clock.seconds_at(nominal_end) - clock.seconds_at(audio_end)).abs() > 2.0 / rate {
            warn(w,"Audio source and display length differ; export preserves actual playback and extends the clip if needed.");
        }
        let duration = end - start;
        let color = r
            .color
            .map(|c| format!(" color=\"{}\"", rgb(c)))
            .unwrap_or_default();
        let fade_in = bounded(f64::from(r.fade_in), 0.0, MAX_BEATS, "fade in")?.min(duration);
        let fade_out = bounded(f64::from(r.fade_out), 0.0, MAX_BEATS, "fade out")?.min(duration);
        let _=writeln!(out,"<Clip time=\"{start}\" duration=\"{duration}\" contentTimeUnit=\"seconds\" playStart=\"{offset}\" playStop=\"{play_stop}\" fadeTimeUnit=\"beats\" fadeInTime=\"{fade_in}\" fadeOutTime=\"{fade_out}\" enable=\"{}\" name=\"{}\"{color}><Audio timeUnit=\"seconds\" channels=\"{}\" sampleRate=\"{}\" duration=\"{}\"><File path=\"{}\" external=\"false\"/></Audio></Clip>",!r.mute,esc(&r.name),info.channels,info.rate,info.seconds(),esc(&asset.archive_path));
        return Ok(());
    }
    if !r.controls.is_empty()
        || r.quantize.is_some()
        || r.transpose != 0
        || r.velocity != 0
        || r.pattern.is_some()
        || r.drummer.is_some()
        || !r.takes.is_empty()
        || !r.comp.is_empty()
    {
        warn(w,"Region processing, MIDI control data, generators and takes were flattened or omitted; original note data is exported.");
    }
    let bar = bounded(f64::from(r.start_bar), 1.0, MAX_BARS, "region bar")?;
    let len = bounded(f64::from(r.len_bars), 1.0 / 64.0, MAX_BARS, "region length")?;
    let start = m.beat_at(bar);
    let duration = m.beat_at(bar + len) - start;
    let color = r
        .color
        .map(|c| format!(" color=\"{}\"", rgb(c)))
        .unwrap_or_default();
    let _=writeln!(out,"<Clip time=\"{start}\" duration=\"{duration}\" playStart=\"0\" enable=\"{}\" name=\"{}\"{color}><Notes>",!r.mute,esc(&r.name));
    for n in &r.notes {
        let t = bounded(f64::from(n.start), 0.0, MAX_BEATS, "note start")?;
        let len = bounded(f64::from(n.len), 1.0 / 960.0, MAX_BEATS, "note duration")?;
        if n.pitch > 127 || n.vel == 0 || n.vel > 127 {
            return Err("note outside MIDI key/velocity range".into());
        }
        if t >= duration {
            warn(w, "Notes outside the audible region were omitted.");
            continue;
        }
        let end = (t + len).min(duration);
        if end - t < 1.0 / 960.0 {
            warn(w, "Notes shorter than the native minimum were skipped.");
            continue;
        }
        if t + len > duration {
            warn(w, "Notes crossing region edges were trimmed to the region.");
        }
        let _ = writeln!(
            out,
            "<Note time=\"{t}\" duration=\"{}\" channel=\"0\" key=\"{}\" vel=\"{}\"/>",
            end - t,
            n.pitch,
            f64::from(n.vel) / 127.0
        );
    }
    out.push_str("</Notes></Clip>\n");
    Ok(())
}
fn build_xml(
    doc: &ProjectDoc,
    media: &mut media::Writer<'_>,
) -> Result<(String, String, Vec<String>)> {
    let mut w = Warnings::new();
    if doc.tracks.len() > MAX_TRACKS {
        return Err("too many tracks".into());
    }
    let bpm = bounded(f64::from(doc.tempo), 5.0, 990.0, "tempo")?;
    let master = bounded(f64::from(doc.master_vol), 0.0, 2.0, "master gain")?;
    let m = Meter::new(doc.sig, &doc.sig_changes)?;
    let clock = Clock::new(doc)?;
    if !doc.alternatives.is_empty() || doc.tracks.iter().any(|t| !t.playlists.is_empty()) {
        warn(
            &mut w,
            "Inactive project arrangements and track playlists were not exported.",
        );
    }
    if !doc.clip_bank.is_empty() {
        warn(&mut w, "Reusable clip cells were not exported.");
    }
    if !doc.master_fx.is_empty() {
        warn(&mut w, "Plug-ins and instrument state were not exported.");
    }
    if !doc.markers.is_empty() || !doc.groups.is_empty() || doc.cycle || doc.scale_scl.is_some() {
        warn(
            &mut w,
            "Markers, groups, cycle range and custom tuning are not exported.",
        );
    }
    let mut xml=format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Project version=\"1.0\"><Application name=\"ProWave\" version=\"0.4.0\"/><Transport><Tempo unit=\"bpm\" value=\"{bpm}\" id=\"tempo\"/><TimeSignature numerator=\"{}\" denominator=\"{}\" id=\"meter\"/></Transport><Structure>\n",doc.sig.0,doc.sig.1);
    let mut included = Vec::new();
    for (i, t) in doc.tracks.iter().enumerate() {
        let mut ty = match t.kind {
            TrackKindDoc::Instrument | TrackKindDoc::Drummer | TrackKindDoc::ExternalMidi => {
                "notes"
            }
            TrackKindDoc::Audio => "audio",
            _ => {
                warn(
                    &mut w,
                    "Non-audio/non-instrument mixer and group tracks were not exported.",
                );
                continue;
            }
        };
        let has_audio = t.regions.iter().any(|r| r.audio.is_some());
        let has_notes = t.regions.iter().any(|r| r.audio.is_none());
        if has_audio && has_notes {
            ty = "audio notes";
        } else if has_audio {
            ty = "audio";
        } else if has_notes {
            ty = "notes";
        }
        if t.instrument.is_some()
            || t.vst3_instrument.is_some()
            || !t.inserts.is_empty()
            || !t.fx.is_empty()
            || t.sampler.is_some()
            || t.soundfont.is_some()
            || !t.midi_fx.is_empty()
        {
            warn(&mut w, "Plug-ins and instrument state were not exported.");
        }
        if !t.auto_volume.is_empty()
            || !t.auto_pan.is_empty()
            || !t.auto_fx.is_empty()
            || !t.auto_send.is_empty()
            || !t.auto_instrument.is_empty()
        {
            warn(&mut w, "Track automation was not exported.");
        }
        if t.output != 0
            || !t.sends.is_empty()
            || t.send_bus.is_some()
            || t.indent > 0
            || t.vca.is_some()
        {
            warn(
                &mut w,
                "Sends and alternate channel routing were not exported.",
            );
        }
        let db = bounded(f64::from(t.volume_db), -60.0, 6.0, "track volume")?;
        let pan = (bounded(f64::from(t.pan), -1.0, 1.0, "pan")? + 1.0) * 0.5;
        let _=writeln!(xml,"<Track id=\"t{i}\" name=\"{}\" color=\"{}\" contentType=\"{ty}\" loaded=\"true\"><Channel id=\"c{i}\" role=\"regular\" audioChannels=\"2\" destination=\"master\" solo=\"{}\"><Mute value=\"{}\"/><Pan unit=\"normalized\" value=\"{pan}\"/><Volume unit=\"linear\" value=\"{}\"/></Channel></Track>",esc(&t.name),rgb(t.color),t.solo,t.mute,10.0_f64.powf(db/20.0));
        included.push(i);
    }
    let _=writeln!(xml,"<Track id=\"master_track\" name=\"Master\" contentType=\"audio notes\"><Channel id=\"master\" role=\"master\" audioChannels=\"2\"><Volume unit=\"linear\" value=\"{master}\"/></Channel></Track></Structure><Arrangement><Lanes timeUnit=\"beats\">");
    let mut nodes = 0usize;
    for i in included {
        let _ = writeln!(xml, "<Lanes track=\"t{i}\"><Clips>");
        for r in &doc.tracks[i].regions {
            nodes = nodes.saturating_add(r.notes.len().saturating_add(4));
            if nodes > MAX_NODES as usize / 2 {
                return Err("too many notes or regions".into());
            }
            region_xml(&mut xml, r, &m, &clock, media, &mut w)?;
        }
        xml.push_str("</Clips></Lanes>\n");
        if xml.len() as u64 > MAX_XML {
            return Err("project.xml exceeds size limit".into());
        }
    }
    xml.push_str("</Lanes>\n");
    if !doc.tempo_changes.is_empty() {
        let _=writeln!(xml,"<TempoAutomation timeUnit=\"beats\" unit=\"bpm\"><Target parameter=\"tempo\"/><RealPoint time=\"0\" value=\"{bpm}\" interpolation=\"{}\"/>",interpolation(doc.tempo_ramp));
        let mut last = 0.0;
        for p in &doc.tempo_changes {
            let at = bounded(p.beat, 0.0, MAX_BEATS, "tempo point")?;
            if at <= last {
                return Err("unordered or duplicate tempo points".into());
            }
            last = at;
            let val = bounded(f64::from(p.bpm), 5.0, 990.0, "tempo")?;
            let _ = writeln!(
                xml,
                "<RealPoint time=\"{at}\" value=\"{val}\" interpolation=\"{}\"/>",
                interpolation(p.ramp)
            );
        }
        xml.push_str("</TempoAutomation>\n");
    }
    if !doc.sig_changes.is_empty() {
        let _=writeln!(xml,"<TimeSignatureAutomation timeUnit=\"beats\"><Target parameter=\"meter\"/><TimeSignaturePoint time=\"0\" numerator=\"{}\" denominator=\"{}\"/>",doc.sig.0,doc.sig.1);
        for p in &doc.sig_changes {
            let at = m.beat_at(f64::from(p.bar));
            let _ = writeln!(
                xml,
                "<TimeSignaturePoint time=\"{at}\" numerator=\"{}\" denominator=\"{}\"/>",
                p.num, p.den
            );
        }
        xml.push_str("</TimeSignatureAutomation>\n");
    }
    xml.push_str("</Arrangement><Scenes/></Project>\n");
    if xml.len() as u64 > MAX_XML {
        return Err("project.xml exceeds size limit".into());
    }
    let metadata = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><MetaData><Title>{}</Title></MetaData>",
        esc(&doc.name)
    );
    Ok((xml, metadata, w.into_iter().collect()))
}

/// Exports notes and warns about audio without a supplied media list.
pub fn write(path: &Path, doc: &ProjectDoc) -> Result<Vec<String>> {
    write_with_media(path, doc, &[])
}

/// Exports a new file with referenced source audio embedded. Unsupported processing and plug-ins
/// are reported. Source files are only read; their timing and trim are expressed in the XML.
pub fn write_with_media(
    path: &Path,
    doc: &ProjectDoc,
    files: &[crate::MediaFile],
) -> Result<Vec<String>> {
    let mut media = media::Writer::new(files);
    let (xml, metadata, warnings) = build_xml(doc, &mut media)?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let result = (|| -> Result<()> {
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in [("project.xml", xml), ("metadata.xml", metadata)] {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        }
        let audio_options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(true);
        for entry in media.entries.values() {
            zip.start_file(&entry.asset.archive_path, audio_options)
                .map_err(|e| e.to_string())?;
            let mut input = File::open(&entry.source).map_err(|e| e.to_string())?;
            let copied = std::io::copy(&mut (&mut input).take(entry.size + 1), &mut zip)
                .map_err(|e| e.to_string())?;
            if copied != entry.size {
                return Err("source audio changed during export".into());
            }
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result?;
    Ok(warnings)
}
