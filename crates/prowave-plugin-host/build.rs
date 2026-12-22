//! Builds the tiny CLAP plug-in the tests load, so the C ABI is exercised for real.
//!
//! `cc` only builds static libraries now, and a CLAP plug-in is a shared object, so this
//! invokes the platform compiler directly: clang's `-dynamiclib` on macOS, `-shared -fPIC` on
//! Linux, and `cl /LD` on MSVC. The resulting path is passed to the tests.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=tests/fixture.c");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let host = std::env::var("HOST").unwrap_or_default();
    let target = std::env::var("TARGET").unwrap_or_default();
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    // Cross-compiling to Windows with MinGW (tests run under Wine) has a compiler for it; any
    // other cross build has none, and a fixture for the host could not be loaded by it.
    let mingw = os == "windows" && env == "gnu" && !host.contains("windows");
    if host != target && !mingw {
        println!("cargo:warning=cross-compiling: the CLAP ABI fixture is skipped");
        return;
    }
    let extension = if os == "windows" {
        "dll"
    } else if os == "macos" {
        "dylib"
    } else {
        "so"
    };
    let msvc = os == "windows" && env == "msvc";
    // The plug-ins, and two broken builds of them that crash or hang as they are loaded.
    for (variable, name, define) in [
        ("CLAP_FIXTURE", "clap_fixture", None),
        (
            "CLAP_FIXTURE_CRASH",
            "clap_fixture_crash",
            Some("CRASH_ON_INIT"),
        ),
        (
            "CLAP_FIXTURE_HANG",
            "clap_fixture_hang",
            Some("HANG_ON_INIT"),
        ),
    ] {
        let library = out.join(format!("lib{name}.{extension}"));
        let mut command = compiler(msvc, mingw);
        if msvc {
            command.arg("/nologo").arg("/LD").arg("/O2");
            command.arg(format!("/Fo{}", out.join(format!("{name}.obj")).display()));
            command.arg(format!("/Fe{}", library.display()));
            if let Some(define) = define {
                command.arg(format!("/D{define}"));
            }
            command
                .arg("tests/fixture.c")
                .args(["user32.lib", "advapi32.lib", "ws2_32.lib"]);
        } else {
            if os == "macos" {
                command.arg("-dynamiclib");
            } else {
                command.arg("-shared").arg("-fPIC");
            }
            if let Some(define) = define {
                command.arg(format!("-D{define}"));
            }
            command
                .arg("-O2")
                .arg("-o")
                .arg(&library)
                .arg("tests/fixture.c");
            if os == "windows" {
                command.args(["-luser32", "-ladvapi32", "-lws2_32"]);
            } else {
                command.arg("-lm");
            }
        }
        if !compile(command) {
            return;
        }
        println!("cargo:rustc-env={variable}={}", library.display());
    }
}

/// The C compiler. MSVC's `cl` is not on the path outside a developer prompt (a CI runner has
/// none): `cc` finds the installed one and gives it its include and library folders.
fn compiler(msvc: bool, mingw: bool) -> Command {
    if let Some(named) = std::env::var_os("CC") {
        return Command::new(named);
    }
    if msvc {
        let found = cc::Build::new().cargo_metadata(false).try_get_compiler();
        return found.map_or_else(|_| Command::new("cl"), |tool| tool.to_command());
    }
    Command::new(if mingw {
        "x86_64-w64-mingw32-gcc"
    } else {
        "cc"
    })
}

/// Runs the compiler; false when there is none (the tests that need the fixture skip).
fn compile(mut command: Command) -> bool {
    match command.status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            // The compiler is there but the fixture did not build: this is a real failure.
            panic!("the C fixture did not build: {status}");
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            // A build without a C toolchain is fine; the ABI test is skipped.
            println!(
                "cargo:warning=no C compiler for the CLAP test fixture; ABI tests are skipped"
            );
            false
        }
        Err(error) => panic!("cannot run the C compiler: {error}"),
    }
}
