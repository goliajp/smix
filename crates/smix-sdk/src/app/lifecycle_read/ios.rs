//! The launch read on iOS: the simulator's launchd for the launched app's
//! process, and XCUITest's word for the app expected in front.
//!
//! The two are asked at the same time and end at different times (launchd
//! as soon as the process stayed, XCUITest as soon as it sees the front, or
//! at 5 s). launchd is then looked at once more, and that look is the
//! process reading: an app alive at 0.5 s and gone at 5 s has none.

use serde_json::json;
use smix_driver::looked::{self, Unverified};
use smix_error::FailureCode;
use smix_runner_wire::ReadValue;
use smix_simctl::registry::DeviceKind;
use tokio::time::Instant;

use super::{Asked, LaunchRead, LifecycleReads, Seen};

const LAUNCHD: &str = "the simulator's launchd";
const XCUITEST: &str = "XCUITest";
const BACKGROUND: &str = "running-background";

/// XCUITest's word for the app expected in front.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Word {
    Foreground,
    Background,
    /// `not-running`, `unknown`, or a word smix has no name for.
    Other(String),
    /// Not asked, not answered, or answered about another app: why.
    NotAsked(String),
}

pub(super) async fn launched(asked: &Asked<'_>, reads: &dyn LifecycleReads) -> LaunchRead {
    let began = Instant::now();
    if asked.kind == DeviceKind::PhysicalIos {
        let word = word(asked, ask(asked, reads).await);
        return on_a_phone(asked, &word, began);
    }
    let stays =
        looked::until_it_stays(|| reads.has_process(asked.device, asked.launched), |is| *is);
    let (_, seen) = tokio::join!(stays, ask(asked, reads));
    let process = reads.has_process(asked.device, asked.launched).await;
    let word = word(asked, seen);
    let mut read = on_a_simulator(asked, process, &word, reads).await;
    read.took = began.elapsed();
    read
}

async fn ask(asked: &Asked<'_>, reads: &dyn LifecycleReads) -> Seen {
    let Some(runner) = asked.runner else {
        return Seen::NotAsked("no runner is up for the device".into());
    };
    let front = asked.hands_over().then_some(asked.front);
    reads.xcuitest_sees(runner, asked.launched, front).await
}

/// The word, when it is about the app expected in front. A request that
/// named another app in front and an answer that does not say whose word it
/// is came from an older runner.
fn word(asked: &Asked<'_>, seen: Seen) -> Word {
    let said = match seen {
        Seen::NotAsked(why) => return Word::NotAsked(why),
        Seen::Said(said) => said,
    };
    let front = asked.front;
    match said.of.as_deref() {
        Some(of) if of == front => {}
        None if !asked.hands_over() => {}
        None => {
            return Word::NotAsked(format!(
                "the runner did not say whose word {:?} is (an older runner), so {front} was not \
                 asked about",
                said.seen
            ));
        }
        Some(other) => {
            return Word::NotAsked(format!("the runner answered about {other}, not {front}"));
        }
    }
    match said.seen.as_str() {
        "running-foreground" => Word::Foreground,
        BACKGROUND => Word::Background,
        _ => Word::Other(said.seen),
    }
}

/// XCUITest sees the app expected in front in the background: not in front.
/// An app under a system alert reads `running-foreground` (iOS 26
/// simulator, SpringBoard's notifications prompt over the app), so the
/// alert is not this word.
fn seen_in_the_background(front: &str) -> Unverified {
    Unverified::differs(
        FailureCode::AppNotInForeground.usual_cause(),
        ReadValue::word(BACKGROUND),
        format!("XCUITest sees {front} in the background ({BACKGROUND}), not in front"),
    )
}

fn read(asked: &Asked<'_>, verdict: Result<(), Unverified>, began: Instant) -> LaunchRead {
    LaunchRead {
        read_once: verdict.is_ok(),
        verdict,
        running: None,
        front: None,
        read_through: Vec::new(),
        over: None,
        took: began.elapsed(),
    }
    .front_if(asked)
}

