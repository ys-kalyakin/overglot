use thiserror::Error;

use crate::{Frame, PixelRect, Region, SecretString, Wake};

/// A capture request for one monitor stream.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureRequest {
    fps: u8,
    region: Region,
    output: Option<String>,
    restore_token: Option<SecretString>,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum CaptureError {
    #[error("sampling rate {0} is outside 1..=10 fps")]
    InvalidFps(u8),
    #[error("capture region is invalid: {0}")]
    InvalidRegion(String),
    #[error("capture backend is unavailable: {0}")]
    Unavailable(String),
    #[error("capture permission was denied or dismissed: {0}")]
    PermissionDenied(String),
    #[error("the stored capture token was rejected; grant capture again")]
    RestoreTokenRejected,
    #[error("the stored capture grant did not restore in time; grant capture again")]
    RestoreTimedOut,
    #[error("capture start was cancelled")]
    Cancelled,
    #[error("the portal captured {captured} but the configured monitor is {expected}")]
    WrongOutput { captured: String, expected: String },
    #[error("capture session ended: {0}")]
    Ended(String),
    #[error("capture backend failed: {0}")]
    Backend(String),
}

impl CaptureRequest {
    pub fn new(fps: u8, region: Region) -> Result<Self, CaptureError> {
        if !(1..=10).contains(&fps) {
            return Err(CaptureError::InvalidFps(fps));
        }
        Ok(Self {
            fps,
            region,
            output: None,
            restore_token: None,
        })
    }

    pub fn with_output(mut self, output: impl Into<String>) -> Self {
        self.output = Some(output.into());
        self
    }

    pub fn with_restore_token(mut self, token: impl Into<String>) -> Self {
        self.restore_token = Some(SecretString::new(token));
        self
    }

    pub fn fps(&self) -> u8 {
        self.fps
    }

    pub fn region(&self) -> Region {
        self.region.clone()
    }

    pub fn output(&self) -> Option<&str> {
        self.output.as_deref()
    }

    pub fn restore_token(&self) -> Option<&SecretString> {
        self.restore_token.as_ref()
    }
}

/// Geometry and token information reported by a started capture session.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureInfo {
    stream_width: u32,
    stream_height: u32,
    /// Pixel rectangle the source already cropped to, relative to the stream.
    /// `None` means frames cover the whole stream.
    frame_crop: Option<PixelRect>,
    mapping: Option<String>,
    restore_token: Option<SecretString>,
}

impl CaptureInfo {
    pub fn new(
        stream_width: u32,
        stream_height: u32,
        mapping: Option<String>,
        restore_token: Option<SecretString>,
    ) -> Self {
        Self {
            stream_width,
            stream_height,
            frame_crop: None,
            mapping,
            restore_token,
        }
    }

    pub fn with_frame_crop(mut self, crop: PixelRect) -> Self {
        self.frame_crop = Some(crop);
        self
    }

    pub fn frame_crop(&self) -> Option<PixelRect> {
        self.frame_crop
    }

    pub fn frame_width(&self) -> u32 {
        self.frame_crop
            .map_or(self.stream_width, |crop| crop.width())
    }

    pub fn frame_height(&self) -> u32 {
        self.frame_crop
            .map_or(self.stream_height, |crop| crop.height())
    }

    pub fn stream_width(&self) -> u32 {
        self.stream_width
    }

    pub fn stream_height(&self) -> u32 {
        self.stream_height
    }

    pub fn mapping(&self) -> Option<&str> {
        self.mapping.as_deref()
    }

    pub fn restore_token(&self) -> Option<&SecretString> {
        self.restore_token.as_ref()
    }
}

/// A latest-frame-only stream. Consumers must never see a queue of stale
/// frames; a slow consumer simply misses intermediate frames.
pub trait FrameSource: Send {
    fn info(&self) -> &CaptureInfo;

    /// Returns the most recent frame, or `None` if no new frame has arrived.
    fn latest(&mut self) -> Option<Frame>;

    /// True after the stream ends, the portal session closes, or the monitor
    /// disconnects.
    fn is_ended(&self) -> bool;

    /// Human-readable reason for the end, when the backend knows one.
    fn ended_reason(&self) -> Option<String> {
        None
    }
}

/// A capture backend selected by the capability probe.
pub trait CaptureBackend: Send {
    fn name(&self) -> &'static str;

    /// Installs the runtime wake used for new frames and stream end.
    fn set_wake(&mut self, _wake: Wake) {}

    fn start(&mut self, request: CaptureRequest) -> Result<Box<dyn FrameSource>, CaptureError>;

    fn stop(&mut self);
}
