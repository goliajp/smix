//! Devices that have to be asked about before anything is sent to them.
//!
//! A phone's registration can be removed while a command drives it. The
//! command names the phone here once, with the question to ask; every tool
//! smix runs against a device asks it again before it starts one more
//! process, so no caller has to remember to.

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::OsStr;
use std::io;
use std::process::Command;
use std::sync::{Arc, Mutex};

/// Asked before a device is sent anything; the error says why it is not.
pub type Check = Arc<dyn Fn() -> Result<(), Arc<dyn Error + Send + Sync>> + Send + Sync>;

static ASKED: Mutex<BTreeMap<String, Check>> = Mutex::new(BTreeMap::new());

/// The device behind each port of this machine that a runner answers on.
static BEHIND: Mutex<BTreeMap<u16, String>> = Mutex::new(BTreeMap::new());

/// Why nothing was sent to a device; its words are the check's own.
#[derive(Debug, Clone)]
pub struct Refused(Arc<dyn Error + Send + Sync>);

impl Refused {
    /// The refusal `e` carries, when it is one of [`may_send`]'s.
    #[must_use]
    pub fn of(e: &io::Error) -> Option<&Self> {
        e.get_ref()?.downcast_ref()
    }

    /// What the check answered.
    #[must_use]
    pub fn why(&self) -> &(dyn Error + Send + Sync + 'static) {
        &*self.0
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl Error for Refused {}

/// From now on this process asks `check` before it sends `device` anything.
pub fn ask_before(device: &str, check: Check) {
    let mut asked = ASKED.lock().expect("nothing panics holding it");
    asked.insert(device.to_string(), check);
}

/// Whether `device` may be sent something now; a device nobody named to
/// [`ask_before`] may.
///
/// # Errors
///
/// The check's answer, which [`Refused::of`] gives back.
pub fn may_send(device: &str) -> io::Result<()> {
    allowed(device).map_err(|why| io::Error::new(io::ErrorKind::PermissionDenied, why))
}

/// [`may_send`], with the refusal itself as the error.
///
/// # Errors
///
/// The check's answer.
pub fn allowed(device: &str) -> Result<(), Refused> {
    let check = {
        let asked = ASKED.lock().expect("nothing panics holding it");
        asked.get(device).cloned()
    };
    // asked with the lock let go: the answer is read from a file
    check.map_or(Ok(()), |ask| ask()).map_err(Refused)
}

/// From now on a request to `port` is one to `device`, see [`may_ask`].
pub fn behind(port: u16, device: &str) {
    let mut behind = BEHIND.lock().expect("nothing panics holding it");
    behind.insert(port, device.to_string());
}

/// [`may_send`] for the device [`behind`] `port`, asked before a connection
/// to its runner is opened; a port nobody named may be asked.
///
/// # Errors
///
/// As [`may_send`].
pub fn may_ask(port: u16) -> io::Result<()> {
    let device = {
        let behind = BEHIND.lock().expect("nothing panics holding it");
        behind.get(&port).cloned()
    };
    device.map_or(Ok(()), |device| may_send(&device))
}

/// [`may_send`] for the device `command` names among its arguments.
///
/// # Errors
///
/// As [`may_send`].
pub fn may_run(command: &Command) -> io::Result<()> {
    command
        .get_args()
        .filter_map(OsStr::to_str)
        .try_for_each(may_send)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_command_that_names_the_device_is_refused_once_the_check_refuses() {
        let allowed = Arc::new(AtomicBool::new(true));
        let answer = Arc::clone(&allowed);
        let refusal = || -> Arc<dyn Error + Send + Sync> { Arc::from(Box::from("taken back")) };
        ask_before(
            "REACH-1",
            Arc::new(move || match answer.load(Ordering::SeqCst) {
                true => Ok(()),
                false => Err(refusal()),
            }),
        );
        let mut to_it = Command::new("a-tool");
        to_it.args(["-s", "REACH-1", "shell", "true"]);
        let mut to_another = Command::new("a-tool");
        to_another.args(["-s", "REACH-2", "shell", "true"]);
        assert!(may_run(&to_it).is_ok());
        behind(1, "REACH-1");
        behind(2, "REACH-2");
        assert!(may_ask(1).is_ok());

        allowed.store(false, Ordering::SeqCst);
        let e = may_run(&to_it).expect_err("the check refuses");
        assert_eq!(
            Refused::of(&e).expect("a refusal").to_string(),
            "taken back"
        );
        assert!(may_run(&to_another).is_ok());
        assert!(may_ask(1).is_err());
        assert!(may_ask(2).is_ok() && may_ask(3).is_ok());
        assert!(Refused::of(&io::Error::other("something else")).is_none());
    }
}
