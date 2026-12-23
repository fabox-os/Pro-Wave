//! What both interfaces compute to draw the Tracks area the same way: region colours, note and
//! waveform geometry and the header's volume law.
use crate::model::{Note, Track};
use crate::rgb::Rgb;

/// The body colour of a region. Logic draws regions deeper than the track colour; these four
/// were measured from Logic Pro itself (yellow is estimated from the others).
const LOGIC_REGION_COLORS: [([u8; 3], [u8; 3]); 4] = [
    ([0x4e, 0xb0, 0x4a], [43, 150, 53]),
    ([0x3f, 0x5f, 0xc0], [60, 102, 176]),
    ([0xd9, 0xaa, 0x2a], [196, 158, 26]),
    ([0x7a, 0x4f, 0xc0], [97, 63, 175]),
];

/// The waveform of a region being recorded and its body until the recording stops.
pub const RECORDING_FILL: Rgb = Rgb(86, 14, 14);
pub const RECORDING_INK: Rgb = Rgb(236, 152, 155);
/// How much Waveform Zoom magnifies the waveforms.
pub const WAVE_ZOOM: f32 = 4.0;
/// Logic's take folder header is yellow.
pub const FOLDER_YELLOW: Rgb = Rgb(253, 197, 0);

/// `a` blended a fraction `t` of the way to `b`, in gamma space.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let ch = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t + 0.5) as u8;
    Rgb(ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

const WHITE: Rgb = Rgb(255, 255, 255);

fn luminance(r: f32, g: f32, b: f32) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

/// A selected region keeps its colour but gets deeper and more saturated (Logic: a green
/// region goes from 43, 150, 53 to 15, 136, 29).
pub fn selected_fill(c: Rgb) -> Rgb {
    let (r, g, b) = (f32::from(c.0), f32::from(c.1), f32::from(c.2));
    let lum = luminance(r, g, b);
    let k = |v: f32| ((lum + (v - lum) * 1.45) * 0.8).clamp(0.0, 255.0) as u8;
    Rgb(k(r), k(g), k(b))
}

/// The body colour of a region of a track coloured `c`.
pub fn region_fill(c: Rgb) -> Rgb {
    if let Some((_, [r, g, b])) = LOGIC_REGION_COLORS
        .iter()
        .find(|(track, _)| *track == c.to_array())
    {
        return Rgb(*r, *g, *b);
    }
    // Any other colour gets the same kind of darkening.
    let ch = |v: u8| f32::from(v) * 0.72;
    let (r, g, b) = (ch(c.0), ch(c.1), ch(c.2));
    let lum = luminance(r, g, b);
    let sat = |v: f32| (lum + (v - lum) * 1.1).clamp(0.0, 255.0) as u8;
    Rgb(sat(r), sat(g), sat(b))
}

/// What a region's state does to its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegionState {
    pub selected: bool,
    pub recording: bool,
    /// Another track is soloed.
    pub silenced: bool,
}

/// The colours of a region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegionColors {
    pub body: Rgb,
    /// The name bar.
    pub head: Rgb,
    pub name: Rgb,
    /// Waveform and notes.
    pub ink: Rgb,
}

/// The colour a region is made from: its own or its track's, grey when it is muted.
pub fn base_color(track: &Track, muted: bool, own: Option<Rgb>) -> Rgb {
    if muted {
        Rgb(0x6a, 0x6a, 0x6a)
    } else {
        own.unwrap_or(track.color)
    }
}

/// The colours of a region coloured `base` (see [`base_color`]) in `state`.
pub fn region_colors(base: Rgb, state: RegionState) -> RegionColors {
    let RegionState {
        selected,
        recording,
        silenced,
    } = state;
    let body = if recording {
        RECORDING_FILL
    } else if silenced {
        // Another track is soloed: dark grey body, grey content, name in the track colour.
        mix(
            Rgb(0x2e, 0x2e, 0x30),
            WHITE,
            if selected { 0.06 } else { 0.0 },
        )
    } else if selected {
        selected_fill(region_fill(base))
    } else {
        region_fill(base)
    };
    let head = mix(body, WHITE, if silenced { 0.03 } else { 0.0 });
    let name = if silenced {
        mix(base, WHITE, 0.15)
    } else {
        mix(body, WHITE, if selected { 0.7 } else { 0.85 })
    };
    let ink = if recording {
        RECORDING_INK
    } else if silenced {
        Rgb(0x8c, 0x8c, 0x8c)
    } else {
        // Logic draws the content in a pale tint of the region colour, not pure white.
        mix(body, WHITE, if selected { 0.75 } else { 0.6 })
    };
    RegionColors {
        body,
        head,
        name,
        ink,
    }
}

