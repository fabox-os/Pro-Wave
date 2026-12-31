//! The Loop Browser and the All Files browser (the two buttons at the right of the control bar).
//! The loop library is opt-in; All Files navigates importable media and project bundles.
//!
//! The Loop Browser shows the audio files of a folder of your choice, which it remembers. For
//! Apple Loops (`.caf`) it also reads the tags (tempo, key, category) on a background thread,
//! shows them under the file name and supports combined metadata filters, favorites and
//! non-destructive tempo/key matching for tagged loops.
use crate::apple_loops::{self, LoopTags};
use crate::i18n::tr;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

/// Width of the pane.
pub const WIDTH: f32 = 280.0;
/// A folder with more entries than this shows only these.
const MAX_ENTRIES: usize = 5000;
const MAX_FAVORITES: usize = 4096;
const MAX_FAVORITES_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Default)]
struct LoopFilter {
    category: Option<String>,
    genre: Option<String>,
    key: Option<String>,
    tempo: Option<(u16, u16)>,
    favorites_only: bool,
}
impl LoopFilter {
    fn accepts(&self, tags: Option<&LoopTags>, favorite: bool) -> bool {
        (!self.favorites_only || favorite)
            && self
                .category
                .as_ref()
                .is_none_or(|v| tags.is_some_and(|t| t.category == *v))
            && self
                .genre
                .as_ref()
                .is_none_or(|v| tags.is_some_and(|t| t.genre == *v))
            && self
                .key
                .as_ref()
                .is_none_or(|v| tags.is_some_and(|t| t.key_text() == *v))
            && self.tempo.is_none_or(|(lo, hi)| {
                tags.and_then(|t| t.tempo)
                    .is_some_and(|bpm| bpm >= f32::from(lo) && bpm <= f32::from(hi))
            })
    }
}

