//! Whether a `verified: true` came from a read that answered at its first
//! look, said in the result as `readOnce: true`. The table is shared with
//! the MCP server, which answers two of its reads.

pub(crate) use smix_sdk::looked::{Platform, ReadOnceAt, ReadRule};
use smix_simctl::registry::DeviceKind;

/// A read-back whose answer can be undone, with its platform where the
/// command names it without a device.
pub(crate) type ReadOnce = (ReadOnceAt, Option<Platform>);

/// The platform a device of `kind` runs.
pub(crate) const fn platform(kind: DeviceKind) -> Platform {
    match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => Platform::Ios,
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => Platform::Android,
    }
}

/// Whether `at` reads until what was asked stays on `on`; where the
/// platform is not known, whether it does on any.
pub(crate) fn stays(at: ReadOnceAt, on: Option<Platform>) -> bool {
    let stays = |on| at.rule(on) == Some(ReadRule::Stays);
    on.map_or_else(|| stays(Platform::Ios) || stays(Platform::Android), stays)
}

/// Whether a `verified: true` from `read` says `readOnce`, on the platform
/// the command named or else that of a device of `kind`: not where neither
/// is known.
pub(crate) fn says(read: Option<ReadOnce>, kind: Option<DeviceKind>) -> bool {
    read.is_some_and(|(at, on)| {
        on.or(kind.map(platform))
            .is_some_and(|on| at.says_read_once(on))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_runs_one_platform() {
        let ios = DeviceKind::ALL
            .iter()
            .filter(|k| platform(**k) == Platform::Ios)
            .count();
        assert_eq!((ios, DeviceKind::ALL.len()), (2, 4));
    }

    #[test]
    fn only_a_popup_on_android_reads_until_it_stays() {
        let staying: Vec<_> = ReadOnceAt::ALL
            .iter()
            .flat_map(|at| [Platform::Ios, Platform::Android].map(|on| (*at, on)))
            .filter(|(at, on)| stays(*at, Some(*on)))
            .collect();
        assert_eq!(
            staying,
            [(ReadOnceAt::SystemPopupAction, Platform::Android)]
        );
    }

    #[test]
    fn a_read_on_a_platform_not_known_stays_where_it_does_on_any() {
        let staying: Vec<_> = ReadOnceAt::ALL
            .into_iter()
            .filter(|at| stays(*at, None))
            .collect();
        assert_eq!(staying, [ReadOnceAt::SystemPopupAction]);
        assert!(!says(Some((ReadOnceAt::SystemPopupAction, None)), None));
    }
}
