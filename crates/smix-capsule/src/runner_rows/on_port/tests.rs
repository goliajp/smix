use super::*;
use smix_lease::ProcIdentity;
use smix_lease::store::add_resource;

const PORT: u16 = 22095;

fn this_process() -> ProcIdentity {
    smix_lease::store::identify_self()
}

fn runner(port: u16, proc: ProcIdentity) -> Resource {
    Resource::Runner {
        port,
        proc,
        bundle: None,
        log: None,
    }
}

fn forward(port: u16, proc: ProcIdentity) -> Resource {
    Resource::PortForward {
        local_port: port,
        device_port: port,
        proc,
    }
}

fn ledgers(rows: &[(&str, Resource)]) -> (tempfile::TempDir, LeaseDir) {
    let dir = tempfile::tempdir().expect("a disposable machine directory");
    let leases = LeaseDir::at(dir.path().join("leases"));
    for (udid, row) in rows {
        add_resource(&leases, udid, row.clone()).expect("write the row");
    }
    (dir, leases)
}

fn named(on: &OnPort) -> Vec<(&str, RowKind)> {
    on.live
        .iter()
        .map(|r| (r.device.as_str(), r.what))
        .collect()
}

#[test]
fn only_another_device_s_running_row_on_the_port_is_named() {
    let gone = ProcIdentity {
        pid: 0,
        started_at: String::new(),
        cmd: "departed".into(),
    };
    let reused = ProcIdentity {
        started_at: "Thu Jan  1 00:00:00 1970".into(),
        ..this_process()
    };
    let android = Resource::AndroidRunner {
        port: PORT,
        serial: "emulator-5998".into(),
        bundle: None,
        proc: this_process(),
    };
    let (_dir, leases) = ledgers(&[
        ("ON-PORT-GONE", runner(PORT, gone)),
        ("ON-PORT-REUSED", runner(PORT, reused)),
        ("ON-PORT-ELSEWHERE", runner(PORT + 1, this_process())),
        ("emulator-5998", android),
        ("ON-PORT-OWN", runner(PORT, this_process())),
    ]);
    // the own row is found under another letter case too
    for own in ["ON-PORT-OWN", "on-port-own"] {
        assert_eq!(
            live_on_port_except(&leases, PORT, own),
            OnPort::default(),
            "{own}"
        );
    }
    // an Android runner is named only where it is asked about
    let any = any_live_on_port_except(&leases, PORT, "ON-PORT-OWN");
    assert_eq!(named(&any), [("emulator-5998", RowKind::Runner)]);
    let own = any_live_on_port_except(&leases, PORT, "emulator-5998");
    assert_eq!(named(&own), [("ON-PORT-OWN", RowKind::Runner)]);
    add_resource(&leases, "ON-PORT-PHONE", forward(PORT, this_process())).expect("a forward");
    let on = live_on_port_except(&leases, PORT, "SOMEBODY-ELSE");
    assert_eq!(
        named(&on),
        [
            ("ON-PORT-OWN", RowKind::Runner),
            ("ON-PORT-PHONE", RowKind::PortForward)
        ]
    );
    assert_eq!((on.unprobed.len(), on.unread.len()), (0, 0));
}

#[test]
fn a_ledger_that_does_not_read_is_named_and_a_row_is_named_before_it() {
    let (dir, leases) = ledgers(&[("ON-PORT-ROW", runner(PORT, this_process()))]);
    std::fs::write(dir.path().join("leases/ON-PORT-BROKEN.json"), "{not json").expect("break it");
    let on = live_on_port_except(&leases, PORT, "ON-PORT-ROW");
    let Some(Beside::Unread(ledger)) = on.first() else {
        panic!("the broken ledger is not named: {on:?}");
    };
    assert_eq!(ledger.device.as_deref(), Some("ON-PORT-BROKEN"));
    assert_eq!(
        Beside::Unread(ledger.clone()).not_asked(PORT),
        format!(
            "port {PORT} was not asked — the ledger of ON-PORT-BROKEN could not be read ({}), so \
             whether it holds that port is not known",
            ledger.why
        )
    );
    let on = live_on_port_except(&leases, PORT, "SOMEBODY-ELSE");
    assert!(matches!(on.first(), Some(Beside::Row(row)) if row.device == "ON-PORT-ROW"));
    assert_eq!(on.unread.len(), 1);

    let file = dir.path().join("a-file");
    std::fs::write(&file, "").expect("a file where the ledgers would be");
    let on = live_on_port_except(&LeaseDir::at(&file), PORT, "SOMEBODY-ELSE");
    let Some(Beside::Unread(unlisted)) = on.first() else {
        panic!("a directory that does not list is said: {on:?}");
    };
    assert_eq!(unlisted.device, None);
}

