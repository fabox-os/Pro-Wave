//! The zone and group editor (Logic: the Mapping view of Sampler): the groups, the zone map,
//! the list of zones and the settings of the picked zone, with its velocity layers and round
//! robin takes.

use egui::{Color32, Ui};
use prowave_engine::sampler::{CcRange, LoopMode};

use super::common::{pick_audio, pick_audio_files, slider};
use super::map_view;
use super::mapping::{Group, Mapping, ZoneDef, MAX_GROUPS};
use super::zone_ops::{Edit, ACTIONS};
use crate::drum_machine_ui::key_name;
use crate::i18n::tr;
use crate::UiState;

fn loop_name(mode: LoopMode) -> &'static str {
    match mode {
        LoopMode::NoLoop => "No Loop",
        LoopMode::OneShot => "One Shot",
        LoopMode::Continuous => "Continuous Loop",
        LoopMode::Sustain => "Loop While Held",
    }
}

/// The names [`loop_name`] can show (for the translations' test).
#[cfg(test)]
pub const LOOP_NAMES: [&str; 4] = ["No Loop", "One Shot", "Continuous Loop", "Loop While Held"];

pub fn show(ui: &mut Ui, mapping: &mut Mapping, s: &mut UiState, track: usize) {
    edit_menu(ui, mapping, s);
    let editor = &mut s.instruments.editor;
    editor.group = editor.group.min(mapping.groups.len().saturating_sub(1));
    if editor.zone.is_some_and(|z| z >= mapping.zones.len()) {
        editor.zone = None;
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(170.0);
            groups(ui, mapping, &mut s.instruments.editor.group);
        });
        ui.add_space(8.0);
        ui.vertical(|ui| {
            let editor = &mut s.instruments.editor;
            map_view::show(
                ui,
                mapping,
                editor.group,
                &mut editor.zone,
                &mut editor.drag,
            );
            map_view::keyboard(ui, s, track);
        });
    });
    let editor = &mut s.instruments.editor;
    ui.separator();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(300.0);
            list(ui, mapping, editor.group, &mut editor.zone);
        });
        ui.add_space(8.0);
        ui.vertical(|ui| detail(ui, mapping, &mut editor.zone));
    });
}

/// The Edit menu: everything the Sampler's key commands do to zones and groups.
fn edit_menu(ui: &mut Ui, mapping: &mut Mapping, s: &mut UiState) {
    let state = &mut s.instruments;
    ui.menu_button(tr("Edit"), |ui| {
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                for (_, title, action) in ACTIONS {
                    if ui.button(tr(title)).clicked() {
                        action(&mut Edit {
                            mapping,
                            group: &mut state.editor.group,
                            zone: &mut state.editor.zone,
                            clip: &mut state.zone_clip,
                            error: &mut state.error,
                        });
                        ui.close();
                    }
                }
            });
    });
}

/// The groups, and the picked group's offsets.
fn groups(ui: &mut Ui, mapping: &mut Mapping, group: &mut usize) {
    ui.strong(tr("Groups"));
    egui::ScrollArea::vertical()
        .id_salt("sampler_groups")
        .max_height(70.0)
        .show(ui, |ui| {
            for (i, g) in mapping.groups.iter().enumerate() {
                ui.selectable_value(group, i, &g.name);
            }
        });
    ui.horizontal(|ui| {
        let room = mapping.groups.len() < MAX_GROUPS;
        if ui.add_enabled(room, egui::Button::new("+")).clicked() {
            let name = format!("{} {}", tr("Group"), mapping.groups.len() + 1);
            mapping.groups.push(Group::new(&name));
            *group = mapping.groups.len() - 1;
        }
        let spare = mapping.groups.len() > 1;
        if ui.add_enabled(spare, egui::Button::new("−")).clicked() {
            mapping.remove_group(*group);
            *group = group.saturating_sub(1);
        }
    });
    let Some(g) = mapping.groups.get_mut(*group) else {
        return;
    };
    ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(160.0));
    egui::Grid::new("sampler_group")
        .num_columns(2)
        .show(ui, |ui| {
            slider(
                ui,
                tr("Volume"),
                &mut g.volume_db,
                -60.0..=12.0,
                " dB",
                false,
            );
            slider(ui, tr("Pan"), &mut g.pan, -1.0..=1.0, "", false);
            slider(
                ui,
                tr("Tune"),
                &mut g.tune_cents,
                -1200.0..=1200.0,
                " ct",
                false,
            );
            slider(
                ui,
                tr("Cutoff Offset"),
                &mut g.cutoff_oct,
                -5.0..=5.0,
                " oct",
                false,
            );
            ui.label(tr("Mute"));
            ui.checkbox(&mut g.mute, "");
            ui.end_row();
        });
}