impl LaunchRead {
    /// The app expected in front, named as read there when the verdict is
    /// that it is.
    fn front_if(mut self, asked: &Asked<'_>) -> Self {
        if self.verdict.is_ok() {
            self.front = Some(asked.front.to_owned());
        }
        self
    }
}

/// A physical iPhone has no simulator launchd: the front is judged by
/// XCUITest's word alone, in the background is not in front, and any other
/// word is unread.
fn on_a_phone(asked: &Asked<'_>, word: &Word, began: Instant) -> LaunchRead {
    let front = asked.front;
    let verdict = match word {
        Word::Foreground => Ok(()),
        Word::Background => Err(seen_in_the_background(front)),
        Word::Other(word) => Err(Unverified::unread(format!(
            "XCUITest sees {front} as {word}, and a physical device has no simulator launchd to \
             read its process"
        ))),
        Word::NotAsked(why) => Err(Unverified::unread(format!(
            "whether {front} is in front was not read: {why}"
        ))),
    };
    let mut said = read(asked, verdict, began);
    if !matches!(word, Word::NotAsked(_)) {
        said.read_through.push(XCUITEST);
    }
    said
}

async fn on_a_simulator(
    asked: &Asked<'_>,
    process: Result<bool, String>,
    word: &Word,
    reads: &dyn LifecycleReads,
) -> LaunchRead {
    let began = Instant::now();
    let (app, front) = (asked.launched, asked.front);
    let verdict = if asked.hands_over() {
        handed_over(asked, word, reads).await
    } else {
        match (&process, word) {
            (Err(e), _) => Err(Unverified::unread(format!(
                "whether {app} has a process was not read ({LAUNCHD}): {e}"
            ))),
            (Ok(false), _) => Err(Unverified::differs(
                FailureCode::AppNotRunning.usual_cause(),
                ReadValue::of(json!({ "running": null })),
                format!("{app} has no process on {} ({LAUNCHD})", asked.device),
            )),
            (Ok(true), Word::Foreground) => Ok(()),
            (Ok(true), Word::Background) => Err(seen_in_the_background(front)),
            (Ok(true), Word::Other(word)) => Err(Unverified::unread(format!(
                "{app} has a process ({LAUNCHD}) and XCUITest sees it as {word}, which does not \
                 say whether it is in front"
            ))),
            (Ok(true), Word::NotAsked(why)) => Err(Unverified::unread(format!(
                "{app} has a process ({LAUNCHD}); whether it is in front was not read: {why}"
            ))),
        }
    };
    let mut said = read(asked, verdict, began);
    if process == Ok(true) {
        said.running = Some(app.to_owned());
    }
    said.read_through.push(LAUNCHD);
    if !matches!(word, Word::NotAsked(_)) {
        said.read_through.push(XCUITEST);
    }
    said
}

/// With another app expected in front the verdict is about it alone: the
/// launched app's process says nothing of it.
async fn handed_over(
    asked: &Asked<'_>,
    word: &Word,
    reads: &dyn LifecycleReads,
) -> Result<(), Unverified> {
    let front = asked.front;
    match word {
        Word::Foreground => Ok(()),
        Word::Background => Err(seen_in_the_background(front)),
        Word::NotAsked(why) => Err(Unverified::unread(format!(
            "whether {front} is in front was not read: {why}"
        ))),
        Word::Other(word) if word == "not-running" => {
            match reads.has_process(asked.device, front).await {
                Ok(false) => Err(Unverified::differs(
                    FailureCode::AppNotRunning.usual_cause(),
                    ReadValue::of(json!({ "running": null })),
                    format!(
                        "{front} has no process on {} ({LAUNCHD}) and XCUITest sees it not running",
                        asked.device
                    ),
                )),
                Ok(true) => Err(Unverified::unread(format!(
                    "XCUITest sees {front} not running and it has a process ({LAUNCHD}), so \
                     whether it is in front was not told"
                ))),
                Err(e) => Err(Unverified::unread(format!(
                    "XCUITest sees {front} not running and whether it has a process was not read \
                     ({LAUNCHD}): {e}"
                ))),
            }
        }
        Word::Other(word) => Err(Unverified::unread(format!(
            "XCUITest sees {front} as {word}, which does not say whether it is in front"
        ))),
    }
}
