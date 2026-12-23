# Capability matrix

<!-- written by `scripts/dev/the-reference-is-what-the-code-says.sh --write`; an edit by hand is undone -->

> What smix can do on each kind of device, from the tables the commands,
> the flow steps, the Rust SDK and the MCP tools refuse by. A refused cell
> names its rule; the sentence smix prints is under the table.

A cell says what the code does. It is not a record of a run on hardware.

The Swift, Kotlin and TypeScript bindings talk to a runner by its port and
do not read these tables: what such a call meets is the runner's own answer.
The MCP tools drive an iOS simulator, an Android emulator or an Android phone.

## Actions on a device

Rows are methods of `DeviceControl` in the Rust SDK. A dash under Command
means no `smix sim` command is that method alone.

| Method | Command | MCP tool | simulator | emulator | physical-ios | physical-android |
|---|---|---|---|---|---|---|
| `platform` | — | — | works | works | works | works |
| `as_ios_simctl` | — | — | works | works | works | works |
| `is_physical` | — | — | works | works | works | works |
| `authorization_device` | — | — | works | works | works | works |
| `allows` | — | — | works | works | works | works |
| `take_launched` | — | — | works | works | works | works |
| `launch` | `smix sim launch` | `smix_launch_app` | works | works | works | works |
| `launch_with_args` | — | — | works | works | works | works |
| `install` | `smix sim install` | — | works | works | works | works |
| `uninstall` | `smix sim uninstall` | — | works | works | works | works |
| `open_url` | `smix sim openurl` | `smix_open_url` | works | works | works | works |
| `terminate` | `smix sim terminate` | `smix_stop_app` | works | works | refused: `no-device-tool` | works |
| `send_push` | `smix sim push` | — | works | works | refused: `real-push-service-only` | refused: `real-push-service-only` |
| `screenshot` | `smix sim screenshot` | `smix_screenshot` | works | works | works | works |
| `capture_bgra` | — | — | works | works | refused: `no-device-tool` | works |
| `set_animations_quiet` | — | — | works | works | refused: `no-device-tool` | works |
| `pasteboard_set` | — | — | works | refused: `no-device-tool` | works | refused: `no-device-tool` |
| `pasteboard_get` | — | — | works | refused: `no-device-tool` | works | refused: `no-device-tool` |
| `add_media` | — | — | works | works | refused: `no-device-tool` | works |
| `location_set` | — | — | works | works | works | refused: `no-device-tool` |
| `location_start` | — | — | works | works | works | refused: `no-device-tool` |
| `location_clear` | — | — | works | works | works | refused: `no-device-tool` |
| `set_permission` | `smix sim permission` | — | works | works | refused: `no-device-tool` | works |
| `start_recording` | — | — | works | works | works | works |
| `stop_recording` | — | — | works | works | works | works |
| `recording_pid` | — | — | works | works | works | works |
| `reverse_port` | `smix sim reverse` | — | refused: `host-shared-network` | works | refused: `no-device-tool` | works |
| `reverse_port_remove` | — | — | refused: `host-shared-network` | works | refused: `no-device-tool` | works |
| `wake` | `smix sim wake` | — | refused: `simulator-never-sleeps` | works | refused: `no-device-tool` | works |
| `set_stay_awake` | `smix sim stay-awake` | — | refused: `simulator-never-sleeps` | works | refused: `no-device-tool` | works |
| `lay_for_orientation` | — | — | refused: `no-such-concept` | works | refused: `no-such-concept` | refused: `no-device-tool` |
| `frontmost_app` | `smix sim frontmost` | — | refused: `not-wired-yet` | works | refused: `not-wired-yet` | works |
| `crash_reports` | `smix sim crashes` | — | works | works | refused: `no-device-tool` | works |
| `keychain_reset` | `smix sim keychain-reset` | — | works | refused: `no-such-concept` | refused: `owner-device-data` | refused: `no-such-concept` |
| `privacy_reset_all` | — | — | works | works | refused: `owner-device-data` | works |
| `clear_app_sandbox` | `smix sim clear-data` | `smix_clear_app_data` | works | works | refused: `no-device-tool` | works |
| `user_defaults_delete` | — | — | works | refused: `no-such-concept` | refused: `no-device-tool` | refused: `no-such-concept` |

