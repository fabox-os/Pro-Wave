use super::note_name as key_name;

#[test]
fn key_names_follow_logic() {
    assert_eq!(key_name(36), "C1");
    assert_eq!(key_name(51), "D#2");
    assert_eq!(key_name(60), "C3");
}
