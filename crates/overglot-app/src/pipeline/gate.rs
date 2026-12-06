use overglot_core::Frame;

/// Luminance difference below this is sensor noise, not a changed pixel.
const NOISE_FLOOR: u8 = 16;

/// A downsampled grayscale signature of a frame. Sampling keeps the gate
/// cheap even at 2560x1440 while still covering the whole region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameSignature {
    width: u32,
    height: u32,
    step: u32,
    samples_per_row: u32,
    samples: Vec<u8>,
}

impl FrameSignature {
    pub fn differs(&self, other: &Self, tolerance: f32) -> bool {
        if self.width != other.width
            || self.height != other.height
            || self.samples.len() != other.samples.len()
        {
            return true;
        }
        if self.samples.is_empty() {
            return false;
        }
        let changed = self
            .samples
            .iter()
            .zip(&other.samples)
            .filter(|(left, right)| left.abs_diff(**right) > NOISE_FLOOR)
            .count();
        changed as f32 / self.samples.len() as f32 > tolerance
    }

    /// The graded fraction of samples whose luminance differs by more than
    /// the noise floor. 1.0 when the dimensions changed, 0.0 when there is
    /// nothing to compare.
    pub fn change_fraction(&self, other: &Self) -> f32 {
        if self.width != other.width
            || self.height != other.height
            || self.samples.len() != other.samples.len()
        {
            return 1.0;
        }
        if self.samples.is_empty() {
            return 0.0;
        }
        let changed = self
            .samples
            .iter()
            .zip(&other.samples)
            .filter(|(left, right)| left.abs_diff(**right) > NOISE_FLOOR)
            .count();
        changed as f32 / self.samples.len() as f32
    }

    /// The graded change fraction inside a horizontal band. Falls back to the
    /// whole-region score when the band covers no sampled rows.
    pub fn change_fraction_in_band(&self, other: &Self, top: u32, bottom: u32) -> f32 {
        if self.width != other.width
            || self.height != other.height
            || self.samples.len() != other.samples.len()
            || self.step != other.step
            || self.samples_per_row != other.samples_per_row
        {
            return 1.0;
        }
        if self.samples.is_empty() {
            return 0.0;
        }
        let rows = self.height.div_ceil(self.step.max(1));
        let first_row = top.div_ceil(self.step.max(1)).min(rows);
        let last_row = bottom.div_ceil(self.step.max(1)).min(rows);
        if last_row <= first_row {
            return self.change_fraction(other);
        }
        let start = first_row as usize * self.samples_per_row as usize;
        let end = last_row as usize * self.samples_per_row as usize;
        let changed = self.samples[start..end]
            .iter()
            .zip(&other.samples[start..end])
            .filter(|(left, right)| left.abs_diff(**right) > NOISE_FLOOR)
            .count();
        changed as f32 / (end - start) as f32
    }

