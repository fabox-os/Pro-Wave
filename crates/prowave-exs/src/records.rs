//! The zone, group and sample blocks, and the walk that collects them.

use crate::blocks::{self, read_u16, read_u32, text, Kind};
use crate::params::Parameters;
use crate::{
    ByteOrder, Enable, Error, Group, Instrument, LoopDirection, Sample, Zone, MAX_BLOCKS,
    MAX_FILE_BYTES, MAX_GROUPS, MAX_SAMPLES, MAX_ZONES,
};

/// The documented zone data size (Logic Pro X writes more).
const ZONE_BYTES: usize = 96;
/// The part of the group data every version has; the newer fields are read when present.
const GROUP_BYTES: usize = 76;
/// The group data that holds the round robin and "Enable by" fields.
const GROUP_EXTENDED: usize = 92;
/// The documented sample data size.
const SAMPLE_BYTES: usize = 592;

pub(crate) fn parse(bytes: &[u8]) -> Result<Instrument, Error> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge {
            limit: MAX_FILE_BYTES,
        });
    }
    let order = blocks::detect(bytes)?;
    let mut instrument = Instrument {
        name: String::new(),
        byte_order: order,
        zones: Vec::new(),
        groups: Vec::new(),
        samples: Vec::new(),
        parameters: Parameters::default(),
    };
    let mut offset = 0;
    let mut count = 0;
    while offset < bytes.len() {
        let (block, next) = blocks::read(bytes, offset, order, count == 0)?;
        match block.kind {
            Kind::Header => {
                if count == 0 {
                    instrument.name = text(block.name);
                }
            }
            Kind::Zone => {
                instrument.zones.push(zone(block.data, order)?);
                if instrument.zones.len() > MAX_ZONES {
                    return Err(Error::TooManyZones { limit: MAX_ZONES });
                }
            }
            Kind::Group => {
                instrument
                    .groups
                    .push(group(block.data, order, text(block.name))?);
                if instrument.groups.len() > MAX_GROUPS {
                    return Err(Error::TooManyGroups { limit: MAX_GROUPS });
                }
            }
            Kind::Sample => {
                instrument
                    .samples
                    .push(sample(block.data, order, text(block.name))?);
                if instrument.samples.len() > MAX_SAMPLES {
                    return Err(Error::TooManySamples { limit: MAX_SAMPLES });
                }
            }
            Kind::Parameters => instrument.parameters.read(block.data, order),
            Kind::Other => {}
        }
        count += 1;
        if count > MAX_BLOCKS {
            return Err(Error::TooManyBlocks { limit: MAX_BLOCKS });
        }
        offset = next;
    }
    let (groups, samples) = (instrument.groups.len(), instrument.samples.len());
    for zone in &mut instrument.zones {
        zone.group = zone.group.filter(|&i| i < groups);
        zone.sample = zone.sample.filter(|&i| i < samples);
    }
    Ok(instrument)
}

fn zone(data: &[u8], order: ByteOrder) -> Result<Zone, Error> {
    if data.len() < ZONE_BYTES {
        return Err(Error::Truncated);
    }
    let flags = data[0];
    let (key_low, key_high) = ordered((data[6], data[7]));
    // Bit 3: the velocity range is in use.
    let (vel_low, vel_high) = if flags & 0b1000 != 0 {
        ordered((data[9], data[10]))
    } else {
        (0, 127)
    };
    let index = |at: usize| {
        let i = read_u32(data, at, order) as i32;
        usize::try_from(i).ok()
    };
    Ok(Zone {
        key_low,
        key_high,
        vel_low,
        vel_high,
        root_key: data[1],
        fine_tuning: data[2] as i8,
        coarse_tuning: data[80] as i8,
        pan: data[3] as i8,
        volume_adjust: data[4] as i8,
        one_shot: flags & 0b001 != 0,
        // Bit 1 is `!pitch`: clear means the sample follows the note's pitch.
        pitch_tracking: flags & 0b010 == 0,
        reverse: flags & 0b100 != 0,
        sample_start: read_u32(data, 12, order),
        sample_end: read_u32(data, 16, order),
        loop_start: read_u32(data, 20, order),
        loop_end: read_u32(data, 24, order),
        loop_enabled: data[33] & 0b001 != 0,
        loop_equal_power: data[33] & 0b010 != 0,
        loop_play_to_end_on_release: data[33] & 0b100 != 0,
        loop_direction: match data[34] {
            1 => LoopDirection::Backward,
            2 => LoopDirection::PingPong,
            _ => LoopDirection::Forward,
        },
        group: index(88),
        sample: index(92),
    })
}

fn group(data: &[u8], order: ByteOrder, name: String) -> Result<Group, Error> {
    if data.len() < GROUP_BYTES {
        return Err(Error::Truncated);
    }
    let (vel_low, vel_high) = ordered((data[5], data[6]));
    let mut group = Group {
        name,
        volume: data[0] as i8,
        pan: data[1] as i8,
        polyphony: data[2],
        muted: data[3] & 16 != 0,
        exclusive: data[4],
        vel_low,
        vel_high,
        release_trigger_time: read_u16(data, 16, order),
        release_trigger: data[73] != 0,
        round_robin_position: None,
        enable: Enable::Always,
        start_note: 0,
        end_note: 127,
    };
    if data.len() >= GROUP_EXTENDED {
        let position = read_u32(data, 80, order) as i32;
        group.round_robin_position = u32::try_from(position).ok();
        group.enable = match data[84] {
            1 => Enable::Note(data[75]),
            2 => Enable::RoundRobin,
            3 => Enable::Control {
                number: data[85],
                low: data[86].min(data[87]),
                high: data[86].max(data[87]),
            },
            4 => Enable::Bend,
            5 => Enable::Channel(data[90]),
            6 => Enable::Articulation(data[91]),
            7 => Enable::Tempo,
            _ => Enable::Always,
        };
        (group.start_note, group.end_note) = ordered((data[88], data[89]));
    }
    Ok(group)
}

fn sample(data: &[u8], order: ByteOrder, name: String) -> Result<Sample, Error> {
    if data.len() < SAMPLE_BYTES {
        return Err(Error::Truncated);
    }
    // The four letters are stored as one number: backwards in a little-endian file.
    let mut kind = [data[28], data[29], data[30], data[31]];
    if order == ByteOrder::Little {
        kind.reverse();
    }
    Ok(Sample {
        name,
        length: read_u32(data, 4, order),
        sample_rate: read_u32(data, 8, order),
        bit_depth: read_u32(data, 12, order),
        channels: read_u32(data, 16, order),
        file_type: text(&kind),
        file_path: text(&data[80..80 + 256]),
        file_name: text(&data[336..336 + 256]),
    })
}

/// Swaps a range whose ends are the wrong way round, as a malformed instrument may have them.
fn ordered((low, high): (u8, u8)) -> (u8, u8) {
    (low.min(high), low.max(high))
}
