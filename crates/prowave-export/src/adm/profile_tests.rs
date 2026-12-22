//! A checker of the Dolby Atmos Master ADM Profile v1.1, written apart from the writer: it
//! reads a file back and lists what breaks the profile's tables.
use super::tests::{chunk, feed, programme};
use super::*;
use roxmltree::{Document, Node};
use std::collections::HashMap;

/// For each element: its allowed attributes, and its allowed children with their counts.
type Rule = (
    &'static [&'static str],
    &'static [(&'static str, usize, usize)],
);

const MANY: usize = 123;

fn rule(element: &str) -> Option<Rule> {
    Some(match element {
        "audioProgramme" => (
            &["audioProgrammeID", "audioProgrammeName", "start", "end"],
            &[("audioContentIDRef", 1, MANY)],
        ),
        "audioContent" => (
            &["audioContentID", "audioContentName"],
            &[("audioObjectIDRef", 1, MANY), ("dialogue", 1, 1)],
        ),
        "audioObject" => (
            &["audioObjectID", "audioObjectName", "start", "duration"],
            &[("audioPackFormatIDRef", 1, 1), ("audioTrackUIDRef", 1, 10)],
        ),
        "audioPackFormat" => (
            &[
                "audioPackFormatID",
                "audioPackFormatName",
                "typeLabel",
                "typeDefinition",
            ],
            &[("audioChannelFormatIDRef", 1, 10)],
        ),
        "audioChannelFormat" => (
            &[
                "audioChannelFormatID",
                "audioChannelFormatName",
                "typeLabel",
                "typeDefinition",
            ],
            &[("audioBlockFormat", 1, usize::MAX)],
        ),
        "audioStreamFormat" => (
            &[
                "audioStreamFormatID",
                "audioStreamFormatName",
                "formatLabel",
                "formatDefinition",
            ],
            &[
                ("audioChannelFormatIDRef", 1, 1),
                ("audioPackFormatIDRef", 1, 1),
                ("audioTrackFormatIDRef", 1, 1),
            ],
        ),
        "audioTrackFormat" => (
            &[
                "audioTrackFormatID",
                "audioTrackFormatName",
                "formatLabel",
                "formatDefinition",
            ],
            &[("audioStreamFormatIDRef", 1, 1)],
        ),
        "audioTrackUID" => (
            &["UID", "sampleRate", "bitDepth"],
            &[
                ("audioTrackFormatIDRef", 1, 1),
                ("audioPackFormatIDRef", 1, 1),
            ],
        ),
        _ => return None,
    })
}

const BED: [(&str, &str, [f64; 3]); 10] = [
    ("RoomCentricLeft", "RC_L", [-1.0, 1.0, 0.0]),
    ("RoomCentricRight", "RC_R", [1.0, 1.0, 0.0]),
    ("RoomCentricCenter", "RC_C", [0.0, 1.0, 0.0]),
    ("RoomCentricLFE", "RC_LFE", [-1.0, 1.0, -1.0]),
    ("RoomCentricLeftSideSurround", "RC_Lss", [-1.0, 0.0, 0.0]),
    ("RoomCentricRightSideSurround", "RC_Rss", [1.0, 0.0, 0.0]),
    ("RoomCentricLeftRearSurround", "RC_Lrs", [-1.0, -1.0, 0.0]),
    ("RoomCentricRightRearSurround", "RC_Rrs", [1.0, -1.0, 0.0]),
    ("RoomCentricLeftTopSurround", "RC_Lts", [-1.0, 0.0, 1.0]),
    ("RoomCentricRightTopSurround", "RC_Rts", [1.0, 0.0, 1.0]),
];

struct Check {
    errors: Vec<String>,
}

impl Check {
    fn that(&mut self, ok: bool, what: impl Into<String>) {
        if !ok {
            self.errors.push(what.into());
        }
    }
}

fn children<'a>(n: Node<'a, 'a>, name: &str) -> Vec<Node<'a, 'a>> {
    n.children()
        .filter(|c| c.tag_name().name() == name)
        .collect()
}

fn text<'a>(n: Node<'a, 'a>, name: &str) -> &'a str {
    children(n, name)
        .first()
        .and_then(|c| c.text())
        .map_or("", str::trim)
}

