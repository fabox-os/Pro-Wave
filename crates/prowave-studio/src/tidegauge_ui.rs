//! Window > Tidegauge: how loud the mix is (Logic: the Loudness Meter).
//!
//! The window listens to the master output through a tap in the engine and keeps the
//! measurement (`prowave_engine::tidegauge`) for as long as it is open: momentary, short-term and
//! integrated loudness in LUFS, the loudness range in LU, the peaks and true peak, the stereo
//! correlation and a goniometer. It listens only while it is open, so a closed Tidegauge costs
//! nothing. Reset starts the measurement over (do it before playing a song from its start);
//! Reset Peaks clears only the peaks. The K-Scale choice adds a pair of K-System bars (K-12, K-14
//! or K-20: the average level of each side with the scale's zero that many dB under full scale,
//! and the peak as a tick).
use prowave_engine::tidegauge::Tidegauge as Gauge;
use prowave_engine::tidegauge::FLOOR;
use rtrb::Consumer;

/// What listens while the window is open.
pub struct Listening {
    pub gauge: Gauge,
    pub frames: Consumer<[f32; 2]>,
    pub rate: u32,
}

#[derive(Default)]
pub struct Tidegauge {
    pub open: bool,
    /// The K-System scale shown, if any (12, 14 or 20).
    pub k_scale: Option<u32>,
    pub listening: Option<Listening>,
}

/// Window > Tidegauge.
pub fn toggle(t: &mut Tidegauge) {
    t.open = !t.open;
}

/// Loudness as text: one decimal, a dash for nothing.
pub fn level_text(v: Option<f32>) -> String {
    match v {
        Some(v) if v > FLOOR => format!("{v:.1}"),
        _ => "–".to_string(),
    }
}

/// How far along the bar a loudness reaches, 0 to 1.
pub fn bar_fraction(lufs: f32) -> f32 {
    ((lufs + BAR_SPAN) / BAR_SPAN).clamp(0.0, 1.0)
}

/// Where a left/right pair lands on the goniometer, -1 to 1 each way: the sum rises, the
/// difference goes sideways, so a mono sound is a vertical line.
pub fn scope_point(l: f32, r: f32) -> [f32; 2] {
    let k = std::f32::consts::FRAC_1_SQRT_2;
    [(r - l) * k, (l + r) * k]
}

/// How far up a K bar a level reaches, 0 to 1: `level` is dB re full scale, `scale` the K number.
pub fn k_fraction(level: f32, scale: u32) -> f32 {
    ((level + scale as f32 + K_BELOW) / (K_BELOW + K_ABOVE)).clamp(0.0, 1.0)
}

/// A K bar runs from this far under its zero to this far over it.
pub const K_BELOW: f32 = 40.0;

pub const K_ABOVE: f32 = 12.0;

/// The bar spans this many LUFS under full scale; the marks are the two usual targets.
const BAR_SPAN: f32 = 50.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_read_as_one_decimal_or_a_dash() {
        assert_eq!(level_text(Some(-23.04)), "-23.0");
        assert_eq!(level_text(Some(FLOOR)), "–");
        assert_eq!(level_text(None), "–");
    }

    #[test]
    fn the_bar_covers_fifty_lufs_under_full_scale() {
        assert_eq!(bar_fraction(0.0), 1.0);
        assert_eq!(bar_fraction(-25.0), 0.5);
        assert_eq!(bar_fraction(-70.0), 0.0);
        assert_eq!(bar_fraction(6.0), 1.0);
    }

    #[test]
    fn the_goniometer_draws_mono_upright_and_a_side_alone_sideways() {
        let [x, y] = scope_point(0.5, 0.5);
        assert!(x.abs() < 1e-6 && y > 0.7);
        let [x, y] = scope_point(0.5, -0.5);
        assert!(y.abs() < 1e-6 && x < -0.7);
        // One side alone leans, to its own side.
        let [x, y] = scope_point(0.5, 0.0);
        assert!(x < 0.0 && y > 0.0);
    }

    #[test]
    fn toggling_opens_and_closes() {
        let mut t = Tidegauge::default();
        toggle(&mut t);
        assert!(t.open);
        toggle(&mut t);
        assert!(!t.open);
    }
}
