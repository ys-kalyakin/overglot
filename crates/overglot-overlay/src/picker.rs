//! Fullscreen subtitle-region picker.
//!
//! The picker presents a transparent layer-shell surface over the live game
//! output, dims everything outside the selection, and turns pointer and
//! keyboard input into a normalized [`Region`]. It never needs a captured
//! frame, an active portal session, or the settings window.
//!
//! [`SelectionState`] and [`PointerMapper`] are pure and cover the geometry and
//! input rules; the Wayland session in this module only wires events to them.

use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::Duration,
};

use overglot_core::{Cutout, CutoutError, GeometryError, OutputInfo, Region, Wake, WakingSender};
use overglot_i18n::{Key, Language};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopSignal,
            channel::{Event as ChannelEvent, Sender, channel},
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{
        Shm, ShmHandler,
        slot::{Buffer, SlotPool},
    },
};
use thiserror::Error;
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum PickerError {
    #[error("on-screen region selection is unavailable: {0}")]
    Unavailable(String),
    #[error("region selection needs a positive validation size")]
    InvalidValidationSize,
    #[error("draw a rectangle over the subtitle area first")]
    EmptySelection,
    #[error("the region is smaller than the minimum {min_width}x{min_height} px")]
    TooSmall { min_width: u32, min_height: u32 },
    #[error("the region is outside the output: {0}")]
    OutOfBounds(String),
    #[error("on-screen region picker could not draw: {0}")]
    Render(String),
}

/// The result of one picker session.
#[derive(Clone, Debug, PartialEq)]
pub enum PickerOutcome {
    Confirmed(Region),
    Cancelled,
}

impl PickerOutcome {
    pub fn region(&self) -> Option<Region> {
        match self {
            Self::Confirmed(region) => Some(region.clone()),
            Self::Cancelled => None,
        }
    }

    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }
}

/// Everything a picker session needs before it can create a surface.
#[derive(Clone, Debug, PartialEq)]
pub struct PickerRequest {
    output: OutputInfo,
    previous: Region,
    validation_width: u32,
    validation_height: u32,
    language: Language,
}

impl PickerRequest {
    pub fn new(
        output: OutputInfo,
        previous: Region,
        validation_width: u32,
        validation_height: u32,
    ) -> Result<Self, PickerError> {
        if validation_width == 0 || validation_height == 0 {
            return Err(PickerError::InvalidValidationSize);
        }
        Ok(Self {
            output,
            previous,
            validation_width,
            validation_height,
            language: Language::Russian,
        })
    }

    /// Sets the language used for the instruction banner.
    pub fn with_language(mut self, language: Language) -> Self {
        self.language = language;
        self
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn output(&self) -> &OutputInfo {
        &self.output
    }

    pub fn previous(&self) -> Region {
        self.previous.clone()
    }

    pub fn validation_size(&self) -> (u32, u32) {
        (self.validation_width, self.validation_height)
    }

    pub fn state(&self) -> SelectionState {
        SelectionState::new(
            self.previous.clone(),
            self.validation_width,
            self.validation_height,
        )
    }
}

/// Maps pointer positions in logical surface pixels to normalized `0..=1`
/// coordinates. Resizing the surface never touches an existing draft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerMapper {
    width: u32,
    height: u32,
}

impl PointerMapper {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width: width.max(1),
            height: height.max(1),
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
    }

    pub fn normalize(&self, x: f64, y: f64) -> (f64, f64) {
        (
            clamp_unit(x / f64::from(self.width)),
            clamp_unit(y / f64::from(self.height)),
        )
    }
}

/// The drag/confirm/cancel state machine. Every coordinate it stores is a
/// fraction of the output, so a configure event with a new size does not
/// invalidate the draft or the saved region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode {
    Region,
    Cutout,
}

#[derive(Clone, Debug)]
pub struct SelectionState {
    previous: Region,
    validation_width: u32,
    validation_height: u32,
    shift: bool,
    start: Option<(f64, f64)>,
    mode: Option<DragMode>,
    draft: Option<Region>,
    preview_cutout: Option<Cutout>,
    message: Option<String>,
}

impl SelectionState {
    pub fn new(previous: Region, validation_width: u32, validation_height: u32) -> Self {
        Self {
            previous,
            validation_width,
            validation_height,
            shift: false,
            start: None,
            mode: None,
            draft: None,
            preview_cutout: None,
            message: None,
        }
    }

    pub fn previous(&self) -> Region {
        self.previous.clone()
    }

    pub fn draft(&self) -> Option<Region> {
        self.draft.clone()
    }

    pub fn preview_cutout(&self) -> Option<Cutout> {
        self.preview_cutout
    }

    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    pub fn is_dragging(&self) -> bool {
        self.start.is_some()
    }

    pub fn set_shift(&mut self, shift: bool) {
        self.shift = shift;
    }

    pub fn shift(&self) -> bool {
        self.shift
    }

    pub fn begin(&mut self, x: f64, y: f64) {
        self.message = None;
        self.preview_cutout = None;
        self.mode = Some(if self.shift {
            DragMode::Cutout
        } else {
            DragMode::Region
        });
        self.start = Some((clamp_unit(x), clamp_unit(y)));
    }

    pub fn drag(&mut self, x: f64, y: f64) {
        let Some((start_x, start_y)) = self.start else {
            return;
        };
        let end_x = clamp_unit(x);
        let end_y = clamp_unit(y);
        let left = start_x.min(end_x);
        let top = start_y.min(end_y);
        let right = start_x.max(end_x);
        let bottom = start_y.max(end_y);
        match self.mode {
            Some(DragMode::Region) => {
                let width = quantize(right - left).min(1.0 - left);
                let height = quantize(bottom - top).min(1.0 - top);
                if width <= f64::EPSILON || height <= f64::EPSILON {
                    self.draft = None;
                    return;
                }
                self.draft = Region::new(left, top, width, height).ok();
                self.preview_cutout = None;
            }
            Some(DragMode::Cutout) => {
                let base = self.draft.as_ref().unwrap_or(&self.previous);
                self.preview_cutout = clip_cutout(base, left, top, right, bottom);
            }
            None => {}
        }
    }

    pub fn end(&mut self) {
        if self.mode == Some(DragMode::Cutout) {
            match self.preview_cutout.take() {
                Some(cutout) => {
                    let mut candidate = self.draft.clone().unwrap_or_else(|| self.previous.clone());
                    match candidate.add_cutout(cutout) {
                        Ok(()) => {
                            self.draft = Some(candidate);
                            self.message = None;
                        }
                        Err(error) => self.message = Some(error.to_string()),
                    }
                }
                None => self.message = Some(CutoutError::DetachedFromEdge.to_string()),
            }
        }
        self.start = None;
        self.mode = None;
        self.preview_cutout = None;
    }

