//! The zone and group editor (Logic: the Mapping view of Sampler): the groups, the zone map,
//! the list of zones and the settings of the picked zone, with its velocity layers and round
//! robin takes.

use gpui::{div, App, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_studio::inspector::instrument::AUDIO_TYPES;
use prowave_studio::inspector::number::note_name;
use prowave_studio::instruments::map_view::{apply, black, press, Axis, KEYBOARD_H, KEY_W, MAP_H};
use prowave_studio::instruments::mapping::Mapping;
use prowave_studio::instruments::quick_window::Host;
use prowave_studio::instruments::sampler_window::keep;
use prowave_studio::instruments::sound_rows::GROUP;
use prowave_studio::instruments::zone_ops::{Edit, ACTIONS};
use prowave_studio::instruments::zone_view::{add_group, can_add_group, remove_group, summary};
use prowave_studio::instruments::{hold_key, stop_key, State as Instruments};
use prowave_studio::native_popup::Item;
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, hex, PadEvent};

use super::follow::State;
use super::pads::{self, gesture};
use super::parts::{self, line, strong, weak};
use super::sampler::{edit_sampler, key};
use super::zone_detail;
use crate::shell::canvas::{alpha, Area, Canvas};
use crate::shell::{Look, Shell, ShellPanel};

const WIDTH: f32 = 128.0 * KEY_W;

/// Changes the zones shown in the Sampler window of `track`, and keeps them in the instrument
/// if that changed them.
pub(super) fn edit_zones(
    session: &mut Session,
    track: usize,
    change: impl FnOnce(&mut Mapping, &mut Instruments),
) {
    edit_sampler(session, Host::Track(track), |sampler, s| {
        let Ok(zones) = s.instruments.editor.zones(sampler) else {
            return;
        };
        let mut edited = (*zones).clone();
        change(&mut edited, &mut s.instruments);
        if edited != *zones {
            keep(sampler, edited);
        }
    });
}

pub(super) fn view(
    look: &Look,
    track: usize,
    mapping: &Mapping,
    state: &State,
    panel: &ShellPanel,
    cx: &App,
) -> gpui::Div {
    let editor = &look.view().instruments.editor;
    let group = editor.group.min(mapping.groups.len().saturating_sub(1));
    let picked = editor.zone.filter(|&z| z < mapping.zones.len());
    let host = Host::Track(track);
    let actions = parts::combo(
        &look.shell,
        key(host, "edit"),
        tr("Edit"),
        90.0,
        |_| {
            let line = |(i, a): (usize, &(&str, &str, _))| Item::action(tr(a.1), i);
            ACTIONS.iter().enumerate().map(line).collect()
        },
        move |session, i| {
            let Some(&(_, _, action)) = ACTIONS.get(i) else {
                return;
            };
            edit_zones(session, track, |mapping, state| {
                action(&mut Edit {
                    mapping,
                    group: &mut state.editor.group,
                    zone: &mut state.editor.zone,
                    clip: &mut state.zone_clip,
                    error: &mut state.error,
                });
            });
        },
    );
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(8.0))
        .child(line().child(actions))
        .child(
            line()
                .items_start()
                .child(groups(look, track, mapping, group, state, panel, cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(map(look, track, mapping, group, picked))
                        .child(keyboard(look, track)),
                ),
        )
        .child(
            line()
                .items_start()
                .child(zone_list(look, track, mapping, group, picked, state, cx))
                .child(zone_detail::detail(look, track, mapping, picked)),
        )
}

/// The groups, and the picked group's offsets.
fn groups(
    look: &Look,
    track: usize,
    mapping: &Mapping,
    group: usize,
    state: &State,
    panel: &ShellPanel,
    cx: &App,
) -> gpui::Div {
    let host = Host::Track(track);
    let rows = mapping
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| {
            parts::choice_row(
                look,
                key(host, format!("group{i}")),
                g.name.clone(),
                i == group,
                move |session| session.ui.instruments.editor.group = i,
            )
        })
        .collect();
    let add = parts::push(look, key(host, "group-add"), "+", move |session| {
        edit_zones(session, track, |mapping, state| {
            add_group(mapping, &mut state.editor.group);
        });
    })
    .disabled(!can_add_group(mapping));
    let remove = parts::push(look, key(host, "group-remove"), "−", move |session| {
        edit_zones(session, track, |mapping, state| {
            remove_group(mapping, &mut state.editor.group);
        });
    })
    .disabled(mapping.groups.len() <= 1);
    let column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .w(dp(180.0))
        .child(strong(tr("Groups")))
        .child(parts::picker(
            look.theme,
            "sampler-groups",
            &state.groups,
            70.0,
            rows,
            cx,
        ))
        .child(line().child(add).child(remove));
    let Some(g) = mapping.groups.get(group) else {
        return column;
    };
    let name = panel.fields.get(1).map(|(field, _)| field.clone());
    let sliders = GROUP.iter().enumerate().map(|(n, row)| {
        let at = row.at;
        let value = row.get(g);
        let id = key(host, format!("group-slider{n}"));
        let slider =
            prowave_ui_kit::Slider::new(id, value, prowave_ui_kit::Taper::linear(row.min, row.max))
                .width(100.0)
                .label(tr(row.name))
                .on_edit(parts::held(&look.shell, move |session, v| {
                    edit_zones(session, track, |mapping, state| {
                        if let Some(g) = mapping.groups.get_mut(state.editor.group) {
                            *at(g) = v;
                        }
                    });
                }));
        div()
            .flex()
            .flex_col()
            .child(line().child(tr(row.name)).child(weak(
                look.theme,
                parts::figure(value, row.min, row.max, row.unit),
            )))
            .child(slider)
    });
    let mute = parts::check(
        look,
        key(host, "group-mute"),
        tr("Mute"),
        g.mute,
        move |session, on| {
            edit_zones(session, track, |mapping, state| {
                if let Some(g) = mapping.groups.get_mut(state.editor.group) {
                    g.mute = on;
                }
            });
        },
    );
    column.children(name).children(sliders).child(mute)
}

