//! What `runner up` was told about signing: a team and a bundle id prefix.
//! Both apply to a physical iPhone only, the one device whose runner is
//! signed; for any other, one that was typed is refused, not dropped.

use smix_simctl::registry::{DeviceKind, RegisteredSim, runner_is_not_signed};

/// The bundle id prefix a runner build was given, and who gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BundlePrefix {
    pub(crate) value: String,
    /// The alias whose registered value it is; `None` for the flag.
    pub(super) registered_for: Option<String>,
}

impl BundlePrefix {
    /// Who gave it.
    pub(super) fn from(&self) -> String {
        match &self.registered_for {
            Some(device) => format!("registered for {device}"),
            None => "--runner-bundle-prefix".to_string(),
        }
    }

    /// How a refusal names it: the flag and its value, or the value and
    /// the alias it is registered for.
    pub(super) fn named(&self) -> String {
        match &self.registered_for {
            Some(_) => format!("{} ({})", self.value, self.from()),
            None => format!("{} {}", self.from(), self.value),
        }
    }

    /// The line `runner up` prints before bring-up, which builds a runner
    /// only when none is serving the device.
    pub(super) fn says(&self) -> String {
        format!(
            "a runner built by this command is signed as {p}.SmixRunner and \
             {p}.SmixRunnerUITests ({from})",
            p = self.value,
            from = self.from()
        )
    }
}

/// The signing flags as typed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Typed<'a> {
    pub(crate) team: Option<&'a str>,
    pub(crate) prefix: Option<&'a str>,
}

impl Typed<'_> {
    /// Each flag that was typed, with its value.
    fn given(self) -> Vec<(&'static str, String)> {
        [
            ("--team", self.team),
            ("--runner-bundle-prefix", self.prefix),
        ]
        .into_iter()
        .filter_map(|(flag, value)| value.map(|value| (flag, value.to_string())))
        .collect()
    }
}

/// Why `runner up` stops over a signing value.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// A flag typed for a device whose runner is not signed: the command
    /// line is at fault, and nothing has run.
    Typed(String),
    /// A prefix the device is registered with and may not carry.
    Registered(String),
}