    pub fn confirm(&mut self) -> Result<Region, PickerError> {
        let Some(draft) = self.draft.clone() else {
            let error = PickerError::EmptySelection;
            self.message = Some(error.to_string());
            return Err(error);
        };
        match draft.to_pixel_rect(self.validation_width, self.validation_height) {
            Ok(_) => {
                self.previous = draft.clone();
                self.draft = None;
                self.start = None;
                self.mode = None;
                self.preview_cutout = None;
                self.message = None;
                Ok(draft)
            }
            Err(GeometryError::TooSmall {
                min_width,
                min_height,
            }) => {
                let error = PickerError::TooSmall {
                    min_width,
                    min_height,
                };
                self.message = Some(error.to_string());
                Err(error)
            }
            Err(error) => {
                let error = PickerError::OutOfBounds(error.to_string());
                self.message = Some(error.to_string());
                Err(error)
            }
        }
    }

    pub fn cancel(&mut self) -> Region {
        self.start = None;
        self.mode = None;
        self.preview_cutout = None;
        self.draft = None;
        self.message = None;
        self.previous.clone()
    }
}

fn clip_cutout(base: &Region, left: f64, top: f64, right: f64, bottom: f64) -> Option<Cutout> {
    let left = quantize(left.max(base.x()));
    let top = quantize(top.max(base.y()));
    let right = quantize(right.min(base.x() + base.width()));
    let bottom = quantize(bottom.min(base.y() + base.height()));
    if right <= left || bottom <= top {
        return None;
    }
    Cutout::new(left, top, quantize(right - left), quantize(bottom - top)).ok()
}

fn clamp_unit(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

fn quantize(value: f64) -> f64 {
    (value * 1_000_000.0).round() / 1_000_000.0
}

/// Keyboard shortcuts the picker understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerKey {
    Confirm,
    Cancel,
}

pub fn key_action(keysym: Keysym) -> Option<PickerKey> {
    match keysym {
        Keysym::Return | Keysym::KP_Enter => Some(PickerKey::Confirm),
        Keysym::Escape => Some(PickerKey::Cancel),
        _ => None,
    }
}

pub const DOUBLE_CLICK_MS: u32 = 400;
pub const DOUBLE_CLICK_DISTANCE: f64 = 0.01;

/// Tracks left-button presses so a double-click can confirm the current
/// draft. A triple-click does not confirm again.
#[derive(Clone, Debug, Default)]
pub struct ClickTracker {
    last: Option<(u32, f64, f64)>,
}

impl ClickTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.last = None;
    }

    pub fn register(&mut self, time_ms: u32, x: f64, y: f64) -> bool {
        let double = self.last.is_some_and(|(last_time, last_x, last_y)| {
            let elapsed = time_ms.wrapping_sub(last_time);
            let dx = x - last_x;
            let dy = y - last_y;
            elapsed <= DOUBLE_CLICK_MS && dx * dx + dy * dy <= DOUBLE_CLICK_DISTANCE.powi(2)
        });
        if double {
            self.last = None;
        } else {
            self.last = Some((time_ms, x, y));
        }
        double
    }
}

/// Opacity of the dim layer outside the selection.
pub const DIM_ALPHA: u8 = 140;

/// Premultiplied ARGB word for the dim layer.
const DIM_WORD: u32 = u32::from_ne_bytes([0, 0, 0, DIM_ALPHA]);
const WHITE_WORD: u32 = u32::from_ne_bytes([255, 255, 255, 255]);
const YELLOW_WORD: u32 = u32::from_ne_bytes([0, 210, 255, 255]);
const RED_WORD: u32 = u32::from_ne_bytes([0, 0, 255, 255]);

/// Banner text shown while the user is choosing a rectangle.
pub fn picker_instruction(language: Language) -> &'static str {
    Key::PickerInstructionBanner.text(language)
}

/// A rendered fullscreen picker buffer in premultiplied ARGB8888 words.
///
/// The words are stored in the native-endian `wl_shm` layout (on the target
/// little-endian machine: bytes `B, G, R, A`), so the shared-memory copy is a
/// plain `memcpy` rather than a per-pixel swizzle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl PickerFrame {
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y * self.width + x) as usize;
        Some(self.pixels[index].to_ne_bytes())
    }
}

/// Physical buffer size for a logical layer surface.
pub fn physical_size(logical_width: u32, logical_height: u32, scale: u32) -> (u32, u32) {
    let scale = u64::from(scale.max(1));
    let width = (u64::from(logical_width) * scale).min(u64::from(u32::MAX)) as u32;
    let height = (u64::from(logical_height) * scale).min(u64::from(u32::MAX)) as u32;
    (width.max(1), height.max(1))
}

/// Renders the dim layer, the selection hole, cutouts, both outlines, and the
/// instruction banner. The caller owns the [`TextRenderer`] cache.
pub fn render_picker_frame(
    width: u32,
    height: u32,
    scale: u32,
    previous: Region,
    draft: Option<Region>,
    preview_cutout: Option<Cutout>,
    message: Option<&str>,
    language: Language,
    renderer: &mut crate::layout::TextRenderer,
) -> PickerFrame {
    let mut frame = PickerFrame {
        width,
        height,
        pixels: Vec::new(),
    };
    render_picker_frame_into(
        &mut frame,
        scale,
        previous,
        draft,
        preview_cutout,
        message,
        language,
        renderer,
    );
    frame
}

/// Renders into a reusable buffer. The allocator is touched only when the
/// surface size changes, not on every pointer motion.
#[allow(clippy::too_many_arguments)]
pub fn render_picker_frame_into(
    frame: &mut PickerFrame,
    scale: u32,
    previous: Region,
    draft: Option<Region>,
    preview_cutout: Option<Cutout>,
    message: Option<&str>,
    language: Language,
    renderer: &mut crate::layout::TextRenderer,
) {
    let text = message.unwrap_or_else(|| picker_instruction(language));
    let banner = render_banner(text, frame.width, scale, renderer);
    render_picker_frame_into_with_banner(
        frame,
        scale,
        previous,
        draft,
        preview_cutout,
        banner.as_ref(),
    );
}