| Refused | On | Why | Instead |
|---|---|---|---|
| `terminate` | physical-ios | devicectl stops processes by pid and cannot find the pid of a running app from its bundle id | do it through the runner session, which behaves the same on a phone as on a simulator |
| `send_push` | physical-ios | a real push has to come from APNs; devicectl cannot inject one | send it through APNs, or use a simulator |
| `send_push` | physical-android | a handset takes its pushes from Google's service, and smix has no credentials for it | send it through Firebase Cloud Messaging, or use an emulator |
| `capture_bgra` | physical-ios | surface capture is a CoreSimulator facility with no device counterpart | do it through the runner session, which behaves the same on a phone as on a simulator |
| `set_animations_quiet` | physical-ios | devicectl has no verb for it, and it is a CoreSimulator facility with no counterpart on a device | do it by hand on the device, or use a simulator for the run that needs it set |
| `pasteboard_set` | emulator, physical-android | since Android 10 the clipboard is readable and writable only by the app in the foreground, and the test runner is not it | type the text into the field instead of pasting it |
| `pasteboard_get` | emulator, physical-android | since Android 10 the clipboard is readable and writable only by the app in the foreground, and the test runner is not it | assert on what the app renders instead of on the clipboard |
| `add_media` | physical-ios | devicectl has no verb for it, and it is a CoreSimulator facility with no counterpart on a device | put the file on the device by hand, or use a simulator |
| `location_set` | physical-android | the emulator console provides this and a handset does not | do it by hand on the device, or use a simulator for the run that needs it set |
| `location_start` | physical-android | the emulator console provides this and a handset does not | do it by hand on the device, or use a simulator for the run that needs it set |
| `location_clear` | physical-android | the emulator console provides this and a handset does not | do it by hand on the device, or use a simulator for the run that needs it set |
| `set_permission` | physical-ios | TCC grants on a device are the owner's, and devicectl has no equivalent of `simctl privacy` | grant it on the device the first time the app asks |
| `reverse_port` | simulator | a simulator shares this machine's network stack, so there is no channel to open | reach the service at 127.0.0.1:\<port> from inside the simulator — it is the same loopback this machine's service is bound to |
| `reverse_port` | physical-ios | Apple's USB channel carries host-to-device connections only, and exposes nothing in the other direction | bind the service to an address the phone can reach over the network and name that address in the app under test |
| `reverse_port_remove` | simulator | a simulator shares this machine's network stack, so there is no channel to open | reach the service at 127.0.0.1:\<port> from inside the simulator — it is the same loopback this machine's service is bound to |
| `reverse_port_remove` | physical-ios | Apple's USB channel carries host-to-device connections only, and exposes nothing in the other direction | bind the service to an address the phone can reach over the network and name that address in the app under test |
| `wake` | simulator | a simulator's screen is drawn by this machine and never sleeps | nothing needs doing — a simulator is always awake and stays that way |
| `wake` | physical-ios | devicectl can read a device's lock state but has no verb that changes it | press the side button, or check `xcrun devicectl device info lockState` to see where it stands |
| `set_stay_awake` | simulator | a simulator's screen is drawn by this machine and never sleeps | nothing needs doing — a simulator is always awake and stays that way |
| `set_stay_awake` | physical-ios | devicectl exposes no display or auto-lock setting | set Settings > Display & Brightness > Auto-Lock to Never on the device |
| `lay_for_orientation` | simulator | an Apple device's orientation is set by the runner, and there is no motion sensor to set from outside | `setOrientation` turns it through the runner, which is the whole of the turn here |
| `lay_for_orientation` | physical-ios | an Apple device's orientation is set by the runner, and there is no motion sensor to set from outside | turn the device by hand, or use an emulator, whose sensor smix lays through its console |
| `lay_for_orientation` | physical-android | the emulator console provides this and a handset does not | turn the device by hand, or use an emulator, whose sensor smix lays through its console |
| `frontmost_app` | simulator | simctl has no verb that reports which app is in front | ask the runner instead — `smix tree --device <udid>` names the app it read the screen from |
| `frontmost_app` | physical-ios | devicectl lists a device's processes but does not say which one is frontmost | ask the runner instead — `smix tree --device <udid>` names the app it read the screen from |
| `crash_reports` | physical-ios | crash reports stay on the device and devicectl has no verb that reads them (`sysdiagnose` gathers an archive, which is a different thing) | download them with Xcode's Window > Devices and Simulators |
| `keychain_reset` | emulator, physical-android | Android has no equivalent of this iOS facility | clear the app's data, which takes its credentials with it |
| `keychain_reset` | physical-ios | on a device this is the owner's own data, and Apple exposes no way to take it away from outside | sign out inside the app, or use a simulator |
| `privacy_reset_all` | physical-ios | on a device this is the owner's own data, and Apple exposes no way to take it away from outside | revoke the permissions in Settings, or use a simulator |
| `clear_app_sandbox` | physical-ios | devicectl can uninstall an app but cannot empty its container in place | uninstall and install again, which empties it |
| `user_defaults_delete` | emulator, physical-android | Android has no equivalent of this iOS facility | clear the app's data, which takes its preferences with it |
| `user_defaults_delete` | physical-ios | a device's defaults live inside the app container, which devicectl cannot write | uninstall and install again, which empties them |

