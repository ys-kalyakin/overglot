use std::{
    sync::mpsc::{self, SyncSender},
    thread::{self, JoinHandle},
    time::Duration,
};

use overglot_core::{
    OverlayBackend, OverlayError, OverlayHandle, OverlayRequest, OverlayStyle, PanelContent,
    PixelRect,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopSignal,
            channel::{Event as ChannelEvent, Sender, channel},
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
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_output, wl_shm, wl_surface},
};

use crate::layout::{PanelLayout, RenderedOverlay, TextRenderer};
use crate::placement::{PanelAnchor, anchor, anchored_rect};

/// The production overlay backend: one `zwlr_layer_shell_v1` surface on a
/// dedicated Wayland connection and event loop.
#[derive(Default)]
pub struct LayerShellOverlayBackend;

impl LayerShellOverlayBackend {
    pub fn new() -> Self {
        Self
    }
}

impl OverlayBackend for LayerShellOverlayBackend {
    fn name(&self) -> &'static str {
        "layer-shell"
    }

    fn create(&mut self, request: OverlayRequest) -> Result<Box<dyn OverlayHandle>, OverlayError> {
        request.style().validate()?;
        let (setup_tx, setup_rx) = mpsc::sync_channel(1);
        let join = thread::Builder::new()
            .name("overglot-overlay".into())
            .spawn(move || run_thread(request, setup_tx))
            .map_err(|error| OverlayError::Unavailable(error.to_string()))?;

        match setup_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(commands)) => Ok(Box::new(LayerShellHandle {
                commands: Some(commands),
                join: Some(join),
            })),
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

enum Command {
    Show {
        panel: PanelContent,
        reply: SyncSender<Result<(), OverlayError>>,
    },
    Hide {
        reply: SyncSender<Result<(), OverlayError>>,
    },
    Shutdown,
}

struct LayerShellHandle {
    commands: Option<Sender<Command>>,
    join: Option<JoinHandle<()>>,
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
}

