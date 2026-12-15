//! A phone's opt-in taken back while a batch is running stops the next
//! flow that needs it, under a name of its own in the attempt record: no
//! file failed to be read.

use super::a_device_change_is_read_back::{APP, Host};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use smix_simctl::registry::SimRegistry;
use std::net::TcpListener;

const PHONE: &str = "FAKEPHONE01";

/// Answers for a runner that is asked once, takes the opt-in back in the
/// registry at `book`, and hangs up.
fn a_runner_that_takes_it_back(book: std::path::PathBuf) -> (u16, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let asked = std::thread::spawn(move || {
        let (asking, _) = listener.accept().expect("the first flow asks");
        let registry = SimRegistry::load(&book).expect("the registry is read");
        let mut row = registry.lookup(PHONE).expect("the phone's row").clone();
        assert!(row.destructive_opt_in, "{row:?}");
        row.destructive_opt_in = false;
        SimRegistry::register(&book, "made-up", row).expect("taken back");
        drop(asking);
    });
    (port, asked)
}

/// The flows of the attempt record with the class of each one's attempt.
pub(super) fn recorded(host: &Host) -> Vec<(String, String)> {
    let nobody = super::nobody_listens::nobody_listens();
    let out = host
        .command(&["diagnostic", "dump", "--json", "--runner-port", &nobody])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let said = object(&out, "smix diagnostic dump");
    let flows = said["runner"]["recentFlows"].as_array().expect("flows");
    let mut recorded: Vec<(String, String)> = flows
        .iter()
        .map(|flow| {
            let class = &flow["attempts"][0]["errorClass"];
            let of = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
            (of(&flow["flowName"]), of(class))
        })
        .collect();
    recorded.sort();
    recorded
}

#[test]
fn the_next_flow_is_refused_and_recorded_as_a_refusal_of_the_opt_in() {
    let host = Host::with_adb(
        "taken-back",
        &format!("devices*) echo 'List of devices attached'; echo '{PHONE}\tdevice'; exit 0;;"),
    );
    for line in [
        [
            "sim",
            "register",
            "made-up",
            "--device",
            PHONE,
            "--kind",
            "physical-android",
        ]
        .as_slice(),
        &["sim", "allow-destructive", "--device", PHONE],
    ] {
        let out = host.run(line);
        assert!(out.status.success(), "{line:?}: {}", text(&out));
    }
    let flows = ["first", "second"].map(|name| {
        let path = host.at(&format!("{name}.yaml"));
        std::fs::write(&path, format!("appId: {APP}\n---\n- clearState\n")).expect("a flow file");
        path
    });
    let book = host.machine.join("devices");
    let (port, asked) = a_runner_that_takes_it_back(book);
    let port = port.to_string();
    let [first, second] = &flows;
    let line = [
        "run",
        first,
        second,
        "--device",
        PHONE,
        "--runner-port",
        &port,
        "--json",
    ];
    let out = host.command(&line).output().expect("smix runs");
    asked.join().expect("the runner was asked once");

    let said: Vec<serde_json::Value> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    assert_eq!(said.len(), 2, "{}", text(&out));
    let grant = format!("smix sim allow-destructive --device {PHONE}");
    assert!(!said[0].to_string().contains(&grant), "{}", said[0]);
    assert!(said[1].to_string().contains(&grant), "{}", said[1]);
    assert_eq!(said[1]["cause"], "flow", "{}", said[1]);
    let classes = recorded(&host);
    assert_eq!(classes.len(), 2, "{classes:?}");
    assert_ne!(classes[0].1, "OPT_IN_REFUSED", "{classes:?}");
    assert_eq!(
        classes[1],
        ("second".to_string(), "OPT_IN_REFUSED".to_string())
    );
    let cleared: Vec<String> = host
        .asked()
        .into_iter()
        .filter(|call| call.contains("pm clear") || call.contains("force-stop"))
        .collect();
    assert_eq!(cleared, Vec::<String>::new());
}
