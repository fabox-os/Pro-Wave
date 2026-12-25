
use super::*;

#[test]
fn the_preview_fits_inside_its_square() {
    let pic = Canvas {
        width: 1000,
        height: 250,
        luma: vec![0.5; 250_000],
    };
    let (size, grey) = preview_grey(&pic, 200);
    assert_eq!(size, [200, 50]);
    assert!(grey.iter().all(|g| *g == 128));
}
