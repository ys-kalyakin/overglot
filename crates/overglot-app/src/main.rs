//! overglot entry point.
//!
//! `overglot` runs the capture/OCR/translation pipeline and the tray.
//! `overglot settings` opens the settings window; when another instance owns
//! the control socket, the command is forwarded to it instead.

use std::{
    error::Error,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use overglot_app::{
    logging,
    region_picker::{new_picker_state, picker_request},
    runtime::{Runtime, control_socket_path},
    settings_ui::{CommandSink, SettingsHandles, run_settings},
    tray::TrayStatus,
};
use overglot_capture::{crop::crop_region, mapping::calibrate, portal::PortalBackend};
use overglot_core::{CaptureBackend, CaptureRequest, Frame, RedactionRegistry};
use overglot_overlay::{
    output::query_outputs,
    picker::{PickerOutcome, PickerSession},
};
use overglot_settings::{
    CAPTURE_IO_TIMEOUT, CaptureReply, ControlClient, ControlCommand, ControlError, ControlReply,
    ControlServer, SettingsController, default_config_path, resolve_credential,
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
        Some("history") => {
            if let Err(error) = history_command() {
                eprintln!("overglot: {error}");
                std::process::exit(1);
            }
        }
        Some("profiles") => {
            if let Err(error) = profiles_command() {
                eprintln!("overglot: {error}");
                std::process::exit(1);
            }
        }
        Some("profile") => {
            let Some(name) = arguments.get(1) else {
                eprintln!("overglot: profile requires a name");
                std::process::exit(2);
            };
            if arguments.len() > 2 {
                eprintln!("overglot: unexpected arguments after the profile name");
                std::process::exit(2);
            }
            if let Err(error) = profile_command(name) {
                eprintln!("overglot: {error}");
                std::process::exit(1);
            }
        }
        Some("launch") => {
            if let Err(error) = launch_command(&arguments[1..]) {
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
         overglot history      show or close the translation-history reader\n  \
         overglot profiles     list game profiles and mark the active one\n  \
         overglot profile NAME select a game profile through the running instance\n  \
         overglot launch --profile NAME -- COMMAND...\n  \
                              activate the profile, start overglot if needed, then run COMMAND\n  \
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
    let reply =
        ControlClient::send_with_timeout(&socket, ControlCommand::Capture, CAPTURE_IO_TIMEOUT)
            .map_err(|error| format!("could not start capture: {error}"))?;
    match reply {
        ControlReply::Capture(CaptureReply::Started) => println!("capture start requested"),
        ControlReply::Capture(CaptureReply::StartedWithToken) => {
            println!("capture restore requested")
        }
        ControlReply::Capture(CaptureReply::AlreadyActive) => {
            println!("capture is already active on the configured monitor")
        }
        ControlReply::Capture(CaptureReply::Error(error)) | ControlReply::Error(error) => {
            return Err(format!("could not start capture: {error}").into());
        }
        other => return Err(format!("unexpected capture reply: {other:?}").into()),
    }
    Ok(())
}

fn profiles_command() -> Result<(), Box<dyn Error>> {
    let controller = load_controller();
    for warning in controller.warnings() {
        eprintln!("overglot: warning: {warning}");
    }
    for summary in controller.profile_summaries() {
        let marker = if summary.active { "*" } else { " " };
        let state = if !summary.valid {
            " [invalid]"
        } else if !summary.setup_complete {
            " [setup incomplete]"
        } else {
            ""
        };
        println!("{marker} {} ({}){state}", summary.name, summary.slug);
    }
    Ok(())
}

fn history_command() -> Result<(), Box<dyn Error>> {
    let socket = control_socket_path();
    match ControlClient::send(&socket, ControlCommand::History) {
        Ok(ControlReply::Ok) => Ok(()),
        Ok(ControlReply::Error(error)) => {
            Err(format!("could not open translation history: {error}").into())
        }
        Ok(ControlReply::Status(_)) => Err("unexpected status reply from overglot".into()),
        Ok(ControlReply::Capture(_)) => Err("unexpected capture reply from overglot".into()),
        Err(error) => Err(format!("overglot is not running: {error}").into()),
    }
}

fn profile_command(name: &str) -> Result<(), Box<dyn Error>> {
    let socket = control_socket_path();
    match ControlClient::send(&socket, ControlCommand::Profile(name.to_owned())) {
        Ok(ControlReply::Ok) => {
            println!("profile selected: {name}");
            Ok(())
        }
        Ok(ControlReply::Error(error)) => Err(format!("could not select profile: {error}").into()),
        Ok(ControlReply::Status(_)) => Err("unexpected status reply from overglot".into()),
        Ok(ControlReply::Capture(_)) => Err("unexpected capture reply from overglot".into()),
        Err(error) => Err(format!("overglot is not running: {error}").into()),
    }
}

fn launch_command(args: &[String]) -> Result<(), Box<dyn Error>> {
    let (profile, command) = parse_launch_args(args)?;

    // Resolve against the on-disk configuration so a typo fails before the
    // game starts. The runtime validates again when the control command is
    // applied.
    let controller = load_controller();
    let slug = controller.resolve_profile(&profile).map_err(|error| {
        let available = controller
            .profile_summaries()
            .into_iter()
            .map(|summary| format!("{} ({})", summary.name, summary.slug))
            .collect::<Vec<_>>()
            .join(", ");
        format!("unknown profile: {error}. Available profiles: {available}")
    })?;

    let socket = control_socket_path();
    let first = ControlClient::send(&socket, ControlCommand::Profile(slug.clone()));
    let reply = match first {
        Ok(reply) => Some(reply),
        Err(ControlError::Io(_)) => {
            match start_background_instance().and_then(|()| wait_for_profile(&socket, &slug)) {
                Ok(reply) => Some(reply),
                Err(error) => {
                    eprintln!("overglot: {error}; launching the game without profile activation");
                    None
                }
            }
        }
        Err(error) => {
            return Err(format!("could not contact the running instance: {error}").into());
        }
    };

    if let Some(reply) = reply {
        match reply {
            ControlReply::Ok => {}
            ControlReply::Error(error) => {
                let available = controller
                    .profile_summaries()
                    .into_iter()
                    .map(|summary| format!("{} ({})", summary.name, summary.slug))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!(
                    "could not select profile: {error}. Available profiles: {available}"
                )
                .into());
            }
            ControlReply::Status(_) | ControlReply::Capture(_) => {
                return Err("unexpected status reply from overglot".into());
            }
        }
        let resume = ControlClient::send(&socket, ControlCommand::Resume);
        let capture =
            ControlClient::send_with_timeout(&socket, ControlCommand::Capture, CAPTURE_IO_TIMEOUT);
        confirm_launch_replies(resume, capture)
            .map_err(|error| -> Box<dyn Error> { error.into() })?;
    }

    exec_command(&command)
}

fn confirm_launch_replies(
    resume: Result<ControlReply, ControlError>,
    capture: Result<ControlReply, ControlError>,
) -> Result<(), String> {
    match resume {
        Ok(ControlReply::Ok) => {}
        Ok(ControlReply::Error(error)) => {
            return Err(format!("could not resume translation: {error}"));
        }
        Ok(ControlReply::Status(_) | ControlReply::Capture(_)) => {
            return Err("unexpected reply from overglot while resuming".into());
        }
        Err(error) => return Err(format!("could not resume translation: {error}")),
    }

    match capture {
        Ok(ControlReply::Capture(
            CaptureReply::Started | CaptureReply::StartedWithToken | CaptureReply::AlreadyActive,
        )) => Ok(()),
        Ok(ControlReply::Capture(CaptureReply::Error(error))) => {
            Err(format!("could not start capture: {error}"))
        }
        Ok(ControlReply::Error(error)) => Err(format!("could not start capture: {error}")),
        Ok(ControlReply::Ok | ControlReply::Status(_)) => {
            Err("unexpected reply from overglot while starting capture".into())
        }
        Err(error) => Err(format!("could not start capture: {error}")),
    }
}

fn parse_launch_args(args: &[String]) -> Result<(String, Vec<String>), String> {
    let mut profile = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--profile" => {
                index += 1;
                let Some(name) = args.get(index) else {
                    return Err("--profile requires a name".into());
                };
                profile = Some(name.clone());
            }
            "--" => {
                index += 1;
                break;
            }
            other => {
                return Err(format!(
                    "unknown launch option `{other}`; expected --profile <name> -- <command...>"
                ));
            }
        }
        index += 1;
    }
    let Some(profile) = profile else {
        return Err("--profile is required".into());
    };
    if index >= args.len() {
        return Err("a command is required after --".into());
    }
    Ok((profile, args[index..].to_vec()))
}

