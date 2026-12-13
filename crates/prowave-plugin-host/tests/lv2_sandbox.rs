//! LV2 plug-ins loaded sandboxed (the app's path, in a process of its own) load and process:
//! the format crosses to the child process and back, so an LV2 effect must never be routed
//! to another format's loader.
#![cfg(unix)]

use prowave_plugin_host::{installed, load_sandboxed, scan_file, Format};
use std::path::Path;

#[test]
#[ignore = "needs LV2 plug-ins installed on this machine"]
fn lv2_plugins_load_sandboxed() {
    let program = Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"));
    let mut checked = 0usize;
    for path in installed(Format::Lv2) {
        let found = match scan_file(Format::Lv2, &path) {
            Ok(found) => found,
            Err(_) => continue,
        };
        for info in found {
            // Effects only: sandboxed load of a non-effect is not this bug.
            let instance = match load_sandboxed(&info, 48_000.0, 64, program) {
                Ok(instance) => instance,
                Err(error) => {
                    if error.to_string().contains("not an audio effect")
                        || error.to_string().contains("NotAnEffect")
                    {
                        continue;
                    }
                    panic!("LV2 {} ({}) failed sandboxed: {error}", info.name, info.id);
                }
            };
            let mut processor = instance.processor();
            let (mut l, mut r) = ([0.25f32; 64], [0.25f32; 64]);
            processor.process(&mut l, &mut r);
            assert!(
                l.iter().all(|v| v.is_finite()) && r.iter().all(|v| v.is_finite()),
                "LV2 {} produced non-finite samples",
                info.name
            );
            checked += 1;
            if info.name.contains("Crusher") {
                println!(
                    "LV2 SANDBOX OK: {} ({} params)",
                    info.name,
                    instance.params().len()
                );
            }
        }
    }
    assert!(checked > 0, "no LV2 effects were loaded sandboxed");
}
