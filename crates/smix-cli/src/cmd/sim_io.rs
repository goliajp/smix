//! The sim-io family: what goes into and out of a device — screenshots, port reversal, logs, simctl passthrough.

use crate::CliError;
use crate::SimAction;
use crate::act;
use crate::device_kind_of;
use crate::resolve_android_serial;
use crate::resolve_device;
use crate::sim_log;
use smix_error::Cause;
use smix_simctl::SimctlClient;
use std::process::ExitCode;

/// Which tool takes a physical iPhone's picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PhoneScreenshotRoute {
    /// `devicectl device capture screenshot` — nothing has to be up.
    Devicectl,
    /// The runner's `XCUIScreen` — the runner has to be up.
    Runner,
}

/// Decide it from what the phone says it offers.
///
/// `offers_capture` is whether the device lists CoreDevice's screenshot
/// capability, or `None` when devicectl could not be asked or does not
/// list the phone. Xcode 27's devicectl lists it for a connected iPhone;
/// Xcode <= 26's lists no such thing, and there the runner is the only
/// way a phone is seen. A decision on evidence, taken before anything is
/// tried — not one route attempted and the other reached by failing.
pub(crate) fn phone_screenshot_route(offers_capture: Option<bool>) -> PhoneScreenshotRoute {
    match offers_capture {
        Some(true) => PhoneScreenshotRoute::Devicectl,
        Some(false) | None => PhoneScreenshotRoute::Runner,
    }
}

