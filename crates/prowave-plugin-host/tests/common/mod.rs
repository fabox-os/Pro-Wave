//! What the integration tests share.
// Each test binary uses a part of this.
#![allow(dead_code)]

use std::path::Path;
use std::time::{Duration, Instant};

/// The path of one build of the C test plug-in, as `build.rs` made it. A computer without a C
/// compiler skips the tests that need it. In CI a missing plug-in is a failure: a test that
/// was skipped proves nothing.
fn built(path: Option<&'static str>, name: &str) -> Option<&'static str> {
    if path.is_none() {
        assert!(
            std::env::var_os("CI").is_none(),
            "build.rs built no {name} (no C compiler found?), so nothing here can be tested"
        );
        eprintln!("skipped: build.rs built no {name}");
    }
    path
}

pub fn fixture_path() -> Option<&'static str> {
    built(option_env!("CLAP_FIXTURE"), "CLAP_FIXTURE")
}

pub fn crash_path() -> Option<&'static str> {
    built(option_env!("CLAP_FIXTURE_CRASH"), "CLAP_FIXTURE_CRASH")
}

pub fn hang_path() -> Option<&'static str> {
    built(option_env!("CLAP_FIXTURE_HANG"), "CLAP_FIXTURE_HANG")
}

/// The program a plug-in's own process is.
pub fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"))
}

/// Waits until `done` is true. The other process answers within a few ticks, but a crash is
/// only seen once the system has finished with the dead process, which on macOS and Windows
/// (their crash reporters) takes seconds.
pub fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < until, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What the test plug-in could do from inside its process (its "Reach" parameter; see
/// `fixture.c`): 1 where it worked, -1 where it was refused, 0 where it was not tried.
#[derive(Debug, Default)]
pub struct Reach {
    pub started_a_program: f32,
    pub local_socket: f32,
    pub signalled_the_host: f32,
    pub connected: f32,
    pub connect_error: f32,
    pub read_a_file: f32,
    pub wrote_a_file: f32,
    pub in_app_container: f32,
    pub start_error: f32,
}

/// Gives the plug-in something to reach for: a TCP port that listens and a file of the user's.
/// The plug-in's processes started from now on are told of them.
pub fn set_the_bait() {
    static BAIT: std::sync::OnceLock<std::net::TcpListener> = std::sync::OnceLock::new();
    BAIT.get_or_init(|| {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("its number").port();
        let folder = std::env::temp_dir().join(format!("prowave-bait-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join("secret.txt");
        std::fs::write(&file, "the user's").expect("a file");
        std::env::set_var("PROWAVE_FIXTURE_PORT", port.to_string());
        std::env::set_var("PROWAVE_FIXTURE_FILE", &file);
        listener
    });
}

pub fn reach(instance: &prowave_plugin_host::Instance) -> Reach {
    let mut processor = instance.processor();
    // The connection may take seconds to be refused: wait for the block however long it is.
    processor.set_offline(true);
    processor.set_param_norm(4, 1.0);
    let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
    processor.process(&mut l, &mut r);
    processor.set_param_norm(4, 0.0);
    processor.process(&mut [0.0; 16], &mut [0.0; 16]);
    processor.set_offline(false);
    Reach {
        started_a_program: l[0],
        local_socket: l[1],
        signalled_the_host: l[2],
        connected: l[3],
        connect_error: l[4],
        read_a_file: l[5],
        wrote_a_file: l[6],
        in_app_container: l[7],
        start_error: l[8],
    }
}

/// The test plug-in's gain effect, loaded in a process of its own.
pub fn load_gain() -> Option<Result<prowave_plugin_host::Instance, prowave_plugin_host::Error>> {
    let info = prowave_plugin_host::scan_file(
        prowave_plugin_host::Format::Clap,
        Path::new(fixture_path()?),
    )
    .expect("the test plug-ins scan")
    .remove(0);
    Some(prowave_plugin_host::load_sandboxed(
        &info,
        48_000.0,
        128,
        program(),
    ))
}

/// Whether this is Wine, which takes some of Windows' restrictions without enforcing them.
#[cfg(windows)]
pub fn under_wine() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(name: *const u8) -> *mut std::ffi::c_void;
        fn GetProcAddress(module: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
    }
    // SAFETY: NUL-terminated names; `ntdll` is loaded in every process.
    unsafe {
        let ntdll = GetModuleHandleA(c"ntdll".as_ptr().cast());
        !GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_null()
    }
}

#[cfg(not(windows))]
pub fn under_wine() -> bool {
    false
}
