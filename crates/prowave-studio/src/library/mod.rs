//! Library (Logic Pro: Library pane): "Library / All Sounds" header, the selected patch's
//! icon and name, Search Sounds, the category column with the patch column next to it,
//! and the Revert / Delete / Save… footer.
//!
//! Choosing a patch loads it on the selected track: the track takes the patch name, its
//! instrument (`factory.rs`) and Audio FX chain, and the icon follows the category. Save…
//! keeps the whole channel strip of the selected track (level, sends, effects, MIDI FX and
//! instrument) as a patch of your own, listed under User Patches. Revert restores what the
//! track had before. Patch names are Pro Wave's own.

use crate::i18n::tr;
use crate::i18n::trf;
pub use load::factory_patch;
pub mod actions;

pub mod factory;

pub mod load;

pub mod presets;

pub mod samples;

pub mod user;
pub use crate::model::Project;
use crate::ViewState;
pub use prowave_document::library::catalog;
pub use prowave_document::library::CATEGORIES;
use std::path::PathBuf;

/// The category that lists the user's patches.
pub const USER: usize = 0;

/// A patch shown in a list: a factory one or a file of the user's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    Factory(usize, usize),
    User(usize),
}

/// The Save… or Delete window, while it is open.
#[derive(Clone)]
pub enum Dialog {
    Save { name: String, error: bool },
    Delete(user::UserPatch),
}

#[derive(Default)]
pub struct LibraryView {
    pub category: Option<usize>,
    pub search: String,
    /// The search field takes the keyboard when it is next drawn.
    pub focus_search: bool,
    /// (category, patch) last loaded from the factory patches.
    pub loaded: Option<(usize, usize)>,
    /// The user patch last loaded or saved.
    pub loaded_user: Option<PathBuf>,
    pub saved: Option<load::Saved>,
    pub scroll_left: f32,
    pub scroll_right: f32,
    /// Folders to use instead of the config folder (tests).
    pub patch_dir: Option<PathBuf>,
    pub sound_dir: Option<PathBuf>,
    /// The user patches, read when first needed.
    pub user: Option<Vec<user::UserPatch>>,
    pub dialog: Option<Dialog>,
}

impl LibraryView {
    /// Drops what refers to a track of the project that was open (another one takes its place).
    pub fn forget_project(&mut self) {
        self.saved = None;
        self.loaded = None;
        self.loaded_user = None;
        self.dialog = None;
    }

    pub fn patch_dir(&self) -> Option<PathBuf> {
        self.patch_dir.clone().or_else(user::default_dir)
    }

    pub fn sound_dir(&self) -> PathBuf {
        self.sound_dir.clone().unwrap_or_else(samples::default_dir)
    }

    pub fn user_patches(&mut self) -> &[user::UserPatch] {
        if self.user.is_none() {
            self.user = Some(self.patch_dir().map(|d| user::list(&d)).unwrap_or_default());
        }
        self.user.as_deref().unwrap_or_default()
    }

    pub fn name_of(&mut self, hit: &Hit) -> String {
        match hit {
            Hit::Factory(c, p) => CATEGORIES[*c].patches[*p].to_string(),
            Hit::User(i) => self
                .user_patches()
                .get(*i)
                .map_or_else(String::new, |p| p.name.clone()),
        }
    }

    /// The patches of category `ci`.
    pub fn patches_of(&mut self, ci: usize) -> Vec<Hit> {
        if ci == USER {
            (0..self.user_patches().len()).map(Hit::User).collect()
        } else {
            (0..CATEGORIES[ci].patches.len())
                .map(|pi| Hit::Factory(ci, pi))
                .collect()
        }
    }

    /// Every patch whose name or category holds `query` (lower case).
    pub fn search_hits(&mut self, query: &str) -> Vec<Hit> {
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

    pub fn is_loaded(&mut self, hit: &Hit) -> bool {
        match hit {
            Hit::Factory(c, p) => self.loaded == Some((*c, *p)),
            Hit::User(i) => {
                let path = self.user_patches().get(*i).map(|p| p.path.clone());
                path.is_some() && path == self.loaded_user
            }
        }
    }
}

/// Logic's Next Patch and Previous Patch: loads the factory patch after (or before) the one the
/// selected track has, within its category.
pub fn step_patch(p: &mut Project, s: &mut ViewState, forward: bool) {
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
pub fn load_patch_file(
    p: &mut Project,
    s: &mut ViewState,
    path: &std::path::Path,
    waker: &crate::waker::Waker,
) {
    match user::load(path, waker) {
        Ok(strip) => load::user_strip(p, &mut s.library, &strip, path),
        Err(e) => s.status = Some(trf("Cannot load the patch: {}", &[&e])),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
