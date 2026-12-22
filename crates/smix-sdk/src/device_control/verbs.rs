use super::{Availability, RefusalRule};
use smix_input::{platform_refusal as platform, tv_swipe};

/// The operating system a driven device runs.
///
/// `smix_driver::Platform`, `smix_target::Platform`, `RunnerPlatform` and
/// `FlowPlatform` each name which of the two runners drives a device, and
/// an Apple TV and an Apple Watch are driven by the iOS runner, so none of
/// them can tell a television from a phone.
///
/// The iOS runner drives a Vision Pro's simulator too, and which verbs work
/// there has not been measured: its column says so in every row.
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
    /// An Apple Vision Pro.
    Visionos,
}

impl DeviceOs {
    /// Every value, in the column order of [`VERB_PLATFORMS`].
    pub const ALL: [Self; 5] = [
        Self::Ios,
        Self::Android,
        Self::Tvos,
        Self::Watchos,
        Self::Visionos,
    ];

    /// This system's column in a row of [`VERB_PLATFORMS`].
    const fn column(self) -> usize {
        match self {
            DeviceOs::Ios => 0,
            DeviceOs::Android => 1,
            DeviceOs::Tvos => 2,
            DeviceOs::Watchos => 3,
            DeviceOs::Visionos => 4,
        }
    }

    /// The lowercase word for this system.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            DeviceOs::Ios => "ios",
            DeviceOs::Android => "android",
            DeviceOs::Tvos => "tvos",
            DeviceOs::Watchos => "watchos",
            DeviceOs::Visionos => "visionos",
        }
    }
}

/// What the table knows of one driving verb on one operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerbCell {
    /// It works or is refused by name.
    Measured(Availability),
    /// Nobody has established it, and the table promises nothing: the verb
    /// may work, or the driver or the runner may refuse it.
    NotMeasured,
}

// a vision pro: nobody has measured it
const UNKNOWN: VerbCell = VerbCell::NotMeasured;
const WORKS: VerbCell = VerbCell::Measured(Availability::Works);

const fn refused(why: &'static str, instead: &'static str) -> VerbCell {
    VerbCell::Measured(Availability::RefusedByName {
        rule: RefusalRule::UnsupportedOnPlatform,
        why,
        instead,
    })
}

// each row is written as a method of the driver trait, so a row named
// after nothing the driver has does not compile
macro_rules! verb_rows {
    ($($verb:ident => $cells:expr),+ $(,)?) => {
        /// The driving verbs some operating system cannot carry out, or
        /// carries out in a way of its own, and what each system does.
        ///
        /// Rows are named after methods of [`smix_driver::Driver`]; columns
        /// are in [`DeviceOs::ALL`] order. A cell is a fact about the
        /// device, not about which runner serves it.
        pub const VERB_PLATFORMS: &[(&str, [VerbCell; 5])] =
            &[$((stringify!($verb), $cells)),+];

        #[allow(dead_code)] // never called: naming the methods is the whole check
        fn rows_are_driver_methods<D: smix_driver::Driver>() {
            $(let _ = D::$verb;)+
        }
    };
}

const NO_CROWN: VerbCell = refused(platform::NO_CROWN, platform::SCROLL_INSTEAD);
const NO_POINTER: VerbCell = refused(platform::NO_POINTER, platform::TOUCH_INSTEAD);
const NO_WINDOW_TO_SIZE: VerbCell =
    refused(platform::NO_WINDOW_TO_SIZE, platform::ANOTHER_DEVICE_SIZE);
const NO_WINDOW: VerbCell = refused(platform::NO_WINDOW_OF_ITS_OWN, platform::THE_WHOLE_SCREEN);
const TYPED_ONLY: VerbCell = refused(platform::TYPED_ONLY, platform::TYPE_INSTEAD);
const NO_KEYBOARD: VerbCell = refused(
    platform::NO_KEYBOARD_FOR_A_COMBINATION,
    platform::ONE_KEY_AT_A_TIME,
);
const TV_DRAG: VerbCell = refused(platform::TV_DRAG_REFUSED, tv_swipe::ARROWS_MOVE_THE_FOCUS);
const TV_SWIPE: VerbCell = refused(tv_swipe::TV_SWIPE_REFUSED, tv_swipe::ARROWS_MOVE_THE_FOCUS);
const NO_TEXT: VerbCell = refused(platform::NO_TEXT_RECOGNITION, platform::NAME_THE_ELEMENT);

