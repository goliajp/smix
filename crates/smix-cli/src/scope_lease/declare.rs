//! Declaring a scope and removing one.

use super::{alive, fail, now, read_back, scopes};
use crate::device_in_use::EXIT_CODE as HELD;
use crate::scope_text::{describe_holder, describe_queue};

pub(super) fn declare(
    name: &str,
    devices: Vec<String>,
    require_holder: bool,
) -> Result<u8, crate::CliError> {
    let dir = scopes().map_err(fail)?;
    dir.update(name, |s| {
        s.devices.clone_from(&devices);
        s.require_holder = require_holder;
    })
    .map_err(fail)?;
    println!(
        "lease: {name} covers {}; while nobody holds it, {}",
        devices.join(", "),
        if require_holder {
            "nobody may drive them"
        } else {
            "anyone may drive them"
        }
    );
    read_back::declared(&dir, name, &devices, require_holder);
    Ok(0)
}

pub(super) fn remove(name: &str) -> Result<u8, crate::CliError> {
    let dir = scopes().map_err(fail)?;
    if let Err(scope) = dir.remove(name, now(), &alive).map_err(fail)? {
        crate::outcome::failure::say(
            smix_error::Cause::Host,
            &format!(
                "lease: {name} is not removed — held by {}; {}",
                describe_holder(&scope),
                describe_queue(&scope)
            ),
        );
        return Ok(HELD);
    }
    println!("lease: {name} removed");
    read_back::removed(&dir, name);
    Ok(0)
}
