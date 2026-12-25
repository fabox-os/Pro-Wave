//! The objects of an AAF file that holds audio clips on a timeline (AAF Object Specification):
//! for each clip a source mob with its essence, a master mob naming it, and a place in a track
//! of the one composition mob.
use super::cfb::{ClassId, Placed};
use super::mix::{self, Mix};
pub(super) use super::object::Object;
use super::object::{text, Value};

// Property identifiers.
pub(super) const DICTIONARY: u16 = 0x3B04;
pub(super) const DATA_DEFINITIONS: u16 = 0x2605;
pub(super) const HEADER: u16 = 0x0002;
const IDENTIFICATION: u16 = 0x1B01;
const MOB_ID: u16 = 0x4401;
const ESSENCE_MOB_ID: u16 = 0x2701;

/// A GUID as stored: its first three fields little-endian.
pub(super) const fn auid(a: u32, b: u16, c: u16, d: [u8; 8]) -> [u8; 16] {
    let (a, b, c) = (a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes());
    [
        a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6],
        d[7],
    ]
}

/// The class of an object of the object model.
pub(super) const fn class(n: u8) -> ClassId {
    auid(
        0x0D01_0101,
        0x0101,
        (n as u16) << 8,
        [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x06, 0x01, 0x01],
    )
}

pub(super) const ROOT_CLASS: ClassId = auid(
    0xB3B3_98A5,
    0x1C90,
    0x11D4,
    [0x80, 0x53, 0x08, 0x00, 0x36, 0x21, 0x08, 0x04],
);
/// The class of the compound file of an AAF file with 4096-byte sectors.
pub(super) const FILE_CLASS: ClassId = auid(
    0x0D01_0201,
    0x0200,
    0x0000,
    [0x06, 0x0E, 0x2B, 0x34, 0x03, 0x02, 0x01, 0x01],
);
const META_DICTIONARY: ClassId = auid(
    0x0D01_0101,
    0x0225,
    0x0000,
    [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x06, 0x01, 0x01],
);

const CLASS_DEFINITION: ClassId = auid(
    0x0D01_0101,
    0x0201,
    0x0000,
    [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x06, 0x01, 0x01],
);

const SEQUENCE: u8 = 0x0F;
const FILLER: u8 = 0x09;
const SOURCE_CLIP: u8 = 0x11;
const TIMECODE: u8 = 0x14;
const CONTENT_STORAGE: u8 = 0x18;
const DATA_DEFINITION: u8 = 0x1B;
const DICTIONARY_CLASS: u8 = 0x22;
const ESSENCE_DATA: u8 = 0x23;
const HEADER_CLASS: u8 = 0x2F;
const IDENTIFICATION_CLASS: u8 = 0x30;
const COMPOSITION_MOB: u8 = 0x35;
const MASTER_MOB: u8 = 0x36;
const SOURCE_MOB: u8 = 0x37;
const TIMELINE_SLOT: u8 = 0x3B;
const PCM_DESCRIPTOR: u8 = 0x48;

const ISO: [u8; 8] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x01];
pub(super) const SOUND: [u8; 16] = auid(0x0103_0202, 0x0200, 0x0000, ISO);
const TIME_CODE: [u8; 16] = auid(0x0103_0201, 0x0100, 0x0000, ISO);
const TOP_LEVEL: [u8; 16] = auid(
    0x0D01_0102,
    0x0101,
    0x0700,
    [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x01],
);

/// Frames per second of the timecode track.
const TIMECODE_RATE: u32 = 25;
/// The timeline starts at 01:00:00:00, as Logic's does.
const TIMECODE_START: i64 = 3600 * TIMECODE_RATE as i64;

/// A mob identifier: a SMPTE UMID whose material number is `n`.
pub(super) fn mob_id(n: [u8; 16]) -> [u8; 32] {
    let mut id = [0; 32];
    id[..16].copy_from_slice(&[
        0x06, 0x0A, 0x2B, 0x34, 0x01, 0x01, 0x01, 0x05, 0x01, 0x01, 0x0F, 0x20, 0x13, 0x00, 0x00,
        0x00,
    ]);
    id[16..].copy_from_slice(&n);
    id
}

