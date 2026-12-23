use crate::runtime_permission::parse_granted_runtime_permissions;
/// Verbatim from `dumpsys package` on an API 33 emulator, including the
/// section that follows — the parser has to know where to stop, and a
/// sample written by hand would not have taught it that.
const DUMPSYS_REAL: &str = "\
requested permissions:
  android.permission.INTERNET
  android.permission.ACCESS_FINE_LOCATION
install permissions:
  android.permission.INTERNET: granted=true
runtime permissions:
  android.permission.POST_NOTIFICATIONS: granted=false, flags=[ USER_SENSITIVE_WHEN_GRANTED|USER_SENSITIVE_WHEN_DENIED]
  android.permission.ACCESS_FINE_LOCATION: granted=true, flags=[ USER_SENSITIVE_WHEN_GRANTED|USER_SENSITIVE_WHEN_DENIED]
  android.permission.ACCESS_COARSE_LOCATION: granted=false, flags=[ USER_SENSITIVE_WHEN_GRANTED|USER_SENSITIVE_WHEN_DENIED]
  android.permission.CAMERA: granted=true, flags=[ USER_SENSITIVE_WHEN_GRANTED|USER_SENSITIVE_WHEN_DENIED]

User 0: ceDataInode=1234 installed=true hidden=false
";

#[test]
fn reads_only_the_granted_runtime_permissions() {
    let granted = parse_granted_runtime_permissions(DUMPSYS_REAL);
    assert_eq!(
        granted,
        vec![
            "android.permission.ACCESS_FINE_LOCATION",
            "android.permission.CAMERA"
        ]
    );
}

/// The install permissions above are also `granted=true`, and revoking
/// one is not something the runtime section asked for.
#[test]
fn stays_out_of_the_neighbouring_sections() {
    assert!(
        !parse_granted_runtime_permissions(DUMPSYS_REAL)
            .contains(&"android.permission.INTERNET".to_string())
    );
}

#[test]
fn an_app_holding_nothing_yields_nothing() {
    assert!(parse_granted_runtime_permissions("runtime permissions:\n\nUser 0:").is_empty());
    assert!(parse_granted_runtime_permissions("").is_empty());
}

use super::*;

#[test]
fn parses_emulator_device_line() {
    let line = "emulator-6554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64a transport_id:1\n";
    let devs = parse_devices_stdout(line).unwrap();
    assert_eq!(devs.len(), 1);
    assert_eq!(devs[0].serial, "emulator-6554");
    assert_eq!(devs[0].state, "device");
    assert_eq!(devs[0].transport_id.as_deref(), Some("1"));
}

/// The device side comes first, and this is the whole judgement.
///
/// `adb reverse <remote> <local>` reads device-then-host, and
/// `adb forward <local> <remote>` reads host-then-device — the two
/// subcommands take their pair in opposite orders. Swapping them
/// costs nothing at the adb layer (both are ports, both parse) and
/// gives the device a route to a port nothing is listening on.
#[test]
fn reverse_names_the_device_port_before_the_host_port() {
    assert_eq!(
        reverse_argv(8080, 3000),
        vec!["reverse", "tcp:8080", "tcp:3000"]
    );
    assert_eq!(
        unreverse_argv(8080),
        vec!["reverse", "--remove", "tcp:8080"]
    );
}

/// Verbatim from `adb -s emulator-5554 reverse --list` with one open
/// (2026-09-25), plus a second line of the same shape. The first
/// column is `host-34`: the transport, not the serial this test used
/// to put there. A parser that filtered on the serial would read
/// nothing out of a listing that has two routes in it.
#[test]
fn reads_the_open_reverses() {
    let listing = "host-34 tcp:6001 tcp:6001\nhost-34 tcp:8080 tcp:3000\n";
    assert_eq!(
        parse_reverse_list(listing),
        Ok(vec![(6001, 6001), (8080, 3000)])
    );
}

/// An empty listing is the ordinary answer on a device with none
/// open, and it must not read as "one, on port zero".
#[test]
fn a_device_with_nothing_open_reads_as_nothing() {
    assert_eq!(parse_reverse_list(""), Ok(Vec::new()));
    assert_eq!(parse_reverse_list("\n"), Ok(Vec::new()));
}

/// A line that is not a pair of tcp ports fails the read and is given
/// back, instead of leaving the list one entry short.
#[test]
fn a_line_that_is_not_a_pair_fails_the_read() {
    let mut refused = 0;
    for line in [
        "host-34 tcp:8081 localabstract:devtools",
        "host-34 tcp:8081",
        "tcp:8081 tcp:9000",
        "host-34 tcp:8081 tcp:9000 extra",
        "host-34 tcp:8081 tcp:99999",
        "(reverse) tcp:8081 -> tcp:9000",
    ] {
        let listing = format!("host-34 tcp:6001 tcp:6001\n{line}\n");
        assert_eq!(
            parse_reverse_list(&listing),
            Err(line.to_string()),
            "{line}"
        );
        refused += 1;
    }
    assert_eq!(refused, 6);
}

