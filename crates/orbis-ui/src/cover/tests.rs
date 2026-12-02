use super::cache::crop_to_aspect;
use super::*;
use std::collections::HashSet;

#[test]
fn crop_matches_box_aspect_and_keeps_the_centre() {
    let mut src = image::RgbaImage::new(400, 200);
    src.put_pixel(200, 100, image::Rgba([1, 2, 3, 255]));
    let sq = crop_to_aspect(&src, 1.0, false);
    assert_eq!(sq.dimensions(), (200, 200));
    assert_eq!(sq.get_pixel(100, 100).0, [3, 2, 1, 255], "centre kept, swapped to BGRA");
    assert_eq!(crop_to_aspect(&src, 4.0, false).dimensions(), (400, 100));
    let mut tall = image::RgbaImage::new(100, 300);
    tall.put_pixel(50, 62, image::Rgba([9, 0, 0, 255]));
    let wide = crop_to_aspect(&tall, 2.0, false);
    assert_eq!(wide.dimensions(), (100, 50));
    assert_eq!(wide.get_pixel(50, 0).0, [0, 0, 9, 255], "vertical cut starts at a quarter of the 250px slack");
    assert_eq!(crop_to_aspect(&image::RgbaImage::new(1, 1), 3.0, false).dimensions(), (1, 1));
    let mid = crop_to_aspect(&tall, 2.0, true);
    assert_eq!(mid.get_pixel(50, 0).0, [0, 0, 0, 0], "a pattern is cut evenly: 125px off the top, not 62");
    assert_eq!(crop_to_aspect(&tall, 2.0, true).dimensions(), (100, 50));
}

#[test]
fn fallback_cover_palette_is_deterministic_and_varied() {
    assert_eq!(cover_palette("local-fire"), cover_palette("local-fire"));
    let unique: HashSet<(u32, u32)> = (0..32)
        .map(|i| {
            let (c1, c2, _) = cover_palette(&format!("track-{i}"));
            (c1, c2)
        })
        .collect();
    assert!(unique.len() >= 8);
}
