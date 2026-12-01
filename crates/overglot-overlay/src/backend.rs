use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver as EventReceiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use overglot_core::{
    InPlaceContent, OverlayBackend, OverlayError, OverlayEvent, OverlayHandle, OverlayMode,
    OverlayPlacement, OverlayRequest, OverlayStyle, PanelContent, PixelRect, Wake, WakingSender,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region},
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopSignal,
            channel::{Event as ChannelEvent, Sender, channel},
            ping::{Ping, make_ping},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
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
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_output, wl_shm, wl_surface},
};

#[cfg(test)]
use smithay_client_toolkit::reexports::calloop::ping::PingSource;

use crate::layout::{
    DamageRect, InPlaceScratch, PanelLayout, PanelRender, PanelScratch, RenderDamage, TextRenderer,
};
use crate::placement::{PanelAnchor, anchor, anchored_rect};

/// The production overlay backend: one `zwlr_layer_shell_v1` surface on a
/// dedicated Wayland connection and event loop.
#[derive(Default)]
pub struct LayerShellOverlayBackend {
    wake: Wake,
}

impl LayerShellOverlayBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl OverlayBackend for LayerShellOverlayBackend {
    fn name(&self) -> &'static str {
        "layer-shell"
    }

    fn set_wake(&mut self, wake: Wake) {
        self.wake = wake;
    }

    fn create(&mut self, request: OverlayRequest) -> Result<Box<dyn OverlayHandle>, OverlayError> {
        request.style().validate()?;
        let (setup_tx, setup_rx) = mpsc::sync_channel(1);
        let (events, events_rx) = mpsc::channel();
        let events = WakingSender::new(events, self.wake.clone());
        let thread_events = events.clone();
        let join = thread::Builder::new()
            .name("overglot-overlay".into())
            .spawn(move || run_thread(request, setup_tx, thread_events))
            .map_err(|error| OverlayError::Unavailable(error.to_string()))?;

        match setup_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok((commands, latest, wake, epoch, capture_gate))) => {
                Ok(Box::new(LayerShellHandle {
                    commands: Some(commands),
                    join: Some(join),
                    latest,
                    wake,
                    events,
                    events_rx,
                    epoch,
                    capture_gate,
                }))
            }
            Ok(Err(error)) => {
                let _ = join.join();
                Err(error)
            }
            Err(_) => {
                let _ = join.join();
                Err(OverlayError::Unavailable(
                    "overlay thread did not become ready".into(),
                ))
            }
        }
    }
}

type SetupSender = SyncSender<
    Result<
        (
            Sender<Command>,
            Arc<Mutex<LatestShow>>,
            Ping,
            Arc<AtomicU64>,
            Arc<CaptureGate>,
        ),
        OverlayError,
    >,
>;

enum Command {
    Hide {
        reply: SyncSender<Result<(), OverlayError>>,
    },
    Shutdown,
}

/// A two-step gate for surfaces that must be excluded from capture before
/// their first buffer is attached. The runtime requires exclusion, then
/// confirms it after KWin reports the surface as excluded.
#[derive(Default)]
struct CaptureGate {
    required: AtomicBool,
    confirmed: AtomicBool,
}

impl CaptureGate {
    fn require(&self, required: bool) {
        self.required.store(required, Ordering::SeqCst);
        self.confirmed.store(!required, Ordering::SeqCst);
    }

    fn confirm(&self) {
        self.confirmed.store(true, Ordering::SeqCst);
    }

    fn blocked(&self) -> bool {
        self.required.load(Ordering::SeqCst) && !self.confirmed.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum OverlayContent {
    Panel(PanelContent),
    InPlace(InPlaceContent),
}

/// The only content waiting to be rendered. Submitting newer content replaces
/// it, so a burst of streamed updates collapses to the newest one.
#[derive(Default)]
struct LatestShow {
    pending: Option<OverlayContent>,
}

impl LatestShow {
    fn submit(&mut self, content: OverlayContent) -> u64 {
        if self.pending.replace(content).is_some() {
            1
        } else {
            0
        }
    }

    fn take(&mut self) -> Option<OverlayContent> {
        self.pending.take()
    }

    fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    fn in_place_pending(&self) -> bool {
        matches!(self.pending, Some(OverlayContent::InPlace(_)))
    }

    /// Drops a pending panel and returns 1 when one was present.
    fn discard(&mut self) -> u64 {
        if self.pending.take().is_some() { 1 } else { 0 }
    }
}

/// A snapshot of the surface generation. Hide and destroy bump the generation
/// so a render that started earlier is not attached afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RenderEpoch(u64);

impl RenderEpoch {
    fn current(epoch: &AtomicU64) -> Self {
        Self(epoch.load(Ordering::SeqCst))
    }

    fn is_current(self, epoch: &AtomicU64) -> bool {
        self.0 == epoch.load(Ordering::SeqCst)
    }
}

struct LayerShellHandle {
    commands: Option<Sender<Command>>,
    join: Option<JoinHandle<()>>,
    latest: Arc<Mutex<LatestShow>>,
    wake: Ping,
    events: WakingSender<OverlayEvent>,
    events_rx: EventReceiver<OverlayEvent>,
    epoch: Arc<AtomicU64>,
    capture_gate: Arc<CaptureGate>,
}

impl LayerShellHandle {
    fn send(&self, command: Command) -> Result<(), OverlayError> {
        let commands = self
            .commands
            .as_ref()
            .ok_or_else(|| OverlayError::Unavailable("overlay is closed".into()))?;
        commands
            .send(command)
            .map_err(|_| OverlayError::Unavailable("overlay thread ended".into()))
    }

    fn request(&self, command: Command) -> Result<(), OverlayError> {
        self.send(command)?;
        Ok(())
    }

    fn ensure_open(&self) -> Result<(), OverlayError> {
        if self.commands.is_none() {
            return Err(OverlayError::Unavailable("overlay is closed".into()));
        }
        if self.join.as_ref().is_some_and(JoinHandle::is_finished) {
            return Err(OverlayError::Unavailable("overlay thread ended".into()));
        }
        Ok(())
    }

    fn notify_superseded(&self, count: u64) {
        if count > 0 {
            let _ = self.events.send(OverlayEvent::Superseded { count });
        }
    }
}

impl OverlayHandle for LayerShellHandle {
    fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError> {
        self.ensure_open()?;
        let superseded = {
            let mut latest = self
                .latest
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            latest.submit(OverlayContent::Panel(panel.clone()))
        };
        self.notify_superseded(superseded);
        self.wake.ping();
        Ok(())
    }

    fn show_in_place(&mut self, content: &InPlaceContent) -> Result<(), OverlayError> {
        self.ensure_open()?;
        let superseded = {
            let mut latest = self
                .latest
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            latest.submit(OverlayContent::InPlace(content.clone()))
        };
        self.notify_superseded(superseded);
        self.wake.ping();
        Ok(())
    }

    fn hide(&mut self) -> Result<(), OverlayError> {
        let discarded = {
            let mut latest = self
                .latest
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            latest.discard()
        };
        self.notify_superseded(discarded);
        self.epoch.fetch_add(1, Ordering::SeqCst);
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.request(Command::Hide { reply: reply_tx })?;
        reply_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| OverlayError::Unavailable("overlay did not respond".into()))?
    }

    fn destroy(&mut self) {
        let discarded = {
            let mut latest = self
                .latest
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            latest.discard()
        };
        self.notify_superseded(discarded);
        self.epoch.fetch_add(1, Ordering::SeqCst);
        if let Some(commands) = self.commands.take() {
            let _ = commands.send(Command::Shutdown);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }

    fn require_capture_exclusion(&mut self, required: bool) -> Result<(), OverlayError> {
        self.ensure_open()?;
        self.capture_gate.require(required);
        self.wake.ping();
        Ok(())
    }

    fn confirm_capture_exclusion(&mut self) -> Result<(), OverlayError> {
        self.ensure_open()?;
        self.capture_gate.confirm();
        self.wake.ping();
        Ok(())
    }

    fn poll_event(&mut self) -> Option<OverlayEvent> {
        self.events_rx.try_recv().ok()
    }
}

impl Drop for LayerShellHandle {
    fn drop(&mut self) {
        self.destroy();
    }
}

struct Prepared {
    render: PanelRender,
    entry_texts: Vec<String>,
    in_place: bool,
}

const BUFFER_RING_CAPACITY: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BufferChoice {
    Reuse(usize),
    Allocate,
}

fn choose_buffer(size_matches: bool, writable: &[bool]) -> BufferChoice {
    if size_matches && let Some(index) = writable.iter().position(|writable| *writable) {
        return BufferChoice::Reuse(index);
    }
    BufferChoice::Allocate
}

/// How the accepted panel must be copied into a writable buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BufferCopy {
    /// The buffer already contains the accepted panel.
    None,
    /// The buffer contains the immediately preceding panel, so the scratch
    /// damage describes the complete delta.
    Incremental,
    /// The buffer content is unknown, older, or invalidated.
    Full,
}

fn copy_plan(
    force_full: bool,
    buffer_version: Option<u64>,
    content_version: u64,
    previous_content_version: u64,
) -> BufferCopy {
    if force_full {
        return BufferCopy::Full;
    }
    if buffer_version == Some(content_version) {
        BufferCopy::None
    } else if buffer_version == Some(previous_content_version) {
        BufferCopy::Incremental
    } else {
        BufferCopy::Full
    }
}

fn repaint_required(damage: &RenderDamage, force_full: bool) -> bool {
    force_full || !matches!(damage, RenderDamage::Slots(slots) if slots.is_empty())
}

struct BufferRing<B> {
    size: Option<(u32, u32)>,
    buffers: Vec<B>,
    versions: Vec<Option<u64>>,
}

/// Limits commits to one per compositor frame, but never blocks longer than
/// this when the compositor does not deliver a frame callback (for example
/// while the screen is static).
const FRAME_TIMEOUT: Duration = Duration::from_millis(50);

/// Limits commits to one per compositor frame. The newest prepared panel is
/// kept and drawn when the frame callback arrives, or after `FRAME_TIMEOUT`.
#[derive(Default)]
struct CommitPacer {
    frame_started: Option<Instant>,
    pending: bool,
}

impl CommitPacer {
    fn ready(&self) -> bool {
        self.frame_started
            .is_none_or(|started| started.elapsed() >= FRAME_TIMEOUT)
    }

