//! Listing a file in a child process: a plug-in that crashes or hangs as it is loaded costs
//! that file and no more than the time limit.

use prowave_plugin_host::{scan_in_child, Format, ScanOutcome};
use std::path::Path;
use std::time::{Duration, Instant};

fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"))
}

fn scan(fixture: &str, limit: Duration) -> ScanOutcome {
    scan_in_child(program(), Format::Clap, Path::new(fixture), limit)
}

#[test]
fn a_good_file_lists_its_effects_and_instruments() {
    let Some(fixture) = option_env!("CLAP_FIXTURE") else {
        return;
    };
    let ScanOutcome::Listed(found) = scan(fixture, Duration::from_secs(30)) else {
        panic!("the fixture lists");
    };
    let names: Vec<(&str, bool)> = found
        .iter()
        .map(|i| (i.name.as_str(), i.instrument))
        .collect();
    assert_eq!(names, [("Test Gain", false), ("Test Synth", true)]);
}

#[test]
fn a_file_that_crashes_while_being_listed_is_reported() {
    let Some(fixture) = option_env!("CLAP_FIXTURE_CRASH") else {
        return;
    };
    assert_eq!(scan(fixture, Duration::from_secs(30)), ScanOutcome::Failed);
}

#[test]
fn a_file_that_hangs_while_being_listed_is_given_the_time_limit_only() {
    let Some(fixture) = option_env!("CLAP_FIXTURE_HANG") else {
        return;
    };
    let limit = Duration::from_millis(700);
    let started = Instant::now();
    assert_eq!(scan(fixture, limit), ScanOutcome::TimedOut);
    let took = started.elapsed();
    assert!(took >= limit, "{took:?}");
    assert!(took < limit + Duration::from_secs(5), "{took:?}");
}

#[test]
fn a_file_that_is_not_there_is_a_failure() {
    assert_eq!(
        scan("/nonexistent/none.clap", Duration::from_secs(30)),
        ScanOutcome::Failed
    );
}
