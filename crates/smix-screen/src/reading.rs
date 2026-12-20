//! Whether a tree read the screen well enough to say something is not on it.
//!
//! Finding an element proves it is there; not finding it proves nothing
//! unless the app's windows were in the tree. On Android the window list
//! can hold no application window for a moment after a launch or an
//! activity change, and a tree read then resolves no selector at all.

use crate::{A11yNode, WindowKind};

const WINDOW_ROOT: &str = "android.view.WindowRoot";

/// How much of the screen a tree read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The app's windows were read: what is not in the tree is not on screen.
    Read {
        /// How many application windows the window stack held; `None` for
        /// a tree that is not a window stack (one app's own tree: an iOS
        /// `/tree`, a probe's tree).
        application_windows: Option<u32>,
    },
    /// A window stack with no application window in it.
    NoApplicationWindow,
    /// Windows the reader could not read, of which one may be the app's.
    Unreadable {
        /// How many of them are application windows; `None` from a runner
        /// that does not say.
        application: Option<u32>,
        /// How many windows could not be read.
        all: u32,
    },
}

impl Reading {
    /// Whether an absence can be judged on this tree.
    #[must_use]
    pub fn is_read(self) -> bool {
        matches!(self, Reading::Read { .. })
    }
}

fn is_application(n: &A11yNode) -> bool {
    n.window
        .as_ref()
        .is_some_and(|w| w.kind == WindowKind::Application)
}

fn is_window_stack(tree: &A11yNode) -> bool {
    tree.raw_type == WINDOW_ROOT || tree.children.iter().any(|c| c.window.is_some())
}

/// How many application windows `tree` holds; `None` when it is not a
/// window stack.
#[must_use]
pub fn application_windows(tree: &A11yNode) -> Option<u32> {
    is_window_stack(tree).then(|| {
        let n = tree.children.iter().filter(|c| is_application(c)).count();
        u32::try_from(n).unwrap_or(u32::MAX)
    })
}

/// How much of the screen `tree` read.
///
/// A tree that is not a window stack is one app's own tree and is read.
/// A stack with an unreadable window is not, unless the runner says none
/// of the unreadable ones is an application window; nor is a stack with no
/// application window (the root's own included).
#[must_use]
pub fn reading_of(tree: &A11yNode) -> Reading {
    let Some(apps) = application_windows(tree) else {
        return Reading::Read {
            application_windows: None,
        };
    };
    // an unreadable window that may be the app's is said first: with no
    // window of the app read, it is where the app's window is
    let all = tree.unreadable_windows.unwrap_or(0);
    let application = tree.unreadable_application_windows;
    if all > 0 && application.is_none_or(|n| n > 0) {
        return Reading::Unreadable { application, all };
    }
    if apps == 0 && !is_application(tree) {
        return Reading::NoApplicationWindow;
    }
    Reading::Read {
        application_windows: Some(apps),
    }
}

/// The windows `tree` holds, in words: `com.android.systemui (system)`,
/// repeats counted, or `no window at all`.
#[must_use]
pub fn windows_line(tree: &A11yNode) -> String {
    let mut parts: Vec<(String, usize)> = Vec::new();
    for w in tree.children.iter().filter_map(|c| c.window.as_ref()) {
        let who = w.package.as_deref().unwrap_or("(package not reported)");
        let kind = match w.kind {
            WindowKind::Application => "application",
            WindowKind::InputMethod => "keyboard",
            WindowKind::System => "system",
            WindowKind::Other => "other",
        };
        let label = format!("{who} ({kind})");
        match parts.last_mut() {
            Some((last, n)) if *last == label => *n += 1,
            _ => parts.push((label, 1)),
        }
    }
    if parts.is_empty() {
        return "no window at all".into();
    }
    parts
        .into_iter()
        .map(|(l, n)| if n > 1 { format!("{l} ×{n}") } else { l })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a listing of `tree` has to say first when it did not read the
/// app's windows; `None` when it did.
#[must_use]
pub fn unread_note(tree: &A11yNode) -> Option<String> {
    match reading_of(tree) {
        Reading::Read { .. } => None,
        Reading::NoApplicationWindow => Some(format!(
            "no application window is in this tree: only {}. An app's window can be missing \
             for a moment after a launch or an activity change; read again.",
            windows_line(tree)
        )),
        Reading::Unreadable {
            application: Some(n),
            ..
        } => Some(format!(
            "{n} application window{} could not be read; what is in {} is not in this tree",
            if n == 1 { "" } else { "s" },
            if n == 1 { "it" } else { "them" },
        )),
        Reading::Unreadable {
            application: None,
            all,
        } => Some(format!(
            "{all} window{} could not be read and this runner does not say whether {} an \
             app's; what is in {} is not in this tree",
            if all == 1 { "" } else { "s" },
            if all == 1 { "it is" } else { "they are" },
            if all == 1 { "it" } else { "them" },
        )),
    }
}
