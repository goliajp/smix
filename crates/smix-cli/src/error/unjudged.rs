//! The places that fail with a sentence and no party named, whose failure
//! prints `cause: "unknown"`.
//!
//! Two kinds are counted, each by command family and exactly. A place that
//! still builds the bare variant has not been judged: that count only goes
//! down and ends at nothing. A place that calls [`super::CliError::unjudged`]
//! has been judged and names the evidence it lacks; its count changes only
//! with a reason written beside the number.
//!
//! What is counted is a place that builds the error. The count was the
//! number of times the variant's name stood in the text, which a match arm
//! and a test raised as well: three commits in a row were red on it for
//! that alone.

use std::collections::BTreeMap;
use std::path::Path;

use super::shipped::shipped;

type ByFamily = BTreeMap<&'static str, usize>;

/// The command families and the source paths each owns; a file none of
/// them names belongs to `sim`.
const FAMILIES: [(&str, &[&str]); 7] = [
    ("runner", &["cmd/runner", "runner_"]),
    ("capsule", &["cmd/capsule"]),
    (
        "lease",
        &[
            "lease_cmd",
            "cmd/lease",
            "scope_lease",
            "device_lease",
            "device_in_use",
            "fence/",
        ],
    ),
    ("authoring", &["authoring/", "record_cmd", "cmd/yaml"]),
    ("run", &["cmd/run/"]),
    ("act", &["act.rs", "cmd/act.rs", "cmd/host_read_back/"]),
    (
        "machine",
        &[
            "cmd/machine",
            "cmd/diagnostic",
            "cmd/bench",
            "down",
            "departures",
            "cmd/mod.rs",
        ],
    ),
];

fn family(path: &str) -> &'static str {
    FAMILIES
        .iter()
        .find(|(_, owns)| owns.iter().any(|prefix| path.starts_with(prefix)))
        .map_or("sim", |(name, _)| name)
}

/// Whether the text after the variant's name binds it in a pattern: a
/// name in brackets, then an arm's arrow, an alternative or a `let`'s `=`.
fn is_a_pattern(after: &str) -> bool {
    let Some(rest) = after.strip_prefix('(') else {
        return false;
    };
    let bound = rest.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
    let closed = bound.trim_start_matches(')').trim_start();
    bound.starts_with(')')
        && (closed.starts_with("=>") || closed.starts_with('|') || closed.starts_with("= "))
}

/// The places in `shipped` code that build the bare variant: called, or
/// handed on as the function it is.
fn bare(text: &str) -> usize {
    let variant = ["CliError", "Other"].join("::");
    text.match_indices(&variant)
        .filter(|(at, _)| !is_a_pattern(&text[at + variant.len()..]))
        .count()
}

/// What each call of a constructor of the unknown cause gives as the
/// evidence lacking, in the order of the text.
fn lacking(text: &str) -> Vec<Option<&str>> {
    let calls = [
        ["CliError", "unjudged("],
        ["CliError", "unjudged_unless("],
        ["Failure", "unjudged("],
        ["error", "unjudged_cause("],
    ]
    .map(|call| call.join("::"));
    let mut found: Vec<(usize, Option<&str>)> = calls
        .iter()
        .flat_map(|call| {
            text.match_indices(call.as_str()).map(|(at, _)| {
                let argument = text[at + call.len()..].trim_start();
                let literal = argument
                    .strip_prefix('"')
                    .and_then(|l| l.find('"').map(|end| &l[..end]));
                (at, literal)
            })
        })
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, literal)| literal).collect()
}

#[derive(Default)]
struct Counted {
    files: usize,
    bare: ByFamily,
    unjudged: ByFamily,
    unnamed: Vec<String>,
    built_elsewhere: Vec<String>,
}

fn count(dir: &Path, root: &Path, into: &mut Counted) {
    for entry in std::fs::read_dir(dir).expect("the source directory lists") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            count(&path, root, into);
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .expect("under the root")
            .to_str()
            .expect("a utf-8 path")
            .to_string();
        // this file and the type's own speak of the variants, they build none
        if !relative.ends_with(".rs") || relative == "error.rs" || relative == "error/unjudged.rs" {
            continue;
        }
        into.files += 1;
        let text = std::fs::read_to_string(&path).expect("a source file reads");
        let text = shipped(&text);
        let family = family(&relative);
        *into.bare.entry(family).or_default() += bare(&text);
        for reason in lacking(&text) {
            *into.unjudged.entry(family).or_default() += 1;
            if reason.is_none_or(|said| said.trim().is_empty()) {
                into.unnamed.push(relative.clone());
            }
        }
        if text.contains(&["CliError", "Unjudged"].join("::")) {
            into.built_elsewhere.push(relative);
        }
    }
}

