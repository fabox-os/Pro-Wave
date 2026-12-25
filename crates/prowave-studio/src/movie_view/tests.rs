
use super::*;

#[test]
fn timecode_counts_frames() {
    assert_eq!(timecode(0.0, 25.0), "00:00:00:00");
    assert_eq!(timecode(3661.2, 25.0), "01:01:01:05");
    assert_eq!(timecode(-1.0, 30.0), "-00:00:01:00");
}