/// A date and time as AAF stores it.
#[derive(Clone, Copy)]
pub(super) struct Stamp([u8; 8]);

impl Stamp {
    /// From seconds since 1970 (UTC).
    pub(super) fn at(seconds: u64) -> Self {
        // Howard Hinnant's civil-from-days, on a year that starts in March.
        let z = seconds / 86_400 + 719_468;
        let era = z / 146_097;
        let day_of_era = z % 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let march_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * march_month + 2) / 5 + 1;
        let month = if march_month < 10 {
            march_month + 3
        } else {
            march_month - 9
        };
        let year = year_of_era + era * 400 + u64::from(month <= 2);
        let year = (year.min(9999) as u16).to_le_bytes();
        let time = seconds % 86_400;
        Self([
            year[0],
            year[1],
            month as u8,
            day as u8,
            (time / 3600) as u8,
            (time / 60 % 60) as u8,
            (time % 60) as u8,
            0,
        ])
    }
}

fn rational(numerator: u32) -> Vec<u8> {
    [numerator.to_le_bytes(), 1u32.to_le_bytes()].concat()
}

/// `object` with a reference to a data definition in its property `pid`.
pub(super) fn data_definition(object: Object, definition: [u8; 16], pid: u16) -> Object {
    object.with(
        pid,
        // Table 0: Header / Dictionary / DataDefinitions.
        Value::Weak(0, IDENTIFICATION, definition.to_vec()),
    )
}

pub(super) fn component(kind: u8, definition: [u8; 16], length: u64) -> Object {
    data_definition(Object::new(class(kind)), definition, 0x0201)
        .data(0x0202, (length as i64).to_le_bytes())
}

/// A stretch of `length` of slot `slot` of mob `source`, from its start.
fn source_clip(source: [u8; 32], slot: u32, length: u64) -> Object {
    component(SOURCE_CLIP, SOUND, length)
        .data(0x1101, source)
        .data(0x1102, slot.to_le_bytes())
        .data(0x1201, 0i64.to_le_bytes())
}

fn slot(id: u32, name: &str, edit_rate: u32, segment: Object) -> Object {
    Object::new(class(TIMELINE_SLOT))
        .data(0x4801, id.to_le_bytes())
        .data(0x4802, text(name))
        .data(0x4804, id.to_le_bytes())
        .with(0x4803, Value::Strong("Segment-4803", Box::new(segment)))
        .data(0x4B01, rational(edit_rate))
        .data(0x4B02, 0i64.to_le_bytes())
}

fn mob(kind: u8, id: [u8; 32], name: &str, slots: Vec<Object>, stamp: Stamp) -> Object {
    Object::new(class(kind))
        .data(MOB_ID, id)
        .data(0x4402, text(name))
        .with(0x4403, Value::Vector("Slots-4403", slots))
        .data(0x4404, stamp.0)
        .data(0x4405, stamp.0)
}

/// A clip whose audio is in the file.
pub(super) struct Essence {
    pub name: String,
    pub master: [u8; 32],
    pub source: [u8; 32],
    pub data: Placed,
    /// Frames.
    pub length: u64,
    /// Where it sits on its track, in frames.
    pub start: u64,
    pub track: usize,
}

/// What the whole file says.
pub(super) struct Session {
    pub name: String,
    pub sample_rate: u32,
    pub bits: u32,
    /// The names of the audio tracks.
    pub tracks: Vec<String>,
    /// Each track's volume and pan, where they are stated.
    pub mixes: Vec<Option<Mix>>,
    pub clips: Vec<Essence>,
    pub composition: [u8; 32],
    /// Identifiers of this writing of the file.
    pub product: [u8; 16],
    pub generation: [u8; 16],
    pub stamp: Stamp,
}

