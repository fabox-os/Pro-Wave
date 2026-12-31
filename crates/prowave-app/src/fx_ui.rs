//! The window of an effect in a channel strip's Audio FX slot (Logic: the plug-in window).
//!
//! Each window has the same chrome: the effect's name, a family chip (EQ, Dynamics, Space,
//! Time, Drive, Filter), Bypass and Reset, one bespoke visualization, and a rack of knobs.
//! Every control is automatable: moving one while the project plays writes it, and it moves by
//! itself when its lane is played.
use crate::automation;
use crate::i18n::{tr, trf};
use crate::mixer::Meters;
use crate::model::{AutoTarget, Insert, Project, Track};
use crate::plugin_ui_prefs::PluginUiMode;
use crate::UiState;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, Ui,
};
use prowave_engine::{FxKind, ParamInfo};

/// Sample rate the curve of the EQs is drawn for.
const CURVE_RATE: f32 = 48_000.0;

// The window palette: a warm charcoal rack, one signal accent per effect family.
const WIN_BG: Color32 = Color32::from_rgb(0x1a, 0x1b, 0x1e);
const HEAD_BG: Color32 = Color32::from_rgb(0x23, 0x25, 0x2a);
const INSET: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
const LINE: Color32 = Color32::from_rgb(0x30, 0x33, 0x3a);
const TXT: Color32 = Color32::from_rgb(0xe8, 0xe6, 0xe1);
const DIM: Color32 = Color32::from_rgb(0x96, 0x9d, 0xa8);
const FAINT: Color32 = Color32::from_rgb(0x5f, 0x66, 0x70);

const EQ_BLUE: Color32 = Color32::from_rgb(0x6f, 0xb2, 0xff);
const DYN_AMBER: Color32 = Color32::from_rgb(0xe8, 0xb4, 0x5a);
const SPACE_VIOLET: Color32 = Color32::from_rgb(0xa9, 0x8b, 0xf5);
const TIME_BLUE: Color32 = Color32::from_rgb(0x8f, 0x9c, 0xff);
const DRIVE_RUST: Color32 = Color32::from_rgb(0xe0, 0x7a, 0x5f);
const PITCH_GREEN: Color32 = Color32::from_rgb(0x7c, 0xd9, 0x7a);
const FILTER_TEAL: Color32 = Color32::from_rgb(0x5f, 0xd1, 0xc5);

/// A slider the user moved: parameter number, new value, and whether the gesture ended.
pub(crate) struct Edit {
    pub(crate) param: usize,
    pub(crate) value: f32,
    pub(crate) ended: bool,
}

/// The family an effect belongs to; it chooses the accent and the copy in the header.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Eq,
    Dynamics,
    Space,
    Time,
    Drive,
    Filter,
    Pitch,
}

fn family(kind: FxKind) -> (Family, &'static str, Color32) {
    match kind {
        // A plug-in has its own window (a LADSPA one `plugin_rack`, a hosted one `plugin_window`).
        FxKind::Plugin => (Family::Filter, "Plug-in", FILTER_TEAL),
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq | FxKind::KestrelEq => {
            (Family::Eq, "EQ", EQ_BLUE)
        }
        FxKind::Compressor
        | FxKind::MultiComp
        | FxKind::Gate
        | FxKind::Limiter
        | FxKind::FetComp
        | FxKind::Transient
        | FxKind::VortexPulse
        | FxKind::Expander
        | FxKind::DeEsser => (Family::Dynamics, "Dynamics", DYN_AMBER),
        FxKind::Reverb => (Family::Space, "Space", SPACE_VIOLET),
        FxKind::Delay
        | FxKind::Chorus
        | FxKind::Phaser
        | FxKind::AutoPan
        | FxKind::Tremolo
        | FxKind::SampleDelay => (Family::Time, "Time", TIME_BLUE),
        FxKind::Overdrive | FxKind::Amp | FxKind::Decimator | FxKind::LoFi | FxKind::SoftClip => {
            (Family::Drive, "Drive", DRIVE_RUST)
        }
        FxKind::Filter => (Family::Filter, "Filter", FILTER_TEAL),
        FxKind::Gain => (Family::Filter, "Utility", FILTER_TEAL),
        FxKind::StereoSpread => (Family::Filter, "Imaging", EQ_BLUE),
        FxKind::Plumbline | FxKind::FreqShift => (Family::Pitch, "Pitch", PITCH_GREEN),
    }
}

fn window_width(kind: FxKind) -> f32 {
    match kind {
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq | FxKind::KestrelEq => 632.0,
        _ => 560.0,
    }
}

/// Draws the effect window for the insert the Mixer opened, if any.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState, meters: &Meters) {
    let Some((ti, slot)) = s.mixer.fx_window else {
        forget_editor(&mut s.mixer, None);
        return;
    };
    // The Stereo Out strip has effects but no automation lanes: a stand-in track with none.
    let master = ti == crate::mixer::MASTER_STRIP;
    let found = if master {
        p.master_inserts.get(slot)
    } else {
        p.tracks.get(ti).and_then(|t| t.inserts.get(slot))
    };
    let Some(insert) = found.copied() else {
        s.mixer.fx_window = None;
        forget_editor(&mut s.mixer, None);
        return;
    };
    // One plug-in window at a time, as in Logic with its Link button on: another slot's
    // window takes the place of the one that was open.
    let keep = (insert.hosted != 0
        && !s.mixer.shows_controls()
        && !crate::hosted_plugins::blocked(insert.hosted))
    .then_some(insert.hosted);
    forget_editor(&mut s.mixer, keep);
    if insert.hosted != 0 {
        plugin_window(ctx, p, s, ti, slot, insert);
        return;
    }
    if insert.kind == FxKind::Plugin {
        let owner = if master {
            tr("Stereo Out")
        } else {
            &p.tracks[ti].name
        };
        let track = (!master).then(|| &p.tracks[ti]);
        let (edited, edits, open) = crate::bundled_fx_ui::ladspa_window(
            ctx,
            insert,
            track,
            slot,
            p.position_beats,
            owner,
            &mut s.mixer.plugin_search,
        );
        finish(p, s, ti, slot, insert, edited, edits, open);
        return;
    }
    let stand_in;
    let track: &Track = if master {
        stand_in = Project::empty().tracks[0].clone();
        &stand_in
    } else {
        &p.tracks[ti]
    };
    let (reduction, input_level) = if master {
        (meters.master_reduction, meters.master_fx_input)
    } else {
        (
            meters.reduction.get(ti).copied().unwrap_or(0.0),
            meters.fx_input.get(ti).copied().unwrap_or(0.0),
        )
    };
    if insert.kind == FxKind::ChannelEq {
        let owner = if master {
            tr("Stereo Out")
        } else {
            &track.name
        };
        let (edited, edits, open) =
            crate::channel_eq_ui::window(ctx, &insert, track, slot, p.position_beats, owner);
        finish(p, s, ti, slot, insert, edited, edits, open);
        return;
    }
    if insert.kind == FxKind::Reverb {
        #[allow(deprecated)]
        let id = egui::Id::new(("space_designer", ti, slot));
        let (edited, edits, open) = crate::space_designer_ui::window(
            ctx,
            &insert,
            track,
            slot,
            p.position_beats,
            id,
            input_level,
        );
        finish(p, s, ti, slot, insert, edited, edits, open);
        return;
    }
    if insert.kind == FxKind::FetComp {
        // Hornet Compressor has its own faceplate.
        let name = if master {
            tr("Stereo Out").to_string()
        } else {
            p.tracks[ti].name.clone()
        };
        #[allow(deprecated)]
        let id = egui::Id::new(("hornet_window", ti, slot));
        let out = crate::hornet_ui::window(
            ctx,
            &insert,
            track,
            slot,
            p.position_beats,
            id,
            &name,
            reduction,
        );
        finish(p, s, ti, slot, insert, out.edited, out.edits, out.open);
        return;
    }
    if insert.kind == FxKind::VortexPulse {
        // Vortex Pulse is a pedal: its window is the pedal's face.
        #[allow(deprecated)]
        let id = egui::Id::new(("vortex_window", ti, slot));
        let out =
            crate::vortex_ui::window(ctx, &insert, track, slot, p.position_beats, id, reduction);
        finish(p, s, ti, slot, insert, out.edited, out.edits, out.open);
        return;
    }
    if insert.kind == FxKind::Plumbline {
        // Plumbline has its own face.
        #[allow(deprecated)]
        let id = egui::Id::new(("plumbline_window", ti, slot));
        let live = crate::plumbline_ui::Live {
            pitch: meters
                .pitch
                .get(ti)
                .copied()
                .filter(|_| !master)
                .unwrap_or([f32::NAN; 3]),
        };
        let out =
            crate::plumbline_ui::window(ctx, &insert, track, slot, p.position_beats, id, &live);
        finish(p, s, ti, slot, insert, out.edited, out.edits, out.open);
        return;
    }
    if insert.kind == FxKind::Chorus {
        // The Chorus has its own face.
        #[allow(deprecated)]
        let id = egui::Id::new(("chorus_window", ti, slot));
        let title = if master {
            format!("{} · {}", tr("Stereo Out"), insert.label())
        } else {
            format!("{} · {}", p.tracks[ti].name, insert.label())
        };
        let out = crate::chorus_ui::window(
            ctx,
            &insert,
            track,
            slot,
            p.position_beats,
            id,
            &title,
            &insert.label(),
        );
        finish(p, s, ti, slot, insert, out.edited, out.edits, out.open);
        return;
    }
    if matches!(
        insert.kind,
        FxKind::Compressor | FxKind::MultiComp | FxKind::Gate
    ) {
        let draw = match insert.kind {
            FxKind::MultiComp => crate::multicomp_ui::window,
            FxKind::Gate => crate::noise_gate_ui::window,
            _ => crate::compressor_ui::window,
        };
        let owner = if master {
            tr("Stereo Out").to_string()
        } else {
            track.name.clone()
        };
        let (edited, edits, open) = draw(
            ctx,
            &insert,
            track,
            slot,
            p.position_beats,
            &owner,
            reduction,
        );
        finish(p, s, ti, slot, insert, edited, edits, open);
        return;
    }
    // The effects with a painted window of their own.
    if matches!(
        insert.kind,
        FxKind::Amp
            | FxKind::Delay
            | FxKind::Overdrive
            | FxKind::Decimator
            | FxKind::LoFi
            | FxKind::SoftClip
    ) {
        let owner = if master {
            tr("Stereo Out").to_string()
        } else {
            p.tracks[ti].name.clone()
        };
        let beat = p.position_beats;
        let draw = match insert.kind {
            FxKind::Amp => crate::amp_designer_ui::window,
            FxKind::Overdrive => crate::overdrive_ui::window,
            FxKind::Decimator => crate::mosaic_ui::window,
            FxKind::LoFi => crate::dustbowl_ui::window,
            FxKind::SoftClip => crate::breakwater_ui::window,
            _ => crate::tape_delay_ui::window,
        };
        let (edited, edits, open) = draw(ctx, &insert, track, slot, beat, &owner);
        finish(p, s, ti, slot, insert, edited, edits, open);
        return;
    }
    let owner = if master {
        tr("Stereo Out")
    } else {
        &track.name
    };
    if let Some((edited, edits, open)) = crate::hardware_fx_ui::window(
        ctx,
        &insert,
        track,
        slot,
        p.position_beats,
        owner,
        reduction,
    ) {
        finish(p, s, ti, slot, insert, edited, edits, open);
        return;
    }
    let mut open = true;
    let title = if master {
        format!("{} · {}", tr("Stereo Out"), insert.label())
    } else {
        format!("{} · {}", p.tracks[ti].name, insert.label())
    };
    let beat = p.position_beats;
    let mut edited = insert;
    let mut edits: Vec<Edit> = Vec::new();
    let (_, family_name, family_accent) = family(edited.kind);
    let accent = faceplate_accent(edited.kind).unwrap_or(family_accent);
    let frame = egui::Frame::NONE
        .fill(WIN_BG)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::ZERO);
    egui::Window::new(title)
        .id(egui::Id::unique("fx_window"))
        .open(&mut open)
        .resizable(false)
        .frame(frame)
        .show(ctx, |ui| {
            header(ui, &mut edited, &mut edits, family_name, accent);
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(window_width(edited.kind));
                    if edited.kind != FxKind::Plugin {
                        faceplate(ui, &edited, accent);
                    }
                    // Render the same automated values that the parameter knobs show.
                    let mut shown = edited;
                    for (k, info) in shown.kind.params().iter().enumerate() {
                        let target = AutoTarget::Fx {
                            slot: slot as u8,
                            param: k as u8,
                        };
                        if let Some(value) = track.auto.played(target, beat) {
                            shown.params[k] = info.from_norm(value);
                        }
                    }
                    visual(ui, &shown, reduction, beat, accent);
                    ui.add_space(10.0);
                    if edited.kind == FxKind::Plugin {
                        plugin_rack(ui, &edited, track, slot, beat, accent, &mut edits);
                    } else {
                        egui::Frame::NONE
                            .fill(INSET)
                            .stroke(Stroke::new(1.0, accent.gamma_multiply(0.28)))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                knob_rack(ui, &mut edited, track, slot, beat, accent, &mut edits);
                            });
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Drag a knob to adjust · double-click to reset")
                            .size(9.5)
                            .color(FAINT),
                    );
                });
        });
    finish(p, s, ti, slot, insert, edited, edits, open);
}

