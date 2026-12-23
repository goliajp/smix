use super::*;

const EMU: &str = "emulator-6554";

/// An `adb` that is a shell script: `on_put` runs for the command that
/// sets the font scale, `on_get` for the one that reads it.
fn adb(
    dir: &std::path::Path,
    on_put: &str,
    on_get: &str,
) -> impl Fn() -> Result<std::process::Command, String> {
    let script = dir.join("adb");
    let body = format!(
        "case \"$*\" in\n  *'settings put system font_scale'*) {on_put} ;;\n  \
         *'settings get system font_scale'*) {on_get} ;;\n  *) exit 64 ;;\nesac\n"
    );
    std::fs::write(&script, body).expect("write the script");
    move || {
        let mut c = std::process::Command::new("sh");
        c.arg(&script);
        Ok(c)
    }
}

fn set_text_size(on_put: &str, on_get: &str) -> Result<ReadBack, String> {
    let dir = tempfile::tempdir().expect("tempdir");
    set_and_read(
        EMU,
        "textSize",
        "1.15",
        None,
        &adb(dir.path(), on_put, on_get),
    )
}

/// The answer of a set that worked; a call that failed instead is the
/// judgement these tests exist for.
fn answered(on_get: &str) -> ReadBack {
    match set_text_size("true", on_get) {
        Ok(read) => read,
        Err(e) => {
            panic!("the set worked and the call failed instead of answering verified: false: {e}")
        }
    }
}

#[test]
fn a_setting_that_reads_back_as_asked_is_verified() {
    let read = answered("echo 1.15");
    assert!(read.verified(), "{read:?}");
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    assert_eq!(read.why(), None);
}

#[test]
fn a_setting_that_reads_back_as_something_else_says_what_was_read() {
    let read = answered("echo 1.0");
    assert!(!read.verified(), "{read:?}");
    assert_eq!(read.read_outcome(), ReadOutcome::Differs);
    assert_eq!(read.whose(), Some(Cause::Device));
    assert_eq!(read.read(), Some(&ReadValue::word("1.0")));
    let why = read.why().expect("an unverified setting says why");
    assert!(why.contains("\"1.15\""), "what was asked for: {why}");
    assert!(why.contains("\"1.0\""), "what was read: {why}");
}

#[test]
fn a_read_that_fails_is_not_taken_as_verified() {
    let read = answered("exit 1");
    assert!(!read.verified(), "{read:?}");
    assert_eq!(read.read_outcome(), ReadOutcome::Unread);
    let why = read.why().expect("an unverified setting says why");
    assert!(why.contains("could not be read back"), "{why}");
}

#[test]
fn a_set_that_fails_is_an_error() {
    let said = set_text_size("exit 1", "echo 1.15").expect_err("the set failed");
    assert!(said.contains("settings put system font_scale"), "{said}");
}

#[test]
fn putting_a_value_back_still_fails_when_it_reads_back_as_something_else() {
    let dir = tempfile::tempdir().expect("tempdir");
    let adb = adb(dir.path(), "true", "echo 1.0");
    let said =
        put(EMU, "textSize", "1.15", None, &adb).expect_err("a value not put back is a failure");
    assert!(said.contains("reads back \"1.0\""), "{said}");
}

/// Each way a restore gives up is its own variant, with the sentence
/// the `String` it replaced held.
#[test]
fn a_setting_not_put_back_says_which_step_gave_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let change = |setting: &str| EnvChange {
        setting: setting.into(),
        before: "1.15".into(),
        app: None,
    };
    let missing = || -> Result<std::process::Command, String> {
        Ok(std::process::Command::new(dir.path().join("no-adb-here")))
    };
    let unusable = || -> Result<std::process::Command, String> { Err("adb is off".into()) };
    // each adb is a script of its own directory's
    let (one, two) = (
        tempfile::tempdir().expect("tempdir"),
        tempfile::tempdir().expect("tempdir"),
    );
    let other = adb(one.path(), "true", "echo 1.0");
    let refused = adb(two.path(), "echo no >&2; exit 1", "echo 1.15");
    let mut seen = 0;
    for (adb, setting, shape) in [
        (&missing as Adb<'_>, "textSize", "not started"),
        (&unusable, "textSize", "no adb"),
        (&other, "textSize", "reads back"),
        (&refused, "textSize", "answered"),
        (&other, "made-up", "no command"),
    ] {
        let failed = restore(EMU, &[change(setting)], adb);
        let [one] = failed.as_slice() else {
            panic!("{shape}: one change, one failure: {failed:?}");
        };
        let matched = match &one.why {
            PutFailure::Step(StepFailure::NotStarted { .. }) => "not started",
            PutFailure::Step(StepFailure::NoAdb(_)) => "no adb",
            PutFailure::ReadsBack { .. } => "reads back",
            PutFailure::Step(StepFailure::TimedOut { .. }) => "timed out",
            PutFailure::Step(StepFailure::Answered { .. }) => "answered",
            PutFailure::NoCommand(_) => "no command",
            PutFailure::NotReadBack { .. } => "not read back",
        };
        assert_eq!(matched, shape, "{one}");
        assert!(
            one.to_string()
                .starts_with(&format!("{setting} not put back to \"1.15\": ")),
            "{one}"
        );
        seen += 1;
    }
    assert_eq!(seen, 5);
}

// red when a console command waits for as long as adb does
#[test]
fn a_console_that_never_answers_ends_the_command_and_is_the_hosts() {
    let began = std::time::Instant::now();
    let failed = step(
        EMU,
        &Command {
            tool: Tool::AdbEmu,
            args: vec!["network".into(), "status".into()],
        },
        &|| {
            let mut c = std::process::Command::new("/bin/sh");
            c.args(["-c", "exec sleep 60"]);
            Ok(c)
        },
    );
    assert!(
        began.elapsed() < std::time::Duration::from_secs(30),
        "{failed:?}"
    );
    let Err(why @ StepFailure::TimedOut { .. }) = failed else {
        panic!("a console that never answers gave no answer: {failed:?}");
    };
    assert_eq!(why.to_string(), "`network status` did not answer in 5 s");
    assert_eq!(why.cause(), Cause::Host);
}
