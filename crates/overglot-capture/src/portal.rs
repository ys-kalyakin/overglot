use std::{
    os::fd::OwnedFd,
    sync::{
        Arc, Mutex, MutexGuard, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use ashpd::desktop::{
    CreateSessionOptions, PersistMode, ResponseError, Session,
    screencast::{
        CursorMode, OpenPipeWireRemoteOptions, Screencast, SelectSourcesOptions, SourceType,
        StartCastOptions,
    },
};
use overglot_core::{
    CaptureBackend, CaptureError, CaptureInfo, CaptureRequest, Frame, FrameSource, PixelRect,
    SecretString, Wake,
};
use tokio::sync::{Notify, oneshot};

use crate::{
    crop::region_pixel_rect,
    gst::{FrameProcess, RawFrameProcess, inherit_fd},
    latest::LatestFrame,
};

/// A saved grant is expected to restore without user interaction, so it gets a
/// short deadline. A fresh request may wait for the user to answer the dialog.
const TOKEN_RESTORE_TIMEOUT: Duration = Duration::from_secs(30);
const DIALOG_TIMEOUT: Duration = Duration::from_secs(120);
const PORTAL_TIMEOUT_GRACE: Duration = Duration::from_secs(5);
const PORTAL_CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// D-Bus connection creation and session setup are local operations. Bound
/// them separately so a dead shared connection cannot leave an attempt stuck
/// before it has even asked the portal for a dialog.
const PORTAL_SETUP_TIMEOUT: Duration = Duration::from_secs(10);

fn start_timeout(used_token: bool) -> Duration {
    if used_token {
        TOKEN_RESTORE_TIMEOUT
    } else {
        DIALOG_TIMEOUT
    }
}

fn timeout_error(used_token: bool) -> CaptureError {
    if used_token {
        CaptureError::RestoreTimedOut
    } else {
        CaptureError::PermissionDenied("the system capture dialog did not open in time".into())
    }
}

/// The full deadline for one portal start attempt, including the grace period
/// that keeps the outer receive guard behind the portal thread's own timeout.
pub fn start_deadline(used_token: bool) -> Duration {
    start_timeout(used_token) + PORTAL_TIMEOUT_GRACE
}

/// A cancellation handle shared by the runtime and one portal start attempt.
/// Cancellation is sticky, so a late waiter still observes it.
#[derive(Clone)]
pub struct CaptureCancel {
    inner: Arc<CaptureCancelInner>,
}

struct CaptureCancelInner {
    cancelled: AtomicBool,
    notify: Notify,
}

impl CaptureCancel {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(CaptureCancelInner {
                cancelled: AtomicBool::new(false),
                notify: Notify::new(),
            }),
        }
    }

    pub fn cancel(&self) {
        if !self.inner.cancelled.swap(true, Ordering::SeqCst) {
            self.inner.notify.notify_one();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::SeqCst)
    }

    /// Resolves once [`cancel`](Self::cancel) was called. `notify_one` stores a
    /// permit when nobody is waiting yet, so cancellation cannot be lost
    /// between the flag check and the await.
    pub async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        self.inner.notify.notified().await;
    }
}

impl Default for CaptureCancel {
    fn default() -> Self {
        Self::new()
    }
}

/// A portal session that has been started and described to the caller.
pub(crate) struct OpenedPortal {
    info: CaptureInfo,
    fd: OwnedFd,
    serial: u64,
    control: PortalControl,
}

