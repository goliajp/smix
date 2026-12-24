---
description: Drive an iOS Simulator, an Android emulator or a registered Android phone — pick a device, bring the runner up, look at the screen, act on it. Use when asked to run, tap, type into, screenshot, or check anything in an app on a simulator, an emulator or an Android phone.
---

# Driving a simulator, an emulator or a registered Android phone with smix

## Before anything else

Nothing drives until a device is bound to this session.

1. `smix_devices` — what is here, and which are `usable`.
2. `smix_use` with the `udid` and the app's bundle id. This boots a simulator
   that is off, starts the runner, and points the other tools at the app.
   It takes the length of a build the first time.

Calling a sense or act tool before that gets refused by name, not by a
connection error — if you see that refusal, the fix is `smix_use`.

Devices are started, stopped and created through smix (`smix sim boot`,
`smix sim shutdown`, `smix sim erase`), never with a bare `simctl boot`,
`emulator -avd` or the like: the hook refuses those, and a device that came
up any other way is one smix will not drive. If a device is already running
and `smix_use` says it "was not started by smix and nobody has claimed it",
do not work around it — tell the person, who can stop it and boot it
through smix, or take it on with `smix lease claim --device <device> --reason "<why>"`.

To switch devices mid-session, call `smix_use` again: the device you were
driving is let go first and its runner stopped, and if it cannot be let go the
session stays on it. To stop, `smix_release`.

## Look before you act

The screen is not what you remember it being. Sense first:

- `smix_describe` — the screen as a summary, best for deciding what to do.
- `smix_tree` — the full accessibility tree, when a selector is not matching
  and you need to see what is actually there.
- `smix_find` — does this selector resolve, yes or no. Cheap; use it to
  check an assumption before acting on it.

Then act: `smix_tap`, `smix_fill`, `smix_swipe`, `smix_scroll`,
`smix_press_key`.

`smix_fill` replaces what the field holds. Coming back to a form and
filling a field again leaves the second value, not both concatenated —
which used to be the failure mode, and it is invisible in a password
field, so it read as a login rejecting a correct password.

## Selectors

Prefer an accessibility identifier — it survives copy changes and
translation. `{"id": "submit-button"}`. Failing that, `text` or `label`.

A tap reports what it landed in. If it says `TAP_MISSED`, the coordinate
was resolved from a screen that had moved by the time the touch arrived —
sense again and retry rather than tapping harder.

If it says `NOT_VISIBLE` and names the keyboard, call `smix_hide_keyboard` and
tap again.

## Screenshots

`smix_screenshot` when the tree is not telling you enough — a scrim, a
keyboard, or an overlay covering the target is visible in a picture and
invisible to a selector query. It is also what to reach for when a tap
reported success and nothing seems to have happened. It writes the PNG to
a file and returns the path — open the file to look — or pass `maxWidth: 400`
to get a small copy back as an image.

## Holding and dragging

`smix_long_press` for what opens on a long press (a context menu, a home
screen's edit mode). `smix_drag` for what has to be pressed, held and
carried: a home screen icon, a launcher widget onto **Remove**, a list row.
Either end may be a `point` when nothing there has a name.

## On an Android emulator

The tools above drive it too, once it is up. `smix_use` boots a simulator
and not an emulator, so start it through smix first:

```bash
smix sim register android --device emulator-5554 --kind emulator \
  --runner-port 22091            # says which store it wrote to
smix sim boot --device android            # no window; --window to show one
```

Then `smix_devices` lists it with `usable: true`, and `smix_use` with its
serial or alias and the app's package brings its runner up and puts the app
in front, starting the app again when the runner had to be started. An
emulator with `usable: false` was started some other way; its `why` says what
to do, and the choice is the person's. An iPhone or iPad is not driven by
these tools: use the CLI.

An Android phone is, once a person has registered it. That is for the phone's
owner to decide: ask them first, and never register one on your own.
`smix_clear_app_data` on one is refused until it is opted in, and that is for
the phone's owner to decide too: ask them first. Once they agree a person runs
`smix sim allow-destructive --device <device>`; never run it on your own.

A device that another session holds is refused, with its process. Wait for it,
ask whoever runs it, or use another device.

The first bring-up on a machine extracts the runner project that ships with
smix and builds its instrumentation APK, which takes a gradle build's worth of
time; after that it is already there. An Android SDK is required, the way the
iOS side requires Xcode.

From a terminal, the same thing:

```bash
smix runner up --device emulator-5554 --platform android --runner-port 22091
SMIX_RUNNER_PORT=22091 smix tree --device emulator-5554
SMIX_RUNNER_PORT=22091 smix tap "id:submit-button" --device emulator-5554
smix runner down --platform android --device emulator-5554
```

From smix 27 the serial says which runner it is and `--platform android` can
be left out. An older smix needs it: without it the runner comes up through
Xcode, on a device that has none.

Two things that look like device problems and are not:

- `smix capsule up` refuses an emulator, and says so. It is simulator
  machinery — the simulator-window guard (Simulator.app on Xcode <= 26; Device
  Hub on Xcode 27 never trips it), `simctl boot`, the `/live` capture — and
  none of it has an emulator counterpart. `smix runner up` above is the
  whole bring-up.
- A screen that never goes idle, a video player above all, does not stop
  the tree from being readable. smix waits a bounded moment for the
  accessibility stream to settle and then reads regardless, which is why
  it works where `adb shell uiautomator dump` refuses with "could not get
  idle state".
- **Do not run `uiautomator dump` while the runner is up.** One process
  owns UiAutomation, so the dump throws `already registered!` — and it
  leaves `/sdcard/ui.xml` holding the *previous* dump, so a caller that
  reads the file gets a screen from minutes ago and taps coordinates
  that moved. Somebody landed in system Settings twice before working
  that out. Use `smix tree`; if you must dump, stop the runner first
  (`smix runner down --platform android --device <serial>`).

## The same thing from a terminal

Every tool here has a command form, and they are interchangeable —
`smix find`, `smix tap`, `smix fill`, `smix tree`. Nothing in this plugin
can do something the CLI cannot; use whichever suits the moment.

If the user has no device registered yet, `smix doctor` prints the next
command to run at every point: `smix sim register <alias> --device <UDID>`
registers one (a phone only once its owner has agreed: ask them first), and
`smix sim install --device <alias> ./App.app` puts the app on it once it is
booted.

## Before you take a device somebody else may be using

A machine can have several simulators up, and the ones that are not
yours look exactly like the ones that are. `smix status` says which
devices and runners exist here, on which ports, and whether the ledgers
know about them; `smix status --device <device> --json` answers in `owner`
whether smix booted that one (`"smix"`), somebody claimed it (`"claim"`),
another session's scope covers it (`"scope"`) or nobody here answers for
it (`null`).

Ask before you start a runner on a device you did not boot. A runner
started on somebody's simulator takes over the app they had open — this
is not hypothetical, it is why those two commands exist.
