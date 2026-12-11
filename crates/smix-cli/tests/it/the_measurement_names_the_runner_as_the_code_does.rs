//! The device measurements name the Android runner's packages and its
//! port on the device by hand: the adb wrapper force-stops only the
//! packages it lists, and the port forward goes to the port it writes.
//! Each is read from the script and held to where the product takes it
//! from, so a renamed package or a moved port turns this red instead of
//! leaving a measurement that stops nothing or forwards to nothing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn repo(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo(rel)).unwrap_or_else(|e| panic!("{rel} does not read: {e}"))
}

/// The value of the one line `<prefix><value><suffix>` in `text`.
fn the_one(text: &str, prefix: &str, suffix: &str, file: &str) -> String {
    let found: Vec<&str> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix(prefix)?.strip_suffix(suffix))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "{file} has {} lines `{prefix}…{suffix}`: {found:?}",
        found.len()
    );
    found[0].to_string()
}

#[test]
fn the_packages_force_stop_may_name_are_the_runner_s_own() {
    let wrapper = "scripts/dev/lib/read-back-measure-adb.sh";
    let listed: BTreeSet<String> = the_one(&read(wrapper), "MADB_RUNNER_PKGS=\"", "\"", wrapper)
        .split(' ')
        .map(str::to_string)
        .collect();
    let source = "crates/smix-capsule/src/runner_android.rs";
    let test_package = the_one(
        &read(source),
        "const TEST_PACKAGE: &str = \"",
        "\";",
        source,
    );
    let gradle = "android-runner/app/build.gradle.kts";
    let app_package = the_one(&read(gradle), "namespace = \"", "\"", gradle);
    // the instrumentation package is the app's namespace with `.test`, as
    // the Android build names it
    assert_eq!(
        test_package,
        format!("{app_package}.test"),
        "{source} and {gradle}"
    );
    let product: BTreeSet<String> = [app_package, test_package].into_iter().collect();
    assert_eq!(
        listed, product,
        "{wrapper} lists other packages than the runner's"
    );
}

#[test]
fn the_port_the_measurement_forwards_to_is_the_runner_s() {
    let script = "scripts/dev/lib/read-back-measure-android.sh";
    let port = the_one(&read(script), "RUNNER_LISTENS_IN_DEVICE_ON=", "", script);
    assert_eq!(
        port,
        smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT.to_string(),
        "{script} forwards to another port than the runner listens on"
    );
}
