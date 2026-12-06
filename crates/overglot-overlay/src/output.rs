use overglot_core::{OutputInfo, OverlayError};
use smithay_client_toolkit::{
    compositor::CompositorState,
    globals::GlobalData,
    output::{OutputHandler, OutputInfo as SctkOutputInfo, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::wlr_layer::{LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_compositor, wl_output, wl_registry},
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1;

/// Reads all outputs from a temporary Wayland connection.
///
/// The effective scale is derived from the current mode and the logical size
/// when both are available. This is what makes 150% scaling work: KWin reports
/// the logical size (for example 1707x960) while the physical mode stays
/// 2560x1440, so `wl_output.scale` alone cannot express the ratio.
pub fn query_outputs() -> Result<Vec<OutputInfo>, OverlayError> {
    let connection = Connection::connect_to_env()
        .map_err(|error| OverlayError::Unavailable(format!("Wayland connection: {error}")))?;
    let (globals, mut queue) = registry_queue_init(&connection)
        .map_err(|error| OverlayError::Unavailable(format!("Wayland registry: {error}")))?;
    let qh = queue.handle();
    let output_state = OutputState::new(&globals, &qh);
    let mut probe = Probe {
        registry_state: RegistryState::new(&globals),
        output_state,
    };
    queue
        .roundtrip(&mut probe)
        .map_err(|error| OverlayError::Unavailable(format!("Wayland roundtrip: {error}")))?;

    let mut outputs = Vec::new();
    for output in probe.output_state.outputs() {
        if let Some(info) = probe.output_state.info(&output) {
            outputs.push(output_info(&info)?);
        }
    }
    if outputs.is_empty() {
        return Err(OverlayError::Unavailable(
            "the compositor advertised no outputs".into(),
        ));
    }
    Ok(outputs)
}

/// Binds `wl_compositor` and `zwlr_layer_shell_v1` on a temporary connection
/// without creating a surface. The doctor uses this to prove layer-shell is
/// available without starting capture or drawing anything.
pub fn probe_layer_shell() -> Result<(), OverlayError> {
    let connection = Connection::connect_to_env()
        .map_err(|error| OverlayError::Unavailable(format!("Wayland connection: {error}")))?;
    let (globals, queue) = registry_queue_init::<LayerShellProbe>(&connection)
        .map_err(|error| OverlayError::Unavailable(format!("Wayland registry: {error}")))?;
    let qh = queue.handle();
    CompositorState::bind(&globals, &qh)
        .map_err(|error| OverlayError::Unavailable(format!("wl_compositor: {error}")))?;
    LayerShell::bind(&globals, &qh)
        .map_err(|error| OverlayError::Unavailable(format!("zwlr_layer_shell_v1: {error}")))?;
    Ok(())
}

struct LayerShellProbe;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for LayerShellProbe {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_compositor::WlCompositor, GlobalData> for LayerShellProbe {
    fn event(
        _state: &mut Self,
        _proxy: &wl_compositor::WlCompositor,
        _event: wl_compositor::Event,
        _data: &GlobalData,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, GlobalData> for LayerShellProbe {
    fn event(
        _state: &mut Self,
        _proxy: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _event: zwlr_layer_shell_v1::Event,
        _data: &GlobalData,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl LayerShellHandler for LayerShellProbe {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {}

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _layer: &LayerSurface,
        _configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
    }
}

fn output_info(info: &SctkOutputInfo) -> Result<OutputInfo, OverlayError> {
    let name = info
        .name
        .clone()
        .unwrap_or_else(|| format!("output-{}", info.id));
    let mode = info
        .modes
        .iter()
        .find(|mode| mode.current)
        .or_else(|| info.modes.iter().find(|mode| mode.preferred))
        .or_else(|| info.modes.first());

    let (width, height) = match info.logical_size {
        Some((width, height)) if width > 0 && height > 0 => (width as u32, height as u32),
        _ => {
            let scale = info.scale_factor.max(1) as f64;
            let Some(mode) = mode else {
                return Err(OverlayError::Unavailable(format!(
                    "output {name} reports neither a logical size nor a mode"
                )));
            };
            let width = (f64::from(mode.dimensions.0) / scale).round() as u32;
            let height = (f64::from(mode.dimensions.1) / scale).round() as u32;
            (width, height)
        }
    };

    let scale = match (mode, info.logical_size) {
        (Some(mode), Some((logical_width, _))) if logical_width > 0 => {
            f64::from(mode.dimensions.0) / f64::from(logical_width)
        }
        (Some(mode), _) if width > 0 => f64::from(mode.dimensions.0) / f64::from(width),
        _ => f64::from(info.scale_factor.max(1)),
    };

    OutputInfo::new(name, width, height, scale)
}

struct Probe {
    registry_state: RegistryState,
    output_state: OutputState,
}

impl OutputHandler for Probe {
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

impl ProvidesRegistryState for Probe {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

smithay_client_toolkit::delegate_registry!(Probe);
smithay_client_toolkit::delegate_dispatch2!(Probe);
