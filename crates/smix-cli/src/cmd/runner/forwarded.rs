//! `runner forward`: a phone's port on this machine, until the phone is not
//! registered any more.

use std::sync::Arc;

use smix_sdk::Cause;
use smix_target::Phone;
use smix_target::registration::{ASKED_EVERY, left_on};
use smix_usbmux::forward::{Connector, forward_with};

use crate::error::CliError;

/// Carry `port` to `udid` until the phone may not be reached.
///
/// The forward lives for as long as this process does, which is the reason
/// the command exists: a listener in the `runner up` process would die with
/// it.
///
/// # Errors
///
/// Always: it could not listen, or why the phone may not be reached.
pub(super) fn until_unregistered(
    connector: Arc<dyn Connector>,
    udid: &str,
    port: u16,
    listening: impl FnOnce(u16),
) -> Result<std::convert::Infallible, CliError> {
    let phone = Phone::of(udid);
    let asked = phone.clone();
    let may_reach = move || asked.still_registered().map_err(|why| why.to_string());
    let forward = forward_with(connector, port, Arc::new(may_reach))
        .map_err(|e| CliError::host(format!("bind 127.0.0.1:{port}: {e}")))?;
    let local = forward.local_port();
    listening(local);
    let why = forward.until_refused(ASKED_EVERY);
    let cause = phone
        .still_registered()
        .map_or_else(|e| e.cause(), |()| Cause::Flow);
    let left = left_on(udid, port, &[]);
    Err(CliError::said(
        cause,
        format!("runner forward: {why}\nThe forward on port {local} was closed. {left}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_usbmux::UsbmuxError;
    use smix_usbmux::forward::ReadWrite;
    use std::io::Read;
    use std::net::TcpStream;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// No machine's registry has this one.
    const PHONE: &str = "00000000-0000000000F0F0F0";

    struct Counted(Arc<AtomicUsize>);

    impl Connector for Counted {
        fn open(&self) -> Result<Box<dyn ReadWrite>, UsbmuxError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(UsbmuxError::NoDaemon)
        }
    }

    #[test]
    fn a_connection_for_an_unregistered_phone_ends_the_command_and_is_not_carried() {
        let opened = Arc::new(AtomicUsize::new(0));
        let ended = until_unregistered(Arc::new(Counted(Arc::clone(&opened))), PHONE, 0, |port| {
            std::thread::spawn(move || {
                let mut s = TcpStream::connect(("127.0.0.1", port)).expect("it listens");
                let _ = s.read(&mut [0u8; 1]);
            });
        });
        let Err(why) = ended;
        let said = why.to_string();
        assert!(said.contains("nothing more was sent to it"), "{said}");
        assert!(said.contains("was closed"), "{said}");
        assert!(
            said.contains(&format!("smix runner down --device {PHONE}")),
            "{said}"
        );
        assert_eq!(opened.load(Ordering::SeqCst), 0);
    }
}
