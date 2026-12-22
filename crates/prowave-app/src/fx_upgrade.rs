//! Brings effect settings saved by earlier versions up to date before they are read: the
//! Channel EQ had three bands (`[low, mid, mid frequency, mid Q, high]`) and has eight now, so
//! its settings and its automation lanes move to the bands that sound the same.

use prowave_engine::{FxKind, ParamInfo};
use prowave_fx::channel_eq::{from_three_band, THREE_BAND_MOVES};
use prowave_project::{InsertDoc, TrackDoc};
use std::borrow::Cow;

/// The ranges the old parameters had.
const OLD: [(f32, f32, bool); 5] = [
    (-18.0, 18.0, false),
    (-18.0, 18.0, false),
    (100.0, 8_000.0, true),
    (0.3, 8.0, true),
    (-18.0, 18.0, false),
];

fn is_old_eq(d: &InsertDoc) -> bool {
    d.plugin.is_none()
        && d.params.len() <= OLD.len()
        && FxKind::from_name(&d.kind) == Some(FxKind::ChannelEq)
}

/// `d` with its settings as this version reads them.
pub(crate) fn insert(d: &InsertDoc) -> Cow<'_, InsertDoc> {
    if !is_old_eq(d) || d.params.is_empty() {
        return Cow::Borrowed(d);
    }
    let mut d = d.clone();
    d.params = from_three_band(&d.params);
    Cow::Owned(d)
}

/// The new parameter and lane position of an old one's lane point.
fn moved(param: u8, norm: f64) -> Option<(u8, f64)> {
    let (min, max, log) = *OLD.get(usize::from(param))?;
    let new = THREE_BAND_MOVES[usize::from(param)];
    let old = ParamInfo {
        name: "",
        min,
        max,
        default: min,
        unit: "",
        log,
    };
    let info: &ParamInfo = &FxKind::ChannelEq.params()[new];
    Some((
        new as u8,
        f64::from(info.to_norm(old.from_norm(norm as f32))),
    ))
}

/// Moves the points of one lane; false when the lane names no old parameter.
fn lane(param: &mut u8, points: &mut [prowave_project::PointDoc]) {
    let old = *param;
    if let Some((new, _)) = moved(old, 0.0) {
        *param = new;
        for point in points {
            if let Some(value) = point.get_mut(1) {
                if let Some((_, to)) = moved(old, *value) {
                    *value = to;
                }
            }
        }
    }
}

/// `t` with the automation of its old Channel EQs moved to the new parameters.
pub(crate) fn track(t: &TrackDoc) -> Cow<'_, TrackDoc> {
    let old: Vec<bool> = t.fx.iter().map(is_old_eq).collect();
    if !old.contains(&true) {
        return Cow::Borrowed(t);
    }
    let is_old = |slot: u8| old.get(usize::from(slot)) == Some(&true);
    let mut t = t.clone();
    for m in t.smart.iter_mut().flat_map(|s| s.knobs.iter_mut()) {
        for m in m.maps.iter_mut() {
            if m.target == "fx" && is_old(m.slot) {
                let old = m.param;
                if let (Some((new, min)), Some((_, max))) =
                    (moved(old, f64::from(m.min)), moved(old, f64::from(m.max)))
                {
                    (m.param, m.min, m.max) = (new, min as f32, max as f32);
                }
            }
        }
    }
    for l in t.auto_fx.iter_mut().filter(|l| is_old(l.slot)) {
        lane(&mut l.param, &mut l.points);
    }
    for r in t.regions.iter_mut() {
        for l in r
            .automation
            .iter_mut()
            .filter(|l| l.lane == "fx" && is_old(l.slot))
        {
            lane(&mut l.param, &mut l.points);
        }
    }
    Cow::Owned(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_fx::channel_eq::{index, FREQ, GAIN};

    #[test]
    fn old_channel_eq_lanes_follow_their_bands() {
        // +18 dB was the top of the old Low lane; it is 3/4 of the new range plus.
        let (param, norm) = moved(0, 1.0).unwrap();
        assert_eq!(usize::from(param), index(1, GAIN));
        let gain = FxKind::ChannelEq.params()[usize::from(param)].from_norm(norm as f32);
        assert!((gain - 18.0).abs() < 0.01, "{gain}");
        // The bell's frequency keeps its hertz.
        let (param, norm) = moved(2, 0.5).unwrap();
        assert_eq!(usize::from(param), index(3, FREQ));
        let hz = FxKind::ChannelEq.params()[usize::from(param)].from_norm(norm as f32);
        assert!((hz - 894.4).abs() < 1.0, "{hz}");
        assert_eq!(moved(5, 0.5), None);
    }
}
