//! Whether the app asked for is in front, judged from one look at the
//! activity manager and, with a runner up, at the runner's window list.
//!
//! One look in, one answer out. How long to look, how long an answer must
//! hold, and what the last two looks come to at the bound are the caller's.

use serde_json::json;
use smix_runner_wire::windows::describe;
use smix_runner_wire::{ReadValue, Windows};

use crate::{Resumed, parse_resumed, resumed_lines};

/// What the read is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked<'a> {
    /// The package expected in front.
    pub front: &'a str,
    /// The user the launch was for: `Ok(None)` when what was printed is not
    /// one, `Err` with the error when it was not read.
    pub user: Result<Option<u32>, &'a str>,
}

/// The runner's window list at this look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowList {
    /// No runner is up for the device, so no list was asked for.
    NoRunner,
    /// A runner is up and its list could not be read: why, as the whole
    /// sentence a look that judged nothing says.
    Unread(String),
    /// The list the runner answered.
    Read(Windows),
}

/// One look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    /// `dumpsys activity activities` as printed, or why it was not read.
    pub dump: Result<String, String>,
    /// The runner's window list.
    pub windows: WindowList,
}

/// Whose app a task belongs to, as the dump says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskOwner {
    /// The dump does not say.
    NotTold,
    /// The package whose task it is.
    Of(String),
}

/// The owner of the task `task` as the dump names it: the package of the
/// task's root activity.
///
/// Measured on API 36, each activity record in a task block reads
///
/// ```text
///     * Hist  #0: ActivityRecord{122619943 u0 dev.smix.fixture/.MainActivity t570}
///       packageName=dev.smix.fixture processName=dev.smix.fixture
///       rootOfTask=true task=Task{64c8ad4 #570 type=standard A=10250:dev.smix.fixture}
/// ```
///
/// The task's affinity (`A=<uid>:<affinity>`) is not the owner: Settings
/// runs in `A=1000:com.android.settings.root`. A record is the root of
/// `task` when its `rootOfTask=true` line names `#<task>`, and its
/// `packageName=` line, above that one in the same record, is the owner.
/// No such record, a root record without a package, or two root records
/// naming different packages is [`TaskOwner::NotTold`].
#[must_use]
pub fn owner_of_task(dump: &str, task: Option<u32>) -> TaskOwner {
    let Some(task) = task else {
        return TaskOwner::NotTold;
    };
    let number = format!("#{task}");
    let mut package: Option<&str> = None;
    let mut owners: Vec<&str> = Vec::new();
    for line in dump.lines().map(str::trim) {
        if line.starts_with("* Hist") || line.starts_with("* Task{") {
            package = None;
        } else if let Some(rest) = line.strip_prefix("packageName=") {
            package = rest.split_whitespace().next();
        } else if let Some(rest) = line.strip_prefix("rootOfTask=true task=Task{")
            && rest.split_whitespace().nth(1) == Some(number.as_str())
        {
            match package {
                Some(package) => owners.push(package),
                None => return TaskOwner::NotTold,
            }
        }
    }
    match owners.split_first() {
        Some((first, rest)) if rest.iter().all(|other| other == first) => {
            TaskOwner::Of((*first).to_owned())
        }
        Some(_) | None => TaskOwner::NotTold,
    }
}

/// What one look says about the app asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judged {
    /// The app asked for is in front; `over` names the package resumed in
    /// its task when that is another one.
    InFront {
        /// The package of the activity over it, in its own task.
        over: Option<String>,
    },
    /// Another app's task is resumed: the answer differs once it holds.
    Elsewhere {
        /// The package resumed.
        package: String,
        /// What was read, `{"resumed": "<package>"}`.
        read: ReadValue,
    },
    /// Another package is resumed and the owner of its task was not told:
    /// unread.
    OwnerNotTold {
        /// The package resumed.
        package: String,
        /// The reason, for the reader.
        why: String,
    },
    /// The dump names no resumed activity. One look does not answer it;
    /// the last two at the bound do.
    NoneResumed {
        /// What was read, `{"resumed": null}`.
        read: ReadValue,
    },
    /// The app asked for is resumed and the runner lists no readable window
    /// of it yet: look again, and unread if this is the last look.
    NotYet {
        /// The reason, for the reader.
        why: String,
    },
    /// System UI holds the focus and no app window can be read: look again,
    /// and unread if this is the last look.
    SystemUi {
        /// The reason, for the reader.
        why: String,
    },
    /// This look cannot be judged.
    Unread {
        /// The reason, for the reader.
        why: String,
    },
}

