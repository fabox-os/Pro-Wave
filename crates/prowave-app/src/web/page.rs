//! The page's side of the browser build: starts the interface, and each frame tells the audio
//! worklet what changed, takes its playhead and meters, and serves what a browser does
//! differently: dropped files, projects in the browser's storage and downloads.
use super::link::{state, Link, Out, ToWorklet};
use super::storage;
use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::piano_roll::Audition;
use crate::waker::Waker;
use crate::{file_commands, App};
use eframe::wasm_bindgen::{JsCast, JsValue};
use prowave_engine::memfs;
use prowave_studio::session::Levels;
use prowave_wasm::host;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use wasm_bindgen_futures::spawn_local;

/// Where the projects of the browser's storage appear in the app's paths.
const STORE: &str = "/opfs";
/// The largest file taken from a drop.
const MAX_DROPPED: usize = 512 << 20;

/// What an asynchronous browser call brought back.
enum Arrived {
    Dropped(String, Vec<u8>),
    Listed(Vec<String>),
    Read(String, Vec<u8>),
    /// A project was stored under this name, with this content.
    Saved(String, Box<prowave_project::ProjectDoc>),
    Failed(String),
}

enum Window {
    SaveAs(String),
    Open(Option<Vec<String>>),
}

#[derive(Default)]
struct Page {
    /// The interface, to redraw it when the browser answers.
    ctx: egui::Context,
    link: Link,
    /// The worklet's last state.
    state: Vec<f64>,
    window: Option<Window>,
    unsaved_checked: f64,
    audio_error: String,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::default();
    static INBOX: RefCell<Vec<Arrived>> = RefCell::default();
}

/// Runs `f` on the page's state. It must not call back into the app.
fn with_page<T>(f: impl FnOnce(&mut Page) -> T) -> T {
    PAGE.with(|page| f(&mut page.borrow_mut()))
}

fn arrive(what: Arrived, ctx: &egui::Context) {
    INBOX.with(|inbox| inbox.borrow_mut().push(what));
    ctx.request_repaint();
}

fn context() -> egui::Context {
    with_page(|page| page.ctx.clone())
}

fn describe(error: JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .map(|e| String::from(e.message()))
        .or_else(|| error.as_string())
        .unwrap_or_else(|| format!("{error:?}"))
}

/// The program's entry in a browser. The audio worklet loads the same module; there this does
/// nothing.
pub(crate) fn start() {
    if !host::has_window() {
        return;
    }
    let _ = prowave_studio::bounce::DELIVER.set(deliver);
    spawn_local(async {
        let Ok(canvas) = host::canvas_element().dyn_into::<eframe::web_sys::HtmlCanvasElement>()
        else {
            host::log_error("no canvas to draw in");
            return;
        };
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    crate::i18n::init();
                    crate::theme::apply(&cc.egui_ctx);
                    cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
                    host::audio_start(state::LEN as u32);
                    let mut app = crate::web_app::app(crate::model::Project::empty());
                    crate::web_app::restore(&mut app);
                    Ok(Box::new(app) as Box<dyn eframe::App>)
                }),
            )
            .await;
        match started {
            Ok(()) => host::page_ready(),
            Err(e) => host::log_error(&format!("Pro Wave could not start: {}", describe(e))),
        }
    });
}

/// Takes dropped files before the desktop's handling sees them: a browser hands over their
/// names only, and their bytes later.
fn take_drops(ctx: &egui::Context) {
    let files = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
    for file in files {
        let ctx = ctx.clone();
        spawn_local(async move {
            let name = file.path().to_string_lossy().into_owned();
            match file.bytes_async().await {
                Ok(bytes) => arrive(Arrived::Dropped(name, bytes), &ctx),
                Err(e) => arrive(Arrived::Failed(e), &ctx),
            }
        });
    }
}

