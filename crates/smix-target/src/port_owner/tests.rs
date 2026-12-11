use super::*;

// Measured 2026-09-19, inside a release dry-run: plain
// `lsof -nP -iTCP -sTCP:LISTEN` sat for 151 s at ~0% CPU while
// `lsof -b -w` with the same query answered in 0.97 s with the same
// 264 lines. Every `smix run` started in that window died at its
// 120 s ceiling before printing a step. Asking about sockets needs
// none of the path and mount lookups `-b` leaves out.
#[test]
fn a_socket_question_never_makes_the_blocking_kernel_calls() {
    let args = socket_lsof_args(&["-iTCP", "-sTCP:LISTEN", "-FpPn"]);
    assert_eq!(&args[..3], ["-b", "-w", "-nP"]);
    assert_eq!(&args[3..], ["-iTCP", "-sTCP:LISTEN", "-FpPn"]);
}

fn owners(v: &[&str]) -> Authority {
    Authority::Consulted(v.iter().map(|s| s.to_string()).collect())
}

const NONE: Authority = Authority::Consulted(Vec::new());

#[test]
fn a_relay_on_the_port_is_asked_about_rather_than_refused() {
    // What `ask_android` does when adb names nobody, expressed over
    // the decision rather than the shell: a port served by something
    // that cannot say which device it reaches is driven with a
    // warning, not refused. The gate's wire-recording proxy is
    // exactly that, and refusing it stopped a dry run.
    let v = decide(
        28090,
        Some("emulator-6554"),
        &Authority::Unavailable {
            why: "1 process(es) serve the port and none of them names a device".into(),
        },
    );
    let Verdict::Proceed { unchecked, .. } = v else {
        panic!("a relay that cannot name its device must not be refused");
    };
    assert!(unchecked.is_some(), "and it must not be silent about it");
}

#[test]
fn adb_forwards_are_read_by_local_port_not_remote() {
    // The shape of `adb forward --list` on the machine where this was
    // found, the serials moved to ports no emulator takes. Every row's remote is 28080, so a parser reading
    // the wrong column agrees with everything.
    let text = "emulator-6556 tcp:28080 tcp:28080\n\
                    emulator-6556 tcp:22089 tcp:28080\n\
                    emulator-6554 tcp:28090 tcp:28080\n";
    assert_eq!(parse_adb_forwards(text, 28090), vec!["emulator-6554"]);
    assert_eq!(parse_adb_forwards(text, 28080), vec!["emulator-6556"]);
    assert_eq!(parse_adb_forwards(text, 22089), vec!["emulator-6556"]);
    assert!(parse_adb_forwards(text, 22087).is_empty());
}

#[test]
fn adb_forwards_survive_the_header_and_blank_lines() {
    assert!(parse_adb_forwards("List of devices attached\n\n", 28090).is_empty());
}

#[test]
fn simulator_runner_names_its_device_in_its_path() {
    // Verbatim, truncated: the pid listening on 22087.
    let cmd = "/Users/x/Library/Developer/CoreSimulator/Devices/\
                   5D087114-ECB3-443C-8DDB-40EEF9CFB90C/data/Containers/Bundle/\
                   Application/28EBF37A/SmixRunnerUITests-Runner.app/SmixRunner";
    assert_eq!(
        udid_from_command(cmd).as_deref(),
        Some("5D087114-ECB3-443C-8DDB-40EEF9CFB90C")
    );
}

#[test]
fn device_runner_names_its_device_in_its_destination() {
    let cmd = "xcodebuild test-without-building -destination id=00008120-0000000000A1D2E3 -quiet";
    assert_eq!(
        udid_from_command(cmd).as_deref(),
        Some("00008120-0000000000A1D2E3")
    );
}

#[test]
fn a_simulator_destination_names_its_device_after_the_platform() {
    let cmd = "xcodebuild test -project SmixRunner.xcodeproj -scheme SmixRunner \
                   -destination platform=iOS Simulator,id=5D087114-ECB3-443C-8DDB-40EEF9CFB90C \
                   -derivedDataPath .smix/runner/dd";
    assert_eq!(
        udid_from_command(cmd).as_deref(),
        Some("5D087114-ECB3-443C-8DDB-40EEF9CFB90C")
    );
}

#[test]
fn a_command_naming_no_device_yields_none() {
    assert_eq!(udid_from_command("/usr/bin/nc -l 22087"), None);
}

// 2026-09-26: a browser helper held port 55726 as the local end of an
// outgoing connection, and its `--field-trial…id=…` argument was read
// as a second device on the runner's port.
#[test]
fn an_id_argument_that_is_not_a_destination_names_no_device() {
    let cmd = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome \
                   Framework.framework/Helpers/Google Chrome Helper --type=utility \
                   --utility-sub-type=network.mojom.NetworkService --lang=zh-CN \
                   --enable-features=Foo --variations-seed-version --trial-id=3190708989122997041";
    assert_eq!(udid_from_command(cmd), None);
}