/// Build the simctl argv for an exec passthrough: `{udid}` placeholder
/// substitution when present, otherwise UDID injected right after the verb
/// (simctl's device position for every device-taking subcommand).
/// Catch a udid passed where the alias already implied one.
///
/// `smix sim exec --device insight openurl <UDID> "insight://…"` shifts the URL
/// into simctl's device slot, and simctl answers
/// `Simulator device failed to open <UDID>. (OSStatus error -50)` —
/// which names neither the mistake nor the fix. The device is part of
/// `sim exec`'s own shape, so a second one is always a mistake.
///
/// Only for verbs whose arity is known. A passthrough that guessed at
/// every verb would refuse the ones it had not heard of, and the point
/// of a passthrough is the verbs nobody thought about.
pub(crate) fn exec_arity_complaint(verb: &str, args: &[String]) -> Option<String> {
    const DEVICE_IMPLIED: &[&str] = &["openurl", "launch", "terminate", "install", "uninstall"];
    if !DEVICE_IMPLIED.contains(&verb) {
        return None;
    }
    let looks_like_udid =
        |a: &String| a.len() == 36 && a.split('-').map(str::len).eq([8, 4, 4, 4, 12]);
    let stray = args.iter().position(looks_like_udid)?;
    Some(format!(
        "`{verb}` takes no device argument — `sim exec <ALIAS|UDID>` already named one, \
         and simctl would read `{}` as the device and everything after it shifted by one. \
         Drop it: `smix sim exec --device <ALIAS> {verb} {}`",
        args[stray],
        args.iter()
            .enumerate()
            .filter(|(i, _)| *i != stray)
            .map(|(_, a)| a.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ))
}

pub(crate) fn exec_argv(verb: &str, udid: &str, args: &[String]) -> Vec<String> {
    let mut argv = vec![verb.to_string()];
    if args.iter().any(|a| a == "{udid}") {
        argv.extend(args.iter().map(|a| {
            if a == "{udid}" {
                udid.to_string()
            } else {
                a.clone()
            }
        }));
    } else {
        argv.push(udid.to_string());
        argv.extend(args.iter().cloned());
    }
    argv
}

/// The caller wrote a device where the verb takes none.
fn a_second_device(verb: &str, args: &[String]) -> Option<CliError> {
    exec_arity_complaint(verb, args).map(|complaint| CliError::said(Cause::Flow, complaint))
}

/// `exec` came back, so this process is not the tool: it was not started.
fn not_become(err: &std::io::Error) -> CliError {
    CliError::host(format!("exec xcrun simctl: {err}"))
}

pub(crate) async fn cmd_sim_exec(
    device: &str,
    verb: &str,
    args: &[String],
) -> Result<ExitCode, CliError> {
    let udid = resolve_device(device)?;
    if let Some(refused) = a_second_device(verb, args) {
        return Err(refused);
    }
    let argv = exec_argv(verb, &udid, args);
    // exec(2), not spawn: the caller's pid becomes simctl itself, so shell
    // job control (`& ... kill -INT $!`) reaches simctl directly — required
    // for recordVideo, whose output is only finalized on a clean SIGINT.
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new("xcrun")
        .arg("simctl")
        .args(&argv)
        .exec();
    Err(not_become(&err))
}

/// Where the desktop window of `app` (the app in front when none is named)
/// sits on `device`. A device whose apps have no window of their own is
/// refused by its driver, which asks its runner nothing.
async fn window_on(
    device: &str,
    port: Option<u16>,
    app: Option<&str>,
) -> Result<smix_input::WindowBounds, CliError> {
    let (port, platform) = crate::runner_target::runner_dial_target(port, Some(device), None)?;
    let sits = act::driver_for(platform, port).window_bounds(app).await;
    Ok(sits.map_err(crate::crown_cmd::bare_prompt)?)
}

pub(crate) async fn sim(simctl: SimctlClient, action: SimAction) -> Result<ExitCode, CliError> {
    match action {
        SimAction::Screenshot {
            device,
            out,
            window,
            app,
            runner_port: port_flag,
        } => {
            use smix_simctl::registry::DeviceKind;
            if out.as_os_str() == "-" && crate::outcome::json() {
                crate::outcome::failure::say(
                    smix_error::Cause::Flow,
                    "error: smix sim screenshot - --json: `-` writes the PNG to stdout and \
                     --json prints its object there; name a file, or leave --json out",
                );
                return Ok(ExitCode::from(2));
            }
            let udid = resolve_device(&device)?;
            let window = if window {
                Some(window_on(&device, port_flag, app.as_deref()).await?)
            } else {
                None
            };
            // Sense is a flat capability: which tool takes the
            // picture is smix's problem, not the caller's. What is
            // not flat is a phone — its screen comes from the
            // runner's XCUIScreen, and there is no device-tooling
            // path to it at all. §9#1's third constraint says that
            // has to be said out loud rather than degraded into an
            // empty file that every later assertion measures.
            let png = match device_kind_of(&device) {
                DeviceKind::Simulator => simctl.screenshot(&udid).await?,
                DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
                    use smix_sdk::device_control::DeviceControl;
                    smix_sdk::android_device::AndroidDeviceControl::new()
                        .screenshot(&udid)
                        .await?
                }
                DeviceKind::PhysicalIos => {
                    // Two routes, and the phone says which. Until
                    // Xcode 27 Apple exposed no screen capture for
                    // a phone through devicectl, and the runner's
                    // `XCUIScreen` was the only one — which needs
                    // the runner up. Xcode 27's devicectl has
                    // `capture screenshot`, and a phone that lists
                    // the capability is asked directly.
                    use smix_sdk::device_control::DeviceControl;
                    let phone = smix_sdk::devicectl_device::DevicectlClient::new(&udid);
                    let offers = phone
                        .offers(smix_sdk::devicectl_device::CAPABILITY_SCREENSHOT)
                        .await
                        .ok();
                    smix_lease::reach::allowed(&udid).map_err(|refused| {
                        let cause = smix_target::registration::refusal_cause(&refused);
                        crate::CliError::said(cause, refused.to_string())
                    })?;
                    match phone_screenshot_route(offers) {
                        PhoneScreenshotRoute::Devicectl => phone.screenshot(&udid).await?,
                        PhoneScreenshotRoute::Runner => {
                            let port = act::runner_port(port_flag)?;
                            crate::runner_target::unanswered::phone_screen(port)?
                        }
                    }
                }
            };
            let png = match &window {
                Some(window) => {
                    smix_sdk::crop_to_window(&png, window).map_err(crate::crown_cmd::bare_prompt)?
                }
                None => png,
            };
            if out.as_os_str() == "-" {
                crate::stdout::put_stdout_bytes(&png);
            } else {
                std::fs::write(&out, &png)
                    .map_err(|e| CliError::host(format!("write {}: {e}", out.display())))?;
                if crate::outcome::json() {
                    crate::outcome::print_read(
                        true,
                        &crate::outcome::fields!({
                            "result": { "path": out, "bytes": png.len() },
                        }),
                    );
                }
                println!(
                    "screenshot: {udid} → {} ({} bytes)",
                    out.display(),
                    png.len()
                );
            }
        }
        SimAction::Reverse {
            device,
            port,
            to,
            remove,
        } => {
            use smix_sdk::device_control::DeviceControl;
            let serial = resolve_android_serial(&device)?;
            let control = smix_sdk::android_device::AndroidDeviceControl::new();
            let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
            let acted_on = crate::outcome::Device {
                id: serial.clone(),
                kind: crate::device_kind_of(&device),
            };
            let asked = if remove {
                crate::reverse_cmd::Asked::Close
            } else {
                crate::reverse_cmd::Asked::Open {
                    host_port: to.unwrap_or(port),
                }
            };
            if remove {
                control.reverse_port_remove(&serial, port).await?;
                smix_lease::store::drop_reverse(&leases, &serial, port)
                    .map_err(|e| CliError::lease_said(&e, e.to_string()))?;
                println!("reverse: {serial} tcp:{port} closed");
            } else {
                // The device's own port is the default: a caller
                // who wants them to differ says so.
                let host_port = to.unwrap_or(port);
                control.reverse_port(&serial, port, host_port).await?;
                // Written after adb took it, never before. A row
                // for a route that was never opened would have
                // the next teardown close something that is not
                // there, and report a clean device either way.
                smix_lease::store::record_reverse(&leases, &serial, &serial, port, host_port)
                    .map_err(|e| CliError::lease_said(&e, e.to_string()))?;
                println!(
                    "reverse: {serial} tcp:{port} -> 127.0.0.1:{host_port} \
                     (stays open until `smix sim reverse --device {device} {port} --remove`, \
                     or until the device goes away)"
                );
            }
            crate::reverse_cmd::read_back(acted_on, port, asked)
                .await
                .print();
        }
        SimAction::Log(args) => sim_log::run(args).await?,
        SimAction::Exec { device, verb, args } => {
            return cmd_sim_exec(&device, &verb, &args).await;
        }
        _ => unreachable!("cmd::sim routes only this family's verbs here"),
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{PhoneScreenshotRoute, phone_screenshot_route};

    // Which tool takes a phone's picture is decided by what the phone
    // says it offers, not by trying one and falling back to the other.
    #[test]
    fn a_phone_that_offers_capture_is_asked_itself() {
        assert_eq!(
            phone_screenshot_route(Some(true)),
            PhoneScreenshotRoute::Devicectl
        );
    }

    // Xcode <= 26's devicectl lists no such capability, and there the
    // runner's XCUIScreen is the only way a phone is seen.
    #[test]
    fn a_phone_that_does_not_is_seen_through_the_runner() {
        assert_eq!(
            phone_screenshot_route(Some(false)),
            PhoneScreenshotRoute::Runner
        );
    }

    // devicectl could not be asked, or does not list the phone: nothing
    // was learned about capture, and the runner is the route that needs
    // nothing from devicectl.
    #[test]
    fn a_phone_devicectl_cannot_speak_for_is_seen_through_the_runner() {
        assert_eq!(phone_screenshot_route(None), PhoneScreenshotRoute::Runner);
    }

    const UDID: &str = "5D087114-ECB3-443C-8DDB-40EEF9CFB90C";

    // `sim exec` prints no object, so whose failure it is is read here
    #[test]
    fn a_second_device_is_the_caller_s_writing() {
        let args = [UDID.to_string(), "app://x".to_string()];
        let refused = a_second_device("openurl", &args).expect("a device after the verb");
        assert_eq!(refused.whose(), Cause::Flow);
        let complaint = exec_arity_complaint("openurl", &args).expect("the same");
        assert_eq!(refused.to_string(), complaint);
    }

    #[test]
    fn a_tool_that_exec_did_not_become_is_the_host_s() {
        let err = std::io::Error::from(std::io::ErrorKind::NotFound);
        let said = not_become(&err);
        assert_eq!(said.whose(), Cause::Host);
        assert_eq!(said.to_string(), format!("exec xcrun simctl: {err}"));
    }

    /// The mistake that produced an opaque OSStatus -50.
    #[test]
    fn a_second_device_argument_is_named_as_the_mistake() {
        let complaint = exec_arity_complaint(
            "openurl",
            &[
                "74CAF762-06F0-4687-9D29-E737A435AEAF".to_string(),
                "insight://x".to_string(),
            ],
        )
        .expect("a udid passed to openurl is always a mistake");
        assert!(
            complaint.contains("takes no device argument"),
            "{complaint}"
        );
        assert!(
            complaint.contains("smix sim exec --device <ALIAS> openurl insight://x"),
            "it has to show the corrected command: {complaint}"
        );
    }

    /// A verb this does not know about is passed straight through.
    ///
    /// Guessing at arity for every verb would refuse the ones nobody
    /// thought about, and those are what a passthrough is for.
    #[test]
    fn an_unknown_verb_is_not_second_guessed() {
        assert!(
            exec_arity_complaint(
                "spawn",
                &["74CAF762-06F0-4687-9D29-E737A435AEAF".to_string()]
            )
            .is_none()
        );
    }

    #[test]
    fn an_ordinary_call_is_not_complained_about() {
        assert!(exec_arity_complaint("openurl", &["insight://x".to_string()]).is_none());
    }

    #[test]
    fn exec_argv_injects_udid_after_verb() {
        let argv = exec_argv(
            "push",
            UDID,
            &["com.example.app".into(), "payload.json".into()],
        );
        assert_eq!(argv, ["push", UDID, "com.example.app", "payload.json"]);
    }

    #[test]
    fn exec_argv_substitutes_placeholder_instead_of_injecting() {
        let argv = exec_argv(
            "spawn",
            UDID,
            &[
                "-s".into(),
                "{udid}".into(),
                "launchctl".into(),
                "list".into(),
            ],
        );
        assert_eq!(argv, ["spawn", "-s", UDID, "launchctl", "list"]);
    }
}
