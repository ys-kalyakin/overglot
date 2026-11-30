use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The smallest subtitle region we accept, in captured-frame pixels.
pub const MIN_REGION_WIDTH_PX: u32 = 32;
pub const MIN_REGION_HEIGHT_PX: u32 = 16;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum GeometryError {
    #[error("geometry values must be finite")]
    NotFinite,
    #[error("region must lie inside the normalized 0..=1 square")]
    OutOfBounds,
    #[error("region width and height must be positive")]
    Empty,
    #[error("region is smaller than the minimum {min_width}x{min_height} px")]
    TooSmall { min_width: u32, min_height: u32 },
}

/// Tolerance for comparing normalized rectangle edges.
const CUTOUT_EPSILON: f64 = 1e-6;
/// Tolerance for detecting that cutouts cover the whole base region.
const COVERAGE_EPSILON: f64 = 1e-9;

#[derive(Clone, Debug, Error, PartialEq)]
pub enum CutoutError {
    #[error(transparent)]
    Geometry(#[from] GeometryError),
    #[error("cutout must lie entirely inside the subtitle region")]
    OutsideRegion,
    #[error("cutout must touch an edge of the subtitle region")]
    DetachedFromEdge,
    #[error("cutout would exclude the whole subtitle region")]
    CoversRegion,
}

/// A rectangle excluded from the subtitle region, in normalized monitor
/// coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cutout {
    x: f64,
    y: f64,
    #[serde(rename = "w")]
    width: f64,
    #[serde(rename = "h")]
    height: f64,
}

impl Cutout {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Result<Self, GeometryError> {
        if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
            return Err(GeometryError::NotFinite);
        }
        if width <= 0.0 || height <= 0.0 {
            return Err(GeometryError::Empty);
        }
        if x < 0.0 || y < 0.0 || x + width > 1.0 || y + height > 1.0 {
            return Err(GeometryError::OutOfBounds);
        }
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    pub fn x(&self) -> f64 {
        self.x
    }

    pub fn y(&self) -> f64 {
        self.y
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    pub fn height(&self) -> f64 {
        self.height
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    fn contains(&self, other: &Self) -> bool {
        other.x >= self.x - CUTOUT_EPSILON
            && other.y >= self.y - CUTOUT_EPSILON
            && other.right() <= self.right() + CUTOUT_EPSILON
            && other.bottom() <= self.bottom() + CUTOUT_EPSILON
    }
}

/// A rectangle in normalized monitor coordinates: `0..=1` on both axes.
///
/// The region is stored as fractions so it survives resolution and scale
/// changes. Pixel dimensions are derived only when a frame size is known.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    x: f64,
    y: f64,
    #[serde(rename = "w")]
    width: f64,
    #[serde(rename = "h")]
    height: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cutouts: Vec<Cutout>,
}

impl Region {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Result<Self, GeometryError> {
        if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
            return Err(GeometryError::NotFinite);
        }
        if width <= 0.0 || height <= 0.0 {
            return Err(GeometryError::Empty);
        }
        if x < 0.0 || y < 0.0 || x + width > 1.0 || y + height > 1.0 {
            return Err(GeometryError::OutOfBounds);
        }
        Ok(Self {
            x,
            y,
            width,
            height,
            cutouts: Vec::new(),
        })
    }

    pub fn x(&self) -> f64 {
        self.x
    }

