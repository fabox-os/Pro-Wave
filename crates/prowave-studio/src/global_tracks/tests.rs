use super::*;
use crate::ViewState;

#[test]
fn hiding_the_global_tracks_remembers_which_were_shown() {
    let mut s = ViewState::new();
    assert!(!any(&s));
    toggle(&mut s);
    assert_eq!(shown(&s), FIRST);
    s.tracks.show_tempo = false;
    toggle(&mut s);
    assert!(!any(&s));
    toggle(&mut s);
    assert_eq!(shown(&s), [true, true, false, true, true, false]);
    assert!(any(&s));
}
