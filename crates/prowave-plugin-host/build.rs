//! Builds the tiny CLAP and VST3 plug-ins the tests load, so the C ABI is exercised for real.
//!
//! `cc` only builds static libraries now, and a CLAP plug-in is a shared object, so this
//! invokes the platform compiler directly: clang's `-dynamiclib` on macOS, `-shared -fPIC` on
//! Linux, and `cl /LD` on MSVC. The resulting path is passed to the tests.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=tests/fixture.c");
    println!("cargo:rerun-if-changed=tests/vst3_instrument_fixture.c");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=PROWAVE_REQUIRE_NATIVE_VST3_FIXTURE");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let host = std::env::var("HOST").unwrap_or_default();
    let target = std::env::var("TARGET").unwrap_or_default();
    if host != target {
        // A fixture for the host cannot be loaded by tests for another target; skip it.
        println!("cargo:warning=cross-compiling: the CLAP and VST3 ABI fixtures are skipped");
        return;
    }
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let source = Path::new("tests/fixture.c");
    let library = if os == "windows" {
        out.join("clap_fixture.dll")
    } else if os == "macos" {
        out.join("libclap_fixture.dylib")
    } else {
        out.join("libclap_fixture.so")
    };

    let mut command = if os == "windows" && env == "msvc" {
        let mut command = Command::new(std::env::var("CC").unwrap_or_else(|_| "cl".to_string()));
        command
            .arg("/nologo")
            .arg("/LD")
            .arg("/O2")
            .arg(format!("/Fo{}", out.join("fixture.obj").display()))
            .arg(format!("/Fe{}", library.display()))
            .arg(source);
        command
    } else {
        let mut command = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".to_string()));
        if os == "macos" {
            command.arg("-dynamiclib");
        } else {
            command.arg("-shared").arg("-fPIC");
        }
        command.arg("-O2").arg("-o").arg(&library).arg(source);
        command
    };
    match command.status() {
        Ok(status) if status.success() => {
            println!("cargo:rustc-env=CLAP_FIXTURE={}", library.display());
        }
        Ok(status) => {
            // The compiler is there but the fixture did not build: this is a real failure.
            panic!("the C fixture did not build: {status}");
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            // A build without a C toolchain is fine; the ABI test is skipped.
            println!(
                "cargo:warning=no C compiler for the CLAP test fixture; ABI tests are skipped"
            );
        }
        Err(error) => panic!("cannot run the C compiler: {error}"),
    }
    if std::env::var("CARGO_CFG_TARGET_POINTER_WIDTH").as_deref() == Ok("64")
        && matches!(os.as_str(), "linux" | "macos" | "windows")
    {
        build_vst3_fixture(&out, &os, &env);
    }
}

/// Native instrument test fixture. Mac modules must be real CFBundle directories; Windows
/// modules are PE DLLs whose path has the VST3 extension. CI may require the toolchain rather
/// than silently skipping the test on a machine without one.
fn build_vst3_fixture(out: &Path, os: &str, env: &str) {
    let source = Path::new("tests/vst3_instrument_fixture.c");
    let module = out.join("prowave_instrument_fixture.vst3");
    let library = if os == "macos" {
        let contents = module.join("Contents");
        let bin = contents.join("MacOS");
        std::fs::create_dir_all(&bin).expect("fixture bundle directory");
        std::fs::write(contents.join("Info.plist"), r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>prowave_instrument_fixture</string>
<key>CFBundleIdentifier</key><string>org.prowave.test.instrument-fixture</string>
<key>CFBundleName</key><string>ProWave Instrument ABI Fixture</string>
<key>CFBundlePackageType</key><string>BNDL</string>
<key>CFBundleVersion</key><string>1</string>
</dict></plist>"#).expect("fixture Info.plist");
        bin.join("prowave_instrument_fixture")
    } else {
        module.clone()
    };
    let mut command = if os == "windows" && env == "msvc" {
        let mut command = Command::new(std::env::var("CC").unwrap_or_else(|_| "cl".into()));
        command
            .args(["/nologo", "/std:c11", "/LD", "/O2"])
            .arg(format!("/Fo{}", out.join("vst3_fixture.obj").display()))
            .arg(source)
            .arg("/link")
            .arg(format!("/OUT:{}", library.display()))
            .arg(format!(
                "/IMPLIB:{}",
                out.join("vst3_fixture.lib").display()
            ));
        command
    } else {
        let mut command = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()));
        command.arg("-std=c11");
        if os == "macos" {
            command.arg("-bundle");
        } else {
            command.args(["-shared", "-fPIC"]);
        }
        command.arg("-O2").arg("-o").arg(&library).arg(source);
        command
    };
    match command.status() {
        Ok(status) if status.success() => {
            println!("cargo:rustc-env=PROWAVE_VST3I_FIXTURE={}", module.display());
        }
        Ok(status) => panic!("the VST3 instrument C fixture did not build: {status}"),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            assert!(
                std::env::var_os("PROWAVE_REQUIRE_NATIVE_VST3_FIXTURE").is_none(),
                "native VST3 instrument fixture requires a C compiler"
            );
            println!("cargo:warning=no native C compiler for the VST3 instrument fixture; ABI test skipped");
        }
        Err(error) => panic!("cannot run VST3 instrument fixture compiler: {error}"),
    }
}
