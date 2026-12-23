//! The interface of [`prowave_studio::menus`].
pub(crate) use prowave_studio::menus::*;

use crate::egui_edge::KeyText;
use crate::file_commands::FileCmd;
#[cfg(test)]
use crate::i18n;
#[cfg(test)]
use crate::i18n::Lang;
use crate::i18n::{tr, trf};
use crate::keys::Shortcut;
use crate::model::Project;
#[cfg(test)]
use crate::model::TrackKind;
#[cfg(test)]
use crate::undo::UndoCmd;
#[cfg(test)]
use crate::Bottom;
use egui::{pos2, vec2, Align2, Color32, FontId, Sense, Stroke};
#[cfg(test)]
use language::LANGUAGE;

/// Whether the menu bar is drawn inside the window. On macOS the menus go in the system menu
/// bar at the top of the screen instead (`native_menu`).
pub const IN_WINDOW: bool = !cfg!(target_os = "macos");

/// Colours of one menu look.
struct Look {
    bar: Color32,
    bar_text: Color32,
    menu: Color32,
    text: Color32,
    dim: Color32,
    hover: Color32,
    hover_text: Color32,
    separator: Color32,
}

const DARK: Look = Look {
    bar: Color32::from_rgb(0x3a, 0x3a, 0x3c),
    bar_text: Color32::from_rgb(0xdc, 0xdc, 0xdc),
    menu: Color32::from_rgb(0x4a, 0x4a, 0x4c),
    text: Color32::from_rgb(0xe6, 0xe6, 0xe6),
    dim: Color32::from_rgb(0x8a, 0x8a, 0x8c),
    hover: Color32::from_rgb(0x2f, 0x6f, 0xd8),
    hover_text: Color32::WHITE,
    separator: Color32::from_rgb(0x5e, 0x5e, 0x60),
};

/// macOS light menu bar and menus, as in Logic with the system in light mode.
const LIGHT: Look = Look {
    bar: Color32::from_rgb(0xf5, 0xf5, 0xf5),
    bar_text: Color32::from_rgb(0x1d, 0x1d, 0x1f),
    menu: Color32::from_rgb(0xec, 0xec, 0xec),
    text: Color32::from_rgb(0x1d, 0x1d, 0x1f),
    dim: Color32::from_rgb(0xa8, 0xa8, 0xaa),
    hover: Color32::from_rgb(0x2f, 0x7b, 0xf6),
    hover_text: Color32::WHITE,
    separator: Color32::from_rgb(0xd2, 0xd2, 0xd4),
};

fn look(light: bool) -> &'static Look {
    if light {
        &LIGHT
    } else {
        &DARK
    }
}

/// Fill for the panel behind the menu bar.
pub fn bar_fill(light: bool) -> Color32 {
    look(light).bar
}

/// The key in use for a menu entry (Key Commands).
pub(crate) fn shortcut_of(label: &str) -> Option<Shortcut> {
    crate::keys::shortcut_of(label)
}

/// One menu entry that is always enabled (the Open Recent list).
/// Height of a menu entry and size of its text, in points (macOS menus).
const ROW_H: f32 = 19.0;
const FONT: f32 = 13.0;
/// Left column (check mark) and right padding of an entry.
const CHECK_W: f32 = 22.0;
const RIGHT_PAD: f32 = 10.0;
/// Gap between an entry's title and its key command or arrow.
const KEY_GAP: f32 = 28.0;

