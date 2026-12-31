//! The Drum Machine window (Logic: Drum Machine Designer): sixteen pads on the keys 36 to 51,
//! played by clicking them, and below them the settings of the selected pad: which drum it
//! plays (or a sample you load), Tune, Decay, Tone, Level, Pan and its Choke group.
//!
//! The kit lives in the track (`Track::drums`); the window edits it, and `engine_sync.rs` moves
//! the changes into the engine while it plays.

use crate::drum_kit::DrumsUse;
use crate::i18n::tr;
use crate::piano_roll::Audition;
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui};
use prowave_engine::drum_machine::{key_of, PadKind, MAX_CHOKE, PADS};

const ACCENT: Color32 = Color32::from_rgb(240, 139, 92);
const DARK: Color32 = Color32::from_rgb(14, 19, 27);
const RUBBER: Color32 = Color32::from_rgb(37, 44, 55);
const METAL: Color32 = Color32::from_rgb(112, 121, 137);
use crate::painted_panel::{alpha, mix};
fn pad_color(kind: PadKind) -> Color32 {
    match kind {
        PadKind::Kick => Color32::from_rgb(240, 158, 92),
        PadKind::Snare | PadKind::Clap => Color32::from_rgb(237, 116, 110),
        PadKind::ClosedHat | PadKind::OpenHat | PadKind::Cymbal => Color32::from_rgb(108, 210, 203),
        PadKind::Tom => Color32::from_rgb(142, 178, 244),
        PadKind::Cowbell | PadKind::Rim => Color32::from_rgb(170, 211, 137),
        PadKind::Sample => Color32::from_rgb(184, 153, 242),
    }
}

/// The name of MIDI key `key` (60 is C3, as in Logic).
pub(crate) fn key_name(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(key % 12)],
        i32::from(key / 12) - 2
    )
}

/// The window, while `UiState::show_drum_machine` names a track that has a Drum Machine.
pub fn show(ctx: &egui::Context, p: &mut crate::model::Project, s: &mut UiState) {
    let Some(ti) = s.show_drum_machine else {
        return;
    };
    let Some(kit) = p.tracks.get(ti).and_then(|t| t.drums.clone()) else {
        release(s);
        s.show_drum_machine = None;
        return;
    };
    let mut edited = kit.clone();
    let mut open = true;
    let title = format!("{} · {}", tr("Drum Machine"), p.tracks[ti].name);
    egui::Window::new(title)
        .title_bar(false)
        .collapsible(false)
        .id(egui::Id::unique("drum_machine_window"))
        .open(&mut open)
        .default_size(vec2(600., 530.))
        .min_width(330.)
        .resizable(true)
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, ACCENT);
            crate::studio_panel::window_header(ui, tr("Drum Machine"), &p.tracks[ti].name, ACCENT);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.scope(|ui| {
                    crate::studio_panel::style(ui, ACCENT);
                    crate::studio_panel::frame(ACCENT).show(ui, |ui| {
                        crate::studio_panel::card().show(ui, |ui| pads(ui, &edited, s, ti));
                        ui.add_space(6.);
                        crate::studio_panel::card().show(ui, |ui| editor(ui, &mut edited, s));
                    });
                });
            });
        });
    if edited != kit {
        p.tracks[ti].drums = Some(edited);
    }
    if !open {
        release(s);
        s.show_drum_machine = None;
    }
}

/// Lets go of the pad being held, if any (its note off).
fn release(s: &mut UiState) {
    if let Some(pad) = s.drum_held.take() {
        s.audition.push(Audition::Off { pitch: key_of(pad) });
    }
}

/// The 4 x 4 grid of pads: the bottom row is pads 1 to 4, as on a drum machine. Pressing a pad
/// selects it and plays it; letting go ends its note.
fn pads(ui: &mut Ui, kit: &DrumsUse, s: &mut UiState, ti: usize) {
    let gap = ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - 3. * gap) / 4.).clamp(48., 142.);
    let height = (width * 0.68).clamp(60., 91.);
    for row in (0..4).rev() {
        ui.horizontal(|ui| {
            for col in 0..4 {
                let pad = row * 4 + col;
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
                #[cfg(test)]
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::unique(("drum_machine_pad", pad)), rect));
                let down = resp.is_pointer_button_down_on();
                if down && s.drum_held != Some(pad) {
                    release(s);
                    s.drum_pad = pad;
                    s.drum_held = Some(pad);
                    s.audition.push(Audition::On {
                        pitch: key_of(pad),
                        vel: 110,
                        track: ti as u16,
                    });
                }
                draw_pad(ui, rect, kit, pad, s.drum_pad == pad, down);
            }
        });
    }
    // Letting go anywhere ends the note.
    if s.drum_held.is_some() && !ui.input(|i| i.pointer.primary_down()) {
        release(s);
    }
}