/// Verbatim from `dumpsys power` on API 36, before and after a
/// `KEYCODE_SLEEP` / `KEYCODE_WAKEUP` round trip.
#[test]
fn wakefulness_is_read_from_the_power_dump() {
    assert_eq!(
        parse_wakefulness("Power Manager State:\n  mWakefulness=Awake\n  mHalt=false\n"),
        Some(Wakefulness::Awake)
    );
    assert_eq!(
        parse_wakefulness("  mWakefulness=Asleep\n"),
        Some(Wakefulness::Asleep)
    );
    assert_eq!(
        parse_wakefulness("  mWakefulness=Dozing\n"),
        Some(Wakefulness::Dozing)
    );
}

/// A dump with no such line is a dump this could not read, and that
/// is a third answer. Calling it `Asleep` would have a caller wake a
/// device that was never measured and trust what came next.
#[test]
fn a_power_dump_without_the_line_is_not_asleep() {
    assert_eq!(parse_wakefulness(""), None);
    assert_eq!(parse_wakefulness("Power Manager State:\n"), None);
    assert_eq!(parse_wakefulness("  mWakefulness=Bananas\n"), None);
}

/// `stay_on_while_plugged_in` is a bitmask over charger types.
/// Measured: `svc power stayon true` writes 7, `false` writes 0.
#[test]
fn stay_awake_reads_the_bitmask_as_a_yes_or_no() {
    assert_eq!(parse_stay_awake("7\n"), Some(true));
    assert_eq!(parse_stay_awake("1\n"), Some(true));
    assert_eq!(parse_stay_awake("0\n"), Some(false));
}

/// `settings get` answers `null` for a key nobody has written. That
/// is "unset", not "off" — the difference is whether anyone chose.
#[test]
fn an_unwritten_stay_awake_setting_is_not_a_no() {
    assert_eq!(parse_stay_awake("null\n"), None);
    assert_eq!(parse_stay_awake(""), None);
    assert_eq!(parse_stay_awake("not a number\n"), None);
}

/// Verbatim from `dumpsys activity activities` on API 36 with the
/// fixture app in front.
///
/// The dump carries two lines that look interchangeable, and on a
/// settled screen they agree — which is why the two here are made to
/// disagree. `ResumedActivity:` is the one this reads; a version of
/// the parser that reached for `topResumedActivity=` passed against
/// a dump where both said the same thing, and would have gone on
/// passing while answering a different question.
#[test]
fn the_resumed_activity_is_read_and_not_the_top_one() {
    let dump = "  Task{...}\n    topResumedActivity=ActivityRecord{aaa u0 com.other.app/.Splash} t9}\n  ResumedActivity: ActivityRecord{27c287f u0 dev.smix.fixture/.ComposeActivity} t2095}\n";
    assert_eq!(
        parse_resumed_activity(dump),
        Some(("dev.smix.fixture".into(), ".ComposeActivity".into()))
    );
}

/// A lock screen, or a device mid-boot, has nothing resumed. That is
/// an answer and not a failure, so it has to be distinguishable from
/// one — and from a package named the empty string.
#[test]
fn a_dump_with_nothing_resumed_reads_as_nothing() {
    assert_eq!(parse_resumed_activity(""), None);
    assert_eq!(parse_resumed_activity("  mResumedActivity: null\n"), None);
    assert_eq!(
        parse_resumed_activity("  ResumedActivity: ActivityRecord{27c u0 /} t1}\n"),
        None
    );
}

#[test]
fn resumed_activity_distinguishes_absence_from_an_unread_component() {
    let cases = [
        (
            "  Task{...}\n    topResumedActivity=ActivityRecord{aaa u0 com.other.app/.Splash} t9}\n  ResumedActivity: ActivityRecord{27c287f u0 dev.smix.fixture/.ComposeActivity} t2095}\n",
            Resumed::Named {
                package: "dev.smix.fixture".into(),
                activity: ".ComposeActivity".into(),
                user: Some(0),
                task: Some(2095),
            },
            Some(("dev.smix.fixture".into(), ".ComposeActivity".into())),
        ),
        ("ResumedActivity: null", Resumed::NoneResumed, None),
        ("ResumedActivity:", Resumed::Unparsed, None),
        ("", Resumed::EmptyDump, None),
        ("\n", Resumed::EmptyDump, None),
        ("  mResumedActivity: null\n", Resumed::NoLine, None),
        (
            "ResumedActivity: ActivityRecord{27c u0 /} t1}",
            Resumed::Unparsed,
            None,
        ),
    ];
    let mut checked = 0;
    for (dump, detailed, compatible) in cases {
        assert_eq!(parse_resumed(dump), detailed, "{dump:?}");
        assert_eq!(parse_resumed_activity(dump), compatible, "{dump:?}");
        checked += 1;
    }
    assert_eq!(checked, 7);
}

