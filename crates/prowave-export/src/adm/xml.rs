//! The `axml` document (ITU-R BS.2076, in an EBU Core envelope) and the `chna` table of an ADM
//! file.
use super::{Item, Programme};
use std::fmt::Write;

/// Objects number their pack, channel, stream and track formats from here (the numbers below
/// 0x1000 belong to the common definitions).
const FIRST_OBJECT: usize = 0x1001;
/// The longest name kept.
const NAME_CHARS: usize = 64;

/// `name` as XML text or attribute value.
fn escape(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().filter(|c| !c.is_control()).take(NAME_CHARS) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Not characters in XML.
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// A time as `hh:mm:ss.fffff`.
fn time(frames: u64, rate: u32) -> String {
    let rate = u64::from(rate.max(1));
    let units = (u128::from(frames) * 100_000 + u128::from(rate / 2)) / u128::from(rate);
    let seconds = units / 100_000;
    format!(
        "{:02}:{:02}:{:02}.{:05}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        units % 100_000
    )
}

/// One channel of the file: its number from 1 and the formats it refers to.
struct Track {
    number: usize,
    track_format: String,
    pack_format: String,
}

impl Track {
    fn uid(&self) -> String {
        format!("ATU_{:08X}", self.number)
    }
}

/// The `axml` text and the `chna` chunk of `programme`.
pub(super) fn metadata(programme: &Programme) -> (String, Vec<u8>) {
    let duration = time(programme.frames, programme.sample_rate);
    let mut content_refs = String::new();
    let mut objects = String::new();
    let mut formats = String::new();
    let mut tracks: Vec<Track> = Vec::new();
    let mut object_count = 0;
    for (i, item) in programme.items.iter().enumerate() {
        let object_id = format!("AO_{:04X}", FIRST_OBJECT + i);
        let _ = writeln!(
            content_refs,
            "<audioObjectIDRef>{object_id}</audioObjectIDRef>"
        );
        let first = tracks.len() + 1;
        let (name, pack) = match item {
            Item::Bed { name, .. } => {
                // The common definitions: pack 0+2+0, channels M+030 and M-030.
                for channel in ["AT_00010001_01", "AT_00010002_01"] {
                    tracks.push(Track {
                        number: tracks.len() + 1,
                        track_format: channel.into(),
                        pack_format: "AP_00010002".into(),
                    });
                }
                (escape(name), "AP_00010002".to_string())
            }
            Item::Object { name, azimuth, .. } => {
                let id = FIRST_OBJECT + object_count;
                object_count += 1;
                let name = escape(name);
                let azimuth = if azimuth.is_finite() {
                    azimuth.clamp(-180.0, 180.0)
                } else {
                    0.0
                };
                let pack = format!("AP_0003{id:04X}");
                let channel = format!("AC_0003{id:04X}");
                let stream = format!("AS_0003{id:04X}");
                let track_format = format!("AT_0003{id:04X}_01");
                let _ = write!(
                    formats,
                    concat!(
                        "<audioPackFormat audioPackFormatID=\"{pack}\" audioPackFormatName=\"{name}\" typeLabel=\"0003\" typeDefinition=\"Objects\">\n",
                        "<audioChannelFormatIDRef>{channel}</audioChannelFormatIDRef>\n",
                        "</audioPackFormat>\n",
                        "<audioChannelFormat audioChannelFormatID=\"{channel}\" audioChannelFormatName=\"{name}\" typeLabel=\"0003\" typeDefinition=\"Objects\">\n",
                        "<audioBlockFormat audioBlockFormatID=\"AB_0003{id:04X}_00000001\">\n",
                        "<position coordinate=\"azimuth\">{azimuth:.4}</position>\n",
                        "<position coordinate=\"elevation\">0.0000</position>\n",
                        "<position coordinate=\"distance\">1.0000</position>\n",
                        "</audioBlockFormat>\n",
                        "</audioChannelFormat>\n",
                        "<audioStreamFormat audioStreamFormatID=\"{stream}\" audioStreamFormatName=\"PCM_{name}\" formatLabel=\"0001\" formatDefinition=\"PCM\">\n",
                        "<audioChannelFormatIDRef>{channel}</audioChannelFormatIDRef>\n",
                        "<audioTrackFormatIDRef>{track_format}</audioTrackFormatIDRef>\n",
                        "</audioStreamFormat>\n",
                        "<audioTrackFormat audioTrackFormatID=\"{track_format}\" audioTrackFormatName=\"PCM_{name}\" formatLabel=\"0001\" formatDefinition=\"PCM\">\n",
                        "<audioStreamFormatIDRef>{stream}</audioStreamFormatIDRef>\n",
                        "</audioTrackFormat>\n",
                    ),
                    pack = pack,
                    name = name,
                    channel = channel,
                    stream = stream,
                    track_format = track_format,
                    id = id,
                    azimuth = azimuth,
                );
                tracks.push(Track {
                    number: tracks.len() + 1,
                    track_format,
                    pack_format: pack.clone(),
                });
                (name, pack)
            }
        };
        let _ = writeln!(
            objects,
            "<audioObject audioObjectID=\"{object_id}\" audioObjectName=\"{name}\" start=\"00:00:00.00000\" duration=\"{duration}\">\n<audioPackFormatIDRef>{pack}</audioPackFormatIDRef>"
        );
        for track in &tracks[first - 1..] {
            let _ = writeln!(
                objects,
                "<audioTrackUIDRef>{}</audioTrackUIDRef>",
                track.uid()
            );
        }
        objects.push_str("</audioObject>\n");
    }

    let mut uids = String::new();
    let bits_and_rate = format!("sampleRate=\"{}\"", programme.sample_rate);
    for track in &tracks {
        let _ = write!(
            uids,
            "<audioTrackUID UID=\"{}\" {bits_and_rate}>\n<audioTrackFormatIDRef>{}</audioTrackFormatIDRef>\n<audioPackFormatIDRef>{}</audioPackFormatIDRef>\n</audioTrackUID>\n",
            track.uid(),
            track.track_format,
            track.pack_format,
        );
    }

    let title = escape(&programme.title);
    let title = if title.is_empty() { "Mix" } else { &title };
    let axml = format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<ebuCoreMain xmlns=\"urn:ebu:metadata-schema:ebuCore_2016\">\n",
            "<coreMetadata>\n<format>\n<audioFormatExtended version=\"ITU-R_BS.2076-2\">\n",
            "<audioProgramme audioProgrammeID=\"APR_1001\" audioProgrammeName=\"{title}\" start=\"00:00:00.00000\" end=\"{duration}\">\n",
            "<audioContentIDRef>ACO_1001</audioContentIDRef>\n",
            "</audioProgramme>\n",
            "<audioContent audioContentID=\"ACO_1001\" audioContentName=\"{title}\">\n",
            "{content_refs}",
            "</audioContent>\n",
            "{objects}{formats}{uids}",
            "</audioFormatExtended>\n</format>\n</coreMetadata>\n</ebuCoreMain>\n",
        ),
        title = title,
        duration = duration,
        content_refs = content_refs,
        objects = objects,
        formats = formats,
        uids = uids,
    );

    let count = tracks.len() as u16;
    let mut chna = Vec::with_capacity(4 + tracks.len() * 40);
    chna.extend_from_slice(&count.to_le_bytes());
    chna.extend_from_slice(&count.to_le_bytes());
    for track in &tracks {
        chna.extend_from_slice(&(track.number as u16).to_le_bytes());
        for (text, len) in [
            (track.uid(), 12),
            (track.track_format.clone(), 14),
            (track.pack_format.clone(), 11),
        ] {
            let mut field = text.into_bytes();
            field.resize(len, 0);
            chna.extend_from_slice(&field);
        }
        chna.push(0);
    }
    (axml, chna)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_hours_minutes_seconds_and_five_digits() {
        assert_eq!(time(0, 48_000), "00:00:00.00000");
        assert_eq!(time(48_000 * 3_661 + 24_000, 48_000), "01:01:01.50000");
    }
}
