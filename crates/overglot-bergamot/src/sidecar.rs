//! The client side of the `translateLocally -p` sidecar: lazy spawn, isolated
//! XDG roots, one request at a time, ignored `update` frames, and one
//! transparent restart after a crash.

use std::{
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Mutex,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use overglot_core::TranslationError;
use tracing::{debug, warn};

use crate::engine::resolve_engine;
use crate::protocol::{EngineReply, ProtocolError, TranslateRequest, read_message, write_message};

/// Everything the client needs to start the engine. Tests override `binary`
/// with a fake native-messaging server.
#[derive(Debug, Clone)]
pub struct SidecarConfig {
    /// Explicit binary path; otherwise [`resolve_engine`] is used.
    pub binary: Option<PathBuf>,
    /// The child's `XDG_DATA_HOME`; models live in `<data_root>/translateLocally/`.
    pub data_root: PathBuf,
    /// The child's `XDG_CONFIG_HOME`; the isolated translateLocally settings
    /// live in `<config_root>/translateLocally/`.
    pub config_root: PathBuf,
    /// Extra arguments forwarded verbatim; used by test harnesses.
    pub extra_args: Vec<String>,
}

const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(5);

struct SidecarState {
    child: Child,
    stdin: ChildStdin,
    responses: Receiver<Result<EngineReply, ProtocolError>>,
    next_id: i32,
}

enum SidecarError {
    Retryable(TranslationError),
    Fatal(TranslationError),
}

impl Drop for SidecarState {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A live connection to the engine process. Spawning is lazy: the first
/// translate request starts the process and doubles as the readiness check.
pub struct BergamotSidecar {
    config: SidecarConfig,
    read_timeout: Duration,
    state: Mutex<Option<SidecarState>>,
}

impl BergamotSidecar {
    pub fn new(config: SidecarConfig) -> Self {
        Self::new_with_read_timeout(config, DEFAULT_READ_TIMEOUT)
    }

    /// Overrides the per-frame read deadline. Production passes the configured
    /// per-line timeout; tests use a short deadline to keep a stalled sidecar
    /// check fast. [`DEFAULT_READ_TIMEOUT`] applies to other callers.
    pub fn new_with_read_timeout(config: SidecarConfig, read_timeout: Duration) -> Self {
        Self {
            config,
            read_timeout,
            state: Mutex::new(None),
        }
    }

    /// Sends one translate request. A crashed engine is restarted once and the
    /// request is retried; a second failure surfaces as an engine error.
    pub fn translate(
        &self,
        source: &str,
        target: &str,
        text: &str,
    ) -> Result<String, TranslationError> {
        let mut attempt = 0;
        loop {
            match self.translate_once(source, target, text) {
                Ok(text) => return Ok(text),
                Err(SidecarError::Retryable(error)) if attempt == 0 => {
                    attempt += 1;
                    warn!(%error, "translateLocally failed once; restarting it");
                    self.restart();
                }
                Err(SidecarError::Retryable(error)) => return Err(error),
                Err(SidecarError::Fatal(error)) => {
                    self.restart();
                    return Err(error);
                }
            }
        }
    }

    fn translate_once(
        &self,
        source: &str,
        target: &str,
        text: &str,
    ) -> Result<String, SidecarError> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let state = match guard.as_mut() {
            Some(state) => state,
            None => guard.insert(self.spawn().map_err(SidecarError::Retryable)?),
        };
        let id = state.next_id;
        state.next_id = state.next_id.wrapping_add(1);
        let request = TranslateRequest::new(id, source, target, text);
        write_message(&mut state.stdin, &request).map_err(|_| {
            SidecarError::Retryable(TranslationError::Provider(
                "translateLocally closed its stdin".to_owned(),
            ))
        })?;
        let mut deadline = Instant::now() + self.read_timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(self.read_timeout_error());
            }
            match state.responses.recv_timeout(remaining) {
                Ok(Ok(reply)) => {
                    if reply.update == Some(true) {
                        deadline = Instant::now() + self.read_timeout;
                        continue;
                    }
                    return reply.into_result(id).map_err(|error| {
                        SidecarError::Retryable(TranslationError::Provider(error))
                    });
                }
                Ok(Err(error)) => {
                    return Err(SidecarError::Retryable(map_protocol(error)));
                }
                Err(RecvTimeoutError::Timeout) => return Err(self.read_timeout_error()),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(SidecarError::Retryable(TranslationError::Provider(
                        "translateLocally closed its stdout".to_owned(),
                    )));
                }
            }
        }
    }

    fn read_timeout_error(&self) -> SidecarError {
        SidecarError::Fatal(TranslationError::Provider(format!(
            "translateLocally did not finish a reply within {} ms",
            self.read_timeout.as_millis()
        )))
    }

    fn spawn(&self) -> Result<SidecarState, TranslationError> {
        let binary = match &self.config.binary {
            Some(binary) => binary.clone(),
            None => resolve_engine().map_err(TranslationError::Provider)?,
        };
        // The engine reads its QSettings from the isolated config root. Keep
        // threads modest so OCR and the game keep CPU, and disable its private
        // cache because the application owns the translation cache.
        if let Err(error) = write_engine_settings(&self.config.config_root) {
            warn!(%error, "could not write the isolated translateLocally settings");
        }
        let mut command = Command::new(&binary);
        command
            .arg("-p")
            .env("XDG_DATA_HOME", &self.config.data_root)
            .env("XDG_CONFIG_HOME", &self.config.config_root)
            .args(&self.config.extra_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        debug!(path = %binary.display(), "spawning translateLocally -p");
        let mut child = command.spawn().map_err(|error| {
            TranslationError::Provider(format!(
                "could not start translateLocally at {}: {error}; download the engine in the \
                 translation settings or set OVERGLOT_BERGAMOT_ENGINE",
                binary.display()
            ))
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| TranslationError::Provider("translateLocally has no stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| TranslationError::Provider("translateLocally has no stdout".into()))?;
        let (responses_tx, responses) = mpsc::channel();
        let reader = thread::Builder::new()
            .name("overglot-bergamot-reader".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    match read_message(&mut reader) {
                        Ok(reply) => {
                            if responses_tx.send(Ok(reply)).is_err() {
                                break;
                            }
                        }
                        Err(error) => {
                            let _ = responses_tx.send(Err(error));
                            break;
                        }
                    }
                }
            });
        if let Err(error) = reader {
            let _ = child.kill();
            let _ = child.wait();
            return Err(TranslationError::Provider(format!(
                "could not start the translateLocally reader: {error}"
            )));
        }
        Ok(SidecarState {
            child,
            stdin,
            responses,
            next_id: 1,
        })
    }

    fn restart(&self) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(state) = guard.take() {
            drop(state);
        }
    }
}

fn write_engine_settings(root: &Path) -> std::io::Result<()> {
    let dir = root.join("translateLocally");
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join("translateLocally.conf"),
        "[General]\ncpu_cores=4\nworkspace=128\ncache_translations=false\n",
    )
}

fn map_protocol(error: ProtocolError) -> TranslationError {
    TranslationError::Provider(format!("translateLocally: {error}"))
}