/// Keeps the portal session alive on its own thread until capture stops.
pub(crate) struct PortalControl {
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl PortalControl {
    fn new(shutdown: oneshot::Sender<()>, thread: JoinHandle<()>) -> Self {
        Self {
            shutdown: Some(shutdown),
            thread: Some(thread),
        }
    }

    pub(crate) fn stop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for PortalControl {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Opens the portal session. Separated from `PortalBackend` so lifecycle glue
/// can be tested without a live portal.
pub(crate) trait PortalOpener: Send {
    fn open(
        &mut self,
        request: &CaptureRequest,
        cancel: CaptureCancel,
    ) -> Result<OpenedPortal, CaptureError>;
}

/// Starts the GStreamer frame process. Separated for tests.
pub(crate) trait FrameSpawner: Send {
    fn spawn(
        &mut self,
        fd: OwnedFd,
        info: &CaptureInfo,
        serial: u64,
        fps: u8,
        generation: u64,
        latest: LatestFrame,
    ) -> Result<Box<dyn FrameProcess>, CaptureError>;
}

/// Portal ScreenCast capture backend.
pub struct PortalBackend {
    opener: Box<dyn PortalOpener>,
    spawner: Box<dyn FrameSpawner>,
    active: Weak<SessionState>,
    generation: u64,
    wake: Wake,
}

impl Default for PortalBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl PortalBackend {
    pub fn new() -> Self {
        Self {
            opener: Box::new(AshpdOpener),
            spawner: Box::new(GstSpawner),
            active: Weak::new(),
            generation: 0,
            wake: Wake::default(),
        }
    }

    #[cfg(test)]
    fn with_parts(opener: Box<dyn PortalOpener>, spawner: Box<dyn FrameSpawner>) -> Self {
        Self {
            opener,
            spawner,
            active: Weak::new(),
            generation: 0,
            wake: Wake::default(),
        }
    }

    /// Starts a portal stream that can be cancelled while the system dialog or
    /// a token restore is still pending.
    pub fn start_cancellable(
        &mut self,
        request: CaptureRequest,
        cancel: CaptureCancel,
    ) -> Result<Box<dyn FrameSource>, CaptureError> {
        self.stop();
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;

        let OpenedPortal {
            info,
            fd,
            serial,
            mut control,
        } = self.opener.open(&request, cancel)?;
        let crop = region_pixel_rect(&request.region(), info.stream_width(), info.stream_height())?;
        let info = info.with_frame_crop(crop);
        let latest = LatestFrame::with_wake(self.wake.clone());
        let process =
            match self
                .spawner
                .spawn(fd, &info, serial, request.fps(), generation, latest.clone())
            {
                Ok(process) => process,
                Err(error) => {
                    control.stop();
                    return Err(error);
                }
            };

        let state = Arc::new(SessionState {
            info,
            latest,
            process: Mutex::new(Some(process)),
            control: Mutex::new(Some(control)),
            stopping: AtomicBool::new(false),
        });
        self.active = Arc::downgrade(&state);
        Ok(Box::new(PortalFrameSource { state }))
    }
}

impl CaptureBackend for PortalBackend {
    fn name(&self) -> &'static str {
        "portal"
    }

    fn set_wake(&mut self, wake: Wake) {
        self.wake = wake;
    }

    fn start(&mut self, request: CaptureRequest) -> Result<Box<dyn FrameSource>, CaptureError> {
        self.start_cancellable(request, CaptureCancel::new())
    }

    fn stop(&mut self) {
        if let Some(state) = self.active.upgrade() {
            state.stop();
        }
        self.active = Weak::new();
    }
}

impl Drop for PortalBackend {
    fn drop(&mut self) {
        self.stop();
    }
}

struct SessionState {
    info: CaptureInfo,
    latest: LatestFrame,
    process: Mutex<Option<Box<dyn FrameProcess>>>,
    control: Mutex<Option<PortalControl>>,
    stopping: AtomicBool,
}

impl SessionState {
    fn stop(&self) {
        if self.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(mut process) = lock(&self.process).take() {
            process.stop();
        }
        if let Some(mut control) = lock(&self.control).take() {
            control.stop();
        }
        self.latest.mark_ended_with("capture stopped");
    }
}

impl Drop for SessionState {
    fn drop(&mut self) {
        self.stop();
    }
}

struct PortalFrameSource {
    state: Arc<SessionState>,
}

impl FrameSource for PortalFrameSource {
    fn info(&self) -> &CaptureInfo {
        &self.state.info
    }

    fn latest(&mut self) -> Option<Frame> {
        self.state.latest.take()
    }

    fn is_ended(&self) -> bool {
        self.state.latest.is_ended()
    }

    fn ended_reason(&self) -> Option<String> {
        let reason = self.state.latest.ended_reason()?;
        // Name the captured output so a stream loss reports which monitor was
        // lost. Portal closure and monitor disconnection surface the same way.
        match (reason.as_str(), self.state.info.mapping()) {
            ("capture stream ended", Some(output)) => {
                Some(format!("capture stream from {output} ended"))
            }
            _ => Some(reason),
        }
    }
}

impl Drop for PortalFrameSource {
    fn drop(&mut self) {
        self.state.stop();
    }
}

struct AshpdOpener;

impl PortalOpener for AshpdOpener {
    fn open(
        &mut self,
        request: &CaptureRequest,
        cancel: CaptureCancel,
    ) -> Result<OpenedPortal, CaptureError> {
        let used_token = request.restore_token().is_some();
        let request = request.clone();
        let (setup_tx, setup_rx) = mpsc::sync_channel(1);
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let thread_cancel = cancel.clone();
        let thread = thread::Builder::new()
            .name("overglot-portal".to_owned())
            .spawn(move || portal_thread_main(request, setup_tx, shutdown_rx, thread_cancel))
            .map_err(|error| {
                CaptureError::Unavailable(format!("could not start the portal thread: {error}"))
            })?;

        let (started, thread) = wait_for_started(
            thread,
            setup_rx,
            start_deadline(used_token),
            &cancel,
            used_token,
        )?;
        Ok(OpenedPortal {
            info: started.info,
            fd: started.fd,
            serial: started.serial,
            control: PortalControl::new(shutdown_tx, thread),
        })
    }
}

fn wait_for_started(
    thread: thread::JoinHandle<()>,
    setup_rx: mpsc::Receiver<Result<StartedSession, CaptureError>>,
    deadline: Duration,
    cancel: &CaptureCancel,
    used_token: bool,
) -> Result<(StartedSession, thread::JoinHandle<()>), CaptureError> {
    match setup_rx.recv_timeout(deadline) {
        Ok(Ok(started)) => Ok((started, thread)),
        Ok(Err(error)) => {
            let _ = thread.join();
            Err(error)
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            // The inner portal timeout should fire first; this guard also
            // cancels and reaps the thread if a portal future gets stuck.
            cancel.cancel();
            let _ = thread.join();
            Err(timeout_error(used_token))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = thread.join();
            Err(CaptureError::Backend(
                "the portal thread stopped before reporting a session".into(),
            ))
        }
    }
}

struct StartedSession {
    info: CaptureInfo,
    fd: OwnedFd,
    serial: u64,
}

fn portal_thread_main(
    request: CaptureRequest,
    setup_tx: mpsc::SyncSender<Result<StartedSession, CaptureError>>,
    shutdown_rx: oneshot::Receiver<()>,
    cancel: CaptureCancel,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = setup_tx.send(Err(CaptureError::Backend(format!(
                "could not start the portal runtime: {error}"
            ))));
            return;
        }
    };