## Commands on a device

Rows are what `smix sim` does to a device beside those methods.

| Row | Command | MCP tool | simulator | emulator | physical-ios | physical-android |
|---|---|---|---|---|---|---|
| `power_on` | `smix sim boot` | — | works | works | refused: `owner-device-power` | refused: `owner-device-power` |
| `power_off` | `smix sim shutdown` | — | works | works | refused: `owner-device-power` | refused: `owner-device-power` |
| `erase` | `smix sim erase` | — | works | refused: `not-wired-yet` | refused: `owner-device-power` | refused: `owner-device-power` |
| `delete` | `smix sim delete` | — | works | works | refused: `owner-device-power` | refused: `owner-device-power` |
| `repair_posterboard` | `smix sim repair` | — | works | refused: `no-such-concept` | refused: `no-device-tool` | refused: `no-such-concept` |
| `set_posture` | `smix sim posture` | — | works | refused: `not-wired-yet` | refused: `no-device-tool` | refused: `no-device-tool` |
| `lock` | `smix sim lock` | — | works | works | refused: `owner-device-state` | refused: `owner-device-state` |
| `notifications` | `smix sim notification list` | — | works | works | refused: `owner-device-state` | refused: `owner-device-state` |
| `open_notification` | `smix sim notification tap` | — | works | works | refused: `owner-device-state` | refused: `owner-device-state` |
| `turn` | `smix sim orientation` | — | works | works | refused: `unverified-on-device` | refused: `unverified-on-device` |
| `accessibility` | `smix sim accessibility` | — | works | works | refused: `owner-device-state` | refused: `owner-device-state` |
| `settings` | `smix sim settings`, `smix sim locale` | — | works | works | refused: `owner-device-state` | refused: `owner-device-state` |
| `navigation` | `smix sim navigation` | — | refused: `no-such-concept` | works | refused: `no-such-concept` | refused: `owner-device-state` |
| `split_screen` | `smix sim split` | — | refused: `no-such-concept` | works | refused: `no-such-concept` | refused: `owner-device-state` |
| `hardware_keyboard` | `smix sim keyboard` | — | works | refused: `not-wired-yet` | refused: `no-device-tool` | refused: `no-device-tool` |
| `app_log` | `smix sim log` | — | refused: `not-wired-yet` | works | refused: `no-device-tool` | works |
| `exec` | `smix sim exec` | — | works | refused: `simctl-only` | refused: `simctl-only` | refused: `simctl-only` |

