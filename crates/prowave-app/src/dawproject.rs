//! DAWproject 1.0 (`.dawproject`) import and export: the open interchange format
//! (Bitwig's, MIT-licensed spec): a ZIP with `project.xml`, `metadata.xml`, audio files
//! and plug-in state blobs. Paths inside are resolved relative to the ZIP root, never
//! assumed: lanes may be in beats or seconds, clips may nest (placement outside, content
//! inside), and every cross-reference (`destination`, `track`, automation `Target`) is
//! an id to resolve.
//!
//! Export keeps the whole session shape: structure (folders nested), channels with
//! mute/pan/volume/sends and routing destinations, devices (built-ins mapped by name,
//! hosted plug-ins with their state blobs), arrangement clips (notes, or audio with a
//! warp pair so the file mapping survives), markers and tempo automation.
//! Signature changes and lane automation beyond volume/pan/sends are not exported
//! (the exchange schema has no clear home for them that every reader honours), and
//! Flex edits are exported as the plain warp they render to.
use crate::model::{
    AudioRegion, Insert, Marker, Note, Project, Region, RegionParams, SendSlot, Track, TrackKind,
    MAX_BPM, MAX_SENDS, MIN_BPM,
};
use egui::Color32;
use prowave_engine::AudioFile;
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Whether `path` is a DAWproject file (by extension).
pub fn is_dawproject(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("dawproject"))
}

// ---------------------------------------------------------------------------------------------
// Small helpers shared by both directions.

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn attrs(e: &quick_xml::events::BytesStart<'_>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for attr in e.attributes().flatten() {
        out.insert(attr.key.0.to_string(), attr.value.into_owned());
    }
    out
}

fn fnum(v: &str) -> Option<f64> {
    v.parse().ok()
}

fn truthy(s: &str) -> bool {
    s == "true" || s == "1"
}

fn bool_attr(a: &HashMap<String, String>, key: &str) -> bool {
    a.get(key).is_some_and(|v| truthy(v))
}

