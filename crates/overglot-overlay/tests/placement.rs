use overglot_core::{
    ManualPosition, OutputInfo, OverlayError, OverlayPlacement, OverlayPosition, PixelRect,
};
use overglot_overlay::placement::{maximum_rect, place};

fn output() -> OutputInfo {
    OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap()
}

fn adjacent(placement: OverlayPlacement, gap: i32) -> OverlayPosition {
    OverlayPosition {
        placement,
        gap_px: gap,
        manual: None,
    }
}

fn manual(x: i32, y: i32) -> OverlayPosition {
    OverlayPosition {
        placement: OverlayPlacement::Manual,
        gap_px: 24,
        manual: Some(ManualPosition { x, y }),
    }
}

#[test]
fn below_and_above_stay_out_of_the_region() {
    let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
    let below = place(
        &output(),
        avoid,
        900,
        80,
        &adjacent(OverlayPlacement::Below, 24),
    )
    .unwrap();
    assert_eq!(below, PixelRect::new(50, 924, 900, 80).unwrap());
    assert!(!below.intersects(&avoid));

    let above = place(
        &output(),
        avoid,
        900,
        80,
        &adjacent(OverlayPlacement::Above, 24),
    )
    .unwrap();
    assert_eq!(above.y(), 696);
    assert!(!above.intersects(&avoid));
}

#[test]
fn overlay_centers_on_the_region_and_allows_intersection() {
    let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
    let position = OverlayPosition {
        placement: OverlayPlacement::Overlay,
        gap_px: 24,
        manual: None,
    };
    let placed = place(&output(), avoid, 900, 80, &position).unwrap();
    assert_eq!(placed, PixelRect::new(50, 810, 900, 80).unwrap());
    assert!(placed.intersects(&avoid));
}

#[test]
fn manual_position_is_used_and_clamped() {
    let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
    let placed = place(&output(), avoid, 900, 80, &manual(300, 400)).unwrap();
    assert_eq!(placed, PixelRect::new(300, 400, 900, 80).unwrap());

    let clamped = place(&output(), avoid, 900, 160, &manual(5000, 5000)).unwrap();
    assert_eq!(clamped, PixelRect::new(1020, 920, 900, 160).unwrap());
}

#[test]
fn maximum_rect_reports_the_footprint_for_capture_gating() {
    let avoid = PixelRect::new(100, 400, 800, 100).unwrap();
    let position = OverlayPosition {
        placement: OverlayPlacement::Overlay,
        gap_px: 24,
        manual: None,
    };
    let maximum = maximum_rect(&output(), avoid, 900, 160, &position).unwrap();
    assert_eq!(maximum, PixelRect::new(50, 370, 900, 160).unwrap());
    assert!(maximum.intersects(&avoid));
}

#[test]
fn impossible_adjacent_placement_is_an_error() {
    let small = OutputInfo::new("HDMI-A-1", 800, 200, 1.0).unwrap();
    let avoid = PixelRect::new(0, 50, 800, 100).unwrap();
    let error = place(
        &small,
        avoid,
        100,
        80,
        &adjacent(OverlayPlacement::Below, 24),
    )
    .unwrap_err();
    assert!(matches!(error, OverlayError::Placement(_)), "{error:?}");
}
