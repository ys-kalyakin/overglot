use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{PixelRect, Rgba, Wake};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayPlacement {
    #[default]
    Below,
    Above,
    /// Centered on the captured subtitle region; the panel may cover it.
    Overlay,
    /// Positioned at an absolute logical output coordinate.
    Manual,
}

/// How the overlay presents recognized text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayMode {
    /// One panel with history, pacing, and placeholders.
    #[default]
    Panel,
    /// Opaque translated blocks at their recognized source positions.
    #[serde(rename = "in_place")]
    InPlace,
}

impl OverlayMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Panel => "panel",
            Self::InPlace => "in_place",
        }
    }
}

/// How nearby OCR lines become one in-place display block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InPlaceGrouping {
    /// Merge any vertically adjacent lines.
    Nearby,
    /// Merge only lines that sit on the same visible background plate.
    Background,
}

impl Default for InPlaceGrouping {
    fn default() -> Self {
        Self::Background
    }
}

impl InPlaceGrouping {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nearby => "nearby",
            Self::Background => "background",
        }
    }
}

/// Horizontal alignment of overlay text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}

impl OverlayPlacement {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Below => "below",
            Self::Above => "above",
            Self::Overlay => "overlay",
            Self::Manual => "manual",
        }
    }

    pub fn is_adjacent(self) -> bool {
        matches!(self, Self::Below | Self::Above)
    }
}

/// A manual top-left position in logical output pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualPosition {
    pub x: i32,
    pub y: i32,
}

/// The persisted overlay position. Placement and gap are game-profile owned;
/// the manual coordinate is kept even while another mode is selected so the
/// user can return to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayPosition {
    pub placement: OverlayPlacement,
    pub gap_px: i32,
    pub manual: Option<ManualPosition>,
}

impl Default for OverlayPosition {
    fn default() -> Self {
        Self {
            placement: OverlayPlacement::Below,
            gap_px: 24,
            manual: None,
        }
    }
}

impl OverlayPosition {
    pub fn validate(&self) -> Result<(), OverlayError> {
        if self.gap_px < 0 {
            return Err(OverlayError::InvalidStyle { field: "gap_px" });
        }
        if let Some(manual) = self.manual
            && (manual.x < 0 || manual.y < 0 || manual.x > 100_000 || manual.y > 100_000)
        {
            return Err(OverlayError::InvalidStyle {
                field: "manual_position",
            });
        }
        if self.placement == OverlayPlacement::Manual && self.manual.is_none() {
            return Err(OverlayError::InvalidStyle {
                field: "manual_position",
            });
        }
        Ok(())
    }
}

impl Serialize for OverlayPosition {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;

        let mut state = serializer.serialize_struct(
            "OverlayPosition",
            2 + usize::from(self.manual.is_some()) * 2,
        )?;
        state.serialize_field("placement", &self.placement)?;
        state.serialize_field("gap_px", &self.gap_px)?;
        if let Some(manual) = self.manual {
            state.serialize_field("manual_x", &manual.x)?;
            state.serialize_field("manual_y", &manual.y)?;
        }
        state.end()
    }
}

impl<'de> Deserialize<'de> for OverlayPosition {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(default)]
        struct RawPosition {
            placement: OverlayPlacement,
            gap_px: i32,
            manual_x: Option<i32>,
            manual_y: Option<i32>,
        }

        impl Default for RawPosition {
            fn default() -> Self {
                let position = OverlayPosition::default();
                Self {
                    placement: position.placement,
                    gap_px: position.gap_px,
                    manual_x: None,
                    manual_y: None,
                }
            }
        }

        let raw = RawPosition::deserialize(deserializer)?;
        let manual = match (raw.manual_x, raw.manual_y) {
            (Some(x), Some(y)) => Some(ManualPosition { x, y }),
            _ => None,
        };
        let placement = if raw.placement == OverlayPlacement::Manual && manual.is_none() {
            OverlayPlacement::Below
        } else {
            raw.placement
        };
        Ok(Self {
            placement,
            gap_px: raw.gap_px,
            manual,
        })
    }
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
/// One translated block placed at its recognized source rectangle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InPlaceBlock {
    text: String,
    rect: PixelRect,
}

