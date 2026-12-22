//! The track stack of a Drum Machine in the Mixer (Logic: the strips of Drum Machine Designer's
//! summing stack). A triangle on the track's strip opens a strip for every pad that has a sound:
//! its insert effects, sends, pan, level, mute and solo, with the meter of the pad. The pads sum
//! into the track's strip, whose fader, inserts and sends act on all of them.

use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Ui};
use prowave_engine::drum_machine::{PadKind, PadSend, PADS};

use super::*;
use crate::drum_pad_fx::{self, Target};
use crate::drum_pad_ui::pick_effect;
use crate::native_popup::Item;

/// The most buses a pad's send menu lists.
const MENU_BUSES: u16 = 32;

/// What one column of the Mixer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Column {
    Strip(StripKey),
    /// Pad `1` of the Drum Machine on track `0`.
    Pad(usize, usize),
}

/// The strips of `keys`, each open Drum Machine followed by its pads.
pub(super) fn columns(p: &Project, keys: &[StripKey], open: &[usize]) -> Vec<Column> {
    let mut all = Vec::with_capacity(keys.len());
    for &key in keys {
        all.push(Column::Strip(key));
        let StripKey::Track(t) = key else { continue };
        let kit = p.tracks.get(t).and_then(|t| t.drums.as_ref());
        if let Some(kit) = kit.filter(|_| open.contains(&t)) {
            all.extend(
                (0..PADS)
                    .filter(|&i| kit.pads[i].settings.kind != PadKind::Empty)
                    .map(|i| Column::Pad(t, i)),
            );
        }
    }
    all
}

/// Audio FX rows the pad strips need (their inserts and one empty slot).
pub(super) fn fx_rows(p: &Project, columns: &[Column]) -> usize {
    columns
        .iter()
        .filter_map(|c| match c {
            Column::Pad(t, i) => Some(p.tracks.get(*t)?.drums.as_ref()?.pads[*i].inserts.len() + 1),
            Column::Strip(_) => None,
        })
        .max()
        .unwrap_or(0)
}

/// The triangle that opens and closes the stack, on the strip of a track with a Drum Machine.
pub(super) fn disclosure(
    ui: &Ui,
    g: &Painter,
    strip: Rect,
    key: StripKey,
    p: &Project,
    s: &mut UiState,
    r: &Rows,
) {
    let StripKey::Track(t) = key else { return };
    let (Some(icon_top), true) = (r.icon, p.tracks.get(t).is_some_and(|t| t.drums.is_some()))
    else {
        return;
    };
    let at = Rect::from_center_size(pos2(strip.left() + 13.0, icon_top + 12.0), vec2(18.0, 18.0));
    let open = &mut s.instruments.pad_stacks;
    let shown = open.contains(&t);
    let resp = ui
        .interact(at, id("pad_stack", t), Sense::click())
        .on_hover_text(tr("Show or hide the strips of the pads"));
    if resp.clicked() {
        if shown {
            open.retain(|&x| x != t);
        } else {
            open.push(t);
        }
    }
    let c = at.center();
    let points = if shown {
        [
            c + vec2(-5.0, -3.0),
            c + vec2(5.0, -3.0),
            c + vec2(0.0, 4.0),
        ]
    } else {
        [
            c + vec2(-3.0, -5.0),
            c + vec2(4.0, 0.0),
            c + vec2(-3.0, 5.0),
        ]
    };
    g.add(egui::Shape::convex_polygon(
        points.to_vec(),
        if resp.hovered() { Color32::WHITE } else { TEXT },
        egui::Stroke::NONE,
    ));
}

/// The send menu of a pad: no bus, or one of the first buses.
fn bus_items(now: u16) -> Vec<Item<u16>> {
    let mut items = vec![Item::checked(tr("None"), now == 0, 0)];
    items.extend(
        (1..=MENU_BUSES).map(|b| Item::checked(trf("Bus {}", &[&b.to_string()]), now == b, b)),
    );
    items
}

