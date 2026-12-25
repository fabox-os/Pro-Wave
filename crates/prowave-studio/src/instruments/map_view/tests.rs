use super::*;
use crate::instruments::mapping::ZoneDef;

#[test]
fn dragging_moves_a_zone_or_one_of_its_limits() {
    let mut z = ZoneDef::new("/a.wav");
    (z.key_low, z.key_high, z.root_key) = (60, 71, 64);
    (z.vel_low, z.vel_high) = (10, 100);
    let start = z.clone();
    let drag = |part| Drag {
        zone: 0,
        part,
        from: (65, 50),
        was: [60, 71, 10, 100, 64],
    };
    apply(&mut z, &drag(Part::Middle), (77, 60));
    assert_eq!(
        (z.key_low, z.key_high, z.root_key, z.vel_low, z.vel_high),
        (72, 83, 76, 20, 110)
    );
    // It stops at the edges, keeping its size.
    apply(&mut z, &drag(Part::Middle), (500, -500));
    assert_eq!(
        (z.key_low, z.key_high, z.vel_low, z.vel_high),
        (116, 127, 0, 90)
    );
    let mut z = start.clone();
    apply(&mut z, &drag(Part::LowKey), (100, 50));
    assert_eq!(z.key_low, 71, "no further than the high key");
    apply(&mut z, &drag(Part::HighKey), (70, 50));
    assert_eq!(z.key_high, 76);
    let mut z = start;
    apply(&mut z, &drag(Part::HighVelocity), (65, 80));
    apply(&mut z, &drag(Part::LowVelocity), (65, 0));
    assert_eq!((z.vel_low, z.vel_high), (0, 127));
    let r = [0.0, 0.0, 60.0, 40.0];
    assert_eq!(part_of(r, (1.0, 20.0)), Part::LowKey);
    assert_eq!(part_of(r, (59.0, 20.0)), Part::HighKey);
    assert_eq!(part_of(r, (30.0, 1.0)), Part::HighVelocity);
    assert_eq!(part_of(r, (30.0, 39.0)), Part::LowVelocity);
    assert_eq!(part_of(r, (30.0, 20.0)), Part::Middle);
}
