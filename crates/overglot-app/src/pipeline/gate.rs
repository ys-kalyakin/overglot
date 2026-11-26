use overglot_core::Frame;

/// A downsampled grayscale signature of a frame. Sampling keeps the gate
/// cheap even at 2560x1440 while still covering the whole region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameSignature {
    width: u32,
    height: u32,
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
            .filter(|(left, right)| left.abs_diff(**right) > 16)
            .count();
        changed as f32 / self.samples.len() as f32 > tolerance
    }
}

pub fn signature(frame: &Frame) -> FrameSignature {
    let width = frame.width();
    let height = frame.height();
    let pixels = width as usize * height as usize;
    let step = ((pixels as f64 / 8192.0).sqrt().ceil() as usize).max(1);
    let mut samples =
        Vec::with_capacity((width as usize).div_ceil(step) * (height as usize).div_ceil(step));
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
        samples,
    }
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
        let current = signature(frame);
        let changed = self
            .last
            .as_ref()
            .is_none_or(|previous| previous.differs(&current, self.tolerance));
        self.last = Some(current);
        changed
    }
}