    fn begin_commit(&mut self) {
        self.frame_started = Some(Instant::now());
        self.pending = false;
    }

    fn defer(&mut self) {
        self.pending = true;
    }

    /// Finishes the outstanding frame and reports whether a panel is waiting.
    fn frame_done(&mut self) -> bool {
        self.frame_started = None;
        let pending = self.pending;
        self.pending = false;
        pending
    }

    /// Hide is not frame-paced; it must remove the surface immediately.
    fn hide(&mut self) {
        self.frame_started = None;
        self.pending = false;
    }
}

impl<B> Default for BufferRing<B> {
    fn default() -> Self {
        Self {
            size: None,
            buffers: Vec::new(),
            versions: Vec::new(),
        }
    }
}

impl<B> BufferRing<B> {
    /// Clears buffers when the panel size changes and reports whether it did.
    fn prepare(&mut self, width: u32, height: u32) -> bool {
        if self.size != Some((width, height)) {
            self.size = Some((width, height));
            self.buffers.clear();
            self.versions.clear();
            true
        } else {
            false
        }
    }

    /// Marks every buffer as lacking a complete panel, so the next draw copies
    /// the whole scratch instead of reusing partial content.
    fn invalidate(&mut self) {
        self.versions.fill(None);
    }

    fn version(&self, index: usize) -> Option<u64> {
        self.versions.get(index).copied().flatten()
    }

    fn record_version(&mut self, index: usize, version: u64) {
        if let Some(stored) = self.versions.get_mut(index) {
            *stored = Some(version);
        }
    }
}

impl BufferRing<Buffer> {
    /// Selects a reusable buffer or allocates one. The returned content version
    /// is `None` for a buffer that has never held a panel.
    fn acquire(
        &mut self,
        pool: &mut SlotPool,
        width: u32,
        height: u32,
    ) -> Result<(usize, Option<u64>), OverlayError> {
        let resized = self.prepare(width, height);
        let writable: Vec<bool> = self
            .buffers
            .iter()
            .map(|buffer| buffer.canvas(pool).is_some())
            .collect();
        match choose_buffer(!resized, &writable) {
            BufferChoice::Reuse(index) => {
                let version = self.version(index);
                Ok((index, version))
            }
            BufferChoice::Allocate => {
                if self.buffers.len() >= BUFFER_RING_CAPACITY {
                    self.buffers.remove(0);
                    self.versions.remove(0);
                }
                let stride = width as i32 * 4;
                let (buffer, _) = pool
                    .create_buffer(
                        width as i32,
                        height as i32,
                        stride,
                        wl_shm::Format::Argb8888,
                    )
                    .map_err(|error| OverlayError::Render(error.to_string()))?;
                self.buffers.push(buffer);
                self.versions.push(None);
                Ok((self.buffers.len() - 1, None))
            }
        }
    }

    fn canvas<'a>(&'a self, index: usize, pool: &'a mut SlotPool) -> Option<&'a mut [u8]> {
        self.buffers.get(index)?.canvas(pool)
    }

    fn attach(&self, index: usize, surface: &wl_surface::WlSurface) -> Result<(), OverlayError> {
        self.buffers
            .get(index)
            .ok_or_else(|| OverlayError::Render("panel buffer is missing".into()))?
            .attach_to(surface)
            .map_err(|error| OverlayError::Render(error.to_string()))
    }
}

/// Geometry derived from the style, output, and capture region. The anchor is
/// chosen from the maximum panel height; the current rectangle follows the
/// populated slots.
struct PanelGeometry {
    scale: u32,
    scaled_style: OverlayStyle,
    physical_width: u32,
    logical_width: u32,
    max_logical_height: u32,
    anchor: PanelAnchor,
    output: overglot_core::OutputInfo,
    avoid_region: PixelRect,
    position: overglot_core::OverlayPosition,
}

impl PanelGeometry {
    fn new(request: &OverlayRequest) -> Result<Self, OverlayError> {
        let scale = request.output().scale_factor().round().clamp(1.0, 4.0) as u32;
        let scaled_style = scaled_style(request.style(), scale as f32);
        let output_width = request
            .output()
            .logical_width()
            .saturating_mul(scale)
            .max(1);
        let maximum = PanelLayout::new(&scaled_style, output_width)?;
        let logical_width = maximum.width.div_ceil(scale).max(1);
        let max_logical_height = maximum.height.div_ceil(scale).max(1);
        let position = request.position();
        let anchor = anchor(
            request.output(),
            request.avoid_region(),
            logical_width,
            max_logical_height,
            &position,
        )?;
        Ok(Self {
            scale,
            scaled_style,
            physical_width: maximum.width,
            logical_width,
            max_logical_height: max_logical_height.max(1),
            anchor,
            output: request.output().clone(),
            avoid_region: request.avoid_region(),
            position,
        })
    }

    fn logical_height(&self, physical_height: u32) -> u32 {
        physical_height.div_ceil(self.scale).max(1)
    }

    #[cfg(test)]
    fn logical_height_for_slots(&self, slots: u32) -> Result<u32, OverlayError> {
        let layout = PanelLayout::with_slots(&self.scaled_style, self.physical_width, slots)?;
        Ok(self.logical_height(layout.height))
    }

    /// Physical height the live panel may use without leaving the output or
    /// growing into an OCR region that the maximum footprint avoids.
    fn render_height_budget(&self) -> u32 {
        let output_height = i64::from(self.output.logical_height());
        let region = self.avoid_region;
        let panel_left = i64::from(self.anchor.x);
        let panel_right = panel_left + i64::from(self.logical_width);
        let overlaps_region_x =
            panel_left < i64::from(region.right()) && i64::from(region.x()) < panel_right;
        let logical = match self.anchor.side {
            OverlayPlacement::Below => output_height - self.anchor.edge,
            OverlayPlacement::Above => self.anchor.edge,
            OverlayPlacement::Overlay => output_height,
            OverlayPlacement::Manual => {
                let footprint_top = self.anchor.edge - i64::from(self.max_logical_height);
                if overlaps_region_x && footprint_top >= i64::from(region.bottom()) {
                    self.anchor.edge - i64::from(region.bottom())
                } else {
                    self.anchor.edge
                }
            }
        };
        let logical = logical.clamp(0, output_height) as u32;
        logical.saturating_mul(self.scale).max(1)
    }

    fn placed(&self, logical_height: u32) -> Result<PixelRect, OverlayError> {
        anchored_rect(
            &self.output,
            self.avoid_region,
            self.anchor,
            self.logical_width,
            logical_height,
            &self.position,
        )
    }