/// Renders the dim layer and selection into a reusable buffer using a banner
/// that the caller may cache across pointer events.
pub fn render_picker_frame_into_with_banner(
    frame: &mut PickerFrame,
    scale: u32,
    previous: Region,
    draft: Option<Region>,
    preview_cutout: Option<Cutout>,
    banner: Option<&crate::layout::RenderedOverlay>,
) {
    if frame.width == 0 || frame.height == 0 {
        frame.pixels.clear();
        return;
    }
    let needed = (frame.width as usize * frame.height as usize).max(1);
    if frame.pixels.len() != needed {
        frame.pixels.resize(needed, 0);
    }
    frame.pixels.fill(DIM_WORD);

    let scale = scale.max(1);
    let active = draft.as_ref().unwrap_or(&previous);
    if let Some(box_) = region_box(active, frame.width, frame.height) {
        fill_box(frame, box_, 0);
    }

    let cutouts = active.cutouts();
    for cutout in cutouts {
        if let Some(box_) = cutout_box(*cutout, frame.width, frame.height) {
            fill_box(frame, box_, DIM_WORD);
        }
    }

    if let Some(banner) = banner {
        blit_banner(frame, scale, banner);
    }

    if let Some(box_) = region_box(&previous, frame.width, frame.height) {
        stroke_box(frame, box_, scale, WHITE_WORD);
    }

    if let Some(draft) = draft.as_ref()
        && let Some(box_) = region_box(draft, frame.width, frame.height)
    {
        stroke_box(frame, box_, scale.saturating_mul(2), YELLOW_WORD);
    }

    for cutout in cutouts {
        if let Some(box_) = cutout_box(*cutout, frame.width, frame.height) {
            stroke_box(frame, box_, scale, RED_WORD);
        }
    }
    if let Some(cutout) = preview_cutout
        && let Some(box_) = cutout_box(cutout, frame.width, frame.height)
    {
        fill_box(frame, box_, DIM_WORD);
        stroke_box(frame, box_, scale, RED_WORD);
    }
}

fn banner_style(width: u32, scale: u32) -> overglot_core::OverlayStyle {
    use overglot_core::{OverlayStyle, Rgba};

    let scale_f = scale as f32;
    OverlayStyle {
        font_size: 20.0 * scale_f,
        max_width_px: width.min((720.0 * scale_f).round() as u32).max(1),
        history_slots: 0,
        slot_lines: 2,
        previous_alpha: 1.0,
        padding: 12.0 * scale_f,
        corner_radius: 8.0 * scale_f,
        text_color: Rgba([255, 255, 255, 255]),
        background: Rgba([0, 0, 0, 230]),
        ..OverlayStyle::default()
    }
}

fn render_banner(
    text: &str,
    width: u32,
    scale: u32,
    renderer: &mut crate::layout::TextRenderer,
) -> Option<crate::layout::RenderedOverlay> {
    let style = banner_style(width, scale.max(1));
    match renderer.render(text, &style, width) {
        Ok(banner) => Some(banner),
        Err(error) => {
            tracing::warn!(%error, "could not render the region-picker instruction banner");
            None
        }
    }
}

fn blit_banner(frame: &mut PickerFrame, scale: u32, banner: &crate::layout::RenderedOverlay) {
    let x = frame.width.saturating_sub(banner.width) / 2;
    let y = 32u32.saturating_mul(scale);
    blit_rgba(frame, x, y, &banner.pixels, banner.width, banner.height);
}

fn blit_rgba(
    frame: &mut PickerFrame,
    origin_x: u32,
    origin_y: u32,
    source: &[u8],
    source_width: u32,
    source_height: u32,
) {
    if source_width == 0 || source_height == 0 {
        return;
    }
    for y in 0..source_height {
        let destination_y = origin_y.saturating_add(y);
        if destination_y >= frame.height {
            break;
        }
        for x in 0..source_width {
            let destination_x = origin_x.saturating_add(x);
            if destination_x >= frame.width {
                break;
            }
            let source_index = ((y * source_width + x) * 4) as usize;
            let destination_index = (destination_y * frame.width + destination_x) as usize;
            let alpha = u32::from(source[source_index + 3]);
            let inverse = 255 - alpha;
            let destination = frame.pixels[destination_index].to_ne_bytes();
            let out = [
                (u32::from(source[source_index + 2]) + u32::from(destination[0]) * inverse / 255)
                    .min(255) as u8,
                (u32::from(source[source_index + 1]) + u32::from(destination[1]) * inverse / 255)
                    .min(255) as u8,
                (u32::from(source[source_index]) + u32::from(destination[2]) * inverse / 255)
                    .min(255) as u8,
                (alpha + u32::from(destination[3]) * inverse / 255).min(255) as u8,
            ];
            frame.pixels[destination_index] = u32::from_ne_bytes(out);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PixelBox {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

fn region_box(region: &Region, width: u32, height: u32) -> Option<PixelBox> {
    normalized_box(
        region.x(),
        region.y(),
        region.x() + region.width(),
        region.y() + region.height(),
        width,
        height,
    )
}

fn cutout_box(cutout: Cutout, width: u32, height: u32) -> Option<PixelBox> {
    normalized_box(
        cutout.x(),
        cutout.y(),
        cutout.right(),
        cutout.bottom(),
        width,
        height,
    )
}

fn normalized_box(
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    width: u32,
    height: u32,
) -> Option<PixelBox> {
    if width == 0 || height == 0 {
        return None;
    }
    let left = (left * f64::from(width))
        .round()
        .clamp(0.0, f64::from(width)) as u32;
    let top = (top * f64::from(height))
        .round()
        .clamp(0.0, f64::from(height)) as u32;
    let right = (right * f64::from(width))
        .round()
        .clamp(0.0, f64::from(width)) as u32;
    let bottom = (bottom * f64::from(height))
        .round()
        .clamp(0.0, f64::from(height)) as u32;
    if right <= left || bottom <= top {
        return None;
    }
    Some(PixelBox {
        left,
        top,
        right,
        bottom,
    })
}

fn fill_box(frame: &mut PickerFrame, box_: PixelBox, word: u32) {
    for y in box_.top..box_.bottom {
        let start = (y * frame.width + box_.left) as usize;
        let end = (y * frame.width + box_.right) as usize;
        frame.pixels[start..end].fill(word);
    }
}

fn stroke_box(frame: &mut PickerFrame, box_: PixelBox, thickness: u32, word: u32) {
    let thickness = thickness
        .max(1)
        .min((box_.right - box_.left).max(1))
        .min((box_.bottom - box_.top).max(1));
    let top = PixelBox {
        left: box_.left,
        top: box_.top,
        right: box_.right,
        bottom: (box_.top + thickness).min(box_.bottom),
    };
    let bottom = PixelBox {
        left: box_.left,
        top: box_.bottom.saturating_sub(thickness).max(box_.top),
        right: box_.right,
        bottom: box_.bottom,
    };
    let left = PixelBox {
        left: box_.left,
        top: (box_.top + thickness).min(box_.bottom),
        right: (box_.left + thickness).min(box_.right),
        bottom: box_.bottom.saturating_sub(thickness).max(box_.top),
    };
    let right = PixelBox {
        left: box_.right.saturating_sub(thickness).max(box_.left),
        top: (box_.top + thickness).min(box_.bottom),
        right: box_.right,
        bottom: box_.bottom.saturating_sub(thickness).max(box_.top),
    };
    fill_box(frame, top, word);
    fill_box(frame, bottom, word);
    fill_box(frame, left, word);
    fill_box(frame, right, word);
}

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

enum Command {
    Cancel,
    Shutdown,
}

/// A running on-screen picker. The session owns the Wayland thread; drop it
/// after receiving a result to release the surface and join the thread.
pub struct PickerSession {
    commands: Option<Sender<Command>>,
    result: Receiver<Result<PickerOutcome, PickerError>>,
    join: Option<JoinHandle<()>>,
    finished: bool,
}

impl PickerSession {
    pub fn start(request: PickerRequest) -> Result<Self, PickerError> {
        Self::start_with_wake(request, Wake::default())
    }

    pub fn start_with_wake(request: PickerRequest, wake: Wake) -> Result<Self, PickerError> {
        let (setup_tx, setup_rx) = mpsc::sync_channel(1);
        let (result_tx, result_rx) = mpsc::channel();
        let result_tx = WakingSender::new(result_tx, wake);
        let join = thread::Builder::new()
            .name("overglot-region-picker".into())
            .spawn(move || run_session(request, setup_tx, result_tx))
            .map_err(|error| {
                PickerError::Unavailable(format!("could not start the picker thread: {error}"))
            })?;

        match setup_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(commands)) => Ok(Self {
                commands: Some(commands),
                result: result_rx,
                join: Some(join),
                finished: false,
            }),
            Ok(Err(error)) => {
                let _ = join.join();
                Err(error)
            }
            Err(_) => {
                let _ = join.join();
                Err(PickerError::Unavailable(
                    "the picker did not become ready".into(),
                ))
            }
        }
    }

    pub fn try_result(&mut self) -> Option<Result<PickerOutcome, PickerError>> {
        if self.finished {
            return None;
        }
        match self.result.try_recv() {
            Ok(result) => {
                self.finished = true;
                Some(result)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.finished = true;
                Some(Err(PickerError::Unavailable(
                    "the picker thread ended unexpectedly".into(),
                )))
            }
        }
    }

    /// Blocks until the picker finishes. Used by the standalone CLI.
    pub fn wait(mut self) -> Result<PickerOutcome, PickerError> {
        let result = self
            .result
            .recv()
            .map_err(|_| PickerError::Unavailable("the picker thread ended unexpectedly".into()));
        self.finished = true;
        result?
    }

    pub fn cancel(&self) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(Command::Cancel);
        }
    }
}

