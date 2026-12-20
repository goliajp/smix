//! Whether something is not on screen, answered only about a screen that
//! was read.
//!
//! A look that does not find its target says it is absent only when the
//! tree held the app. An Android tree read just after a launch or an
//! activity change can hold the status bar alone, and every selector
//! misses on it: until this module, every negative (`assertNotVisible`,
//! `wait-for --absent`, `when: notVisible`, `toHaveCount(0)`) passed there
//! while the element was on screen. Every absence in smix is decided here.

use std::future::Future;
use std::time::Duration;

use smix_error::FailureCode;
use smix_screen::{A11yNode, Reading, ScreenFacts, reading_of, screen_facts, windows_line};
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::Driver;
use crate::poll::Budget;

/// What one look for a target answered.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// The target is on screen.
    Seen,
    /// The target is not on a screen that was read.
    NotSeen {
        /// How many application windows the tree held; `None` for a tree
        /// that is not a window stack, or a reading of pixels.
        application_windows: Option<u32>,
    },
    /// The target was not found on a screen that did not hold the app:
    /// nothing is known about it.
    Unread(Box<Unread>),
}

/// A screen read without the app on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Unread {
    /// What the tree read.
    pub reading: Reading,
    /// Its windows, in words ([`windows_line`]).
    pub windows: String,
    /// The screen, for the failure.
    pub screen: ScreenFacts,
}

impl Look {
    /// What a tree in which the target did not resolve says about it.
    #[must_use]
    pub fn missing_from(tree: &A11yNode) -> Self {
        match reading_of(tree) {
            Reading::Read {
                application_windows,
            } => Look::NotSeen {
                application_windows,
            },
            reading => Look::Unread(Box::new(Unread {
                reading,
                windows: windows_line(tree),
                screen: screen_facts(tree, 10),
            })),
        }
    }

    /// A look from a `find` that cannot say what it read: a miss is taken
    /// as read, as a driver whose tree is one app's own is.
    #[must_use]
    pub fn from_found(found: bool) -> Self {
        if found {
            Look::Seen
        } else {
            Look::NotSeen {
                application_windows: None,
            }
        }
    }
}

/// One pass over the layers of a fallback chain: seen when any layer is
/// seen; else unread when any layer read a screen without the app; else
/// not seen. A layer read off the pixels (`ocrText`) is a reading.
#[must_use]
pub fn chain(layers: impl IntoIterator<Item = Look>) -> Look {
    let mut unread = None;
    let mut application_windows = None;
    for layer in layers {
        match layer {
            Look::Seen => return Look::Seen,
            Look::Unread(u) => {
                unread.get_or_insert(u);
            }
            Look::NotSeen {
                application_windows: n,
            } => application_windows = application_windows.or(n),
        }
    }
    match unread {
        Some(u) => Look::Unread(u),
        None => Look::NotSeen {
            application_windows,
        },
    }
}

/// A wait that ended with the target gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone {
    /// The first look that read the screen ended it: the target was not
    /// there as the wait began.
    pub first_read_look: bool,
    /// The deciding look's count of application windows; `None` for a
    /// tree that is not a window stack, or a reading of pixels.
    pub application_windows: Option<u32>,
    /// Looks that read a screen without the app.
    pub unread_looks: u32,
}

/// Look with `driver` until `selector` is not on a screen that was read,
/// or `bound` has passed; zero is one look.
///
/// # Errors
/// `ASSERTION_FAILED` when the last look saw it, `SCREEN_NOT_READ` when the
/// last look read a screen without the app, and a look's own failure.
pub async fn wait<D: Driver + ?Sized>(
    driver: &D,
    selector: &Selector,
    bound: Duration,
) -> Result<Gone, ExpectationFailure> {
    wait_with(selector, bound, || driver.look(selector)).await
}

/// [`wait`], each pass one call of `look`.
///
/// # Errors
/// As [`wait`].
pub async fn wait_with<F, Fut>(
    selector: &Selector,
    bound: Duration,
    mut look: F,
) -> Result<Gone, ExpectationFailure>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Look, ExpectationFailure>>,
{
    let budget = Budget::new(bound);
    let mut unread = Streak::default();
    let mut read_looks = 0u32;
    loop {
        let at = budget.look();
        match look().await? {
            Look::NotSeen {
                application_windows,
            } => {
                return Ok(Gone {
                    first_read_look: read_looks == 0,
                    application_windows,
                    unread_looks: unread.total,
                });
            }
            Look::Seen => {
                read_looks += 1;
                unread.broken();
                if budget.spent_by(at) {
                    return Err(still_there(selector, bound, unread.total));
                }
            }
            Look::Unread(u) => {
                unread.add();
                if budget.spent_by(at) {
                    return Err(not_read(selector, &u, &unread));
                }
            }
        }
        tokio::time::sleep(budget.pause()).await;
    }
}

