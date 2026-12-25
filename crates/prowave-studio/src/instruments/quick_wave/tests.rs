use super::*;
use prowave_engine::sample_file::SampleData;
use std::sync::Arc;

/// Silence, a second of sound, silence.
fn wave() -> Arc<Wave> {
    let mut frames = vec![[0.0f32; 2]; 30_000];
    for f in &mut frames[5_000..20_000] {
        *f = [0.5, -0.5];
    }
    Arc::new(Wave::new(Arc::new(SampleData::new(frames, 48_000))))
}

#[test]
fn handles_move_within_their_bounds_and_trim_silence_finds_the_sound() {
    let wave = wave();
    let mut q = QuickDef::new("/a.wav");
    q.mode = QuickMode::Slice;
    q.slices = vec![8_000];
    move_handle(&mut q, &wave, Handle::End, 25_000);
    move_handle(&mut q, &wave, Handle::Start, 29_000);
    assert_eq!((q.start, q.end), (25_000 - 16, 25_000));
    move_handle(&mut q, &wave, Handle::Start, 1_000);
    move_handle(&mut q, &wave, Handle::End, u32::MAX);
    assert_eq!((q.start, q.end), (1_000, 0), "the end of the file is 0");
    move_handle(&mut q, &wave, Handle::Slice(0), 0);
    assert_eq!(q.slices, [1_000]);
    q.mode = QuickMode::Classic;
    q.looped = true;
    move_handle(&mut q, &wave, Handle::LoopStart, 12_000);
    move_handle(&mut q, &wave, Handle::LoopEnd, 2_000);
    assert_eq!((q.loop_start, q.loop_end), (12_000, 12_016));
    assert_eq!(handles(&q, &wave).len(), 4);
    trim_silence(&mut q, &wave);
    assert_eq!((q.start, q.end), (5_000, 20_000));
}
