//! Who holds a device, read so that "could not tell" stays its own answer.
//!
//! A holder is one of five things: this process (or one it descends
//! from), a process that has exited, a pid now reused by something else,
//! a live process that is somebody else's, or a process the table could
//! not answer for. The last one used to be folded into "exited", and a
//! teardown that cannot read a holder then ended a run it could not see.

use std::path::PathBuf;

use crate::ProcIdentity;
use crate::procinfo::{self, ProcUnreadable};
use crate::store::{self, LeaseDir};

mod caller;
pub mod end;
pub mod keeper;
mod me;
mod unread;
pub use caller::{Caller, answers_a_session, caller};
pub use me::identify_self;
pub use unread::{UnreadDevice, device_flag};

/// What the process table said about a pid, apart from the judgement
/// ("`ps` answered, so it is alive" was wrong: a `<defunct>` one answers).
#[derive(Debug, Clone)]
pub struct PsFacts {
    /// `lstart=` — the start time, which is what makes a pid an identity.
    pub started_at: String,
    /// `command=`.
    pub cmd: String,
    /// `state=` — `S`, `R`, `Z`, sometimes with flags after it.
    pub state: String,
}

/// Is there still a process there?
///
/// A zombie is not. It has exited; what is left is a row in the process
/// table waiting for its parent to collect the exit status, and it
/// answers with the start time of the process it used to be. On
/// 2026-08-11 that was enough to make a ledger report a live runner on a
/// device that had had none since 8 August.
///
/// Anything unrecognised reads as running. Reading an unfamiliar state
/// as dead would let the next command settle a live session; the cost of
/// the other direction is a wait.
#[must_use]
pub fn is_running(facts: &PsFacts) -> bool {
    !facts.state.starts_with('Z')
}

/// What a probe found at the holder's pid.
///
/// Two booleans rather than one `alive`, because the third case is real
/// and dangerous: the pid exists but belongs to something else now. The
/// correct responses differ — back off, or clean up while never
/// signalling that pid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HolderProbe {
    /// A process exists at the holder's pid.
    pub pid_exists: bool,
    /// Its start time matches the one recorded in the ledger.
    pub identity_matches: bool,
}

/// The live process at `pid`; `Ok(None)` for no process, a zombie
/// included.
pub fn identify_checked(pid: u32) -> Result<Option<ProcIdentity>, ProcUnreadable> {
    Ok(procinfo::facts(pid)?
        .filter(is_running)
        .map(|facts| ProcIdentity {
            pid,
            started_at: facts.started_at,
            cmd: redacted(&facts.cmd),
        }))
}

/// Is the recorded process still the one at that pid?
pub fn probe_checked(recorded: &ProcIdentity) -> Result<HolderProbe, ProcUnreadable> {
    Ok(match identify_checked(recorded.pid)? {
        None => HolderProbe {
            pid_exists: false,
            identity_matches: false,
        },
        Some(live) => HolderProbe {
            pid_exists: true,
            identity_matches: !recorded.started_at.is_empty()
                && live.started_at == recorded.started_at,
        },
    })
}

/// A command line as a ledger keeps and shows it: the values of `--env`
/// and `--child-env` (an app's environment, often an account and its
/// password) keep their names only, and `--unlock-pin` and, for `fill`,
/// `--text` and `--reads` (what is typed and what the field should read)
/// are left out. Ledgers are files any session on the machine reads, and
/// `smix status` prints them.
#[must_use]
pub fn redacted(cmd: &str) -> String {
    redacted_args(cmd.split(' '))
}

/// [`redacted`] for a command line still in its arguments: joined by
/// spaces, a value with a space in it is several words, and only its first
/// would be left out.
pub(crate) fn redacted_args<'a>(args: impl Iterator<Item = &'a str> + Clone) -> String {
    let fill = args.clone().any(|w| w == "fill");
    let named = |flag: &str| flag == "--env" || flag == "--child-env";
    let hidden =
        |flag: &str| flag == "--unlock-pin" || (fill && (flag == "--text" || flag == "--reads"));
    let name_of = |v: &str| {
        v.split_once('=')
            .map_or_else(|| "…".into(), |(k, _)| format!("{k}=…"))
    };
    let mut out: Vec<String> = Vec::new();
    // the word after a flag above: whether its name is kept
    let mut next = None::<bool>;
    for w in args {
        if let Some(keep_name) = next.take() {
            out.push(if keep_name { name_of(w) } else { "…".into() });
            continue;
        }
        // a whole command line in one argument (`sh -c '…'`): where a value
        // in it ends is for that shell to say, so the rest goes with it
        let cut = flags_of_values()
            .filter(|_| w.contains(' '))
            .filter(|f| named(f) || *f == "--unlock-pin" || w.contains("fill "))
            .filter_map(|f| {
                w.match_indices(f)
                    .map(|(at, _)| at + f.len())
                    .find(|after| w[*after..].starts_with([' ', '=']))
            })
            .min();
        // a flag with its value in one argument is the next branch's
        let is_one =
            flags_of_values().any(|f| w.strip_prefix(f).is_some_and(|v| v.starts_with('=')));
        if let Some(after) = cut.filter(|_| !is_one) {
            out.push(format!("{} …", &w[..after]));
            continue;
        }
        if let Some((flag, v)) = w.split_once('=').filter(|(f, _)| f.starts_with("--")) {
            if named(flag) {
                out.push(format!("{flag}={}", name_of(v)));
                continue;
            }
            if hidden(flag) {
                out.push(format!("{flag}=…"));
                continue;
            }
        }
        if named(w) {
            next = Some(true);
        } else if hidden(w) {
            next = Some(false);
        }
        out.push(w.into());
    }
    out.join(" ")
}

