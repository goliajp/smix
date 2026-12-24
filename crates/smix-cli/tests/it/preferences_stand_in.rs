//! A stand-in simulator that keeps an app's preferences where a simulator
//! keeps them: in the plist of the app's container, and in cfprefsd, which
//! an app that starts asks first.
//!
//! What the iOS 27.0 one answers was recorded on 2026-12-24 over 39 clears
//! of a fixture app that writes one preference at each start:
//!
//! - `defaults read|delete <bundle>` never found the app's domain, before a
//!   clear or after it, though the app's plist was in its container;
//! - `defaults read <container>/Library/Preferences/<bundle>` found it, and
//!   once the plist was gone it answered as for a domain that never was;
//! - 20 of 20 starts after a clear read the old value, and none of 19 did
//!   where that path was read before the clear and after it. So a check that
//!   reads by path takes away what it looks for: ask
//!   [`Simulator::next_start_reads`] instead.
//!
//! Recorded the same day on iOS 26.5 over 42 rounds, and assumed here to hold
//! on 27.0 too:
//!
//! - a delete by path took the old values, before the plist was gone (7 of
//!   7) and after it (4 of 4), and of a single key took that key alone (4
//!   of 4); one read by path after a clear made them go (3 of 3);
//! - an app installed again read none of its old values (7 of 7).
//!
//! On 26.5 too `defaults` found no domain by the bundle's name. The runtime
//! called older here, which finds it by either, is one nobody recorded.
//! Assumed throughout: that cfprefsd started again holds nothing.

use super::a_device_change_is_read_back::{APP, Host};
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use std::process::Output;

/// `defaults` of the simulator, `$1` the verb, `$2` the domain, `$3` a key.
/// The plist and what cfprefsd holds are XML property lists, a preference to a
/// line.
const DEFAULTS: &str = r#"
refuse() {
  sed -e "s|@DOMAIN@|$2|g" -e "s|@KEY@|$3|g" "@WORDS@/$1" >&2
  exit 1
}
drop() { grep -v "^<key>$2</key>" "$1" >"$1.new"; mv "$1.new" "$1"; }
case "${2%.plist}" in
  @FINDS@) ;;
  @APP@) refuse "$1-domain" "$2" "$3" ;;
  *) exit 1 ;;
esac
kept='@PLIST@'
if [ "$2" = '@APP@' ] && [ -e '@HELD@' ]; then kept='@HELD@'; fi
# asked by its path, a plist that is gone takes what cfprefsd held with it
if [ ! -e "$kept" ]; then rm -f '@HELD@'; refuse "$1-domain" "$2" "$3"; fi
if [ -n "$3" ] && ! grep -q "^<key>$3</key>" "$kept"; then refuse "$1-key" "$2" "$3"; fi
case "$1 $3" in
  "read ") cat "$kept" ;;
  "read "*) sed -n "s|^<key>$3</key><string>\(.*\)</string>\$|\1|p" "$kept" ;;
  "delete ") rm -f '@HELD@' '@PLIST@' ;;
  "delete "*) for at in '@HELD@' '@PLIST@'; do if [ -e "$at" ]; then drop "$at" "$3"; fi; done ;;
esac
"#;

/// Whose `defaults` answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Runtime {
    /// iOS 27.0: an app's domain is found by its plist's path only.
    Ios27,
    /// A runtime whose `defaults` finds the domain by its name.
    Older,
}

impl Runtime {
    /// What `defaults` says of a domain, and of a key, it does not find.
    fn words(self) -> [(&'static str, &'static str); 2] {
        match self {
            Self::Ios27 => [
                ("domain", "Error: Domain '@DOMAIN@' not found.\n"),
                (
                    "key",
                    "Error: Could not find key '@KEY@' in domain '@DOMAIN@'.\n",
                ),
            ],
            Self::Older => [
                (
                    "domain",
                    "2026-11-30 17:39:10.589 defaults[22501:66221] \nDomain (@DOMAIN@) not found.\n",
                ),
                (
                    "key",
                    "2026-09-25 09:21:33.087 defaults[29110:71275193] \n\
                     The domain/default pair of (@DOMAIN@, @KEY@) does not exist\n",
                ),
            ],
        }
    }

