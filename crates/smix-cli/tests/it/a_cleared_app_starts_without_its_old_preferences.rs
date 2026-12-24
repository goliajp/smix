//! `sim clear-data`, `sim uninstall` and the flow step `clearUserDefaults`
//! say they are done only when the app's next start would not find the
//! preferences they were to take away.
//!
//! What is judged is what that start reads, not which call took the
//! preferences away, and not what `defaults` says of them: on iOS 27.0
//! asking it by path makes the old values go.

use super::a_device_change_is_read_back::{APP, read_back};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::SIMULATOR;
use super::a_simulator_whose_registry_tore_between_two_flows::{a_runner, answers};
use super::preferences_stand_in::{Runtime, Simulator};
use super::read_back_results::done;

const KEY: &str = "fixture-written";
const OLD: &str = "written-1798073754178";
const OTHER: &str = "fixture-other";
const HAD: &[(&str, &str)] = &[(KEY, OLD), (OTHER, "kept")];

/// Run `sim <verb>` on the app and hold its result against its next start.
fn starts_from_nothing_after(verb: &str, runtime: Runtime, sim: &Simulator) {
    let args = ["sim", verb, "--device", SIMULATOR, "--app", APP];
    let said = done(&sim.host, &args);
    assert_eq!(
        sim.next_start_reads(KEY),
        None,
        "{runtime:?}: `sim {verb}` said verified={}, and the app's next start reads its old \
         preference; xcrun was asked {:#?}",
        said["verified"],
        sim.host.asked_xcrun()
    );
    read_back(&said, Ok(()));
}

/// An app that wrote preferences, whose next start reads them.
fn an_app_with_preferences(runtime: Runtime) -> Simulator {
    let sim = Simulator::new(runtime, HAD);
    assert_eq!(sim.next_start_reads(KEY).as_deref(), Some(OLD));
    sim
}

#[test]
fn an_ios_27_app_whose_data_was_cleared_starts_without_its_old_preferences() {
    let sim = an_app_with_preferences(Runtime::Ios27);
    starts_from_nothing_after("clear-data", Runtime::Ios27, &sim);
}

/// The state an earlier clear left: no plist, and cfprefsd still holds what
/// was in it. No plist on disk is not an app with no preferences.
#[test]
fn an_ios_27_app_whose_plist_was_gone_already_starts_without_its_old_preferences() {
    let sim = an_app_with_preferences(Runtime::Ios27);
    std::fs::remove_file(sim.plist()).expect("it is there");
    assert_eq!(sim.next_start_reads(KEY).as_deref(), Some(OLD));
    starts_from_nothing_after("clear-data", Runtime::Ios27, &sim);
}

#[test]
fn an_ios_27_app_that_was_uninstalled_starts_without_its_old_preferences() {
    let sim = an_app_with_preferences(Runtime::Ios27);
    starts_from_nothing_after("uninstall", Runtime::Ios27, &sim);
}

#[test]
fn an_app_on_an_older_runtime_starts_without_its_old_preferences() {
    for verb in ["clear-data", "uninstall"] {
        let sim = an_app_with_preferences(Runtime::Older);
        starts_from_nothing_after(verb, Runtime::Older, &sim);
    }
}

/// An app that never wrote a preference is in the state asked for, and
/// `defaults` finding no domain is no failure of the command.
#[test]
fn an_app_that_never_had_preferences_is_cleared_and_uninstalled() {
    for runtime in [Runtime::Ios27, Runtime::Older] {
        for verb in ["clear-data", "uninstall"] {
            starts_from_nothing_after(verb, runtime, &Simulator::new(runtime, &[]));
        }
    }
}

#[test]
fn an_app_cleared_twice_in_a_row_is_cleared_both_times() {
    for runtime in [Runtime::Ios27, Runtime::Older] {
        let sim = an_app_with_preferences(runtime);
        starts_from_nothing_after("clear-data", runtime, &sim);
        starts_from_nothing_after("clear-data", runtime, &sim);
    }
}

