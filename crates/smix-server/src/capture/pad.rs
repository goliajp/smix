//! Frames into the encoder's fifo, counted as they are written.
//!
//! The rolling loop keeps the live edge on wall-clock time by counting
//! every frame it has fed the encoder. A count that includes frames that
//! never reached the fifo makes the next round pad too little; one that
//! loses frames that did makes it pad too much.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Repeat `last` `deficit` times. `Err` carries how many were written
/// before the write or the flush failed.
pub(super) async fn pad(
    writer: &mut (impl AsyncWrite + Unpin),
    last: &[u8],
    deficit: u64,
) -> Result<u64, (u64, io::Error)> {
    let mut written = 0;
    while written < deficit {
        writer.write_all(last).await.map_err(|e| (written, e))?;
        written += 1;
    }
    writer.flush().await.map_err(|e| (written, e))?;
    Ok(written)
}

/// A decode that stopped partway, and how many whole frames reached the
/// fifo before it did.
#[derive(Debug)]
pub(super) struct DecodeError {
    pub(super) frames: u64,
    pub(super) why: String,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (after {} frames)", self.why, self.frames)
    }
}

/// Pass whole `frame_bytes` frames from `reader` to `writer`, keeping the
/// last one. A trailing partial frame (decoder killed mid-frame) is
/// dropped rather than corrupting the fifo's alignment.
pub(super) async fn forward_frames(
    reader: &mut (impl AsyncRead + Unpin),
    writer: &mut (impl AsyncWrite + Unpin),
    frame_bytes: usize,
    last_frame: &mut Vec<u8>,
) -> Result<u64, DecodeError> {
    let mut frame = vec![0u8; frame_bytes];
    let mut frames: u64 = 0;
    loop {
        let mut filled = 0;
        while filled < frame_bytes {
            match reader.read(&mut frame[filled..]).await {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) => {
                    return Err(DecodeError {
                        frames,
                        why: format!("read rawvideo from decoder: {e}"),
                    });
                }
            }
        }
        if filled < frame_bytes {
            break;
        }
        writer.write_all(&frame).await.map_err(|e| DecodeError {
            frames,
            why: format!("pipe rawvideo to fifo: {e}"),
        })?;
        last_frame.clear();
        last_frame.extend_from_slice(&frame);
        frames += 1;
    }
    writer.flush().await.map_err(|e| DecodeError {
        frames,
        why: format!("flush fifo: {e}"),
    })?;
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    const FRAME: usize = 4;

    /// Takes `room` bytes, then refuses every write; its flush fails when
    /// told to.
    struct Fifo {
        room: usize,
        taken: usize,
        flush_fails: bool,
    }

    impl Fifo {
        fn with_room_for(frames: usize) -> Self {
            Self {
                room: frames * FRAME,
                taken: 0,
                flush_fails: false,
            }
        }
    }

    impl AsyncWrite for Fifo {
        fn poll_write(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            let left = self.room - self.taken;
            if left == 0 {
                return Poll::Ready(Err(io::Error::from(io::ErrorKind::BrokenPipe)));
            }
            let n = buf.len().min(left);
            self.taken += n;
            Poll::Ready(Ok(n))
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            if self.flush_fails {
                return Poll::Ready(Err(io::Error::other("flush refused")));
            }
            Poll::Ready(Ok(()))
        }
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test]
    async fn padding_counts_only_the_frames_written() {
        let mut fifo = Fifo::with_room_for(2);
        let got = pad(&mut fifo, &[7; FRAME], 5).await;
        assert!(
            matches!(got, Err((2, _))),
            "expected Err after 2 frames, got {got:?}"
        );
    }

    #[tokio::test]
    async fn a_flush_that_failed_is_an_error() {
        let mut fifo = Fifo::with_room_for(10);
        fifo.flush_fails = true;
        let got = pad(&mut fifo, &[7; FRAME], 5).await;
        assert!(
            matches!(&got, Err((5, e)) if e.to_string().contains("flush refused")),
            "expected Err after 5 frames, got {got:?}"
        );
    }

    #[tokio::test]
    async fn a_padding_that_went_through_counts_every_frame() {
        let mut fifo = Fifo::with_room_for(10);
        assert_eq!(pad(&mut fifo, &[7; FRAME], 5).await.ok(), Some(5));
    }

    #[tokio::test]
    async fn a_decode_cut_short_says_how_many_frames_got_through() {
        let decoded = vec![1u8; FRAME * 5];
        let mut fifo = Fifo::with_room_for(2);
        let mut last = Vec::new();
        let got = forward_frames(&mut decoded.as_slice(), &mut fifo, FRAME, &mut last).await;
        let Err(e) = got else {
            panic!("expected a decode error, got {got:?}");
        };
        assert_eq!(e.frames, 2, "{e}");
        assert_eq!(
            last,
            vec![1u8; FRAME],
            "the last frame that got through is kept"
        );
    }
}
