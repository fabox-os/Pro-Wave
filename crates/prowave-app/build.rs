//! Windows only: embeds the Pro Wave icon and product name in the program file, so Explorer,
//! shortcuts, taskbar pins and the window show the logo. Other targets set their icons at run
//! time or through their package files (dist/linux, dist/macos).
fn main() {
    println!("cargo:rerun-if-changed=assets/prowave.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The icon is resource 1, which GPUI gives its windows. The manifest is GPUI's own.
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/prowave.ico")
        .set("ProductName", "Pro Wave")
        .set("FileDescription", "Pro Wave");
    // An icon is not worth failing a build over (e.g. no Windows SDK resource compiler).
    if let Err(e) = res.compile() {
        println!("cargo:warning=could not embed the Windows icon: {e}");
    }
}
