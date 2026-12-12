//! Reading a change back: every setting is read until each one asked for
//! reads as asked, or has stopped on another value.

use std::collections::BTreeMap;

use smix_simctl::SimctlClient;

use super::hardware_keyboard;
use super::key::{Key, Platform, Value};
use crate::outcome::looked;

/// Every setting as it reads once `asked` was set over `now`, beside which
/// reading the hardware keyboard said `was`; what reading it said after
/// the change, and each setting asked for that does not read as asked.
pub(super) async fn read_back(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
    asked: &[(Key, Value)],
    (now, was): (&BTreeMap<Key, Value>, &hardware_keyboard::KeyboardRead),
) -> Result<
    (
        BTreeMap<Key, Value>,
        hardware_keyboard::KeyboardRead,
        Vec<String>,
    ),
    crate::CliError,
> {
    // a setting the device takes a moment to show is read until it shows;
    // one the device rounds comes to rest on another value, and two looks
    // in a row reading that value are the answer
    type Read = (BTreeMap<Key, Value>, hardware_keyboard::KeyboardRead);
    let agree = |a: Option<&Value>, b: Option<&Value>| match (a, b) {
        (Some(a), Some(b)) => a.agrees(b),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    };
    // the keyboard is compared as the device reports it: this machine's
    // record only shapes the sentence, and a device that still reports a
    // keyboard set off, or none set on, has not caught up yet; the record
    // stands in only where the device was not read
    let seen = |after: &BTreeMap<Key, Value>,
                keyboard: &hardware_keyboard::KeyboardRead,
                k: Key|
     -> Option<Value> {
        (k == Key::HardwareKeyboard)
            .then_some(keyboard.reported)
            .flatten()
            .map(Value::Bool)
            .or_else(|| after.get(&k).cloned())
    };
    // a setting not read does not read otherwise and ends the looking: an
    // unread value is said by `missed_words`, not waited for
    let none_reads_otherwise = |(after, keyboard): &Read| {
        let reads_otherwise = |(k, want): &(Key, Value)| {
            seen(after, keyboard, *k).is_some_and(|got| !want.agrees(&got))
        };
        !asked.iter().any(reads_otherwise)
    };
    // only a setting that does not read as asked can still be on its way;
    // the keyboard is compared as it was before the change the same way,
    // so one already unknown before it is on its way as well
    let as_before = |(after, keyboard): &Read| {
        asked.iter().any(|(k, want)| {
            let got = seen(after, keyboard, *k);
            !got.as_ref().is_some_and(|got| want.agrees(got))
                && agree(seen(now, was, *k).as_ref(), got.as_ref())
        })
    };
    let same = |(a, ka): &Read, (b, kb): &Read| {
        asked
            .iter()
            .all(|(k, _)| agree(seen(a, ka, *k).as_ref(), seen(b, kb, *k).as_ref()))
    };
    let ((after, keyboard), ended) = looked::until_settled(
        || super::read(simctl, platform, id),
        none_reads_otherwise,
        as_before,
        same,
    )
    .await?;
    let missed = asked
        .iter()
        .filter_map(|(k, want)| missed_words(*k, want, after.get(k), &keyboard, ended))
        .collect();
    Ok((after, keyboard, missed))
}