/// The timeline: every track is as long as the whole, with silence between the clips.
fn composition(session: &Session) -> Object {
    let rate = session.sample_rate;
    let total = session
        .clips
        .iter()
        .map(|c| c.start + c.length)
        .max()
        .unwrap_or(0);
    let mut slots = Vec::new();
    for (track, name) in session.tracks.iter().enumerate() {
        let mut parts = Vec::new();
        let mut at = 0;
        for clip in session.clips.iter().filter(|c| c.track == track) {
            if clip.start > at {
                parts.push(component(FILLER, SOUND, clip.start - at));
            }
            parts.push(source_clip(clip.master, 1, clip.length));
            at = clip.start + clip.length;
        }
        if total > at {
            parts.push(component(FILLER, SOUND, total - at));
        }
        let sequence =
            component(SEQUENCE, SOUND, total).with(0x1001, Value::Vector("Components-1001", parts));
        let segment = match session.mixes.get(track).and_then(Option::as_ref) {
            Some(setting) => mix::wrap(sequence, total, setting),
            None => sequence,
        };
        slots.push(slot(track as u32 + 1, name, rate, segment));
    }
    let frames = (total * u64::from(TIMECODE_RATE)).div_ceil(u64::from(rate.max(1)));
    let timecode = component(TIMECODE, TIME_CODE, frames)
        .data(0x1501, TIMECODE_START.to_le_bytes())
        .data(0x1502, (TIMECODE_RATE as u16).to_le_bytes())
        .data(0x1503, [0]);
    slots.push(slot(
        session.tracks.len() as u32 + 1,
        "TC",
        TIMECODE_RATE,
        timecode,
    ));
    mob(
        COMPOSITION_MOB,
        session.composition,
        &session.name,
        slots,
        session.stamp,
    )
    .data(0x4408, TOP_LEVEL)
}

fn content(session: &Session) -> Object {
    let rate = session.sample_rate;
    let block = session.bits / 8;
    let mut mobs = vec![(session.composition.to_vec(), composition(session))];
    let mut essence = Vec::new();
    for clip in &session.clips {
        let master = slot(1, "", rate, source_clip(clip.source, 1, clip.length));
        mobs.push((
            clip.master.to_vec(),
            mob(
                MASTER_MOB,
                clip.master,
                &clip.name,
                vec![master],
                session.stamp,
            ),
        ));
        // A source clip that refers to nothing: the material starts here.
        let source = slot(1, "", rate, source_clip([0; 32], 0, clip.length));
        let descriptor = Object::new(class(PCM_DESCRIPTOR))
            .data(0x3001, rational(rate))
            .data(0x3002, (clip.length as i64).to_le_bytes())
            .data(0x3D01, session.bits.to_le_bytes())
            .data(0x3D03, rational(rate))
            .data(0x3D07, 1u32.to_le_bytes())
            .data(0x3D09, (rate * block).to_le_bytes())
            .data(0x3D0A, (block as u16).to_le_bytes());
        mobs.push((
            clip.source.to_vec(),
            mob(
                SOURCE_MOB,
                clip.source,
                &clip.name,
                vec![source],
                session.stamp,
            )
            .with(
                0x4701,
                Value::Strong("EssenceDescription-4701", Box::new(descriptor)),
            ),
        ));
        essence.push((
            clip.source.to_vec(),
            Object::new(class(ESSENCE_DATA))
                .data(ESSENCE_MOB_ID, clip.source)
                .with(0x2702, Value::Stream("Data-2702", clip.data)),
        ));
    }
    Object::new(class(CONTENT_STORAGE))
        .with(0x1901, Value::Set("Mobs-1901", MOB_ID, mobs))
        .with(
            0x1902,
            Value::Set("EssenceData-1902", ESSENCE_MOB_ID, essence),
        )
}

fn dictionary(with_mix: bool) -> Object {
    let definitions = [
        (SOUND, "DataDef_Sound", "Sound data"),
        (TIME_CODE, "DataDef_Timecode", "Timecode data"),
    ]
    .map(|(id, name, description)| {
        let object = Object::new(class(DATA_DEFINITION))
            .data(IDENTIFICATION, id)
            .data(0x1B02, text(name))
            .data(0x1B03, text(description));
        (id.to_vec(), object)
    });
    let mut dictionary = Object::new(class(DICTIONARY_CLASS)).with(
        DATA_DEFINITIONS,
        Value::Set("DataDefinitions-2605", IDENTIFICATION, definitions.into()),
    );
    if with_mix {
        dictionary.properties.extend(mix::definitions());
    }
    dictionary
}