#[test]
fn the_resumed_record_names_its_user_and_task() {
    let numbers = |line: &str| match parse_resumed(line) {
        Resumed::Named { user, task, .. } => (user, task),
        other => panic!("{line:?} read as {other:?}"),
    };
    assert_eq!(
        numbers(
            "  ResumedActivity: ActivityRecord{103373449 u0 dev.smix.fixture/.MainActivity t23}\n"
        ),
        (Some(0), Some(23))
    );
    assert_eq!(
        numbers("  ResumedActivity: ActivityRecord{2b1 u10 dev.smix.fixture/.MainActivity t7}"),
        (Some(10), Some(7))
    );
    assert_eq!(
        numbers("  ResumedActivity: ActivityRecord{2b1 dev.smix.fixture/.MainActivity}"),
        (None, None),
        "a record without them does not say a user or a task"
    );
}

#[test]
fn every_resumed_activity_line_is_counted() {
    let one = "  topResumedActivity=ActivityRecord{1 u0 a.b/.C t2}\n  mResumedActivity: null\n  ResumedActivity: ActivityRecord{1 u0 a.b/.C t2}\n";
    assert_eq!(resumed_lines(one), 1, "only the display-level line counts");
    let two = format!("{one}  ResumedActivity: ActivityRecord{{3 u0 d.e/.F t4}}\n");
    assert_eq!(resumed_lines(&two), 2);
    assert_eq!(resumed_lines("  mFocusedApp=null\n"), 0);
}

/// The whole crash buffer of emulator-5554, recorded 2026-09-23.
///
/// Four banners, so four reports. The count is a fact about this
/// recording: two Java crashes, libc's signal line for a native one,
/// and the tombstone `debuggerd` wrote for the same native crash.
const CRASH_BUFFER: &str =
    include_str!("../../smix-sdk/tests/fixtures/logcat/crash-buffer.threadtime.txt");

#[test]
fn every_banner_in_a_real_buffer_starts_a_report() {
    let reports = parse_crash_buffer(CRASH_BUFFER);
    assert_eq!(reports.len(), 4, "four banners in the recorded buffer");
    assert_eq!(
        reports[0].summary,
        "*** FATAL EXCEPTION IN SYSTEM PROCESS: batterystats-handler"
    );
    assert_eq!(reports[0].when, "09-23 03:22:12.506");
    assert_eq!(reports[1].summary, "FATAL EXCEPTION: main");
    assert_eq!(
        reports[2].summary.split(',').next().unwrap(),
        "Fatal signal 11 (SIGSEGV)"
    );
    assert!(reports[3].summary.starts_with("*** *** ***"));
}

/// Three different shapes name the process, and one names none.
/// The nameless one is still a crash and is still reported.
#[test]
fn a_report_names_its_process_when_the_buffer_does() {
    let reports = parse_crash_buffer(CRASH_BUFFER);
    assert_eq!(
        reports[0].process, "",
        "the system-process banner names a thread, not a process"
    );
    assert_eq!(reports[1].process, "com.android.phone");
    assert_eq!(reports[2].process, "libgoldfish-ril");
    assert_eq!(reports[3].process, "/vendor/bin/hw/libgoldfish-rild");
}

/// Every line between two banners belongs to the earlier one, and
/// the lines before the first banner belong to no report at all —
/// logcat's own `--------- beginning of crash` among them.
#[test]
fn a_reports_lines_are_the_buffers_lines() {
    let reports = parse_crash_buffer(CRASH_BUFFER);
    let kept: usize = reports.iter().map(|r| r.lines.len()).sum();
    let banners = CRASH_BUFFER
        .lines()
        .filter(|l| l.contains(" F ") || l.contains(" E "))
        .count();
    assert_eq!(kept, banners, "every log line lands in exactly one report");
    assert!(
        reports[1]
            .lines
            .iter()
            .any(|l| l.contains("Process: com.android.phone, PID: 901"))
    );
    assert!(
        !reports[0]
            .lines
            .iter()
            .any(|l| l.contains("beginning of crash"))
    );
}

/// A device that has not crashed answers with an empty buffer, and
/// an empty buffer is an empty list rather than an error. "Nothing
/// crashed" is the ordinary answer, and the one a caller will bet on.
#[test]
fn a_device_that_has_not_crashed_reports_nothing() {
    assert!(parse_crash_buffer("").is_empty());
    assert!(parse_crash_buffer("--------- beginning of crash\n").is_empty());
}

// red when the async client gives the list the limit of a transfer
#[test]
fn what_only_the_adb_server_answers_has_the_server_s_limit() {
    for subcommand in ["devices", "forward"] {
        assert_eq!(
            command_limit(subcommand),
            bounded::SERVER_BOUND,
            "{subcommand}"
        );
    }
    assert_eq!(command_limit("push").as_secs(), 300);
}