/// Width of a menu holding `labels` (and their key commands), so it is as wide as its longest
/// entry, like a macOS menu, instead of stretching across the window.
fn menu_width(ui: &egui::Ui, labels: &[String]) -> f32 {
    let font = FontId::proportional(FONT);
    let width = |t: &str| {
        ui.painter()
            .layout_no_wrap(t.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    let (mut title, mut key) = (0.0f32, 0.0f32);
    for it in labels.iter().filter(|l| *l != "-") {
        title = title.max(width(tr(it)));
        if let Some(k) = shortcut_of(it) {
            key = key.max(width(&ui.ctx().key_text(k)));
        }
        if submenu(it).is_some() || it == "Open Recent" {
            key = key.max(8.0);
        }
    }
    let gap = if key > 0.0 { KEY_GAP } else { 12.0 };
    (CHECK_W + title + gap + key + RIGHT_PAD).max(120.0)
}

/// One entry: check-mark column, title, then the key command or a submenu arrow on the right.
fn row(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    check: bool,
    key: Option<String>,
    arrow: bool,
    look: &Look,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), sense);
    let hot = enabled && resp.hovered();
    let g = ui.painter();
    if hot {
        g.rect_filled(rect.shrink2(vec2(0.0, 1.0)), 4.0, look.hover);
    }
    let color = match (enabled, hot) {
        (false, _) => look.dim,
        (true, true) => look.hover_text,
        (true, false) => look.text,
    };
    let font = FontId::proportional(FONT);
    if check {
        g.text(
            pos2(rect.left() + 7.0, rect.center().y),
            Align2::LEFT_CENTER,
            "✔",
            FontId::proportional(11.0),
            color,
        );
    }
    g.text(
        pos2(rect.left() + CHECK_W, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font.clone(),
        color,
    );
    let right = pos2(rect.right() - RIGHT_PAD, rect.center().y);
    if arrow {
        let c = right + vec2(-3.0, 0.0);
        g.add(egui::Shape::convex_polygon(
            vec![
                c + vec2(-3.0, -4.0),
                c + vec2(3.0, 0.0),
                c + vec2(-3.0, 4.0),
            ],
            color,
            Stroke::NONE,
        ));
    } else if let Some(key) = key {
        let key_color = if hot { look.hover_text } else { look.dim };
        g.text(right, Align2::RIGHT_CENTER, key, font, key_color);
    }
    resp
}

fn separator(ui: &mut egui::Ui, look: &Look) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    let y = rect.center().y;
    ui.painter().line_segment(
        [pos2(rect.left() + 10.0, y), pos2(rect.right() - 10.0, y)],
        Stroke::new(1.0, look.separator),
    );
}

/// How a remembered project is listed: "Night Drive  (Music)", so equal names in different
/// folders can be told apart.
fn recent_label(path: &std::path::Path) -> String {
    let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("?");
    match path
        .parent()
        .and_then(|d| d.file_name())
        .and_then(|d| d.to_str())
    {
        Some(folder) => format!("{name}  ({folder})"),
        None => name.to_string(),
    }
}

/// The Open Recent submenu: the remembered projects, then Clear Menu.
fn recent_items(ui: &mut egui::Ui, s: &mut crate::UiState, look: &Look) {
    let labels: Vec<String> = s.recent.paths().iter().map(|p| recent_label(p)).collect();
    let mut sized = labels.clone();
    sized.push(tr("Clear Menu").into());
    ui.set_width(menu_width(ui, &sized));
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut picked = None;
    for (label, path) in labels.iter().zip(s.recent.paths()) {
        if row(ui, label, true, false, None, false, look).clicked() {
            picked = Some(path.clone());
        }
    }
    if !labels.is_empty() {
        separator(ui, look);
    }
    let clear = row(
        ui,
        tr("Clear Menu"),
        !labels.is_empty(),
        false,
        None,
        false,
        look,
    );
    if let Some(path) = picked {
        s.recent_pick = Some(path);
        s.file_cmd = Some(FileCmd::OpenRecent);
        ui.close();
    } else if clear.clicked() {
        s.recent.clear();
        ui.close();
    }
}

/// The entries of one menu or submenu.
fn entries(ui: &mut egui::Ui, items: &[&str], p: &mut Project, s: &mut crate::UiState) {
    let look = look(s.light_menus);
    // As in Logic, the Alternatives submenu ends with the alternatives themselves.
    let alternatives = if items.contains(&"New Alternative…") {
        p.alternatives.names()
    } else {
        Vec::new()
    };
    let mut labels: Vec<String> = items.iter().map(|it| it.to_string()).collect();
    labels.extend(alternatives.iter().cloned());
    ui.set_width(menu_width(ui, &labels));
    ui.spacing_mut().item_spacing.y = 0.0;
    for &it in items {
        if it == "-" {
            separator(ui, look);
            continue;
        }
        if it == "Open Recent" {
            let resp = row(ui, tr(it), true, false, None, true, look);
            egui::containers::menu::SubMenu::new().show(ui, &resp, |ui| recent_items(ui, s, look));
            continue;
        }
        if let Some(children) = submenu(it) {
            let on = children.iter().any(|c| enabled(c, p, s));
            let resp = row(ui, tr(it), on, false, None, true, look);
            if on {
                egui::containers::menu::SubMenu::new()
                    .show(ui, &resp, |ui| entries(ui, children, p, s));
            }
            continue;
        }
        let key = shortcut_of(it).map(|k| ui.ctx().key_text(k));
        let (on, check) = (enabled(it, p, s), checked(it, p, s));
        if row(ui, tr(it), on, check, key, false, look).clicked() {
            apply(it, p, s);
            ui.close();
        }
    }
    if !alternatives.is_empty() {
        separator(ui, look);
    }
    let current = p.alternatives.current();
    for (i, name) in alternatives.iter().enumerate() {
        let on = crate::alternatives_ui::can_switch(p, s);
        if row(ui, name, on, i == current, None, false, look).clicked() {
            crate::alternatives_ui::show_alternative(p, s, i);
            ui.close();
        }
    }
}