fn read_favorites(file: &Path) -> Result<BTreeSet<PathBuf>, String> {
    use std::io::Read;
    let f = match std::fs::File::open(file) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    f.take(MAX_FAVORITES_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FAVORITES_BYTES {
        return Err("favorites file is too large".into());
    }
    let entries: BTreeSet<PathBuf> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if entries.len() > MAX_FAVORITES || entries.iter().any(|p| !p.is_absolute()) {
        return Err("invalid favorite paths".into());
    }
    Ok(entries)
}
fn save_favorites(file: &Path, entries: &BTreeSet<PathBuf>) -> Result<(), String> {
    use std::io::Write;
    let bytes = serde_json::to_vec(entries).map_err(|e| e.to_string())?;
    if entries.len() > MAX_FAVORITES
        || bytes.len() as u64 > MAX_FAVORITES_BYTES
        || entries.iter().any(|p| !p.is_absolute())
    {
        return Err("favorites limit".into());
    }
    let dir = file.parent().ok_or("missing configuration directory")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    temp.write_all(&bytes)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    temp.persist(file).map_err(|e| e.to_string())?;
    Ok(())
}
fn favorites_file() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("loop-favorites.json"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Loops,
    Files,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    path: PathBuf,
    name: String,
    folder: bool,
}

/// A background read of the Apple Loops tags of the files in a folder.
struct TagScan {
    results: Receiver<(PathBuf, Option<LoopTags>)>,
    /// Set when the folder on show changes, so the thread stops early.
    cancel: Arc<AtomicBool>,
}

impl TagScan {
    /// Starts reading the tags of `paths`.
    fn start(paths: Vec<PathBuf>) -> Option<Self> {
        let (tx, results) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        std::thread::Builder::new()
            .name("loop-tags".into())
            .spawn(move || {
                for path in paths {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let tags = apple_loops::read_file(&path);
                    if tx.send((path, tags)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { results, cancel })
    }
}

impl Drop for TagScan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug)]
pub struct LoopChoice {
    pub path: PathBuf,
    pub match_tempo: bool,
    pub match_key: bool,
}

pub struct BrowserView {
    /// The pane on show, if any.
    pub open: Option<Tab>,
    dir: Option<PathBuf>,
    loop_root: Option<PathBuf>,
    folder_requested: Option<Tab>,
    selected: Option<PathBuf>,
    match_tempo: bool,
    match_key: bool,
    loop_requested: Option<LoopChoice>,
    pub preview: crate::loop_preview::Preview,
    /// What `entries` lists.
    listed: Option<(Tab, PathBuf)>,
    entries: Vec<Entry>,
    search: String,
    filter: LoopFilter,
    favorites: BTreeSet<PathBuf>,
    favorites_loaded: bool,
    favorites_error: bool,
    /// The Apple Loops tags read so far (`None`: the file has none), and the read still running.
    tags: HashMap<PathBuf, Option<LoopTags>>,
    scan: Option<TagScan>,
}

impl Default for BrowserView {
    fn default() -> Self {
        Self {
            open: None,
            dir: None,
            loop_root: None,
            folder_requested: None,
            selected: None,
            match_tempo: true,
            match_key: true,
            loop_requested: None,
            preview: crate::loop_preview::Preview::default(),
            listed: None,
            entries: Vec::new(),
            search: String::new(),
            filter: LoopFilter::default(),
            favorites: BTreeSet::new(),
            favorites_loaded: false,
            favorites_error: false,
            tags: HashMap::new(),
            scan: None,
        }
    }
}

impl BrowserView {
    /// A control bar button: opens its pane, or closes it when it is the one on show.
    pub fn toggle(&mut self, tab: Tab) {
        self.open = (self.open != Some(tab)).then_some(tab);
        self.dir = None;
        self.loop_root = None;
        self.search.clear();
        self.filter = LoopFilter::default();
        self.listed = None;
        self.entries.clear();
        self.tags.clear();
        self.scan = None;
        self.clear_selection();
    }

    fn load_favorites(&mut self) {
        if self.favorites_loaded {
            return;
        }
        self.favorites_loaded = true;
        if cfg!(test) {
            return;
        }
        match favorites_file().map(|path| read_favorites(&path)) {
            Some(Ok(entries)) => self.favorites = entries,
            _ => self.favorites_error = true,
        }
    }

    fn toggle_favorite(&mut self, path: &Path) {
        if self.favorites_error
            || !path.is_absolute()
            || !self.entries.iter().any(|e| !e.folder && e.path == path)
        {
            return;
        }
        let mut next = self.favorites.clone();
        if !next.remove(path) {
            if next.len() >= MAX_FAVORITES {
                return;
            }
            next.insert(path.to_path_buf());
        }
        if !cfg!(test) && favorites_file().is_none_or(|f| save_favorites(&f, &next).is_err()) {
            self.favorites_error = true;
            return;
        }
        self.favorites = next;
    }

    fn clear_selection(&mut self) {
        self.selected = None;
        self.preview.stop();
    }

    fn loop_choice(&self, path: PathBuf) -> LoopChoice {
        LoopChoice {
            path,
            match_tempo: self.match_tempo,
            match_key: self.match_key,
        }
    }

    pub fn take_loop_request(&mut self) -> Option<LoopChoice> {
        self.loop_requested.take()
    }

    pub fn take_folder_request(&mut self) -> Option<Tab> {
        self.folder_requested.take()
    }

    pub fn set_folder(&mut self, tab: Tab, folder: PathBuf) {
        if folder.is_dir() && self.open == Some(tab) {
            if tab == Tab::Loops {
                self.loop_root = Some(folder.clone());
            }
            self.dir = Some(folder);
            self.clear_selection();
            self.search.clear();
            self.filter = LoopFilter::default();
            self.listed = None;
        }
    }

    /// The chosen loop library is a preference, not project data.
    pub fn complete_folder(&mut self, tab: Tab, folder: PathBuf) {
        if self.open != Some(tab) || !folder.is_dir() {
            return;
        }
        if tab == Tab::Loops {
            if let Some(file) = loop_folder_file() {
                let saved = file
                    .parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::write(&file, folder.to_string_lossy().as_bytes()));
                if let Err(e) = saved {
                    tracing::warn!("could not save the loop folder: {e}");
                }
            }
        }
        self.set_folder(tab, folder);
    }

    fn parent(&self, tab: Tab, dir: &Path) -> Option<PathBuf> {
        let parent = dir.parent()?;
        if tab == Tab::Loops
            && !self
                .loop_root
                .as_ref()
                .is_some_and(|root| parent.starts_with(root))
        {
            return None;
        }
        Some(parent.to_path_buf())
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn loop_folder_file() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("loop-folder"))
}

/// No implicit scan of the user's home directory for the loop library.
fn remembered_loop_dir() -> Option<PathBuf> {
    loop_folder_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|text| PathBuf::from(text.trim()))
        .filter(|d| d.is_dir())
}

