//! The same for `sim create`: what the caller typed is the caller's, what
//! this machine lacks is the machine's.

use super::a_device_change_is_read_back::{Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_setting_command_failure_says_whose_it_is::{drive, row};

const IMAGE: &str = "system-images;android-37.0;default;arm64-v8a";

/// `args` on `host` fails with a sentence that starts with `starts`, the
/// one stderr says; a line for `wrong` when it does not name `cause`. For
/// a sentence with a path of the test's own directory in it.
pub(super) fn refused(
    host: &Host,
    args: &[&str],
    starts: &str,
    cause: &str,
    wrong: &mut Vec<String>,
) {
    let mut line = args.to_vec();
    line.push("--json");
    let out = host.run(&line);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, starts);
    assert_eq!(said["ok"], false, "{said}");
    let message = said["message"].as_str().expect("a sentence");
    assert!(message.starts_with(starts), "{said}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(&format!("error: {message}")), "{stderr}");
    if said["cause"] != cause {
        wrong.push(format!("{starts}: {} and not {cause}", said["cause"]));
    }
}

#[test]
fn a_create_the_caller_wrote_wrong_is_the_caller_s() {
    let android = ["sim", "create", "--android", "--profile", "pixel_8"];
    let with = |more: &[&'static str]| [&android[..], more].concat();
    let rows = [
        row(
            "sim_create.rs:run, an AVD with no image named",
            &with(&["--name", "made-up"]),
            "",
            "flow",
            "--android needs --image, the system image to make the AVD from",
        ),
        row(
            "sim_create.rs:check_name, a name avdmanager does not take",
            &with(&["--name", "made up", "--image", IMAGE]),
            "",
            "flow",
            "\"made up\" is not an AVD name; use only letters, digits, '.', '_' and '-'",
        ),
        row(
            "sim_create.rs:image_dir, an image that is not a package name",
            &with(&["--name", "made-up", "--image", "nonsense"]),
            "",
            "flow",
            "\"nonsense\" is not a system image package; it has four parts separated by \
             ';', like system-images;android-37.0;default;arm64-v8a",
        ),
        row(
            "sim_create_ios.rs:run, a simulator with an empty name",
            &[
                "sim",
                "create",
                "--ios",
                "--profile",
                "iPhone 16",
                "--name",
                " ",
            ],
            "",
            "flow",
            "--name is empty; give the new simulator a name",
        ),
    ];
    let driven = drive("create-failure", &rows);
    assert_eq!(driven, rows.len());
    assert_eq!(driven, 4);
}

#[test]
fn a_create_this_machine_cannot_do_says_whose_failure_it_is() {
    let mut driven = 0;
    let mut wrong = Vec::new();
    let android = [
        "sim",
        "create",
        "--android",
        "--profile",
        "pixel_8",
        "--name",
        "made-up",
        "--image",
        IMAGE,
    ];

    // the SDK has no such image: the caller named it
    let host = Host::with_adb("create-no-image", &listed());
    refused(
        &host,
        &android,
        &format!("the image {IMAGE} is not installed in "),
        "flow",
        &mut wrong,
    );
    driven += 1;

    // the image is there and the SDK has no avdmanager
    let image = IMAGE.replace(';', "/");
    std::fs::create_dir_all(host.dir.path().join("sdk").join(image)).expect("writable");
    refused(
        &host,
        &android,
        "this SDK has no avdmanager (looked in ",
        "host",
        &mut wrong,
    );
    driven += 1;

    // an AVD of that name is already there: the caller picks another
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("writable");
    std::fs::write(avds.join("made-up.ini"), "").expect("writable");
    refused(
        &host,
        &android,
        "an AVD named \"made-up\" already exists in ",
        "flow",
        &mut wrong,
    );
    driven += 1;

    // simctl lists no runtime to make a simulator from
    let host = Host::new("create-no-runtime");
    host.xcrun("simctl\\ list\\ runtimes*) echo '{\"runtimes\":[]}'; exit 0;;");
    refused(
        &host,
        &[
            "sim",
            "create",
            "--ios",
            "--profile",
            "iPhone 16",
            "--name",
            "made-up",
        ],
        "simctl lists no iOS runtime that is available; install one in Xcode, or pass --runtime",
        "host",
        &mut wrong,
    );
    driven += 1;

    // simctl refuses a model that needs a newer iOS than this Mac has
    let host = Host::new("create-too-old");
    host.xcrun(
        "simctl\\ list\\ runtimes*) echo '{\"runtimes\":[{\"identifier\":\"r.27\",\"name\":\"iOS 27.0\",\"version\":\"27.0\",\"isAvailable\":true}]}'; exit 0;;
simctl\\ list\\ devicetypes*) echo '{\"devicetypes\":[{\"identifier\":\"t.duo\",\"name\":\"iPhone Duo\",\"minRuntimeVersionString\":\"27.1.0\"}]}'; exit 0;;
simctl\\ create*) echo 'Incompatible device' >&2; exit 147;;",
    );
    refused(
        &host,
        &[
            "sim",
            "create",
            "--ios",
            "--profile",
            "iPhone Duo",
            "--name",
            "made-up",
        ],
        "iPhone Duo needs iOS 27.1.0 or newer, and iOS 27.0 is older. iOS runtimes available \
         here: iOS 27.0; ",
        "host",
        &mut wrong,
    );
    driven += 1;

    assert_eq!(wrong, Vec::<String>::new(), "whose failure each is");
    assert_eq!(driven, 5);
}

/// An avdmanager that exits 0 and writes no AVD file has left this
/// machine without what it said it made; one that exits non-zero has only
/// its own words to say why.
#[test]
fn an_avd_avdmanager_did_not_make_says_whose_failure_it_is() {
    use super::a_device_made_or_removed_is_read_back::{AVD, CREATE_AVD, a_host_with_avdmanager};
    let create = &CREATE_AVD[..CREATE_AVD.len() - 1];
    let starts = |status: &str| format!("avdmanager did not create \"{AVD}\" ({status}):\n");
    let mut wrong = Vec::new();
    let rows = [
        ("create-exit-0-no-file", ":", "exit status: 0", "host"),
        ("create-exit-3", "exit 3", "exit status: 3", "unknown"),
    ];
    for (tag, on_create, status, cause) in rows {
        let host = a_host_with_avdmanager(tag, on_create, ":");
        refused(&host, create, &starts(status), cause, &mut wrong);
    }
    assert_eq!(wrong, Vec::<String>::new(), "whose failure each is");
    assert_eq!(rows.len(), 2);
}
