use overglot_core::{OutputInfo, OverlayError, OverlayPlacement, OverlayStyle, PixelRect};

/// The side and region-facing edge chosen for a panel whose height may grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelAnchor {
    pub side: OverlayPlacement,
    pub x: u32,
    /// Top edge for `below`, bottom edge for `above`.
    pub edge: i64,
}

/// Chooses the placement side from the panel's maximum height.
///
/// The side is fixed for the surface lifetime so growing the history cannot
/// flip the panel to the other side of the OCR region.
pub fn anchor(
    output: &OutputInfo,
    avoid: PixelRect,
    overlay_width: u32,
    max_height: u32,
    style: &OverlayStyle,
) -> Result<PanelAnchor, OverlayError> {
    style.validate()?;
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

    let gap = i64::from(style.gap_px);
    let output_width = i64::from(output.logical_width());
    let output_height = i64::from(output.logical_height());
    let width = i64::from(overlay_width);
    let height = i64::from(max_height);
    let centered_x = i64::from(avoid.x()) + i64::from(avoid.width()) / 2 - width / 2;
    let max_x = (output_width - width).max(0);
    let x = centered_x.clamp(0, max_x);

    let order = match style.placement {
        OverlayPlacement::Below => [OverlayPlacement::Below, OverlayPlacement::Above],
        OverlayPlacement::Above => [OverlayPlacement::Above, OverlayPlacement::Below],
    };

    for side in order {
        let edge = match side {
            OverlayPlacement::Below => i64::from(avoid.bottom()) + gap,
            OverlayPlacement::Above => i64::from(avoid.y()) - gap,
        };
        let y = match side {
            OverlayPlacement::Below => edge,
            OverlayPlacement::Above => edge - height,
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

/// Positions an actual panel height against an anchor chosen from the maximum.
pub fn anchored_rect(
    output: &OutputInfo,
    avoid: PixelRect,
    anchor: PanelAnchor,
    overlay_width: u32,
    overlay_height: u32,
) -> Result<PixelRect, OverlayError> {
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

    let y = match anchor.side {
        OverlayPlacement::Below => anchor.edge,
        OverlayPlacement::Above => anchor.edge - i64::from(overlay_height),
    };
    if y < 0 || y + i64::from(overlay_height) > i64::from(output.logical_height()) {
        return Err(OverlayError::Placement(
            "no non-overlapping position fits on the output".into(),
        ));
    }
    let rect = PixelRect::new(anchor.x, y as u32, overlay_width, overlay_height)
        .map_err(|error| OverlayError::Placement(error.to_string()))?;
    if rect.intersects(&avoid) {
        return Err(OverlayError::Placement(
            "no non-overlapping position fits on the output".into(),
        ));
    }
    Ok(rect)
}

/// Places the fixed-size dialogue panel next to the OCR region without
/// intersecting it. This is the maximum-height case of `anchor` +
/// `anchored_rect`.
pub fn place(
    output: &OutputInfo,
    avoid: PixelRect,
    overlay_width: u32,
    overlay_height: u32,
    style: &OverlayStyle,
) -> Result<PixelRect, OverlayError> {
    let anchor = anchor(output, avoid, overlay_width, overlay_height, style)?;
    anchored_rect(output, avoid, anchor, overlay_width, overlay_height)
}