/// The prefix the runner for `device` is built under: the flag, else the
/// one `registered` for the device, else none, which keeps the project's
/// ids. Only a registered physical iPhone's runner is signed; for anything
/// else a team or a prefix that was typed, or a registered prefix, is
/// refused, not dropped.
pub(crate) fn bundle_prefix_for(
    device: &str,
    typed: Typed<'_>,
    row: Option<&RegisteredSim>,
    registered: Option<&str>,
    android: bool,
) -> Result<Option<BundlePrefix>, Refused> {
    let kind = match (android, row) {
        (true, _) => DeviceKind::Emulator,
        (false, Some(row)) => row.kind,
        (false, None) => DeviceKind::Simulator,
    };
    let Some(why) = runner_is_not_signed(kind) else {
        return Ok(match (typed.prefix, registered) {
            (Some(said), _) => Some(BundlePrefix {
                value: said.to_string(),
                registered_for: None,
            }),
            (None, Some(recorded)) => Some(BundlePrefix {
                value: recorded.to_string(),
                registered_for: Some(device.to_string()),
            }),
            (None, None) => None,
        });
    };
    let given = typed.given();
    if given.is_empty() {
        return match registered {
            Some(recorded) => Err(Refused::Registered(format!(
                "--runner-bundle-prefix applies to a physical iPhone only: {why} {device} is \
                 registered with runnerBundlePrefix {recorded}, which only a physical iPhone \
                 may carry: register it again without --runner-bundle-prefix."
            ))),
            None => Ok(None),
        };
    }
    let with_values: Vec<String> = given.iter().map(|(f, v)| format!("{f} {v}")).collect();
    let flags: Vec<&str> = given.iter().map(|(flag, _)| *flag).collect();
    let head = format!(
        "{} {} to a physical iPhone only: {why}",
        with_values.join(" and "),
        if given.len() == 1 { "applies" } else { "apply" },
    );
    let drop = format!("drop {}", flags.join(" and "));
    Err(Refused::Typed(match (row, android) {
        (Some(_), _) => {
            format!("{head} {device} is not registered as a physical iPhone: {drop}.")
        }
        (None, true) => format!("{head} {device} is an Android device: {drop}."),
        (None, false) => format!(
            "{head} {device} is not a registered device, and smix takes an unregistered \
             one for a simulator: {drop}, or register the iPhone with `smix sim register \
             <ALIAS> --device {device} --kind physical-ios`."
        ),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: DeviceKind) -> RegisteredSim {
        RegisteredSim {
            device_name: "fixture".into(),
            kind,
            destructive_opt_in: Default::default(),
            udid: "00000000-0000000000000C11".into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: None,
            locale: None,
            runner_port: None,
        }
    }

    const NOTHING: Typed<'static> = Typed {
        team: None,
        prefix: None,
    };

    fn prefix(value: &str) -> Typed<'_> {
        Typed {
            team: None,
            prefix: Some(value),
        }
    }

    fn typed(refused: Result<Option<BundlePrefix>, Refused>) -> String {
        match refused {
            Err(Refused::Typed(why)) => why,
            other => panic!("not refused as typed: {other:?}"),
        }
    }

    #[test]
    fn the_flag_wins_over_the_registered_prefix_and_none_keeps_the_project_s() {
        let phone = row(DeviceKind::PhysicalIos);
        let kept = Some("com.example.recorded");
        let said = bundle_prefix_for(
            "phone",
            prefix("com.example.said"),
            Some(&phone),
            kept,
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(said.value, "com.example.said");
        assert!(
            said.says().ends_with("(--runner-bundle-prefix)"),
            "{}",
            said.says()
        );

        let recorded = bundle_prefix_for("phone", NOTHING, Some(&phone), kept, false)
            .unwrap()
            .unwrap();
        assert_eq!(recorded.value, "com.example.recorded");
        assert_eq!(
            recorded.says(),
            "a runner built by this command is signed as com.example.recorded.SmixRunner \
             and com.example.recorded.SmixRunnerUITests (registered for phone)"
        );

        assert_eq!(
            bundle_prefix_for("phone", NOTHING, Some(&phone), None, false),
            Ok(None)
        );
        // a team is the phone's to take: it is no reason to stop here
        let team = Typed {
            team: Some("ZZTEAM0001"),
            prefix: None,
        };
        assert_eq!(
            bundle_prefix_for("phone", team, Some(&phone), None, false),
            Ok(None)
        );
    }

    #[test]
    fn a_signing_flag_for_anything_but_a_physical_iphone_is_refused_by_name() {
        let mut refused = 0;
        for kind in DeviceKind::ALL {
            if kind == DeviceKind::PhysicalIos {
                continue;
            }
            let android = matches!(kind, DeviceKind::Emulator | DeviceKind::PhysicalAndroid);
            let plain = row(kind);
            let why = typed(bundle_prefix_for(
                "dev",
                prefix("com.example.said"),
                Some(&plain),
                None,
                android,
            ));
            assert!(
                why.starts_with(
                    "--runner-bundle-prefix com.example.said applies to a physical iPhone only"
                ),
                "{why}"
            );
            assert!(
                why.ends_with(
                    "dev is not registered as a physical iPhone: drop --runner-bundle-prefix."
                ),
                "{why}"
            );

            let team = Typed {
                team: Some("ZZTEAM0001"),
                prefix: None,
            };
            let why = typed(bundle_prefix_for("dev", team, Some(&plain), None, android));
            assert!(
                why.starts_with("--team ZZTEAM0001 applies to a physical iPhone only"),
                "{why}"
            );
            assert!(why.ends_with("drop --team."), "{why}");

            let both = Typed {
                team: Some("ZZTEAM0001"),
                prefix: Some("com.example.said"),
            };
            let why = typed(bundle_prefix_for("dev", both, Some(&plain), None, android));
            assert!(
                why.starts_with(
                    "--team ZZTEAM0001 and --runner-bundle-prefix com.example.said apply to \
                     a physical iPhone only"
                ),
                "{why}"
            );
            assert!(
                why.ends_with("drop --team and --runner-bundle-prefix."),
                "{why}"
            );

            let kept = Some("com.example.recorded");
            let why = bundle_prefix_for("dev", NOTHING, Some(&plain), kept, android)
                .expect_err("a registered one is refused too");
            assert!(
                matches!(&why, Refused::Registered(why)
                    if why.contains("runnerBundlePrefix com.example.recorded")),
                "{why:?}"
            );

            assert_eq!(
                bundle_prefix_for("dev", NOTHING, Some(&plain), None, android),
                Ok(None)
            );
            refused += 1;
        }
        assert_eq!(refused, 3);
    }

    #[test]
    fn a_device_the_registry_does_not_hold_is_named_for_what_it_is_taken_for() {
        let why = typed(bundle_prefix_for(
            "SOME-ID",
            prefix("com.example.said"),
            None,
            None,
            false,
        ));
        assert!(
            why.contains("simulator's runner is built unsigned"),
            "{why}"
        );
        assert!(why.contains("--kind physical-ios"), "{why}");
        assert_eq!(
            bundle_prefix_for("SOME-ID", NOTHING, None, None, false),
            Ok(None)
        );

        let why = typed(bundle_prefix_for(
            "emulator-5996",
            prefix("com.example.said"),
            None,
            None,
            true,
        ));
        assert!(why.contains("the Android runner is an APK"), "{why}");
        assert!(
            why.ends_with("emulator-5996 is an Android device: drop --runner-bundle-prefix."),
            "{why}"
        );
    }
}