impl InPlaceBlock {
    pub fn new(text: impl Into<String>, rect: PixelRect) -> Result<Self, OverlayError> {
        let text = text.into();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(OverlayError::InvalidContent { field: "text" });
        }
        Ok(Self {
            text: trimmed.to_owned(),
            rect,
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn rect(&self) -> PixelRect {
        self.rect
    }
}

/// Ordered in-place blocks, first in reading order. `previous` is the last
/// phrase, drawn faintly above the current block for a short while.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InPlaceContent {
    blocks: Vec<InPlaceBlock>,
    previous: Option<InPlaceBlock>,
    previous_alpha: Option<f32>,
}

impl InPlaceContent {
    pub fn new(blocks: Vec<InPlaceBlock>) -> Self {
        Self {
            blocks,
            previous: None,
            previous_alpha: None,
        }
    }

    pub fn with_previous(mut self, previous: InPlaceBlock) -> Self {
        self.previous = Some(previous);
        self
    }

    /// Absolute opacity for `previous`; `None` uses the configured style.
    pub fn with_previous_alpha(mut self, alpha: f32) -> Self {
        self.previous_alpha = Some(if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            0.0
        });
        self
    }

    pub fn blocks(&self) -> &[InPlaceBlock] {
        &self.blocks
    }

    pub fn previous(&self) -> Option<&InPlaceBlock> {
        self.previous.as_ref()
    }

    pub fn previous_alpha(&self) -> Option<f32> {
        self.previous_alpha
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn len(&self) -> usize {
        self.blocks.len()
    }
}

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
    pub font_size: f32,
    /// Installed font family used for overlay text. `None` selects the system
    /// sans-serif default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Horizontal alignment shared by panel lines and in-place cards.
    #[serde(default)]
    pub text_align: TextAlign,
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
            font_size: 28.0,
            font_family: None,
            text_align: TextAlign::Left,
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
    position: OverlayPosition,
    mode: OverlayMode,
}

impl OverlayRequest {
    pub fn new(
        output: OutputInfo,
        avoid_region: PixelRect,
        style: OverlayStyle,
        position: OverlayPosition,
    ) -> Result<Self, OverlayError> {
        Self::new_with_mode(output, avoid_region, style, position, OverlayMode::Panel)
    }

