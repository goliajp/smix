//! What `smix run` settles before its first flow.

use crate::CliError;
use smix_adapter_maestro::FlowPlatform;
use smix_capsule::runner::ResolvedSwitch;
use smix_simctl::registry::DeviceKind;
use std::path::{Path, PathBuf};

/// Refuse the whole command on a phone not opted in to what its flows will
/// do, so that nothing of it runs. `parse` are the two switches that change
/// how a flow reads. Asked before the lease is taken: taking one settles
/// what a dead run left on the device.
pub(super) fn refuse_without_opt_in(
    flows: &[PathBuf],
    device: Option<&str>,
    [ocr, ai]: [&ResolvedSwitch; 2],
) -> Result<(), CliError> {
    let platform = match device.map(crate::device_kind_of) {
        Some(DeviceKind::PhysicalAndroid) => FlowPlatform::Android,
        Some(DeviceKind::PhysicalIos) => FlowPlatform::Ios,
        Some(DeviceKind::Simulator | DeviceKind::Emulator) | None => return Ok(()),
    };
    smix_adapter_maestro::set_auto_ocr_fallback_override(Some(ocr.value));
    smix_adapter_maestro::set_ai_assertions_override(Some(ai.value));
    smix_adapter_maestro::refuse_without_opt_in(flows, platform, device)
        .map_err(|e| CliError::said(crate::error::simctl_cause(&e), e.to_string()))
}

pub(super) fn per_flow_debug_output(
    debug_output: &Option<PathBuf>,
    multi_flow: bool,
    flow_path: &Path,
) -> Option<PathBuf> {
    debug_output.as_ref().map(|d| {
        if multi_flow {
            let stem = flow_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("flow")
                .to_string();
            d.join(stem)
        } else {
            d.clone()
        }
    })
}
