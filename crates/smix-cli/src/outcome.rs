//! What a command prints with `--json`: one object, the command's own
//! fields and `ok` on the same level, with nothing wrapped around them.

pub(crate) mod changes;
pub(crate) mod failure;
#[cfg(test)]
pub(crate) mod held;
pub(crate) mod looked;
pub(crate) mod read_from;
pub(crate) mod read_once;
pub(crate) mod result;
pub(crate) mod unparsed;
pub(crate) mod verified;
pub(crate) mod version;

pub(crate) use failure::Failure;
pub(crate) use result::{Device, Outcome};
use serde::Serialize;
use smix_error::Cause;
use smix_runner_wire::ReadOutcome;
use smix_simctl::registry::DeviceKind;
use std::process::ExitCode;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
pub(crate) use verified::Verified;

/// The commands that cannot answer in an object: one hands through what
/// simctl prints, two stay in the foreground until killed, one speaks a
/// hook's protocol on stdin and its exit code.
pub(crate) const NO_JSON: [&str; 4] = [
    "guard lifecycle",
    "runner forward",
    "runner supervise",
    "sim exec",
];

/// The command this process runs, as `sim boot`, once `--json` asked for
/// an object; unset while the command prints text.
static ASKED: OnceLock<String> = OnceLock::new();
/// The command this process runs, whatever it prints.
static RUNNING: OnceLock<String> = OnceLock::new();
/// Set once the command has printed its object.
static ANSWERED: AtomicBool = AtomicBool::new(false);
/// Set once the command has printed a line of a stream.
static STREAMED: AtomicBool = AtomicBool::new(false);

/// The worst exit code the results a command printed asked for.
pub(crate) struct ExitAsked(AtomicU8);

impl ExitAsked {
    pub(crate) const fn new() -> Self {
        Self(AtomicU8::new(0))
    }

    fn record(&self, code: u8) {
        self.0.fetch_max(code, Ordering::Relaxed);
    }

    /// The code of a command that returned `ran` and printed its results.
    pub(crate) fn exit(&self, ran: ExitCode) -> ExitCode {
        if ran == ExitCode::SUCCESS {
            ExitCode::from(self.0.load(Ordering::Relaxed))
        } else {
            ran
        }
    }
}

static EXIT_ASKED: ExitAsked = ExitAsked::new();

/// The exit code a result that says `ok` gives its command: 1 for a
/// reading that differs and no switch accepted.
pub(crate) fn exit_code(verified: &Verified) -> u8 {
    match verified.read_outcome() {
        ReadOutcome::Matched | ReadOutcome::Unread => 0,
        ReadOutcome::Differs => u8::from(verified.fails()),
    }
}

pub(crate) fn exit(ran: ExitCode) -> ExitCode {
    EXIT_ASKED.exit(ran)
}

/// Every command that reads nothing back says so in its help, in the words
/// its result gives.
pub(crate) fn with_read_backs_said(cli: clap::Command) -> clap::Command {
    changes::ALL
        .iter()
        .fold(cli, |cli, row| match changes::help_of(&row.readback) {
            Some(said) => said_at(cli, &row.verb.split(' ').collect::<Vec<_>>(), said),
            None => cli,
        })
}

fn said_at(cmd: clap::Command, path: &[&str], said: String) -> clap::Command {
    match path {
        [] => cmd.after_help(said),
        [name, rest @ ..] => cmd.mut_subcommand(name, |sub| said_at(sub, rest, said)),
    }
}

/// `cli` with `--json` on every leaf command that does not declare one, [`NO_JSON`] excepted.
pub(crate) fn with_json_everywhere(cli: clap::Command) -> clap::Command {
    fn walk(cmd: clap::Command, path: &str) -> clap::Command {
        if cmd.has_subcommands() {
            let names: Vec<String> = cmd
                .get_subcommands()
                .map(|sub| sub.get_name().to_string())
                .collect();
            return names.into_iter().fold(cmd, |cmd, name| {
                let below = format!("{path} {name}");
                cmd.mut_subcommand(name, |sub| walk(sub, below.trim_start()))
            });
        }
        if NO_JSON.contains(&path) || cmd.get_arguments().any(|a| a.get_id() == "json") {
            return cmd;
        }
        cmd.arg(
            clap::Arg::new("json")
                .long("json")
                .action(clap::ArgAction::SetTrue)
                .help("Print one JSON object, `ok` among its fields, instead of text"),
        )
    }
    walk(cli, "")
}