fn read() -> Counted {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut counted = Counted::default();
    count(&root, &root, &mut counted);
    assert!(
        counted.files > 200,
        "only {} source files were read",
        counted.files
    );
    counted
}

#[test]
fn the_places_nobody_has_judged_are_counted_and_only_fewer() {
    let counted = read();
    let expected = BTreeMap::from([
        // the stop that did not finish is this machine's
        ("act", 0),
        // 22: six places said a runner's failure as a bare sentence, four of
        // a tree that was not read and two of a recording; each is now built
        // from the failure's type, which is where exit 6 is read; none with
        // the 17 places of the authoring commands and the 5 of record judged
        ("authoring", 0),
        // 0: a device that is no simulator is the caller's, an old record
        // that does not read the host's, and up and down are judged from
        // the step of the bring-up or the teardown that stopped them
        ("capsule", 0),
        // a scope's failures are typed in smix-lease; a refused device and
        // a migration's halves carry the cause they were built with
        ("lease", 0),
        // `down` and `bench` judge each failure where it is built
        ("machine", 0),
        // every place of run is judged: a roster, a flow path and a device
        // reference are the caller's, a node that cannot be reached the host's
        ("run", 0),
        // 41 and 95 where the count became places that build one: a test's
        // pattern left runner, two tests' left sim; runner is 4 with the
        // 37 places judged whose sentence is built in this crate or comes
        // with a type; 0 with runner cycle, runner supervise, the iOS runner
        // up and a phone's screen judged from the types they now return
        ("runner", 0),
        // 0 with the 94 places of a device's commands judged and the alias
        // of the accessibility command, a read of smix's own
        ("sim", 0),
    ]);
    assert_eq!(counted.bare, expected);
    // 0: the bare variant is gone from `CliError`, so a place that built one
    // no longer compiles; the walk stays to count the files it read
    assert_eq!(counted.bare.values().sum::<usize>(), 0);
}

