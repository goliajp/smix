//! Every command that changes state, and whether what it changed can be
//! read back afterwards.
//!
//! A command prints its result through the constant that carries its name.
//! The constant's type is the promise: [`Read`] has to say whether the read
//! agreed, [`Unread`] can only give the reason written here, and
//! [`ReadInPart`] gives that reason for the cases it cannot read, and
//! [`ReadAt`] and [`ReadAtOneOf`] say in `after.read` where they read the
//! setting they wrote.

use super::read_from::ReadFrom;

/// A change the command reads back. Its fields are private, so the rows
/// written in this file are the only ones there are.
pub(crate) struct Read {
    verb: &'static str,
}

/// A setting the command wrote itself and reads back, and where that read
/// is made: every `after` its result has carries the word as `read`.
pub(crate) struct ReadAt {
    verb: &'static str,
    from: ReadFrom,
}

/// [`ReadAt`] for a command whose read is made in one of several places,
/// by the path it took: the command names the place of each result, one
/// of the words listed here.
pub(crate) struct ReadAtOneOf {
    verb: &'static str,
    from: &'static [ReadFrom],
}

/// A change nothing can read back, and why.
pub(crate) struct Unread {
    verb: &'static str,
    why: &'static str,
}

/// A change read back in some cases; `why` covers the others.
pub(crate) struct ReadInPart {
    verb: &'static str,
    why: &'static str,
}

macro_rules! said_by {
    ($($kind:ident { $($field:ident),* })*) => {
        $(impl $kind {
            $(pub(crate) const fn $field(&self) -> &'static str {
                self.$field
            })*
        })*
    };
}

said_by! {
    Read { verb }
    Unread { verb, why }
    ReadInPart { verb, why }
}

/// What a row promises about reading back.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Readback {
    Read,
    ReadAt(ReadFrom),
    ReadAtOneOf(&'static [ReadFrom]),
    Unread(&'static str),
    InPart(&'static str),
}

impl Read {
    const fn readback(&self) -> Readback {
        Readback::Read
    }
}

impl ReadAt {
    const fn readback(&self) -> Readback {
        Readback::ReadAt(self.from)
    }
}

impl ReadAtOneOf {
    const fn readback(&self) -> Readback {
        Readback::ReadAtOneOf(self.from)
    }
}

impl Unread {
    const fn readback(&self) -> Readback {
        Readback::Unread(self.why)
    }
}

impl ReadInPart {
    const fn readback(&self) -> Readback {
        Readback::InPart(self.why)
    }
}

/// What the help of a command that reads nothing back, or not always, says
/// of its result.
pub(crate) fn help_of(readback: &Readback) -> Option<String> {
    match readback {
        Readback::Read | Readback::ReadAt(_) | Readback::ReadAtOneOf(_) => None,
        Readback::Unread(why) => Some(format!(
            "Nothing is read back, so the result says verified: false: {why}."
        )),
        Readback::InPart(why) => Some(format!(
            "Not every use is read back; one that is not says verified: false: {why}."
        )),
    }
}

/// One command of [`ALL`].
#[allow(
    dead_code,
    reason = "the rows are counted, and each constant's name looked for, by the test that holds every command to this table"
)]
pub(crate) struct Row {
    /// The constant's name.
    pub(crate) name: &'static str,
    /// The command, as `sim boot`.
    pub(crate) verb: &'static str,
    pub(crate) readback: Readback,
}

macro_rules! changes {
    ($($name:ident = $kind:ident($verb:literal $(, $said:expr)?);)*) => {
        $(pub(crate) const $name: $kind = $kind::row($verb $(, $said)?);)*
        /// Every command that changes state, in the order written here.
        #[allow(
            dead_code,
            reason = "the rows are counted, and each constant's name looked for, by the test that holds every command to this table"
        )]
        pub(crate) const ALL: &[Row] = &[
            $(Row { name: stringify!($name), verb: $verb, readback: $name.readback() }),*
        ];
    };
}

impl Read {
    const fn row(verb: &'static str) -> Self {
        Self { verb }
    }
}

impl ReadAt {
    const fn row(verb: &'static str, from: ReadFrom) -> Self {
        Self { verb, from }
    }

    pub(crate) const fn verb(&self) -> &'static str {
        self.verb
    }

    pub(crate) const fn from(&self) -> ReadFrom {
        self.from
    }
}

impl ReadAtOneOf {
    const fn row(verb: &'static str, from: &'static [ReadFrom]) -> Self {
        Self { verb, from }
    }

    pub(crate) const fn verb(&self) -> &'static str {
        self.verb
    }

    #[allow(
        dead_code,
        reason = "read by the tests that hold each word the command chooses to its row"
    )]
    pub(crate) const fn from(&self) -> &'static [ReadFrom] {
        self.from
    }
}

impl Unread {
    const fn row(verb: &'static str, why: &'static str) -> Self {
        Self { verb, why }
    }
}

impl ReadInPart {
    const fn row(verb: &'static str, why: &'static str) -> Self {
        Self { verb, why }
    }
}

