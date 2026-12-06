//! The `formFactor` of a listed device: `phone`, `tablet`, `watch`, `tv` or
//! `vision`, or no field when the device does not say.

/// A simulator's form factor, from its device type identifier, e.g.
/// `com.apple.CoreSimulator.SimDeviceType.iPad-Pro-13-inch-M4-8GB`.
pub(crate) fn of_simulator(device_type_identifier: &str) -> Option<&'static str> {
    let kind = device_type_identifier.rsplit('.').next()?;
    [
        ("iPad", "tablet"),
        ("iPhone", "phone"),
        ("iPod", "phone"),
        ("Apple-Watch", "watch"),
        ("Apple-TV", "tv"),
        ("Apple-Vision", "vision"),
    ]
    .into_iter()
    .find_map(|(prefix, form)| kind.starts_with(prefix).then_some(form))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simulator_is_named_by_its_device_type() {
        let t = |s: &str| of_simulator(&format!("com.apple.CoreSimulator.SimDeviceType.{s}"));
        assert_eq!(t("iPad-Pro-13-inch-M4-8GB"), Some("tablet"));
        assert_eq!(t("iPad-mini-A17-Pro"), Some("tablet"));
        assert_eq!(t("iPhone-17-Pro"), Some("phone"));
        assert_eq!(t("Apple-Watch-Series-11-46mm"), Some("watch"));
        assert_eq!(t("Apple-TV-4K-3rd-generation-4K"), Some("tv"));
        assert_eq!(t("Apple-Vision-Pro"), Some("vision"));
        assert_eq!(of_simulator(""), None);
        assert_eq!(t("Something-Else"), None);
    }
}
