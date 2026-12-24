//! Launching on Android, done when the app has drawn.

use smix_adb::Launched;
use smix_simctl::DeviceControlError;

use super::{AndroidDeviceControl, adb_to_simctl_err};

impl AndroidDeviceControl {
    /// Start the activity and wait for it to draw, so the next step reads
    /// the app rather than the screen it is opening over. An app that has
    /// not drawn when the wait ends is left running, not failed: it may
    /// still draw before the next step gives up. Whether it drew is kept
    /// for [`crate::DeviceControl::take_launched`].
    pub(super) async fn launch_until_drawn(
        &self,
        serial: &str,
        bundle_id: &str,
        activity: &str,
        extras: &[(&str, &str)],
    ) -> Result<u32, DeviceControlError> {
        let launched = self
            .client
            .start_activity_until_drawn(serial, bundle_id, activity, extras)
            .await
            .map_err(|e| adb_to_simctl_err(e, "shell am start -W"))?;
        self.launches
            .lock()
            .await
            .insert(serial.to_string(), launched);
        Ok(0)
    }
}

/// Launch arguments as the string extras of the intent that starts the
/// activity: each two are a name and its value.
///
/// Since smix 27.0.0.
///
/// # Errors
///
/// [`DeviceControlError::NotForThisKind`] for an odd number of them. The
/// one without a value need not be the last, so all the names are told.
pub fn launch_extras(args: &[String]) -> Result<Vec<(&str, &str)>, DeviceControlError> {
    let (pairs, left) = args.as_chunks::<2>();
    if let [last] = left {
        let names: Vec<String> = args.iter().step_by(2).map(|n| format!("`{n}`")).collect();
        return Err(DeviceControlError::NotForThisKind {
            why: format!(
                "an Android app is given its launch arguments as string extras of the intent, \
                 each a name and then its value, and {} is an odd number. Taken two by two, the \
                 names are {}, and `{last}` is left without a value. Give the name that has no \
                 value one, such as `true`",
                args.len(),
                names.join(", ")
            ),
        });
    }
    Ok(pairs
        .iter()
        .map(|[k, v]| (k.as_str(), v.as_str()))
        .collect())
}

/// What the next step is told of a launch that was not seen to draw;
/// `None` when it drew.
pub(crate) fn not_drawn_note(bundle_id: &str, launched: &Launched) -> Option<String> {
    match launched {
        Launched::Drew { .. } => None,
        Launched::NotDrawn { status } => Some(format!(
            "{bundle_id} was launched and Android stopped waiting for it to draw (Status: {status}); \
             the next step may read the screen it is opening over"
        )),
        Launched::StillWaiting => Some(format!(
            "{bundle_id} was launched and had not drawn after {} s; \
             the next step may read the screen it is opening over",
            smix_adb::LAUNCH_DRAWS_WITHIN.as_secs()
        )),
    }
}