    match runtime.block_on(open_portal(&request, &cancel)) {
        Ok((session, started)) => {
            if setup_tx.send(Ok(started)).is_err() {
                // The caller gave up; close the session rather than leaving it
                // open in the portal.
                runtime.block_on(async {
                    let _ = tokio::time::timeout(PORTAL_CLOSE_TIMEOUT, session.close()).await;
                });
                return;
            }
            // Keep the session (and its D-Bus connection) alive until capture
            // stops. A dropped sender, cancellation, or a dropped handle also
            // ends the loop.
            runtime.block_on(async {
                tokio::select! {
                    _ = shutdown_rx => {}
                    _ = cancel.cancelled() => {}
                }
            });
            runtime.block_on(async {
                let _ = tokio::time::timeout(PORTAL_CLOSE_TIMEOUT, session.close()).await;
            });
        }
        Err(error) => {
            let _ = setup_tx.send(Err(error));
        }
    }
}

async fn open_portal(
    request: &CaptureRequest,
    cancel: &CaptureCancel,
) -> Result<(Session<Screencast>, StartedSession), CaptureError> {
    if cancel.is_cancelled() {
        return Err(CaptureError::Cancelled);
    }
    let used_token = request.restore_token().is_some();

    // `ashpd`'s convenience constructor caches one process-global D-Bus
    // connection. Once the first portal thread exits that connection can no
    // longer service new proxies, so every reconnect hangs before it sends a
    // single ScreenCast call. Give each attempt its own connection instead.
    let setup = async {
        let connection = ashpd::zbus::Connection::session().await.map_err(|error| {
            CaptureError::Unavailable(format!(
                "could not connect to the D-Bus session bus: {error}"
            ))
        })?;
        let proxy = Screencast::with_connection(connection)
            .await
            .map_err(|error| map_portal_error(error, used_token))?;
        let session = proxy
            .create_session(CreateSessionOptions::default())
            .await
            .map_err(|error| map_portal_error(error, used_token))?;
        Ok::<_, CaptureError>((proxy, session))
    };
    let (proxy, session) = tokio::select! {
        result = tokio::time::timeout(PORTAL_SETUP_TIMEOUT, setup) => match result {
            Ok(Ok(opened)) => opened,
            Ok(Err(error)) => return Err(error),
            Err(_) => {
                return Err(CaptureError::Backend(
                    "the portal did not respond while creating the capture session".into(),
                ));
            }
        },
        _ = cancel.cancelled() => return Err(CaptureError::Cancelled),
    };

    match tokio::time::timeout(
        start_timeout(used_token),
        open_portal_session_or_cancel(&proxy, &session, request, used_token, cancel),
    )
    .await
    {
        Ok(Ok(started)) => Ok((session, started)),
        Ok(Err(error)) => {
            let _ = tokio::time::timeout(PORTAL_CLOSE_TIMEOUT, session.close()).await;
            Err(error)
        }
        Err(_) => {
            // Close the portal session so a timed-out attempt cannot leave a
            // pending request or dialog behind for the next attempt.
            let _ = tokio::time::timeout(PORTAL_CLOSE_TIMEOUT, session.close()).await;
            Err(timeout_error(used_token))
        }
    }
}

