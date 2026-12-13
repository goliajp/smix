//! An emulator `smix sim boot` started whose process could not be recorded
//! is outside smix's reach by pid whether or not the boot is then said.
//! A boot that fails after that point (here: the unlock) still says so,
//! in its failure result and once on stderr.
//!
//! This test takes as long as the wait asks an emulator to hold.

use super::a_boot_is_said_last::boots_then;
use super::a_boot_waits_for_its_services::services_answer;
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::{EMULATOR, executable};

#[test]
fn a_boot_whose_unlock_fails_says_the_process_it_did_not_record() {
    let host = Host::new("boot-unrecorded");
    // the lock screen is a pattern, which smix cannot unlock
    // the services' reads come first, ahead of the lock screen's `dumpsys window`
    host.adb(&format!(
        "{}devices*) echo 'List of devices attached'; exit 0;;\n\
         *dumpsys\\ user*) echo '  Started users state: [0=RUNNING_LOCKED]'; exit 0;;\n\
         *dumpsys\\ window*) echo '  isKeyguardShowing=true'; exit 0;;\n\
         *dumpsys\\ lock_settings*) echo 'CredentialType: PATTERN'; exit 0;;\n{}",
        services_answer(),
        boots_then(&host.at("gone"), ":")
    ));
    // the stand-in emulator exits at once: no process in the table is it
    let emulator = host.dir.path().join("sdk").join("emulator");
    std::fs::create_dir_all(&emulator).expect("the temp dir is writable");
    executable(&emulator.join("emulator"), "#!/bin/sh\nexit 0\n");
    let avd = format!("unrecorded-{}-avd", std::process::id());
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join(format!("{avd}.ini")), "").expect("the temp dir is writable");
    let registered = host.run(&[
        "sim", "register", "made-up", "--device", EMULATOR, "--kind", "emulator", "--avd", &avd,
    ]);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));

    let out = host.run(&["sim", "boot", "--device", "made-up", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    // the result of a failed boot, with the one field this test is about
    let said = object(&out, "smix sim boot --json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "device", "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(why.contains("locked by a pattern"), "{why}");
    let unrecorded = format!(
        "which process {EMULATOR} is was not recorded in the device ledger: \
         no process in the process table is the emulator of {avd} on \
         {EMULATOR}'s port. smix will not end that process by its pid"
    );
    assert_eq!(
        said["processNotRecorded"].as_str(),
        Some(unrecorded.as_str()),
        "the failed boot does not say the process it did not record: {said}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let warned = format!("warning: {unrecorded}");
    assert_eq!(
        stderr.lines().filter(|l| *l == warned).count(),
        1,
        "stderr does not say once that the process was not recorded: {stderr}"
    );
}
