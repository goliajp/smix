//! The Android `runner up` branch must actually call the flag refusal.
//!
//! `reject_ios_only_up_flags` has unit tests, and they pass whether or
//! not anything calls it. That is the shape of every defect this week:
//! a thing that exists, is correct, and is wired to nothing. adb-guard
//! shipped unwired; the app module's tests ran in no gate; the
//! Input-Dispatch-Mode header was sent and read by neither runner.
//!
//! The workspace's `-D dead-code` already refuses "nobody calls it" —
//! deleting the call is a compile error, not a silent regression. What
//! it cannot see is a call in the wrong place: moved to the iOS branch,
//! or left in this one but placed after the runner is already up. Both
//! compile. The second is worse than no check at all, because it reads
//! as protection while the device has already been written to. That
//! ordering is what this file asserts, and injecting it is what proved
//! the assertion works — the first injection tried here (deleting the
//! call) was caught by the compiler before this test ran, so it
//! verified nothing.
//!
//! Testing the wiring by running the CLI is not an option here. If the
//! call were missing, `smix runner up --platform android` would fall
//! through to `runner_android::up`, which begins with `adb install` —
//! and a physical phone is routinely attached to this machine. A test
//! that reaches for the device to prove the device is protected is not
//! a test worth having.
//!
//! So this reads the source instead, the way no_json_state and
//! no_placeholder_identifiers do.

use crate::source_tree::{files, one_file_with};
use std::path::Path;

/// The Android early-return inside `RunnerAction::Up`, from the platform
/// check to the `return`, read from whichever file of the CLI's source
/// holds the Android bring-up.
fn android_up_branch() -> String {
    let src = files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), "rs");
    let found = one_file_with(&src, "RunnerRequest::Android(opts)");
    assert!(found.is_ok(), "{}", found.unwrap_err());
    let (path, text) = found.unwrap();
    let bring_up = text.find("RunnerRequest::Android(opts)").unwrap();
    let start = text[..bring_up].rfind("if platform == RunPlatform::Android {");
    assert!(
        start.is_some(),
        "{}: the Android bring-up is no longer under `if platform == RunPlatform::Android {{` \
         — re-read it before trusting this",
        path.display()
    );
    let rest = &text[start.unwrap()..];
    let end = rest.find("return Ok(std::process::ExitCode::SUCCESS);");
    assert!(
        end.is_some(),
        "{}: the Android branch no longer returns early — re-read it before trusting this",
        path.display()
    );
    rest[..end.unwrap()].to_string()
}

#[test]
fn the_branch_refuses_ios_only_flags_before_touching_adb() {
    let branch = android_up_branch();

    let call = branch.find("reject_ios_only_up_flags").expect(
        "the Android branch does not refuse iOS-only flags — --bundle, --runner-project \
                 and --supervise would be accepted and silently dropped again",
    );

    let resolve = branch
        .find("resolve_android_serial(")
        .expect("Android serial lookup");
    assert!(
        call < resolve,
        "flag refusal must precede adb serial lookup"
    );
    let lifecycle = files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../smix-capsule/src"),
        "rs",
    );
    let (_, shared) = one_file_with(&lifecycle, "RunnerRequest::Android(options) =>")
        .expect("the shared Android startup branch");
    let android = shared
        .split_once("RunnerRequest::Android(options) =>")
        .unwrap()
        .1
        .split("RunnerRequest::Apple")
        .next()
        .unwrap();
    assert!(
        android.contains("runner_android::up_with_options(root, device, port, &options)"),
        "shared Android startup must forward the supplied options to instrumentation"
    );
    let up = branch
        .find("RunnerRequest::Android(opts)")
        .expect("the Android branch no longer brings the runner up — re-read it");

    assert!(
        call < up,
        "the refusal must come before handing Android options to shared runner startup: \
         refusing after the install has already happened protects nothing"
    );
}

/// The app named with `--bundle` reaches the bring-up. Refusing it is
/// gone; dropping it on the floor would be the same defect in a quieter
/// form — accepted, and then nothing brought forward.
#[test]
fn the_branch_hands_the_named_app_to_the_bring_up() {
    let branch = android_up_branch();
    assert!(
        branch.contains("app: bundle"),
        "the Android branch accepts --bundle and does not pass it to runner_android — \
         a flag accepted and then dropped"
    );
    assert!(
        branch.contains("relaunch: !no_launch"),
        "--no-launch has to reach the bring-up as well"
    );
}
