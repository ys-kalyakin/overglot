use overglot_core::{OutputInfo, OverlayError, OverlayPlacement, OverlayPosition, PixelRect};

/// The side and region-facing edge chosen for a panel whose height may grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelAnchor {
    pub side: OverlayPlacement,
    pub x: u32,
    /// Top edge for `below`, bottom edge for `above` and `manual`, and the
    /// vertical center for `overlay`.
    pub edge: i64,
}

/// Chooses the placement anchor from the panel's maximum height.
///
/// The anchor is fixed for the surface lifetime so growing the history cannot
/// move the panel to another edge.
pub fn anchor(
    output: &OutputInfo,
    avoid: PixelRect,
    overlay_width: u32,
    max_height: u32,
    position: &OverlayPosition,
) -> Result<PanelAnchor, OverlayError> {
    position.validate()?;
    if overlay_width == 0 || max_height == 0 {
        return Err(OverlayError::Placement(
            "overlay width and height must be positive".into(),
        ));
    }
    if avoid.right() > output.logical_width() || avoid.bottom() > output.logical_height() {
        return Err(OverlayError::InvalidRegion);
    }
    if overlay_width > output.logical_width() || max_height > output.logical_height() {
        return Err(OverlayError::Placement(
            "overlay is larger than the output".into(),
        ));
    }

    let output_width = i64::from(output.logical_width());
    let output_height = i64::from(output.logical_height());
    let width = i64::from(overlay_width);
    let height = i64::from(max_height);
    let centered_x = i64::from(avoid.x()) + i64::from(avoid.width()) / 2 - width / 2;
    let max_x = (output_width - width).max(0);
    let x = centered_x.clamp(0, max_x);

    match position.placement {
        OverlayPlacement::Below | OverlayPlacement::Above => {
            let gap = i64::from(position.gap_px);
            let order = match position.placement {
                OverlayPlacement::Below => [OverlayPlacement::Below, OverlayPlacement::Above],
                OverlayPlacement::Above => [OverlayPlacement::Above, OverlayPlacement::Below],
                _ => unreachable!(),
            };

            for side in order {
                let edge = match side {
                    OverlayPlacement::Below => i64::from(avoid.bottom()) + gap,
                    OverlayPlacement::Above => i64::from(avoid.y()) - gap,
                    _ => unreachable!(),
                };
                let y = match side {
                    OverlayPlacement::Below => edge,
                    OverlayPlacement::Above => edge - height,
                    _ => unreachable!(),
                };
                if y < 0 || y + height > output_height {
                    continue;
                }
                let rect = PixelRect::new(x as u32, y as u32, overlay_width, max_height)
                    .map_err(|error| OverlayError::Placement(error.to_string()))?;
                if !rect.intersects(&avoid) {
                    return Ok(PanelAnchor {
                        side,
                        x: x as u32,
                        edge,
                    });
                }
            }

            Err(OverlayError::Placement(
                "no non-overlapping position fits on the output".into(),
            ))
        }
        OverlayPlacement::Overlay => {
            let center = i64::from(avoid.y()) + i64::from(avoid.height()) / 2;
            let half = height / 2;
            let edge = center.clamp(half, (output_height - half).max(half));
            Ok(PanelAnchor {
                side: OverlayPlacement::Overlay,
                x: x as u32,
                edge,
            })
        }
        OverlayPlacement::Manual => {
            let manual = position.manual.ok_or(OverlayError::InvalidStyle {
                field: "manual_position",
            })?;
            let x = i64::from(manual.x).clamp(0, max_x);
            let y = i64::from(manual.y).clamp(0, (output_height - height).max(0));
            Ok(PanelAnchor {
                side: OverlayPlacement::Manual,
                x: x as u32,
                // The saved coordinate is the top-left of the maximum
                // footprint; the live panel grows upward from its bottom.
                edge: y + height,
            })
        }
    }
}

/// Positions an actual panel height against an anchor chosen from the maximum.
pub fn anchored_rect(
    output: &OutputInfo,
    avoid: PixelRect,
    anchor: PanelAnchor,
    overlay_width: u32,
    overlay_height: u32,
    position: &OverlayPosition,
) -> Result<PixelRect, OverlayError> {
    position.validate()?;
    if overlay_width == 0 || overlay_height == 0 {
        return Err(OverlayError::Placement(
            "overlay width and height must be positive".into(),
        ));
    }
    if avoid.right() > output.logical_width() || avoid.bottom() > output.logical_height() {
        return Err(OverlayError::InvalidRegion);
    }
    if overlay_width > output.logical_width() || overlay_height > output.logical_height() {
        return Err(OverlayError::Placement(
            "overlay is larger than the output".into(),
        ));
    }

    let output_height = i64::from(output.logical_height());
    let y = match anchor.side {
        OverlayPlacement::Below => anchor.edge,
        OverlayPlacement::Above | OverlayPlacement::Manual => {
            anchor.edge - i64::from(overlay_height)
        }
        OverlayPlacement::Overlay => anchor.edge - i64::from(overlay_height) / 2,
    };
    let y = if anchor.side.is_adjacent() {
        if y < 0 || y + i64::from(overlay_height) > output_height {
            return Err(OverlayError::Placement(
                "no non-overlapping position fits on the output".into(),
            ));
        }
        y
    } else {
        y.clamp(0, (output_height - i64::from(overlay_height)).max(0))
    };
    let rect = PixelRect::new(anchor.x, y as u32, overlay_width, overlay_height)
        .map_err(|error| OverlayError::Placement(error.to_string()))?;
    if anchor.side.is_adjacent() && rect.intersects(&avoid) {
        return Err(OverlayError::Placement(
            "no non-overlapping position fits on the output".into(),
        ));
    }
    Ok(rect)
}