    fn maximum_placed(&self) -> Result<PixelRect, OverlayError> {
        self.placed(self.max_logical_height)
    }
}

/// Geometry of the transparent surface that exactly covers the OCR region.
/// Block rectangles are surface-local logical pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InPlaceGeometry {
    scale: u32,
    logical_width: u32,
    logical_height: u32,
    physical_width: u32,
    physical_height: u32,
    placed: PixelRect,
}

impl InPlaceGeometry {
    fn new(request: &OverlayRequest) -> Result<Self, OverlayError> {
        let scale = request.output().scale_factor().round().clamp(1.0, 4.0) as u32;
        let placed = request.avoid_region();
        let logical_width = placed.width();
        let logical_height = placed.height();
        Ok(Self {
            scale,
            logical_width,
            logical_height,
            physical_width: logical_width.saturating_mul(scale).max(1),
            physical_height: logical_height.saturating_mul(scale).max(1),
            placed,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CurrentPanel {
    physical_width: u32,
    physical_height: u32,
    placed: PixelRect,
}

/// The in-place surface is created at the region size before any content is
/// accepted, so the first content must not trigger a resize. KWin does not
/// send another configure for an unchanged size, leaving the surface blank.
fn in_place_geometry_changed(current: Option<CurrentPanel>, next: CurrentPanel) -> bool {
    current.is_some_and(|current| current != next)
}

fn run_thread(request: OverlayRequest, setup_tx: SetupSender, events: WakingSender<OverlayEvent>) {
    match setup(request, events) {
        Ok((command_tx, latest, wake, epoch, capture_gate, mut event_loop, mut state)) => {
            if setup_tx
                .send(Ok((command_tx, latest, wake, epoch, capture_gate)))
                .is_err()
            {
                return;
            }
            let _ = event_loop.run(None, &mut state, |_| {});
        }
        Err(error) => {
            let _ = setup_tx.send(Err(error));
        }
    }
}

type SetupResult = Result<
    (
        Sender<Command>,
        Arc<Mutex<LatestShow>>,
        Ping,
        Arc<AtomicU64>,
        Arc<CaptureGate>,
        EventLoop<'static, State>,
        State,
    ),
    OverlayError,
>;

fn setup(request: OverlayRequest, events: WakingSender<OverlayEvent>) -> SetupResult {
    let connection = Connection::connect_to_env()
        .map_err(|error| OverlayError::Unavailable(format!("Wayland connection: {error}")))?;
    let (globals, mut event_queue) = registry_queue_init(&connection)
        .map_err(|error| OverlayError::Unavailable(format!("Wayland registry: {error}")))?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|error| OverlayError::Unavailable(format!("wl_compositor: {error}")))?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|error| {
        OverlayError::Unavailable(format!("zwlr_layer_shell_v1 is not available: {error}"))
    })?;
    let shm = Shm::bind(&globals, &qh)
        .map_err(|error| OverlayError::Unavailable(format!("wl_shm: {error}")))?;
    let pool = SlotPool::new(8 * 1024 * 1024, &shm)
        .map_err(|error| OverlayError::Unavailable(format!("shared memory pool: {error}")))?;
    let mode = request.mode();
    let geometry = PanelGeometry::new(&request)?;
    let in_place_geometry = InPlaceGeometry::new(&request)?;
    let (wake, wake_source) = make_ping()
        .map_err(|error| OverlayError::Unavailable(format!("overlay wake source: {error}")))?;
    let latest = Arc::new(Mutex::new(LatestShow::default()));
    let epoch = Arc::new(AtomicU64::new(0));
    let capture_gate = Arc::new(CaptureGate::default());

    let event_loop = EventLoop::<State>::try_new()
        .map_err(|error| OverlayError::Unavailable(format!("event loop: {error}")))?;
    let signal = event_loop.get_signal();
    let mut state = State {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        shm,
        pool,
        buffers: BufferRing::default(),
        qh,
        output: None,
        output_name: request.output().name().to_owned(),
        layer: None,
        gate_buffer: None,
        mode,
        geometry,
        in_place_geometry,
        renderer: TextRenderer::new(),
        scratch: PanelScratch::default(),
        in_place_scratch: InPlaceScratch::default(),
        pacer: CommitPacer::default(),
        force_full: false,
        prepared: None,
        committed_panel: None,
        current: None,
        configured: false,
        hidden: false,
        closed: false,
        capture_gate: Arc::clone(&capture_gate),
        latest: Arc::clone(&latest),
        events,
        epoch: Arc::clone(&epoch),
        signal,
    };

    event_queue
        .roundtrip(&mut state)
        .map_err(|error| OverlayError::Unavailable(format!("Wayland roundtrip: {error}")))?;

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
        OverlayError::Unavailable(format!("output {} was not found", state.output_name))
    })?;
    state.output = Some(output);

    let handle = event_loop.handle();
    WaylandSource::new(connection, event_queue)
        .insert(handle.clone())
        .map_err(|error| OverlayError::Unavailable(format!("Wayland source: {error}")))?;

    let (command_tx, command_rx) = channel();
    handle
        .insert_source(command_rx, |event, _, state| {
            if let ChannelEvent::Msg(command) = event {
                state.handle_command(command);
            }
        })
        .map_err(|error| OverlayError::Unavailable(format!("command source: {error}")))?;
    handle
        .insert_source(wake_source, |(), _, state| state.on_wake())
        .map_err(|error| OverlayError::Unavailable(format!("overlay wake source: {error}")))?;

    Ok((
        command_tx,
        latest,
        wake,
        epoch,
        capture_gate,
        event_loop,
        state,
    ))
}

fn completion_event(result: Result<(), OverlayError>, duration_ms: u64) -> OverlayEvent {
    match result {
        Ok(()) => OverlayEvent::Rendered { duration_ms },
        Err(error) => OverlayEvent::Failed(error),
    }
}

struct State {
    registry_state: RegistryState,
    output_state: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: SlotPool,
    buffers: BufferRing<Buffer>,
    qh: QueueHandle<State>,
    output: Option<wl_output::WlOutput>,
    output_name: String,
    layer: Option<LayerSurface>,
    gate_buffer: Option<Buffer>,
    mode: OverlayMode,
    geometry: PanelGeometry,
    in_place_geometry: InPlaceGeometry,
    renderer: TextRenderer,
    scratch: PanelScratch,
    in_place_scratch: InPlaceScratch,
    pacer: CommitPacer,
    force_full: bool,
    prepared: Option<Prepared>,
    committed_panel: Option<Vec<String>>,
    current: Option<CurrentPanel>,
    configured: bool,
    hidden: bool,
    closed: bool,
    capture_gate: Arc<CaptureGate>,
    latest: Arc<Mutex<LatestShow>>,
    events: WakingSender<OverlayEvent>,
    epoch: Arc<AtomicU64>,
    signal: LoopSignal,
}

impl State {
    fn handle_command(&mut self, command: Command) {
        match command {
            Command::Hide { reply } => {
                let result = self.hide();
                let _ = reply.send(result);
            }
            Command::Shutdown => {
                self.signal.stop();
            }
        }
    }

    fn on_wake(&mut self) {
        if self.capture_gate.blocked() {
            let has_pending = {
                let latest = self
                    .latest
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                latest.has_pending()
            };
            if has_pending && let Err(error) = self.prepare_gated_surface() {
                let _ = self.events.send(OverlayEvent::Failed(error));
            }
            return;
        }

        let content = {
            let mut latest = self
                .latest
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            latest.take()
        };
        let Some(content) = content else {
            return;
        };
        let started = Instant::now();
        let result = match &content {
            OverlayContent::Panel(panel) => self.show(panel),
            OverlayContent::InPlace(content) => self.show_in_place(content),
        };
        let duration_ms = started.elapsed().as_millis() as u64;
        let event = completion_event(result, duration_ms);
        let _ = self.events.send(event);
    }

    fn prepare_gated_surface(&mut self) -> Result<(), OverlayError> {
        if self.layer.is_some() {
            return Ok(());
        }
        let in_place = {
            let latest = self
                .latest
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            latest.in_place_pending()
        };
        if in_place {
            self.mode = OverlayMode::InPlace;
            let placed = self.in_place_geometry.placed;
            self.prepare_surface(self.in_place_geometry.logical_height, placed)
        } else {
            self.mode = OverlayMode::Panel;
            let placed = self.geometry.maximum_placed()?;
            self.prepare_surface(self.geometry.max_logical_height, placed)
        }
    }