/// Preferences the simulator still answers with fail the clear, and no
/// answer is told as none.
#[test]
fn a_clear_goes_by_what_the_simulator_answers_afterwards() {
    let args = ["sim", "clear-data", "--device", SIMULATOR, "--app", APP];
    let sim = an_app_with_preferences(Runtime::Ios27);
    sim.a_read_says("echo '{ a = b; }'; exit 0");
    let out = sim.host.run(&args);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("still answers"), "{}", text(&out));

    let sim = an_app_with_preferences(Runtime::Ios27);
    sim.a_read_says("printf '{\\n}\\n'; exit 0");
    read_back(&done(&sim.host, &args), Ok(()));

    let sim = an_app_with_preferences(Runtime::Ios27);
    sim.a_read_says("echo 'Process spawn via launchd failed.' >&2; exit 1");
    let said = done(&sim.host, &args);
    read_back(
        &said,
        Err("still holds preferences of the app was not read"),
    );
}

/// `defaults` that finds nothing where the plist holds values did not
/// delete them.
#[test]
fn preferences_that_defaults_did_not_find_fail_the_clear() {
    let sim = an_app_with_preferences(Runtime::Ios27);
    sim.finds_nothing();
    let out = sim
        .host
        .run(&["sim", "clear-data", "--device", SIMULATOR, "--app", APP]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("holds it"), "{}", text(&out));
}

/// Run a flow whose one step deletes the app's `KEY`: the step passes, and
/// the app's next start does not read it.
fn a_flow_deletes_the_key(runtime: Runtime, sim: &Simulator) {
    let flow = sim.host.at("flow.yaml");
    let step = format!("appId: {APP}\n---\n- clearUserDefaults: {{ keys: [{KEY}] }}\n");
    std::fs::write(&flow, step).expect("the temp dir is writable");
    let claim = [
        "lease", "claim", "--device", SIMULATOR, "--reason", "a test",
    ];
    let claimed = sim.host.run(&claim);
    assert!(claimed.status.success(), "{}", text(&claimed));
    let port = a_runner().to_string();
    let line = [
        "run",
        &flow,
        "--platform",
        "ios",
        "--device",
        SIMULATOR,
        "--runner-port",
        &port,
        "--animations",
        "--json",
    ];
    let out = sim.host.command(&line).output().expect("smix runs");
    let said = answers(&out);
    assert_eq!(said.len(), 1, "{}", text(&out));
    assert_eq!(
        sim.next_start_reads(KEY),
        None,
        "{runtime:?}: the flow said ok={}, and the app's next start still reads the key it \
         deleted; xcrun was asked {:#?}",
        said[0]["ok"],
        sim.host.asked_xcrun()
    );
    assert_eq!(said[0]["ok"], true, "{}", text(&out));
}

#[test]
fn a_key_a_flow_deleted_on_ios_27_is_not_read_at_the_next_start() {
    let sim = an_app_with_preferences(Runtime::Ios27);
    a_flow_deletes_the_key(Runtime::Ios27, &sim);
    assert_eq!(sim.next_start_reads(OTHER).as_deref(), Some("kept"));
}

#[test]
fn a_key_a_flow_deleted_on_an_older_runtime_is_not_read_at_the_next_start() {
    let sim = an_app_with_preferences(Runtime::Older);
    a_flow_deletes_the_key(Runtime::Older, &sim);
    assert_eq!(sim.next_start_reads(OTHER).as_deref(), Some("kept"));
}

/// A key that is not there is the state the step asks for, with other
/// preferences beside it or with none.
#[test]
fn a_key_that_was_never_written_is_deleted_by_a_flow() {
    for runtime in [Runtime::Ios27, Runtime::Older] {
        a_flow_deletes_the_key(runtime, &Simulator::new(runtime, &[]));
        let sim = Simulator::new(runtime, &[(OTHER, "kept")]);
        a_flow_deletes_the_key(runtime, &sim);
        assert_eq!(sim.next_start_reads(OTHER).as_deref(), Some("kept"));
    }
}