fn menu(ui: &mut egui::Ui, title: &str, items: &[&str], p: &mut Project, s: &mut crate::UiState) {
    let title = egui::RichText::new(tr(title)).color(look(s.light_menus).bar_text);
    ui.menu_button(title, |ui| entries(ui, items, p, s));
}

/// Style of the bar buttons and of the drop-down menus for the current look.
fn menu_style(light: bool) -> impl Fn(&mut egui::Style) + Send + Sync + 'static {
    move |style: &mut egui::Style| {
        egui::containers::menu::menu_style(style);
        let l = look(light);
        let hover_fill = if light {
            Color32::from_rgb(0xdc, 0xdc, 0xdc)
        } else {
            Color32::from_rgb(0x55, 0x55, 0x58)
        };
        let v = &mut style.visuals;
        v.window_fill = l.menu;
        v.window_stroke = Stroke::new(1.0, l.separator);
        v.menu_corner_radius = egui::CornerRadius::same(6);
        v.override_text_color = None;
        v.widgets.noninteractive.fg_stroke.color = l.text;
        v.widgets.inactive.fg_stroke.color = l.bar_text;
        v.widgets.hovered.weak_bg_fill = hover_fill;
        v.widgets.hovered.fg_stroke.color = l.bar_text;
        v.widgets.open.weak_bg_fill = hover_fill;
        v.widgets.open.fg_stroke.color = l.bar_text;
        v.widgets.active.fg_stroke.color = l.bar_text;
    }
}

/// The menu bar. Returns where its contents end, so the rest of the row can be used (on Linux
/// it holds the window buttons and moves the window, see `window_chrome`).
pub fn menu_bar(ui: &mut egui::Ui, p: &mut Project, s: &mut crate::UiState) -> f32 {
    let light = s.light_menus;
    let bar = egui::MenuBar::new()
        .style(menu_style(light))
        .config(egui::containers::menu::MenuConfig::new().style(menu_style(light)));
    bar.ui(ui, |ui| {
        ui.label(
            egui::RichText::new("Pro Wave")
                .strong()
                .color(look(light).bar_text),
        );
        for (title, items) in MENUS {
            menu(ui, title, items, p, s);
        }
        status_line(ui, p, s);
        ui.cursor().left()
    })
    .inner
}

/// Colour of the menu bar's text, for things drawn on the bar.
pub fn bar_text(light: bool) -> Color32 {
    look(light).bar_text
}

/// Whether [`status_line`] has anything to say.
pub fn has_status(p: &Project, s: &crate::UiState) -> bool {
    s.status.is_some() || p.tracks.len() > prowave_engine::MAX_TRACKS
}

