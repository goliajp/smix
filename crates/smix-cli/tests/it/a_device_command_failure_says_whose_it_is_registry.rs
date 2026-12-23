//! The registry commands: `smix sim register`, `unregister` and
//! `allow-destructive` / `revoke-destructive`, one row a place a sentence is built.

use std::path::Path;
use std::process::{Command, Output};

use smix_simctl::registry::{DeviceKind, RegistryError, identifier_fits};

use super::a_device_change_is_read_back::Host;
use super::a_device_command_failure_says_whose_it_is::{Driven, PHONE, Row, SIMULATOR, drive};
use super::a_scope_is_taken_in_turn::text;

const PREFIX: &str = "com.example.team";

fn register_phone(host: &Host, more: &[&str]) -> Command {
    let mut args = vec![
        "sim",
        "register",
        "phone",
        "--device",
        PHONE,
        "--kind",
        "physical-ios",
    ];
    args.extend_from_slice(more);
    args.push("--json");
    host.command(&args)
}

fn ran(mut command: Command) -> Output {
    command.output().expect("smix runs")
}

fn registered_with_a_prefix(host: &Host) {
    let out = ran(register_phone(host, &["--runner-bundle-prefix", PREFIX]));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

fn the_working_directory_is_gone() -> Driven {
    let host = Host::new("whose-cwd-gone");
    let gone = host.dir.path().join("gone");
    std::fs::create_dir(&gone).expect("mkdir");
    let smix = register_phone(&host, &[]);
    let mut sh = Command::new("sh");
    sh.args(["-c", "cd \"$0\" && rmdir \"$0\" && exec \"$@\""])
        .arg(&gone)
        .arg(smix.get_program())
        .args(smix.get_args())
        .current_dir(host.dir.path());
    for (key, value) in smix.get_envs() {
        match value {
            Some(value) => sh.env(key, value),
            None => sh.env_remove(key),
        };
    }
    Driven {
        out: ran(sh),
        said: "cannot determine cwd: No such file or directory (os error 2)".into(),
    }
}

fn the_working_directory_takes_no_workspace() -> Driven {
    let host = Host::new("whose-cwd-taken");
    let here = host.dir.path().join("taken");
    std::fs::create_dir(&here).expect("mkdir");
    // a file where the workspace would be: no mode stops a root user
    std::fs::write(here.join(".smix"), "").expect("write");
    let mut smix = register_phone(&host, &[]);
    smix.current_dir(&here);
    let out = ran(smix);
    let here = here.canonicalize().expect("the directory is there");
    Driven {
        out,
        said: format!(
            "create {}: File exists (os error 17)",
            here.join(".smix").display()
        ),
    }
}

fn an_identifier_that_is_none_of_its_kind() -> Driven {
    let host = Host::new("whose-not-an-id");
    let out = host.run(&["sim", "register", "sim", "--device", "NOPE", "--json"]);
    let said = identifier_fits(DeviceKind::Simulator, "NOPE")
        .expect_err("not a simulator's identifier")
        .to_string();
    Driven { out, said }
}

fn a_prefix_with_no_machine_directory_to_keep_it() -> Driven {
    let host = Host::new("whose-no-machine");
    let mut smix = register_phone(&host, &["--runner-bundle-prefix", PREFIX]);
    smix.env("SMIX_SIMS_JSON", host.at("sims.json"))
        .env_remove("SMIX_MACHINE_DIR")
        .env_remove("XDG_DATA_HOME")
        .env_remove("HOME");
    Driven {
        out: ran(smix),
        said: "--runner-bundle-prefix: this machine has no directory for smix's records \
               (none of SMIX_MACHINE_DIR, XDG_DATA_HOME and HOME is set), and the prefix is \
               kept there, so nothing was registered"
            .into(),
    }
}

fn an_identifier_that_cannot_name_a_file() -> Driven {
    let host = Host::new("whose-id-no-file");
    let id = "A/B";
    let out = host.run(&[
        "sim",
        "register",
        "phone",
        "--device",
        id,
        "--kind",
        "physical-ios",
        "--runner-bundle-prefix",
        PREFIX,
        "--json",
    ]);
    let why = smix_lease::owners::runner_bundle_prefix::path(Path::new("m"), id)
        .expect_err("no file is named by it");
    Driven {
        out,
        said: format!(
            "{why}: a physical iPhone's runner bundle id prefix is kept in a file named by \
             the device's id, so nothing was registered"
        ),
    }
}

fn a_prefix_that_cannot_be_written() -> Driven {
    let host = Host::new("whose-prefix-unwritten");
    let kept = host.machine.join("runner-bundle-prefix");
    std::fs::write(&kept, "a file where the directory goes").expect("write");
    Driven {
        out: ran(register_phone(&host, &["--runner-bundle-prefix", PREFIX])),
        said: format!("{}: File exists (os error 17)", kept.display()),
    }
}

fn a_simulator_simctl_does_not_list() -> Driven {
    let host = Host::new("whose-not-listed");
    host.xcrun("simctl\\ list\\ devices*) echo '{\"devices\":{}}';;");
    Driven {
        out: host.run(&["sim", "register", "sim", "--device", SIMULATOR, "--json"]),
        said: format!("simctl knows no device {SIMULATOR} — check `smix sim list`"),
    }
}

fn nobody_registered(device_ref: &str) -> String {
    RegistryError::UnknownDevice {
        device_ref: device_ref.into(),
        known: Vec::new(),
    }
    .to_string()
}

fn an_alias_to_forget_that_nobody_registered() -> Driven {
    let host = Host::new("whose-unregister-unknown");
    Driven {
        out: host.run(&["sim", "unregister", "made-up", "--json"]),
        said: nobody_registered("made-up"),
    }
}

fn a_prefix_that_cannot_be_removed() -> Driven {
    let host = Host::new("whose-prefix-stays");
    registered_with_a_prefix(&host);
    let kept = host.machine.join("runner-bundle-prefix").join(PHONE);
    // a directory where the file was: no mode stops a root user
    std::fs::remove_file(&kept).expect("the prefix was kept");
    std::fs::create_dir(&kept).expect("mkdir");
    let refused = std::fs::remove_file(&kept).expect_err("a directory is no file to remove");
    let out = host.run(&["sim", "unregister", "phone", "--json"]);
    Driven {
        out,
        said: format!(
            "phone is gone from the registry, and not everything this machine kept for \
             {PHONE}: {}: {refused}",
            kept.display()
        ),
    }
}

fn a_device_to_allow_that_nobody_registered() -> Driven {
    let host = Host::new("whose-allow-unknown");
    Driven {
        out: host.run(&["sim", "allow-destructive", "--device", "made-up", "--json"]),
        said: nobody_registered("made-up"),
    }
}

fn a_device_to_revoke_that_nobody_registered() -> Driven {
    let host = Host::new("whose-revoke-unknown");
    Driven {
        out: host.run(&["sim", "revoke-destructive", "--device", "made-up", "--json"]),
        said: nobody_registered("made-up"),
    }
}

const REGISTRY: [Row; 11] = [
    Row {
        origin: "cmd/sim_registry.rs:make_workspace_if_none, the working directory",
        cause: "host",
        drive: the_working_directory_is_gone,
    },
    Row {
        origin: "cmd/sim_registry.rs:make_workspace_if_none, the workspace directory",
        cause: "host",
        drive: the_working_directory_takes_no_workspace,
    },
    Row {
        origin: "cmd/sim_registry.rs:register, the identifier's shape",
        cause: "flow",
        drive: an_identifier_that_is_none_of_its_kind,
    },
    Row {
        origin: "stored_prefix.rs:registration, no machine directory",
        cause: "host",
        drive: a_prefix_with_no_machine_directory_to_keep_it,
    },
    Row {
        origin: "stored_prefix.rs:registration, the identifier as a file name",
        cause: "flow",
        drive: an_identifier_that_cannot_name_a_file,
    },
    Row {
        origin: "stored_prefix.rs:Registration::apply",
        cause: "host",
        drive: a_prefix_that_cannot_be_written,
    },
    Row {
        origin: "cmd/sim_registry.rs:register, the simulator in simctl's list",
        cause: "flow",
        drive: a_simulator_simctl_does_not_list,
    },
    Row {
        origin: "cmd/sim_registry.rs:sim, unregister",
        cause: "flow",
        drive: an_alias_to_forget_that_nobody_registered,
    },
    Row {
        origin: "stored_prefix.rs:forget_device",
        cause: "host",
        drive: a_prefix_that_cannot_be_removed,
    },
    Row {
        origin: "destructive_consent.rs:allow",
        cause: "flow",
        drive: a_device_to_allow_that_nobody_registered,
    },
    Row {
        origin: "destructive_consent.rs:revoke",
        cause: "flow",
        drive: a_device_to_revoke_that_nobody_registered,
    },
];

#[test]
fn a_failed_registry_command_says_whose_failure_it_is() {
    assert_eq!(drive(&REGISTRY), REGISTRY.len());
    assert_eq!(REGISTRY.len(), 11);
}