fn start_background_instance() -> Result<(), String> {
    let exe =
        std::env::current_exe().map_err(|error| format!("could not locate overglot: {error}"))?;
    let mut command = std::process::Command::new(exe);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Move the application out of the game's process group so Steam does
        // not terminate it when the game exits.
        unsafe {
            command.pre_exec(|| {
                rustix::process::setsid()
                    .map(|_| ())
                    .map_err(std::io::Error::from)
            });
        }
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("could not start overglot: {error}"))
}

fn wait_for_profile(socket: &Path, slug: &str) -> Result<ControlReply, String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match ControlClient::send(socket, ControlCommand::Profile(slug.to_owned())) {
            Ok(reply) => return Ok(reply),
            Err(ControlError::Io(_)) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(100));
            }
            Err(error) => {
                return Err(format!("overglot did not become reachable: {error}"));
            }
        }
    }
}

fn exec_command(command: &[String]) -> Result<(), Box<dyn Error>> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let error = std::process::Command::new(&command[0])
            .args(&command[1..])
            .exec();
        Err(format!("could not execute `{}`: {error}", command[0]).into())
    }
    #[cfg(not(unix))]
    {
        let status = std::process::Command::new(&command[0])
            .args(&command[1..])
            .status()?;
        std::process::exit(status.code().unwrap_or(1));
    }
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
    let capture_granted = Arc::new(AtomicBool::new(
        controller.config().capture.restore_token.is_some(),
    ));
    let runtime_status = Arc::new(Mutex::new("idle".into()));
    let repaint = Arc::new(Mutex::new(None));
    if client {
        spawn_status_poller(
            socket.clone(),
            Arc::clone(&paused),
            Arc::clone(&runtime_status),
            Arc::clone(&repaint),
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
            repaint,
        },
    )?;
    Ok(())
}

