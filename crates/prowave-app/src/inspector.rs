//! The interface of [`prowave_studio::inspector`].

use crate::i18n::tr;
use crate::mixer::{channel_strip, fx_rows_for, rows, send_rows_for, Meters, NameStyle, StripKey};
#[cfg(test)]
use crate::model::SoundFontUse;
use crate::model::{Project, TrackKind};
use crate::native_popup::{lines, Item};
use crate::track_icons::{draw_icon, track_icon};
use crate::widgets::{stroke, BTN_BG, TEXT, TEXT_DIM};
use crate::UiState;
use egui::{
    pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
};
use prowave_studio::inspector::choices::{self, QuantizePick, RegionFlag};
use prowave_studio::inspector::instrument::{self, InstrumentPick, Then};
#[cfg(test)]
pub(crate) use prowave_studio::inspector::number::SAMPLER_ROWS;
pub(crate) use prowave_studio::inspector::number::{piano_text, PIANO_ROWS};
use prowave_studio::inspector::number::{RegionKind, RegionNum, SoundNum, TrackNum};
#[cfg(test)]
pub(crate) use prowave_studio::inspector::{
    choices::{FADE_CURVES, QUANTIZE},
    instrument::soundfont_label,
    number::{fade_text, gain_text, note_name as key_name, sampler_text},
};

mod widgets;
pub(crate) use widgets::{checkbox, drag_value, label, popup};

const PANEL_BG: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
const HEADER_BG: Color32 = Color32::from_rgb(0x42, 0x42, 0x42);
pub(crate) const ROW_H: f32 = 20.0;
const HEADER_H: f32 = 24.0;
/// The inspector's width: Logic's, which is two channel strips of the Mixer's width side by
/// side (the selected track's and its output's).
pub const WIDTH: f32 = 180.0;
const LABEL_RIGHT: f32 = 76.0;
const VALUE_LEFT: f32 = 82.0;
const STRIPS_MIN_H: f32 = 430.0;

/// A field that shows `n` and returns the new value when it was dragged or reset.
fn field(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    key: &str,
    n: prowave_studio::inspector::number::Number,
) -> Option<i32> {
    drag_value(
        ui, g, r, key, n.value, n.range, n.default, n.text, n.enabled,
    )
}

/// The Sampler's rows under the instrument row: its three dials, and for a single audio file its
/// root key and loop. `y` moves past the rows.
fn sampler_rows(
    ui: &Ui,
    g: &Painter,
    c: &crate::region_midi::Columns,
    y: &mut f32,
    t: &mut crate::model::Track,
) {
    let rows = prowave_studio::inspector::number::SAMPLER_ROWS;
    let dials = rows.iter().enumerate().map(|(row, &(dial, name, ..))| {
        (tr(name), format!("sampler{dial}"), SoundNum::Sampler(row))
    });
    let audio = [
        (
            tr("Root Key:"),
            "sampler_root".to_string(),
            SoundNum::RootKey,
        ),
        (
            tr("Loop:"),
            "sampler_loop".to_string(),
            SoundNum::SampleLoop,
        ),
    ];
    for (name, key, num) in dials.chain(audio) {
        let Some(n) = num.get(t) else {
            continue;
        };
        label(g, c.left, *y, name, true);
        if let Some(v) = field(ui, g, c.field(*y), &key, n) {
            num.set(t, v);
        }
        *y += ROW_H;
    }
}

/// Draws the Electric Piano's dials under the instrument row. Each row is one `ROW_H` tall; `y`
/// moves past them.
fn piano_rows(
    ui: &Ui,
    g: &Painter,
    c: &crate::region_midi::Columns,
    y: &mut f32,
    t: &mut crate::model::Track,
) {
    for (row, &(dial, name, ..)) in PIANO_ROWS.iter().enumerate() {
        let num = SoundNum::Piano(row);
        let Some(n) = num.get(t) else {
            continue;
        };
        label(g, c.left, *y, tr(name), true);
        if let Some(v) = field(ui, g, c.field(*y), &format!("piano{dial}"), n) {
            num.set(t, v);
        }
        *y += ROW_H;
    }
}

