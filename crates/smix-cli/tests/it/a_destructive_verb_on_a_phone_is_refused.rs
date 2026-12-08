//! A destructive `sim` verb aimed at a registered phone is refused by the
//! governance rule, run through the binary.
//!
//! `destructive_verbs_are_governed` reads the source for the gate's call;
//! a call whose refusal is dropped (`let _ = guard_destructive_action(..)`)
//! still reads as present. Only running the command tells the two apart:
//! with the refusal dropped, the verb falls through to the platform guard,
//! which refuses with a different sentence.
//!
//! The phone is fabricated: an identifier of a shape no device has, in a
//! machine directory of its own, so no ledger and no device of this host
//! is read or touched.

use std::path::PathBuf;
use std::process::{Command, Output};

const PHONE: &str = "00000000-0000000000C6FA1E";

struct Machine {
    dir: PathBuf,
}

impl Machine {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "smix-phone-refused-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for sub in ["machine", "work"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        Machine { dir }
    }

    fn smix(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_smix"))
            .args(args)
            .current_dir(self.dir.join("work"))
            .env("SMIX_MACHINE_DIR", self.dir.join("machine"))
            .env_remove("SMIX_RUNNER_PORT")
            .output()
            .unwrap()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn erase_on_a_registered_phone_is_refused_by_the_rule() {
    let m = Machine::new();
    let registered = m.smix(&[
        "sim",
        "register",
        "c6-phone",
        "--device",
        PHONE,
        "--kind",
        "physical-ios",
    ]);
    assert!(
        registered.status.success(),
        "register: {}",
        text(&registered)
    );

    // the premise, proven before the verb is sent: the row is there and
    // is physical
    let listed = m.smix(&["sim", "list", "--registered"]);
    let row = text(&listed)
        .lines()
        .find(|l| l.contains(PHONE))
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("no registry row for {PHONE}: {}", text(&listed)));
    assert!(row.contains("physical"), "the row is not physical: {row}");

    let erased = m.smix(&["sim", "erase", "--device", "c6-phone"]);
    let said = text(&erased);
    assert_eq!(erased.status.code(), Some(1), "erase exit: {said}");
    assert!(
        said.contains("is a physical device and destructive actions are not allowed on it"),
        "erase was not refused by the destructive rule: {said}"
    );
    assert!(
        said.contains("smix sim allow-destructive --device c6-phone"),
        "the refusal does not say how to lift it: {said}"
    );
}
