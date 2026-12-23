//! A runner whose port stops answering is restarted once, and the watch goes
//! on with the one that came up, on either platform.

use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const PHONE: &str = "R5CT0000FAKE";

/// How often the Android restart was asked for, and the process it records.
static ASKED: AtomicUsize = AtomicUsize::new(0);
static COMES_UP: Mutex<Option<ProcIdentity>> = Mutex::new(None);

fn android_row(port: u16, proc: ProcIdentity) -> Resource {
    Resource::AndroidRunner {
        port,
        serial: PHONE.into(),
        proc,
        bundle: Some("dev.fixture".into()),
    }
}

fn restarted(
    _root: &Path,
    serial: &str,
    port: u16,
    was: Option<&ProcIdentity>,
    opts: &AndroidUpOptions,
) -> Result<(), CycleError> {
    ASKED.fetch_add(1, Ordering::SeqCst);
    assert_eq!(opts.app.as_deref(), Some("dev.fixture"));
    assert!(opts.take_over && !opts.relaunch);
    assert!(was.is_some(), "the runner to stop is named");
    let leases = machine_leases().expect("a machine directory");
    let up = COMES_UP
        .lock()
        .expect("held by nobody")
        .clone()
        .expect("a stand-in");
    add_resource(&leases, serial, android_row(port, up)).expect("record the new runner");
    Ok(())
}

fn watched<'a>(
    m: &'a Machine,
    root: &'a Path,
    id: &'a str,
    watches: Watches,
    launcher: ProcIdentity,
) -> Watched<'a> {
    Watched {
        phone: None,
        leases: &m.leases,
        root,
        runner_project: None,
        device: Some(id),
        port: m.port,
        launcher,
        watches,
    }
}

/// Look at the port as often as the loop does in `looks` turns that look.
fn poll(w: &mut Watched<'_>, state: &mut Supervisor, with: &mut BringUp, looks: u32) {
    for _ in 0..looks * 20 {
        w.poll(state, with).expect("the watch goes on");
    }
}

#[test]
fn a_runner_that_stops_answering_is_restarted_once_and_watched_on() {
    in_a_process_of_its_own(
        "by_health::a_runner_that_stops_answering_is_restarted_once_and_watched_on",
        || {
            let root = std::env::current_dir().expect("cwd");
            let mut walked = 0;
            for id in [SIMULATOR, PHONE] {
                let m = Machine::hard(None);
                let new = StandIn::called("am-instrument-new");
                let (watches, was) = if id == PHONE {
                    let was = ended();
                    add_resource(&m.leases, PHONE, android_row(m.port, was.clone()))
                        .expect("record the runner");
                    store::set_holder(&m.leases, PHONE, m.holder.clone()).expect("its holder");
                    // the simulator's row would hold the port
                    store::retain_resources(&m.leases, SIMULATOR, |_| false).expect("it goes");
                    *COMES_UP.lock().expect("held by nobody") = Some(new.proc.clone());
                    (Watches::Instrumentation(restarted), was)
                } else {
                    let (runner, watches) =
                        attach(&m.leases, Lookup::Device(id), None).expect("a runner");
                    (watches, runner.proc)
                };
                let mut w = watched(&m, &root, id, watches, was.clone());
                let mut state = Supervisor::default();
                let mut up = BringUp::that(Goes::Well);
                poll(&mut w, &mut state, &mut up, HEALTH_FAILURE_LIMIT - 1);
                assert_eq!(state.recent_cycles.len(), 0, "{id}: restarted too early");
                poll(&mut w, &mut state, &mut up, 1);
                assert_eq!(state.recent_cycles.len(), 1, "{id}");
                assert_ne!(w.launcher, was, "{id}: the old runner is watched on");
                let lease = store::read(&m.leases, id).expect("read").expect("a ledger");
                assert_eq!(
                    lease.holder, m.holder,
                    "{id}: this process holds the device"
                );

                let back = std::net::TcpListener::bind(("127.0.0.1", m.port)).expect("the port");
                let answers = std::thread::spawn(move || {
                    use std::io::{Read, Write};
                    let (mut sock, _) = back.accept().expect("a look");
                    let read = sock.read(&mut [0u8; 2048]).expect("a request");
                    sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                        .expect("answer it");
                    read
                });
                poll(&mut w, &mut state, &mut up, 1);
                assert!(answers.join().expect("it was asked") > 0);
                assert_eq!(
                    (state.recent_cycles.len(), state.health_failures),
                    (1, 0),
                    "{id}"
                );
                let asked = [up.sidecars_asked_for.len(), ASKED.load(Ordering::SeqCst)];
                assert_eq!(asked, if id == PHONE { [0, 1] } else { [1, 0] }, "{id}");
                walked += 1;
            }
            assert_eq!(walked, 2);
        },
    );
}

/// adb gives a port to one device at a time: another Android device's runner
/// that answers there says nothing of this one, and is not cycled over.
#[test]
fn an_android_runner_whose_port_another_device_took_is_not_asked_or_restarted() {
    in_a_process_of_its_own(
        "by_health::an_android_runner_whose_port_another_device_took_is_not_asked_or_restarted",
        || {
            let root = std::env::current_dir().expect("cwd");
            let m = Machine::hard(None);
            store::retain_resources(&m.leases, SIMULATOR, |_| false).expect("it goes");
            let was = ended();
            add_resource(&m.leases, PHONE, android_row(m.port, was.clone())).expect("a runner");
            let other = StandIn::called("am-instrument-other");
            add_resource(
                &m.leases,
                "emulator-6682",
                android_row(m.port, other.proc.clone()),
            )
            .expect("another one's");
            let watches = Watches::Instrumentation(restarted);
            let w = watched(&m, &root, PHONE, watches, was);
            let why = w.answers().expect_err("the port is another's").to_string();
            assert!(why.contains("emulator-6682"), "{why}");
            assert_eq!(ASKED.load(Ordering::SeqCst), 0);
        },
    );
}