fn draw_pad(ui: &Ui, rect: Rect, kit: &DrumsUse, pad: usize, selected: bool, down: bool) {
    let g = ui.painter_at(rect);
    let st = &kit.pads[pad];
    let color = pad_color(st.settings.kind);
    let missing = st.settings.kind == PadKind::Sample
        && st
            .sample
            .as_ref()
            .is_none_or(|p| crate::drum_kit::error(p).is_some());
    let accent = if missing {
        Color32::from_rgb(232, 113, 102)
    } else {
        color
    };
    let rim = rect.shrink(1.);
    g.rect_filled(rim, 7., DARK);
    g.rect_stroke(
        rim,
        7.,
        Stroke::new(
            if selected { 1.8 } else { 0.8 },
            if selected { ACCENT } else { METAL },
        ),
        StrokeKind::Inside,
    );
    let face = rim.shrink2(vec2(5., 5.));
    let bg = if down {
        mix(RUBBER, accent, 0.55)
    } else if selected {
        mix(RUBBER, accent, 0.18)
    } else {
        RUBBER
    };
    g.rect_filled(
        face.translate(vec2(0., if down { 0. } else { 1.5 })),
        5.,
        Color32::BLACK,
    );
    g.rect_filled(face, 5., bg);
    // Per-pad bevel and illumination are status, not fabricated signal levels.
    for i in 0..12 {
        let n = i as f32 / 11.;
        let y = face.top() + 2. + n * (face.height() - 4.);
        g.rect_filled(
            Rect::from_min_size(
                pos2(face.left() + 2., y),
                vec2(face.width() - 4., (face.height() - 4.) / 11. + 0.5),
            ),
            0.,
            mix(bg, mix(bg, DARK, 0.38), n),
        );
    }
    g.rect_stroke(
        face,
        5.,
        Stroke::new(0.8, alpha(accent, if down { 220 } else { 90 })),
        StrokeKind::Inside,
    );
    let led = Rect::from_min_size(
        pos2(face.left() + 4., face.top() + 4.),
        vec2((face.width() - 8.).max(1.), 3.),
    );
    g.rect_filled(
        led.expand(2.),
        2.,
        alpha(accent, if down { 65 } else { 17 }),
    );
    g.rect_filled(
        led,
        2.,
        alpha(accent, if down || selected { 255 } else { 150 }),
    );
    let name = kit.pad_label(pad);
    let font = FontId::proportional(if face.width() < 72. { 10. } else { 12. });
    let fitted = crate::mixer::elide(&g, &name, &font, face.width() - 8.);
    g.text(
        pos2(face.center().x, face.center().y - 3.),
        Align2::CENTER_CENTER,
        fitted,
        font,
        crate::studio_panel::TEXT,
    );
    let small = FontId::monospace(if face.width() < 72. { 8.5 } else { 10. });
    g.text(
        pos2(face.left() + 5., face.bottom() - 9.),
        Align2::LEFT_CENTER,
        key_name(key_of(pad)),
        small.clone(),
        crate::studio_panel::MUTED,
    );
    let status = if st.settings.choke > 0 {
        format!("C{}", st.settings.choke)
    } else {
        format!("{:02}", pad + 1)
    };
    g.text(
        pos2(face.right() - 5., face.bottom() - 9.),
        Align2::RIGHT_CENTER,
        status,
        small,
        accent,
    );
    if missing {
        g.text(
            pos2(face.right() - 5., face.top() + 13.),
            Align2::RIGHT_CENTER,
            "!",
            FontId::monospace(10.),
            accent,
        );
    }
}

