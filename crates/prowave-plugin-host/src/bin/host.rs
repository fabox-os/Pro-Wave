//! A plug-in's own process, and the scanning child, for the crate's tests. The app does the
//! same from its own program.
fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if prowave_plugin_host::serve_scan_if_requested(&args) {
        return;
    }
    prowave_plugin_host::serve_if_requested(&args);
    eprintln!("usage: prowave-plugin-host --plugin-host <arguments>");
    std::process::exit(2);
}