fn texts<'a>(n: Node<'a, 'a>, name: &str) -> Vec<&'a str> {
    children(n, name)
        .iter()
        .filter_map(|c| c.text())
        .map(str::trim)
        .collect()
}

/// `hh:mm:ss.fffff` in steps of 10 microseconds.
fn time(text: &str) -> Option<u64> {
    let b = text.as_bytes();
    if b.len() != 14 || b[2] != b':' || b[5] != b':' || b[8] != b'.' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| text.get(r)?.parse::<u64>().ok();
    Some(((n(0..2)? * 60 + n(3..5)?) * 60 + n(6..8)?) * 100_000 + n(9..14)?)
}

fn hex(text: &str) -> Option<u64> {
    u64::from_str_radix(text, 16).ok()
}

/// The `yyyyxxxx` of an identifier that starts with `prefix`, checked for its shape.
fn number(check: &mut Check, id: &str, prefix: &str, digits: usize) -> (u64, u64) {
    let body = id.strip_prefix(prefix).unwrap_or("");
    check.that(
        body.len() == digits && hex(body).is_some(),
        format!("{id}: not {prefix} and {digits} hex digits"),
    );
    let at = digits.saturating_sub(4);
    (
        body.get(..at).and_then(hex).unwrap_or(0),
        body.get(at..).and_then(hex).unwrap_or(0),
    )
}

/// The numbers run from `first` without a gap.
fn contiguous(check: &mut Check, mut numbers: Vec<u64>, first: u64, what: &str) {
    numbers.sort_unstable();
    let ok = numbers.iter().zip(first..).all(|(a, b)| *a == b);
    check.that(ok, format!("{what} are not numbered from {first:#x}"));
}

fn attributes(check: &mut Check, n: Node, allowed: &[&str]) {
    for a in n.attributes() {
        check.that(
            allowed.contains(&a.name()),
            format!("{} has attribute {}", n.tag_name().name(), a.name()),
        );
    }
}

fn structure(check: &mut Check, n: Node) {
    let name = n.tag_name().name();
    let Some((allowed, subs)) = rule(name) else {
        check.that(false, format!("element {name} is not in the profile"));
        return;
    };
    attributes(check, n, allowed);
    for c in n.children().filter(Node::is_element) {
        let sub = c.tag_name().name();
        check.that(
            subs.iter().any(|s| s.0 == sub),
            format!("{name} has child {sub}"),
        );
    }
    for (sub, low, high) in subs {
        let count = children(n, sub).len();
        check.that(
            (*low..=*high).contains(&count),
            format!("{name} has {count} {sub}"),
        );
    }
    for a in n.attributes().filter(|a| a.name().ends_with("Name")) {
        let len = a.value().chars().count();
        check.that((1..=64).contains(&len), format!("{name} name of {len}"));
    }
}

/// x, y, z of a block.
fn position(check: &mut Check, block: Node) -> [f64; 3] {
    let all = children(block, "position");
    check.that(all.len() == 3, "a block without 3 coordinates");
    let mut out = [f64::NAN; 3];
    for c in all {
        attributes(check, c, &["coordinate"]);
        let axis = ["X", "Y", "Z"]
            .iter()
            .position(|a| c.attribute("coordinate") == Some(a));
        let value = c.text().and_then(|t| t.trim().parse::<f64>().ok());
        match (axis, value) {
            (Some(i), Some(v)) if (-1.0..=1.0).contains(&v) => out[i] = v,
            _ => check.that(false, "a bad coordinate"),
        }
    }
    out
}

fn speaker_block(check: &mut Check, channel: Node, block: Node, at: usize) {
    let (name, label, place) = BED[at.min(9)];
    check.that(
        channel.attribute("audioChannelFormatName") == Some(name),
        format!("bed channel {at} is not {name}"),
    );
    attributes(check, block, &["audioBlockFormatID"]);
    let allowed = ["cartesian", "speakerLabel", "position"];
    for c in block.children().filter(Node::is_element) {
        check.that(
            allowed.contains(&c.tag_name().name()),
            format!("bed block has {}", c.tag_name().name()),
        );
    }
    check.that(text(block, "cartesian") == "1", "bed block not cartesian");
    check.that(text(block, "speakerLabel") == label, format!("not {label}"));
    let at = position(check, block);
    check.that(at == place, format!("{name} moved"));
}