/// Read off the parsed line whether its command was given `--json`, and
/// from then on print nothing but its object on stdout.
pub(crate) fn adopt(matches: &clap::ArgMatches) {
    let (path, at) = command_path(matches);
    RUNNING
        .set(path.clone())
        .expect("one command line is parsed per process");
    if matches!(at.try_get_one::<bool>("json"), Ok(Some(true))) {
        ASKED
            .set(path)
            .expect("one command line is parsed per process");
        // the lines a runner's bring-up says would sit beside the object
        smix_capsule::progress::to_stderr();
    }
}

/// The command a parsed line names, as `sim boot`, and that command's own
/// matches.
pub(crate) fn command_path(matches: &clap::ArgMatches) -> (String, &clap::ArgMatches) {
    let mut path = Vec::new();
    let mut at = matches;
    while let Some((name, below)) = at.subcommand() {
        path.push(name);
        at = below;
    }
    (path.join(" "), at)
}

/// The command this process runs, as `sim boot`; `None` where no command
/// line was read.
pub(crate) fn running() -> Option<&'static str> {
    RUNNING.get().map(String::as_str)
}

/// Whether this command answers in JSON, so its text is not printed.
pub(crate) fn json() -> bool {
    ASKED.get().is_some()
}

fn put<T: Serialize>(value: &T, pretty: bool) {
    let text = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    }
    .expect("an object prints");
    crate::put_stdout(format_args!("{text}\n"));
}

/// What a command that printed no object of its own says at its end:
/// the failure it ended in, or whether it did what was asked and which
/// command it was. After a stream it is the stream's last line.
pub(crate) fn finish(code: std::process::ExitCode, failure: Option<&Failure>) {
    let Some(verb) = ASKED.get() else {
        return;
    };
    if ANSWERED.load(Ordering::Relaxed) {
        return;
    }
    let pretty = !STREAMED.load(Ordering::Relaxed);
    let device = crate::runner_target::acted_on();
    let done = code == std::process::ExitCode::SUCCESS;
    put(&last_word(verb, device, done, failure), pretty);
}

/// The sentence of a command that ended non-zero and handed over neither
/// an object nor a failure: its own words went to stderr.
const UNSAID: &str = "the command ended with a non-zero exit code and printed no result; \
                      what it said is on stderr";

/// The object [`finish`] prints for `verb`: `failure` when there is one,
/// `{ok: true, verb}` when the command did what was asked, and otherwise
/// a failure nobody is named for.
fn last_word(
    verb: &str,
    device: Option<Device>,
    done: bool,
    failure: Option<&Failure>,
) -> serde_json::Value {
    let failed = |failure: &Failure| {
        serde_json::to_value(failure::Printed {
            verb: Some(verb),
            device: device.clone(),
            failure,
        })
        .expect("a failure serializes")
    };
    match (failure, done) {
        (Some(failure), _) => failed(failure),
        (None, true) => serde_json::json!({ "verb": verb, "ok": true }),
        (None, false) => failed(&Failure::unjudged(
            "the failure the command ended in, which it said on stderr and did not hand over",
            smix_error::FailureCode::DriverError,
            UNSAID.into(),
        )),
    }
}

/// A command's `--json` fields: something that serializes to an object.
///
/// A list handed to [`print_read`] used to compile and then panic when the
/// command ran. A map is an object by construction ([`fields!`] builds
/// one); a struct with named fields says so where it is declared.
pub(crate) trait Fields: Serialize {}

impl Fields for serde_json::Map<String, serde_json::Value> {}

/// The fields between the braces, as a map: `fields!({ "devices": rows })`.
macro_rules! fields {
    ({ $($body:tt)* }) => {
        match serde_json::json!({ $($body)* }) {
            serde_json::Value::Object(object) => object,
            other => unreachable!("braces make an object: {other}"),
        }
    };
}
pub(crate) use fields;