#[test]
fn a_destination_id_without_a_device_shape_names_no_device() {
    assert_eq!(
        udid_from_command("xcodebuild -destination id=3190708989122997041"),
        None
    );
}

#[test]
fn only_processes_listening_on_the_port_are_asked_about() {
    let args = ios_listener_question(55726);
    assert!(args.iter().any(|a| a == "-iTCP:55726"), "{args:?}");
    assert!(args.iter().any(|a| a == "-sTCP:LISTEN"), "{args:?}");
    assert_eq!(&args[..3], ["-b", "-w", "-nP"]);
}

#[test]
fn agreeing_port_proceeds() {
    assert_eq!(
        decide(28090, Some("emulator-6554"), &owners(&["emulator-6554"])),
        Verdict::Proceed {
            device: Some("emulator-6554".into()),
            unchecked: None
        }
    );
}

#[test]
fn disagreeing_port_refuses_and_names_both_sides() {
    let v = decide(28080, Some("emulator-6554"), &owners(&["emulator-6556"]));
    let Verdict::Refuse { reason } = v else {
        panic!("a port reaching another device must not proceed");
    };
    // Both halves, or the reader cannot tell which way round it is.
    assert!(reason.contains("emulator-6554"), "reason: {reason}");
    assert!(reason.contains("emulator-6556"), "reason: {reason}");
    assert!(reason.contains("28080"), "reason: {reason}");
}

#[test]
fn a_port_that_reaches_nobody_is_the_connections_story() {
    // The first cut refused here, and it cost two true sentences:
    // an iOS runner that died mid-corpus produced "no evidence it
    // reaches <udid>" on the retry, where "nothing is listening on
    // that port" was both true and actionable.
    //
    // Nothing is given up. This guard exists to catch a port that
    // reaches SOMEONE ELSE; a port that reaches nobody carries no
    // action to any device, so there is nothing to protect.
    assert_eq!(
        decide(28080, Some("emulator-6554"), &NONE),
        Verdict::Proceed {
            device: Some("emulator-6554".into()),
            unchecked: None
        }
    );
}

#[test]
fn two_claimants_refuse() {
    let v = decide(
        28080,
        Some("emulator-6554"),
        &owners(&["emulator-6554", "emulator-6556"]),
    );
    assert!(
        matches!(v, Verdict::Refuse { .. }),
        "an ambiguous port is not an agreeing port, even when one claimant is ours"
    );
}

#[test]
fn unnamed_adopts_the_single_owner_and_says_so() {
    assert_eq!(
        decide(28080, None, &owners(&["emulator-6556"])),
        Verdict::Proceed {
            device: Some("emulator-6556".into()),
            unchecked: None
        },
        "with no device named, the port's owner is the answer — stated, not assumed"
    );
}

#[test]
fn unaskable_authority_proceeds_but_never_silently() {
    let v = decide(
        22087,
        Some("00008120-001"),
        &Authority::Unavailable {
            why: "no listener on the port".into(),
        },
    );
    let Verdict::Proceed { device, unchecked } = v else {
        panic!("refusing here would break a route this cannot measure");
    };
    assert_eq!(device.as_deref(), Some("00008120-001"));
    let said = unchecked.expect("an unverified pairing must say it is unverified");
    assert!(said.contains("22087"), "said: {said}");
    assert!(said.contains("00008120-001"), "said: {said}");
}

#[test]
fn unaskable_authority_with_no_device_named_proceeds_but_says_so() {
    // Naming nothing means there is no aim to contradict, and
    // something is serving the port. The first cut refused here and
    // turned away every runner reached by means this cannot
    // interrogate — a tunnel, or the in-process mock two adapter
    // tests drive. That bought no safety: the danger this guards
    // against is a named device being silently replaced, and there
    // is no name here to replace.
    let v = decide(
        22087,
        None,
        &Authority::Unavailable {
            why: "1 process(es) serve the port and none of them names a device".into(),
        },
    );
    let Verdict::Proceed { device, unchecked } = v else {
        panic!("refusing here turns away routes that cannot be interrogated");
    };
    assert_eq!(device, None);
    assert!(
        unchecked.is_some_and(|s| s.contains("22087")),
        "an unverified pairing must still say it is unverified"
    );
}

#[test]
fn unnamed_with_no_owner_leaves_the_story_to_the_connection() {
    // The first cut refused here, and it cost the SDK's own test of
    // the lazy path its message: with nothing named and nothing on
    // the port, the accurate sentence is "no runner is listening",
    // and this guard was overwriting it with a remark about claims.
    // The safety this guard exists for — a named device silently
    // replaced — has no subject here.
    assert_eq!(
        decide(28080, None, &NONE),
        Verdict::Proceed {
            device: None,
            unchecked: None
        }
    );
}
