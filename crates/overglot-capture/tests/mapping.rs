use overglot_capture::mapping::{CalibrationError, calibrate, validate_configured_output};
use overglot_core::{CaptureError, CaptureInfo, OutputInfo, PixelRect, Region};

fn output(name: &str, width: u32, height: u32, scale: f64) -> OutputInfo {
    OutputInfo::new(name, width, height, scale).expect("valid output")
}

fn info(width: u32, height: u32, mapping: Option<&str>) -> CaptureInfo {
    CaptureInfo::new(width, height, mapping.map(str::to_owned), None)
}

fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
    PixelRect::new(x, y, width, height).expect("valid rect")
}

#[test]
fn maps_at_100_percent_scale() {
    let outputs = [output("HDMI-A-1", 2560, 1440, 1.0)];
    let mapping = calibrate(
        &info(2560, 1440, Some("HDMI-A-1")),
        &outputs,
        None,
        Some("HDMI-A-1"),
    )
    .expect("calibrated");

    assert_eq!(mapping.output().name(), "HDMI-A-1");
    assert_eq!(
        (mapping.stream_width(), mapping.stream_height()),
        (2560, 1440)
    );

    let stream = mapping.stream_rect(Region::default()).unwrap();
    assert_eq!(stream, rect(384, 1123, 1792, 230));
    let logical = mapping.logical_rect(Region::default()).unwrap();
    assert_eq!(logical, stream);
    assert_eq!(mapping.map_stream_rect(stream).unwrap(), logical);
}

#[test]
fn maps_at_150_percent_scale() {
    let outputs = [output("HDMI-A-1", 1707, 960, 1.5)];
    let mapping = calibrate(&info(2560, 1440, None), &outputs, None, None).expect("calibrated");

    let stream = mapping.stream_rect(Region::default()).unwrap();
    assert_eq!(stream, rect(384, 1123, 1792, 230));

    let logical = mapping.logical_rect(Region::default()).unwrap();
    assert_eq!(logical, rect(256, 749, 1195, 154));

    // Scaling the stream rectangle gives the same place within one pixel of
    // the direct fractional mapping; the small difference comes from rounding
    // the logical output size at a fractional scale.
    let scaled = mapping.map_stream_rect(stream).unwrap();
    assert!((i64::from(scaled.x()) - i64::from(logical.x())).abs() <= 1);
    assert!((i64::from(scaled.y()) - i64::from(logical.y())).abs() <= 1);
    assert!((i64::from(scaled.width()) - i64::from(logical.width())).abs() <= 1);
    assert!((i64::from(scaled.height()) - i64::from(logical.height())).abs() <= 1);
}

#[test]
fn maps_at_200_percent_scale() {
    let outputs = [output("HDMI-A-1", 1280, 720, 2.0)];
    let mapping = calibrate(&info(2560, 1440, None), &outputs, None, None).expect("calibrated");

    let stream = mapping.stream_rect(Region::default()).unwrap();
    assert_eq!(stream, rect(384, 1123, 1792, 230));
    let logical = mapping.logical_rect(Region::default()).unwrap();
    assert_eq!(logical, rect(192, 562, 896, 115));
    assert_eq!(mapping.map_stream_rect(stream).unwrap(), logical);
}

#[test]
fn unmatched_stream_size_is_a_calibration_error() {
    let outputs = [output("HDMI-A-1", 1920, 1080, 1.0)];
    let error = calibrate(&info(2560, 1440, None), &outputs, None, None).unwrap_err();
    assert_eq!(
        error,
        CalibrationError::UnmatchedOutput {
            width: 2560,
            height: 1440
        }
    );
    assert_eq!(
        error.to_string(),
        "no output matches the 2560x1440 capture stream"
    );
}

#[test]
fn portal_mapping_id_wins_over_ambiguous_sizes() {
    let outputs = [
        output("HDMI-A-1", 2560, 1440, 1.0),
        output("DP-1", 2560, 1440, 1.0),
    ];
    let mapping = calibrate(
        &info(2560, 1440, Some("DP-1")),
        &outputs,
        Some("HDMI-A-1"),
        Some("HDMI-A-1"),
    )
    .expect("calibrated");
    assert_eq!(mapping.output().name(), "DP-1");
}