async fn open_portal_session_or_cancel(
    proxy: &Screencast,
    session: &Session<Screencast>,
    request: &CaptureRequest,
    used_token: bool,
    cancel: &CaptureCancel,
) -> Result<StartedSession, CaptureError> {
    tokio::select! {
        result = open_portal_session(proxy, session, request, used_token) => result,
        _ = cancel.cancelled() => Err(CaptureError::Cancelled),
    }
}

async fn open_portal_session(
    proxy: &Screencast,
    session: &Session<Screencast>,
    request: &CaptureRequest,
    used_token: bool,
) -> Result<StartedSession, CaptureError> {
    let mut options = SelectSourcesOptions::default()
        .set_sources(SourceType::MONITOR)
        .set_multiple(false)
        .set_cursor_mode(CursorMode::HIDDEN)
        .set_persist_mode(PersistMode::ExplicitlyRevoked);
    if let Some(token) = request.restore_token() {
        options = options.set_restore_token(token.expose());
    }
    proxy
        .select_sources(session, options)
        .await
        .map_err(|error| map_portal_error(error, used_token))?
        .response()
        .map_err(|error| map_portal_error(error, used_token))?;

    let streams = proxy
        .start(session, None, StartCastOptions::default())
        .await
        .map_err(|error| map_portal_error(error, used_token))?
        .response()
        .map_err(|error| map_portal_error(error, used_token))?;

    let stream = streams
        .streams()
        .first()
        .ok_or_else(|| CaptureError::Backend("the portal returned no streams".into()))?;
    let (width, height) = stream
        .size()
        .ok_or_else(|| CaptureError::Backend("the portal stream has no size".into()))?;
    if width <= 0 || height <= 0 {
        return Err(CaptureError::Backend(format!(
            "the portal stream has an invalid size {width}x{height}"
        )));
    }
    let serial = stream
        .pipewire_serial()
        .ok_or_else(|| CaptureError::Backend("the portal stream has no PipeWire serial".into()))?;
    let mapping = stream.mapping_id().map(str::to_owned);
    let restore_token = streams.restore_token().map(SecretString::new);
    let info = CaptureInfo::new(width as u32, height as u32, mapping, restore_token);

    let fd = proxy
        .open_pipe_wire_remote(session, OpenPipeWireRemoteOptions::default())
        .await
        .map_err(|error| map_portal_error(error, used_token))?;

    Ok(StartedSession { info, fd, serial })
}