impl OverlayHandle for LayerShellHandle {
    fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.request(Command::Show {
            panel: panel.clone(),
            reply: reply_tx,
        })?;
        reply_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| OverlayError::Unavailable("overlay did not respond".into()))?
    }

    fn hide(&mut self) -> Result<(), OverlayError> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.request(Command::Hide { reply: reply_tx })?;
        reply_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| OverlayError::Unavailable("overlay did not respond".into()))?
    }

    fn destroy(&mut self) {
        if let Some(commands) = self.commands.take() {
            let _ = commands.send(Command::Shutdown);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for LayerShellHandle {
    fn drop(&mut self) {
        self.destroy();
    }
}

struct Prepared {
    rendered: RenderedOverlay,
}

/// Geometry derived from the style, output, and capture region. The anchor is
/// chosen from the maximum panel height; the current rectangle follows the
/// populated slots.
struct PanelGeometry {
    scale: u32,
    scaled_style: OverlayStyle,
    physical_width: u32,
    logical_width: u32,
    anchor: PanelAnchor,
    output: overglot_core::OutputInfo,
    avoid_region: PixelRect,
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
        let anchor = anchor(
            request.output(),
            request.avoid_region(),
            logical_width,
            max_logical_height,
            request.style(),
        )?;
        Ok(Self {
            scale,
            scaled_style,
            physical_width: maximum.width,
            logical_width,
            anchor,
            output: request.output().clone(),
            avoid_region: request.avoid_region(),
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

    fn placed(&self, logical_height: u32) -> Result<PixelRect, OverlayError> {
        anchored_rect(
            &self.output,
            self.avoid_region,
            self.anchor,
            self.logical_width,
            logical_height,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CurrentPanel {
    physical_width: u32,
    physical_height: u32,
    placed: PixelRect,
}

fn run_thread(
    request: OverlayRequest,
    setup_tx: SyncSender<Result<Sender<Command>, OverlayError>>,
) {
    match setup(request) {
        Ok((command_tx, mut event_loop, mut state)) => {
            if setup_tx.send(Ok(command_tx)).is_err() {
                return;
            }
            let _ = event_loop.run(None, &mut state, |_| {});
        }
        Err(error) => {
            let _ = setup_tx.send(Err(error));
        }
    }
}

fn setup(
    request: OverlayRequest,
) -> Result<(Sender<Command>, EventLoop<'static, State>, State), OverlayError> {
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
    let geometry = PanelGeometry::new(&request)?;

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
        qh,
        output: None,
        output_name: request.output().name().to_owned(),
        layer: None,
        geometry,
        renderer: TextRenderer::new(),
        prepared: None,
        current: None,
        configured: false,
        hidden: false,
        closed: false,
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

    Ok((command_tx, event_loop, state))
}

struct State {
    registry_state: RegistryState,
    output_state: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: SlotPool,
    qh: QueueHandle<State>,
    output: Option<wl_output::WlOutput>,
    output_name: String,
    layer: Option<LayerSurface>,
    geometry: PanelGeometry,
    renderer: TextRenderer,
    prepared: Option<Prepared>,
    current: Option<CurrentPanel>,
    configured: bool,
    hidden: bool,
    closed: bool,
    signal: LoopSignal,
}

impl State {
    fn handle_command(&mut self, command: Command) {
        match command {
            Command::Show { panel, reply } => {
                let result = self.show(&panel);
                let _ = reply.send(result);
            }
            Command::Hide { reply } => {
                let result = self.hide();
                let _ = reply.send(result);
            }
            Command::Shutdown => {
                self.signal.stop();
            }
        }
    }

    fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError> {
        if self.closed {
            return Err(OverlayError::Unavailable(
                "overlay surface was closed".into(),
            ));
        }
        let rendered = self.renderer.render_panel(
            panel,
            &self.geometry.scaled_style,
            self.geometry.physical_width,
        )?;
        let logical_height = self.geometry.logical_height(rendered.height);
        let placed = self.geometry.placed(logical_height)?;
        let current = CurrentPanel {
            physical_width: rendered.width,
            physical_height: rendered.height,
            placed,
        };
        let geometry_changed = self.current != Some(current);
        self.current = Some(current);
        self.prepared = Some(Prepared { rendered });
        self.hidden = false;

        if self.layer.is_none() {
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
            layer.set_size(self.geometry.logical_width, logical_height);
            layer.set_margin(placed.y() as i32, 0, 0, placed.x() as i32);
            let empty = Region::new(&self.compositor)
                .map_err(|error| OverlayError::Render(error.to_string()))?;
            layer.set_input_region(Some(empty.wl_region()));
            layer.commit();
            drop(empty);
            self.layer = Some(layer);
            self.configured = false;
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
            self.draw()?;
        }
        Ok(())
    }

    fn hide(&mut self) -> Result<(), OverlayError> {
        self.prepared = None;
        if self.layer.is_none() {
            return Ok(());
        }
        self.hidden = true;
        if self.configured {
            self.draw_hidden()?;
        }
        Ok(())
    }

    fn draw(&mut self) -> Result<(), OverlayError> {
        let Some(prepared) = &self.prepared else {
            return Ok(());
        };
        let Some(layer) = &self.layer else {
            return Ok(());
        };
        let width = prepared.rendered.width;
        let height = prepared.rendered.height;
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
        copy_argb(&prepared.rendered.pixels, canvas);
        let surface = layer.wl_surface();
        surface.set_buffer_scale(self.geometry.scale as i32);
        surface.damage_buffer(0, 0, width as i32, height as i32);
        buffer
            .attach_to(surface)
            .map_err(|error| OverlayError::Render(error.to_string()))?;
        layer.commit();
        Ok(())
    }

    fn draw_hidden(&mut self) -> Result<(), OverlayError> {
        let Some(current) = self.current else {
            return Ok(());
        };
        let Some(layer) = &self.layer else {
            return Ok(());
        };
        let width = current.physical_width;
        let height = current.physical_height;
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
        surface.set_buffer_scale(self.geometry.scale as i32);
        surface.damage_buffer(0, 0, width as i32, height as i32);
        buffer
            .attach_to(surface)
            .map_err(|error| OverlayError::Render(error.to_string()))?;
        layer.commit();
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
        let result = if self.hidden {
            self.draw_hidden()
        } else {
            self.draw()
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
        assert_eq!(scaled.placement, style.placement);
        assert_eq!(scaled.gap_px, style.gap_px);
        assert_eq!(scaled.font_family, style.font_family);
    }

    #[test]
    fn panel_geometry_below_grows_down_with_a_fixed_top_edge() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 1920, 1080, 1.0).unwrap();
        let request = OverlayRequest::new(
            output,
            PixelRect::new(100, 100, 800, 100).unwrap(),
            OverlayStyle::default(),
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
}
