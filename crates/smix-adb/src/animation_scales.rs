//! Read and write the three animation scales in one device-shell round trip.
use crate::settings::ANIMATION_SCALES;
use crate::{AdbClient, AdbError};
use std::collections::BTreeMap;

type Scales = BTreeMap<String, Option<String>>;

/// printed between the writes and the reads: `settings delete` reports
/// its row count on stdout, and that line is not a scale
const READ_BACK: &str = "--smix-read-back--";

fn read_script() -> impl Iterator<Item = String> {
    ANIMATION_SCALES
        .into_iter()
        .map(|k| format!("settings get global {k}"))
}

fn parse_reply(serial: &str, subcommand: &str, reply: &str) -> Result<Scales, AdbError> {
    let lines: Vec<_> = reply.lines().collect();
    if lines.len() != ANIMATION_SCALES.len() {
        return Err(AdbError::Malformed {
            subcommand: subcommand.into(),
            detail: format!("expected three animation scale values on {serial}, got {reply:?}"),
        });
    }
    Ok(ANIMATION_SCALES
        .into_iter()
        .zip(lines)
        .map(|(key, value)| {
            let value = value.trim();
            (
                key.to_string(),
                (value != "null").then(|| value.to_string()),
            )
        })
        .collect())
}

impl AdbClient {
    /// Read each scale verbatim. Android prints `null` for an unset key.
    pub async fn animation_scales(&self, serial: &str) -> Result<Scales, AdbError> {
        let script = read_script().collect::<Vec<_>>().join(" && ");
        let reply = self.shell(serial, &[&script]).await?;
        parse_reply(serial, "shell settings get", &reply)
    }

    /// Write the given scales, deleting a key given as `None`, and return
    /// what the device then reports for all three, in the same shell.
    pub async fn write_animation_scales(
        &self,
        serial: &str,
        scales: &Scales,
    ) -> Result<Scales, AdbError> {
        if let Some(key) = scales
            .keys()
            .find(|k| !ANIMATION_SCALES.contains(&k.as_str()))
        {
            return Err(AdbError::Malformed {
                subcommand: "shell settings".into(),
                detail: format!("unknown animation scale {key:?}"),
            });
        }
        let writes = ANIMATION_SCALES.into_iter().filter_map(|key| {
            Some(match scales.get(key)? {
                Some(v) => format!(
                    "settings put global {key} {}",
                    crate::packages::shell_quoted(v)
                ),
                None => format!("settings delete global {key}"),
            })
        });
        let script = writes
            .chain([format!("echo {READ_BACK}")])
            .chain(read_script())
            .collect::<Vec<_>>()
            .join(" && ");
        let reply = self.shell(serial, &[&script]).await?;
        let Some((_, read)) = reply.split_once(&format!("{READ_BACK}\n")) else {
            return Err(AdbError::Malformed {
                subcommand: "shell settings".into(),
                detail: format!(
                    "the read-back of the animation scales on {serial} never began: {reply:?}"
                ),
            });
        };
        parse_reply(serial, "shell settings", read)
    }
}
