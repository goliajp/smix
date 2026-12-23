//! `smix_use` has the same short-circuit `runner up` had: `/health`
//! answers, so the tool reports it is already driving and stops.
//!
//! Source-level, like the other assertions in this crate: the server is a
//! binary, so no test can call the tool. The shape being asserted is
//! structural anyway — the defect was that one question stood in for
//! another, and that is visible in which questions the body asks.

/// The file that defines `smix_use`, exactly one, and the two its platforms
/// are in: what each asks is asked there.
fn use_body() -> String {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = super::source_tree::files(&src_dir, "rs");
    let defining = files
        .iter()
        .filter(|(_, text)| text.contains("async fn smix_use"));
    assert_eq!(
        defining.count(),
        1,
        "expected exactly one file under src/ to define smix_use"
    );
    let of_use: Vec<&str> = files
        .iter()
        .filter(|(path, _)| {
            path.starts_with(src_dir.join("use_tools")) || path.ends_with("use_tools.rs")
        })
        .map(|(_, text)| text.as_str())
        .collect();
    assert_eq!(of_use.len(), 3, "the files smix_use is written in");
    of_use.concat()
}

#[test]
fn the_short_circuit_asks_whether_the_session_works() {
    let body = use_body();
    assert!(
        body.contains("health_ok"),
        "smix_use no longer reads /health at all — this test is reading air, \
         and the rule it carries needs rewriting rather than deleting"
    );
    assert!(
        body.contains("probe_session"),
        "smix_use decides it is already driving from /health alone. /health is \
         a closure over a boot date: it says the server answers, and cannot see \
         that the app binding died underneath it"
    );
}

#[test]
fn a_dead_session_is_told_what_to_run() {
    let body = use_body();
    assert!(
        body.contains("smix runner cycle"),
        "an agent that cannot drive has to be handed the command that fixes \
         it — §9 #5. The body never names one"
    );
}

/// Nobody watches this server who could say that somebody else's run may
/// end, so no tool takes a device over.
#[test]
fn no_tool_takes_a_device_from_somebody() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let code: String = super::source_tree::files(&src_dir, "rs")
        .iter()
        .flat_map(|(_, text)| {
            let code = super::tool_bodies::code_only(text);
            code.split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    for (said, whole) in [
        ("take_over:", "take_over:false,"),
        ("force:", "force:false,"),
        ("down_with(", "down_with(&udid,false)"),
    ] {
        assert_eq!(code.matches(said).count(), 1, "{said}");
        assert_eq!(code.matches(whole).count(), 1, "{whole}");
    }
}

/// The bring-up's forward takes the port from whichever device it reaches, so
/// whose it is is asked before it and once more after.
#[test]
fn whose_the_port_is_is_asked_before_an_android_bring_up_and_after() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = super::source_tree::files(&src_dir, "rs");
    let android = files
        .iter()
        .find(|(path, _)| path.ends_with("use_tools/android.rs"))
        .expect("src/use_tools/android.rs");
    let code = super::tool_bodies::code_only(&android.1);
    let (before, after) = code
        .split_once("bring_up::bring_up(")
        .expect("the one bring-up");
    for (part, asks) in [
        (
            before,
            "if let Some(why) = another_s_port(port, &serial, &ask_android(port)) {",
        ),
        (after, "= decide(port, Some(&serial), &ask_android(port)) {"),
    ] {
        assert_eq!(part.matches("ask_android(port)").count(), 1);
        assert_eq!(part.matches(asks).count(), 1, "{asks}");
    }
}

/// A lease refused once the runner is up leaves that runner, and says so.
#[test]
fn a_lease_refused_after_the_bring_up_says_the_runner_is_left() {
    let body: String = super::tool_bodies::tools()["smix_use"]
        .split_whitespace()
        .collect();
    let said = "device_hold::hold(&mutnext,&udid){letsaid=device_hold::left_running(&why,&udid,port);\
                returnErr(McpError::internal_error(said,None));}";
    assert_eq!(body.matches(said).count(), 1, "{body}");
}

/// The App taken out of a session to bring its device up again goes back when
/// that fails: the session is still bound to the device, and holds its lease.
#[test]
fn an_app_taken_out_to_be_brought_up_again_goes_back_when_that_fails() {
    let body: String = super::tool_bodies::tools()["smix_use"]
        .split_whitespace()
        .collect();
    let back = "ifready.is_ok()||kept{*slot=Some(next);}ready?;";
    assert_eq!(body.matches(back).count(), 1, "{body}");
    assert_eq!(
        body.matches("letkept=driven.is_some();").count(),
        1,
        "{body}"
    );
    assert_eq!(body.matches("slot.take()").count(), 1, "{body}");
    // held from the first look at what is bound until the device is
    assert_eq!(body.matches("self.app.lock()").count(), 1, "{body}");
}

/// The first device is let go after the second one's cheap refusals and
/// before anything is started on the second.
#[test]
fn a_session_lets_its_device_go_before_it_brings_another_up() {
    let body: String = super::tool_bodies::tools()["smix_use"]
        .split_whitespace()
        .collect();
    let at = |what: &str| {
        assert_eq!(body.matches(what).count(), 1, "{what}: {body}");
        body.find(what)
    };
    let asked = at("device_hold::could_take(");
    let let_go = at(".let_go_of(&mutslot,&old,LetGoFor::Move)");
    assert!(asked < let_go && let_go < at("ios::bring_up("), "{body}");
}