impl Drop for PickerSession {
    fn drop(&mut self) {
        if !self.finished
            && let Some(commands) = self.commands.take()
        {
            let _ = commands.send(Command::Shutdown);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn run_session(
    request: PickerRequest,
    setup_tx: SyncSender<Result<Sender<Command>, PickerError>>,
    result_tx: WakingSender<Result<PickerOutcome, PickerError>>,
) {
    match setup(request, result_tx.clone()) {
        Ok((command_tx, mut event_loop, mut state)) => {
            if setup_tx.send(Ok(command_tx)).is_err() {
                return;
            }
            match event_loop.run(None, &mut state, |_| {}) {
                Ok(()) => {
                    if !state.finished {
                        state.finish(PickerOutcome::Cancelled);
                    }
                }
                Err(error) => {
                    if !state.finished {
                        let protocol = state
                            .connection
                            .protocol_error()
                            .map(|error| format!("; protocol error: {error:?}"))
                            .unwrap_or_default();
                        state.fail(PickerError::Unavailable(format!(
                            "the picker event loop failed: {error}{protocol}"
                        )));
                    }
                }
            }
        }
        Err(error) => {
            let _ = setup_tx.send(Err(error));
        }
    }
}

fn setup(
    request: PickerRequest,
    result_tx: WakingSender<Result<PickerOutcome, PickerError>>,
) -> Result<(Sender<Command>, EventLoop<'static, State>, State), PickerError> {
    let connection = Connection::connect_to_env()
        .map_err(|error| PickerError::Unavailable(format!("Wayland connection failed: {error}")))?;
    let (globals, mut event_queue) = registry_queue_init(&connection)
        .map_err(|error| PickerError::Unavailable(format!("Wayland registry failed: {error}")))?;
    let error_connection = connection.clone();
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|error| {
        PickerError::Unavailable(format!("wl_compositor is not available: {error}"))
    })?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|error| {
        PickerError::Unavailable(format!("zwlr_layer_shell_v1 is not available: {error}"))
    })?;
    let shm = Shm::bind(&globals, &qh)
        .map_err(|error| PickerError::Unavailable(format!("wl_shm is not available: {error}")))?;
    let pool = SlotPool::new(8 * 1024 * 1024, &shm)
        .map_err(|error| PickerError::Unavailable(format!("shared memory pool: {error}")))?;
    let event_loop = EventLoop::<State>::try_new()
        .map_err(|error| PickerError::Unavailable(format!("picker event loop: {error}")))?;
    let signal = event_loop.get_signal();

    let selection = SelectionState::new(
        request.previous(),
        request.validation_size().0,
        request.validation_size().1,
    );
    let scale = request.output().scale_factor().round().clamp(1.0, 4.0) as u32;
    let fallback_width = request.output().logical_width();
    let fallback_height = request.output().logical_height();
    let mut state = State {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        compositor,
        layer_shell,
        shm,
        pool,
        qh,
        output: None,
        output_name: request.output().name().to_owned(),
        fallback_width,
        fallback_height,
        seat: None,
        pointer: None,
        keyboard: None,
        layer: None,
        selection,
        language: request.language(),
        mapper: PointerMapper::new(1, 1),
        clicks: ClickTracker::new(),
        renderer: crate::layout::TextRenderer::new(),
        buffers: BufferSet::default(),
        frame: PickerFrame {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        },
        banner: None,
        banner_key: None,
        needs_redraw: false,
        logical_width: fallback_width,
        logical_height: fallback_height,
        scale,
        configured: false,
        finished: false,
        result_tx,
        signal,
        connection: error_connection,
    };
    // `SeatState::new` binds the seats that already exist, but SCTK only calls
    // `SeatHandler::new_seat` for seats that appear later. Record the initial
    // seat here so the readiness check does not reject a valid session.
    state.seat = state.seat_state.seats().next();

    event_queue
        .roundtrip(&mut state)
        .map_err(|error| PickerError::Unavailable(format!("Wayland roundtrip: {error}")))?;

    if state.seat.is_none() {
        return Err(PickerError::Unavailable(
            "the compositor advertised no seat".into(),
        ));
    }
    if state.pointer.is_none() {
        return Err(PickerError::Unavailable(
            "the seat does not provide a pointer".into(),
        ));
    }

    let mut found = None;
    for output in state.output_state.outputs() {
        if let Some(info) = state.output_state.info(&output)
            && info.name.as_deref() == Some(state.output_name.as_str())
        {
            found = Some(output);
            break;
        }
    }
    let output = found.ok_or_else(|| {
        PickerError::Unavailable(format!("output {} was not found", state.output_name))
    })?;
    state.output = Some(output.clone());

    let surface = state.compositor.create_surface(&state.qh);
    let layer = state.layer_shell.create_layer_surface(
        &state.qh,
        surface,
        Layer::Overlay,
        Some("overglot-picker"),
        Some(&output),
    );
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.set_exclusive_zone(-1);
    layer.set_size(0, 0);
    layer.commit();
    state.layer = Some(layer);
    tracing::info!(
        output = %state.output_name,
        width = fallback_width,
        height = fallback_height,
        scale,
        "picker surface committed"
    );

    let handle = event_loop.handle();
    WaylandSource::new(connection, event_queue)
        .insert(handle.clone())
        .map_err(|error| PickerError::Unavailable(format!("Wayland source: {error}")))?;
    let (command_tx, command_rx) = channel();
    handle
        .insert_source(command_rx, |event, _, state| {
            if let ChannelEvent::Msg(command) = event {
                state.handle_command(command);
            }
        })
        .map_err(|error| PickerError::Unavailable(format!("picker command source: {error}")))?;

    handle
        .insert_source(
            Timer::from_duration(Duration::from_millis(16)),
            |_deadline, _, state| {
                if state.needs_redraw && !state.finished {
                    state.redraw();
                }
                TimeoutAction::ToDuration(Duration::from_millis(16))
            },
        )
        .map_err(|error| PickerError::Unavailable(format!("picker redraw timer: {error}")))?;

    Ok((command_tx, event_loop, state))
}

struct State {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: SlotPool,
    qh: QueueHandle<State>,
    output: Option<wl_output::WlOutput>,
    output_name: String,
    fallback_width: u32,
    fallback_height: u32,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    layer: Option<LayerSurface>,
    selection: SelectionState,
    language: Language,
    mapper: PointerMapper,
    clicks: ClickTracker,
    renderer: crate::layout::TextRenderer,
    buffers: BufferSet,
    frame: PickerFrame,
    banner: Option<crate::layout::RenderedOverlay>,
    banner_key: Option<(String, u32, u32)>,
    needs_redraw: bool,
    logical_width: u32,
    logical_height: u32,
    scale: u32,
    configured: bool,
    finished: bool,
    result_tx: WakingSender<Result<PickerOutcome, PickerError>>,
    signal: LoopSignal,
    connection: Connection,
}

impl State {
    fn handle_command(&mut self, command: Command) {
        match command {
            Command::Cancel => {
                self.selection.cancel();
                self.finish(PickerOutcome::Cancelled);
            }
            Command::Shutdown => {
                self.finished = true;
                self.signal.stop();
            }
        }
    }