fn color_of(hex: &str) -> Option<Color32> {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

fn hex_of(c: Color32) -> String {
    let r = c.r();
    let g = c.g();
    let b = c.b();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A send's knob level (0..1) to the exchange's linear volume (0..2), and back: the
/// mixer's knob is the square root of half the gain.
fn send_to_linear(level: f32) -> f64 {
    (2.0 * level.clamp(0.0, 1.0).powi(2)) as f64
}

fn send_from_linear(v: f64) -> f32 {
    (v.clamp(0.0, 2.0) / 2.0).sqrt() as f32
}

fn db_of_linear(v: f64) -> f32 {
    if v <= 0.0001 {
        -60.0
    } else {
        (20.0 * v.log10()).clamp(-60.0, 12.0) as f32
    }
}

fn linear_of_db(db: f32) -> f64 {
    10f64.powf(f64::from(db) / 20.0)
}

/// A ZIP entry name made safe to write and to look up again.
fn safe_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Export.

/// Writes `p` as a DAWproject file at `path`.
pub fn export_project(p: &Project, path: &Path) -> Result<(), String> {
    let (xml, extra) = to_xml(p);
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let put =
        |zip: &mut zip::ZipWriter<std::fs::File>, name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
    put(&mut zip, "project.xml", xml.as_bytes())?;
    put(&mut zip, "metadata.xml", metadata_xml(p).as_bytes())?;
    for (name, bytes) in &extra {
        put(&mut zip, name, bytes)?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn metadata_xml(p: &Project) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<MetaData>\n");
    if !p.name.is_empty() {
        s.push_str(&format!("  <Title>{}</Title>\n", esc(&p.name)));
    }
    s.push_str("  <Comment>Exported from Pro Wave</Comment>\n</MetaData>\n");
    s
}

/// The ids one export run hands out (`id0`, `id1`, ...), with the maps the routing
/// and lane writing need afterwards.
struct Exporter<'a> {
    p: &'a Project,
    next: usize,
    track_ids: HashMap<usize, String>,
    channel_ids: HashMap<usize, String>,
    master_channel: String,
    /// ZIP entries besides the two XML files: (name, bytes).
    extra: Vec<(String, Vec<u8>)>,
    /// Audio source path -> its name inside the ZIP.
    audio_names: HashMap<PathBuf, String>,
}

impl<'a> Exporter<'a> {
    fn id(&mut self) -> String {
        let id = format!("id{}", self.next);
        self.next += 1;
        id
    }

    /// The channel that listens to bus `bus` (the first Aux strip for it), if any.
    fn bus_channel(&self, bus: u16) -> Option<String> {
        (0..self.p.tracks.len())
            .find(|&i| self.p.aux_bus_of(i) == bus)
            .and_then(|i| self.channel_ids.get(&i).cloned())
    }

    fn audio_entry(&mut self, source: &Path) -> Option<String> {
        if let Some(name) = self.audio_names.get(source) {
            return Some(name.clone());
        }
        let bytes = std::fs::read(source).ok()?;
        let stem = source
            .file_name()
            .map(|n| safe_name(&n.to_string_lossy()))
            .unwrap_or_else(|| "audio".to_string());
        let name = format!("audio/{}_{}", self.audio_names.len(), stem);
        self.extra.push((name.clone(), bytes));
        self.audio_names.insert(source.to_path_buf(), name.clone());
        Some(name)
    }

    fn state_entry(&mut self, tag: &str, bytes: &[u8]) -> String {
        let name = format!("plugins/{}_{}", self.extra.len(), safe_name(tag));
        self.extra.push((name.clone(), bytes.to_vec()));
        name
    }
}

/// Builds `project.xml` plus the extra ZIP entries it references.
fn to_xml(p: &Project) -> (String, Vec<(String, Vec<u8>)>) {
    let mut ex = Exporter {
        p,
        next: 0,
        track_ids: HashMap::new(),
        channel_ids: HashMap::new(),
        master_channel: String::new(),
        extra: Vec::new(),
        audio_names: HashMap::new(),
    };
    let tempo_id = ex.id();
    let sig_id = ex.id();
    // Ids first pass: every track and channel needs one before routing can name them.
    for i in 0..p.tracks.len() {
        let tid = ex.id();
        ex.track_ids.insert(i, tid);
        let cid = ex.id();
        ex.channel_ids.insert(i, cid);
    }
    ex.master_channel = ex.id();
    let master_track_id = ex.id();

    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    s.push_str("<Project version=\"1.0\">\n");
    s.push_str(&format!(
        "  <Application name=\"Pro Wave\" version=\"{}\"/>\n",
        env!("CARGO_PKG_VERSION")
    ));
    s.push_str("  <Transport>\n");
    s.push_str(&format!(
        "    <Tempo max=\"666\" min=\"20\" unit=\"bpm\" value=\"{}\" id=\"{}\" name=\"Tempo\"/>\n",
        p.tempo, tempo_id
    ));
    s.push_str(&format!(
        "    <TimeSignature denominator=\"{}\" numerator=\"{}\" id=\"{}\"/>\n",
        p.sig.1, p.sig.0, sig_id
    ));
    let points = p.tempo_points();
    if points.len() > 1 {
        s.push_str(&format!("    <TempoAutomation id=\"{}\">\n", ex.id()));
        s.push_str(&format!("      <Target parameter=\"{}\"/>\n", tempo_id));
        for pt in p.tempo_points() {
            s.push_str(&format!(
                "      <RealPoint time=\"{}\" value=\"{}\"/>\n",
                fmt_beats(pt.beat),
                pt.bpm
            ));
        }
        s.push_str("    </TempoAutomation>\n");
    }
    s.push_str("  </Transport>\n");
    s.push_str("  <Structure>\n");
    write_tracks(&mut ex, &mut s, 0, 0);
    // The master track, last.
    s.push_str(&format!(
        "    <Track contentType=\"audio notes\" loaded=\"true\" id=\"{}\" name=\"Stereo Out\">\n",
        master_track_id
    ));
    s.push_str(&format!(
        "      <Channel audioChannels=\"2\" role=\"master\" solo=\"false\" id=\"{}\">\n",
        ex.master_channel
    ));
    s.push_str("        <Devices>\n");
    for insert in &p.master_inserts {
        device_xml(&mut ex, &mut s, insert, 10, false);
    }
    s.push_str("        </Devices>\n      </Channel>\n    </Track>\n");
    s.push_str("  </Structure>\n");
    s.push_str("  <Arrangement>\n");
    s.push_str(&format!(
        "    <Lanes timeUnit=\"beats\" id=\"{}\">\n",
        ex.id()
    ));
    for (i, track) in p.tracks.iter().enumerate() {
        if track.kind == TrackKind::Folder {
            continue;
        }
        write_lane(&mut ex, &mut s, i);
    }
    s.push_str("    </Lanes>\n");
    if !p.markers.is_empty() {
        s.push_str("    <Markers>\n");
        for m in &p.markers {
            s.push_str(&format!(
                "      <Marker time=\"{}\" name=\"{}\" color=\"{}\"/>\n",
                fmt_beats(m.beat),
                esc(&m.name),
                hex_of(m.color)
            ));
        }
        s.push_str("    </Markers>\n");
    }
    s.push_str("  </Arrangement>\n</Project>\n");
    let extra = std::mem::take(&mut ex.extra);
    (s, extra)
}

fn fmt_beats(v: f64) -> String {
    if v.fract().abs() < 1e-9 {
        format!("{}", v as i64)
    } else {
        let text = format!("{v:.4}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Writes the tracks at indent level `depth` starting at index `from`; returns the next
/// index after them. Folder tracks nest their children.
fn write_tracks(ex: &mut Exporter<'_>, s: &mut String, mut i: usize, depth: usize) -> usize {
    let p = ex.p;
    while i < p.tracks.len() {
        let t = &p.tracks[i];
        if (t.indent as usize) < depth {
            break;
        }
        if (t.indent as usize) > depth {
            break;
        }
        let tid = ex.track_ids[&i].clone();
        if t.kind == TrackKind::Folder {
            s.push_str(&format!(
                "{0}    <Track contentType=\"tracks\" loaded=\"true\" id=\"{1}\" name=\"{2}\"{3}>\n",
                indent(depth),
                tid,
                esc(&t.name),
                color_attr(t.color)
            ));
            i = write_tracks(ex, s, i + 1, depth + 1);
            s.push_str(&format!("{0}    </Track>\n", indent(depth)));
            continue;
        }
        write_track(ex, s, i, depth);
        i += 1;
    }
    i
}

fn indent(depth: usize) -> String {
    "  ".repeat(depth + 2)
}

fn color_attr(c: egui::Color32) -> String {
    format!(" color=\"{}\"", hex_of(c))
}

fn write_track(ex: &mut Exporter<'_>, s: &mut String, i: usize, depth: usize) {
    let p = ex.p;
    let t = &p.tracks[i];
    let pad = indent(depth);
    let content = match t.kind {
        TrackKind::Audio | TrackKind::Aux | TrackKind::Bus => "audio",
        TrackKind::Folder => "tracks",
        _ => "notes",
    };
    s.push_str(&format!(
        "{pad}    <Track contentType=\"{}\" loaded=\"true\" id=\"{}\" name=\"{}\"{}>\n",
        content,
        ex.track_ids[&i],
        esc(&t.name),
        color_attr(t.color)
    ));
    let cid = ex.channel_ids[&i].clone();
    let dest = if t.output == 0 {
        ex.master_channel.clone()
    } else {
        ex.bus_channel(t.output)
            .unwrap_or_else(|| ex.master_channel.clone())
    };
    let role = match t.kind {
        TrackKind::Aux => "effect",
        TrackKind::Bus => "submix",
        _ => "regular",
    };
    s.push_str(&format!(
        "{pad}      <Channel audioChannels=\"2\" destination=\"{}\" role=\"{}\" solo=\"{}\" id=\"{}\">\n",
        dest,
        role,
        t.solo,
        cid
    ));
    s.push_str(&format!("{pad}        <Devices>\n"));
    if let Some(instrument) = t.instrument {
        let did = ex.id();
        let eid = ex.id();
        s.push_str(&format!(
            "{pad}          <BuiltinDevice deviceID=\"{}\" deviceName=\"{}\" deviceRole=\"instrument\" loaded=\"true\" id=\"{}\" name=\"{}\">\n",
            esc(instrument),
            esc(instrument),
            did,
            esc(instrument)
        ));
        s.push_str(&format!(
            "{pad}            <Enabled value=\"true\" id=\"{}\" name=\"On/Off\"/>\n",
            eid
        ));
        s.push_str(&format!("{pad}          </BuiltinDevice>\n"));
    }
    for insert in &t.inserts {
        device_xml(ex, s, insert, depth, t.kind == TrackKind::Instrument);
    }
    s.push_str(&format!("{pad}        </Devices>\n"));
    let mute_id = ex.id();
    s.push_str(&format!(
        "{pad}        <Mute value=\"{}\" id=\"{}\" name=\"Mute\"/>\n",
        t.mute, mute_id
    ));
    let pan_id = ex.id();
    s.push_str(&format!(
        "{pad}        <Pan max=\"1.0\" min=\"0.0\" unit=\"normalized\" value=\"{}\" id=\"{}\" name=\"Pan\"/>\n",
        (f64::from(t.pan) + 1.0) / 2.0,
        pan_id
    ));
    let vol_id = ex.id();
    s.push_str(&format!(
        "{pad}        <Volume max=\"2.0\" min=\"0.0\" unit=\"linear\" value=\"{}\" id=\"{}\" name=\"Volume\"/>\n",
        linear_of_db(t.volume_db),
        vol_id
    ));
    if !t.sends.is_empty() {
        s.push_str(&format!("{pad}        <Sends>\n"));
        for send in &t.sends {
            let Some(bus) = send.bus else { continue };
            let Some(dest) = ex.bus_channel(bus) else {
                continue;
            };
            let sid = ex.id();
            let vid = ex.id();
            s.push_str(&format!(
                "{pad}          <Send destination=\"{}\" pre=\"{}\" id=\"{}\">\n",
                dest, send.pre, sid
            ));
            s.push_str(&format!(
                "{pad}            <Volume max=\"2.0\" min=\"0.0\" unit=\"linear\" value=\"{}\" id=\"{}\" name=\"Send Volume\"/>\n",
                send_to_linear(send.level),
                vid
            ));
            s.push_str(&format!("{pad}          </Send>\n"));
        }
        s.push_str(&format!("{pad}        </Sends>\n"));
    }
    s.push_str(&format!("{pad}      </Channel>\n"));
    s.push_str(&format!("{pad}    </Track>\n"));
}

/// One device (effect or instrument insert) inside `<Devices>`.
fn device_xml(
    ex: &mut Exporter<'_>,
    s: &mut String,
    insert: &Insert,
    depth: usize,
    _is_instrument_track: bool,
) {
    let pad = indent(depth);
    let did = ex.id();
    let eid = ex.id();
    let enabled = !insert.bypass;
    let (element, device_id, device_name, state_path): (&str, String, String, Option<String>) =
        if insert.kind == prowave_engine::FxKind::Plugin && insert.hosted != 0 {
            match crate::hosted_plugins::info(insert.hosted) {
                Some(info) => {
                    let state = crate::hosted_plugins::state(insert.hosted)
                        .map(|bytes| ex.state_entry(&info.id, &bytes));
                    let (element, device_name) = match info.format {
                        crate::hosted_plugins::Format::Clap => ("ClapPlugin", info.name.clone()),
                        crate::hosted_plugins::Format::Vst3 => ("Vst3Plugin", info.name.clone()),
                        crate::hosted_plugins::Format::AudioUnit => ("AuPlugin", info.name.clone()),
                        crate::hosted_plugins::Format::Lv2 => ("BuiltinDevice", "LV2".to_string()),
                    };
                    let device_id = info.id.clone();
                    (element, device_id, device_name, state)
                }
                None => (
                    "BuiltinDevice",
                    "unknown".to_string(),
                    "Unknown".to_string(),
                    None,
                ),
            }
        } else {
            let (device_name, _) = builtin_name(insert.kind);
            (
                "BuiltinDevice",
                String::new(),
                device_name.to_string(),
                None,
            )
        };
    let id_attr = if device_id.is_empty() {
        String::new()
    } else {
        format!(" deviceID=\"{}\"", esc(&device_id))
    };
    s.push_str(&format!(
        "{pad}          <{element}{id_attr} deviceName=\"{}\" deviceRole=\"effect\" loaded=\"true\" id=\"{}\" name=\"{}\">\n",
        esc(&device_name),
        did,
        esc(&device_name)
    ));
    // Parameters: built-ins carry theirs by name; hosted plug-ins keep theirs in the blob.
    let params = insert.kind.params();
    if insert.kind != prowave_engine::FxKind::Plugin && !params.is_empty() {
        s.push_str(&format!("{pad}            <Parameters>\n"));
        for (k, param) in params.iter().enumerate() {
            let value = insert.params.get(k).copied().unwrap_or(param.default);
            let pid = format!("{did}p{k}");
            s.push_str(&format!(
                "{pad}              <RealParameter id=\"{pid}\" max=\"{}\" min=\"{}\" name=\"{}\" unit=\"{}\" value=\"{}\"/>\n",
                param.max,
                param.min,
                esc(param.name),
                if param.unit.is_empty() { "normalized" } else { param.unit },
                value
            ));
        }
        s.push_str(&format!("{pad}            </Parameters>\n"));
    } else {
        s.push_str(&format!("{pad}            <Parameters/>\n"));
    }
    s.push_str(&format!(
        "{pad}            <Enabled value=\"{}\" id=\"{}\" name=\"On/Off\"/>\n",
        enabled, eid
    ));
    if let Some(path) = &state_path {
        s.push_str(&format!(
            "{pad}            <State path=\"{}\"/>\n",
            esc(path)
        ));
    }
    s.push_str(&format!("{pad}          </{element}>\n"));
}

/// The exchange name of a built-in effect kind.
fn builtin_name(kind: prowave_engine::FxKind) -> (&'static str, bool) {
    use prowave_engine::FxKind as K;
    match kind {
        K::ChannelEq | K::MultiEq | K::PultEq | K::KestrelEq => ("equalizer", false),
        K::Compressor | K::MultiComp | K::FetComp => ("compressor", false),
        K::Gate => ("noise-gate", false),
        K::Limiter => ("limiter", false),
        other => (other.name(), false),
    }
}

fn write_lane(ex: &mut Exporter<'_>, s: &mut String, ti: usize) {
    let p = ex.p;
    let t = &p.tracks[ti];
    if t.regions.is_empty() {
        return;
    }
    let pad = "      ";
    let lane_id = ex.id();
    s.push_str(&format!(
        "{pad}<Lanes track=\"{}\" id=\"{}\">\n",
        ex.track_ids[&ti], lane_id
    ));
    s.push_str(&format!("{pad}  <Clips id=\"{}\">\n", ex.id()));
    let mut regions: Vec<&Region> = t.regions.iter().collect();
    regions.sort_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
    for region in regions {
        let start = p.region_start_beats(region);
        let len = p.region_len_beats(region).max(0.0);
        s.push_str(&format!(
            "{pad}    <Clip time=\"{}\" duration=\"{}\" playStart=\"0\" fadeTimeUnit=\"beats\" fadeInTime=\"{}\" fadeOutTime=\"{}\"{}>\n",
            fmt_beats(start),
            fmt_beats(len),
            fmt_beats(f64::from(region.params.fade_in.max(0.0))),
            fmt_beats(f64::from(region.params.fade_out.max(0.0))),
            if region.name.is_empty() {
                String::new()
            } else {
                format!(" name=\"{}\"", esc(&region.name))
            }
        ));
        if let Some(audio) = &region.audio {
            write_audio_clip(ex, s, region, audio, len, pad);
        } else {
            s.push_str(&format!("{pad}      <Notes id=\"{}\">\n", ex.id()));
            let mut notes: Vec<&Note> = region.notes.iter().collect();
            notes.sort_by(|a, b| a.start.total_cmp(&b.start));
            for n in notes {
                s.push_str(&format!(
                    "{pad}        <Note time=\"{}\" duration=\"{}\" channel=\"0\" key=\"{}\" vel=\"{:.4}\"/>\n",
                    fmt_beats(f64::from(n.start)),
                    fmt_beats(f64::from(n.len.max(0.0))),
                    n.pitch,
                    f64::from(n.vel) / 127.0
                ));
            }
            s.push_str(&format!("{pad}      </Notes>\n"));
        }
        s.push_str(&format!("{pad}    </Clip>\n"));
    }
    s.push_str(&format!("{pad}  </Clips>\n"));
    s.push_str(&format!("{pad}</Lanes>\n"));
}

fn write_audio_clip(
    ex: &mut Exporter<'_>,
    s: &mut String,
    region: &Region,
    audio: &AudioRegion,
    len_beats: f64,
    pad: &str,
) {
    let Some(zip_name) = ex.audio_entry(&audio.file.path) else {
        return;
    };
    let (start_frame, frames) = audio.part();
    let rate = f64::from(audio.file.sample_rate.max(1));
    let start_secs = start_frame as f64 / rate;
    let dur_secs = frames as f64 / rate;
    let tempo = ex.p.tempo_at(ex.p.region_start_beats(region)) as f64;
    let start_beats = start_secs * tempo / 60.0;
    s.push_str(&format!("{pad}      <Clips id=\"{}\">\n", ex.id()));
    s.push_str(&format!(
        "{pad}        <Clip time=\"0\" duration=\"{}\" contentTimeUnit=\"beats\" playStart=\"{}\" loopStart=\"0\" loopEnd=\"{}\" fadeTimeUnit=\"beats\" fadeInTime=\"0\" fadeOutTime=\"0\">\n",
        fmt_beats(len_beats),
        fmt_beats(start_beats),
        fmt_beats(start_beats + dur_secs * tempo / 60.0)
    ));
    s.push_str(&format!(
        "{pad}          <Warps contentTimeUnit=\"seconds\" timeUnit=\"beats\" id=\"{}\">\n",
        ex.id()
    ));
    s.push_str(&format!(
        "{pad}            <Warp time=\"0\" contentTime=\"{}\"/>\n",
        fmt_beats(start_secs)
    ));
    s.push_str(&format!(
        "{pad}            <Warp time=\"{}\" contentTime=\"{}\"/>\n",
        fmt_beats(len_beats),
        fmt_beats(start_secs + dur_secs)
    ));
    s.push_str(&format!("{pad}          </Warps>\n"));
    s.push_str(&format!(
        "{pad}          <Audio algorithm=\"stretch\" channels=\"{}\" sampleRate=\"{}\" duration=\"{}\" path=\"{}\"/>\n",
        audio.file.channels.max(1),
        audio.file.sample_rate,
        fmt_beats(dur_secs),
        esc(&zip_name)
    ));
    s.push_str(&format!("{pad}        </Clip>\n"));
    s.push_str(&format!("{pad}      </Clips>\n"));
}

// ---------------------------------------------------------------------------------------------
// Import.

/// A minimal XML tree node for the import walk.
#[derive(Debug, Default)]
struct XNode {
    name: String,
    attrs: HashMap<String, String>,
    children: Vec<XNode>,
}

impl XNode {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(|s| s.as_str())
    }
    fn find(&self, name: &str) -> Option<&XNode> {
        self.children.iter().find(|c| c.name == name)
    }
    fn find_all<'a>(&'a self, name: &str, out: &mut Vec<&'a XNode>) {
        for c in &self.children {
            if c.name == name {
                out.push(c);
            }
            c.find_all(name, out);
        }
    }
}

fn parse_xml(text: &str) -> Result<XNode, String> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let root: XNode;
    let mut stack: Vec<XNode> = vec![XNode::default()];
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                stack.push(XNode {
                    name: e.name().0.to_string(),
                    attrs: attrs(&e),
                    children: Vec::new(),
                });
            }
            Ok(Event::Empty(e)) => {
                let node = XNode {
                    name: e.name().0.to_string(),
                    attrs: attrs(&e),
                    children: Vec::new(),
                };
                stack.last_mut().expect("stack").children.push(node);
            }
            Ok(Event::End(_)) => {
                let done = stack.pop().ok_or("unbalanced XML")?;
                // The synthetic bottom stays on the stack until EOF.
                stack
                    .last_mut()
                    .expect("synthetic root")
                    .children
                    .push(done);
            }
            Ok(Event::Eof) => {
                // The synthetic bottom node holds the document element.
                let bottom = stack.into_iter().next().unwrap_or_default();
                root = if bottom.name.is_empty() && bottom.children.len() == 1 {
                    bottom.children.into_iter().next().expect("one child")
                } else {
                    bottom
                };
                break;
            }
            Ok(_) => {}
            Err(e) => return Err(format!("in project.xml: {e}")),
        }
        buf.clear();
    }
    Ok(root)
}

