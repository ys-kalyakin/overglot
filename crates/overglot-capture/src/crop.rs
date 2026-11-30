use overglot_core::{CaptureError, Frame, Region};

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
    let left = (region.x() * f64::from(frame_width)).round() as u32;
    let top = (region.y() * f64::from(frame_height)).round() as u32;
    let right = ((region.x() + region.width()) * f64::from(frame_width)).round() as u32;
    let bottom = ((region.y() + region.height()) * f64::from(frame_height)).round() as u32;
    let left = left.min(frame_width);
    let top = top.min(frame_height);
    let right = right.clamp(left, frame_width);
    let bottom = bottom.clamp(top, frame_height);
    let width = right - left;
    let height = bottom - top;
    if width == 0 || height == 0 {
        return Err(CaptureError::InvalidRegion(
            "region rounds to an empty pixel rectangle".into(),
        ));
    }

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
        let mask_left = cut_left.max(left).min(right);
        let mask_top = cut_top.max(top).min(bottom);
        let mask_right = cut_right.min(right).max(mask_left);
        let mask_bottom = cut_bottom.min(bottom).max(mask_top);
        for row in mask_top..mask_bottom {
            let start = ((row - top) as usize * crop_stride) + (mask_left - left) as usize * 4;
            let end = start + (mask_right - mask_left) as usize * 4;
            rgba[start..end].fill(0);
        }
    }

    Frame::new(source.generation(), source.seq(), width, height, rgba)
        .map_err(|error| CaptureError::InvalidRegion(error.to_string()))
}