fn start_dir(tab: Tab) -> Option<PathBuf> {
    match tab {
        Tab::Loops => remembered_loop_dir(),
        Tab::Files => home().or_else(|| Some(PathBuf::from("."))),
    }
}

fn is_project(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    name.ends_with(".prowave")
        || name.ends_with(".logicx")
        || name.ends_with(".band")
        || name.ends_with(".band.zip")
        || name.ends_with(".dawproject")
}

fn wanted(tab: Tab, path: &Path) -> bool {
    crate::import::is_audio_path(path)
        || tab == Tab::Files
            && (crate::midi_file::is_midi_path(path)
                || is_project(path)
                || crate::rex_import::is_supported_path(path)
                || crate::score_import::is_supported_path(path))
}

/// The folders and the files `tab` can add, folders first, each sorted by name. Hidden entries
/// are left out. A folder that cannot be read lists nothing.
fn list(dir: &Path, tab: Tab) -> Vec<Entry> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = read
        .flatten()
        .take(MAX_ENTRIES)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if tab == Tab::Loops && e.file_type().ok()?.is_symlink() {
                let root = dir.canonicalize().ok()?;
                if !path.canonicalize().ok()?.starts_with(root) {
                    return None;
                }
            }
            let folder = path.is_dir() && !is_project(&path);
            (!name.starts_with('.') && (folder || wanted(tab, &path))).then_some(Entry {
                path,
                name,
                folder,
            })
        })
        .collect();
    entries.sort_by_key(|e| (!e.folder, e.name.to_lowercase()));
    entries
}

fn matches(name: &str, search: &str) -> bool {
    name.to_lowercase().contains(&search.trim().to_lowercase())
}

/// Whether a file shows for `search`: its name, or any of its Apple Loops tags, matches.
fn entry_matches(name: &str, tags: Option<&LoopTags>, search: &str) -> bool {
    matches(name, search) || tags.is_some_and(|t| t.matches(&search.trim().to_lowercase()))
}

fn facet(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    selected: &mut Option<String>,
    options: BTreeSet<String>,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id)
            .width(125.0)
            .selected_text(selected.as_deref().unwrap_or(tr("All")))
            .show_ui(ui, |ui| {
                ui.selectable_value(selected, None, tr("All"));
                for value in options {
                    ui.selectable_value(selected, Some(value.clone()), value);
                }
            });
    });
}

fn visible(v: &BrowserView, tab: Tab, e: &Entry) -> bool {
    let tags = v.tags.get(&e.path).and_then(Option::as_ref);
    // Folders stay navigable even during faceted searches; All Files remains independent.
    if e.folder && tab == Tab::Loops {
        return true;
    }
    entry_matches(&e.name, tags, &v.search)
        && (tab != Tab::Loops || v.filter.accepts(tags, v.favorites.contains(&e.path)))
}

