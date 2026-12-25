#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pro Wave with the GPUI interface: the application of `prowave-studio`, shown by the shell.

use std::ffi::{OsStr, OsString};
use std::time::Duration;

use gpui::{px, size, App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions};
use prowave_document::model::Project;
use prowave_document::{hosted_plugins, i18n, plugins, project_io};
use prowave_gpui::shell::Shell;
use prowave_studio::launch::Launch;
use prowave_studio::session::Session;
use prowave_studio::{tidemark, updater, vamp};
use prowave_ui_kit::Assets;

// Debug builds abort if the audio callback allocates (see `prowave-engine` output.rs).
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn platform() -> std::rc::Rc<dyn gpui::Platform> {
    #[cfg(target_os = "macos")]
    let platform = std::rc::Rc::new(gpui_platform_macos::MacPlatform::new(false));
    #[cfg(target_os = "windows")]
    let platform = std::rc::Rc::new(
        gpui_platform_windows::WindowsPlatform::new(false).expect("Windows platform"),
    );
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    let platform = gpui_platform_linux::current_platform(false);
    platform
}

/// What `--help` prints.
fn print_help() {
    println!("Pro Wave {} (GPUI interface)", env!("CARGO_PKG_VERSION"));
    println!();
    println!("Usage: prowave-gpui [options] [project.prowave] [audio files...]");
    println!();
    println!("  --play                    start playing on launch");
    println!("  --piano                   open the Piano Roll on launch");
    println!("  -h, --help                print this help and exit");
    println!("  -V, --version             print the version and exit");
    println!("  --scan-ladspa <file>      list the plug-ins in a LADSPA library, then exit");
    println!("  --scan-vamp <file>        list the analysers in a Vamp library, then exit");
    println!();
    println!("A .prowave path opens that project; other paths are imported as audio files.");
}

/// The runs that open no window: the child processes that read or host plug-ins, `--help` and
/// `--version`. Returns the exit code.
fn without_window(args: &[OsString]) -> Option<i32> {
    // The Plugin Manager reads each library in a copy of this program, so that a plug-in that
    // crashes does not take the app with it.
    if let [_, flag, path] = args {
        let path = std::path::Path::new(path);
        if flag == "--scan-ladspa" {
            return Some(plugins::scan_main(path));
        }
        if flag == "--scan-vamp" {
            return Some(vamp::scan_main(path));
        }
    }
    // A plug-in's own process: it serves the plug-in and never comes back here.
    prowave_plugin_host::serve_if_requested(args);
    if hosted_plugins::run_scan_if_requested(args) {
        return Some(0);
    }
    let flag = |name: &str| args.iter().any(|a| a == OsStr::new(name));
    if flag("--version") || flag("-V") {
        println!("Pro Wave {}", env!("CARGO_PKG_VERSION"));
        return Some(0);
    }
    if flag("--help") || flag("-h") {
        print_help();
        return Some(0);
    }
    // The egui app's measuring runs would otherwise be taken for audio files.
    for name in ["--bench", "--screenshot", "--layout-shots"] {
        if flag(name) {
            eprintln!("{name} is only in the egui app");
            return Some(2);
        }
    }
    None
}

/// Log to stderr; `RUST_LOG` overrides the default, as in the egui app.
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,wgpu_hal=error,prowave=info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

/// The session the window starts on: a new project, the audio output, the settings.
fn new_session() -> Session {
    let mut session = Session::new(Project::empty(), env!("CARGO_PKG_VERSION"));
    session.start_audio(true);
    session.load_settings();
    session.load_user_state();
    session
}

/// Whether a release file may replace this program. The releases hold the egui app, under the
/// name `prowave`: under another name this program only says that a newer one is out.
const INSTALLS_UPDATES: bool = matches!(env!("CARGO_BIN_NAME").as_bytes(), b"prowave");

fn main() {
    // Started by an update that is waiting for the program to close: put the update in place.
    if updater::run_helper_if_requested() {
        return;
    }
    let args: Vec<OsString> = std::env::args_os().collect();
    if let Some(code) = without_window(&args) {
        std::process::exit(code);
    }
    if INSTALLS_UPDATES {
        updater::clean_up_after_update();
    }
    init_logging();
    i18n::init();
    project_io::remove_stale_media(
        Duration::from_secs(7 * 24 * 3600),
        &tidemark::protected_media_dirs(&tidemark::root()),
    );
    let launch = Launch::parse(args.into_iter().skip(1));
    Application::with_platform(platform())
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            prowave_ui_kit::init(cx);
            let mut session = new_session();
            session.ui.update_auto = updater::auto_enabled();
            if cfg!(target_os = "macos") {
                prowave_gpui::shell::install_system_menus(&session, cx);
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.on_app_quit(|_| async { project_io::remove_session_media() })
                .detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1470.0), px(920.0)),
                    cx,
                ))),
                window_min_size: Some(size(px(1024.0), px(700.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Pro Wave".into()),
                    ..Default::default()
                }),
                app_id: Some("studio.prowave.Studio".into()),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |window, cx| {
                let shell = Shell::open(session, window, cx);
                shell.update(cx, |shell, cx| {
                    shell.start(&launch, window, cx);
                    shell.start_updates(INSTALLS_UPDATES, window, cx);
                });
                // The panel windows do not keep the program running by themselves.
                cx.observe_release(&shell, |_, cx| cx.quit()).detach();
                shell
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    tracing::error!("the window could not be opened: {error}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}
