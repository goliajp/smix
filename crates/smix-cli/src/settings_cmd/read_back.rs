//! Reading a change back: every setting is read until each one asked for
//! reads as asked, or has stopped on another value.

use std::collections::BTreeMap;

use serde_json::json;
use smix_driver::looked::{Unverified, as_it_ended};
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::SimctlClient;

use super::hardware_keyboard;
use super::key::{Key, Platform, Value};
use super::miss::Miss;
use crate::outcome::looked::{self, AtDeadline};

type Read = (BTreeMap<Key, Value>, hardware_keyboard::KeyboardRead);

/// Every setting as it reads once `asked` was set over `now`, beside which
/// reading the hardware keyboard said `was`; what reading it said after
/// the change, each setting asked for that does not read as asked, and how
/// long the looking took.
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
        Vec<Miss>,
        std::time::Duration,
    ),
    crate::CliError,
> {
    // a setting the device takes a moment to show is read until it shows;
    // one the device rounds comes to rest on another value, and two looks
    // in a row reading that value are the answer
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
    // unread value is said by `miss_of`, not waited for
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
    let looked::Looked {
        read: ((after, keyboard), ended),
        previous,
        took,
    } = looked::until_settled(
        || super::read(simctl, platform, id),
        none_reads_otherwise,
        as_before,
        same,
    )
    .await?;
    let missed = misses_of(asked, (&after, &keyboard), previous.as_ref(), ended);
    Ok((after, keyboard, missed, took))
}

fn misses_of(
    asked: &[(Key, Value)],
    (after, keyboard): (&BTreeMap<Key, Value>, &hardware_keyboard::KeyboardRead),
    previous: Option<&Read>,
    ended: looked::Ended,
) -> Vec<Miss> {
    asked
        .iter()
        .filter_map(|(key, want)| {
            let last = Look::of(*key, after, keyboard);
            let previous = previous.map(|(after, keyboard)| Look::of(*key, after, keyboard));
            miss_of(*key, want, &last, previous.as_ref(), ended)
        })
        .collect()
}

/// One setting at one look: its value as read, and for the hardware
/// keyboard what its read said besides.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Look<'a> {
    pub(crate) read: Option<&'a Value>,
    pub(crate) keyboard: &'a hardware_keyboard::KeyboardRead,
}

impl<'a> Look<'a> {
    fn of(
        key: Key,
        after: &'a BTreeMap<Key, Value>,
        keyboard: &'a hardware_keyboard::KeyboardRead,
    ) -> Self {
        Self {
            read: after.get(&key),
            keyboard,
        }
    }

    /// The smix side and the device side of the keyboard in one value.
    fn set_and_reported(&self) -> ReadValue {
        ReadValue::of(json!({
            "set": self.read.map(Value::json), "reported": self.keyboard.reported,
        }))
    }
}

/// What a change says of a setting that does not read as asked, as the
/// looking `ended`; `None` where it does. Each setting is held by its own
/// last two looks, whatever the others did. The hardware keyboard reads as
/// asked only when the device was read and agrees.
pub(crate) fn miss_of(
    key: Key,
    want: &Value,
    last: &Look<'_>,
    previous: Option<&Look<'_>>,
    ended: looked::Ended,
) -> Option<Miss> {
    let asked = format!("{} was set to {}", key.name(), want.words());
    let read_so = |said: String| as_it_ended(ended, format_args!("{said},"));
    let is_keyboard = key == Key::HardwareKeyboard;
    let reported = last.keyboard.reported.filter(|_| is_keyboard);
    let unread = last.keyboard.unread.as_deref().filter(|_| is_keyboard);
    let note = last.keyboard.note.as_deref().filter(|_| is_keyboard);
    if let (Some(told), true) = (reported, want == &Value::Bool(false))
        && told
    {
        // the record was cleared with the switch; the device has not let go
        let words = format!("{asked} and the device still reports one connected");
        let not = as_reported((last, previous), ended, &words, read_so);
        return Some(Miss::of(key, want, not));
    }
    let not = match (last.read, unread, note) {
        (Some(got), _, None) if want.agrees(got) => return None,
        (Some(got), _, Some(note)) if want.agrees(got) => {
            let words = format!("{asked}, and {note}");
            if reported.is_some() {
                as_reported((last, previous), ended, &words, |said| said)
            } else {
                Unverified::unread(words)
            }
        }
        (Some(got), _, note) => {
            let before = previous.and_then(|look| look.read);
            Unverified::as_it_ended(
                (ended, (got, before)),
                Cause::Device,
                |read| ReadValue::of(read.json()),
                |at| {
                    let read = match at {
                        AtDeadline::Same | AtDeadline::OneLook => got.words(),
                        AtDeadline::Changed(older) => {
                            looked::at_two_looks(older.words(), got.words())
                        }
                    };
                    match (note, at) {
                        (Some(note), AtDeadline::Same | AtDeadline::OneLook) => {
                            format!("{asked}, and {note},")
                        }
                        (Some(note), AtDeadline::Changed(_)) => {
                            format!("{asked} and reads {read}, and {note},")
                        }
                        (None, _) => format!("{asked} and reads {read},"),
                    }
                },
                |a, b| a.agrees(b),
            )
        }
        // what the device reports was read, and looked at until it settled
        (None, Some(why), _) if reported.is_some() => {
            let words = format!("{asked} and was not read back: {why}");
            as_reported((last, previous), ended, &words, read_so)
        }
        (None, Some(why), _) => Unverified::unread(format!("{asked} and was not read back: {why}")),
        (None, None, _) => Unverified::unread(format!("{asked} and reads nothing")),
    };
    Some(Miss::of(key, want, not))
}