/// The instrument row's menu.
fn instrument_menu(ui: &mut Ui, p: &mut Project, s: &mut UiState, ti: usize) {
    let menu = instrument::menu(&p.tracks[ti]);
    let mut picked = lines(ui, &menu.head);
    ui.menu_button(menu.sampler_title, |ui| {
        picked = lines(ui, &menu.sampler).or(picked);
        if let Some(e) = &menu.sampler_error {
            ui.colored_label(egui::Color32::from_rgb(0xe0, 0x70, 0x60), e);
        }
        picked = lines(ui, &menu.sampler_remove).or(picked);
    });
    picked = lines(ui, &menu.foot).or(picked);
    if !menu.presets.is_empty() {
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| picked = lines(ui, &menu.presets).or(picked));
    }
    picked = lines(ui, &menu.tail).or(picked);
    if let Some(pick) = picked {
        pick_instrument(p, s, ti, pick);
    }
}

/// Carries out a choice of the instrument menu, asking for the file it needs.
fn pick_instrument(p: &mut Project, s: &mut UiState, ti: usize, pick: InstrumentPick) {
    match instrument::apply(p, s, ti, pick) {
        Then::Nothing => {}
        Then::Window => crate::synth_window::open(s, ti),
        Then::File(wanted) => {
            let path = rfd::FileDialog::new()
                .add_filter(wanted.name, wanted.extensions)
                .pick_file();
            if let Some(path) = path {
                instrument::load(p, s, ti, wanted.pick, path);
            }
        }
    }
}

fn id(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique(("inspector", key))
}