fn has_mix(session: &Session) -> bool {
    session.mixes.iter().any(Option::is_some)
}

/// The definition of InterchangeObject, the root of every class (its own parent), without its
/// optional properties. The LibAAF library, which Ardour reads AAF files with, takes a meta
/// dictionary with no class in it for a broken file.
fn root_class_definition() -> (Vec<u8>, Object) {
    let id = class(0x01);
    let definition = Object::new(CLASS_DEFINITION)
        .data(0x0005, id)
        .data(0x0006, text("InterchangeObject"))
        // Table 1: MetaDictionary / ClassDefinitions.
        .with(0x0008, Value::Weak(1, 0x0005, id.to_vec()))
        .with(0x0009, Value::Set("Properties-9", 0x0005, Vec::new()))
        // Not concrete: no object is just this.
        .data(0x000A, [0]);
    (id.to_vec(), definition)
}

/// The root object: the meta dictionary (only classes of the specification are used) and the
/// header.
pub(super) fn root(session: &Session) -> Object {
    let identification = Object::new(class(IDENTIFICATION_CLASS))
        .data(0x3C01, text("Pro Wave"))
        .data(0x3C02, text("Pro Wave"))
        .data(0x3C04, text(env!("CARGO_PKG_VERSION")))
        .data(0x3C05, session.product)
        .data(0x3C06, session.stamp.0)
        .data(0x3C09, session.generation);
    let header = Object::new(class(HEADER_CLASS))
        .data(0x3B01, *b"II")
        .data(0x3B02, session.stamp.0)
        .with(
            0x3B03,
            Value::Strong("Content-3b03", Box::new(content(session))),
        )
        .with(
            DICTIONARY,
            Value::Strong("Dictionary-3b04", Box::new(dictionary(has_mix(session)))),
        )
        // Version 1.1 of the specification, object model 1.
        .data(0x3B05, [1, 1])
        .with(
            0x3B06,
            Value::Vector("IdentificationList-3b06", vec![identification]),
        )
        .data(0x3B07, 1u32.to_le_bytes());
    let meta = Object::new(META_DICTIONARY)
        .with(
            0x0003,
            Value::Set("ClassDefinitions-3", 0x0005, vec![root_class_definition()]),
        )
        .with(0x0004, Value::Set("TypeDefinitions-4", 0x0005, Vec::new()));
    Object::new(ROOT_CLASS)
        .with(0x0001, Value::Strong("MetaDictionary-1", Box::new(meta)))
        .with(HEADER, Value::Strong("Header-2", Box::new(header)))
}

/// The `referenced properties` stream: the property paths weak references point into.
pub(super) fn referenced_properties(session: &Session) -> Vec<u8> {
    // Table 0 holds the data definitions, table 1 the classes of the meta dictionary.
    let mut paths = vec![[HEADER, DICTIONARY, DATA_DEFINITIONS].to_vec(), vec![1, 3]];
    if has_mix(session) {
        for set in [mix::OPERATION_DEFINITIONS, mix::INTERPOLATION_DEFINITIONS] {
            paths.push(vec![HEADER, DICTIONARY, set]);
        }
    }
    // Each path goes from the root and ends with a zero.
    let ids: Vec<u16> = paths
        .iter()
        .flat_map(|path| path.iter().copied().chain([0]))
        .collect();
    let mut out = vec![0x4C];
    out.extend_from_slice(&(paths.len() as u16).to_le_bytes());
    out.extend_from_slice(&(ids.len() as u32).to_le_bytes());
    out.extend(ids.iter().flat_map(|n| n.to_le_bytes()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_civil_dates() {
        // 2026-12-22 08:30:05 UTC, and the leap day of 2000.
        assert_eq!(
            Stamp::at(1_797_928_205).0,
            [0xEA, 0x07, 12, 22, 8, 30, 5, 0]
        );
        assert_eq!(Stamp::at(951_782_400).0, [0xD0, 0x07, 2, 29, 0, 0, 0, 0]);
    }
}