    fn finish(&mut self, outcome: PickerOutcome) {
        if self.finished {
            return;
        }
        self.finished = true;
        tracing::info!(?outcome, "picker finished");
        let _ = self.result_tx.send(Ok(outcome));
        self.signal.stop();
    }

    fn fail(&mut self, error: PickerError) {
        if self.finished {
            return;
        }
        self.finished = true;
        let _ = self.result_tx.send(Err(error));
        self.signal.stop();
    }

    fn configure(&mut self, width: u32, height: u32) {
        self.logical_width = if width == 0 {
            self.fallback_width
        } else {
            width
        }
        .max(1);
        self.logical_height = if height == 0 {
            self.fallback_height
        } else {
            height
        }
        .max(1);
        self.mapper.resize(self.logical_width, self.logical_height);
        self.configured = true;
        if let Err(error) = self.draw() {
            self.fail(error);
        }
    }

    fn draw(&mut self) -> Result<(), PickerError> {
        if !self.configured || self.finished {
            return Ok(());
        }
        let Some(layer) = self.layer.clone() else {
            return Ok(());
        };
        let (width, height) = physical_size(self.logical_width, self.logical_height, self.scale);
        if !self.buffers.can_draw(&mut self.pool, width, height) {
            self.needs_redraw = true;
            return Ok(());
        }
        tracing::debug!(width, height, scale = self.scale, "picker draw");
        self.frame.width = width;
        self.frame.height = height;
        let message = self.selection.message().map(str::to_owned);
        let text = message
            .as_deref()
            .unwrap_or_else(|| picker_instruction(self.language));
        let key = (text.to_owned(), width, self.scale);
        if self.banner_key.as_ref() != Some(&key) {
            self.banner = render_banner(text, width, self.scale, &mut self.renderer);
            self.banner_key = Some(key);
        }
        render_picker_frame_into_with_banner(
            &mut self.frame,
            self.scale,
            self.selection.previous(),
            self.selection.draft(),
            self.selection.preview_cutout(),
            self.banner.as_ref(),
        );
        let surface = layer.wl_surface();
        surface.set_buffer_scale(self.scale as i32);
        if !self
            .buffers
            .draw(&mut self.pool, surface, width, height, &self.frame.pixels)?
        {
            self.needs_redraw = true;
            return Ok(());
        }
        surface.damage_buffer(0, 0, width as i32, height as i32);
        layer.commit();
        self.needs_redraw = false;
        Ok(())
    }

    fn redraw(&mut self) {
        if let Err(error) = self.draw() {
            self.fail(error);
        }
    }

    fn confirm(&mut self) {
        match self.selection.confirm() {
            Ok(region) => self.finish(PickerOutcome::Confirmed(region)),
            Err(_) => self.redraw(),
        }
    }

    fn cancel(&mut self) {
        self.selection.cancel();
        self.finish(PickerOutcome::Cancelled);
    }
}

#[derive(Default)]
struct BufferSet {
    width: u32,
    height: u32,
    buffers: Vec<Buffer>,
}

impl BufferSet {
    fn can_draw(&self, pool: &mut SlotPool, width: u32, height: u32) -> bool {
        if self.width != width || self.height != height {
            return true;
        }
        if self.buffers.len() < 3 {
            return true;
        }
        self.buffers
            .iter()
            .any(|buffer| buffer.canvas(pool).is_some())
    }

    fn draw(
        &mut self,
        pool: &mut SlotPool,
        surface: &wl_surface::WlSurface,
        width: u32,
        height: u32,
        pixels: &[u32],
    ) -> Result<bool, PickerError> {
        if self.width != width || self.height != height {
            self.buffers.clear();
            self.width = width;
            self.height = height;
        }
        for buffer in &self.buffers {
            if let Some(canvas) = buffer.canvas(pool) {
                tracing::debug!(buffers = self.buffers.len(), "picker buffer reuse");
                copy_picker_pixels(canvas, pixels)?;
                buffer
                    .attach_to(surface)
                    .map_err(|error| PickerError::Render(error.to_string()))?;
                return Ok(true);
            }
        }
        if self.buffers.len() >= 3 {
            tracing::debug!(
                buffers = self.buffers.len(),
                "picker buffer unavailable; dropping frame"
            );
            return Ok(false);
        }
        tracing::debug!(buffers = self.buffers.len(), "picker buffer create");
        let stride = width as i32 * 4;
        let (buffer, canvas) = pool
            .create_buffer(
                width as i32,
                height as i32,
                stride,
                wl_shm::Format::Argb8888,
            )
            .map_err(|error| PickerError::Render(error.to_string()))?;
        copy_picker_pixels(canvas, pixels)?;
        buffer
            .attach_to(surface)
            .map_err(|error| PickerError::Render(error.to_string()))?;
        self.buffers.push(buffer);
        Ok(true)
    }
}

fn copy_picker_pixels(canvas: &mut [u8], pixels: &[u32]) -> Result<(), PickerError> {
    let bytes = bytemuck::cast_slice(pixels);
    if canvas.len() < bytes.len() {
        return Err(PickerError::Render(
            "shared-memory buffer is smaller than the picker frame".into(),
        ));
    }
    canvas[..bytes.len()].copy_from_slice(bytes);
    Ok(())
}

impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        self.scale = new_factor.clamp(1, 4) as u32;
        self.redraw();
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        if self.output.as_ref() == Some(&output) {
            self.cancel();
        }
    }
}