    /// The `case` pattern of the domains this `defaults` finds the app by.
    fn finds(self) -> String {
        let path = format!("*/Library/Preferences/{APP}");
        match self {
            Self::Ios27 => path,
            Self::Older => format!("{APP} | {path}"),
        }
    }
}

/// A simulator that is on, with the app installed and not running.
pub(super) struct Simulator {
    pub(super) host: Host,
}

impl Simulator {
    /// The app has written the preferences `had`, and cfprefsd holds them;
    /// with none of them it never wrote one.
    pub(super) fn new(runtime: Runtime, had: &[(&str, &str)]) -> Self {
        let sim = Self {
            host: Host::new("sim-preferences"),
        };
        let host = &sim.host;
        std::fs::write(host.at("on"), "").expect("the temp dir is writable");
        let words = host.at("words");
        for dir in [
            &words,
            &format!("{}/Library/Preferences", host.at("container")),
        ] {
            std::fs::create_dir_all(dir).expect("the temp dir is writable");
        }
        for (of, said) in runtime.words() {
            for (verb, unchanged) in [
                ("read", ""),
                ("delete", "Defaults have not been changed.\n"),
            ] {
                std::fs::write(format!("{words}/{verb}-{of}"), format!("{said}{unchanged}"))
                    .expect("the temp dir is writable");
            }
        }
        if !had.is_empty() {
            let lines: String = had
                .iter()
                .map(|(k, v)| format!("<key>{k}</key><string>{v}</string>\n"))
                .collect();
            let lines = format!("<plist version=\"1.0\"><dict>\n{lines}</dict></plist>\n");
            for at in [sim.plist(), sim.held()] {
                std::fs::write(at, &lines).expect("the temp dir is writable");
            }
        }
        let script = DEFAULTS
            .replace("@FINDS@", &runtime.finds())
            .replace("@APP@", APP)
            .replace("@PLIST@", &sim.plist())
            .replace("@HELD@", &sim.held())
            .replace("@WORDS@", &words);
        std::fs::write(host.at("defaults.sh"), script).expect("the temp dir is writable");
        host.xcrun(&format!(
            "simctl\\ spawn*defaults\\ read*|simctl\\ spawn*defaults\\ delete*)\n\
             shift 4; exec sh '{script}' \"$@\";;\n\
             simctl\\ spawn*launchctl*cfprefsd*) rm -f '{held}'; exit 0;;\n\
             simctl\\ uninstall*) rm -rf '{container}' '{held}'; exit 0;;\n\
             simctl\\ get_app_container*)\n\
             if [ -d '{container}' ]; then echo '{container}'; exit 0; fi\n\
             echo 'No such file or directory' >&2; exit 2;;\n{simulator}",
            script = host.at("defaults.sh"),
            held = sim.held(),
            container = host.at("container"),
            simulator = simulator(host),
        ));
        sim
    }

    /// The domain that names the app's plist by its path.
    pub(super) fn path_domain(&self) -> String {
        format!("{}/Library/Preferences/{APP}", self.host.at("container"))
    }

    pub(super) fn plist(&self) -> String {
        format!("{}.plist", self.path_domain())
    }

    fn held(&self) -> String {
        self.host.at("cfprefsd-holds")
    }

    /// `defaults` in the simulator, asked directly.
    pub(super) fn defaults(&self, args: &[&str]) -> Output {
        std::process::Command::new(self.host.at("bin/xcrun"))
            .args(["simctl", "spawn", SIMULATOR, "defaults"])
            .args(args)
            .output()
            .expect("the stand-in runs")
    }

    /// The preference `key` as the app reads it when it next starts,
    /// installed again if it was taken off: what cfprefsd holds of the app,
    /// else what its plist says. Asks `defaults` nothing, so it changes
    /// nothing.
    pub(super) fn next_start_reads(&self, key: &str) -> Option<String> {
        let kept =
            [self.held(), self.plist()].iter().find_map(|at| {
                match std::fs::read_to_string(at) {
                    Ok(kept) => Some(kept),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => panic!("{at}: {e}"),
                }
            })?;
        kept.lines()
            .find_map(|l| {
                l.strip_prefix(&format!("<key>{key}</key><string>"))?
                    .strip_suffix("</string>")
            })
            .map(str::to_string)
    }
}
