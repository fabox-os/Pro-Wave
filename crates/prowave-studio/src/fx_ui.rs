//! The window of an effect in a channel strip's Audio FX slot (Logic: the plug-in window).
//!
//! Each window has the same chrome: the effect's name, a family chip (EQ, Dynamics, Space,
//! Time, Drive, Filter), Bypass and Reset, one bespoke visualization, and a rack of knobs.
//! Every control is automatable: moving one while the project plays writes it, and it moves by
//! itself when its lane is played.

use crate::automation;
use crate::i18n::tr;
use crate::mixer::MASTER_STRIP;
use crate::model::{AutoTarget, Insert, Project, Track};
use crate::plugin_ui_prefs::PluginUiMode;
use prowave_engine::FxKind;
use prowave_engine::ParamInfo;

/// A setting the user moved: parameter number, new value, and whether the gesture ended.
pub struct Edit {
    pub param: usize,
    pub value: f32,
    pub ended: bool,
}

/// The family an effect belongs to; it chooses the accent and the chip in the header.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Eq,
    Dynamics,
    Space,
    Time,
    Drive,
    Filter,
    Pitch,
}

/// The family of an effect and the word the header says for it.
pub fn family(kind: FxKind) -> (Family, &'static str) {
    match kind {
        // A plug-in has its own window (a LADSPA one `plugin_rack`, a hosted one `plugin_window`).
        FxKind::Plugin => (Family::Filter, "Plug-in"),
        FxKind::ChannelEq
        | FxKind::MultiEq
        | FxKind::PultEq
        | FxKind::KestrelEq
        | FxKind::MatchEq => (Family::Eq, "EQ"),
        FxKind::Compressor
        | FxKind::MultiComp
        | FxKind::Gate
        | FxKind::Limiter
        | FxKind::FetComp
        | FxKind::Transient
        | FxKind::VortexPulse => (Family::Dynamics, "Dynamics"),
        FxKind::Reverb | FxKind::ChromaVerb => (Family::Space, "Space"),
        FxKind::Delay
        | FxKind::Chorus
        | FxKind::Phaser
        | FxKind::AutoPan
        | FxKind::Ensemble
        | FxKind::Flanger
        | FxKind::Tremolo
        | FxKind::Echo
        | FxKind::DelayDesigner => (Family::Time, "Time"),
        FxKind::Overdrive
        | FxKind::Amp
        | FxKind::Decimator
        | FxKind::LoFi
        | FxKind::SoftClip
        | FxKind::Distortion2
        | FxKind::Bitcrusher
        | FxKind::Exciter
        | FxKind::Pedalboard => (Family::Drive, "Drive"),
        FxKind::Filter | FxKind::AutoFilter => (Family::Filter, "Filter"),
        FxKind::Plumbline
        | FxKind::FreqShift
        | FxKind::Ringshifter
        | FxKind::SubBass
        | FxKind::VoiceTransformer => (Family::Pitch, "Pitch"),
    }
}

/// The Stereo Out strip has effects but no automation lanes: the track its effect window reads
/// its automation from, one with none.
pub fn stand_in_track() -> Track {
    Project::empty().tracks.swap_remove(0)
}

/// Puts an edited effect (`before` as the window was given it) and the setting moves of its
/// window into the project and its automation.
pub fn apply_effect(
    p: &mut Project,
    strip: usize,
    slot: usize,
    before: Insert,
    mut edited: Insert,
    edits: &[Edit],
) {
    let beat = p.position_beats;
    let master = strip == MASTER_STRIP;
    if edited != before {
        edited.params = edited.kind.clamp_params(edited.params);
        let slot = if master {
            p.master_inserts.get_mut(slot)
        } else {
            let track = p.tracks.get_mut(strip);
            track.and_then(|t| t.inserts.get_mut(slot))
        };
        if let Some(found) = slot {
            *found = edited;
        }
    }
    if master {
        // No automation lanes on the Stereo Out strip: a knob moves the setting itself.
        if let Some(ins) = p.master_inserts.get_mut(slot) {
            for e in edits {
                if let Some(info) = ins.kind.params().get(e.param) {
                    if e.value.is_finite() {
                        ins.params[e.param] = e.value.clamp(info.min, info.max);
                    }
                }
            }
        }
        return;
    }
    let playing = p.playing;
    let Some(track) = p.tracks.get_mut(strip) else {
        return;
    };
    for e in edits {
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: e.param as u8,
        };
        automation::moved(track, target, e.value);
        if e.ended {
            automation::released(track, target, beat, playing);
        }
    }
}

