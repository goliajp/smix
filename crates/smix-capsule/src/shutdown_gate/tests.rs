use super::*;
use crate::runner_view::Unclear;

const SIM: &str = "0F0F0F0F-AAAA-BBBB-CCCC-444444444444";
const OTHER: &str = "0F0F0F0F-AAAA-BBBB-CCCC-555555555555";

fn listener(device: &str, port: u16, session: Session) -> Listener {
    Listener {
        port,
        device_id: device.into(),
        app_pid: 9000 + u32::from(port % 100),
        session,
    }
}

fn survey(listeners: Vec<Listener>, not_asked: &[&str]) -> Survey {
    Survey {
        listeners,
        not_asked: not_asked.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn verdict(device: &str, stopped: &StoppedByMe, read: Survey) -> HolderVerdict {
    unrecorded_holder_gate_with(device, stopped, || read)
}

fn refusal(v: HolderVerdict) -> String {
    match v {
        HolderVerdict::Refuse { why } => why,
        HolderVerdict::Proceed => panic!("the shutdown was let through"),
    }
}

// red when a session driving the simulator on another port than the one
// torn down is not asked about before the shutdown
#[test]
fn a_session_on_any_port_of_the_simulator_refuses_its_shutdown() {
    let read = survey(
        vec![
            listener(OTHER, 22095, Session::Pid(4000)),
            listener(SIM, 22096, Session::Pid(4100)),
        ],
        &[],
    );
    let why = refusal(verdict(SIM, &StoppedByMe::default(), read));
    for says in [
        "0F0F0F0F-AAAA-BBBB-CCCC-444444444444 was left running",
        "the runner on port 22096 is driven by `xcodebuild` session pid 4100",
        "ps -o pid=,lstart=,command= -p 4100",
    ] {
        assert!(why.contains(says), "does not say `{says}`: {why}");
    }
    assert!(
        !why.contains("4000"),
        "another device's session was named: {why}"
    );
}

// red when sessions that may drive the simulator are taken for none
#[test]
fn sessions_that_may_drive_the_simulator_refuse_its_shutdown() {
    let unclear = Unclear {
        pids: vec![40, 50],
        why: "two sessions name its device".into(),
    };
    let read = survey(vec![listener(SIM, 22095, Session::Unclear(unclear))], &[]);
    let why = refusal(verdict(SIM, &StoppedByMe::default(), read));
    assert!(
        why.contains("two sessions name its device (session pids 40, 50)"),
        "{why}"
    );
    assert!(why.contains("-p 40,50"), "{why}");
}

#[test]
fn unread_runner_facts_without_candidate_pids_still_refuse_shutdown() {
    let read = survey(
        vec![listener(
            SIM,
            22095,
            Session::Unclear(Unclear {
                pids: Vec::new(),
                why: "the runner's start time was not read".into(),
            }),
        )],
        &[],
    );
    let why = refusal(verdict(SIM, &StoppedByMe::default(), read));
    assert!(
        why.contains("the runner's start time was not read"),
        "{why}"
    );
    assert!(!why.contains("ps -o"), "{why}");
}

#[test]
fn a_runner_with_no_session_found_lets_the_shutdown_through() {
    let read = survey(vec![listener(SIM, 22095, Session::NotFound)], &[]);
    assert_eq!(
        verdict(SIM, &StoppedByMe::default(), read),
        HolderVerdict::Proceed
    );
}

// red when a survey whose tools did not run is read as nobody driving it
#[test]
fn a_survey_not_read_refuses_the_shutdown_and_names_the_tool() {
    let lsof = "`lsof` could not be run (No such file or directory), so which runners are \
                listening was not read";
    let why = refusal(verdict(
        SIM,
        &StoppedByMe::default(),
        survey(Vec::new(), &[lsof]),
    ));
    assert!(
        why.contains("whether a runner session drives it was not read"),
        "{why}"
    );
    assert!(why.contains(lsof), "{why}");
}

#[test]
fn a_session_and_an_unread_check_are_both_reported() {
    let pgrep = "`pgrep` could not be run";
    let read = survey(vec![listener(SIM, 22095, Session::Pid(4100))], &[pgrep]);
    let why = refusal(verdict(SIM, &StoppedByMe::default(), read));
    assert!(why.contains("session pid 4100"), "{why}");
    assert!(why.contains(pgrep), "{why}");
}

// red when the runner this invocation stopped, its session still exiting,
// is taken for somebody else's
#[test]
fn the_runner_this_invocation_stopped_is_not_a_holder() {
    let mut stopped = StoppedByMe::default();
    stopped.record(22095, 4100, 10);
    let exiting = || survey(vec![listener(SIM, 22095, Session::Pid(4100))], &[]);
    assert_eq!(
        holder_verdict(SIM, &stopped, exiting(), |_| Some(10)),
        HolderVerdict::Proceed
    );
    let reused = refusal(holder_verdict(SIM, &stopped, exiting(), |_| Some(11)));
    assert!(reused.contains("session pid 4100"), "{reused}");
    refusal(verdict(SIM, &stopped, exiting()));
    // another session on that port, or the same pid on another, is not it
    let other = survey(vec![listener(SIM, 22095, Session::Pid(4200))], &[]);
    refusal(holder_verdict(SIM, &stopped, other, |_| Some(10)));
    let moved = survey(vec![listener(SIM, 22096, Session::Pid(4100))], &[]);
    refusal(holder_verdict(SIM, &stopped, moved, |_| Some(10)));
}

#[test]
fn an_emulator_is_answered_by_its_lease_alone() {
    let verdict = unrecorded_holder_gate_with("emulator-5554", &StoppedByMe::default(), || {
        panic!("a survey ran for an emulator")
    });
    assert_eq!(verdict, HolderVerdict::Proceed);
    let unread = survey(Vec::new(), &["`lsof` could not be run"]);
    assert_eq!(
        unrecorded_holder_gate_with("emulator-5554", &StoppedByMe::default(), || unread),
        HolderVerdict::Proceed
    );
}