/// Logic's blue of a plug-in that is on (its power button, its slot in the Mixer).
const POWER_BLUE: Color32 = Color32::from_rgb(0x36, 0x6f, 0xd2);

/// The power button at the left of a plug-in window's header (Logic: Bypass): blue while the
/// plug-in is on, grey while it is bypassed. Returns whether it was clicked.
fn power_button(ui: &mut Ui, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
    let painter = ui.painter();
    let fill = if on {
        POWER_BLUE
    } else {
        Color32::from_gray(0x2f)
    };
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    let ink = if on { Color32::WHITE } else { DIM };
    let c = rect.center();
    painter.circle_stroke(c + vec2(0.0, 1.0), 4.5, Stroke::new(1.4, ink));
    // The gap at the top of the ring, and the bar through it.
    painter.rect_filled(
        egui::Rect::from_center_size(c - vec2(0.0, 3.5), vec2(4.0, 4.0)),
        0.0,
        fill,
    );
    painter.line_segment(
        [c - vec2(0.0, 5.5), c - vec2(0.0, 0.5)],
        Stroke::new(1.4, ink),
    );
    response.on_hover_text(tr("Bypass")).clicked()
}

/// A hosted plug-in's own window, as this side follows it: the window belongs to the plug-in's
/// process.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EditorWindow {
    /// The plug-in's number in `crate::plugins`.
    plugin: u32,
    /// When it was asked for (egui's clock), and whether it has been seen on screen since.
    asked: f64,
    seen: bool,
}

/// How long a plug-in has to put its own window on screen before its Controls are shown
/// instead.
const EDITOR_GRACE: f64 = 2.0;

/// Which of Logic's two hosted plug-in views to draw: its own window or the parameter sliders.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PluginView {
    Sliders,
    Editor,
}

