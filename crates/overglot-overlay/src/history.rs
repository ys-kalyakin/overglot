//! Page navigation and the fullscreen surface for the translation-history
//! reader.

use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::Duration,
};

use overglot_core::{HistoryEntry, OutputInfo, OverlayStyle, Wake, WakingSender};
use overglot_i18n::Language;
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
    layout::{RenderedHistory, TextRenderer, render_history},
    picker::physical_size,
};

const WHEEL_STEP: usize = 3;
const BTN_RIGHT: u32 = 0x111;
const DIM_ALPHA: u8 = 120;
const DIM_WORD: u32 = u32::from_ne_bytes([0, 0, 0, DIM_ALPHA]);

/// The visible window size measured from the rendered row heights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryBounds {
    /// Number of retained entries.
    pub total: usize,
    /// Number of entries that fit on one page.
    pub visible: usize,
    /// Largest first-entry index that still shows the newest entries.
    pub max_first: usize,
}

/// One navigation request from the keyboard or pointer wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryCommand {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    WheelUp,
    WheelDown,
}

/// Scroll state for the history reader.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryView {
    first: usize,
    bounds: HistoryBounds,
    follow_newest: bool,
}

impl HistoryView {
    pub fn new() -> Self {
        Self {
            first: 0,
            bounds: HistoryBounds::default(),
            follow_newest: true,
        }
    }

    /// Installs measured bounds and opens at the newest entry.
    pub fn reset(&mut self, bounds: HistoryBounds) {
        self.bounds = bounds;
        self.first = bounds.max_first;
        self.follow_newest = true;
    }

    /// Updates measured bounds after entries or the page height changed.
    pub fn update(&mut self, bounds: HistoryBounds) {
        self.bounds = bounds;
        if self.follow_newest {
            self.first = bounds.max_first;
        } else {
            self.first = self.first.min(bounds.max_first);
        }
    }

    pub fn bounds(&self) -> HistoryBounds {
        self.bounds
    }

    pub fn first(&self) -> usize {
        self.first
    }

    pub fn visible(&self) -> usize {
        self.bounds.visible.max(1).min(self.bounds.total.max(1))
    }

    pub fn page_number(&self) -> usize {
        let page = self.visible();
        self.first / page + 1
    }

    pub fn page_count(&self) -> usize {
        let page = self.visible();
        self.bounds.max_first / page + 1
    }

    /// Applies one navigation command, clamped to the measured bounds.
    pub fn scroll(&mut self, command: HistoryCommand) {
        let max_first = self.bounds.max_first;
        match command {
            HistoryCommand::Up => {
                self.first = self.first.saturating_sub(1);
                self.follow_newest = false;
            }
            HistoryCommand::Down => {
                self.first = self.first.saturating_add(1).min(max_first);
                self.follow_newest = self.first == max_first;
            }
            HistoryCommand::PageUp => {
                self.first = self.first.saturating_sub(self.visible());
                self.follow_newest = false;
            }
            HistoryCommand::PageDown => {
                self.first = self.first.saturating_add(self.visible()).min(max_first);
                self.follow_newest = self.first == max_first;
            }
            HistoryCommand::Home => {
                self.first = 0;
                self.follow_newest = false;
            }
            HistoryCommand::End => {
                self.first = max_first;
                self.follow_newest = true;
            }
            HistoryCommand::WheelUp => {
                self.first = self.first.saturating_sub(WHEEL_STEP);
                self.follow_newest = false;
            }
            HistoryCommand::WheelDown => {
                self.first = self.first.saturating_add(WHEEL_STEP).min(max_first);
                self.follow_newest = self.first == max_first;
            }
        }
    }
}

/// Largest first index whose page still shows the newest entry.
pub fn max_first(row_heights: &[u32], page_height: u32) -> usize {
    if row_heights.is_empty() || page_height == 0 {
        return 0;
    }
    let mut used = 0u32;
    for index in (0..row_heights.len()).rev() {
        if used.saturating_add(row_heights[index]) > page_height && used > 0 {
            return index + 1;
        }
        used = used.saturating_add(row_heights[index]);
    }
    0
}