/// The strip of pad `pad` of the Drum Machine on track `t`.
#[allow(clippy::too_many_arguments)]
pub(super) fn strip(
    ui: &Ui,
    g: &Painter,
    rect: Rect,
    p: &mut Project,
    s: &mut UiState,
    (t, pad): (usize, usize),
    r: &Rows,
) {
    let Some(track) = p.tracks.get(t) else { return };
    let color = track.color;
    let main = track.name.clone();
    let Some(kit) = track.drums.clone() else {
        return;
    };
    let mut edited = kit.clone();
    let uid = |part: &str, k: usize| id("pad_strip", (t, pad, part.to_string(), k));
    let selected = s.drum_pad == pad && s.show_drum_machine == Some(t);
    let inactive = edited.pads[pad].settings.mute;
    g.rect_filled(rect, 2.0, if selected { STRIP_SEL } else { STRIP_BG });
    let inner_w = rect.width() - 8.0;
    let sx = rect.left() + 4.0;
    let row = |y: f32, h: f32| Rect::from_min_size(pos2(sx, y), vec2(inner_w, h));

    slot(
        g,
        row(r.setting, 16.0),
        &trf("Pad {}", &[&(pad + 1).to_string()]),
        SLOT_GRAY,
        TEXT,
    );
    // The instrument slot: the pad's sound. It opens the pad's Quick Sampler, or for a
    // synthesized drum the Drum Machine window on that pad.
    let sample = edited.pads[pad].settings.kind == PadKind::Sample;
    let name = if sample {
        tr("Q-Sampler").to_string()
    } else {
        edited.pad_label(pad)
    };
    let input = row(r.input, 16.0);
    slot(g, input, &name, PLUGIN_BLUE, Color32::WHITE);
    if ui
        .interact(input, uid("sound", 0), Sense::click())
        .clicked()
    {
        s.drum_pad = pad;
        if sample {
            crate::instruments::pad_quick::open(s, t, pad);
        } else {
            s.show_drum_machine = Some(t);
        }
    }

    let mut remove = None;
    for k in 0..r.fx_rows {
        let rr = row(r.fx + k as f32 * 17.0, 15.0);
        let count = edited.pads[pad].inserts.len();
        if let Some(insert) = edited.pads[pad].inserts.get_mut(k) {
            let fill = if insert.bypass {
                PLUGIN_OFF
            } else {
                PLUGIN_BLUE
            };
            slot(g, rr, &insert.label(), fill, Color32::WHITE);
            let left = Rect::from_min_max(rr.min, pos2(rr.left() + 14.0, rr.bottom()));
            let power = ui.interact(left, uid("power", k), Sense::click());
            if power.clicked() {
                insert.bypass = !insert.bypass;
            }
            let rest = Rect::from_min_max(pos2(left.right(), rr.top()), rr.max);
            let open = ui.interact(rest, uid("open", k), Sense::click());
            if open.clicked() {
                drum_pad_fx::open(
                    s,
                    Target {
                        track: t,
                        pad,
                        slot: k,
                    },
                );
            }
            let picked =
                crate::native_popup::context_menu(&open, || vec![Item::action(tr("Remove"), ())]);
            if picked.is_some() {
                remove = Some(k);
            }
        } else if k == count && count < crate::drum_kit::MAX_PAD_INSERTS {
            slot(g, rr, "", SLOT_EMPTY, TEXT);
            let add = ui.interact(rr, uid("add", k), Sense::click());
            if add.hovered() {
                hover_popup(g, rr, tr("Audio FX"));
            }
            if let Some(insert) = pick_effect(&add, &mut s.mixer) {
                edited.pads[pad].inserts.push(insert);
            }
        }
    }
    if let Some(k) = remove {
        edited.pads[pad].inserts.remove(k);
        s.instruments.pad_fx = None;
    }

    // Sends: click for the bus, drag up or down for the level.
    let st = &mut edited.pads[pad].settings;
    for (k, send) in st.sends.iter_mut().enumerate().take(r.send_rows) {
        let rr = row(r.sends + k as f32 * 17.0, 16.0);
        let resp = ui.interact(rr, uid("send", k), Sense::click_and_drag());
        if send.bus == 0 {
            slot(g, rr, "", SLOT_EMPTY, TEXT);
        } else {
            let text = format!(
                "{} {:.0}%",
                trf("Bus {}", &[&send.bus.to_string()]),
                send.level * 100.0
            );
            slot(g, rr, &text, SLOT_GRAY, TEXT);
        }
        if resp.dragged() && send.bus != 0 {
            send.level = (send.level - resp.drag_delta().y * 0.01).clamp(0.0, 1.0);
        }
        if let Some(bus) = crate::native_popup::menu(&resp, || bus_items(send.bus)) {
            *send = PadSend {
                bus,
                level: if send.bus == 0 { 0.7 } else { send.level },
            };
        }
    }
    // Where it goes: into the track's own strip.
    slot(g, row(r.output, 16.0), &main, SLOT_GRAY, TEXT_DIM);

    let pan_c = pos2(rect.center().x, r.pan + 12.0);
    let moved = pan_knob(ui, g, pan_c, uid("pan", 0), st.pan, true, false);
    if let Some(value) = moved.value {
        st.pan = value;
    }

    let db_r = Rect::from_min_size(pos2(sx, r.db), vec2(inner_w, 14.0));
    slot(
        g,
        db_r,
        &format!("{:.1}", st.level_db),
        Color32::from_gray(0x24),
        TEXT,
    );
    let name_h = 22.0;
    let fader_area = Rect::from_min_max(
        pos2(sx, r.fader_top),
        pos2(rect.right() - 4.0, rect.bottom() - 26.0 - name_h),
    );
    let peaks = crate::drum_kit::meters(t).map_or((0.0, 0.0), |m| m.take(pad));
    let moved = fader_and_meter(
        ui,
        g,
        fader_area,
        uid("fader", 0),
        st.level_db,
        true,
        peaks,
        inactive,
        volume_text,
    );
    if let Some(db) = moved.value {
        st.level_db = db.clamp(-24.0, 6.0);
    }

    let by = rect.bottom() - 22.0 - name_h;
    let bw = (inner_w - 6.0) / 2.0;
    let m_r = Rect::from_min_size(pos2(sx, by), vec2(bw, 16.0));
    let s_r = Rect::from_min_size(pos2(sx + bw + 6.0, by), vec2(bw, 16.0));
    if small_button(ui, g, m_r, uid("m", 0), "M", st.mute, MUTE_ON) {
        st.mute = !st.mute;
    }
    if small_button(ui, g, s_r, uid("s", 0), "S", st.solo, SOLO_ON) {
        st.solo = !st.solo;
    }

    let name_r = Rect::from_min_max(pos2(rect.left(), rect.bottom() - name_h), rect.max);
    g.rect_filled(name_r, 2.0, color);
    let font = FontId::proportional(10.5);
    let label = elide(g, &edited.pad_label(pad), &font, name_r.width() - 6.0);
    g.text(
        name_r.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        Color32::BLACK,
    );
    if ui
        .interact(name_r, uid("name", 0), Sense::click())
        .clicked()
    {
        s.drum_pad = pad;
        s.show_drum_machine = Some(t);
    }

    if edited != kit {
        // A bus a pad newly sends to gets an Aux strip to play it.
        for (was, now) in kit.pads[pad]
            .settings
            .sends
            .iter()
            .zip(&edited.pads[pad].settings.sends)
        {
            if now.bus != 0 && was.bus != now.bus {
                p.add_aux_for_bus(now.bus);
            }
        }
        if let Some(t) = p.tracks.get_mut(t) {
            t.drums = Some(edited);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drum_kit::DrumsUse;
    use crate::model::Insert;
    use prowave_engine::FxKind;

    fn project() -> Project {
        let mut p = Project::empty();
        let mut kit = DrumsUse::new();
        kit.pads[0].inserts = vec![Insert::new(FxKind::Gate), Insert::new(FxKind::Delay)];
        p.tracks[0].drums = Some(kit);
        p
    }

    #[test]
    fn an_open_stack_adds_a_column_for_every_pad_with_a_sound() {
        let p = project();
        let keys = [StripKey::Track(0), StripKey::StereoOut];
        assert_eq!(columns(&p, &keys, &[]).len(), 2);
        let open = columns(&p, &keys, &[0]);
        let used = p.tracks[0].drums.as_ref().map_or(0, |k| {
            k.pads
                .iter()
                .filter(|x| x.settings.kind != PadKind::Empty)
                .count()
        });
        assert!(used > 30 && used < PADS, "{used}");
        assert_eq!(open.len(), 2 + used);
        assert_eq!(open[0], Column::Strip(StripKey::Track(0)));
        assert_eq!(open[1], Column::Pad(0, 0));
        assert_eq!(open[used + 1], Column::Strip(StripKey::StereoOut));
        assert_eq!(fx_rows(&p, &open), 3);
        assert_eq!(fx_rows(&p, &columns(&p, &keys, &[])), 0);
    }

    #[test]
    fn the_mixer_draws_the_pad_strips_and_the_triangle_opens_them() {
        let mut p = project();
        let mut s = UiState::new();
        let before = p.tracks[0].drums.clone();
        let mut h = crate::ui_test::Harness::new(1400.0, 700.0);
        let meters = Meters::default();
        h.settle(|ui| show(ui, &mut p, &mut s, &meters));
        s.instruments.pad_stacks = vec![0];
        h.settle(|ui| show(ui, &mut p, &mut s, &meters));
        assert_eq!(p.tracks[0].drums, before, "drawing changes nothing");
    }
}
