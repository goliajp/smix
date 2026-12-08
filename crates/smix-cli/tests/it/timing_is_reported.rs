//! `SMIX_TIMING=1` makes any command say on stderr where its time went,
//! and without it nothing of the kind is printed.

use std::process::{Command, Output};

const DEVICE: &str = "emulator-5998";

fn lease_status(timing: Option<&str>, tag: &str) -> Output {
    let machine = std::env::temp_dir().join(format!(
        "smix-timing-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(machine.join("leases")).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_smix"));
    cmd.args(["lease", "status", "--device", DEVICE, "--json"])
        .env("SMIX_MACHINE_DIR", &machine)
        .env_remove("SMIX_TIMING");
    if let Some(v) = timing {
        cmd.env("SMIX_TIMING", v);
    }
    let out = cmd.output().unwrap();
    std::fs::remove_dir_all(&machine).unwrap();
    out
}

fn timing_lines(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|l| l.starts_with("timing:"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_command_ends_with_its_total_and_the_untracked_part() {
    let out = lease_status(Some("1"), "on");
    let lines = timing_lines(&out);
    let last = lines.last().unwrap_or_else(|| {
        panic!(
            "no timing lines; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    let rest = last.strip_prefix("timing: total ").expect(last);
    let (total, untracked) = rest.split_once(" ms, untracked ").expect(last);
    let total: u64 = total.parse().expect(last);
    let untracked: u64 = untracked
        .strip_suffix(" ms")
        .expect(last)
        .parse()
        .expect(last);
    assert!(total > 0 && untracked <= total, "{last}");
    for span in &lines[..lines.len() - 1] {
        let fields: Vec<_> = span.split_whitespace().collect();
        assert!(
            fields.len() >= 6 && fields[2] == "ms" && fields[4] == "ms",
            "a span line is `timing: <start> ms <len> ms <name>`: {span}"
        );
    }
}

#[test]
fn nothing_is_said_when_timing_is_off() {
    for off in [None, Some(""), Some("0")] {
        let out = lease_status(off, "off");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            timing_lines(&out),
            Vec::<String>::new(),
            "SMIX_TIMING={off:?}"
        );
    }
}