verb_rows! {
    rotate_crown => [NO_CROWN, NO_CROWN, NO_CROWN, WORKS, UNKNOWN],
    mouse => [NO_POINTER, WORKS, NO_POINTER, NO_POINTER, UNKNOWN],
    set_window_size => [NO_WINDOW_TO_SIZE, WORKS, NO_WINDOW_TO_SIZE, NO_WINDOW_TO_SIZE, UNKNOWN],
    window_bounds => [NO_WINDOW, WORKS, NO_WINDOW, NO_WINDOW, UNKNOWN],
    set_text => [TYPED_ONLY, WORKS, TYPED_ONLY, TYPED_ONLY, UNKNOWN],
    press_key_combo => [WORKS, WORKS, NO_KEYBOARD, NO_KEYBOARD, UNKNOWN],
    drag => [WORKS, WORKS, TV_DRAG, WORKS, UNKNOWN],
    double_tap_at_norm_coord => [WORKS, WORKS, WORKS, WORKS, UNKNOWN],
    long_press_at_norm_coord => [WORKS, WORKS, WORKS, WORKS, UNKNOWN],
    swipe_once => [WORKS, WORKS, WORKS, WORKS, UNKNOWN],
    swipe_at_norm_coord => [WORKS, WORKS, TV_SWIPE, WORKS, UNKNOWN],
    find_text_by_ocr => [WORKS, WORKS, WORKS, NO_TEXT, UNKNOWN],
}

/// What one driving verb does on one operating system, or `None` if the
/// table has no row for the verb.
#[must_use]
pub fn verb_availability(verb: &str, os: DeviceOs) -> Option<VerbCell> {
    VERB_PLATFORMS
        .iter()
        .find(|(name, _)| *name == verb)
        .map(|(_, row)| row[os.column()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_five_systems_under_five_words() {
        assert_eq!(
            DeviceOs::ALL.map(DeviceOs::name),
            ["ios", "android", "tvos", "watchos", "visionos"]
        );
        for (at, os) in DeviceOs::ALL.into_iter().enumerate() {
            assert_eq!(os.column(), at, "the column of {}", os.name());
        }
    }

    #[test]
    fn the_table_has_twelve_rows_each_once() {
        let rows: Vec<&str> = VERB_PLATFORMS.iter().map(|(verb, _)| *verb).collect();
        assert_eq!(
            rows,
            [
                "rotate_crown",
                "mouse",
                "set_window_size",
                "window_bounds",
                "set_text",
                "press_key_combo",
                "drag",
                "double_tap_at_norm_coord",
                "long_press_at_norm_coord",
                "swipe_once",
                "swipe_at_norm_coord",
                "find_text_by_ocr",
            ]
        );
    }

    /// The systems a row refuses on, each under the platform rule and with
    /// both sentences.
    fn refused_on(verb: &str) -> Vec<&'static str> {
        let mut on = Vec::new();
        for os in DeviceOs::ALL {
            match verb_availability(verb, os).expect("the verb has a row") {
                VerbCell::Measured(Availability::RefusedByName { rule, why, instead }) => {
                    assert_eq!(rule, RefusalRule::UnsupportedOnPlatform, "{verb}");
                    assert!(!why.is_empty() && !instead.is_empty(), "{verb}");
                    on.push(os.name());
                }
                VerbCell::Measured(Availability::Works) | VerbCell::NotMeasured => {}
            }
        }
        on
    }

    #[test]
    fn every_verb_is_refused_on_the_systems_that_cannot_do_it() {
        let apple = ["ios", "tvos", "watchos"].as_slice();
        let wanted: [(&str, &[&str]); 12] = [
            ("rotate_crown", &["ios", "android", "tvos"]),
            ("mouse", apple),
            ("set_window_size", apple),
            ("window_bounds", apple),
            ("set_text", apple),
            ("press_key_combo", &["tvos", "watchos"]),
            ("drag", &["tvos"]),
            ("double_tap_at_norm_coord", &[]),
            ("long_press_at_norm_coord", &[]),
            ("swipe_once", &[]),
            ("swipe_at_norm_coord", &["tvos"]),
            ("find_text_by_ocr", &["watchos"]),
        ];
        assert_eq!(wanted.len(), VERB_PLATFORMS.len());
        let mut refused = 0;
        for (verb, on) in wanted {
            assert_eq!(refused_on(verb), on, "{verb}");
            refused += on.len();
        }
        assert_eq!(refused, 20);
    }

    #[test]
    fn what_is_not_measured_is_a_vision_pro_s_column_and_nothing_else() {
        let mut not_measured = Vec::new();
        for (verb, row) in VERB_PLATFORMS {
            for (os, cell) in DeviceOs::ALL.into_iter().zip(row) {
                if *cell == VerbCell::NotMeasured {
                    not_measured.push((*verb, os));
                }
            }
        }
        assert_eq!(not_measured.len(), VERB_PLATFORMS.len());
        assert!(not_measured.iter().all(|(_, os)| *os == DeviceOs::Visionos));
    }

    #[test]
    fn a_verb_without_a_row_has_no_answer() {
        for os in DeviceOs::ALL {
            assert_eq!(verb_availability("swipe", os), None);
            assert_eq!(verb_availability("no_such_verb", os), None);
        }
    }
}
