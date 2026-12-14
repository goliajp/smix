//! CLI waiting and host snapshot refresh for device admission.
use crate::CliError;
use std::time::{Duration, Instant};

pub(crate) use smix_capsule::budget::{Class, Running, Verdict, decide, limits, machine};
#[cfg(test)]
pub(crate) use smix_capsule::budget::{Limits, Machine};

pub(crate) async fn weighed() -> Result<smix_capsule::budget::Weighed, CliError> {
    smix_capsule::budget::weighed(crate::host::host()).map_err(CliError::room_uncounted)
}

/// How often a wait for room looks again.
const LOOK_EVERY: Duration = Duration::from_secs(10);
/// A wait whose reason has not changed says it again this often.
const SAY_AGAIN_EVERY: Duration = Duration::from_secs(60);

pub(crate) async fn check_boot(device_ref: &str, wait: Duration) -> Result<(), CliError> {
    let (mut looked, mut noted) = (false, false);
    wait_for_room(
        device_ref,
        wait,
        LOOK_EVERY,
        || {
            // what this process read of the machine before a wait is old
            if std::mem::replace(&mut looked, true) {
                crate::host::forget();
            }
            let room = smix_capsule::budget::check_boot(crate::host::host(), device_ref)
                .map_err(CliError::room_uncounted)?;
            if let Some(why) = room.simulators_unread
                && !std::mem::replace(&mut noted, true)
            {
                eprintln!(
                    "note: running simulators are not counted in the room for {device_ref}, \
                     neither the memory they hold nor whether one is a Vision Pro or an \
                     Apple TV, which run alone: simctl could not list them ({why})"
                );
            }
            Ok(room.verdict)
        },
        |line| eprintln!("{line}"),
    )
    .await
}

/// What a wait for room has said so far: a wait never passes in silence,
/// and never repeats one sentence at every look.
struct Said {
    why: String,
    at: Duration,
}

/// The line to write for a refused look `waited` into a wait of `limit`,
/// or `None` when the last line still stands: the first refusal, a reason
/// that changed, or a minute since the last line.
fn waiting_line(
    said: &mut Option<Said>,
    device_ref: &str,
    why: &str,
    waited: Duration,
    limit: Duration,
    look_every: Duration,
) -> Option<String> {
    let line = match said {
        None => format!(
            "waiting up to {} s for room to boot {device_ref}, looking again every {} s: {why}",
            limit.as_secs(),
            look_every.as_secs()
        ),
        Some(s) if s.why != why || waited.saturating_sub(s.at) >= SAY_AGAIN_EVERY => format!(
            "still waiting for room to boot {device_ref}, {} s of {} s gone: {why}",
            waited.as_secs(),
            limit.as_secs()
        ),
        Some(_) => return None,
    };
    *said = Some(Said {
        why: why.to_string(),
        at: waited,
    });
    Some(line)
}

/// Look until there is room or `wait` has passed, saying on `say` what is
/// in the way and whose it is whenever the wait goes on.
async fn wait_for_room(
    device_ref: &str,
    wait: Duration,
    look_every: Duration,
    mut look: impl FnMut() -> Result<Verdict, CliError>,
    mut say: impl FnMut(&str),
) -> Result<(), CliError> {
    let began = Instant::now();
    let mut said = None;
    loop {
        let waited = began.elapsed();
        match look()? {
            Verdict::Boot => return Ok(()),
            Verdict::Refuse(why) if waited >= wait => {
                // no room is this machine's doing, whatever holds it
                return Err(CliError::host(smix_capsule::budget::refusal(&why)));
            }
            Verdict::Refuse(why) => {
                if let Some(line) =
                    waiting_line(&mut said, device_ref, &why, waited, wait, look_every)
                {
                    say(&line);
                }
                tokio::time::sleep(look_every.min(wait.saturating_sub(waited))).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn refuse(why: &str) -> Result<Verdict, CliError> {
        Ok(Verdict::Refuse(why.to_string()))
    }

    #[tokio::test]
    async fn a_wait_for_room_says_what_is_in_the_way_before_it_waits() {
        let mut looks = 0;
        let mut lines = Vec::new();
        let got = wait_for_room(
            "sim-a",
            Duration::from_secs(600),
            MS,
            || {
                looks += 1;
                if looks == 1 {
                    refuse("an Android phone emulator-6610 (owner smix:results) holds the room")
                } else {
                    Ok(Verdict::Boot)
                }
            },
            |l| lines.push(l.to_string()),
        )
        .await;
        assert!(got.is_ok(), "{got:?}");
        assert_eq!(lines.len(), 1, "one line for one refused look: {lines:?}");
        let line = &lines[0];
        for part in [
            "waiting up to 600 s",
            "sim-a",
            "emulator-6610",
            "owner smix:results",
        ] {
            assert!(line.contains(part), "`{part}` is not in: {line}");
        }
    }

    #[tokio::test]
    async fn a_wait_that_ran_out_refuses_with_the_reason_it_last_read() {
        let mut lines = Vec::new();
        let got = wait_for_room(
            "sim-a",
            5 * MS,
            MS,
            || refuse("iPhone X holds the room"),
            |l| lines.push(l.to_string()),
        )
        .await;
        let refusal = got.expect_err("no room ever came");
        assert_eq!(refusal.whose(), smix_error::Cause::Host);
        let refusal = refusal.to_string();
        assert!(refusal.contains("iPhone X holds the room"), "{refusal}");
        assert_eq!(
            lines.len(),
            1,
            "an unchanged reason is said once: {lines:?}"
        );
    }

    #[tokio::test]
    async fn no_wait_asked_refuses_at_once_and_says_nothing_else() {
        let mut lines = Vec::new();
        let got = wait_for_room(
            "sim-a",
            Duration::ZERO,
            MS,
            || refuse("iPhone X holds the room"),
            |l| lines.push(l.to_string()),
        )
        .await;
        assert!(got.is_err());
        assert_eq!(lines, Vec::<String>::new());
    }

    #[test]
    fn the_line_comes_again_when_the_reason_changes_or_a_minute_passes() {
        let limit = Duration::from_secs(600);
        let every = Duration::from_secs(10);
        let at = Duration::from_secs;
        let mut said = None;
        let mut line = |why: &str, s: u64| waiting_line(&mut said, "d", why, at(s), limit, every);
        assert!(line("a", 0).is_some_and(|l| l.starts_with("waiting up to 600 s")));
        assert_eq!(line("a", 10), None);
        assert_eq!(line("a", 50), None);
        assert_eq!(
            line("a", 60).as_deref(),
            Some("still waiting for room to boot d, 60 s of 600 s gone: a")
        );
        assert_eq!(line("a", 70), None);
        assert_eq!(
            line("b", 80).as_deref(),
            Some("still waiting for room to boot d, 80 s of 600 s gone: b")
        );
    }
}
