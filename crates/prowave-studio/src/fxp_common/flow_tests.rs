
use super::*;

fn text(kind: FxKind, param: usize, v: f32) -> Option<String> {
    value_text(kind, &kind.params()[param], v)
}

#[test]
fn values_have_the_right_words() {
    assert_eq!(text(FxKind::Amp, 0, 3.0).as_deref(), Some("Plexi Lead"));
    assert_eq!(text(FxKind::DelayDesigner, 3, 12.0).as_deref(), Some("12"));
    assert_eq!(text(FxKind::Compressor, 8, 0.0).as_deref(), Some("Off"));
    assert_eq!(text(FxKind::Compressor, 8, 4.0).as_deref(), Some("Bus 4"));
    assert_eq!(text(FxKind::Compressor, 0, -12.0), None);
    assert_eq!(text(FxKind::Reverb, 0, 1.0), None);
}
