use super::*;

/// A resource a holder opened on a device, and therefore owes a close.
///
/// Every variant carries what the graceful close needs, and every variant
/// that names a process carries its [`ProcIdentity`] so the executor can
/// confirm the pid is still that process before signalling it.
/// [`CleanupAction`] carries the identity onward — the executor cannot
/// forget what it was never given.
///
/// `#[non_exhaustive]` because this list has grown five times and will
/// grow again: a runner, a recording, a supervisor, an Android runner, a
/// forward, a boot row, and now a claim. Adding the claim cost a major
/// version on its own — the one thing an exhaustive public enum charges
/// for — so the charge is paid once here rather than again at the next
/// kind of thing a holder can open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[non_exhaustive]
pub enum Resource {
    /// An XCUITest runner session: the host-side `xcodebuild` process and
    /// the port its HTTP face answers on.
    #[serde(rename_all = "camelCase")]
    Runner {
        /// Port the runner's HTTP face answers on.
        port: u16,
        /// The host-side `xcodebuild` process.
        proc: ProcIdentity,
        /// The app the runner is bound to. `None` on a row written before
        /// this field existed, and on a runner started without `--app`.
        ///
        /// It is here because this row is the only record of the runner:
        /// the checkout used to hold a second one with the bundle in it,
        /// under one key per platform, and two runners in one checkout
        /// overwrote each other there.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bundle: Option<String>,
        /// Where `xcodebuild`'s output is going. The supervisor tails it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        log: Option<String>,
    },
    /// A `simctl io … recordVideo` child writing to `path`.
    #[serde(rename_all = "camelCase")]
    Recording {
        /// Where the video is being written.
        path: String,
        /// The `simctl io … recordVideo` child.
        proc: ProcIdentity,
    },
    /// The supervisor sidecar watching an iOS runner.
    ///
    /// Ordered ahead of the runner in a cleanup plan, and that is not a
    /// style choice: a live supervisor exists to bring a dead runner
    /// back, so stopping the runner first accomplishes nothing except
    /// giving the supervisor something to do.
    #[serde(rename_all = "camelCase")]
    Supervisor {
        /// The sidecar process.
        proc: ProcIdentity,
    },
    /// An Android instrumentation runner: the host-side process, the
    /// forwarded port, and the device it is bound to.
    #[serde(rename_all = "camelCase")]
    AndroidRunner {
        /// Forwarded port.
        port: u16,
        /// Device serial. Carried because every host-side call in the
        /// teardown must name it — an unpinned one reaches whatever is
        /// attached, which on a developer machine is often a phone.
        serial: String,
        /// Host-side process.
        proc: ProcIdentity,
        /// The app it was brought up for, so that a command finding it
        /// gone can say how to bring it back. `None` on a row written
        /// before this field existed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bundle: Option<String>,
    },
    /// A local port forwarded to a port on a physical device.
    ///
    /// Closed *after* the runner it serves, which is the opposite of the
    /// general reverse-of-opened rule: the runner's last few requests
    /// still need the pipe, and pulling it first turns an orderly
    /// teardown into a connection error.
    #[serde(rename_all = "camelCase")]
    PortForward {
        /// Port on the host.
        local_port: u16,
        /// Port on the device.
        device_port: u16,
        /// The process holding the listener open. A forwarder lives
        /// inside a process; when that process goes, so does it.
        proc: ProcIdentity,
    },
    /// A port on the device routed back to a port on this machine, so
    /// the app under test can reach a service running here.
    ///
    /// The mirror of [`Resource::PortForward`] in direction, and its
    /// opposite in shape: a forward lives inside a process, this lives
    /// in the adb server. `smix sim reverse` writes the row and exits,
    /// and the route stays open — which is why there is no
    /// [`ProcIdentity`] here to probe or signal. It is closed by naming
    /// it, or when the device goes away.
    ///
    /// Closed *after* the runner it serves, for the same reason the
    /// forward is: the app's last requests are still travelling
    /// through it while the runner comes down.
    #[serde(rename_all = "camelCase")]
    ReversePort {
        /// Port the app dials on the device. This identifies the route:
        /// it is what `adb reverse --remove` takes, and a device may
        /// have several open at once.
        device_port: u16,
        /// Port on this machine the route lands on.
        host_port: u16,
        /// Device serial. Carried for the same reason `AndroidRunner`
        /// carries it: every host-side call in the teardown must name
        /// the device, and an unpinned one reaches whatever is
        /// attached — on a developer machine, often a phone.
        serial: String,
    },
    /// The device is booted. `by_us` records whether this holder is the
    /// one that booted it.
    #[serde(rename_all = "camelCase")]
    Booted {
        /// True when this holder ran the boot. False when it found the
        /// device already up.
        by_us: bool,
    },
    /// This holder took responsibility for a device it did not boot.
    ///
    /// It grants driving ([`may_drive`]) and not switching off:
    /// [`may_shut_down`] does not read it, which is why it is a row of its
    /// own rather than a cheaper `by_us: true` — nothing may claim to have
    /// booted what it did not.
    #[serde(rename_all = "camelCase")]
    Claimed {
        /// RFC3339. When the claim was made — later than the lease's own
        /// `acquired_at` whenever a holder claims a device mid-session.
        at: String,
        /// Why a person took this device on. Written by `lease claim`,
        /// which asks for one; absent on claims made before it did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Which AVD this emulator ledger is about, and where its console
    /// is being written.
    ///
    /// An emulator's ledger is keyed by its serial, and the serial is a
    /// port: whichever AVD boots next into that port answers to it. With
    /// nothing but the serial, a ledger cannot tell "my device is gone"
    /// from "my device is still here" once somebody else's has taken the
    /// slot — which is the state a consumer's emulator and ours were in
    /// on 2026-09-23. The AVD name is the device's identity; this row is
    /// where the ledger keeps it.
    ///
    /// `console_log` is where the emulator's own stdout and stderr go when
    /// smix started it. They used to go to `/dev/null`, so an emulator
    /// that died left nothing behind — no crash report, an empty crash
    /// database, and no way to say afterwards whose it was or why.
    ///
    /// Nothing to close: it names a device, it opens nothing.
    #[serde(rename_all = "camelCase")]
    Emulator {
        /// The AVD name, as `adb emu avd name` reports it.
        avd: String,
        /// The file the emulator's console output was sent to, when smix
        /// started it. `None` when smix found it already running.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        console_log: Option<String>,
    },
    /// How the runner on a physical device was signed.
    ///
    /// A rebuild of the same runner (a cycle, a supervisor's restart) has
    /// to sign it the same way: another team, or the project's bundle ids
    /// where the device's runner has a prefix, is a different app to iOS,
    /// which refuses to install it over the one already there. The team
    /// may have been said on the command line and nowhere else, so the
    /// build writes it down beside the runner row.
    ///
    /// Nothing to close: it describes a build, it opens nothing.
    #[serde(rename_all = "camelCase")]
    RunnerBuild {
        /// The Apple developer team that signed the build.
        team: String,
        /// What the runner's bundle ids start with, when not the project's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bundle_prefix: Option<String>,
    },
    /// Settings a run changed with `setEnvironment`, each with its value
    /// before; see [`environment`].
    #[serde(rename_all = "camelCase")]
    Environment {
        /// Oldest first.
        changes: Vec<environment::EnvChange>,
    },
}

/// One ledger row: something this binary can name, or something it cannot.
///
/// The second case is not a defect to be tolerated, it is the normal
/// state of a machine with two versions of smix on it. `Resource` is
/// internally tagged and serde rejects a tag it has never heard of, so
/// before this existed a newer smix's row stopped an older one dead —
/// which is exactly what 7.0's claim row did to every 6.x on the same
/// machine.
///
/// Nothing 7.0 could write would have helped: 6.x's parser had already
/// shipped. The only place forward-compatibility can live is the
/// reader, and the only time it can be added is before the writer needs
/// it. That is what this is.
///
/// `Unnamed` keeps the row's whole object rather than just its tag,
/// because a reader that remembers the name and forgets the contents
/// has turned "I cannot read this" into "I destroyed this" the next
/// time it writes the file back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Row {
    /// A row this binary understands.
    Known(Resource),
    /// A row written by a smix that knows a kind this one does not.
    Unnamed(serde_json::Value),
}

impl From<Resource> for Row {
    fn from(r: Resource) -> Self {
        Row::Known(r)
    }
}

impl Row {
    /// The resource, when this binary can name it.
    #[must_use]
    pub fn known(&self) -> Option<&Resource> {
        match self {
            Row::Known(r) => Some(r),
            Row::Unnamed(_) => None,
        }
    }

    /// The row's `kind` when this binary cannot name it.
    #[must_use]
    pub fn unnamed_kind(&self) -> Option<&str> {
        match self {
            Row::Known(_) => None,
            Row::Unnamed(v) => Some(
                v.get("kind")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
            ),
        }
    }
}
