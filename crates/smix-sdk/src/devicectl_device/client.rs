use super::*;

impl DevicectlClient {
    /// Bind to one device by UDID.
    ///
    /// The UDID is the usbmux serial, not the CoreDevice UUID that
    /// `devicectl list devices` prints in its Identifier column — the
    /// same phone answers to both, and only the former matches what a
    /// registry entry holds.
    #[must_use]
    pub fn new(udid: impl Into<String>) -> Self {
        Self {
            udid: udid.into(),
            recording: tokio::sync::Mutex::new(None),
            pasteboard: None,
        }
    }

    /// The device this client drives.
    #[must_use]
    pub fn udid(&self) -> &str {
        &self.udid
    }

    /// What `devicectl list devices` says right now, as JSON.
    pub(super) async fn list_devices_json(&self) -> Result<String, DeviceControlError> {
        let (_, listing) = capture_scratch("unused");
        let listed = async {
            run(&self.argv(DevicectlVerb::ListDevices {
                json_output: &listing.to_string_lossy(),
            }))
            .await?;
            Ok::<_, DeviceControlError>(tokio::fs::read_to_string(&listing).await?)
        }
        .await;
        let _ = tokio::fs::remove_file(&listing).await; // scratch; absent when the listing failed
        listed
    }

    /// Does this device list `feature` among its capabilities right now?
    ///
    /// "Right now" matters: a device that is shut down or disconnected
    /// lists almost nothing, so the answer is about a reachable device.
    ///
    /// # Errors
    /// When devicectl cannot be run, or does not list this device at all.
    pub async fn offers(&self, feature: &str) -> Result<bool, DeviceControlError> {
        device_offers(&self.list_devices_json().await?, &self.udid, feature)
    }

    /// argv for `devicectl`, after the `xcrun devicectl` words.
    ///
    /// Every form names the device. A `devicectl` invocation without
    /// `--device` acts on whichever paired device it feels like, which is
    /// the same failure mode as an `adb` command with no `-s` — and that
    /// one has already wiped a phone in this project's history.
    #[must_use]
    pub fn argv(&self, verb: DevicectlVerb<'_>) -> Vec<String> {
        smix_simctl::devicectl::argv(&self.udid, self.pasteboard.as_deref(), verb)
    }

    /// Read and write the pasteboard of this name instead of the general
    /// one. A named pasteboard is the device's own notion: apps make them
    /// to pass data without touching what the user copied.
    #[must_use]
    pub fn on_pasteboard(mut self, name: &str) -> Self {
        self.pasteboard = Some(name.to_string());
        self
    }
}