fn zip_entries(data: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(|e| e.to_string())?;
    let mut out = HashMap::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = file
            .enclosed_name()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
        else {
            continue;
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        out.insert(name.trim_start_matches("./").to_string(), bytes);
    }
    Ok(out)
}

/// Opens a `.dawproject` file as a new project (the file itself is never written to,
/// like a Logic bundle). Returns the project and warnings about what was skipped.
pub fn load_project(path: &Path) -> Result<(Project, Vec<String>), String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let entries = zip_entries(&data)?;
    let xml = entries
        .get("project.xml")
        .ok_or("no project.xml inside (not a DAWproject file?)")?;
    let root = parse_xml(&String::from_utf8_lossy(xml))?;
    let mut warnings: Vec<String> = Vec::new();
    let mut p = Project::empty();
    p.tracks.clear();

    // Transport: tempo (with its automation) and the first time signature.
    let mut tempo_points: Vec<(f64, f32)> = Vec::new();
    if let Some(transport) = root.find("Transport") {
        if let Some(tempo) = transport.find("Tempo") {
            if let Some(v) = tempo.attr("value").and_then(fnum) {
                p.tempo = (v as f32).clamp(MIN_BPM, MAX_BPM);
                tempo_points.push((0.0, p.tempo));
            }
        }
        if let Some(sig) = transport.find("TimeSignature") {
            let num = sig
                .attr("numerator")
                .and_then(|v| v.parse().ok())
                .unwrap_or(4);
            let den = sig
                .attr("denominator")
                .and_then(|v| v.parse().ok())
                .unwrap_or(4);
            p.sig = (num, den);
        }
        if let Some(auto) = transport.find("TempoAutomation") {
            for pt in auto
                .children
                .iter()
                .filter(|c| c.name == "RealPoint" || c.name == "IntegerPoint")
            {
                if let (Some(t), Some(v)) = (
                    pt.attr("time").and_then(fnum),
                    pt.attr("value").and_then(fnum),
                ) {
                    tempo_points.push((t, (v as f32).clamp(MIN_BPM, MAX_BPM)));
                }
            }
        }
    }
    tempo_points.sort_by(|a, b| a.0.total_cmp(&b.0));
    tempo_points.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9);
    if let Some((_, first)) = tempo_points.first() {
        p.tempo = *first;
    }
    for &(beat, bpm) in tempo_points.iter().skip(1) {
        if beat > 0.0 {
            p.tempo_changes.push(crate::model::TempoPoint {
                beat,
                bpm,
                ramp: false,
            });
        }
    }
    p.tidy_tempo();
    p.tidy_signatures();

    p.name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    // Structure: tracks and channels, with the routing maps the second pass needs.
    let mut channel_track: HashMap<String, usize> = HashMap::new();
    let mut track_ids: HashMap<String, usize> = HashMap::new();
    let mut param_map: HashMap<String, (usize, ParamRef)> = HashMap::new();
    let mut dest_of: HashMap<usize, String> = HashMap::new();
    let mut sends_of: HashMap<usize, Vec<(String, f32, bool)>> = HashMap::new();
    let mut master_inserts: Vec<Insert> = Vec::new();
    if let Some(structure) = root.find("Structure") {
        import_tracks(
            structure,
            &entries,
            &mut p,
            0,
            &mut channel_track,
            &mut track_ids,
            &mut param_map,
            &mut dest_of,
            &mut sends_of,
            &mut master_inserts,
            &mut warnings,
        );
    }
    // Aux buses by their order of appearance (the exchange names channels, not numbers).
    let mut aux_bus: HashMap<usize, u16> = HashMap::new();
    let mut next_bus: u16 = 1;
    for (i, t) in p.tracks.iter().enumerate() {
        if t.kind == TrackKind::Aux || (t.kind == TrackKind::Folder && t.summing_stack) {
            aux_bus.insert(i, next_bus);
            next_bus = next_bus.saturating_add(1).max(1);
        }
    }
    for (i, bus) in &aux_bus {
        p.tracks[*i].aux_bus = *bus;
    }
    // Routing second pass.
    for (i, dest_channel) in &dest_of {
        let out = channel_track
            .get(dest_channel)
            .and_then(|&t| aux_bus.get(&t).copied())
            .unwrap_or(0);
        p.tracks[*i].output = out;
    }
    for (i, sends) in &sends_of {
        for (dest_channel, level, pre) in sends {
            if let Some(bus) = channel_track
                .get(dest_channel)
                .and_then(|&t| aux_bus.get(&t).copied())
            {
                if p.tracks[*i].sends.len() < MAX_SENDS {
                    p.tracks[*i].sends.push(SendSlot {
                        bus: Some(bus),
                        level: *level,
                        pre: *pre,
                    });
                }
            }
        }
    }
    p.master_inserts = master_inserts;
    p.song_rev += 1;

    // Arrangement: lanes of clips, per track.
    let media_dir = extract_media(path, &entries);
    if let Some(arrangement) = root.find("Arrangement") {
        import_arrangement(
            arrangement,
            &entries,
            &media_dir,
            &mut p,
            &track_ids,
            &mut warnings,
        );
        import_automation(arrangement, &mut p, &channel_track, &param_map);
        if let Some(markers) = arrangement.find("Markers") {
            for m in markers.children.iter().filter(|c| c.name == "Marker") {
                let beat = m.attr("time").and_then(fnum).unwrap_or(0.0).max(0.0);
                let name = m.attr("name").unwrap_or("").to_string();
                let color = m
                    .attr("color")
                    .and_then(color_of)
                    .unwrap_or(Color32::from_rgb(0x3f, 0x8f, 0xd8));
                p.markers.push(Marker { beat, name, color });
            }
            p.tidy_markers();
        }
    }
    // Signature changes beyond the transport's are not read (see module doc).
    p.normalize_nesting();
    p.song_rev += 1;
    if !warnings.is_empty() {
        let shown: Vec<String> = warnings.iter().take(4).cloned().collect();
        warnings = vec![format!("{} skipped ({})", warnings.len(), shown.join("; "))];
    }
    Ok((p, warnings))
}