/// Returns the half-open range of rows visible from `first` within the page
/// height. At least one row is always visible.
pub fn visible_range(row_heights: &[u32], first: usize, page_height: u32) -> (usize, usize) {
    if row_heights.is_empty() {
        return (0, 0);
    }
    let first = first.min(row_heights.len() - 1);
    let mut used = 0u32;
    let mut end = first;
    for &height in &row_heights[first..] {
        if end > first && used.saturating_add(height) > page_height {
            break;
        }
        used = used.saturating_add(height);
        end += 1;
        if used >= page_height {
            break;
        }
    }
    (first, end)
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum HistoryError {
    #[error("the translation-history reader is unavailable: {0}")]
    Unavailable(String),
    #[error("the translation-history reader could not render: {0}")]
    Render(String),
}

/// Everything the reader needs before it can create a surface.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryRequest {
    output: OutputInfo,
    style: OverlayStyle,
    language: Language,
    entries: Vec<HistoryEntry>,
}

impl HistoryRequest {
    pub fn new(
        output: OutputInfo,
        style: OverlayStyle,
        language: Language,
        entries: Vec<HistoryEntry>,
    ) -> Result<Self, HistoryError> {
        style
            .validate()
            .map_err(|error| HistoryError::Unavailable(error.to_string()))?;
        if output.logical_width() == 0 || output.logical_height() == 0 {
            return Err(HistoryError::Unavailable(
                "the game output has no size".into(),
            ));
        }
        Ok(Self {
            output,
            style,
            language,
            entries,
        })
    }

    pub fn output(&self) -> &OutputInfo {
        &self.output
    }

    pub fn style(&self) -> &OverlayStyle {
        &self.style
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }
}

/// The reader has no confirm action; closing is its only outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryOutcome {
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HistoryKey {
    Close,
    Scroll(HistoryCommand),
}

fn key_action(keysym: Keysym) -> Option<HistoryKey> {
    match keysym {
        Keysym::Escape | Keysym::Return | Keysym::KP_Enter => Some(HistoryKey::Close),
        Keysym::Up => Some(HistoryKey::Scroll(HistoryCommand::Up)),
        Keysym::Down => Some(HistoryKey::Scroll(HistoryCommand::Down)),
        Keysym::Page_Up => Some(HistoryKey::Scroll(HistoryCommand::PageUp)),
        Keysym::Page_Down => Some(HistoryKey::Scroll(HistoryCommand::PageDown)),
        Keysym::Home => Some(HistoryKey::Scroll(HistoryCommand::Home)),
        Keysym::End => Some(HistoryKey::Scroll(HistoryCommand::End)),
        _ => None,
    }
}

fn wheel_command(steps: i32) -> Option<HistoryCommand> {
    match steps {
        steps if steps > 0 => Some(HistoryCommand::WheelDown),
        steps if steps < 0 => Some(HistoryCommand::WheelUp),
        _ => None,
    }
}

enum Command {
    Update {
        entries: Vec<HistoryEntry>,
        language: Language,
    },
    Cancel,
    Shutdown,
}

/// A fullscreen history reader on the game output.
pub struct HistorySession {
    commands: Option<Sender<Command>>,
    result: Receiver<Result<HistoryOutcome, HistoryError>>,
    join: Option<JoinHandle<()>>,
    finished: bool,
}

impl HistorySession {
    pub fn start(request: HistoryRequest) -> Result<Self, HistoryError> {
        Self::start_with_wake(request, Wake::default())
    }

    pub fn start_with_wake(request: HistoryRequest, wake: Wake) -> Result<Self, HistoryError> {
        let (setup_tx, setup_rx) = mpsc::sync_channel(1);
        let (result_tx, result_rx) = mpsc::channel();
        let result_tx = WakingSender::new(result_tx, wake);
        let join = thread::Builder::new()
            .name("overglot-history-reader".into())
            .spawn(move || run_session(request, setup_tx, result_tx))
            .map_err(|error| {
                HistoryError::Unavailable(format!(
                    "could not start the history-reader thread: {error}"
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
                Err(HistoryError::Unavailable(
                    "the history reader did not become ready".into(),
                ))
            }
        }
    }

    pub fn try_result(&mut self) -> Option<Result<HistoryOutcome, HistoryError>> {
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
                Some(Err(HistoryError::Unavailable(
                    "the history-reader thread ended unexpectedly".into(),
                )))
            }
        }
    }

