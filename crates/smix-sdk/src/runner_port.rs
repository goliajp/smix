//! Which port a device's runner is on, by the rules every smix front end
//! follows.

/// The port to reach `device`'s runner on: `SMIX_RUNNER_PORT`, then the
/// runner smix brought up on the device, then its registered
/// `runnerPort`, then its platform's default (22087 for iOS, 28080 for
/// Android). `device` is a UDID, an adb serial, or an alias or device name
/// in this machine's registry.
#[must_use]
pub fn runner_port_for(device: &str) -> u16 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let env_port = std::env::var("SMIX_RUNNER_PORT")
        .ok()
        .and_then(|p| p.parse().ok());
    smix_target::Host::open(&cwd)
        .port(&smix_target::Ask {
            device: Some(device),
            env_port,
            ..smix_target::Ask::default()
        })
        .0
}
