use crate::automation;
use crate::i18n::tr;
use crate::i18n::trf;
use crate::model::{AutoTarget, Insert, Track};
use prowave_engine::FxKind;
use prowave_engine::ParamInfo;

/// What the controls of an effect window read: the insert, and the strip's automation at the
/// playhead.
#[derive(Clone, Copy)]
pub struct Values<'a> {
    pub insert: Insert,
    pub track: &'a Track,
    pub slot: usize,
    pub beat: f64,
}

impl Values<'_> {
    pub fn info(&self, param: usize) -> &'static ParamInfo {
        &self.insert.kind.params()[param]
    }

    pub fn target(&self, param: usize) -> AutoTarget {
        AutoTarget::Fx {
            slot: self.slot as u8,
            param: param as u8,
        }
    }

    /// The value its lane plays now, if it plays one, as a position from 0 to 1.
    pub fn played(&self, param: usize) -> Option<f32> {
        self.track.auto.played(self.target(param), self.beat)
    }

    /// What the control shows: its lane's value while the strip plays one, else the setting.
    pub fn value(&self, param: usize) -> f32 {
        let info = self.info(param);
        self.played(param)
            .map_or(self.insert.params[param], |n| info.from_norm(n))
    }

    /// Whether the user may move the control now.
    pub fn free(&self, param: usize) -> bool {
        self.played(param).is_none() && automation::editable(self.track, self.target(param))
    }

    /// Whether the parameter has a lane with points.
    pub fn automated(&self, param: usize) -> bool {
        !self.track.auto.lane(self.target(param)).is_empty()
    }
}

/// The parameter that names the bus feeding the effect's side chain, if it has one.
pub fn side_chain_param(kind: FxKind) -> Option<usize> {
    kind.params().iter().position(|p| p.name == "Side Chain")
}

/// The named groups of controls of the effects crate's `kind`, as parameter numbers; none for
/// an effect that arranges its own.
pub fn sections(kind: FxKind) -> Vec<(String, &'static [usize])> {
    let t = |s: &'static str| s.to_string();
    let lfo = |n: u32| trf("LFO {}", &[&n]);
    match kind {
        FxKind::Ensemble => vec![
            (lfo(1), &[0, 1][..]),
            (lfo(2), &[2, 3]),
            (lfo(3), &[4, 5]),
            (t(tr("Voices")), &[6, 7, 8]),
            (t(tr("Output")), &[9, 10]),
        ],
        FxKind::Flanger => vec![
            (t(tr("Modulation")), &[0, 1, 4][..]),
            (t(tr("Delay")), &[3, 2]),
            (t(tr("Output")), &[5, 6]),
        ],
        FxKind::Tremolo => vec![
            (t(tr("Speed")), &[5, 6, 0][..]),
            (t(tr("Shape")), &[1, 2, 3, 4]),
            (t(tr("Output")), &[7]),
        ],
        FxKind::AutoFilter => vec![
            (t(tr("Filter")), &[3, 4, 0, 1, 2][..]),
            (t(tr("Envelope")), &[5, 6, 7, 8]),
            (t(tr("LFO")), &[11, 9, 10, 12]),
            (t(tr("Output")), &[13, 14, 15]),
        ],
        FxKind::Ringshifter => vec![
            (t(tr("Oscillator")), &[0, 1, 2][..]),
            (t(tr("Delay")), &[4, 3]),
            (t(tr("Envelope")), &[5, 6, 7]),
            (t(tr("LFO")), &[10, 8, 9]),
            (t(tr("Output")), &[11, 12]),
        ],
        FxKind::Distortion2 => vec![
            (t(tr("Input")), &[0, 1, 3][..]),
            (t(tr("Output")), &[2, 4, 5]),
        ],
        FxKind::Bitcrusher => vec![
            (t(tr("Input")), &[0, 1, 2][..]),
            (t(tr("Shape")), &[3, 4]),
            (t(tr("Output")), &[5, 6]),
        ],
        FxKind::Exciter => vec![(t(tr("Harmonics")), &[0, 1, 2, 3, 4][..])],
        FxKind::SubBass => vec![
            (t(tr("High Band")), &[0, 1, 2, 3][..]),
            (t(tr("Low Band")), &[4, 5, 6, 7]),
            (t(tr("Output")), &[8, 9]),
        ],
        FxKind::VoiceTransformer => vec![
            (t(tr("Pitch")), &[0, 1][..]),
            (t(tr("Robot")), &[2, 3]),
            (t(tr("Output")), &[4, 5]),
        ],
        FxKind::Echo => vec![
            (t(tr("Delay")), &[0, 1, 2, 3][..]),
            (t(tr("Output")), &[4, 5, 6]),
        ],
        FxKind::ChromaVerb => vec![
            (t(tr("Room")), &[0, 1, 2, 3, 4, 5, 6][..]),
            (t(tr("Modulation")), &[7, 8]),
            (t(tr("Damping")), &[9, 10, 11, 12, 13]),
            (t(tr("Output")), &[14, 15, 16, 17, 18]),
            (t(tr("EQ")), &[19, 20]),
        ],
        _ => Vec::new(),
    }
}

/// The names of the choices of parameter `info` of `kind`, for a switch or a list.
pub fn choices(kind: FxKind, info: &ParamInfo) -> Option<&'static [&'static str]> {
    let index = kind.params().iter().position(|q| q.name == info.name)?;
    kind.ext()?.choices(index)
}

/// The wording of a value of one of the effects crate's parameters; `None` for any other, or
/// when the plain number with its unit says it best.
pub fn value_text(kind: FxKind, info: &ParamInfo, v: f32) -> Option<String> {
    if info.name == "Side Chain" {
        let bus = v.round().max(0.0) as u32;
        return Some(match bus {
            0 => tr("Off").to_string(),
            n => trf("Bus {}", &[&n]),
        });
    }
    kind.ext()?;
    if let Some(names) = choices(kind, info) {
        let at = (v.round().max(0.0) as usize).min(names.len().saturating_sub(1));
        return names.get(at).map(|n| name_of(n));
    }
    if matches!(info.name, "Voices" | "Feedback Tap") {
        return Some(format!("{v:.0}"));
    }
    if info.unit == "Hz" && v.abs() >= 1_000.0 {
        return Some(format!("{:.2} kHz", v / 1_000.0));
    }
    None
}

pub fn name_of(choice: &str) -> String {
    match choice {
        "Off" => tr("Off").to_string(),
        "On" => tr("On").to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every parameter of an effect with plain groups is in exactly one of them.
    #[test]
    fn the_groups_cover_every_parameter_once() {
        for kind in FxKind::ALL {
            let groups = sections(kind);
            if groups.is_empty() {
                continue;
            }
            let mut seen: Vec<usize> = groups.iter().flat_map(|g| g.1.iter().copied()).collect();
            seen.sort_unstable();
            let all: Vec<usize> = (0..kind.params().len()).collect();
            assert_eq!(seen, all, "{}", kind.name());
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
