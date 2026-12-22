use super::*;

fn mapping() -> Mapping {
    let mut m = Mapping::default();
    m.groups.push(Group::new("B"));
    let files: Vec<PathBuf> = ["a_C2.wav", "a_C3.wav"].map(PathBuf::from).into();
    m.add_files(&files, 0);
    m
}

/// Runs `change` with the first zone picked and returns what is picked after it.
fn run(m: &mut Mapping, change: impl FnOnce(&mut Edit)) -> (usize, Option<usize>) {
    let (mut group, mut zone, mut clip, mut error) = (0, Some(0), None, None);
    change(&mut Edit {
        mapping: m,
        group: &mut group,
        zone: &mut zone,
        clip: &mut clip,
        error: &mut error,
    });
    (group, zone)
}

#[test]
fn zones_and_groups_are_picked_copied_and_removed() {
    let mut m = mapping();
    assert_eq!(run(&mut m, |e| e.select_zone(true)), (0, Some(1)));
    assert_eq!(run(&mut m, |e| e.select_zone(false)), (0, Some(1)));
    assert_eq!(run(&mut m, |e| e.select_group(true)), (1, None));
    run(&mut m, |e| e.duplicate_zone());
    assert_eq!((m.zones.len(), m.zones[2].seq_length), (3, 2));
    run(&mut m, |e| e.delete_zone());
    assert_eq!(m.zones.len(), 2);
    run(&mut m, |e| e.duplicate_group());
    assert_eq!((m.groups.len(), m.zones.len()), (3, 4));
    assert_eq!(m.zones[2].group, 2);
    run(&mut m, |e| e.delete_group());
    assert_eq!((m.groups.len(), m.zones.len()), (2, 2), "its zones go");
    assert_eq!(run(&mut m, |e| e.move_to_group(false)), (0, Some(0)));
    assert_eq!(run(&mut m, |e| e.move_to_new_group()), (2, Some(0)));
    assert_eq!(m.zones[0].group, 2);
}

#[test]
fn keys_velocities_and_settings_change_within_the_keyboard() {
    let mut m = mapping();
    let keys = |m: &Mapping| {
        let z = &m.zones[0];
        (z.key_low, z.root_key, z.key_high)
    };
    assert_eq!(keys(&m), (0, 48, 54));
    run(&mut m, |e| e.transpose(12));
    assert_eq!(keys(&m), (12, 60, 66));
    run(&mut m, |e| e.transpose(-127));
    assert_eq!(keys(&m), (0, 48, 54), "stops at the lowest key");
    run(&mut m, |e| e.move_root(1));
    run(&mut m, |e| e.widen(1));
    assert_eq!(keys(&m), (0, 49, 55));
    run(&mut m, |e| e.range_to_root());
    run(&mut m, |e| e.widen(-1));
    assert_eq!(keys(&m), (49, 49, 49), "a single key does not vanish");
    run(&mut m, |e| e.split_layers());
    assert_eq!((m.zones.len(), m.zones[0].vel_high), (3, 63));
    run(&mut m, |e| e.all_velocities());
    assert_eq!(m.zones[0].vel_high, 127);
    m.zones[0].release = 2.0;
    m.zones[0].reverse = true;
    let mut clip = None;
    let (mut group, mut zone, mut error) = (0, Some(0), None);
    let mut e = Edit {
        mapping: &mut m,
        group: &mut group,
        zone: &mut zone,
        clip: &mut clip,
        error: &mut error,
    };
    e.copy_settings();
    *e.zone = Some(1);
    e.paste_settings();
    assert!(e.mapping.zones[1].reverse && e.mapping.zones[1].release == 2.0);
    e.reset();
    assert!(!e.mapping.zones[1].reverse);
    e.map_chromatically();
    assert_eq!(e.mapping.zones[1].root_key, 37);
    e.map_by_names();
    assert_eq!(e.mapping.zones[0].root_key, 48);
    e.detect_root();
    assert!(e.error.is_some(), "the file is not there");
}