/// The blocks of an object fill `duration` without gaps.
fn object_blocks(check: &mut Check, blocks: &[Node], duration: u64) {
    let mut at = 0;
    for (i, block) in blocks.iter().enumerate() {
        attributes(check, *block, &["audioBlockFormatID", "rtime", "duration"]);
        let allowed = [
            "cartesian",
            "gain",
            "importance",
            "position",
            "width",
            "depth",
            "height",
            "diffuse",
            "channelLock",
            "jumpPosition",
            "zoneExclusion",
        ];
        for c in block.children().filter(Node::is_element) {
            check.that(
                allowed.contains(&c.tag_name().name()),
                format!("object block has {}", c.tag_name().name()),
            );
        }
        let rtime = block.attribute("rtime").and_then(time);
        let length = block.attribute("duration").and_then(time);
        check.that(rtime == Some(at), format!("block {i} does not follow"));
        // Not shorter than the ramp into it (250 samples at 48 kHz).
        let least = if i == 0 { 1 } else { 521 };
        check.that(
            length.is_some_and(|l| l >= least),
            format!("block {i} is short"),
        );
        at += length.unwrap_or(0);
        check.that(text(*block, "cartesian") == "1", "not cartesian");
        let p = position(check, *block);
        check.that(p.iter().all(|v| v.is_finite()), "no position");
        let sizes: Vec<&str> = ["width", "depth", "height"]
            .iter()
            .flat_map(|n| texts(*block, n))
            .collect();
        let size_ok = sizes.is_empty()
            || (sizes.len() == 3
                && sizes.iter().all(|s| *s == sizes[0])
                && sizes[0]
                    .parse::<f64>()
                    .is_ok_and(|v| (0.0..=1.0).contains(&v)));
        check.that(size_ok, "size is not three equal values from 0 to 1");
        let jump = children(*block, "jumpPosition");
        check.that(
            jump.len() == 1 && text(*block, "jumpPosition") == "1",
            "jumpPosition is not 1",
        );
        let ramp = if i == 0 { "0.000000" } else { "0.005208" };
        check.that(
            jump.first()
                .is_some_and(|j| j.attribute("interpolationLength") == Some(ramp)),
            format!("block {i} interpolationLength is not {ramp}"),
        );
    }
    check.that(
        at == duration,
        format!("blocks end at {at}, not {duration}"),
    );
}

fn file(check: &mut Check, bytes: &[u8]) -> (u64, u32, usize) {
    check.that(
        &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE",
        "not a WAVE",
    );
    let fmt = chunk(bytes, b"fmt ");
    let u16_at = |i: usize| u16::from_le_bytes([fmt[i], fmt[i + 1]]);
    let rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
    let channels = usize::from(u16_at(2));
    check.that(u16_at(0) == 1, "format tag is not PCM");
    check.that(u16_at(14) == 24, "not 24 bits");
    check.that(rate == 48_000 || rate == 96_000, "not 48 or 96 kHz");
    check.that((1..=128).contains(&channels), "not 1 to 128 channels");
    let data = chunk(bytes, b"data").len();
    let frames = data / (channels.max(1) * 3);
    check.that(frames * channels * 3 == data, "a torn frame");
    check.that(!chunk(bytes, b"dbmd").is_empty(), "no dbmd");
    (frames as u64, rate, channels)
}

