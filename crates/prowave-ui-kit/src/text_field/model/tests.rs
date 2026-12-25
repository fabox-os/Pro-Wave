use super::*;

fn model(text: &str) -> TextModel {
    let mut m = TextModel::default();
    m.set(text);
    m
}

fn typed(m: &mut TextModel, text: &str) {
    for c in text.chars() {
        m.replace(None, &c.to_string());
    }
}

#[test]
fn the_caret_steps_over_whole_graphemes() {
    // A flag (two code points), e with a combining accent, a family.
    let text = "a🇫🇷e\u{301}👨‍👩‍👧";
    let m = model(text);
    let mut at = 0;
    let mut stops = vec![0];
    while at < text.len() {
        at = m.next_grapheme(at);
        stops.push(at);
    }
    assert_eq!(stops.len(), 5, "{stops:?}");
    let mut back = vec![text.len()];
    while at > 0 {
        at = m.prev_grapheme(at);
        back.push(at);
    }
    back.reverse();
    assert_eq!(back, stops);
}

#[test]
fn words_skip_blanks_and_lines_stop_at_breaks() {
    let mut m = TextModel::default();
    m.set_multiline(true);
    m.set("one  two, three\nfour");
    assert_eq!(m.next_word(0), 3);
    assert_eq!(m.next_word(3), 8, "to the end of the next word");
    assert_eq!(m.next_word(8), 9, "the comma is a word");
    assert_eq!(m.prev_word(8), 5);
    assert_eq!(m.prev_word(5), 0);
    assert_eq!(m.prev_word(0), 0);
    assert_eq!(m.next_word(20), 20);
    assert_eq!((m.line_start(18), m.line_end(18)), (16, 20));
    assert_eq!((m.line_start(3), m.line_end(3)), (0, 15));
    assert_eq!(m.word_at(6), 5..8);
    assert_eq!(m.word_at(4), 3..5, "the blanks between");
    assert_eq!(m.line_at(17), 16..20);
    assert_eq!(model("").word_at(0), 0..0);
}

#[test]
fn a_single_line_takes_no_breaks_or_control_characters() {
    let mut m = model("");
    m.replace(None, "a\r\nb\tc\u{7}d\ne");
    assert_eq!(m.text(), "a b cd e");
    let mut lines = TextModel::default();
    lines.set_multiline(true);
    lines.replace(None, "a\r\nb\rc\td\u{1b}");
    assert_eq!(lines.text(), "a\nb\nc\td");
}

#[test]
fn the_limit_counts_characters_and_cuts_what_does_not_fit() {
    let mut m = TextModel::default();
    m.set_limit(4);
    m.set("éééééé");
    assert_eq!(m.text(), "éééé");
    assert!(!m.replace(None, "x"));
    m.select(0, 4);
    assert!(m.replace(None, "abcdef"));
    assert_eq!(m.text(), "abéé");
}

#[test]
fn typing_is_one_undo_step_per_word_and_a_paste_one_of_its_own() {
    let mut m = model("");
    typed(&mut m, "kick drum");
    m.replace(None, " loop");
    assert_eq!(m.text(), "kick drum loop");
    assert!(m.undo());
    assert_eq!(m.text(), "kick drum");
    assert!(m.undo());
    assert_eq!(m.text(), "kick");
    assert!(m.undo());
    assert_eq!(m.text(), "");
    assert!(!m.undo());
    assert!(m.redo() && m.redo());
    assert_eq!(m.text(), "kick drum");
    // A new edit drops what was undone.
    typed(&mut m, "s");
    assert!(!m.redo());
}

#[test]
fn a_moved_caret_and_a_change_of_kind_start_a_new_step() {
    let mut m = model("");
    typed(&mut m, "abc");
    m.move_to(1, false);
    typed(&mut m, "x");
    assert_eq!(m.text(), "axbc");
    m.undo();
    assert_eq!((m.text(), m.head()), ("abc", 1));
    m.move_to(3, false);
    let to = m.prev_grapheme(m.head());
    assert!(m.delete_to(to));
    let to = m.prev_grapheme(m.head());
    assert!(m.delete_to(to));
    assert_eq!(m.text(), "a");
    m.undo();
    assert_eq!(m.text(), "abc", "both deletions at once");
    // Setting the text forgets the history.
    m.set("new");
    assert!(!m.undo() && !m.redo());
}

#[test]
fn delete_takes_the_selection_before_anything_else() {
    let mut m = model("hello world");
    m.select(8, 2);
    assert!(m.reversed());
    assert_eq!(m.selected_text(), "llo wo");
    assert!(m.delete_to(0));
    assert_eq!((m.text(), m.head()), ("herld", 2));
    m.move_to(0, false);
    assert!(!m.delete_to(0));
}

#[test]
fn utf16_offsets_are_clamped_and_never_split_a_character() {
    let m = model("a🙂é");
    assert_eq!(m.to_utf16(&(0..m.text().len())), 0..4);
    assert_eq!(m.utf16_bytes(&(1..3)), 1..5);
    assert_eq!(m.utf16_bytes(&(2..2)), 5..5, "inside the pair");
    assert_eq!(m.utf16_bytes(&(3..99)), 5..7);
    let backwards = Range { start: 3, end: 1 };
    assert_eq!(m.utf16_bytes(&backwards), 5..5);
}

#[test]
fn a_composition_is_marked_replaced_and_undone_as_one() {
    let mut m = model("A🙂Z");
    m.select(1, 5);
    m.compose(None, "é🙂", Some(1..3));
    assert_eq!(m.text(), "Aé🙂Z");
    assert_eq!(m.marked(), Some(1..7));
    assert_eq!(m.selection(), 3..7);
    m.compose(None, "漢", Some(1..1));
    assert_eq!(m.text(), "A漢Z");
    assert_eq!((m.marked(), m.selection()), (Some(1..4), 4..4));
    // The commit replaces what is marked.
    assert!(m.replace(None, "漢字"));
    assert_eq!((m.text(), m.marked()), ("A漢字Z", None));
    m.undo();
    assert_eq!(m.text(), "A🙂Z", "the whole composition");
}

#[test]
fn an_emptied_composition_leaves_nothing() {
    let mut m = model("AZ");
    m.move_to(1, false);
    m.compose(None, "ni", None);
    m.compose(None, "", None);
    assert_eq!((m.text(), m.marked(), m.head()), ("AZ", None, 1));
    assert!(!m.unmark());
}

#[test]
fn the_limit_applies_when_a_composition_ends() {
    let mut m = TextModel::default();
    m.set_limit(3);
    m.set("ab");
    m.compose(None, "nihao", None);
    assert_eq!(m.text(), "abnihao");
    assert!(m.unmark());
    assert_eq!(m.text(), "abn");
    assert_eq!(m.head(), 3);
}