    pub fn new_with_mode(
        output: OutputInfo,
        avoid_region: PixelRect,
        style: OverlayStyle,
        position: OverlayPosition,
        mode: OverlayMode,
    ) -> Result<Self, OverlayError> {
        style.validate()?;
        position.validate()?;
        if avoid_region.right() > output.logical_width()
            || avoid_region.bottom() > output.logical_height()
        {
            return Err(OverlayError::InvalidRegion);
        }
        Ok(Self {
            output,
            avoid_region,
            style,
            position,
            mode,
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

    pub fn position(&self) -> OverlayPosition {
        self.position
    }

    pub fn mode(&self) -> OverlayMode {
        self.mode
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
    #[error("overlay content field {field} is invalid")]
    InvalidContent { field: &'static str },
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

    /// Replaces the surface content with positioned opaque cards. Backends
    /// that only implement the panel layout reject this without affecting the
    /// active panel.
    fn show_in_place(&mut self, content: &InPlaceContent) -> Result<(), OverlayError> {
        let _ = content;
        Err(OverlayError::Unavailable(
            "in-place overlay is not supported".into(),
        ))
    }

    fn hide(&mut self) -> Result<(), OverlayError>;
    fn destroy(&mut self);

    /// Marks whether the next surface must wait for compositor capture
    /// exclusion before drawing. Backends that cannot exclude surfaces may
    /// return an error when `required` is true.
    fn require_capture_exclusion(&mut self, required: bool) -> Result<(), OverlayError> {
        let _ = required;
        Ok(())
    }

    /// Releases a pending first draw after capture exclusion is confirmed.
    fn confirm_capture_exclusion(&mut self) -> Result<(), OverlayError> {
        Ok(())
    }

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

    /// Installs the runtime wake used for render, failure, and superseded events.
    fn set_wake(&mut self, _wake: Wake) {}

    fn create(&mut self, request: OverlayRequest) -> Result<Box<dyn OverlayHandle>, OverlayError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_place_grouping_defaults_to_background() {
        assert_eq!(InPlaceGrouping::default(), InPlaceGrouping::Background);
        assert_eq!(InPlaceGrouping::default().as_str(), "background");
        assert_eq!(InPlaceGrouping::Nearby.as_str(), "nearby");
    }

    #[test]
    fn in_place_grouping_parses_lowercase_names() {
        assert_eq!(
            serde_json::from_str::<InPlaceGrouping>("\"nearby\"").unwrap(),
            InPlaceGrouping::Nearby
        );
        assert_eq!(
            serde_json::from_str::<InPlaceGrouping>("\"background\"").unwrap(),
            InPlaceGrouping::Background
        );
    }

    #[test]
    fn text_align_defaults_to_left_and_parses_lowercase_names() {
        assert_eq!(TextAlign::default(), TextAlign::Left);
        assert_eq!(TextAlign::default().as_str(), "left");
        assert_eq!(
            serde_json::from_str::<TextAlign>("\"center\"").unwrap(),
            TextAlign::Center
        );
        assert_eq!(
            serde_json::from_str::<TextAlign>("\"right\"").unwrap(),
            TextAlign::Right
        );
    }

    #[test]
    fn overlay_style_accepts_a_missing_text_align() {
        let mut value = serde_json::to_value(OverlayStyle::default()).unwrap();
        assert_eq!(value["text_align"], "left");
        value.as_object_mut().unwrap().remove("text_align");
        let parsed: OverlayStyle = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.text_align, TextAlign::Left);
    }

    #[test]
    fn overlay_position_serializes_manual_coordinates_flat() {
        let position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 40,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        };
        let json = serde_json::to_value(position).unwrap();
        assert_eq!(json["placement"], "manual");
        assert_eq!(json["gap_px"], 40);
        assert_eq!(json["manual_x"], 320);
        assert_eq!(json["manual_y"], 640);
        let parsed: OverlayPosition = serde_json::from_value(json).unwrap();
        assert_eq!(parsed, position);
    }

    #[test]
    fn manual_without_coordinates_falls_back_to_below() {
        let parsed: OverlayPosition =
            serde_json::from_value(serde_json::json!({ "placement": "manual" })).unwrap();
        assert_eq!(parsed.placement, OverlayPlacement::Below);
        assert_eq!(parsed.manual, None);
        assert_eq!(parsed.gap_px, 24);
    }

    #[test]
    fn overlay_position_validation_rejects_invalid_values() {
        let mut position = OverlayPosition::default();
        assert_eq!(position.validate(), Ok(()));

        position.gap_px = -1;
        assert_eq!(
            position.validate(),
            Err(OverlayError::InvalidStyle { field: "gap_px" })
        );

        position.gap_px = 24;
        position.manual = Some(ManualPosition { x: -1, y: 0 });
        assert_eq!(
            position.validate(),
            Err(OverlayError::InvalidStyle {
                field: "manual_position"
            })
        );

        position.manual = None;
        position.placement = OverlayPlacement::Manual;
        assert_eq!(
            position.validate(),
            Err(OverlayError::InvalidStyle {
                field: "manual_position"
            })
        );
    }

    #[test]
    fn overlay_request_defaults_to_panel_and_accepts_in_place() {
        let output = OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let region = PixelRect::new(100, 100, 800, 100).unwrap();
        let panel = OverlayRequest::new(
            output.clone(),
            region,
            OverlayStyle::default(),
            OverlayPosition::default(),
        )
        .unwrap();
        assert_eq!(panel.mode(), OverlayMode::Panel);

        let in_place = OverlayRequest::new_with_mode(
            output,
            region,
            OverlayStyle::default(),
            OverlayPosition::default(),
            OverlayMode::InPlace,
        )
        .unwrap();
        assert_eq!(in_place.mode(), OverlayMode::InPlace);
    }

    #[test]
    fn panel_entry_preserves_physical_line_breaks() {
        let entry = PanelEntry::current("First physical line\nSecond physical line");
        assert_eq!(entry.text(), "First physical line\nSecond physical line");
        let content = PanelContent::new(vec![entry]);
        assert_eq!(
            content.current().map(PanelEntry::text),
            Some("First physical line\nSecond physical line")
        );
    }
}
