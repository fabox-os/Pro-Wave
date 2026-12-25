use super::*;
use crate::model::Track;
use crate::ViewState;
use prowave_engine::drum_machine::PadKind;

fn wav(path: &std::path::Path, frames: usize) {
    let data = frames as u32 * 2;
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&44_100u32.to_le_bytes());
    v.extend_from_slice(&88_200u32.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    v.extend(std::iter::repeat_n(0u8, data as usize));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, v).unwrap();
}

fn project() -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    p.tracks.push(Track::new("Beats", TrackKind::Instrument));
    p
}

#[test]
fn an_unreadable_sample_leaves_its_pad_alone_and_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Kit");
    wav(&root.join("Kick.wav"), 2000);
    std::fs::write(root.join("Snare.wav"), b"this is not audio").unwrap();
    let listing = crate::shelf_kit::read_folder(&root, &AtomicBool::new(false));
    let mut p = project();
    let (put, failed) = load_kit(&mut p, 0, &listing);
    assert_eq!((put, failed), (1, 1));
    let kit = p.tracks[0].drums.as_ref().unwrap();
    assert_ne!(
        kit.pads[2].settings.kind,
        PadKind::Sample,
        "the snare pad is as it was"
    );
}

#[test]
fn a_kit_folder_is_read_and_put_on_the_pads_of_the_selected_track() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Kit");
    for f in [
        "Kick 1.wav",
        "Snare 1.wav",
        "Clap 1.wav",
        "Closed Hat.wav",
        "Open Hat.wav",
        "Loop 120bpm.wav",
    ] {
        wav(&root.join(f), 2000);
    }
    let mut shelf = Shelf::default();
    shelf.read(root);
    let begun = std::time::Instant::now();
    let mut s = ViewState::new();
    s.shelf = shelf;
    s.shelf.open = true;
    let mut p = project();
    while s.shelf.reading.is_some() {
        assert!(begun.elapsed().as_secs() < 20, "the folder was not read");
        s.shelf.poll();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(s.shelf.listing.samples.len(), 6);
    let listing = s.shelf.listing.clone();
    let (put, failed) = load_kit(&mut p, 0, &listing);
    assert_eq!((put, failed), (5, 0), "the loop is not put on a pad");
    let kit = p.tracks[0]
        .drums
        .as_ref()
        .expect("the track has a drum machine now");
    let name = |pad: usize| {
        kit.pads[pad]
            .sample()
            .and_then(|f| f.file_name())
            .map(|n| n.to_string_lossy().into_owned())
    };
    assert_eq!(name(0).as_deref(), Some("Kick 1.wav"));
    assert_eq!(name(2).as_deref(), Some("Snare 1.wav"));
    assert_eq!(name(3).as_deref(), Some("Clap 1.wav"));
    assert_eq!(name(6).as_deref(), Some("Closed Hat.wav"));
    assert_eq!(name(10).as_deref(), Some("Open Hat.wav"));
    assert_eq!(kit.pads[0].settings.kind, PadKind::Sample);
    // A pad without a sample keeps its synthesized drum.
    assert_ne!(kit.pads[1].settings.kind, PadKind::Sample);
}
