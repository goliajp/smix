//! The same commands on an iOS simulator, through a stand-in `xcrun`.
//!
//! Every read back on a simulator is a `simctl` call, and none of them had
//! a test that ran the command: the device list after a shutdown, the
//! simulator's launchd after a launch, the app's container after its data
//! was cleared, the PosterBoard store after a repair.

use super::a_device_change_is_read_back::{APP, Host, done, read_back, reason_of};
use super::a_scope_is_taken_in_turn::text;

/// A UDID of a made-up shape.
pub(super) const SIMULATOR: &str = "5A5A5A5A-0000-4000-8000-0000000051A1";

/// What the stand-in list says on stderr when it is made to fail.
pub(super) const LIST_FAILS: &str = "CoreSimulator is not answering";

/// The arms of one simulator: off until `bootstatus` is asked for it and
/// `Booted` while the file `on` is there. The device list fails while
/// `list-fails` is there and has no device while `unlisted` is. The
/// defaults it is asked for are all unset.
pub(super) fn simulator(host: &Host) -> String {
    format!(
        "simctl\\ list\\ devices*) \
         if [ -e '{fails}' ]; then echo '{LIST_FAILS}' >&2; exit 1; fi; \
         if [ -e '{unlisted}' ]; then echo '{{\"devices\":{{}}}}'; exit 0; fi; \
         state=Shutdown; if [ -e '{on}' ]; then state=Booted; fi; \
         echo '{{\"devices\":{{\"com.apple.CoreSimulator.SimRuntime.iOS-26-5\":[{{\
         \"udid\":\"{SIMULATOR}\",\"name\":\"stand-in phone\",\"state\":\"'\"$state\"'\",\
         \"isAvailable\":true}}]}}}}'; exit 0;;\n\
         simctl\\ bootstatus*) touch '{on}'; exit 0;;\n\
         simctl\\ spawn*defaults*) exit 1;;",
        fails = host.at("list-fails"),
        unlisted = host.at("unlisted"),
        on = host.at("on"),
    )
}

fn device() -> serde_json::Value {
    serde_json::json!({ "id": SIMULATOR, "kind": "simulator" })
}

/// The index of the first and of the last call that has `part` in it.
fn calls(asked: &[String], part: &str) -> (usize, usize) {
    let first = asked.iter().position(|l| l.contains(part));
    let last = asked.iter().rposition(|l| l.contains(part));
    match (first, last) {
        (Some(first), Some(last)) => (first, last),
        _ => panic!("xcrun was never asked `{part}`: {asked:?}"),
    }
}

/// A shutdown is read back from the device list, and what the list said
/// is what the result says when it is not "shut down".
#[test]
fn a_simulator_s_shutdown_is_read_back_from_the_device_list() {
    let cases = [
        ("rm -f '{on}'", Ok(())),
        (":", Err("still lists")),
        ("touch '{fails}'", Err(LIST_FAILS)),
        ("touch '{unlisted}'", Err("no longer lists")),
    ];
    let mut read = 0;
    for (on_shutdown, want) in cases {
        let host = Host::new("sim-shutdown");
        let on_shutdown = on_shutdown
            .replace("{on}", &host.at("on"))
            .replace("{fails}", &host.at("list-fails"))
            .replace("{unlisted}", &host.at("unlisted"));
        host.xcrun(&format!(
            "simctl\\ shutdown*) {on_shutdown}; exit 0;;\n{}",
            simulator(&host)
        ));
        // the ledger has to say smix booted it for a shutdown to go ahead
        let booted = host.run(&["sim", "boot", "--device", SIMULATOR]);
        assert_eq!(booted.status.code(), Some(0), "{}", text(&booted));
        let said = done(&host, &["sim", "shutdown", "--device", SIMULATOR]);
        assert_eq!(said["device"], device(), "{said}");
        read_back(&said, want);
        let asked = host.asked_xcrun();
        let (shutdown, _) = calls(&asked, "simctl shutdown");
        let (_, listed) = calls(&asked, "simctl list devices");
        assert!(
            shutdown < listed,
            "the device list was not read after the shutdown: {asked:?}"
        );
        read += 1;
    }
    assert_eq!(read, 4);
}