/// A move of a hosted plug-in's parameter that has a lane goes through the strip's automation,
/// as a built-in effect's knob does: it sets the plug-in, and in Touch, Latch and Write it is
/// written to the lane. The Stereo Out strip has no lanes.
pub fn apply_hosted_edits(p: &mut Project, strip: usize, slot: usize, edits: &[Edit]) {
    if strip == MASTER_STRIP {
        return;
    }
    let (beat, playing) = (p.position_beats, p.playing);
    let Some(track) = p.tracks.get_mut(strip) else {
        return;
    };
    for e in edits {
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: e.param as u8,
        };
        automation::moved(track, target, e.value);
        if e.ended {
            automation::released(track, target, beat, playing);
        }
    }
}

/// What a hosted plug-in's window changed in its slot: Bypass, the side chain, and Reload, which
/// puts a fresh copy of a plug-in that stopped working there.
pub fn apply_plugin_window(
    p: &mut Project,
    strip: usize,
    slot: usize,
    insert: Insert,
    bypass: bool,
    reload: bool,
) {
    let inserts = if strip == MASTER_STRIP {
        Some(&mut p.master_inserts)
    } else {
        p.tracks.get_mut(strip).map(|t| &mut t.inserts)
    };
    if let Some(found) = inserts.and_then(|list| list.get_mut(slot)) {
        found.bypass = bypass;
        found.side = insert.side;
        if reload {
            if let Some(fresh) = crate::hosted_plugins::again(insert.hosted) {
                found.hosted = fresh;
            }
        }
    }
}

/// How long a plug-in has to put its own window on screen before its Controls are shown
/// instead.
pub const EDITOR_GRACE: f64 = 2.0;

/// Which of Logic's two plug-in views to draw: its own window or the parameter sliders.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PluginView {
    Sliders,
    Editor,
}

/// The view for one frame: sliders when there is no usable editor, otherwise a one-off choice
/// from the insert's menu, otherwise the saved preference (sliders by default).
pub fn plugin_view(
    has_editor: bool,
    crashed: bool,
    preferred: PluginUiMode,
    explicit: Option<PluginUiMode>,
) -> PluginView {
    if crashed || !has_editor {
        return PluginView::Sliders;
    }
    match explicit.unwrap_or(preferred) {
        PluginUiMode::Sliders => PluginView::Sliders,
        PluginUiMode::Editor => PluginView::Editor,
    }
}

/// The window a hosted plug-in's process shows, as this side drives it.
pub trait OwnWindow {
    /// Whether its power button was clicked since this was last asked.
    fn take_power_click(&self) -> bool;
    /// Puts it up, titled for the strip `owner`, showing whether the plug-in is bypassed.
    fn open_editor(&self, owner: &str, bypass: bool);
    fn editor_open(&self) -> bool;
}

impl OwnWindow for crate::hosted_plugins::Instance {
    fn take_power_click(&self) -> bool {
        crate::hosted_plugins::Instance::take_power_click(self)
    }

    fn open_editor(&self, owner: &str, bypass: bool) {
        crate::hosted_plugins::Instance::open_editor(self, owner, bypass);
    }

    fn editor_open(&self) -> bool {
        crate::hosted_plugins::Instance::editor_open(self)
    }
}

/// What the plug-in's own window came to this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorFrame {
    /// It is on screen, or still on its way: it stands in for our window. Look again soon, for
    /// its close and power buttons are in another process.
    pub stands_in: bool,
    /// It was closed there: the plug-in is no longer open here either.
    pub closed: bool,
}

