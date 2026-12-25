use super::*;
use crate::model::Insert;

#[test]
fn a_preset_sets_its_response_and_length_and_keeps_the_mix() {
    let mut base = FxKind::Reverb.defaults();
    base[sd::DRY] = -3.0;
    base[sd::WET] = -9.0;
    base[sd::REVERSE] = 1.0;
    let p = preset_params(&base, 4);
    assert_eq!(p[sd::IR_INDEX], 4.0);
    assert_eq!(p[sd::IR_TYPE], 0.0);
    assert_eq!(p[sd::LENGTH], 6.0);
    assert_eq!(p[sd::REVERSE], 0.0);
    assert_eq!((p[sd::DRY], p[sd::WET]), (-3.0, -9.0));
    assert_eq!(
        FxKind::Reverb.clamp_params(p),
        p,
        "every setting is in range"
    );
    for i in 0..IR_NAMES.len() {
        let q = preset_params(&base, i);
        assert_eq!(FxKind::Reverb.clamp_params(q), q);
    }
}

#[test]
fn a_db_fader_runs_from_minus_infinity_to_the_maximum_and_back() {
    let info = FxKind::Reverb.params()[sd::DRY];
    assert_eq!(db_to_pos(-96.0, &info), 0.0);
    assert!((db_to_pos(6.0, &info) - 1.0).abs() < 1e-5);
    for db in [-50.0, -20.0, -12.5, -7.0, 0.0, 6.0] {
        let back = pos_to_db(db_to_pos(db, &info), &info);
        assert!((back - db).abs() < 0.05, "{db} -> {back}");
    }
    assert_eq!(pos_to_db(0.0, &info), -96.0);
}

#[test]
fn the_readouts_use_the_units_of_the_reference() {
    assert_eq!(readout_text(sd::PREDELAY, 15.0), "15 ms");
    assert_eq!(readout_text(sd::LENGTH, 4.52), "4.52 s");
    assert_eq!(readout_text(sd::SIZE, 100.0), "100 %");
    assert_eq!(readout_text(sd::XOVER, 710.0), "710 Hz");
    assert_eq!(readout_text(sd::DRY, -12.5), "-12.5 dB");
    assert_eq!(readout_text(sd::WET, -96.0), "-∞ dB");
}

fn click_wav(frames: usize, at: usize) -> Vec<u8> {
    let data = frames as u32 * 4;
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&3u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&48_000u32.to_le_bytes());
    v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&32u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    for i in 0..frames {
        v.extend_from_slice(&(if i == at { 1.0f32 } else { 0.0 }).to_le_bytes());
    }
    v
}

#[test]
fn choosing_a_file_switches_the_response_sets_its_length_and_a_bad_file_changes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("hall.wav");
    std::fs::write(&path, click_wav(48_000 * 3, 500)).expect("write");
    let mut ins = Insert::new(FxKind::Reverb);
    let mut edits = Vec::new();
    choose_ir_file(&mut ins, &mut edits, &path);
    assert_eq!(ir_kind(&ins.params), 2);
    assert!(ins.ir_file.is_some());
    assert!(
        (ins.params[sd::LENGTH] - 3.0).abs() < 0.01,
        "Length is the file's length"
    );
    assert_eq!(edits.len(), 2, "both settings are reported as edits");
    assert_eq!(
        crate::ir_files::label(ins.ir_file.expect("file")),
        "hall.wav"
    );
    assert!(ir_file_error(ins.ir_file).is_none());
    // A file that is not audio changes nothing and says why.
    let junk = dir.path().join("junk.wav");
    std::fs::write(&junk, b"nope").expect("write");
    let before = ins;
    let mut edits = Vec::new();
    choose_ir_file(&mut ins, &mut edits, &junk);
    assert_eq!(ins, before);
    assert!(edits.is_empty());
    assert!(ir_file_error(ins.ir_file).is_some());
    // Choosing a good one again clears the message.
    choose_ir_file(&mut ins, &mut Vec::new(), &path);
    assert!(ir_file_error(ins.ir_file).is_none());
}
