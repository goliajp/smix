//! `smix runner install --platform android` puts the Android runner's sources
//! where `runner up` builds them, and leaves the iOS ones alone.

use super::a_device_change_is_read_back::Host;
use super::host_state_is_read_back::{result_with, verified};
use smix_runner_sources::{RunnerPlatform, tree_dir};

#[test]
fn the_tree_of_the_platform_named_is_installed() {
    let host = Host::new("install-android");
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    let install = |more: &[&str]| {
        let line = [&["runner", "install", "--platform", "android"], more].concat();
        let said = result_with(host.command(&line), "runner install", &[]);
        verified(&said);
        said
    };
    let said = install(&[]);
    let tree = std::path::PathBuf::from(said["after"]["path"].as_str().expect("a path"));
    let machine = tree.ancestors().nth(3).expect("the machine directory");
    assert_eq!(tree, tree_dir(machine, RunnerPlatform::Android));
    assert_eq!(said["after"]["stamp"], RunnerPlatform::Android.stamp());
    assert!(tree.join("app").is_dir(), "{said}");
    assert!(!tree_dir(machine, RunnerPlatform::Ios).exists(), "{said}");

    std::fs::remove_dir_all(tree.join("app")).expect("edited by hand");
    install(&["--force"]);
    assert!(tree.join("app").is_dir(), "extracted again");
}
