use super::*;
use crate::export_tracks::tests::two_tracks;
use prowave_engine::{AutoPoint, AutoTarget};

fn chunk<'a>(bytes: &'a [u8], id: &[u8; 4]) -> &'a [u8] {
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let len = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
        let len = len as usize;
        if &bytes[at..at + 4] == id {
            return &bytes[at + 8..at + 8 + len];
        }
        at += 8 + len + (len & 1);
    }
    &[]
}

/// Two one-bar tracks as mono objects, the second going from left to right over the bar.
fn room() -> Project {
    let mut p = two_tracks();
    p.atmos.on = true;
    for t in &mut p.tracks {
        t.params.spatial.role = Role::Object;
        t.params.spatial.stereo = false;
    }
    let x = AutoTarget::Position { axis: 0 };
    let lane = p.tracks[1].auto.lane_mut(x);
    *lane = vec![AutoPoint::new(0.0, -1.0), AutoPoint::new(4.0, 1.0)];
    p
}

/// The `X` of every block of the `n`th object.
fn xs(axml: &str, n: usize) -> Vec<f32> {
    let channel = format!("audioChannelFormatID=\"AC_0003{:04x}\"", 0x100b + n);
    let start = axml.find(&channel).unwrap_or(axml.len());
    let body = &axml[start..];
    let body = &body[..body.find("</audioChannelFormat>").unwrap_or(body.len())];
    body.split("<position coordinate=\"X\">")
        .skip(1)
        .filter_map(|s| s.split('<').next()?.parse().ok())
        .collect()
}

#[test]
fn a_master_holds_the_bed_the_objects_and_where_they_moved() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let p = room();
    let path = dir.path().join("master.wav");
    let mut s = UiState::new();
    start(&p, &mut s, Options::default(), path.clone());
    let job = s.file_menu.adm.job.take().ok_or("no job")?;
    assert!(job.wait()?.is_some());
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 12);
    // Two bars at 120 bpm: 4 s.
    let data = chunk(&bytes, b"data");
    assert_eq!(data.len(), 4 * 48_000 * 12 * 3);
    let peak = |channel: usize| {
        data.as_chunks::<36>()
            .0
            .iter()
            .map(|f| {
                let at = channel * 3;
                (i32::from_le_bytes([0, f[at], f[at + 1], f[at + 2]]) >> 8).unsigned_abs()
            })
            .max()
            .unwrap_or(0)
    };
    // The notes are in the objects, and nothing is left in the bed.
    assert!(peak(10) > 100_000 && peak(11) > 100_000);
    assert!((0..10).all(|c| peak(c) < 4), "the bed is not silent");

    let axml = std::str::from_utf8(chunk(&bytes, b"axml")).map_err(|e| e.to_string())?;
    assert_eq!(xs(axml, 0), [0.0]);
    let moving = xs(axml, 1);
    assert!(moving.len() > 150, "{}", moving.len());
    assert_eq!(moving.first(), Some(&-1.0));
    assert!(moving.windows(2).all(|w| w[1] > w[0]));
    assert!(moving.last().is_some_and(|x| *x > 0.98));
    // The scratch file is gone.
    assert_eq!(
        std::fs::read_dir(dir.path())
            .map_err(|e| e.to_string())?
            .count(),
        1
    );
    Ok(())
}

#[test]
fn a_muted_track_takes_no_object() {
    let mut p = room();
    p.tracks[0].mute = true;
    let sources = crate::atmos::objects(&master_copy(&p));
    assert_eq!(sources.len(), 1);
    assert_eq!(object_name(&p, sources[0]), "Lead/2");
}

#[test]
fn nothing_is_exported_until_dolby_atmos_is_on() {
    let dir = tempfile::tempdir().ok();
    let mut p = two_tracks();
    let mut s = UiState::new();
    crate::menus::apply("Project as ADM BWF…", &mut p, &mut s);
    assert!(s.file_menu.adm.is_open());
    let mut h = crate::ui_test::Harness::new(900.0, 700.0);
    h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
    assert!(!p.atmos.on);
    let path = dir
        .as_ref()
        .map(|d| d.path().join("a.wav"))
        .unwrap_or_default();
    let got = export(&p, Options::default(), &path, &Progress::default());
    assert!(got.is_err() && !path.exists());
}
