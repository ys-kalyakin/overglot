use std::{
    process::Command,
    thread,
    time::{Duration, Instant},
};

use overglot_capture::{
    gst::{FrameProcess, RawFrameProcess},
    latest::LatestFrame,
};

fn gst_available() -> bool {
    Command::new("gst-launch-1.0")
        .arg("--version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn frame_command(extra: &[&str]) -> Command {
    let mut command = Command::new("gst-launch-1.0");
    command.arg("-q").args(extra).args([
        "!",
        "video/x-raw,format=RGBA,width=64,height=32,framerate=30/1",
        "!",
        "fdsink",
        "fd=1",
        "sync=false",
    ]);
    command
}

fn check_frame(frame: &overglot_core::Frame, generation: u64) {
    assert_eq!(frame.generation(), generation);
    assert_eq!((frame.width(), frame.height()), (64, 32));
    assert_eq!(frame.rgba().len(), 64 * 32 * 4);
    let (pixels, _) = frame.rgba().as_chunks::<4>();
    assert!(
        pixels.iter().any(|pixel| pixel[..3] != [0, 0, 0]),
        "videotestsrc produced an all-black frame"
    );
}

#[test]
fn videotestsrc_frames_reach_the_latest_slot_and_end_cleanly() {
    if !gst_available() {
        eprintln!("gst-launch-1.0 is not installed; skipping the GStreamer test");
        return;
    }

    let latest = LatestFrame::new();
    let command = frame_command(&["videotestsrc", "num-buffers=4"]);
    let _process =
        RawFrameProcess::spawn(command, 64, 32, 11, latest.clone()).expect("spawn gst-launch");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut last_seq = 0;
    let mut frames = 0;
    while Instant::now() < deadline && !latest.is_ended() {
        if let Some(frame) = latest.take() {
            check_frame(&frame, 11);
            assert!(frame.seq() > last_seq, "sequence must increase");
            last_seq = frame.seq();
            frames += 1;
        }
        thread::sleep(Duration::from_millis(5));
    }
    while let Some(frame) = latest.take() {
        check_frame(&frame, 11);
        assert!(frame.seq() > last_seq);
        last_seq = frame.seq();
        frames += 1;
    }

    assert!(frames > 0, "no raw frames were delivered");
    assert!(latest.is_ended(), "the stream did not report its end");
    assert_eq!(
        latest.ended_reason().as_deref(),
        Some("capture stream ended")
    );
}

#[test]
fn stopping_the_process_ends_the_reader() {
    if !gst_available() {
        eprintln!("gst-launch-1.0 is not installed; skipping the GStreamer test");
        return;
    }

    let latest = LatestFrame::new();
    let command = frame_command(&["videotestsrc", "is-live=true"]);
    let mut process =
        RawFrameProcess::spawn(command, 64, 32, 12, latest.clone()).expect("spawn gst-launch");

    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && latest.take().is_none() {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!latest.is_ended(), "the process ended too early");

    process.stop();
    assert!(latest.is_ended());
    assert!(latest.take().is_none());
}
