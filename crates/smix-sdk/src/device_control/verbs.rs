use super::Availability;

/// The operating system a driven device runs.
///
/// `smix_driver::Platform`, `smix_target::Platform`, `RunnerPlatform` and
/// `FlowPlatform` each name which of the two runners drives a device, and
/// an Apple TV and an Apple Watch are driven by the iOS runner, so none of
/// them can tell a television from a phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceOs {
    /// An iPhone or an iPad.
    Ios,
    /// An Android phone, tablet or foldable.
    Android,
    /// An Apple TV.
    Tvos,
    /// An Apple Watch.
    Watchos,
}

impl DeviceOs {
    /// Every value, in the column order of [`VERB_PLATFORMS`].
    pub const ALL: [Self; 4] = [Self::Ios, Self::Android, Self::Tvos, Self::Watchos];

    /// The lowercase word for this system.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            DeviceOs::Ios => "ios",
            DeviceOs::Android => "android",
            DeviceOs::Tvos => "tvos",
            DeviceOs::Watchos => "watchos",
        }
    }
}

// each row is written as a method of the driver trait, so a row named
// after nothing the driver has does not compile
macro_rules! verb_rows {
    ($($verb:ident => $cells:expr),+ $(,)?) => {
        /// Which driving verbs each operating system can carry out.
        ///
        /// Rows are named after methods of [`smix_driver::Driver`]; columns
        /// are in [`DeviceOs::ALL`] order. A cell is a fact about the
        /// device, not about which runner serves it.
        pub const VERB_PLATFORMS: &[(&str, [Availability; 4])] =
            &[$((stringify!($verb), $cells)),+];

        #[allow(dead_code)] // never called: naming the methods is the whole check
        fn rows_are_driver_methods<D: smix_driver::Driver>() {
            $(let _ = D::$verb;)+
        }
    };
}

verb_rows! {
    swipe_at_norm_coord => [
        Availability::Works,
        Availability::Works,
        Availability::RefusedByName {
            why: smix_input::tv_swipe::TV_SWIPE_REFUSED,
            instead: smix_input::tv_swipe::ARROWS_MOVE_THE_FOCUS,
        },
        Availability::Works,
    ],
}

/// What one driving verb does on one operating system, or `None` if the
/// table has no row for the verb.
#[must_use]
pub fn verb_availability(verb: &str, os: DeviceOs) -> Option<Availability> {
    let idx = DeviceOs::ALL.iter().position(|o| *o == os)?;
    VERB_PLATFORMS
        .iter()
        .find(|(name, _)| *name == verb)
        .map(|(_, row)| row[idx])
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_input::tv_swipe::TV_SWIPE_REFUSED;

    const SWIPE: &str = "swipe_at_norm_coord";

    #[test]
    fn there_are_four_systems_under_four_words() {
        assert_eq!(DeviceOs::ALL.len(), 4);
        assert_eq!(
            DeviceOs::ALL.map(DeviceOs::name),
            ["ios", "android", "tvos", "watchos"]
        );
        assert_eq!(
            DeviceOs::ALL,
            [
                DeviceOs::Ios,
                DeviceOs::Android,
                DeviceOs::Tvos,
                DeviceOs::Watchos
            ]
        );
    }

    #[test]
    fn the_table_has_one_row_and_it_is_the_swipe() {
        assert_eq!(VERB_PLATFORMS.len(), 1);
        assert_eq!(VERB_PLATFORMS[0].0, SWIPE);
    }

    #[test]
    fn a_swipe_works_wherever_there_is_a_touch_screen() {
        let mut checked = 0;
        for os in [DeviceOs::Ios, DeviceOs::Android, DeviceOs::Watchos] {
            assert_eq!(
                verb_availability(SWIPE, os),
                Some(Availability::Works),
                "a swipe on {}",
                os.name()
            );
            checked += 1;
        }
        assert_eq!(checked, 3);
    }

    #[test]
    fn a_television_refuses_a_swipe_by_name() {
        let cell = verb_availability(SWIPE, DeviceOs::Tvos);
        let Some(Availability::RefusedByName { why, instead }) = cell else {
            panic!("a swipe on tvos must be refused by name, the table says {cell:?}");
        };
        assert_eq!(
            why, TV_SWIPE_REFUSED,
            "the cell says what every entry prints"
        );
        assert!(!why.is_empty() && !instead.is_empty());
    }

    #[test]
    fn a_verb_without_a_row_has_no_answer() {
        let mut checked = 0;
        for os in DeviceOs::ALL {
            assert_eq!(verb_availability("swipe", os), None);
            assert_eq!(verb_availability("no_such_verb", os), None);
            checked += 1;
        }
        assert_eq!(checked, 4);
    }
}