/// Everything that breaks the profile in the file.
fn violations(bytes: &[u8]) -> Vec<String> {
    let mut check = Check { errors: Vec::new() };
    let (frames, rate, channels) = file(&mut check, bytes);
    let axml = std::str::from_utf8(chunk(bytes, b"axml")).unwrap_or("");
    check.that(
        axml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"),
        "no XML 1.0 UTF-8 declaration",
    );
    let Ok(doc) = Document::parse(axml) else {
        check.that(false, "axml is not XML");
        return check.errors;
    };
    let root = doc.root_element();
    check.that(
        root.tag_name().name() == "ebuCoreMain"
            && root.tag_name().namespace() == Some("urn:ebu:metadata-schema:ebuCore_2016"),
        "not an ebuCore_2016 document",
    );
    let Some(format) = root
        .descendants()
        .find(|n| n.tag_name().name() == "audioFormatExtended")
    else {
        check.that(false, "no audioFormatExtended");
        return check.errors;
    };
    let mut kinds: HashMap<&str, Vec<Node>> = HashMap::new();
    for n in format.children().filter(Node::is_element) {
        structure(&mut check, n);
        kinds.entry(n.tag_name().name()).or_default().push(n);
    }
    let of = |kind: &str| kinds.get(kind).cloned().unwrap_or_default();
    let by = |kind: &str, attribute: &str| -> HashMap<String, Node> {
        of(kind)
            .into_iter()
            .filter_map(|n| Some((n.attribute(attribute)?.to_string(), n)))
            .collect()
    };
    let packs = by("audioPackFormat", "audioPackFormatID");
    let formats = by("audioChannelFormat", "audioChannelFormatID");
    let streams = by("audioStreamFormat", "audioStreamFormatID");
    let tracks = by("audioTrackFormat", "audioTrackFormatID");
    let uids = by("audioTrackUID", "UID");
    let objects = by("audioObject", "audioObjectID");
    for (kind, low, high) in [
        ("audioProgramme", 1, 1),
        ("audioContent", 1, MANY),
        ("audioObject", 1, MANY),
        ("audioPackFormat", 1, MANY),
        ("audioChannelFormat", 1, 128),
        ("audioStreamFormat", 1, 128),
        ("audioTrackFormat", 1, 128),
        ("audioTrackUID", 1, 128),
    ] {
        let count = of(kind).len();
        check.that((low..=high).contains(&count), format!("{count} {kind}"));
    }
    check.that(uids.len() == channels, "a channel without a track UID");

    // The programme lasts as long as the samples.
    let length = |n: &Node, a: &str| n.attribute(a).and_then(time);
    let mut duration = 0;
    for p in of("audioProgramme") {
        check.that(
            p.attribute("audioProgrammeID") == Some("APR_1001"),
            "APR id",
        );
        check.that(length(&p, "start") == Some(0), "programme start");
        duration = length(&p, "end").unwrap_or(0);
        let exact = (frames * 100_000 + u64::from(rate) / 2) / u64::from(rate);
        check.that(duration == exact, "programme end is not the end of data");
    }
    for c in of("audioContent") {
        let d = children(c, "dialogue");
        check.that(
            text(c, "dialogue") == "2"
                && d.first().and_then(|d| d.attribute("mixedContentKind")) == Some("0"),
            "dialogue is not 2 of mixed kind 0",
        );
        for r in texts(c, "audioObjectIDRef") {
            check.that(objects.contains_key(r), format!("no object {r}"));
        }
    }
    let content_numbers = of("audioContent")
        .iter()
        .map(|c| {
            number(
                &mut check,
                c.attribute("audioContentID").unwrap_or(""),
                "ACO_",
                4,
            )
            .1
        })
        .collect();
    contiguous(&mut check, content_numbers, 0x1001, "contents");

    // Objects: their numbers, their length, and the channels they hold.
    let mut used = Vec::new();
    let mut bed_channels = 0;
    let mut dynamic = 0;
    let mut reserved = Vec::new();
    for o in of("audioObject") {
        let id = o.attribute("audioObjectID").unwrap_or("");
        let (_, n) = number(&mut check, id, "AO_", 4);
        check.that(length(&o, "start") == Some(0), "object start");
        check.that(length(&o, "duration") == Some(duration), "object duration");
        let pack = packs.get(text(o, "audioPackFormatIDRef"));
        check.that(pack.is_some(), format!("{id} has no pack"));
        let kind = pack.and_then(|p| p.attribute("typeDefinition"));
        let mine = texts(o, "audioTrackUIDRef");
        if kind == Some("Objects") {
            dynamic += 1;
            check.that((0x100b..=0x1080).contains(&n), format!("{id} range"));
            check.that(mine.len() == 1, "a moving object with several tracks");
            reserved.push(n);
        } else {
            bed_channels += mine.len();
            check.that((0x1001..=0x1080).contains(&n), format!("{id} range"));
            reserved.extend(n..n + mine.len() as u64);
        }
        used.extend(mine);
    }
    let before = reserved.len();
    reserved.sort_unstable();
    reserved.dedup();
    check.that(reserved.len() == before, "object numbers collide");
    check.that(bed_channels <= 64, "more than 64 bed tracks");
    check.that(dynamic <= 118, "more than 118 objects");
    let mine = used.len();
    used.sort_unstable();
    used.dedup();
    check.that(
        used.len() == mine && used.len() == uids.len(),
        "track UIDs are not each in one object",
    );

    // Formats and their identifiers.
    let mut pack_numbers = Vec::new();
    for (id, p) in &packs {
        let (kind, n) = number(&mut check, id, "AP_", 8);
        pack_numbers.push(n);
        type_of(&mut check, id, *p, kind);
        for r in texts(*p, "audioChannelFormatIDRef") {
            let same = formats
                .get(r)
                .is_some_and(|c| c.attribute("typeDefinition") == p.attribute("typeDefinition"));
            check.that(same, format!("{id} holds a channel of another kind"));
        }
    }
    contiguous(&mut check, pack_numbers, 0x1001, "packs");
    let mut ordered: Vec<(&String, &Node)> = formats.iter().collect();
    ordered.sort_by_key(|f| f.0.to_lowercase().get(7..).map(str::to_string));
    let mut channel_numbers = Vec::new();
    let mut bed_at = 0;
    for (id, c) in ordered {
        let (kind, n) = number(&mut check, id, "AC_", 8);
        channel_numbers.push(n);
        type_of(&mut check, id, *c, kind);
        let blocks = children(*c, "audioBlockFormat");
        for (i, b) in blocks.iter().enumerate() {
            let want = format!("AB_{}_{:08x}", id.trim_start_matches("AC_"), i + 1);
            check.that(
                b.attribute("audioBlockFormatID")
                    .is_some_and(|got| got.eq_ignore_ascii_case(&want)),
                format!("block {i} of {id} is not {want}"),
            );
        }
        if c.attribute("typeDefinition") == Some("DirectSpeakers") {
            check.that(blocks.len() == 1, "a bed channel with several blocks");
            if let Some(block) = blocks.first() {
                speaker_block(&mut check, *c, *block, bed_at);
            }
            bed_at += 1;
        } else {
            object_blocks(&mut check, &blocks, duration);
        }
    }
    contiguous(&mut check, channel_numbers, 0x1001, "channels");
    let mut stream_numbers = Vec::new();
    for (id, s) in &streams {
        stream_numbers.push(number(&mut check, id, "AS_", 8).1);
        let channel = text(*s, "audioChannelFormatIDRef");
        let name = formats
            .get(channel)
            .and_then(|c| c.attribute("audioChannelFormatName"))
            .map(|n| format!("PCM_{n}"));
        check.that(
            s.attribute("audioStreamFormatName") == name.as_deref(),
            format!("{id} is not named after its channel"),
        );
        check.that(
            channel.get(3..) == id.get(3..),
            format!("{id} and {channel}"),
        );
        check.that(
            packs.contains_key(text(*s, "audioPackFormatIDRef")),
            format!("{id} has no pack"),
        );
        let track = text(*s, "audioTrackFormatIDRef");
        let back = tracks.get(track).is_some_and(|t| {
            text(*t, "audioStreamFormatIDRef") == id
                && t.attribute("audioTrackFormatName") == s.attribute("audioStreamFormatName")
        });
        check.that(back, format!("{id} and {track} do not agree"));
        pcm(&mut check, id, *s);
    }
    contiguous(&mut check, stream_numbers, 0x1001, "streams");
    for (id, t) in &tracks {
        check.that(
            id.starts_with("AT_") && id.len() == 14 && id.ends_with("_01"),
            format!("{id} is not AT_yyyyxxxx_01"),
        );
        pcm(&mut check, id, *t);
    }
    let uid_numbers = uids
        .keys()
        .map(|id| hex(id.trim_start_matches("ATU_")).unwrap_or(0))
        .collect();
    contiguous(&mut check, uid_numbers, 1, "track UIDs");
    for (id, u) in &uids {
        check.that(
            u.attribute("sampleRate") == Some(rate.to_string().as_str()),
            format!("{id} rate"),
        );
        check.that(u.attribute("bitDepth") == Some("24"), format!("{id} depth"));
    }
    chna(&mut check, chunk(bytes, b"chna"), &uids);
    check.errors
}