/// Disclosure triangle + "Title: name" section header. Returns true when toggled.
fn section_header(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    key: &str,
    open: bool,
    title: &str,
    name: &str,
) -> bool {
    let resp = ui.interact(r, id(("section", key)), Sense::click());
    g.rect_filled(r, 0.0, HEADER_BG);
    g.line_segment(
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x2a)),
    );
    let c = pos2(r.left() + 12.0, r.center().y);
    let tri = if open {
        vec![
            c + vec2(-4.0, -2.0),
            c + vec2(4.0, -2.0),
            c + vec2(0.0, 3.0),
        ]
    } else {
        vec![
            c + vec2(-2.0, -4.0),
            c + vec2(3.0, 0.0),
            c + vec2(-2.0, 4.0),
        ]
    };
    g.add(Shape::convex_polygon(tri, TEXT, Stroke::NONE));
    let t = g.text(
        pos2(r.left() + 24.0, r.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.5),
        TEXT_DIM,
    );
    let name_left = t.right() + 5.0;
    let font = FontId::proportional(12.5);
    let shown = crate::mixer::elide(g, name, &font, r.right() - 8.0 - name_left);
    g.text(
        pos2(name_left, r.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        TEXT,
    );
    resp.clicked()
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState, meters: &Meters) {
    let panel = ui.available_rect_before_wrap();
    ui.allocate_rect(panel, Sense::hover());
    let g = ui.painter_at(panel);
    g.rect_filled(panel, 0.0, PANEL_BG);
    let left = panel.left();
    let w = panel.width();

    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| panel.contains(pt))
    {
        s.inspector.scroll_y -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    let mut y = panel.top() - s.inspector.scroll_y;
    let mut changed_song = false;
    let mut make_groove = false;

    // ---------------- Region
    let sel = s
        .tracks
        .selected
        .filter(|(t, r)| p.tracks.get(*t).is_some_and(|tr| *r < tr.regions.len()));
    let region_name = sel.map_or(tr("MIDI Defaults").to_string(), |(t, r)| {
        p.tracks[t].regions[r].name.clone()
    });
    let hdr = Rect::from_min_size(pos2(left, y), vec2(w, HEADER_H));
    if section_header(
        ui,
        &g,
        hdr,
        "region",
        s.inspector.region_open,
        tr("Region:"),
        &region_name,
    ) {
        s.inspector.region_open = !s.inspector.region_open;
    }
    y += HEADER_H + 4.0;
    if s.inspector.region_open {
        let kind = RegionKind::of(p, sel);
        let has = kind.has;
        let midi = kind.midi;
        let audio = kind.audio;
        let mut params = sel
            .map(|(t, r)| p.tracks[t].regions[r].params)
            .unwrap_or_default();
        let vx = left + VALUE_LEFT;
        let vw = w - VALUE_LEFT - 10.0;
        let columns = crate::region_midi::Columns { left, vx, vw };
        use crate::region_midi::{flag, number};

        let row = (tr("Mute:"), "region_mute");
        let at = (&*p, sel);
        flag(
            ui,
            &g,
            &columns,
            &mut y,
            row,
            RegionFlag::Mute,
            &mut params,
            has,
            at,
        );
        // Loop: the region repeats up to the next one on its track, or the end of the song.
        let row = (tr("Loop:"), "region_loop");
        flag(
            ui,
            &g,
            &columns,
            &mut y,
            row,
            RegionFlag::Loop,
            &mut params,
            has,
            at,
        );
        label(&g, left, y, tr("Quantize:"), midi);
        let q_text = choices::quantize_label(p, &params);
        if let Some(resp) = popup(ui, &g, columns.field(y), "quantize", q_text, midi) {
            egui::Popup::menu(&resp).show(|ui| {
                match lines(ui, &choices::quantize_items(p, &params)) {
                    Some(QuantizePick::Make) => make_groove = true,
                    Some(pick) => choices::apply_quantize(&mut params, pick),
                    None => {}
                }
            });
        }
        y += ROW_H;
        for (row, num) in [
            ((tr("Q-Swing:"), "region_q_swing"), RegionNum::Swing),
            ((tr("Transpose:"), "region_transpose"), RegionNum::Transpose),
            ((tr("Velocity:"), "region_velocity"), RegionNum::Velocity),
            // Audio regions: gain, fades and reverse (applied by the engine, file unchanged).
            ((tr("Gain:"), "region_gain"), RegionNum::Gain),
            // Fades move in 1/16-note steps and show in milliseconds, as in Logic.
            ((tr("Fade In:"), "region_fade_in"), RegionNum::FadeIn),
            ((tr("Fade Out:"), "region_fade_out"), RegionNum::FadeOut),
        ] {
            number(ui, &g, &columns, &mut y, row, num, &mut params, &kind);
        }
        label(&g, left, y, tr("Curve:"), audio);
        let curve_name = choices::curve_label(params.fade_curve);
        if let Some(resp) = popup(ui, &g, columns.field(y), "fade_curve", curve_name, audio) {
            egui::Popup::menu(&resp).show(|ui| {
                if let Some(c) = lines(ui, &choices::curve_items(params.fade_curve)) {
                    params.fade_curve = c;
                }
            });
        }
        y += ROW_H;
        // Crossfades with the audio region this one overlaps (Drag: X-Fade sets it too).
        let xfade = format!("{}:", tr("X-Fade"));
        for (row, which) in [
            ((tr("Reverse:"), "region_reverse"), RegionFlag::Reverse),
            ((xfade.as_str(), "region_xfade"), RegionFlag::Crossfade),
        ] {
            flag(ui, &g, &columns, &mut y, row, which, &mut params, audio, at);
        }

        // "More" disclosure with the rest of Logic's region parameters.
        let more = Rect::from_min_size(pos2(left, y), vec2(w, ROW_H));
        if ui.interact(more, id("more"), Sense::click()).clicked() {
            s.inspector.more_open = !s.inspector.more_open;
        }
        let c = pos2(left + 12.0, more.center().y);
        let tri = if s.inspector.more_open {
            vec![
                c + vec2(-3.5, -2.0),
                c + vec2(3.5, -2.0),
                c + vec2(0.0, 2.5),
            ]
        } else {
            vec![
                c + vec2(-2.0, -3.5),
                c + vec2(2.5, 0.0),
                c + vec2(-2.0, 3.5),
            ]
        };
        g.add(Shape::convex_polygon(tri, TEXT_DIM, Stroke::NONE));
        g.text(
            pos2(left + 22.0, more.center().y),
            Align2::LEFT_CENTER,
            tr("More"),
            FontId::proportional(11.5),
            TEXT_DIM,
        );
        y += ROW_H;
        if s.inspector.more_open {
            let at = (&*p, sel);
            crate::region_midi::more_rows(ui, &g, &columns, &mut y, &mut params, &kind, at);
        }
        if let Some((t, r)) = sel {
            if p.tracks[t].regions[r].params != params {
                p.tracks[t].regions[r].params = params;
                changed_song = true;
            }
            if make_groove {
                s.status = Some(choices::make_groove(p, (t, r)));
            }
        }
        y += 4.0;
    }

    // ---------------- Track
    let ti = p.selected_track.min(p.tracks.len().saturating_sub(1));
    let track_name = p.tracks.get(ti).map_or(String::new(), |t| t.name.clone());
    let hdr = Rect::from_min_size(pos2(left, y), vec2(w, HEADER_H));
    if section_header(
        ui,
        &g,
        hdr,
        "track",
        s.inspector.track_open,
        tr("Track:"),
        &track_name,
    ) {
        s.inspector.track_open = !s.inspector.track_open;
    }
    y += HEADER_H + 4.0;
    if s.inspector.track_open && ti < p.tracks.len() {
        let vx = left + VALUE_LEFT;
        let vw = w - VALUE_LEFT - 10.0;
        let audio = p.tracks[ti].kind == TrackKind::Audio;
        let columns = crate::region_midi::Columns { left, vx, vw };

        label(&g, left, y, tr("Icon:"), true);
        draw_icon(
            &g,
            Rect::from_min_size(pos2(vx, y + 1.0), vec2(26.0, 26.0)),
            track_icon(&p.tracks[ti]),
        );
        y += 30.0;
        let channel = p.channel_name(ti);
        label(&g, left, y, tr("Channel:"), false);
        popup(ui, &g, columns.field(y), "channel", &channel, false);
        y += ROW_H;
        let mut tp = p.tracks[ti].params;
        if audio {
            label(&g, left, y, tr("Freeze Mode:"), false);
            popup(ui, &g, columns.field(y), "freeze", tr("Pre Fader"), false);
            y += ROW_H;
            label(&g, left, y, tr("Q-Reference:"), false);
            checkbox(ui, &g, pos2(vx, y), "qref", true, false);
            y += ROW_H;
            crate::track_inputs::flex_row(ui, &g, &columns, &mut y, p, ti);
        } else {
            let external = p.tracks[ti].kind == TrackKind::ExternalMidi;
            if external {
                // Where this track's notes go: a MIDI output port and a channel.
                label(&g, left, y, tr("MIDI Out Port:"), true);
                let current = p.tracks[ti].midi_port.clone();
                let port = current.clone().unwrap_or_else(|| tr("No Port").to_string());
                if let Some(resp) = popup(ui, &g, columns.field(y), "midi_out_port", &port, true) {
                    egui::Popup::menu(&resp).show(|ui| {
                        let ports = crate::midi_out::ports();
                        let items: Vec<Item<_>> =
                            choices::midi_out_items(current.as_deref(), &ports);
                        if let Some(port) = lines(ui, &items) {
                            p.tracks[ti].midi_port = port;
                        }
                    });
                }
                y += ROW_H;
                // The sound sent when the track is routed: a program, and a bank (both optional;
                // the top of each range is Off).
                for (name, key, num) in [
                    (
                        tr("MIDI Out Channel:"),
                        "midi_out_channel",
                        SoundNum::MidiChannel,
                    ),
                    (
                        tr("MIDI Program:"),
                        "midi_out_program",
                        SoundNum::MidiProgram,
                    ),
                    (tr("MIDI Bank:"), "midi_out_bank", SoundNum::MidiBank),
                ] {
                    label(&g, left, y, name, true);
                    if let Some(n) = num.get(&p.tracks[ti]) {
                        if let Some(v) = field(ui, &g, columns.field(y), key, n) {
                            num.set(&mut p.tracks[ti], v);
                        }
                    }
                    y += ROW_H;
                }
            }
            if !external {
                // The SoundFont instrument this track plays instead of its synth patch.
                label(&g, left, y, tr("SoundFont:"), true);
                let shown = instrument::shown(&p.tracks[ti]);
                if let Some(resp) = popup(ui, &g, columns.field(y), "soundfont", &shown, true) {
                    egui::Popup::menu(&resp).show(|ui| instrument_menu(ui, p, s, ti));
                }
                y += ROW_H;
                piano_rows(ui, &g, &columns, &mut y, &mut p.tracks[ti]);
                sampler_rows(ui, &g, &columns, &mut y, &mut p.tracks[ti]);
            }
            crate::track_inputs::midi_rows(ui, &g, &columns, &mut y, p, ti);
            for (t, v) in [
                (tr("MIDI Out Channel:"), tr("All")),
                (tr("Freeze Mode:"), tr("Pre Fader")),
            ]
            .into_iter()
            .filter(|(t, _)| !(external && *t == tr("MIDI Out Channel:")))
            {
                label(&g, left, y, t, false);
                popup(ui, &g, columns.field(y), t, v, false);
                y += ROW_H;
            }
            for (name, key, num) in [
                (tr("Transpose:"), "track_transpose", TrackNum::Transpose),
                (tr("Velocity:"), "track_velocity", TrackNum::Velocity),
            ] {
                label(&g, left, y, name, true);
                if let Some(v) = field(ui, &g, columns.field(y), key, num.get(&tp)) {
                    num.set(&mut tp, v);
                }
                y += ROW_H;
            }
            let half = (vw - 4.0) / 2.0;
            for (name, limits) in [
                (
                    tr("Key Limit:"),
                    [("key_lo", TrackNum::KeyLow), ("key_hi", TrackNum::KeyHigh)],
                ),
                (
                    tr("Vel Limit:"),
                    [("vel_lo", TrackNum::VelLow), ("vel_hi", TrackNum::VelHigh)],
                ),
            ] {
                label(&g, left, y, name, true);
                // Both fields start from the limit as it was before this frame.
                let shown = limits.map(|(key, num)| (key, num, num.get(&tp)));
                for (i, (key, num, n)) in shown.into_iter().enumerate() {
                    let at = pos2(vx + i as f32 * (half + 4.0), y + 2.0);
                    let r = Rect::from_min_size(at, vec2(half, ROW_H - 4.0));
                    if let Some(v) = field(ui, &g, r, key, n) {
                        num.set(&mut tp, v);
                    }
                }
                y += ROW_H;
            }
            label(&g, left, y, tr("Delay:"), true);
            let delay = TrackNum::Delay.get(&tp);
            if let Some(v) = field(ui, &g, columns.field(y), "track_delay", delay) {
                TrackNum::Delay.set(&mut tp, v);
            }
            y += ROW_H;
            for t in [tr("No Transpose:"), tr("No Reset:")] {
                label(&g, left, y, t, false);
                checkbox(ui, &g, pos2(vx, y), t, false, false);
                y += ROW_H;
            }
            label(&g, left, y, tr("Staff Style:"), false);
            popup(ui, &g, columns.field(y), "staff", tr("Auto"), false);
            y += ROW_H;
            label(&g, left, y, tr("Articulation Set:"), false);
            popup(ui, &g, columns.field(y), "artic", "", false);
            y += ROW_H;
        }
        if p.tracks[ti].params != tp {
            p.tracks[ti].params = tp;
            changed_song = true;
        }
        y += 4.0;
    }

    // ---------------- Channel strips: selected track + Stereo Out
    let strips_h = (panel.bottom() - y - 4.0).max(STRIPS_MIN_H);
    if !p.tracks.is_empty() {
        let keys = [StripKey::Track(ti), StripKey::StereoOut];
        let r = rows(y, fx_rows_for(p, &keys), send_rows_for(p, &keys), false);
        let sw = (w - 12.0) / 2.0;
        for (n, key) in keys.iter().enumerate() {
            let strip = Rect::from_min_size(
                pos2(left + 4.0 + n as f32 * (sw + 4.0), y),
                vec2(sw, strips_h),
            );
            channel_strip(
                ui,
                &g,
                strip,
                *key,
                p,
                &mut s.mixer,
                meters,
                &r,
                "inspector",
                NameStyle::Plain,
            );
        }
        if let Some(ti) = s.mixer.instrument_asked.take() {
            crate::synth_window::open(s, ti);
        }
        // A MIDI FX slot clicked in a strip opens the MIDI FX window, as the Mixer's does.
        if std::mem::take(&mut s.mixer.midi_fx_asked) {
            s.show_midi_fx = true;
        }
    }

    let content_h = y + strips_h + s.inspector.scroll_y - panel.top();
    s.inspector.scroll_y = s
        .inspector
        .scroll_y
        .clamp(0.0, (content_h - panel.height()).max(0.0));
    // Rebuild the engine song once per gesture, not on every frame of a drag.
    s.inspector.pending_song_change |= changed_song;
    if s.inspector.pending_song_change && !ui.input(|i| i.pointer.any_down()) {
        s.inspector.pending_song_change = false;
        p.song_rev += 1;
    }
}

