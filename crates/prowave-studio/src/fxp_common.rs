use crate::i18n::tr;
use crate::i18n::trf;
use prowave_engine::FxKind;
use prowave_engine::ParamInfo;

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
