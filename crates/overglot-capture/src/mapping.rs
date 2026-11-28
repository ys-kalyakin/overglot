use overglot_core::{CaptureError, CaptureInfo, GeometryError, OutputInfo, PixelRect, Region};
use thiserror::Error;

/// Maximum difference, in physical pixels, between a portal stream size and a
/// `wl_output` logical size multiplied by its scale factor.
///
/// Fractional scaling rounds the logical size to whole pixels, so the product
/// can differ from the captured buffer by a fraction of a pixel per axis.
const SIZE_TOLERANCE_PX: f64 = 2.0;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum CalibrationError {
    #[error("capture stream has no valid dimensions")]
    InvalidStream,
    #[error("no output matches the {width}x{height} capture stream")]
    UnmatchedOutput { width: u32, height: u32 },
    #[error("several outputs match the {width}x{height} capture stream: {outputs}")]
    AmbiguousOutput {
        width: u32,
        height: u32,
        outputs: String,
    },
    #[error("region cannot be mapped into the output: {0}")]
    InvalidRegion(String),
    #[error("rectangle {rect:?} lies outside the {width}x{height} stream")]
    RectOutsideStream {
        rect: PixelRect,
        width: u32,
        height: u32,
    },
}

impl CalibrationError {
    /// Converts a geometry failure while mapping a region into a calibration
    /// error suitable for the status surface.
    pub fn from_geometry(error: GeometryError) -> Self {
        Self::InvalidRegion(error.to_string())
    }
}

/// A calibrated relationship between a portal capture stream and the logical
/// geometry of the output it shows.
///
/// The region remains the canonical description of the subtitle area: it is
/// applied fractionally to the stream for cropping and to the logical output
/// for overlay placement. This keeps it valid when the resolution or scale
/// changes and when the captured buffer is not the same size as the logical
/// output.
#[derive(Clone, Debug, PartialEq)]
pub struct GeometryMapping {
    stream_width: u32,
    stream_height: u32,
    output: OutputInfo,
}

impl GeometryMapping {
    pub fn stream_width(&self) -> u32 {
        self.stream_width
    }

    pub fn stream_height(&self) -> u32 {
        self.stream_height
    }

    pub fn output(&self) -> &OutputInfo {
        &self.output
    }

    /// Maps the region into the capture buffer, for cropping.
    pub fn stream_rect(&self, region: Region) -> Result<PixelRect, CalibrationError> {
        region
            .to_pixel_rect(self.stream_width, self.stream_height)
            .map_err(CalibrationError::from_geometry)
    }

    /// Maps the region into logical output coordinates, for overlay placement.
    pub fn logical_rect(&self, region: Region) -> Result<PixelRect, CalibrationError> {
        region
            .to_pixel_rect(self.output.logical_width(), self.output.logical_height())
            .map_err(CalibrationError::from_geometry)
    }

    /// Converts an arbitrary rectangle from capture-buffer pixels to logical
    /// output pixels. The result is clamped to the output and at least 1x1 px.
    pub fn map_stream_rect(&self, rect: PixelRect) -> Result<PixelRect, CalibrationError> {
        if rect.right() > self.stream_width || rect.bottom() > self.stream_height {
            return Err(CalibrationError::RectOutsideStream {
                rect,
                width: self.stream_width,
                height: self.stream_height,
            });
        }
        let logical_width = self.output.logical_width();
        let logical_height = self.output.logical_height();
        let scale_x = f64::from(logical_width) / f64::from(self.stream_width);
        let scale_y = f64::from(logical_height) / f64::from(self.stream_height);

        let left = (f64::from(rect.x()) * scale_x).round() as u32;
        let top = (f64::from(rect.y()) * scale_y).round() as u32;
        let left = left.min(logical_width.saturating_sub(1));
        let top = top.min(logical_height.saturating_sub(1));
        let right = ((f64::from(rect.right()) * scale_x).round() as u32)
            .max(left + 1)
            .min(logical_width);
        let bottom = ((f64::from(rect.bottom()) * scale_y).round() as u32)
            .max(top + 1)
            .min(logical_height);

        PixelRect::new(left, top, right - left, bottom - top)
            .map_err(CalibrationError::from_geometry)
    }
}

