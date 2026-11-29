use std::{
    fs, thread,
    time::{Duration, Instant},
};

use overglot_capture::{crop::crop_region, portal::PortalBackend};
use overglot_core::{CaptureBackend, CaptureRequest, Frame, Region};

fn write_ppm(path: &str, frame: &Frame) -> std::io::Result<()> {
    let mut bytes = format!("P6\n{} {}\n255\n", frame.width(), frame.height()).into_bytes();
    bytes.reserve(frame.rgba().len() / 4 * 3);
    let (pixels, _) = frame.rgba().as_chunks::<4>();
    for pixel in pixels {
        bytes.extend_from_slice(&pixel[..3]);
    }
    fs::write(path, bytes)
}

/// Real portal verification. Run explicitly with:
///
/// ```text
/// OVERGLOT_RESTORE_TOKEN=<token> cargo test -p overglot-capture --test portal_live -- --ignored --nocapture
/// ```
///
/// Without a token this shows the KDE capture dialog once. The test writes a
/// full-monitor PPM and a crop of the default region to /tmp.
#[test]
#[ignore = "shows the desktop capture dialog unless a valid restore token is supplied"]
fn live_portal_capture_writes_full_and_cropped_frames() {
    let token = std::env::var("OVERGLOT_RESTORE_TOKEN")
        .ok()
        .filter(|token| !token.trim().is_empty());
    let mut request = CaptureRequest::new(4, Region::default()).expect("request");
    if let Some(token) = &token {
        request = request.with_restore_token(token.clone());
    }

    let mut backend = PortalBackend::new();
    let mut source = backend.start(request).expect("portal capture started");
    println!(
        "stream: {}x{} mapping={:?} end_reason={:?}",
        source.info().stream_width(),
        source.info().stream_height(),
        source.info().mapping(),
        source.ended_reason()
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut frames = 0u64;
    let mut last: Option<Frame> = None;
    while Instant::now() < deadline && !source.is_ended() {
        if let Some(frame) = source.latest() {
            frames += 1;
            last = Some(frame);
        }
        thread::sleep(Duration::from_millis(100));
    }
    let last = last.expect("at least one frame arrived");
    write_ppm("/tmp/overglot-live-full.ppm", &last).expect("write full frame");
    let cropped = crop_region(&last, Region::default()).expect("crop region");
    write_ppm("/tmp/overglot-live-crop.ppm", &cropped).expect("write cropped frame");
    println!(
        "frames={frames} full={}x{} crop={}x{} reason={:?}",
        last.width(),
        last.height(),
        cropped.width(),
        cropped.height(),
        source.ended_reason()
    );

    let restore_token = source.info().restore_token().cloned();
    backend.stop();
    assert!(source.is_ended());
    assert!(frames >= 10, "only {frames} frames arrived in 10 seconds");

    // Regression: a second portal session in the same process must not reuse
    // the stale process-global D-Bus connection from the first session.
    let mut second_request = CaptureRequest::new(4, Region::default()).expect("request");
    if let Some(token) = restore_token {
        second_request = second_request.with_restore_token(token.expose().to_owned());
    }
    let mut second = backend
        .start(second_request)
        .expect("second portal capture started");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut second_frames = 0u64;
    while Instant::now() < deadline && !second.is_ended() {
        if second.latest().is_some() {
            second_frames += 1;
        }
        thread::sleep(Duration::from_millis(100));
    }
    backend.stop();
    assert!(
        second_frames >= 5,
        "only {second_frames} frames arrived in the second session"
    );
}