/// How tall a waveform sample of size `a` (0 to 1, or more when the region is boosted) is
/// drawn, as a fraction of the full height: a soft logarithmic curve, so a quiet recording (a
/// microphone peaks at 0.05 to 0.2) shows its shape instead of a flat line, while silence stays
/// a line and full scale stays full height. It only changes the picture, never the audio.
pub fn display_amp(a: f32) -> f32 {
    const K: f32 = 40.0;
    if !a.is_finite() {
        return 0.0;
    }
    let m = a.abs().min(4.0);
    (1.0 + K * m).ln() / (1.0 + K).ln() * a.signum()
}

/// The height, as fractions of half the lane above and below the middle, of the waveform column
/// that covers the part `from..to` (fractions of the region's length) of `peaks`, at the linear
/// gain `gain`. `None` past the end.
pub fn waveform_column(
    peaks: &[(f32, f32)],
    (from, to): (f32, f32),
    gain: f32,
    reverse: bool,
) -> Option<(f32, f32)> {
    let n = peaks.len();
    let a = (from * n as f32).max(0.0) as usize;
    if a >= n {
        return None;
    }
    let b = ((to * n as f32) as usize).clamp(a + 1, n);
    let (a, b) = if reverse { (n - b, n - a) } else { (a, b) };
    let (lo, hi) = peaks[a..b]
        .iter()
        .fold((0f32, 0f32), |(l, h), p| (l.min(p.0), h.max(p.1)));
    let (lo, hi) = (display_amp(lo * gain), display_amp(hi * gain));
    Some((lo.max(-1.0), hi.min(1.0)))
}

/// Height (0.3..1.0) of a demo audio track's pseudo-waveform `beats` into its region. It
/// depends only on the position in the region, so the waveform moves with the region when the
/// view scrolls or zooms.
pub fn fake_level(seed: u32, beats: f32) -> f32 {
    let step = (beats * 16.0).floor() as u32;
    let mut s = seed ^ step.wrapping_mul(0x9e37_79b9);
    s = s.wrapping_mul(1664525).wrapping_add(1013904223);
    s ^= s >> 15;
    s = s.wrapping_mul(0x2c1b_3c6d);
    s ^= s >> 12;
    ((beats * 1.6).sin().abs() * 0.6 + 0.3) * ((s >> 24) as f32 / 255.0 * 0.6 + 0.4)
}

/// The seed of the pseudo-waveform of region `ri` of track `ti`.
pub fn fake_seed(ti: usize, ri: usize) -> u32 {
    ti as u32 * 77 + ri as u32 * 13 + 3
}

/// Lowest and highest pitch of `notes` (a default span when there are none).
pub fn pitch_range(notes: &[Note]) -> (f32, f32) {
    let lo = notes.iter().map(|n| n.pitch).min().unwrap_or(48) as f32;
    let hi = notes.iter().map(|n| n.pitch).max().unwrap_or(72) as f32;
    (lo, hi)
}

/// Logic keeps a fixed, small step per semitone and centres the notes in the region: the step
/// and the pitch drawn in the middle of an area `height` points high.
pub fn note_step(height: f32, (lo, hi): (f32, f32)) -> (f32, f32) {
    let step = (2.0f32).min((height - 4.0) / (hi - lo).max(1.0));
    (step, (lo + hi) / 2.0)
}

/// Where 0 dB sits on a track header's volume slider (Logic puts unity about two thirds up).
pub const SLIDER_UNITY: f32 = 0.65;

/// Slider position (0..1) for a volume in dB (-60..+6): most of the travel is below unity,
/// the last third is the boost to +6 dB.
pub fn db_to_slider(db: f32) -> f32 {
    let db = db.clamp(-60.0, 6.0);
    if db >= 0.0 {
        SLIDER_UNITY + (1.0 - SLIDER_UNITY) * db / 6.0
    } else {
        SLIDER_UNITY * ((db + 60.0) / 60.0).sqrt()
    }
}

/// The volume in dB of a slider position.
pub fn slider_to_db(f: f32) -> f32 {
    let f = f.clamp(0.0, 1.0);
    if f >= SLIDER_UNITY {
        (f - SLIDER_UNITY) / (1.0 - SLIDER_UNITY) * 6.0
    } else {
        -60.0 + 60.0 * (f / SLIDER_UNITY).powi(2)
    }
}
