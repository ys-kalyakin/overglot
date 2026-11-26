use overglot_core::{OutputInfo, OverlayError, OverlayPlacement, OverlayStyle, PixelRect};
use overglot_overlay::placement::{anchor, anchored_rect, place};

fn output() -> OutputInfo {
    OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap()
}

fn style(placement: OverlayPlacement, gap: i32) -> OverlayStyle {
    OverlayStyle {
        placement,
        gap_px: gap,
        ..OverlayStyle::default()
    }
}

#[test]
fn preferred_below_fits() {
    let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
    let placed = place(
        &output(),
        avoid,
        900,
        80,
        &style(OverlayPlacement::Below, 24),
    )
    .unwrap();
    assert_eq!(placed, PixelRect::new(50, 924, 900, 80).unwrap());
    assert!(!placed.intersects(&avoid));
}

#[test]
fn below_without_room_falls_back_above() {
    let avoid = PixelRect::new(100, 1000, 800, 60).unwrap();
    let placed = place(
        &output(),
        avoid,
        900,
        80,
        &style(OverlayPlacement::Below, 24),
    )
    .unwrap();
    assert_eq!(placed.y(), 896);
    assert!(!placed.intersects(&avoid));
}

#[test]
fn growing_below_keeps_the_top_edge_fixed() {
    let avoid = PixelRect::new(100, 400, 800, 100).unwrap();
    let style = style(OverlayPlacement::Below, 24);
    let anchor = anchor(&output(), avoid, 900, 160, &style).unwrap();

    let one = anchored_rect(&output(), avoid, anchor, 900, 80).unwrap();
    let two = anchored_rect(&output(), avoid, anchor, 900, 160).unwrap();

    assert_eq!(one.y(), 524);
    assert_eq!(two.y(), 524);
    assert_eq!(one.bottom(), 604);
    assert_eq!(two.bottom(), 684);
    assert_eq!(one.x(), two.x());
}

#[test]
fn growing_above_keeps_the_bottom_edge_fixed() {
    let avoid = PixelRect::new(100, 600, 800, 100).unwrap();
    let style = style(OverlayPlacement::Above, 24);
    let anchor = anchor(&output(), avoid, 900, 160, &style).unwrap();

    let one = anchored_rect(&output(), avoid, anchor, 900, 80).unwrap();
    let two = anchored_rect(&output(), avoid, anchor, 900, 160).unwrap();

    assert_eq!(one.bottom(), 576);
    assert_eq!(two.bottom(), 576);
    assert_eq!(one.y(), 496);
    assert_eq!(two.y(), 416);
    assert_eq!(one.x(), two.x());
}

#[test]
fn maximum_height_chooses_the_side_for_smaller_panels() {
    let avoid = PixelRect::new(100, 900, 800, 100).unwrap();
    let style = style(OverlayPlacement::Below, 24);
    let anchor = anchor(&output(), avoid, 900, 160, &style).unwrap();
    let small = anchored_rect(&output(), avoid, anchor, 900, 80).unwrap();

    // The small panel would fit below, but the full panel does not, so the
    // chosen side must stay above while the history grows.
    assert!(small.bottom() < avoid.y());
    assert!(!small.intersects(&avoid));
    assert_eq!(anchor.side, OverlayPlacement::Above);
}

#[test]
fn preferred_above_fits_and_falls_back_below_at_the_top() {
    let avoid = PixelRect::new(100, 500, 800, 100).unwrap();
    let above = place(
        &output(),
        avoid,
        900,
        80,
        &style(OverlayPlacement::Above, 24),
    )
    .unwrap();
    assert_eq!(above.y(), 396);

    let top_avoid = PixelRect::new(100, 20, 800, 100).unwrap();
    let below = place(
        &output(),
        top_avoid,
        900,
        80,
        &style(OverlayPlacement::Above, 24),
    )
    .unwrap();
    assert_eq!(below.y(), 144);
}

#[test]
fn horizontal_position_is_clamped_to_the_output() {
    let avoid = PixelRect::new(1400, 800, 400, 100).unwrap();
    let placed = place(
        &output(),
        avoid,
        900,
        80,
        &style(OverlayPlacement::Below, 24),
    )
    .unwrap();
    assert_eq!(placed.x(), 1020);
    assert_eq!(placed.right(), 1920);
}

#[test]
fn impossible_placement_is_an_error() {
    let small = OutputInfo::new("HDMI-A-1", 800, 200, 1.0).unwrap();
    let avoid = PixelRect::new(0, 50, 800, 100).unwrap();
    let error = place(&small, avoid, 100, 80, &style(OverlayPlacement::Below, 24)).unwrap_err();
    assert!(matches!(error, OverlayError::Placement(_)), "{error:?}");
}

#[test]
fn overlay_wider_than_the_output_is_rejected() {
    let small = OutputInfo::new("HDMI-A-1", 800, 600, 1.0).unwrap();
    let avoid = PixelRect::new(0, 100, 800, 100).unwrap();
    let error = place(&small, avoid, 900, 80, &style(OverlayPlacement::Below, 24)).unwrap_err();
    assert!(matches!(error, OverlayError::Placement(_)), "{error:?}");
}

#[test]
fn zero_gap_still_does_not_overlap() {
    let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
    let placed = place(
        &output(),
        avoid,
        900,
        80,
        &style(OverlayPlacement::Below, 0),
    )
    .unwrap();
    assert_eq!(placed.y(), 900);
    assert!(!placed.intersects(&avoid));
}

#[test]
fn region_outside_the_output_is_rejected() {
    let avoid = PixelRect::new(1900, 1000, 200, 200).unwrap();
    let error = place(
        &output(),
        avoid,
        900,
        80,
        &style(OverlayPlacement::Below, 24),
    )
    .unwrap_err();
    assert!(matches!(error, OverlayError::InvalidRegion), "{error:?}");
}
