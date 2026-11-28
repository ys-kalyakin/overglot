use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{PixelRect, Rgba};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayPlacement {
    #[default]
    Below,
    Above,
}

/// How the panel advances when new subtitle lines appear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdvanceMode {
    /// The game advances on its own; history eviction enforces a minimum
    /// visible time and lines wait in a bounded queue.
    #[default]
    Auto,
    /// The game waits for the player; the panel advances with the source and
    /// does not force a minimum visible time.
    Manual,
}

impl AdvanceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
        }
    }
}

/// How the game reveals subtitle text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextRevealMode {
    /// The game types the line out or reveals it in growing pieces.
    #[default]
    Typewriter,
    /// The game shows the complete line at once.
    Instant,
}

impl TextRevealMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Typewriter => "typewriter",
            Self::Instant => "instant",
        }
    }

    pub fn effective_settle_ms(self, configured_ms: u64) -> u64 {
        match self {
            Self::Typewriter => configured_ms,
            Self::Instant => 0,
        }
    }

    pub fn effective_growth_settle_ms(self, configured_ms: u64) -> u64 {
        match self {
            Self::Typewriter => configured_ms,
            Self::Instant => 0,
        }
    }
}

/// What a slot shows while its translation is still pending.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaceholderMode {
    /// Show the recognized source text, dimmed.
    #[default]
    Source,
    /// Show an ellipsis.
    Dots,
    /// Show nothing; the slot stays reserved but blank.
    None,
}

impl PlaceholderMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Dots => "dots",
            Self::None => "none",
        }
    }
}

/// The role of one entry in the fixed dialogue panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelEntryKind {
    /// The newest line in the panel.
    Current,
    /// An older line kept above the current line.
    Previous,
    /// A recognized line whose translation has not arrived yet.
    Pending,
}

/// One line rendered into a fixed panel slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelEntry {
    text: String,
    kind: PanelEntryKind,
    placeholder: bool,
}

impl PanelEntry {
    pub fn new(text: impl Into<String>, kind: PanelEntryKind, placeholder: bool) -> Self {
        Self {
            text: text.into(),
            kind,
            placeholder,
        }
    }

    pub fn current(text: impl Into<String>) -> Self {
        Self::new(text, PanelEntryKind::Current, false)
    }

    pub fn previous(text: impl Into<String>) -> Self {
        Self::new(text, PanelEntryKind::Previous, false)
    }

    pub fn pending(text: impl Into<String>) -> Self {
        Self::new(text, PanelEntryKind::Pending, true)
    }

    /// Partial translation text shown while a streamed response is still
    /// arriving. It uses the pending dim factor but is never replaced by the
    /// source placeholder mode.
    pub fn provisional(text: impl Into<String>) -> Self {
        Self::new(text, PanelEntryKind::Pending, false)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn kind(&self) -> PanelEntryKind {
        self.kind
    }

    pub fn is_placeholder(&self) -> bool {
        self.placeholder
    }
}

/// Ordered panel content, oldest entry first and newest entry last.
///
/// The overlay maps the newest entry to the bottom slot and fills older
/// entries upward. An entry with empty text still occupies its slot, so a
/// blank pending placeholder never shifts the lines above it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanelContent {
    entries: Vec<PanelEntry>,
}

impl PanelContent {
    pub fn new(entries: Vec<PanelEntry>) -> Self {
        Self { entries }
    }

    pub fn entries(&self) -> &[PanelEntry] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn current(&self) -> Option<&PanelEntry> {
        self.entries.last()
    }
}

/// The output the overlay is placed on, in logical coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputInfo {
    name: String,
    logical_width: u32,
    logical_height: u32,
    scale_factor: f64,
}

impl OutputInfo {
    pub fn new(
        name: impl Into<String>,
        logical_width: u32,
        logical_height: u32,
        scale_factor: f64,
    ) -> Result<Self, OverlayError> {
        let name = name.into();
        let name = name.trim();
        if name.is_empty() {
            return Err(OverlayError::InvalidOutput);
        }
        if logical_width == 0 || logical_height == 0 {
            return Err(OverlayError::InvalidOutput);
        }
        if !scale_factor.is_finite() || scale_factor <= 0.0 {
            return Err(OverlayError::InvalidOutput);
        }
        Ok(Self {
            name: name.to_owned(),
            logical_width,
            logical_height,
            scale_factor,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn logical_width(&self) -> u32 {
        self.logical_width
    }

    pub fn logical_height(&self) -> u32 {
        self.logical_height
    }

    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }
}

/// Persistent overlay appearance. The panel geometry is derived from these
/// fields, so content changes never resize or move the surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OverlayStyle {
    pub placement: OverlayPlacement,
    pub gap_px: i32,
    pub font_size: f32,
    /// Installed font family used for overlay text. `None` selects the system
    /// sans-serif default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    pub max_width_px: u32,
    /// Previous lines kept above the current line. Total slots are
    /// `history_slots + 1`.
    pub history_slots: u32,
    /// Maximum text lines per slot.
    pub slot_lines: u32,
    /// Opacity applied to previous lines.
    pub previous_alpha: f32,
    pub placeholder: PlaceholderMode,
    pub padding: f32,
    pub corner_radius: f32,
    pub text_color: Rgba,
    pub background: Rgba,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self {
            placement: OverlayPlacement::Below,
            gap_px: 24,
            font_size: 28.0,
            font_family: None,
            max_width_px: 900,
            history_slots: 2,
            slot_lines: 2,
            previous_alpha: 0.5,
            placeholder: PlaceholderMode::Source,
            padding: 12.0,
            corner_radius: 8.0,
            text_color: Rgba([255, 255, 255, 255]),
            background: Rgba([0, 0, 0, 176]),
        }
    }
}