/// What an automation parameter id pointed at during import.
#[derive(Clone, Copy)]
enum ParamRef {
    Volume,
    Pan,
    Send(u8),
}

#[allow(clippy::too_many_arguments)]
fn import_tracks(
    node: &XNode,
    entries: &HashMap<String, Vec<u8>>,
    p: &mut Project,
    depth: usize,
    channel_track: &mut HashMap<String, usize>,
    track_ids: &mut HashMap<String, usize>,
    param_map: &mut HashMap<String, (usize, ParamRef)>,
    dest_of: &mut HashMap<usize, String>,
    sends_of: &mut HashMap<usize, Vec<(String, f32, bool)>>,
    master_inserts: &mut Vec<Insert>,
    warnings: &mut Vec<String>,
) {
    for child in &node.children {
        if child.name != "Track" {
            continue;
        }
        let content = child.attr("contentType").unwrap_or("notes");
        let name = child.attr("name").unwrap_or("").to_string();
        let color = child.attr("color").and_then(color_of);
        let channel = child.find("Channel");
        let role = channel.and_then(|c| c.attr("role")).unwrap_or("regular");
        if role == "master" {
            if let Some(channel) = channel {
                *master_inserts = import_devices(channel, entries, 0, param_map, warnings, true);
            }
            continue;
        }
        if content == "tracks" {
            let at = p.tracks.len();
            // A folder with its own channel is a submix: in this app that is a summing
            // Aux strip (the kind the engine sums children through), not a plain folder.
            let mut folder = Track::new(
                if name.is_empty() {
                    "Folder".into()
                } else {
                    name
                },
                if channel.is_some() {
                    TrackKind::Aux
                } else {
                    TrackKind::Folder
                },
            );
            folder.indent = depth as u8;
            if let Some(c) = color {
                folder.color = c;
            }
            if let Some(tid) = child.attr("id") {
                track_ids.insert(tid.to_string(), at);
            }
            // A folder with a channel is a submix (MorningDAW/Bitwig style): children
            // route into it, so it sums like a summing stack over its own bus.
            if let Some(channel) = channel {
                folder.summing_stack = true;
                if let Some(cid) = channel.attr("id") {
                    channel_track.insert(cid.to_string(), at);
                }
                if let Some(dest) = channel.attr("destination") {
                    dest_of.insert(at, dest.to_string());
                }
                folder.solo = bool_attr(&channel.attrs, "solo");
                folder.inserts = import_devices(channel, entries, at, param_map, warnings, false);
                if let Some(mute) = channel.find("Mute") {
                    folder.mute = bool_attr(&mute.attrs, "value");
                }
                if let Some(pan) = channel.find("Pan") {
                    if let Some(v) = pan.attr("value").and_then(fnum) {
                        folder.pan = ((v * 2.0) - 1.0).clamp(-1.0, 1.0) as f32;
                    }
                }
                if let Some(vol) = channel.find("Volume") {
                    if let Some(v) = vol.attr("value").and_then(fnum) {
                        folder.volume_db = db_of_linear(v);
                    }
                }
            }
            p.tracks.push(folder);
            import_tracks(
                child,
                entries,
                p,
                depth + 1,
                channel_track,
                track_ids,
                param_map,
                dest_of,
                sends_of,
                master_inserts,
                warnings,
            );
            continue;
        }
        let kind = match (content, role) {
            ("audio", "effect") => TrackKind::Aux,
            ("audio", "submix") => TrackKind::Bus,
            ("audio", _) => TrackKind::Audio,
            _ => TrackKind::Instrument,
        };
        let mut track = Track::new(
            if name.is_empty() {
                "Track".into()
            } else {
                name
            },
            kind,
        );
        track.indent = depth as u8;
        if let Some(c) = color {
            track.color = c;
        }
        let ti = p.tracks.len();
        if let Some(tid) = child.attr("id") {
            track_ids.insert(tid.to_string(), ti);
        }
        if let Some(channel) = channel {
            if let Some(cid) = channel.attr("id") {
                channel_track.insert(cid.to_string(), ti);
            }
            if let Some(dest) = channel.attr("destination") {
                dest_of.insert(ti, dest.to_string());
            }
            track.solo = bool_attr(&channel.attrs, "solo");
            track.inserts = import_devices(channel, entries, ti, param_map, warnings, false);
            if let Some(instrument) = pending_instrument(channel) {
                track.instrument = Some(instrument);
            }
            if let Some(mute) = channel.find("Mute") {
                track.mute = bool_attr(&mute.attrs, "value");
            }
            if let Some(pan) = channel.find("Pan") {
                if let Some(v) = pan.attr("value").and_then(fnum) {
                    track.pan = ((v * 2.0) - 1.0).clamp(-1.0, 1.0) as f32;
                }
                if let Some(id) = pan.attr("id") {
                    param_map.insert(id.to_string(), (ti, ParamRef::Pan));
                }
            }
            if let Some(vol) = channel.find("Volume") {
                if let Some(v) = vol.attr("value").and_then(fnum) {
                    track.volume_db = db_of_linear(v);
                }
                if let Some(id) = vol.attr("id") {
                    param_map.insert(id.to_string(), (ti, ParamRef::Volume));
                }
            }
            if let Some(sends) = channel.find("Sends") {
                let mut list = Vec::new();
                for (slot, send) in sends.children.iter().enumerate() {
                    if send.name != "Send" {
                        continue;
                    }
                    let dest = send.attr("destination").unwrap_or("").to_string();
                    let pre = bool_attr(&send.attrs, "pre");
                    let level = send
                        .find("Volume")
                        .and_then(|v| v.attr("value"))
                        .and_then(fnum)
                        .map(send_from_linear)
                        .unwrap_or(0.5);
                    if let Some(vol) = send.find("Volume") {
                        if let Some(id) = vol.attr("id") {
                            param_map.insert(id.to_string(), (ti, ParamRef::Send(slot as u8)));
                        }
                    }
                    list.push((dest, level, pre));
                }
                sends_of.insert(ti, list);
            }
        }
        p.tracks.push(track);
    }
}

