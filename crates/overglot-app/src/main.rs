//! overglot entry point.
//!
//! `overglot` runs the capture/OCR/translation pipeline and the tray.
//! `overglot settings` opens the settings window; when another instance owns
//! the control socket, the command is forwarded to it instead.

use std::{
    error::Error,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use overglot_app::{
    logging,
    region_picker::{new_picker_state, picker_request},
    runtime::{Runtime, control_socket_path},
    settings_ui::{CommandSink, SettingsHandles, run_settings},
};
use overglot_capture::{crop::crop_region, mapping::calibrate, portal::PortalBackend};
use overglot_core::{CaptureBackend, CaptureRequest, Frame, RedactionRegistry};
use overglot_overlay::{
    output::query_outputs,
    picker::{PickerOutcome, PickerSession},
};
use overglot_settings::{
    ControlClient, ControlCommand, ControlError, ControlReply, ControlServer, SettingsController,
    default_config_path, resolve_credential,
};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("--help" | "-h") => print_help(),
        Some("--version" | "-V") => println!("overglot {}", overglot_core::VERSION),
        Some("settings") => {
            let (client, config_path) = match settings_options(&arguments[1..]) {
                Ok(options) => options,
                Err(error) => {
                    eprintln!("overglot: {error}");
                    std::process::exit(2);
                }
            };
            if let Err(error) = open_settings_command(client, config_path) {
                eprintln!("overglot: {error}");
                std::process::exit(1);
            }
        }
        Some("capture") => {
            if let Err(error) = capture_command() {
                eprintln!("overglot: {error}");
                std::process::exit(1);
            }
        }
        Some("capture-once") => {
            if let Err(error) = capture_once_command() {
                eprintln!("overglot: {error}");
                std::process::exit(1);
            }
        }
        Some("pick-region") => {
            if let Err(error) = pick_region_command() {
                eprintln!("overglot: {error}");
                std::process::exit(1);
            }
        }
        Some(other) => {
            eprintln!("overglot: unknown command `{other}`");
            print_help();
            std::process::exit(2);
        }
        None => {
            if let Err(error) = run_application() {
                eprintln!("overglot: {error}");
                std::process::exit(1);
            }
        }
    }
}

fn print_help() {
    println!(
        "overglot {}\n\n\
         Usage:\n  \
         overglot              run the subtitle pipeline and tray\n  \
         overglot settings     open the settings window\n  \
         overglot capture      ask the running instance to start capture\n  \
         overglot capture-once grant capture, save a 10 s sample, and store the token\n  \
         overglot pick-region  choose the subtitle area directly on the game screen\n  \
         overglot --version    print the version\n\n\
         Environment:\n  \
         OVERGLOT_TRANSLATION_API_KEY  translation credential (overrides the config)\n  \
         DEEPSEEK_API_KEY              legacy fallback for the credential\n  \
         RUST_LOG            log filter (default: info)",
        overglot_core::VERSION
    );
}

fn load_controller() -> SettingsController {
    SettingsController::load(default_config_path())
}

fn redactions_for(controller: &SettingsController) -> RedactionRegistry {
    let registry = RedactionRegistry::new();
    if let Some(credential) =
        resolve_credential(controller.config().translation.openai.api_key.as_ref())
    {
        registry.add_secret(credential.secret());
    }
    if let Some(token) = &controller.config().capture.restore_token {
        registry.add_secret(token);
    }
    registry
}

fn init_logging(controller: &SettingsController) -> RedactionRegistry {
    let registry = redactions_for(controller);
    if let Err(error) = logging::init(registry.clone()) {
        eprintln!("overglot: could not initialize logging: {error}");
    }
    registry
}

fn run_application() -> Result<(), Box<dyn Error>> {
    let controller = load_controller();
    let redactions = init_logging(&controller);
    let socket = control_socket_path();
    match ControlServer::bind(&socket) {
        Ok(server) => {
            let runtime = Runtime::new(controller, redactions);
            runtime.run(server)?;
            Ok(())
        }
        Err(ControlError::AlreadyRunning) => {
            match ControlClient::send(&socket, ControlCommand::OpenSettings) {
                Ok(_) => println!("overglot is already running; opened settings"),
                Err(error) => eprintln!(
                    "overglot is already running, but settings could not be opened: {error}"
                ),
            }
            Ok(())
        }
        Err(error) => Err(format!("could not bind the control socket: {error}").into()),
    }
}

fn capture_command() -> Result<(), Box<dyn Error>> {
    let socket = control_socket_path();
    ControlClient::send(&socket, ControlCommand::Capture)
        .map_err(|error| format!("could not start capture: {error}"))?;
    println!("capture start requested");
    Ok(())
}

fn settings_options(args: &[String]) -> Result<(bool, Option<PathBuf>), String> {
    let mut client = false;
    let mut config = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--client" => client = true,
            "--config" => {
                index += 1;
                let Some(path) = args.get(index) else {
                    return Err("--config requires a path".into());
                };
                config = Some(PathBuf::from(path));
            }
            other => return Err(format!("unknown settings option `{other}`")),
        }
        index += 1;
    }
    Ok((client, config))
}

fn open_settings_command(client: bool, config_path: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let socket = control_socket_path();
    if !client && ControlClient::send(&socket, ControlCommand::OpenSettings).is_ok() {
        println!("overglot is running; opened settings");
        return Ok(());
    }

    let controller = match config_path {
        Some(path) => SettingsController::load(path),
        None => load_controller(),
    };
    let _redactions = init_logging(&controller);
    let paused = Arc::new(AtomicBool::new(false));
    let capture_granted = Arc::new(AtomicBool::new(false));
    let runtime_status = Arc::new(Mutex::new("idle".into()));
    if client {
        spawn_status_poller(
            socket.clone(),
            Arc::clone(&paused),
            Arc::clone(&capture_granted),
            Arc::clone(&runtime_status),
        );
    }
    run_settings(
        controller,
        SettingsHandles {
            picker: new_picker_state(),
            commands: CommandSink::new(socket),
            capture_granted,
            paused,
            controls_enabled: client,
            runtime_picker: false,
            runtime_status,
        },
    )?;
    Ok(())
}