impl OverlayStyle {
    pub fn validate(&self) -> Result<(), OverlayError> {
        if self.gap_px < 0 {
            return Err(OverlayError::InvalidStyle { field: "gap_px" });
        }
        if !self.font_size.is_finite() || self.font_size <= 0.0 {
            return Err(OverlayError::InvalidStyle { field: "font_size" });
        }
        if let Some(font_family) = &self.font_family
            && (font_family.trim().is_empty()
                || font_family.chars().count() > 128
                || font_family.chars().any(char::is_control))
        {
            return Err(OverlayError::InvalidStyle {
                field: "font_family",
            });
        }
        if self.max_width_px == 0 {
            return Err(OverlayError::InvalidStyle {
                field: "max_width_px",
            });
        }
        if self.history_slots > 4 {
            return Err(OverlayError::InvalidStyle {
                field: "history_slots",
            });
        }
        if !(1..=4).contains(&self.slot_lines) {
            return Err(OverlayError::InvalidStyle {
                field: "slot_lines",
            });
        }
        if !self.previous_alpha.is_finite() || !(0.0..=1.0).contains(&self.previous_alpha) {
            return Err(OverlayError::InvalidStyle {
                field: "previous_alpha",
            });
        }
        if !self.padding.is_finite() || self.padding < 0.0 {
            return Err(OverlayError::InvalidStyle { field: "padding" });
        }
        if !self.corner_radius.is_finite() || self.corner_radius < 0.0 {
            return Err(OverlayError::InvalidStyle {
                field: "corner_radius",
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayRequest {
    output: OutputInfo,
    avoid_region: PixelRect,
    style: OverlayStyle,
}

impl OverlayRequest {
    pub fn new(
        output: OutputInfo,
        avoid_region: PixelRect,
        style: OverlayStyle,
    ) -> Result<Self, OverlayError> {
        style.validate()?;
        if avoid_region.right() > output.logical_width()
            || avoid_region.bottom() > output.logical_height()
        {
            return Err(OverlayError::InvalidRegion);
        }
        Ok(Self {
            output,
            avoid_region,
            style,
        })
    }

    pub fn output(&self) -> &OutputInfo {
        &self.output
    }

    pub fn avoid_region(&self) -> PixelRect {
        self.avoid_region
    }

    pub fn style(&self) -> &OverlayStyle {
        &self.style
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum OverlayError {
    #[error("overlay output is invalid")]
    InvalidOutput,
    #[error("overlay region is outside the output")]
    InvalidRegion,
    #[error("overlay style field {field} is invalid")]
    InvalidStyle { field: &'static str },
    #[error("overlay backend is unavailable: {0}")]
    Unavailable(String),
    #[error("overlay placement failed: {0}")]
    Placement(String),
    #[error("overlay rendering failed: {0}")]
    Render(String),
}

/// Asynchronous overlay activity reported after an update is accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverlayEvent {
    /// A panel finished rendering into the surface.
    Rendered { duration_ms: u64 },
    /// One or more accepted panels were discarded before rendering because a
    /// newer panel superseded them.
    Superseded { count: u64 },
    /// Rendering or committing a panel failed.
    Failed(OverlayError),
}

/// A created overlay surface. `show` replaces the panel content without
/// changing the surface geometry, `hide` removes it, and `destroy` releases
/// the surface.
pub trait OverlayHandle: Send {
    fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError>;
    fn hide(&mut self) -> Result<(), OverlayError>;
    fn destroy(&mut self);

    /// Drains one pending asynchronous event. Content updates are accepted
    /// without waiting for rendering, so render results and failures arrive
    /// here instead of through `show`.
    fn poll_event(&mut self) -> Option<OverlayEvent> {
        None
    }
}

/// An overlay backend selected by the capability probe.
pub trait OverlayBackend: Send {
    fn name(&self) -> &'static str;

    fn create(&mut self, request: OverlayRequest) -> Result<Box<dyn OverlayHandle>, OverlayError>;
}
