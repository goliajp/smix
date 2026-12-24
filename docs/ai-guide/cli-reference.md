# Command reference

<!-- written by `scripts/dev/the-reference-is-what-the-code-says.sh --write`; an edit by hand is undone -->

> Every command of `smix` and every argument it takes, as `--help` has
> them. What the commands print, how they fail and worked examples are
> in [05 — CLI](05-cli.md); which device each works on is in the
> [capability matrix](capability-matrix.md).

There are 101 commands. A command that takes `--json` prints one object
with it; the others say why they do not on a line that starts `No --json:`.

## On every command

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--owner <OWNER>` | — | `SMIX_OWNER` | The task this command works for: what it boots or brings up is recorded as that task's, for `smix status` and cleanup |
| `--host <HOST>` | — | `SMIX_HOST` | Run the command on this machine, over ssh (`mini2`, `user@host`): files it reads are sent there first, files it writes come back |

## This machine

### `smix status`

Every device running on this machine and every one smix keeps a ledger for: owner, booted by smix or not, holder, runner, memory.

A row whose device is off, whose holder has exited and whose ledger's `heartbeatAt` is more than 5 days old is counted, not listed; `--all` lists it.

```text
smix status [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` | — | — | One device, by UDID, serial or registry alias: who answers for it (`owner`), who holds it, its runner and the runner's sessions |
| `--all` | — | — | Also the rows the default view only counts |
| `--json` | — | — | One object: `devices`, `runners`, `hidden` and `ok` |

### `smix cleanup`

Close what one owner (`--owner` / `SMIX_OWNER`) brought up — its runners, recordings, forwards and the devices it booted — by the graceful path; leave everything else and say why

```text
smix cleanup [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--dry-run` | — | — | List what would be closed, and close nothing |
| `--orphans` | — | — | Instead: close the devices smix booted that nobody holds and no command has touched for `SMIX_IDLE_DEVICE_SECS` (30 min) |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix doctor`

Say whether this machine can drive anything yet, and if not, what to run next. `--json` for the same verdict in machine form

```text
smix doctor [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--json` | — | — | Emit the verdict as JSON instead of prose |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The runner to ask, by its port |

### `smix down`

Tear down every smix-owned residual process and recycle registered sims (per-UDID; never touches a sim the registry does not hold)

```text
smix down [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The runner this sweep stops first, by its port |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

## Devices and who holds them

### `smix sim accessibility`

Read, or change and read back, the accessibility settings apps on a simulator or emulator see: screen reader, switch control, reduce motion, reduce transparency, bold text, increase contrast, text size

```text
smix sim accessibility [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID, emulator serial or registry alias |
| `--screen-reader <SCREEN_READER>` | — | — | The screen reader: VoiceOver as apps read it on a simulator (the simulator itself does not run VoiceOver), TalkBack on an emulator |
| `--switch-control <SWITCH_CONTROL>` | — | — | Switch Control as apps read it on a simulator; Switch Access on an emulator |
| `--reduce-motion <REDUCE_MOTION>` | — | — | Reduce Motion on a simulator; "Remove animations" (the three animator scales at 0) on an emulator |
| `--reduce-transparency <REDUCE_TRANSPARENCY>` | — | — | Reduce Transparency. Simulators only: Android has no such setting |
| `--bold-text <BOLD_TEXT>` | — | — | Bold Text |
| `--increase-contrast <INCREASE_CONTRAST>` | — | — | Increase Contrast on a simulator; high-contrast text on an emulator |
| `--text-size <TEXT_SIZE>` | — | — | Text size: on a simulator a size `simctl ui content_size` names (`large` is the default, up to `accessibility-extra-extra-extra-large`); on an emulator a font scale from 0.85 to 2.0 (1.0 is the default) |
| `--json` | — | — | The settings as JSON |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim allow-destructive`

Allow destructive actions on a physical device, once.

Simulators are never gated — they can be erased and rebuilt in a minute. A phone cannot, so wiping app data, resetting a keychain or uninstalling on one is refused until this is run. Recorded in the registry rather than confirmed per command: a confirmation that has to be typed every time ends up pasted into a script. `smix sim revoke-destructive` takes it back.

```text
smix sim allow-destructive [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device this consent is recorded for, by UDID or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix sim boot`

Boot a simulator or Android emulator

```text
smix sim boot [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to boot, by UDID or registry alias |
| `--cold` | — | — | Boot an Android emulator from scratch instead of its Quick Boot snapshot, which keeps whatever state the device stopped in |
| `--window` | — | — | Show the Android emulator's window (it has none otherwise); refused for a simulator |
| `--wait-ms <WAIT_MS>` | `0` | — | Wait up to this many milliseconds for room when the machine has none |
| `--unlock-pin <UNLOCK_PIN>` | — | — | An Android emulator's lock-screen PIN (or a password of printable ASCII characters), entered with no window once it is up so that apps can start. `SMIX_UNLOCK_PIN` is the default, and keeps it out of this command's own line. Never written down |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim budget`

How much room this machine has for devices; `--need` checks it against the devices about to be booted

```text
smix sim budget [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--need <NEED>` | — | — | A device about to be booted, by kind (repeatable): phone, tablet, tv, vision, watch, android-phone, android-tablet. Exits 1, saying what is short, when there is not room for all of them |
| `--device <DEVICE>` | — | — | Wait for room for this device, by UDID, serial or alias, as `sim boot` does before it boots; none is needed when it is already up. Exits 0 once there is room, 1 when `--wait-ms` runs out first |
| `--wait-ms <WAIT_MS>` | `0` | — | How long `--device` waits for room, in milliseconds |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix sim clear-data`

Empty an app's data and leave it installed: its files, its preferences and, on Android, its permission grants.

A simulator app that is running is stopped first. Refused on a physical device until `smix sim allow-destructive`, and on an iPhone altogether: uninstall it and install it again.

```text
smix sim clear-data [OPTIONS] --device <DEVICE> --app <APP>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID, serial or registry alias |
| `--app <APP>` (required) | — | — | The app whose data goes, by bundle id or package name |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Not every use is read back; one that is not says verified: false: an app's data is not readable from outside on Android without run-as on a debuggable build; the iOS sandbox is read back.

Works on: simulator, emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix sim crashes`

Print the crashes the device has recorded.

Exits 0 whether or not it finds any: a read that found nothing is not a failure, and exiting non-zero would kill a healthy run under `set -e`.

An Android device's crash buffer, or the reports macOS wrote for a simulator's processes — the system's as well as the app's, so a system process crashing in a loop shows. A phone's stay on the phone.

```text
smix sim crashes [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by serial, UDID or registry alias |
| `--app <APP>` | — | — | Only reports naming this process |
| `--json` | — | — | Print JSON instead of prose |

Works on: simulator, emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix sim create`

Make a new iOS simulator (`--ios`) or Android AVD from an installed system image (`--android`)

```text
smix sim create [OPTIONS] --profile <PROFILE> --name <NAME> <--ios|--android>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--ios` | — | — | Make an iOS simulator |
| `--android` | — | — | Make an Android emulator (AVD) |
| `--image <IMAGE>` | — | — | Android: the system image, as sdkmanager names it, e.g. `system-images;android-37.0;default;arm64-v8a`. It must be installed |
| `--profile <PROFILE>` (required) | — | — | iOS: the device type, e.g. `iPhone 16`. Android: the hardware profile, as `avdmanager list device -c` names it, e.g. `pixel_8` |
| `--runtime <RUNTIME>` | — | — | iOS: the runtime identifier; the newest available iOS runtime when left out |
| `--name <NAME>` (required) | — | — | The new device's name |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix sim delete`

Delete a simulator or AVD that `smix sim create` made; refused while it is running or held

```text
smix sim delete [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | The simulator's UDID, the AVD's name, or a registry alias for either |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim erase`

Erase a simulator's data

```text
smix sim erase [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to wipe, by UDID or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: an erased simulator has nothing to compare against except its creation state, which simctl does not report.

Works on: simulator
Any other kind is refused, with why and what to do instead.

### `smix sim exec`

Passthrough for simctl subcommands smix has not wrapped yet: `smix sim exec --device <DEVICE> <VERB> [ARGS...]` runs `xcrun simctl <VERB> <UDID> [ARGS...]` with simctl's original argument shape. If any arg is the literal `{udid}`, the resolved UDID substitutes there instead of being injected after the verb.

No --json: what simctl prints is handed through as it is.

```text
smix sim exec [OPTIONS] --device <DEVICE> <VERB> [ARGS]...
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID or registry alias |
| `<VERB>` (required) | — | — | The simctl verb to run |
| `<ARGS>` | — | — | Everything after the verb, passed through untouched |

Nothing is read back, so the result says verified: false: a passthrough cannot know what the verb changed.

Works on: simulator
Any other kind is refused, with why and what to do instead.

### `smix sim frontmost`

Print which app is in front.

A read, not a command: it reports the app the device has resumed and changes nothing. Nothing resumed — a lock screen, a device still booting — prints that and exits 0.

Android only: neither simctl nor devicectl reports this, and the runner answers it for an Apple device (`smix tree` names the app it read).

```text
smix sim frontmost [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by serial or registry alias |
| `--json` | — | — | Print JSON instead of a line of prose |

Works on: emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix sim install`

Put an app on a device: an `.app` on a simulator, an iPhone or an iPad, an `.apk` on an Android emulator or phone.

A simulator goes through `simctl`, an emulator or an Android phone through `adb`, an iPhone or iPad through `devicectl`, which takes only an app signed for that device.

adb's own failures are passed through as it reports them: an `.apk` signed by a different key does not replace the installed one, and you get adb's words for why rather than smix's guess.

```text
smix sim install [OPTIONS] --device <DEVICE> <APP_PATH>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID or registry alias |
| `<APP_PATH>` (required) | — | — | Path to the `.app` bundle or `.apk` to install |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator, physical-ios, physical-android

### `smix sim keyboard`

Press keys on a simulator's hardware keyboard, or switch Full Keyboard Access

```text
smix sim keyboard [OPTIONS] --device <DEVICE> [KEYS]...
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which simulator, by UDID or registry alias |
| `<KEYS>` | — | — | Keys to press, one after another: `tab shift+tab down space return escape`, letters, digits, f1–f12, and ctrl/shift/alt/cmd with `+`. It sends keys; it does not connect a hardware keyboard (`smix sim settings --device <udid> hardware-keyboard=on` does). Left out, print whether Full Keyboard Access is on |
| `--full-access <FULL_ACCESS>` | — | — | Switch Full Keyboard Access, which is what lets Tab, the arrows and Space reach controls that are not text fields. On needs a reboot to take effect; off does not |
| `--reboot` | — | — | Shut the simulator down and boot it back up after writing `--full-access` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Not every use is read back; one that is not says verified: false: a key press leaves nothing the host can read: what it moved or typed is the app's state; --full-access is read back.

Works on: simulator
Any other kind is refused, with why and what to do instead.

### `smix sim keychain-reset`

Empty a simulator's keychain: every password, key and certificate saved in it

```text
smix sim keychain-reset [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: a keychain is not readable from outside the app that wrote it.

Works on: simulator
Any other kind is refused, with why and what to do instead.

### `smix sim launch`

Launch an app by bundle id; prints the pid. Accepts repeatable `--child-env KEY=VAL` flags to inject `SIMCTL_CHILD_KEY=VAL` envp onto the simctl process — the launched app reads it back via `ProcessInfo().environment["KEY"]`. Used to prelaunch an app before any `openLink` so iOS treats the URL as in-app routing (sidesteps the SpringBoard "Open in '`<App>`'?" dialog)

```text
smix sim launch [OPTIONS] --device <DEVICE> --app <APP> [-- <LAUNCH_ARGS>...]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID or registry alias |
| `--app <APP>` (required) | — | — | The app to launch |
| `--front <APP>` | — | — | The app expected in front after the launch, when the launched one hands over to another. The read is then about this app alone: in front is verified whether or not the launched app still runs, and it does not say the launched app brought it there |
| `--child-env <CHILD_ENV>` | — | — | `--child-env KEY=VAL` (repeatable). KEY is the bare name the app reads; the `SIMCTL_CHILD_` prefix is added automatically. Already-prefixed keys pass through unchanged |
| `<LAUNCH_ARGS>` | — | — | Launch arguments, after a `--` separator, as `launchApp.arguments` in a flow. On iOS they are the process's own arguments. On Android each two are a string extra of the intent that starts the activity, a name and its value; an odd number is refused before the launch |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator, physical-ios, physical-android

### `smix sim list`

List the simulators simctl knows and the Android devices adb lists

```text
smix sim list [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--json` | — | — | Output as JSON instead of human-readable table |
| `--registered` | — | — | List the devices smix has recorded, with their aliases, instead of the ones the platform reports.<br>These are two different questions and nothing answered the second one. `smix sim list` asks simctl and adb, so it returns the same thing from every checkout whether or not device records are shared — which made it useless as evidence that they are. |

### `smix sim locale`

Set the locale of a simulator or an emulator. An emulator's apps see it as soon as it is set. On a simulator (`AppleLanguages` and `AppleLocale` of its global domain) an app reads it when it starts, so a running one keeps the old locale until relaunched; `--reboot`, for simulators alone, shuts the simulator down and boots it again. One that is shut down has its preferences file written instead, and starts with the new locale.

Note: a locale registered with the device (`smix sim register --locale`) is applied at the next boot (`smix runner up` / `smix sim boot`).

```text
smix sim locale [OPTIONS] --device <DEVICE> <LANG>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID, emulator serial or registry alias |
| `<LANG>` (required) | — | — | BCP-47 tag (e.g. `en`, `en-US`, `ja`, `zh-Hans`); a region in it (`US`) sets the region too |
| `--reboot` | — | — | Shut a simulator down and boot it back up after writing the locale, so apps that were running start with it |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim lock`

Turn the screen off, which locks it when the device has a lock screen

```text
smix sim lock [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which simulator or emulator, by UDID, serial or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim log`

Print an Android device's log (logcat), narrowed by app, time, text and priority, once or followed for a set time

```text
smix sim log [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which Android device: an emulator by serial or alias, or a physical Android device registered with `smix sim register`, by its alias or serial |
| `--app <APP>` | — | — | Only lines the app logged: the package name, matched by the uid it runs as. The app must be installed. A system app that shares a uid (Settings runs as 1000) gets every line of that uid |
| `--since <SINCE>` | — | — | From this time on: a span back from now (`90s`, `10m`, `2h`) or a time today on this Mac's clock (`14:05`, `14:05:30`). Without it, everything the log buffer still holds (and, with `--follow`, only what comes after now) |
| `--grep <GREP>` | — | — | Only lines matching this regular expression (logcat's own `-e`) |
| `--level <LEVEL>` | — | — | The lowest priority shown: V, D, I, W, E or F |
| `--follow` | — | — | Keep printing new lines until `--timeout-ms` runs out |
| `--timeout-ms <TIMEOUT_MS>` | — | — | With `--follow`: how many milliseconds to keep printing |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix sim navigation`

Switch an emulator between three-button and gesture navigation, or print which is in use

```text
smix sim navigation [OPTIONS] --device <DEVICE> [MODE]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which emulator, by serial or registry alias |
| `<MODE>` | — | — | `three-button` or `gesture`. Left out, print the navigation in use and change nothing |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: emulator
Any other kind is refused, with why and what to do instead.

### `smix sim notification list`

The notifications an app has and nobody has opened or dismissed, newest first, with where each is when a runner is up to look

```text
smix sim notification list [OPTIONS] --device <DEVICE> --app <APP>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which simulator or emulator, by UDID, serial or registry alias |
| `--app <APP>` (required) | — | — | The app they belong to |
| `--json` | — | — | Print a JSON array of `{"index", "id", "title", "subtitle", "body", "at", "where"}`. `where` is `banner`, `list` (on screen in the centre, shade or lock screen), `hidden`, or null without a runner |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim notification tap`

Open one of an app's notifications, with the app in the background or not running, and the screen locked or not. Its runner must be up.

Returns once the notification is gone from the app's list.

```text
smix sim notification tap [OPTIONS] --device <DEVICE> --app <APP>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which simulator or emulator, by UDID, serial or registry alias |
| `--app <APP>` (required) | — | — | The app it belongs to |
| `--title <TITLE>` | — | — | Its title, exactly; the newest when several have it |
| `--index <INDEX>` | — | — | Its place in `list`, 0 being the newest |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--timeout-ms <TIMEOUT_MS>` | `5000` | — | How long to look for what this acts on, in milliseconds, a look every 100 ms; it acts as soon as it is there. 0 looks once. Left out, it is looked for for 5 s |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim openurl`

Open a URL on a simulator, emulator or registered device

```text
smix sim openurl [OPTIONS] --device <DEVICE> <URL>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID or registry alias |
| `<URL>` (required) | — | — | The URL to open — a deeplink the app registered, or any scheme the OS handles |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: what a URL opens is the app's or the system's choice; on Android smix reports the app in front afterwards as after.

Works on: simulator, emulator, physical-ios, physical-android

### `smix sim orientation`

Turn the device: portrait, landscape, landscapeLeft, landscapeRight or portraitUpsideDown (its runner must be up)

```text
smix sim orientation [OPTIONS] --device <DEVICE> <ORIENTATION>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID, emulator serial or registry alias. Its runner must be up |
| `<ORIENTATION>` (required) | — | — | `portrait`, `landscape` (= `landscapeLeft`), `landscapeLeft`, `landscapeRight` or `portraitUpsideDown`. On a tablet whose screen is landscape at rest, `portrait` still means portrait |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim permission`

Grant, revoke or reset one runtime permission for an app.

`simctl privacy` on a simulator (and SpringBoard's record for `notifications`), `pm grant` / `pm revoke` on Android. A physical iPhone refuses: those grants are the owner's, and devicectl has no equivalent.

```text
smix sim permission [OPTIONS] --device <DEVICE> --app <APP> <PERMISSION> [ACTION]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID, serial or registry alias |
| `--app <APP>` (required) | — | — | The app the permission belongs to |
| `<PERMISSION>` (required) | — | — | Which permission, e.g. `camera`, `location`, `notifications` |
| `<ACTION>` | — | — | What to do with it: `grant` (or `allow`), `revoke` (or `deny`), or `reset`, which is as if it had never been asked. None: say what it is. Either way the device is read afterwards, and the result says whether a change reads as asked |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix sim posture`

Fold or unfold a foldable simulator (iPhone Duo): `closed`, `half-open` or `open`. The lit panel is read afterwards; it does not tell open from half-open. Nothing appears on screen and no permission is needed: the hinge angle goes to the simulator the way Device Hub's own hinge control sends it

```text
smix sim posture [OPTIONS] --device <DEVICE> <POSTURE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which simulator to fold, by UDID or registry alias |
| `<POSTURE>` (required) | — | — | `closed`, `half-open` or `open` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Not every use is read back; one that is not says verified: false: open and half-open light the same panel, so on a device already unfolded neither can be read; closed, and any change of the lit panel, is read back.

Works on: simulator
Any other kind is refused, with why and what to do instead.

### `smix sim push`

Hand an app a whole push payload: APNs on a simulator, FCM on an emulator.

Exits 4 when the app is not installed, 5 when it may not show notifications, 6 when the payload is not one the platform takes.

```text
smix sim push [OPTIONS] --device <DEVICE> --app <APP> --payload <FILE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which simulator or emulator, by UDID, serial or registry alias |
| `--app <APP>` (required) | — | — | The app it is for |
| `--payload <FILE>` (required) | — | — | A JSON file, or `-` for standard input. On iOS an APNs payload (`aps` and the app's own keys, nested as they are); on Android an FCM message (`notification`, `data`, `android`), with or without the outer `message` |
| `--via <VIA>` | — | — | Deliver another way than the default, and fail when that way cannot be used. `fcm`: through Firebase Cloud Messaging itself. Left out, an emulator's app is handed the message as the broadcast Play services would send, and a simulator's through `simctl push`<br>One of `fcm` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: delivery to the app is the app's to show; smix reads that the payload was accepted.

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim register`

Record a device under an alias, creating the registry when absent. This is the bootstrap: alias-form device refs fail on a fresh checkout until a registry exists, and a physical device cannot be addressed at all until it is registered.

A virtual device is checked against the catalogue its own platform keeps — `--kind simulator` (the default) against `simctl`, `--kind emulator` against `adb` — and its name and runtime are read from there, so only the UDID and alias are needed. A physical device is taken as given: nothing here can enumerate the world's phones, which is why registering one is a deliberate act rather than a lookup.

```text
smix sim register [OPTIONS] --device <DEVICE> <ALIAS>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<ALIAS>` (required) | — | — | The short name this device answers to from now on |
| `--device <DEVICE>` (required) | — | — | The device's own identifier: a CoreSimulator UDID, an `emulator-<port>` serial, or a phone's UDID |
| `--locale <LOCALE>` | — | — | BCP 47 locale to enforce at boot (e.g. `ja-JP`). Optional |
| `--runner-port <RUNNER_PORT>` | — | — | Dedicated runner port for this sim. Optional |
| `--runner-bundle-prefix <RUNNER_BUNDLE_PREFIX>` | — | — | What the iOS runner's bundle ids start with on this physical iPhone: `com.example.team` signs it as `com.example.team.SmixRunner` and `com.example.team.SmixRunnerUITests`, under the caller's own team. `smix runner up` uses it unless its own `--runner-bundle-prefix` is given. Refused for any other kind of device |
| `--kind <KIND>` | `simulator` | — | What kind of device this is.<br>Defaults to a simulator, which is the case that must keep working without anyone learning a new flag. A physical value changes two things: the identifier is taken as given rather than looked up in simctl (which lists no phones), and destructive actions are refused on it until `smix sim allow-destructive` is run once.<br>One of `simulator`, `emulator`, `physical-ios`, `physical-android` |
| `--name <NAME>` | — | — | Human-readable name for a physical device. Ignored for simulators, whose name comes from simctl |
| `--avd <AVD>` | — | — | An emulator's AVD, by name: registers it while it is off, and `smix sim boot` starts that AVD on the serial's port |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix sim repair`

Rebuild a simulator's PosterBoard store when PosterBoard cannot load it (it then crashes at every start). Booting through smix already does this for a simulator that is off; a running one is shut down first, which is refused unless smix booted it and nobody holds it. Only the wallpaper and clock face are lost

```text
smix sim repair [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which simulator, by UDID or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator
Any other kind is refused, with why and what to do instead.

### `smix sim resolve`

Print the identifier a device ref resolves to, and which book said so.

The identifier goes to stdout, alone, so `$(smix sim resolve --device x)` keeps working. Which registry answered goes to stderr: this machine's, a checkout's legacy `.smix/sims.json`, or the one `SMIX_SIMS_JSON` names. When this machine's registry and a checkout's book give the alias to two different devices, nothing is printed to stdout and the command fails naming both.

A harness driving smix from outside should read this — with `--json` — rather than any registry file: `.smix/sims.json` is a legacy book smix reads and never writes.

```text
smix sim resolve [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | The alias to look up |
| `--json` | — | — | One JSON object: `ref`, `id`, `alias`, `source` (`kind` and `path`), `deviceKind`, and for an emulator its `avd` |

### `smix sim reverse`

Let an Android device reach a service running on this machine.

The app under test dials `127.0.0.1:<port>` on the device and lands on `127.0.0.1:<port>` here — `--to` sends it to a different port on this side. A consumer's suite starts its API stub on the host; without this, a phone on the cable has no way to reach it at all, and an emulator has only a special address to remember.

What is opened stays open: it survives this command, the runner, and the flow. It goes when `--remove` names it, when the device goes away, or when a teardown closes the ledger row this writes.

Android only: a simulator shares this machine's loopback, an iPhone has no such channel, and both say so.

```text
smix sim reverse [OPTIONS] --device <DEVICE> <PORT>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by serial or registry alias |
| `<PORT>` (required) | — | — | The port the app dials on the device. It also names the route later, for `--remove` |
| `--to <TO>` | — | — | The port on this machine to land on. Defaults to the same number the device dials |
| `--remove` | — | — | Close the route this port names instead of opening one |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix sim revoke-destructive`

Take back `smix sim allow-destructive` from a device.

Every alias of the device loses the consent, and destructive actions are refused on a physical one until it is allowed again. A device that had none is left as it was, and the command succeeds.

```text
smix sim revoke-destructive [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device loses the consent, by UDID or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix sim screenshot`

Take a screenshot (PNG). Pass `-` to write raw PNG to stdout

```text
smix sim screenshot [OPTIONS] --device <DEVICE> <OUT>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to photograph, by UDID or registry alias |
| `<OUT>` (required) | — | — | Where to write the PNG |
| `--window` | — | — | Keep only the app's desktop window, its caption bar included. Android only, and its runner has to be up: it says where the window sits. Another window in front of it is in the picture too. An app that fills the display is refused, and so is a window on another display than the main one |
| `--app <APP>` | — | — | The app whose window to keep; the app in front when left out |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The runner that photographs a phone `devicectl` cannot, or says where the window of `--window` sits, by its port |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator, physical-ios, physical-android

### `smix sim settings`

Read every user setting a test may vary (accessibility, animations, display size, appearance, language, region, hour cycle, time zone, layout direction), or change some as name=value and read them all back; `--list` names them, `--default` sets what every boot here applies

```text
smix sim settings [OPTIONS] [SET]...
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` | — | — | Which device, by UDID, emulator serial or registry alias |
| `<SET>` | — | — | Settings to change, as `name=value` (`language=en region=US window-animation-scale=0`); `--list` names them all. None: read |
| `--app <APP>` | — | — | Also say what this app sees: a language it set for itself overrides the device's |
| `--relaunch` | — | — | Stop and launch `--app` again after the change, so it starts with the new settings (an iOS app reads its language when it starts) |
| `--default` | — | — | This machine's defaults instead of a device's: `name=value …` every `smix sim boot` here applies, none to read them, `name=` to drop one |
| `--list` | — | — | Every setting, the values it takes, and what each platform does |
| `--json` | — | — | The settings as JSON |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim shutdown`

Shut down a simulator or Android emulator

```text
smix sim shutdown [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to shut down, by UDID or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator
Any other kind is refused, with why and what to do instead.

### `smix sim split`

Put two apps side by side on an emulator at a chosen share of the screen, or end the split (`--exit`)

```text
smix sim split [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which emulator, by serial or registry alias |
| `--primary <PRIMARY>` | — | — | The app on the left (top when upright): its package, launched if needed |
| `--secondary <SECONDARY>` | — | — | The app on the other side: its package, launched if it is not running. Without it, the app in front now takes that side |
| `--ratio <RATIO>` | — | — | The primary app's share of the screen, between 0 and 1. The divider is dragged there and stops where the device lets it — 1/3, 1/2 and 2/3 on a stock tablet; the command fails if it stopped more than 0.05 away and says where. Without it, the device's own split |
| `--exit` | — | — | Leave split screen |
| `--keep <KEEP>` | — | — | With `--exit`: the package that fills the screen afterwards (the left or top app when not given) |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: emulator
Any other kind is refused, with why and what to do instead.

### `smix sim stay-awake`

Keep the screen on while the device is charging, or stop.

A device setting, so it outlives the run that set it. Reading it back is part of the command: `svc power stayon` reports nothing about whether the setting took.

Android only, for the same reasons as `wake`.

```text
smix sim stay-awake [OPTIONS] --device <DEVICE> <STATE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by serial or registry alias |
| `<STATE>` (required) | — | — | `on` to hold the screen awake on a charger, `off` to stop |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix sim terminate`

Terminate an app by bundle id

```text
smix sim terminate [OPTIONS] --device <DEVICE> --app <APP>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID or registry alias |
| `--app <APP>` (required) | — | — | The app to stop |
| `--reclaim` | — | — | End a background app the way the system does to take its memory back. On Android that leaves its notifications and lets pushes still reach it, which stopping it does not; refused while it is in front. On a simulator it is the same as without it |
| `--signal <SIGNAL>` | — | — | End the app with a signal, in front or in the background, and print the exit record the system made: the app then reads `REASON_SIGNALED` with status 9 in its `ApplicationExitInfo`, where stopping and reclaiming are both recorded as the user's request. Android emulators with a root shell only (an image with Google APIs and without the Play Store). It goes to the app's main process: its extra ones (`<app>:name`) are not ended<br>One of `KILL` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix sim uninstall`

Take an app off a device, by bundle id on Apple platforms and by package name on Android.

Reaches every kind of device smix can address. On a physical one it is refused until that device has been opted in with `smix sim allow-destructive <device>` — taking an app off somebody's phone removes its data with it.

```text
smix sim uninstall [OPTIONS] --device <DEVICE> --app <APP>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by UDID or registry alias |
| `--app <APP>` (required) | — | — | The app to remove |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: simulator, emulator, physical-ios, physical-android

### `smix sim unregister`

Forget one alias.

Removes the name, not the device — another alias for the same device keeps working. The other half of `register`, which without it could only ever add.

```text
smix sim unregister [OPTIONS] <ALIAS>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<ALIAS>` (required) | — | — | The alias to forget |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix sim wake`

Turn the device's screen on.

Lights the screen and waits until the power manager agrees it is on. It does **not** unlock: a device with a passcode keeps its keyguard, and the name says only what it does.

Android only — a simulator's screen never sleeps, and devicectl can read a phone's lock state but not change it.

```text
smix sim wake [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device, by serial or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Works on: emulator, physical-android
Any other kind is refused, with why and what to do instead.

### `smix lease acquire`

Take a scope: a group of devices one holder at a time, in the order they asked.

Exits 0 holding it. Held by somebody else: exits 7 at once naming them, or with `--wait` queues and returns when it is this holder's turn. Asking again as the same holder keeps the place it has.

The hold lasts while the holder keeps working: every device command run with `SMIX_LEASE_HOLDER=<holder>` renews it, `lease renew` does for a step that does not touch a device, and a hold not renewed within `--idle-ms` is released and the next in line gets it. While it is held, a device command on one of the scope's devices run by anyone else is refused.

```text
smix lease acquire [OPTIONS] --scope <SCOPE> --holder <HOLDER>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--scope <SCOPE>` (required) | — | — | The scope to take |
| `--holder <HOLDER>` (required) | — | — | Who is taking it. Device commands carry the same name in `SMIX_LEASE_HOLDER` |
| `--wait` | — | — | Queue and return when it is this holder's turn, instead of exiting 7 at once |
| `--max-wait-ms <MAX_WAIT_MS>` | — | — | With `--wait`, give up after this many milliseconds: exit 7 naming who holds it and who is ahead |
| `--until <WHEN>` | — | — | When the holder expects to be done, and what it is doing — shown to whoever waits. `+45m build` (also `+SECS`, `+Nh`) is turned into a clock time when the hold is granted, so time spent waiting does not count; anything else is kept as written |
| `--idle-ms <IDLE_MS>` | `1200000` | — | Milliseconds without a device command or `lease renew` from the holder before the hold is released |
| `--pid <PID>` | — | — | A process whose exit also ends the hold, for a caller that has one of its own |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease claim`

Answer for a device smix did not boot, so smix may drive it (not shut it down). Logged with its reason; refused over a live holder

```text
smix lease claim [OPTIONS] --device <DEVICE> --reason <REASON>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | The device to take on, by UDID, serial or registry alias |
| `--reason <REASON>` (required) | — | — | Why this device is taken on; written to the ledger and the log |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease clear`

Take away what this machine has recorded for a device, when nothing it names still runs, and print the row taken away.

For a row no other command settles: of a phone that is gone, or of a device nobody registered. Refused while the holder or anything the row names is alive, naming it, and nothing gets past that. A record that does not parse is kept under another name. Nothing is sent to the device.

```text
smix lease clear [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | The device whose row goes, by UDID, serial or registry alias; it need not be registered |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease history`

Devices that left while a ledger still said they were here.

Noticed by the next `run`, `runner`, `sim` or `lease` command after the device went: an emulator that exited, a simulator shut down from outside, a phone unplugged. Each entry says which device (and its AVD), when it was noticed, when its ledger last heard from it, who held it, whether smix booted it, what answers on its port now, and — for an emulator smix started — the last lines it printed on its console. An emulator smix did not start has no console here to read, and its exit status is nobody's to collect.

```text
smix lease history [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--json` | — | — | Print the history as JSON |

### `smix lease migrate`

Fold per-checkout ledgers into this machine's.

Ledgers used to live in whichever `.smix/` was above the working directory. Adds and never removes; running it twice does nothing the second time.

```text
smix lease migrate [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--from <DIR>` | — | — | A checkout to read, named by its directory, its `.smix`, or its `.smix/leases`: the ledgers and the registry are both read from it. Repeatable. Defaults to the one above the working directory |
| `--dry-run` | — | — | Say what would move and move nothing.<br>The same decision path as the real thing, split only at the write — a rehearsal that works the answer out for itself is answering about itself. |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease prune`

Delete ledgers that no longer describe anything, and the runner rows whose recorded process has ended.

A ledger that can only be added to stops describing the machine: a holder that died without releasing, or a boot row for a device that is off, sits there for ever and every later command has to reason around it. Says what it deleted and why; keeps everything else and says why too. A ledger whose holder is alive is never written.

```text
smix lease prune [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--dry-run` | — | — | Report what would go, and delete nothing |
| `--device <DEVICE>` | — | — | Look at this one device's ledger and no other.<br>Prune reads every ledger on the machine, and a machine is shared: without this, cleaning up after your own device meant running a judgement over somebody else's rows too. |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease reconcile`

Close what a dead holder left open, by the graceful path it never got to take. A live holder is reported, never preempted

```text
smix lease reconcile [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | The device whose dead holder left work open, by UDID, serial or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease release`

Give up a claim made by `lease claim`. With `--scope` and `--holder` instead, give up a scope or leave its queue.

Removes only the claim. A device this machine really did boot keeps saying so, because that row answers a different question.

```text
smix lease release [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` | — | — | The claimed device, by UDID, serial or registry alias |
| `--scope <SCOPE>` | — | — | The scope to give up |
| `--holder <HOLDER>` | — | — | Who is giving it up |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease renew`

Renew a scope this holder has, for a long step that runs no device command (a build). Exits 1 when it does not hold it

```text
smix lease renew [OPTIONS] --scope <SCOPE> --holder <HOLDER>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--scope <SCOPE>` (required) | — | — | The scope to renew |
| `--holder <HOLDER>` (required) | — | — | Who holds it, as it was given to `lease acquire` |
| `--until <WHEN>` | — | — | Replace when the holder expects to be done, as for `acquire`; `+30m tests` counts from now |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease scope`

Say which devices a scope covers. Names are compared as devices: a registry alias covers the serial or UDID it runs as. Declaring it again replaces the devices and `--require-holder`, and leaves the holder and queue alone

```text
smix lease scope [OPTIONS] <NAME>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<NAME>` (required) | — | — | The scope's name |
| `--device <DEVICES>` | — | — | A device it covers; repeat for each. Replaces the list |
| `--require-holder` | — | — | Refuse device commands on it while nobody holds it, too |
| `--remove` | — | — | Delete the scope. Exits 3 while somebody holds or waits for it |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix lease status`

One device: the holder, what is open, and the verdict. With `--scope` instead, a scope's holder and queue (see `acquire`)

```text
smix lease status [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` | — | — | The device: an alias, a UDID or a serial |
| `--scope <SCOPE>` | — | — | A scope instead of a device; `--scope` with no name lists every scope on this machine |
| `--json` | — | — | Print the device's ledger as JSON — `{"device", "path", "lease", "heldBy"}`: the file it lives in, the lease as it is stored (null when there is none), and who holds the device now — `{"pid", "cmd", "alive"}`, or null when a new claim would be granted — for a script to read instead of building the ledger's path or judging the holder itself.<br>With `--scope NAME`, the scope: `{"scope", "devices", "requireHolder", "holder", "queue", "released"}`, where `holder` is `{"holder", "since", "lastSeen", "idleSecs", "until", "pid"}` or null. With a bare `--scope`, `{"scopes"}`: an array of these. |

### `smix guard lifecycle`

Read a shell command on stdin; exit 7 when it starts, stops, erases or creates a device outside smix. The plugin's hook runs it.

No --json: it speaks a hook's protocol, a command on stdin and an exit code.

```text
smix guard lifecycle [OPTIONS]
```

## The runner and its capsule

### `smix runner cycle`

Restart the runner on the same device, port and bundle. A runner that answers restarts in place and keeps its process and supervisor; otherwise it is stopped and started again through xcodebuild, with a new supervisor when it had one, from the derived data of the device, in ~3 s. Errors if the device ledger records no runner on the port — use `runner up` for a cold start.

On Android the instrumentation is stopped and started again in a new process, and the app it was brought up for comes to the front without being relaunched. A runner that was not stopped is not started again, and none is while another device's running runner is recorded on the port.

```text
smix runner cycle [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--platform <PLATFORM>` | — | — | Which platform, for a device nothing says it of; one that is not the device's is a usage error, and so is `android` with no device<br>One of `ios`, `android` |
| `--device <DEVICE>` | — | — | The device whose runner to cycle; its recorded port is used |
| `--runner-project <RUNNER_PROJECT>` | — | `SMIX_RUNNER_PROJECT` | Explicit path to `SmixRunner.xcodeproj`. Same cascade as `runner up` — see `resolve_runner_project` |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The runner to cycle, by its port. Beside `--device` it has to be the port that device's runner is recorded on |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix runner down`

Stop the runner (SIGINT-first to avoid the crash-report dialog)

```text
smix runner down [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--platform <PLATFORM>` | — | — | Which runner to stop. Read from `--device` when that is given; iOS when neither is. `android` needs `--device` too: adb commands must name their device, or they act on whichever one happens to be attached. One that is not the device's is a usage error<br>One of `ios`, `android` |
| `--device <DEVICE>` | — | — | The device whose runner to stop: an adb serial, a simulator, or an alias. The port is the one this device's runner is recorded on |
| `--include-unrecorded` | — | — | Also stop a runner on this port that this workspace has no record of.<br>Off by default: an unrecorded runner may belong to another session, and ending one by accident is how a sweep once took out somebody else's work. `runner up` refuses such a port for the same reason — this flag is the sanctioned way through, and it is a sentence somebody says rather than something that happens. |
| `--take-over` | — | — | Also end a runner on a device a live process other than this one is driving — one that was read; an unreadable one is refused.<br>Without the flag, a device somebody else is driving is refused and their command line is printed. On Android this is the device's only runner -- one instrumentation package, one device-side port -- so there is no version that ends only ours. This is not `--include-unrecorded`, which means "one the ledger does not know about"; the case here is one the ledger knows perfectly well and says is not yours. |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The runner to stop, by its port, when no `--device` names it; `SMIX_RUNNER_PORT` names it the same way, and the command says when it took the port from there. Beside `--device` a typed port has to be that device's runner's. With neither a device nor a port nothing is stopped: the whole machine is `smix down` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix runner forward`

Hold a port forward open to a physical device. Runs in the foreground until killed.

`runner up` spawns this for a physical device; it is documented because a process that appears in `ps` and in the device ledger should be findable, not a mystery.

No --json: it stays in the foreground until killed, so it has no result to print.

```text
smix runner forward [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Device UDID |
| `--device-port <DEVICE_PORT>` | `22087` | — | The port on the device; the same port is opened on this machine |

### `smix runner install`

Extract the runner sources this smix carries into the tree for them, `~/.local/share/smix/runner-sources/<platform>/<version>-<digest>/` — one per set of sources. `smix runner up` does it; this is for troubleshooting or an air-gapped machine. `--path` extracts the iOS ones there instead, backing up any tree already there

```text
smix runner install [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--platform <PLATFORM>` | `ios` | — | Whose sources: `ios` (the Swift runner) or `android` (the Kotlin one)<br>One of `ios`, `android` |
| `--path <PATH>` | — | — | Destination directory, for the iOS sources. Defaults to this binary's tree under `$XDG_DATA_HOME/smix/runner-sources/ios/` (falling back to `~/.local/share/smix/runner-sources/ios/`) |
| `--force` | — | — | Extract even when the version file already matches the CLI version. Useful when the on-disk tree has been manually edited and you want a clean baseline |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix runner supervise`

Attach a supervisor to a running runner: `cycle` it when three probes of its port in a row fail and, on iOS, when its log shows an interrupt (`** TEST INTERRUPTED **` / `SchemeActionResultOperation started unexpectedly`). Foreground process; SIGINT or SIGTERM cleanly exits. Session persistence preserves client session ids across each cycle.

No --json: it stays in the foreground until stopped, so it has no result to print.

```text
smix runner supervise [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` | — | — | The device whose runner to watch, as its own ledger records it. The supervisor looks before each probe (every 10 s) and each cycle, and ends without asking the port anything once that runner is gone from the ledger, replaced or on another port, its ledger cannot be read, or another device's running runner or forward is recorded on its port; before a cycle, also when another device's ledger cannot be read |
| `--runner-project <RUNNER_PROJECT>` | — | `SMIX_RUNNER_PROJECT` | Explicit path to `SmixRunner.xcodeproj` for the cycle operation. Same cascade as `runner up` |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The runner to watch, by its port, when no `--device` names it. Beside `--device` it has to be the port that device's runner is recorded on |

### `smix runner uninstall`

Take the runner `runner up` installed off the device.

On Android it is one package. On a simulator it is two apps, `dev.smix.SmixRunner` and `dev.smix.SmixRunnerUITests.xctrunner`, and a runner recorded there is stopped first. What is not there is said and is no failure. On a physical iPhone or iPad this is refused.

```text
smix runner uninstall [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--platform <PLATFORM>` | — | — | Which platform, for a device nothing says it of; one that is not the device's is a usage error<br>One of `ios`, `android` |
| `--device <DEVICE>` (required) | — | — | The device. Required — an unpinned uninstall would reach whatever is attached |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix runner up`

Start the runner on a device; blocks until /health answers

```text
smix runner up [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | The device to bring the runner up on, by UDID, serial or registry alias |
| `--platform <PLATFORM>` | — | — | Which runner to bring up: `ios` (XCUITest via xcodebuild) or `android` (the instrumentation APK). A registered device's own kind decides when this is left out; an unregistered one is Android when it is an `emulator-<port>` serial and iOS otherwise. One that is not the device's is a usage error<br>One of `ios`, `android` |
| `--app <APP>` | — | — | The app under test: `runner up` finishes with it in front. On a fresh bring-up it is relaunched, or only brought forward with `--no-launch` — the same on both platforms. On Android it is also brought forward when the runner was already up and the app was not in front.<br>Required on iOS, where the runner binds its XCUIApplication to it. Optional on Android, whose runner takes its target from the App-Bundle-Id header per request — without it, `runner up` leaves whatever is in front where it is, and never brings an app nobody named forward. With it, an app killed by `adb install` is brought back rather than leaving the first step of the next flow to find the launcher. |
| `--runner-project <RUNNER_PROJECT>` | — | `SMIX_RUNNER_PROJECT` | Explicit path to `SmixRunner.xcodeproj`. Wins over `$SMIX_RUNNER_PROJECT` env and the install-shipped default under `~/.local/share/smix/runner-sources/ios/`. See resolve_runner_project cascade in runner.rs |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | Bind the runner to an explicit port. Priority (high → low): this flag → `SMIX_RUNNER_PORT` → the device's registered `runnerPort` (`smix sim register --runner-port`) → 22087 on iOS, 28080 on Android. Two sims registered with distinct ports can run their own runner concurrently without collision |
| `--supervise` | — | — | When this command starts the runner (one that is already up and healthy is kept as it is), spawn a detached `smix runner supervise` sidecar after `/health` returns 200 and record its pid in the device's ledger, beside the runner. `smix runner down` cascades a SIGTERM to the sidecar before tearing down xcodebuild. Sidecar log at `.smix/runner/supervise-<UDID>.log` |
| `--team <TEAM>` | — | — | Apple developer team id, for a physical device.<br>Discovered from this machine's signing identities when omitted. Needed only when several teams could sign, which is a question smix refuses to answer for you. |
| `--runner-bundle-prefix <RUNNER_BUNDLE_PREFIX>` | — | — | What the runner's bundle ids start with on a physical iPhone: `com.example.team` signs it as `com.example.team.SmixRunner` and `com.example.team.SmixRunnerUITests`, ids of the signing team's own, so it installs beside a runner another team signed. Priority: this flag, then the device's registered one (`smix sim register --runner-bundle-prefix`), then the project's `dev.smix`. Refused for a simulator or an Android device, whose runners are not signed |
| `--no-launch` | — | — | Keep the app where it is: foreground it instead of relaunching it.<br>**Reach for this when the runner died mid-session and you are several screens deep.** Bringing the runner back up restarts the target app by default, so the navigation is gone and the next step fails against a splash screen — somebody re-walked three or four screens a dozen times in an afternoon before finding this flag, because the text here described the problem without saying it was also the answer.<br>Same meaning as `smix run --no-launch`, which has had it for longer. |
| `--force` | — | — | Cycle a runner of ours whose session has stopped working, instead of reporting it as already up.<br>`/health` says the runner's HTTP server is answering; it cannot see the app binding, so reinstalling the app leaves a runner that answers 200 and drives nothing — and this command, reading only that, used to say "already up" and return success. Without this flag it now says no and names the fix; with it, it runs the fix: the same in-place cycle as `smix runner cycle`, seconds, no xcodebuild restart.<br>A runner recorded for another device, or not recorded at all, is refused either way; `runner down --include-unrecorded` is that separate decision. |
| `--take-over` | — | — | Android: also replace a runner a live process other than this one is holding — one that was read; an unreadable one is refused.<br>`--force` is not this. It means "cycle a runner of ours whose session has stopped working", and the case here is a runner that is working fine and belongs to somebody else. An Android device has one runner, so bringing ours up ends theirs; without this flag that is refused and their command line is printed instead. |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix capsule down`

Reverse teardown: runner down + capture stop + sim shutdown

```text
smix capsule down [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to tear the capsule down on, by UDID or registry alias |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The port the capsule's runner is recorded on. A capsule's record names its runner, so this only confirms it: another port typed here is refused |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix capsule up`

Bring up sim + start capture + start runner in record mode

```text
smix capsule up [OPTIONS] --device <DEVICE> --app <APP>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to bring the capsule up on, by UDID or registry alias |
| `--app <APP>` (required) | — | — | Bundle id the runner binds to. Required — `capsule up` runs `runner up`, which refuses to start without a target bundle, so a capsule without this flag could never complete |
| `--no-launch` | — | — | Foreground the app instead of relaunching it.<br>Bringing the capsule up restarts the target app, dropping whatever screen had been navigated to — and the next flow then fails with `ELEMENT_NOT_FOUND` against a splash screen. Same meaning as `smix run --no-launch`, which has had it for longer. |
| `--require-hard` | — | — | Fail instead of degrading when a simulator window is on screen (Simulator.app on Xcode <= 26; Device Hub on Xcode 27 does not react to a boot, so it never trips this).<br>For CI, where a window means something is wrong. On a dev machine `expo run:ios` opens the simulator UI by design, so a capsule there degrades to soft with a warning rather than refusing — a condition that is normal for a whole class of users reads as an error only once before it reads as noise. |
| `--soft` | — | — | Allow the "soft capsule" fallback when a Simulator.app (Xcode <= 26) window is open (otherwise the guard rejects the boot to avoid contention with a user-visible simulator session) |
| `--no-capture` | — | — | Skip the `/api/capture/start` request that starts the HLS capture pipeline. Set this when the flow itself invokes `simctl io recordVideo` so the two do not contend for the "Host recording is already in progress" mutex |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The runner to start, by its port |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

## Flows

### `smix run`

```text
Run a flow file end-to-end on the connected sim/emulator.

A smix flow is a yaml document with two parts: a header (app id / logical key) and an ordered list of steps. smix accepts the maestro yaml format plus smix-native extensions (ocrText / anchorRelative / fallback selectors, cross-platform `app:` resolver via smix-apps.yaml).

Prerequisites:
  1. Sim / emulator booted with a known device id (registry alias or UDID)
  2. Runner up (`smix runner up --device <DEVICE> --app <APP>`)
  3. App installed + (optionally) launched

Common invocations:
  # iOS (capsule default port 22087)
  smix run --device ios-17 flow.yaml

  # Android (Kotlin runner on adb-forwarded :28080)
  smix run --device emulator-5554 --platform android \
      --apps-config smix-apps.yaml --runner-port 28080 flow.yaml

  # Skip auto-foreground (app already on screen)
  smix run --device <DEVICE> --no-launch flow.yaml

Exit codes:
  0  success
  1  the flow file, or a file it names, could not be read
  2  usage error: the command line was refused before anything ran
  3  a flow step failed at runtime
  4  the flow file is invalid (YAML, unknown key or value, runFlow cycle)
  6  no runner answered on the runner port (not up / wrong port)
  7  somebody else holds the device or its lease scope

Documentation: docs/ai-guide/05-cli.md
```

```text
smix run [OPTIONS] <FLOWS>...
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<FLOWS>` (required) | — | — | Path(s) to flow yaml file(s). One or more files can be listed; the runner is up'd once and reused across all flows. Per-flow debug-output subdirectory when `--debug-output` is set (`<dir>/<flow-basename>/step-*.json`). Exit code = max(per-flow codes). `--fail-fast` aborts the batch on the first failure |
| `--device <DEVICE>` | — | `SMIX_DEVICE` | Device id — registry alias (preferred) or raw UDID. smix is strict about explicit device id: there is no `--device booted` fallback. The same `--device` every `smix sim ...` / `smix runner ...` command takes |
| `--also-device <ALSO_DEVICE>` | — | — | Additional sims for `--parallel`. Repeatable. The flows are sharded round-robin across `--device` plus every `--also-device`; each shard runs as its own single-sim `smix run`, so a shard is the ordinary sequential path pinned to one sim. Ignored when `--parallel` is 1 |
| `--parallel <PARALLEL>` | `1` | — | Run up to N sims concurrently, sharding the listed flows across `--device` + `--also-device`. Default 1 = the single-sim path, byte-identical. Capped at the number of sims given |
| `--nodes <NODES>` | — | — | Distributed run: shard the flows across the nodes in a roster yaml (each node runs its own simulators; results merge into one JSON report on stdout, exit = worst of nodes) |
| `--app <APP>` | — | — | Bundle id / Android package for `App::foreground` (skipped with --no-launch). Overridden by `appId:` / `app:` in the yaml header |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | Runner port. Defaults to SMIX_RUNNER_PORT, the live or registered port, then the platform default |
| `--no-launch` | — | — | Skip the initial foreground call. Use when the app is already on screen (e.g. launched via `smix sim launch` or `adb shell am start`). Saves 3-5s cold-start latency |
| `--animations` | — | — | Run with the device's own animation settings instead of quietening them.<br>By default a run asks the device to stop animating first: Android's three animation scales go to zero, iOS gets Reduce Motion (XCUITest cannot reach the app's own animation flag, so that is as far as it goes). Both are read back and the run refuses if they did not take. When the run ends the scales are put back to what they were, including after an interrupted run, by the next run on that device; a physical Android device is left as it is. Pass this when motion is the subject — recording a demo, or an `assertScreenshot` baseline whose frames include a transition. |
| `--platform <PLATFORM>` | — | `SMIX_PLATFORM` | Target platform. Left out, it is read from `--device`: an emulator is Android, a simulator is iOS. Pass it only for a device the registry cannot classify, or a run with no `--device` at all<br>One of `ios`, `android` |
| `--apps-config <APPS_CONFIG>` | — | `SMIX_APPS_CONFIG` | Path to `smix-apps.yaml` cross-platform app resolver config. When the yaml header uses `app: <logicalKey>`, this resolver maps to platform-specific bundle id / Android package |
| `--env <ENV>` | — | — | Env var for yaml `${NAME}` interpolation. Repeatable: `--env A=1 --env B=2`. Wins over inherited process env (which is the fallback). Matches maestro `test -e KEY=VAL` semantics. VALUE may contain `=`. A bare `--env KEY` takes the value of this process's `KEY`: for secrets, which a command line shows to every process on the machine (with `--host` the variable is sent over too) |
| `--debug-output <DEBUG_OUTPUT>` | — | — | Directory for debug artifacts: `step-<n>-<verb>.json` as each step ends (its outcome and `wallMs`), `step-<n>-fail.png` and `step-<n>-fail.tree.json` for a step that failed, and `run-summary.json` at the end — every step's time with the phases inside it (find / settle / touch, launch / appear) and the sub-steps under the step that ran them, plus the time before the first step and after the last. With several flows, one subdirectory per flow |
| `--verbose` | — | — | Verbose logging (debug-level tracing on adapter/sdk/driver crates) |
| `--json` | — | — | Print one JSON object on stdout as each flow ends: `ok`, the run's outcome, its time and any failure |
| `--junit` | — | — | Print one JUnit XML document on stdout once every flow has run, for a CI test report |
| `--activate` | — | — | Send `App-Activate: true` header on every runner request so the iOS runner calls `.activate()` on the resolved target before each operation. Auto-recovers from cases where a briefly-foregrounded other app (Preferences / an OS preview) latched XCUITest's implicit app-under-test to the wrong bundle. Costs ~50-100ms per request; opt-in |
| `--fail-fast` | — | — | Batch semantics. Default: run all listed flows sequentially, exit code = max(per-flow codes). `--fail-fast`: abort the batch after the first flow that exits non-zero |
| `--retry <RETRY>` | `1` | — | Per-flow retry count. Default 1 = one attempt only. `--retry 2` = up to 2 attempts per flow; if the first fails and the second succeeds, the flow's exit code is that of the second. Each attempt is recorded in `~/.local/share/smix/flow-attempts.json` with status + errorClass + wallMs + any `.ips` that appeared during the attempt (attribution vs whole-batch). `smix diagnostic dump` reads that file and surfaces the attribution table under a `recent flows` section |
| `--await-signal <AWAIT_SIGNAL>` | — | — | Append an implicit `expect.signal { regex }` step to the end of each flow. The step's own timeout applies (default 8000ms) |
| `--gate-signal <GATE_SIGNAL>` | — | — | Prepend an implicit `expect.signal { regex, timeoutMs }` step at the START of the flow, blocking until the regex is observed in the metro log tail. Symmetric to `--await-signal`. Needs a log source (`--metro-log-url`, `metroLog.url`, `--log-file` or `--app-log`). Useful when a visual/perf gate prelaunches the app and must wait for a bootstrap-ready signal before the flow starts |
| `--gate-signal-timeout-ms <GATE_SIGNAL_TIMEOUT_MS>` | `60000` | — | Timeout in ms for `--gate-signal`. Default 60000. Zero disables the timeout (waits forever) |
| `--expect-log-clean` | — | — | Append an implicit `expectLogClean` step to the end of each flow. Emits an ExpectationFailure if any non-allowlisted log entry has been observed during the run (allowlist from `.smix/config.yaml` `metroLog.allowlist`) |
| `--metro-log-url <METRO_LOG_URL>` | — | — | Metro log source URL, overrides `.smix/config.yaml` `metroLog.url`: `ws://127.0.0.1:8081/logs` for expo/metro, `file:///path/to/log`, or `-` (also `stdin://`) for the lines piped into this command |
| `--app-log` | — | — | Read the app's own log on the device as a signal source: the iOS unified log for the app's subsystem (its bundle id), or Android's logcat for the app's uid — live, from the start of the run, so `expect: { signal }` matches a line the app writes after the step begins. Needs `--device` |
| `--log-file <LOG_FILES>` | — | — | Tail this regular file as a signal source too (repeatable), beside the app's log and `--metro-log-url`: a dev server's log, say. Every source feeds the same `expect: { signal }` |
| `--fixture-registry <FIXTURE_REGISTRY>` | — | — | Path to a fixture registry JSON file. Enables the `- fixture: <id>` yaml verb |
| `--force-key-events` | — | — | Send `inputText` / `fill` characters only as key events. A named field is still looked for first, and one not on screen fails with nothing typed. On iOS the keys are sent even when the keyboard focus was not seen in the field: they can go to another field, old text may remain, and the result is then not verified. A hidden `<TextInput>` the a11y tree cannot see: on iOS tap it, then type with no selector. On Android the flag changes only how the characters are sent: text past plain ASCII and `method: setText` are refused |
| `--settle-max-ms <SETTLE_MAX_MS>` | — | — | Longest a tap, double tap or long press waits for its target to stop moving before failing (default 3000). A target still moving at the limit fails the step rather than being touched where it was |
| `--settle-frames <SETTLE_FRAMES>` | — | — | Readings in a row (100 ms apart) that must put the target in the same place before it is touched, counting the one it was found in (default 2). 1 touches it where it was first found |
| `--give-up-when-still-ms <GIVE_UP_WHEN_STILL_MS>` | — | — | End a wait for an element (`extendedWaitUntil`, `waitFor`) once the screen has not changed for this long and the element is still not on it, rather than running its whole timeout. A screen that does not move while the app waits on a server fails too, so set it above the longest such wait. Off when absent |
| `--no-fail-annotate` | — | — | Disable auto-annotate on `--debug-output` fail-PNG (default: annotate with a red circle + step summary text label at the top of the screenshot). Use when downstream tooling expects raw screenshot pixels |
| `--check` | — | — | Parse-only gate. Reads every listed flow yaml, resolves any `runFlow:` includes, and reports parse / include errors. Does not connect to a runner, does not need a simulator, and does not execute any step. Exit 0 on clean parse across every flow; non-zero on the first error, listing all remaining flows unparsed. Suitable for CI pre-flight.<br>Accepts `--dry-run` as an equivalent alias (idiomatic in most CLI tools). |

A step is one of 68 flow verbs; docs/ai-guide/02-yaml-reference.md lists them.

## Read the screen and answer its system popups (needs a runner)

### `smix tree`

Print the runner's current a11y tree. `--json` emits wire JSON; default emits an indented text outline

```text
smix tree [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--json` | — | — | Emit machine-readable JSON instead of the human outline |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--keyboard` | — | — | Print the software keyboard's keys.<br>They are collapsed by default: a key per letter plus `Next keyboard`, `Dictate`, shift and delete is around sixty nodes that are the same sixty on every screen of every app, and this output is read by an AI paying for each one. The keyboard node itself always prints, with the number of keys it holds — so nothing disappears without saying so. |
| `--reader <READER>` | `auto` | — | Which reader to ask: `auto` (default), `probe`, or `a11y`.<br>`auto` is what a flow does — the app's own semantics tree when it carries the probe, the accessibility projection otherwise — and it is what you want unless you are comparing the two. Naming one asks that one and fails if it cannot answer, rather than quietly handing back the other: a tool comparing two readers that is silently given the same tree twice reports perfect agreement.<br>One of `auto`, `probe`, `a11y` |

### `smix describe`

Print the runner's high-level ScreenDescription: the visible interactive elements aggregated from the current a11y tree

```text
smix describe [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--json` | — | — | Emit machine-readable JSON instead of the human outline |
| `--compact` | — | — | One line per element — role, name, id — without bounds |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |

### `smix system-popups`

Print the runner's current SpringBoard system-popup list

```text
smix system-popups [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--json` | — | — | Emit machine-readable JSON instead of the human outline |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |

### `smix system-popup-action`

Press a button on a SpringBoard system popup. Both ids come from `smix system-popups` output (popup `id` + one of its buttons' `id`). Errors when the popup or button no longer exists

```text
smix system-popup-action [OPTIONS] <POPUP_ID> <BUTTON_ID>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<POPUP_ID>` (required) | — | — | Which popup, as `smix system-popups` reports it |
| `<BUTTON_ID>` (required) | — | — | Which button on it, as that same listing reports it |
| `--timeout-ms <TIMEOUT_MS>` | `5000` | — | How long to look for what this acts on, in milliseconds, a look every 100 ms; it acts as soon as it is there. 0 looks once. Left out, it is looked for for 5 s |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

## Look for elements and act on them (needs a runner)

### `smix find`

Boolean existence probe (POST /find). Prints `exists=<bool>`. Same selector shorthand as `smix tap`

```text
smix find [OPTIONS] [SELECTOR]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SELECTOR>` | — | — | Which element to look for, in `<kind>:<value>` shorthand |
| `--ocr-locale <OCR_LOCALE>` | — | — | Which language to read an `ocrText:` selector in — `zh-Hans`, `ja`, `en`. Repeatable, best first. Left out, iOS reads the text as English; read in the wrong language it is misread, not refused. Android reads Latin script whatever is named, and refuses Chinese, Japanese, Korean, Russian, Arabic and the few others it knows to be in another script |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix wait-for`

Poll `/find` every 250ms until the selector resolves or `--timeout-ms` expires. Mirrors SDK `App::wait_for` semantics; useful in shell loops driving the runner from outside Rust

```text
smix wait-for [OPTIONS] <SELECTOR>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SELECTOR>` (required) | — | — | Which element to wait for, in `<kind>:<value>` shorthand |
| `--timeout-ms <TIMEOUT_MS>` | `5000` | — | How long to wait, in milliseconds |
| `--ocr-locale <OCR_LOCALE>` | — | — | Which language to read an `ocrText:` selector in — `zh-Hans`, `ja`, `en`. Repeatable, best first. Left out, iOS reads the text as English; read in the wrong language it is misread, not refused. Android reads Latin script whatever is named, and refuses Chinese, Japanese, Korean, Russian, Arabic and the few others it knows to be in another script |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--absent` | — | — | Wait until the element is gone, instead of until it appears.<br>Mirrors `smix_assert_not_visible`, which the MCP server has and the CLI did not — so a flow could wait for a spinner to show and not for it to disappear. |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix tap`

Host-resolve and dispatch a tap on the running runner. Reads `SMIX_RUNNER_PORT` env (default 22087). Selector shorthand: `id:<a11y-id>` / `text:<plain>` / `label:<acc-label>` / `role:<role>`

```text
smix tap [OPTIONS] <SELECTOR>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SELECTOR>` (required) | — | — | Selector in `<kind>:<value>` shorthand |
| `--ocr-locale <OCR_LOCALE>` | — | — | Which language to read an `ocrText:` selector in — `zh-Hans`, `ja`, `en`. Repeatable, best first. Left out, iOS reads the text as English; read in the wrong language it is misread, not refused. Android reads Latin script whatever is named, and refuses Chinese, Japanese, Korean, Russian, Arabic and the few others it knows to be in another script |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--then-screenshot <OUT>` | — | — | Write a frame to this path the moment the tap returns.<br>For UI that does not wait, like a control bar that hides after a few seconds: about 88 ms after the tap, against 325 ms for a second command.<br>A tap that fails writes nothing: a frame taken after a tap that did not land looks like evidence and is a picture of the screen nothing happened on. |
| `--timeout-ms <TIMEOUT_MS>` | — | — | How long to look for the element before tapping, in milliseconds; it taps as soon as the element is there. 0 looks once.<br>Left out, an element is looked for for 5 s whatever names it: an id, text, label, role, or `ocrText:`. A point is touched where it is and takes no timeout.<br>The bound covers finding the element and aiming at it again when it had moved, left or been covered by the touch; waiting for an element still moving to stop is not counted in it. |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix long-press`

Press and hold an element or a point: `smix long-press id:row`, `smix long-press point:50%,50% --duration-ms 1500` on a home screen

```text
smix long-press [OPTIONS] <TARGET>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<TARGET>` (required) | — | — | What to press, in `<kind>:<value>` shorthand, or `point:X%,Y%` for a place with nothing nameable, such as an empty spot on a home screen |
| `--duration-ms <DURATION_MS>` | `500` | — | How long the finger stays down, in milliseconds |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias in this machine's registry |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix fill`

Type text into the matched field. Equivalent to the flow yaml `inputText:` verb. Selector shorthand same as `smix tap`

```text
smix fill [OPTIONS] <SELECTOR>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SELECTOR>` (required) | — | — | Which field to type into. Use `<kind>:<value>` or `focused` |
| `--text <TEXT>` | — | — | The text to type |
| `--text-env <TEXT_ENV>` | — | — | The environment variable holding the text to type, so it is not on the command line |
| `--reads <TEXT>` | — | — | The text the field should read after typing, when it rewrites the input |
| `--reads-env <NAME>` | — | — | The environment variable holding the expected reading. The result shows lengths only |
| `--set-text` | — | — | Put the text in the field without the keyboard (Android: `ACTION_SET_TEXT`), so an input method that composes typed keys into Chinese, Japanese or Korean cannot change it. iOS refuses it. A flow spells it `method: setText` |
| `--force-key-events` | — | — | Type even where the keyboard focus is not seen in the field: on iOS the keys are then never held back for the focus, they can go to another field, and old text may remain. On Android it changes how the characters are sent and not whether the focus is checked |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix clear`

Empty the matched field, or the focused one, and read it back. Selector shorthand same as `smix fill`

```text
smix clear [OPTIONS] <SELECTOR>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SELECTOR>` (required) | — | — | Which field to empty. Use `<kind>:<value>` or `focused` |
| `--force-key-events` | — | — | Send the delete keys even where the keyboard focus is not seen in the field: on iOS they are then never held back for the focus, they can go to another field, and old text may remain. On Android it does not change whether the focus is checked |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix press-key`

Press a key by name: `return`, `delete`, `back`, `home`, `volume up`, maestro's `Enter` / `Backspace`, the arrows and the rest. Case, spaces, `_` and `-` do not matter; an unknown name is refused with the whole list. `back` is the flow's `back`: system back on Android, the navigation bar's back on iOS, and it fails when nothing went back.

On an iPhone or iPad tab, return and shift+tab are read until the focus moves; a focus that did not move is no failure of the key, whose effect is the app's, and the result says what stayed focused. A back whose runner saw no change until its deadline (`gaveUp`) cannot tell a press that went nowhere from nothing to go back to.

```text
smix press-key [OPTIONS] <KEY>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<KEY>` (required) | — | — | The key's name, read as a flow's `pressKey` reads it, or a key with modifiers held, as `shift+tab` or `cmd+a`. On an iOS simulator tab, escape, the arrows and every combination are hardware keys: connect a keyboard first with `smix sim settings --device <udid> hardware-keyboard=on` |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Not every use is read back; one that is not says verified: false: a device button, a key on Android and a key on a device whose runner reports no keyboard state leave nothing that can be read; on an iPhone or iPad the focused element is read before and after the key.

### `smix hide-keyboard`

Dismiss the soft keyboard if visible

```text
smix hide-keyboard [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix swipe`

Swipe once across the middle of the screen. `--direction` is the way the finger moves — `up` drags the content up, so what is below comes into view — as in a flow's `swipe: { direction }`. Direction: `up` / `down` / `left` / `right`.

`scroll` takes the same words with the other meaning: there the direction is which way to look for the element it stops at.

```text
smix swipe [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--direction <DIRECTION>` | — | — | The way the finger moves: `up` / `down` / `left` / `right`. Leave it out when giving `--from` and `--to` |
| `--from <FROM_POINT>` | — | — | Where the finger starts, as `X%,Y%` or `X,Y` in 0..1 — the authorised coordinate escape hatch (§9 #3), for screens with nothing nameable to swipe between. Requires `--to` |
| `--to <TO_POINT>` | — | — | Where the finger ends, same form as `--from` |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: a swipe names no target to read back.

### `smix scroll`

Swipe until the selector's target is wholly in view — the same loop `scrollUntilVisible` runs, with its defaults (100% visible, 20 s). Direction: `up` / `down` / `left` / `right`

```text
smix scroll [OPTIONS] --direction <DIRECTION> <SELECTOR>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SELECTOR>` (required) | — | — | Which element to bring into view, in `<kind>:<value>` shorthand. `ocrText:` works too: after each swipe the tree is read first, then OCR |
| `--direction <DIRECTION>` (required) | — | — | Which way to look for the element — `down` brings what is below into view, and the finger moves the other way. `swipe` reads the same words as the finger's own direction. `up` / `down` / `left` / `right` |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered. A registered device's own kind is read otherwise<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix drag`

Press, hold, move and lift as one touch: `smix drag id:widget point:50%,8%` carries a launcher widget to the Remove target. Each end is `<kind>:<value>` or `point:X%,Y%`

```text
smix drag [OPTIONS] <FROM> <TO>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<FROM>` (required) | — | — | Where the finger goes down: `<kind>:<value>` or `point:X%,Y%` |
| `<TO>` (required) | — | — | Where it lifts, same forms |
| `--hold-ms <HOLD_MS>` | `500` | — | How long the finger stays still before moving, in milliseconds. Long enough for an icon or widget to come loose; on an iOS home screen a hold past about 700 ms opens the icon's menu first, and the move then picks a menu item instead of carrying the icon |
| `--duration-ms <DURATION_MS>` | `800` | — | How long the move takes, in milliseconds |
| `--release-ms <RELEASE_MS>` | `300` | — | How long the finger rests at the end before lifting, in milliseconds, so a drop target such as "Remove" sees it |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias in this machine's registry |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: where a drop lands is the app's to decide.

### `smix pinch`

Pinch with two fingers about an element's centre or a point.

`smix pinch id:player --from 1 --to 3` zooms in threefold; `--from 3 --to 1` zooms back out. `point:50%,50%` pinches about a point, for a screen with nothing nameable there. `--pan 0,-0.2` drags both fingers a fifth of the screen up before they lift. A finger that would leave the screen is refused, never clipped.

```text
smix pinch [OPTIONS] <SELECTOR>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SELECTOR>` (required) | — | — | The element whose centre the fingers meet at, in `<kind>:<value>` shorthand, or `point:X%,Y%` |
| `--from <FROM>` | — | — | Zoom factor at the start. Pairs with `--to` |
| `--to <TO>` | — | — | Zoom factor at the end. The larger of the two puts the fingers 0.6 of the screen's shorter side apart |
| `--from-span <FROM_SPAN>` | — | — | Finger distance at the start, as a share of the screen's shorter side. Pairs with `--to-span`; instead of `--from`/`--to` |
| `--to-span <TO_SPAN>` | — | — | Finger distance at the end, same unit as `--from-span` |
| `--duration-ms <DURATION_MS>` | `500` | — | Length of the pinch, in milliseconds (50..=10000) |
| `--pan <PAN>` | — | — | Drag both fingers this far after the pinch, before lifting: `DX,DY` as shares of the screen (`0,-0.2` or `0%,-20%`) |
| `--pan-ms <PAN_MS>` | `300` | — | Length of the drag, in milliseconds |
| `--run-up <RUN_UP>` | `spread` | — | How the fingers reach the start before the counted pinch: `spread` (the default) comes down a few points inside the start and opens to it, which UIKit's recognizers and Android's ScaleGestureDetector need; `slide` comes down at the start's span and slides to it, for a recognizer that counts from the touch; `none` starts at once |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias in this machine's registry |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: a zoom level is the app's own state.

### `smix hover`

Rest a mouse pointer on an element, or take it off the app.

`smix hover id:row_settings` moves the pointer onto the element's centre with mouse events, which a desktop window's hover styles answer and a tap does not; `smix hover --away` takes it off the app, so nothing stays hovered. Android only: iOS refuses by name.

```text
smix hover [OPTIONS] [SELECTOR]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SELECTOR>` | — | — | The element to rest the pointer on, in `<kind>:<value>` shorthand |
| `--away` | — | — | Take the pointer off the app instead, so nothing in it stays hovered |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias in this machine's registry |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: no platform reports what is hovered.

### `smix rotate-crown`

Turn the Digital Crown of an Apple Watch or Apple Vision Pro: `smix rotate-crown 1` turns it once, `-0.5 --velocity 2` half back

```text
smix rotate-crown [OPTIONS] <ROTATIONS>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<ROTATIONS>` (required) | — | — | Turns of the crown: 1 is a full turn, negative turns back. A positive turn scrolls a list on towards its later rows |
| `--velocity <VELOCITY>` | — | — | Turns a second; XCTest's own speed when unset |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias in this machine's registry |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: a crown has no position to read.

### `smix window-size`

Resize the app's desktop window, then read its size back.

`smix window-size 839x768` sets the window in front (or `--app`'s) to 839 by 768 dp, caption bar included, and fails naming the size it reads back at when the app or the system keeps another. Android only: iOS refuses by name.

```text
smix window-size [OPTIONS] <SIZE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<SIZE>` (required) | — | — | Width by height in dp, caption bar included: `1024x768`; or a named size, `compact` (412x800), `medium` (700x800) or `expanded` (1024x768) |
| `--app <APP>` | — | — | The app whose window to resize; the app in front when left out |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias in this machine's registry |
| `--platform <PLATFORM>` | — | — | Which platform the device is, for a device this machine has not registered<br>One of `ios`, `android` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

## Write flows

### `smix migrate`

Static maestro → smix yaml codemod. Renames verbs to smix canonical form (tapOn → tap, extendedWaitUntil → expect + timeoutMs, retry.max → retry.maxRetries, etc.) and strips deprecated arg forms. Unknown verbs are preserved verbatim with a WARN line to stderr.

Modes: smix migrate                        — read stdin, write stdout smix migrate flow.yaml              — read file, write stdout smix migrate --in-place a.yaml ...  — rewrite files in place

Comments, copyright headers, and blank lines survive the rewrite byte-identical (the codemod is line-based; only the verb and argument-key portions of step lines are modified).

```text
smix migrate [OPTIONS] [PATHS]...
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<PATHS>` | — | — | One or more input yaml paths. When empty, reads from stdin |
| `--in-place` | — | — | Rewrite each input file in place. A parse failure on any one file leaves that file untouched; other files still get rewritten. Overall exit != 0 if any file failed. Not allowed when reading from stdin |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: a rewrite is checked by parsing it, not by reading a device.

### `smix annotate`

Annotate a PNG with circle / arrow / text / box / line primitives. Mini-DSL per annotation:

kind ',' key:value (',' key:value)*

Examples: smix annotate in.png out.png \\ --annotate "circle,at:100_100,color:red,radius:40" \\ --annotate "arrow,from:10_10,to:200_200,color:blue" \\ --annotate "text,at:50_50,content:hello,color:green,size:24" --font /path/to/font.ttf

```text
smix annotate [OPTIONS] <INPUT> <OUTPUT>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<INPUT>` (required) | — | — | Input PNG path |
| `<OUTPUT>` (required) | — | — | Output PNG path |
| `--annotate <ANNOTATIONS>` | — | — | One or more annotation specs (see mini-DSL above) |
| `--compression <COMPRESSION>` | `balanced` | — | PNG compression preset: `fast`, `balanced` (default), `aggressive` |
| `--font <FONT>` | — | — | TTF font path (required for text annotations) |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: writes a file; nothing on a device to read.

### `smix authoring capture-taps`

Capture the taps of a live session on a runner and generate a flow. Captures for `--duration-ms` while you drive the app, then generates from the captured IRAction. Android today (its runner emits IRAction directly)

```text
smix authoring capture-taps [OPTIONS] --output <OUTPUT>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `-o, --output <OUTPUT>` (required) | — | — | Output flow file |
| `--duration-ms <DURATION_MS>` | `10000` | — | Milliseconds to capture while you interact |
| `--format <FORMAT>` | `maestro` | — | Output format<br>One of `maestro`, `rust` |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the live runner on --device, its registered runnerPort, then the Android default (28080) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. The runner port is checked against this device |
| `--app <APP>` | `com.example` | — | App / bundle id embedded in the generated flow |
| `--test-fn-name <TEST_FN_NAME>` | `recorded` | — | Test fn name (rust format only) |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: writes a file.

### `smix authoring capture-tree`

Capture the current a11y tree JSON to a file for baseline use

```text
smix authoring capture-tree [OPTIONS] <OUTPUT>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<OUTPUT>` (required) | — | — | Output path for the JSON baseline |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner HTTP port |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: writes a file.

### `smix authoring diff-tree`

Diff the current sim a11y tree against a baseline JSON file and report structural differences. Exit code 0 = clean, exit code 1 = diff found

```text
smix authoring diff-tree [OPTIONS] <BASELINE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<BASELINE>` (required) | — | — | Baseline a11y tree JSON path |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner HTTP port |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix authoring generate`

Generate a flow (maestro yaml or rust test) from recorded IRAction JSON — the record -> generate glue. The input is the JSON any capture leg produces (iOS / Android / web), so a recording from any platform becomes a flow through the one platform-neutral generator

```text
smix authoring generate [OPTIONS] --output <OUTPUT> <INPUT>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<INPUT>` (required) | — | — | Recorded IRAction JSON file (a `Vec<IRAction>`) |
| `--format <FORMAT>` | `maestro` | — | Output format<br>One of `maestro`, `rust` |
| `-o, --output <OUTPUT>` (required) | — | — | Output flow file |
| `--app <APP>` | `com.example` | — | App / bundle id embedded in the generated flow |
| `--test-fn-name <TEST_FN_NAME>` | `recorded` | — | Test fn name (rust format only) |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: writes a file.

### `smix authoring propose`

Read a failed flow's on-disk bundle, ask a local `claude` to propose edits, and write the amended flow. Device-free: consumes a bundle already on disk (produce it with `smix run --debug-output <dir> --format json > <dir>/failure.json`); this subcommand does not run the flow itself

```text
smix authoring propose [OPTIONS] --bundle-dir <BUNDLE_DIR> --output <OUTPUT> <FLOW>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<FLOW>` (required) | — | — | The failed flow yaml |
| `--bundle-dir <BUNDLE_DIR>` (required) | — | — | The on-disk bundle dir (run-summary.json + failure.json + …) |
| `-o, --output <OUTPUT>` (required) | — | — | Output path for the amended flow yaml |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: writes a file.

### `smix authoring sample-tree`

Sample the a11y tree at `--interval-ms` for `--duration-ms`; write a yaml scaffold with assertVisible steps for stable-visible IDs

```text
smix authoring sample-tree [OPTIONS] <OUTPUT>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<OUTPUT>` (required) | — | — | Output yaml scaffold path |
| `--duration-ms <DURATION_MS>` | `10000` | — | How long to sample, in milliseconds |
| `--interval-ms <INTERVAL_MS>` | `500` | — | Sampling interval in milliseconds. Default 500 |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner HTTP port |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--app <APP>` | — | — | Bundle id to write into the recorded flow. Without it the scaffold names a placeholder, and a flow naming an app that does not exist fails at its first step — so a recording could not be run back without an edit |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

Nothing is read back, so the result says verified: false: writes a file.

### `smix authoring suggest`

Suggest selectors matching a partial spec against the current sim state. Runs against a live runner on `--runner-port`. Examples: smix authoring suggest 'id: qa-*' smix authoring suggest 'Sign In'

```text
smix authoring suggest [OPTIONS] <PARTIAL>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `<PARTIAL>` (required) | — | — | Partial selector spec |
| `--runner-port <PORT>` | — | `SMIX_RUNNER_PORT` | Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android) |
| `--device <DEVICE>` | — | — | Device UDID, or an alias / deviceName in the workspace's `.smix` registry. It finds the runner port that device is registered on, and — where a verb behaves differently by platform (fill, find, tap and the rest of the act surface) — reads the driver from the device's registered kind, so an Android device is driven through its own runner, not simctl |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

## Record

### `smix record start`

Start recording to a file

```text
smix record start [OPTIONS] --device <DEVICE> --output <OUTPUT>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to record, by UDID or registry alias |
| `--output <OUTPUT>` (required) | — | — | Where to write the mp4 |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix record status`

Whether this device is recording, and where it is writing

```text
smix record status [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to ask about, by UDID or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix record stop`

Stop the recording, letting it write its trailer

```text
smix record stop [OPTIONS] --device <DEVICE>
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--device <DEVICE>` (required) | — | — | Which device to stop recording, by UDID or registry alias |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

## Look into smix itself

### `smix bench`

Perf regression gate: measure the in-process corpus, compare against the committed baseline, and fail on a >5% slowdown or a metric that stopped being measured. The absolute `perf_gate` ceilings catch a spike; this catches slow drift under them

```text
smix bench [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--update-baseline` | — | — | Overwrite the committed baseline with this run's measurement instead of comparing against it |
| `--current-file <CURRENT_FILE>` | — | — | Read the "current" measurement from a JSON file instead of measuring. For tests and CI reproduction; skips the machine-sensitive measurement |
| `--baseline-file <BASELINE_FILE>` | — | — | Baseline JSON to compare against. Defaults to the committed `crates/smix-cli/bench/baseline.json` |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |

### `smix diagnostic dump`

Pretty-print the runner's runtime observability snapshot: recent subprocess argvs + exit codes + timings, open sessions, sim-health state, supervisor pid, uptime. Calls `POST /diagnostic/dump` on the runner. When the runner is too old to serve that route, falls back to the client-side ring buffer only

```text
smix diagnostic dump [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--json` | — | — | JSON output instead of the human table |
| `--metro-log <METRO_LOG>` | — | — | Path to an external metro log file. If set, the dump tails the last N lines of this file (see `--metro-log-tail-lines`) into a `metro log tail` section (and into `runner.metroLogTail` on the JSON payload). Covers the case where metro was started externally (e.g. redirected to a log file), which smix's own log-gate would otherwise skip |
| `--metro-log-tail-lines <METRO_LOG_TAIL_LINES>` | `200` | — | Number of trailing lines to read from `--metro-log`. Ignored when `--metro-log` is unset |
| `--runner-port <RUNNER_PORT>` | — | `SMIX_RUNNER_PORT` | The runner to ask, by its port |

### `smix diagnostic store`

Print everything smix has persisted, as JSON.

The state used to be JSON files you could `cat`; it is an embedded store now, and this is what keeps it as readable as it was. A value that is not valid JSON is shown as hex rather than stopping the dump — this is what you run when something is already wrong.

```text
smix diagnostic store [OPTIONS]
```

| Argument | Default | Environment | What it does |
|---|---|---|---|
| `--root <ROOT>` | `.smix` | — | Which store: the workspace's `.smix`, or another path |
| `--json` | — | — | Print one JSON object, `ok` among its fields, instead of text |