changes! {
    ANNOTATE = Unread("annotate", "writes a file; nothing on a device to read");
    AUTHORING_CAPTURE_TAPS = Unread("authoring capture-taps", "writes a file");
    AUTHORING_CAPTURE_TREE = Unread("authoring capture-tree", "writes a file");
    AUTHORING_GENERATE = Unread("authoring generate", "writes a file");
    AUTHORING_PROPOSE = Unread("authoring propose", "writes a file");
    AUTHORING_SAMPLE_TREE = Unread("authoring sample-tree", "writes a file");
    CAPSULE_DOWN = Read("capsule down");
    CAPSULE_UP = Read("capsule up");
    CLEANUP = Read("cleanup");
    CLEAR = Read("clear");
    DOWN = Read("down");
    DRAG = Unread("drag", smix_input::unread::DRAG);
    FILL = Read("fill");
    HIDE_KEYBOARD = Read("hide-keyboard");
    HOVER = Unread("hover", "no platform reports what is hovered");
    LEASE_ACQUIRE = Read("lease acquire");
    LEASE_CLAIM = Read("lease claim");
    LEASE_MIGRATE = Read("lease migrate");
    LEASE_PRUNE = Read("lease prune");
    LEASE_RECONCILE = Read("lease reconcile");
    LEASE_RELEASE = Read("lease release");
    LEASE_RENEW = Read("lease renew");
    LEASE_SCOPE = Read("lease scope");
    LONG_PRESS = Read("long-press");
    MIGRATE = Unread("migrate", "a rewrite is checked by parsing it, not by reading a device");
    PINCH = Unread("pinch", "a zoom level is the app's own state");
    PRESS_KEY = ReadInPart("press-key", smix_input::unread::PRESS_KEY);
    RECORD_START = Read("record start");
    RECORD_STOP = Read("record stop");
    ROTATE_CROWN = Unread("rotate-crown", "a crown has no position to read");
    RUNNER_CYCLE = Read("runner cycle");
    RUNNER_DOWN = Read("runner down");
    RUNNER_INSTALL = Read("runner install");
    RUNNER_UNINSTALL = Read("runner uninstall");
    RUNNER_UP = Read("runner up");
    SCROLL = Read("scroll");
    SIM_ACCESSIBILITY = Read("sim accessibility");
    SIM_ALLOW_DESTRUCTIVE = Read("sim allow-destructive");
    SIM_BOOT = Read("sim boot");
    SIM_CLEAR_DATA = ReadInPart(
        "sim clear-data",
        "an app's data is not readable from outside on Android without run-as on a debuggable build; the iOS sandbox is read back"
    );
    SIM_CREATE = Read("sim create");
    SIM_DELETE = Read("sim delete");
    SIM_ERASE = Unread(
        "sim erase",
        "an erased simulator has nothing to compare against except its creation state, which simctl does not report"
    );
    SIM_EXEC = Unread("sim exec", "a passthrough cannot know what the verb changed");
    SIM_INSTALL = Read("sim install");
    SIM_KEYBOARD = ReadInPart(
        "sim keyboard",
        "a key press leaves nothing the host can read: what it moved or typed is the app's state; --full-access is read back"
    );
    SIM_KEYCHAIN_RESET = Unread(
        "sim keychain-reset",
        "a keychain is not readable from outside the app that wrote it"
    );
    SIM_LAUNCH = Read("sim launch");
    SIM_LOCALE = ReadAt("sim locale", ReadFrom::SettingsStore);
    SIM_LOCK = Read("sim lock");
    SIM_NAVIGATION = Read("sim navigation");
    SIM_NOTIFICATION_TAP = Read("sim notification tap");
    SIM_OPENURL = Unread(
        "sim openurl",
        "what a URL opens is the app's or the system's choice; on Android smix reports the app in front afterwards as after"
    );
    SIM_ORIENTATION = ReadAtOneOf(
        "sim orientation",
        &[ReadFrom::RunnerSetValue, ReadFrom::DevicectlDisplay]
    );
    SIM_PERMISSION = ReadAt("sim permission", ReadFrom::GrantRecord);
    SIM_POSTURE = ReadInPart(
        "sim posture",
        "open and half-open light the same panel, so on a device already unfolded neither can be read; closed, and any change of the lit panel, is read back"
    );
    SIM_PUSH = Unread(
        "sim push",
        "delivery to the app is the app's to show; smix reads that the payload was accepted"
    );
    SIM_REGISTER = Read("sim register");
    SIM_REPAIR = Read("sim repair");
    SIM_REVERSE = ReadAt("sim reverse", ReadFrom::ForwardList);
    SIM_REVOKE_DESTRUCTIVE = Read("sim revoke-destructive");
    SIM_SETTINGS = ReadAt("sim settings", ReadFrom::SettingsStore);
    SIM_SHUTDOWN = Read("sim shutdown");
    SIM_SPLIT = Read("sim split");
    SIM_STAY_AWAKE = ReadAt("sim stay-awake", ReadFrom::SettingsStore);
    SIM_TERMINATE = Read("sim terminate");
    SIM_UNINSTALL = Read("sim uninstall");
    SIM_UNREGISTER = Read("sim unregister");
    SIM_WAKE = Read("sim wake");
    SWIPE = Unread("swipe", smix_input::unread::SWIPE);
    SYSTEM_POPUP_ACTION = Read("system-popup-action");
    TAP = Read("tap");
    WINDOW_SIZE = ReadAt("window-size", ReadFrom::RunnerSetValue);
}
