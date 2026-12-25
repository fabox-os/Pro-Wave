#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pro Wave: the application of `prowave-studio`, shown by the GPUI shell.

use std::ffi::{OsStr, OsString};
use std::time::{Duration, Instant};

use gpui::{App, Application};
use prowave_app::platform::{self, bench};
use prowave_app::shell::Shell;
use prowave_document::model::Project;
use prowave_document::{hosted_plugins, i18n, plugins, project_io};
use prowave_studio::launch::Launch;
use prowave_studio::session::Session;
use prowave_studio::{file_commands, mix_bench, redraw, tidemark, updater, vamp};
use prowave_ui_kit::Assets;

// Debug builds abort if the audio callback allocates (see `prowave-engine` output.rs).
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn system() -> std::rc::Rc<dyn gpui::Platform> {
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
    println!(
        "Pro Wave {} — a music production app in Rust",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("Usage: prowave [options] [project.prowave] [audio files...]");
    println!();
    println!("  --play                    start playing on launch");
    println!("  --piano                   open the Piano Roll on launch");
    println!("  -h, --help                print this help and exit");
    println!("  -V, --version             print the version and exit");
    println!("  --bench <file>            measure startup, memory and DSP load, then exit");
    println!("  --scan-ladspa <file>      list the plug-ins in a LADSPA library, then exit (the");
    println!("                            Plugin Manager reads each library in a child process)");
    println!("  --scan-vamp <file>        list the analysers in a Vamp library, then exit");
    println!();
    println!("A .prowave path opens that project; other paths are imported as audio files.");
}

/// The runs that open no window: the mix bench, the child processes that read or host
/// plug-ins, `--help` and `--version`. Returns the exit code.
fn without_window(args: &[OsString]) -> Option<i32> {
    if let Some(code) = mix_bench::requested(args) {
        return Some(code);
    }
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
    None
}

/// Log to stderr; `RUST_LOG` overrides the default (warnings, plus info from Pro Wave; the
/// Vulkan loader's harmless layer-manifest warnings from `wgpu_hal` are hidden).
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,wgpu_hal=error,prowave=info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

/// The session the window starts on: a new project, the audio output, the settings. A
/// measuring run leaves the user's state alone.
fn new_session(measuring: bool) -> Session {
    let mut session = Session::new(Project::empty(), env!("CARGO_PKG_VERSION"));
    session.start_audio(!measuring);
    session.load_settings();
    if !measuring {
        session.load_user_state();
        session.ui.update_auto = updater::auto_enabled();
    } else if let Some(n) = std::env::var("PROWAVE_BENCH_TRACKS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        session.project = prowave_studio::bench::many_tracks(n.clamp(1, 1000));
        session.saved = file_commands::content(&session.project);
        session.history.reset(&session.project);
    }
    session
}

fn main() {
    let started = Instant::now();
    // Started by an update that is waiting for the program to close: put the update in place.
    if updater::run_helper_if_requested() {
        return;
    }
    let args: Vec<OsString> = std::env::args_os().collect();
    if let Some(code) = without_window(&args) {
        std::process::exit(code);
    }
    let measure = bench::requested(&args);
    if measure.is_none() {
        updater::clean_up_after_update();
    }
    // Release builds: on a crash, write a report to the temp folder instead of a raw panic.
    human_panic::setup_panic!(human_panic::Metadata::new(
        "Pro Wave",
        env!("CARGO_PKG_VERSION")
    ));
    init_logging();
    i18n::init();
    project_io::remove_stale_media(
        Duration::from_secs(7 * 24 * 3600),
        &tidemark::protected_media_dirs(&tidemark::root()),
    );
    // A benchmark run takes no other arguments.
    let launch = if measure.is_some() {
        Launch::default()
    } else {
        Launch::parse(args.into_iter().skip(1))
    };
    Application::with_platform(system())
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            prowave_ui_kit::init(cx);
            platform::window::install(cx);
            let session = new_session(measure.is_some());
            if cfg!(target_os = "macos") {
                prowave_app::shell::install_system_menus(&session, cx);
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.on_app_quit(|_| async { project_io::remove_session_media() })
                .detach();
            let options = platform::window::options(cx);
            let probe = measure.clone().map(|out| bench::Probe::new(out, started));
            let opened = cx.open_window(options, move |window, cx| {
                if let Some(specs) = window.gpu_specs() {
                    redraw::set_software(specs.is_software_emulated);
                }
                let shell = Shell::open(session, window, cx);
                if let Some(probe) = probe {
                    hosted_plugins::scan(false);
                    probe.watch(window);
                } else {
                    shell.update(cx, |shell, cx| {
                        shell.start(&launch, window, cx);
                        shell.start_updates(window, cx);
                    });
                }
                // The panel windows do not keep the program running by themselves.
                cx.observe_release(&shell, |_, cx| cx.quit()).detach();
                #[cfg(target_os = "macos")]
                platform::menu_report::start(shell.clone(), window, cx);
                shell
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    tracing::error!("the window could not be opened: {error}");
                    if let Some(out) = &measure {
                        bench::report_without_window(out, &error.to_string());
                    } else {
                        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                        platform::relaunch::on_x11();
                    }
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}