/// The last error or warning, after the menus (or on its own line on macOS, where the menus
/// are in the system menu bar).
pub fn status_line(ui: &mut egui::Ui, p: &Project, s: &crate::UiState) {
    let warn = if s.light_menus {
        Color32::from_rgb(0xb0, 0x5a, 0x00)
    } else {
        Color32::from_rgb(0xff, 0xb0, 0x40)
    };
    if let Some(msg) = &s.status {
        ui.colored_label(warn, msg);
    }
    // The engine plays only its first MAX_TRACKS tracks; say so instead of failing silently.
    let max = prowave_engine::MAX_TRACKS;
    if p.tracks.len() > max {
        let text = trf(
            "Tracks {}–{} are silent (limit {})",
            &[&(max + 1), &p.tracks.len(), &max],
        );
        ui.colored_label(warn, text).on_hover_text(tr(
            "The audio engine plays up to 1024 tracks. Tracks after that are kept in the project but not played.",
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_commands::content;

    /// Everything a menu entry can change, to compare before and after.
    fn state(p: &Project, s: &crate::UiState) -> String {
        format!(
            "{:?}",
            (
                content(p) == content(&Project::demo()),
                p.tracks.len(),
                p.position_beats,
                p.recording,
                (
                    s.show_mixer,
                    s.show_library,
                    s.show_inspector,
                    s.show_lists,
                    s.browser.project_audio.open
                ),
                (
                    s.update_check,
                    s.update_auto,
                    s.show_midi_fx,
                    s.settings_tab
                ),
                (
                    s.capture_cmd,
                    s.show_quick_help,
                    s.show_toolbar,
                    s.show_notes,
                    s.browser.open
                ),
                s.bottom == Bottom::Mixer,
                (
                    s.file_cmd,
                    s.chooser.is_some(),
                    s.undo_cmd,
                    s.midi_cmd,
                    s.bounce_cmd,
                    s.mixer.auto_editor.track,
                    (s.file_menu.summary(), s.status.clone()),
                    // (a tuple holds twelve at most to print)
                    (
                        s.show_undo_history,
                        s.reveal_cmd,
                        s.import_audio_cmd,
                        s.export_xml_cmd,
                        s.open_band_cmd,
                        s.import_cmd,
                        s.inkwave.pick,
                    ),
                ),
                (
                    s.ui_scale,
                    s.tracks.bar_w,
                    s.tracks.selected,
                    s.region_clip.len(),
                    s.tracks.extra.len(),
                    p.show_master_track,
                    // What the View menu and the global tracks show, and the windows that
                    // modules' entries open.
                    (
                        &s.view,
                        s.arrangement.shown,
                        s.chords.shown,
                        s.toolbar.customizing,
                        s.window_command,
                        s.goto.is_some(),
                        s.show_about,
                        s.remote.open,
                    ),
                    p.header_hidden.len(),
                    s.track_dialog.is_some(),
                    p.tracks.get(p.selected_track).is_some_and(|t| t.rec),
                    (
                        s.show_groups,
                        s.typing.open,
                        s.show_plugin_manager,
                        s.lantern.open,
                        s.shelf.open,
                        s.ripple.open,
                        s.show_colors,
                        s.key_commands.open,
                        s.control_on,
                        s.capstone.open,
                        s.quick_access.open,
                        (
                            s.tidegauge.open,
                            s.chartroom.open,
                            s.skimmer.open,
                            s.crest.open,
                            s.auto_lanes.shown,
                            s.pre_fader_metering,
                            s.mastering.open,
                            s.stems.is_open()
                        )
                    )
                ),
                (
                    s.tracks.show_tempo,
                    s.tracks.show_markers,
                    s.tracks.show_signatures
                ),
                (
                    i18n::chosen(),
                    i18n::current(),
                    (s.movie.pick, s.movie.window, s.movie.track_shown),
                    s.editors.score,
                    s.editors.steps,
                    s.editors.audio,
                    s.rec.mpe(),
                    s.step_lanes.open,
                    s.mixer_window.open,
                    s.aria.open,
                    s.live.open,
                ),
            )
        )
    }

    #[test]
    fn view_menu_checks_follow_the_panels() {
        let mut s = crate::UiState::new();
        let mut p = Project::demo();
        assert!(checked("Show Library", &p, &s) && checked("Show Mixer", &p, &s));
        apply("Show Library", &mut p, &mut s);
        assert!(!s.show_library && !checked("Show Library", &p, &s));
        apply("Show Piano Roll", &mut p, &mut s);
        assert!(checked("Show Piano Roll", &p, &s) && !checked("Show Mixer", &p, &s));
        apply("Show Mixer", &mut p, &mut s);
        assert!(checked("Show Mixer", &p, &s));
    }

    #[test]
    fn the_edit_groups_entry_is_available_and_opens_its_window() {
        let mut s = crate::UiState::new();
        let mut p = Project::demo();
        assert!(enabled("Edit Groups…", &p, &s), "usable even with no group");
        apply("Edit Groups…", &mut p, &mut s);
        assert!(s.show_groups);
    }

    #[test]
    fn file_entries_queue_their_command() {
        let mut s = crate::UiState::new();
        apply("Save As…", &mut Project::demo(), &mut s);
        assert_eq!(s.file_cmd, Some(FileCmd::SaveAs));
        assert!(shortcut("Show Library").is_some() && shortcut("Bounce").is_none());

        for (label, cmd) in [
            ("Save A Copy As…", FileCmd::SaveCopy),
            ("Revert to Saved", FileCmd::Revert),
        ] {
            assert!(all_entries().contains(&label), "{label} is in the menus");
            apply(label, &mut Project::demo(), &mut s);
            assert_eq!(s.file_cmd.take(), Some(cmd));
        }
    }

    #[test]
    fn every_enabled_entry_does_something() {
        // An entry that is enabled must be handled by `apply` (or open a file command):
        // a click must never silently do nothing.
        let (p, mut s) = (Project::demo(), crate::UiState::new());
        s.can_undo = true;
        s.can_redo = true;
        s.tracks.select_only(0, 0);
        for label in all_entries() {
            if !enabled(label, &p, &s) {
                continue;
            }
            let (mut p2, mut s2) = (Project::demo(), crate::UiState::new());
            s2.tracks.select_only(0, 0);
            let before = state(&p2, &s2);
            apply(label, &mut p2, &mut s2);
            // These two may already be where they would take you.
            // These may already be where they would take you.
            let may_stay = [
                "Go to Next Region",
                "Actual Interface Size",
                "English (Default)",
                // Nothing else of the kind may be there to add.
                "Select Similar Regions",
                "Select Equal Regions",
                "Select Same Colored Regions",
            ]
            .contains(&label);
            assert!(
                before != state(&p2, &s2) || may_stay,
                "{label} is enabled but does nothing"
            );
        }
        // And unimplemented ones are greyed, like the ones from the GitHub report.
        for label in ["Export", "Stem Splitter…"] {
            assert!(!enabled(label, &p, &s), "{label}");
        }
    }

    #[test]
    fn track_new_adds_an_instrument_track() {
        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        let n = p.tracks.len();
        apply("New", &mut p, &mut s);
        assert_eq!(p.tracks.len(), n + 1);
        assert_eq!(p.tracks[n].kind, TrackKind::Instrument);
    }

    #[test]
    fn undo_entries_follow_the_history_and_queue_their_command() {
        let (p, mut s) = (Project::demo(), crate::UiState::new());
        assert!(!enabled("Undo", &p, &s) && !enabled("Redo", &p, &s));
        s.can_undo = true;
        assert!(enabled("Undo", &p, &s) && enabled("Delete Undo History", &p, &s));
        apply("Undo", &mut Project::demo(), &mut s);
        assert_eq!(s.undo_cmd, Some(UndoCmd::Undo));
    }

    #[test]
    fn region_navigation_jumps_between_region_starts() {
        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        p.position_beats = 0.0;
        apply("Go to End", &mut p, &mut s);
        assert_eq!(
            p.position_beats,
            12.0 * 4.0,
            "the demo's regions end at bar 13"
        );
        apply("Go to Previous Region", &mut p, &mut s);
        assert_eq!(p.position_beats, 0.0);
    }

    #[test]
    fn space_designer_entries_open_its_window_and_the_mastering_presets_set_it() {
        use prowave_engine::{sd, FxKind};
        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        p.selected_track = 1;
        assert!(enabled("Show", &p, &s));
        let before_inserts = p.tracks[1].inserts.len();
        apply("Show", &mut p, &mut s);
        let slot = p.tracks[1]
            .inserts
            .iter()
            .position(|i| i.kind == FxKind::Reverb);
        assert!(
            slot.is_some(),
            "Show adds a Space Designer when there is none"
        );
        assert_eq!(s.mixer.fx_window, slot.map(|k| (1, k)));
        // A mastering preset goes on Stereo Out and sets the whole effect: a quiet wet level,
        // the dry sound at 0 dB.
        for (i, label) in crate::space_designer_ui::MASTERING_PRESETS
            .iter()
            .enumerate()
        {
            assert!(enabled(label, &p, &s));
            apply(label, &mut p, &mut s);
            assert_eq!(p.master_inserts.len(), 1, "one Space Designer, reused");
            assert_eq!(s.mixer.fx_window, Some((crate::mixer::MASTER_STRIP, 0)));
            let params = p.master_inserts[0].params;
            assert_eq!(params, crate::space_designer_ui::mastering_preset(i));
            assert!(
                params[sd::WET] <= -18.0 && params[sd::DRY] == 0.0,
                "{label}"
            );
        }
        assert_eq!(
            p.tracks[1].inserts.len(),
            before_inserts + 1,
            "tracks are left alone"
        );
    }

    #[test]
    fn new_aux_track_adds_an_aux_track() {
        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        assert!(TRACK.contains(&"New Aux Track"));
        let n = p.tracks.len();
        apply("New Aux Track", &mut p, &mut s);
        assert_eq!(p.tracks.len(), n + 1);
        assert_eq!(p.tracks[n].kind, TrackKind::Aux);
        assert_eq!(p.selected_track, n);
    }

    #[test]
    fn create_track_stack_needs_two_tracks_and_opens_the_dialog() {
        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        assert!(TRACK.contains(&"Create Track Stack…") && TRACK.contains(&"Release Track Stack"));
        p.selected_track = 2;
        s.tracks.select_only(2, 0);
        assert!(
            !enabled("Create Track Stack…", &p, &s),
            "one track is not enough"
        );
        s.tracks.click_track(&mut p, 3, false, true);
        assert!(enabled("Create Track Stack…", &p, &s));
        apply("Create Track Stack…", &mut p, &mut s);
        assert!(s.stack_dialog.open, "the dialog asks which kind to make");
        // The dialog's Create makes the stack from the tracks (Folder Stack by default).
        let n = p.tracks.len();
        let picked = s.tracks.selected_tracks(&p);
        assert!(p.create_track_stack(&picked, false).is_some());
        assert_eq!(p.tracks.len(), n + 1);
        assert_eq!(p.tracks[2].kind, TrackKind::Folder);
        assert_eq!((p.tracks[3].indent, p.tracks[4].indent), (1, 1));
        apply("Release Track Stack", &mut p, &mut s);
        assert_eq!(p.tracks.len(), n);
        assert!(p
            .tracks
            .iter()
            .all(|t| t.indent == 0 && t.kind != TrackKind::Folder));
    }

    #[test]
    fn recent_projects_are_listed_with_their_folder() {
        let label = recent_label(std::path::Path::new("/home/me/Music/Night Drive.prowave"));
        assert_eq!(label, "Night Drive  (Music)");
        assert_eq!(recent_label(std::path::Path::new("Solo.prowave")), "Solo");
    }

    #[test]
    fn the_file_menu_follows_logic_with_submenus() {
        for title in ["Revert to", "Import", "Export", "Bounce", "Share"] {
            assert!(FILE.contains(&title), "{title}");
            assert!(submenu(title).is_some(), "{title} opens a submenu");
        }
        // Every submenu is reachable from a menu.
        for (title, _) in SUBMENUS {
            assert!(
                MENUS.iter().any(|(_, items)| items.contains(title)),
                "{title}"
            );
        }
        // Revert to > Revert to Saved is enabled, so its submenu opens.
        let (p, s) = (Project::demo(), crate::UiState::new());
        assert!(submenu("Revert to")
            .unwrap()
            .iter()
            .any(|c| enabled(c, &p, &s)));
    }

    #[test]
    fn markers_are_created_at_the_nearest_bar_and_navigated() {
        let (mut p, mut s) = (Project::empty(), crate::UiState::new());
        assert!(!enabled("Go to Next Marker", &p, &s));
        p.position_beats = 5.0;
        apply("Create Marker", &mut p, &mut s);
        assert_eq!(p.markers[0].beat, 4.0, "bar 2 in 4/4");
        assert!(s.tracks.show_markers, "the Marker track opens to show it");
        p.position_beats = 15.0;
        apply("Create Marker", &mut p, &mut s);
        p.position_beats = 0.0;
        apply("Go to Next Marker", &mut p, &mut s);
        apply("Go to Next Marker", &mut p, &mut s);
        assert_eq!(p.position_beats, 16.0);
        apply("Go to Previous Marker", &mut p, &mut s);
        assert_eq!(p.position_beats, 4.0);
        apply("Delete Marker", &mut p, &mut s);
        assert_eq!(p.markers.len(), 1);
        assert_eq!(p.markers[0].beat, 16.0);
    }

    #[test]
    fn help_language_lists_every_language_by_its_own_name() {
        let all: Vec<&str> = Lang::ALL.iter().map(|l| l.native_name()).collect();
        assert_eq!(LANGUAGE, all.as_slice());
        assert!(HELP.contains(&"Language") && submenu("Language").is_some());

        let (mut p, mut s) = (Project::demo(), crate::UiState::new());
        assert!(
            checked("English (Default)", &p, &s),
            "English until another is picked"
        );
        apply("Deutsch", &mut p, &mut s);
        assert_eq!(i18n::current(), Lang::De);
        assert_eq!(i18n::chosen(), Some(Lang::De), "saved for the next start");
        assert!(checked("Deutsch", &p, &s) && !checked("English (Default)", &p, &s));
        assert_eq!(tr("Language"), "Sprache", "the menus switch at once");
        apply("English (Default)", &mut p, &mut s);
        assert!(checked("English (Default)", &p, &s));
    }
}