/// The view for one frame: sliders when there is no usable editor, otherwise a one-off choice
/// from the insert's menu, otherwise the saved preference (sliders by default).
pub(crate) fn plugin_view(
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

/// Closes the plug-in window that is not the one the Mixer has open any more.
pub(crate) fn forget_editor(view: &mut crate::mixer::MixerView, keep: Option<u32>) {
    if let Some(editor) = view.plugin_editor {
        if keep != Some(editor.plugin) {
            if let Some(instance) = crate::hosted_plugins::instance(editor.plugin) {
                instance.close_editor();
            }
            view.plugin_editor = None;
        }
    }
}

/// A hosted plug-in (CLAP, VST3, Audio Unit) the Mixer opened. As in Logic it has two views:
/// **Editor**, the plug-in's own window (shown by the plug-in's process, see
/// `prowave-plugin-host`), and **Controls**, drawn here: the header with the power button,
/// then every parameter as a row with its name, a slider, and the value in the plug-in's own
/// wording. Double-click a slider for its default. Controls is also what shows for a plug-in
/// without a window of its own, and for one that stopped working, with Reload.
fn plugin_window(
    ctx: &egui::Context,
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    slot: usize,
    insert: Insert,
) {
    let master = ti == crate::mixer::MASTER_STRIP;
    let owner = if master {
        tr("Stereo Out").to_string()
    } else {
        p.tracks[ti].name.clone()
    };
    let instance = crate::hosted_plugins::instance(insert.hosted);
    let info = crate::hosted_plugins::info(insert.hosted);
    let crashed = crate::hosted_plugins::crashed(insert.hosted);
    let has_editor = !crashed && instance.as_ref().is_some_and(|i| i.has_editor());
    let view = plugin_view(
        has_editor,
        crashed,
        s.mixer.preferred_plugin_ui,
        s.mixer.plugin_view_override,
    );
    if view == PluginView::Sliders {
        // Controls (or a plug-in without a usable view) must not leave its window behind.
        forget_editor(&mut s.mixer, None);
    }
    let mut open = true;
    let mut bypass = insert.bypass;
    let mut reload = false;
    let now = ctx.input(|i| i.time);

    // Integrated Guitarix/NAM units have our painted editor. External plug-ins retain their
    // own native Editor and original Controls fallback, including process-crash recovery.
    if let Some(info) = info
        .as_ref()
        .filter(|i| i.format == crate::hosted_plugins::Format::Bundled)
    {
        let error = crate::hosted_plugins::error(insert.hosted);
        let track = (!master).then(|| &p.tracks[ti]);
        let result = crate::bundled_fx_ui::window(
            ctx,
            info,
            insert.hosted,
            &owner,
            bypass,
            crashed,
            instance.as_ref(),
            error.as_deref(),
            &mut s.mixer.plugin_search,
            track,
            slot,
            p.position_beats,
        );
        if let Some(instance) = &instance {
            let (beat, playing) = (p.position_beats, p.playing);
            for e in result.edits {
                if master || e.param >= 256 {
                    instance.set_param(e.param, e.value);
                } else {
                    let target = AutoTarget::Fx {
                        slot: slot as u8,
                        param: e.param as u8,
                    };
                    automation::moved(&mut p.tracks[ti], target, e.value);
                    if e.ended {
                        automation::released(&mut p.tracks[ti], target, beat, playing);
                    }
                }
            }
        }
        apply_plugin_window(
            p,
            s,
            ti,
            slot,
            insert,
            result.bypass,
            result.open,
            result.reload,
        );
        return;
    }

    // The Editor view: the plug-in's own window, until it is closed there.
    let wants_editor = view == PluginView::Editor;
    if let (true, Some(instance)) = (wants_editor, &instance) {
        if instance.take_power_click() {
            bypass = !bypass;
            instance.open_editor(&owner, bypass);
        }
        let editor = s.mixer.plugin_editor.get_or_insert_with(|| {
            instance.open_editor(&owner, bypass);
            EditorWindow {
                plugin: insert.hosted,
                asked: now,
                seen: false,
            }
        });
        if instance.editor_open() {
            editor.seen = true;
        } else if editor.seen {
            // Closed in its own window: the plug-in is no longer open here either.
            open = false;
        }
        let waiting = !editor.seen && now - editor.asked < EDITOR_GRACE;
        if editor.seen || waiting {
            // The window is in another process: look again soon for its close or power button.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            apply_plugin_window(p, s, ti, slot, insert, bypass, open, false);
            return;
        }
    }

    if let Some(info) = &info {
        let error = crate::hosted_plugins::error(insert.hosted);
        let track = (!master).then(|| &p.tracks[ti]);
        let result = crate::bundled_fx_ui::window(
            ctx,
            info,
            insert.hosted,
            &owner,
            bypass,
            crashed,
            instance.as_ref(),
            error.as_deref(),
            &mut s.mixer.plugin_search,
            track,
            slot,
            p.position_beats,
        );
        if result.to_editor {
            s.mixer.plugin_view_override = Some(PluginUiMode::Editor);
            s.mixer.plugin_editor = None;
        }
        if let Some(instance) = &instance {
            let (beat, playing) = (p.position_beats, p.playing);
            for e in result.edits {
                if master || e.param >= 256 {
                    instance.set_param(e.param, e.value);
                } else {
                    let target = AutoTarget::Fx {
                        slot: slot as u8,
                        param: e.param as u8,
                    };
                    automation::moved(&mut p.tracks[ti], target, e.value);
                    if e.ended {
                        automation::released(&mut p.tracks[ti], target, beat, playing);
                    }
                }
            }
        }
        apply_plugin_window(
            p,
            s,
            ti,
            slot,
            insert,
            result.bypass,
            result.open,
            result.reload,
        );
        return;
    }

    let frame = egui::Frame::NONE
        .fill(WIN_BG)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::ZERO);
    let mut edits: Vec<Edit> = Vec::new();
    let mut to_editor = false;
    egui::Window::new(format!("{owner} · {}", insert.name()))
        .id(egui::Id::unique("plugin_window"))
        .open(&mut open)
        .resizable([false, true])
        .default_height(420.0)
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(520.0);
            egui::Frame::NONE
                .fill(HEAD_BG)
                .inner_margin(egui::Margin::symmetric(14, 7))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if power_button(ui, !bypass) {
                            bypass = !bypass;
                        }
                        ui.label(RichText::new(insert.name()).size(13.5).color(TXT));
                        if let Some(info) = &info {
                            let about = format!("{} · {}", info.vendor, info.format.name());
                            ui.label(RichText::new(about).size(9.5).color(DIM));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // Logic's View menu: Controls is this window, Editor the plug-in's.
                            if has_editor {
                                let label = RichText::new(tr("Editor")).size(10.5);
                                if ui.add(egui::Button::new(label)).clicked() {
                                    to_editor = true;
                                }
                            }
                            ui.label(RichText::new(tr("Controls")).size(10.5).color(DIM));
                        });
                    });
                });
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, LINE);
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    if crashed {
                        ui.label(
                            RichText::new(tr(
                                "The plug-in stopped working. The sound passes through its slot.",
                            ))
                            .color(TXT),
                        );
                        ui.add_space(6.0);
                        reload = ui.button(tr("Reload")).clicked();
                        return;
                    }
                    let Some(instance) = &instance else {
                        // Loaded by the engine's next sync, or not at all: say which.
                        let text = crate::hosted_plugins::error(insert.hosted)
                            .unwrap_or_else(|| tr("Loading…").to_string());
                        ui.label(RichText::new(text).color(DIM));
                        return;
                    };
                    let nam = info.as_ref().is_some_and(|i| {
                        i.format == crate::hosted_plugins::Format::Bundled
                            && i.id == prowave_plugin_host::NAM_ID
                    });
                    if nam {
                        nam_row(ui, insert.hosted);
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut s.mixer.plugin_search)
                            .hint_text(tr("Search"))
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(6.0);
                    let track = (!master).then(|| &p.tracks[ti]);
                    let search = s.mixer.plugin_search.clone();
                    let beat = p.position_beats;
                    plugin_controls(ui, instance, &search, track, slot, beat, &mut edits);
                });
        });
    if to_editor {
        s.mixer.plugin_view_override = Some(PluginUiMode::Editor);
        s.mixer.plugin_editor = None;
    }
    // A slider move goes through the strip's automation, as a built-in effect's knob does: it
    // sets the plug-in, and in Touch, Latch and Write it is written to the lane.
    if !master {
        let (beat, playing) = (p.position_beats, p.playing);
        for e in &edits {
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: e.param as u8,
            };
            automation::moved(&mut p.tracks[ti], target, e.value);
            if e.ended {
                automation::released(&mut p.tracks[ti], target, beat, playing);
            }
        }
    }
    apply_plugin_window(p, s, ti, slot, insert, bypass, open, reload);
}

/// What a frame of a hosted plug-in's window changed in the project: Bypass, the window
/// closing, and Reload, which puts a fresh copy of a plug-in that stopped working in its slot.
#[allow(clippy::too_many_arguments)]
fn apply_plugin_window(
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    slot: usize,
    insert: Insert,
    bypass: bool,
    open: bool,
    reload: bool,
) {
    let inserts = if ti == crate::mixer::MASTER_STRIP {
        Some(&mut p.master_inserts)
    } else {
        p.tracks.get_mut(ti).map(|t| &mut t.inserts)
    };
    if let Some(found) = inserts.and_then(|list| list.get_mut(slot)) {
        found.bypass = bypass;
        if reload {
            if let Some(fresh) = crate::hosted_plugins::again(insert.hosted) {
                found.hosted = fresh;
            }
        }
    }
    if !open {
        s.mixer.fx_window = None;
        forget_editor(&mut s.mixer, None);
    }
}

/// The NAM player's model: a button to load one, and the file that is loaded.
pub(crate) fn nam_row(ui: &mut Ui, plugin: u32) {
    let failed = egui::Id::unique(("nam model failed", plugin));
    ui.horizontal(|ui| {
        if ui.button(tr("Load Model…")).clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(tr("NAM model"), &["nam"])
                .pick_file()
            {
                let ok = crate::hosted_plugins::load_nam_model(plugin, &path);
                ui.data_mut(|d| d.insert_temp(failed, !ok));
            }
        }
        let name = match crate::hosted_plugins::nam_model(plugin) {
            Some(path) => path
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            None => tr("No model loaded").to_string(),
        };
        ui.add(egui::Label::new(RichText::new(name).color(TXT)).truncate());
    });
    if ui.data(|d| d.get_temp::<bool>(failed)) == Some(true) {
        ui.label(RichText::new(tr("The model cannot be read.")).color(FAINT));
    }
    ui.add_space(6.0);
}

/// The rows of Logic's Controls view for the parameters whose name has `search` in it: the
/// name, right-aligned as Logic sets it, a slider, and the value in a dark field. A parameter
/// the strip is playing a lane for shows the lane's value and cannot be moved (as a built-in
/// effect's knob); moves of the others are added to `edits`, or go straight to the plug-in when
/// they cannot be automated (the Stereo Out strip, a parameter past the 256th).
fn plugin_controls(
    ui: &mut Ui,
    instance: &crate::hosted_plugins::Instance,
    search: &str,
    track: Option<&Track>,
    slot: usize,
    beat: f64,
    edits: &mut Vec<Edit>,
) {
    const NAME_W: f32 = 170.0;
    const VALUE_W: f32 = 104.0;
    let query = search.trim().to_lowercase();
    let rows: Vec<usize> = instance
        .params()
        .iter()
        .enumerate()
        .filter(|(_, param)| query.is_empty() || param.name.to_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect();
    if rows.is_empty() {
        ui.label(RichText::new(tr("No plug-ins match")).color(FAINT));
        return;
    }
    let height = 20.0;
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        height,
        rows.len(),
        |ui, range| {
            for &index in &rows[range] {
                let param = &instance.params()[index];
                let lane = track.filter(|_| index < 256).map(|t| {
                    let target = AutoTarget::Fx {
                        slot: slot as u8,
                        param: index as u8,
                    };
                    (t, target)
                });
                let free = lane.is_none_or(|(t, target)| automation::editable(t, target));
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(NAME_W, height),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&param.name).size(11.0).color(TXT))
                                    .truncate(),
                            );
                        },
                    );
                    let mut value = match lane {
                        Some((t, target)) => automation::shown_value(t, target, beat),
                        None => instance.param(index),
                    };
                    ui.spacing_mut().slider_width =
                        (ui.available_width() - VALUE_W - 16.0).max(60.0);
                    let slider = ui.add_enabled(
                        free,
                        egui::Slider::new(&mut value, 0.0..=1.0).show_value(false),
                    );
                    let moved = if slider.double_clicked() {
                        Some(param.default)
                    } else if slider.changed() {
                        Some(value)
                    } else {
                        None
                    };
                    let ended = slider.drag_stopped() || slider.double_clicked();
                    match (moved, lane) {
                        (Some(value), None) => instance.set_param(index, value),
                        (moved, Some(_)) if moved.is_some() || ended => edits.push(Edit {
                            param: index,
                            value: moved.unwrap_or(value),
                            ended,
                        }),
                        _ => {}
                    }
                    egui::Frame::NONE
                        .fill(INSET)
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(egui::Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.set_width(VALUE_W - 12.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(instance.param_text(index))
                                        .size(10.5)
                                        .color(TXT),
                                )
                                .truncate(),
                            );
                        });
                });
            }
        },
    );
}

