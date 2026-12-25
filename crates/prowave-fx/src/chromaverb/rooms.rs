//! The fourteen room models: how big the walls make the echoes, how dense and how moving the
//! tail is, and how each band decays. Pro Wave's own settings.

/// One room model.
#[derive(Debug)]
pub struct Room {
    pub name: &'static str,
    /// Shortest and longest delay of the network at 100 % Size, in ms.
    pub delays: (f32, f32),
    /// Spread of the early reflections at 100 % Size, in ms.
    pub early: f32,
    /// Level of the early reflections against the tail.
    pub early_level: f32,
    /// Strength of the input all-passes, 0..0.75.
    pub diffusion: f32,
    /// Depth of the delay modulation, in ms.
    pub wobble: f32,
    /// Decay times of the low and high bands as a factor of Decay.
    pub low: f32,
    pub high: f32,
    /// Where the low and high bands begin, in Hz.
    pub low_hz: f32,
    pub high_hz: f32,
    /// Extra build-up before the tail starts, in ms.
    pub swell: f32,
}

#[allow(clippy::too_many_arguments)] // a table row, read in the calls below
const fn room(
    name: &'static str,
    delays: (f32, f32),
    early: f32,
    early_level: f32,
    diffusion: f32,
    wobble: f32,
    bands: (f32, f32, f32, f32),
    swell: f32,
) -> Room {
    Room {
        name,
        delays,
        early,
        early_level,
        diffusion,
        wobble,
        low: bands.0,
        high: bands.1,
        low_hz: bands.2,
        high_hz: bands.3,
        swell,
    }
}

pub const ROOMS: [Room; 14] = [
    room(
        "Room",
        (9.0, 41.0),
        28.0,
        0.9,
        0.55,
        0.15,
        (1.0, 0.6, 250.0, 6_000.0),
        0.0,
    ),
    room(
        "Chamber",
        (13.0, 53.0),
        34.0,
        0.8,
        0.65,
        0.2,
        (1.1, 0.7, 300.0, 7_000.0),
        0.0,
    ),
    room(
        "Concert Hall",
        (31.0, 107.0),
        80.0,
        0.7,
        0.7,
        0.35,
        (1.25, 0.55, 300.0, 5_000.0),
        15.0,
    ),
    room(
        "Theatre",
        (23.0, 89.0),
        60.0,
        0.8,
        0.6,
        0.25,
        (1.15, 0.45, 350.0, 4_000.0),
        8.0,
    ),
    room(
        "Dense Room",
        (7.0, 37.0),
        22.0,
        0.7,
        0.75,
        0.2,
        (1.0, 0.65, 300.0, 6_500.0),
        0.0,
    ),
    room(
        "Smooth Space",
        (29.0, 97.0),
        50.0,
        0.4,
        0.75,
        0.6,
        (1.0, 0.7, 250.0, 7_000.0),
        40.0,
    ),
    room(
        "Vocal Hall",
        (19.0, 79.0),
        45.0,
        0.6,
        0.7,
        0.3,
        (0.85, 0.65, 350.0, 7_500.0),
        10.0,
    ),
    room(
        "Dark Hall",
        (33.0, 113.0),
        75.0,
        0.6,
        0.65,
        0.3,
        (1.4, 0.3, 300.0, 3_000.0),
        20.0,
    ),
    room(
        "Cathedral",
        (47.0, 149.0),
        130.0,
        0.6,
        0.7,
        0.45,
        (1.35, 0.45, 250.0, 4_500.0),
        35.0,
    ),
    room(
        "Plate",
        (5.0, 31.0),
        8.0,
        0.2,
        0.75,
        0.25,
        (0.8, 0.9, 400.0, 9_000.0),
        0.0,
    ),
    room(
        "Synth Hall",
        (27.0, 101.0),
        40.0,
        0.35,
        0.6,
        1.2,
        (1.0, 0.8, 300.0, 8_000.0),
        25.0,
    ),
    room(
        "Airy",
        (17.0, 71.0),
        38.0,
        0.5,
        0.65,
        0.5,
        (0.6, 1.0, 500.0, 10_000.0),
        12.0,
    ),
    room(
        "Bloomy",
        (37.0, 127.0),
        90.0,
        0.3,
        0.75,
        0.8,
        (1.5, 0.6, 350.0, 6_000.0),
        90.0,
    ),
    room(
        "Strange",
        (3.0, 137.0),
        110.0,
        1.0,
        0.25,
        1.6,
        (1.0, 0.8, 300.0, 8_000.0),
        0.0,
    ),
];

/// The names, in the order of the Room parameter.
pub const NAMES: [&str; 14] = {
    let mut n = [""; 14];
    let mut i = 0;
    while i < 14 {
        n[i] = ROOMS[i].name;
        i += 1;
    }
    n
};