/// Rejects a stream that the portal reports from a different output than the
/// one configured as the game monitor.
///
/// The mapping id is only trusted when it names an output the compositor
/// currently reports. A missing or unknown id falls back to size calibration.
pub fn validate_configured_output(
    info: &CaptureInfo,
    outputs: &[OutputInfo],
    configured_output: Option<&str>,
) -> Result<(), CaptureError> {
    let (Some(configured), Some(captured)) = (configured_output, info.mapping()) else {
        return Ok(());
    };
    if captured == configured {
        return Ok(());
    }
    if outputs.iter().any(|output| output.name() == captured) {
        return Err(CaptureError::WrongOutput {
            captured: captured.to_owned(),
            expected: configured.to_owned(),
        });
    }
    Ok(())
}

/// Matches a capture stream to one output and builds the mapping between them.
///
/// Resolution order:
///
/// 1. the portal's mapping id (the output connector name), when present;
/// 2. a unique output whose physical size matches the stream size;
/// 3. the configured output, then the primary output, when several outputs
///    match;
/// 4. otherwise a calibration error.
///
/// The mapping id is authoritative because it names the output the portal
/// captured. Size matching is the fallback for portals that do not report one.
pub fn calibrate(
    info: &CaptureInfo,
    outputs: &[OutputInfo],
    preferred_output: Option<&str>,
    primary_output: Option<&str>,
) -> Result<GeometryMapping, CalibrationError> {
    let stream_width = info.stream_width();
    let stream_height = info.stream_height();
    if stream_width == 0 || stream_height == 0 {
        return Err(CalibrationError::InvalidStream);
    }

    if let Some(mapping) = info.mapping()
        && let Some(output) = outputs.iter().find(|output| output.name() == mapping)
    {
        return Ok(mapping_for(stream_width, stream_height, output.clone()));
    }

    let candidates: Vec<&OutputInfo> = outputs
        .iter()
        .filter(|output| size_matches(stream_width, stream_height, output))
        .collect();

    match candidates.as_slice() {
        [] => Err(CalibrationError::UnmatchedOutput {
            width: stream_width,
            height: stream_height,
        }),
        [output] => Ok(mapping_for(stream_width, stream_height, (*output).clone())),
        many => {
            if let Some(preferred) = preferred_output
                && let Some(output) = many.iter().find(|output| output.name() == preferred)
            {
                return Ok(mapping_for(stream_width, stream_height, (*output).clone()));
            }
            if let Some(primary) = primary_output
                && let Some(output) = many.iter().find(|output| output.name() == primary)
            {
                return Ok(mapping_for(stream_width, stream_height, (*output).clone()));
            }
            let names = many
                .iter()
                .map(|output| output.name())
                .collect::<Vec<_>>()
                .join(", ");
            Err(CalibrationError::AmbiguousOutput {
                width: stream_width,
                height: stream_height,
                outputs: names,
            })
        }
    }
}

fn mapping_for(stream_width: u32, stream_height: u32, output: OutputInfo) -> GeometryMapping {
    GeometryMapping {
        stream_width,
        stream_height,
        output,
    }
}

fn size_matches(stream_width: u32, stream_height: u32, output: &OutputInfo) -> bool {
    let expected_width = f64::from(output.logical_width()) * output.scale_factor();
    let expected_height = f64::from(output.logical_height()) * output.scale_factor();
    (f64::from(stream_width) - expected_width).abs() <= SIZE_TOLERANCE_PX
        && (f64::from(stream_height) - expected_height).abs() <= SIZE_TOLERANCE_PX
}