| Refused | On | Why | Instead |
|---|---|---|---|
| `power_on` | physical-ios, physical-android | whether a physical device is on is its owner's to decide | press its power button, or use a simulator or an emulator |
| `power_off` | physical-ios, physical-android | whether a physical device is on is its owner's to decide | press its power button, or use a simulator or an emulator |
| `erase` | emulator | smix erases a simulator through simctl, and is not wired to wipe an emulator's data | wipe it in Android Studio's Device Manager; one `smix sim create` made can be shut down, deleted with `smix sim delete` and made again |
| `erase` | physical-ios, physical-android | erasing a physical device takes everything its owner has on it | take the app's own data away with `smix sim uninstall`, or use a simulator |
| `delete` | physical-ios, physical-android | a physical device is not something smix makes or removes | take it off this machine's list with `smix sim unregister` |
| `repair_posterboard` | emulator, physical-android | PosterBoard is iOS's wallpaper process, and Android has none | nothing needs repairing on an Android device |
| `repair_posterboard` | physical-ios | smix rebuilds the store in a simulator's data folder on this Mac, and a physical device keeps its own out of reach | choose the wallpaper again in Settings on the device |
| `set_posture` | emulator | smix folds a foldable simulator through CoreSimulator, and is not wired to an emulator's hinge | fold it with the emulator's own controls |
| `set_posture` | physical-ios, physical-android | a physical device is folded by hand, and smix has no path to its hinge | fold the device by hand, or use a foldable simulator (iPhone Duo) |
| `lock` | physical-ios, physical-android | this is state of the whole device, and on a physical one that is its owner's | do it by hand on the device, or use a simulator or an emulator |
| `notifications` | physical-ios, physical-android | the notifications of a physical device are its owner's | look at them on the device, or use a simulator or an emulator |
| `open_notification` | physical-ios, physical-android | the notifications of a physical device are its owner's | look at them on the device, or use a simulator or an emulator |
| `turn` | physical-ios, physical-android | turning a physical device goes through its runner, and smix has not checked such a turn on one | turn the device by hand, or use a simulator or an emulator |
| `accessibility` | physical-ios, physical-android | this is state of the whole device, and on a physical one that is its owner's | do it by hand on the device, or use a simulator or an emulator |
| `settings` | physical-ios, physical-android | this is state of the whole device, and on a physical one that is its owner's | do it by hand on the device, or use a simulator or an emulator |
| `navigation` | simulator, physical-ios | iOS has one way of moving between apps, and no three-button navigation to switch to | leave this out for an iOS device |
| `navigation` | physical-android | this is state of the whole device, and on a physical one that is its owner's | do it by hand on the device, or use a simulator or an emulator |
| `split_screen` | simulator, physical-ios | iOS has no split screen that can be asked for from outside the device | arrange the windows with gestures in the flow, or use an emulator |
| `split_screen` | physical-android | this is state of the whole device, and on a physical one that is its owner's | do it by hand on the device, or use a simulator or an emulator |
| `hardware_keyboard` | emulator | smix presses keys on a simulator's hardware keyboard through CoreSimulator, and this command is not wired to an emulator's | send the keys the runner has with `smix press-key <key> --device <device>` |
| `hardware_keyboard` | physical-ios, physical-android | a physical device's hardware keyboard is one somebody connects; nothing on this machine presses its keys | send the keys the runner has with `smix press-key <key> --device <device>` |
| `app_log` | simulator | `sim log` reads Android's logcat, and a simulator's log is the unified log, which this command is not wired to | read it with `xcrun simctl spawn <udid> log stream --predicate 'subsystem == "<bundle id>"'` |
| `app_log` | physical-ios | smix reads an iOS log only through `simctl spawn <udid> log stream`, a CoreSimulator facility, and devicectl has no verb that reads a device's log: `device process launch --console` relays only the output of an app it launches, and `device sysdiagnose` gathers an archive | read the device's log in Console.app on this Mac, with the device chosen in its sidebar |
| `exec` | emulator, physical-ios, physical-android | this hands its arguments to `xcrun simctl`, which knows simulators and nothing else | run the platform's own tool: `adb -s <serial>` for Android, `xcrun devicectl` for a physical iPhone or iPad |