    /// Attaches a fully transparent buffer after the layer-shell configure
    /// event. KWin does not announce the window until it has a mapped buffer;
    /// the script marks it excluded before the real panel is drawn.
    fn attach_gate_buffer(&mut self) -> Result<(), OverlayError> {
        let Some(layer) = &self.layer else {
            return Ok(());
        };
        if self.gate_buffer.is_some() {
            return Ok(());
        }
        let (width, height) = match self.mode {
            OverlayMode::Panel => (
                self.geometry
                    .logical_width
                    .saturating_mul(self.geometry.scale)
                    .max(1),
                self.geometry
                    .max_logical_height
                    .saturating_mul(self.geometry.scale)
                    .max(1),
            ),
            OverlayMode::InPlace => (
                self.in_place_geometry.physical_width,
                self.in_place_geometry.physical_height,
            ),
        };
        let scale = match self.mode {
            OverlayMode::Panel => self.geometry.scale,
            OverlayMode::InPlace => self.in_place_geometry.scale,
        };
        let stride = width as i32 * 4;
        let (buffer, canvas) = self
            .pool
            .create_buffer(
                width as i32,
                height as i32,
                stride,
                wl_shm::Format::Argb8888,
            )
            .map_err(|error| OverlayError::Render(error.to_string()))?;
        canvas.fill(0);
        let surface = layer.wl_surface();
        surface.set_buffer_scale(scale as i32);
        buffer
            .attach_to(surface)
            .map_err(|error| OverlayError::Render(error.to_string()))?;
        surface.damage_buffer(0, 0, width as i32, height as i32);
        layer.commit();
        self.gate_buffer = Some(buffer);
        Ok(())
    }

    fn prepare_surface(
        &mut self,
        logical_height: u32,
        placed: PixelRect,
    ) -> Result<(), OverlayError> {
        if self.layer.is_some() {
            return Ok(());
        }
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface,
            Layer::Overlay,
            Some("overglot"),
            self.output.as_ref(),
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        let logical_width = match self.mode {
            OverlayMode::Panel => self.geometry.logical_width,
            OverlayMode::InPlace => self.in_place_geometry.logical_width,
        };
        layer.set_size(logical_width, logical_height);
        layer.set_margin(placed.y() as i32, 0, 0, placed.x() as i32);
        let empty = Region::new(&self.compositor)
            .map_err(|error| OverlayError::Render(error.to_string()))?;
        layer.set_input_region(Some(empty.wl_region()));
        layer.commit();
        drop(empty);
        self.layer = Some(layer);
        self.configured = false;
        self.hidden = false;
        Ok(())
    }

    fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError> {
        if self.closed {
            return Err(OverlayError::Unavailable(
                "overlay surface was closed".into(),
            ));
        }
        self.mode = OverlayMode::Panel;
        let epoch = RenderEpoch::current(&self.epoch);
        let budget = self.geometry.render_height_budget();
        let render = self.renderer.render_panel_into_bounded(
            panel,
            &self.geometry.scaled_style,
            self.geometry.physical_width,
            budget,
            &mut self.scratch,
        )?;
        if !epoch.is_current(&self.epoch) {
            return Ok(());
        }
        let logical_height = self.geometry.logical_height(render.height);
        let placed = self.geometry.placed(logical_height)?;
        let current = CurrentPanel {
            physical_width: render.width,
            physical_height: render.height,
            placed,
        };
        let geometry_changed = self.current != Some(current);
        self.current = Some(current);
        self.prepared = Some(Prepared {
            render,
            entry_texts: panel
                .entries()
                .iter()
                .map(|entry| entry.text().to_owned())
                .collect(),
            in_place: false,
        });
        self.hidden = false;

        if self.layer.is_none() {
            self.prepare_surface(logical_height, placed)?;
            return Ok(());
        }

        if geometry_changed {
            let Some(layer) = &self.layer else {
                return Ok(());
            };
            layer.set_size(self.geometry.logical_width, logical_height);
            layer.set_margin(placed.y() as i32, 0, 0, placed.x() as i32);
            layer.commit();
            self.configured = false;
            return Ok(());
        }

        if self.configured {
            self.draw(epoch)?;
        }
        Ok(())
    }

    fn show_in_place(&mut self, content: &InPlaceContent) -> Result<(), OverlayError> {
        if self.closed {
            return Err(OverlayError::Unavailable(
                "overlay surface was closed".into(),
            ));
        }
        let epoch = RenderEpoch::current(&self.epoch);
        let geometry = &self.in_place_geometry;
        let render = self.renderer.render_in_place_into(
            content,
            &self.geometry.scaled_style,
            geometry.physical_width,
            geometry.physical_height,
            &mut self.in_place_scratch,
        )?;
        if !epoch.is_current(&self.epoch) {
            return Ok(());
        }
        let current = CurrentPanel {
            physical_width: render.width,
            physical_height: render.height,
            placed: geometry.placed,
        };
        let geometry_changed = in_place_geometry_changed(self.current, current);
        self.current = Some(current);
        self.prepared = Some(Prepared {
            render,
            entry_texts: content
                .blocks()
                .iter()
                .map(|block| block.text().to_owned())
                .collect(),
            in_place: true,
        });
        self.mode = OverlayMode::InPlace;
        self.hidden = false;

        if self.layer.is_none() {
            self.prepare_surface(geometry.logical_height, geometry.placed)?;
            return Ok(());
        }

        if geometry_changed {
            let Some(layer) = &self.layer else {
                return Ok(());
            };
            layer.set_size(geometry.logical_width, geometry.logical_height);
            layer.set_margin(geometry.placed.y() as i32, 0, 0, geometry.placed.x() as i32);
            layer.commit();
            self.configured = false;
            return Ok(());
        }

        if self.configured {
            self.draw(epoch)?;
        }
        Ok(())
    }

    fn hide(&mut self) -> Result<(), OverlayError> {
        self.prepared = None;
        self.pacer.hide();
        // The attached buffer is cleared, so the next show must repaint even
        // when the accepted panel is identical to the last one.
        self.force_full = true;
        self.committed_panel = None;
        if self.layer.is_none() {
            return Ok(());
        }
        self.hidden = true;
        if self.configured {
            self.draw_hidden()?;
        }
        Ok(())
    }

    fn draw(&mut self, epoch: RenderEpoch) -> Result<(), OverlayError> {
        if self.capture_gate.blocked() {
            return Ok(());
        }
        let Some(prepared) = &self.prepared else {
            return Ok(());
        };
        let Some(layer) = &self.layer else {
            return Ok(());
        };
        let render = &prepared.render;
        let in_place = prepared.in_place;
        if !repaint_required(&render.damage, self.force_full) {
            return Ok(());
        }
        if self.hidden {
            return Ok(());
        }
        if !self.pacer.ready() {
            self.pacer.defer();
            self.force_full = true;
            return Ok(());
        }
        let width = render.width;
        let height = render.height;
        let (buffer, buffer_version) = self.buffers.acquire(&mut self.pool, width, height)?;
        let canvas = self
            .buffers
            .canvas(buffer, &mut self.pool)
            .ok_or_else(|| OverlayError::Render("panel buffer is not writable".into()))?;
        let pixels = if in_place {
            self.in_place_scratch.pixels()
        } else {
            self.scratch.pixels()
        }
        .ok_or_else(|| OverlayError::Render("overlay pixels are missing".into()))?;
        let surface = layer.wl_surface();
        surface.set_buffer_scale(self.geometry.scale as i32);
        let damage_rects = match &render.damage {
            RenderDamage::Slots(slots) => self.scratch.damage_rects(slots),
            RenderDamage::Full => Vec::new(),
        };
        let force_full = self.force_full || matches!(render.damage, RenderDamage::Full);
        let plan = copy_plan(
            force_full,
            buffer_version,
            render.content_version,
            render.previous_content_version,
        );
        copy_panel_with_plan(pixels, width, canvas, plan, &damage_rects);
        match plan {
            BufferCopy::None => {}
            BufferCopy::Full => surface.damage_buffer(0, 0, width as i32, height as i32),
            BufferCopy::Incremental => {
                for rect in &damage_rects {
                    surface.damage_buffer(
                        rect.x as i32,
                        rect.y as i32,
                        rect.width as i32,
                        rect.height as i32,
                    );
                }
            }
        }
        if !epoch.is_current(&self.epoch) {
            return Ok(());
        }
        self.buffers.attach(buffer, surface)?;
        layer.commit();
        self.buffers.record_version(buffer, render.content_version);
        let entry_texts = prepared.entry_texts.clone();
        if self.committed_panel.as_ref() != Some(&entry_texts) {
            tracing::debug!(panel = ?entry_texts, "overlay committed panel");
            self.committed_panel = Some(entry_texts);
        }
        self.force_full = false;
        self.pacer.begin_commit();
        let _ = surface.frame(&self.qh, FrameCallbackData(surface.clone()));
        Ok(())
    }

