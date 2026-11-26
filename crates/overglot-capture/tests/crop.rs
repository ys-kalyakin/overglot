use overglot_capture::crop::crop_region;
use overglot_core::{CaptureError, Frame, Region};

fn frame(width: u32, height: u32) -> Frame {
    let mut bytes = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            bytes.extend_from_slice(&[
                (x % 256) as u8,
                (y % 256) as u8,
                ((x + y) % 256) as u8,
                255,
            ]);
        }
    }
    Frame::new(1, 1, width, height, bytes).unwrap()
}

#[test]
fn crops_the_region_and_preserves_pixel_order() {
    let source = frame(100, 100);
    let region = Region::new(0.1, 0.2, 0.5, 0.4).unwrap();
    let cropped = crop_region(&source, region).unwrap();
    assert_eq!(cropped.width(), 50);
    assert_eq!(cropped.height(), 40);
    assert_eq!(cropped.generation(), 1);
    let first = cropped.rgba();
    assert_eq!(&first[0..4], &[10, 20, 30, 255]);
    let second_row = 50 * 4;
    assert_eq!(&first[second_row..second_row + 4], &[10, 21, 31, 255]);
}

#[test]
fn full_region_still_produces_a_frame() {
    let source = frame(10, 10);
    let cropped = crop_region(&source, Region::new(0.0, 0.0, 1.0, 1.0).unwrap()).unwrap();
    assert_eq!(cropped.width(), 10);
    assert_eq!(cropped.height(), 10);
    assert_eq!(cropped.rgba(), source.rgba());
}

#[test]
fn tiny_region_is_rejected() {
    let source = frame(100, 100);
    let error = crop_region(&source, Region::new(0.0, 0.0, 0.001, 0.001).unwrap()).unwrap_err();
    assert!(matches!(error, CaptureError::InvalidRegion(_)), "{error:?}");
}
