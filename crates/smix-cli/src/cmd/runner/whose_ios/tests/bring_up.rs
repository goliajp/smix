//! A bring-up that stopped before its runner, mapped to whose failure it is.

use super::super::*;
use smix_capsule::left::Left;

#[test]
fn a_bring_up_stopped_before_the_runner_says_whose_failure_it_is() {
    let prepared = || Some(CliError::said(Cause::Device, "the keyboard was not set"));
    let rows = [
        (BringUpError::NoLedgers("n".into()), None, Cause::Host),
        (
            BringUpError::Held {
                udid: "U".into(),
                holder: smix_lease::ProcIdentity {
                    pid: 4,
                    started_at: "then".into(),
                    cmd: "run".into(),
                },
            },
            None,
            Cause::Host,
        ),
        (
            BringUpError::NoRoom {
                udid: "U".into(),
                why: "w".into(),
            },
            None,
            Cause::Host,
        ),
        (
            BringUpError::Fenced(Refused::Unanswered { device: "U".into() }),
            None,
            Cause::Flow,
        ),
        (
            BringUpError::NotPrepared("p".into()),
            prepared(),
            Cause::Device,
        ),
        (BringUpError::NotPrepared("p".into()), None, Cause::Smix),
        (BringUpError::Runner(UpError::NoApp), None, Cause::Flow),
        (
            BringUpError::Android(smix_capsule::runner_android::AndroidUpError::Adb(
                "a".into(),
            )),
            None,
            Cause::Host,
        ),
        // a simulator left booted does not change whose failure it is
        (
            booted(BringUpError::NoLedgers("n".into())),
            None,
            Cause::Host,
        ),
        (
            booted(BringUpError::NotPrepared("p".into())),
            prepared(),
            Cause::Device,
        ),
        (
            booted(BringUpError::Runner(UpError::NoApp)),
            None,
            Cause::Flow,
        ),
    ];
    let mut read_rows = 0;
    for (e, kept, cause) in rows {
        let judged = not_brought_up(e, kept);
        assert_eq!(judged.whose(), cause, "{judged}");
        read_rows += 1;
    }
    assert_eq!(read_rows, 11);
}

fn booted(error: BringUpError) -> BringUpError {
    BringUpError::Left {
        error: Box::new(error),
        left: Left::SimulatorBooted { udid: "U".into() },
    }
}