/// The zones across the keys and velocities, those of the group bright.
fn map(
    look: &Look,
    track: usize,
    mapping: &Mapping,
    group: usize,
    picked: Option<usize>,
) -> gpui::Div {
    let axis = Axis {
        left: 0.0,
        top: 0.0,
        height: MAP_H,
    };
    let zones: Vec<([f32; 4], usize, f32)> = mapping
        .zones
        .iter()
        .enumerate()
        .map(|(i, z)| {
            let shade = if picked == Some(i) {
                0
            } else if z.group == group {
                1
            } else {
                2
            };
            (axis.zone(z), shade, axis.x(z.root_key) + KEY_W / 2.0)
        })
        .collect();
    let paint = move |c: &mut Canvas| {
        c.round(Area::new(0.0, 0.0, WIDTH, MAP_H), 2.0, hex(0x1c1f24));
        for octave in (0..128u8).step_by(12) {
            let x = axis.x(octave);
            c.rect(Area::new(x, 0.0, 1.0, MAP_H), hex(0x333333));
            c.text(x + 2.0, 8.0, 9.0, hex(0x777777), &note_name(octave));
        }
        for &([l, t, r, b], shade, root) in &zones {
            let area = Area::new(l, t, r - l, b - t);
            let fill = match shade {
                0 => alpha(hex(0xff9f40), 0.43),
                1 => alpha(hex(0x5b8dd9), 0.35),
                _ => alpha(hex(0x808080), 0.16),
            };
            c.round(area, 2.0, fill);
            c.outline(area, 2.0, 1.0, hex(0xc0c0c0));
            // The root key.
            c.rect(Area::new(root, t, 1.0, b - t), alpha(hex(0xffffff), 0.24));
        }
    };
    let on = gesture(&look.shell, move |session, event| {
        if let PadEvent::Up { .. } = event {
            session.ui.instruments.editor.drag = None;
            return;
        }
        edit_zones(session, track, |mapping, state| {
            let editor = &mut state.editor;
            match *event {
                PadEvent::Down { at, .. } => {
                    editor.drag = press(mapping, editor.group, &mut editor.zone, &axis, at);
                }
                PadEvent::Drag { at, .. } => {
                    if let Some(drag) = &editor.drag {
                        if let Some(z) = mapping.zones.get_mut(drag.zone) {
                            apply(z, drag, axis.at(at));
                        }
                    }
                }
                _ => {}
            }
        });
    });
    pads::surface("sampler-map".into(), (WIDTH, MAP_H), paint, on)
}

/// The keyboard under the map: pressing a key plays it on track `track`.
fn keyboard(look: &Look, track: usize) -> gpui::Div {
    let held = look.view().instruments.held;
    let paint = move |c: &mut Canvas| {
        for key in 0..128u8 {
            let area = Area::new(f32::from(key) * KEY_W + 0.5, 0.0, KEY_W - 1.0, KEYBOARD_H);
            let color = if held == Some(key) {
                hex(0x5b8dd9)
            } else if black(key) {
                hex(0x222222)
            } else {
                hex(0xe0e0e0)
            };
            c.round(area, 1.0, color);
        }
    };
    let on = gesture(&look.shell, move |session, event| match *event {
        PadEvent::Down { at, .. } | PadEvent::Drag { at, .. } => {
            let key = (at.0 / KEY_W).floor().clamp(0.0, 127.0) as u8;
            hold_key(&mut session.ui, track, key, 100);
        }
        PadEvent::Up { .. } => stop_key(&mut session.ui),
        PadEvent::Secondary { .. } => {}
    });
    pads::surface("sampler-keys".into(), (WIDTH, KEYBOARD_H), paint, on)
}

/// The zones of the group, one line each, and the button that adds files.
fn zone_list(
    look: &Look,
    track: usize,
    mapping: &Mapping,
    group: usize,
    picked: Option<usize>,
    state: &State,
    cx: &App,
) -> gpui::Div {
    let host = Host::Track(track);
    let add = parts::button(key(host, "add-samples"), tr("Add Samples…")).on_click(look.on_shell(
        move |shell: &mut Shell, window, cx| {
            shell.pick_many(
                AUDIO_TYPES,
                move |shell, files| {
                    edit_zones(&mut shell.session, track, |mapping, state| {
                        let added = mapping.add_files(&files, state.editor.group);
                        state.editor.zone = Some(added.start).filter(|z| *z < mapping.zones.len());
                    });
                },
                window,
                cx,
            );
        },
    ));
    let rows = mapping
        .zones
        .iter()
        .enumerate()
        .filter(|(_, z)| z.group == group)
        .map(|(i, z)| {
            parts::choice_row(
                look,
                key(host, format!("zone{i}")),
                summary(z),
                picked == Some(i),
                move |session| session.ui.instruments.editor.zone = Some(i),
            )
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .w(dp(300.0))
        .child(line().child(strong(tr("Zones"))).child(add))
        .child(parts::picker(
            look.theme,
            "sampler-zones",
            &state.zone_list,
            190.0,
            rows,
            cx,
        ))
}