#[test]
fn a_place_judged_unknown_names_what_it_lacks_and_is_counted() {
    let counted = read();
    // a family is written here with the first place of its that is judged
    // unknown, and the reason for each number beside it
    let expected: ByFamily = BTreeMap::from([
        // cmd/capsule/whose.rs, not_down: a typed reason from simctl for
        //   the shutdown it refused, or from the capture server for the
        //   status it answered
        // cmd/capsule/whose.rs, not_up: a typed reason from the capture
        //   server for the status it answered the capture start with
        ("capsule", 2),
        // all three in cmd/runner/whose.rs:
        // usbmux: what usbmuxd's result number means for a request to
        //   list devices, for a number other than the 2 and 3 smix-usbmux
        //   names
        // adb_said_no: a typed reason from adb or the device for the
        //   command it ended in failure (runner uninstall, runner down
        //   on Android)
        // not_uninstalled: a reason from the device's package manager
        //   that tells a policy's refusal from a fault
        // three in cmd/runner/whose_ios.rs (a teardown that failed inside a
        // cycle is the host's, as in `runner down`):
        // not_attempted: xcodebuild ending before a runner answered, with no
        //   typed answer for why
        // serving: this runner's session that did not answer /tree at all,
        //   where the app, the runner or the device may have stopped
        // reworded: a failure wrapped in a longer sentence that is words
        //   only (xcodebuild, a teardown, simctl, the capture server)
        // two in runner_target/unanswered.rs, screen_not_given:
        // Refused: a typed reason from the runner for the status it
        //   answered the screenshot request with
        // Truncated: whether the runner closed the connection or this
        //   machine stopped waiting for the body
        // twelve in cmd/runner/whose_android.rs, a failed Android runner up:
        // not_up: with the lock screen read as not showing, whether the
        //   display is on and whether the runner's accessibility connection
        //   serves the device's windows; whether the lock screen is showing,
        //   when dumpsys window did not say; a typed
        //   reason from adb or the package manager for a refused install; a
        //   typed reason from adb for a refused forward; a read of the
        //   display and lock state that dumpsys did not give
        // ended: a cause smix recognises in the log of an instrumentation
        //   that ended, which names none; that log, when it could not be read
        // not_healthy: the same two for an instrumentation whose server
        //   never answered /health in time (it was judged the host's for a
        //   log naming no known cause, and a log not read was taken as one)
        // not_had: a typed reason from gradle for the failed build
        // not_in_front: a typed reason from adb for a failed launcher
        //   lookup, and from the activity manager for a refused start
        ("runner", 20),
        // lease_cmd/upkeep.rs, one_failure_of: a typed reason in the first
        //   failed half of `lease migrate`, when that half named no party
        ("lease", 1),
        // down/sweep.rs: a typed reason from adb for the emulator it did
        //   not stop (`smix down`)
        // cmd/machine.rs, cleanup: a typed reason from simctl or adb for
        //   what it refused, when the first thing `cleanup --orphans` did
        //   not close or put back failed on a tool that exited in failure
        //   (the lists of running devices, each close and each setting not
        //   put back are typed and judged; only those exits stay unknown)
        ("machine", 2),
        // each is a tool that ended in failure and gave words only:
        // error/setting.rs: adb, for a command that exited non-zero
        // error/setting.rs: simctl or devicectl, for a command that exited
        //   non-zero
        // error/setting.rs: CoreSimulator not setting the hardware
        //   keyboard, or SimulatorKit making no client for it, for a key
        //   and for `sim lock`'s lock button alike, one call for both (a
        //   key or the lock button SimulatorKit made no message for is
        //   smix's)
        // error/setting.rs: a tool's error quoted inside another sentence
        // sim_log.rs: adb's log command
        // boot_unlock.rs: adb typing a credential
        // permission_cmd.rs: sqlite3 on the privacy database
        // sim_create.rs, sim_delete.rs: avdmanager, for an AVD it did not
        //   create or delete
        // register_emulator.rs: adb refusing `emu avd name`
        // act/error.rs, sentence_only: a wait that ran out of time, where
        //   nothing read says whether the app never showed the element or
        //   the selector names something not on this screen
        // act/error.rs, From<ActError>: the same wait, printed with its
        //   TIMEOUT code and what it read
        // outcome.rs, last_word: the failure a command ended in, said on
        //   stderr and not handed over
        // 10, one fewer than 11: cmd/sim_power.rs judged the emulator
        // program not starting unknown in an arm no error reached; starting
        // it fails three ways, and each is judged; 11 with act/error.rs's
        // timeout, which printed unknown before without naming what it lacks;
        // 13 with the two failure objects that named the unknown cause
        // without the constructor
        // hover_cmd.rs, unplaced: a size of the app's frame in the tree the
        //   runner read (an element with no area or off the screen is the
        //   flow's)
        // federation/merge.rs, failed_node_cause: a cause in the report a
        //   node gave for its first failed flow
        // 15 with those two, which printed unknown before without naming
        // what they lack
        // push_cmd.rs, failure: adb or simctl exiting non-zero for a push
        //   (an app with no receiver, held back or a device with no root
        //   shell is now named); 16 with it
        // cleanup_cmd.rs, run: a typed reason from simctl or adb for what
        //   it refused, when the first close that did not happen failed on
        //   a tool that exited in failure (every close is typed and judged;
        //   only those exits stay unknown); 17 with it
        ("sim", 17),
    ]);
    assert_eq!(counted.unjudged, expected);
    assert_eq!(
        counted.unnamed,
        Vec::<String>::new(),
        "a call that gives no words for the evidence it lacks"
    );
    assert_eq!(
        counted.built_elsewhere,
        Vec::<String>::new(),
        "the variant is built by its constructor alone"
    );
}

#[test]
fn a_pattern_and_a_test_are_not_places_that_build_one() {
    let variant = ["CliError", "Other"].join("::");
    let built = format!("Err({variant}(why))\n.map_err({variant})?;\nlet fail = {variant};\n");
    assert_eq!(bare(&built), 3);
    let matched = format!(
        "{variant}(sentence) => sentence,\nlet {variant}(why) = bad else {{\nErr({variant}(_)) | Err(x) => 1,\n"
    );
    assert_eq!(bare(&matched), 0);
    let arm = format!("Kind::Emulator => {variant}(why),\n");
    assert_eq!(bare(&arm), 1);
    let tested = format!("fn a() {{}}\n#[cfg(test)]\nmod tests {{ {variant}(x) }}\n");
    assert_eq!(bare(&shipped(&tested)), 0);
    let call = ["CliError", "unjudged("].join("::");
    let named = format!(
        "{call}\"the tool's exit status\", said)\n{call}\n    why, said)\n{call}\"\", said)"
    );
    assert_eq!(
        lacking(&named),
        vec![Some("the tool's exit status"), None, Some("")]
    );
    let unless = ["CliError", "unjudged_unless("].join("::");
    let failure = ["Failure", "unjudged("].join("::");
    let others = format!("{failure}\"a read\", code, said)\n{unless}\"a code\", party, said)");
    assert_eq!(lacking(&others), vec![Some("a read"), Some("a code")]);
}