    fn draw_hidden(&mut self) -> Result<(), OverlayError> {
        self.pacer.hide();
        let Some(current) = self.current else {
            return Ok(());
        };
        let Some(layer) = &self.layer else {
            return Ok(());
        };
        let width = current.physical_width;
        let height = current.physical_height;
        let (buffer, _buffer_version) = self.buffers.acquire(&mut self.pool, width, height)?;
        let canvas = self
            .buffers
            .canvas(buffer, &mut self.pool)
            .ok_or_else(|| OverlayError::Render("hidden buffer is not writable".into()))?;
        canvas.fill(0);
        let surface = layer.wl_surface();
        surface.set_buffer_scale(self.geometry.scale as i32);
        surface.damage_buffer(0, 0, width as i32, height as i32);
        self.buffers.attach(buffer, surface)?;
        layer.commit();
        self.buffers.invalidate();
        Ok(())
    }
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
        if self.pacer.frame_done()
            && let Err(error) = self.draw(RenderEpoch::current(&self.epoch))
        {
            let _ = self.events.send(OverlayEvent::Failed(error));
        }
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
        _output: wl_output::WlOutput,
    ) {
    }
}

impl LayerShellHandler for State {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
        self.closed = true;
        self.signal.stop();
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        _configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        self.configured = true;
        if !self.hidden && self.capture_gate.blocked() {
            if let Err(error) = self.attach_gate_buffer() {
                tracing::warn!(%error, "overlay capture gate buffer failed");
            }
            return;
        }
        let result = if self.hidden {
            self.draw_hidden()
        } else {
            self.draw(RenderEpoch::current(&self.epoch))
        };
        if let Err(error) = result {
            tracing::warn!(%error, "overlay draw failed");
        }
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
    registry_handlers![OutputState];
}

smithay_client_toolkit::delegate_registry!(State);
smithay_client_toolkit::delegate_dispatch2!(State);

/// Converts premultiplied RGBA bytes to the little-endian ARGB8888 layout
/// expected by `wl_shm`.
pub fn copy_argb(rgba: &[u8], canvas: &mut [u8]) {
    let (source_pixels, _) = rgba.as_chunks::<4>();
    let (destination_pixels, _) = canvas.as_chunks_mut::<4>();
    for (source, destination) in source_pixels.iter().zip(destination_pixels) {
        destination[0] = source[2];
        destination[1] = source[1];
        destination[2] = source[0];
        destination[3] = source[3];
    }
}

/// Copies one rectangle from the premultiplied RGBA panel to the ARGB canvas.
fn copy_argb_rect(rgba: &[u8], width: u32, canvas: &mut [u8], rect: DamageRect) {
    let stride = width as usize * 4;
    for y in rect.y..rect.y.saturating_add(rect.height) {
        let start = y as usize * stride + rect.x as usize * 4;
        let end = start + rect.width as usize * 4;
        if let (Some(source), Some(destination)) =
            (rgba.get(start..end), canvas.get_mut(start..end))
        {
            copy_argb(source, destination);
        }
    }
}