/// The title strip: the effect's family, Bypass and Reset.
fn header(
    ui: &mut Ui,
    edited: &mut Insert,
    _edits: &mut [Edit],
    family_name: &str,
    accent: Color32,
) {
    egui::Frame::NONE
        .fill(HEAD_BG)
        .inner_margin(egui::Margin::symmetric(14, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(family_name).size(9.5).color(accent));
                ui.label(RichText::new("·").size(10.0).color(FAINT));
                ui.label(RichText::new(edited.label()).size(13.5).color(TXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new(tr("Reset")).size(10.5))
                                .min_size(vec2(48.0, 20.0)),
                        )
                        .clicked()
                    {
                        edited.params = edited.kind.defaults();
                    }
                    let mut bypass = edited.bypass;
                    let response = ui.add(
                        egui::Button::new(
                            RichText::new(tr("Bypass")).size(10.5).color(if bypass {
                                Color32::BLACK
                            } else {
                                DIM
                            }),
                        )
                        .fill(if bypass {
                            accent
                        } else {
                            Color32::from_gray(0x2f)
                        })
                        .min_size(vec2(52.0, 20.0)),
                    );
                    if response.clicked() {
                        bypass = !bypass;
                        edited.bypass = bypass;
                    }
                });
            });
        });
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, LINE);
}

/// Each built-in rack editor has its own faceplate identity, independent of the DSP.
fn faceplate_accent(kind: FxKind) -> Option<Color32> {
    let rgb = match kind {
        FxKind::ChannelEq => (92, 207, 240),
        FxKind::MultiEq => (99, 175, 255),
        FxKind::PultEq => (237, 181, 108),
        FxKind::KestrelEq => (120, 213, 171),
        FxKind::Limiter => (255, 170, 123),
        FxKind::FetComp => (244, 202, 76),
        FxKind::VortexPulse => (210, 165, 255),
        FxKind::Chorus => (126, 201, 255),
        FxKind::Phaser => (187, 155, 255),
        FxKind::Filter => (118, 230, 201),
        FxKind::AutoPan => (81, 219, 190),
        FxKind::FreqShift => (245, 127, 185),
        FxKind::Transient => (242, 154, 97),
        FxKind::Plumbline => (145, 226, 139),
        _ => return None,
    };
    Some(Color32::from_rgb(rgb.0, rgb.1, rgb.2))
}

fn faceplate(ui: &mut Ui, insert: &Insert, accent: Color32) {
    let caption = match insert.kind {
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq | FxKind::KestrelEq => {
            "Frequency response"
        }
        FxKind::Limiter | FxKind::FetComp => "Input / output transfer",
        FxKind::VortexPulse | FxKind::Transient => "Dynamics shaping",
        FxKind::Chorus => "Stereo modulation",
        FxKind::Phaser => "Swept notches",
        FxKind::Filter => "Filter response",
        FxKind::AutoPan => "Stereo motion · one cycle",
        FxKind::FreqShift => "Frequency offset",
        FxKind::Plumbline => "Pitch correction settings",
        _ => return,
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(caption).size(12.0).strong().color(accent));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (label, color) = if insert.bypass {
                (tr("Bypass"), DIM)
            } else {
                (tr("On"), accent)
            };
            ui.label(RichText::new(label).monospace().size(10.0).color(color));
        });
    });
    ui.add_space(5.0);
}

/// The bespoke visualization of each effect.
fn visual(ui: &mut Ui, insert: &Insert, reduction: f32, beat: f64, accent: Color32) {
    let params = insert.kind.clamp_params(insert.params);
    match insert.kind {
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq | FxKind::KestrelEq => {
            eq_curve(ui, insert.kind, &params, accent)
        }
        FxKind::Limiter => limiter_curve(ui, &params, reduction, accent),
        FxKind::FetComp => hornet_curve(ui, &params, accent),
        FxKind::AutoPan => pan_curve(ui, &params, accent),
        FxKind::VortexPulse => setting_bars(ui, insert.kind, &params, &[0, 1, 2, 3], accent),
        FxKind::FreqShift => setting_bars(ui, insert.kind, &params, &[0, 1, 2, 3], accent),
        FxKind::Transient => setting_bars(ui, insert.kind, &params, &[0, 1, 2, 3], accent),
        FxKind::Plumbline => pitch_settings(ui, &params, accent),
        FxKind::Chorus => chorus_panel(ui, &params, accent),
        FxKind::Phaser => phaser_panel(ui, &params, beat, accent),
        FxKind::Filter => filter_panel(ui, &params, accent),
        FxKind::Amp
        | FxKind::Delay
        | FxKind::Overdrive
        | FxKind::Reverb
        | FxKind::Plugin
        | FxKind::Decimator
        | FxKind::LoFi
        | FxKind::SoftClip
        | FxKind::Compressor
        | FxKind::MultiComp
        | FxKind::Gate
        | FxKind::Gain
        | FxKind::Tremolo
        | FxKind::SampleDelay
        | FxKind::StereoSpread
        | FxKind::Expander
        | FxKind::DeEsser => {}
    }
}

/// The knob rack: every parameter as a knob, in rows that fit the window.
fn knob_rack(
    ui: &mut Ui,
    insert: &mut Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    accent: Color32,
    edits: &mut Vec<Edit>,
) {
    let cells = insert.kind.params().len();
    ui.horizontal_wrapped(|ui| {
        for k in 0..cells {
            let info = &insert.kind.params()[k];
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: k as u8,
            };
            let played = track.auto.played(target, beat);
            let value = played
                .map(|n| info.from_norm(n))
                .unwrap_or(insert.params[k]);
            let locked = !automation::editable(track, target);
            let automated = !track.auto.lane(target).is_empty();
            let change = param_knob(
                ui,
                info,
                value,
                locked,
                automated,
                accent,
                insert.kind,
                None,
            );
            if let Some((value, ended)) = change {
                edits.push(Edit {
                    param: k,
                    value,
                    ended,
                });
            }
        }
    });
}

/// The names of a plug-in's controls as `&'static str`, for [`ParamInfo`]: each distinct name is
/// kept once for the life of the program (a plug-in has a few dozen at most).
fn static_name(name: &str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut map = NAMES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(known) = map.get(name) {
        return known;
    }
    let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
    map.insert(name.to_string(), leaked);
    leaked
}

/// The knobs of a LADSPA effect: one for each control input, in the plug-in's own name and
/// range (a toggle shows On or Off, a whole-number control steps). The settings are kept as
/// positions from 0 to 1, so automation lanes work like those of the built-in effects.
fn plugin_rack(
    ui: &mut Ui,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    accent: Color32,
    edits: &mut Vec<Edit>,
) {
    let Some(id) = insert.plugin else {
        return;
    };
    let Some(info) = crate::plugins::info(id) else {
        ui.label(tr(
            "This plug-in is not on this computer; the sound passes through.",
        ));
        return;
    };
    if info.controls.is_empty() {
        ui.label(tr("This plug-in has no settings."));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (k, c) in info.controls.iter().enumerate() {
            let target = AutoTarget::Fx {
                slot: slot as u8,
                param: k as u8,
            };
            let played = track.auto.played(target, beat);
            let norm = played.unwrap_or(insert.params[k]);
            let value = c.at_norm(norm);
            let locked = !automation::editable(track, target);
            let automated = !track.auto.lane(target).is_empty();
            let (lo, hi) = c.range();
            let knob = ParamInfo {
                name: static_name(&c.name),
                min: lo,
                max: hi,
                default: c.clamp(c.default),
                unit: "",
                log: c.log && lo > 0.0,
            };
            let text = |v: f32| c.text(c.clamp(v));
            let change = param_knob(
                ui,
                &knob,
                value,
                locked,
                automated,
                accent,
                FxKind::Plugin,
                Some(&text),
            );
            if let Some((v, ended)) = change {
                edits.push(Edit {
                    param: k,
                    value: c.to_norm(v),
                    ended,
                });
            }
        }
    });
}

/// One knob cell: label, knob, value. Returns a change when the user moves it.
#[allow(clippy::too_many_arguments)]
fn param_knob(
    ui: &mut Ui,
    info: &ParamInfo,
    value: f32,
    locked: bool,
    automated: bool,
    accent: Color32,
    kind: FxKind,
    text: Option<&dyn Fn(f32) -> String>,
) -> Option<(f32, bool)> {
    let mut change = None;
    ui.allocate_ui_with_layout(vec2(94.0, 74.0), Layout::top_down(Align::Center), |ui| {
        ui.add_space(1.0);
        let label =
            ui.label(
                RichText::new(info.name)
                    .size(9.5)
                    .color(if locked { FAINT } else { DIM }),
            );
        if automated {
            label.on_hover_text(tr("Automated"));
        }
        let (rect, response) = ui.allocate_exact_size(vec2(44.0, 38.0), Sense::click_and_drag());
        let norm = info.to_norm(value);
        let painter = ui.painter_at(rect);
        let c = rect.center();
        // The value arc behind the knob.
        arc(
            &painter,
            c,
            17.0,
            -225f32.to_radians(),
            (-225.0 + 270.0 * norm).to_radians(),
            accent.gamma_multiply(0.75),
            2.2,
        );
        crate::widgets::draw_knob(&painter, c, 13.0, norm * 2.0 - 1.0);
        if automated {
            painter.circle_filled(pos2(rect.left() + 2.0, rect.top() + 3.0), 2.2, accent);
        }
        if !locked {
            if response.dragged() {
                let n = (norm - response.drag_delta().y * 0.006).clamp(0.0, 1.0);
                change = Some((info.from_norm(n), false));
            } else if response.drag_stopped() {
                change = Some((value, true));
            } else if response.double_clicked() {
                change = Some((info.default, true));
            }
        }
        let v = change.map_or(value, |(v, _)| v);
        ui.label(
            RichText::new(match text {
                Some(f) => f(v),
                None => param_text(kind, info, v),
            })
            .monospace()
            .size(9.5)
            .color(if locked { FAINT } else { TXT }),
        );
    });
    change
}