/// The zones of the group, one line each, and the button that adds files.
fn list(ui: &mut Ui, mapping: &mut Mapping, group: usize, zone: &mut Option<usize>) {
    ui.horizontal(|ui| {
        ui.strong(tr("Zones"));
        if ui.button(tr("Add Samples…")).clicked() {
            let files = pick_audio_files();
            if !files.is_empty() {
                let added = mapping.add_files(&files, group);
                *zone = Some(added.start).filter(|z| *z < mapping.zones.len());
            }
        }
    });
    egui::ScrollArea::vertical()
        .id_salt("sampler_zones")
        .max_height(190.0)
        .show(ui, |ui| {
            for (i, z) in mapping.zones.iter().enumerate() {
                if z.group != group {
                    continue;
                }
                if ui.selectable_label(*zone == Some(i), summary(z)).clicked() {
                    *zone = Some(i);
                }
            }
        });
}

/// A zone in one line: file, keys, velocities and its turn in the round robin.
fn summary(z: &ZoneDef) -> String {
    let mut text = format!(
        "{}  {}–{}  v{}–{}",
        z.name(),
        key_name(z.key_low),
        key_name(z.key_high),
        z.vel_low,
        z.vel_high
    );
    if z.seq_length > 1 {
        text.push_str(&format!("  RR {}/{}", z.seq_position, z.seq_length));
    }
    text
}

fn key_value(ui: &mut Ui, label: &str, key: &mut u8) {
    ui.label(label);
    ui.add(
        egui::DragValue::new(key)
            .range(0..=127)
            .custom_formatter(|v, _| key_name(v as u8)),
    );
}

/// The settings of the picked zone.
fn detail(ui: &mut Ui, mapping: &mut Mapping, zone: &mut Option<usize>) {
    let Some(i) = zone.filter(|&i| i < mapping.zones.len()) else {
        ui.label(tr("Select a zone to edit it."));
        return;
    };
    let mut remove = false;
    ui.horizontal(|ui| {
        let z = &mapping.zones[i];
        ui.strong(z.name());
        if crate::sampler_load::error(&z.path).is_some() {
            ui.colored_label(Color32::from_rgb(0xe0, 0x70, 0x60), tr("missing"));
        }
    });
    ui.horizontal(|ui| {
        if ui.button(tr("Replace Sample…")).clicked() {
            if let Some(path) = pick_audio() {
                let z = &mut mapping.zones[i];
                z.path = path;
                (z.start, z.end, z.loop_start, z.loop_end) = (0, 0, 0, 0);
            }
        }
        if ui.button(tr("Add Round Robin Take…")).clicked() {
            if let Some(path) = pick_audio() {
                *zone = mapping.add_round_robin(i, path).or(*zone);
            }
        }
        if ui.button(tr("Split Velocity Layer…")).clicked() {
            if let Some(path) = pick_audio() {
                *zone = mapping.split_velocity(i, path).or(*zone);
            }
        }
        remove = ui.button(tr("Remove Zone")).clicked();
    });
    if remove {
        mapping.remove_zone(i);
        *zone = None;
        return;
    }
    let groups: Vec<String> = mapping.groups.iter().map(|g| g.name.clone()).collect();
    let z = &mut mapping.zones[i];
    ui.columns(3, |columns| {
        keys_and_level(&mut columns[0], z, &groups);
        playback(&mut columns[1], z);
        envelope(&mut columns[2], z);
    });
    if z.key_high < z.key_low {
        z.key_high = z.key_low;
    }
    if z.vel_high < z.vel_low {
        z.vel_high = z.vel_low;
    }
    z.seq_position = z.seq_position.clamp(1, z.seq_length.max(1));
}