    /// Merged vertical frame-row ranges whose sampled luminance changed by
    /// more than `threshold`. Adjacent changed sample rows are merged, and
    /// each range is half-open: `top..bottom`. A dimension or sampling
    /// mismatch returns the whole frame as changed.
    pub fn changed_row_ranges(&self, other: &Self, threshold: u8) -> Vec<(u32, u32)> {
        if self.width != other.width
            || self.height != other.height
            || self.step != other.step
            || self.samples_per_row != other.samples_per_row
            || self.samples.len() != other.samples.len()
        {
            return vec![(0, self.height)];
        }
        let step = self.step.max(1);
        let samples_per_row = self.samples_per_row as usize;
        let rows = self.height.div_ceil(step);
        let mut ranges = Vec::new();
        let mut start: Option<u32> = None;
        for row in 0..rows {
            let first = row as usize * samples_per_row;
            let end = first + samples_per_row;
            let changed = self.samples[first..end]
                .iter()
                .zip(&other.samples[first..end])
                .any(|(left, right)| left.abs_diff(*right) > threshold);
            match (changed, start) {
                (true, None) => start = Some(row),
                (false, Some(first_changed)) => {
                    ranges.push((first_changed * step, (row * step).min(self.height)));
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(first_changed) = start {
            ranges.push((first_changed * step, self.height));
        }
        ranges
    }
}

pub fn signature(frame: &Frame) -> FrameSignature {
    let width = frame.width();
    let height = frame.height();
    let pixels = width as usize * height as usize;
    let step = ((pixels as f64 / 8192.0).sqrt().ceil() as usize).max(1);
    let samples_per_row = (width as usize).div_ceil(step) as u32;
    let mut samples =
        Vec::with_capacity(samples_per_row as usize * (height as usize).div_ceil(step));
    let rgba = frame.rgba();
    for y in (0..height as usize).step_by(step) {
        for x in (0..width as usize).step_by(step) {
            let index = (y * width as usize + x) * 4;
            let r = u32::from(rgba[index]);
            let g = u32::from(rgba[index + 1]);
            let b = u32::from(rgba[index + 2]);
            samples.push(((r * 299 + g * 587 + b * 114) / 1000) as u8);
        }
    }
    FrameSignature {
        width,
        height,
        step: step as u32,
        samples_per_row,
        samples,
    }
}

/// Whether a frame would be submitted to OCR and how much of it changed.
#[derive(Clone, Debug, PartialEq)]
pub struct GateObservation {
    /// The gate verdict: submit the frame to OCR.
    pub changed: bool,
    /// The graded fraction of samples that changed inside the focus band, or
    /// the whole region when no band was supplied. 1.0 for the first frame
    /// after construction or reset and for dimension changes.
    pub score: f32,
    /// The whole-region change fraction when a focus band was supplied.
    pub whole_score: f32,
    /// Merged vertical ranges whose sampled luminance changed, in frame
    /// coordinates. The whole frame on the first observation.
    pub changed_rows: Vec<(u32, u32)>,
}

/// Latest-frame change detector used to skip OCR on static subtitles.
pub struct FrameGate {
    last: Option<FrameSignature>,
    tolerance: f32,
}

impl FrameGate {
    pub fn new(tolerance: f32) -> Self {
        Self {
            last: None,
            tolerance: tolerance.clamp(0.0, 1.0),
        }
    }

    pub fn reset(&mut self) {
        self.last = None;
    }

    /// Returns true when the frame should be submitted to OCR. The first frame
    /// after construction or reset always counts as changed.
    pub fn changed(&mut self, frame: &Frame) -> bool {
        self.observe(frame).changed
    }

    /// Observes a frame and returns the changed verdict together with the
    /// graded change score used by the static-content idle mode.
    pub fn observe(&mut self, frame: &Frame) -> GateObservation {
        self.observe_in_band(frame, None)
    }

    /// Observes a frame using only the sampled rows inside `band` for the
    /// changed verdict. The whole-region score is still reported so callers
    /// can tell background motion from subtitle motion.
    pub fn observe_in_band(&mut self, frame: &Frame, band: Option<(u32, u32)>) -> GateObservation {
        let current = signature(frame);
        let observation = match &self.last {
            None => GateObservation {
                changed: true,
                score: 1.0,
                whole_score: 1.0,
                changed_rows: vec![(0, current.height)],
            },
            Some(previous) => {
                let whole_score = previous.change_fraction(&current);
                let score = band
                    .map(|(top, bottom)| previous.change_fraction_in_band(&current, top, bottom))
                    .unwrap_or(whole_score);
                GateObservation {
                    changed: score >= 1.0 || score > self.tolerance,
                    score,
                    whole_score,
                    changed_rows: previous.changed_row_ranges(&current, NOISE_FLOOR),
                }
            }
        };
        self.last = Some(current);
        observation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, fill: [u8; 4]) -> Frame {
        let mut bytes = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            bytes.extend_from_slice(&fill);
        }
        Frame::new(1, 1, width, height, bytes).unwrap()
    }

    fn with_block(mut frame: Frame, x0: u32, y0: u32, x1: u32, y1: u32) -> Frame {
        let width = frame.width();
        let mut bytes = frame.rgba().to_vec();
        for y in y0..y1 {
            for x in x0..x1 {
                let index = ((y * width + x) * 4) as usize;
                bytes[index..index + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        frame = Frame::new(
            frame.seq(),
            frame.generation(),
            width,
            frame.height(),
            bytes,
        )
        .unwrap();
        frame
    }

    #[test]
    fn band_score_ignores_changes_outside_the_band() {
        let a = frame(100, 100, [0, 0, 0, 255]);
        let b = with_block(a.clone(), 20, 40, 60, 50);
        let band = signature(&a).change_fraction_in_band(&signature(&b), 40, 50);
        let whole = signature(&a).change_fraction(&signature(&b));
        assert!(band > whole);
        assert!(band > 0.3);
    }

    #[test]
    fn empty_band_falls_back_to_the_whole_region() {
        let a = frame(100, 100, [0, 0, 0, 255]);
        let b = with_block(a.clone(), 20, 40, 60, 50);
        assert_eq!(
            signature(&a).change_fraction_in_band(&signature(&b), 50, 50),
            signature(&a).change_fraction(&signature(&b))
        );
    }

    #[test]
    fn band_scores_a_dimension_change_as_full() {
        let a = frame(100, 100, [0, 0, 0, 255]);
        let b = frame(101, 100, [0, 0, 0, 255]);
        assert_eq!(
            signature(&a).change_fraction_in_band(&signature(&b), 40, 50),
            1.0
        );
    }

    #[test]
    fn changed_rows_merge_adjacent_sampled_rows() {
        let a = frame(100, 100, [0, 0, 0, 255]);
        let b = with_block(a.clone(), 20, 40, 60, 50);
        assert_eq!(
            signature(&a).changed_row_ranges(&signature(&b), NOISE_FLOOR),
            vec![(40, 50)]
        );
    }

    #[test]
    fn changed_rows_report_the_whole_frame_on_dimension_mismatch() {
        let a = frame(100, 100, [0, 0, 0, 255]);
        let b = frame(101, 100, [0, 0, 0, 255]);
        assert_eq!(
            signature(&a).changed_row_ranges(&signature(&b), NOISE_FLOOR),
            vec![(0, 100)]
        );
    }

    #[test]
    fn changed_rows_respect_the_luminance_noise_floor() {
        let a = frame(100, 100, [0, 0, 0, 255]);
        let noisy = with_block(a.clone(), 20, 40, 60, 50);
        let mut bytes = a.rgba().to_vec();
        for y in 40..50 {
            for x in 20..60 {
                let index = ((y * 100 + x) * 4) as usize;
                bytes[index..index + 3].fill(16);
            }
        }
        let floor = Frame::new(1, 1, 100, 100, bytes).unwrap();
        assert!(
            signature(&a)
                .changed_row_ranges(&signature(&floor), NOISE_FLOOR)
                .is_empty()
        );
        assert!(
            !signature(&a)
                .changed_row_ranges(&signature(&noisy), NOISE_FLOOR)
                .is_empty()
        );
    }
}