#[test]
fn preferred_then_primary_resolve_ambiguous_sizes() {
    let outputs = [
        output("HDMI-A-1", 2560, 1440, 1.0),
        output("DP-1", 2560, 1440, 1.0),
    ];
    let preferred =
        calibrate(&info(2560, 1440, None), &outputs, Some("DP-1"), None).expect("calibrated");
    assert_eq!(preferred.output().name(), "DP-1");

    let primary = calibrate(
        &info(2560, 1440, None),
        &outputs,
        Some("HDMI-A-2"),
        Some("HDMI-A-1"),
    )
    .expect("calibrated");
    assert_eq!(primary.output().name(), "HDMI-A-1");

    let error = calibrate(&info(2560, 1440, None), &outputs, None, None).unwrap_err();
    assert!(matches!(
        error,
        CalibrationError::AmbiguousOutput { ref outputs, .. } if outputs.contains("HDMI-A-1") && outputs.contains("DP-1")
    ));
}

#[test]
fn output_reported_by_the_portal_is_trusted_even_if_its_size_differs() {
    // A mode change can leave the Start response reporting the old size; the
    // mapping id still names the captured output and fractions stay valid.
    let outputs = [output("HDMI-A-1", 2560, 1440, 1.0)];
    let mapping = calibrate(&info(1920, 1080, Some("HDMI-A-1")), &outputs, None, None)
        .expect("calibrated by mapping id");
    assert_eq!(mapping.output().name(), "HDMI-A-1");
}

#[test]
fn the_same_region_maps_proportionally_after_a_resolution_change() {
    let region = Region::new(0.1, 0.2, 0.5, 0.4).unwrap();
    let first = calibrate(
        &info(2560, 1440, None),
        &[output("A", 2560, 1440, 1.0)],
        None,
        None,
    )
    .unwrap();
    let second = calibrate(
        &info(1920, 1080, None),
        &[output("A", 1920, 1080, 1.0)],
        None,
        None,
    )
    .unwrap();

    let a = first.stream_rect(region.clone()).unwrap();
    let b = second.stream_rect(region).unwrap();
    assert_eq!(a, rect(256, 288, 1280, 576));
    assert_eq!(b, rect(192, 216, 960, 432));
    assert_eq!(
        f64::from(a.x()) / 2560.0,
        f64::from(b.x()) / 1920.0,
        "the stored region is relative to the monitor"
    );
}

#[test]
fn rect_outside_the_stream_is_rejected() {
    let outputs = [output("HDMI-A-1", 2560, 1440, 1.0)];
    let mapping = calibrate(&info(2560, 1440, None), &outputs, None, None).unwrap();
    let error = mapping
        .map_stream_rect(rect(2500, 1400, 100, 100))
        .unwrap_err();
    assert!(matches!(error, CalibrationError::RectOutsideStream { .. }));
}

#[test]
fn invalid_stream_dimensions_are_rejected() {
    let outputs = [output("HDMI-A-1", 2560, 1440, 1.0)];
    let error = calibrate(&info(0, 1440, None), &outputs, None, None).unwrap_err();
    assert_eq!(error, CalibrationError::InvalidStream);
}

#[test]
fn configured_monitor_must_match_the_portal_mapping() {
    let outputs = [
        output("HDMI-A-1", 2560, 1440, 1.0),
        output("DP-1", 2560, 1440, 1.0),
    ];

    assert_eq!(
        validate_configured_output(
            &info(2560, 1440, Some("HDMI-A-1")),
            &outputs,
            Some("HDMI-A-1")
        ),
        Ok(())
    );
    assert_eq!(
        validate_configured_output(&info(2560, 1440, None), &outputs, Some("HDMI-A-1")),
        Ok(())
    );
    assert_eq!(
        validate_configured_output(&info(2560, 1440, Some("HDMI-A-1")), &outputs, None),
        Ok(())
    );
    assert_eq!(
        validate_configured_output(&info(2560, 1440, Some("HDMI-A-1")), &outputs, Some("DP-1")),
        Err(CaptureError::WrongOutput {
            captured: "HDMI-A-1".into(),
            expected: "DP-1".into(),
        })
    );
    assert_eq!(
        validate_configured_output(&info(2560, 1440, Some("UNKNOWN-1")), &outputs, Some("DP-1")),
        Ok(()),
        "an unknown portal mapping falls back to size calibration"
    );
}
