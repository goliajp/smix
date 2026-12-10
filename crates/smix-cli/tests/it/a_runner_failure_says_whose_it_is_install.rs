//! The rows of `runner install`.

use std::process::Output;

use super::a_json_answer_is_one_object::object;
use super::a_runner_failure_says_whose_it_is::{Row, driven, host, run, smix_on};
use super::a_scope_is_taken_in_turn::text;

fn install_with_no_machine_directory() -> Output {
    smix_on(&host("install-nowhere"), &["runner", "install", "--json"])
        .env_remove("SMIX_MACHINE_DIR")
        .env_remove("HOME")
        .output()
        .expect("smix runs")
}

fn install_into_a_path_below_a_file() -> Output {
    let host = host("install-below-a-file");
    let file = host.at("a-file");
    std::fs::write(&file, "1").expect("write");
    let below = format!("{file}/sources");
    run(&host, &["runner", "install", "--path", &below, "--json"])
}

fn install_where_the_machine_directory_is_a_file() -> Output {
    let host = host("install-machine-is-a-file");
    let file = host.at("a-machine");
    std::fs::write(&file, "1").expect("write");
    smix_on(&host, &["runner", "install", "--json"])
        .env("SMIX_MACHINE_DIR", &file)
        .output()
        .expect("smix runs")
}

fn install_again_over_a_tree_that_cannot_be_removed() -> Output {
    use std::os::unix::fs::PermissionsExt;
    let host = host("install-force");
    let first = run(&host, &["runner", "install", "--json"]);
    let tree = object(&first, "runner install")["after"]["path"]
        .as_str()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| panic!("the tree's place: {}", text(&first)));
    let holds = tree.parent().expect("a tree stands in a directory");
    let closed = std::fs::Permissions::from_mode(0o555);
    std::fs::set_permissions(holds, closed).expect("close the directory");
    let out = run(&host, &["runner", "install", "--force", "--json"]);
    let open = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(holds, open).expect("open the directory again");
    out
}

const ROWS: [Row; 4] = [
    Row {
        origin: "cmd/runner/install.rs:runner_install_default (no machine directory)",
        fails: "neither HOME nor XDG_DATA_HOME says where the machine directory is",
        cause: "host",
        says: "runner install: no HOME or XDG_DATA_HOME",
        drive: install_with_no_machine_directory,
    },
    Row {
        origin: "cmd/runner/install.rs:runner_install_into",
        fails: "the directory to extract into cannot be made",
        cause: "host",
        says: "runner install: smix-runner-sources:",
        drive: install_into_a_path_below_a_file,
    },
    Row {
        origin: "cmd/runner/install.rs:runner_install_default (ensure_tree)",
        fails: "the machine directory cannot hold the tree",
        cause: "host",
        says: "runner install: smix-runner-sources:",
        drive: install_where_the_machine_directory_is_a_file,
    },
    Row {
        origin: "cmd/runner/install.rs:runner_install_default (--force)",
        fails: "the tree that is there cannot be removed",
        cause: "host",
        says: "runner install --force: removing",
        drive: install_again_over_a_tree_that_cannot_be_removed,
    },
];

#[test]
fn a_failed_runner_install_says_whose_failure_it_is() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 4);
}
