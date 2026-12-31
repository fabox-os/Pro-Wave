//! Ctlra's own F1 driver, fed by a stand-in libusb: no hardware needed.
#![cfg(target_os = "linux")]

use prowave_ctlra::{Hub, Kind};
use std::io::Write;
use std::process::Command;

#[test]
fn a_report_from_a_kontrol_f1_arrives_as_named_events() {
    let dir = std::env::temp_dir().join(format!("pw-ctlra-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let so = dir.join("libfakeusb.so");
    let built = Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(&so)
        .arg("-I")
        .arg(here.join("vendor/libusb"))
        .arg(here.join("tests/fake_libusb.c"))
        .status()
        .expect("a C compiler");
    assert!(built.success());
    let feed = dir.join("reports");
    std::fs::write(&feed, []).unwrap();
    std::env::set_var("PW_FAKE_USB", &feed);

    let mut hub = Hub::open(Some(&so)).expect("the stand-in loads");
    assert_eq!(hub.found(), 1, "the F1 is found");
    let drain = |hub: &mut Hub| {
        let mut out = Vec::new();
        for _ in 0..50 {
            while let Some(e) = hub.poll() {
                out.push(e);
            }
        }
        out
    };
    let send = |report: [u8; 22]| {
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&feed)
            .unwrap();
        f.write_all(&report).unwrap();
    };
    send([0; 22]);
    drain(&mut hub);

    // Every byte on: faders and knobs full, the encoder turned, pads and buttons down.
    let mut all = [0xff; 22];
    all[0] = 1;
    send(all);
    let events = drain(&mut hub);
    for e in &events {
        println!("{e:?}");
    }
    assert!(
        events.iter().all(|e| e.device == "Kontrol F1"),
        "{events:?}"
    );
    let slider = events
        .iter()
        .find(|e| e.kind == Kind::Slider && e.name == "Fader 1")
        .expect("Fader 1 moved");
    assert!(
        slider.value > 0.99 && slider.value <= 1.0,
        "{}",
        slider.value
    );
    assert!(events
        .iter()
        .any(|e| e.kind == Kind::Encoder && e.value != 0.0));
    assert!(events.iter().any(|e| e.kind == Kind::Pad && e.value > 0.0));
    assert!(events
        .iter()
        .any(|e| e.kind == Kind::Button && e.value == 1.0));

    // And released again.
    send([0; 22]);
    let events = drain(&mut hub);
    assert!(events.iter().any(|e| e.kind == Kind::Pad && e.value == 0.0));
    assert!(events
        .iter()
        .any(|e| e.kind == Kind::Button && e.value == 0.0));
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}
