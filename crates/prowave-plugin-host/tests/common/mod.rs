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
