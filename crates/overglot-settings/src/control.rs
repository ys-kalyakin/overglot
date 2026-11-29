use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    time::Duration,
};

use thiserror::Error;

const MAX_LINE: u64 = 4096;
const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// A capture request may need to stop and close the previous portal session
/// before it can reply, so it gets a larger deadline than other commands.
pub const CAPTURE_IO_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlCommand {
    OpenSettings,
    SettingsChanged,
    Capture,
    Pause,
    Resume,
    PickRegion,
    PositionOverlay,
    History,
    Quit,
    Status,
    /// Select a game profile by display name or slug. The runtime replies with
    /// `Ok` only after the profile has been applied.
    Profile(String),
}

impl ControlCommand {
    pub fn encode(&self) -> String {
        match self {
            Self::OpenSettings => "open-settings".to_owned(),
            Self::SettingsChanged => "settings-changed".to_owned(),
            Self::Capture => "capture".to_owned(),
            Self::Pause => "pause".to_owned(),
            Self::Resume => "resume".to_owned(),
            Self::PickRegion => "pick-region".to_owned(),
            Self::PositionOverlay => "position-overlay".to_owned(),
            Self::History => "history".to_owned(),
            Self::Quit => "quit".to_owned(),
            Self::Status => "status".to_owned(),
            Self::Profile(name) => format!("profile {name}"),
        }
    }

