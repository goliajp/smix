//! What the activity manager says is resumed.

/// The resumed activity out of `dumpsys activity activities`, as
/// `(package, activity)`.
///
/// The line reads
/// `ResumedActivity: ActivityRecord{<hash> u<user> <pkg>/<activity> t<task>}`
/// (measured on API 36). The activity half is kept exactly as dumpsys
/// spells it, relative leading dot and all, because that is what the
/// caller will compare against what they wrote in a manifest.
///
/// Split-screen puts two of these in the dump; the first is taken and
/// the rest ignored. There is one frontmost app to a caller asking this
/// question, and picking any later one would be a different arbitrary
/// choice rather than a better one.
///
/// Why this line and not `topResumedActivity=`, measured on API 36
/// (2026-09-24): `ResumedActivity:` is printed once per display, at
/// display level, and named the same activity as `dumpsys window`'s
/// `mFocusedApp` and `mCurrentFocus` both fullscreen and in
/// `--windowingMode 6`; `topResumedActivity=` is printed inside each
/// task's section. The runner bring-up in smix-capsule had its own
/// reader preferring the other line, and a test pinning that — the two
/// are one reader now, so `runner up` and `smix sim frontmost` cannot
/// answer the same question differently.
#[must_use]
pub fn parse_resumed_activity(dump: &str) -> Option<(String, String)> {
    match parse_resumed(dump) {
        Resumed::Named {
            package, activity, ..
        } => Some((package, activity)),
        Resumed::NoneResumed | Resumed::EmptyDump | Resumed::NoLine | Resumed::Unparsed => None,
    }
}

/// What the activity manager's `ResumedActivity:` line says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resumed {
    /// The line names a component with both a package and an activity.
    Named {
        /// Package containing the resumed activity.
        package: String,
        /// Activity as spelled by dumpsys.
        activity: String,
        /// The user the activity runs for, from the record's `u<N>`.
        user: Option<u32>,
        /// The task the activity runs in, from the record's `t<N>`.
        task: Option<u32>,
    },
    /// The line explicitly names no activity.
    NoneResumed,
    /// The dump held nothing.
    EmptyDump,
    /// A dump that held something had no resumed-activity line.
    NoLine,
    /// The line could not be read as a component.
    Unparsed,
}

/// Read the first `ResumedActivity:` line, retaining why no component was read.
#[must_use]
pub fn parse_resumed(dump: &str) -> Resumed {
    if dump.trim().is_empty() {
        return Resumed::EmptyDump;
    }
    let Some(record) = dump
        .lines()
        .find_map(|line| line.trim().strip_prefix("ResumedActivity:"))
    else {
        return Resumed::NoLine;
    };
    // an empty record is not the platform saying `null`: it said nothing
    if record.trim() == "null" {
        return Resumed::NoneResumed;
    }
    // `ActivityRecord{103373449 u0 dev.smix.fixture/.MainActivity t23}`
    let Some((package, activity)) = record
        .split_whitespace()
        .find(|tok| tok.contains('/'))
        .and_then(|tok| tok.trim_end_matches('}').split_once('/'))
    else {
        return Resumed::Unparsed;
    };
    if package.is_empty() || activity.is_empty() {
        return Resumed::Unparsed;
    }
    let numbered = |mark: char| {
        record.split_whitespace().find_map(|tok| {
            let n = tok.trim_end_matches('}').strip_prefix(mark)?;
            if n.bytes().all(|b| b.is_ascii_digit()) {
                n.parse().ok()
            } else {
                None
            }
        })
    };
    Resumed::Named {
        package: package.to_string(),
        activity: activity.to_string(),
        user: numbered('u'),
        task: numbered('t'),
    }
}

/// How many `ResumedActivity:` lines the dump holds: one per display, so
/// more than one is a second display or a split screen.
#[must_use]
pub fn resumed_lines(dump: &str) -> usize {
    dump.lines()
        .filter(|line| line.trim().starts_with("ResumedActivity:"))
        .count()
}