fn flags_of_values() -> impl Iterator<Item = &'static str> {
    ["--env", "--child-env", "--unlock-pin", "--text", "--reads"].into_iter()
}

/// Who a recorded holder is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HolderState {
    /// This process, or one it descends from.
    Ours,
    /// No process at the pid.
    Exited,
    /// A process at the pid that started at another time.
    PidReused,
    /// The recorded process, alive, and not this one.
    Foreign(ProcIdentity),
    /// The process table could not answer; the reason.
    Unverifiable(String),
}

/// [`state_of`], with the probe and the ancestry question handed in.
pub fn state_from(
    probe: Result<HolderProbe, ProcUnreadable>,
    recorded: &ProcIdentity,
    ours: impl FnOnce(u32) -> Result<bool, ProcUnreadable>,
) -> HolderState {
    let probe = match probe {
        Ok(p) => p,
        Err(e) => return HolderState::Unverifiable(e.0),
    };
    if !probe.pid_exists {
        return HolderState::Exited;
    }
    if !probe.identity_matches {
        return HolderState::PidReused;
    }
    match ours(recorded.pid) {
        Ok(true) => HolderState::Ours,
        Ok(false) => HolderState::Foreign(recorded.clone()),
        Err(e) => HolderState::Unverifiable(format!(
            "pid {} is alive, and whether it is this process or one it descends from \
             could not be read: {e}",
            recorded.pid
        )),
    }
}

/// Who `recorded` is now, read from the process table.
pub fn state_of(recorded: &ProcIdentity) -> HolderState {
    state_from(probe_checked(recorded), recorded, is_self_or_ancestor)
}

/// Is `pid` this process or one it descends from?
///
/// The shell running `smix runner down` may itself be the recorded
/// holder; refusing there would refuse the caller its own device.
fn is_self_or_ancestor(pid: u32) -> Result<bool, ProcUnreadable> {
    let mut cur = std::process::id();
    for _ in 0..32 {
        if cur == pid {
            return Ok(true);
        }
        match procinfo::parent(cur)? {
            Some(parent) if parent > 1 => cur = parent,
            _ => return Ok(false),
        }
    }
    Ok(false)
}

/// A device whose holder could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HolderUnreadable {
    /// The device, or the port it was looked up by.
    pub device: UnreadDevice,
    /// Why it could not be read.
    pub why: String,
    /// The ledger that was being read, when one was found.
    pub ledger: Option<PathBuf>,
    /// The holder's pid, when the ledger named one.
    pub pid: Option<u32>,
}

impl std::fmt::Display for HolderUnreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cannot tell who holds {}: {}", self.device, self.why)
    }
}

impl HolderUnreadable {
    /// The sentence `verb` stops with.
    #[must_use]
    pub fn refusal(&self, verb: &str) -> String {
        self.refusal_to(caller(), verb)
    }

    /// [`Self::refusal`] as `caller` is told it.
    #[must_use]
    pub fn refusal_to(&self, caller: Caller, verb: &str) -> String {
        let mut check = vec![self.device.status_command()];
        if let Some(path) = &self.ledger {
            check.push(format!(
                "cat {}",
                unread::typed(&path.display().to_string())
            ));
        }
        if let Some(pid) = self.pid {
            check.push(format!("ps -o pid,lstart,command -p {pid}"));
        }
        let take_over = match caller {
            Caller::Person => {
                ", and `--take-over` does not cover this case: it replaces a holder that could be \
                 read"
            }
            Caller::Session => "",
        };
        format!(
            "{verb} stopped: cannot tell who holds {} — {}. Not being able to read \
             the holder is not the same as nobody holding the device, so nothing \
             was ended{take_over}. Check by hand: `{}`.",
            self.device,
            self.why.trim_end_matches('.'),
            check.join("`, `")
        )
    }
}

/// The live holder of `device` that is somebody else; `Ok(None)` when
/// nobody is, or the holder is this process, has exited, or its pid was
/// reused.
pub fn foreign_holder(
    dir: &LeaseDir,
    device: &str,
) -> Result<Option<ProcIdentity>, HolderUnreadable> {
    let unreadable = |why: String, pid| HolderUnreadable {
        device: device.into(),
        why,
        ledger: store::lease_path(dir, device).ok(),
        pid,
    };
    let lease = match store::read(dir, device) {
        Ok(Some(lease)) => lease,
        Ok(None) => return Ok(None),
        Err(e) => return Err(unreadable(e.to_string(), None)),
    };
    match state_of(&lease.holder) {
        HolderState::Ours | HolderState::Exited | HolderState::PidReused => Ok(None),
        HolderState::Foreign(p) => Ok(Some(p)),
        HolderState::Unverifiable(why) => Err(unreadable(why, Some(lease.holder.pid))),
    }
}

/// Why an action that would end somebody's run may not go ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The holder could not be read.
    Unreadable(HolderUnreadable),
    /// A live process that is not this one holds the device.
    Foreign(ProcIdentity),
}

/// May an action that ends whatever runs on the device go ahead?
///
/// `take_over` replaces a holder that was read; a holder that could not
/// be read is refused with or without it.
pub fn may_end(
    read: Result<Option<ProcIdentity>, HolderUnreadable>,
    take_over: bool,
) -> Result<(), Refusal> {
    match read {
        Err(u) => Err(Refusal::Unreadable(u)),
        Ok(Some(_)) if take_over => Ok(()),
        Ok(Some(holder)) => Err(Refusal::Foreign(holder)),
        Ok(None) => Ok(()),
    }
}