/// What the device reported of a keyboard, held against its report at the
/// look before: `words` says what was read and `say` how the looking ended.
fn as_reported(
    (last, previous): (&Look<'_>, Option<&Look<'_>>),
    ended: looked::Ended,
    words: &str,
    say: impl Fn(String) -> String,
) -> Unverified {
    let connected = |look: &Look<'_>| match look.keyboard.reported {
        Some(true) => "one connected",
        Some(false) => "none connected",
        None => "nothing",
    };
    match ended {
        looked::Ended::Settled | looked::Ended::Answered => Unverified::differs(
            Cause::Device,
            last.set_and_reported(),
            say(words.to_owned()),
        ),
        looked::Ended::Bound => Unverified::at_the_deadline(
            (
                last,
                previous.filter(|look| look.keyboard.reported.is_some()),
            ),
            Cause::Device,
            Look::set_and_reported,
            |at| {
                say(match at {
                    AtDeadline::Same | AtDeadline::OneLook => words.to_owned(),
                    AtDeadline::Changed(older) => format!(
                        "{words}, and the device reported {}",
                        looked::at_two_looks(connected(older), connected(last))
                    ),
                })
            },
            |a, b| a.keyboard.reported == b.keyboard.reported,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::looked::Ended;
    use smix_runner_wire::ReadOutcome;

    #[test]
    fn each_kind_of_setting_miss_keeps_the_value_and_the_existing_words() {
        let on = Value::Bool(true);
        let off = Value::Bool(false);
        let base = hardware_keyboard::KeyboardRead::default();
        fn at_rest(
            want: &Value,
            read: Option<&Value>,
            keyboard: &hardware_keyboard::KeyboardRead,
            ended: Ended,
        ) -> Option<Miss> {
            let look = Look { read, keyboard };
            miss_of(Key::HardwareKeyboard, want, &look, Some(&look), ended)
        }
        assert!(at_rest(&on, Some(&on), &base, Ended::Settled).is_none());

        let reported = hardware_keyboard::KeyboardRead {
            note: Some("a note".into()),
            reported: Some(false),
            ..Default::default()
        };
        let noted = hardware_keyboard::KeyboardRead {
            note: Some("a note".into()),
            ..Default::default()
        };
        let read_failed = hardware_keyboard::KeyboardRead {
            unread: Some("no runner".into()),
            ..Default::default()
        };
        let reported_without_set = hardware_keyboard::KeyboardRead {
            reported: Some(false),
            unread: Some("no runner".into()),
            ..Default::default()
        };
        let reported_connected = hardware_keyboard::KeyboardRead {
            reported: Some(true),
            ..Default::default()
        };
        let check =
            |want: &Value, got, state, ended, words: &str, expected: Option<serde_json::Value>| {
                let miss = at_rest(want, got, state, ended).expect("a setting miss");
                assert_eq!(miss.why(), words);
                assert!(format!("{miss:?}").contains("setting: Some(HardwareKeyboard)"));
                assert!(format!("{miss:?}").contains(&format!("asked: Some({want:?})")));
                let outcome = if expected.is_some() {
                    ReadOutcome::Differs
                } else {
                    ReadOutcome::Unread
                };
                assert_eq!(miss.not().read_outcome(), outcome);
                assert_eq!(miss.not().whose(), expected.as_ref().map(|_| Cause::Device));
                assert_eq!(miss.not().read().map(ReadValue::json), expected.as_ref());
            };
        check(
            &on,
            Some(&on),
            &reported,
            Ended::Settled,
            "hardware-keyboard was set to on, and a note",
            Some(json!({"set": true, "reported": false})),
        );
        check(
            &on,
            Some(&on),
            &noted,
            Ended::Settled,
            "hardware-keyboard was set to on, and a note",
            None,
        );
        check(
            &on,
            None,
            &read_failed,
            Ended::Settled,
            "hardware-keyboard was set to on and was not read back: no runner",
            None,
        );
        check(
            &on,
            None,
            &base,
            Ended::Settled,
            "hardware-keyboard was set to on and reads nothing",
            None,
        );
        for (ended, suffix) in [
            (Ended::Settled, " and read the same at two looks in a row"),
            (Ended::Bound, " after looking until the 3 s bound"),
        ] {
            check(
                &on,
                Some(&off),
                &reported,
                ended,
                &format!("hardware-keyboard was set to on, and a note,{suffix}"),
                Some(json!(false)),
            );
            check(
                &on,
                Some(&off),
                &base,
                ended,
                &format!("hardware-keyboard was set to on and reads off,{suffix}"),
                Some(json!(false)),
            );
            check(
                &on,
                None,
                &reported_without_set,
                ended,
                &format!(
                    "hardware-keyboard was set to on and was not read back: no runner,{suffix}"
                ),
                Some(json!({"set": null, "reported": false})),
            );
            check(
                &off,
                Some(&off),
                &reported_connected,
                ended,
                &format!(
                    "hardware-keyboard was set to off and the device still reports one connected,{suffix}"
                ),
                Some(json!({"set": false, "reported": true})),
            );
        }
    }

    #[test]
    fn misses_follow_the_order_the_settings_were_asked_for() {
        let dark = (Key::Appearance, Value::Text("dark".into()));
        let japanese = (Key::Language, Value::Text("ja".into()));
        let after = BTreeMap::from([
            (Key::Appearance, Value::Text("light".into())),
            (Key::Language, Value::Text("en".into())),
        ]);
        let keyboard = hardware_keyboard::KeyboardRead::default();
        for (asked, names) in [
            ([dark.clone(), japanese.clone()], ["appearance", "language"]),
            ([japanese, dark], ["language", "appearance"]),
        ] {
            let misses = misses_of(&asked, (&after, &keyboard), None, Ended::Settled);
            assert_eq!(misses.len(), names.len());
            for (miss, name) in misses.iter().zip(names) {
                assert!(miss.why().starts_with(name), "{}", miss.why());
            }
        }
    }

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
        let off = off.map(Value::Bool);
        let look = Look {
            read: off.as_ref(),
            keyboard: &noted,
        };
        assert_eq!(
            miss_of(
                Key::HardwareKeyboard,
                &on,
                &look,
                Some(&look),
                Ended::Settled
            )
            .map(|miss| miss.why().to_owned()),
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
        let look = Look {
            read: on.as_ref(),
            keyboard: &keyboard,
        };
        let missed: Vec<Miss> = miss_of(
            Key::HardwareKeyboard,
            &want,
            &look,
            Some(&look),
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

    /// One setting at the last look and at the one before it.
    fn held_at_the_bound(key: Key, want: &Value, last: &Value, previous: Option<&Value>) -> Miss {
        let keyboard = hardware_keyboard::KeyboardRead::default();
        let look = |read| Look {
            read,
            keyboard: &keyboard,
        };
        let before = previous.map(|read| look(Some(read)));
        miss_of(key, want, &look(Some(last)), before.as_ref(), Ended::Bound).expect("a miss")
    }

    /// A setting that stays wrong fails although another beside it was still
    /// changing: each is held by its own two looks.
    #[test]
    fn a_stable_miss_differs_while_a_changing_one_beside_it_gives_both_reads() {
        let text = |v: &str| Value::Text(v.into());
        let asked = [(Key::Appearance, text("dark")), (Key::Language, text("ja"))];
        let read = |language: &str| {
            BTreeMap::from([
                (Key::Appearance, text("light")),
                (Key::Language, text(language)),
            ])
        };
        let keyboard = hardware_keyboard::KeyboardRead::default();
        let before = (read("fr"), keyboard.clone());
        let after = read("en");
        let misses = misses_of(&asked, (&after, &keyboard), Some(&before), Ended::Bound);
        let [appearance, language] = misses.as_slice() else {
            panic!("two misses: {misses:?}")
        };
        assert_eq!(appearance.not().read(), Some(&ReadValue::word("light")));
        assert_eq!(appearance.not().last_reads(), None);
        assert_eq!(
            language.not().last_reads(),
            Some(&["fr", "en"].map(ReadValue::word))
        );
        assert!(
            language
                .why()
                .contains("reads fr at one look and en at the next"),
            "{}",
            language.why()
        );
        let verified = super::super::result::read_as_asked(&after, &misses);
        assert_eq!(verified.read_outcome(), ReadOutcome::Differs);
        assert_eq!(verified.last_reads(), None);
    }

    /// A look that did not read the setting is no other value of it.
    #[test]
    fn a_setting_read_at_the_last_look_only_is_not_called_changed() {
        let (dark, light) = (Value::Text("dark".into()), Value::Text("light".into()));
        let miss = held_at_the_bound(Key::Appearance, &dark, &light, None);
        assert_eq!((miss.not().whose(), miss.not().last_reads()), (None, None));
        let after = BTreeMap::from([(Key::Appearance, light)]);
        let keyboard = hardware_keyboard::KeyboardRead::default();
        let unread = (BTreeMap::new(), keyboard.clone());
        let asked = [(Key::Appearance, dark)];
        let misses = misses_of(&asked, (&after, &keyboard), Some(&unread), Ended::Bound);
        assert_eq!(misses.len(), 1);
        assert_eq!(
            (misses[0].not().whose(), misses[0].not().last_reads()),
            (None, None)
        );
    }

    /// The four ways a hardware keyboard misses are held by what the device
    /// reported at the last two looks, and print both sides.
    #[test]
    fn a_keyboard_reported_two_ways_at_the_last_two_looks_is_still_changing() {
        let (on, off) = (Value::Bool(true), Value::Bool(false));
        let state = |reported| hardware_keyboard::KeyboardRead {
            note: Some("a note".into()),
            reported,
            ..Default::default()
        };
        let unread = |reported| hardware_keyboard::KeyboardRead {
            unread: Some("no runner".into()),
            reported,
            ..Default::default()
        };
        let mut checked = 0;
        for (want, set, last, older) in [
            (&off, Some(&off), state(Some(true)), state(Some(false))),
            (&on, Some(&on), state(Some(false)), state(Some(true))),
            (&on, None, unread(Some(false)), unread(Some(true))),
        ] {
            let at = |keyboard| Look {
                read: set,
                keyboard,
            };
            let miss = |before: Option<&Look<'_>>| {
                miss_of(
                    Key::HardwareKeyboard,
                    want,
                    &at(&last),
                    before,
                    Ended::Bound,
                )
                .expect("a miss")
            };
            let value = |reported| {
                ReadValue::of(json!({"set": set.map(Value::json), "reported": reported}))
            };
            let same = miss(Some(&at(&last)));
            assert_eq!(same.not().read(), Some(&value(last.reported)), "{same:?}");
            let changing = miss(Some(&at(&older)));
            assert_eq!(
                changing.not().last_reads(),
                Some(&[value(older.reported), value(last.reported)]),
                "{changing:?}"
            );
            for silent in [None, Some(&at(&state(None)))] {
                let once = miss(silent);
                assert_eq!((once.not().whose(), once.not().last_reads()), (None, None));
            }
            checked += 1;
        }
        assert_eq!(checked, 3);
    }

    /// The change as `sim settings` prints it.
    #[test]
    fn sim_settings_reads_the_same_other_value_at_its_last_two_looks() {
        let (dark, light) = (Value::Text("dark".into()), Value::Text("light".into()));
        let miss = held_at_the_bound(Key::Appearance, &dark, &light, Some(&light));
        assert_eq!(miss.not().read(), Some(&ReadValue::word("light")));
        let after = BTreeMap::from([(Key::Appearance, light)]);
        let device = crate::outcome::held::devices().remove(0);
        let result = super::super::result::changed(device, &BTreeMap::new(), &after, None, &[miss]);
        let said = serde_json::to_value(&result).expect("a result serializes");
        assert_eq!(said["readOutcome"], "differs", "{said}");
        assert!(said.get("lastReads").is_none(), "{said}");
    }

    #[test]
    fn a_setting_that_stays_otherwise_fails_the_change() {
        let (want, read) = (Value::Text("ja".into()), Value::Text("en".into()));
        let keyboard = super::super::hardware_keyboard::KeyboardRead::default();
        let look = Look {
            read: Some(&read),
            keyboard: &keyboard,
        };
        let miss = miss_of(Key::Language, &want, &look, Some(&look), Ended::Bound).expect("a miss");
        let device = crate::outcome::held::devices().remove(0);
        let after = std::collections::BTreeMap::from([(Key::Language, read.clone())]);
        let result = super::super::result::changed(device, &after, &after, None, &[miss]);
        crate::outcome::held::result_fails_on_what_it_read(result, "sim settings");
    }
}