/// The language `sim settings` says the app set for itself.
fn own_language(runtime: Runtime, had: &[(&str, &str)]) -> serde_json::Value {
    let sim = Simulator::new(runtime, had);
    let args = [
        "sim", "settings", "--device", SIMULATOR, "--app", APP, "--json",
    ];
    let out = sim.host.run(&args);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = answers(&out);
    assert_eq!(said.len(), 1, "{}", text(&out));
    assert_eq!(said[0]["app"]["id"], APP, "{}", said[0]);
    said[0]["app"]["ownLanguage"].clone()
}

#[test]
fn an_ios_27_app_s_own_language_is_read() {
    assert_eq!(
        own_language(Runtime::Ios27, &[("AppleLanguages", "(fr)")]),
        "fr"
    );
}

#[test]
fn an_older_app_s_own_language_is_read_and_none_is_none() {
    assert_eq!(
        own_language(Runtime::Older, &[("AppleLanguages", "(fr)")]),
        "fr"
    );
    for runtime in [Runtime::Ios27, Runtime::Older] {
        assert!(own_language(runtime, HAD).is_null());
        assert!(own_language(runtime, &[]).is_null());
    }
}

/// An app with no container has its preferences under its name.
#[test]
fn an_app_without_a_container_has_its_language_read_by_name() {
    for simctl_says in ["echo 'No such file or directory' >&2; exit 2", "exit 0"] {
        let sim = Simulator::new(Runtime::Older, &[("AppleLanguages", "(fr)")]);
        sim.has_no_container(simctl_says);
        let args = [
            "sim", "settings", "--device", SIMULATOR, "--app", APP, "--json",
        ];
        let out = sim.host.run(&args);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        assert_eq!(answers(&out)[0]["app"]["ownLanguage"], "fr");
    }
}

/// A language that could not be read is not told as none.
#[test]
fn an_app_s_language_that_was_not_read_fails_the_command() {
    let sim = an_app_with_preferences(Runtime::Ios27);
    // the device's own settings are read first, and those reads go well
    sim.a_read_says(&format!(
        "case \"$2\" in *{APP}*) echo 'Process spawn via launchd failed.' >&2; exit 1;; esac"
    ));
    let args = [
        "sim", "settings", "--device", SIMULATOR, "--app", APP, "--json",
    ];
    let out = sim.host.run(&args);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("via launchd failed"), "{}", text(&out));
}

/// `defaults` refused with `words` and printed nothing.
fn refused(out: &std::process::Output, words: &str) {
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    assert_eq!(String::from_utf8_lossy(&out.stderr), words);
}

/// The stand-in against the recorded rounds: the same questions in the same
/// order get the same answers, and the next start reads the same thing.
#[test]
fn the_ios_27_stand_in_answers_as_the_recorded_clears_did() {
    let read = format!("Error: Domain '{APP}' not found.\n");
    let deleted = format!("{read}Defaults have not been changed.\n");
    for asked_by_path in [false, true] {
        let sim = an_app_with_preferences(Runtime::Ios27);
        let path = sim.path_domain();
        if asked_by_path {
            refused(&sim.defaults(&["read", APP, KEY]), &read);
            let out = sim.defaults(&["read", &path, KEY]);
            assert_eq!(out.status.code(), Some(0));
            assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{OLD}\n"));
        }
        refused(&sim.defaults(&["delete", APP]), &deleted);
        std::fs::remove_dir_all(sim.host.at("container/Library")).expect("it is there");
        if asked_by_path {
            refused(&sim.defaults(&["read", APP, KEY]), &read);
            assert_eq!(sim.next_start_reads(KEY).as_deref(), Some(OLD));
            assert_eq!(sim.defaults(&["read", &path, KEY]).status.code(), Some(1));
        }
        let want = (!asked_by_path).then_some(OLD);
        assert_eq!(sim.next_start_reads(KEY).as_deref(), want);
    }
}