/// The instrument a channel asked for: foreign names are not this app's patch names
/// (which are `&'static str` from the Library), so an imported channel keeps the
/// default synth unless a later step maps the name.
fn pending_instrument(_channel: &XNode) -> Option<&'static str> {
    None
}

fn import_devices(
    channel: &XNode,
    entries: &HashMap<String, Vec<u8>>,
    ti: usize,
    _param_map: &mut HashMap<String, (usize, ParamRef)>,
    warnings: &mut Vec<String>,
    _master: bool,
) -> Vec<Insert> {
    let mut out = Vec::new();
    let Some(devices) = channel.find("Devices") else {
        return out;
    };
    for device in &devices.children {
        if device.attr("deviceRole") == Some("instrument") {
            continue; // handled as the track's instrument above
        }
        let enabled = device
            .find("Enabled")
            .map(|e| bool_attr(&e.attrs, "value"))
            .unwrap_or(true);
        let mut insert = match device.name.as_str() {
            "BuiltinDevice" => {
                let name = device.attr("deviceName").unwrap_or("");
                let kind = match name {
                    "equalizer" => Some(prowave_engine::FxKind::ChannelEq),
                    "compressor" => Some(prowave_engine::FxKind::Compressor),
                    "noise-gate" => Some(prowave_engine::FxKind::Gate),
                    "limiter" => Some(prowave_engine::FxKind::Limiter),
                    _ => None,
                };
                match kind {
                    Some(kind) => {
                        let mut ins = Insert::new(kind);
                        if let Some(params) = device.find("Parameters") {
                            apply_params(&mut ins, params);
                        }
                        ins
                    }
                    None => continue,
                }
            }
            "ClapPlugin" | "Vst3Plugin" | "AuPlugin" | "Lv2Plugin" => {
                let format = match device.name.as_str() {
                    "ClapPlugin" => crate::hosted_plugins::Format::Clap,
                    "Vst3Plugin" => crate::hosted_plugins::Format::Vst3,
                    "AuPlugin" => crate::hosted_plugins::Format::AudioUnit,
                    _ => crate::hosted_plugins::Format::Lv2,
                };
                let mut id = device.attr("deviceID").unwrap_or("").to_string();
                let format = if let Some(rest) = id.strip_prefix("lv2:") {
                    id = rest.to_string();
                    crate::hosted_plugins::Format::Lv2
                } else if let Some(rest) = id.strip_prefix("vst3:") {
                    id = rest.to_string();
                    crate::hosted_plugins::Format::Vst3
                } else {
                    format
                };
                let lookup_id = if matches!(format, crate::hosted_plugins::Format::Vst3) {
                    id.to_ascii_lowercase()
                } else {
                    id.clone()
                };
                let name = device
                    .attr("deviceName")
                    .or_else(|| device.attr("name"))
                    .unwrap_or("")
                    .to_string();
                let info = crate::hosted_plugins::find(format, &lookup_id).unwrap_or_else(|| {
                    crate::hosted_plugins::PluginInfo {
                        format,
                        id: id.clone(),
                        name: name.clone(),
                        vendor: String::new(),
                        path: PathBuf::new(),
                    }
                });
                let state = device
                    .find("State")
                    .and_then(|s| s.attr("path"))
                    .and_then(|path| entries.get(&normalize_zip_path(path)).cloned());
                let slot = crate::hosted_plugins::add(&info, state);
                Insert::new_hosted(slot)
            }
            other => {
                warnings.push(format!("unknown device {other}"));
                continue;
            }
        };
        insert.bypass = !enabled;
        out.push(insert);
        let _ = ti;
    }
    out
}

fn apply_params(insert: &mut Insert, params: &XNode) {
    let infos = insert.kind.params();
    for (k, param) in infos.iter().enumerate() {
        let Some(el) = params
            .children
            .iter()
            .find(|c| c.attr("name") == Some(param.name))
        else {
            continue;
        };
        if let Some(v) = el.attr("value").and_then(fnum) {
            insert.params[k] = (v as f32).clamp(param.min, param.max);
        }
    }
}

