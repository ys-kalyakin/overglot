use std::{
    path::PathBuf,
    sync::{
        atomic::Ordering,
        mpsc::{self, SyncSender},
    },
    thread,
    time::Duration,
};

use overglot_core::{CaptureError, OcrError, WakingSender};
use overglot_settings::{
    CAPTURE_IO_TIMEOUT, ControlCommand, ControlError, ControlReply, ControlServer,
};
use tracing::warn;

use super::capture::StartedCapture;
use crate::ocr_service::OcrService;
use crate::translation_service::TranslationService;
use crate::tray::TrayAction;

pub(super) type CommandSender = WakingSender<RuntimeCommand>;

pub(super) enum RuntimeCommand {
    Tray(TrayAction),
    Control(ControlCommand),
    /// A control command whose caller waits for the result of applying it.
    ControlSync(ControlCommand, SyncSender<ControlReply>),
    CaptureStarted {
        generation: u64,
        result: Result<StartedCapture, CaptureError>,
    },
    OcrLoaded(Result<OcrService, OcrError>),
    TranslationLoaded(Box<Result<TranslationService, String>>),
}

pub fn control_socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("overglot-{}", rustix::process::getuid().as_raw()))
        });
    base.join("overglot").join("control.sock")
}

impl super::Runtime {
    pub(super) fn spawn_control(&mut self, server: ControlServer) {
        if let Err(error) = server.set_nonblocking(true) {
            warn!("control socket is unavailable: {error}");
            return;
        }
        let commands = self.commands.clone();
        let status = self.status_text.clone();
        let shutdown = self.control_shutdown.clone();
        self.control_thread = thread::Builder::new()
            .name("overglot-control".into())
            .spawn(move || {
                while !shutdown.load(Ordering::SeqCst) {
                    match server.accept() {
                        Ok(mut connection) => {
                            let command = connection.read_command();
                            match command {
                                Ok(ControlCommand::Status) => {
                                    let text = status
                                        .lock()
                                        .unwrap_or_else(|error| error.into_inner())
                                        .clone();
                                    let _ = connection.reply(&ControlReply::Status(text));
                                }
                                Ok(ControlCommand::Profile(name)) => {
                                    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                                    let sent = commands
                                        .send(RuntimeCommand::ControlSync(
                                            ControlCommand::Profile(name),
                                            reply_tx,
                                        ))
                                        .is_ok();
                                    let reply = if sent {
                                        reply_rx.recv_timeout(Duration::from_secs(3)).unwrap_or(
                                            ControlReply::Error(
                                                "the runtime did not apply the profile".into(),
                                            ),
                                        )
                                    } else {
                                        ControlReply::Error("runtime stopped".into())
                                    };
                                    let _ = connection.reply(&reply);
                                }
                                Ok(ControlCommand::Resume) => {
                                    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                                    let sent = commands
                                        .send(RuntimeCommand::ControlSync(
                                            ControlCommand::Resume,
                                            reply_tx,
                                        ))
                                        .is_ok();
                                    let reply = if sent {
                                        reply_rx.recv_timeout(Duration::from_secs(3)).unwrap_or(
                                            ControlReply::Error(
                                                "the runtime did not apply the resume".into(),
                                            ),
                                        )
                                    } else {
                                        ControlReply::Error("runtime stopped".into())
                                    };
                                    let _ = connection.reply(&reply);
                                }
                                Ok(ControlCommand::PositionOverlay) => {
                                    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                                    let sent = commands
                                        .send(RuntimeCommand::ControlSync(
                                            ControlCommand::PositionOverlay,
                                            reply_tx,
                                        ))
                                        .is_ok();
                                    let reply = if sent {
                                        reply_rx
                                            .recv_timeout(CAPTURE_IO_TIMEOUT)
                                            .unwrap_or_else(|_| {
                                                ControlReply::Error(
                                                    "the runtime did not open overlay positioning"
                                                        .into(),
                                                )
                                            })
                                    } else {
                                        ControlReply::Error("runtime stopped".into())
                                    };
                                    let _ = connection.reply(&reply);
                                }
                                Ok(ControlCommand::Capture) => {
                                    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                                    let sent = commands
                                        .send(RuntimeCommand::ControlSync(
                                            ControlCommand::Capture,
                                            reply_tx,
                                        ))
                                        .is_ok();
                                    let reply = if sent {
                                        reply_rx
                                            .recv_timeout(CAPTURE_IO_TIMEOUT)
                                            .unwrap_or_else(|_| {
                                                ControlReply::Capture(
                                                    overglot_settings::CaptureReply::Error(
                                                        "the runtime did not answer the capture request"
                                                            .into(),
                                                    ),
                                                )
                                            })
                                    } else {
                                        ControlReply::Error("runtime stopped".into())
                                    };
                                    let _ = connection.reply(&reply);
                                }
                                Ok(command) => {
                                    let sent =
                                        commands.send(RuntimeCommand::Control(command)).is_ok();
                                    let reply = if sent {
                                        ControlReply::Ok
                                    } else {
                                        ControlReply::Error("runtime stopped".into())
                                    };
                                    let _ = connection.reply(&reply);
                                }
                                Err(error) => {
                                    let _ =
                                        connection.reply(&ControlReply::Error(error.to_string()));
                                }
                            }
                        }
                        Err(ControlError::Io(error))
                            if error.kind() == std::io::ErrorKind::WouldBlock =>
                        {
                            thread::sleep(Duration::from_millis(50));
                        }
                        Err(ControlError::Io(error))
                            if error.kind() == std::io::ErrorKind::Interrupted => {}
                        Err(error) => {
                            warn!("control socket failed: {error}");
                            break;
                        }
                    }
                }
            })
            .ok();
    }
}
