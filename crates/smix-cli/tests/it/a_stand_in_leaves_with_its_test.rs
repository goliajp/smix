//! Every stand-in server of this suite closes its listener and its
//! connections and ends its threads with the test that started it.
//!
//! None did: each ran until the test binary exited, and the suite needed
//! more than the 256 open files a Mac's shell allows.

use std::collections::BTreeMap;
use std::io::Write;
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::plain_runner::{Answer, Asked, runner};

/// Set in the process that counts.
const COUNTS: &str = "SMIX_TEST_COUNTS_ITS_DESCRIPTORS";

/// Descriptors this process has open, the one that reads them included.
fn open_descriptors() -> usize {
    std::fs::read_dir("/dev/fd").expect("the list").count()
}

/// What a test that asks a runner leaves behind when its thread ends: the
/// client's side of a connection, so that only the runner can close its
/// own, and the log the runner's threads share.
fn a_test_asking(answer: Answer) -> (TcpStream, Asked) {
    std::thread::spawn(move || {
        let (port, asked) = runner(&[], answer);
        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("the runner listens");
        client
            .write_all(b"GET /health HTTP/1.1\r\n\r\n")
            .expect("a request");
        let asked_by = Instant::now() + Duration::from_secs(30);
        while asked.methods().is_empty() {
            assert!(
                Instant::now() < asked_by,
                "the runner wrote down no request within 30 s"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        (client, asked)
    })
    .join()
    .expect("the test ended")
}

/// Run in a process with no other test beside it: the descriptors of the
/// tests running in this one come and go.
#[test]
fn a_test_that_ended_left_no_descriptor_and_no_thread_of_its_runners() {
    if std::env::var_os(COUNTS).is_none() {
        let out = std::process::Command::new(std::env::current_exe().expect("this test's binary"))
            .args([
                "--exact",
                "a_stand_in_leaves_with_its_test::\
                 a_test_that_ended_left_no_descriptor_and_no_thread_of_its_runners",
                "--nocapture",
            ])
            .env(COUNTS, "1")
            .output()
            .expect("the test runs alone");
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{said}");
        assert!(said.contains("1 passed"), "{said}");
        return;
    }
    let before = open_descriptors();
    let ok = Answer::new("200 OK", "{}");
    let mut clients = Vec::new();
    for answer in [ok.clone(), ok.held_for(Duration::from_secs(3600))] {
        let (client, asked) = a_test_asking(answer);
        assert_eq!(
            Arc::strong_count(&asked),
            1,
            "a thread of the runner still holds its log"
        );
        clients.push(client);
    }
    assert_eq!(clients.len(), 2);
    assert_eq!(
        open_descriptors(),
        before + clients.len(),
        "more is open than the clients' sides of the connections"
    );
}

/// A server that takes its own connections, or a thread of its own, is one
/// nothing stops when its test ends.
#[test]
fn every_stand_in_is_one_that_leaves_with_its_test() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it");
    let files = super::source_tree::files(&here, "rs");
    let itself = "a_stand_in_leaves_with_its_test.rs";
    let mut serving = 0;
    let mut own = BTreeMap::new();
    for (path, text) in &files {
        let name = path.strip_prefix(&here).expect("under it").display();
        let name = name.to_string();
        if name == itself {
            continue;
        }
        serving += text.matches("serving(").count() + text.matches("serving_on(").count();
        let accepts = text.matches(".accept()").count() + text.matches(".incoming()").count();
        let threads = text.matches("thread::spawn(").count();
        if accepts + threads > 0 {
            own.insert(name, (accepts, threads));
        }
    }
    assert!(serving > 15, "{serving} stand-ins were found");
    let joined_by_their_tests = [
        // writes into the log a run reads
        ("a_log_piped_into_a_run_is_read.rs", (0, 1)),
        ("a_reader_that_left.rs", (0, 1)),
        ("an_emulator_adb_does_not_list.rs", (0, 1)),
        // ends an emulator while a shutdown waits for it
        ("an_unlisted_emulator_is_not_off.rs", (0, 1)),
        // the peer of the socket that holds a port
        ("nobody_listens.rs", (1, 0)),
        ("scratch.rs", (0, 1)),
    ];
    assert_eq!(
        own,
        joined_by_their_tests
            .map(|(name, counts)| (name.to_string(), counts))
            .into(),
        "start it with `plain_runner::stand_in`, as (connections taken, threads started)"
    );
}