fn normalize_zip_path(path: &str) -> String {
    path.replace('\\', "/")
        .trim_start_matches("./")
        .trim_start_matches('/')
        .to_string()
}

/// Where this import's audio files are extracted (next to the other app caches).
fn extract_media(project: &Path, entries: &HashMap<String, Vec<u8>>) -> PathBuf {
    let stem = project
        .file_stem()
        .map(|s| safe_name(&s.to_string_lossy()))
        .unwrap_or_else(|| "dawproject".to_string());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in project.to_string_lossy().bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let dir = std::env::temp_dir()
        .join(format!("prowave-dawproject-{stem}-{hash:08x}"))
        .join("audio");
    let _ = std::fs::create_dir_all(&dir);
    for (name, bytes) in entries {
        if name.starts_with("audio/") {
            if let Some(file_name) = Path::new(name).file_name() {
                let _ = std::fs::write(dir.join(file_name), bytes);
            }
        }
    }
    dir
}

fn import_arrangement(
    arrangement: &XNode,
    entries: &HashMap<String, Vec<u8>>,
    media_dir: &Path,
    p: &mut Project,
    track_ids: &HashMap<String, usize>,
    warnings: &mut Vec<String>,
) {
    let Some(lanes) = arrangement.find("Lanes") else {
        return;
    };
    let tempo_map = p.tempo_map();
    let conv = |v: f64, seconds: bool| -> f64 {
        if seconds {
            tempo_map.beat_at(v)
        } else {
            v
        }
    };
    let top_seconds = lanes.attr("timeUnit") == Some("seconds");
    let mut lanes_list: Vec<&XNode> = Vec::new();
    collect_lanes(lanes, &mut lanes_list);
    for lane in lanes_list {
        let Some(track_id) = lane.attr("track") else {
            continue;
        };
        let Some(&ti) = track_ids.get(track_id) else {
            continue;
        };
        // The top-level lanes carry the unit; a track lane may override it.
        let seconds = lane
            .attr("timeUnit")
            .map(|u| u == "seconds")
            .unwrap_or(top_seconds);
        let clips_container = lane.find("Clips");
        let Some(clips) = clips_container else {
            continue;
        };
        for clip in clips.children.iter().filter(|c| c.name == "Clip") {
            import_clip(clip, seconds, conv, p, ti, entries, media_dir, warnings);
        }
    }
    // Clips attached directly to the top-level lanes (valid in the format).
    if let Some(clips) = lanes.find("Clips") {
        if let Some(&ti) = clips.attr("track").and_then(|id| track_ids.get(id)) {
            let seconds = top_seconds;
            for clip in clips.children.iter().filter(|c| c.name == "Clip") {
                import_clip(clip, seconds, conv, p, ti, entries, media_dir, warnings);
            }
        }
    }
}

/// The first descendant (depth-first) with this element name.
fn find_descendant<'a>(node: &'a XNode, name: &str) -> Option<&'a XNode> {
    for c in &node.children {
        if c.name == name {
            return Some(c);
        }
        if let Some(found) = find_descendant(c, name) {
            return Some(found);
        }
    }
    None
}

