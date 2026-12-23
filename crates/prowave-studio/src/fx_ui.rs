//! The window of an effect in a channel strip's Audio FX slot (Logic: the plug-in window).
//!
//! Each window has the same chrome: the effect's name, a family chip (EQ, Dynamics, Space,
//! Time, Drive, Filter), Bypass and Reset, one bespoke visualization, and a rack of knobs.
//! Every control is automatable: moving one while the project plays writes it, and it moves by
//! itself when its lane is played.

use crate::i18n::tr;
use prowave_engine::FxKind;
use prowave_engine::ParamInfo;
/// A hosted plug-in's own window, as this side follows it: the window belongs to the plug-in's
/// process.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EditorWindow {
    /// The plug-in's number in `crate::plugins`.
    pub plugin: u32,
    /// When it was asked for (egui's clock), and whether it has been seen on screen since.
    pub asked: f64,
    pub seen: bool,
}

/// A parameter's value with the units the effect uses (and names for mode switches).
pub fn param_text(kind: FxKind, info: &ParamInfo, v: f32) -> String {
    if let Some(text) = crate::fxp_common::value_text(kind, info, v) {
        return text;
    }
    if kind == FxKind::Filter && info.name == "Mode" {
        return ["Low Pass", "High Pass", "Band Pass"][(v.round() as usize).min(2)].to_string();
    }
    if kind == FxKind::PultEq {
        if let Some(text) = pult_text(info.name, v) {
            return text;
        }
    }
    if kind == FxKind::KestrelEq {
        if let Some(text) = kestrel_text(info.name, v) {
            return text;
        }
    }
    if kind == FxKind::FetComp {
        if let Some(text) = hornet_text(info.name, v) {
            return text;
        }
    }
    if kind == FxKind::VortexPulse && info.name == "VCA" {
        return prowave_engine::vortex_pulse::VCA_NAMES[usize::from(v >= 0.5)].to_string();
    }
    if kind == FxKind::Plumbline {
        if let Some(i) = FxKind::Plumbline
            .params()
            .iter()
            .position(|q| q.name == info.name)
        {
            return prowave_engine::plumbline::mixer_value_text(i, v);
        }
    }
    if kind == FxKind::AutoPan && info.name == "Shape" {
        let i = (v.round().max(0.0) as usize).min(prowave_engine::tideswing::SHAPES.len() - 1);
        return tr(prowave_engine::tideswing::SHAPES[i]).to_string();
    }
    if kind == FxKind::FreqShift && info.name == "Shift" {
        return format!("{v:+.0} Hz");
    }
    if kind == FxKind::Decimator && info.name == "Bits" {
        return if v >= 23.5 {
            "24 bit (off)".into()
        } else {
            format!("{v:.1} bit")
        };
    }
    if matches!(kind, FxKind::Decimator | FxKind::LoFi) && info.unit == "Hz" {
        return if v >= 1000.0 {
            format!("{:.1} kHz", v / 1000.0)
        } else {
            format!("{v:.0} Hz")
        };
    }
    if info.name == "Reverse" {
        return if v >= 0.5 { "On".into() } else { "Off".into() };
    }
    knob_text(info, v)
}

/// Pult EQ's selectors by name (the knob stops at whole positions): the mode, and the frequency
/// of each selector; its dials run 0 to 10 like the hardware's.
pub fn pult_text(name: &str, v: f32) -> Option<String> {
    use prowave_engine::pult_eq::{atten_freq_hz, high_freq_hz, low_freq_hz, mode_name};
    let hz = |f: f32| {
        if f >= 1000.0 {
            format!("{} kHz", f / 1000.0)
        } else {
            format!("{f} Hz")
        }
    };
    match name {
        "Mode" => Some(tr(mode_name(v)).to_string()),
        "Low Freq" => Some(hz(low_freq_hz(v))),
        "High Freq" => Some(hz(high_freq_hz(v))),
        "Atten Freq" => Some(hz(atten_freq_hz(v))),
        "Input" | "Output" => None,
        _ => Some(format!("{v:.1}")),
    }
}

/// Hornet Compressor's dials by name: Attack and Release show the dial position (1 to 7, 7
/// the fastest) with the time it gives, Ratio its setting and Stereo Link on or off.
fn hornet_text(name: &str, v: f32) -> Option<String> {
    use prowave_engine::hornet::{attack_us, ratio_name, release_ms};
    match name {
        "Attack" => {
            let us = attack_us(v);
            Some(if us >= 1000.0 {
                format!("{v:.1} ({:.1} ms)", us / 1000.0)
            } else {
                format!("{v:.1} ({us:.0} µs)")
            })
        }
        "Release" => {
            let ms = release_ms(v);
            Some(if ms >= 1000.0 {
                format!("{v:.1} ({:.2} s)", ms / 1000.0)
            } else {
                format!("{v:.1} ({ms:.0} ms)")
            })
        }
        "Ratio" => Some(ratio_name(v).to_string()),
        "Stereo Link" => Some(if v >= 0.5 { "On" } else { "Off" }.to_string()),
        _ => None,
    }
}

/// Kestrel EQ's selectors by name (the knob stops at whole positions): the mode, the switched
/// frequencies (position 0 is Off) and the polarity switch.
pub fn kestrel_text(name: &str, v: f32) -> Option<String> {
    use prowave_engine::kestrel_eq::{hpf_hz, low_freq_hz, mid_freq_hz, mode_name};
    let hz = |f: Option<f32>| match f {
        None => tr("Off").to_string(),
        Some(f) if f >= 1000.0 => format!("{} kHz", f / 1000.0),
        Some(f) => format!("{f} Hz"),
    };
    match name {
        "Mode" => Some(tr(mode_name(v)).to_string()),
        "HPF" => Some(hz(hpf_hz(v))),
        "Low Freq" => Some(hz(low_freq_hz(v))),
        "Mid Freq" => Some(hz(mid_freq_hz(v))),
        "Phase" => Some(if v >= 0.5 { "180°" } else { "0°" }.to_string()),
        _ => None,
    }
}

/// A setting under a knob, in its own units.
pub fn knob_text(info: &ParamInfo, v: f32) -> String {
    if info.unit == "dB" {
        format!("{v:+.1} dB")
    } else if info.unit.is_empty() && info.min >= 0.0 && info.max <= 10.0 {
        format!("{v:.1}")
    } else if info.unit.is_empty() {
        format!("{:.0} %", v * 100.0)
    } else {
        format!("{v:.1} {}", info.unit)
    }
}