fn map_portal_error(error: ashpd::Error, used_token: bool) -> CaptureError {
    match error {
        ashpd::Error::Response(ResponseError::Cancelled) => {
            if used_token {
                CaptureError::RestoreTokenRejected
            } else {
                CaptureError::PermissionDenied("the capture dialog was dismissed".into())
            }
        }
        ashpd::Error::Response(ResponseError::Other) => {
            if used_token {
                CaptureError::RestoreTokenRejected
            } else {
                CaptureError::PermissionDenied(
                    "the capture dialog closed without a selection".into(),
                )
            }
        }
        ashpd::Error::PortalNotFound(_) => CaptureError::Unavailable(
            "the XDG Desktop Portal ScreenCast interface is not available".into(),
        ),
        other => CaptureError::Backend(other.to_string()),
    }
}

struct GstSpawner;

impl FrameSpawner for GstSpawner {
    fn spawn(
        &mut self,
        fd: OwnedFd,
        info: &CaptureInfo,
        serial: u64,
        fps: u8,
        generation: u64,
        latest: LatestFrame,
    ) -> Result<Box<dyn FrameProcess>, CaptureError> {
        let fd_number = inherit_fd(&fd).map_err(|error| {
            CaptureError::Backend(format!(
                "could not pass the PipeWire fd to GStreamer: {error}"
            ))
        })?;
        let mut command = std::process::Command::new("gst-launch-1.0");
        command.arg("-q").args(gst_pipeline(
            fd_number,
            serial,
            fps,
            info.stream_width(),
            info.stream_height(),
            info.frame_crop(),
        ));
        let process = RawFrameProcess::spawn(
            command,
            info.frame_width(),
            info.frame_height(),
            generation,
            latest,
        )
        .map_err(|error| {
            CaptureError::Backend(format!("could not start the GStreamer capture: {error}"))
        })?;
        // The child inherited the fd; the parent copy can close now.
        drop(fd);
        Ok(Box::new(process))
    }
}

