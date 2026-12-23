//! `cargo xtask <task>` — the mandatory checks from AGENTS.md §3, in one place.
//!
//! - `check`: fmt, clippy -D warnings, tests, rt-check, miri (when unsafe code exists),
//!   cargo-deny, wasm-check, and the preset/wasm suites once their crates exist
//! - `wasm-check`: `cargo check --target wasm32-unknown-unknown` for the wasm-portable crates
//!   and the app
//! - `web`: the browser version (`--serve` to try it); see docs/WEB.md
//! - `rt-check`: the no-allocation tests for the audio thread (debug build, assert_no_alloc)
//! - `bench`: release build checked against the lightweight targets (startup, memory, binary
//!   size, 24-track DSP load); see bench.rs
//! - `dsp-bench`: release timings of the engine rendering 16 tracks and of the DSP loops that
//!   use SIMD; compare two builds on the same idle machine
//! - `reaper-bench`: the same songs rendered offline here and in REAPER; see reaper.rs
//! - `shots`: pictures of the GPUI interface with no display server; see shots.rs
//! - `status`: counts the working menu entries and roadmap items for the README; see status.rs
mod bench;
mod lines;
mod reaper;
mod shots;
mod status;
mod web;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Crates that must build for the browser (AGENTS.md §3.5: DSP parity on wasm32).
const WASM_CRATES: &[&str] = &["prowave-engine", "prowave-app"];
/// Crates whose `unsafe` code must pass miri (AGENTS.md §3).
const MIRI_CRATES: &[&str] = &["prowave-engine", "prowave-dsp", "prowave-instruments"];

fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().unwrap_or(here).to_path_buf()
}

/// Project-local tool installs (`cargo install --root target/tools-root ...`) are put first on
/// PATH, so tools like cargo-deny work without writing to ~/.cargo/bin.
fn cmd(program: &str) -> Command {
    let mut c = Command::new(program);
    let local = root().join("target").join("tools-root").join("bin");
    if local.is_dir() {
        let mut paths = vec![local];
        if let Some(p) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&p));
        }
        if let Ok(joined) = std::env::join_paths(paths) {
            c.env("PATH", joined);
        }
    }
    c.current_dir(root());
    c
}

fn crate_exists(name: &str) -> bool {
    root()
        .join("crates")
        .join(name)
        .join("Cargo.toml")
        .is_file()
}

struct Step<'a> {
    name: &'a str,
    program: &'a str,
    args: Vec<&'a str>,
    /// Extra environment variables for this step.
    env: Vec<(&'a str, String)>,
}

fn step<'a>(name: &'a str, program: &'a str, args: &[&'a str]) -> Step<'a> {
    Step {
        name,
        program,
        args: args.to_vec(),
        env: Vec::new(),
    }
}

fn run(s: &Step) -> bool {
    println!("\n==> {} ({} {})", s.name, s.program, s.args.join(" "));
    match cmd(s.program)
        .args(&s.args)
        .envs(s.env.iter().map(|(k, v)| (*k, v.as_str())))
        .status()
    {
        Ok(st) if st.success() => true,
        Ok(st) => {
            eprintln!("xtask: `{}` failed ({st})", s.name);
            false
        }
        Err(e) => {
            eprintln!("xtask: cannot run `{}`: {e}", s.program);
            false
        }
    }
}

fn tool_available(program: &str, args: &[&str]) -> bool {
    cmd(program)
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// True if any `.rs` file under `crates/<name>/src` contains an `unsafe` block or impl.
fn has_unsafe(name: &str) -> bool {
    fn scan(dir: &Path) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        entries.flatten().any(|e| {
            let p = e.path();
            if p.is_dir() {
                scan(&p)
            } else if p.extension().is_some_and(|x| x == "rs") {
                std::fs::read_to_string(&p).is_ok_and(|src| {
                    src.lines()
                        .filter(|l| !l.trim_start().starts_with("//"))
                        .any(|l| {
                            l.contains("unsafe {")
                                || l.contains("unsafe impl")
                                || l.contains("unsafe fn")
                        })
                })
            } else {
                false
            }
        })
    }
    scan(&root().join("crates").join(name).join("src"))
}

fn wasm_steps() -> Vec<Step<'static>> {
    WASM_CRATES
        .iter()
        .filter(|c| crate_exists(c))
        .map(|c| Step {
            env: vec![("RUSTFLAGS", web::rustflags())],
            ..step(
                "wasm-check",
                "cargo",
                &["check", "-p", c, "--target", "wasm32-unknown-unknown"],
            )
        })
        .collect()
}

