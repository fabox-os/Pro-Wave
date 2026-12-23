//! Library (Logic Pro: Library pane): "Library / All Sounds" header, the selected patch's
//! icon and name, Search Sounds, the category column with the patch column next to it,
//! and the Revert / Delete / Save… footer.
//!
//! Choosing a patch loads it on the selected track: the track takes the patch name, its
//! instrument (`factory.rs`) and Audio FX chain, and the icon follows the category. Save…
//! keeps the whole channel strip of the selected track (level, sends, effects, MIDI FX and
//! instrument) as a patch of your own, listed under User Patches. Revert restores what the
//! track had before. Patch names are Pro Wave's own.
pub(crate) mod factory;
mod load;
mod presets;
mod rows;
pub(crate) mod samples;
pub(crate) mod user;

pub(crate) use load::factory_patch;
pub(crate) use prowave_document::library::catalog;
pub use prowave_document::library::CATEGORIES;

use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::prompts::{self, Reply};
use crate::track_icons::{draw_icon, track_icon};
use crate::waker::Waker;
use crate::widgets::{stroke, TEXT, TEXT_DIM};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Ui};
use rows::{column, footer_button};
use std::path::{Path, PathBuf};

const PANEL_BG: Color32 = Color32::from_rgb(0x38, 0x38, 0x38);

/// The category that lists the user's patches.
const USER: usize = 0;

/// A patch shown in a list: a factory one or a file of the user's.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Hit {
    Factory(usize, usize),
    User(usize),
}

/// The Save… or Delete window, while it is open.
#[derive(Clone)]
enum Dialog {
    Save { name: String, error: bool },
    Delete(user::UserPatch),
}

#[derive(Default)]
pub struct LibraryView {
    pub category: Option<usize>,
    pub search: String,
    /// The search field takes the keyboard when it is next drawn.
    pub(crate) focus_search: bool,
    /// (category, patch) last loaded from the factory patches.
    pub loaded: Option<(usize, usize)>,
    /// The user patch last loaded or saved.
    pub loaded_user: Option<PathBuf>,
    saved: Option<load::Saved>,
    scroll_left: f32,
    scroll_right: f32,
    /// Folders to use instead of the config folder (tests).
    pub patch_dir: Option<PathBuf>,
    pub sound_dir: Option<PathBuf>,
    /// The user patches, read when first needed.
    user: Option<Vec<user::UserPatch>>,
    dialog: Option<Dialog>,
}

impl LibraryView {
    /// Drops what refers to a track of the project that was open (another one takes its place).
    pub fn forget_project(&mut self) {
        self.saved = None;
        self.loaded = None;
        self.loaded_user = None;
        self.dialog = None;
    }

    fn patch_dir(&self) -> Option<PathBuf> {
        self.patch_dir.clone().or_else(user::default_dir)
    }

    pub(crate) fn sound_dir(&self) -> PathBuf {
        self.sound_dir.clone().unwrap_or_else(samples::default_dir)
    }

    fn user_patches(&mut self) -> &[user::UserPatch] {
        if self.user.is_none() {
            self.user = Some(self.patch_dir().map(|d| user::list(&d)).unwrap_or_default());
        }
        self.user.as_deref().unwrap_or_default()
    }

    fn name_of(&mut self, hit: &Hit) -> String {
        match hit {
            Hit::Factory(c, p) => CATEGORIES[*c].patches[*p].to_string(),
            Hit::User(i) => self
                .user_patches()
                .get(*i)
                .map_or_else(String::new, |p| p.name.clone()),
        }
    }

    /// The patches of category `ci`.
    fn patches_of(&mut self, ci: usize) -> Vec<Hit> {
        if ci == USER {
            (0..self.user_patches().len()).map(Hit::User).collect()
        } else {
            (0..CATEGORIES[ci].patches.len())
                .map(|pi| Hit::Factory(ci, pi))
                .collect()
        }
    }