fn gst_pipeline(
    fd: i32,
    serial: u64,
    fps: u8,
    stream_width: u32,
    stream_height: u32,
    crop: Option<PixelRect>,
) -> Vec<String> {
    let mut pipeline = vec![
        "pipewiresrc".to_owned(),
        format!("fd={fd}"),
        format!("target-object={serial}"),
        "on-disconnect=eos".to_owned(),
        "!".to_owned(),
    ];
    pipeline.extend([
        "videorate".to_owned(),
        "!".to_owned(),
        format!("video/x-raw,framerate={fps}/1"),
        "!".to_owned(),
    ]);
    let (width, height) = crop.map_or((stream_width, stream_height), |crop| {
        pipeline.extend([
            "videocrop".to_owned(),
            format!("left={}", crop.x()),
            format!("right={}", stream_width.saturating_sub(crop.right())),
            format!("top={}", crop.y()),
            format!("bottom={}", stream_height.saturating_sub(crop.bottom())),
            "!".to_owned(),
        ]);
        (crop.width(), crop.height())
    });
    pipeline.extend([
        "videoconvert".to_owned(),
        "!".to_owned(),
        format!("video/x-raw,format=RGBA,width={width},height={height}"),
        "!".to_owned(),
        "fdsink".to_owned(),
        "fd=1".to_owned(),
        "sync=false".to_owned(),
    ]);
    pipeline
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
mod tests {
    use std::{
        fs::File,
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        },
    };

    use overglot_core::Region;

    use super::*;

    struct FakeOpener {
        results: Vec<Result<OpenedPortal, CaptureError>>,
        opens: Arc<AtomicUsize>,
    }

    impl PortalOpener for FakeOpener {
        fn open(
            &mut self,
            _request: &CaptureRequest,
            _cancel: CaptureCancel,
        ) -> Result<OpenedPortal, CaptureError> {
            self.opens.fetch_add(1, Ordering::SeqCst);
            self.results.remove(0)
        }
    }

    struct FakeProcess {
        stopped: Arc<AtomicBool>,
    }

    impl FrameProcess for FakeProcess {
        fn stop(&mut self) {
            self.stopped.store(true, Ordering::SeqCst);
        }
    }

    impl Drop for FakeProcess {
        fn drop(&mut self) {
            self.stop();
        }
    }

    struct FakeSpawner {
        process_stopped: Arc<AtomicBool>,
        latest: Arc<Mutex<Option<LatestFrame>>>,
        fail: bool,
    }

    impl FrameSpawner for FakeSpawner {
        fn spawn(
            &mut self,
            _fd: OwnedFd,
            info: &CaptureInfo,
            _serial: u64,
            _fps: u8,
            _generation: u64,
            latest: LatestFrame,
        ) -> Result<Box<dyn FrameProcess>, CaptureError> {
            assert!(info.stream_width() > 0);
            *lock(&self.latest) = Some(latest);
            if self.fail {
                return Err(CaptureError::Backend("spawn failed".into()));
            }
            Ok(Box::new(FakeProcess {
                stopped: self.process_stopped.clone(),
            }))
        }
    }

    struct Fixture {
        backend: PortalBackend,
        opens: Arc<AtomicUsize>,
        process_stopped: Arc<AtomicBool>,
        latest: Arc<Mutex<Option<LatestFrame>>>,
    }

    fn fixture(sessions: Vec<(&'static str, Arc<AtomicBool>)>, fail_spawn: bool) -> Fixture {
        let opens = Arc::new(AtomicUsize::new(0));
        let process_stopped = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(None));
        let results = sessions
            .into_iter()
            .map(|(name, control_stopped)| fake_started(name, &control_stopped))
            .collect();
        let opener = FakeOpener {
            results,
            opens: opens.clone(),
        };
        let spawner = FakeSpawner {
            process_stopped: process_stopped.clone(),
            latest: latest.clone(),
            fail: fail_spawn,
        };
        Fixture {
            backend: PortalBackend::with_parts(Box::new(opener), Box::new(spawner)),
            opens,
            process_stopped,
            latest,
        }
    }

    fn fake_started(
        name: &str,
        control_stopped: &Arc<AtomicBool>,
    ) -> Result<OpenedPortal, CaptureError> {
        let fd: OwnedFd = File::open("/dev/null").expect("/dev/null").into();
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let flag = control_stopped.clone();
        // The stand-in portal thread exits only when the control is stopped
        // (or dropped), so the flag proves the shutdown path ran.
        let thread = std::thread::spawn(move || {
            let _ = shutdown_rx.blocking_recv();
            flag.store(true, Ordering::SeqCst);
        });
        Ok(OpenedPortal {
            info: CaptureInfo::new(64, 32, Some(name.into()), None),
            fd,
            serial: 42,
            control: PortalControl::new(shutdown_tx, thread),
        })
    }

    fn request() -> CaptureRequest {
        CaptureRequest::new(4, Region::default()).unwrap()
    }

    #[test]
    fn start_and_drop_stop_both_the_process_and_the_portal_session() {
        let control_stopped = Arc::new(AtomicBool::new(false));
        let mut fixture = fixture(vec![("HDMI-A-1", control_stopped.clone())], false);
        let mut source = fixture.backend.start(request()).expect("started");
        assert_eq!(source.info().stream_width(), 64);
        assert_eq!(source.info().mapping(), Some("HDMI-A-1"));
        assert!(!source.is_ended());
        assert!(source.latest().is_none());

        drop(source);
        assert!(fixture.process_stopped.load(Ordering::SeqCst));
        assert!(control_stopped.load(Ordering::SeqCst));
        assert_eq!(fixture.opens.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn portal_frames_wake_the_runtime() {
        let control_stopped = Arc::new(AtomicBool::new(false));
        let mut fixture = fixture(vec![("HDMI-A-1", control_stopped)], false);
        let (wake, wake_rx) = Wake::channel();
        fixture.backend.set_wake(wake);
        let _source = fixture.backend.start(request()).expect("started");
        let latest = lock(&fixture.latest)
            .as_ref()
            .cloned()
            .expect("the spawner received the slot");

        latest.publish(Frame::new(1, 1, 2, 2, vec![0u8; 16]).expect("frame"));
        assert!(wake_rx.try_recv().is_ok(), "a captured frame must wake");
    }

    #[test]
    fn backend_stop_ends_the_source() {
        let control_stopped = Arc::new(AtomicBool::new(false));
        let mut fixture = fixture(vec![("HDMI-A-1", control_stopped.clone())], false);
        let mut source = fixture.backend.start(request()).expect("started");

        fixture.backend.stop();
        assert!(source.is_ended());
        assert_eq!(source.ended_reason().as_deref(), Some("capture stopped"));
        assert!(fixture.process_stopped.load(Ordering::SeqCst));
        assert!(control_stopped.load(Ordering::SeqCst));
        assert!(source.latest().is_none());
    }

    #[test]
    fn restarting_after_stop_creates_a_new_session() {
        let first_control = Arc::new(AtomicBool::new(false));
        let second_control = Arc::new(AtomicBool::new(false));
        let mut fixture = fixture(
            vec![
                ("HDMI-A-1", first_control.clone()),
                ("HDMI-A-1", second_control.clone()),
            ],
            false,
        );

        let first = fixture.backend.start(request()).expect("first start");
        fixture.backend.stop();
        assert!(first.is_ended());
        assert!(first_control.load(Ordering::SeqCst));

        let second = fixture.backend.start(request()).expect("second start");
        assert_eq!(fixture.opens.load(Ordering::SeqCst), 2);
        assert!(!second.is_ended());
        fixture.backend.stop();
        assert!(second.is_ended());
        assert!(second_control.load(Ordering::SeqCst));
    }

    #[test]
    fn spawn_failure_stops_the_portal_session() {
        let control_stopped = Arc::new(AtomicBool::new(false));
        let mut fixture = fixture(vec![("HDMI-A-1", control_stopped.clone())], true);
        let error = fixture.backend.start(request()).err().expect("error");
        assert_eq!(error, CaptureError::Backend("spawn failed".into()));
        assert!(fixture.backend.active.upgrade().is_none());
        assert!(control_stopped.load(Ordering::SeqCst));
    }

    #[test]
    fn opener_errors_are_returned_unchanged() {
        let control_stopped = Arc::new(AtomicBool::new(false));
        let mut fixture = fixture(vec![("HDMI-A-1", control_stopped)], false);
        fixture.backend.opener = Box::new(FakeOpener {
            results: vec![Err(CaptureError::PermissionDenied("no".into()))],
            opens: fixture.opens.clone(),
        });
        let error = fixture.backend.start(request()).err().expect("error");
        assert_eq!(error, CaptureError::PermissionDenied("no".into()));
    }

    #[test]
    fn stream_end_reason_is_exposed() {
        let control_stopped = Arc::new(AtomicBool::new(false));
        let mut fixture = fixture(vec![("HDMI-A-1", control_stopped)], false);
        let source = fixture.backend.start(request()).expect("started");
        let latest = lock(&fixture.latest).clone().expect("latest handle");
        latest.mark_ended_with("capture stream ended");
        assert!(source.is_ended());
        assert_eq!(
            source.ended_reason().as_deref(),
            Some("capture stream from HDMI-A-1 ended")
        );
    }

    #[test]
    fn cancelled_dialog_and_stale_token_have_distinct_errors() {
        assert_eq!(
            map_portal_error(ashpd::Error::Response(ResponseError::Cancelled), false),
            CaptureError::PermissionDenied("the capture dialog was dismissed".into())
        );
        assert_eq!(
            map_portal_error(ashpd::Error::Response(ResponseError::Cancelled), true),
            CaptureError::RestoreTokenRejected
        );
    }

    #[test]
    fn token_restores_use_a_short_deadline_and_report_a_stale_grant() {
        assert_eq!(start_timeout(true), Duration::from_secs(30));
        assert_eq!(start_timeout(false), Duration::from_secs(120));
        assert_eq!(start_deadline(true), Duration::from_secs(35));
        assert_eq!(start_deadline(false), Duration::from_secs(125));
        assert_eq!(timeout_error(true), CaptureError::RestoreTimedOut);
        assert_eq!(
            timeout_error(false),
            CaptureError::PermissionDenied("the system capture dialog did not open in time".into())
        );
    }

    struct BlockingOpener {
        entered: Arc<AtomicBool>,
    }

    impl PortalOpener for BlockingOpener {
        fn open(
            &mut self,
            _request: &CaptureRequest,
            cancel: CaptureCancel,
        ) -> Result<OpenedPortal, CaptureError> {
            self.entered.store(true, Ordering::SeqCst);
            while !cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(CaptureError::Cancelled)
        }
    }

    #[test]
    fn a_cancelled_start_returns_immediately_without_an_active_session() {
        let entered = Arc::new(AtomicBool::new(false));
        let cancel = CaptureCancel::new();
        let worker_cancel = cancel.clone();
        let latest = Arc::new(Mutex::new(None));
        let mut backend = PortalBackend::with_parts(
            Box::new(BlockingOpener {
                entered: entered.clone(),
            }),
            Box::new(FakeSpawner {
                process_stopped: Arc::new(AtomicBool::new(false)),
                latest,
                fail: false,
            }),
        );

        let worker =
            std::thread::spawn(move || backend.start_cancellable(request(), worker_cancel));
        while !entered.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        cancel.cancel();

        let error = worker
            .join()
            .expect("start thread finishes")
            .err()
            .expect("cancelled start");
        assert_eq!(error, CaptureError::Cancelled);
    }

    #[test]
    fn an_outer_start_timeout_cancels_and_joins_the_portal_thread() {
        let cancel = CaptureCancel::new();
        let thread_cancel = cancel.clone();
        let thread = std::thread::spawn(move || {
            while !thread_cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let (_setup_tx, setup_rx) = mpsc::sync_channel(1);

        let error = wait_for_started(thread, setup_rx, Duration::from_millis(20), &cancel, true)
            .err()
            .expect("outer timeout");

        assert_eq!(error, CaptureError::RestoreTimedOut);
        assert!(cancel.is_cancelled());
    }

    #[test]
    fn a_timed_out_opener_returns_the_stale_grant_error_without_an_active_session() {
        let mut fixture = fixture(vec![], false);
        fixture.backend.opener = Box::new(FakeOpener {
            results: vec![Err(CaptureError::RestoreTimedOut)],
            opens: fixture.opens.clone(),
        });

        let error = fixture.backend.start(request()).err().expect("error");

        assert_eq!(error, CaptureError::RestoreTimedOut);
        assert!(fixture.backend.active.upgrade().is_none());
        assert_eq!(fixture.opens.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn gst_pipeline_uses_separate_tokens_and_the_portal_serial() {
        let pipeline = gst_pipeline(7, 42, 4, 2560, 1440, None);
        assert!(pipeline.contains(&"fd=7".to_owned()));
        assert!(pipeline.contains(&"target-object=42".to_owned()));
        assert!(pipeline.contains(&"videorate".to_owned()));
        assert!(pipeline.contains(&"video/x-raw,framerate=4/1".to_owned()));
        assert!(pipeline.contains(&"video/x-raw,format=RGBA,width=2560,height=1440".to_owned()));
        assert!(pipeline.contains(&"fdsink".to_owned()));
        assert_eq!(pipeline.last().map(String::as_str), Some("sync=false"));
    }

    #[test]
    fn gst_pipeline_crops_after_rate_and_before_conversion() {
        let crop = PixelRect::new(100, 200, 800, 300).unwrap();
        let pipeline = gst_pipeline(7, 42, 4, 2560, 1440, Some(crop));
        assert!(pipeline.contains(&"videocrop".to_owned()));
        assert!(pipeline.contains(&"left=100".to_owned()));
        assert!(pipeline.contains(&"right=1660".to_owned()));
        assert!(pipeline.contains(&"top=200".to_owned()));
        assert!(pipeline.contains(&"bottom=940".to_owned()));
        assert!(pipeline.contains(&"video/x-raw,format=RGBA,width=800,height=300".to_owned()));
        let rate_at = pipeline.iter().position(|arg| arg == "videorate").unwrap();
        let crop_at = pipeline.iter().position(|arg| arg == "videocrop").unwrap();
        let convert_at = pipeline
            .iter()
            .position(|arg| arg == "videoconvert")
            .unwrap();
        assert!(rate_at < crop_at);
        assert!(crop_at < convert_at);
    }
}