#[test]
fn a_row_whose_process_could_not_be_asked_is_said_with_the_reason() {
    let unprobed = OtherRow {
        device: "ON-PORT-B".into(),
        what: RowKind::PortForward,
        pid: 4100,
        unasked: Some("`ps` did not run".into()),
    };
    let on = OnPort {
        unprobed: vec![unprobed.clone()],
        ..OnPort::default()
    };
    assert_eq!(on.row(), Some(&unprobed));
    let beside = Beside::Row(unprobed);
    assert_eq!(
        beside.not_asked(PORT),
        format!(
            "port {PORT} was not asked — the ledger also records ON-PORT-B's port forward on it \
             (pid 4100), whose process could not be asked: `ps` did not run; that one was left as \
             it is"
        )
    );
    assert_eq!(
        beside.cannot_speak(PORT),
        format!(
            "the port could not speak for this runner: the ledger also records ON-PORT-B's port \
             forward on port {PORT} (pid 4100, which could not be asked: `ps` did not run), so \
             what answers there was not asked."
        )
    );
}

/// A bring-up cannot tell such a row from one that runs, and refuses it.
#[test]
fn a_bring_up_refuses_a_row_whose_process_could_not_be_asked() {
    let (_dir, leases) = ledgers(&[]);
    let row = OtherRow {
        device: "ON-PORT-B".into(),
        what: RowKind::Runner,
        pid: 4100,
        unasked: Some("`ps` did not run".into()),
    };
    let said = row.up_refusal(&leases, PORT, "ON-PORT-A");
    let start = format!(
        "port {PORT} is recorded for ON-PORT-B's runner (pid 4100), whose process could not be \
         asked (`ps` did not run), so a runner for ON-PORT-A was not started there"
    );
    assert!(said.starts_with(&start), "{said}");
}

/// A row that stays, or a process that does, is not said to be taken back.
#[test]
fn a_start_that_could_not_be_taken_back_says_what_is_left() {
    let row = OtherRow {
        device: "ON-PORT-B".into(),
        what: RowKind::Runner,
        pid: 4100,
        unasked: None,
    };
    let left = Err("was not taken back: pid 4200 could not be stopped".into());
    let said = row.taken_while_starting(PORT, RowKind::Runner, "ON-PORT-A", 4200, left);
    assert!(
        said.contains(
            "The one for ON-PORT-A (pid 4200) was not taken back: pid 4200 could not be \
             stopped. Bring this one up"
        ),
        "{said}"
    );
}

/// A process that was ended is said to be, also when its row stays.
#[test]
fn a_start_whose_row_stays_is_said_to_be_stopped() {
    let (_dir, leases) = ledgers(&[("ON-PORT-B", runner(PORT, this_process()))]);
    let mut child = std::process::Command::new("/bin/sleep")
        .arg("600")
        .spawn()
        .expect("start the stand-in");
    let pid = child.id();
    let stays = || Err("the row is still there: no space".to_string());
    let said = gives_way(
        &leases,
        PORT,
        "ON-PORT-A",
        RowKind::Runner,
        &mut child,
        stays,
    )
    .expect("B is on the port");
    let ended = child.try_wait().expect("the child is asked").is_some();
    if !ended {
        child.kill().expect("end the stand-in");
    }
    assert!(ended, "{said}");
    assert!(
        said.contains(&format!(
            "The one for ON-PORT-A (pid {pid}) was stopped again, but its record was not all \
             taken back: the row is still there: no space. Bring this one up"
        )),
        "{said}"
    );
}
