use std::{
    io::{self, Read},
    os::fd::{AsRawFd, OwnedFd},
    process::{Child, Command, Stdio},
    thread::{self, JoinHandle},
};

use overglot_core::Frame;
use rustix::io::{FdFlags, fcntl_setfd};

use crate::latest::LatestFrame;

/// A running frame-producing child process. Implementations own a child and
/// its reader thread; `stop` must terminate both without leaking.
pub trait FrameProcess: Send {
    fn stop(&mut self);
}

/// A child that writes raw RGBA frames to stdout, one after another.
pub struct RawFrameProcess {
    child: Child,
    reader: Option<JoinHandle<()>>,
}

impl RawFrameProcess {
    /// Spawns `command` with a piped stdout and starts reading fixed-size RGBA
    /// frames from it. The caller must keep the PipeWire fd alive until this
    /// function returns; the child inherits it.
    pub fn spawn(
        mut command: Command,
        width: u32,
        height: u32,
        generation: u64,
        latest: LatestFrame,
    ) -> io::Result<Self> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = command.spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("child stdout was not piped"))?;
        let reader = thread::Builder::new()
            .name("overglot-frames".to_owned())
            .spawn(move || read_frames(stdout, width, height, generation, latest))
            .inspect_err(|_| {
                let _ = child.kill();
                let _ = child.wait();
            })?;
        Ok(Self {
            child,
            reader: Some(reader),
        })
    }
}

impl FrameProcess for RawFrameProcess {
    fn stop(&mut self) {
        // Killing the child closes stdout, which ends the reader loop.
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

impl Drop for RawFrameProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Clears `FD_CLOEXEC` so the child can inherit the portal's PipeWire fd under
/// the returned number. The fd must stay open until the child has been spawned.
pub fn inherit_fd(fd: &OwnedFd) -> io::Result<i32> {
    fcntl_setfd(fd, FdFlags::empty())?;
    Ok(fd.as_raw_fd())
}

fn read_frames(
    mut reader: impl Read,
    width: u32,
    height: u32,
    generation: u64,
    latest: LatestFrame,
) {
    let frame_len = match (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
    {
        Some(len) if len > 0 => len,
        _ => {
            latest.mark_ended_with("capture frame dimensions overflow");
            return;
        }
    };

    let mut seq = 0u64;
    loop {
        let mut rgba = vec![0u8; frame_len];
        match read_full(&mut reader, &mut rgba) {
            Ok(true) => {
                seq += 1;
                match Frame::new(generation, seq, width, height, rgba) {
                    Ok(frame) => latest.publish(frame),
                    Err(error) => {
                        latest
                            .mark_ended_with(format!("capture produced an invalid frame: {error}"));
                        return;
                    }
                }
            }
            Ok(false) => {
                latest.mark_ended_with("capture stream ended");
                return;
            }
            Err(error) => {
                latest.mark_ended_with(format!("capture stream failed: {error}"));
                return;
            }
        }
    }
}

/// Fills `buffer`. Returns `false` on a clean end of stream at a frame
/// boundary and an `UnexpectedEof` error when the stream stops mid-frame.
fn read_full(reader: &mut impl Read, buffer: &mut [u8]) -> io::Result<bool> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) if filled == 0 => return Ok(false),
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "stream ended in the middle of a frame",
                ));
            }
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn latest() -> LatestFrame {
        LatestFrame::new()
    }

    #[test]
    fn reads_consecutive_frames() {
        let latest = latest();
        let data: Vec<u8> = (0..2 * 4 * 2 * 4).map(|byte| byte as u8).collect();
        read_frames(Cursor::new(data), 4, 2, 9, latest.clone());

        // Only the newest frame is retained; the first one is deliberately
        // dropped instead of being queued.
        let only = latest.take().expect("the newest frame");
        assert_eq!(only.generation(), 9);
        assert_eq!(only.seq(), 2);
        assert_eq!((only.width(), only.height()), (4, 2));
        assert_eq!(only.rgba().len(), 4 * 2 * 4);
        assert_eq!(only.rgba()[0], (4 * 2 * 4) as u8);
        assert!(latest.take().is_none());
        assert!(latest.is_ended());
        assert_eq!(
            latest.ended_reason().as_deref(),
            Some("capture stream ended")
        );
    }

    #[test]
    fn truncated_frame_ends_with_a_reason() {
        let latest = latest();
        let data = vec![0u8; 4 * 2 * 4 - 1];
        read_frames(Cursor::new(data), 4, 2, 1, latest.clone());

        assert!(latest.take().is_none());
        assert!(latest.is_ended());
        let reason = latest.ended_reason().unwrap_or_default();
        assert!(reason.contains("middle"), "{reason}");
    }

    #[test]
    fn read_errors_end_the_stream() {
        struct Failing;
        impl Read for Failing {
            fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("boom"))
            }
        }

        let latest = latest();
        read_frames(Failing, 4, 2, 1, latest.clone());
        assert!(latest.is_ended());
        assert!(
            latest
                .ended_reason()
                .unwrap_or_default()
                .contains("capture stream failed")
        );
    }

    #[test]
    fn zero_dimensions_end_without_reading() {
        let latest = latest();
        read_frames(Cursor::new(Vec::new()), 0, 2, 1, latest.clone());
        assert!(latest.is_ended());
        assert!(
            latest
                .ended_reason()
                .unwrap_or_default()
                .contains("overflow")
        );
    }

    #[test]
    fn inherit_fd_keeps_the_number_and_clears_cloexec() {
        let fd: OwnedFd = std::fs::File::open("/dev/null")
            .expect("open /dev/null")
            .into();
        let number = inherit_fd(&fd).expect("clear cloexec");
        assert_eq!(number, fd.as_raw_fd());
        assert_eq!(
            rustix::io::fcntl_getfd(&fd).expect("get flags"),
            FdFlags::empty()
        );
    }
}