fn spawn_status_poller(
    socket: PathBuf,
    paused: Arc<AtomicBool>,
    runtime_status: Arc<Mutex<String>>,
    repaint: Arc<Mutex<Option<egui::Context>>>,
) {
    let _ = thread::Builder::new()
        .name("overglot-settings-status".into())
        .spawn(move || {
            let mut previous: Option<(bool, String)> = None;
            loop {
                let (is_paused, status) = match ControlClient::send(&socket, ControlCommand::Status)
                {
                    Ok(ControlReply::Status(status)) => {
                        (TrayStatus::from_code(&status).is_paused(), status)
                    }
                    Ok(_) | Err(_) => (false, TrayStatus::RuntimeUnavailable.code()),
                };
                paused.store(is_paused, Ordering::SeqCst);
                *runtime_status
                    .lock()
                    .unwrap_or_else(|error| error.into_inner()) = status.clone();
                if previous.as_ref() != Some(&(is_paused, status.clone())) {
                    previous = Some((is_paused, status));
                    if let Some(ctx) = repaint
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .as_ref()
                    {
                        ctx.request_repaint();
                    }
                }
                thread::sleep(Duration::from_millis(500));
            }
        });
}

fn capture_once_command() -> Result<(), Box<dyn Error>> {
    use std::time::{Duration, Instant};

    let mut controller = load_controller();
    let _redactions = init_logging(&controller);
    let config = controller.config();
    let mut request = CaptureRequest::new(config.capture.fps, config.region.clone())?;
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
        let cropped = crop_region(frame, config.region.clone())?;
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
        overglot_i18n::resolve(config.ui.language),
    )?;
    match PickerSession::start(request)?.wait()? {
        PickerOutcome::Confirmed(region) => {
            controller.set_region(region.clone())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn launch_args_require_a_profile_and_a_command() {
        assert!(parse_launch_args(&args(&[])).is_err());
        assert!(parse_launch_args(&args(&["--profile", "Default"])).is_err());
        assert!(parse_launch_args(&args(&["--profile", "Default", "--"])).is_err());
    }

    #[test]
    fn launch_args_pass_the_command_through_unchanged() {
        let (profile, command) = parse_launch_args(&args(&[
            "--profile",
            "Elden Ring",
            "--",
            "/usr/bin/game",
            "--fullscreen",
            "arg with spaces",
        ]))
        .unwrap();
        assert_eq!(profile, "Elden Ring");
        assert_eq!(
            command,
            vec![
                "/usr/bin/game".to_owned(),
                "--fullscreen".to_owned(),
                "arg with spaces".to_owned()
            ]
        );
    }

    #[test]
    fn launch_requires_a_confirmed_resume_and_capture() {
        for reply in [
            CaptureReply::Started,
            CaptureReply::StartedWithToken,
            CaptureReply::AlreadyActive,
        ] {
            assert!(
                confirm_launch_replies(Ok(ControlReply::Ok), Ok(ControlReply::Capture(reply)))
                    .is_ok()
            );
        }

        for capture in [
            Ok(ControlReply::Capture(CaptureReply::Error(
                "portal refused".into(),
            ))),
            Ok(ControlReply::Error("capture is unavailable".into())),
            Err(ControlError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "no reply",
            ))),
        ] {
            let error = confirm_launch_replies(Ok(ControlReply::Ok), capture)
                .expect_err("capture must be confirmed");
            assert!(error.contains("capture"), "{error}");
        }

        let error = confirm_launch_replies(
            Ok(ControlReply::Error("pipeline failed".into())),
            Ok(ControlReply::Capture(CaptureReply::Started)),
        )
        .expect_err("resume must be confirmed");
        assert!(error.contains("resume"), "{error}");
    }

    #[test]
    fn launch_args_reject_unknown_options() {
        assert!(
            parse_launch_args(&args(&["--profile", "Default", "--bad", "--", "game"])).is_err()
        );
    }
}