/// Whether `selector` is absent right now, for a caller with no limit of
/// its own (a `when: notVisible`): the first look that reads the screen
/// answers; a screen without the app is looked at again for as long as an
/// app takes to come back.
///
/// # Errors
/// `SCREEN_NOT_READ` when no look read the screen in that time, and a
/// look's own failure.
pub async fn now_with<F, Fut>(selector: &Selector, mut look: F) -> Result<bool, ExpectationFailure>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Look, ExpectationFailure>>,
{
    let budget = Budget::new(crate::app_away::APP_RETURNS_WITHIN);
    let mut unread = Streak::default();
    loop {
        let at = budget.look();
        match look().await? {
            Look::Seen => return Ok(false),
            Look::NotSeen { .. } => return Ok(true),
            Look::Unread(u) => {
                unread.add();
                if budget.spent_by(at) {
                    return Err(not_read(selector, &u, &unread));
                }
            }
        }
        tokio::time::sleep(budget.pause()).await;
    }
}

/// [`now_with`] over `driver`'s looks.
///
/// # Errors
/// As [`now_with`].
pub async fn now<D: Driver + ?Sized>(
    driver: &D,
    selector: &Selector,
) -> Result<bool, ExpectationFailure> {
    now_with(selector, || driver.look(selector)).await
}

/// Unread looks: all of them, and the run of them the last look ended.
#[derive(Default)]
struct Streak {
    total: u32,
    running: u32,
    since: Option<tokio::time::Instant>,
}

impl Streak {
    fn add(&mut self) {
        self.total += 1;
        self.running += 1;
        self.since.get_or_insert_with(tokio::time::Instant::now);
    }

    fn broken(&mut self) {
        self.running = 0;
        self.since = None;
    }
}

fn still_there(selector: &Selector, bound: Duration, unread_looks: u32) -> ExpectationFailure {
    let mut f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::AssertionFailed),
        message: format!(
            "wait_for_not_visible: element still visible after {}ms — {}",
            bound.as_millis(),
            describe_selector(selector)
        ),
        selector: Some(selector.clone()),
        ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
    });
    f.unread_looks = Some(unread_looks);
    f
}

/// The failure of an absence that ended on a screen without the app.
#[must_use]
pub fn not_read_failure(
    selector: &Selector,
    u: &Unread,
    looks: u32,
    for_ms: u128,
) -> ExpectationFailure {
    let what = describe_selector(selector);
    let s = |n: u32| if n == 1 { "" } else { "s" };
    let message = match u.reading {
        Reading::Unreadable {
            application: Some(n),
            ..
        } => format!(
            "could not tell whether {what} is absent: {n} application window{} on screen could \
             not be read ({looks} look{}), and it may be in one of them",
            s(n),
            s(looks)
        ),
        Reading::Unreadable {
            application: None,
            all,
        } => format!(
            "could not tell whether {what} is absent: {all} window{} could not be read and this \
             runner does not say whether they are an app's ({looks} look{}), and it may be in \
             one of them",
            s(all),
            s(looks)
        ),
        Reading::NoApplicationWindow | Reading::Read { .. } => format!(
            "could not tell whether {what} is absent: for {for_ms} ms the screen had no \
             application window to read, only {} ({looks} look{}). An app's window is missing \
             from the accessibility window list for a moment after a launch or an activity \
             change; if it stays missing, the device is locked or showing only system windows.",
            u.windows,
            s(looks)
        ),
    };
    ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::ScreenNotRead),
            message,
            selector: Some(selector.clone()),
            ..FailureInit::caused_by(FailureCode::ScreenNotRead.usual_cause())
        }
        .with_screen(u.screen.clone()),
    )
}

fn not_read(selector: &Selector, u: &Unread, unread: &Streak) -> ExpectationFailure {
    let for_ms = unread.since.map_or(0, |t| t.elapsed().as_millis());
    let mut f = not_read_failure(selector, u, unread.running, for_ms);
    f.unread_looks = Some(unread.total);
    f
}
