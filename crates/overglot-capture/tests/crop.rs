use overglot_capture::crop::crop_region;
use overglot_core::{CaptureError, Cutout, Frame, Region};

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

fn pixel(frame: &Frame, x: u32, y: u32) -> &[u8] {
    let start = ((y * frame.width() + x) * 4) as usize;
    &frame.rgba()[start..start + 4]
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
fn masks_a_single_cutout_without_changing_frame_size() {
    let source = frame(100, 100);
    let region = Region::new(0.1, 0.2, 0.5, 0.4)
        .unwrap()
        .with_cutouts(vec![Cutout::new(0.1, 0.2, 0.1, 0.1).unwrap()])
        .unwrap();
    let cropped = crop_region(&source, region).unwrap();
    assert_eq!(cropped.width(), 50);
    assert_eq!(cropped.height(), 40);
    assert_eq!(pixel(&cropped, 0, 0), &[0, 0, 0, 0]);
    assert_eq!(pixel(&cropped, 9, 9), &[0, 0, 0, 0]);
    assert_eq!(pixel(&cropped, 10, 0), &[20, 20, 40, 255]);
    assert_eq!(pixel(&cropped, 0, 10), &[10, 30, 40, 255]);
}

#[test]
fn masks_multiple_cutouts_independently() {
    let source = frame(100, 100);
    let region = Region::new(0.1, 0.2, 0.5, 0.4)
        .unwrap()
        .with_cutouts(vec![
            Cutout::new(0.1, 0.2, 0.1, 0.1).unwrap(),
            Cutout::new(0.5, 0.5, 0.1, 0.1).unwrap(),
        ])
        .unwrap();
    let cropped = crop_region(&source, region).unwrap();
    assert_eq!(pixel(&cropped, 0, 0), &[0, 0, 0, 0]);
    assert_eq!(pixel(&cropped, 45, 35), &[0, 0, 0, 0]);
    assert_eq!(pixel(&cropped, 10, 10), &[20, 30, 50, 255]);
}

#[test]
fn tiny_region_is_rejected() {
    let source = frame(100, 100);
    let error = crop_region(&source, Region::new(0.0, 0.0, 0.001, 0.001).unwrap()).unwrap_err();
    assert!(matches!(error, CaptureError::InvalidRegion(_)), "{error:?}");
}