#[cfg(test)]
mod piano_tests {
    use super::*;

    #[test]
    fn every_dial_has_a_row_and_its_text_names_the_unit() {
        let mut seen = [false; prowave_engine::epiano::PARAMS];
        for (dial, _, per_unit, (lo, hi)) in PIANO_ROWS {
            seen[dial] = true;
            // The range of the drag steps is the dial's own range.
            let info = prowave_engine::epiano::DIALS[dial];
            assert!((lo as f32 / per_unit - info.min).abs() < 1e-4, "{dial}");
            assert!((hi as f32 / per_unit - info.max).abs() < 1e-4, "{dial}");
        }
        assert!(seen.iter().all(|s| *s));
        assert_eq!(
            piano_text(prowave_engine::epiano::dial::TREMOLO_RATE, 55),
            "5.5 Hz"
        );
        assert_eq!(
            piano_text(prowave_engine::epiano::dial::LEVEL, -4),
            "-2.0 dB"
        );
        assert_eq!(piano_text(prowave_engine::epiano::dial::BARK, 50), "50 %");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_gain_and_fades_read_like_logic() {
        assert_eq!(gain_text(0.0), "0 dB");
        assert_eq!(gain_text(-3.5), "-3.5 dB");
        assert_eq!(gain_text(2.0), "+2.0 dB");
        assert_eq!(fade_text(0.0, 120.0), "0");
        assert_eq!(fade_text(1.0, 120.0), "500 ms", "a beat at 120 bpm");
    }

    #[test]
    fn a_soundfont_setting_names_its_file_and_says_when_it_is_missing() {
        let sf = SoundFontUse {
            path: "/nonexistent/GeneralMIDI.sf2".into(),
            bank: 0,
            program: 0,
        };
        assert!(soundfont_label(&sf).starts_with("GeneralMIDI.sf2"));
    }

    #[test]
    fn a_soundfont_track_draws_and_keeps_its_setting() {
        let mut p = Project::empty();
        p.tracks.clear();
        let mut t = crate::model::Track::new("Organ", TrackKind::Instrument);
        t.soundfont = Some(SoundFontUse {
            path: "/nonexistent/GeneralMIDI.sf2".into(),
            bank: 0,
            program: 19,
        });
        p.tracks.push(t);
        p.selected_track = 0;
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(360.0, 900.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        assert_eq!(
            p.tracks[0].soundfont.as_ref().map(|s| s.program),
            Some(19),
            "drawing the row changes nothing"
        );
    }

    #[test]
    fn an_electric_piano_track_draws_its_dials_and_keeps_them() {
        let mut p = Project::empty();
        p.tracks.clear();
        let mut t = crate::model::Track::new("Wurli", TrackKind::Instrument);
        let mut dials = prowave_engine::epiano::defaults();
        dials[prowave_engine::epiano::dial::BARK] = 0.8;
        t.epiano = Some(crate::model::EPianoUse { params: dials });
        p.tracks.push(t);
        p.selected_track = 0;
        let mut s = UiState::new();
        let meters = Meters::default();
        let mut h = crate::ui_test::Harness::new(360.0, 900.0);
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
        }
        assert_eq!(
            p.tracks[0].epiano,
            Some(crate::model::EPianoUse { params: dials }),
            "drawing the dials changes nothing"
        );
    }

    #[test]
    fn a_sampler_track_draws_its_rows_and_keeps_its_setting_and_the_helpers_name_things() {
        use crate::model::SamplerUse;
        use crate::sampler_load::SamplerSource;
        assert_eq!(key_name(60), "C3");
        assert_eq!(key_name(69), "A3");
        assert_eq!(key_name(0), "C-2");
        assert_eq!(key_name(127), "G8");
        assert_eq!(
            sampler_text(prowave_engine::sampler::dial::LEVEL, -5),
            "-2.5 dB"
        );
        assert_eq!(
            sampler_text(prowave_engine::sampler::dial::RELEASE, 80),
            "80 ms"
        );
        for (dial, _, per_unit, (lo, hi)) in SAMPLER_ROWS {
            let info = prowave_engine::sampler::DIALS[dial];
            assert!((lo as f32 / per_unit - info.min).abs() < 1e-4, "{dial}");
            assert!((hi as f32 / per_unit - info.max).abs() < 1e-4, "{dial}");
        }
        for source in [
            SamplerSource::Audio {
                path: "/s/pad.wav".into(),
                root: 60,
                looped: false,
            },
            SamplerSource::Sfz("/s/kit.sfz".into()),
        ] {
            let mut p = Project::empty();
            p.tracks.clear();
            let mut t = crate::model::Track::new("Samples", TrackKind::Instrument);
            t.sampler = Some(SamplerUse::new(source));
            let before = t.sampler.clone();
            p.tracks.push(t);
            p.selected_track = 0;
            let mut s = UiState::new();
            let meters = Meters::default();
            let mut h = crate::ui_test::Harness::new(360.0, 900.0);
            for _ in 0..3 {
                h.frame(vec![], |ui| show(ui, &mut p, &mut s, &meters));
            }
            assert_eq!(
                p.tracks[0].sampler, before,
                "drawing the rows changes nothing"
            );
        }
    }
}