impl LayerShellHandler for State {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.cancel();
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        if self.layer.as_ref().is_some_and(|current| current == layer) {
            tracing::info!(
                width = configure.new_size.0,
                height = configure.new_size.1,
                "picker configure"
            );
            self.configure(configure.new_size.0, configure.new_size.1);
        }
    }
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        self.seat = Some(seat);
    }

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard if self.keyboard.is_none() => {
                match self.seat_state.get_keyboard(qh, &seat, None) {
                    Ok(keyboard) => self.keyboard = Some(keyboard),
                    Err(error) => tracing::warn!(%error, "could not create the picker keyboard"),
                }
            }
            Capability::Pointer if self.pointer.is_none() => {
                match self.seat_state.get_pointer(qh, &seat) {
                    Ok(pointer) => self.pointer = Some(pointer),
                    Err(error) => tracing::warn!(%error, "could not create the picker pointer"),
                }
            }
            _ => {}
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard => {
                if let Some(keyboard) = self.keyboard.take() {
                    keyboard.release();
                }
            }
            Capability::Pointer => {
                if let Some(pointer) = self.pointer.take() {
                    pointer.release();
                    self.cancel();
                }
            }
            _ => {}
        }
    }

    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {
        self.seat = None;
        self.cancel();
    }
}

impl PointerHandler for State {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        if self.finished {
            return;
        }
        let Some(surface) = self.layer.as_ref().map(|layer| layer.wl_surface().clone()) else {
            return;
        };
        let mut needs_redraw = false;
        for event in events {
            if event.surface != surface {
                continue;
            }
            match event.kind {
                PointerEventKind::Enter { .. }
                | PointerEventKind::Leave { .. }
                | PointerEventKind::Axis { .. } => {}
                PointerEventKind::Motion { .. } => {
                    if self.selection.is_dragging() {
                        let (x, y) = self.mapper.normalize(event.position.0, event.position.1);
                        self.selection.drag(x, y);
                        needs_redraw = true;
                    }
                }
                PointerEventKind::Press { time, button, .. } => {
                    let (x, y) = self.mapper.normalize(event.position.0, event.position.1);
                    match button {
                        BTN_LEFT if self.selection.shift() => {
                            self.clicks.reset();
                            self.selection.begin(x, y);
                            needs_redraw = true;
                        }
                        BTN_LEFT if self.clicks.register(time, x, y) => {
                            self.confirm();
                        }
                        BTN_LEFT => {
                            self.selection.begin(x, y);
                            needs_redraw = true;
                        }
                        BTN_RIGHT => {
                            self.cancel();
                        }
                        _ => {}
                    }
                }
                PointerEventKind::Release { button, .. } => {
                    if button == BTN_LEFT {
                        self.selection.end();
                        needs_redraw = true;
                    }
                }
            }
            if self.finished {
                break;
            }
        }
        if needs_redraw && !self.finished {
            self.redraw();
        }
    }
}

impl KeyboardHandler for State {
    fn enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
        _raw: &[u32],
        _keysyms: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        match key_action(event.keysym) {
            Some(PickerKey::Confirm) => self.confirm(),
            Some(PickerKey::Cancel) => self.cancel(),
            None => {}
        }
    }

    fn repeat_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        _event: KeyEvent,
    ) {
    }

    fn release_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        _event: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        modifiers: Modifiers,
        _raw_modifiers: RawModifiers,
        _layout: u32,
    ) {
        self.selection.set_shift(modifiers.shift);
    }
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }

    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_registry!(State);