pub fn show(ui: &mut egui::Ui, s: &mut crate::UiState) {
    let v = &mut s.browser;
    let Some(tab) = v.open else { return };
    if tab == Tab::Loops {
        v.load_favorites();
    }
    if v.dir.is_none() {
        v.dir = start_dir(tab);
        if tab == Tab::Loops {
            v.loop_root = v.dir.clone();
        }
    }
    let Some(dir) = v.dir.clone() else {
        ui.add_space(12.0);
        ui.heading(tr("Loops"));
        if ui.button(tr("Choose Folder…")).clicked() {
            v.preview.stop();
            v.folder_requested = Some(tab);
        }
        return;
    };
    if v.listed.as_ref() != Some(&(tab, dir.clone())) {
        v.entries = list(&dir, tab);
        v.listed = Some((tab, dir.clone()));
        // Read the tags of the loops of the new folder in the background.
        v.tags.clear();
        let loops = v
            .entries
            .iter()
            .filter(|e| !e.folder && tab == Tab::Loops)
            .map(|e| e.path.clone())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("caf")))
            .collect::<Vec<_>>();
        v.scan = if loops.is_empty() {
            None
        } else {
            TagScan::start(loops)
        };
    }
    if let Some(scan) = &v.scan {
        loop {
            match scan.results.try_recv() {
                Ok((path, tags)) => {
                    v.tags.insert(path, tags);
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(30));
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    v.scan = None;
                    break;
                }
            }
        }
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.strong(match tab {
            Tab::Loops => tr("Loops"),
            Tab::Files => tr("All Files"),
        });
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let parent = v.parent(tab, &dir);
        if ui
            .add_enabled(parent.is_some(), egui::Button::new("↑").small())
            .on_hover_text(tr("Up"))
            .clicked()
        {
            v.dir = parent;
            v.clear_selection();
            v.search.clear();
            v.filter = LoopFilter::default();
        }
        if ui.button(tr("Choose Folder…")).clicked() {
            v.preview.stop();
            v.folder_requested = Some(tab);
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut v.search)
                .hint_text(tr("Search"))
                .desired_width(WIDTH - 24.0),
        );
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.small(dir.display().to_string());
    });
    ui.separator();
    if tab == Tab::Loops {
        egui::CollapsingHeader::new(tr("Loop Filters"))
            .id_salt("loop_filters")
            .default_open(false)
            .show(ui, |ui| {
                let tags = || v.tags.values().filter_map(Option::as_ref);
                let categories = tags()
                    .map(|t| t.category.clone())
                    .filter(|x| !x.is_empty())
                    .collect();
                let genres = tags()
                    .map(|t| t.genre.clone())
                    .filter(|x| !x.is_empty())
                    .collect();
                let keys = tags()
                    .map(LoopTags::key_text)
                    .filter(|x| !x.is_empty())
                    .collect();
                facet(
                    ui,
                    "loop_category",
                    tr("Loop Category"),
                    &mut v.filter.category,
                    categories,
                );
                facet(
                    ui,
                    "loop_genre",
                    tr("Loop Genre"),
                    &mut v.filter.genre,
                    genres,
                );
                facet(ui, "loop_key", tr("Loop Key"), &mut v.filter.key, keys);
                let mut tempo_filter = v.filter.tempo.is_some();
                ui.checkbox(&mut tempo_filter, tr("Tempo Range"));
                if tempo_filter {
                    let (lo, hi) = v.filter.tempo.get_or_insert((60, 180));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(lo).range(20..=*hi).suffix(" BPM"));
                        ui.label("–");
                        ui.add(egui::DragValue::new(hi).range(*lo..=400).suffix(" BPM"));
                    });
                } else {
                    v.filter.tempo = None;
                }
                ui.checkbox(&mut v.filter.favorites_only, tr("Favorites Only"));
                if ui.button(tr("Reset")).clicked() {
                    v.filter = LoopFilter::default();
                }
            });
        if v.favorites_error {
            ui.weak(tr("Could not save or load loop favorites"));
        }
        let tempo = ui
            .checkbox(&mut v.match_tempo, tr("Match Project Tempo"))
            .on_hover_text(tr("Only loops with known metadata are matched."));
        let key = ui
            .checkbox(&mut v.match_key, tr("Match Project Key"))
            .on_hover_text(tr("Only loops with known metadata are matched."));
        if tempo.changed() || key.changed() {
            v.preview.stop();
        }
    }
    if v.selected.as_ref().is_some_and(|path| {
        !v.entries
            .iter()
            .any(|e| &e.path == path && visible(v, tab, e))
    }) {
        v.clear_selection();
    }
    let choice = v
        .selected
        .clone()
        .filter(|path| crate::import::is_audio_path(path));
    ui.horizontal(|ui| {
        if v.preview.on() {
            if ui.button(tr("Stop Preview")).clicked() {
                v.preview.stop();
            }
        } else if ui
            .add_enabled(choice.is_some(), egui::Button::new(tr("Preview")))
            .clicked()
        {
            if let Some(path) = choice.clone() {
                let loop_choice = if tab == Tab::Loops {
                    v.loop_choice(path)
                } else {
                    LoopChoice {
                        path,
                        match_tempo: false,
                        match_key: false,
                    }
                };
                v.preview.request(loop_choice);
            }
        }
        if v.preview.loading() {
            ui.spinner();
        }
        if ui
            .add_enabled(v.selected.is_some(), egui::Button::new(tr("Import")))
            .clicked()
        {
            if let Some(path) = v.selected.clone() {
                v.preview.stop();
                if tab == Tab::Loops {
                    v.loop_requested = Some(v.loop_choice(path));
                } else {
                    s.open_paths.push(path);
                }
            }
        }
    });
    if tab == Tab::Loops {
        let selected = v.selected.clone().filter(|p| p.is_absolute());
        let favorite = selected.as_ref().is_some_and(|p| v.favorites.contains(p));
        if ui
            .add_enabled(
                selected.is_some()
                    && !v.favorites_error
                    && (favorite || v.favorites.len() < MAX_FAVORITES),
                egui::Button::new(if favorite {
                    tr("Remove Favorite")
                } else {
                    tr("Add Favorite")
                }),
            )
            .clicked()
        {
            if let Some(path) = selected {
                v.toggle_favorite(&path);
            }
        }
    }
    ui.add(egui::Slider::new(&mut v.preview.gain, 0.0..=1.0).text(tr("Preview Volume")));
    ui.separator();
    let mut enter = None;
    let mut select = None;
    let mut add = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        let visible_entries = v.entries.iter().filter(|e| visible(v, tab, e));
        if !visible_entries
            .clone()
            .any(|e| tab == Tab::Files || !e.folder)
        {
            ui.weak(tr("No results"));
        }
        for e in visible_entries {
            let text = if e.folder {
                format!("▸ {}", e.name)
            } else if tab == Tab::Loops && v.favorites.contains(&e.path) {
                format!("★ {}", e.name)
            } else {
                e.name.clone()
            };
            let row = ui.selectable_label(v.selected.as_ref() == Some(&e.path), text);
            if e.folder && row.clicked() {
                enter = Some(e.path.clone());
            } else if !e.folder {
                if row.clicked() {
                    select = Some(e.path.clone());
                }
                if row.double_clicked() {
                    add = Some(e.path.clone());
                }
            }
            if let Some(line) = v
                .tags
                .get(&e.path)
                .and_then(Option::as_ref)
                .map(LoopTags::summary)
                .filter(|line| !line.is_empty())
            {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.weak(egui::RichText::new(line).small());
                });
            }
        }
    });
    if let Some(selected) = select {
        if v.selected.as_ref() != Some(&selected) {
            v.preview.stop();
        }
        v.selected = Some(selected);
    }
    if let Some(next) = enter {
        // Loop folders should not follow symlink aliases out of the selected library.
        let allowed = tab == Tab::Files
            || v.loop_root.as_ref().is_some_and(|root| {
                root.canonicalize()
                    .ok()
                    .zip(next.canonicalize().ok())
                    .is_some_and(|(root, next)| next.starts_with(root))
            });
        if allowed {
            v.dir = Some(next);
            v.clear_selection();
            v.search.clear();
            v.filter = LoopFilter::default();
        }
    }
    if let Some(path) = add {
        v.preview.stop();
        if tab == Tab::Loops {
            v.loop_requested = Some(v.loop_choice(path));
        } else {
            s.open_paths.push(path);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn folders_come_first_and_each_pane_lists_what_it_can_add() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["b.wav", "A.flac", "song.mid", "notes.txt", ".hidden.wav"] {
            std::fs::write(dir.path().join(f), b"").unwrap();
        }
        std::fs::create_dir(dir.path().join("Drums")).unwrap();
        assert_eq!(
            names(&list(dir.path(), Tab::Files)),
            ["Drums", "A.flac", "b.wav", "song.mid"]
        );
        assert_eq!(
            names(&list(dir.path(), Tab::Loops)),
            ["Drums", "A.flac", "b.wav"],
            "loops are audio"
        );
    }

    #[test]
    fn project_bundles_are_openable_only_in_all_files() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["song.logicx", "phone.band", "samples"] {
            std::fs::create_dir(dir.path().join(f)).unwrap();
        }
        for f in ["native.prowave", "export.dawproject", "loop.wav"] {
            std::fs::write(dir.path().join(f), b"").unwrap();
        }
        let files = list(dir.path(), Tab::Files);
        assert!(files.iter().any(|e| e.name == "phone.band" && !e.folder));
        assert!(files.iter().any(|e| e.name == "song.logicx" && !e.folder));
        assert!(files.iter().any(|e| e.name == "native.prowave"));
        assert_eq!(
            names(&list(dir.path(), Tab::Loops)),
            ["samples", "loop.wav"]
        );
    }

    #[test]
    fn loop_folder_parent_stays_in_chosen_library_and_tabs_clear_search() {
        let root = tempfile::tempdir().unwrap();
        let sub = root.path().join("Drums");
        std::fs::create_dir(&sub).unwrap();
        let mut v = BrowserView::default();
        v.toggle(Tab::Loops);
        v.set_folder(Tab::Loops, root.path().to_path_buf());
        assert_eq!(v.parent(Tab::Loops, root.path()), None);
        assert_eq!(v.parent(Tab::Loops, &sub), Some(root.path().to_path_buf()));
        v.search = "snare".into();
        v.toggle(Tab::Files);
        assert!(v.search.is_empty());
        assert!(v.loop_root.is_none());
        assert!(v.parent(Tab::Files, root.path()).is_some());
    }

    #[test]
    fn chosen_media_folder_updates_browser_without_touching_project_and_cancel_does_nothing() {
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut app = crate::file_commands::tests::app();
        app.ui.browser.toggle(Tab::Files);
        app.ui
            .browser
            .set_folder(Tab::Files, root.path().to_path_buf());
        let before = crate::file_commands::content(&app.project);
        let ctx = egui::Context::default();
        let action = crate::file_picker::Action::BrowserFolder(Tab::Files);
        app.complete_picker(action, None, &ctx);
        assert_eq!(app.ui.browser.dir.as_deref(), Some(root.path()));
        app.complete_picker(action, Some(other.path().to_path_buf()), &ctx);
        assert_eq!(app.ui.browser.dir.as_deref(), Some(other.path()));
        assert_eq!(crate::file_commands::content(&app.project), before);
    }

    #[test]
    fn a_missing_folder_lists_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list(&dir.path().join("gone"), Tab::Files).is_empty());
    }

    #[test]
    fn the_buttons_open_and_close_their_pane() {
        let mut v = BrowserView::default();
        v.toggle(Tab::Loops);
        assert_eq!(v.open, Some(Tab::Loops));
        v.toggle(Tab::Files);
        assert_eq!(v.open, Some(Tab::Files), "the other pane takes over");
        v.toggle(Tab::Files);
        assert_eq!(v.open, None);
    }

    #[test]
    fn search_ignores_case_and_spaces() {
        assert!(matches("Funky Drums.wav", " drums "));
        assert!(matches("x.wav", ""));
        assert!(!matches("x.wav", "bass"));
    }

    /// A minimal Apple Loop: a CAF file whose metadata chunk names a category and key.
    fn loop_bytes(category: &str) -> Vec<u8> {
        let mut body = vec![
            0x29, 0x81, 0x92, 0x73, 0xb5, 0xbf, 0x4a, 0xef, 0xb7, 0x8d, 0x62, 0xd1, 0xef, 0x90,
            0xbb, 0x2c,
        ];
        body.extend_from_slice(&2u32.to_be_bytes());
        for text in ["category", category, "key signature", "G"] {
            body.extend_from_slice(text.as_bytes());
            body.push(0);
        }
        let mut file = b"caff\0\x01\0\0uuid".to_vec();
        file.extend_from_slice(&(body.len() as i64).to_be_bytes());
        file.extend(body);
        file
    }

    #[test]
    fn a_file_shows_for_a_search_that_matches_its_name_or_its_tags() {
        let tags = LoopTags {
            category: "Bass".into(),
            key: "G".into(),
            ..LoopTags::default()
        };
        assert!(entry_matches("Funky.caf", Some(&tags), "funk"));
        assert!(entry_matches("Funky.caf", Some(&tags), " BASS "));
        assert!(!entry_matches("Funky.caf", Some(&tags), "drums"));
        assert!(
            !entry_matches("Funky.caf", None, "bass"),
            "no tags, no match"
        );
        assert!(entry_matches("Funky.caf", None, ""));
    }

    #[test]
    fn the_tags_of_the_loops_in_a_folder_are_read_in_the_background() {
        let dir = tempfile::tempdir().unwrap();
        let bass = dir.path().join("Bass One.caf");
        let plain = dir.path().join("plain.caf");
        std::fs::write(&bass, loop_bytes("Bass")).unwrap();
        std::fs::write(&plain, b"not a caf").unwrap();
        let scan = TagScan::start(vec![bass.clone(), plain.clone()]).unwrap();
        let mut found = HashMap::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while found.len() < 2 && std::time::Instant::now() < deadline {
            match scan.results.try_recv() {
                Ok((path, tags)) => {
                    found.insert(path, tags);
                }
                Err(TryRecvError::Empty) => std::thread::sleep(std::time::Duration::from_millis(5)),
                Err(TryRecvError::Disconnected) => break,
            }
        }
        assert_eq!(
            found[&bass].as_ref().map(|t| t.category.as_str()),
            Some("Bass")
        );
        assert_eq!(found[&plain], None, "a file without the tags has none");
    }

    #[test]
    fn the_loop_browser_draws_a_folder_of_loops_and_finds_them_by_tag() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Groove.caf"), loop_bytes("Bass")).unwrap();
        std::fs::write(dir.path().join("Hits.caf"), loop_bytes("Drums")).unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Loops);
        s.browser.dir = Some(dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 600.0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while s.browser.tags.len() < 2 && std::time::Instant::now() < deadline {
            h.frame(vec![], |ui| show(ui, &mut s));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(s.browser.tags.len(), 2, "both loops were read");
        let drums: Vec<&str> = s
            .browser
            .entries
            .iter()
            .filter(|e| {
                let tags = s.browser.tags.get(&e.path).and_then(Option::as_ref);
                entry_matches(&e.name, tags, "drums")
            })
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(drums, ["Hits.caf"], "found by its category, not its name");
    }
    #[test]
    fn loop_facets_combine_and_keep_folders_navigable() {
        let dir = tempfile::tempdir().unwrap();
        let bass = dir.path().join("b.caf");
        let drums = dir.path().join("d.caf");
        let plain = dir.path().join("plain.wav");
        for p in [&bass, &drums, &plain] {
            std::fs::write(p, []).unwrap();
        }
        std::fs::create_dir(dir.path().join("Folder")).unwrap();
        let mut v = BrowserView {
            entries: list(dir.path(), Tab::Loops),
            ..Default::default()
        };
        v.tags.insert(
            bass.clone(),
            Some(LoopTags {
                category: "Bass".into(),
                genre: "Jazz".into(),
                key: "C".into(),
                key_type: "minor".into(),
                tempo: Some(112.0),
                ..Default::default()
            }),
        );
        v.tags.insert(
            drums.clone(),
            Some(LoopTags {
                category: "Drums".into(),
                genre: "Jazz".into(),
                key: "C".into(),
                tempo: Some(130.0),
                ..Default::default()
            }),
        );
        v.toggle_favorite(&bass);
        v.toggle_favorite(&plain);
        v.filter = LoopFilter {
            category: Some("Bass".into()),
            genre: Some("Jazz".into()),
            key: Some("Cm".into()),
            tempo: Some((100, 120)),
            favorites_only: true,
        };
        let filtered = || {
            v.entries
                .iter()
                .filter(|e| visible(&v, Tab::Loops, e))
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(filtered(), ["Folder", "b.caf"]);
        // All Files must not inherit the loop facets.
        assert_eq!(
            v.entries
                .iter()
                .filter(|e| visible(&v, Tab::Files, e))
                .count(),
            4
        );
        v.filter.tempo = Some((120, 140));
        assert_eq!(
            v.entries
                .iter()
                .filter(|e| visible(&v, Tab::Loops, e))
                .count(),
            1
        );
        v.filter = LoopFilter {
            favorites_only: true,
            ..Default::default()
        };
        assert_eq!(
            v.entries
                .iter()
                .filter(|e| visible(&v, Tab::Loops, e))
                .count(),
            3
        );
        v.toggle_favorite(&bass);
        assert!(!v.favorites.contains(&bass));
    }

    #[test]
    fn favorites_persist_atomically_and_bad_data_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("loop-favorites.json");
        let entries = [dir.path().join("a.caf"), dir.path().join("b.wav")]
            .into_iter()
            .collect();
        assert!(read_favorites(&file).unwrap().is_empty());
        save_favorites(&file, &entries).unwrap();
        assert_eq!(read_favorites(&file).unwrap(), entries);
        let invalid = [PathBuf::from("relative.wav")].into_iter().collect();
        assert!(save_favorites(&file, &invalid).is_err());
        assert_eq!(read_favorites(&file).unwrap(), entries);
        std::fs::write(&file, b"{broken}").unwrap();
        assert!(read_favorites(&file).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"{broken}");
    }

    #[cfg(unix)]
    #[test]
    fn loop_library_excludes_symlink_outside_selected_folder() {
        let inside = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let sample = outside.path().join("outside.wav");
        std::fs::write(&sample, []).unwrap();
        std::os::unix::fs::symlink(&sample, inside.path().join("link.wav")).unwrap();
        std::os::unix::fs::symlink(outside.path(), inside.path().join("Other")).unwrap();
        assert!(list(inside.path(), Tab::Loops).is_empty());
        assert_eq!(
            names(&list(inside.path(), Tab::Files)),
            ["Other", "link.wav"]
        );
    }

    #[test]
    fn hidden_selection_cannot_be_imported_or_previewed() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("a.wav");
        std::fs::write(&audio, []).unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Loops);
        s.browser.set_folder(Tab::Loops, dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 800.0);
        h.settle(|ui| show(ui, &mut s));
        s.browser.selected = Some(audio.clone());
        s.browser.toggle_favorite(&audio);
        h.settle(|ui| show(ui, &mut s));
        assert_eq!(s.browser.selected.as_ref(), Some(&audio));
        s.browser.search = "not present".into();
        h.settle(|ui| show(ui, &mut s));
        assert!(s.browser.selected.is_none());
        assert!(s.browser.take_loop_request().is_none());
    }
}
