#!/usr/bin/env python3
"""Teardown puts back what you changed; it does not impose a state.

A device e2e that shuts down a simulator it did not boot is taking away
something it was lent. Run alone that looks like tidiness — the device
ends idle, the next person starts clean. Run in a suite it is the
mechanism by which one script fails four others: `v2.3-c8` resolved the
shared dev sim from an alias, drove it, and shut it down in teardown,
and every later script needing that sim failed with "Unable to lookup in
current state: Shutdown". Four of the eight failures in the first tier
run passed when run alone.

Seven scripts do this, at nine places, and none of them record whether
the device was already booted when they arrived. That is not one script
written badly; it is a suite with no agreement about who owns the
device.

So: a script may shut a device down if it booted it. The check is that
the script knows which case it is in — some record of the state on
entry — not any particular way of doing it. `smix sim boot` on an
already-booted device is a no-op, so "boot it and shut it down" is not
a way to acquire the right.
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DEV = os.path.join(ROOT, "scripts", "dev")

# Shutting a device down, in the forms this repo writes it. `shutdown
# all` is a different sin and a different gate refuses it.
SHUTS_DOWN = re.compile(r"(?:sim shutdown|simctl shutdown)\s+(?!all\b)\S")

# Some record of what the device was doing when the script arrived, and
# the record has to be WRITTEN, not merely declared.
#
# The first version of this matched the name anywhere, and passed three
# scripts where the variable was initialised to `no` and never assigned
# again — the guard read "we did not boot it" every time and shut the
# device down exactly as before. A scan satisfied by a spelling, and a
# guard that was a comment with an `if` around it. Requiring an
# assignment to a truthy value is what makes the check about behaviour.
KNOWS_PRIOR_STATE = re.compile(
    r"(?:was_booted|WAS_BOOTED\w*|already[_ ]booted|booted_on_entry|"
    r"BOOTED_BEFORE|we_booted|WE_BOOTED\w*|booted_by_us)\s*=\s*(?:yes|true|1)\b",
)

# The scripts that shut a device down, named rather than discovered.
#
# Discovery alone answered "every script I found has a guard", which is
# also what it says when a script stops being found. A script that drops
# out of the set — renamed, or its shutdown moved behind a helper this
# regex does not read — would leave the count quietly one lower and the
# verdict still clean. The set found must equal this one, both ways.
SHUTS_DOWN_SCRIPTS = {
    "android-state-description-e2e.sh",
    "mcp-and-cli-see-the-same-screen-e2e.sh",
    "mcp-clear-app-data-ios-e2e.sh",
    "mcp-idle-release-android-e2e.sh",
    "mcp-session-android-e2e.sh",
    "v2.14-c1-fill-replaces-e2e.sh",
    "v27.0-c4-sim-create-delete-e2e.sh",
    "v27.0-c8a-a-failed-foreground-closes-the-session-e2e.sh",
    "v27.0-c4-the-watcher-leaves-with-the-device-e2e.sh",
    "v27.0-c10-one-spelling-on-a-device-e2e.sh",
    "runner-family-android-e2e.sh",
    "runner-uninstall-ios-e2e.sh",
    "capsule-record-is-the-machine-s-e2e.sh",
    "v27.0-c1-a-an-unreadable-holder-stops-the-teardown-e2e.sh",
    "v27.0-c1-b-a-held-device-is-not-locked-e2e.sh",
    "v27.0-c2-a-android-down-says-what-it-closed-e2e.sh",
    "v27.0-c2-b-a-probe-tree-that-could-not-be-read-says-so-e2e.sh",
    "v27.0-c2-c-a-wait-for-nothing-is-said-e2e.sh",
    "v10.2-c1-devicectl-capture-e2e.sh",
    "v16.0-c11-pinch-e2e.sh",
    "v17.0-c2-a-view-beside-compose-e2e.sh",
    "v18.0-c2-where-the-time-went-e2e.sh",
    "v18.0-c3-a-keyboard-that-composes-e2e.sh",
    "v19.0-c2-time-spent-waiting-e2e.sh",
    "v10.2-c2-devicectl-pasteboard-e2e.sh",
    "v10.2-c3-devicectl-location-e2e.sh",
    "v11.0-c1-a-press-that-lands-e2e.sh",
    "v11.0-c3-one-control-two-names-e2e.sh",
    "v11.0-c7-a-control-that-moved-e2e.sh",
    "v11.0-c8-something-appeared-between-e2e.sh",
    "v11.0-c9b-back-in-gesture-navigation-e2e.sh",
    "v11.0-c9b-ios-gestures-and-alert-e2e.sh",
    "v11.0-c9c-two-runners-one-checkout-e2e.sh",
    "v11.0-c9e-an-empty-field-holds-nothing-e2e.sh",
    "v11.0-c9f-hardware-keys-e2e.sh",
    "v11.0-c9h-focus-after-enter-e2e.sh",
    "v11.0-c9h-keyboard-minimized-e2e.sh",
    "v11.0-c9i-keyboard-beside-the-probe-e2e.sh",
    "v11.0-c9m-a-field-that-submits-itself-e2e.sh",
    "v12.0-c1-a-keyboard-on-its-way-in-e2e.sh",
    "v12.0-c2-a-tap-under-a-sheet-e2e.sh",
    "v12.2-c1-a-view-that-is-gone-e2e.sh",
    "v12.2-c4-animations-are-put-back-e2e.sh",
    "v13.1-c1-a-look-while-the-app-is-busy-e2e.sh",
    "v13.1-c2-a-window-in-front-e2e.sh",
    "v13.2-c1-a-page-over-a-page-e2e.sh",
    "v14.1-c2-a-tap-mid-layout-e2e.sh",
    "v14.1-c6-a-tap-through-a-layer-e2e.sh",
    "v14.2-c2-a-row-off-screen-e2e.sh",
    "v14.2-c4-a-touch-goes-where-compose-sends-it-e2e.sh",
    "load-our-emulator-e2e.sh",
    "v15.1-c7-a-target-gone-before-the-touch-e2e.sh",
    "v15.1-c8-text-kept-from-accessibility-e2e.sh",
    "v15.1-c9-a-launch-crash-names-its-cause-e2e.sh",
    "v15.1-c14-the-app-log-is-the-apps-e2e.sh",
    "v15.1-c14-a-keyboard-in-pieces-e2e.sh",
    "v16.0-c2-a-keyboard-put-away-touches-nothing-e2e.sh",
    "v16.0-c9-text-past-ascii-e2e.sh",
    "v26.8-c1-a-long-press-is-held-e2e.sh",
    "v26.10-c1-hardware-keys-reach-controls-e2e.sh",
    "hardware-keys-follow-the-setting-e2e.sh",
    "a-label-with-a-newline-is-matched-e2e.sh",
    "v26.12-c1-a-notification-is-opened-e2e.sh",
    "v26.15-c3-a-a-tap-reads-the-tree-once-e2e.sh",
    "v26.16-c3-b-every-kind-of-control-takes-a-tap-e2e.sh",
    "v26.16-c3-c-a-control-past-the-edge-takes-a-tap-e2e.sh",
    "v26.16-c3-d-a-docking-button-is-held-and-waited-for-e2e.sh",
    "v26.16-c3-e-a-emulator-conditions-are-set-and-read-back-e2e.sh",
    "v26.16-c3-f-an-app-s-data-goes-with-it-e2e.sh",
    "v26.16-c3-g-a-selector-takes-a-state-e2e.sh",
    "v26.16-c3-h-a-chip-taller-than-its-scroller-takes-a-tap-e2e.sh",
    "v26.16-c3-i-a-flow-turns-a-sensor-activity-e2e.sh",
    "v26.16-c3-j-accessibility-and-locale-are-settings-e2e.sh",
    "v2.14-c2-android-clear-e2e.sh",
    "smoke-chain-e2e.sh",
    "v11.0-c5-runner-brings-the-app-back-e2e.sh",
    "v11.0-c2-a-failure-says-whose-screen-e2e.sh",
    "v10.2-c5-scroll-reaches-e2e.sh",
    "v10.2-c6-back-answers-the-outcome-e2e.sh",
    "v10.2-c7-probe-sees-the-screen-e2e.sh",
    "v6.2-c3-capability-parity-e2e.sh",
    "v6.2-c4-env-interpolation-e2e.sh",
    "v6.2-c5-tree-text-e2e.sh",
    "v10.2-c8-reverse-reaches-host-e2e.sh",
    "v10.2-c9-a-phone-is-arranged-e2e.sh",
    "v10.2-c10-what-is-above-the-app-e2e.sh",
    "v10.2-c11-a-verb-the-backend-carries-out-e2e.sh",
    "v10.2-c12-the-gaps-we-found-e2e.sh",
    "v10.2-c13c-a-subject-on-any-screen-e2e.sh",
    "v2.12-c3-federation-single-node-e2e.sh",
    "v2.12-c4-federation-two-node-e2e.sh",
    "v2.12-c5-federation-cli-e2e.sh",
    "v2.3-c6-lease-reconcile-e2e.sh",
    "v2.3-c7-admission-e2e.sh",
    "v2.3-c8-recording-reconcile-e2e.sh",
    "v2.13-c4-mcp-session-e2e.sh",
    "v2.3-c9-ledger-teardown-e2e.sh",
    "v3.1-c2-machine-lease-e2e.sh",
    "v11.0-c9k-an-emulator-quits-cleanly-e2e.sh",
    "v6.1-c1-who-booted-this-emulator-e2e.sh",
    "v6.1-c5-two-devices-one-is-not-yours-e2e.sh",
    "v6.2-c1-platform-from-device-e2e.sh",
    "v6.2-c6c-landscape-visible-e2e.sh",
    "v6.2-c6d-attach-on-device-e2e.sh",
    "v6.2-c7-two-platform-flow-e2e.sh",
    "v20.0-c2-a-foldable-e2e.sh",
    "v20.0-c3-a-system-popup-tap-e2e.sh",
    "v20.0-posterboard-store-repair-e2e.sh",
    "v20.0-c3-desktop-window-e2e.sh",
    "v21.0-c1-mouse-buttons-e2e.sh",
    "v22.0-c1-a-two-sims-one-runner-e2e.sh",
    "v22.0-c1-b-card-dialog-e2e.sh",
    "v22.0-c1-c-taps-over-a-live-picture-e2e.sh",
    "v22.0-c2-a-a-tap-and-its-effect-e2e.sh",
    "v22.0-c2-b-the-shown-month-e2e.sh",
    "v22.0-c2-c-the-apps-own-log-e2e.sh",
    "v23.0-c2-a-an-app-not-in-front-e2e.sh",
    "v23.0-c2-b-a-push-and-its-banner-e2e.sh",
    "v23.0-c3-a-whose-device-e2e.sh",
    "v23.0-c3-b-cleanup-by-owner-e2e.sh",
    "v23.0-c3-c-room-to-boot-e2e.sh",
    "v23.0-c3-d-left-behind-e2e.sh",
    "v23.6-c1-the-lock-screen-and-the-runner-port-e2e.sh",
    "v24.0-c1-a-a-point-on-an-arriving-screen-e2e.sh",
    "v24.0-c1-b-text-on-a-profile-screen-e2e.sh",
    "v24.0-c1-c-an-absent-runner-e2e.sh",
    "v25.0-c1-d-a-point-beside-a-video-e2e.sh",
    "v25.0-c1-e-a-touch-under-a-toast-e2e.sh",
    "v25.0-c1-f-an-apple-watch-e2e.sh",
    "v25.0-c1-g-an-apple-tv-e2e.sh",
    "v26.0-c1-a-an-idle-mcp-gives-the-device-back-e2e.sh",
    "v26.0-c1-b-a-system-dialog-in-front-e2e.sh",
    "v26.0-c1-c-a-password-typed-plainly-e2e.sh",
    "v26.0-c1-d-a-row-scrolled-under-the-bar-e2e.sh",
    "v26.0-c1-e-a-hint-on-the-decor-view-e2e.sh",
    "v26.0-c1-f-a-picture-playing-or-frozen-e2e.sh",
    "v26.0-c1-g-settings-put-back-e2e.sh",
    "v26.0-c1-h-a-row-on-a-sheet-ipad-e2e.sh",
    "v26.1-b-register-an-emulator-while-off-e2e.sh",
    "v26.1-device-lifecycle-fence-e2e.sh",
    "v27.0-c11-what-a-command-says-is-read-back-e2e.sh",
}

# Scripts that name a shutdown without performing one, and why.
#
# `v2.13-c6` writes `xcrun simctl shutdown all` on purpose: it is the
# thing the guard under test must refuse. Listed, so that "it does not
# shut anything down" is a claim somebody made rather than a gap.
NOT_A_SHUTDOWN = {
    "v2.13-c6-guard-e2e.sh": "the `shutdown all` in it is the guard's target, not a teardown",
}

BOOT_COMMAND = re.compile(r"sim boot|emulator -avd")
BOOT_MARK = re.compile(r"^\s*[A-Z_]*BOOTED[A-Z_]*=1\s*$")


def flag_set_after_boot(code):
    """The first boot mark set within five lines after a boot command and
    not just before another one (a script that boots two devices marks the
    second right after the first)."""
    lines = code.splitlines()
    for i, line in enumerate(lines):
        if not BOOT_MARK.match(line):
            continue
        if any(BOOT_COMMAND.search(ahead) for ahead in lines[i + 1 : i + 4]):
            continue
        for back in lines[max(0, i - 5) : i]:
            if BOOT_COMMAND.search(back):
                return f"{back.strip()}  →  {line.strip()}"
    return None


problems: list[str] = []
checked = 0
careful = 0
found: set[str] = set()

for name in sorted(os.listdir(DEV)) if os.path.isdir(DEV) else []:
    if not name.endswith("-e2e.sh"):
        continue
    path = os.path.join(DEV, name)
    try:
        body = open(path, encoding="utf-8").read()
    except OSError:
        continue
    code = "\n".join(l for l in body.splitlines() if not l.lstrip().startswith("#"))
    hits = [l for l in code.splitlines() if SHUTS_DOWN.search(l)]
    if not hits:
        continue
    checked += 1
    found.add(name)
    late = flag_set_after_boot(code)
    if late:
        problems.append(
            f"{name} marks a device as its own to shut down only after `sim boot` "
            f"succeeded. A boot that fails after starting the device (booted, "
            f"then its lock screen stayed) leaves it running for the rest of the "
            f"machine: set the mark before the boot.\n      {late}"
        )
        continue
    if KNOWS_PRIOR_STATE.search(code):
        careful += 1
        continue
    problems.append(
        f"{name} shuts a device down without recording whether it was already "
        f"booted on arrival. Alone that reads as tidiness; in a suite it is how "
        f"one script fails the ones after it.\n      {hits[0].strip()}"
    )

for missing in sorted(SHUTS_DOWN_SCRIPTS - found):
    if os.path.isfile(os.path.join(DEV, missing)):
        problems.append(
            f"{missing} is listed as shutting a device down and no longer reads "
            f"as one. Either its teardown moved somewhere this scan cannot see "
            f"it — in which case the guard is no longer checked — or it stopped "
            f"shutting devices down, in which case take it off the list."
        )
    else:
        problems.append(
            f"{missing} is on the list and does not exist. A list naming a file "
            f"that is gone stops being a list of anything."
        )

for extra in sorted(found - SHUTS_DOWN_SCRIPTS):
    problems.append(
        f"{extra} shuts a device down and is not on the list. Add it, or say in "
        f"NOT_A_SHUTDOWN why what it writes is not a teardown."
    )

# An exemption is checked against the script it names: one that is gone
# excuses nothing, and one that does shut a device down hides a teardown.
for name in sorted(NOT_A_SHUTDOWN):
    if not os.path.isfile(os.path.join(DEV, name)):
        problems.append(f"{name} names a script that is not there; drop it from NOT_A_SHUTDOWN.")
    elif name in found:
        problems.append(f"{name} no longer needs the exemption: it shuts a device down and "
                        f"is judged as a teardown. Drop it from NOT_A_SHUTDOWN.")

# A scan that reads no scripts agrees with any suite at all.
if checked == 0:
    problems.append(
        "no e2e script was found shutting a device down — the shape changed and "
        "this scan is now reading air"
    )

if problems:
    print("teardown-restores-scan: FAIL")
    for p in problems:
        print(f"  - {p}")
    sys.exit(1)

print(
    f"teardown-restores-scan: clean — {careful} script(s) shut a device down and "
    f"know whether they booted it; {len(NOT_A_SHUTDOWN)} name one without "
    f"performing it"
)
