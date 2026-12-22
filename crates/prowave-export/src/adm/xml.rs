//! The `axml` document (ITU-R BS.2076 in an EBU Core envelope) and the `chna` table of a
//! master, with the elements, names, numbers and values of the Dolby Atmos Master ADM Profile
//! v1.1. Nothing the profile does not list is written.

use super::{Move, Object, Programme, BED_CHANNELS};
use std::fmt::Write;

/// The longest name the profile allows.
const NAME_CHARS: usize = 64;
/// How long a renderer takes to reach a new position, in seconds (250 samples at 48 kHz).
const INTERPOLATION: &str = "0.005208";
/// The number the first bed object and the first of everything else has.
const FIRST: usize = 0x1001;
/// The number of the first object's audioObject.
const FIRST_OBJECT: usize = 0x100b;

/// The bed's channels: name, speaker label and position, as the profile gives them.
const BED: [(&str, &str, [f32; 3]); BED_CHANNELS] = [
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

/// `name` as XML text or attribute value, at most 64 characters; `otherwise` for none.
fn name_of(name: &str, otherwise: &str) -> String {
    let mut out = String::new();
    let kept = name
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        .take(NAME_CHARS);
    for c in kept {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    if out.is_empty() {
        out.push_str(otherwise);
    }
    out
}

/// The time of `frame` in the file's steps of 10 microseconds.
fn units(frame: u64, rate: u32) -> u64 {
    let rate = u64::from(rate.max(1));
    ((u128::from(frame) * 100_000 + u128::from(rate / 2)) / u128::from(rate)) as u64
}

/// A time as `hh:mm:ss.fffff`.
fn time(units: u64) -> String {
    let seconds = units / 100_000;
    format!(
        "{:02}:{:02}:{:02}.{:05}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        units % 100_000
    )
}

/// The numbers of one channel: its place in the file from 1, and the `yyyyxxxx` of its
/// formats and pack.
struct Channel {
    number: usize,
    format: String,
    pack: String,
}

impl Channel {
    fn uid(&self) -> String {
        format!("ATU_{:08x}", self.number)
    }

    fn track_format(&self) -> String {
        format!("AT_{}_01", self.format)
    }

    fn pack_id(&self) -> String {
        format!("AP_{}", self.pack)
    }
}

/// A position as the file keeps it, so that equal ones are seen to be equal.
fn kept(position: [f32; 3]) -> [String; 3] {
    let low = [-1.0, -1.0, -1.0];
    std::array::from_fn(|i| {
        let v = position[i];
        let v = if v.is_finite() {
            v.clamp(low[i], 1.0)
        } else {
            0.0
        };
        // -0.00000 is 0.00000.
        let text = format!("{v:.5}");
        if text == "-0.00000" {
            "0.00000".to_string()
        } else {
            text
        }
    })
}

/// The blocks of a moving object: where it is from when, without repeats. A block is at
/// least 10 ms long, so that it is not shorter than the ramp into it: a move sooner than that
/// after the block before, or before the end, is left out.
fn blocks(moves: &[Move], frames: u64, rate: u32) -> Vec<(u64, [String; 3])> {
    let mut out: Vec<(u64, [String; 3])> = Vec::new();
    let least = u64::from(rate / 100);
    let last = frames.saturating_sub(least);
    let mut before = 0;
    for m in moves {
        let position = kept(m.position);
        match out.last() {
            None => out.push((0, position)),
            Some((_, was)) => {
                let soon = m.frame < before + least;
                if !soon && m.frame <= last && *was != position {
                    out.push((units(m.frame, rate), position));
                    before = m.frame;
                }
            }
        }
    }
    if out.is_empty() {
        out.push((0, kept([0.0, 1.0, 0.0])));
    }
    out
}

fn coordinates(xml: &mut String, position: &[String; 3]) {
    for (axis, v) in ["X", "Y", "Z"].iter().zip(position) {
        let _ = writeln!(xml, "<position coordinate=\"{axis}\">{v}</position>");
    }
}

/// The blocks of one object's channel.
fn object_blocks(o: &Object, channel: &Channel, frames: u64, rate: u32) -> String {
    let size = if o.size.is_finite() {
        o.size.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let all = blocks(&o.moves, frames, rate);
    let end = units(frames, rate);
    let mut xml = String::new();
    for (i, (from, position)) in all.iter().enumerate() {
        let to = all.get(i + 1).map_or(end, |next| next.0);
        let _ = writeln!(
            xml,
            "<audioBlockFormat audioBlockFormatID=\"AB_{}_{:08X}\" rtime=\"{}\" duration=\"{}\">\n<cartesian>1</cartesian>",
            channel.format,
            i + 1,
            time(*from),
            time(to - from),
        );
        coordinates(&mut xml, position);
        if size > 0.0 {
            let _ = writeln!(
                xml,
                "<width>{size:.5}</width>\n<depth>{size:.5}</depth>\n<height>{size:.5}</height>"
            );
        }
        let ramp = if i == 0 { "0.000000" } else { INTERPOLATION };
        let _ = writeln!(
            xml,
            "<jumpPosition interpolationLength=\"{ramp}\">1</jumpPosition>\n</audioBlockFormat>"
        );
    }
    xml
}

/// The formats of a channel after its pack: the channel with its blocks, the stream and the
/// track format.
fn channel_formats(
    xml: &mut Formats,
    channel: &Channel,
    name: &str,
    kind: (&str, &str),
    body: &str,
) {
    let (label, definition) = kind;
    let id = &channel.format;
    let pack = channel.pack_id();
    let _ = writeln!(
        xml.channels,
        "<audioChannelFormat audioChannelFormatID=\"AC_{id}\" audioChannelFormatName=\"{name}\" typeLabel=\"{label}\" typeDefinition=\"{definition}\">\n{body}</audioChannelFormat>"
    );
    let _ = writeln!(
        xml.streams,
        "<audioStreamFormat audioStreamFormatID=\"AS_{id}\" audioStreamFormatName=\"PCM_{name}\" formatLabel=\"0001\" formatDefinition=\"PCM\">\n<audioChannelFormatIDRef>AC_{id}</audioChannelFormatIDRef>\n<audioPackFormatIDRef>{pack}</audioPackFormatIDRef>\n<audioTrackFormatIDRef>AT_{id}_01</audioTrackFormatIDRef>\n</audioStreamFormat>"
    );
    let _ = writeln!(
        xml.tracks,
        "<audioTrackFormat audioTrackFormatID=\"AT_{id}_01\" audioTrackFormatName=\"PCM_{name}\" formatLabel=\"0001\" formatDefinition=\"PCM\">\n<audioStreamFormatIDRef>AS_{id}</audioStreamFormatIDRef>\n</audioTrackFormat>"
    );
}

/// The elements of the document, gathered by kind.
#[derive(Default)]
struct Formats {
    objects: String,
    packs: String,
    channels: String,
    streams: String,
    tracks: String,
}

fn audio_object(xml: &mut Formats, id: usize, name: &str, duration: &str, channels: &[Channel]) {
    let pack = channels.first().map(Channel::pack_id).unwrap_or_default();
    let _ = writeln!(
        xml.objects,
        "<audioObject audioObjectID=\"AO_{id:04x}\" audioObjectName=\"{name}\" start=\"00:00:00.00000\" duration=\"{duration}\">\n<audioPackFormatIDRef>{pack}</audioPackFormatIDRef>"
    );
    for c in channels {
        let _ = writeln!(
            xml.objects,
            "<audioTrackUIDRef>{}</audioTrackUIDRef>",
            c.uid()
        );
    }
    xml.objects.push_str("</audioObject>\n");
}

fn pack(xml: &mut Formats, name: &str, kind: (&str, &str), channels: &[Channel]) {
    let (label, definition) = kind;
    let id = channels.first().map(Channel::pack_id).unwrap_or_default();
    let _ = writeln!(
        xml.packs,
        "<audioPackFormat audioPackFormatID=\"{id}\" audioPackFormatName=\"{name}\" typeLabel=\"{label}\" typeDefinition=\"{definition}\">"
    );
    for c in channels {
        let _ = writeln!(
            xml.packs,
            "<audioChannelFormatIDRef>AC_{}</audioChannelFormatIDRef>",
            c.format
        );
    }
    xml.packs.push_str("</audioPackFormat>\n");
}

fn bed(xml: &mut Formats, duration: &str) -> Vec<Channel> {
    let kind = ("0001", "DirectSpeakers");
    let channels: Vec<Channel> = (0..BED_CHANNELS)
        .map(|i| Channel {
            number: i + 1,
            format: format!("0001{:04x}", FIRST + i),
            pack: format!("0001{FIRST:04x}"),
        })
        .collect();
    audio_object(xml, FIRST, "Atmos_Bed_1", duration, &channels);
    pack(xml, "Atmos_Bed_1", kind, &channels);
    for (channel, (name, label, position)) in channels.iter().zip(BED) {
        let mut body = format!(
            "<audioBlockFormat audioBlockFormatID=\"AB_{}_00000001\">\n<cartesian>1</cartesian>\n<speakerLabel>{label}</speakerLabel>\n",
            channel.format
        );
        coordinates(&mut body, &kept(position));
        body.push_str("</audioBlockFormat>\n");
        channel_formats(xml, channel, name, kind, &body);
    }
    channels
}

/// The `axml` text and the `chna` chunk of `programme`.
pub(super) fn metadata(programme: &Programme) -> (String, Vec<u8>) {
    let (frames, rate) = (programme.frames, programme.sample_rate);
    let duration = time(units(frames, rate));
    let mut xml = Formats::default();
    let mut all = bed(&mut xml, &duration);
    let mut refs = format!("<audioObjectIDRef>AO_{FIRST:04x}</audioObjectIDRef>\n");
    let kind = ("0003", "Objects");
    for (i, o) in programme.objects.iter().enumerate() {
        let channel = Channel {
            number: all.len() + 1,
            // The counters of channels and packs run on from the bed's.
            format: format!("0003{:04x}", FIRST + BED_CHANNELS + i),
            pack: format!("0003{:04x}", FIRST + 1 + i),
        };
        let name = name_of(&o.name, &format!("Atmos_Obj_{}", BED_CHANNELS + 1 + i));
        let id = FIRST_OBJECT + i;
        let _ = writeln!(refs, "<audioObjectIDRef>AO_{id:04x}</audioObjectIDRef>");
        let one = std::slice::from_ref(&channel);
        audio_object(&mut xml, id, &name, &duration, one);
        pack(&mut xml, &name, kind, one);
        let body = object_blocks(o, &channel, frames, rate);
        channel_formats(&mut xml, &channel, &name, kind, &body);
        all.push(channel);
    }
    let mut uids = String::new();
    for c in &all {
        let _ = writeln!(
            uids,
            "<audioTrackUID UID=\"{}\" sampleRate=\"{rate}\" bitDepth=\"24\">\n<audioTrackFormatIDRef>{}</audioTrackFormatIDRef>\n<audioPackFormatIDRef>{}</audioPackFormatIDRef>\n</audioTrackUID>",
            c.uid(),
            c.track_format(),
            c.pack_id(),
        );
    }
    let Formats {
        objects,
        packs,
        channels,
        streams,
        tracks,
    } = xml;
    let axml = format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<ebuCoreMain xmlns=\"urn:ebu:metadata-schema:ebuCore_2016\">\n",
            "<coreMetadata>\n<format>\n<audioFormatExtended>\n",
            "<audioProgramme audioProgrammeID=\"APR_1001\" audioProgrammeName=\"Atmos_Master\" start=\"00:00:00.00000\" end=\"{duration}\">\n",
            "<audioContentIDRef>ACO_1001</audioContentIDRef>\n",
            "</audioProgramme>\n",
            "<audioContent audioContentID=\"ACO_1001\" audioContentName=\"Atmos_Master_Content\">\n",
            "{refs}<dialogue mixedContentKind=\"0\">2</dialogue>\n",
            "</audioContent>\n",
            "{objects}{packs}{channels}{streams}{tracks}{uids}",
            "</audioFormatExtended>\n</format>\n</coreMetadata>\n</ebuCoreMain>\n",
        ),
        duration = duration,
        refs = refs,
        objects = objects,
        packs = packs,
        channels = channels,
        streams = streams,
        tracks = tracks,
        uids = uids,
    );
    (axml, chna(&all))
}

/// The table that says which formats each channel of the file has.
fn chna(channels: &[Channel]) -> Vec<u8> {
    let count = channels.len() as u16;
    let mut chna = Vec::with_capacity(4 + channels.len() * 40);
    chna.extend(count.to_le_bytes());
    chna.extend(count.to_le_bytes());
    for c in channels {
        chna.extend((c.number as u16).to_le_bytes());
        for (text, len) in [(c.uid(), 12), (c.track_format(), 14), (c.pack_id(), 11)] {
            let mut field = text.into_bytes();
            field.resize(len, 0);
            chna.extend(field);
        }
        chna.push(0);
    }
    chna
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_hours_minutes_seconds_and_five_digits() {
        assert_eq!(time(units(0, 48_000)), "00:00:00.00000");
        assert_eq!(
            time(units(48_000 * 3_661 + 24_000, 48_000)),
            "01:01:01.50000"
        );
    }

    #[test]
    fn a_still_object_has_one_block_and_repeats_are_left_out() {
        let at = |frame, x| Move {
            frame,
            position: [x, 0.0, 0.0],
        };
        let moves = [at(0, 0.5), at(480, 0.5), at(960, -0.0), at(1440, 0.0)];
        let got = blocks(&moves, 48_000, 48_000);
        let x: Vec<_> = got.iter().map(|b| (b.0, b.1[0].as_str())).collect();
        assert_eq!(x, [(0, "0.50000"), (2000, "0.00000")]);
        // Nor one 5 ms after the last block.
        let soon = [at(0, 0.0), at(480, 1.0), at(720, -1.0)];
        assert_eq!(blocks(&soon, 48_000, 48_000).len(), 2);
        // A move too close to the end to be reached is left out.
        assert_eq!(
            blocks(&[at(0, 0.0), at(47_900, 1.0)], 48_000, 48_000).len(),
            1
        );
    }
}
