//! The devices running now, for a cleanup that acts only on a device that
//! runs and for the look it takes afterwards.

/// The simulators simctl calls booted and the emulators adb calls ready,
/// each list kept apart with the reason when it could not be read.
pub(crate) struct Running {
    simulators: Result<Vec<String>, String>,
    emulators: Result<Vec<String>, String>,
}

impl Running {
    pub(crate) async fn listed() -> Self {
        let simulators = smix_simctl::devices::list_blocking()
            .map(|devices| {
                devices
                    .into_iter()
                    .filter(|d| d.state == "Booted")
                    .map(|d| d.udid)
                    .collect()
            })
            .map_err(|e| format!("simctl could not list the simulators: {e}"));
        let emulators = smix_adb::AdbClient::new()
            .devices()
            .await
            .map(|devices| {
                devices
                    .into_iter()
                    .filter(|d| d.state == "device")
                    .map(|d| d.serial)
                    .collect()
            })
            .map_err(|e| format!("adb could not list the emulators: {e}"));
        Self {
            simulators,
            emulators,
        }
    }

    /// Whether `id` is running, from the list its kind of id is in. A
    /// list that could not be read answers for none of its devices.
    pub(crate) fn has(&self, id: &str) -> Result<bool, String> {
        let list = if smix_simctl::registry::is_emulator_serial(id) {
            &self.emulators
        } else {
            &self.simulators
        };
        match list {
            Ok(ids) => Ok(ids.iter().any(|running| running == id)),
            Err(why) => Err(format!("whether {id} is running was not read: {why}")),
        }
    }

    /// `would`, what was judged of `id` as if it ran, for the device as it
    /// is: nothing holds of one that is off. Whether it runs is asked
    /// only when something would hold, so a list that could not be read
    /// fails the devices it matters for and no others.
    pub(crate) fn if_running<T>(
        &self,
        id: &str,
        would: Result<Option<T>, String>,
    ) -> Result<Option<T>, String> {
        match would {
            Ok(None) => Ok(None),
            Ok(Some(held)) => Ok(self.has(id)?.then_some(held)),
            Err(why) if self.has(id)? => Err(why),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMULATOR: &str = "0F0F0F0F-1111-2222-3333-444444444444";

    fn simctl_unread() -> Running {
        Running {
            simulators: Err("simctl could not list the simulators: xcrun exited 1".into()),
            emulators: Ok(vec!["emulator-5998".into()]),
        }
    }

    #[test]
    fn a_list_that_was_not_read_answers_for_none_of_its_devices() {
        let running = simctl_unread();
        assert_eq!(running.has("emulator-5998"), Ok(true));
        assert_eq!(running.has("emulator-5996"), Ok(false));
        let unread = running
            .has(SIMULATOR)
            .expect_err("simctl's list was not read");
        assert!(
            unread.contains(SIMULATOR) && unread.contains("simctl could not list"),
            "{unread}"
        );
    }

    #[test]
    fn whether_a_device_runs_is_asked_only_when_something_would_hold_of_it() {
        let running = simctl_unread();
        // nothing would hold: the list that was not read is not asked
        assert_eq!(running.if_running::<u64>(SIMULATOR, Ok(None)), Ok(None));
        let unread = running
            .if_running(SIMULATOR, Ok(Some(90)))
            .expect_err("it would be reclaimed if it ran, and that was not read");
        assert!(unread.contains("simctl could not list"), "{unread}");
        let unread = running
            .if_running::<u64>(SIMULATOR, Err("its holder could not be read".into()))
            .expect_err("whether it runs was not read");
        assert!(unread.contains("simctl could not list"), "{unread}");
        assert_eq!(
            running.if_running("emulator-5998", Ok(Some(90))),
            Ok(Some(90))
        );
        assert_eq!(running.if_running("emulator-5996", Ok(Some(90))), Ok(None));
        let off = running.if_running::<u64>("emulator-5996", Err("unreadable".into()));
        assert_eq!(off, Ok(None));
        let on = running.if_running::<u64>("emulator-5998", Err("unreadable".into()));
        assert_eq!(on, Err("unreadable".into()));
    }
}