/// One frame of the Editor view of the plug-in number `plugin`, which `editor` follows: asks
/// for its window the first time, and turns `bypass` with its power button.
pub fn follow_editor(
    window: &impl OwnWindow,
    plugin: u32,
    owner: &str,
    editor: &mut Option<EditorWindow>,
    bypass: &mut bool,
    now: f64,
) -> EditorFrame {
    if window.take_power_click() {
        *bypass = !*bypass;
        window.open_editor(owner, *bypass);
    }
    let editor = editor.get_or_insert_with(|| {
        window.open_editor(owner, *bypass);
        EditorWindow {
            plugin,
            asked: now,
            seen: false,
        }
    });
    let mut closed = false;
    if window.editor_open() {
        editor.seen = true;
    } else if editor.seen {
        closed = true;
    }
    let waiting = !editor.seen && now - editor.asked < EDITOR_GRACE;
    EditorFrame {
        stands_in: editor.seen || waiting,
        closed,
    }
}

/// Closes the plug-in's own window that `editor` follows, unless it is `keep`'s.
pub fn forget_editor(editor: &mut Option<EditorWindow>, keep: Option<u32>) {
    if let Some(followed) = *editor {
        if keep != Some(followed.plugin) {
            if let Some(instance) = crate::hosted_plugins::instance(followed.plugin) {
                instance.close_editor();
            }
            *editor = None;
        }
    }
}
/// A hosted plug-in's own window, as this side follows it: the window belongs to the plug-in's
/// process.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EditorWindow {
    /// The plug-in's number in `crate::plugins`.
    pub plugin: u32,
    /// When it was asked for (the interface's clock), and whether it has been seen on screen
    /// since.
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Fake {
        open: Cell<bool>,
        power: Cell<bool>,
        asked: RefCell<Vec<(String, bool)>>,
    }

    impl OwnWindow for Fake {
        fn take_power_click(&self) -> bool {
            self.power.take()
        }
        fn open_editor(&self, owner: &str, bypass: bool) {
            self.asked.borrow_mut().push((owner.to_string(), bypass));
        }
        fn editor_open(&self) -> bool {
            self.open.get()
        }
    }

    #[test]
    fn the_plug_ins_own_window_stands_in_until_it_is_closed() {
        let (fake, mut editor, mut bypass) = (Fake::default(), None, false);
        let mut at =
            |now, bypass: &mut bool| follow_editor(&fake, 7, "Audio 1", &mut editor, bypass, now);
        // Asked for once, and waited for.
        assert!(at(0.0, &mut bypass).stands_in);
        assert!(at(1.0, &mut bypass).stands_in);
        assert_eq!(fake.asked.borrow().len(), 1);
        // It never came: the Controls take its place.
        assert!(!at(EDITOR_GRACE + 0.1, &mut bypass).stands_in);
        fake.open.set(true);
        assert!(at(5.0, &mut bypass).stands_in);
        fake.power.set(true);
        assert!(at(6.0, &mut bypass).stands_in);
        assert!(bypass, "its power button bypasses");
        assert_eq!(fake.asked.borrow().last(), Some(&("Audio 1".into(), true)));
        fake.open.set(false);
        assert!(at(7.0, &mut bypass).closed);
    }

    #[test]
    fn a_window_of_the_stereo_out_moves_settings_without_lanes() {
        let mut p = Project::empty();
        p.master_inserts = vec![Insert::new(FxKind::Compressor)];
        let before = p.master_inserts[0];
        let edit = |param, value| Edit {
            param,
            value,
            ended: true,
        };
        let edits = [
            edit(0, -30.0),
            edit(1, 1000.0),
            edit(2, f32::NAN),
            edit(30, 1.0),
        ];
        apply_effect(&mut p, MASTER_STRIP, 0, before, before, &edits);
        let after = p.master_inserts[0];
        assert_eq!(after.params[0], -30.0);
        assert_eq!(after.params[1], FxKind::Compressor.params()[1].max);
        assert_eq!(after.params[2], before.params[2]);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