fn dsp_bench_steps() -> Vec<Step<'static>> {
    let example = |name, example| {
        step(
            name,
            "cargo",
            &[
                "run",
                "--release",
                "-q",
                "-p",
                "prowave-engine",
                "--example",
                example,
            ],
        )
    };
    vec![
        example("engine render", "dsp_bench"),
        example("DSP kernels", "kernel_bench"),
    ]
}

fn rt_step() -> Step<'static> {
    // Tests named `*does_not_allocate` wrap `process()` in `assert_no_alloc` (debug only).
    step(
        "rt-check",
        "cargo",
        &[
            "test",
            "--workspace",
            "--no-fail-fast",
            "--",
            "does_not_allocate",
            "--nocapture",
        ],
    )
}

fn check() -> bool {
    let mut steps = vec![
        step("fmt", "cargo", &["fmt", "--all", "--check"]),
        step(
            "clippy",
            "cargo",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        step(
            "test",
            "cargo",
            &["test", "--workspace", "--no-fail-fast", "--", "--nocapture"],
        ),
        rt_step(),
    ];

    let unsafe_crates: Vec<&str> = MIRI_CRATES
        .iter()
        .copied()
        .filter(|c| crate_exists(c) && has_unsafe(c))
        .collect();
    if unsafe_crates.is_empty() {
        println!("xtask: no `unsafe` code in {MIRI_CRATES:?}; miri skipped");
    } else {
        // Miri needs nightly; `rustup +nightly component add miri`. It runs the lock-free
        // triple buffer's tests (the engine's other `unsafe` is Windows FFI, which miri cannot
        // run). On Windows the Stacked Borrows check trips over the test harness's own
        // allocator on every test, so it is turned off there; data races are still checked.
        for c in unsafe_crates {
            steps.push(Step {
                name: "miri",
                program: "cargo",
                args: vec!["+nightly", "miri", "test", "-p", c, "--lib", "triple"],
                env: if cfg!(windows) {
                    vec![("MIRIFLAGS", "-Zmiri-disable-stacked-borrows".to_string())]
                } else {
                    Vec::new()
                },
            });
        }
    }

    if tool_available("cargo", &["deny", "--version"]) {
        steps.push(step(
            "deny",
            "cargo",
            &["deny", "check", "advisories", "bans", "licenses", "sources"],
        ));
    } else {
        eprintln!(
            "xtask: cargo-deny is required: `cargo install cargo-deny --locked` \
             (or project-local: add `--root target/tools-root --target-dir target/tools`)"
        );
        return false;
    }

    steps.extend(wasm_steps());

    if crate_exists("prowave-dsp") {
        steps.push(step(
            "preset_compat",
            "cargo",
            &[
                "test",
                "-p",
                "prowave-dsp",
                "--test",
                "preset_compat",
                "--",
                "--nocapture",
            ],
        ));
    } else {
        println!("xtask: prowave-dsp not created yet; preset_compat skipped");
    }
    let mut failed = Vec::new();
    for s in &steps {
        if !run(s) {
            failed.push(s.name);
        }
    }
    if failed.is_empty() {
        println!("\nxtask check: all {} steps passed", steps.len());
        true
    } else {
        eprintln!("\nxtask check: FAILED {failed:?}");
        false
    }
}

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let rest: Vec<String> = std::env::args().skip(2).collect();
    let ok = match task.as_str() {
        "check" => check(),
        "wasm-check" => wasm_steps().iter().all(run),
        "rt-check" => run(&rt_step()),
        "bench" => bench::bench(&root()),
        "dsp-bench" => dsp_bench_steps().iter().all(run),
        "web" => web::web(&rest),
        "shots" => shots::shots(cmd("cargo"), &rest),
        "reaper-bench" => reaper::reaper_bench(&root(), &rest),
        "lines" => lines::run(&root(), &rest).unwrap_or_else(|e| {
            eprintln!("xtask lines: {e}");
            false
        }),
        "status" => match status::run(&root()) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("xtask status: {e}");
                false
            }
        },
        _ => {
            eprintln!(
                "usage: cargo xtask <check|wasm-check|rt-check|bench|dsp-bench|reaper-bench|lines|shots|status|web>"
            );
            false
        }
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