/// A parameter's value with the units the effect uses (and names for mode switches).
pub(crate) fn param_text(kind: FxKind, info: &ParamInfo, v: f32) -> String {
    if kind == FxKind::Gain && matches!(info.name, "Mono" | "Invert L" | "Invert R" | "Swap L/R")
        || kind == FxKind::DeEsser && info.name == "Listen"
    {
        return tr(if v >= 0.5 { "On" } else { "Off" }).to_string();
    }
    if kind == FxKind::Tremolo && info.name == "Shape" {
        return tr(prowave_engine::tideswing::SHAPES[v.round().clamp(0.0, 2.0) as usize])
            .to_string();
    }
    if kind == FxKind::SampleDelay {
        return format!("{:.0} samples", v);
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
    if matches!(info.name, "Amp" | "Cabinet") {
        return format!("{:.0}", v + 1.0);
    }
    if info.name == "Reverse" {
        return if v >= 0.5 { "On".into() } else { "Off".into() };
    }
    knob_text(info, v)
}

/// Pult EQ's selectors by name (the knob stops at whole positions): the mode, and the frequency
/// of each selector; its dials run 0 to 10 like the hardware's.
fn pult_text(name: &str, v: f32) -> Option<String> {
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
fn kestrel_text(name: &str, v: f32) -> Option<String> {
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

/// Draws an arc between two angles (radians, screen space) around `c`.
fn arc(g: &egui::Painter, c: Pos2, r: f32, from: f32, to: f32, color: Color32, width: f32) {
    let n = 28;
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let a = from + (to - from) * i as f32 / n as f32;
        pts.push(c + vec2(a.cos(), a.sin()) * r);
    }
    g.add(Shape::line(pts, Stroke::new(width, color)));
}

/// A panel with the window's inset background and a hairline border.
fn inset(ui: &mut Ui, height: f32, add: impl FnOnce(&egui::Painter, Rect)) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, CornerRadius::same(5), INSET);
    g.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    add(&g, rect.shrink(1.0));
}

fn graph_grid(g: &egui::Painter, rect: Rect, xs: &[f32], ys: &[f32], color: Color32) {
    for x in xs {
        let x = rect.left() + rect.width() * x;
        g.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, color),
        );
    }
    for y in ys {
        let y = rect.top() + rect.height() * y;
        g.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, color),
        );
    }
}

/// Puts an edited effect and the setting moves of its window into the project (and the
/// automation), and closes the window when it was closed.
#[allow(clippy::too_many_arguments)]
fn finish(
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    slot: usize,
    insert: Insert,
    mut edited: Insert,
    edits: Vec<Edit>,
    open: bool,
) {
    let beat = p.position_beats;
    if edited != insert {
        edited.params = edited.kind.clamp_params(edited.params);
        if ti == crate::mixer::MASTER_STRIP {
            if let Some(i) = p.master_inserts.get_mut(slot) {
                *i = edited;
            }
        } else {
            p.tracks[ti].inserts[slot] = edited;
        }
    }
    if ti == crate::mixer::MASTER_STRIP {
        // No automation lanes on the Stereo Out strip: a knob moves the setting itself.
        if let Some(ins) = p.master_inserts.get_mut(slot) {
            for e in &edits {
                if let Some(info) = ins.kind.params().get(e.param) {
                    if e.value.is_finite() {
                        ins.params[e.param] = e.value.clamp(info.min, info.max);
                    }
                }
            }
        }
        if !open {
            s.mixer.fx_window = None;
        }
        return;
    }
    let playing = p.playing;
    for e in edits {
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: e.param as u8,
        };
        automation::moved(&mut p.tracks[ti], target, e.value);
        if e.ended {
            automation::released(&mut p.tracks[ti], target, beat, playing);
        }
    }
    if !open {
        s.mixer.fx_window = None;
    }
}

/// A setting under a knob, in its own units.
pub(crate) fn knob_text(info: &ParamInfo, v: f32) -> String {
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

/// The EQ's gain over 20 Hz to 20 kHz, ±18 dB, with a node for each band.
fn eq_curve(
    ui: &mut Ui,
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    accent: Color32,
) {
    inset(ui, 150.0, |g, rect| {
        let x_of = |hz: f32| rect.left() + (hz / 20.0).log10() / 3.0 * rect.width();
        let y_of = |db: f32| rect.center().y - db / 18.0 * rect.height() / 2.0;
        graph_grid(
            g,
            rect,
            &[
                x_of(50.0),
                x_of(100.0),
                x_of(200.0),
                x_of(500.0),
                x_of(1_000.0),
                x_of(2_000.0),
                x_of(5_000.0),
                x_of(10_000.0),
            ]
            .iter()
            .map(|x| (x - rect.left()) / rect.width())
            .collect::<Vec<_>>(),
            &[0.1667, 0.3333, 0.5, 0.6667, 0.8333],
            Color32::from_gray(0x25),
        );
        // The 0 dB line is brighter.
        g.line_segment(
            [pos2(rect.left(), y_of(0.0)), pos2(rect.right(), y_of(0.0))],
            Stroke::new(1.0, Color32::from_gray(0x44)),
        );
        let n = 180;
        let freqs: Vec<f32> = (0..=n)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / n as f32))
            .collect();
        let curve = prowave_engine::response_db(kind, *params, &freqs, CURVE_RATE);
        let pts: Vec<_> = freqs
            .iter()
            .zip(&curve)
            .map(|(f, db)| pos2(x_of(*f), y_of(db.clamp(-18.0, 18.0))))
            .collect();
        // A soft fill under the curve, then the line itself.
        if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
            let mut shape = pts.clone();
            shape.push(pos2(last.x, y_of(0.0)));
            shape.push(pos2(first.x, y_of(0.0)));
            g.add(Shape::convex_polygon(
                shape,
                accent.gamma_multiply(0.10),
                Stroke::NONE,
            ));
        }
        g.add(Shape::line(pts, Stroke::new(1.8, accent)));
        // Put nodes on the real response at the selected filter frequencies.
        let centers: Vec<f32> = match kind {
            FxKind::ChannelEq => vec![120.0, params[2], 8000.0],
            FxKind::MultiEq => vec![
                params[0], params[2], params[5], params[8], params[11], params[14],
            ],
            FxKind::KestrelEq => [
                prowave_engine::kestrel_eq::hpf_hz(params[4]),
                prowave_engine::kestrel_eq::low_freq_hz(params[5]),
                prowave_engine::kestrel_eq::mid_freq_hz(params[7]),
            ]
            .into_iter()
            .flatten()
            .collect(),
            _ => Vec::new(),
        };
        let gains = prowave_engine::response_db(kind, *params, &centers, CURVE_RATE);
        for (hz, db) in centers.into_iter().zip(gains) {
            let c = pos2(x_of(hz), y_of(db.clamp(-18.0, 18.0)));
            g.circle_filled(c, 4.5, accent);
            g.circle_stroke(c, 4.5, Stroke::new(1.2, Color32::from_black_alpha(180)));
        }
        g.text(
            pos2(rect.left() + 6.0, rect.top() + 8.0),
            Align2::LEFT_TOP,
            "20 Hz",
            FontId::monospace(9.0),
            FAINT,
        );
        g.text(
            pos2(rect.right() - 6.0, rect.top() + 8.0),
            Align2::RIGHT_TOP,
            "20 kHz",
            FontId::monospace(9.0),
            FAINT,
        );
        g.text(
            pos2(rect.right() - 6.0, rect.bottom() - 6.0),
            Align2::RIGHT_BOTTOM,
            "±18 dB",
            FontId::monospace(9.0),
            FAINT,
        );
    });
}

/// Hornet's actual steady-state transfer, before its dry/wet blend.
fn hornet_curve(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, 150.0, |g, rect| {
        let plot = rect.shrink2(vec2(16.0, 22.0));
        graph_grid(
            g,
            plot,
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            LINE,
        );
        let point = |input: f32, output: f32| {
            pos2(
                plot.left() + (input + 60.0) / 60.0 * plot.width(),
                plot.bottom() - (output.clamp(-60.0, 0.0) + 60.0) / 60.0 * plot.height(),
            )
        };
        g.line_segment(
            [plot.left_bottom(), plot.right_top()],
            Stroke::new(1.0, FAINT),
        );
        let points: Vec<_> = (0..=120)
            .map(|i| {
                let input = -60.0 + 0.5 * i as f32;
                point(input, prowave_engine::hornet::static_out_db(input, params))
            })
            .collect();
        g.add(Shape::line(points, Stroke::new(2.2, accent)));
        g.text(
            rect.left_top() + vec2(12.0, 6.0),
            Align2::LEFT_TOP,
            "Steady-state · wet path",
            FontId::monospace(9.0),
            DIM,
        );
        g.text(
            rect.right_bottom() - vec2(12.0, 6.0),
            Align2::RIGHT_BOTTOM,
            prowave_engine::hornet::ratio_name(params[4]),
            FontId::monospace(10.0),
            accent,
        );
    });
}

