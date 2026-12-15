//! The eight strips of the Pro Wave parity screenshot, so both UIs can be compared one to one.

use crate::model::*;

const fn ins(name: &'static str) -> Option<Insert> {
    Some(Insert { name, on: true })
}

const fn send(bus: &'static str, level_db: f32) -> Option<Send> {
    Some(Send { bus, level_db })
}

#[allow(clippy::too_many_arguments)]
fn strip(
    name: &'static str,
    kind: Kind,
    color: u32,
    source: Option<&'static str>,
    inserts: [Option<Insert>; INSERT_SLOTS],
    sends: [Option<Send>; SEND_SLOTS],
    pan: f32,
    db: f32,
) -> Strip {
    Strip {
        name,
        kind,
        color,
        eq: kind != Kind::Master && inserts[0].is_some(),
        source,
        inserts,
        sends,
        output: if kind == Kind::Master { "" } else { "St Out" },
        auto: AutoMode::Read,
        pan,
        db,
        mute: false,
        solo: false,
        rec: false,
        level_db: [-60.0; 2],
        peak_db: -90.0,
        vca: None,
    }
}

pub fn demo_mixer() -> Mixer {
    let green = 0x4c_b84c;
    let strips = vec![
        strip(
            "Classic Electric Piano",
            Kind::Instrument,
            green,
            Some("E-Piano"),
            [ins("Tape Delay"), ins("Channel EQ"), None, None],
            [send("Bus 1", -12.0)],
            0.0,
            -3.2,
        ),
        strip(
            "Steinway Grand Piano",
            Kind::Instrument,
            green,
            Some("Sampler"),
            [ins("Channel EQ"), ins("Compressor"), None, None],
            [send("Bus 3", -9.0)],
            -0.2,
            -2.7,
        ),
        strip(
            "Analog Pad",
            Kind::Instrument,
            green,
            Some("Alchemy"),
            [ins("Chorus"), ins("Space D"), None, None],
            [send("Bus 3", -15.0)],
            0.3,
            -5.6,
        ),
        strip(
            "Drummer",
            Kind::Instrument,
            0xe6_b02a,
            Some("Drum Kit"),
            [ins("Compressor"), None, None, None],
            [send("Bus 3", -20.0)],
            0.0,
            -4.0,
        ),
        strip(
            "Electric Bass",
            Kind::Audio,
            0x4a_7fe0,
            Some("1-2"),
            [ins("Channel EQ"), ins("Compressor"), ins("Space D"), None],
            [None],
            0.0,
            -8.2,
        ),
        strip(
            "Lead Vocal",
            Kind::Audio,
            0x9a_52d8,
            Some("3-4"),
            [ins("Channel EQ"), ins("Compressor"), None, None],
            [None],
            0.0,
            -7.8,
        ),
        strip(
            "Stereo Out",
            Kind::Bus,
            0x8a_3fc8,
            None,
            [ins("Compressor"), ins("MultiMeter"), None, None],
            [None],
            0.0,
            -1.9,
        ),
        strip(
            "Master",
            Kind::Master,
            0xb0_3c9a,
            None,
            [None, None, None, None],
            [None],
            0.0,
            0.0,
        ),
    ];
    let mut mixer = Mixer {
        strips,
        selected: 0,
    };
    mixer.strips[4].vca = Some("VCA 1");
    mixer.strips[5].vca = Some("VCA 1");
    mixer
}