fn keys_and_level(ui: &mut Ui, z: &mut ZoneDef, groups: &[String]) {
    egui::Grid::new("sampler_zone_keys")
        .num_columns(2)
        .show(ui, |ui| {
            key_value(ui, tr("Root Key"), &mut z.root_key);
            ui.end_row();
            key_value(ui, tr("Low Key"), &mut z.key_low);
            ui.end_row();
            key_value(ui, tr("High Key"), &mut z.key_high);
            ui.end_row();
            ui.label(tr("Velocity"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut z.vel_low).range(0..=127));
                ui.add(egui::DragValue::new(&mut z.vel_high).range(0..=127));
            });
            ui.end_row();
            ui.label(tr("Tune"));
            ui.add(
                egui::DragValue::new(&mut z.tune_cents)
                    .range(-2400.0..=2400.0)
                    .suffix(" ct"),
            );
            ui.end_row();
            ui.label(tr("Volume"));
            ui.add(
                egui::DragValue::new(&mut z.volume_db)
                    .range(-96.0..=24.0)
                    .suffix(" dB"),
            );
            ui.end_row();
            ui.label(tr("Pan"));
            ui.add(
                egui::DragValue::new(&mut z.pan)
                    .speed(0.01)
                    .range(-1.0..=1.0),
            );
            ui.end_row();
            ui.label(tr("Key Tracking"));
            ui.checkbox(&mut z.pitch_track, "");
            ui.end_row();
            ui.label(tr("Group"));
            egui::ComboBox::from_id_salt("sampler_zone_group")
                .selected_text(groups.get(z.group).map_or("", |g| g.as_str()))
                .show_ui(ui, |ui| {
                    for (i, g) in groups.iter().enumerate() {
                        ui.selectable_value(&mut z.group, i, g);
                    }
                });
            ui.end_row();
        });
}

fn frames_value(ui: &mut Ui, label: &str, v: &mut u32) {
    ui.label(label);
    ui.add(egui::DragValue::new(v).speed(100.0));
    ui.end_row();
}

fn playback(ui: &mut Ui, z: &mut ZoneDef) {
    egui::Grid::new("sampler_zone_playback")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(tr("Loop"));
            egui::ComboBox::from_id_salt("sampler_zone_loop")
                .selected_text(tr(loop_name(z.loop_mode)))
                .show_ui(ui, |ui| {
                    for mode in [
                        LoopMode::NoLoop,
                        LoopMode::OneShot,
                        LoopMode::Continuous,
                        LoopMode::Sustain,
                    ] {
                        ui.selectable_value(&mut z.loop_mode, mode, tr(loop_name(mode)));
                    }
                });
            ui.end_row();
            frames_value(ui, tr("Sample Start"), &mut z.start);
            frames_value(ui, tr("Sample End"), &mut z.end);
            frames_value(ui, tr("Loop Start"), &mut z.loop_start);
            frames_value(ui, tr("Loop End"), &mut z.loop_end);
            ui.label(tr("Reverse"));
            ui.checkbox(&mut z.reverse, "");
            ui.end_row();
            ui.label(tr("Round Robin"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut z.seq_position).range(1..=z.seq_length.max(1)));
                ui.label("/");
                ui.add(egui::DragValue::new(&mut z.seq_length).range(1..=32));
            });
            ui.end_row();
            ui.label(tr("Controller"));
            ui.horizontal(|ui| controller(ui, z));
            ui.end_row();
            ui.label(tr("Choke Group"));
            ui.add(egui::DragValue::new(&mut z.choke));
            ui.end_row();
            ui.label(tr("Choked By"));
            ui.add(egui::DragValue::new(&mut z.off_by));
            ui.end_row();
        });
}

fn envelope(ui: &mut Ui, z: &mut ZoneDef) {
    egui::Grid::new("sampler_zone_env")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, v, max) in [
                (tr("Attack"), &mut z.attack, 10.0),
                (tr("Hold"), &mut z.hold, 10.0),
                (tr("Decay"), &mut z.decay, 30.0),
                (tr("Sustain"), &mut z.sustain, 1.0),
                (tr("Release"), &mut z.release, 30.0),
            ] {
                ui.label(label);
                ui.add(egui::DragValue::new(v).speed(0.01).range(0.0..=max));
                ui.end_row();
            }
        });
}

/// The controller range the zone needs to sound (the sustain pedal is 64).
fn controller(ui: &mut Ui, z: &mut ZoneDef) {
    let mut on = z.cc.is_some();
    if ui.checkbox(&mut on, "").changed() {
        z.cc = on.then_some(CcRange {
            number: 64,
            low: 64,
            high: 127,
        });
    }
    let Some(cc) = &mut z.cc else {
        return;
    };
    ui.add(
        egui::DragValue::new(&mut cc.number)
            .range(0..=127)
            .prefix("CC "),
    );
    ui.add(egui::DragValue::new(&mut cc.low).range(0..=127));
    ui.add(egui::DragValue::new(&mut cc.high).range(0..=127));
}