/// The object a read command prints: `fields` with `ok` beside them.
///
/// # Panics
///
/// When `fields` already has an `ok`, or a type declared [`Fields`] and
/// serializes to something else: either is a mistake in the command, not
/// something a run can cause.
pub(crate) fn read_object<T: Fields>(ok: bool, fields: &T) -> serde_json::Value {
    let serde_json::Value::Object(mut object) =
        serde_json::to_value(fields).expect("a command's fields serialize")
    else {
        panic!("a command's --json fields are an object");
    };
    let before = object.insert("ok".into(), ok.into());
    assert!(before.is_none(), "a command's fields already name `ok`");
    serde_json::Value::Object(object)
}

/// Print [`read_object`] on stdout.
pub(crate) fn print_read<T: Fields>(ok: bool, fields: &T) {
    ANSWERED.store(true, Ordering::Relaxed);
    put(&read_object(ok, fields), true);
}

/// Print the object of a read that failed: `fields` with `ok: false` and
/// whose failure it is beside them.
///
/// # Panics
///
/// When `fields` already has a `cause`: a mistake in the command.
pub(crate) fn print_failed_read<T: Fields>(cause: Cause, fields: &T) {
    let serde_json::Value::Object(mut object) = read_object(false, fields) else {
        unreachable!("a read's object is an object");
    };
    let before = object.insert("cause".into(), cause.as_str().into());
    assert!(before.is_none(), "a command's fields already name `cause`");
    ANSWERED.store(true, Ordering::Relaxed);
    put(&object, true);
}

/// [`print_read`] on one line, for the commands whose object 26 printed
/// that way: a reader matching its text finds it as it was.
pub(crate) fn print_read_compact<T: Fields>(ok: bool, fields: &T) {
    ANSWERED.store(true, Ordering::Relaxed);
    put(&read_object(ok, fields), false);
}

/// The command prints its objects itself, one a line.
pub(crate) fn stream() {
    STREAMED.store(true, Ordering::Relaxed);
}

/// The command has printed an object of its own.
pub(crate) fn answered() {
    ANSWERED.store(true, Ordering::Relaxed);
}

/// Print one object of a stream on a line of its own.
pub(crate) fn print_line<T: Fields>(fields: &T) {
    STREAMED.store(true, Ordering::Relaxed);
    put(
        &serde_json::to_value(fields).expect("a line's fields serialize"),
        false,
    );
}