fn spawn_status_poller(
    socket: PathBuf,
    paused: Arc<AtomicBool>,
    capture_granted: Arc<AtomicBool>,
    runtime_status: Arc<Mutex<String>>,
) {
    let _ = thread::Builder::new()
        .name("overglot-settings-status".into())
        .spawn(move || {
            loop {
                let (is_paused, granted, status) =
                    match ControlClient::send(&socket, ControlCommand::Status) {
                        Ok(ControlReply::Status(status)) => {
                            let granted = matches!(
                                status.as_str(),
                                "Capturing" | "Translating" | "Showing translation"
                            );
                            (status == "Paused", granted, status)
                        }
                        Ok(_) | Err(_) => (false, false, "overglot не запущен".into()),
                    };
                paused.store(is_paused, Ordering::SeqCst);
                if granted {
                    capture_granted.store(true, Ordering::SeqCst);
                }
                *runtime_status
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()) = status;
                thread::sleep(Duration::from_millis(500));
            }
        });
}

fn capture_once_command() -> Result<(), Box<dyn Error>> {
    use std::time::{Duration, Instant};

    let mut controller = load_controller();
    let _redactions = init_logging(&controller);
    let config = controller.config();
    let mut request = CaptureRequest::new(config.capture.fps, config.region)?;
    if let Some(token) = &config.capture.restore_token {
        request = request.with_restore_token(token.expose());
    }

    println!(
        "KDE dialog: choose \"Share this screen\" / \"Поделиться этим экраном\" \
         and pick the LEFT monitor with GTA (DP-1). Do not choose \"Share region\" \
         and do not drag a rectangle."
    );
    use std::io::Write as _;
    let _ = std::io::stdout().flush();
    let mut backend = PortalBackend::new();
    let mut source = backend.start(request)?;
    let info = source.info().clone();
    println!(
        "stream {}x{} mapping={:?} token={}",
        info.stream_width(),
        info.stream_height(),
        info.mapping(),
        if info.restore_token().is_some() {
            "returned"
        } else {
            "none"
        }
    );

    match query_outputs() {
        Ok(outputs) => match calibrate(&info, &outputs, None, None) {
            Ok(mapping) => {
                let output = mapping.output();
                println!(
                    "calibrated output={} logical={}x{} scale={:.4}",
                    output.name(),
                    output.logical_width(),
                    output.logical_height(),
                    output.scale_factor()
                );
            }
            Err(error) => println!("calibration error: {error}"),
        },
        Err(error) => println!("output query error: {error}"),
    }

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut frames = 0u64;
    let mut last: Option<Frame> = None;
    while Instant::now() < deadline && !source.is_ended() {
        if let Some(frame) = source.latest() {
            frames += 1;
            last = Some(frame);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if let Some(frame) = &last {
        write_ppm("/tmp/overglot-capture-full.ppm", frame)?;
        let cropped = crop_region(frame, config.region)?;
        write_ppm("/tmp/overglot-capture-crop.ppm", &cropped)?;
        println!(
            "frames={frames} full={}x{} crop={}x{} samples=/tmp/overglot-capture-full.ppm,/tmp/overglot-capture-crop.ppm",
            frame.width(),
            frame.height(),
            cropped.width(),
            cropped.height()
        );
    } else {
        return Err(format!("no frames arrived (reason: {:?})", source.ended_reason()).into());
    }

    if let Some(token) = info.restore_token() {
        let token = token.clone();
        if let Err(error) = controller.set_restore_token(Some(token)) {
            eprintln!("overglot: could not store the capture token: {error}");
        } else {
            println!("restore token stored in the config");
        }
    }
    drop(source);
    backend.stop();
    Ok(())
}

fn pick_region_command() -> Result<(), Box<dyn Error>> {
    use std::io::ErrorKind;

    let socket = control_socket_path();
    match ControlClient::send(&socket, ControlCommand::PickRegion) {
        Ok(_) => {
            println!("region picker requested from the running instance");
            return Ok(());
        }
        Err(ControlError::Io(error))
            if matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset
            ) => {}
        Err(error) => return Err(format!("could not ask the running instance: {error}").into()),
    }

    let mut controller = load_controller();
    let _redactions = init_logging(&controller);
    let config = controller.config().clone();
    let outputs = query_outputs()?;
    let request = picker_request(
        &outputs,
        config.capture.output.as_deref(),
        None,
        None,
        config.region,
    )?;
    match PickerSession::start(request)?.wait()? {
        PickerOutcome::Confirmed(region) => {
            controller.set_region(region)?;
            println!(
                "subtitle region saved: x={:.4} y={:.4} w={:.4} h={:.4}",
                region.x(),
                region.y(),
                region.width(),
                region.height()
            );
        }
        PickerOutcome::Cancelled => {
            println!("region selection cancelled; the saved region is unchanged");
        }
    }
    Ok(())
}

fn write_ppm(path: &str, frame: &Frame) -> std::io::Result<()> {
    let mut bytes = format!("P6\n{} {}\n255\n", frame.width(), frame.height()).into_bytes();
    let (pixels, _) = frame.rgba().as_chunks::<4>();
    for pixel in pixels {
        bytes.extend_from_slice(&pixel[..3]);
    }
    std::fs::write(path, bytes)
}
