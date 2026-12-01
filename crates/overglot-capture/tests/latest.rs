use overglot_capture::latest::LatestFrame;
use overglot_core::{Frame, Wake};

fn frame(seq: u64, value: u8) -> Frame {
    let bytes = vec![value; 4 * 4 * 4];
    Frame::new(1, seq, 4, 4, bytes).unwrap()
}

#[test]
fn latest_frame_keeps_only_the_newest_value() {
    let latest = LatestFrame::new();
    latest.publish(frame(1, 10));
    latest.publish(frame(2, 20));
    latest.publish(frame(3, 30));

    let taken = latest.take().expect("a frame");
    assert_eq!(taken.seq(), 3);
    assert_eq!(taken.rgba()[0], 30);
    assert!(latest.take().is_none());
    assert!(!latest.is_ended());
}

#[test]
fn ended_flag_is_sticky_and_independent_of_pending_frames() {
    let latest = LatestFrame::new();
    latest.publish(frame(1, 1));
    latest.mark_ended();
    assert!(latest.is_ended());
    assert!(latest.take().is_some());
    assert!(latest.is_ended());
}

#[test]
fn synthetic_load_retains_at_most_one_frame() {
    let latest = LatestFrame::new();
    for seq in 1..=20_000 {
        latest.publish(frame(seq, (seq % 251) as u8));
        if seq % 7 == 0 {
            let taken = latest.take().expect("a frame");
            assert_eq!(taken.seq(), seq);
        }
    }
    let final_frame = latest.take().expect("the newest frame");
    assert_eq!(final_frame.seq(), 20_000);
    assert!(latest.take().is_none(), "no backlog may accumulate");
}

#[test]
fn publish_after_end_is_still_delivered_once() {
    let latest = LatestFrame::new();
    latest.mark_ended();
    latest.publish(frame(9, 42));
    let taken = latest.take().expect("a frame");
    assert_eq!(taken.seq(), 9);
    assert!(latest.is_ended());
}

#[test]
fn publishes_coalesce_one_wake_and_stream_end_wakes_again() {
    let (wake, wake_rx) = Wake::channel();
    let latest = LatestFrame::with_wake(wake);
    latest.publish(frame(1, 1));
    latest.publish(frame(2, 2));
    latest.publish(frame(3, 3));

    assert!(wake_rx.try_recv().is_ok(), "the first publish must wake");
    assert!(
        wake_rx.try_recv().is_err(),
        "later publishes must coalesce into one pending wake"
    );

    latest.mark_ended_with("capture stopped");
    assert!(wake_rx.try_recv().is_ok(), "stream end must wake");
    assert!(latest.is_ended());
    assert_eq!(latest.ended_reason().as_deref(), Some("capture stopped"));
}

#[test]
fn cloned_handles_share_the_slot() {
    let producer = LatestFrame::new();
    let consumer = producer.clone();
    producer.publish(frame(4, 7));
    assert_eq!(consumer.take().expect("a frame").seq(), 4);
    producer.mark_ended();
    assert!(consumer.is_ended());
}
