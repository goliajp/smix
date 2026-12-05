//! Read or configure the unified log inside a selected simulator.
use crate::DeviceControlError;
use std::process::Command;
use std::time::Instant;

/// The live, compact log stream used for app signals.
pub fn app_stream(udid: &str, subsystem: &str) -> (String, Vec<String>) {
    let mut args = [
        "simctl",
        "spawn",
        udid,
        "log",
        "stream",
        "--level",
        "debug",
        "--style",
        "compact",
        "--predicate",
    ]
    .map(String::from)
    .to_vec();
    let subsystem = subsystem.replace('\\', "\\\\").replace('"', "\\\"");
    args.push(format!("subsystem == \"{subsystem}\""));
    ("xcrun".into(), args)
}

/// Disable XCTest's query logging inside the simulator. XCTest emits these
/// records from the app under test, where they obscure the app's own records.
pub fn quiet_xctest(udid: &str) -> Result<(), DeviceControlError> {
    let args = [
        "simctl",
        "spawn",
        udid,
        "log",
        "config",
        "--mode",
        "level:off",
        "--subsystem",
        "com.apple.dt.xctest",
    ];
    let start = Instant::now();
    let output = Command::new("xcrun").args(args).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(DeviceControlError::NonZeroExit {
        subcommand: "spawn".into(),
        argv: std::iter::once("xcrun")
            .chain(args)
            .map(String::from)
            .collect(),
        code: output.status.code().unwrap_or(-1),
        stderr: String::from_utf8_lossy(&output.stderr).trim().into(),
        wall_ms: start.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subsystem_is_one_literal_in_the_selected_simulators_predicate() {
        let (program, args) = app_stream("WATCH", r#"dev."quoted"\app"#);
        assert_eq!(program, "xcrun");
        assert_eq!(
            args,
            [
                "simctl",
                "spawn",
                "WATCH",
                "log",
                "stream",
                "--level",
                "debug",
                "--style",
                "compact",
                "--predicate",
                r#"subsystem == "dev.\"quoted\"\\app""#
            ]
        );
    }
}