    /// Blocks until the reader closes. Used by live tests.
    pub fn wait(mut self) -> Result<HistoryOutcome, HistoryError> {
        let result = self.result.recv().map_err(|_| {
            HistoryError::Unavailable("the history-reader thread ended unexpectedly".into())
        });
        self.finished = true;
        result?
    }

    /// Replaces the entries and language while the reader is open.
    pub fn update(&mut self, entries: Vec<HistoryEntry>, language: Language) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(Command::Update { entries, language });
        }
    }

    pub fn cancel(&self) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(Command::Cancel);
        }
    }
}

impl Drop for HistorySession {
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
    request: HistoryRequest,
    setup_tx: SyncSender<Result<Sender<Command>, HistoryError>>,
    result_tx: WakingSender<Result<HistoryOutcome, HistoryError>>,
) {
    match setup(request, result_tx.clone()) {
        Ok((command_tx, mut event_loop, mut state)) => {
            if setup_tx.send(Ok(command_tx)).is_err() {
                return;
            }
            match event_loop.run(None, &mut state, |_| {}) {
                Ok(()) => {
                    if !state.finished {
                        state.finish();
                    }
                }
                Err(error) => {
                    if !state.finished {
                        let protocol = state
                            .connection
                            .protocol_error()
                            .map(|error| format!("; protocol error: {error:?}"))
                            .unwrap_or_default();
                        state.fail(HistoryError::Unavailable(format!(
                            "the history-reader event loop failed: {error}{protocol}"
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
    request: HistoryRequest,
    result_tx: WakingSender<Result<HistoryOutcome, HistoryError>>,
) -> Result<(Sender<Command>, EventLoop<'static, State>, State), HistoryError> {
    let connection = Connection::connect_to_env().map_err(|error| {
        HistoryError::Unavailable(format!("Wayland connection failed: {error}"))
    })?;
    let (globals, mut event_queue) = registry_queue_init(&connection)
        .map_err(|error| HistoryError::Unavailable(format!("Wayland registry failed: {error}")))?;
    let error_connection = connection.clone();
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|error| {
        HistoryError::Unavailable(format!("wl_compositor is not available: {error}"))
    })?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|error| {
        HistoryError::Unavailable(format!("zwlr_layer_shell_v1 is not available: {error}"))
    })?;
    let shm = Shm::bind(&globals, &qh)
        .map_err(|error| HistoryError::Unavailable(format!("wl_shm is not available: {error}")))?;
    let pool = SlotPool::new(64 * 1024 * 1024, &shm)
        .map_err(|error| HistoryError::Unavailable(format!("shared memory pool: {error}")))?;
    let event_loop = EventLoop::<State>::try_new()
        .map_err(|error| HistoryError::Unavailable(format!("history event loop: {error}")))?;
    let signal = event_loop.get_signal();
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
        style: request.style().clone(),
        language: request.language(),
        entries: request.entries().to_vec(),
        view: HistoryView::new(),
        renderer: TextRenderer::new(),
        buffers: BufferSet::default(),
        configured: false,
        needs_redraw: false,
        finished: false,
        result_tx,
        signal,
        connection: error_connection,
        logical_width: fallback_width,
        logical_height: fallback_height,
        scale,
    };
    state.seat = state.seat_state.seats().next();

    event_queue
        .roundtrip(&mut state)
        .map_err(|error| HistoryError::Unavailable(format!("Wayland roundtrip: {error}")))?;

    if state.seat.is_none() {
        return Err(HistoryError::Unavailable(
            "the compositor advertised no seat".into(),
        ));
    }
    if state.keyboard.is_none() {
        return Err(HistoryError::Unavailable(
            "the seat does not provide a keyboard".into(),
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
        HistoryError::Unavailable(format!("output {} was not found", state.output_name))
    })?;
    state.output = Some(output.clone());

    let surface = state.compositor.create_surface(&state.qh);
    let layer = state.layer_shell.create_layer_surface(
        &state.qh,
        surface,
        Layer::Overlay,
        Some("overglot-history"),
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
        "history-reader surface committed"
    );

    let handle = event_loop.handle();
    WaylandSource::new(connection, event_queue)
        .insert(handle.clone())
        .map_err(|error| HistoryError::Unavailable(format!("Wayland source: {error}")))?;
    let (command_tx, command_rx) = channel();
    handle
        .insert_source(command_rx, |event, _, state| {
            if let ChannelEvent::Msg(command) = event {
                state.handle_command(command);
            }
        })
        .map_err(|error| {
            HistoryError::Unavailable(format!("history-reader command source: {error}"))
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
            HistoryError::Unavailable(format!("history-reader redraw timer: {error}"))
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
    style: OverlayStyle,
    language: Language,
    entries: Vec<HistoryEntry>,
    view: HistoryView,
    renderer: TextRenderer,
    buffers: BufferSet,
    configured: bool,
    needs_redraw: bool,
    finished: bool,
    result_tx: WakingSender<Result<HistoryOutcome, HistoryError>>,
    signal: LoopSignal,
    connection: Connection,
    logical_width: u32,
    logical_height: u32,
    scale: u32,
}

impl State {
    fn handle_command(&mut self, command: Command) {
        match command {
            Command::Update { entries, language } => {
                self.entries = entries;
                self.language = language;
                self.needs_redraw = true;
            }
            Command::Cancel => self.finish(),
            Command::Shutdown => {
                self.finished = true;
                self.signal.stop();
            }
        }
    }

    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let _ = self.result_tx.send(Ok(HistoryOutcome::Closed));
        self.signal.stop();
    }

    fn fail(&mut self, error: HistoryError) {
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
        self.needs_redraw = true;
        self.redraw();
    }

    fn draw(&mut self) -> Result<(), HistoryError> {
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
        let scaled = scaled_style(&self.style, self.scale as f32);
        let rendered = render_history(
            &mut self.renderer,
            &self.entries,
            &scaled,
            self.language,
            self.view.first(),
            width,
            height,
        )
        .map_err(|error| HistoryError::Render(error.to_string()))?;
        self.view.update(HistoryBounds {
            total: rendered.total,
            visible: rendered.visible,
            max_first: rendered.max_first,
        });
        if self.view.first() != rendered.first {
            self.needs_redraw = true;
            return Ok(());
        }
        let frame = render_history_frame(&rendered, width, height);
        let surface = layer.wl_surface();
        surface.set_buffer_scale(self.scale as i32);
        if !self
            .buffers
            .draw(&mut self.pool, surface, width, height, &frame.pixels)?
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
}

fn scaled_style(style: &OverlayStyle, scale: f32) -> OverlayStyle {
    let mut scaled = style.clone();
    scaled.font_size = (style.font_size * scale).max(1.0);
    scaled.padding = (style.padding * scale).max(0.0);
    scaled.corner_radius = (style.corner_radius * scale).max(0.0);
    scaled.max_width_px = (style.max_width_px as f32 * scale).round().max(1.0) as u32;
    scaled
}

struct HistoryFrame {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

fn render_history_frame(panel: &RenderedHistory, width: u32, height: u32) -> HistoryFrame {
    let mut frame = HistoryFrame {
        width,
        height,
        pixels: vec![DIM_WORD; width as usize * height as usize],
    };
    let x = width.saturating_sub(panel.width) / 2;
    let y = height.saturating_sub(panel.height) / 2;
    blit_rgba(&mut frame, x, y, &panel.pixels, panel.width, panel.height);
    frame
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
    ) -> Result<bool, HistoryError> {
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
                    .map_err(|error| HistoryError::Render(error.to_string()))?;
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
            .map_err(|error| HistoryError::Render(error.to_string()))?;
        copy_pixels(canvas, pixels)?;
        buffer
            .attach_to(surface)
            .map_err(|error| HistoryError::Render(error.to_string()))?;
        self.buffers.push(buffer);
        Ok(true)
    }
}

fn copy_pixels(canvas: &mut [u8], pixels: &[u32]) -> Result<(), HistoryError> {
    let bytes = bytemuck::cast_slice(pixels);
    if canvas.len() < bytes.len() {
        return Err(HistoryError::Render(
            "shared-memory buffer is smaller than the history-reader frame".into(),
        ));
    }
    canvas[..bytes.len()].copy_from_slice(bytes);
    Ok(())
}

fn blit_rgba(
    frame: &mut HistoryFrame,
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
            self.finish();
        }
    }
}

impl LayerShellHandler for State {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.finish();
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
                        tracing::warn!(%error, "could not create the history-reader keyboard")
                    }
                }
            }
            Capability::Pointer if self.pointer.is_none() => {
                match self.seat_state.get_pointer(qh, &seat) {
                    Ok(pointer) => self.pointer = Some(pointer),
                    Err(error) => {
                        tracing::warn!(%error, "could not create the history-reader pointer")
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
                self.finish();
            }
            Capability::Pointer => {
                if let Some(pointer) = self.pointer.take() {
                    pointer.release();
                }
            }
            _ => {}
        }
    }

    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {
        self.seat = None;
        self.finish();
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
        for event in events {
            if event.surface != surface {
                continue;
            }
            match event.kind {
                PointerEventKind::Press {
                    button: BTN_RIGHT, ..
                } => {
                    self.finish();
                    return;
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let steps = if vertical.value120 != 0 {
                        vertical.value120
                    } else if vertical.discrete != 0 {
                        vertical.discrete
                    } else {
                        vertical.absolute.round() as i32
                    };
                    if let Some(command) = wheel_command(steps) {
                        self.view.scroll(command);
                        self.needs_redraw = true;
                    }
                }
                _ => {}
            }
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
            Some(HistoryKey::Close) => self.finish(),
            Some(HistoryKey::Scroll(command)) => {
                self.view.scroll(command);
                self.needs_redraw = true;
            }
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

    fn bounds(total: usize, visible: usize, max_first: usize) -> HistoryBounds {
        HistoryBounds {
            total,
            visible,
            max_first,
        }
    }

    #[test]
    fn an_empty_history_has_no_visible_rows() {
        assert_eq!(visible_range(&[], 0, 500), (0, 0));
        assert_eq!(max_first(&[], 500), 0);
    }

    #[test]
    fn a_tall_row_is_always_shown() {
        assert_eq!(visible_range(&[900], 0, 500), (0, 1));
        assert_eq!(visible_range(&[100, 900, 100], 1, 500), (1, 2));
    }

    #[test]
    fn rows_are_packed_until_the_page_height_is_reached() {
        let heights = [100, 100, 100, 100];
        assert_eq!(visible_range(&heights, 0, 250), (0, 2));
        assert_eq!(visible_range(&heights, 1, 250), (1, 3));
        assert_eq!(visible_range(&heights, 3, 250), (3, 4));
        assert_eq!(max_first(&heights, 250), 2);
    }

    #[test]
    fn the_newest_page_starts_at_the_max_first_index() {
        let heights = [50, 50, 50, 50, 50];
        assert_eq!(max_first(&heights, 220), 1);
        assert_eq!(visible_range(&heights, 1, 220), (1, 5));
    }

    #[test]
    fn a_new_view_opens_at_the_newest_entry() {
        let mut view = HistoryView::new();
        view.reset(bounds(10, 3, 7));
        assert_eq!(view.first(), 7);
        assert_eq!(view.page_number(), 3);
        assert_eq!(view.page_count(), 3);
    }

    #[test]
    fn one_entry_navigation_clamps_at_both_ends() {
        let mut view = HistoryView::new();
        view.reset(bounds(10, 3, 7));
        view.scroll(HistoryCommand::Up);
        assert_eq!(view.first(), 6);
        view.scroll(HistoryCommand::Home);
        assert_eq!(view.first(), 0);
        view.scroll(HistoryCommand::Up);
        assert_eq!(view.first(), 0);
        view.scroll(HistoryCommand::End);
        assert_eq!(view.first(), 7);
        view.scroll(HistoryCommand::Down);
        assert_eq!(view.first(), 7);
    }

    #[test]
    fn page_and_wheel_commands_move_by_their_steps() {
        let mut view = HistoryView::new();
        view.reset(bounds(20, 4, 16));
        view.scroll(HistoryCommand::Home);
        view.scroll(HistoryCommand::PageDown);
        assert_eq!(view.first(), 4);
        view.scroll(HistoryCommand::PageUp);
        assert_eq!(view.first(), 0);
        view.scroll(HistoryCommand::WheelDown);
        assert_eq!(view.first(), 3);
        view.scroll(HistoryCommand::WheelUp);
        assert_eq!(view.first(), 0);
    }

    #[test]
    fn new_entries_follow_the_newest_only_while_browsing_the_newest_page() {
        let mut view = HistoryView::new();
        view.reset(bounds(10, 3, 7));
        view.update(bounds(11, 3, 8));
        assert_eq!(view.first(), 8);

        view.scroll(HistoryCommand::PageUp);
        assert_eq!(view.first(), 5);
        view.update(bounds(12, 3, 9));
        assert_eq!(view.first(), 5, "a scrolled page keeps its position");

        view.scroll(HistoryCommand::End);
        view.update(bounds(13, 3, 10));
        assert_eq!(view.first(), 10);
    }

    #[test]
    fn shrinking_bounds_clamp_the_first_index() {
        let mut view = HistoryView::new();
        view.reset(bounds(20, 4, 16));
        view.scroll(HistoryCommand::Home);
        view.scroll(HistoryCommand::PageDown);
        view.update(bounds(6, 4, 2));
        assert_eq!(view.first(), 2);
    }

    #[test]
    fn key_actions_cover_navigation_and_close() {
        assert_eq!(key_action(Keysym::Escape), Some(HistoryKey::Close));
        assert_eq!(key_action(Keysym::Return), Some(HistoryKey::Close));
        assert_eq!(
            key_action(Keysym::Page_Down),
            Some(HistoryKey::Scroll(HistoryCommand::PageDown))
        );
        assert_eq!(
            key_action(Keysym::Page_Up),
            Some(HistoryKey::Scroll(HistoryCommand::PageUp))
        );
        assert_eq!(
            key_action(Keysym::Home),
            Some(HistoryKey::Scroll(HistoryCommand::Home))
        );
        assert_eq!(
            key_action(Keysym::End),
            Some(HistoryKey::Scroll(HistoryCommand::End))
        );
        assert_eq!(key_action(Keysym::H), None);
    }

    #[test]
    fn the_wheel_moves_in_the_expected_direction() {
        assert_eq!(wheel_command(120), Some(HistoryCommand::WheelDown));
        assert_eq!(wheel_command(-120), Some(HistoryCommand::WheelUp));
        assert_eq!(wheel_command(0), None);
    }

    #[test]
    fn a_request_keeps_the_output_style_language_and_entries() {
        let output = OutputInfo::new("DP-1", 1920, 1080, 1.0).unwrap();
        let request = HistoryRequest::new(
            output,
            OverlayStyle::default(),
            Language::English,
            vec![HistoryEntry::ready("source", "translation")],
        )
        .unwrap();

        assert_eq!(request.output().name(), "DP-1");
        assert_eq!(request.language(), Language::English);
        assert_eq!(request.entries().len(), 1);
    }

    #[test]
    fn an_invalid_style_is_rejected_before_a_surface_is_created() {
        let output = OutputInfo::new("DP-1", 1920, 1080, 1.0).unwrap();
        let mut style = OverlayStyle::default();
        style.font_size = 0.0;
        let error = HistoryRequest::new(output, style, Language::Russian, Vec::new()).unwrap_err();
        assert!(matches!(error, HistoryError::Unavailable(_)));
    }

    #[test]
    #[ignore = "requires a live KWin Wayland session"]
    fn live_history_session_opens_and_cancels() {
        let output = crate::output::query_outputs()
            .expect("outputs")
            .into_iter()
            .next()
            .expect("an output");
        let request = HistoryRequest::new(
            output,
            OverlayStyle::default(),
            Language::Russian,
            vec![HistoryEntry::ready("source", "перевод")],
        )
        .expect("request");
        let session = HistorySession::start(request).expect("history reader starts");
        std::thread::sleep(Duration::from_millis(200));
        session.cancel();
        let outcome = session.wait().expect("history reader closes");
        assert_eq!(outcome, HistoryOutcome::Closed);
    }
}