fn copy_panel_with_plan(
    pixels: &[u8],
    width: u32,
    canvas: &mut [u8],
    plan: BufferCopy,
    damage_rects: &[DamageRect],
) {
    match plan {
        BufferCopy::None => {}
        BufferCopy::Full => copy_argb(pixels, canvas),
        BufferCopy::Incremental => {
            for &rect in damage_rects {
                copy_argb_rect(pixels, width, canvas, rect);
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_argb_swizzles_rgba_to_argb() {
        let rgba = [10, 20, 30, 40, 50, 60, 70, 80];
        let mut canvas = [0u8; 8];
        copy_argb(&rgba, &mut canvas);
        assert_eq!(canvas, [30, 20, 10, 40, 70, 60, 50, 80]);
    }

    #[test]
    fn scaled_style_scales_layout_units() {
        let style = OverlayStyle {
            font_family: Some("Noto Sans".into()),
            ..OverlayStyle::default()
        };
        let scaled = scaled_style(&style, 2.0);
        assert_eq!(scaled.font_size, style.font_size * 2.0);
        assert_eq!(scaled.padding, style.padding * 2.0);
        assert_eq!(scaled.corner_radius, style.corner_radius * 2.0);
        assert_eq!(scaled.max_width_px, style.max_width_px * 2);
        assert_eq!(scaled.font_family, style.font_family);
    }

    #[test]
    fn panel_geometry_below_grows_down_with_a_fixed_top_edge() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let request = OverlayRequest::new(
            output,
            PixelRect::new(100, 100, 800, 100).unwrap(),
            OverlayStyle::default(),
            overglot_core::OverlayPosition::default(),
        )
        .unwrap();
        let geometry = PanelGeometry::new(&request).unwrap();
        let one = geometry
            .placed(geometry.logical_height_for_slots(1).unwrap())
            .unwrap();
        let two = geometry
            .placed(geometry.logical_height_for_slots(2).unwrap())
            .unwrap();

        assert_eq!(geometry.anchor.side, overglot_core::OverlayPlacement::Below);
        assert_eq!(one.y(), 224);
        assert_eq!(two.y(), 224);
        assert_eq!(one.x(), two.x());
        assert!(two.height() > one.height());
    }

    #[test]
    fn panel_geometry_above_grows_up_with_a_fixed_bottom_edge() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let request = OverlayRequest::new(
            output,
            PixelRect::new(100, 900, 800, 100).unwrap(),
            OverlayStyle::default(),
            overglot_core::OverlayPosition::default(),
        )
        .unwrap();
        let geometry = PanelGeometry::new(&request).unwrap();
        let one = geometry
            .placed(geometry.logical_height_for_slots(1).unwrap())
            .unwrap();
        let two = geometry
            .placed(geometry.logical_height_for_slots(2).unwrap())
            .unwrap();

        assert_eq!(geometry.anchor.side, overglot_core::OverlayPlacement::Above);
        assert_eq!(one.bottom(), two.bottom());
        assert_eq!(one.x(), two.x());
        assert!(two.y() < one.y());
    }

    #[test]
    fn panel_geometry_width_is_the_maximum_width() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let request = OverlayRequest::new(
            output,
            PixelRect::new(100, 100, 800, 100).unwrap(),
            OverlayStyle::default(),
            overglot_core::OverlayPosition::default(),
        )
        .unwrap();
        let geometry = PanelGeometry::new(&request).unwrap();
        assert_eq!(
            geometry.physical_width,
            PanelLayout::new(&geometry.scaled_style, 1920)
                .unwrap()
                .width
        );
    }

    #[test]
    fn panel_geometry_overlay_centers_on_the_region() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let request = OverlayRequest::new(
            output,
            PixelRect::new(100, 400, 800, 100).unwrap(),
            OverlayStyle::default(),
            overglot_core::OverlayPosition {
                placement: overglot_core::OverlayPlacement::Overlay,
                gap_px: 24,
                manual: None,
            },
        )
        .unwrap();
        let geometry = PanelGeometry::new(&request).unwrap();
        let one = geometry
            .placed(geometry.logical_height_for_slots(1).unwrap())
            .unwrap();
        let two = geometry
            .placed(geometry.logical_height_for_slots(2).unwrap())
            .unwrap();
        assert_eq!(one.center_y(), two.center_y());
        assert!(two.height() > one.height());
        assert_eq!(one.x(), two.x());
    }

    #[test]
    fn panel_geometry_manual_grows_up_from_the_footprint_bottom() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let request = OverlayRequest::new(
            output,
            PixelRect::new(100, 100, 800, 100).unwrap(),
            OverlayStyle::default(),
            overglot_core::OverlayPosition {
                placement: overglot_core::OverlayPlacement::Manual,
                gap_px: 24,
                manual: Some(overglot_core::ManualPosition { x: 300, y: 400 }),
            },
        )
        .unwrap();
        let geometry = PanelGeometry::new(&request).unwrap();
        let maximum = geometry.maximum_placed().unwrap();
        let one = geometry
            .placed(geometry.logical_height_for_slots(1).unwrap())
            .unwrap();
        let two = geometry
            .placed(geometry.logical_height_for_slots(2).unwrap())
            .unwrap();

        assert_eq!(
            maximum,
            PixelRect::new(300, 400, maximum.width(), maximum.height()).unwrap()
        );
        assert_eq!(one.x(), 300);
        assert_eq!(one.bottom(), maximum.bottom());
        assert_eq!(two.bottom(), maximum.bottom());
        assert_eq!(maximum.y(), 400);
        assert!(maximum.y() < two.y());
        assert!(two.y() < one.y());
        assert!(two.height() > one.height());
    }

    fn geometry(
        output: overglot_core::OutputInfo,
        avoid: PixelRect,
        position: overglot_core::OverlayPosition,
    ) -> PanelGeometry {
        let request =
            OverlayRequest::new(output, avoid, OverlayStyle::default(), position).unwrap();
        PanelGeometry::new(&request).unwrap()
    }

    fn manual_position(x: i32, y: i32) -> overglot_core::OverlayPosition {
        overglot_core::OverlayPosition {
            placement: overglot_core::OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(overglot_core::ManualPosition { x, y }),
        }
    }

    #[test]
    fn panel_geometry_below_budget_reaches_the_output_bottom() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let geometry = geometry(
            output,
            PixelRect::new(100, 100, 800, 100).unwrap(),
            overglot_core::OverlayPosition::default(),
        );

        assert_eq!(geometry.anchor.side, overglot_core::OverlayPlacement::Below);
        assert_eq!(
            geometry.render_height_budget(),
            1080 - geometry.anchor.edge as u32
        );
        assert!(geometry.render_height_budget() >= geometry.max_logical_height);
    }

    #[test]
    fn panel_geometry_above_budget_reaches_the_output_top() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let geometry = geometry(
            output,
            PixelRect::new(100, 900, 800, 100).unwrap(),
            overglot_core::OverlayPosition::default(),
        );

        assert_eq!(geometry.anchor.side, overglot_core::OverlayPlacement::Above);
        assert_eq!(geometry.render_height_budget(), geometry.anchor.edge as u32);
        assert!(geometry.render_height_budget() >= geometry.max_logical_height);
    }

    #[test]
    fn panel_geometry_overlay_budget_is_the_output_height() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let geometry = geometry(
            output,
            PixelRect::new(100, 400, 800, 100).unwrap(),
            overglot_core::OverlayPosition {
                placement: overglot_core::OverlayPlacement::Overlay,
                gap_px: 24,
                manual: None,
            },
        );

        assert_eq!(geometry.render_height_budget(), 1080);
    }

    #[test]
    fn panel_geometry_manual_budget_stops_at_the_region_bottom() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let region = PixelRect::new(100, 200, 800, 100).unwrap();
        let geometry = geometry(output, region, manual_position(300, 700));
        let budget = geometry.render_height_budget();

        assert_eq!(
            geometry.anchor.side,
            overglot_core::OverlayPlacement::Manual
        );
        assert_eq!(budget, geometry.anchor.edge as u32 - region.bottom());
        assert!(budget >= geometry.max_logical_height);
        let placed = geometry.placed(geometry.logical_height(budget)).unwrap();
        assert_eq!(placed.y(), region.bottom());
        assert!(!placed.intersects(&region));
    }

    #[test]
    fn panel_geometry_manual_budget_ignores_the_region_beside_it() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let region = PixelRect::new(100, 200, 800, 100).unwrap();
        let geometry = geometry(output, region, manual_position(1000, 700));

        assert_eq!(geometry.render_height_budget(), geometry.anchor.edge as u32);
    }

    #[test]
    fn panel_geometry_manual_budget_ignores_the_region_above_it() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let region = PixelRect::new(100, 400, 800, 100).unwrap();
        let geometry = geometry(output, region, manual_position(300, 50));

        assert_eq!(geometry.render_height_budget(), geometry.anchor.edge as u32);
        assert!(geometry.render_height_budget() < region.y());
    }

    #[test]
    fn panel_geometry_manual_budget_does_not_restrict_an_overlapping_footprint() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let region = PixelRect::new(100, 700, 800, 100).unwrap();
        let geometry = geometry(output, region, manual_position(300, 700));

        assert_eq!(geometry.render_height_budget(), geometry.anchor.edge as u32);
    }

    #[test]
    fn panel_geometry_budget_scales_with_the_output_scale() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 2.0).unwrap();
        let geometry = geometry(
            output,
            PixelRect::new(100, 100, 800, 100).unwrap(),
            overglot_core::OverlayPosition::default(),
        );

        assert_eq!(geometry.scale, 2);
        assert_eq!(
            geometry.render_height_budget(),
            (1080 - geometry.anchor.edge as u32) * 2
        );
    }

    #[test]
    fn long_current_line_uses_the_below_budget_and_stays_inside_the_output() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let output_height = output.logical_height();
        let region = PixelRect::new(100, 100, 800, 100).unwrap();
        let geometry = geometry(output, region, overglot_core::OverlayPosition::default());
        let maximum = PanelLayout::new(&geometry.scaled_style, geometry.physical_width).unwrap();
        let mut renderer = TextRenderer::new();
        let panel = test_panel(&"a long line ".repeat(80));

        let rendered = renderer
            .render_panel_bounded(
                &panel,
                &geometry.scaled_style,
                geometry.physical_width,
                geometry.render_height_budget(),
            )
            .unwrap();

        assert!(rendered.height > maximum.height);
        assert!(rendered.height <= geometry.render_height_budget());
        let placed = geometry
            .placed(geometry.logical_height(rendered.height))
            .unwrap();
        assert!(placed.bottom() <= output_height);
        assert!(!placed.intersects(&region));
    }

    #[test]
    fn long_current_line_manual_growth_stops_at_the_region_bottom() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let region = PixelRect::new(100, 200, 800, 100).unwrap();
        let geometry = geometry(output, region, manual_position(300, 700));
        let maximum = PanelLayout::new(&geometry.scaled_style, geometry.physical_width).unwrap();
        let mut renderer = TextRenderer::new();
        let panel = test_panel(&"a long line ".repeat(300));

        let rendered = renderer
            .render_panel_bounded(
                &panel,
                &geometry.scaled_style,
                geometry.physical_width,
                geometry.render_height_budget(),
            )
            .unwrap();
        let placed = geometry
            .placed(geometry.logical_height(rendered.height))
            .unwrap();

        assert!(rendered.height > maximum.height);
        assert!(rendered.height <= geometry.render_height_budget());
        assert!(placed.y() >= region.bottom());
        assert_eq!(placed.bottom(), geometry.anchor.edge as u32);
        assert!(!placed.intersects(&region));
    }

    fn test_panel(text: &str) -> PanelContent {
        PanelContent::new(vec![overglot_core::PanelEntry::current(text)])
    }

    #[test]
    fn in_place_geometry_exactly_covers_the_region_at_output_scale() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.5).unwrap();
        let region = PixelRect::new(100, 200, 800, 150).unwrap();
        let request = OverlayRequest::new_with_mode(
            output,
            region,
            OverlayStyle::default(),
            overglot_core::OverlayPosition::default(),
            OverlayMode::InPlace,
        )
        .unwrap();
        let geometry = InPlaceGeometry::new(&request).unwrap();

        assert_eq!(geometry.scale, 2);
        assert_eq!(
            (geometry.logical_width, geometry.logical_height),
            (800, 150)
        );
        assert_eq!(
            (geometry.physical_width, geometry.physical_height),
            (1600, 300)
        );
        assert_eq!(geometry.placed, region);
    }

    #[test]
    fn in_place_geometry_keeps_an_edge_region_inside_the_output() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let region = PixelRect::new(1000, 900, 900, 180).unwrap();
        let request = OverlayRequest::new_with_mode(
            output,
            region,
            OverlayStyle::default(),
            overglot_core::OverlayPosition::default(),
            OverlayMode::InPlace,
        )
        .unwrap();
        let geometry = InPlaceGeometry::new(&request).unwrap();

        assert_eq!(geometry.placed.right(), 1900);
        assert_eq!(geometry.placed.bottom(), 1080);
    }

    #[test]
    fn latest_show_keeps_in_place_content_distinct_from_a_panel() {
        let mut latest = LatestShow::default();
        let content = InPlaceContent::new(vec![
            overglot_core::InPlaceBlock::new("Имя", PixelRect::new(1, 2, 30, 40).unwrap()).unwrap(),
        ]);
        assert_eq!(latest.submit(OverlayContent::InPlace(content.clone())), 0);
        assert!(latest.in_place_pending());
        assert_eq!(latest.take(), Some(OverlayContent::InPlace(content)));
    }

    fn submit_panel(latest: &mut LatestShow, text: &str) -> u64 {
        latest.submit(OverlayContent::Panel(test_panel(text)))
    }

    fn take_panel(latest: &mut LatestShow) -> Option<PanelContent> {
        match latest.take() {
            Some(OverlayContent::Panel(panel)) => Some(panel),
            _ => None,
        }
    }

    #[test]
    fn latest_show_keeps_only_the_newest_panel() {
        let mut latest = LatestShow::default();
        assert_eq!(submit_panel(&mut latest, "one"), 0);
        assert_eq!(submit_panel(&mut latest, "two"), 1);

        let taken = take_panel(&mut latest).expect("the newest panel");
        assert_eq!(taken.current().unwrap().text(), "two");
        assert!(latest.take().is_none());
    }

    #[test]
    fn capture_gate_blocks_until_confirmed() {
        let gate = CaptureGate::default();
        assert!(!gate.blocked());
        gate.require(true);
        assert!(gate.blocked());
        gate.confirm();
        assert!(!gate.blocked());
        gate.require(false);
        assert!(!gate.blocked());
        assert!(gate.confirmed.load(Ordering::SeqCst));
    }

    #[test]
    fn latest_show_counts_superseded_and_discarded_panels() {
        let mut latest = LatestShow::default();
        assert_eq!(latest.discard(), 0);
        assert_eq!(submit_panel(&mut latest, "one"), 0);
        assert_eq!(latest.discard(), 1);
        assert!(latest.take().is_none());
    }

    #[test]
    fn show_accepts_updates_without_waiting_for_a_render() {
        let (wake, _wake_source) = make_ping().unwrap();
        let (events, events_rx) = mpsc::channel();
        let events = WakingSender::new(events, Wake::default());
        let latest = Arc::new(Mutex::new(LatestShow::default()));
        let (commands, _commands_rx) = channel();
        let mut handle = LayerShellHandle {
            commands: Some(commands),
            join: None,
            latest: Arc::clone(&latest),
            wake,
            events,
            events_rx,
            epoch: Arc::new(AtomicU64::new(0)),
            capture_gate: Arc::new(CaptureGate::default()),
        };

        handle.show(&test_panel("one")).unwrap();
        handle.show(&test_panel("two")).unwrap();

        assert_eq!(
            handle.poll_event(),
            Some(OverlayEvent::Superseded { count: 1 })
        );
        let accepted = take_panel(&mut latest.lock().unwrap()).expect("the newest panel");
        assert_eq!(accepted.current().unwrap().text(), "two");
        assert_eq!(handle.poll_event(), None);
    }

    #[test]
    fn show_reports_unavailable_when_the_handle_is_closed() {
        let (wake, _wake_source) = make_ping().unwrap();
        let (events, events_rx) = mpsc::channel();
        let events = WakingSender::new(events, Wake::default());
        let latest = Arc::new(Mutex::new(LatestShow::default()));
        let mut handle = LayerShellHandle {
            commands: None,
            join: None,
            latest,
            wake,
            events,
            events_rx,
            epoch: Arc::new(AtomicU64::new(0)),
            capture_gate: Arc::new(CaptureGate::default()),
        };

        let error = handle.show(&test_panel("one")).unwrap_err();
        assert!(matches!(error, OverlayError::Unavailable(_)));
    }

    #[test]
    fn show_reports_unavailable_when_the_thread_has_finished() {
        let join = thread::spawn(|| {});
        while !join.is_finished() {
            thread::yield_now();
        }
        let (wake, _wake_source) = make_ping().unwrap();
        let (events, events_rx) = mpsc::channel();
        let events = WakingSender::new(events, Wake::default());
        let latest = Arc::new(Mutex::new(LatestShow::default()));
        let (commands, _commands_rx) = channel();
        let mut handle = LayerShellHandle {
            commands: Some(commands),
            join: Some(join),
            latest,
            wake,
            events,
            events_rx,
            epoch: Arc::new(AtomicU64::new(0)),
            capture_gate: Arc::new(CaptureGate::default()),
        };

        let error = handle.show(&test_panel("one")).unwrap_err();
        assert!(matches!(error, OverlayError::Unavailable(_)));
    }

    struct TestHandle {
        handle: LayerShellHandle,
        latest: Arc<Mutex<LatestShow>>,
        epoch: Arc<AtomicU64>,
        _commands: JoinHandle<()>,
        _wake_source: PingSource,
    }

    impl TestHandle {
        fn new() -> Self {
            let (commands, commands_rx) = channel();
            let worker = thread::spawn(move || {
                while let Ok(command) = commands_rx.recv() {
                    match command {
                        Command::Hide { reply } => {
                            let _ = reply.send(Ok(()));
                        }
                        Command::Shutdown => break,
                    }
                }
            });
            let (wake, wake_source) = make_ping().unwrap();
            let (events, events_rx) = mpsc::channel();
            let events = WakingSender::new(events, Wake::default());
            let latest = Arc::new(Mutex::new(LatestShow::default()));
            let epoch = Arc::new(AtomicU64::new(0));
            let handle = LayerShellHandle {
                commands: Some(commands),
                join: None,
                latest: Arc::clone(&latest),
                wake,
                events,
                events_rx,
                epoch: Arc::clone(&epoch),
                capture_gate: Arc::new(CaptureGate::default()),
            };
            Self {
                handle,
                latest,
                epoch,
                _commands: worker,
                _wake_source: wake_source,
            }
        }
    }

    #[test]
    fn hide_discards_a_pending_show_and_bumps_the_epoch() {
        let mut test = TestHandle::new();
        submit_panel(&mut test.latest.lock().unwrap(), "one");

        test.handle.hide().unwrap();

        assert!(test.latest.lock().unwrap().take().is_none());
        assert_eq!(test.epoch.load(Ordering::SeqCst), 1);
        assert_eq!(
            test.handle.poll_event(),
            Some(OverlayEvent::Superseded { count: 1 })
        );
    }

    #[test]
    fn destroy_discards_a_pending_show_and_bumps_the_epoch() {
        let mut test = TestHandle::new();
        submit_panel(&mut test.latest.lock().unwrap(), "one");

        test.handle.destroy();

        assert!(test.latest.lock().unwrap().take().is_none());
        assert_eq!(test.epoch.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn first_in_place_content_does_not_resize_the_region_surface() {
        let next = CurrentPanel {
            physical_width: 800,
            physical_height: 300,
            placed: PixelRect::new(100, 200, 800, 300).unwrap(),
        };
        assert!(!in_place_geometry_changed(None, next));
    }

    #[test]
    fn in_place_content_resizes_after_a_geometry_change() {
        let next = CurrentPanel {
            physical_width: 800,
            physical_height: 300,
            placed: PixelRect::new(100, 200, 800, 300).unwrap(),
        };
        let changed = CurrentPanel {
            physical_width: 900,
            physical_height: 300,
            placed: next.placed,
        };
        assert!(in_place_geometry_changed(Some(changed), next));
    }

    #[test]
    fn render_epoch_detects_an_invalidated_render() {
        let epoch = AtomicU64::new(0);
        let render = RenderEpoch::current(&epoch);
        assert!(render.is_current(&epoch));

        epoch.fetch_add(1, Ordering::SeqCst);
        assert!(!render.is_current(&epoch));
    }

    #[test]
    fn completion_event_maps_success_and_failure() {
        assert_eq!(
            completion_event(Ok(()), 7),
            OverlayEvent::Rendered { duration_ms: 7 }
        );
        assert!(matches!(
            completion_event(Err(OverlayError::Render("commit failed".into())), 3),
            OverlayEvent::Failed(OverlayError::Render(_))
        ));
    }

    #[test]
    fn poll_event_drains_rendered_and_failed_events() {
        let (wake, _wake_source) = make_ping().unwrap();
        let (events, events_rx) = mpsc::channel();
        let (runtime_wake, runtime_wake_rx) = Wake::channel();
        let events = WakingSender::new(events, runtime_wake);
        let latest = Arc::new(Mutex::new(LatestShow::default()));
        let (commands, _commands_rx) = channel();
        events
            .send(OverlayEvent::Rendered { duration_ms: 5 })
            .unwrap();
        events
            .send(OverlayEvent::Failed(OverlayError::Render(
                "commit failed".into(),
            )))
            .unwrap();
        assert!(
            runtime_wake_rx.try_recv().is_ok(),
            "an overlay event must wake the runtime"
        );
        let mut handle = LayerShellHandle {
            commands: Some(commands),
            join: None,
            latest,
            wake,
            events,
            events_rx,
            epoch: Arc::new(AtomicU64::new(0)),
            capture_gate: Arc::new(CaptureGate::default()),
        };

        assert_eq!(
            handle.poll_event(),
            Some(OverlayEvent::Rendered { duration_ms: 5 })
        );
        assert!(matches!(
            handle.poll_event(),
            Some(OverlayEvent::Failed(OverlayError::Render(_)))
        ));
        assert_eq!(handle.poll_event(), None);
    }

    #[test]
    fn buffer_choice_reuses_a_writable_buffer() {
        assert_eq!(
            choose_buffer(true, &[false, true, false]),
            BufferChoice::Reuse(1)
        );
    }

    #[test]
    fn buffer_choice_allocates_when_all_buffers_are_busy() {
        assert_eq!(
            choose_buffer(true, &[false, false, false]),
            BufferChoice::Allocate
        );
    }

    #[test]
    fn buffer_choice_allocates_after_a_size_change() {
        assert_eq!(choose_buffer(false, &[true, true]), BufferChoice::Allocate);
    }

    #[test]
    fn buffer_ring_drops_buffers_on_a_size_change() {
        let mut ring = BufferRing::<()> {
            size: Some((10, 10)),
            buffers: vec![(), ()],
            versions: vec![Some(1), Some(2)],
        };

        assert!(ring.prepare(20, 20));
        assert!(ring.buffers.is_empty());
        assert!(ring.versions.is_empty());
        assert!(!ring.prepare(20, 20));
        assert_eq!(ring.size, Some((20, 20)));
    }

    #[test]
    fn buffer_ring_invalidates_reused_buffers() {
        let mut ring = BufferRing::<()> {
            size: Some((10, 10)),
            buffers: vec![(), ()],
            versions: vec![Some(1), Some(2)],
        };

        ring.invalidate();
        assert_eq!(ring.versions, vec![None, None]);
    }

    #[test]
    fn copy_argb_rect_swizzles_only_the_requested_rectangle() {
        let source = [
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, // row 0
            13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, // row 1
        ];
        let mut canvas = [0u8; 24];
        copy_argb_rect(
            &source,
            3,
            &mut canvas,
            DamageRect {
                x: 1,
                y: 1,
                width: 2,
                height: 1,
            },
        );

        assert_eq!(&canvas[0..4], &[0, 0, 0, 0]);
        assert_eq!(&canvas[4..8], &[0, 0, 0, 0]);
        assert_eq!(&canvas[12..16], &[0, 0, 0, 0]);
        assert_eq!(&canvas[16..20], &[19, 18, 17, 20]);
        assert_eq!(&canvas[20..24], &[23, 22, 21, 24]);
    }

    #[test]
    fn commit_pacer_starts_immediately_when_idle() {
        let mut pacer = CommitPacer::default();
        assert!(pacer.ready());
        pacer.begin_commit();
        assert!(!pacer.ready());
    }

    #[test]
    fn commit_pacer_waits_for_an_outstanding_frame() {
        let mut pacer = CommitPacer::default();
        pacer.begin_commit();
        pacer.defer();
        assert!(!pacer.ready());
    }

    #[test]
    fn commit_pacer_reports_a_pending_panel_on_the_frame_callback() {
        let mut pacer = CommitPacer::default();
        pacer.begin_commit();
        pacer.defer();
        assert!(pacer.frame_done());
        pacer.begin_commit();
        assert!(!pacer.frame_done());
    }

    #[test]
    fn commit_pacer_hide_bypasses_a_pending_frame() {
        let mut pacer = CommitPacer::default();
        pacer.begin_commit();
        pacer.defer();
        pacer.hide();

        assert!(pacer.ready());
        assert!(!pacer.frame_done());
    }

    #[test]
    fn commit_pacer_releases_after_the_frame_timeout() {
        let mut pacer = CommitPacer::default();
        pacer.begin_commit();
        pacer.frame_started = Some(Instant::now() - FRAME_TIMEOUT);

        assert!(pacer.ready());
    }

    #[test]
    fn empty_damage_is_repainted_after_hide() {
        let no_damage = RenderDamage::Slots(Vec::new());
        assert!(!repaint_required(&no_damage, false));
        assert!(
            repaint_required(&no_damage, true),
            "hide must force a draw even when the panel content is unchanged"
        );
        assert_eq!(
            copy_plan(true, Some(7), 7, 7),
            BufferCopy::Full,
            "hide must copy the whole panel, not reuse stale pixels"
        );
    }

    #[test]
    fn copy_plan_skips_a_buffer_that_already_has_the_current_content() {
        assert_eq!(copy_plan(false, Some(7), 7, 7), BufferCopy::None);
    }

    #[test]
    fn copy_plan_copies_only_damage_from_the_immediate_predecessor() {
        assert_eq!(copy_plan(false, Some(6), 7, 6), BufferCopy::Incremental);
    }

    #[test]
    fn copy_plan_forces_a_full_copy_for_an_older_buffer() {
        assert_eq!(copy_plan(false, Some(4), 7, 6), BufferCopy::Full);
    }

    #[test]
    fn copy_plan_forces_a_full_copy_for_a_new_buffer() {
        assert_eq!(copy_plan(false, None, 7, 6), BufferCopy::Full);
    }

    #[test]
    fn copy_plan_forces_a_full_copy_after_a_defer_or_hide() {
        assert_eq!(copy_plan(true, Some(6), 7, 6), BufferCopy::Full);
        assert_eq!(copy_plan(true, Some(7), 7, 7), BufferCopy::Full);
    }

    #[test]
    fn a_buffer_from_an_older_panel_is_fully_copied() {
        let style = OverlayStyle {
            history_slots: 1,
            ..OverlayStyle::default()
        };
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let first = PanelContent::new(vec![
            overglot_core::PanelEntry::previous("Старая строка"),
            overglot_core::PanelEntry::current("Первая"),
        ]);
        let a = renderer
            .render_panel_into(&first, &style, 1920, &mut scratch)
            .unwrap();
        let a_pixels = scratch.pixels().unwrap().to_vec();

        let second = PanelContent::new(vec![
            overglot_core::PanelEntry::previous("Средняя строка"),
            overglot_core::PanelEntry::current("Вторая"),
        ]);
        renderer
            .render_panel_into(&second, &style, 1920, &mut scratch)
            .unwrap();

        let third = PanelContent::new(vec![
            overglot_core::PanelEntry::previous("Средняя строка"),
            overglot_core::PanelEntry::current("Третья"),
        ]);
        let c = renderer
            .render_panel_into(&third, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(c.damage, RenderDamage::Slots(vec![1]));
        let c_pixels = scratch.pixels().unwrap().to_vec();
        let full = renderer.render_panel(&third, &style, 1920).unwrap();
        let mut expected = vec![0u8; full.pixels.len()];
        copy_argb(&full.pixels, &mut expected);

        let rects = scratch.damage_rects(&[1]);
        let mut stale = vec![0u8; a_pixels.len()];
        copy_argb(&a_pixels, &mut stale);
        copy_panel_with_plan(
            &c_pixels,
            c.width,
            &mut stale,
            BufferCopy::Incremental,
            &rects,
        );
        assert_ne!(
            stale, expected,
            "the legacy incremental copy must leave the old first slot visible"
        );

        let plan = copy_plan(
            false,
            Some(a.content_version),
            c.content_version,
            c.previous_content_version,
        );
        assert_eq!(plan, BufferCopy::Full);
        let mut fixed = vec![0u8; a_pixels.len()];
        copy_argb(&a_pixels, &mut fixed);
        copy_panel_with_plan(&c_pixels, c.width, &mut fixed, plan, &rects);
        assert_eq!(
            fixed, expected,
            "a buffer from an older panel must receive the full current panel"
        );
    }

    #[test]
    fn buffer_ring_tracks_content_versions_per_buffer() {
        let mut ring = BufferRing::<()> {
            size: Some((10, 10)),
            buffers: vec![(), ()],
            versions: vec![Some(1), None],
        };

        assert_eq!(ring.version(1), None);
        ring.record_version(1, 2);
        assert_eq!(ring.version(1), Some(2));
        ring.invalidate();
        assert_eq!(ring.version(0), None);
        assert_eq!(ring.version(1), None);
    }
}