/// A device's kind as `--json` spells it.
pub(crate) fn device_kind_word(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Simulator => "simulator",
        DeviceKind::Emulator => "emulator",
        DeviceKind::PhysicalIos => "physical-ios",
        DeviceKind::PhysicalAndroid => "physical-android",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_difference_no_switch_accepted_asks_for_exit_one() {
        use smix_driver::looked::Unverified;
        use smix_runner_wire::ReadValue;

        let differs = Verified::differs(Cause::Device, ReadValue::flag(true), "x");
        assert_eq!(exit_code(&differs), 1);
        let allowed =
            Unverified::differs_allowed_by("S=warn", Cause::App, ReadValue::flag(false), "x");
        assert_eq!(exit_code(&allowed.into()), 0);
        assert_eq!(exit_code(&Verified::unread("x")), 0);
        assert_eq!(exit_code(&Verified::read_in_a_test()), 0);
    }

    #[test]
    fn a_successful_command_with_a_zero_request_exits_zero() {
        let asked = ExitAsked::new();
        asked.record(0);
        assert_eq!(asked.exit(ExitCode::SUCCESS), ExitCode::SUCCESS);
    }

    #[test]
    fn a_nonzero_request_changes_only_a_successful_exit() {
        let asked = ExitAsked::new();
        asked.record(1);
        assert_eq!(asked.exit(ExitCode::SUCCESS), ExitCode::from(1));
        assert_eq!(asked.exit(ExitCode::from(3)), ExitCode::from(3));
    }

    #[test]
    fn a_later_successful_result_keeps_an_earlier_nonzero_request() {
        let asked = ExitAsked::new();
        asked.record(1);
        asked.record(0);
        assert_eq!(asked.exit(ExitCode::SUCCESS), ExitCode::from(1));
    }

    #[test]
    fn ok_sits_beside_the_command_s_own_fields() {
        #[derive(Serialize)]
        struct Listed {
            devices: Vec<u8>,
        }
        impl Fields for Listed {}
        let said = read_object(false, &Listed { devices: vec![1] });
        assert_eq!(said, serde_json::json!({ "devices": [1], "ok": false }));
    }

    /// A command that exited non-zero having printed nothing used to end
    /// in `{ok: false, verb}`: failed, and nobody named.
    #[test]
    fn a_command_that_ended_non_zero_without_a_word_prints_a_failure_with_a_cause() {
        let said = last_word("lease status", None, false, None);
        assert_eq!(said["ok"], false, "{said}");
        assert_eq!(said["verb"], "lease status", "{said}");
        assert_eq!(said["cause"], "unknown", "{said}");
        assert_eq!(said["code"], "DRIVER_ERROR", "{said}");
        assert_eq!(said["message"], UNSAID, "{said}");
        // the whole failure shape, as a failure that was handed over has
        let handed = Failure::said(Cause::Host, smix_error::FailureCode::Timeout, "x".into());
        let keys = |v: &serde_json::Value| -> Vec<String> {
            v.as_object().expect("an object").keys().cloned().collect()
        };
        let handed = last_word("lease status", None, false, Some(&handed));
        assert_eq!(keys(&said), keys(&handed));
        assert_eq!(keys(&said).len(), 12);
        assert_eq!(handed["cause"], "host", "{handed}");

        let done = last_word("sim boot", None, true, None);
        assert_eq!(done, serde_json::json!({ "verb": "sim boot", "ok": true }));
    }

    #[test]
    fn a_leaf_gains_json_unless_it_has_one_or_is_excepted() {
        use clap::CommandFactory;
        fn leaf<'a>(cli: &'a clap::Command, path: &str) -> &'a clap::Command {
            path.split(' ').fold(cli, |at, name| {
                at.find_subcommand(name)
                    .unwrap_or_else(|| panic!("no `{name}` of `{path}`"))
            })
        }
        let jsons = |cmd: &clap::Command| {
            cmd.get_arguments()
                .filter(|a| a.get_long() == Some("json"))
                .count()
        };
        let before = crate::Cli::command();
        let after = with_json_everywhere(crate::Cli::command());
        assert_eq!(jsons(leaf(&before, "sim boot")), 0);
        assert_eq!(jsons(leaf(&after, "sim boot")), 1);
        // one it declares itself is not given a second
        assert_eq!(jsons(leaf(&before, "tree")), 1);
        assert_eq!(jsons(leaf(&after, "tree")), 1);
        for path in NO_JSON {
            assert_eq!(jsons(leaf(&after, path)), 0, "smix {path}");
        }
        // a group of commands is not a command
        assert_eq!(jsons(leaf(&after, "sim")), 0);
    }

    #[test]
    fn the_help_of_a_command_that_reads_nothing_back_says_so() {
        use changes::Readback;
        use clap::CommandFactory;
        let mut cli = with_read_backs_said(crate::Cli::command());
        let (mut none, mut part, mut silent) = (0, 0, 0);
        for row in changes::ALL {
            let leaf = row.verb.split(' ').fold(&mut cli, |at, name| {
                at.find_subcommand_mut(name)
                    .unwrap_or_else(|| panic!("no `{name}` of `{}`", row.verb))
            });
            let help = leaf.render_help().to_string();
            let says = |start: &str, why: &str| help.contains(&format!("{start}: {why}."));
            let nothing = "Nothing is read back, so the result says verified: false";
            let not_all = "Not every use is read back; one that is not says verified: false";
            match row.readback {
                Readback::Unread(why) => {
                    assert!(says(nothing, why), "smix {}: {help}", row.verb);
                    none += 1;
                }
                Readback::InPart(why) => {
                    assert!(says(not_all, why), "smix {}: {help}", row.verb);
                    part += 1;
                }
                Readback::Read | Readback::ReadAt(_) | Readback::ReadAtOneOf(_) => {
                    assert!(!help.contains("says verified: false"), "{help}");
                    silent += 1;
                }
            }
        }
        assert!(none > 0 && part > 0 && silent > 0, "{none} {part} {silent}");
        assert_eq!(none + part + silent, changes::ALL.len());
        // a command added or taken away changes this count; the integration
        // test every_changing_command_reads_back_or_says_why_not holds its read back
        assert_eq!((none, part, silent), (17, 4, 52));
    }

    #[test]
    fn every_kind_has_its_own_word() {
        let words: std::collections::BTreeSet<&str> = DeviceKind::ALL
            .iter()
            .map(|k| device_kind_word(*k))
            .collect();
        assert_eq!(words.len(), 4);
    }
}
