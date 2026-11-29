//! The tests of `raster.rs`. They are a file of their own because the
//! shell's tests compile `raster.rs` too, by path, for the settings
//! window's sheet: tests inside it would run once in each crate.

use egui::{Color32, Pos2, Rect, Vec2};

use crate::raster::render;

#[test]
fn a_filled_rect_on_the_pixel_grid_covers_exactly_its_pixels() {
    let ground = Color32::WHITE;
    let ink = Color32::BLACK;
    let picture = render(1.0, Vec2::new(8.0, 8.0), false, ground, |ui| {
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(2.0, 3.0), Pos2::new(5.0, 6.0)),
            0.0,
            ink,
        );
    });
    assert_eq!((picture.width, picture.height), (8, 8));
    for y in 0..8 {
        for x in 0..8 {
            let expected = if (2..5).contains(&x) && (3..6).contains(&y) {
                1.0
            } else {
                0.0
            };
            let got = picture.coverage(x, y, ground, ink);
            assert!((got - expected).abs() < 0.02, "({x}, {y}): {got}");
        }
    }
}

#[test]
fn two_pixels_per_point_doubles_the_picture() {
    let picture = render(2.0, Vec2::new(8.0, 4.0), false, Color32::WHITE, |ui| {
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(1.0, 1.0), Pos2::new(2.0, 2.0)),
            0.0,
            Color32::BLACK,
        );
    });
    assert_eq!((picture.width, picture.height), (16, 8));
    assert_eq!(picture.pixel(2, 2), [0, 0, 0]);
    assert_eq!(picture.pixel(3, 3), [0, 0, 0]);
    assert_eq!(picture.pixel(4, 4), [255, 255, 255]);
}

#[test]
fn text_is_painted_from_the_font_atlas() {
    let ground = Color32::WHITE;
    let ink = Color32::BLACK;
    let picture = render(1.0, Vec2::new(40.0, 24.0), false, ground, |ui| {
        ui.painter().text(
            Pos2::new(20.0, 12.0),
            egui::Align2::CENTER_CENTER,
            "H",
            egui::FontId::proportional(16.0),
            ink,
        );
    });
    let inked: f32 = (0..picture.height)
        .flat_map(|y| (0..picture.width).map(move |x| (x, y)))
        .map(|(x, y)| picture.coverage(x, y, ground, ink))
        .sum();
    // An "H" at 16 points is two stems and a bar: some dozens of
    // pixels, nowhere near the whole picture.
    assert!((20.0..200.0).contains(&inked), "{inked}");
}

#[test]
fn a_magnified_picture_repeats_each_pixel() {
    let picture = render(1.0, Vec2::new(8.0, 8.0), false, Color32::WHITE, |ui| {
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(2.0, 3.0), Pos2::new(4.0, 5.0)),
            0.0,
            Color32::BLACK,
        );
    });
    let big = picture.magnified(3);
    assert_eq!((big.width, big.height), (24, 24));
    // Each black pixel is nine, and their neighbours stay white.
    assert_eq!(big.pixel(6, 9), [0, 0, 0]);
    assert_eq!(big.pixel(11, 14), [0, 0, 0]);
    assert_eq!(big.pixel(12, 9), [255, 255, 255]);
    assert_eq!(big.pixel(6, 8), [255, 255, 255]);
    let cut = big.crop(6, 9, 6, 6);
    assert_eq!((cut.width, cut.height), (6, 6));
    assert_eq!(cut.pixel(5, 5), [0, 0, 0]);
}
