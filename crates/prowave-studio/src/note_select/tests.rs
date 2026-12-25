
use super::*;

fn note(start: f32, pitch: u8, chan: u8) -> Note {
    Note {
        start,
        len: 0.5,
        pitch,
        vel: 90,
        chan,
        ..Note::default()
    }
}

fn notes() -> Vec<Note> {
    vec![
        note(0.0, 60, 0),
        note(0.0, 64, 1),
        note(1.5, 60, 0),
        note(2.0, 67, 0),
    ]
}

fn selected(command: NoteCommand, from: &[usize]) -> Vec<usize> {
    let (mut n, mut sel, mut clip) = (notes(), from.to_vec(), Vec::new());
    assert!(!run(
        command,
        Target {
            notes: &mut n,
            selected: &mut sel,
            clipboard: &mut clip,
            paste_at: 0.0,
            color: NoteColor::Velocity,
        }
    ));
    sel
}

#[test]
fn each_command_selects_what_logic_does() {
    use NoteCommand::*;
    assert_eq!(selected(SelectAll, &[]), [0, 1, 2, 3]);
    assert_eq!(selected(DeselectAll, &[1]), [0usize; 0]);
    assert_eq!(selected(Invert, &[0, 2]), [1, 3]);
    assert_eq!(selected(Following, &[2]), [2, 3]);
    assert_eq!(selected(FollowingSamePitch, &[0]), [0, 2]);
    assert_eq!(selected(EqualPitches, &[2]), [0, 2]);
    assert_eq!(selected(EqualPositions, &[1]), [0, 1]);
    assert_eq!(selected(EqualSubpositions, &[2]), [2]);
    assert_eq!(selected(EqualSubpositions, &[3]), [0, 1, 3]);
    assert_eq!(selected(EqualChannels, &[1]), [1]);
    assert_eq!(selected(EqualColors, &[1]), [0, 1, 2, 3]);
    assert_eq!(selected(Highest, &[]), [1, 2, 3]);
    assert_eq!(selected(Lowest, &[]), [0, 2, 3]);
}

#[test]
fn cut_and_paste_move_notes_to_the_playhead() {
    let (mut n, mut sel, mut clip) = (notes(), vec![2, 3], Vec::new());
    let go = |c, n: &mut Vec<Note>, sel: &mut Vec<usize>, clip: &mut Vec<Note>| {
        run(
            c,
            Target {
                notes: n,
                selected: sel,
                clipboard: clip,
                paste_at: 4.0,
                color: NoteColor::Velocity,
            },
        )
    };
    assert!(go(NoteCommand::Cut, &mut n, &mut sel, &mut clip));
    assert_eq!(n.len(), 2);
    assert_eq!(clip.iter().map(|x| x.start).collect::<Vec<_>>(), [0.0, 0.5]);
    assert!(go(NoteCommand::Paste, &mut n, &mut sel, &mut clip));
    assert_eq!(sel, [2, 3]);
    assert_eq!((n[2].start, n[2].pitch, n[3].start), (4.0, 60, 4.5));
}
