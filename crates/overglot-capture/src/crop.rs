use overglot_core::{CaptureError, Frame, PixelRect, Region};

/// The pixel rectangle a normalized region rounds to, using the same rounding
/// as `crop_region`. The rectangle is clamped to the frame and must be non-empty.
pub fn region_pixel_rect(
    region: &Region,
    frame_width: u32,
    frame_height: u32,
) -> Result<PixelRect, CaptureError> {
    let left = (region.x() * f64::from(frame_width)).round() as u32;
    let top = (region.y() * f64::from(frame_height)).round() as u32;
    let right = ((region.x() + region.width()) * f64::from(frame_width)).round() as u32;
    let bottom = ((region.y() + region.height()) * f64::from(frame_height)).round() as u32;
    let left = left.min(frame_width);
    let top = top.min(frame_height);
    let right = right.clamp(left, frame_width);
    let bottom = bottom.clamp(top, frame_height);
    if right == left || bottom == top {
        return Err(CaptureError::InvalidRegion(
            "region rounds to an empty pixel rectangle".into(),
        ));
    }
    PixelRect::new(left, top, right - left, bottom - top)
        .map_err(|error| CaptureError::InvalidRegion(error.to_string()))
}

/// Masks the region cutouts on a frame that the source already cropped to
/// `crop`. Returns a cheap clone when there are no cutouts.
pub fn mask_cutouts_in_crop(
    source: &Frame,
    region: &Region,
    crop: PixelRect,
    stream_width: u32,
    stream_height: u32,
) -> Frame {
    if region.cutouts().is_empty() {
        return source.clone();
    }
    let frame_width = crop.width();
    let crop_stride = frame_width as usize * 4;
    let mut rgba = source.rgba().to_vec();
    for cutout in region.cutouts() {
        let cut_left = (cutout.x() * f64::from(stream_width)).round() as u32;
        let cut_top = (cutout.y() * f64::from(stream_height)).round() as u32;
        let cut_right = (cutout.right() * f64::from(stream_width)).round() as u32;
        let cut_bottom = (cutout.bottom() * f64::from(stream_height)).round() as u32;
        let mask_left = cut_left.max(crop.x()).min(crop.right());
        let mask_top = cut_top.max(crop.y()).min(crop.bottom());
        let mask_right = cut_right.min(crop.right()).max(mask_left);
        let mask_bottom = cut_bottom.min(crop.bottom()).max(mask_top);
        for row in mask_top..mask_bottom {
            let start =
                ((row - crop.y()) as usize * crop_stride) + (mask_left - crop.x()) as usize * 4;
            let end = start + (mask_right - mask_left) as usize * 4;
            rgba[start..end].fill(0);
        }
    }
    Frame::new(
        source.generation(),
        source.seq(),
        frame_width,
        crop.height(),
        rgba,
    )
    .expect("masking preserves the source frame dimensions")
}

/// Crops `region` (normalized monitor coordinates) out of `source`, preserving
/// the source generation and sequence number.
///
/// Mapping is clamped to the frame; a region that rounds to an empty rectangle
/// is an `InvalidRegion` capture error. The OCR minimum-size rule is applied
/// when a region is chosen, not here, so picking a small region can still be
/// previewed before it is rejected.
pub fn crop_region(source: &Frame, region: Region) -> Result<Frame, CaptureError> {
    let frame_width = source.width();
    let frame_height = source.height();
    let crop = region_pixel_rect(&region, frame_width, frame_height)?;
    let left = crop.x();
    let top = crop.y();
    let width = crop.width();
    let height = crop.height();

    let source_stride = frame_width as usize * 4;
    let crop_stride = width as usize * 4;
    let mut rgba = vec![0u8; crop_stride * height as usize];
    for row in 0..height as usize {
        let source_offset = (top as usize + row) * source_stride + left as usize * 4;
        let target_offset = row * crop_stride;
        rgba[target_offset..target_offset + crop_stride]
            .copy_from_slice(&source.rgba()[source_offset..source_offset + crop_stride]);
    }

    for cutout in region.cutouts() {
        let cut_left = (cutout.x() * f64::from(frame_width)).round() as u32;
        let cut_top = (cutout.y() * f64::from(frame_height)).round() as u32;
        let cut_right = (cutout.right() * f64::from(frame_width)).round() as u32;
        let cut_bottom = (cutout.bottom() * f64::from(frame_height)).round() as u32;
        let mask_left = cut_left.max(left).min(crop.right());
        let mask_top = cut_top.max(top).min(crop.bottom());
        let mask_right = cut_right.min(crop.right()).max(mask_left);
        let mask_bottom = cut_bottom.min(crop.bottom()).max(mask_top);
        for row in mask_top..mask_bottom {
            let start = ((row - top) as usize * crop_stride) + (mask_left - left) as usize * 4;
            let end = start + (mask_right - mask_left) as usize * 4;
            rgba[start..end].fill(0);
        }
    }

    Frame::new(source.generation(), source.seq(), width, height, rgba)
        .map_err(|error| CaptureError::InvalidRegion(error.to_string()))
}
