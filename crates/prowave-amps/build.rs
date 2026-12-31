//! Compiles the vendored C++ (see NOTICE) and the bridges in `cpp/`.

use std::path::{Path, PathBuf};

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            files(&path, ext, out);
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
    out.sort();
}

fn build(std: &str) -> cc::Build {
    let mut b = cc::Build::new();
    // Audio code: optimised in every profile, and quiet about upstream's warnings.
    b.cpp(true).opt_level(3).warnings(false);
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // cl.exe has no GNU dialects, and only defines M_PI on request.
        b.std(&std.replace("gnu++", "c++"));
        b.define("_USE_MATH_DEFINES", None);
        // Without this a thrown error (a file that is no model) ends the whole program.
        b.flag("/EHsc");
    } else {
        b.std(std);
    }
    b
}

fn main() {
    println!("cargo:rerun-if-changed=cpp");
    println!("cargo:rerun-if-changed=vendor");

    let gx = Path::new("vendor/guitarix");
    let mut units = Vec::new();
    files(Path::new("cpp/units"), "cpp", &mut units);
    let mut b = build("gnu++17");
    b.files(units)
        .file("cpp/pw_guitarix.cpp")
        .file(gx.join("gx_head/engine/gx_resampler.cpp"))
        .file(gx.join("zita-resampler-1.1.0/resampler.cc"))
        .file(gx.join("zita-resampler-1.1.0/resampler-table.cc"))
        .include("cpp");
    for dir in [
        "zita-resampler-1.1.0",
        "headers",
        "faust-generated",
        "LV2/DSP",
        "LV2/DSP/tube_tables",
        "gx_head/engine",
        "gx_head/engine/tabels",
    ] {
        b.include(gx.join(dir));
    }
    b.compile("pw_guitarix");

    let nam = Path::new("vendor/nam");
    let mut sources = Vec::new();
    files(&nam.join("NAM"), "cpp", &mut sources);
    // NAM's model types register themselves from static initialisers: keep every object.
    build("c++20")
        .files(sources)
        .file("cpp/pw_nam.cpp")
        .define("NAM_SAMPLE_FLOAT", None)
        .include(nam)
        .include(nam.join("Dependencies/eigen"))
        .include(nam.join("Dependencies/nlohmann"))
        .include(gx.join("zita-resampler-1.1.0"))
        .link_lib_modifier("+whole-archive")
        .compile("pw_nam");
}
