//! smix asks the adb server's socket which devices there are before it
//! runs the adb client, on the port `ANDROID_ADB_SERVER_PORT` names or
//! 5037. A test whose stand-in adb lists nothing still heard the
//! machine's own server: on a machine with an emulator up, an AVD that is
//! off was said to be "not known" because the server listed that
//! emulator. The stand-in host names a port nobody listens on; here a
//! stand-in server proves the variable is what steers the question.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;

/// An adb server that lists one ready emulator, `serial`, for
/// `host:devices` and refuses every other question; how many it answered.
fn a_server_listing(serial: &str) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let answered = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&answered);
    let rows = format!("{serial}\tdevice\n");
    // detached: it ends with the test binary, and nothing else dials it
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("accept");
            let mut len = [0u8; 4];
            stream.read_exact(&mut len).expect("length");
            let len = usize::from_str_radix(std::str::from_utf8(&len).unwrap(), 16).unwrap();
            let mut service = vec![0u8; len];
            stream.read_exact(&mut service).expect("service");
            let (status, body) = if service == b"host:devices" {
                count.fetch_add(1, Ordering::SeqCst);
                ("OKAY", rows.as_str())
            } else {
                ("FAIL", "not served here")
            };
            let answer = format!("{status}{:04x}{body}", body.len());
            stream.write_all(answer.as_bytes()).expect("answer");
        }
    });
    (port, answered)
}

#[test]
fn a_command_asks_the_adb_server_the_variable_names_and_the_host_names_none() {
    let avd = format!("heard-{}", std::process::id());
    let host = Host::with_adb(
        "heard-adb-server",
        "devices*) echo 'List of devices attached'; exit 0;;",
    );
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("mkdir");
    std::fs::write(avds.join(format!("{avd}.ini")), "").expect("write");
    let register = ["sim", "register", "emu", "--device", EMULATOR];
    let out = host.run(&[&register[..], &["--kind", "emulator", "--avd", &avd]].concat());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));

    // a serial whose console port nobody listens on, so it names no AVD
    let console = super::nobody_listens::nobody_listens();
    let unnamed = format!("emulator-{}", console.port());
    let (port, answered) = a_server_listing(&unnamed);
    let line = [
        "sim",
        "terminate",
        "--device",
        "emu",
        "--app",
        "a.b",
        "--json",
    ];

    // whatever the environment the tests run in names, the host names its own
    let named: Vec<_> = host
        .command(&line)
        .get_envs()
        .filter(|(key, _)| *key == "ANDROID_ADB_SERVER_PORT")
        .filter_map(|(_, value)| value?.to_str()?.parse::<u16>().ok())
        .collect();
    assert_eq!(
        named.len(),
        1,
        "the host names no adb server port of its own"
    );
    let refused = std::net::TcpStream::connect(("127.0.0.1", named[0]));
    assert!(refused.is_err(), "something listens on {}", named[0]);

    let alone = host.run(&line);
    assert_eq!(answered.load(Ordering::SeqCst), 0, "{}", text(&alone));
    assert_eq!(alone.status.code(), Some(1), "{}", text(&alone));
    assert!(
        text(&alone).contains(&format!("names the AVD `{avd}`, which is not running")),
        "{}",
        text(&alone)
    );

    let heard = host
        .command(&line)
        .env("ANDROID_ADB_SERVER_PORT", port.to_string())
        .output()
        .expect("smix runs");
    assert!(
        answered.load(Ordering::SeqCst) >= 1,
        "the stand-in server was never asked: {}",
        text(&heard)
    );
    assert_eq!(heard.status.code(), Some(1), "{}", text(&heard));
    assert!(
        text(&heard).contains(&format!(
            "adb lists {unnamed} as `device`, and {unnamed} did not say which AVD it runs"
        )),
        "{}",
        text(&heard)
    );
}