## The runner's commands

Rows are the commands that bring a runner up, keep it or take it away. Given
a port and no device, `runner down`, `runner cycle` and `runner supervise`
act on the iOS runner recorded there.

| Row | Command | MCP tool | simulator | emulator | physical-ios | physical-android |
|---|---|---|---|---|---|---|
| `runner_up` | `smix runner up` | `smix_use` | works | works | works | works |
| `runner_down` | `smix runner down` | `smix_release` | works | works | works | works |
| `runner_cycle` | `smix runner cycle` | — | works | refused: `not-wired-yet` | works | refused: `not-wired-yet` |
| `runner_supervise` | `smix runner supervise` | — | works | refused: `not-wired-yet` | works | refused: `not-wired-yet` |
| `runner_uninstall` | `smix runner uninstall` | — | refused: `not-wired-yet` | works | refused: `not-wired-yet` | works |
| `runner_forward` | `smix runner forward` | — | refused: `host-shared-network` | refused: `another-command-does-it` | works | refused: `another-command-does-it` |
| `capsule_up` | `smix capsule up` | — | works | refused: `another-command-does-it` | refused: `owner-device-power` | refused: `owner-device-power` |
| `capsule_down` | `smix capsule down` | — | works | refused: `another-command-does-it` | refused: `another-command-does-it` | refused: `another-command-does-it` |

| Refused | On | Why | Instead |
|---|---|---|---|
| `runner_cycle` | emulator, physical-android | cycling restarts the xcodebuild test host, and the Android runner is an instrumentation smix is not wired to restart in place | `smix runner down --device <serial>`, then `smix runner up --device <serial> --platform android` |
| `runner_supervise` | emulator, physical-android | cycling restarts the xcodebuild test host, and the Android runner is an instrumentation smix is not wired to restart in place | `smix runner down --device <serial>`, then `smix runner up --device <serial> --platform android` |
| `runner_uninstall` | simulator, physical-ios | the iOS runner is installed by xcodebuild when it is brought up, and smix is not wired to take it off | `smix runner down --device <device>` stops it, and `smix sim uninstall --device <device> --app <ID>` removes it, once for each of its two apps: `dev.smix.SmixRunner` and `dev.smix.SmixRunnerUITests.xctrunner`, or the same under the prefix it was built with |
| `runner_forward` | simulator | a simulator shares this machine's loopback, so its runner's port is already on 127.0.0.1 | reach the runner on the port `smix runner up` printed |
| `runner_forward` | emulator, physical-android | `smix runner up` forwards the port over adb itself | bring the runner up; the forward stays for as long as it does |
| `capsule_up` | emulator | a capsule is a boot without a window plus a runner, and an emulator gets the two from two commands | `smix sim boot --device <device>`, then `smix runner up --device <device> --platform android` |
| `capsule_up` | physical-ios | a capsule begins by booting the device, and a phone's power is its owner's | `smix runner up --device <device> --app <BUNDLE-ID>` |
| `capsule_up` | physical-android | a capsule begins by booting the device, and a phone's power is its owner's | `smix runner up --device <device> --platform android` |
| `capsule_down` | emulator, physical-ios, physical-android | a capsule is brought up on a simulator alone, so there is none on this device to take down | `smix runner down --device <device>` |