/// The rectangle the maximum panel would occupy for this position.
pub fn maximum_rect(
    output: &OutputInfo,
    avoid: PixelRect,
    overlay_width: u32,
    max_height: u32,
    position: &OverlayPosition,
) -> Result<PixelRect, OverlayError> {
    let anchor = anchor(output, avoid, overlay_width, max_height, position)?;
    anchored_rect(output, avoid, anchor, overlay_width, max_height, position)
}

/// Places the fixed-size dialogue panel for the requested position.
pub fn place(
    output: &OutputInfo,
    avoid: PixelRect,
    overlay_width: u32,
    overlay_height: u32,
    position: &OverlayPosition,
) -> Result<PixelRect, OverlayError> {
    let anchor = anchor(output, avoid, overlay_width, overlay_height, position)?;
    anchored_rect(
        output,
        avoid,
        anchor,
        overlay_width,
        overlay_height,
        position,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use overglot_core::ManualPosition;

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

    #[test]
    fn preferred_below_fits() {
        let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
        let placed = place(
            &output(),
            avoid,
            900,
            80,
            &adjacent(OverlayPlacement::Below, 24),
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
            &adjacent(OverlayPlacement::Below, 24),
        )
        .unwrap();
        assert_eq!(placed.y(), 896);
        assert!(!placed.intersects(&avoid));
    }

    #[test]
    fn growing_below_keeps_the_top_edge_fixed() {
        let avoid = PixelRect::new(100, 400, 800, 100).unwrap();
        let position = adjacent(OverlayPlacement::Below, 24);
        let anchor = anchor(&output(), avoid, 900, 160, &position).unwrap();

        let one = anchored_rect(&output(), avoid, anchor, 900, 80, &position).unwrap();
        let two = anchored_rect(&output(), avoid, anchor, 900, 160, &position).unwrap();

        assert_eq!(one.y(), 524);
        assert_eq!(two.y(), 524);
        assert_eq!(one.bottom(), 604);
        assert_eq!(two.bottom(), 684);
        assert_eq!(one.x(), two.x());
    }

    #[test]
    fn growing_above_keeps_the_bottom_edge_fixed() {
        let avoid = PixelRect::new(100, 600, 800, 100).unwrap();
        let position = adjacent(OverlayPlacement::Above, 24);
        let anchor = anchor(&output(), avoid, 900, 160, &position).unwrap();

        let one = anchored_rect(&output(), avoid, anchor, 900, 80, &position).unwrap();
        let two = anchored_rect(&output(), avoid, anchor, 900, 160, &position).unwrap();

        assert_eq!(one.bottom(), 576);
        assert_eq!(two.bottom(), 576);
        assert_eq!(one.y(), 496);
        assert_eq!(two.y(), 416);
        assert_eq!(one.x(), two.x());
    }

    #[test]
    fn maximum_height_chooses_the_side_for_smaller_panels() {
        let avoid = PixelRect::new(100, 900, 800, 100).unwrap();
        let position = adjacent(OverlayPlacement::Below, 24);
        let anchor = anchor(&output(), avoid, 900, 160, &position).unwrap();
        let small = anchored_rect(&output(), avoid, anchor, 900, 80, &position).unwrap();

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
            &adjacent(OverlayPlacement::Above, 24),
        )
        .unwrap();
        assert_eq!(above.y(), 396);

        let top_avoid = PixelRect::new(100, 20, 800, 100).unwrap();
        let below = place(
            &output(),
            top_avoid,
            900,
            80,
            &adjacent(OverlayPlacement::Above, 24),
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
            &adjacent(OverlayPlacement::Below, 24),
        )
        .unwrap();
        assert_eq!(placed.x(), 1020);
        assert_eq!(placed.right(), 1920);
    }

    #[test]
    fn overlay_mode_centers_on_the_region_and_may_cover_it() {
        let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
        let position = OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 24,
            manual: None,
        };
        let placed = place(&output(), avoid, 900, 80, &position).unwrap();
        assert_eq!(placed, PixelRect::new(50, 810, 900, 80).unwrap());
        assert!(placed.intersects(&avoid));
        assert_eq!(placed.center_y(), 850);
    }

    #[test]
    fn overlay_mode_grows_around_the_region_center() {
        let avoid = PixelRect::new(100, 400, 800, 100).unwrap();
        let position = OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 24,
            manual: None,
        };
        let anchor = anchor(&output(), avoid, 900, 160, &position).unwrap();
        let one = anchored_rect(&output(), avoid, anchor, 900, 80, &position).unwrap();
        let two = anchored_rect(&output(), avoid, anchor, 900, 160, &position).unwrap();

        assert_eq!(one.center_y(), two.center_y());
        assert_eq!(one.y(), 410);
        assert_eq!(two.y(), 370);
        assert_eq!(one.x(), two.x());
    }

    #[test]
    fn overlay_mode_clamps_near_the_output_edge() {
        let avoid = PixelRect::new(100, 10, 800, 100).unwrap();
        let position = OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 24,
            manual: None,
        };
        let placed = place(&output(), avoid, 900, 160, &position).unwrap();
        assert_eq!(placed.y(), 0);
        assert_eq!(placed.bottom(), 160);
    }

    #[test]
    fn manual_mode_uses_and_clamps_the_saved_coordinate() {
        let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
        let position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(ManualPosition { x: 300, y: 400 }),
        };
        let placed = place(&output(), avoid, 900, 80, &position).unwrap();
        assert_eq!(placed, PixelRect::new(300, 400, 900, 80).unwrap());

        let clamped = OverlayPosition {
            manual: Some(ManualPosition { x: 5000, y: 5000 }),
            ..position
        };
        let placed = place(&output(), avoid, 900, 160, &clamped).unwrap();
        assert_eq!(placed.x(), 1020);
        assert_eq!(placed.y(), 920);
        assert_eq!(placed.bottom(), 1080);
    }

    #[test]
    fn manual_mode_grows_up_from_a_fixed_bottom_edge() {
        let avoid = PixelRect::new(100, 100, 800, 100).unwrap();
        let position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(ManualPosition { x: 200, y: 300 }),
        };
        let anchor = anchor(&output(), avoid, 900, 160, &position).unwrap();
        let one = anchored_rect(&output(), avoid, anchor, 900, 80, &position).unwrap();
        let two = anchored_rect(&output(), avoid, anchor, 900, 160, &position).unwrap();
        assert_eq!(one.bottom(), 460);
        assert_eq!(two.bottom(), 460);
        assert_eq!(one.y(), 380);
        assert_eq!(two.y(), 300);
        assert_eq!(one.x(), two.x());
    }

    #[test]
    fn manual_mode_caps_growth_at_the_maximum_footprint_top() {
        let avoid = PixelRect::new(100, 100, 800, 100).unwrap();
        let position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(ManualPosition { x: 200, y: 300 }),
        };
        let anchor = anchor(&output(), avoid, 900, 160, &position).unwrap();
        let maximum = anchored_rect(&output(), avoid, anchor, 900, 160, &position).unwrap();
        let maximum_rect = maximum_rect(&output(), avoid, 900, 160, &position).unwrap();

        assert_eq!(maximum, maximum_rect);
        assert_eq!(maximum, PixelRect::new(200, 300, 900, 160).unwrap());
    }

    #[test]
    fn maximum_rect_reports_the_full_footprint() {
        let avoid = PixelRect::new(100, 400, 800, 100).unwrap();
        let position = OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 24,
            manual: None,
        };
        let maximum = maximum_rect(&output(), avoid, 900, 160, &position).unwrap();
        assert_eq!(maximum, PixelRect::new(50, 370, 900, 160).unwrap());
    }

    #[test]
    fn impossible_placement_is_an_error() {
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

    #[test]
    fn overlay_wider_than_the_output_is_rejected() {
        let small = OutputInfo::new("HDMI-A-1", 800, 600, 1.0).unwrap();
        let avoid = PixelRect::new(0, 100, 800, 100).unwrap();
        let error = place(
            &small,
            avoid,
            900,
            80,
            &adjacent(OverlayPlacement::Below, 24),
        )
        .unwrap_err();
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
            &adjacent(OverlayPlacement::Below, 0),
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
            &adjacent(OverlayPlacement::Below, 24),
        )
        .unwrap_err();
        assert!(matches!(error, OverlayError::InvalidRegion), "{error:?}");
    }

    #[test]
    fn manual_without_coordinates_is_rejected() {
        let avoid = PixelRect::new(100, 800, 800, 100).unwrap();
        let position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 24,
            manual: None,
        };
        assert!(matches!(
            place(&output(), avoid, 900, 80, &position),
            Err(OverlayError::InvalidStyle { .. })
        ));
    }
}