/// Once per frame.
pub(crate) fn frame(app: &mut App, ctx: &egui::Context) {
    with_page(|page| page.ctx = ctx.clone());
    take_drops(ctx);
    for arrived in INBOX.with(|inbox| std::mem::take(&mut *inbox.borrow_mut())) {
        take(app, arrived, ctx);
    }
    if std::mem::take(&mut app.session.project.recording) {
        app.session.ui.status = Some(tr("Recording is not available in the browser.").into());
    }
    if prowave_wasm::take_dialog_asked() {
        app.session.ui.status = Some(
            tr("File dialogs are not available in the browser: drag a file onto the window.")
                .into(),
        );
    }
    sync_audio(app, ctx);
    storage_window(app, ctx);
    let now = ctx.input(|i| i.time);
    if with_page(|page| {
        let due = now - page.unsaved_checked >= 0.5;
        if due {
            page.unsaved_checked = now;
        }
        due
    }) {
        host::set_unsaved(file_commands::content(&app.session.project) != app.session.saved);
    }
}

fn sync_audio(app: &mut App, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    let error = host::audio_error();
    with_page(|page| {
        if let Some(values) = host::audio_state() {
            page.link.incoming(&mut app.session.project, &values);
            page.state = values;
        }
        for out in page.link.outgoing(&app.session.project, now, memfs::get) {
            match out {
                Out::Media(path, bytes) => {
                    host::audio_send_media(&path.to_string_lossy(), &bytes);
                }
                Out::Message(json) => host::audio_send(&json),
            }
        }
        if error != page.audio_error {
            page.audio_error = error.clone();
            app.session.ui.status = Some(trf("No sound: {}. Check your audio device.", &[&error]));
        }
    });
    let sounding = with_page(|page| {
        page.state.get(state::MASTER_L).is_some_and(|&v| v > 0.001)
            || page.state.get(state::MASTER_R).is_some_and(|&v| v > 0.001)
    });
    if app.session.project.playing || sounding || !host::audio_running() {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// Sends the notes played on the on-screen keyboards and editors.
pub(crate) fn audition(events: &[Audition]) {
    for event in events {
        if let Ok(json) = serde_json::to_string(&ToWorklet::audition(event)) {
            host::audio_send(&json);
        }
    }
}

/// The session's levels with the worklet's track and master meters in place.
pub(crate) fn fill_meters(mut levels: Levels, tracks: usize) -> Levels {
    with_page(|page| {
        let (peaks, master) = Link::meters(&page.state, tracks);
        levels.meters.tracks = peaks;
        levels.meters.master = master;
        levels.master_peaks = Some(master);
        levels
    })
}

fn take(app: &mut App, arrived: Arrived, ctx: &egui::Context) {
    match arrived {
        Arrived::Dropped(name, bytes) => dropped(app, &name, bytes, ctx),
        Arrived::Listed(names) => with_page(|page| {
            if let Some(Window::Open(list)) = &mut page.window {
                *list = Some(names);
            }
        }),
        Arrived::Read(name, bytes) => {
            replace_with(
                app,
                &bytes,
                &name,
                Some(Path::new(STORE).join(&name)),
                &ctx.waker(),
            );
        }
        Arrived::Saved(name, content) => {
            let path = Path::new(STORE).join(&name);
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                app.session.project.name = stem.to_string();
            }
            app.session.ui.recent.add(&path);
            app.session.path = Some(path);
            // What was stored counts as saved; later edits do not.
            app.session.saved = *content;
            app.session.saved.name = app.session.project.name.clone();
            // As on the desktop, a plain Save says nothing.
            app.session.ui.status = None;
        }
        Arrived::Failed(e) => app.session.ui.status = Some(e),
    }
}

fn replace_with(
    app: &mut App,
    bytes: &[u8],
    file_name: &str,
    path: Option<PathBuf>,
    waker: &Waker,
) {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled");
    match storage::unpack(bytes, stem, waker) {
        Ok((p, warnings)) => {
            if let Some(path) = &path {
                app.session.ui.recent.add(path);
            }
            app.session.replace(p, path);
            app.session.ui.status =
                (!warnings.is_empty()).then(|| trf("missing media: {}", &[&warnings.join(", ")]));
        }
        Err(e) => app.session.ui.status = Some(trf("cannot open {}: {}", &[&file_name, &e])),
    }
}

fn dropped(app: &mut App, name: &str, bytes: Vec<u8>, ctx: &egui::Context) {
    let Some(file_name) = Path::new(name).file_name() else {
        return;
    };
    let path = storage::fresh_folder("imports").join(file_name);
    let is_project = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(prowave_project::EXTENSION));
    if bytes.len() > MAX_DROPPED || !(is_project || storage::can_import(&path)) {
        app.session.ui.status = Some(tr("The browser version cannot open that file.").into());
        return;
    }
    memfs::insert(path.clone(), bytes);
    app.session.ui.chooser = None;
    if is_project {
        // Asks about unsaved changes first, as Open Recent does.
        app.session.ui.recent_pick = Some(path);
        app.run_file_cmd(file_commands::FileCmd::OpenRecent, ctx);
    } else {
        app.session.ui.open_paths.push(path);
    }
}