    /// Every patch whose name or category holds `query` (lower case).
    fn search_hits(&mut self, query: &str) -> Vec<Hit> {
        let users: Vec<Hit> = self
            .user_patches()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.name.to_lowercase().contains(query))
            .map(|(i, _)| Hit::User(i))
            .collect();
        let factory = CATEGORIES.iter().enumerate().flat_map(|(ci, c)| {
            let whole = tr(c.name).to_lowercase().contains(query);
            c.patches
                .iter()
                .enumerate()
                .filter(move |(_, n)| whole || n.to_lowercase().contains(query))
                .map(move |(pi, _)| Hit::Factory(ci, pi))
        });
        users.into_iter().chain(factory).collect()
    }

    fn is_loaded(&mut self, hit: &Hit) -> bool {
        match hit {
            Hit::Factory(c, p) => self.loaded == Some((*c, *p)),
            Hit::User(i) => {
                let path = self.user_patches().get(*i).map(|p| p.path.clone());
                path.is_some() && path == self.loaded_user
            }
        }
    }
}

/// Loads the clicked patch onto the selected track.
fn load(p: &mut Project, s: &mut UiState, hit: &Hit, waker: &Waker) {
    let v = &mut s.library;
    let result = match hit {
        Hit::Factory(c, pi) => {
            let dir = v.sound_dir();
            load::factory_patch(p, v, *c, *pi, &dir)
        }
        Hit::User(i) => match v.user_patches().get(*i).cloned() {
            Some(patch) => user::load(&patch.path, waker)
                .map(|strip| load::user_strip(p, v, &strip, &patch.path)),
            None => Ok(()),
        },
    };
    if let Err(e) = result {
        s.status = Some(trf("Cannot load the patch: {}", &[&e]));
    }
}

/// Logic's Next Patch and Previous Patch: loads the factory patch after (or before) the one the
/// selected track has, within its category.
pub(crate) fn step_patch(p: &mut Project, s: &mut UiState, forward: bool) {
    let v = &mut s.library;
    let name = p.tracks.get(p.selected_track).map(|t| t.name.as_str());
    let found = CATEGORIES.iter().enumerate().find_map(|(c, category)| {
        let i = category.patches.iter().position(|x| Some(*x) == name)?;
        Some((c, i))
    });
    let Some((cat, at)) = found.or(v.loaded) else {
        s.status = Some(tr("Load a patch from the Library first").into());
        return;
    };
    let count = CATEGORIES.get(cat).map_or(0, |c| c.patches.len());
    if count == 0 {
        return;
    }
    let next = (at + if forward { 1 } else { count - 1 }) % count;
    let dir = v.sound_dir();
    if let Err(e) = load::factory_patch(p, v, cat, next, &dir) {
        s.status = Some(trf("Cannot load the patch: {}", &[&e]));
    }
}

/// Loads a patch file picked outside the Library (All Files) onto the selected track.
pub fn load_patch_file(p: &mut Project, s: &mut UiState, path: &Path, waker: &Waker) {
    match user::load(path, waker) {
        Ok(strip) => load::user_strip(p, &mut s.library, &strip, path),
        Err(e) => s.status = Some(trf("Cannot load the patch: {}", &[&e])),
    }
}

/// Saves the selected track's strip as the user patch `name`.
fn save_as(p: &Project, s: &mut UiState, name: &str) -> bool {
    if p.tracks.get(p.selected_track).is_none() {
        return false;
    }
    let v = &mut s.library;
    let Some(dir) = v.patch_dir() else {
        s.status = Some(tr("Cannot save the patch: there is no config folder").into());
        return false;
    };
    match user::save_track(&dir, name, p, p.selected_track) {
        Ok(path) => {
            v.user = None;
            v.loaded = None;
            v.loaded_user = Some(path);
            s.status = Some(trf("Patch saved: {}", &[&name]));
            true
        }
        Err(e) => {
            s.status = Some(trf("Cannot save the patch: {}", &[&e]));
            false
        }
    }
}

fn delete(s: &mut UiState, patch: &user::UserPatch) {
    let v = &mut s.library;
    match std::fs::remove_file(&patch.path) {
        Ok(()) => {
            v.user = None;
            v.loaded_user = None;
            s.status = Some(trf("Patch deleted: {}", &[&patch.name]));
        }
        Err(e) => s.status = Some(trf("Cannot delete the patch: {}", &[&e.to_string()])),
    }
}