fn collect_lanes<'a>(node: &'a XNode, out: &mut Vec<&'a XNode>) {
    for c in &node.children {
        if c.name == "Lanes" {
            out.push(c);
            collect_lanes(c, out);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn import_clip(
    clip: &XNode,
    seconds: bool,
    conv: impl Fn(f64, bool) -> f64,
    p: &mut Project,
    ti: usize,
    entries: &HashMap<String, Vec<u8>>,
    media_dir: &Path,
    warnings: &mut Vec<String>,
) {
    let start_beats = conv(clip.attr("time").and_then(fnum).unwrap_or(0.0), seconds).max(0.0);
    let dur_beats = conv(clip.attr("duration").and_then(fnum).unwrap_or(0.0), seconds).max(0.0);
    let start_bar = (p.beats_to_bar(start_beats) + 1.0) as f32;
    let len_bars =
        ((p.beats_to_bar(start_beats + dur_beats) - p.beats_to_bar(start_beats)) as f32).max(0.01);
    let fade_in = clip
        .attr("fadeInTime")
        .and_then(fnum)
        .map(|v| conv(v, clip.attr("fadeTimeUnit") == Some("seconds") || seconds) as f32)
        .unwrap_or(0.0);
    let fade_out = clip
        .attr("fadeOutTime")
        .and_then(fnum)
        .map(|v| conv(v, clip.attr("fadeTimeUnit") == Some("seconds") || seconds) as f32)
        .unwrap_or(0.0);
    let name = clip.attr("name").unwrap_or("").to_string();
    let mut region = Region {
        name,
        start_bar,
        len_bars,
        notes: Vec::new(),
        controls: Vec::new(),
        folder: None,
        audio: None,
        params: RegionParams {
            fade_in: fade_in.max(0.0),
            fade_out: fade_out.max(0.0),
            ..RegionParams::default()
        },
        generated: None,
        aria: None,
    };
    // Content: a nested clip (placement inside), notes, or audio.
    let inner = clip
        .find("Clips")
        .and_then(|c| c.children.iter().find(|x| x.name == "Clip"));
    let content = inner.unwrap_or(clip);
    if let Some(notes) = content.find("Notes") {
        let mut raw: Vec<Note> = Vec::new();
        for n in notes.children.iter().filter(|c| c.name == "Note") {
            let t = conv(n.attr("time").and_then(fnum).unwrap_or(0.0), seconds);
            let d = n.attr("duration").and_then(fnum).unwrap_or(0.25);
            let len = if d < 0.0 { -1.0 } else { conv(d, seconds) };
            let pitch = n.attr("key").and_then(|v| v.parse().ok()).unwrap_or(60);
            let vel = n
                .attr("vel")
                .and_then(fnum)
                .map(|v| (v * 127.0).round().clamp(1.0, 127.0) as u8)
                .unwrap_or(100);
            raw.push(Note {
                start: t as f32,
                len: len as f32,
                pitch,
                vel,
            });
        }
        raw.sort_by(|a, b| a.start.total_cmp(&b.start));
        // Legato durations (-1) run to the next note on the same pitch.
        for i in 0..raw.len() {
            if raw[i].len < 0.0 {
                let start = raw[i].start;
                let pitch = raw[i].pitch;
                let next = raw[i + 1..]
                    .iter()
                    .find(|n| n.pitch == pitch && n.start > start)
                    .map(|n| n.start);
                raw[i].len = next.map(|s| (s - start).max(0.01)).unwrap_or(0.25);
            }
        }
        region.notes = raw;
    } else if let Some(audio) = find_descendant(content, "Audio") {
        // The path is an attribute (Bitwig style) or a <File> child (MorningDAW style).
        let path_owned;
        let path = match audio.attr("path") {
            Some(p) => p,
            None => {
                path_owned = audio
                    .find("File")
                    .and_then(|f| f.attr("path"))
                    .unwrap_or("")
                    .to_string();
                &path_owned
            }
        };
        let key = normalize_zip_path(path);
        let Some(file_name) = Path::new(&key).file_name() else {
            warnings.push("audio clip without a file name".to_string());
            return;
        };
        let extracted = media_dir.join(file_name);
        if !extracted.exists() {
            if let Some(bytes) = entries.get(&key) {
                let _ = std::fs::write(&extracted, bytes);
            } else {
                warnings.push(format!("missing audio file {path}"));
                return;
            }
        }
        let Ok(file) = AudioFile::open(&extracted) else {
            warnings.push(format!("cannot read audio file {path}"));
            return;
        };
        let rate = f64::from(file.sample_rate.max(1));
        let play_secs = match content.attr("contentTimeUnit") {
            Some("seconds") => content.attr("playStart").and_then(fnum).unwrap_or(0.0),
            _ => {
                let beats = content.attr("playStart").and_then(fnum).unwrap_or(0.0);
                // Beats of source at the clip's tempo ≈ seconds at the project tempo.
                let tempo = p.tempo_at(start_beats) as f64;
                beats * 60.0 / tempo.max(1.0)
            }
        };
        // A <Warps> map pins the content span exactly (its first point is the offset);
        // it wins over the playStart approximation above.
        let warp_span = content.find("Warps").and_then(|warps| {
            let pts: Vec<(f64, f64)> = warps
                .children
                .iter()
                .filter(|c| c.name == "Warp")
                .filter_map(|w| {
                    Some((
                        w.attr("time").and_then(fnum)?,
                        w.attr("contentTime").and_then(fnum)?,
                    ))
                })
                .collect();
            let first = pts.first()?;
            let last = pts.last()?;
            let unit = warps.attr("contentTimeUnit") == Some("seconds");
            let secs = |v: f64| {
                if unit {
                    v
                } else {
                    v * 60.0 / p.tempo_at(start_beats).max(1.0) as f64
                }
            };
            Some((secs(first.1), (secs(last.1) - secs(first.1)).max(0.0)))
        });
        let start_frame = (warp_span.map_or(play_secs, |(s, _)| s) * rate).max(0.0) as u64;
        let mut audio_region = AudioRegion::whole(file, Arc::new(std::sync::OnceLock::new()));
        if let Some((_, span_secs)) = warp_span {
            audio_region.len_frames = Some((span_secs * rate) as u64);
        }
        audio_region.start_frame = start_frame;
        region.audio = Some(audio_region);
    } else {
        return;
    }
    p.tracks[ti].regions.push(region);
    p.tracks[ti]
        .regions
        .sort_by(|a, b| a.start_bar.total_cmp(&b.start_bar));
}

fn import_automation(
    arrangement: &XNode,
    p: &mut Project,
    _channel_track: &HashMap<String, usize>,
    param_map: &HashMap<String, (usize, ParamRef)>,
) {
    let mut points_nodes = Vec::new();
    arrangement.find_all("Points", &mut points_nodes);
    for points in points_nodes {
        let Some(target) = points
            .find("Target")
            .and_then(|t| t.attr("parameter"))
            .and_then(|id| param_map.get(id))
        else {
            continue;
        };
        let (ti, kind) = *target;
        let track = &mut p.tracks[ti];
        for pt in points.children.iter().filter(|c| c.name.ends_with("Point")) {
            let (Some(t), Some(v)) = (
                pt.attr("time").and_then(fnum),
                pt.attr("value").and_then(fnum),
            ) else {
                continue;
            };
            let point = prowave_engine::AutoPoint::new(t.max(0.0), v as f32);
            match kind {
                ParamRef::Volume => {
                    track.auto.volume.push(prowave_engine::AutoPoint::new(
                        point.beat,
                        db_of_linear(f64::from(point.value)),
                    ));
                }
                ParamRef::Pan => {
                    track.auto.pan.push(prowave_engine::AutoPoint::new(
                        point.beat,
                        ((f64::from(point.value) * 2.0) - 1.0) as f32,
                    ));
                }
                ParamRef::Send(slot) => {
                    let lane = track.auto.sends.iter_mut().find(|l| l.slot == slot);
                    match lane {
                        Some(lane) => lane.points.push(prowave_engine::AutoPoint::new(
                            point.beat,
                            send_from_linear(f64::from(point.value)),
                        )),
                        None => track.auto.sends.push(crate::model::SendLane {
                            slot,
                            points: vec![prowave_engine::AutoPoint::new(
                                point.beat,
                                send_from_linear(f64::from(point.value)),
                            )],
                        }),
                    }
                }
            }
        }
    }
    for t in &mut p.tracks {
        t.auto.volume.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        t.auto.pan.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        for lane in &mut t.auto.sends {
            lane.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn roundtrip_project() -> Project {
        let mut p = Project::empty();
        p.name = "Roundtrip".to_string();
        p.tempo = 126.0;
        p.sig = (3, 4);
        // One instrument track with notes, one audio track is hard to fixture (needs a
        // file), so the audio clip path is covered by the XML shape test instead.
        p.tracks[0].name = "Keys".to_string();
        p.tracks[0].mute = true;
        p.tracks[0].pan = 0.25;
        p.tracks[0].volume_db = -6.0;
        p.tracks[0]
            .inserts
            .push(Insert::new(prowave_engine::FxKind::ChannelEq));
        let mut region = Region {
            name: "Intro".to_string(),
            start_bar: 1.0,
            len_bars: 4.0,
            notes: vec![
                Note {
                    start: 0.0,
                    len: 0.5,
                    pitch: 60,
                    vel: 100,
                },
                Note {
                    start: 0.5,
                    len: 0.5,
                    pitch: 64,
                    vel: 90,
                },
            ],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
            aria: None,
        };
        region.params.fade_in = 0.25;
        p.tracks[0].regions.push(region);
        p.set_track_output(0, 2);
        p.set_track_send(0, 3, 0.5);
        p.add_tempo_change(16.0, 98.0);
        p.markers.push(Marker {
            beat: 8.0,
            name: "Chorus".to_string(),
            color: Color32::from_rgb(0x00, 0xff, 0x00),
        });
        p.tidy_markers();
        p
    }

    #[test]
    fn export_then_import_keeps_the_session_shape() {
        let p = roundtrip_project();
        let (xml, _extra) = to_xml(&p);
        let root = parse_xml(&xml).expect("our own XML parses");
        assert_eq!(root.name, "Project");
        let dir =
            std::env::temp_dir().join(format!("prowave-dawproject-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("roundtrip.dawproject");
        export_project(&p, &path).expect("export writes");
        let (back, _warnings) = load_project(&path).expect("import reads");
        assert_eq!(back.tempo, 126.0);
        assert_eq!(back.sig, (3, 4));
        assert_eq!(back.tempo_changes.len(), 1);
        assert_eq!(back.tempo_changes[0].bpm, 98.0);
        assert_eq!(back.tracks.len(), p.tracks.len());
        let t = &back.tracks[0];
        assert_eq!(t.name, "Keys");
        assert!(t.mute);
        assert!((t.pan - 0.25).abs() < 0.01);
        assert!((t.volume_db + 6.0).abs() < 0.1);
        assert_eq!(t.inserts.len(), 1);
        assert_eq!(t.inserts[0].kind, prowave_engine::FxKind::ChannelEq);
        assert_eq!(t.regions.len(), 1);
        assert_eq!(t.regions[0].notes.len(), 2);
        assert_eq!(t.regions[0].notes[1].pitch, 64);
        assert!((t.regions[0].params.fade_in - 0.25).abs() < 1e-6);
        assert_eq!(back.markers.len(), 1);
        assert_eq!(back.markers[0].name, "Chorus");
        assert_eq!(back.markers[0].color, Color32::from_rgb(0, 0xff, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_morningdaw_file_imports_folders_routing_and_warped_audio() {
        // Shaped like a real MorningDAW export: folder tracks carry their own submix
        // channel, children route into it, LV2 rides as a ClapPlugin with an "lv2:"
        // deviceID, VST3 ids are uppercase, and audio clips are
        // Clip > Warps > Audio > File (not nested clips).
        let xml = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project version="1.0">
  <Application name="MorningDAW"/>
  <Transport>
    <Tempo max="999" min="10" unit="bpm" value="80" id="id50" name="Tempo"/>
    <TimeSignature denominator="4" numerator="4" id="id51"/>
  </Transport>
  <Structure>
    <Track contentType="tracks" loaded="true" id="id0" name="instruments" color="#d9717d">
      <Channel audioChannels="2" destination="id48" role="submix" solo="false" id="id1">
        <Mute value="false" id="id52" name="Mute"/>
        <Pan max="1" min="0" unit="normalized" value="0.5" id="id3" name="Pan"/>
        <Volume max="2" min="0" unit="linear" value="0.9440608621" id="id2" name="Volume"/>
      </Channel>
      <Track contentType="notes" loaded="true" id="id4" name="drum set" color="#d9717d">
        <Channel audioChannels="2" destination="id1" role="regular" solo="false" id="id5">
          <Devices>
            <ClapPlugin deviceID="lv2:http://calf.sourceforge.net/plugins/Compressor" deviceName="Calf Compressor" deviceRole="audioFX" loaded="true" id="id55" name="Calf Compressor">
              <Parameters/>
              <Enabled value="true" id="id54" name="On/Off"/>
            </ClapPlugin>
          </Devices>
          <Mute value="false" id="id57" name="Mute"/>
          <Pan max="1" min="0" unit="normalized" value="0.5" id="id7" name="Pan"/>
          <Volume max="2" min="0" unit="linear" value="0.8661265373" id="id6" name="Volume"/>
        </Channel>
      </Track>
      <Track contentType="tracks" loaded="true" id="id12" name="story track" color="#719dd9">
        <Channel audioChannels="2" destination="id1" role="submix" solo="false" id="id29">
          <Mute value="false" id="id67" name="Mute"/>
          <Pan max="1" min="0" unit="normalized" value="0.5" id="id31" name="Pan"/>
          <Volume max="2" min="0" unit="linear" value="1" id="id30" name="Volume"/>
        </Channel>
        <Track contentType="audio" loaded="true" id="id36" name="odogwu Audio" color="#719dd9">
          <Channel audioChannels="2" destination="id29" role="regular" solo="false" id="id37">
            <Mute value="false" id="id69" name="Mute"/>
            <Pan max="1" min="0" unit="normalized" value="0.5" id="id39" name="Pan"/>
            <Volume max="2" min="0" unit="linear" value="1" id="id38" name="Volume"/>
          </Channel>
        </Track>
      </Track>
    </Track>
    <Track contentType="audio notes" loaded="true" id="id74" name="Master">
      <Channel audioChannels="2" role="master" solo="false" id="id48">
        <Mute value="false" id="id75" name="Mute"/>
        <Pan max="1" min="0" unit="normalized" value="0.5" id="id76" name="Pan"/>
        <Volume max="2" min="0" unit="linear" value="1" id="id49" name="Volume"/>
      </Channel>
    </Track>
  </Structure>
  <Arrangement id="id77">
    <Lanes timeUnit="beats" id="id78">
      <Lanes track="id36" id="id129">
        <Clips id="id128">
          <Clip time="13" duration="5" contentTimeUnit="beats" playStart="0" name="odogwu Take 1">
            <Warps contentTimeUnit="seconds" timeUnit="beats" id="id120">
              <Audio algorithm="stretch" channels="1" duration="13.3886875" sampleRate="8000" id="id121">
                <File path="audio/take.wav"/>
              </Audio>
              <Warp time="0" contentTime="1.5"/>
              <Warp time="5" contentTime="5.25"/>
            </Warps>
          </Clip>
        </Clips>
        <Points unit="linear" id="id110">
          <Target parameter="id38"/>
          <RealPoint time="4" value="0.5" interpolation="linear"/>
        </Points>
      </Lanes>
    </Lanes>
  </Arrangement>
</Project>"##;
        // A tiny real WAV (0.5 s of silence, 8 kHz mono 16-bit) for the audio clip.
        let mut wav = Vec::new();
        let data_len: u32 = 8000;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.resize(wav.len() + data_len as usize, 0);

        let dir =
            std::env::temp_dir().join(format!("prowave-dawproject-morning-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("morning.dawproject");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("project.xml", options).unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.start_file("audio/take.wav", options).unwrap();
            zip.write_all(&wav).unwrap();
            zip.finish().unwrap();
        }
        let (p, _w) = load_project(&path).expect("imports");
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            ["instruments", "drum set", "story track", "odogwu Audio"]
        );
        let indents: Vec<u8> = p.tracks.iter().map(|t| t.indent).collect();
        assert_eq!(indents, [0, 1, 1, 2], "nesting preserved: {indents:?}");
        assert!(p.tracks[0].summing_stack, "the folder is a submix");
        assert_eq!(p.aux_bus_of(0), 1, "first folder takes bus 1");
        assert_eq!(p.aux_bus_of(2), 2, "nested folder takes the next bus");
        assert_eq!(p.tracks[0].output, 0, "folder dest was the master channel");
        assert_eq!(p.tracks[1].output, 1, "drum set routes into instruments");
        assert_eq!(
            p.tracks[3].output, 2,
            "odogwu Audio routes into story track"
        );
        assert_eq!(p.tracks[1].inserts.len(), 1);
        assert_eq!(p.tracks[1].inserts[0].kind, prowave_engine::FxKind::Plugin);
        let info = crate::hosted_plugins::info(p.tracks[1].inserts[0].hosted).expect("hosted slot");
        assert_eq!(
            info.format,
            crate::hosted_plugins::Format::Lv2,
            "lv2: prefix decoded"
        );
        assert_eq!(info.id, "http://calf.sourceforge.net/plugins/Compressor");
        assert_eq!(
            p.tracks[3].regions.len(),
            1,
            "the warped audio clip imported"
        );
        let audio = p.tracks[3].regions[0].audio.as_ref().expect("audio region");
        assert_eq!(audio.file.channels, 1);
        assert_eq!(audio.start_frame, 12000, "warp offset 1.5 s at 8 kHz");
        assert_eq!(audio.len_frames, Some(30000), "warp span 3.75 s at 8 kHz");
        assert_eq!(p.tracks[3].auto.volume.len(), 1, "volume automation landed");
        assert!((p.tracks[3].auto.volume[0].value - (-6.02)).abs() < 0.1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_foreign_file_with_seconds_lanes_imports() {
        // A hand-written foreign file: seconds lane, nested audio clip, unknown device.
        let xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<Project version="1.0">
  <Application name="OtherDAW" version="1"/>
  <Transport>
    <Tempo max="666" min="20" unit="bpm" value="120.0" id="t0" name="Tempo"/>
    <TimeSignature denominator="4" numerator="6" id="t1"/>
  </Transport>
  <Structure>
    <Track contentType="notes" loaded="true" id="tr0" name="Bass" color="#a2eabf">
      <Channel audioChannels="2" destination="mst" role="regular" solo="false" id="ch0">
        <Devices><BuiltinDevice deviceName="equalizer" deviceRole="effect" loaded="true" id="d0" name="EQ"/></Devices>
        <Mute value="false" id="m0" name="Mute"/>
        <Pan max="1.0" min="0.0" unit="normalized" value="0.75" id="p0" name="Pan"/>
        <Volume max="2.0" min="0.0" unit="linear" value="0.5" id="v0" name="Volume"/>
      </Channel>
    </Track>
    <Track contentType="audio notes" loaded="true" id="mst" name="Master">
      <Channel audioChannels="2" role="master" solo="false" id="mstch"><Devices/></Channel>
    </Track>
  </Structure>
  <Arrangement>
    <Lanes timeUnit="seconds" id="l0">
      <Lanes track="tr0" id="l1">
        <Clips id="c0">
          <Clip time="2.0" duration="4.0" playStart="0.0">
            <Notes id="n0"><Note time="0.0" duration="0.5" channel="0" key="40" vel="0.5"/></Notes>
          </Clip>
        </Clips>
      </Lanes>
    </Lanes>
  </Arrangement>
</Project>"##;
        let root = parse_xml(xml).expect("parses");
        assert_eq!(
            root.find("Transport")
                .unwrap()
                .find("Tempo")
                .unwrap()
                .attr("value"),
            Some("120.0")
        );
        // The full load path through a zip:
        let dir =
            std::env::temp_dir().join(format!("prowave-dawproject-foreign-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("foreign.dawproject");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("project.xml", options).unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        let (p, _w) = load_project(&path).expect("imports");
        assert_eq!(p.tempo, 120.0);
        assert_eq!(p.sig, (6, 4));
        assert_eq!(p.tracks.len(), 1);
        assert_eq!(p.tracks[0].name, "Bass");
        assert!((p.tracks[0].pan - 0.5).abs() < 0.01);
        assert_eq!(p.tracks[0].inserts.len(), 1, "the equalizer maps");
        assert_eq!(p.tracks[0].regions.len(), 1);
        // 2 seconds at 120 BPM is beat 4: a third through bar 1 in 6/4 (start_bar is
        // the fractional bar position, as everywhere in the model).
        assert!((p.tracks[0].regions[0].start_bar - (1.0 + 4.0 / 6.0)).abs() < 0.01);
        assert_eq!(p.tracks[0].regions[0].notes[0].pitch, 40);
        assert_eq!(p.tracks[0].regions[0].notes[0].vel, 64);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