/// Tideswing's target pan position over a complete LFO cycle (not a live audio meter).
fn pan_curve(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, 150.0, |g, rect| {
        let plot = rect.shrink2(vec2(22.0, 22.0));
        graph_grid(
            g,
            plot,
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            &[0.0, 0.5, 1.0],
            LINE,
        );
        let points: Vec<_> = (0..=160)
            .map(|i| {
                let phase = i as f32 / 160.0;
                let s = (std::f32::consts::TAU * phase).sin();
                let wave = match params[2].round() as u8 {
                    1 => 2.0 / std::f32::consts::PI * s.asin(),
                    2 => (4.0 * s).tanh() / 4.0f32.tanh(),
                    _ => s,
                };
                let pan = ((params[3] + params[1] * wave) / 100.0).clamp(-1.0, 1.0);
                pos2(
                    plot.left() + phase * plot.width(),
                    plot.center().y + pan * plot.height() * 0.5,
                )
            })
            .collect();
        g.add(Shape::line(points, Stroke::new(2.2, accent)));
        g.text(
            rect.left_top() + vec2(8.0, 5.0),
            Align2::LEFT_TOP,
            "L",
            FontId::monospace(10.0),
            DIM,
        );
        g.text(
            rect.left_bottom() + vec2(8.0, -5.0),
            Align2::LEFT_BOTTOM,
            "R",
            FontId::monospace(10.0),
            DIM,
        );
        g.text(
            rect.right_bottom() - vec2(8.0, 5.0),
            Align2::RIGHT_BOTTOM,
            format!("{:.2} Hz", params[0]),
            FontId::monospace(10.0),
            accent,
        );
    });
}

/// A setting overview, not a fabricated live meter: each bar moves with the named knob.
fn setting_bars(
    ui: &mut Ui,
    kind: FxKind,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    indices: &[usize],
    accent: Color32,
) {
    inset(ui, 150.0, |g, rect| {
        let width = (rect.width() - 24.0) / indices.len() as f32;
        for (i, &k) in indices.iter().enumerate() {
            let info = &kind.params()[k];
            let x = rect.left() + 12.0 + width * i as f32;
            let bar = Rect::from_min_max(
                pos2(x + 8.0, rect.top() + 42.0),
                pos2(x + width - 8.0, rect.top() + 58.0),
            );
            g.rect_filled(bar, CornerRadius::same(5), LINE);
            let origin = if info.min < 0.0 && info.max > 0.0 {
                info.to_norm(0.0)
            } else {
                0.0
            };
            let n = info.to_norm(params[k]);
            let x_of = |v| bar.left() + v * bar.width();
            let fill = Rect::from_min_max(
                pos2(x_of(origin.min(n)), bar.top()),
                pos2(x_of(origin.max(n)), bar.bottom()),
            );
            g.rect_filled(fill, CornerRadius::same(5), accent.gamma_multiply(0.7));
            g.circle_filled(pos2(x_of(n), bar.center().y), 4.0, accent);
            let center = x + width * 0.5;
            g.text(
                pos2(center, rect.top() + 20.0),
                Align2::CENTER_CENTER,
                info.name,
                FontId::proportional(11.0),
                DIM,
            );
            g.text(
                pos2(center, rect.top() + 82.0),
                Align2::CENTER_CENTER,
                param_text(kind, info, params[k]),
                FontId::monospace(12.0),
                accent,
            );
            g.text(
                pos2(center, rect.top() + 111.0),
                Align2::CENTER_CENTER,
                format!("{:.0}–{:.0}", info.min, info.max),
                FontId::monospace(9.0),
                FAINT,
            );
        }
    });
}

/// Plumbline's configured tonal and timing targets, without pretending to have live pitch data.
fn pitch_settings(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, 150.0, |g, rect| {
        use prowave_engine::plumbline::mixer_value_text;
        let key = mixer_value_text(0, params[0]);
        let scale = mixer_value_text(1, params[1]);
        g.text(
            rect.center_top() + vec2(0.0, 32.0),
            Align2::CENTER_CENTER,
            format!("{key} · {scale}"),
            FontId::proportional(24.0),
            accent,
        );
        g.text(
            rect.center_top() + vec2(0.0, 65.0),
            Align2::CENTER_CENTER,
            format!(
                "Retune {}   ·   Humanize {}   ·   Amount {}",
                mixer_value_text(3, params[3]),
                mixer_value_text(4, params[4]),
                mixer_value_text(13, params[13])
            ),
            FontId::monospace(11.0),
            DIM,
        );
        let bar = Rect::from_center_size(
            rect.center_bottom() - vec2(0.0, 38.0),
            vec2(rect.width() * 0.72, 10.0),
        );
        g.rect_filled(bar, CornerRadius::same(5), LINE);
        let fill = Rect::from_min_max(
            bar.left_top(),
            pos2(bar.left() + bar.width() * params[13] / 100.0, bar.bottom()),
        );
        g.rect_filled(fill, CornerRadius::same(5), accent);
        g.text(
            bar.center_bottom() + vec2(0.0, 9.0),
            Align2::CENTER_TOP,
            "Correction amount",
            FontId::proportional(10.0),
            DIM,
        );
    });
}

/// Limiter: the static transfer curve plus live gain reduction.
fn limiter_curve(
    ui: &mut Ui,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    reduction: f32,
    accent: Color32,
) {
    inset(ui, 150.0, |g, rect| {
        let plot = Rect::from_min_max(
            pos2(rect.left() + 10.0, rect.top() + 12.0),
            pos2(rect.right() - 58.0, rect.bottom() - 12.0),
        );
        graph_grid(
            g,
            plot,
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            Color32::from_gray(0x25),
        );
        // The unity diagonal, faint.
        g.line_segment(
            [plot.left_bottom(), plot.right_top()],
            Stroke::new(1.0, Color32::from_gray(0x38)),
        );
        let span = 60.0;
        let db_x = |x: f32| plot.left() + ((x.clamp(-span, 0.0) + span) / span) * plot.width();
        let db_y = |y: f32| plot.bottom() - ((y.clamp(-span, 0.0) + span) / span) * plot.height();
        let curve: Vec<Pos2> = (0..=120)
            .map(|i| {
                let x = -span + span * i as f32 / 120.0;
                pos2(db_x(x), db_y((x + params[0]).min(params[1])))
            })
            .collect();
        g.add(Shape::line(curve, Stroke::new(2.0, accent)));
        // The ceiling that shapes the curve.
        let ceiling = params[1].clamp(-span, 0.0);
        let y = db_y(ceiling);
        g.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, accent.gamma_multiply(0.35)),
        );
        g.text(
            pos2(plot.right() - 2.0, y - 2.0),
            Align2::RIGHT_BOTTOM,
            format!("{ceiling:.1} dB"),
            FontId::monospace(8.0),
            accent,
        );
        // The live gain-reduction meter on the right.
        let meter = Rect::from_min_max(
            pos2(rect.right() - 34.0, plot.top()),
            pos2(rect.right() - 18.0, plot.bottom()),
        );
        g.rect_filled(meter, CornerRadius::same(2), Color32::from_gray(0x0c));
        let amount = reduction.clamp(0.0, 24.0) / 24.0;
        let fill = Rect::from_min_max(
            pos2(meter.left(), meter.top()),
            pos2(meter.right(), meter.top() + meter.height() * amount),
        );
        g.rect_filled(fill, CornerRadius::same(2), accent);
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 6.0),
            Align2::LEFT_BOTTOM,
            trf(
                "Gain Reduction: {} dB",
                &[&format!("{:.1}", reduction.clamp(0.0, 24.0))],
            ),
            FontId::monospace(8.5),
            accent,
        );
        g.text(
            pos2(plot.left(), plot.top() - 10.0),
            Align2::LEFT_BOTTOM,
            "IN",
            FontId::monospace(8.5),
            FAINT,
        );
        g.text(
            pos2(plot.right(), plot.top() - 10.0),
            Align2::RIGHT_BOTTOM,
            "OUT",
            FontId::monospace(8.5),
            FAINT,
        );
    });
}

/// Chorus: two slow LFOs, one per side.
fn chorus_panel(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, 150.0, |g, rect| {
        let rate = params[0].max(0.01);
        let depth = params[1].clamp(0.0, 8.0) / 8.0;
        let mid = rect.center().y;
        let amp = rect.height() * 0.3 * depth;
        for (offset, alpha) in [(0.0f32, 0.9f32), (std::f32::consts::PI, 0.55f32)] {
            let pts: Vec<Pos2> = (0..=140)
                .map(|i| {
                    let t = i as f32 / 140.0;
                    let a = t * rate * std::f32::consts::TAU + offset;
                    pos2(
                        rect.left() + 10.0 + t * (rect.width() - 20.0),
                        mid + a.sin() * amp,
                    )
                })
                .collect();
            g.add(Shape::line(
                pts,
                Stroke::new(1.6, accent.gamma_multiply(alpha)),
            ));
        }
        g.line_segment(
            [
                pos2(rect.left() + 10.0, mid),
                pos2(rect.right() - 10.0, mid),
            ],
            Stroke::new(1.0, Color32::from_gray(0x30)),
        );
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            format!("{:.2} Hz · depth {:.1} ms", rate, params[1]),
            FontId::monospace(8.5),
            DIM,
        );
    });
}

/// Phaser: the notches sweep with the LFO; `beat` drives the animation.
fn phaser_panel(
    ui: &mut Ui,
    params: &[f32; prowave_engine::MAX_FX_PARAMS],
    beat: f64,
    accent: Color32,
) {
    inset(ui, 150.0, |g, rect| {
        let rate = params[0].max(0.01);
        let depth = params[1].clamp(0.0, 1.0);
        let phase = ((beat * f64::from(rate)) as f32).fract() * std::f32::consts::TAU;
        let mid = rect.center().y;
        let pts: Vec<Pos2> = (0..=160)
            .map(|i| {
                let t = i as f32 / 160.0;
                let hz = 20.0 * 1000f32.powf(t);
                let mut gain = 0.0f32;
                for notch in 0..4 {
                    let center = 180.0 * 2.4f32.powi(notch) * (1.0 + 0.35 * depth * phase.sin());
                    let d = (hz / center.max(1.0)).ln().abs();
                    gain -= 14.0 * depth * (-(d * d) / 0.08).exp();
                }
                pos2(
                    rect.left() + 10.0 + t * (rect.width() - 20.0),
                    mid - gain / 28.0 * rect.height(),
                )
            })
            .collect();
        g.add(Shape::line(pts, Stroke::new(1.8, accent)));
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            format!("{:.2} Hz · feedback {:.0}%", rate, params[2] * 100.0),
            FontId::monospace(8.5),
            DIM,
        );
    });
}

