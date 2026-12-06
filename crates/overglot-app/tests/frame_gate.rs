use overglot_app::pipeline::gate::{FrameGate, signature};
use overglot_core::Frame;

fn frame(width: u32, height: u32, fill: [u8; 4]) -> Frame {
    let mut bytes = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..width * height {
        bytes.extend_from_slice(&fill);
    }
    Frame::new(1, 1, width, height, bytes).unwrap()
}

fn set_pixel(frame: &mut [u8], width: u32, x: u32, y: u32, rgba: [u8; 4]) {
    let index = ((y * width + x) * 4) as usize;
    frame[index..index + 4].copy_from_slice(&rgba);
}

#[test]
fn identical_frames_are_not_changed() {
    let mut gate = FrameGate::new(0.002);
    let a = frame(100, 100, [0, 0, 0, 255]);
    assert!(gate.changed(&a));
    assert!(!gate.changed(&a));
    assert!(!gate.changed(&a));
}

#[test]
fn sub_threshold_noise_is_ignored() {
    let mut gate = FrameGate::new(0.002);
    let a = frame(100, 100, [0, 0, 0, 255]);
    assert!(gate.changed(&a));

    let mut bytes = a.rgba().to_vec();
    set_pixel(&mut bytes, 100, 10, 10, [255, 255, 255, 255]);
    let b = Frame::new(1, 2, 100, 100, bytes).unwrap();
    assert!(!gate.changed(&b));
}

#[test]
fn glyph_changes_are_detected() {
    let mut gate = FrameGate::new(0.002);
    let a = frame(100, 100, [0, 0, 0, 255]);
    assert!(gate.changed(&a));

    let mut bytes = a.rgba().to_vec();
    for y in 40..50 {
        for x in 20..60 {
            set_pixel(&mut bytes, 100, x, y, [255, 255, 255, 255]);
        }
    }
    let b = Frame::new(1, 2, 100, 100, bytes).unwrap();
    assert!(gate.changed(&b));
}

#[test]
fn dimension_changes_are_changes() {
    let mut gate = FrameGate::new(0.002);
    let a = frame(100, 100, [0, 0, 0, 255]);
    assert!(gate.changed(&a));
    let b = frame(101, 100, [0, 0, 0, 255]);
    assert!(gate.changed(&b));
}

#[test]
fn reset_forces_the_next_frame_through() {
    let mut gate = FrameGate::new(0.002);
    let a = frame(100, 100, [0, 0, 0, 255]);
    assert!(gate.changed(&a));
    assert!(!gate.changed(&a));
    gate.reset();
    assert!(gate.changed(&a));
}

#[test]
fn signature_is_stable_for_the_same_frame() {
    let a = frame(100, 100, [10, 20, 30, 255]);
    assert_eq!(signature(&a), signature(&a));
    let b = frame(100, 100, [200, 200, 200, 255]);
    assert_ne!(signature(&a), signature(&b));
}

#[test]
fn observe_reports_graded_change_scores() {
    let mut gate = FrameGate::new(0.002);
    let a = frame(100, 100, [0, 0, 0, 255]);
    let first = gate.observe(&a);
    assert!(first.changed);
    assert_eq!(first.score, 1.0);

    // A single sampled pixel of noise stays below the idle enter threshold.
    let mut bytes = a.rgba().to_vec();
    set_pixel(&mut bytes, 100, 10, 10, [255, 255, 255, 255]);
    let b = Frame::new(1, 2, 100, 100, bytes).unwrap();
    let quiet = gate.observe(&b);
    assert!(!quiet.changed);
    assert!(quiet.score > 0.0 && quiet.score < 0.02);

    // A glyph-sized block of changes is a real change with a graded score.
    let mut bytes = a.rgba().to_vec();
    for y in 40..50 {
        for x in 20..60 {
            set_pixel(&mut bytes, 100, x, y, [255, 255, 255, 255]);
        }
    }
    let c = Frame::new(1, 2, 100, 100, bytes).unwrap();
    let busy = gate.observe(&c);
    assert!(busy.changed);
    assert!(busy.score > 0.005);
}

#[test]
fn dimension_change_scores_a_full_change() {
    let mut gate = FrameGate::new(0.002);
    let a = frame(100, 100, [0, 0, 0, 255]);
    gate.observe(&a);
    let b = frame(101, 100, [0, 0, 0, 255]);
    let observation = gate.observe(&b);
    assert!(observation.changed);
    assert_eq!(observation.score, 1.0);
}

#[test]
fn identical_frames_score_zero() {
    let mut gate = FrameGate::new(0.002);
    let a = frame(100, 100, [0, 0, 0, 255]);
    gate.observe(&a);
    let quiet = gate.observe(&a);
    assert!(!quiet.changed);
    assert_eq!(quiet.score, 0.0);
}

#[test]
fn background_motion_outside_the_focus_band_is_ignored() {
    let mut gate = FrameGate::new(0.005);
    let a = frame(100, 100, [0, 0, 0, 255]);
    assert!(gate.observe_in_band(&a, Some((40, 60))).changed);

    let mut bytes = a.rgba().to_vec();
    for y in 10..20 {
        for x in 10..90 {
            set_pixel(&mut bytes, 100, x, y, [255, 255, 255, 255]);
        }
    }
    let outside = Frame::new(1, 2, 100, 100, bytes).unwrap();
    let observation = gate.observe_in_band(&outside, Some((40, 60)));
    assert!(!observation.changed);
    assert_eq!(observation.score, 0.0);
    assert!(observation.whole_score > 0.0);
    assert_eq!(observation.changed_rows, vec![(10, 20)]);
}

#[test]
fn a_new_line_inside_the_focus_band_is_detected() {
    let mut gate = FrameGate::new(0.005);
    let a = frame(100, 100, [0, 0, 0, 255]);
    gate.observe_in_band(&a, Some((40, 60)));

    let mut bytes = a.rgba().to_vec();
    for y in 44..52 {
        for x in 10..90 {
            set_pixel(&mut bytes, 100, x, y, [255, 255, 255, 255]);
        }
    }
    let inside = Frame::new(1, 2, 100, 100, bytes).unwrap();
    assert!(gate.observe_in_band(&inside, Some((40, 60))).changed);
}