/// Shows the browser's file picker for files with `extensions`; what is chosen is opened as a
/// dropped file is. Returns `true`: the choice comes later.
pub(crate) fn pick(extensions: &[&str]) -> bool {
    let accept: Vec<String> = extensions.iter().map(|e| format!(".{e}")).collect();
    let ctx = context();
    spawn_local(async move {
        match host::pick_files(&accept.join(",")).await {
            Ok(files) => {
                for file in js_sys::Array::from(&files).iter() {
                    let pair = js_sys::Array::from(&file);
                    let name = pair.get(0).as_string().unwrap_or_default();
                    let bytes = js_sys::Uint8Array::new(&pair.get(1)).to_vec();
                    arrive(Arrived::Dropped(name, bytes), &ctx);
                }
            }
            Err(e) => arrive(Arrived::Failed(describe(e)), &ctx),
        }
    });
    true
}

/// File > Open and Open Recent: a stored project is read first; a dropped one is in memory.
pub(crate) fn open(app: &mut App, path: &Path) {
    let ctx = &context();
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    if path.starts_with(STORE) {
        read(name, ctx);
    } else if let Some(bytes) = memfs::get(path) {
        // A dropped project has no place in the storage yet: Save asks for one.
        replace_with(app, &bytes, &name, None, &ctx.waker());
    } else {
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        app.session.ui.status = Some(trf("cannot open {}: {}", &[&path.display(), &missing]));
    }
}

fn read(name: String, ctx: &egui::Context) {
    let ctx = ctx.clone();
    spawn_local(async move {
        match host::storage_read(&name).await {
            Ok(bytes) => {
                let bytes = js_sys::Uint8Array::new(&bytes).to_vec();
                arrive(Arrived::Read(name, bytes), &ctx);
            }
            Err(e) => {
                let message = trf("cannot open {}: {}", &[&name, &describe(e)]);
                arrive(Arrived::Failed(message), &ctx);
            }
        }
    });
}

/// File > Open…: lists the stored projects.
pub(crate) fn ask_open() {
    with_page(|page| page.window = Some(Window::Open(None)));
    let ctx = context();
    spawn_local(async move {
        match host::storage_list().await {
            Ok(names) => {
                let names = names.as_string().unwrap_or_default();
                let names = names.lines().map(str::to_string).collect();
                arrive(Arrived::Listed(names), &ctx);
            }
            Err(e) => arrive(Arrived::Failed(describe(e)), &ctx),
        }
    });
}

/// File > Save As…: asks for the name.
pub(crate) fn ask_name(app: &App) {
    let name = app.session.project.name.clone();
    with_page(|page| page.window = Some(Window::SaveAs(name)));
}

