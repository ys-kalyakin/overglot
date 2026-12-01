//! Fullscreen overlay positioning session.
//!
//! The passive overlay is click-through, so moving it needs a temporary
//! fullscreen layer surface. This module owns that surface: it draws the panel
//! at its maximum footprint, turns pointer drags into a logical output
//! coordinate, and returns that coordinate when the user confirms.

use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::Duration,
};

use overglot_core::{
    ManualPosition, OutputInfo, OverlayPosition, OverlayStyle, PanelContent, PanelEntry, PixelRect,
    Wake, WakingSender,
};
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

use crate::{
    layout::{PanelLayout, RenderedOverlay, TextRenderer},
    picker::{ClickTracker, physical_size},
    placement,
};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
pub fn position_instruction(language: Language) -> &'static str {
    Key::PositionerInstructionBanner.text(language)
}
const DIM_ALPHA: u8 = 90;
const DIM_WORD: u32 = u32::from_ne_bytes([0, 0, 0, DIM_ALPHA]);
const FOOTPRINT_WORD: u32 = u32::from_ne_bytes([0, 0, 0, 140]);
const OUTLINE_WORD: u32 = u32::from_ne_bytes([255, 255, 255, 255]);
const SAMPLE_LINES: [&str; 4] = [
    "Предыдущая строка истории.",
    "Ещё одна строка перевода.",
    "Строка для проверки переноса.",
    "Привет, мир! Это проверка оверлея.",
];

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum PositionerError {
    #[error("on-screen overlay positioning is unavailable: {0}")]
    Unavailable(String),
    #[error("overlay positioning needs a non-empty panel")]
    EmptyPanel,
    #[error("overlay positioning could not render: {0}")]
    Render(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionOutcome {
    Confirmed(ManualPosition),
    Cancelled,
}

impl PositionOutcome {
    pub fn position(self) -> Option<ManualPosition> {
        match self {
            Self::Confirmed(position) => Some(position),
            Self::Cancelled => None,
        }
    }

    pub fn is_cancelled(self) -> bool {
        matches!(self, Self::Cancelled)
    }
}

/// Everything a positioning session needs before it can create a surface.
#[derive(Clone, Debug, PartialEq)]
pub struct PositionRequest {
    output: OutputInfo,
    region: PixelRect,
    style: OverlayStyle,
    position: OverlayPosition,
    panel: PanelContent,
    language: Language,
}

impl PositionRequest {
    pub fn new(
        output: OutputInfo,
        region: PixelRect,
        style: OverlayStyle,
        position: OverlayPosition,
        panel: PanelContent,
    ) -> Result<Self, PositionerError> {
        style
            .validate()
            .map_err(|error| PositionerError::Unavailable(error.to_string()))?;
        position
            .validate()
            .map_err(|error| PositionerError::Unavailable(error.to_string()))?;
        if region.right() > output.logical_width() || region.bottom() > output.logical_height() {
            return Err(PositionerError::Unavailable(
                "the subtitle region is outside the output".into(),
            ));
        }
        if panel.is_empty() {
            return Err(PositionerError::EmptyPanel);
        }
        Ok(Self {
            output,
            region,
            style,
            position,
            panel,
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

    pub fn region(&self) -> PixelRect {
        self.region
    }

    pub fn style(&self) -> &OverlayStyle {
        &self.style
    }

    pub fn position(&self) -> OverlayPosition {
        self.position
    }

    pub fn panel(&self) -> &PanelContent {
        &self.panel
    }
}

/// The pure drag state. Coordinates are logical output pixels and are always
/// clamped so the maximum panel stays fully visible.
#[derive(Clone, Debug, PartialEq)]
pub struct DragState {
    output_width: u32,
    output_height: u32,
    panel_width: u32,
    panel_height: u32,
    x: u32,
    y: u32,
    grab: Option<(f64, f64)>,
}

impl DragState {
    pub fn new(
        output: &OutputInfo,
        panel_width: u32,
        panel_height: u32,
        initial: ManualPosition,
    ) -> Self {
        let mut state = Self {
            output_width: output.logical_width(),
            output_height: output.logical_height(),
            panel_width,
            panel_height,
            x: 0,
            y: 0,
            grab: None,
        };
        state.set_position(initial.x, initial.y);
        state
    }

    pub fn position(&self) -> ManualPosition {
        ManualPosition {
            x: self.x as i32,
            y: self.y as i32,
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.grab.is_some()
    }

    fn max_x(&self) -> u32 {
        self.output_width.saturating_sub(self.panel_width)
    }

    fn max_y(&self) -> u32 {
        self.output_height.saturating_sub(self.panel_height)
    }

    fn set_position(&mut self, x: i32, y: i32) {
        self.x = x.clamp(0, self.max_x() as i32) as u32;
        self.y = y.clamp(0, self.max_y() as i32) as u32;
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        x >= f64::from(self.x)
            && y >= f64::from(self.y)
            && x < f64::from(self.x.saturating_add(self.panel_width))
            && y < f64::from(self.y.saturating_add(self.panel_height))
    }

    /// Starts a drag when the pointer is inside the panel. Returns whether the
    /// press was accepted.
    pub fn begin(&mut self, x: f64, y: f64) -> bool {
        if !self.contains(x, y) {
            return false;
        }
        self.grab = Some((x - f64::from(self.x), y - f64::from(self.y)));
        true
    }

    pub fn drag(&mut self, x: f64, y: f64) {
        let Some((grab_x, grab_y)) = self.grab else {
            return;
        };
        self.set_position((x - grab_x).round() as i32, (y - grab_y).round() as i32);
    }

    pub fn end(&mut self) {
        self.grab = None;
    }

    pub fn place_at(&mut self, x: i32, y: i32) {
        self.set_position(x, y);
    }
}

/// The panel at its maximum configured footprint, filling every slot to
/// `slot_lines` with representative text.
pub fn maximum_panel(style: &OverlayStyle, panel: &PanelContent) -> PanelContent {
    let total = style.history_slots.saturating_add(1) as usize;
    let slot_lines = style.slot_lines.max(1) as usize;
    let mut entries: Vec<PanelEntry> = panel
        .entries()
        .iter()
        .rev()
        .take(total)
        .cloned()
        .map(|entry| pad_entry(entry, slot_lines))
        .collect();
    while entries.len() < total {
        entries.insert(0, PanelEntry::previous(sample_text(slot_lines)));
    }
    PanelContent::new(entries)
}

fn pad_entry(entry: PanelEntry, slot_lines: usize) -> PanelEntry {
    let existing = entry.text().lines().count().max(1);
    if existing >= slot_lines {
        return entry;
    }
    let mut text = entry.text().to_owned();
    for index in existing..slot_lines {
        text.push('\n');
        text.push_str(SAMPLE_LINES[index % SAMPLE_LINES.len()]);
    }
    PanelEntry::new(text, entry.kind(), entry.is_placeholder())
}

fn sample_text(lines: usize) -> String {
    (0..lines)
        .map(|index| SAMPLE_LINES[index % SAMPLE_LINES.len()])
        .collect::<Vec<_>>()
        .join("\n")
}

fn scaled_style(style: &OverlayStyle, scale: f32) -> OverlayStyle {
    let mut scaled = style.clone();
    scaled.font_size = (style.font_size * scale).max(1.0);
    scaled.padding = (style.padding * scale).max(0.0);
    scaled.corner_radius = (style.corner_radius * scale).max(0.0);
    scaled.max_width_px = (style.max_width_px as f32 * scale).round().max(1.0) as u32;
    scaled
}

fn banner_style(width: u32, scale: u32) -> OverlayStyle {
    use overglot_core::Rgba;

    let scale_f = scale as f32;
    OverlayStyle {
        font_size: 20.0 * scale_f,
        max_width_px: width.min((760.0 * scale_f).round() as u32).max(1),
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositionerFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl PositionerFrame {
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y * self.width + x) as usize;
        Some(self.pixels[index].to_ne_bytes())
    }
}

pub fn render_positioner_frame(
    width: u32,
    height: u32,
    scale: u32,
    panel: &RenderedOverlay,
    panel_x: u32,
    panel_y: u32,
    panel_frame_width: u32,
    panel_frame_height: u32,
    banner: Option<&RenderedOverlay>,
) -> PositionerFrame {
    let mut frame = PositionerFrame {
        width,
        height,
        pixels: vec![DIM_WORD; width as usize * height as usize],
    };
    let scale = scale.max(1);
    let frame_x = panel_x.saturating_mul(scale);
    let frame_y = panel_y.saturating_mul(scale);
    let frame_width = panel_frame_width.saturating_mul(scale).max(1);
    let frame_height = panel_frame_height.saturating_mul(scale).max(1);
    fill_row(
        &mut frame,
        frame_y,
        frame_x,
        frame_x.saturating_add(frame_width),
        FOOTPRINT_WORD,
    );
    for y in frame_y..frame_y.saturating_add(frame_height).min(frame.height) {
        fill_row(
            &mut frame,
            y,
            frame_x,
            frame_x.saturating_add(frame_width),
            FOOTPRINT_WORD,
        );
    }
    let panel_y = frame_y.saturating_add(frame_height.saturating_sub(panel.height));
    blit_rgba(
        &mut frame,
        frame_x,
        panel_y,
        &panel.pixels,
        panel.width,
        panel.height,
    );
    stroke_rect(
        &mut frame,
        frame_x,
        frame_y,
        frame_width,
        frame_height,
        scale,
        OUTLINE_WORD,
    );
    if let Some(banner) = banner {
        let x = frame.width.saturating_sub(banner.width) / 2;
        let y = 32u32.saturating_mul(scale.max(1));
        blit_rgba(
            &mut frame,
            x,
            y,
            &banner.pixels,
            banner.width,
            banner.height,
        );
    }
    frame
}

fn stroke_rect(
    frame: &mut PositionerFrame,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    thickness: u32,
    word: u32,
) {
    if width == 0 || height == 0 {
        return;
    }
    let thickness = thickness.max(1).min(width).min(height);
    for offset in 0..thickness {
        fill_row(
            frame,
            y.saturating_add(offset),
            x,
            x.saturating_add(width),
            word,
        );
        fill_row(
            frame,
            y.saturating_add(height).saturating_sub(1 + offset),
            x,
            x.saturating_add(width),
            word,
        );
        fill_column(
            frame,
            x.saturating_add(offset),
            y,
            y.saturating_add(height),
            word,
        );
        fill_column(
            frame,
            x.saturating_add(width).saturating_sub(1 + offset),
            y,
            y.saturating_add(height),
            word,
        );
    }
}

fn fill_row(frame: &mut PositionerFrame, y: u32, left: u32, right: u32, word: u32) {
    if y >= frame.height {
        return;
    }
    let start = (y * frame.width + left.min(frame.width)) as usize;
    let end = (y * frame.width + right.min(frame.width)) as usize;
    if end > start {
        frame.pixels[start..end].fill(word);
    }
}

fn fill_column(frame: &mut PositionerFrame, x: u32, top: u32, bottom: u32, word: u32) {
    if x >= frame.width {
        return;
    }
    for y in top..bottom.min(frame.height) {
        frame.pixels[(y * frame.width + x) as usize] = word;
    }
}

fn blit_rgba(
    frame: &mut PositionerFrame,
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

enum Command {
    Cancel,
    Shutdown,
}

/// A running on-screen positioning session. The session owns the Wayland
/// thread; drop it after receiving a result to release the surface and join.
pub struct PositionSession {
    commands: Option<Sender<Command>>,
    result: Receiver<Result<PositionOutcome, PositionerError>>,
    join: Option<JoinHandle<()>>,
    finished: bool,
}

impl PositionSession {
    pub fn start(request: PositionRequest) -> Result<Self, PositionerError> {
        Self::start_with_wake(request, Wake::default())
    }

    pub fn start_with_wake(request: PositionRequest, wake: Wake) -> Result<Self, PositionerError> {
        let (setup_tx, setup_rx) = mpsc::sync_channel(1);
        let (result_tx, result_rx) = mpsc::channel();
        let result_tx = WakingSender::new(result_tx, wake);
        let join = thread::Builder::new()
            .name("overglot-overlay-positioner".into())
            .spawn(move || run_session(request, setup_tx, result_tx))
            .map_err(|error| {
                PositionerError::Unavailable(format!(
                    "could not start the positioning thread: {error}"
                ))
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
                Err(PositionerError::Unavailable(
                    "the positioning session did not become ready".into(),
                ))
            }
        }
    }

    pub fn try_result(&mut self) -> Option<Result<PositionOutcome, PositionerError>> {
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
                Some(Err(PositionerError::Unavailable(
                    "the positioning thread ended unexpectedly".into(),
                )))
            }
        }
    }

    pub fn wait(mut self) -> Result<PositionOutcome, PositionerError> {
        let result = self.result.recv().map_err(|_| {
            PositionerError::Unavailable("the positioning thread ended unexpectedly".into())
        });
        self.finished = true;
        result?
    }

    pub fn cancel(&self) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(Command::Cancel);
        }
    }
}

impl Drop for PositionSession {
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
    request: PositionRequest,
    setup_tx: SyncSender<Result<Sender<Command>, PositionerError>>,
    result_tx: WakingSender<Result<PositionOutcome, PositionerError>>,
) {
    match setup(request, result_tx.clone()) {
        Ok((command_tx, mut event_loop, mut state)) => {
            if setup_tx.send(Ok(command_tx)).is_err() {
                return;
            }
            match event_loop.run(None, &mut state, |_| {}) {
                Ok(()) => {
                    if !state.finished {
                        state.finish(PositionOutcome::Cancelled);
                    }
                }
                Err(error) => {
                    if !state.finished {
                        let protocol = state
                            .connection
                            .protocol_error()
                            .map(|error| format!("; protocol error: {error:?}"))
                            .unwrap_or_default();
                        state.fail(PositionerError::Unavailable(format!(
                            "the positioning event loop failed: {error}{protocol}"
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
    request: PositionRequest,
    result_tx: WakingSender<Result<PositionOutcome, PositionerError>>,
) -> Result<(Sender<Command>, EventLoop<'static, State>, State), PositionerError> {
    let connection = Connection::connect_to_env().map_err(|error| {
        PositionerError::Unavailable(format!("Wayland connection failed: {error}"))
    })?;
    let (globals, mut event_queue) = registry_queue_init(&connection).map_err(|error| {
        PositionerError::Unavailable(format!("Wayland registry failed: {error}"))
    })?;
    let error_connection = connection.clone();
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|error| {
        PositionerError::Unavailable(format!("wl_compositor is not available: {error}"))
    })?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|error| {
        PositionerError::Unavailable(format!("zwlr_layer_shell_v1 is not available: {error}"))
    })?;
    let shm = Shm::bind(&globals, &qh).map_err(|error| {
        PositionerError::Unavailable(format!("wl_shm is not available: {error}"))
    })?;
    let pool = SlotPool::new(8 * 1024 * 1024, &shm)
        .map_err(|error| PositionerError::Unavailable(format!("shared memory pool: {error}")))?;
    let event_loop = EventLoop::<State>::try_new().map_err(|error| {
        PositionerError::Unavailable(format!("positioning event loop: {error}"))
    })?;
    let signal = event_loop.get_signal();

    let scale = request.output().scale_factor().round().clamp(1.0, 4.0) as u32;
    let physical_output_width = request.output().logical_width().saturating_mul(scale);
    let scaled = scaled_style(request.style(), scale as f32);
    let maximum = PanelLayout::new(&scaled, physical_output_width)
        .map_err(|error| PositionerError::Render(error.to_string()))?;
    let panel_width = maximum.width.div_ceil(scale).max(1);
    let panel_height = maximum.height.div_ceil(scale).max(1);
    let initial = match request.position().manual {
        Some(manual) => manual,
        None => {
            let placed = placement::place(
                request.output(),
                request.region(),
                panel_width,
                panel_height,
                &request.position(),
            )
            .map_err(|error| PositionerError::Unavailable(error.to_string()))?;
            ManualPosition {
                x: placed.x() as i32,
                y: placed.y() as i32,
            }
        }
    };
    let panel_content = maximum_panel(request.style(), request.panel());
    let mut renderer = TextRenderer::new();
    let panel = renderer
        .render_panel_bounded(
            &panel_content,
            &scaled,
            physical_output_width,
            maximum.height,
        )
        .map_err(|error| PositionerError::Render(error.to_string()))?;
    let fallback_width = request.output().logical_width();
    let fallback_height = request.output().logical_height();
    let banner = renderer
        .render(
            position_instruction(request.language()),
            &banner_style(physical_output_width, scale),
            physical_output_width,
        )
        .ok();

    let drag = DragState::new(request.output(), panel_width, panel_height, initial);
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
        drag,
        panel,
        panel_width,
        panel_height,
        banner,
        buffers: BufferSet::default(),
        frame: PositionerFrame {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        },
        needs_redraw: false,
        logical_width: fallback_width,
        logical_height: fallback_height,
        scale,
        configured: false,
        finished: false,
        clicks: ClickTracker::new(),
        result_tx,
        signal,
        connection: error_connection,
    };
    state.seat = state.seat_state.seats().next();

    event_queue
        .roundtrip(&mut state)
        .map_err(|error| PositionerError::Unavailable(format!("Wayland roundtrip: {error}")))?;

    if state.seat.is_none() {
        return Err(PositionerError::Unavailable(
            "the compositor advertised no seat".into(),
        ));
    }
    if state.pointer.is_none() {
        return Err(PositionerError::Unavailable(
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
        PositionerError::Unavailable(format!("output {} was not found", state.output_name))
    })?;
    state.output = Some(output.clone());

    let surface = state.compositor.create_surface(&state.qh);
    let layer = state.layer_shell.create_layer_surface(
        &state.qh,
        surface,
        Layer::Overlay,
        Some("overglot-positioner"),
        Some(&output),
    );
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.set_exclusive_zone(-1);
    layer.set_size(0, 0);
    layer.commit();
    state.layer = Some(layer);

    let handle = event_loop.handle();
    WaylandSource::new(connection, event_queue)
        .insert(handle.clone())
        .map_err(|error| PositionerError::Unavailable(format!("Wayland source: {error}")))?;
    let (command_tx, command_rx) = channel();
    handle
        .insert_source(command_rx, |event, _, state| {
            if let ChannelEvent::Msg(command) = event {
                state.handle_command(command);
            }
        })
        .map_err(|error| {
            PositionerError::Unavailable(format!("positioning command source: {error}"))
        })?;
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
        .map_err(|error| {
            PositionerError::Unavailable(format!("positioning redraw timer: {error}"))
        })?;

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
    drag: DragState,
    panel: RenderedOverlay,
    panel_width: u32,
    panel_height: u32,
    banner: Option<RenderedOverlay>,
    buffers: BufferSet,
    frame: PositionerFrame,
    needs_redraw: bool,
    logical_width: u32,
    logical_height: u32,
    scale: u32,
    configured: bool,
    finished: bool,
    clicks: ClickTracker,
    result_tx: WakingSender<Result<PositionOutcome, PositionerError>>,
    signal: LoopSignal,
    connection: Connection,
}

impl State {
    fn handle_command(&mut self, command: Command) {
        match command {
            Command::Cancel => self.cancel(),
            Command::Shutdown => {
                self.finished = true;
                self.signal.stop();
            }
        }
    }

    fn finish(&mut self, outcome: PositionOutcome) {
        if self.finished {
            return;
        }
        self.finished = true;
        let _ = self.result_tx.send(Ok(outcome));
        self.signal.stop();
    }

    fn fail(&mut self, error: PositionerError) {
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
        self.configured = true;
        self.redraw();
    }

    fn draw(&mut self) -> Result<(), PositionerError> {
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
        let position = self.drag.position();
        let frame = render_positioner_frame(
            width,
            height,
            self.scale,
            &self.panel,
            position.x.max(0) as u32,
            position.y.max(0) as u32,
            self.panel_width,
            self.panel_height,
            self.banner.as_ref(),
        );
        self.frame = frame;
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
        self.finish(PositionOutcome::Confirmed(self.drag.position()));
    }

    fn cancel(&mut self) {
        self.drag.end();
        self.finish(PositionOutcome::Cancelled);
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
    ) -> Result<bool, PositionerError> {
        if self.width != width || self.height != height {
            self.buffers.clear();
            self.width = width;
            self.height = height;
        }
        for buffer in &self.buffers {
            if let Some(canvas) = buffer.canvas(pool) {
                copy_pixels(canvas, pixels)?;
                buffer
                    .attach_to(surface)
                    .map_err(|error| PositionerError::Render(error.to_string()))?;
                return Ok(true);
            }
        }
        if self.buffers.len() >= 3 {
            return Ok(false);
        }
        let stride = width as i32 * 4;
        let (buffer, canvas) = pool
            .create_buffer(
                width as i32,
                height as i32,
                stride,
                wl_shm::Format::Argb8888,
            )
            .map_err(|error| PositionerError::Render(error.to_string()))?;
        copy_pixels(canvas, pixels)?;
        buffer
            .attach_to(surface)
            .map_err(|error| PositionerError::Render(error.to_string()))?;
        self.buffers.push(buffer);
        Ok(true)
    }
}

fn copy_pixels(canvas: &mut [u8], pixels: &[u32]) -> Result<(), PositionerError> {
    let bytes = bytemuck::cast_slice(pixels);
    if canvas.len() < bytes.len() {
        return Err(PositionerError::Render(
            "shared-memory buffer is smaller than the positioning frame".into(),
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
        _new_factor: i32,
    ) {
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
                    Err(error) => {
                        tracing::warn!(%error, "could not create the positioning keyboard")
                    }
                }
            }
            Capability::Pointer if self.pointer.is_none() => {
                match self.seat_state.get_pointer(qh, &seat) {
                    Ok(pointer) => self.pointer = Some(pointer),
                    Err(error) => {
                        tracing::warn!(%error, "could not create the positioning pointer")
                    }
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
                    if self.drag.is_dragging() {
                        self.drag.drag(event.position.0, event.position.1);
                        needs_redraw = true;
                    }
                }
                PointerEventKind::Press { time, button, .. } => match button {
                    BTN_LEFT => {
                        let normalized_x = event.position.0 / f64::from(self.logical_width.max(1));
                        let normalized_y = event.position.1 / f64::from(self.logical_height.max(1));
                        if self.clicks.register(time, normalized_x, normalized_y) {
                            self.confirm();
                        } else if self.drag.begin(event.position.0, event.position.1) {
                            needs_redraw = true;
                        }
                    }
                    BTN_RIGHT => self.cancel(),
                    _ => {}
                },
                PointerEventKind::Release { button, .. } => {
                    if button == BTN_LEFT {
                        self.drag.end();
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
        match event.keysym {
            Keysym::Return | Keysym::KP_Enter => self.confirm(),
            Keysym::Escape => self.cancel(),
            _ => {}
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
        _modifiers: Modifiers,
        _raw_modifiers: RawModifiers,
        _layout: u32,
    ) {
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
    use overglot_core::{OutputInfo, OverlayPlacement};

    fn output() -> OutputInfo {
        OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap()
    }

    #[test]
    fn drag_moves_and_clamps_the_panel() {
        let mut drag = DragState::new(&output(), 900, 160, ManualPosition { x: 100, y: 100 });
        assert!(drag.begin(150.0, 150.0));
        drag.drag(2000.0, 2000.0);
        assert_eq!(drag.position(), ManualPosition { x: 1020, y: 920 });
        drag.drag(-100.0, -100.0);
        assert_eq!(drag.position(), ManualPosition { x: 0, y: 0 });
        drag.end();
        assert!(!drag.is_dragging());
    }

    #[test]
    fn drag_ignores_a_press_outside_the_panel() {
        let mut drag = DragState::new(&output(), 900, 160, ManualPosition { x: 100, y: 100 });
        assert!(!drag.begin(10.0, 10.0));
        drag.drag(500.0, 500.0);
        assert_eq!(drag.position(), ManualPosition { x: 100, y: 100 });
    }

    #[test]
    fn drag_clamps_the_initial_position() {
        let drag = DragState::new(&output(), 900, 160, ManualPosition { x: 5000, y: -50 });
        assert_eq!(drag.position(), ManualPosition { x: 1020, y: 0 });
    }

    #[test]
    fn maximum_panel_fills_every_slot() {
        let style = OverlayStyle {
            history_slots: 3,
            slot_lines: 2,
            ..OverlayStyle::default()
        };
        let panel = PanelContent::new(vec![PanelEntry::current("current")]);
        let maximum = maximum_panel(&style, &panel);
        assert_eq!(maximum.len(), 4);
        assert!(
            maximum
                .entries()
                .iter()
                .all(|entry| entry.text().lines().count() == 2)
        );
        assert_eq!(
            maximum.current().unwrap().text().lines().next(),
            Some("current")
        );
    }

    #[test]
    fn preview_panel_fills_the_maximum_footprint() {
        let style = OverlayStyle::default();
        let scaled = scaled_style(&style, 1.0);
        let output_width = output().logical_width();
        let maximum = PanelLayout::new(&scaled, output_width).unwrap();
        let content = maximum_panel(
            &scaled,
            &PanelContent::new(vec![PanelEntry::current("current")]),
        );
        let mut renderer = TextRenderer::new();
        let rendered = renderer
            .render_panel_bounded(&content, &scaled, output_width, maximum.height)
            .unwrap();
        assert_eq!(rendered.height, maximum.height);
    }

    #[test]
    fn frame_bottom_aligns_the_panel_inside_the_footprint() {
        let panel = RenderedOverlay {
            width: 4,
            height: 4,
            pixels: [255, 255, 255, 255].repeat(16),
            lines: 1,
            text_width: 4.0,
        };
        let frame = render_positioner_frame(20, 20, 1, &panel, 4, 6, 4, 8, None);
        assert_eq!(frame.pixel(5, 7).unwrap(), [0, 0, 0, 140]);
        assert_eq!(frame.pixel(5, 11).unwrap(), [255, 255, 255, 255]);
    }

    #[test]
    #[ignore = "requires a live KWin Wayland session"]
    fn live_positioner_session_opens_and_cancels() {
        let output = crate::output::query_outputs()
            .expect("outputs")
            .into_iter()
            .next()
            .expect("an output");
        let width = output.logical_width().min(400);
        let height = output.logical_height().min(80);
        let request = PositionRequest::new(
            output,
            PixelRect::new(10, 10, width, height).unwrap(),
            OverlayStyle::default(),
            OverlayPosition {
                placement: OverlayPlacement::Below,
                gap_px: 24,
                manual: None,
            },
            PanelContent::new(vec![PanelEntry::current("position me")]),
        )
        .expect("request");
        let session = PositionSession::start(request).expect("positioner starts");
        std::thread::sleep(Duration::from_millis(200));
        session.cancel();
        let outcome = session.wait().expect("positioner closes");
        assert!(outcome.is_cancelled());
    }

    #[test]
    fn position_instruction_is_localized() {
        assert!(position_instruction(Language::Russian).contains("сохранить"));
        assert!(position_instruction(Language::English).contains("save"));
        let request = PositionRequest::new(
            output(),
            PixelRect::new(10, 10, 100, 100).unwrap(),
            OverlayStyle::default(),
            OverlayPosition::default(),
            PanelContent::new(vec![PanelEntry::current("position me")]),
        )
        .unwrap()
        .with_language(Language::English);
        assert_eq!(request.language(), Language::English);
    }

    #[test]
    fn footprint_bottom_matches_the_live_anchor_for_manual_and_above() {
        let output = output();
        let avoid = PixelRect::new(100, 700, 800, 100).unwrap();
        let positions = [
            OverlayPosition {
                placement: OverlayPlacement::Manual,
                gap_px: 24,
                manual: Some(ManualPosition { x: 300, y: 400 }),
            },
            OverlayPosition {
                placement: OverlayPlacement::Above,
                gap_px: 24,
                manual: None,
            },
        ];

        for position in positions {
            let footprint = placement::place(&output, avoid, 900, 160, &position).unwrap();
            let anchor = placement::anchor(&output, avoid, 900, 160, &position).unwrap();
            let live =
                placement::anchored_rect(&output, avoid, anchor, 900, 80, &position).unwrap();

            assert_eq!(
                live.bottom(),
                footprint.bottom(),
                "{:?} must keep the footprint bottom",
                position.placement
            );
        }
    }

    #[test]
    fn request_rejects_empty_panels() {
        let error = PositionRequest::new(
            output(),
            PixelRect::new(100, 800, 800, 100).unwrap(),
            OverlayStyle::default(),
            OverlayPosition {
                placement: OverlayPlacement::Below,
                gap_px: 24,
                manual: None,
            },
            PanelContent::default(),
        )
        .unwrap_err();
        assert_eq!(error, PositionerError::EmptyPanel);
    }
}
