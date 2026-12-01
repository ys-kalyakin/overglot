use std::{sync::Arc, time::Instant};

use thiserror::Error;

/// A single captured RGBA frame plus the generation used to discard stale work.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    generation: u64,
    seq: u64,
    captured_at: Instant,
    width: u32,
    height: u32,
    rgba: Arc<Vec<u8>>,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum FrameError {
    #[error("frame width and height must be positive")]
    EmptyDimensions,
    #[error("frame dimensions are too large")]
    DimensionsTooLarge,
    #[error("frame buffer length is {actual}, expected {expected}")]
    BufferLength { expected: usize, actual: usize },
}

impl Frame {
    pub fn new(
        generation: u64,
        seq: u64,
        width: u32,
        height: u32,
        rgba: impl Into<Arc<Vec<u8>>>,
    ) -> Result<Self, FrameError> {
        if width == 0 || height == 0 {
            return Err(FrameError::EmptyDimensions);
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(FrameError::DimensionsTooLarge)?;
        let rgba = rgba.into();
        if rgba.len() != expected {
            return Err(FrameError::BufferLength {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            generation,
            seq,
            captured_at: Instant::now(),
            width,
            height,
            rgba,
        })
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn captured_at(&self) -> Instant {
        self.captured_at
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}
