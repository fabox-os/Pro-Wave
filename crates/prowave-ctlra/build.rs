//! Compiles the vendored Ctlra drivers and the bridge (Linux only; see NOTICE).

fn main() {
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed=vendor");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    let mut b = cc::Build::new();
    b.std("gnu99")
        .warnings(false)
        .include("csrc")
        .include("vendor/ctlra")
        .include("vendor/libusb")
        .flag("-include")
        .flag("csrc/pw_usb_names.h");
    for file in [
        "ctlra.c",
        "event.c",
        "usb.c",
        "devices/3dconnexion.c",
        "devices/ni_kontrol_d2.c",
        "devices/ni_kontrol_f1.c",
        "devices/ni_kontrol_s2_mk2.c",
        "devices/ni_kontrol_s5.c",
        "devices/ni_kontrol_x1_mk2.c",
        "devices/ni_kontrol_z1.c",
        "devices/ni_maschine_jam.c",
        "devices/ni_maschine_mikro_mk2.c",
        "devices/ni_maschine_mikro_mk3.c",
        "devices/ni_maschine_mk3.c",
    ] {
        b.file(format!("vendor/ctlra/{file}"));
    }
    b.file("csrc/pw_ctlra.c")
        .file("csrc/pw_usb.c")
        // The drivers register themselves from constructors: keep every object.
        .link_lib_modifier("+whole-archive")
        .compile("pw_ctlra");
    println!("cargo:rustc-link-lib=dl");
    println!("cargo:rustc-link-lib=m");
}
