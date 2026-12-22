//! Low Latency Mode (Logic: Low Latency Monitoring Mode): while it is on, the plug-ins that
//! would make the path of a live track (record-enabled, monitored, or the selected instrument
//! track) later than the limit are bypassed, and live tracks do not wait for delay
//! compensation. It only changes what is monitored: a bounce plays every plug-in.

use std::path::PathBuf;

use crate::engine_sync::route_of;
use crate::model::{Insert, Project, Track, TrackKind};

/// Logic's default limit, in milliseconds.
pub const DEFAULT_LIMIT_MS: f32 = 5.0;
/// The largest limit that can be set.
pub const MAX_LIMIT_MS: f32 = 30.0;

/// The mode's switch and limit. It is a setting of the program, not of the project.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LowLatency {
    pub on: bool,
    pub limit_ms: f32,
}

impl Default for LowLatency {
    fn default() -> Self {
        Self {
            on: false,
            limit_ms: DEFAULT_LIMIT_MS,
        }
    }
}

impl LowLatency {
    fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines().map(str::trim) {
            if line == "on=1" {
                out.on = true;
            } else if let Some(ms) = line.strip_prefix("limit=") {
                if let Ok(ms) = ms.parse::<f32>() {
                    if ms.is_finite() {
                        out.limit_ms = ms.clamp(0.0, MAX_LIMIT_MS);
                    }
                }
            }
        }
        out
    }

    fn to_text(self) -> String {
        format!("on={}\nlimit={}\n", u8::from(self.on), self.limit_ms)
    }

    /// The saved setting, or the default.
    pub fn load() -> Self {
        file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map_or_else(Self::default, |text| Self::parse(&text))
    }

    /// Best effort, as the audio output choice is saved. Tests write nothing.
    pub fn save(self) {
        if cfg!(test) {
            return;
        }
        let Some(file) = file() else { return };
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.to_text()));
        if let Err(e) = result {
            tracing::warn!("could not save the low latency setting: {e}");
        }
    }
}

fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("low_latency.txt"))
}

/// What the mode changes: which tracks are live, and which plug-ins are bypassed.
#[derive(Default, Debug, PartialEq)]
pub struct Plan {
    live: Vec<bool>,
    /// Bypassed insert slots, per track.
    tracks: Vec<Vec<usize>>,
    /// Bypassed insert slots of the Stereo Out strip.
    master: Vec<usize>,
}

impl Plan {
    /// Whether track `i` is live: it does not wait for delay compensation.
    pub fn is_live(&self, i: usize) -> bool {
        self.live.get(i).copied().unwrap_or(false)
    }

    /// Whether insert `slot` of track `i` is bypassed by the mode.
    pub fn bypasses(&self, i: usize, slot: usize) -> bool {
        self.tracks.get(i).is_some_and(|s| s.contains(&slot))
    }

    /// The inserts of track `i` as the engine should have them.
    pub fn inserts<'a>(&self, i: usize, inserts: &'a [Insert]) -> std::borrow::Cow<'a, [Insert]> {
        bypass(self.tracks.get(i), inserts)
    }

    /// The inserts of the Stereo Out strip as the engine should have them.
    pub fn master_inserts<'a>(&self, inserts: &'a [Insert]) -> std::borrow::Cow<'a, [Insert]> {
        bypass(Some(&self.master), inserts)
    }
}

fn bypass<'a>(slots: Option<&Vec<usize>>, inserts: &'a [Insert]) -> std::borrow::Cow<'a, [Insert]> {
    let Some(slots) = slots.filter(|s| !s.is_empty()) else {
        return inserts.into();
    };
    let mut out = inserts.to_vec();
    for &slot in slots {
        if let Some(insert) = out.get_mut(slot) {
            insert.bypass = true;
        }
    }
    out.into()
}

/// Whether what is played on track `i` is heard as it is played.
fn live(p: &Project, i: usize, t: &Track) -> bool {
    let instrument = matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer);
    t.rec || (t.kind == TrackKind::Audio && t.monitor) || (instrument && i == p.selected_track)
}

/// Goes down a strip's inserts, bypassing those that would take `used` past `limit`.
/// Returns the samples used after the strip.
fn walk(
    inserts: &[Insert],
    sample_rate: f32,
    limit: usize,
    mut used: usize,
    bypassed: &mut Vec<usize>,
) -> usize {
    for (slot, insert) in inserts.iter().enumerate() {
        if insert.bypass || bypassed.contains(&slot) {
            continue;
        }
        let late = crate::pdc::insert_latency(insert, sample_rate);
        if late == 0 {
            continue;
        }
        if used + late > limit {
            bypassed.push(slot);
        } else {
            used += late;
        }
    }
    used
}