    pub fn parse(input: &str) -> Result<Self, ControlError> {
        let input = input.trim();
        if let Some(name) = input.strip_prefix("profile ") {
            let name = name.trim();
            if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
                return Err(ControlError::Protocol("invalid profile name".into()));
            }
            return Ok(Self::Profile(name.to_owned()));
        }
        match input {
            "open-settings" => Ok(Self::OpenSettings),
            "settings-changed" => Ok(Self::SettingsChanged),
            "capture" => Ok(Self::Capture),
            "pause" => Ok(Self::Pause),
            "resume" => Ok(Self::Resume),
            "pick-region" => Ok(Self::PickRegion),
            "position-overlay" => Ok(Self::PositionOverlay),
            "history" => Ok(Self::History),
            "quit" => Ok(Self::Quit),
            "status" => Ok(Self::Status),
            other => Err(ControlError::Protocol(format!(
                "unknown control command `{other}`"
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlReply {
    Ok,
    Status(String),
    Capture(CaptureReply),
    Error(String),
}

/// The result of an explicit capture request. `Error` carries a user-facing
/// explanation when the runtime could not start an attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureReply {
    Started,
    StartedWithToken,
    AlreadyActive,
    Error(String),
}

impl CaptureReply {
    fn encode(&self) -> String {
        match self {
            Self::Started => "started".to_owned(),
            Self::StartedWithToken => "started-with-token".to_owned(),
            Self::AlreadyActive => "already-active".to_owned(),
            Self::Error(error) => format!("error:{}", one_line(error)),
        }
    }

    fn parse(input: &str) -> Result<Self, ControlError> {
        if input == "started" {
            return Ok(Self::Started);
        }
        if input == "started-with-token" {
            return Ok(Self::StartedWithToken);
        }
        if input == "already-active" {
            return Ok(Self::AlreadyActive);
        }
        if let Some(error) = input.strip_prefix("error:") {
            return Ok(Self::Error(error.to_owned()));
        }
        Err(ControlError::Protocol(format!(
            "unknown capture reply `{input}`"
        )))
    }
}

impl ControlReply {
    pub fn encode(&self) -> String {
        match self {
            Self::Ok => "ok\n".to_owned(),
            Self::Status(status) => format!("status:{}\n", one_line(status)),
            Self::Capture(reply) => format!("capture:{}\n", reply.encode()),
            Self::Error(error) => format!("error:{}\n", one_line(error)),
        }
    }

    pub fn parse(input: &str) -> Result<Self, ControlError> {
        let line = input.trim_end_matches(['\r', '\n']);
        if line == "ok" {
            return Ok(Self::Ok);
        }
        if let Some(status) = line.strip_prefix("status:") {
            return Ok(Self::Status(status.to_owned()));
        }
        if let Some(capture) = line.strip_prefix("capture:") {
            return CaptureReply::parse(capture).map(Self::Capture);
        }
        if let Some(error) = line.strip_prefix("error:") {
            return Ok(Self::Error(error.to_owned()));
        }
        Err(ControlError::Protocol(format!(
            "unknown control reply `{line}`"
        )))
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

#[derive(Debug, Error)]
pub enum ControlError {
    #[error("another Overglot instance is already running")]
    AlreadyRunning,
    #[error("control protocol error: {0}")]
    Protocol(String),
    #[error("control socket error: {0}")]
    Io(#[from] std::io::Error),
}

/// A running single-instance control socket. Dropping it removes the socket
/// file. A second process gets `AlreadyRunning` and can then connect and send
/// `OpenSettings`.
pub struct ControlServer {
    listener: UnixListener,
    path: PathBuf,
}

impl ControlServer {
    pub fn bind(path: impl Into<PathBuf>) -> Result<Self, ControlError> {
        let path = path.into();
        let parent = path
            .parent()
            .ok_or_else(|| ControlError::Protocol("control socket has no parent".into()))?;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(parent)?;

        if path.exists() {
            match UnixStream::connect(&path) {
                Ok(_) => return Err(ControlError::AlreadyRunning),
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::ConnectionRefused
                            | std::io::ErrorKind::NotFound
                            | std::io::ErrorKind::ConnectionReset
                    ) =>
                {
                    fs::remove_file(&path)?;
                }
                Err(error) => return Err(ControlError::Io(error)),
            }
        }

        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        Ok(Self { listener, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<(), ControlError> {
        self.listener.set_nonblocking(nonblocking)?;
        Ok(())
    }

    pub fn accept(&self) -> Result<ControlConnection, ControlError> {
        let (stream, _) = self.listener.accept()?;
        stream.set_read_timeout(Some(IO_TIMEOUT))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        Ok(ControlConnection { stream })
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub struct ControlConnection {
    stream: UnixStream,
}

impl ControlConnection {
    pub fn read_command(&mut self) -> Result<ControlCommand, ControlError> {
        let mut line = String::new();
        let mut reader = BufReader::new(Read::take(&self.stream, MAX_LINE));
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Err(ControlError::Protocol("empty control request".into()));
        }
        if read as u64 >= MAX_LINE && !line.ends_with('\n') {
            return Err(ControlError::Protocol("control request is too long".into()));
        }
        ControlCommand::parse(&line)
    }

    pub fn reply(&mut self, reply: &ControlReply) -> Result<(), ControlError> {
        self.stream.write_all(reply.encode().as_bytes())?;
        self.stream.flush()?;
        Ok(())
    }
}

pub struct ControlClient;

impl ControlClient {
    pub fn send(
        path: impl AsRef<Path>,
        command: ControlCommand,
    ) -> Result<ControlReply, ControlError> {
        Self::send_with_timeout(path, command, IO_TIMEOUT)
    }

    pub fn send_with_timeout(
        path: impl AsRef<Path>,
        command: ControlCommand,
        timeout: Duration,
    ) -> Result<ControlReply, ControlError> {
        let mut stream = UnixStream::connect(path)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        stream.write_all(command.encode().as_bytes())?;
        stream.write_all(b"\n")?;
        stream.flush()?;

        let mut line = String::new();
        let mut reader = BufReader::new(Read::take(&stream, MAX_LINE));
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Err(ControlError::Protocol(
                "the running instance closed the control socket".into(),
            ));
        }
        ControlReply::parse(&line)
    }
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::PermissionsExt, sync::mpsc, thread};

    use super::*;

    fn temp_socket() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("control.sock");
        (dir, path)
    }

    #[test]
    fn commands_and_replies_roundtrip() {
        for command in [
            ControlCommand::OpenSettings,
            ControlCommand::Capture,
            ControlCommand::Pause,
            ControlCommand::Resume,
            ControlCommand::PickRegion,
            ControlCommand::PositionOverlay,
            ControlCommand::History,
            ControlCommand::Quit,
            ControlCommand::Status,
            ControlCommand::Profile("Elden Ring".into()),
        ] {
            assert_eq!(ControlCommand::parse(&command.encode()).unwrap(), command);
        }
        assert!(matches!(
            ControlCommand::parse("profile "),
            Err(ControlError::Protocol(_))
        ));
        assert!(matches!(
            ControlCommand::parse("profile bad\nname"),
            Err(ControlError::Protocol(_))
        ));
        assert_eq!(ControlReply::parse("ok\n").unwrap(), ControlReply::Ok);
        assert_eq!(
            ControlReply::parse("status:showing\n").unwrap(),
            ControlReply::Status("showing".into())
        );
        assert_eq!(
            ControlReply::parse("error:boom\n").unwrap(),
            ControlReply::Error("boom".into())
        );
        for capture in [
            CaptureReply::Started,
            CaptureReply::StartedWithToken,
            CaptureReply::AlreadyActive,
            CaptureReply::Error("boom now".into()),
        ] {
            let reply = ControlReply::Capture(capture);
            assert_eq!(ControlReply::parse(&reply.encode()).unwrap(), reply);
        }
        assert_eq!(ControlReply::Status("a\nb".into()).encode(), "status:a b\n");
    }

    #[test]
    fn a_capture_reply_reaches_the_client() {
        let (_dir, path) = temp_socket();
        let server = ControlServer::bind(&path).expect("bind");
        let client_path = path.clone();
        let client = thread::spawn(move || {
            ControlClient::send_with_timeout(
                &client_path,
                ControlCommand::Capture,
                CAPTURE_IO_TIMEOUT,
            )
            .unwrap()
        });

        let mut connection = server.accept().expect("accept");
        assert_eq!(
            connection.read_command().expect("command"),
            ControlCommand::Capture
        );
        connection
            .reply(&ControlReply::Capture(CaptureReply::AlreadyActive))
            .expect("reply");
        assert_eq!(
            client.join().unwrap(),
            ControlReply::Capture(CaptureReply::AlreadyActive)
        );
    }

    #[test]
    fn a_custom_client_timeout_is_applied() {
        let (_dir, path) = temp_socket();
        let server = ControlServer::bind(&path).expect("bind");
        let client_path = path.clone();
        let client = thread::spawn(move || {
            ControlClient::send_with_timeout(
                &client_path,
                ControlCommand::Capture,
                Duration::from_millis(20),
            )
        });

        let mut connection = server.accept().expect("accept");
        assert_eq!(
            connection.read_command().expect("command"),
            ControlCommand::Capture
        );
        thread::sleep(Duration::from_millis(60));
        let _ = connection.reply(&ControlReply::Capture(CaptureReply::Started));

        assert!(client.join().unwrap().is_err());
    }

    #[test]
    fn client_request_reaches_the_server() {
        let (_dir, path) = temp_socket();
        let server = ControlServer::bind(&path).expect("bind");
        let (sender, receiver) = mpsc::channel();
        let client_path = path.clone();
        let client = thread::spawn(move || {
            sender
                .send(ControlClient::send(
                    &client_path,
                    ControlCommand::OpenSettings,
                ))
                .unwrap();
        });

        let mut connection = server.accept().expect("accept");
        assert_eq!(
            connection.read_command().expect("command"),
            ControlCommand::OpenSettings
        );
        connection.reply(&ControlReply::Ok).expect("reply");
        let reply = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(reply.unwrap(), ControlReply::Ok);
        client.join().unwrap();
    }

    #[test]
    fn status_reply_is_delivered() {
        let (_dir, path) = temp_socket();
        let server = ControlServer::bind(&path).expect("bind");
        let client_path = path.clone();
        let client = thread::spawn(move || {
            ControlClient::send(&client_path, ControlCommand::Status).unwrap()
        });

        let mut connection = server.accept().expect("accept");
        assert_eq!(
            connection.read_command().expect("command"),
            ControlCommand::Status
        );
        connection
            .reply(&ControlReply::Status("paused".into()))
            .expect("reply");
        assert_eq!(
            client.join().unwrap(),
            ControlReply::Status("paused".into())
        );
    }

    #[test]
    fn a_second_instance_is_detected_and_the_socket_is_reclaimed_after_drop() {
        let (_dir, path) = temp_socket();
        let server = ControlServer::bind(&path).expect("first bind");
        assert!(matches!(
            ControlServer::bind(&path).err().expect("second bind"),
            ControlError::AlreadyRunning
        ));
        drop(server);
        let _second = ControlServer::bind(&path).expect("reclaimed");
    }

    #[test]
    fn stale_socket_files_are_replaced() {
        let (_dir, path) = temp_socket();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"stale").unwrap();
        let _server = ControlServer::bind(&path).expect("replaces stale file");
    }

    #[test]
    fn socket_and_directory_permissions_are_owner_only() {
        let (_dir, path) = temp_socket();
        let _server = ControlServer::bind(&path).expect("bind");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }

    #[test]
    fn unknown_commands_and_replies_are_rejected() {
        assert!(matches!(
            ControlCommand::parse("dance"),
            Err(ControlError::Protocol(_))
        ));
        assert!(matches!(
            ControlReply::parse("wat\n"),
            Err(ControlError::Protocol(_))
        ));
    }
}