fn type_of(check: &mut Check, id: &str, n: Node, kind: u64) {
    let want = match kind {
        1 => ("0001", "DirectSpeakers"),
        3 => ("0003", "Objects"),
        _ => ("", ""),
    };
    check.that(
        n.attribute("typeLabel") == Some(want.0) && n.attribute("typeDefinition") == Some(want.1),
        format!("{id} type does not match its number"),
    );
}

fn pcm(check: &mut Check, id: &str, n: Node) {
    check.that(
        n.attribute("formatLabel") == Some("0001")
            && n.attribute("formatDefinition") == Some("PCM"),
        format!("{id} is not PCM"),
    );
}

/// The `chna` rows name the channels of the file as the track UIDs do.
fn chna(check: &mut Check, chna: &[u8], uids: &HashMap<String, Node>) {
    let count = usize::from(u16::from_le_bytes([chna[0], chna[1]]));
    check.that(count == uids.len(), "chna track count");
    check.that(chna[..2] == chna[2..4], "numTracks is not numUIDs");
    check.that(chna.len() == 4 + count * 40, "chna size");
    let field = |b: &[u8]| {
        String::from_utf8_lossy(b)
            .trim_end_matches('\0')
            .to_string()
    };
    for (i, row) in chna[4..].as_chunks::<40>().0.iter().enumerate() {
        check.that(
            usize::from(u16::from_le_bytes([row[0], row[1]])) == i + 1,
            "chna channels out of order",
        );
        let uid = field(&row[2..14]);
        let Some(u) = uids.get(&uid) else {
            check.that(false, format!("chna names {uid}"));
            continue;
        };
        check.that(
            field(&row[14..28]) == text(*u, "audioTrackFormatIDRef")
                && field(&row[28..39]) == text(*u, "audioPackFormatIDRef"),
            format!("chna and {uid} differ"),
        );
    }
}