/// The mode's plan for `p`; empty while the mode is off.
pub fn plan(p: &Project, sample_rate: f32) -> Plan {
    let setting = p.low_latency;
    if !setting.on {
        return Plan::default();
    }
    let limit = (setting.limit_ms.clamp(0.0, MAX_LIMIT_MS) * sample_rate / 1000.0) as usize;
    let routes: Vec<_> = (0..p.tracks.len()).map(|i| route_of(p, i)).collect();
    let mut plan = Plan {
        live: p
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| live(p, i, t))
            .collect(),
        tracks: vec![Vec::new(); p.tracks.len()],
        master: Vec::new(),
    };
    // The latest any live path is when it reaches the Stereo Out.
    let mut worst = None;
    for i in (0..p.tracks.len()).filter(|&i| plan.live[i]) {
        let t = &p.tracks[i];
        let used = walk(
            &t.inserts,
            sample_rate,
            limit,
            crate::pdc::instrument_latency(t, sample_rate),
            &mut plan.tracks[i],
        );
        let route = &routes[i];
        let buses = std::iter::once(route.output).chain(route.sends.iter().map(|s| s.bus));
        let mut latest = used;
        for first in buses {
            // Follow the chain of Aux strips this bus leads through.
            let (mut bus, mut used, mut seen) = (first, used, Vec::new());
            while bus > 0 {
                let Some(j) = routes.iter().position(|r| r.bus_in == bus) else {
                    break;
                };
                if seen.contains(&j) {
                    break;
                }
                seen.push(j);
                used = walk(
                    &p.tracks[j].inserts,
                    sample_rate,
                    limit,
                    used,
                    &mut plan.tracks[j],
                );
                bus = routes[j].output;
            }
            latest = latest.max(used);
        }
        worst = worst.max(Some(latest));
    }
    if let Some(used) = worst {
        walk(
            &p.master_inserts,
            sample_rate,
            limit,
            used,
            &mut plan.master,
        );
    }
    plan
}

/// Gives the project the setting for this frame. A bounce plays with every plug-in.
pub fn apply(p: &mut Project, setting: LowLatency, bouncing: bool) {
    p.low_latency = LowLatency {
        on: setting.on && !bouncing,
        ..setting
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_engine::FxKind;

    const SR: f32 = 48_000.0;

    /// An armed audio track and a playing one, both with a limiter, plus one on the master.
    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        p.add_track(TrackKind::Audio);
        for t in &mut p.tracks {
            t.inserts = vec![
                Insert::new(FxKind::Compressor),
                Insert::new(FxKind::Limiter),
            ];
        }
        p.tracks[0].rec = true;
        p.master_inserts = vec![Insert::new(FxKind::Limiter)];
        p
    }

    #[test]
    fn latent_plugins_on_live_paths_past_the_limit_are_bypassed() {
        let mut p = project();
        assert_eq!(plan(&p, SR), Plan::default(), "off changes nothing");
        p.low_latency = LowLatency {
            on: true,
            limit_ms: 0.0,
        };
        let plan_ = plan(&p, SR);
        assert!(plan_.is_live(0) && !plan_.is_live(1));
        assert!(
            plan_.bypasses(0, 1) && !plan_.bypasses(0, 0),
            "a compressor is not late"
        );
        assert!(!plan_.bypasses(1, 1), "the playing track keeps its limiter");
        assert!(plan_.master_inserts(&p.master_inserts)[0].bypass);
        assert!(plan_.inserts(0, &p.tracks[0].inserts)[1].bypass);
        // A limit that holds one limiter keeps the first on the path and drops the next.
        let one = FxKind::Limiter.latency_samples(SR) as f32 / SR * 1000.0;
        p.low_latency.limit_ms = one + 0.1;
        let plan_ = plan(&p, SR);
        assert!(!plan_.bypasses(0, 1));
        assert!(plan_.master_inserts(&p.master_inserts)[0].bypass);
    }

    #[test]
    fn a_live_track_does_not_wait_for_delay_compensation() {
        let mut p = project();
        p.tracks[0].inserts.clear();
        p.master_inserts.clear();
        let look = FxKind::Limiter.latency_samples(SR);
        assert_eq!(crate::pdc::pdc_plan(&p, SR).strips[0], (look, 0));
        p.low_latency.on = true;
        assert_eq!(crate::pdc::pdc_plan(&p, SR).strips[0], (0, 0));
    }

    #[test]
    fn the_setting_is_kept_as_text_and_the_limit_stays_in_range() {
        let on = LowLatency {
            on: true,
            limit_ms: 10.0,
        };
        assert_eq!(LowLatency::parse(&on.to_text()), on);
        assert_eq!(LowLatency::parse("limit=999\n").limit_ms, MAX_LIMIT_MS);
        assert_eq!(LowLatency::parse("limit=NaN\n"), LowLatency::default());
    }
}