/// A name the browser's storage accepts, ending in the project extension.
fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\'))
        .take(100)
        .collect();
    let clean = clean.trim().trim_start_matches('.');
    let stem = if clean.is_empty() { "Untitled" } else { clean };
    let suffix = format!(".{}", prowave_project::EXTENSION);
    if stem.ends_with(&suffix) {
        stem.to_string()
    } else {
        format!("{stem}{suffix}")
    }
}

fn store(app: &mut App, name: String, ctx: &egui::Context) {
    let bytes = match storage::pack(&app.session.project) {
        Ok(bytes) => bytes,
        Err(e) => {
            app.session.ui.status = Some(trf("cannot save {}: {}", &[&name, &e]));
            return;
        }
    };
    let content = Box::new(file_commands::content(&app.session.project));
    let ctx = ctx.clone();
    spawn_local(async move {
        match host::storage_write(&name, &bytes).await {
            Ok(()) => arrive(Arrived::Saved(name, content), &ctx),
            Err(e) => {
                let message = trf("cannot save {}: {}", &[&name, &describe(e)]);
                arrive(Arrived::Failed(message), &ctx);
            }
        }
    });
}

/// File > Save to a project of the storage. Returns `false`: it is not saved until the
/// browser says so, so nothing may be discarded on the strength of this call.
pub(crate) fn save_to(app: &mut App, path: &Path) -> bool {
    match path.file_name().and_then(|s| s.to_str()) {
        Some(name) if path.starts_with(STORE) => store(app, name.to_string(), &context()),
        _ => ask_name(app),
    }
    false
}

/// File > Save A Copy As…: hands the project file to the user.
pub(crate) fn download(app: &mut App) -> bool {
    let name = file_name(&app.session.project.name);
    match storage::pack(&app.session.project) {
        Ok(bytes) => {
            host::download_file(&name, &bytes);
            app.session.ui.status = Some(trf("saved a copy: {}", &[&name]));
            true
        }
        Err(e) => {
            app.session.ui.status = Some(trf("cannot save {}: {}", &[&name, &e]));
            false
        }
    }
}

/// Hands the user the files of a bounce, as downloads.
pub(crate) fn deliver(files: &[(String, Vec<u8>)]) {
    for (name, bytes) in files {
        host::download_file(name, bytes);
    }
}

/// The Save As and Open windows of the browser's storage.
fn storage_window(app: &mut App, ctx: &egui::Context) {
    let Some(mut window) = with_page(|page| page.window.take()) else {
        return;
    };
    let title = match window {
        Window::SaveAs(_) => tr("Save As"),
        Window::Open(_) => tr("Open…"),
    };
    let mut open = true;
    let mut done = false;
    let mut choose = false;
    egui::Window::new(title)
        .id(egui::Id::unique("browser-storage"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .show(ctx, |ui| match &mut window {
            Window::SaveAs(name) => {
                ui.horizontal(|ui| {
                    ui.label(tr("Name"));
                    let field = ui.text_edit_singleline(name);
                    let entered =
                        field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button(tr("Save")).clicked() || entered {
                        store(app, file_name(name), ctx);
                        done = true;
                    }
                });
            }
            Window::Open(None) => {
                ui.spinner();
            }
            Window::Open(Some(names)) if names.is_empty() => {
                ui.label(tr("No projects are stored in this browser yet."));
                choose = ui.button(tr("Choose a File…")).clicked();
            }
            Window::Open(Some(names)) => {
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for name in names.iter() {
                            if ui.button(name).clicked() {
                                read(name.clone(), ctx);
                                done = true;
                            }
                        }
                    });
                ui.separator();
                choose = ui.button(tr("Choose a File…")).clicked();
            }
        });
    if choose {
        pick(&[prowave_project::EXTENSION]);
        done = true;
    }
    if open && !done {
        with_page(|page| page.window = Some(window));
    }
}
