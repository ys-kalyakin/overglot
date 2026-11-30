//! CLI and launch-wrapper integration tests. They run the real binary against
//! a temporary config and a fake control server.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

use overglot_core::Region;
use overglot_settings::{
    CaptureReply, ControlCommand, ControlReply, ControlServer, SettingsController,
};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_overglot")
}

struct Env {
    _dir: tempfile::TempDir,
    config_home: PathBuf,
    runtime_dir: PathBuf,
    config_path: PathBuf,
    socket: PathBuf,
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let config_home = dir.path().join("config");
    let runtime_dir = dir.path().join("runtime");
    fs::create_dir_all(&config_home).unwrap();
    fs::create_dir_all(&runtime_dir).unwrap();
    let config_path = config_home.join("overglot").join("config.toml");
    let socket = runtime_dir.join("overglot").join("control.sock");
    Env {
        _dir: dir,
        config_home,
        runtime_dir,
        config_path,
        socket,
    }
}

fn controller(env: &Env) -> SettingsController {
    let mut controller = SettingsController::load(&env.config_path);
    controller
        .set_region(Region::new(0.2, 0.7, 0.6, 0.2).unwrap())
        .unwrap();
    controller.confirm_languages().unwrap();
    controller.create_profile("Elden Ring").unwrap();
    controller
}

fn command(env: &Env, args: &[&str]) -> Command {
    let mut command = Command::new(binary());
    command
        .env("XDG_CONFIG_HOME", &env.config_home)
        .env("XDG_RUNTIME_DIR", &env.runtime_dir)
        .args(args);
    command
}

fn serve(socket: &Path, count: usize) -> Receiver<ControlCommand> {
    serve_replies(socket, vec![ControlReply::Ok; count])
}

fn serve_replies(socket: &Path, replies: Vec<ControlReply>) -> Receiver<ControlCommand> {
    let server = ControlServer::bind(socket).expect("bind control server");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for reply in replies {
            let mut connection = server.accept().expect("accept");
            let command = connection.read_command().expect("command");
            if tx.send(command).is_err() {
                return;
            }
            connection.reply(&reply).expect("reply");
        }
    });
    rx
}

#[test]
fn capture_prints_the_runtime_outcome() {
    let env = env();
    let commands = serve_replies(
        &env.socket,
        vec![ControlReply::Capture(CaptureReply::AlreadyActive)],
    );

    let output = command(&env, &["capture"]).output().unwrap();

    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        commands.recv_timeout(Duration::from_secs(5)).unwrap(),
        ControlCommand::Capture
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("already active"), "{stdout}");
}

#[test]
fn capture_reports_a_runtime_error_reply() {
    let env = env();
    let _commands = serve_replies(
        &env.socket,
        vec![ControlReply::Capture(CaptureReply::Error(
            "no permission".into(),
        ))],
    );

    let output = command(&env, &["capture"]).output().unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no permission"), "{stderr}");
}

#[test]
fn profiles_lists_the_active_profile_and_slug() {
    let env = env();
    let _controller = controller(&env);
    let output = command(&env, &["profiles"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("* Elden Ring (elden-ring)"), "{stdout}");
    assert!(stdout.contains("Default (default)"), "{stdout}");
}

#[test]
fn profile_without_a_running_instance_fails_clearly() {
    let env = env();
    let _controller = controller(&env);
    let output = command(&env, &["profile", "Elden Ring"]).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not running"), "{stderr}");
}

#[test]
fn profile_sends_the_name_to_the_running_instance() {
    let env = env();
    let _controller = controller(&env);
    let commands = serve(&env.socket, 1);
    let output = command(&env, &["profile", "Elden Ring"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        commands.recv_timeout(Duration::from_secs(5)).unwrap(),
        ControlCommand::Profile("Elden Ring".into())
    );
}

#[test]
fn launch_selects_the_profile_and_execs_the_command_with_its_arguments() {
    let env = env();
    let _controller = controller(&env);
    let commands = serve_replies(
        &env.socket,
        vec![
            ControlReply::Ok,
            ControlReply::Ok,
            ControlReply::Capture(CaptureReply::Started),
        ],
    );
    let script = env._dir.path().join("game.sh");
    fs::write(
        &script,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$OVERGLOT_TEST_MARKER\"\n",
    )
    .unwrap();
    let mut perms = fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).unwrap();
    let marker = env._dir.path().join("marker.txt");

    let output = command(
        &env,
        &[
            "launch",
            "--profile",
            "Elden Ring",
            "--",
            script.to_str().unwrap(),
            "first",
            "two words",
        ],
    )
    .env("OVERGLOT_TEST_MARKER", &marker)
    .output()
    .unwrap();
    assert!(output.status.success(), "{output:?}");

    let seen = vec![
        commands.recv_timeout(Duration::from_secs(5)).unwrap(),
        commands.recv_timeout(Duration::from_secs(5)).unwrap(),
        commands.recv_timeout(Duration::from_secs(5)).unwrap(),
    ];
    assert_eq!(
        seen,
        vec![
            ControlCommand::Profile("elden-ring".into()),
            ControlCommand::Resume,
            ControlCommand::Capture,
        ]
    );
    assert_eq!(fs::read_to_string(marker).unwrap(), "first\ntwo words\n");
}

#[test]
fn launch_does_not_exec_when_capture_is_not_confirmed() {
    let env = env();
    let _controller = controller(&env);
    let _commands = serve_replies(
        &env.socket,
        vec![
            ControlReply::Ok,
            ControlReply::Ok,
            ControlReply::Capture(CaptureReply::Error("portal refused".into())),
        ],
    );
    let script = env._dir.path().join("game.sh");
    fs::write(&script, "#!/bin/sh\ntouch \"$OVERGLOT_TEST_MARKER\"\n").unwrap();
    let mut perms = fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).unwrap();
    let marker = env._dir.path().join("marker.txt");

    let output = command(
        &env,
        &[
            "launch",
            "--profile",
            "Elden Ring",
            "--",
            script.to_str().unwrap(),
        ],
    )
    .env("OVERGLOT_TEST_MARKER", &marker)
    .output()
    .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("portal refused"), "{stderr}");
    assert!(!marker.exists(), "the game must not start");
}

#[test]
fn launch_refuses_an_unknown_profile_before_running_the_command() {
    let env = env();
    let _controller = controller(&env);
    let script = env._dir.path().join("game.sh");
    fs::write(&script, "#!/bin/sh\ntouch \"$OVERGLOT_TEST_MARKER\"\n").unwrap();
    let mut perms = fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).unwrap();
    let marker = env._dir.path().join("marker.txt");

    let output = command(
        &env,
        &[
            "launch",
            "--profile",
            "Missing",
            "--",
            script.to_str().unwrap(),
        ],
    )
    .env("OVERGLOT_TEST_MARKER", &marker)
    .output()
    .unwrap();
    assert!(!output.status.success());
    assert!(!marker.exists(), "the game must not start");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown profile"), "{stderr}");
    assert!(stderr.contains("Available profiles"), "{stderr}");
    assert!(stderr.contains("Elden Ring (elden-ring)"), "{stderr}");
}
