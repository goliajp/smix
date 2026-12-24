//! Which control drives a device, by its kind.

/// Whatever drives this kind of device, as the SDK decides it. A phone's
/// control asks for its opt-in, as the flow path does.
pub(crate) fn device_control_for(
    kind: smix_simctl::registry::DeviceKind,
    udid: &str,
) -> Box<dyn smix_sdk::device_control::DeviceControl> {
    smix_sdk::device_control::for_kind(kind, udid)
}

/// Run `work` holding the device's lease: what every command that changes
/// a whole device's state goes through, so it stops on a device somebody
/// else is driving, or whose holder cannot be read, before changing it.
pub(crate) async fn holding<T>(
    kind: smix_simctl::registry::DeviceKind,
    id: &str,
    work: impl std::future::Future<Output = Result<T, crate::CliError>>,
) -> Result<T, crate::CliError> {
    let control = device_control_for(kind, id);
    crate::with_device_lease(control.as_ref(), id, |leased| async move {
        Ok((work.await?, leased))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    // A made-up phone no registry row opts in: refused before devicectl is
    // started, so nothing is reached.
    #[tokio::test]
    async fn a_phone_with_no_opt_in_keeps_its_clipboard() {
        let control = device_control_for(DeviceKind::PhysicalIos, "00008110-000A1B2C3D4E5F60");
        let e = control
            .pasteboard_set("00008110-000A1B2C3D4E5F60", "x")
            .await
            .expect_err("a phone's clipboard was written without an opt-in");
        assert!(e.to_string().contains("allow-destructive"), "{e}");
    }
}