/// Judge one look.
#[must_use]
pub fn judge(look: &Look, asked: &Asked<'_>) -> Judged {
    let unread = |why: String| Judged::Unread { why };
    let dump = match &look.dump {
        Ok(dump) => dump,
        Err(why) => return unread(format!("the activity manager's dump was not read: {why}")),
    };
    let windows = match &look.windows {
        WindowList::NoRunner => None,
        WindowList::Unread(why) => return unread(why.clone()),
        WindowList::Read(windows) => Some(windows),
    };
    let lines = resumed_lines(dump);
    if lines > 1 {
        return unread(format!(
            "{lines} resumed activities are listed; which one is in front was not told"
        ));
    }
    let front = asked.front;
    let system_ui = |windows: &Windows| Judged::SystemUi {
        why: format!(
            "system UI holds the focus and no window of {front} can be read; whether {front} \
             is in front under it was not read (windows: {})",
            describe(&windows.windows)
        ),
    };
    let (package, task) = match parse_resumed(dump) {
        Resumed::EmptyDump => return unread("the activity manager gave an empty dump".into()),
        Resumed::NoLine => {
            return unread("the activity manager's dump has no `ResumedActivity:` line".into());
        }
        Resumed::Unparsed => {
            return unread(
                "the activity manager's `ResumedActivity:` line names no component smix can \
                 read"
                    .into(),
            );
        }
        Resumed::NoneResumed => {
            return match windows {
                Some(windows) if windows.only_system_ui_focused() => system_ui(windows),
                _ => Judged::NoneResumed {
                    read: ReadValue::of(json!({ "resumed": null })),
                },
            };
        }
        Resumed::Named {
            package,
            user,
            task,
            ..
        } => {
            if let Some(why) = another_user(&package, user, asked.user) {
                return unread(why);
            }
            (package, task)
        }
    };
    if let Some(windows) = windows
        && windows.only_system_ui_focused()
    {
        return system_ui(windows);
    }
    if package == front {
        return match windows {
            Some(windows)
                if !windows
                    .windows
                    .iter()
                    .any(|w| w.is_readable_app() && w.package == front) =>
            {
                Judged::NotYet {
                    why: format!(
                        "{front} is resumed and the runner lists no readable window of it \
                         (windows: {})",
                        describe(&windows.windows)
                    ),
                }
            }
            _ => Judged::InFront { over: None },
        };
    }
    match owner_of_task(dump, task) {
        TaskOwner::Of(owner) if owner == front => Judged::InFront {
            over: Some(package),
        },
        TaskOwner::Of(_) => Judged::Elsewhere {
            read: ReadValue::of(json!({ "resumed": package })),
            package,
        },
        TaskOwner::NotTold => Judged::OwnerNotTold {
            why: format!("{package} is resumed; whether it runs in a task of {front} was not read"),
            package,
        },
    }
}

/// Why the resumed activity's user does not answer for the launch's, or
/// `None` when the two are the same user.
fn another_user(
    package: &str,
    on: Option<u32>,
    launched_for: Result<Option<u32>, &str>,
) -> Option<String> {
    match (on, launched_for) {
        (Some(on), Ok(Some(launched_for))) if on == launched_for => None,
        (Some(on), Ok(Some(launched_for))) => Some(format!(
            "{package} is resumed for user {on}, and the launch was for user {launched_for}"
        )),
        (None, _) => Some(format!(
            "{package} is resumed, and its record names no user"
        )),
        (Some(_), Ok(None)) => Some(format!(
            "{package} is resumed, and the user the launch was for was not read"
        )),
        (Some(_), Err(why)) => Some(format!(
            "{package} is resumed, and the user the launch was for was not read: {why}"
        )),
    }
}

#[cfg(test)]
mod tests;