/// The settings of the selected pad.
fn editor(ui: &mut Ui, kit: &mut DrumsUse, s: &mut UiState) {
    let pad = s.drum_pad.min(PADS - 1);
    let selected = &mut kit.pads[pad];
    let color = pad_color(selected.settings.kind);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(format!("{:02} · {}", pad + 1, key_name(key_of(pad))))
                .monospace()
                .color(color)
                .strong()
                .size(17.),
        );
        ui.add(
            egui::Label::new(egui::RichText::new(kit_label(selected)).strong().size(16.))
                .truncate(),
        );
    });
    crate::studio_panel::card().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(tr("Drum"))
                    .strong()
                    .color(crate::studio_panel::MUTED),
            );
            let old = selected.settings.kind;
            egui::ComboBox::from_id_salt("drum_pad_kind")
                .selected_text(tr(old.name()))
                .show_ui(ui, |ui| {
                    for kind in PadKind::ALL {
                        if ui.selectable_label(kind == old, tr(kind.name())).clicked()
                            && kind != old
                        {
                            selected.settings = kind.settings();
                        }
                    }
                });
        });
        if selected.settings.kind == PadKind::Sample {
            ui.label(
                egui::RichText::new(tr("Sample"))
                    .strong()
                    .color(crate::studio_panel::MUTED),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Load Sample…")).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "Audio",
                            &["wav", "aif", "aiff", "flac", "ogg", "mp3", "caf", "m4a"],
                        )
                        .pick_file()
                    {
                        match crate::drum_kit::check_sample(&path) {
                            Ok(()) => {
                                selected.sample = Some(path);
                                s.drum_error = None;
                            }
                            Err(e) => s.drum_error = Some(e),
                        }
                    }
                }
                if let Some(path) = &selected.sample {
                    let missing = crate::drum_kit::error(path).is_some();
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let text = if missing {
                        format!("{name} · {}", tr("missing"))
                    } else {
                        name
                    };
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).color(if missing {
                            Color32::from_rgb(232, 113, 102)
                        } else {
                            crate::studio_panel::TEXT
                        }))
                        .truncate(),
                    )
                    .on_hover_text(path.display().to_string());
                }
            });
        }
    });
    let sample = selected.settings.kind == PadKind::Sample;
    let st = &mut selected.settings;
    if ui.available_width() >= 410. {
        ui.columns(2, |cols| {
            crate::studio_panel::card().show(&mut cols[0], |ui| sound_controls(ui, st, sample));
            crate::studio_panel::card().show(&mut cols[1], |ui| mix_controls(ui, st));
        });
    } else {
        crate::studio_panel::card().show(ui, |ui| sound_controls(ui, st, sample));
        crate::studio_panel::card().show(ui, |ui| mix_controls(ui, st));
    }
    if let Some(e) = &s.drum_error {
        ui.colored_label(
            Color32::from_rgb(232, 113, 102),
            crate::i18n::trf("Cannot use that sample: {}", &[e]),
        );
    }
    ui.add_space(4.);
    if ui.button(tr("Reset Kit")).clicked() {
        *kit = DrumsUse::new();
    }
}
fn sound_controls(ui: &mut Ui, st: &mut prowave_engine::drum_machine::PadSettings, sample: bool) {
    let label = |ui: &mut Ui, title: &str| {
        ui.label(
            egui::RichText::new(title)
                .color(crate::studio_panel::MUTED)
                .strong(),
        );
    };
    label(ui, tr("Tune"));
    ui.add(egui::Slider::new(&mut st.tune, -12.0..=12.0).suffix(" st"));
    label(ui, if sample { tr("Length") } else { tr("Decay") });
    ui.add(
        egui::Slider::new(&mut st.decay, 0.2..=4.0)
            .logarithmic(true)
            .suffix(" x"),
    );
    label(ui, tr("Tone"));
    ui.add(
        egui::Slider::new(&mut st.tone, 0.0..=1.0)
            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
    );
}
fn mix_controls(ui: &mut Ui, st: &mut prowave_engine::drum_machine::PadSettings) {
    let label = |ui: &mut Ui, title: &str| {
        ui.label(
            egui::RichText::new(title)
                .color(crate::studio_panel::MUTED)
                .strong(),
        );
    };
    label(ui, tr("Level"));
    ui.add(egui::Slider::new(&mut st.level_db, -24.0..=6.0).suffix(" dB"));
    label(ui, tr("Pan"));
    ui.add(
        egui::Slider::new(&mut st.pan, -1.0..=1.0)
            .custom_formatter(|v, _| format!("{:+.0}", v * 100.0)),
    );
    label(ui, tr("Choke Group"));
    let mut choke = i32::from(st.choke);
    ui.add(
        egui::Slider::new(&mut choke, 0..=i32::from(MAX_CHOKE)).custom_formatter(|v, _| {
            if v < 0.5 {
                tr("None").to_string()
            } else {
                format!("{v:.0}")
            }
        }),
    );
    st.choke = choke.clamp(0, i32::from(MAX_CHOKE)) as u8;
}

