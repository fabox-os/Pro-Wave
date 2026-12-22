//! `PROWAVE_PLUGIN_SANDBOX=strict` also takes the network away from a plug-in's process. It is
//! a test binary of its own because the variable is read by every process started from here.

#![cfg(target_os = "linux")]

use prowave_plugin_host::{load_sandboxed, scan_file, Format};
use std::path::Path;

#[test]
fn a_strict_plug_in_process_has_no_network() {
    let Some(fixture) = option_env!("CLAP_FIXTURE") else {
        return;
    };
    std::env::set_var("PROWAVE_PLUGIN_SANDBOX", "strict");
    let info = scan_file(Format::Clap, Path::new(fixture))
        .expect("scan")
        .remove(0);
    let program = Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"));
    let instance = load_sandboxed(&info, 48_000.0, 64, program).expect("the process starts");
    let mut processor = instance.processor();
    processor.set_param_norm(4, 1.0);
    let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
    processor.process(&mut l, &mut r);
    assert_eq!(
        (l[0], l[1], l[2]),
        (-1.0, 1.0, -1.0),
        "no network socket, local sockets still, no signals to others"
    );
}