## Verbs by operating system

Rows are methods of `Driver` in the Rust SDK that some system refuses or
carries out in its own way. These cells were read from the source of the
runners and drivers; they are not measured on a device. `unknown` means
nobody has established it. A dash under Command means no command is that
verb alone.

| Method | Command | MCP tool | ios | android | tvos | watchos | visionos |
|---|---|---|---|---|---|---|---|
| `rotate_crown` | `smix rotate-crown` | — | refused: `unsupported-on-platform` | refused: `unsupported-on-platform` | refused: `unsupported-on-platform` | works | unknown |
| `mouse` | `smix hover` | — | refused: `unsupported-on-platform` | works | refused: `unsupported-on-platform` | refused: `unsupported-on-platform` | unknown |
| `set_window_size` | `smix window-size` | — | refused: `unsupported-on-platform` | works | refused: `unsupported-on-platform` | refused: `unsupported-on-platform` | unknown |
| `window_bounds` | `smix sim screenshot --window` | — | refused: `unsupported-on-platform` | works | refused: `unsupported-on-platform` | refused: `unsupported-on-platform` | unknown |
| `set_text` | `smix fill --set-text` | — | refused: `unsupported-on-platform` | works | refused: `unsupported-on-platform` | refused: `unsupported-on-platform` | unknown |
| `press_key_combo` | `smix press-key` | `smix_press_key` | works on a simulator with `smix sim settings hardware-keyboard=on` | works | refused: `unsupported-on-platform` | refused: `unsupported-on-platform` | unknown |
| `drag` | `smix drag` | `smix_drag` | works | works | refused: `unsupported-on-platform` | works | unknown |
| `double_tap_at_norm_coord` | — | — | works | works | works | works | unknown |
| `long_press_at_norm_coord` | `smix long-press` | `smix_long_press` | works | works | works | works | unknown |
| `swipe_once` | — | — | works | works | works | works | unknown |
| `swipe_at_norm_coord` | `smix swipe` | `smix_swipe` | works | works | refused: `unsupported-on-platform` | works | unknown |
| `find_text_by_ocr` | — | — | works | works | works | refused: `unsupported-on-platform` | unknown |

| Refused | On | Why | Instead |
|---|---|---|---|
| `rotate_crown` | ios, android, tvos | rotateCrown is refused here: only an Apple Watch or an Apple Vision Pro has a Digital Crown, and this device is neither | scroll with `scroll` or `scrollUntilVisible` |
| `mouse` | ios, tvos, watchos | a mouse pointer is moved on Android only: XCUITest on an Apple device has no pointer to hover, click or drag with | touch the element with `tapOn`, `longPressOn` or `drag`, or run the step on Android |
| `set_window_size` | ios, tvos, watchos | an app's window is resized on Android only (a desktop window): XCUITest on an Apple device has no call that sizes an app's window | run on a device of the size wanted, or on Android with desktop windows |
| `window_bounds` | ios, tvos, watchos | a screenshot of an app's own window is Android-only (a desktop window): on an Apple device the runner reads no window of an app's own | take the whole screen |
| `set_text` | ios, tvos, watchos | a field's text is set without the keyboard on Android only: XCUITest on an Apple device enters text by typing it | use inputText without `method: setText` |
| `press_key_combo` | tvos, watchos | there is no hardware keyboard to press a key combination on | press the keys the device has one at a time with `pressKey` |
| `drag` | tvos | drag is refused on an Apple TV (tvOS): a television has no touch screen, so there is no finger to hold down and nothing was sent in its place | the remote's arrow keys move the focus |
| `swipe_at_norm_coord` | tvos | swipe is refused on an Apple TV (tvOS): a television has no touch screen, so there is no finger to move and nothing was sent in its place | the remote's arrow keys move the focus |
| `find_text_by_ocr` | watchos | text is not read from the pixels on an Apple Watch: watchOS has no text recognition | name the element by id, text or label |
