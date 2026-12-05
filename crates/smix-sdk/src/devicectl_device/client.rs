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
        let d = self.udid.clone();
        match verb {
            DevicectlVerb::Launch { bundle_id, args } => {
                // `--json-output` before the bundle id: everything after it
                // is handed to the app as its arguments.
                let mut v = vec![
                    "device".into(),
                    "process".into(),
                    "launch".into(),
                    "--device".into(),
                    d,
                    "--json-output".into(),
                    "-".into(),
                    bundle_id.to_string(),
                ];
                v.extend(args.iter().map(ToString::to_string));
                v
            }
            DevicectlVerb::OpenUrl { bundle_id, url } => vec![
                "device".into(),
                "process".into(),
                "launch".into(),
                "--device".into(),
                d,
                "--payload-url".into(),
                url.to_string(),
                bundle_id.to_string(),
            ],
            DevicectlVerb::Terminate { pid } => vec![
                "device".into(),
                "process".into(),
                "terminate".into(),
                "--device".into(),
                d,
                "--pid".into(),
                pid.to_string(),
            ],
            DevicectlVerb::Install { app_path } => vec![
                "device".into(),
                "install".into(),
                "app".into(),
                "--device".into(),
                d,
                app_path.to_string(),
            ],
            DevicectlVerb::Uninstall { bundle_id } => vec![
                "device".into(),
                "uninstall".into(),
                "app".into(),
                "--device".into(),
                d,
                bundle_id.to_string(),
            ],
            DevicectlVerb::ListApps => vec![
                "device".into(),
                "info".into(),
                "apps".into(),
                "--device".into(),
                d,
            ],
            DevicectlVerb::Screenshot {
                destination,
                json_output,
            } => vec![
                "device".into(),
                "capture".into(),
                "screenshot".into(),
                "--device".into(),
                d,
                "--destination".into(),
                destination.to_string(),
                "--json-output".into(),
                json_output.to_string(),
            ],
            // The one form with no `--device`: it is the question of which
            // devices there are.
            DevicectlVerb::ListDevices { json_output } => vec![
                "list".into(),
                "devices".into(),
                "--json-output".into(),
                json_output.to_string(),
            ],
            // No `--duration`: it records until it is interrupted, and
            // `stop_recording` is what interrupts it.
            DevicectlVerb::ScreenRecord { destination } => vec![
                "device".into(),
                "capture".into(),
                "screen-record".into(),
                "--device".into(),
                d,
                "--destination".into(),
                destination.to_string(),
            ],
            // `--latitude -33.8` is refused — devicectl takes the value for
            // another option — so every coordinate is attached with `=`.
            DevicectlVerb::LocationCoordinate {
                latitude,
                longitude,
                json_output,
            } => vec![
                "device".into(),
                "simulate".into(),
                "location".into(),
                "coordinate".into(),
                "--device".into(),
                d,
                format!("--latitude={latitude}"),
                format!("--longitude={longitude}"),
                "--json-output".into(),
                json_output.to_string(),
            ],
            // The file form, not `--waypoints`: that option is a variadic
            // array that swallows every argument after it, `--device`
            // included, and no spelling of a negative latitude got through
            // it. The file takes both.
            DevicectlVerb::LocationRoute {
                route_file,
                json_output,
            } => vec![
                "device".into(),
                "simulate".into(),
                "location".into(),
                "route".into(),
                "--device".into(),
                d,
                "--route-file".into(),
                route_file.to_string(),
                "--json-output".into(),
                json_output.to_string(),
            ],
            DevicectlVerb::LocationClear { json_output } => vec![
                "device".into(),
                "simulate".into(),
                "location".into(),
                "clear".into(),
                "--device".into(),
                d,
                "--json-output".into(),
                json_output.to_string(),
            ],
            DevicectlVerb::PasteboardCopy { json_output } => {
                self.pasteboard_argv("copy", d, json_output)
            }
            DevicectlVerb::PasteboardPaste { json_output } => {
                self.pasteboard_argv("paste", d, json_output)
            }
        }
    }

    /// `copy` and `paste` differ in one word. With no `--device-pasteboard`
    /// devicectl means the general one.
    fn pasteboard_argv(&self, verb: &str, device: String, json_output: &str) -> Vec<String> {
        let mut v = vec![
            "device".into(),
            "pasteboard".into(),
            verb.into(),
            "--device".into(),
            device,
        ];
        if let Some(name) = &self.pasteboard {
            v.push("--device-pasteboard".into());
            v.push(name.clone());
        }
        v.push("--json-output".into());
        v.push(json_output.to_string());
        v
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