smithay_client_toolkit::delegate_dispatch2!(State);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_result_wakes_the_runtime() {
        let (result_tx, result_rx) = mpsc::channel::<Result<PickerOutcome, PickerError>>();
        let (wake, wake_rx) = Wake::channel();
        let result_tx = WakingSender::new(result_tx, wake);
        result_tx
            .send(Err(PickerError::Unavailable("closed".into())))
            .expect("send");
        assert!(wake_rx.try_recv().is_ok(), "a result must wake the runtime");
        assert!(result_rx.try_recv().is_ok(), "the result must be published");
    }

    fn render_no_banner(
        width: u32,
        height: u32,
        scale: u32,
        previous: Region,
        draft: Option<Region>,
        preview: Option<Cutout>,
    ) -> PickerFrame {
        let mut frame = PickerFrame {
            width,
            height,
            pixels: Vec::new(),
        };
        render_picker_frame_into_with_banner(&mut frame, scale, previous, draft, preview, None);
        frame
    }

    fn output() -> OutputInfo {
        OutputInfo::new("DP-1", 2560, 1440, 1.0).expect("output")
    }

    fn state() -> SelectionState {
        SelectionState::new(Region::default(), 2560, 1440)
    }

    #[test]
    fn draw_confirm_and_keep_the_new_region() {
        let mut state = state();
        state.begin(0.1, 0.2);
        state.drag(0.6, 0.6);
        state.end();
        assert_eq!(
            state.draft(),
            Some(Region::new(0.1, 0.2, 0.5, 0.4).expect("draft"))
        );
        let confirmed = state.confirm().expect("confirmed");
        assert_eq!(confirmed, Region::new(0.1, 0.2, 0.5, 0.4).unwrap());
        assert_eq!(state.previous(), confirmed);
        assert!(state.draft().is_none());
        assert!(state.message().is_none());
    }

    fn cutout_state() -> SelectionState {
        SelectionState::new(Region::new(0.2, 0.2, 0.6, 0.4).expect("base"), 1000, 500)
    }

    #[test]
    fn shift_drag_adds_an_edge_cutout_and_promotes_the_saved_region() {
        let mut state = cutout_state();
        let previous = state.previous();
        state.set_shift(true);
        state.begin(0.2, 0.2);
        state.drag(0.4, 0.3);
        let cutout = Cutout::new(0.2, 0.2, 0.2, 0.1).expect("cutout");
        assert_eq!(state.preview_cutout(), Some(cutout));
        state.end();

        let draft = state.draft().expect("promoted draft");
        assert_eq!(draft.cutouts(), &[cutout]);
        assert_eq!(state.previous(), previous);
        state.confirm().expect("confirmed");
        assert_eq!(state.previous().cutouts(), &[cutout]);
    }

    #[test]
    fn cutout_drag_is_clipped_to_the_base() {
        let mut state = cutout_state();
        state.set_shift(true);
        state.begin(0.1, 0.1);
        state.drag(0.4, 0.3);
        state.end();
        assert_eq!(
            state.draft().expect("draft").cutouts(),
            &[Cutout::new(0.2, 0.2, 0.2, 0.1).expect("clipped")]
        );
    }

    #[test]
    fn interior_cutout_is_rejected_without_changing_the_draft() {
        let mut state = cutout_state();
        state.set_shift(true);
        state.begin(0.35, 0.3);
        state.drag(0.45, 0.4);
        state.end();
        assert!(state.draft().is_none());
        assert!(
            state
                .message()
                .is_some_and(|message| message.contains("touch an edge"))
        );
    }

    #[test]
    fn overlapping_cutout_extends_the_exclusion() {
        let mut state = cutout_state();
        let first = Cutout::new(0.2, 0.2, 0.2, 0.1).expect("first");
        let second = Cutout::new(0.3, 0.2, 0.2, 0.1).expect("second");
        state.set_shift(true);
        state.begin(0.2, 0.2);
        state.drag(0.4, 0.3);
        state.end();

        state.begin(0.3, 0.2);
        state.drag(0.5, 0.3);
        state.end();
        let draft = state.draft().expect("draft");
        assert_eq!(draft.cutouts(), &[first, second]);
        assert!(state.message().is_none());

        let larger = Cutout::new(0.2, 0.2, 0.4, 0.2).expect("larger");
        state.begin(0.2, 0.2);
        state.drag(0.6, 0.4);
        state.end();
        assert_eq!(state.draft().expect("draft").cutouts(), &[larger]);
    }

    #[test]
    fn cutout_covering_the_whole_region_is_rejected() {
        let mut state = cutout_state();
        state.set_shift(true);
        state.begin(0.2, 0.2);
        state.drag(0.8, 0.6);
        state.end();
        assert!(state.draft().is_none());
        assert!(
            state
                .message()
                .is_some_and(|message| message.contains("whole subtitle region"))
        );
    }

    #[test]
    fn normal_drag_clears_existing_cutouts() {
        let mut state = cutout_state();
        state.set_shift(true);
        state.begin(0.2, 0.2);
        state.drag(0.4, 0.3);
        state.end();
        assert!(!state.draft().expect("draft").cutouts().is_empty());

        state.set_shift(false);
        state.begin(0.3, 0.3);
        state.drag(0.7, 0.5);
        state.end();
        assert!(state.draft().expect("new draft").cutouts().is_empty());
    }

    #[test]
    fn cancel_keeps_the_previous_region() {
        let mut state = state();
        let previous = state.previous();
        state.begin(0.0, 0.0);
        state.drag(0.9, 0.9);
        state.end();
        assert!(state.draft().is_some());
        assert_eq!(state.cancel(), previous);
        assert_eq!(state.previous(), previous);
        assert!(state.draft().is_none());
        assert!(state.message().is_none());
    }

    #[test]
    fn click_without_dragging_leaves_no_draft_and_requires_a_selection() {
        let mut state = state();
        state.begin(0.5, 0.5);
        state.end();
        assert!(state.draft().is_none());
        assert_eq!(state.confirm(), Err(PickerError::EmptySelection));
        assert!(state.message().is_some());
    }

    #[test]
    fn drags_are_clamped_to_the_output() {
        let mut state = state();
        state.begin(-1.0, 2.0);
        state.drag(0.5, 0.5);
        state.end();
        assert_eq!(
            state.draft(),
            Some(Region::new(0.0, 0.5, 0.5, 0.5).unwrap())
        );
    }

    #[test]
    fn too_small_is_rejected_and_the_previous_region_survives() {
        let mut state = SelectionState::new(Region::default(), 100, 100);
        state.begin(0.0, 0.0);
        state.drag(0.001, 0.001);
        state.end();
        let error = state.confirm().expect_err("too small");
        assert!(matches!(error, PickerError::TooSmall { .. }));
        assert_eq!(state.previous(), Region::default());
        assert!(state.message().is_some());
    }

    #[test]
    fn a_draft_at_the_pixel_minimum_is_accepted() {
        let mut state = SelectionState::new(Region::default(), 1000, 500);
        state.begin(0.0, 0.0);
        state.drag(0.032, 0.032);
        state.end();
        assert!(state.confirm().is_ok());
    }

    #[test]
    fn normalized_draft_survives_a_surface_resize() {
        let mut state = state();
        let mut mapper = PointerMapper::new(2560, 1440);
        let (x, y) = mapper.normalize(128.0, 288.0);
        state.begin(x, y);
        let (x, y) = mapper.normalize(1408.0, 1008.0);
        state.drag(x, y);
        state.end();
        let draft = state.draft().expect("draft");

        mapper.resize(1920, 1080);
        assert_eq!(state.draft(), Some(draft));
        assert_eq!(mapper.normalize(960.0, 540.0), (0.5, 0.5));
        assert!(state.confirm().is_ok());
    }

    #[test]
    fn pointer_mapping_normalizes_and_clamps() {
        let mapper = PointerMapper::new(2560, 1440);
        assert_eq!(mapper.normalize(1280.0, 720.0), (0.5, 0.5));
        assert_eq!(mapper.normalize(-10.0, 2000.0), (0.0, 1.0));
        assert_eq!(mapper.normalize(f64::NAN, f64::INFINITY), (0.0, 1.0));
    }

    #[test]
    fn request_rejects_zero_validation_sizes() {
        let error =
            PickerRequest::new(output(), Region::default(), 0, 1440).expect_err("zero width");
        assert_eq!(error, PickerError::InvalidValidationSize);
        let error =
            PickerRequest::new(output(), Region::default(), 2560, 0).expect_err("zero height");
        assert_eq!(error, PickerError::InvalidValidationSize);
    }

    #[test]
    fn request_exposes_the_state_and_validation_basis() {
        let request = PickerRequest::new(output(), Region::default(), 2560, 1440).expect("request");
        assert_eq!(request.output().name(), "DP-1");
        assert_eq!(request.previous(), Region::default());
        assert_eq!(request.validation_size(), (2560, 1440));
        assert_eq!(request.state().previous(), Region::default());
    }

    #[test]
    fn physical_size_rounds_the_logical_size() {
        assert_eq!(physical_size(1707, 960, 2), (3414, 1920));
        assert_eq!(physical_size(1920, 1080, 1), (1920, 1080));
        assert_eq!(physical_size(100, 50, 0), (100, 50));
    }

    #[test]
    fn keys_map_to_confirm_and_cancel() {
        assert_eq!(key_action(Keysym::Return), Some(PickerKey::Confirm));
        assert_eq!(key_action(Keysym::KP_Enter), Some(PickerKey::Confirm));
        assert_eq!(key_action(Keysym::Escape), Some(PickerKey::Cancel));
        assert_eq!(key_action(Keysym::space), None);
    }

    #[test]
    fn double_click_requires_the_same_spot_and_short_interval() {
        let mut clicks = ClickTracker::new();
        assert!(!clicks.register(1_000, 0.5, 0.5));
        assert!(clicks.register(1_200, 0.505, 0.5));
        assert!(!clicks.register(1_250, 0.505, 0.5), "triple click");

        let mut clicks = ClickTracker::new();
        assert!(!clicks.register(1_000, 0.5, 0.5));
        assert!(!clicks.register(1_000 + DOUBLE_CLICK_MS + 1, 0.5, 0.5));

        let mut clicks = ClickTracker::new();
        assert!(!clicks.register(1_000, 0.5, 0.5));
        assert!(!clicks.register(1_100, 0.6, 0.5));
    }

    #[test]
    fn reset_clears_a_pending_click() {
        let mut clicks = ClickTracker::new();
        assert!(!clicks.register(1_000, 0.5, 0.5));
        clicks.reset();
        assert!(!clicks.register(1_100, 0.5, 0.5));
    }

    #[test]
    fn picker_frame_dims_outside_and_clears_the_draft() {
        let draft = Region::new(0.25, 0.25, 0.5, 0.5).expect("draft");
        let frame = render_no_banner(
            200,
            100,
            1,
            Region::new(0.9, 0.9, 0.05, 0.05).expect("previous"),
            Some(draft),
            None,
        );
        assert_eq!(frame.pixel(10, 10), Some([0, 0, 0, DIM_ALPHA]));
        assert_eq!(frame.pixel(100, 70), Some([0, 0, 0, 0]));
    }

    #[test]
    fn picker_frame_draws_the_yellow_draft_border() {
        let draft = Region::new(0.25, 0.25, 0.5, 0.5).expect("draft");
        let frame = render_no_banner(
            200,
            100,
            1,
            Region::new(0.9, 0.9, 0.05, 0.05).expect("previous"),
            Some(draft),
            None,
        );
        assert_eq!(frame.pixel(50, 25), Some([0, 210, 255, 255]));
        assert_eq!(frame.pixel(51, 25), Some([0, 210, 255, 255]));
        assert_eq!(frame.pixel(100, 26), Some([0, 210, 255, 255]));
        assert_eq!(frame.pixel(100, 70), Some([0, 0, 0, 0]));
        assert_eq!(frame.pixel(51, 40), Some([0, 210, 255, 255]));
        assert_eq!(frame.pixel(52, 70), Some([0, 0, 0, 0]));
    }

    #[test]
    fn picker_frame_outlines_the_saved_region() {
        let previous = Region::new(0.1, 0.1, 0.2, 0.2).expect("previous");
        let frame = render_no_banner(200, 100, 1, previous, None, None);
        assert_eq!(frame.pixel(20, 10), Some([255, 255, 255, 255]));
        assert_eq!(frame.pixel(21, 11), Some([0, 0, 0, 0]));
    }

    #[test]
    fn picker_frame_dims_and_outlines_saved_cutouts() {
        let previous = Region::new(0.25, 0.25, 0.5, 0.5)
            .expect("previous")
            .with_cutouts(vec![Cutout::new(0.25, 0.25, 0.1, 0.1).expect("cutout")])
            .expect("region with cutout");
        let frame = render_no_banner(200, 100, 1, previous, None, None);
        assert_eq!(frame.pixel(100, 70), Some([0, 0, 0, 0]));
        assert_eq!(frame.pixel(60, 30), Some([0, 0, 0, DIM_ALPHA]));
        assert_eq!(frame.pixel(60, 25), Some([0, 0, 255, 255]));
    }

    #[test]
    fn picker_frame_previews_the_in_progress_cutout() {
        let draft = Region::new(0.25, 0.25, 0.5, 0.5).expect("draft");
        let preview = Cutout::new(0.25, 0.25, 0.1, 0.1).expect("preview");
        let frame = render_no_banner(
            200,
            100,
            1,
            Region::new(0.9, 0.9, 0.05, 0.05).expect("previous"),
            Some(draft),
            Some(preview),
        );
        assert_eq!(frame.pixel(60, 30), Some([0, 0, 0, DIM_ALPHA]));
        assert_eq!(frame.pixel(60, 25), Some([0, 0, 255, 255]));
        assert_eq!(frame.pixel(100, 70), Some([0, 0, 0, 0]));
    }

    #[test]
    fn picker_frame_scales_the_border_thickness() {
        let draft = Region::new(0.25, 0.25, 0.5, 0.5).expect("draft");
        let frame = render_no_banner(
            400,
            200,
            2,
            Region::new(0.9, 0.9, 0.05, 0.05).expect("previous"),
            Some(draft),
            None,
        );
        for offset in 0..4 {
            assert_eq!(
                frame.pixel(100 + offset, 100),
                Some([0, 210, 255, 255]),
                "border pixel {offset}"
            );
        }
        assert_eq!(frame.pixel(104, 100), Some([0, 0, 0, 0]));
        assert_eq!(frame.pixel(200, 53), Some([0, 210, 255, 255]));
        assert_eq!(frame.pixel(200, 100), Some([0, 0, 0, 0]));
    }

    #[test]
    fn picker_instruction_is_localized() {
        assert!(picker_instruction(Language::Russian).contains("подтвердить"));
        assert!(picker_instruction(Language::English).contains("confirm"));
        assert_ne!(
            picker_instruction(Language::Russian),
            picker_instruction(Language::English)
        );
    }

    #[test]
    fn picker_frame_places_the_instruction_banner_at_the_top_center() {
        let mut renderer = crate::layout::TextRenderer::new();
        let frame = render_picker_frame(
            800,
            400,
            1,
            Region::new(0.9, 0.9, 0.05, 0.05).expect("previous"),
            None,
            None,
            None,
            Language::Russian,
            &mut renderer,
        );
        assert_eq!(frame.pixel(10, 40), Some([0, 0, 0, DIM_ALPHA]));
        let center = frame.pixel(400, 40).expect("center pixel");
        assert!(center[3] > DIM_ALPHA, "banner is not visible: {center:?}");
    }

    #[test]
    fn picker_frame_uses_the_message_instead_of_the_default_instruction() {
        let mut renderer = crate::layout::TextRenderer::new();
        let with_message = render_picker_frame(
            800,
            400,
            1,
            Region::new(0.9, 0.9, 0.05, 0.05).expect("previous"),
            None,
            None,
            Some("draw a rectangle first"),
            Language::Russian,
            &mut renderer,
        );
        let default = render_picker_frame(
            800,
            400,
            1,
            Region::new(0.9, 0.9, 0.05, 0.05).expect("previous"),
            None,
            None,
            None,
            Language::Russian,
            &mut renderer,
        );
        assert_ne!(with_message, default);
    }
}