    pub fn y(&self) -> f64 {
        self.y
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    pub fn height(&self) -> f64 {
        self.height
    }

    pub fn cutouts(&self) -> &[Cutout] {
        &self.cutouts
    }

    /// Adds an edge-attached cutout. Overlaps are allowed and mask as a union;
    /// a new cutout replaces any existing cutout it fully contains.
    pub fn add_cutout(&mut self, cutout: Cutout) -> Result<(), CutoutError> {
        if cutout.x < self.x - CUTOUT_EPSILON
            || cutout.y < self.y - CUTOUT_EPSILON
            || cutout.right() > self.x + self.width + CUTOUT_EPSILON
            || cutout.bottom() > self.y + self.height + CUTOUT_EPSILON
        {
            return Err(CutoutError::OutsideRegion);
        }
        if !self.touches_edge(&cutout) {
            return Err(CutoutError::DetachedFromEdge);
        }
        let mut cutouts: Vec<Cutout> = self
            .cutouts
            .iter()
            .copied()
            .filter(|existing| !cutout.contains(existing))
            .collect();
        cutouts.push(cutout);
        if covered_area(&cutouts) >= self.width * self.height - COVERAGE_EPSILON {
            return Err(CutoutError::CoversRegion);
        }
        self.cutouts = cutouts;
        Ok(())
    }

    pub fn with_cutouts(mut self, cutouts: Vec<Cutout>) -> Result<Self, CutoutError> {
        for cutout in cutouts {
            self.add_cutout(cutout)?;
        }
        Ok(self)
    }

    fn touches_edge(&self, cutout: &Cutout) -> bool {
        let left = self.x;
        let top = self.y;
        let right = self.x + self.width;
        let bottom = self.y + self.height;
        let vertical_overlap = cutout.bottom().min(bottom) - cutout.y.max(top) > CUTOUT_EPSILON;
        let horizontal_overlap = cutout.right().min(right) - cutout.x.max(left) > CUTOUT_EPSILON;
        ((cutout.x - left).abs() <= CUTOUT_EPSILON && vertical_overlap)
            || ((cutout.right() - right).abs() <= CUTOUT_EPSILON && vertical_overlap)
            || ((cutout.y - top).abs() <= CUTOUT_EPSILON && horizontal_overlap)
            || ((cutout.bottom() - bottom).abs() <= CUTOUT_EPSILON && horizontal_overlap)
    }

    /// Maps the normalized region onto a frame of `frame_width` x `frame_height`
    /// pixels, rejecting results smaller than the supported minimum.
    pub fn to_pixel_rect(
        &self,
        frame_width: u32,
        frame_height: u32,
    ) -> Result<PixelRect, GeometryError> {
        if frame_width == 0 || frame_height == 0 {
            return Err(GeometryError::Empty);
        }
        let left = (self.x * f64::from(frame_width)).round() as u32;
        let top = (self.y * f64::from(frame_height)).round() as u32;
        let width = (self.width * f64::from(frame_width)).round() as u32;
        let height = (self.height * f64::from(frame_height)).round() as u32;
        let right = left.saturating_add(width).min(frame_width);
        let bottom = top.saturating_add(height).min(frame_height);
        let width = right.saturating_sub(left);
        let height = bottom.saturating_sub(top);
        if width < MIN_REGION_WIDTH_PX || height < MIN_REGION_HEIGHT_PX {
            return Err(GeometryError::TooSmall {
                min_width: MIN_REGION_WIDTH_PX,
                min_height: MIN_REGION_HEIGHT_PX,
            });
        }
        PixelRect::new(left, top, width, height)
    }
}

fn covered_area(cutouts: &[Cutout]) -> f64 {
    let mut edges: Vec<f64> = cutouts
        .iter()
        .flat_map(|cutout| [cutout.x(), cutout.right()])
        .collect();
    edges.sort_by(f64::total_cmp);
    edges.dedup_by(|a, b| (*a - *b).abs() <= CUTOUT_EPSILON);

    let mut area = 0.0;
    for strip in edges.windows(2) {
        let (left, right) = (strip[0], strip[1]);
        let width = right - left;
        if width <= 0.0 {
            continue;
        }
        let mut spans: Vec<(f64, f64)> = cutouts
            .iter()
            .filter(|cutout| {
                cutout.x() <= left + CUTOUT_EPSILON && cutout.right() >= right - CUTOUT_EPSILON
            })
            .map(|cutout| (cutout.y(), cutout.bottom()))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut covered = 0.0;
        let mut current: Option<(f64, f64)> = None;
        for (start, end) in spans {
            match current {
                None => current = Some((start, end)),
                Some((span_start, span_end)) if start <= span_end + CUTOUT_EPSILON => {
                    current = Some((span_start, span_end.max(end)));
                }
                Some((span_start, span_end)) => {
                    covered += span_end - span_start;
                    current = Some((start, end));
                }
            }
        }
        if let Some((start, end)) = current {
            covered += end - start;
        }
        area += width * covered;
    }
    area
}

impl Default for Region {
    /// The design's default subtitle strip for a 16:9 monitor.
    fn default() -> Self {
        Self::new(0.15, 0.78, 0.70, 0.16).expect("default region is valid")
    }
}

/// An integer rectangle in frame or overlay pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PixelRect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl PixelRect {
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Result<Self, GeometryError> {
        if width == 0 || height == 0 {
            return Err(GeometryError::Empty);
        }
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    pub fn x(&self) -> u32 {
        self.x
    }

    pub fn y(&self) -> u32 {
        self.y
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn right(&self) -> u32 {
        self.x.saturating_add(self.width)
    }

    pub fn bottom(&self) -> u32 {
        self.y.saturating_add(self.height)
    }

    pub fn center_x(&self) -> u32 {
        self.x.saturating_add(self.width / 2)
    }

    pub fn center_y(&self) -> u32 {
        self.y.saturating_add(self.height / 2)
    }

    pub fn area(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    pub fn contains_point(&self, x: u32, y: u32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.intersection(other).is_some()
    }

    pub fn intersection(&self, other: &Self) -> Option<Self> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= left || bottom <= top {
            return None;
        }
        Self::new(left, top, right - left, bottom - top).ok()
    }
}