/// A launch is read back from the simulator's launchd: the app's job has
/// a pid while it runs.
#[test]
fn a_simulator_s_launch_is_read_back_from_its_launchd() {
    use super::a_read_back_says_how_long_it_looked::Looked::{ByVerb, FailedRead};
    let job = format!("UIKitApplication:{APP}[ab12][rb-legacy]");
    let unanswered = format!(
        "the read back failed: xcrun simctl spawn {SIMULATOR} launchctl list exited 1 (…ms): \
         launchd is not answering\n"
    );
    let cases = [
        (
            format!("printf '%s\\t0\\t%s\\n' 4242 '{job}'; exit 0"),
            Ok(()),
            ByVerb,
        ),
        (
            format!("printf '%s\\t0\\t%s\\n' - '{job}'; exit 0"),
            Err("has no process"),
            ByVerb,
        ),
        (
            "echo 'launchd is not answering' >&2; exit 1".to_string(),
            Err("launchd is not answering"),
            FailedRead(&unanswered),
        ),
    ];
    let mut read = 0;
    for (launchctl, want, looked) in cases {
        let host = Host::new("sim-launch");
        host.xcrun(&format!(
            "simctl\\ launch*) echo '{APP}: 4242'; exit 0;;\n\
             simctl\\ spawn*launchctl\\ list*) {launchctl};;\n{}",
            simulator(&host)
        ));
        let args = ["sim", "launch", "--device", SIMULATOR, "--app", APP];
        let said = super::read_back_results::done_as(&host, &args, looked);
        assert_eq!(said["device"], device(), "{said}");
        read_back(&said, want);
        if want.is_ok() {
            assert_eq!(
                said["after"],
                serde_json::json!({ "running": APP, "readThrough": "the simulator's launchd" }),
                "{said}"
            );
        } else {
            assert!(said["after"].is_null(), "{said}");
        }
        let asked = host.asked_xcrun();
        let (launch, _) = calls(&asked, "simctl launch");
        let (_, listed) = calls(&asked, "launchctl list");
        assert!(
            launch < listed,
            "launchd was not read after the launch: {asked:?}"
        );
        read += 1;
    }
    assert_eq!(read, 3);
}

/// Cleared data is read back from the app's container on this host: the
/// three directories the clear removes are gone, or the ones still there
/// are named.
#[test]
fn a_simulator_s_cleared_data_is_read_back_from_the_app_s_container() {
    let mut read = 0;
    for comes_back in [false, true] {
        let host = Host::new("sim-clear-data");
        let container = host.at("container");
        let documents = std::path::Path::new(&container).join("Documents");
        std::fs::create_dir_all(&documents).expect("the temp dir is writable");
        // something writes the directory again before the read back
        let again = if comes_back {
            format!("mkdir -p '{}'; ", documents.display())
        } else {
            String::new()
        };
        host.xcrun(&format!(
            "simctl\\ get_app_container*) \
             if [ -e '{seen}' ]; then {again}:; fi; touch '{seen}'; echo '{container}'; exit 0;;\n\
             simctl\\ spawn*defaults\\ delete*) exit 0;;\n{}",
            simulator(&host),
            seen = host.at("container-asked"),
        ));
        let said = done(
            &host,
            &["sim", "clear-data", "--device", SIMULATOR, "--app", APP],
        );
        assert_eq!(said["device"], device(), "{said}");
        if comes_back {
            read_back(&said, Err("still on disk"));
            read_back(&said, Err("Documents"));
        } else {
            read_back(&said, Ok(()));
            assert!(!documents.exists(), "the clear left {documents:?}");
        }
        let asked = host.asked_xcrun();
        let (first, last) = calls(&asked, "simctl get_app_container");
        assert!(
            first < last,
            "the container was not asked for again after the clear: {asked:?}"
        );
        read += 1;
    }
    assert_eq!(read, 2);
}

/// Nothing says which app is in front on a simulator, so an opened URL
/// reports none and makes no failed attempt to read one.
#[test]
fn an_opened_url_on_a_simulator_reads_no_app_in_front() {
    let host = Host::new("sim-openurl");
    host.xcrun(&simulator(&host));
    let args = ["sim", "openurl", "--device", SIMULATOR, "example://made-up"];
    let said = done(&host, &args);
    assert_eq!(said["device"], device(), "{said}");
    assert_eq!(said["why"], reason_of("sim openurl"), "{said}");
    assert!(said["after"].is_null(), "{said}");
    let out = host.run(&args);
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("was not read"),
        "an opened URL on a simulator reported a read nothing could make: {}",
        text(&out)
    );
    let asked = host.asked_xcrun();
    assert_eq!(
        asked
            .iter()
            .filter(|l| l.contains("simctl openurl"))
            .count(),
        2,
        "{asked:?}"
    );
}

/// A repair of a simulator that is off only removes the store: PosterBoard
/// writes the new one at the next boot, so there is nothing yet to read
/// and the result says that.
#[test]
fn a_repair_of_a_simulator_that_is_off_says_the_store_is_rebuilt_at_the_next_boot() {
    let host = Host::new("sim-repair");
    host.xcrun(&simulator(&host));
    let store = host
        .machine
        .join("Library/Developer/CoreSimulator/Devices")
        .join(SIMULATOR)
        .join("data/Library/Application Support/PRBPosterExtensionDataStore");
    // a configuration with no descriptor identifier
    let broken = store
        .join("61/Extensions/com.example.PosterExtension/configurations")
        .join("0C0C0C0C");
    std::fs::create_dir_all(&broken).expect("the temp dir is writable");
    let said = done(&host, &["sim", "repair", "--device", SIMULATOR]);
    assert_eq!(said["device"], device(), "{said}");
    assert!(!store.exists(), "the repair left {store:?}");
    read_back(&said, Err("next boot"));
    assert_eq!(
        said["after"],
        serde_json::json!({ "storeRemoved": true }),
        "{said}"
    );

    // nothing broken: the read of the store is the answer
    let said = done(&host, &["sim", "repair", "--device", SIMULATOR]);
    read_back(&said, Ok(()));
    assert!(said["after"].is_null(), "{said}");
}
