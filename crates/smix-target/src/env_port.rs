//! `SMIX_RUNNER_PORT`, read the one way: unset is no port, set to
//! something that is not a port is an error.
//!
//! Each surface used to parse it with `.ok()`, so `SMIX_RUNNER_PORT=2208`
//! typed short, or `22087 ` with a space, quietly became the default and
//! the command dialled a runner nobody asked for.

/// The name of the variable.
pub const RUNNER_PORT_ENV: &str = "SMIX_RUNNER_PORT";

/// `SMIX_RUNNER_PORT` was set to something that is not a TCP port.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("SMIX_RUNNER_PORT={0:?} is not a TCP port (1..=65535); unset it or give a port")]
pub struct BadEnvPort(pub String);

/// The port `raw` (the variable's value, if set) names.
///
/// # Errors
///
/// [`BadEnvPort`] when it is set and is not a port.
pub fn env_port(raw: Option<&str>) -> Result<Option<u16>, BadEnvPort> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    match raw.parse::<u16>() {
        Ok(port) if port != 0 => Ok(Some(port)),
        _ => Err(BadEnvPort(raw.to_string())),
    }
}

/// [`env_port`] on this process's environment.
///
/// # Errors
///
/// [`BadEnvPort`] when the variable is set and is not a port, or is not
/// Unicode.
pub fn env_port_here() -> Result<Option<u16>, BadEnvPort> {
    match std::env::var(RUNNER_PORT_ENV) {
        Ok(v) => env_port(Some(&v)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(v)) => Err(BadEnvPort(v.to_string_lossy().into_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_variable_that_is_not_a_port_is_an_error() {
        assert_eq!(env_port(None), Ok(None));
        assert_eq!(env_port(Some("22090")), Ok(Some(22090)));
        for raw in ["abc", "65536", "", "0"] {
            let got = env_port(Some(raw));
            assert!(
                got.as_ref()
                    .is_err_and(|e| e.to_string().contains(&format!("SMIX_RUNNER_PORT={raw:?}"))),
                "expected Err for {raw:?}, got {got:?}"
            );
        }
    }
}
