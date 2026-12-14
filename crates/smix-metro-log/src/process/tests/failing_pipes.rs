//! The loop over a program whose pipe fails while it is read.

use super::*;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

/// A pipe that a test scripts: bytes, a pause, a failure, or nothing ever.
/// A real pipe cannot be made to fail on demand, so this stands in for one.
enum Step {
    Bytes(&'static [u8]),
    Pause(Duration),
    Fail(&'static str),
    Never,
}

struct Scripted {
    steps: VecDeque<Step>,
    pause: Option<Pin<Box<tokio::time::Sleep>>>,
}

fn scripted(steps: Vec<Step>) -> Scripted {
    Scripted {
        steps: steps.into(),
        pause: None,
    }
}

impl AsyncRead for Scripted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        loop {
            match self.steps.front() {
                None => return Poll::Ready(Ok(())),
                Some(Step::Bytes(b)) => {
                    buf.put_slice(b);
                    self.steps.pop_front();
                    return Poll::Ready(Ok(()));
                }
                Some(Step::Fail(m)) => return Poll::Ready(Err(std::io::Error::other(*m))),
                Some(Step::Never) => return Poll::Pending,
                Some(Step::Pause(d)) => {
                    let d = *d;
                    let pause = self
                        .pause
                        .get_or_insert_with(|| Box::pin(tokio::time::sleep(d)));
                    if pause.as_mut().poll(cx).is_pending() {
                        return Poll::Pending;
                    }
                    self.pause = None;
                    self.steps.pop_front();
                }
            }
        }
    }
}

/// A real child for the rows whose pipes are stood in for.
fn child_of(script: &str) -> Child {
    let (program, args) = sh(script);
    command(&program, &args).spawn().expect("sh starts")
}

#[tokio::test]
async fn an_output_that_fails_to_read_ends_the_program_and_says_the_error() {
    calibrated();
    let mut child = child_of("exec sleep 30");
    let pid = child.id().expect("a running child has a pid");
    running(pid);
    let out = scripted(vec![Step::Bytes(b"x\n"), Step::Fail("boom-out")]);
    let err = scripted(vec![Step::Never]);
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let (_tx, mut rx) = watch::channel(false);
    drain(
        "sleep",
        &mut child,
        out,
        err,
        &tail,
        &mut rx,
        &mut said.sink(),
    )
    .await;
    let w = said.one();
    assert!(w.contains("boom-out"), "{w}");
    assert!(w.contains("reaches `expect: signal`"), "{w}");
    assert!(!w.contains("exit status") && !w.contains("signal: "), "{w}");
    assert_eq!(
        stat(pid),
        "",
        "the program is gone and reaped when the pump returns"
    );
    assert_eq!(messages(&tail), vec!["x".to_string()]);
}

#[tokio::test]
async fn standard_error_that_fails_to_read_keeps_what_was_read_and_says_the_error() {
    let mut child = child_of("exit 3");
    let err = scripted(vec![Step::Bytes(b"part"), Step::Fail("boom-err")]);
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let (_tx, mut rx) = watch::channel(false);
    let mut sink = said.sink();
    let pumped = drain(
        "sh",
        &mut child,
        tokio::io::empty(),
        err,
        &tail,
        &mut rx,
        &mut sink,
    );
    tokio::time::timeout(Duration::from_secs(5), pumped)
        .await
        .expect("the pump returned");
    let w = said.one();
    assert!(w.contains("part") && w.contains("boom-err"), "{w}");
    assert!(w.contains("exit status: 3"), "{w}");
    assert!(!w.contains("cut short"), "{w}");
}

#[tokio::test]
async fn an_output_error_after_the_exit_says_the_error_only() {
    let mut child = child_of("exit 3");
    let out = scripted(vec![
        Step::Pause(Duration::from_millis(100)),
        Step::Fail("boom-out"),
    ]);
    let err = scripted(vec![Step::Never]);
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let (_tx, mut rx) = watch::channel(false);
    let began = Instant::now();
    drain("sh", &mut child, out, err, &tail, &mut rx, &mut said.sink()).await;
    assert!(
        began.elapsed() < Duration::from_millis(450),
        "{:?}",
        began.elapsed()
    );
    let w = said.one();
    assert!(w.contains("boom-out"), "{w}");
    assert!(!w.contains("exit status") && !w.contains("signal: "), "{w}");
}
