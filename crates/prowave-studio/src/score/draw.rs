/// The curves of the treble clef, in staff spaces from the G line: the tail below the staff,
/// the long stroke up to the top, the hump, the big loop round the G line and the small curl
/// inside it. Also what File > Print draws.
pub const TREBLE_CLEF: [[(f32, f32); 4]; 6] = [
    [(-0.9, 3.0), (-0.5, 3.9), (0.5, 3.8), (0.4, 2.6)],
    [(0.4, 2.6), (0.2, 0.0), (-0.4, -1.8), (0.1, -3.4)],
    [(0.1, -3.4), (0.6, -5.0), (1.4, -4.4), (1.0, -3.0)],
    [(1.0, -3.0), (0.4, -1.2), (-1.6, -0.2), (-1.4, 1.3)],
    [(-1.4, 1.3), (-1.0, 2.6), (1.6, 2.4), (1.3, 0.6)],
    [(1.3, 0.6), (1.0, -0.6), (-0.5, -0.7), (-0.3, 0.3)],
];

/// The curves of the bass clef, in staff spaces from the F line.
pub const BASS_CLEF: [[(f32, f32); 4]; 2] = [
    [(-0.7, 0.0), (0.0, -1.9), (2.0, -1.4), (1.8, 0.5)],
    [(1.8, 0.5), (1.5, 2.3), (0.4, 3.0), (-1.0, 3.8)],
];