/// What a change says of a setting that does not read as asked, as the
/// looking `ended`; `None` where it does. The hardware keyboard reads as asked only when the
/// device was read and agrees: `keyboard` is what its read said besides.
pub(super) fn missed_words(
    key: Key,
    want: &Value,
    read: Option<&Value>,
    keyboard: &hardware_keyboard::KeyboardRead,
    ended: looked::Ended,
) -> Option<String> {
    let asked = format!("{} was set to {}", key.name(), want.words());
    let (unread, note, reported) = if key == Key::HardwareKeyboard {
        (
            keyboard.unread.as_deref(),
            keyboard.note.as_deref(),
            keyboard.reported,
        )
    } else {
        (None, None, None)
    };
    if want == &Value::Bool(false) && reported == Some(true) {
        // the record was cleared with the switch; the device has not let go
        return Some(looked::as_it_ended(
            ended,
            format_args!("{asked} and the device still reports one connected,"),
        ));
    }
    match (read, unread, note) {
        (Some(got), _, None) if want.agrees(got) => None,
        (Some(got), _, Some(note)) if want.agrees(got) => Some(format!("{asked}, and {note}")),
        (Some(_), _, Some(note)) => Some(looked::as_it_ended(
            ended,
            format_args!("{asked}, and {note},"),
        )),
        (Some(got), _, None) => Some(looked::as_it_ended(
            ended,
            format_args!("{asked} and reads {},", got.words()),
        )),
        // what the device reports was read, and looked at until it settled
        (None, Some(why), _) if reported.is_some() => Some(looked::as_it_ended(
            ended,
            format_args!("{asked} and was not read back: {why},"),
        )),
        (None, Some(why), _) => Some(format!("{asked} and was not read back: {why}")),
        (None, None, _) => Some(format!("{asked} and reads nothing")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::looked::Ended;

    /// A keyboard asked on that came to rest off, with what the device
    /// said beside it: the note and the two looks both in the sentence.
    /// Judged here, not driven end to end: the command writes the keyboard
    /// down as set on before it reads back, so no read after a change to on
    /// finds the record off as this one does.
    /// The guide: "Two reads in a row of the same other value are the
    /// answer, and `why` says `<setting> was set to <value> and reads
    /// <read>, and read the same at two looks in a row`".
    #[test]
    fn a_keyboard_that_came_to_rest_otherwise_says_its_note_and_the_two_looks() {
        let (off, noted) = hardware_keyboard::said("U", Ok(false), Ok(true));
        let note = noted
            .note
            .clone()
            .expect("the device reports a keyboard smix did not set");
        let on = Value::Bool(true);
        assert_eq!(
            missed_words(
                Key::HardwareKeyboard,
                &on,
                off.map(Value::Bool).as_ref(),
                &noted,
                Ended::Settled
            ),
            Some(format!(
                "hardware-keyboard was set to on, and {note}, and read the same at two looks \
                 in a row"
            ))
        );
    }

    /// "A change (… `sim settings hardware-keyboard=on` …) is `verified:
    /// false` and its `why` carries the sentence": the keyboard set on
    /// through smix, its recorded runner refusing the connection, and the
    /// result built from what that read came to. Judged on the functions
    /// the command runs, not driven end to end: on a Mac the port nobody
    /// listens on is given back (see `nobody_listens`), the fake runner of
    /// a test beside this one can take it, and a command reads the runner
    /// at every look for up to 3 s, where this reads it once at once.
    #[tokio::test]
    async fn a_keyboard_set_on_beside_a_runner_that_does_not_answer_is_unverified() {
        use hardware_keyboard::{Asked, connected, said};
        use smix_runner_client::{Focus, HttpRunnerClient};
        let (_held, port) = nobody_listens();
        let e = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"))
            .keyboard_state(Focus::Skip)
            .await
            .expect_err("nothing listens there");
        let (on, keyboard) = said("U", Ok(true), connected("U", Asked::Runner(port, Err(e))));
        let on = on.map(Value::Bool);
        let want = Value::Bool(true);
        let missed: Vec<String> = missed_words(
            Key::HardwareKeyboard,
            &want,
            on.as_ref(),
            &keyboard,
            Ended::Bound,
        )
        .into_iter()
        .collect();
        let after: BTreeMap<Key, Value> =
            on.map(|v| (Key::HardwareKeyboard, v)).into_iter().collect();
        let device = crate::outcome::Device {
            id: "U".into(),
            kind: smix_simctl::registry::DeviceKind::Simulator,
        };
        let result = super::super::result::changed(device, &BTreeMap::new(), &after, None, &missed);
        let said = serde_json::to_value(&result).expect("a result serializes");
        assert_eq!(said["ok"], true, "{said}");
        assert_eq!(said["verified"], false, "{said}");
        assert_eq!(
            said["why"],
            format!(
                "hardware-keyboard was set to on and was not read back: the runner recorded on \
                 port {port} could not be reached, so whether a hardware keyboard is connected was not \
                 read"
            ),
            "{said}"
        );
    }

    /// A loopback port bound by a socket that never listens. A port bound
    /// to 0 and given back goes to the next `bind` to port 0, which is how
    /// the fake runners of the tests beside this one bind; Linux refuses a
    /// connection to a bound socket that does not listen, so there the
    /// socket is kept for as long as the returned value lives. A Mac lets
    /// such a connection time out, so there the port is given back
    fn nobody_listens() -> (Option<std::os::fd::OwnedFd>, u16) {
        use std::os::fd::{FromRawFd, OwnedFd};
        let size = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
        // SAFETY: `sockaddr_in` is plain data, valid when zeroed, and the calls
        // read or fill exactly `size` bytes of it
        unsafe {
            let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
            assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
            let bound = OwnedFd::from_raw_fd(fd);
            let mut addr: libc::sockaddr_in = std::mem::zeroed();
            addr.sin_family = libc::AF_INET as libc::sa_family_t;
            addr.sin_addr.s_addr = u32::from(std::net::Ipv4Addr::LOCALHOST).to_be();
            let at = std::ptr::addr_of_mut!(addr).cast::<libc::sockaddr>();
            let bind = libc::bind(fd, at, size);
            assert_eq!(bind, 0, "bind: {}", std::io::Error::last_os_error());
            let mut len = size;
            let named = libc::getsockname(fd, at, &mut len);
            assert_eq!(named, 0, "getsockname: {}", std::io::Error::last_os_error());
            let port = u16::from_be(addr.sin_port);
            let held = cfg!(target_os = "linux").then_some(bound);
            (held, port)
        }
    }
}
