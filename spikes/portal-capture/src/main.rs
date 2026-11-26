use std::{
    fs,
    os::fd::AsRawFd,
    os::unix::process::CommandExt,
    process::Command,
};

use ashpd::desktop::{
    screencast::{
        CursorMode, OpenPipeWireRemoteOptions, Screencast, SelectSourcesOptions, SourceType,
        StartCastOptions,
    },
    CreateSessionOptions, PersistMode,
};

const RESTORE_TOKEN_PATH: &str = "/tmp/overglot-restore-token.txt";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let restore_token = fs::read_to_string(RESTORE_TOKEN_PATH)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    println!("restore token present: {}", restore_token.is_some());

    let proxy = Screencast::new().await?;
    println!("screencast portal version: {}", proxy.version());
    println!(
        "available source types: {:?}",
        proxy.available_source_types().await?
    );

    let session = proxy
        .create_session(CreateSessionOptions::default())
        .await?;
    println!("session created");

    let mut options = SelectSourcesOptions::default()
        .set_sources(SourceType::MONITOR)
        .set_multiple(false)
        .set_cursor_mode(CursorMode::HIDDEN)
        .set_persist_mode(PersistMode::Application);
    if let Some(token) = restore_token.as_deref() {
        options = options.set_restore_token(token);
    }
    proxy
        .select_sources(&session, options)
        .await?
        .response()?;
    println!("sources selected; waiting for Start response (portal dialog may be open)");

    let streams = proxy
        .start(&session, None, StartCastOptions::default())
        .await?
        .response()?;

    if let Some(token) = streams.restore_token() {
        fs::write(RESTORE_TOKEN_PATH, token)?;
        println!("restore token: {token}");
    } else {
        println!("restore token: none");
    }

    let stream = streams
        .streams()
        .first()
        .ok_or("no stream returned by the portal")?;
    let node_id = stream.pipe_wire_node_id();
    let serial = stream.pipewire_serial();
    let serial_value = serial.unwrap_or(0);
    let size = stream.size().ok_or("stream size missing")?;
    let position = stream.position();
    let source_type = stream.source_type();
    let mapping_id = stream.mapping_id();
    println!(
        "stream node_id={node_id} serial={serial:?} size={size:?} position={position:?} source={source_type:?} mapping={mapping_id:?}"
    );

    if std::env::var_os("PROBE_ONLY").is_some() {
        println!("PROBE_ONLY: stream negotiated, skipping frame capture");
        return Ok(());
    }

    let fd = proxy
        .open_pipe_wire_remote(&session, OpenPipeWireRemoteOptions::default())
        .await?;
    println!("pipewire remote fd opened: {}", fd.as_raw_fd());

    // Crop the design's default subtitle region (15%, 78%, 70% x 16%).
    let (w, h) = (size.0.max(1), size.1.max(1));
    let x = (0.15 * w as f64).round() as i32;
    let y = (0.78 * h as f64).round() as i32;
    let cw = (0.70 * w as f64).round() as i32;
    let ch = (0.16 * h as f64).round() as i32;
    let right = w - x - cw;
    let bottom = h - y - ch;
    println!(
        "crop region x={x} y={y} w={cw} h={ch} (full {w}x{h}, right={right} bottom={bottom})"
    );

    let _ = fs::remove_file("/tmp/portal-full-00.png");
    let _ = fs::remove_file("/tmp/portal-crop-00.png");

    // dup the portal fd to 3 in the child; dup2 clears CLOEXEC.
    let raw_fd = fd.as_raw_fd();
    let target = std::env::var("TARGET").unwrap_or_else(|_| "serial".to_owned());
    let target_prop = if target == "path" {
        format!("path={node_id}")
    } else {
        format!("target-object={serial_value}")
    };
    let pipeline = format!(
        "pipewiresrc fd=3 {target_prop} ! videorate ! video/x-raw,framerate=1/1 ! videoconvert ! video/x-raw,format=RGB ! tee name=t t. ! queue ! pngenc ! multifilesink location=/tmp/portal-full-%02d.png t. ! queue ! videocrop left={x} top={y} right={right} bottom={bottom} ! pngenc ! multifilesink location=/tmp/portal-crop-%02d.png"
    );
    println!("pipeline: {pipeline}");
    let mut cmd = Command::new("timeout");
    cmd.arg("10")
        .arg("gst-launch-1.0")
        .arg("-q")
        .args(pipeline.split_whitespace())
        .env("GST_DEBUG", "2");
    unsafe {
        cmd.pre_exec(move || {
            if libc::dup2(raw_fd, 3) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    println!("starting gst-launch...");
    let output = cmd.output()?;
    println!("gst-launch status: {}", output.status);
    println!(
        "gst-launch stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    for path in ["/tmp/portal-full-00.png", "/tmp/portal-crop-00.png"] {
        match fs::metadata(path) {
            Ok(meta) => println!("{path}: {} bytes", meta.len()),
            Err(err) => println!("{path}: MISSING ({err})"),
        }
    }

    Ok(())
}