/// The user patch that Delete would remove: the one last loaded or saved.
fn deletable(v: &mut LibraryView) -> Option<user::UserPatch> {
    let path = v.loaded_user.clone()?;
    v.user_patches().iter().find(|p| p.path == path).cloned()
}

fn dialogs(ctx: &egui::Context, p: &Project, s: &mut UiState) {
    let Some(mut dialog) = s.library.dialog.clone() else {
        return;
    };
    let open = match &mut dialog {
        Dialog::Save { name, error } => {
            let help = error.then(prompts::name_help);
            match prompts::name_window(
                ctx,
                "library-save",
                tr("Save Patch"),
                name,
                tr("Save"),
                help,
            ) {
                Some(Reply::Ok) => match prompts::valid_name(name) {
                    Some(valid) => !save_as(p, s, &valid),
                    None => {
                        *error = true;
                        true
                    }
                },
                Some(Reply::Cancel) => false,
                None => true,
            }
        }
        Dialog::Delete(patch) => match prompts::confirm(
            ctx,
            "library-delete",
            &trf("Delete the patch “{}”?", &[&patch.name]),
            tr("This cannot be undone."),
            tr("Delete"),
        ) {
            Some(Reply::Ok) => {
                delete(s, patch);
                false
            }
            Some(Reply::Cancel) => false,
            None => true,
        },
    };
    s.library.dialog = open.then_some(dialog);
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let panel = ui.available_rect_before_wrap();
    ui.allocate_rect(panel, Sense::hover());
    let g = ui.painter_at(panel);
    g.rect_filled(panel, 0.0, PANEL_BG);
    g.line_segment(
        [panel.right_top(), panel.right_bottom()],
        Stroke::new(1.0, Color32::from_gray(0x22)),
    );
    let left = panel.left();
    let w = panel.width();

    // Header: "Library  All Sounds ⇕"
    let hy = panel.top() + 14.0;
    g.text(
        pos2(panel.center().x - 6.0, hy),
        Align2::RIGHT_CENTER,
        tr("Library"),
        FontId::proportional(13.0),
        TEXT,
    );
    let all = g.text(
        pos2(panel.center().x + 2.0, hy),
        Align2::LEFT_CENTER,
        tr("All Sounds"),
        FontId::proportional(12.5),
        TEXT_DIM,
    );
    let c = pos2(all.right() + 8.0, hy);
    g.add(Shape::line(
        vec![
            c + vec2(-2.5, -1.5),
            c + vec2(0.0, -4.0),
            c + vec2(2.5, -1.5),
        ],
        stroke(TEXT_DIM),
    ));
    g.add(Shape::line(
        vec![c + vec2(-2.5, 1.5), c + vec2(0.0, 4.0), c + vec2(2.5, 1.5)],
        stroke(TEXT_DIM),
    ));

    // Big icon of the selected track's sound, and its name.
    let icon = Rect::from_center_size(pos2(panel.center().x, panel.top() + 82.0), vec2(84.0, 84.0));
    if let Some(t) = p.tracks.get(p.selected_track) {
        draw_icon(&g, icon, track_icon(t));
        let font = FontId::proportional(12.5);
        let name = crate::mixer::elide(&g, &t.name, &font, w - 20.0);
        g.text(
            pos2(panel.center().x, icon.bottom() + 16.0),
            Align2::CENTER_CENTER,
            name,
            font,
            TEXT,
        );
    }

    // Search field.
    let search_r =
        Rect::from_min_size(pos2(left + 8.0, icon.bottom() + 32.0), vec2(w - 16.0, 22.0));
    g.rect_filled(search_r, 5.0, Color32::from_gray(0x2a));
    let mc = pos2(search_r.left() + 12.0, search_r.center().y);
    g.circle_stroke(mc + vec2(-1.0, -1.0), 4.0, stroke(TEXT_DIM));
    g.line_segment([mc + vec2(2.0, 2.0), mc + vec2(5.0, 5.0)], stroke(TEXT_DIM));
    let edit_r = Rect::from_min_max(
        pos2(search_r.left() + 22.0, search_r.top() + 2.0),
        pos2(search_r.right() - 6.0, search_r.bottom() - 2.0),
    );
    let field = ui.put(
        edit_r,
        egui::TextEdit::singleline(&mut s.library.search)
            .hint_text(tr("Search Sounds"))
            .frame(egui::Frame::NONE)
            .text_color(TEXT)
            .font(FontId::proportional(12.5)),
    );
    if std::mem::take(&mut s.library.focus_search) {
        field.request_focus();
    }

    // Columns.
    let footer_h = 34.0;
    let cols = Rect::from_min_max(
        pos2(left, search_r.bottom() + 8.0),
        pos2(panel.right(), panel.bottom() - footer_h),
    );
    let mut clicked = None;
    let v = &mut s.library;
    let query = v.search.trim().to_lowercase();
    if !query.is_empty() {
        // Search results: one column of patches across every category.
        let hits = v.search_hits(&query);
        let items: Vec<String> = hits.iter().map(|h| v.name_of(h)).collect();
        let sel = hits.iter().position(|h| v.is_loaded(h));
        if let Some(i) = column(ui, &g, cols, 2, &mut v.scroll_right, &items, sel, false) {
            clicked = hits.get(i).cloned();
        }
        if hits.is_empty() {
            g.text(
                pos2(cols.center().x, cols.top() + 20.0),
                Align2::CENTER_CENTER,
                tr("No results"),
                FontId::proportional(12.0),
                TEXT_DIM,
            );
        }
    } else {
        let split = if v.category.is_some() {
            left + w * 0.5
        } else {
            panel.right()
        };
        let left_col = Rect::from_min_max(cols.min, pos2(split, cols.bottom()));
        let cat_items: Vec<String> = CATEGORIES.iter().map(|c| tr(c.name).to_string()).collect();
        if let Some(i) = column(
            ui,
            &g,
            left_col,
            0,
            &mut v.scroll_left,
            &cat_items,
            v.category,
            true,
        ) {
            v.category = if v.category == Some(i) { None } else { Some(i) };
            v.scroll_right = 0.0;
        }
        if let Some(ci) = v.category {
            let right_col = Rect::from_min_max(pos2(split, cols.top()), cols.max);
            g.line_segment(
                [pos2(split, cols.top()), pos2(split, cols.bottom())],
                Stroke::new(1.0, Color32::from_gray(0x2c)),
            );
            let hits = v.patches_of(ci);
            let items: Vec<String> = hits.iter().map(|h| v.name_of(h)).collect();
            let sel = hits.iter().position(|h| v.is_loaded(h));
            if let Some(i) = column(
                ui,
                &g,
                right_col,
                1,
                &mut v.scroll_right,
                &items,
                sel,
                false,
            ) {
                clicked = hits.get(i).cloned();
            }
        }
    }
    if let Some(hit) = clicked {
        load(p, s, &hit, &ui.ctx().waker());
    }

    // Footer: Revert / Delete / Save…
    let fy = panel.bottom() - footer_h + 6.0;
    g.line_segment(
        [pos2(left, fy - 6.0), pos2(panel.right(), fy - 6.0)],
        Stroke::new(1.0, Color32::from_gray(0x2a)),
    );
    let bw = (w - 32.0) / 3.0;
    let button =
        |i: f32| Rect::from_min_size(pos2(left + 8.0 + i * (bw + 8.0), fy), vec2(bw, 22.0));
    let can_revert = s.library.saved.is_some();
    if footer_button(ui, &g, button(0.0), "revert", tr("Revert"), can_revert) {
        load::revert(p, &mut s.library);
    }
    let doomed = deletable(&mut s.library);
    if footer_button(
        ui,
        &g,
        button(1.0),
        "delete",
        tr("Delete"),
        doomed.is_some(),
    ) {
        s.library.dialog = doomed.map(Dialog::Delete);
    }
    if footer_button(ui, &g, button(2.0), "save", tr("Save…"), user::can_save(p)) {
        let name = p
            .tracks
            .get(p.selected_track)
            .map(|t| t.name.clone())
            .unwrap_or_default();
        s.library.dialog = Some(Dialog::Save { name, error: false });
    }
    dialogs(ui.ctx(), p, s);
}

#[cfg(test)]
mod tests;
