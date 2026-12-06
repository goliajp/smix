//! Read and write the three animation scales in one device-shell round trip.
use crate::settings::ANIMATION_SCALES;
use crate::{AdbClient, AdbError};
use std::collections::BTreeMap;

impl AdbClient {
    /// Read each scale verbatim. Android prints `null` for an unset key.
    pub async fn animation_scales(
        &self,
        serial: &str,
    ) -> Result<BTreeMap<String, Option<String>>, AdbError> {
        let script = ANIMATION_SCALES
            .map(|k| format!("settings get global {k}"))
            .join(" && ");
        let reply = self.shell(serial, &[&script]).await?;
        let lines: Vec<_> = reply.lines().collect();
        if lines.len() != ANIMATION_SCALES.len() {
            return Err(AdbError::Malformed {
                subcommand: "shell settings get".into(),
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

    /// Restore saved values, deleting keys that were originally absent.
    pub async fn write_animation_scales(
        &self,
        serial: &str,
        scales: &BTreeMap<String, Option<String>>,
    ) -> Result<(), AdbError> {
        if let Some(key) = scales
            .keys()
            .find(|k| !ANIMATION_SCALES.contains(&k.as_str()))
        {
            return Err(AdbError::Malformed {
                subcommand: "shell settings".into(),
                detail: format!("unknown animation scale {key:?}"),
            });
        }
        let mut commands = Vec::new();
        for key in ANIMATION_SCALES {
            if let Some(value) = scales.get(key) {
                commands.push(match value {
                    Some(v) => format!(
                        "settings put global {key} {}",
                        crate::packages::shell_quoted(v)
                    ),
                    None => format!("settings delete global {key}"),
                });
            }
        }
        if !commands.is_empty() {
            self.shell(serial, &[&commands.join(" && ")]).await?;
        }
        Ok(())
    }
}