fn written(p: &Programme) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    let tone = vec![0.1; p.frames as usize * p.channels()];
    write(&path, p, &mut feed(tone), Dither::None).unwrap();
    std::fs::read(&path).unwrap()
}

#[test]
fn a_moving_master_keeps_the_profile() {
    let mut p = programme(48_000);
    assert_eq!(violations(&written(&p)), Vec::<String>::new());
    p.sample_rate = 96_000;
    p.frames = 96_001;
    assert_eq!(violations(&written(&p)), Vec::<String>::new());
}

#[test]
fn a_bed_alone_and_a_full_room_keep_the_profile() {
    let mut p = programme(4_800);
    p.objects.clear();
    assert_eq!(violations(&written(&p)), Vec::<String>::new());
    let one = programme(4_800).objects.remove(1);
    p.objects = vec![one; MAX_OBJECTS];
    assert_eq!(violations(&written(&p)), Vec::<String>::new());
}

#[test]
fn the_checker_sees_what_is_wrong() {
    let good = written(&programme(4_800));
    for (from, to) in [
        (
            "interpolationLength=\"0.005208\"",
            "interpolationLength=\"0.000000\"",
        ),
        ("<cartesian>1</cartesian>", "<cartesian>0</cartesian>"),
        ("RC_Lss", "RC_Lsx"),
        ("audioContentName", "typeLabel=\"1\" x"),
        ("bitDepth=\"24\"", "bitDepth=\"16\""),
        ("ebuCore_2016", "ebuCore_2014"),
    ] {
        // The same length, or only the XML's chunk size would be wrong.
        let at = good
            .windows(from.len())
            .position(|w| w == from.as_bytes())
            .unwrap_or_else(|| panic!("no {from}"));
        let mut bad = good.clone();
        let mut to = to.as_bytes().to_vec();
        to.resize(from.len(), b' ');
        bad[at..at + from.len()].copy_from_slice(&to);
        assert!(!violations(&bad).is_empty(), "{from} was not seen");
    }
}