/// Filter: the magnitude response of the selected mode, with a marker at the cutoff.
fn filter_panel(ui: &mut Ui, params: &[f32; prowave_engine::MAX_FX_PARAMS], accent: Color32) {
    inset(ui, 150.0, |g, rect| {
        let plot = rect.shrink2(vec2(10.0, 12.0));
        let cutoff = params[0].clamp(20.0, 20_000.0);
        let resonance = params[1].clamp(0.5, 10.0);
        let mode = params[2].round().clamp(0.0, 2.0) as usize;
        graph_grid(
            g,
            plot,
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            &[0.0, 0.25, 0.5, 0.75, 1.0],
            Color32::from_gray(0x25),
        );
        let x_of = |hz: f32| plot.left() + (hz / 20.0).log10() / 3.0 * plot.width();
        let pts: Vec<Pos2> = (0..=160)
            .map(|i| {
                let hz = 20.0 * 1000f32.powf(i as f32 / 160.0);
                let x = hz / cutoff;
                let (mut db, peak) = match mode {
                    0 => (-10.0 * (1.0 + x.powi(4)).log10(), 12.0),
                    1 => (-10.0 * (1.0 + (1.0 / x).powi(4)).log10(), 12.0),
                    _ => (-10.0 * (1.0 + ((x - 1.0 / x) * 2.0).powi(2)).log10(), 9.0),
                };
                db += peak * (resonance - 0.5) / 9.5 * (-((hz / cutoff).ln() * 4.0).powi(2)).exp();
                let y = plot.center().y - db.clamp(-36.0, 18.0) / 36.0 * plot.height() / 2.0;
                pos2(x_of(hz), y)
            })
            .collect();
        g.add(Shape::line(pts, Stroke::new(2.0, accent)));
        let cx = x_of(cutoff);
        g.line_segment(
            [pos2(cx, plot.top()), pos2(cx, plot.bottom())],
            Stroke::new(1.0, accent.gamma_multiply(0.35)),
        );
        let mode_name = ["Low Pass", "High Pass", "Band Pass"][mode];
        g.text(
            pos2(rect.left() + 12.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            format!("{mode_name} · {cutoff:.0} Hz · Q {resonance:.1}"),
            FontId::monospace(8.5),
            DIM,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Insert;

    #[test]
    fn plumbline_shows_its_notes_and_its_settings_in_words() {
        let kind = FxKind::Plumbline;
        let text = |name: &str, v: f32| {
            let info = kind.params().iter().find(|q| q.name == name).unwrap();
            param_text(kind, info, v)
        };
        assert_eq!(text("Key", 10.0), "A");
        assert_eq!(text("Scale", 2.0), "Minor");
        assert_eq!(text("Retune Speed", 35.0), "35 ms");
        assert_eq!(text("Flex-Tune", 0.0), "Off");
        assert_eq!(text("Formant", -300.0), "-3.0 st");
    }
    use crate::plugin_ui_prefs::PluginUiMode;

    #[test]
    fn plugin_view_defaults_to_the_preference() {
        assert_eq!(
            plugin_view(true, false, PluginUiMode::Sliders, None),
            PluginView::Sliders
        );
        assert_eq!(
            plugin_view(true, false, PluginUiMode::Editor, None),
            PluginView::Editor
        );
    }

    #[test]
    fn plugin_view_honors_an_explicit_choice() {
        assert_eq!(
            plugin_view(
                true,
                false,
                PluginUiMode::Sliders,
                Some(PluginUiMode::Editor),
            ),
            PluginView::Editor
        );
        assert_eq!(
            plugin_view(
                true,
                false,
                PluginUiMode::Editor,
                Some(PluginUiMode::Sliders),
            ),
            PluginView::Sliders
        );
    }

    #[test]
    fn plugin_view_falls_back_when_there_is_no_usable_editor() {
        assert_eq!(
            plugin_view(false, false, PluginUiMode::Editor, None),
            PluginView::Sliders
        );
        assert_eq!(
            plugin_view(true, true, PluginUiMode::Editor, Some(PluginUiMode::Editor),),
            PluginView::Sliders
        );
    }

    #[test]
    fn every_effect_window_draws_without_changing_its_insert() {
        let mut p = Project::empty();
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 860.0);
        for kind in FxKind::ALL {
            // One effect per track: the engine supports at most MAX_INSERTS.
            p.tracks[0].inserts = vec![Insert::new(kind)];
            let slot = 0;
            s.mixer.fx_window = Some((0, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(
                p.tracks[0].inserts[slot],
                Insert::new(kind),
                "{} changed while it was only looked at",
                kind.name()
            );
            assert_eq!(s.mixer.fx_window, Some((0, slot)));
        }
    }

    #[test]
    fn the_window_edits_the_insert_and_closes_with_it() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![
            Insert::new(FxKind::Compressor),
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::MultiEq),
            Insert::new(FxKind::Limiter),
            Insert::new(FxKind::Gate),
        ];
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(800.0, 700.0);
        for slot in 0..5 {
            s.mixer.fx_window = Some((0, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(s.mixer.fx_window, Some((0, slot)));
        }
        // Nothing was changed by looking.
        assert_eq!(p.tracks[0].inserts[0], Insert::new(FxKind::Compressor));
        assert_eq!(p.tracks[0].inserts[2], Insert::new(FxKind::MultiEq));
        // The insert goes away: the window closes.
        p.tracks[0].inserts.clear();
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        assert_eq!(s.mixer.fx_window, None);
    }

    #[test]
    fn the_space_designer_window_draws_and_changes_nothing_by_looking() {
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Reverb)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
        assert_eq!(p.tracks[0].inserts[0], Insert::new(FxKind::Reverb));
    }

    #[test]
    fn a_knob_of_a_stereo_out_effect_moves_its_setting() {
        let mut p = Project::empty();
        p.master_inserts = vec![Insert::new(FxKind::Compressor)];
        let mut s = UiState::new();
        let insert = p.master_inserts[0];
        let edit = |param, value| Edit {
            param,
            value,
            ended: true,
        };
        finish(
            &mut p,
            &mut s,
            crate::mixer::MASTER_STRIP,
            0,
            insert,
            insert,
            // Out of range, not finite, or a parameter the effect does not have.
            vec![
                edit(0, -30.0),
                edit(1, 1000.0),
                edit(2, f32::NAN),
                edit(30, 1.0),
            ],
            true,
        );
        let infos = FxKind::Compressor.params();
        let after = p.master_inserts[0];
        assert_eq!(after.params[0], -30.0);
        assert_eq!(after.params[1], infos[1].max);
        assert_eq!(after.params[2], insert.params[2]);
    }

    #[test]
    fn a_ladspa_effect_window_draws_a_missing_plugin_and_a_real_one() {
        let mut p = Project::empty();
        let gone = crate::plugins::intern(&crate::plugins::PluginRef {
            library: "/nowhere/ui.so".into(),
            label: "gone".into(),
            unique_id: 1,
            name: "Gone Plugin".into(),
        });
        p.tracks[0].inserts = vec![Insert::new_plugin(gone)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)), "it stays open");
        assert_eq!(p.tracks[0].inserts[0].label(), "Gone Plugin");
        // A plug-in the catalogue knows draws its controls.
        let known = crate::plugins::PluginInfo {
            library: "/plugins/ui_known.so".into(),
            index: 0,
            unique_id: 2,
            label: "known".into(),
            name: "Known Plugin".into(),
            maker: "m".into(),
            audio_in: 1,
            audio_out: 1,
            controls: vec![crate::plugins::ControlInfo {
                name: "Drive".into(),
                port: 0,
                min: 0.0,
                max: 10.0,
                default: 5.0,
                toggled: false,
                integer: false,
                log: false,
            }],
            latency_port: None,
        };
        let id = crate::plugins::intern(&known.plugin_ref());
        crate::plugins::set_catalog(crate::plugins::Catalog {
            plugins: vec![known],
            scanned: true,
            ..Default::default()
        });
        p.tracks[0].inserts = vec![Insert::new_plugin(id)];
        assert_eq!(
            p.tracks[0].inserts[0].params[0], 0.5,
            "the default is half way"
        );
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(p.tracks[0].inserts[0].label(), "Known Plugin");
    }

    #[test]
    fn the_pult_eq_window_draws_names_its_selectors_and_survives_a_save() {
        let mut p = Project::empty();
        let mut ins = Insert::new(FxKind::PultEq);
        ins.params[prowave_engine::pult_eq::idx::LOW_BOOST] = 6.0;
        ins.params[prowave_engine::pult_eq::idx::HIGH_FREQ] = 6.0;
        p.tracks[0].inserts = vec![ins];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
        assert_eq!(pult_text("Mode", 1.0).as_deref(), Some("Stereo"));
        assert_eq!(pult_text("Low Freq", 3.0).as_deref(), Some("100 Hz"));
        assert_eq!(pult_text("High Freq", 6.0).as_deref(), Some("16 kHz"));
        assert_eq!(pult_text("Low Boost", 6.0).as_deref(), Some("6.0"));
        assert_eq!(pult_text("Output", 1.0), None);
        // It is saved by name and opens again with the same settings.
        let (doc, _) = crate::project_io::to_doc(&p);
        assert_eq!(doc.tracks[0].fx[0].kind, "Pult EQ");
        let (back, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(back.tracks[0].inserts, p.tracks[0].inserts);
    }

    #[test]
    fn the_kestrel_eq_window_draws_names_its_selectors_and_survives_a_save() {
        let mut p = Project::empty();
        let mut ins = Insert::new(FxKind::KestrelEq);
        ins.params[prowave_engine::kestrel_eq::idx::MID_GAIN] = 9.0;
        ins.params[prowave_engine::kestrel_eq::idx::MID_FREQ] = 3.0;
        ins.params[prowave_engine::kestrel_eq::idx::HPF] = 2.0;
        p.tracks[0].inserts = vec![ins];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
        assert_eq!(kestrel_text("Mode", 1.0).as_deref(), Some("Stereo"));
        assert_eq!(kestrel_text("HPF", 0.0).as_deref(), Some("Off"));
        assert_eq!(kestrel_text("HPF", 2.0).as_deref(), Some("80 Hz"));
        assert_eq!(kestrel_text("Low Freq", 4.0).as_deref(), Some("220 Hz"));
        assert_eq!(kestrel_text("Mid Freq", 1.0).as_deref(), Some("360 Hz"));
        assert_eq!(kestrel_text("Mid Freq", 3.0).as_deref(), Some("1.6 kHz"));
        assert_eq!(kestrel_text("Mid Freq", 6.0).as_deref(), Some("7.2 kHz"));
        assert_eq!(kestrel_text("Phase", 1.0).as_deref(), Some("180°"));
        assert_eq!(kestrel_text("Mid Gain", 9.0), None);
        // It is saved by name and opens again with the same settings.
        let (doc, _) = crate::project_io::to_doc(&p);
        assert_eq!(doc.tracks[0].fx[0].kind, "Kestrel EQ");
        let (back, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(back.tracks[0].inserts, p.tracks[0].inserts);
    }

    #[test]
    fn the_hornet_window_draws_names_its_dials_and_survives_a_save() {
        use prowave_engine::hornet::idx;
        let mut p = Project::empty();
        let mut hornet = Insert::new(FxKind::FetComp);
        hornet.params[idx::RATIO] = 4.0;
        hornet.params[idx::INPUT] = 12.0;
        p.tracks[0].inserts = vec![hornet];
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        s.mixer.fx_window = Some((0, 0));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
        let info = |i: usize| &FxKind::FetComp.params()[i];
        assert_eq!(
            param_text(FxKind::FetComp, info(idx::ATTACK), 7.0),
            "7.0 (20 µs)"
        );
        assert_eq!(
            param_text(FxKind::FetComp, info(idx::ATTACK), 1.0),
            "1.0 (800 µs)"
        );
        assert_eq!(
            param_text(FxKind::FetComp, info(idx::RELEASE), 1.0),
            "1.0 (1.10 s)"
        );
        assert_eq!(
            param_text(FxKind::FetComp, info(idx::RELEASE), 7.0),
            "7.0 (50 ms)"
        );
        assert_eq!(param_text(FxKind::FetComp, info(idx::RATIO), 2.0), "12:1");
        assert_eq!(param_text(FxKind::FetComp, info(idx::RATIO), 4.0), "All");
        assert_eq!(param_text(FxKind::FetComp, info(idx::LINK), 0.0), "Off");
        assert_eq!(crate::plugin_picker::category(FxKind::FetComp), "Dynamics");
        let (doc, _) = crate::project_io::to_doc(&p);
        assert_eq!(doc.tracks[0].fx[0].kind, "Hornet Compressor");
        let (back, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(back.tracks[0].inserts, p.tracks[0].inserts);
    }

    #[test]
    fn the_mosaic_and_dustbowl_windows_draw_show_their_values_and_survive_a_save() {
        let mut p = Project::empty();
        let mut mosaic = Insert::new(FxKind::Decimator);
        mosaic.params[prowave_engine::mosaic::idx::BITS] = 8.0;
        mosaic.params[prowave_engine::mosaic::idx::RATE] = 11_025.0;
        let mut dust = Insert::new(FxKind::LoFi);
        dust.params[prowave_engine::dustbowl::idx::CRACKLE] = 40.0;
        p.tracks[0].inserts = vec![mosaic, dust];
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for slot in 0..2 {
            s.mixer.fx_window = Some((0, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(s.mixer.fx_window, Some((0, slot)));
        }
        let bits = &FxKind::Decimator.params()[prowave_engine::mosaic::idx::BITS];
        let rate = &FxKind::Decimator.params()[prowave_engine::mosaic::idx::RATE];
        assert_eq!(param_text(FxKind::Decimator, bits, 24.0), "24 bit (off)");
        assert_eq!(param_text(FxKind::Decimator, bits, 8.0), "8.0 bit");
        assert_eq!(param_text(FxKind::Decimator, rate, 11_025.0), "11.0 kHz");
        assert_eq!(param_text(FxKind::Decimator, rate, 800.0), "800 Hz");
        let low = &FxKind::LoFi.params()[prowave_engine::dustbowl::idx::LOW_CUT];
        assert_eq!(param_text(FxKind::LoFi, low, 90.0), "90 Hz");
        // They are saved by their names and open again with the same settings.
        let (doc, _) = crate::project_io::to_doc(&p);
        assert_eq!(doc.tracks[0].fx[0].kind, "Mosaic Decimator");
        assert_eq!(doc.tracks[0].fx[1].kind, "Dustbowl Lo-Fi");
        let (back, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(back.tracks[0].inserts, p.tracks[0].inserts);
    }

    #[test]
    fn the_stereo_out_effect_window_opens_edits_and_closes() {
        let mut p = Project::empty();
        p.master_inserts = vec![Insert::new(FxKind::Reverb), Insert::new(FxKind::Compressor)];
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(1000.0, 800.0);
        for slot in 0..2 {
            s.mixer.fx_window = Some((crate::mixer::MASTER_STRIP, slot));
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            assert_eq!(s.mixer.fx_window, Some((crate::mixer::MASTER_STRIP, slot)));
        }
        assert_eq!(
            p.master_inserts[0],
            Insert::new(FxKind::Reverb),
            "looking changes nothing"
        );
        // The effect goes away: the window closes.
        p.master_inserts.clear();
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        assert_eq!(s.mixer.fx_window, None);
    }

    #[test]
    fn the_amp_designer_window_draws_and_locks_its_automated_knobs() {
        use crate::model::AutoMode;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Amp)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(900.0, 760.0);
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        // Looking at the faceplate changes nothing.
        assert_eq!(s.mixer.fx_window, Some((0, 0)));
        assert_eq!(p.tracks[0].inserts[0], Insert::new(FxKind::Amp));
        // A played Gain lane locks the knob in Read mode, as the sliders are locked.
        let gain = AutoTarget::Fx { slot: 0, param: 1 };
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(gain, 0.0, 0.25);
        assert!(!automation::editable(&p.tracks[0], gain));
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        assert_eq!(p.tracks[0].inserts[0].params[1], 12.0);
        assert_eq!(p.tracks[0].auto.lane(gain).len(), 1);
    }

    #[test]
    fn a_knob_with_a_lane_is_grabbed_in_touch_and_latch() {
        use crate::model::AutoMode;
        for mode in [AutoMode::Touch, AutoMode::Latch] {
            let mut p = Project::empty();
            p.tracks[0].inserts = vec![Insert::new(FxKind::Compressor)];
            let thr = AutoTarget::Fx { slot: 0, param: 0 };
            p.tracks[0].auto.mode = mode;
            p.tracks[0].auto.set_point(thr, 0.0, 0.5);
            let mut s = UiState::new();
            s.mixer.fx_window = Some((0, 0));
            let meters = Meters::default();
            let mut h = crate::ui_test::Harness::new(800.0, 600.0);
            for _ in 0..4 {
                h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
            }
            let screen = Rect::from_min_size(Pos2::ZERO, h.size);
            let knob = crate::compressor_ui::knob_at(screen, 0);
            let path: Vec<Pos2> = (0..=10).map(|i| knob - vec2(0.0, 4.0 * i as f32)).collect();
            h.press(path[0], egui::PointerButton::Primary, |ui| {
                show(ui.ctx(), &mut p, &mut s, &meters)
            });
            for at in &path[1..] {
                h.frame(vec![egui::Event::PointerMoved(*at)], |ui| {
                    show(ui.ctx(), &mut p, &mut s, &meters)
                });
            }
            assert_eq!(p.tracks[0].auto.held, Some(thr), "{mode:?}: held");
            // The lane's value is -30 dB; dragging up raises it from there.
            let now = p.tracks[0].inserts[0].params[0];
            assert!(now > -30.0, "{mode:?}: {now}");
        }
    }

    #[test]
    fn a_played_lane_moves_the_slider_and_locks_it_in_read_mode() {
        use crate::model::AutoMode;
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Compressor)];
        let thr = AutoTarget::Fx { slot: 0, param: 0 };
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(thr, 0.0, 0.25);
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(800.0, 600.0);
        for _ in 0..4 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s, &meters));
        }
        // Looking at a played lane changes neither the setting nor the lane.
        assert_eq!(p.tracks[0].inserts[0].params[0], -18.0);
        assert_eq!(p.tracks[0].auto.lane(thr).len(), 1);
        assert_eq!(p.tracks[0].auto.held, None);
        assert!(!automation::editable(&p.tracks[0], thr));
    }
}