/// The selected pad's name for the line above its settings.
fn kit_label(pad: &crate::drum_kit::PadUse) -> String {
    match (&pad.sample, pad.settings.kind) {
        (Some(p), PadKind::Sample) => p.file_name().map_or_else(
            || tr("Sample").to_string(),
            |n| n.to_string_lossy().into_owned(),
        ),
        (_, kind) => tr(kind.name()).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, Track, TrackKind};

    fn project_with_kit() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        let mut t = Track::new("Beats", TrackKind::Instrument);
        t.drums = Some(DrumsUse::new());
        p.tracks.push(t);
        p
    }

    #[test]
    fn key_names_follow_logic() {
        assert_eq!(key_name(36), "C1");
        assert_eq!(key_name(51), "D#2");
        assert_eq!(key_name(60), "C3");
    }

    #[test]
    fn the_window_draws_every_pad_and_looking_changes_nothing() {
        let mut p = project_with_kit();
        let before = p.tracks[0].drums.clone();
        let mut s = UiState::new();
        s.show_drum_machine = Some(0);
        let mut h = crate::ui_test::Harness::new(700.0, 800.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        }
        assert_eq!(s.show_drum_machine, Some(0), "it stays open");
        assert_eq!(p.tracks[0].drums, before);
        assert!(s.audition.is_empty(), "nothing is played by looking");
        // A sample pad with a missing file draws too, and so does a track whose kit is gone.
        let mut sample = project_with_kit();
        if let Some(k) = sample.tracks[0].drums.as_mut() {
            k.pads[3].settings = PadKind::Sample.settings();
            k.pads[3].sample = Some("/nowhere/snare.wav".into());
        }
        s.drum_pad = 3;
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &mut sample, &mut s));
        }
        sample.tracks[0].drums = None;
        h.frame(vec![], |ui| show(ui.ctx(), &mut sample, &mut s));
        assert_eq!(s.show_drum_machine, None, "no kit, no window");
    }

    #[test]
    fn studio_drum_machine_renders_all_sixteen_pads_at_narrow_and_wide_sizes() {
        for width in [360., 780.] {
            let ctx = egui::Context::default();
            let kit = DrumsUse::new();
            let mut state = UiState::new();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 660.))),
                    ..Default::default()
                },
                |ui| {
                    crate::studio_panel::style(ui, ACCENT);
                    crate::studio_panel::frame(ACCENT).show(ui, |ui| pads(ui, &kit, &mut state, 0));
                },
            );
            out.textures_delta.clear();
            assert!(out.shapes.len() > 100 && state.audition.is_empty());
            for pad in 0..PADS {
                let r = ctx
                    .data(|d| d.get_temp::<Rect>(egui::Id::unique(("drum_machine_pad", pad))))
                    .unwrap();
                assert!(
                    r.left() >= 0. && r.right() <= width + 3.,
                    "pad {pad} fits {width}: {r:?}"
                );
            }
        }
    }

    #[test]
    fn pressing_a_pad_selects_and_plays_it_and_letting_go_ends_the_note() {
        let mut p = project_with_kit();
        let mut s = UiState::new();
        s.show_drum_machine = Some(0);
        let mut h = crate::ui_test::Harness::new(700.0, 800.0);
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        let pad = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique(("drum_machine_pad", 0usize))))
            .expect("real kick pad");
        h.press(pad.center(), egui::PointerButton::Primary, |ui| {
            show(ui.ctx(), &mut p, &mut s)
        });
        assert!(s
            .audition
            .iter()
            .any(|a| matches!(a, Audition::On { pitch: 36, .. })));
        assert_eq!(s.drum_pad, 0);
        assert_eq!(s.drum_held, Some(0));
        h.release(egui::pos2(0.0, 0.0), egui::PointerButton::Primary, |ui| {
            show(ui.ctx(), &mut p, &mut s)
        });
        h.frame(vec![], |ui| show(ui.ctx(), &mut p, &mut s));
        assert!(
            s.audition
                .iter()
                .any(|a| matches!(a, Audition::Off { pitch: 36 })),
            "{:?}",
            s.audition
        );
        assert_eq!(s.drum_held, None);
    }
}
