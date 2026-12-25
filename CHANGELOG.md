# Changelog

All notable changes to the `smix` workspace are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) at the wire, ABI, and CLI surface.

## [27.0.0] — unreleased

### Breaking

- **`optional: true` on a tap skips whatever could not be touched, and only
  that.** 26 skipped an element that was not there and failed one that was
  covered, still moving, or on Android off the screen. All are skipped now,
  in every form of `tapOn`, a fallback chain and `dispatch:` included; a tap
  with `dispatch:` that is not optional still presses a moving element once
  its time is up, and a covered one except with `xcui` on iOS. A layer of a
  fallback chain that is moving, or on Android off the screen, counts as not
  there for that pass; it ended the chain. See
  [the migration page](docs/migrating-to-27.md#an-optional-tap-skips-whatever-it-could-not-touch).
- **On Android a screen that did not hold the app is no longer taken for an
  element that is not there.** Every tap, double tap and long press that ends
  on one fails `SCREEN_NOT_READ`, or `APP_NOT_IN_FOREGROUND` when the screen
  held another app, where it said `ELEMENT_NOT_FOUND`: `tapOn`, `doubleTapOn`,
  `longPressOn` and `repeatTap` in a flow, optional or not, `smix tap`, the MCP
  tools that tap, and `App::tap`, `App::tap_burst` and their siblings in the
  SDKs.
- **A tap by id that its runner could not carry out fails `DRIVER_ERROR`**:
  the runner could not look, could not work out where to press, or its press
  failed. It said `ELEMENT_NOT_FOUND`, so an `optional` tap that had perhaps
  been pressed was skipped. The `/tap-by-id` answer says which in a new
  optional field, `failed`. `POST /tap`, which `dispatch: daemonProxy` uses,
  answers a touch that failed `409 touch_failed` and a look that failed
  `503 look_failed`, and the host sends no second touch after an answer that
  leaves open whether the first went in.
- **A double tap and a long press wait for their element to stop moving**, as
  a tap does. The place was read once and no one looked whether the element
  still stood there, so one sliding in could be touched beside; 26 did so too.
- **`doubleTapOn` and `longPressOn` walk a `fallback:` chain layer by layer**,
  as `tapOn` does, a `point` or `ocrText` layer included.
- **`captureDuring:` refuses `ocrText` and `anchored`**, on their own or as a
  layer of a chain, when the flow is read. Its frames are placed against the
  pressed element, and these name none; they failed when the step ran.
- **`RunStepReport::Skipped` has a field more, `untouched`**, and
  `ExpectationFailure` one of the same name; `DoubleTapOnArgs` and
  `LongPressOnArgs` have `optional`. Code that builds these sets them.
- **The methods of `AppLike` for a double tap, a repeated tap, a long press and
  a tap by mode take `look_for`**, how long the element is looked for, as `tap`
  does; and `TapOnArgs`, `DoubleTapOnArgs`, `RepeatTapArgs` and
  `LongPressOnArgs` have a field more, `timeout_ms`. Code that implements the
  trait or builds these sets them; `None` is the usual 5 s.
- **A capsule ends what it started and nothing else.** `smix capsule
  up` refuses, exit 1, while a runner that no capsule of this smix has is
  running on the simulator, one from `smix runner up` included; it took that
  runner over before. `smix capsule down` refuses when the runner there is not
  its capsule's, and leaves a simulator on that was on before `capsule up`, or
  that was turned on again since; it shut down one that smix had booted.
  Both refusals say whose runner it is.
- **`--platform` beside a device of the other platform is a usage error**
  (exit 2) for `smix runner up`, `down`, `cycle` and `uninstall`. They went by
  the option and looked for the wrong runner. Leave it out: the device says
  which runner it has. `smix runner cycle --platform android` with no device
  is exit 2 too; it was exit 1.
- **`RefusalRule` has a value more, `AnotherCommandDoesIt`**
  (`another-command-does-it`). A `match` over the rules needs an arm for it.
- **`smix_capsule::budget::Running` has a field more, `serial_known`.** It is
  false for an emulator whose command line names no port; its `id` is then
  `avd:<name>`. Code that builds a `Running` sets it.
- **`smix run` drives no iPhone that is not registered.** 26 drove one when a
  runner answered on its port. The run ends with exit 1 and `NOT_REGISTERED`
  before its first request. Register the phone once with `smix sim register
  <name> --device <UDID> --kind physical-ios`, if its owner agrees.
- **On Android a node that is not a text field carries its
  `stateDescription` as `value`, and a `text` selector matches it.** Neither
  reader of the tree carried it. `text: "On"` can now match a switch, and
  `assertNotVisible: "On"` can fail on one: name the element by `id:`, or
  give the selector `role:` or a spatial modifier. An element with no label
  and no text is listed by its state in `smix describe` and in a failure. A
  text field, an empty or disabled one too, does not carry its state, with
  one exception: without the probe, a read-only or disabled Compose field
  that has a role of its own, as a drop-down does, is no field to
  accessibility, and says "Empty" while it holds nothing and has no label,
  description or placeholder text. An app that carries the probe has to be
  rebuilt with the 27 probe. `smix authoring diff-tree` reports drift against a
  baseline saved with 26, since an element's content can be its state and a
  Compose field's key is now `TextField#id`: save the baseline again. `smix
  authoring suggest` can offer a state as a `text:` selector, and for
  `--give-up-when-still-ms` a state that changes is a screen that moves.
- **Words OCR reads in two places are on the screen, and a tap on them is
  refused.** On iOS they were answered as not there; on Android a tap
  touched the first line that contained them, "Don't Allow" for "Allow". On
  both, lines that read exactly the words now count first, an assertion, a
  condition, a wait and `smix find` see words read several times, and an act
  that needs one place fails with `AMBIGUOUS`, naming how many and where. In
  Rust, `find_text_by_ocr` and `App::find_by_text_ocr` return `OcrRead`.
- **`smix-maestro test` runs nothing.** The binary was a second name for `smix
  run`. It exits 2 and names the `smix run` spelling of each option and
  variable it was given, and 28 drops it. `smix run` takes everything it took,
  `--udid` as `--device` and `--bundle-id` as `--app`.
- **A `drag` on an Apple TV is refused by name.** The runner sent a touch to
  a device with no touch screen and answered that it went in, so the step
  passed whatever it did. `drag` in a flow, `smix drag`, `smix_drag` and
  `App::drag` now fail as a swipe does there; use the remote's arrow keys.
- **A verb a device's system cannot do is refused in one sentence.**
  `rotateCrown`, the mouse steps, `setWindowSize`, a window's screenshot,
  `method: setText` and `ocrText` on a system without them say the platform
  table's sentence, with what to do instead in the hint, whether the host or
  the runner refused; the runner's own words follow in the hint. A script
  that matched the 26 sentences has to match the new ones.
- **Seven methods of the Rust trait `Driver` have no default.**
  `double_tap_at_norm_coord`, `long_press_at_norm_coord`, `drag`, `mouse`,
  `set_window_size`, `window_bounds` and `press_key_combo` refused where an
  implementor left them out; now an implementor writes them.
- **`setOrientation` on a physical device is refused before anything is
  sent.** The flow step went to the phone's runner in 26 while `smix sim
  orientation` refused; both now refuse a physical iPhone, iPad or Android
  device in the same words, since smix has not checked a turn on one. The
  step fails with cause `flow`; `App::set_orientation` returns that failure.
- **`sendPush` on a physical Android device is refused.** The flow step
  broadcast `dev.smix.PUSH` to the app while `smix sim push` refused the
  same phone. Both now refuse from one cell of the platform table: that
  broadcast is no push from a service. The migration page says what to do
  instead.
- **A name that was never set reads as undefined in `${…}`, not as an
  error.** `output.missing` and an undeclared bare `NAME` stopped the flow
  with `undefined variable`, also in `when: { true: … }`, where the guide's
  own example names one. As in maestro they are now false alone, equal to no
  string, number or boolean, and take the default in `${NAME || 'd'}`. That
  holds in `runFlow` and `runScript` `when`, both forms of `repeat.while`
  and `assertTrue`, which fails with `ASSERTION_FAILED`, cause `flow`, and
  names the variable. Unlike maestro, a text that comes to undefined still fails the
  step with `DRIVER_ERROR` and names the variable, and a step whose
  expression met such a name says so once: on stderr, and in the `warnings`
  of `--json`.
- **`SimctlClient::delete_app_defaults` is gone.** It deleted the
  preferences under the bundle's name, where a simulator keeps none of an
  installed app's. `clear_app_sandbox` deletes them.
- **`Availability::RefusedByName` has a third field, `rule`.** It is a
  `RefusalRule` (`owner-device-state`, `no-device-tool`, `not-wired-yet`
  and ten more), the kind of refusal the sentence is. A `match` that names
  `why` and `instead` alone needs `..`.
- **An iOS tap by identifier waits for its element to become hittable,
  and fails with `NOT_VISIBLE` when it does not.** A `tapOn` with
  `dispatch: xcui`, the Swift and TypeScript SDKs' `tap` and `fill`, and the
  Rust SDK's `tap_xcui` sent one `/tap-by-id`, and the runner answered
  `ok: false` at once when it found the element and no touch reached it,
  for example a button still sliding in: measured on a simulator, the
  answer came after 12 ms of a 5000 ms timeout and nothing was pressed. The
  host read it as `ELEMENT_NOT_FOUND` with a hint to check the spelling of
  the id. Now the runner looks again until the timeout, by the same rule as
  every other look: a look that begins at or after the timeout is the last,
  and a timeout of zero is one look. A control that is never hittable is
  never touched. The `/tap-by-id` answer gains an optional `seen` on
  `ok: false`: `nothing` when the last look was read and found nothing,
  `not-hittable` when it found the element and no touch reached it, and no
  key when the runner did not say what the last look saw (an exception, a
  request without `lookBoundMs` whose look found nothing, or a failure after
  the element was reached). The hosts read
  `not-hittable` as `NOT_VISIBLE`, with the message `tap_by_id: saw
  id="<id>", not hittable after <ms> ms`, and the scroll rounds when the
  runner swiped. The Rust `TapByIdAnswer` has the new field `seen` and the
  new enum `TapByIdSeen`. `BindingDriver::tap_by_id` returns a
  `BindingFailure` instead of a `RunnerTransportError`, and fails with
  `NOT_VISIBLE` for that case; the Swift and Kotlin `SmixSession.tapById`
  and the Node `SmixNodeDriver.tapById` fail with that code where they
  answered `false`. A runner older than 27 sends no `seen`, and its failed
  taps stay `ELEMENT_NOT_FOUND` in the CLI and the Rust drivers, and `false`
  from the bindings. Past the timeout
  the iOS runner goes on for at most 14098 ms before it presses: it reads
  the time left between every two XCUITest calls (the four reads of the
  screen's layout before the press count as one) and directly before the
  press, and past it presses nothing and answers `timeRanOut: true` with
  what its last read look saw, so the host is never left to give up on a
  runner that may still press. The host says the time ran out in the
  message and the hint asks for a longer timeout: `NOT_VISIBLE` when the
  element was seen, `ELEMENT_NOT_FOUND` when the last read look found
  nothing (the bindings answer `false`), and `SCREEN_NOT_READ` when no look
  was read, which the bindings and both SDKs throw rather than answer
  `false`. The Android runner reads the time left against its own route
  limit directly before its accessibility click and before its touch;
  past it it presses nothing and answers `seen: "not-hittable"` with
  `timeRanOut: true`, which every host reads as `NOT_VISIBLE`. The number is `IOS_TAP_BY_ID_PAST_BOUND_MS` in
  `smix_runner_client::route_limits`, and the host's wait keeps
  `IOS_TAP_BY_ID_PRESS_ROOM_MS` beyond it for the press.

- **An absence check on Android passes only on a screen that holds the
  app.** For a moment after a launch or an activity change the tree can
  hold no window of the app, only the status bar, and `assertNotVisible`,
  `smix wait-for --absent` and every other absence check passed on it
  while the element was on screen. Now a look whose tree has no
  application window, or an application window the runner could not read,
  is no answer: the check looks again and fails with the new code
  `SCREEN_NOT_READ` when its last look did not read the app (a watch:
  when none did). `when:` and `while:` conditions, `visible` and
  `notVisible` alike, look again for up to 3 s rather than take or skip a
  branch. `smix find` and the MCP `smix_find` do the same and can now fail
  with `SCREEN_NOT_READ` where they answered `false`, and so can the Rust
  SDK's `App::find`, `find_one`, `find_all` and `find_norm_coord` where they
  answered `false`, `None` or an empty list; `App::assert_enabled` fails
  with it rather than `ELEMENT_NOT_FOUND`. A look that read the app answers
  at once, as before. `neverVisible` and `stays` (`visible`,
  `notVisible`, `shown`) do not count such a look. An action with
  `until: { notVisible }` whose last look was not read fails with
  `SCREEN_NOT_READ` and says so. `optional: true` does not skip the code.
  `smix wait-for --absent --json` carries `applicationWindows` and
  `unreadLooks`, and a failure carries `unreadLooks`; `smix tree` says on its first
  line when the tree had no application window, and `tree --json` carries
  `applicationWindows`. The SDKs' `toHaveCount(0)` asks the new binding
  export `screen_unread`; in TypeScript an `App` given its own `resolver`
  and `labelsResolver` and no `screenReading` loads the
  `@goliapkg/smix-node` addon for it on its first count of zero, and only
  then. The Android runner reports
  `unreadableApplicationWindows` on the `/tree` root. On iOS nothing
  changes: an absence check after the app was stopped fails with
  `APP_NOT_IN_FOREGROUND` or `APP_NOT_RUNNING`, as before.

- **A flow, or the SDK, that clears an app on a physical device needs
  `smix sim allow-destructive` first, as `sim uninstall` and `sim clear-data`
  do.** `clearState` on a registered phone ran `pm clear`, and a forced
  reinstall uninstalled the app, with no consent asked. Now `launchApp` with
  `clearState` or `clearKeychain`, `clearState`, `clearKeychain`,
  `clearAppData`, `clearUserDefaults` and `resetAppData` are refused on an
  iPhone and on an Android phone without it. `smix run` refuses before the
  first step of the first flow, exit 1 and `cause: flow`, and names every step
  that needs the consent, those that change the phone's own state included;
  a step only the run can decide on is refused when it is reached, before the
  app is stopped. The consent is read from the registry when the action
  happens, so one taken back stops the next action of a run that is going, and
  a registry that cannot be read refuses with `cause: host`. The refusal names
  what was refused. Simulators and emulators are not asked about. Rust API:
  `smix_sdk::App` asks whatever control it is given;
  `UserStateGuard::new(inner, device, opted_in)` is `new(inner)`, with
  `reading(inner, read)` for a consent kept elsewhere; `DeviceControl` gains
  the required `is_physical` and the provided `allows`; `DeviceControlError`
  gains `OptInMissing` and `OptInUnread`, and the refusal of a clipboard,
  location, media or animation change is `cause: flow` in place of `unknown`.
- **Rust: `smix_adapter_maestro::AppLike` has a new required method,
  `reset_app_data_at`,** which opens the URL an app wipes its own data on. A
  backend that can reach a physical device asks for its opt-in first; one that
  cannot opens the URL.
- **A device named while the machine's registry does not open is
  `cause: host` in place of `flow`.** The failure names the registry file and
  why it could not be read, where it said the device was not registered.
- **Destructive actions on a physical device are allowed only by `smix sim
  allow-destructive` run on this machine, and for the phone under all its
  names.** An opt-in that only a checkout's old `.smix` book has does not count,
  and `smix lease migrate` does not carry it over: the phone is recorded as
  refused, and the text, `--dry-run` and `--json` (`optInsNotCarried`) name the
  alias, the book and the command that allows it here. A script that relied on
  such an opt-in exits 1 now and needs one `allow-destructive` per phone.
  Before, a phone that had been revoked and unregistered was opened again by the
  next migration. An opt-in in the `sims.json` beside the registry in use,
  which `SMIX_SIMS_JSON` may name, is not taken over either, and that refusal
  names the file and the command. Aliases of one phone that disagree read as
  refused, until the phone is allowed again by any of them. Phones the registry
  already allows stay allowed, including those an earlier migration copied:
  look at `smix sim list --registered` once and revoke what should not be open.
  An older smix on the same machine still copies them.
- **`smix lease migrate` changes no opt-in this machine recorded.** Where a book
  refuses a phone the machine allows, it narrowed the machine's answer under
  that alias; now the phone stays allowed here, and the text, `--dry-run` and
  `--json` (`refusalsNotCarried`) name the device, the book and the command that
  refuses it here. The book still stops commands run in its own checkout.
- **Rust: the opt-in is read through `MergedRegistry::consent`,** which answers
  for the device (`Consent::{Allowed, Refused, Unregistered}`, with a `Refusal`
  that says why). `RegisteredSim::destructive_opt_in` is a `RowOptIn`, which no
  other crate can read or set; `SimRegistry::register` records no opt-in it is
  handed. `MergedRegistry` has private fields, so it is built by `open_all`,
  `open_books`, `of_machine` or `default()`. `MigrationReport` gains
  `opt_ins_left` and `refusals_left` and its `narrowed` is never a phone's.
  `RegistryError` gains `StillAllowed`. `smix_lease::may_destroy` and
  `DeviceClass::destructive_opt_in` are removed, and
  `DestructiveRefused::on(device)` builds the refusal.
- **Rust: runner teardown refusals name their device.** Match
  `smix_capsule::holder_gate::DownError::Refused { device, why }` in place of
  `Refused(why)`. `device` is the simulator UDID or emulator serial, or `None`
  when the device could not be identified. Convert an `AndroidDownError`
  with `error.for_device(serial)` in place of `error.into()`.
- **`smix sim list` on a Mac with no `xcrun` fails instead of listing no
  simulators.** It exits 1 and says the iOS simulators are not in the list
  and why, with the Android devices still listed; with `--json` the failure
  object (`ok: false`, `cause`, `message`) has them in `devices`. It
  printed `ok: true` and exited 0, which read as a Mac with no simulators.
  An `xcrun` that fails already exited 1, and now keeps the Android devices
  too. Off a Mac a host with no `xcrun` still answers `ok: true`.
- **Rust: `smix_capsule::budget::check_boot` returns `Room`** (`verdict`,
  and `simulators_unread`, what stopped simctl when an emulator was weighed
  without the running simulators) in place of `Verdict`. Code that matched
  the verdict reads `.verdict`.
- **For the library crates: an adb call that was given up says so in its
  own variant.** `smix_adb::NoAnswer`, `InstallError`, `ForwardError`,
  `LaunchError`, `packages::NotRemoved`, `forwarding::ReverseError` and
  `shutdown::InventoryError` gain `TimedOut`, `shutdown::StopError` gains
  `KillTimedOut`, `smix_target::environment::StepFailure` gains `TimedOut`;
  each names the command and the limit that passed. `forwarding::list` and
  `smix_capsule`'s `forward_receipt` carry `smix_adb::bounded::Unfinished`
  in place of `std::io::Error`. `AdbError::TimedOut::subcommand` is the
  whole command (`emu kill`, not `emu`), and the sentence reads `adb emu
  kill did not answer in 60 s on emulator-5554`.
  `smix_adb::listing::devices`, `smix_adb::ready_serials`,
  `AdbClient::live_emulators`, `live_devices`, `listed_devices` and
  `listed_emulators`, and `smix_target::Sources::adb_serials`,
  `live_emulators` and `listed_emulators` return `Result<_, AdbError>` in
  place of an empty list or `None`; `AvdUnknown::AdbNotAsked` carries
  `why`. `Host::adb_serials`, `Host::live_emulators`, `Host::adb_knows`,
  `Host::emulator_address` and `Host::kind_of` are results too: an adb that
  gave no list has not said a device is absent. Only a machine with no adb
  (`AdbError::is_absent`) lists nothing. `smix_target::TargetError` and
  `smix_target::NoPlatform` gain `AdbUnanswered` and
  `smix_capsule`'s `AndroidUpError` gains `ListNotRead`.
- **For the library crates: `smix_target::Host::booted` and
  `Host::simctl_knows` are results,** `Err` when simctl gave no list, where
  they answered an empty list and `false`; `Host::simulators_here` is the
  list they read, empty on a machine with no `xcrun`
  (`DeviceControlError::no_xcrun`). `NoPlatform` gains `SimctlUnanswered`.

- **For the library crates: `smix_usbmux::forward::ReadWrite` has a new
  required method, `shutdown_write`,** which ends the sending side of a
  connection so the far end reads end of stream. An implementation adds it.

- **`system-popup-action` on Android reads the popup gone until it has
  stayed gone 0.5 s.** An app that asks for the same permission again puts
  the popup back within a quarter of a second, and the first look that
  read it gone used to be the answer. A popup read gone and then listed
  again answers `verified: false`, `why` naming both reads (`the popup
  titled "<title>" was read gone after <popup> was pressed and it did not
  stay so for 0.5 s on end (once in the 3 s it was looked for): it is
  listed again`). A verified press on Android takes at least 0.5 s longer.
  Given only a `--runner-port` that no recorded runner is on, and no
  `--platform`, the command cannot tell the platform and reads the same way.
- **`smix_press_key` and `App::press_key_saying` read back what the runner
  saw after back, as `smix press-key back` does.** On either platform back
  goes through the runner's back, and `verified` is true when the runner
  answered that it saw the title (`titleChanged`) or the screen
  (`screenChanged`) change; another word, or none, is `verified: false`
  with the sentence the command line gives. Before, the tool and the method
  sent back as a key and said its answer was not read. The general reason a
  key is not read back no longer ends `back is read from what the runner
  saw of the screen`: the tool gave it for keys it read nothing around,
  back included. Rust API: `App::press_key_saying` returns
  `smix_driver::KeyRead` (`Key(Box<KeyPressed>)`, `Back(BackPressed)` or
  `Nothing`) in place of `Option<KeyPressed>`; `BackPressed::seen` judges
  the runner's word; `smix_driver::press_key_read` presses a key on either
  platform; the `Driver` trait gains `back_saying`, which gives the
  runner's word, and `back` is now provided by it, so an implementor
  writes `back_saying` in place of `back`. `SimctlDriver::press_key_saying`
  refuses back with `cause: flow`, naming `back_saying` and
  `press_key_read`: it pressed back and had no place for what the runner
  saw after it.

- **Rust: the Android launcher lookup and its errors carry what each
  package query answered.** `smix_adb::Launcher::Missing` and
  `NotInstalled` carry the readings, `DeviceControlError::NoLauncher` gains
  `readings: String` and `AppNotInstalled` gains `readings: Option<String>`
  (`None` on iOS), and `smix_capsule::AppUnsettled::NotInstalled` gains
  `readings: Option<String>`. Code that matches or builds these variants
  adds the field.
- **`setOrientation` on an iPhone or iPad reads the device's orientation
  back.** The iOS runner's `/set-orientation` reads
  `XCUIDevice.shared.orientation` until it is the one asked for, for up to
  3 s, in place of a fixed 0.2 s wait, and answers `{ok, orientation,
  read}`. A step whose device reported another orientation fails, naming
  it, with cause `device`; it read nothing and passed in 26. `smix sim
  orientation` answers such a turn by its last two reads: the same other
  orientation at both fails it, exit 1, with the orientation in `read`;
  reads still changing, or a single read, are `verified: false`, exit 0,
  with the orientation last reported in `after.orientation`. The read is of the device's
  orientation, not the app's layout, so an app that only lays out portrait
  still passes. Wire: `orientation` and `read` are new on the iOS answer;
  the host reads `read` as optional, and an older runner's answer reads as
  before. The route's longest wait is 3000 ms on iOS. Rust API:
  `smix_runner_client::RunnerTransportError::Refused` gains
  `saw: Option<String>`, which carries the orientation reported, and a
  refusal with `saw` is the device's failure, not smix's;
  `HttpRunnerClient::turn_answer` and `IosDriver::turn` return that
  orientation as `TurnAnswer::ReadOtherwise` in place of an error.

- **A read-back that reads again names the bound in `why`, and its time is
  in `lookedMs`.** The sentence at the end of the looking was `<read>
  after looking for 3 s` and is now `<read> after looking until the 3 s
  bound`, the same on every run. Every result of a read-back that reads
  again until an answer (`sim terminate`, `sim launch`, `sim settings`,
  `sim locale`, `sim accessibility`, `sim orientation` on an iPhone or iPad
  that does not fold where the host reads it after the turn (not when the
  runner already read another orientation itself), `sim notification tap`, `system-popup-action`,
  `press-key` for tab, return and shift+tab on an iPhone or iPad,
  `runner down` on Android, and the MCP tools `smix_stop_app` and
  `smix_press_key`) carries `lookedMs`, the whole
  milliseconds from the start of the first read to the end of the last,
  whichever way the looking ended; it is more than 3000 where one read is
  slow itself. A read-back that reads once has none. Rust:
  `smix_sdk::looked::{until, until_for, until_settled,
  until_kept_or_settled, until_it_stays}` return a `Looked` with the last
  read in `read` and the time in `took`.

- **A reading that differs fails its command.** Every result of a
  command that changes something says in `readOutcome` what its read-back
  came to: `matched`, `differs` or `unread`. A `differs` exits 1 with
  `ok: false`, the `cause` of whoever answered otherwise and the value
  read in `read`; without `--json` the command prints `error: <why>` on
  stderr. An `unread` exits 0 with `verified: false`. Against 26: the
  commands that already failed on a disagreement (`sim settings`, `sim
  accessibility`, `sim locale`, `sim permission`, `sim lock`, `sim wake`,
  `sim stay-awake`, `sim navigation`, `sim split`, `sim posture`, `sim
  orientation` on Android or a foldable, `window-size`) still exit 1 when
  the value is read otherwise, and now exit 0 where nothing could be
  judged; the commands that read their change back for the first time in
  27 (listed under Changed) exit 1 when it reads otherwise, where 26
  exited 0 without reading. A switch that
  accepts a difference (`SMIX_TAP_HIT_MISMATCH=warn`) keeps the result
  `ok: true`, names itself in `allowedBy` and keeps `read`. `sim
  settings`, `sim accessibility`, `sim locale` and the default settings
  of `sim boot` and of `runner up` on iOS list each setting that missed in
  `misses` (`setting`, `asked`, `read`, `readOutcome`, `cause`, `why`, and
  `lastReads` on a row still changing). A boot whose defaults could not be
  read back, none reading otherwise, exits 0 with them in `misses` and one
  line on stderr; one whose default reads otherwise fails. See
  [the migration guide](docs/migrating-to-27.md#a-change-that-could-not-be-read-back-exits-0).

- **On the MCP server a reading that differs is an error.** The tools
  that change something answer a JSON-RPC error, code -32603, whose
  `data` holds `ok: false`, `cause`, `readOutcome: "differs"`, `verb`
  (the tool), `read` and `why`, where they answered a result with
  `verified: false`: `smix_launch_app` whose read list lacks the app,
  `smix_stop_app` whose app is listed at the last two reads, `smix_use`
  whose port refuses the connection, `smix_release` whose runner still
  answers `/health`. A tap accepted by `SMIX_TAP_HIT_MISMATCH=warn` is
  still a result, with `read` and `allowedBy`. A result whose reading
  still changed carries `lastReads`.

- **A scope refuses every MCP tool that drives a device**, on iOS too; in 26
  only `smix_use` was refused. A scope (`smix lease acquire`) refuses while
  somebody else holds it, while nobody holds one declared with
  `--require-holder`, and while it cannot be read. `smix_release`, and the
  server once the device is idle, no longer stop the runner of such a device:
  they unbind it, give the server's lease back and leave the runner running,
  `verified: false`. Set `SMIX_LEASE_HOLDER` for the server to drive the
  devices of a scope you hold. Rust: `App::leave_device_lease` gives a lease
  back and keeps the row of a runner this process started. See
  [the migration guide](docs/migrating-to-27.md#mcp-tools-that-change-something).

- **At its bound a read-back is judged by its last two looks.** The
  same other value at both is `readOutcome: "differs"`; two different
  values are `unread` with `lastReads`, older first; one look, or a last
  look with no read before it, is `unread` without `lastReads`. The
  Android runner's `/window-size` sends the window at the look before the last as
  `previous` (`widthDp`, `heightDp`, `sameBounds`), and `/set-orientation`
  sends `previousRotation` on Android and `previousRead` on iOS; from a
  runner that does not, the host answers `unread`. Rust:
  `Unverified::as_it_ended` takes the last two looks, with the new
  `AtDeadline` and `Unverified::at_the_deadline`; `Looked` has `previous`;
  `window_size_judged` and `set_window_size_judged` return `Resized`
  (with `previous: Option<Earlier>`); `TurnAnswer::ReadOtherwise` is a
  struct variant with `read` and `previous`; `HttpRunnerClient::turn`
  returns `Turn`. See
  [the migration guide](docs/migrating-to-27.md#at-the-bound-the-last-two-looks-decide).

- **`press-key` says what each key asks that can be read back.** On an
  iPhone or iPad, tab, return and shift+tab read the focused element
  again until it is another one or 3 s have passed, with `lookedMs`; one
  that stayed says `… (<element>), after looking until the 3 s bound; what
  else the key did is the app's state` where it said `… (<element>); what
  else the key did is the app's state` after one read. Every other key,
  and every combination but shift+tab, answers at once, `verified:
  false`, with no wait and a `why` naming its kind of key: `an arrow key
  has no read-back: it may move a caret, a selection or nothing`, and one
  sentence each for delete, space, escape, the device buttons and
  combinations; before, an arrow key read the focus once and said it had
  stayed. Where the runner reports no keyboard state (an Apple TV), only a
  device button keeps its sentence, and `back` is read from what the
  runner saw after it; every other key gives `press-key`'s general reason.
  `smix_press_key` answers the same way. Rust: `KeyPressed` has `asks`
  (`smix_sdk::KeyAsks`) and `looked`.

- **`smix sim notification tap --app` waits for the specified app's delivery
  record on an iOS simulator.** It waits up to `--timeout-ms`, 5 s by
  default. When only a same-title banner appears, the command fails at
  the deadline without a touch. The banner disappearing no longer counts
  as success. Use the YAML `tapOn` step to tap a visible banner by title.

- **`--force-key-events` never changes which field is looked for and
  tapped.** A named field is looked for and tapped first in both
  modes, and one the screen does not hold fails as `ELEMENT_NOT_FOUND`
  with nothing typed. On iOS the flag still sends the keys when the runner does not
  see the focus in the tapped field, and the result is then not verified
  (below). On iOS a field that shows no focus can also be tapped and,
  while a keyboard is up, typed into by the scalar `inputText: "…"`: this
  types after what the field holds and clears nothing. On Android the
  scalar form needs a focused field that takes text. There the tap point and
  field bounds come from the tree read that found the field; a field with no identifier
  or label is looked for once more after the tap, for its bounds; so is a
  target whose name two or more fields carry or lie under, and one that is no
  field and holds none when another element has its name. The Android runner now reads
  `Input-Dispatch-Mode` on `/input-text`: `key-events` sends characters
  only as `input text` key events, and refuses with `400`, entering
  nothing, a step with `method: setText` and any text that is not plain
  ASCII; drop the flag in either case. A fill that names a field may
  already have emptied it then, and the failure says so.
  `InputDispatchMode::Auto` is removed, and both runners answer an unknown
  `Input-Dispatch-Mode` value `400` naming `a11y` and `key-events`.

- **No command prints `ok: false` without a `cause`.** A command that
  checks the screen against something the caller supplied fails when it
  does not match; a command that looks for something answers what it
  found. `wait-for --json` that ran out of time prints the failure object
  (`cause: "unknown"`, `code: "TIMEOUT"`) with `found` and `waitedMs` kept
  in it, where it printed `{ok, found, waitedMs}`. `authoring diff-tree
  --json` with a difference prints the failure object (`cause: "app"`,
  `code: "ASSERTION_FAILED"`) with `differences` kept in it; it still
  exits 1. `authoring suggest` that found nothing exits 0 (26: 1) and
  prints `ok: true` with `suggestions: []`; the line on stderr is kept.
  The document of `run --nodes` gives each node a `cause` (`null` at exit
  0, `host` at ssh's 255, otherwise that of its first failed flow) and,
  with `--json` when `ok` is false, a `cause` of its own: that of the
  first node in roster order whose exit is `aggregateExit`. A command
  that exits non-zero having built no object prints the failure object
  with `cause: "unknown"`, where it printed `{ok: false, verb}`.

- **For the library crates: the iOS runner bring-up fails with types, not
  sentences.** In `smix_capsule::runner`, `up`, `up_on` and `up_on_with`
  return `UpError`, `cycle` and `cycle_with` return `CycleError`,
  `supervise` returns `SuperviseError`, `resolve_runner_project` returns
  `ProjectMissing`, and `BringUpAttempter::attempt` returns `AttemptError`
  (an implementation of the trait changes its signature). `Attempt::Up` has a
  field `runner: ProcIdentity`, the `xcodebuild` the attempt started;
  `up_on_with`, `up_on` and `bring_up::bring_up` give it back, and `None` when
  they started none (`bring_up` also for an Android runner).
  `AlreadyServing::Refuse` has a new field `by: ServedBy` (`Another`,
  `Unrecorded`, `ThisUnusable`). In `smix_capsule::bring_up`,
  `BringUpError::Fenced` holds `device_fence::Fence` (`Unread`,
  `Unanswered`) and `BringUpError::Runner` holds `UpError`, where both
  held a `String`; `device_fence::refused` is new. Each error's `Display`
  is the sentence the `String` held. `BringUpError`, `AttemptError` and
  `CycleError` have a variant `Left { error, left }` for a failure after
  the step started something: `error` is the failure, `left` a
  `smix_capsule::left::Left` (new) naming what stays on the device, and
  its `Display` is the failure's sentence followed by a line for `left`.
  `UpError::GaveUp` and `AfterTimeout::GiveUp` have a field `waited:
  StillWaiting` (new): `ForTheServer` when the runner's server never
  answered `/health` in the time given, `ForTheSession { gap }` when it
  answered and the app session never bound. With `--json`, `runner up`
  that gave up says `cause: "host"` for the first and `"device"` for the
  second (it said `"device"` for both). `SuperviseError::Storm` has a
  field `trigger: CycleTrigger` (new): `Health` for the supervisor's own
  `/health` probe of the runner's port, `XcodebuildLog { line }` for a
  line of xcodebuild's log. With `--json`, `runner supervise` that stopped
  on too many cycles says `cause: "host"` (it said `"device"`), and
  `runner cycle` or `runner supervise` whose teardown failed says
  `cause: "host"` (it said `"unknown"`), as `runner down` does.
  `ServedBy::ThisUnusable` is a variant with a field, `probe:
  SessionProbe`, the read of the session the refusal was decided on, and
  `ServedBy` is no longer `Copy`. With `--json`, `runner up` refused
  because this runner's session did not answer `/tree` at all says
  `cause: "unknown"` (it said `"app"`); a session the runner said is gone
  stays `"app"`. `capsule down --json` that did not finish says the cause
  of its first failed step (it said `"unknown"` when any step's was), and
  lists every failed step in a new `steps` array, in the order the steps
  ran: one `{step, cause, message}` each, `step` one of `runner`,
  `ledger`, `capture`, `shutdown`, `cause` that step's own and `message`
  that step's own sentence, the part of the top-level `message` it
  wrote; the top-level `message` is unchanged. `lease migrate --json`
  whose ledgers or registry half failed gains the same `steps` array,
  `step` one of `ledgers`, `registry`. And
  `capsule up` or `capsule down` stopped by a capture server's answer
  whose status line does not parse says `cause: "smix"` (it said
  `"host"`). `hover --json` that found the element and then had no point
  on it to rest the pointer says `cause: "flow"` when the element no
  longer matched, had no area or lay off the screen (it said
  `"unknown"`); a tree whose root has no size stays `"unknown"`.
  `smix_sdk::android_fcm::PushRefused` has no `Device(String)`: an app
  with no receiver for the FCM broadcast is `NoReceiver`, a force-stopped
  app `Stopped`, a device with no root shell `NoRoot`, a failed adb call
  `Adb { error, hint }` and a failed simctl call `Simctl` (both keep the
  tool's typed error); it no longer derives `Clone`, `PartialEq` or `Eq`,
  and its `Display` is the sentence the `String` held. With `--json`,
  `sim push` says `cause: "app"` for an app with no receiver, `"device"`
  for a force-stopped app or a device with no root shell, and the cause
  of the tool's error for a failed adb or simctl call (it said
  `"unknown"` for all of them); a tool that exited non-zero stays
  `"unknown"`. `cleanup --owner --json` that could not close everything
  says the cause of the first thing it could not close: `"host"` for a
  ledger, a holder or a run of this machine, and for a close that was
  tried and failed because the process table did not answer, a signal was
  not sent, a process outlived its signal, a runner's teardown did not
  finish or a ledger row was written by a newer smix; simctl's cause for a
  refused shutdown; for a setting not put back, `"host"` when adb could
  not be started, did not answer in its time or the ledger names a setting this smix has no command
  for, `"device"` when the device reads it back as another value or its
  network is set by something else, `"smix"` when its answer could not be
  read; for a route, `"host"` when adb could not be started or did not
  answer in its time; for an emulator, the same, `"smix"` when its
  device list could not be read, `"device"` when the emulator was still
  listed 60 s after `emu kill`; and `"unknown"` only
  where simctl or adb exited in failure and gave words only (it said
  `"unknown"` for all of them). `cleanup --orphans --json` does the same,
  the settings it puts back before the devices it reclaims: `"host"` for a
  ledger or a holder of this machine and the closes above; for a list of
  running devices that could not be read, the cause of simctl's or adb's
  error (`"host"` for a tool that could not be started, `"smix"` for a
  list smix could not read, `"unknown"` when simctl or adb exited in
  failure); `"unknown"` for the exits above. The exit codes are the same.
  `cleanup --owner --json` that could not close everything gains `steps`,
  one `{step, cause, message}` for each thing it could not close, holding
  the line text mode prints for it (with `--json` those lines were not
  printed anywhere), and its `message` reads `<owner>: <n> resource(s)
  could not be closed; each is listed in steps with its own cause and
  words` where it said each was said on stderr.
  For the library crates: `smix_capsule::reconcile::Outcome::Failed` holds
  a `CloseFailure` (new, public, one variant a place a close gives up, with
  the fields its sentence names) where it held a `String`;
  `Outcome::line()` returns a `String`; `Outcome` no longer derives
  `Clone`, `PartialEq` or `Eq`. `smix_adb::shutdown::stop_if_listed`
  returns `StopError` (new: `NoAdb`, `NotListed`, `KillNotRun`,
  `KillRefused`, `NotListedAfterKill`, `StillListed`) and the inventory it
  reads fails with `InventoryError` (new: `NotRun`, `Exited`, `NotText`,
  `Unread`); `smix_adb::forwarding::remove_reverse` returns `ReverseError`
  (new: `NoAdb`, `NotRun`, `Refused`); each where it returned a `String`.
  `smix_target::environment::restore` returns `Vec<NotPutBack>` where it
  returned `Vec<String>`; `NotPutBack` (new: setting, value before, and a
  `PutFailure`), `PutFailure` (new: `NoCommand`, `Step`, `ReadsBack`,
  `NotReadBack`), `ReadFailure` (new: `NoCommand`, `Step`, `Unparsed`),
  `StepFailure` (new: `NoAdb`, `NotStarted`, `Answered`) and `Unparsed`
  (new: `Answer`, `NetworkSetElsewhere`) are public. Each prints the
  sentence the `String` held, and each has a `cause()` that says whose
  failure it is, `Cause::Unknown` where adb or simctl answered in failure
  with words only.
- **A run whose settings could not be put back says whose failure that
  is.** A `smix run` (and a library run through `smix-adapter-maestro`)
  whose steps passed and whose `setEnvironment` setting could not be put
  back when it ended said `cause: "host"` for every such setting. It says
  the cause `cleanup` gives the same setting: `"host"` when adb could not
  be had or started or no command puts it back on this device, `"device"`
  when it reads back as another value, `"smix"` when the read after it
  answers no value, `"unknown"` when adb answered in failure. The message
  and the exit code are the same.
- **`DeviceControlError` has a `ListExited` variant** (the enum is
  `#[non_exhaustive]`): `smix_simctl::devices::list_blocking` and
  `runtime_for_device` return `ListExited { subcommand, code, stderr }`
  when `xcrun simctl list devices` exits non-zero, where they returned
  `Malformed`. It prints the words the `Malformed` printed
  (`list devices returned malformed output: <stderr>`); `Malformed` is
  left for an answer that is not the device list. `cleanup --orphans
  --json` now says `"unknown"` for the first and `"smix"` for the second,
  where it said `"unknown"` for both; `sim settings hardware-keyboard=…
  --json` on a simulator says `"unknown"` for the first, where it said
  `"smix"`.
- **For the library crates: the Android runner bring-up fails with types,
  not sentences.** `smix_capsule::runner_android::up` and `up_with_options`
  return `AndroidUpError` (new) where they returned `String`, and
  `smix_capsule::bring_up::BringUpError::Android` holds it. Its variants
  are the step that stopped the bring-up: `Adb`, `NotListed`, `Fenced`,
  `NoLedgers`, `Held`, `Apk` (`ApkError`: `NotMarked`, `NoMachineDir`,
  `Sources`, `LockNotOpened`, `LockNotWaited`, `Build` with `BuildError`:
  `NoSdk`, `NotStarted`, `Failed`, `NoApk`), `App`
  (`smix_capsule::app_unsettled::AppUnsettled`, new), `Covered`,
  `Unsettled`, `Behind` (`ViewBehind`: `NoWindows`, `Elsewhere`),
  `NotReplaced`, `Install`, `Forward`, `Start` (`StartError`: `LogDir`,
  `Log`, `LogHandle`, `Spawn`, and, for a runner that was started and
  not recorded in the device ledger, `Exited` when it ended first,
  `Unwritable` with `Unwritable`: `NoPlace`, `Ledger` when the ledger
  could not be written, `Unreadable` when the process table did not
  answer, each with `abandoned: Abandoned` saying how it was stopped),
  `Ended` and `NotHealthy`
  (with `because: EndedBecause`: `AnotherClient`, `DidNotAttach`,
  `Unrecognised` for a log that names neither, `Unread(String)` with the
  system's words for a log that could not be read; `EndedBecause` is
  `Clone`, not `Copy`, and `says(&self)` gives `Option<String>`, `None` for
  `Unrecognised`), `NoApp` (read
  with `no_app_screen`, giving `NoAppScreen`: `SystemUiDown`,
  `NotResponding`, `Off`, `Locked`, `Covered`, `OnAndUnlocked`, `Unread`),
  and `TakenBack { error,
  back }` for a failure after the instrumentation was started, `back`
  (`TakenBack`) saying what was taken back. `runner_view_is_current`
  returns `ViewBehind` where it returned `String`. In `smix_adb`,
  `packages::install_test_apk` returns `InstallError`,
  `forwarding::install` returns `ForwardError` and
  `start_launcher_activity` returns `LaunchError` (all new), each keeping
  apart an adb that did not run (`NotRun`) from one that refused
  (`Refused`). Each error's
  `Display` is the sentence the `String` held. With `--json`, a failed
  `runner up` on Android says the cause its error is judged with (it
  said `cause: "unknown"` for every failure); the message and the exit
  code are unchanged. A runner whose instrumentation ended, or whose server
  never answered `/health` in the time given, is judged by the cause its
  log names: `host` for another UiAutomation client, `device` for a
  process Android gave up starting, and `unknown` for a log that names no
  cause smix recognises or that could not be read. For a log that could
  not be read the message says "The instrumentation's log could not be
  read:" with the system's words, where it read as an empty log.

- **For the library crates: a runner that answered `/health` with a status
  that is not 2xx is an answer.** `HttpRunnerClient::ensure_reachable`
  returns `RunnerTransportError::NonSuccessStatus` for it, where it returned
  `Unreachable`, and the SDK's failure for it no longer begins `runner
  unreachable:`. New and public: `smix_runner_client::recorded_and_unanswered`
  (the one sentence for a recorded runner that could not be reached),
  `smix_adapter_maestro::StoppedAt` and `FlowOutcome::stopped` (where a run
  that reached no step stopped).
- **For the Swift, Kotlin and TypeScript SDKs' native bindings: a failed
  call says its code and whose failure it is.** The UniFFI
  `DriveError.Transport` has three new fields beside `detail`: `code` (the
  failure code the CLI gives the same error, such as `DRIVER_ERROR`; none
  for a key name or swipe direction refused before any request), `whose`
  (the CLI's `cause`: `smix`, `app`, `server`, `host`, `device`, `flow` or
  `unknown`; Kotlin's `Throwable.cause` holds the other name) and `hint`.
  A Swift `case let .Transport(detail)` or a Kotlin
  `DriveException.Transport(detail)` constructor call needs the new fields.
  The napi addon (`@goliapkg/smix-node`) rejects with an `Error` that has
  `code`, `cause` and `hint` properties; its `message` is the words it had.
  A runner that answers it has no such route is asked its `/health` on
  every call of either binding, and the hint names the runner's version,
  as the iOS driver's does; the binding's `pressKey` said only that the
  route was absent and gave two possible reasons. For the library crates:
  `smix_driver::binding::BindingFailure` is new (`message`, `code`,
  `cause`, `hint`), with `BindingDriver::failure`, `BindingDriver::told`
  and `BindingFailure::unencoded` (an answer the binding could not write
  out again as JSON: `DRIVER_ERROR`, `smix`);
  `smix_ffi::driving::DriveError` no longer converts from
  `RunnerTransportError` and converts from `BindingFailure` instead.
  `smix_runner_client::RunnerTransportError::variant()` is new, hidden
  from the docs and not supported: it names the variant, for tests.

- **Exit 6 is read from the type of the error, and a runner that answered
  once is not said never to have answered.** No sentence can ask for exit
  6: a selector, an app's text or a runner's own answer that holds the
  words `SmixRunner never answered at` does not change the code. A runner
  that answered `/health` and then refused the connection with `/health` not answering healthy (2xx) within a second, or took a request and then reset or closed the connection
  without answering, is exit 6, below. In
  every command, a step whose connection the runner refused or reset after
  it had answered, or which found it gone, says `cause: "host"`; a reset
  is read from the error's kind, not its words. A
  port that takes the connection and closes it with nothing ever read
  from it has no runner behind it: exit 6 from every command that does its
  work through a runner, where the 26 commands other than `smix run`
  exited 1. When the request was an action, the message ends `the request
  was sent once and not sent again`. For the library crates:
  `smix_selector_resolver::failure::ExpectationFailure` and `FailureInit`
  each gain the public field `no_runner_answered: bool` (not serialized),
  set where a failure is built from `RunnerTransportError::Unreachable`;
  `smix_driver::no_runner_answered(&RunnerTransportError) -> bool` is new;
  `HttpRunnerClient` returns `Unreachable` for a first request a port took
  and closed without any answer ever read by that client (it returned
  `SentWithoutAnswer` or `FetchFailed`), and `RunnerDied` for a refused
  connection after any answer, `/health` included (it returned
  `Unreachable` when only `/health` had answered);
  `RunnerTransportError::the_runner_reset_the_connection()` is new, and
  `smix_driver::transport_cause` returns `Cause::Host` for `RunnerDied`
  (it returned `Cause::Smix`) and for a `FetchFailed` or
  `SentWithoutAnswer` whose connection was reset (`Cause::Smix` and
  `Cause::Unknown`);
  `smix_capsule::runner::ScreenshotError::NoRunner` begins its sentence
  with `SmixRunner never answered at http://127.0.0.1:<port>: `. No public
  error type gained a variant. `smix_adapter_maestro::StoppedAt` stays
  exhaustive: a variant added to it is a major change.

- **A runner that took a request and hung up without answering it exits
  6.** A runner that had answered and then closed or reset the connection
  on a request it was sent, with no answer, stopped mid-request: every
  command that does its work through a runner exits 6 for it, as for a
  port no runner answered on (they exited 1). `smix run` exits 6 for it in
  a step and in bringing the app to the front before the first step (it
  exited 3), and while reaching the runner or opening its session, as in
  26; there its message no longer tells you to re-extract the runner. The
  message still says `the request was sent and no answer came back`, and
  `cause` is unchanged: `host` for a reset, `unknown` for a close, `host`
  for a `smix run` stopped opening its iOS session. `smix diagnostic dump`
  records such an attempt as `RUNNER_UNREACHABLE`, which now also covers a
  runner that hung up mid-request; a step's was `EXPECTATION_FAILURE`, and
  one stopped bringing the app to the front `PREPARE_FAILED`. A request this side stopped
  waiting for stays 1. The code is read from the runner client's error,
  never from the sentence. On an Android emulator whose runner was killed
  during `smix tap`, 2 runs in 12 got no answer and their tap had not
  reached the app; exit 6 still does not show that an action did not
  happen. For the library crates: `ExpectationFailure` and `FailureInit`
  gain the public field `runner_hung_up: bool` (not serialized), and
  `smix_driver::the_runner_hung_up(&RunnerTransportError) -> bool` and
  `smix_driver::runner_call_failure(message, hint, &RunnerTransportError) ->
  ExpectationFailure`, the failure of a runner call with both marks set,
  are new.

- **A runner that answered and is then gone exits 6.** A runner that had
  answered and then refused the connection at every try, with its
  `/health` not answering healthy (2xx) within a second, says `runner died mid-session` and exits 6 with
  `cause: "host"` from every command that does its work through a runner
  (they exited 1). `smix run` exits 6 for it while reaching the runner or
  opening its session, as in 26, and in a step and in bringing the app to
  the front before the first step (it exited 3). A connection refused at
  every try while `/health` still answers healthy is a runner that is there and
  refused the request: never 6, `cause: "host"`. For the library crates:
  `smix_driver::the_runner_hung_up` returns true for
  `RunnerTransportError::RunnerDied`, so `runner_hung_up` is set on its
  failure.

- **Exit 6 means no runner answered, from every command that does its work
  through one (those that start, stop or probe a runner keep their own
  answers: `doctor`, `diagnostic dump`, `down`, `capsule`, `runner cycle`,
  `runner supervise`, `runner up`, `runner down`, `runner forward`), and
  `smix sim push` exits 1 for every refusal.** In 26 only `smix run` exited
  6 for a runner that was not up; `tap`, `find`, `wait-for`, `fill`,
  `press-key`, `scroll`, `swipe`, `drag`, `long-press`, `pinch`, `hover`,
  `rotate-crown`, `window-size`, `hide-keyboard`, `tree`, `describe`,
  `system-popups`, `system-popup-action`, `sim orientation`, `sim
  notification tap`, `sim screenshot` of a phone and `authoring` exited 1, the code of a command its
  runner refused. They exit 6 now, and with `--json` the failure's `cause`
  is `host`; a runner that answered and refused, or refused the
  connection after it had answered, is still 1. `wait-for` with no runner used to wait out its
  timeout and say the element was not found; it now says no runner
  answered. `smix sim push` exited 4 for an app that is not installed, 5
  for one that may not show notifications and 6 for a payload the platform
  does not take, the numbers `smix run` uses for an invalid flow and a
  missing runner. It exits 1 for each, and with `--json` prints the failure
  with `cause` and `code`: `app` / `APP_NOT_RUNNING`, `device` /
  `DRIVER_ERROR`, `flow` / `DRIVER_ERROR` (`host` when the payload file
  could not be read). `smix run --json` for a flow stopped before its first
  step has `cause` beside `error`. A runner that answered `/health` with a
  status that is not 2xx answered: exit 1, `cause: smix`, and the message
  is `runner /health returned status <status>: <body>` in place of the
  sentence for a runner that never answered. `sim accessibility`, `sim
  settings`, `sim notification list` and `sim launch`, which ask a runner
  only when this machine records one for the device, finish without one
  that does not answer and exit by their own outcome: `sim accessibility`
  read exited 6 and `sim notification list` printed no list. Each says
  `the runner recorded on port <port> could not be reached, so <what> was
  not read`; with `--json` the read forms carry it in `notRead` (a new field of
  `sim accessibility --json` and `sim notification list --json`, already
  one of `sim settings --json`).

- **`smix run` exits 6 only when no runner answered.** 26 also exited 6
  when the runner port reaches another device than the one named, and when
  the runner answered and could not open a session (a runner too old for
  this CLI). Both exit 1 now, with `cause: "host"` under `--json`; the
  message of the second names the version the runner's `/health` gives and
  this CLI's. A harness that started a runner on 6 no longer starts one
  beside a runner that is up.

- **The `errorClass` of a flow attempt in `smix diagnostic dump` follows
  the exit codes of 27.** `RUNNER_REFUSED` is new: the runner port reaches
  another device, or the runner answered and did not let the run start (a
  `/health` that is not 2xx, a session it did not open; 26 recorded these
  as `RUNNER_UNREACHABLE`). `OPT_IN_REFUSED` is new: the opt-in of a
  physical device was taken back, or could no longer be read, between two
  flows of one command (Rust API: `StoppedAt::AskingForTheOptIn`).
  `REGISTRY_UNREADABLE` is new: the device registry could no longer be read
  when a flow of the command began, and the device is neither an
  `emulator-*` serial nor a UDID `simctl` lists, so the flow stopped before
  anything was sent to it (`StoppedAt::ReadingTheRegistry`).
  `SIMCTL_UNANSWERED` is new: `simctl` had to say whether the device is a
  simulator and could not be asked (`StoppedAt::AskingSimctl`); the message
  names `simctl`, and the registry too when it could not be read either.
  Both are exit 1 with `cause: host`; `REGISTRY_UNREADABLE` is exit 3 when a
  flow was under way. `NOT_REGISTERED` is new: the phone is not registered,
  or was not any more (`StoppedAt::AskingForTheRegistration`,
  `FlowOutcome::unregistered`); its `cause` is `flow`, and it is exit 1
  before the first step and exit 3 once a flow was under way. A simulator or an emulator is driven
  whatever the registry says. Rust API: `smix_adapter_maestro::registered_device`
  returns `Registration` (`Registered(kind, opted_in)`, `NotRegistered`,
  `Unreadable { book, why }`) in place of an `Option` that read a registry
  it could not open as one holding nothing, and `refuse_without_opt_in` is
  given the device only when its caller knows it to be a phone.
  `FLOW_IO_ERROR` is now only a file that
  could not be read or written; a `runFlow` cycle, recorded under it in 26,
  is `PARSE_ERROR`, the class of every invalid flow. `UNKNOWN_VERB` is no
  longer written: it is `PARSE_ERROR` too. `PREPARE_FAILED` is new: the
  device could not be made ready before the first step (26 recorded such a
  run as `EXPECTATION_FAILURE`, though no step had run); the run's exit code
  is unchanged. `status` is unchanged.

- **A value typed for a kind of device it cannot apply to is a usage
  error, exit 2, from every command.** 26 exited 1 for these, except a permission only
  iOS has typed for an Android device, where 26 sent nothing and exited
  0. In 27 each is
  refused before anything is sent and before the device is looked for, so
  a registered device that is not running gets the same answer: `sim permission` with a permission only the
  other platform has, or one a simulator cannot be told; `sim boot --cold`
  or `--unlock-pin` on a simulator; `sim launch --child-env` on anything
  but a simulator; `sim terminate --reclaim` on an Android phone, and
  `--signal` on one or on a simulator; `sim locale
  --reboot` on an emulator; a setting the device's platform does not have,
  or a value only the other platform takes, from `sim settings`, `sim
  accessibility` and `sim locale`; `runner up --platform android` with
  `--runner-project` or `--supervise`; `sim register --avd` with a
  `--kind` other than `emulator`. With `--json` each prints the
  failure shape every command's failure has, with `cause: "flow"` and
  `code: "DRIVER_ERROR"`. A refusal decided from
  what the device or a record says stays 1.
- **`DeviceControlError` has a `NotForThisKind` variant** (the enum is
  `#[non_exhaustive]`): what `IosDeviceControl::set_permission` returns
  for `bluetooth`, `health`, `faceid` and `homekit` instead of asking
  `simctl privacy`. `simctl_to_failure` gives it `cause: flow`.
  `smix_sdk::not_settable_on_a_simulator` is the table.
- **`DeviceControlError` has `LockButton` and `RecordingNotInLedger`
  variants.** `SimctlClient::lock` returns `LockButton { source }` with
  the `smix_simctl::keyboard::KeyboardError` that kept the lock button
  from being pressed, where it returned a `NonZeroExit` holding that
  error's sentence. `Leased::start_recording` returns
  `RecordingNotInLedger { why, pid, stopped }` when the recorder could not
  be written into the device's ledger, where it returned a `NonZeroExit`.
  Both say the words the `NonZeroExit` said. With `--json`, `sim lock` on
  a simulator whose lock button was not pressed prints the keyboard
  error's cause (`host` for a machine whose Xcode does not have it,
  `device` for a simulator that is not booted or not listed, `smix` for
  a SimulatorKit call that gave nothing back), where it printed
  `unknown`; CoreSimulator's and SimulatorKit's refusals stay `unknown`.
  `record start` whose recorder ended before the ledger named it prints
  `cause: "host"`, and `cause: "smix"` when the recorder's handle named no
  pid, where it printed `unknown`.
- **Every structured failure says whose it is.** `ExpectationFailure`
  has a `cause` field, serialized as `"cause"`: one of `smix`, `app`,
  `server`, `host`, `device`, `flow`, `unknown` (`smix_error::Cause`). It
  is stated where the failure is built and has no default: a failure JSON
  without `cause` no longer deserializes into `ExpectationFailure`, and
  `FailureInit` no longer implements `Default`. Build one with
  `FailureInit { .., ..FailureInit::caused_by(cause) }`;
  `FailureCode::usual_cause()` gives the cause a code usually has. The
  seven words and each code's usual cause are tabled in the errors guide.
- **A command that drives a runner and fails under `--json` prints the
  failure, not `{"ok": false, "verb": …}`.** `tap`, `long-press`, `fill`,
  `scroll`, `swipe`, `press-key`, `drag`, `pinch`, `hover`, `rotate-crown`,
  `window-size`, `hide-keyboard`, `system-popup-action`, `find`, `tree`,
  `describe` and `system-popups` print one object with `ok`, `device`,
  `verb`, `cause`, `code`, `message`, `hint`, `stepIndex`, `windows`,
  `visibleTotal`, `visibleElements` and `suggestions`; the three screen
  fields are null when the screen was not read. Seen on a device:
  `hide-keyboard --json` exited 1 for `keyboard_did_not_close` and stdout
  held only `ok` and `verb`. A refused `hide-keyboard` now reads the tree
  once after the refusal and adds `after: {"keyboard": true}`. Exit codes
  and the text on stderr are unchanged. A selector or a command line that
  does not parse is `cause: flow`; a screenshot that could not be written
  is `cause: host`.
- **A result that ends `ok: false` says whose failure it is.** The
  results `sim boot`, `runner up`, `runner down`, `capsule down`,
  `cleanup --orphans`, `migrate` and `status` build themselves had
  `ok: false` and a sentence, and no `cause`. Each now has `cause` beside
  `ok` (absent from a result that is ok). `migrate --json` lists every
  file it could not migrate in `failed` (`file`, `cause`, `message`:
  `host` for a file not read or written, `flow` for one that is not a
  flow) and a failing run prints the result's keys, `why` included, where
  it printed `ok`, `warnings` and `migrated` alone; `status --json` lists
  what it could not read in `unreadable` (`cause`, `message`). With
  several items the result's `cause` is the first item's. `sim budget
  --json` with no room has `cause: "host"`, and `bench --json` past its
  baseline `cause: "unknown"`.
- **`runner up` on iOS, `runner cycle`, `runner supervise` and `capsule up`
  say whose failure it is from the step that stopped them**, where they
  printed `cause: "unknown"` for all of them. A runner project named by
  `--runner-project` that does not exist, no `--app`, a port no runner is
  recorded on and a running simulator smix neither booted nor was told to
  claim are `flow`; no runner project installed, runner sources that do
  not match this CLI, a port another runner or an unrecorded process
  answers on, a full machine, a ledger, log or process of this machine
  that failed are `host`; a device that waits to be unlocked and a runner
  that never became usable in its time are `device`; a session whose app
  went away and an app that wrote a crash report at launch are `app`. An
  `xcodebuild` that exited early with no crash report, a teardown that did
  not finish inside `runner cycle`, a `simctl launch` that exited non-zero
  and a capture server that answered a failure status stay `unknown`.
  Messages, stderr and exit codes are unchanged.
- **Every error a command ends with prints the failure shape with
  `--json`.** A command line refused before anything ran (clap's refusals,
  a 26 spelling, a selector named twice, an `--owner` that is not a name)
  printed nothing on stdout; a value typed for another kind of device
  printed four keys (`ok`, `verb`, `cause`, `message`); every other error
  of a command that does not drive a runner printed `ok` and `verb` only.
  Each now prints the same keys as an act command's failure: `ok`,
  `device`, `verb`, `cause`, `code`, `message`, `hint`, `stepIndex`,
  `windows`, `visibleTotal`, `visibleElements`, `suggestions`. `cause` is
  judged per kind of error: a refused command line, a value for another
  kind of device and a device nobody registered are `flow`; a device held
  by another session, an unreadable registry and a `simctl`, `adb` or
  `devicectl` that could not be started or timed out are `host`; a device
  that is locked, still starting or did not take the change is `device`.
  A ledger or store of this machine that cannot be found, read or written
  is `host`; `fill` with no text and a `SMIX_RUNNER_PORT` that is not a
  port are `flow`; `annotate` tells a file it could not read or write
  (`host`) from a file that is no image and words that are no annotation
  (`flow`).
  A lease scope name that is not one, a scope nobody declared and a
  `--pid` that is not running are `flow`, a scope's file that does not
  read or write is `host`; a running device nobody booted or claimed is
  `flow`; `bench` tells a measurement file the caller named (`flow`) from
  a baseline it could not write (`host`) and a metric that got slower
  (`smix`); `down` and a `runner down` that did not finish are `host`.
  Only another program's or the system's failure that gave words and
  nothing to branch on (a tool that exited non-zero) is `unknown`: smix did
  not establish whose failure it is. No error smix builds itself is left
  unjudged.
  `message` is the sentence on stderr with nothing added. `code` is `DRIVER_ERROR` (`CAPTURE_BACKPRESSURE` for the
  screenshot pacer). Exit codes and the text on stderr are unchanged.
  A line that stops before any command, or goes wrong there (`smix
  --json`, `smix sim --json`, `smix sim no-such --json`), prints the
  same object and exits 2 as before; its `verb` is the group of commands
  the words reached, or JSON `null` where they reached none.
  The refusals that end by an exit code of their own print the shape too:
  a held lease scope (`lease acquire`, `lease scope --remove`, a device
  command on a device in the scope; `host`, exit 7), `lease renew` without
  holding (`flow`), ledgers that disagree in `lease reconcile` (`host`),
  `cleanup` with no owner, `migrate --in-place` with no path, `sim
  screenshot - --json`, `capsule down --runner-port` naming another port
  (`flow`, exit 2), and a `--host` that cannot send a file (`flow`, exit
  2) or reach the machine before the command started (`host`, exit 255).
  After the command over there started, an ssh that ends with 255 or is
  stopped by a signal prints the shape too (`host`, exit 255 or 1, and 130 or 143 when it was
  stopped here): with
  `--json` the command's stdout is held until ssh has ended, and what it
  printed before the connection went is said on stderr instead, so stdout
  is one object and not part of one followed by another. A signal that
  stopped ssh was exit 1 with nothing said; it now says `--host: ssh to
  <machine> was stopped by signal <n>`.
- **`smix runner up --team <TEAM_ID>` is refused for a device whose runner
  is not signed.** On a simulator, an emulator or an Android phone the team
  was taken and dropped. The command now exits 2 before anything is built,
  started or stopped, naming the flag, the team typed and the kind of
  device, in the sentence `--runner-bundle-prefix` is refused with there
  (one sentence names both when both were typed). Pass `--team` only for a
  physical device registered with `--kind physical-ios`.
- **`smix sim boot --window` is refused for an iOS simulator.** The flag
  shows an Android emulator's window; on a simulator it was taken, did
  nothing, and the boot went ahead with exit 0. The command now exits 2
  before anything is booted, naming the flag and the kind of device, and
  with `--json` prints the failure shape every value typed for another
  kind of device gets (`cause: "flow"`, `code: "DRIVER_ERROR"`). Pass
  `--window` only for an Android emulator. An emulator that is already
  running refuses it with exit 1, and a phone is refused for `sim boot`
  itself, exit 1.
- The Rust subprocess history, flow attempt history and app-data reset
  counters now live in `smix_store::telemetry`. Callers using these APIs
  directly should update their imports. Existing telemetry data remains readable.
- Runner identity checks now live in `smix_target::port_owner`. Pass
  `OwnerProbe::Ios.checker()` or `OwnerProbe::Android.checker()` to
  `HttpRunnerClient::with_port_owner_check`. A rejected check yields
  `RunnerTransportError::Preflight { source }`. The SDK's
  `App::simctl()` returns `Option<&SimctlClient>` because a physical
  device or Android target has no simulator client.
- Rust callers importing screen-aware errors directly from `smix_error` now
  import `ExpectationFailure`, `FailureInit`, and `build_suggestions` from
  `smix_selector_resolver::failure`. The SDK retains its existing imports.
  Failure JSON and rendered prompts retain their format.

- **A flow's `setEnvironment` step says what each setting read back as.**
  Each setting a step names has an entry in the step's `readBack` (in
  `timing.steps[]` of `smix run --json` and `run-summary.json`, and in the
  step's file under `--debug-output`): `setting`, `verified`, `readOutcome`
  and `why`, with `read` beside a value read otherwise. A device setting
  that reads back as something else fails the step, now as
  `ASSERTION_FAILED`; one that cannot be read after it was set is
  `verified: false` with a line on stderr, and the step passes. `locale` and
  `timeZone` on an iOS simulator are launch arguments and always
  `verified: false`. In Rust, `RunStepReport` gains the variant
  `Set(Vec<SettingReadBack>)`.

- **A `swipe` direction is the way the finger moves, on every entry — and a
  26 call is not refused, it swipes the other way.** `smix swipe
  --direction`, the MCP tool `smix_swipe`, `App::swipe_once` and
  `App::swipe_from` in the Rust SDK, `swipe` in the Swift, Kotlin and
  TypeScript SDKs and in `smix-node`, and `swipeOnce` on the FFI session
  used to read the word as the content to bring into view, the opposite of
  a flow's `swipe: { direction }`. They now send the flow's gesture: `up`
  takes the finger from 70% to 30% of the screen's height, so what is below
  comes into view. Swap `up` with `down` and `left` with `right` in each of
  those calls; nothing reports a call that was left as it was. Flows do not
  change. `scroll`, `scrollUntilVisible`, `smix scroll`, `smix_scroll`,
  `App::scroll` and `App::scroll_screen` keep their meaning: the direction
  is which way to look for content, and the finger moves the other way. A
  directional swipe is now the same coordinate swipe on iOS and Android; on
  iOS it used to be XCUITest's own swipe.

- **On an Apple TV a `swipe` is refused by name.** A television has no touch
  screen. In 26 `smix swipe`, `smix_swipe` and the SDKs' directional swipes
  on tvOS pressed one of the remote's arrows under the swipe's name, and a
  flow's `swipe` sent a touch nobody had verified. Now every swipe there —
  a flow's `swipe` in each form, `smix swipe`, `smix_swipe`, the SDKs'
  swipes — fails without sending anything, and the failure names the key
  press to write instead, in the caller's spelling:
  `- pressKey: arrowDown`, `smix press-key arrowDown`, `smix_press_key`
  with `"key": "arrowDown"`, `app.press_key(KeyName::ArrowDown)` in Rust,
  `app.pressKey(.arrowDown)` in Swift, `app.pressKey(KeyName.ARROW_DOWN)`
  in Kotlin, `app.pressKey('arrowDown')` in TypeScript. The arrow goes
  where the swipe would have looked: for a swipe up, which brings what is
  below into view, it is `arrowDown`. `scrollUntilVisible` on tvOS still
  presses arrows.

- **A flow's bare `scroll` goes to the runner on its own route, and a
  runner brought up by an earlier smix has to be brought up again.** The
  step used to be sent as a coordinate swipe. It now goes out on `POST
  /scroll-screen`, whose body says which way the scroll looks and carries
  the finger path the host computed: `{ direction, fromNx, fromNy, toNx,
  toNy }`. On iOS, watchOS and Android the runner makes that path with the
  function behind `/swipe-at-norm-coord`, so the gesture is the one a bare
  `scroll` made in 26. On an Apple TV, where 26 sent a touch nobody had
  verified, it presses the remote's arrow toward where the scroll looks: a
  bare `scroll` there is one press of the down arrow, and it is not
  refused the way a `swipe` is. A runner without the route answers 404
  with an empty body (iOS, watchOS, tvOS) or 501 `not_implemented`
  (Android), the answer each server gives for a path, or a method on a
  path, that it does not serve. The driver then reads the runner's
  `/health` once and the step fails with a hint that starts ``the runner
  answered that it has no `/scroll-screen` route`` and goes on with what
  that read found: the runner's version beside this smix's when they
  differ (``Its `/health` says it is runner 26.16.0; this smix is
  27.0.0``, and `smix runner down --device <device>`, then
  `smix runner up --device <device> --app <bundle-id>` brings up the one
  this smix ships, with `--platform android` on an Android device); that it
  is the Android runner being driven as an Apple device, with
  `--device <serial>` or `--platform android` to say so; that its `/health` does not name it
  the Android runner while it is being driven as an Android device, with
  `--device <udid>` or `--platform ios` if the port is an Apple runner's;
  that the versions are the same and this runner build does not serve the
  route; or, when `/health` could not be read or gives no version, the
  causes it may be, each with what to check. Every runner call of the iOS
  and the Android driver whose failure reaches the caller reports a runner
  without the route this way; the reads that only corroborate another
  answer do not fail on it. An Android
  failure keeps its `AndroidDriver::<method>:` message and its
  `DRIVER_ERROR` code. Such an answer is not asked for again: a wait, a
  read of the tree and a tap by selector that meet it fail at once, where
  they went on asking until their timeout. Rust: `Driver` gains the
  required method `scroll_screen`, `smix_input` gains `ScreenScroll` and
  `SwipeDirection::screen_scroll`, `HttpRunnerClient` gains
  `scroll_screen` and `identity`, and `smix_runner_client` gains the
  module `identity` with `RunnerIdentity` and `ANDROID_RUNNER_NAME`.

- **The Swift, Kotlin and TypeScript SDKs' `KeyName` has every key the Rust
  one has.** It gains the four arrows, `home`, `lock`, `volumeUp`,
  `volumeDown` and `back`: `.arrowDown` in Swift, `KeyName.ARROW_DOWN` in
  Kotlin, `'arrowDown'` in TypeScript. A Swift or Kotlin `switch` / `when`
  over `KeyName` without a default no longer compiles until it names them.

- **Every key of a flow file is read or refused.** A header key other than
  `appId` / `app` / `steps`, a key a verb does not read, another verb's
  option on a selector, a value on a verb that takes none (`stopApp`,
  `scroll`, `hideKeyboard`, `clearKeychain`, `stopRecording`,
  `expectLogClean`) used to be accepted and ignored; each now stops the flow
  before its first step, naming the key, the verb and what to write instead.
  maestro arguments smix does not act on are refused by name:
  `tapOn.retryTapIfNoChange`, `tapOn.waitToSettleTimeoutMs`, the selector
  keys `childOf`, `containsChild`, `containsDescendants`, `traits`, `width`,
  `height`, `tolerance`, `css`, `swipe.duration`, and the header's `name`,
  `tags`, `env`, `onFlowStart`, `onFlowComplete`, `jsEngine`, `ext`.
  The same holds inside a value: a nested mapping takes exactly its keys, a
  selector with two ways of finding an element (`id` beside `ocrText`,
  `fallback` beside anything) is refused instead of dropping one, and a
  value of the wrong type (`clearState: "yes"`, `nth: one`) is refused
  instead of reading as the default. `role` beside `id` / `label` / `text`
  is read now and narrows the match. `smix migrate` prints the refusals it
  finds with the parser's sentences, then parses the flow it wrote and
  prints the parser's first complaint. The list of what was ignored is in
  [Migrating to smix 27](docs/migrating-to-27.md); what each verb, each form
  of `expect` and each nested mapping reads is in the YAML reference.
- `stopApp`, `killApp` and `terminate` take the same values: bare they stop
  the flow's app, with an app id that app. `terminate: <appId>` used to stop
  the flow's own app and drop the id.
- `scroll: { element: <selector> }` is `scrollUntilVisible`, and `expect`
  takes `shown` with `timeoutMs`, so the smix spellings `smix migrate`
  writes for `scrollUntilVisible` and `extendedWaitUntil` parse. The codemod
  renames `timeout` and `max` in a mapping written on the step's line too,
  and leaves `back` with a value as `back`.
- Rust: `smix_adapter_maestro::SCROLL_UNTIL_VISIBLE_KEYS` is removed and
  `smix_verbs::SELECTOR_KEYS` holds selector keys only; a verb's keys are
  `smix_verbs::verb_keys(verb)`. `MigrateReport` has a new public field,
  `refused_keys`. `smix_verbs` gains `NESTED`, `nested_keys`,
  `CONDITION_KEYS`, `VerbKeys::forms` and `describe_keys`.

- Rust callers constructing or matching a named-field Maestro step now use its
  exported argument struct. See [Migrating to smix 27](docs/migrating-to-27.md)
  for the old and new syntax. Existing Maestro YAML and serialized steps retain
  their format.
- **Reading a device's holder has three answers.** In smix-lease,
  `procinfo::facts` and `procinfo::parent` return
  `Result<Option<_>, ProcUnreadable>`: `Ok(None)` is no such process, `Err`
  is a process table that could not answer. The new `smix_lease::holder`
  module has `identify_checked`, `probe_checked`, `HolderState` (`Ours`,
  `Exited`, `PidReused`, `Foreign`, `Unverifiable`), `foreign_holder`,
  `HolderUnreadable` and `may_end`; `HolderProbe`, `PsFacts`, `is_running`,
  `redacted` and `identify_self` live there and are re-exported where they
  were.
- **`LeaseError::Unverifiable { pid, why }`.** `store::collect_facts` and
  `store::record_boot` return it when a process the ledger names cannot be
  looked up, instead of reading it as exited.
- **`runner::down`, `down_including_unrecorded`, `down_taking_over`,
  `runner_android::down` and `down_with` return
  `Result<(), holder_gate::DownError>`**, which is `Refused` (nothing was
  ended) or `Failed` (something was attempted and did not finish).
  `runner::live_foreign_holder_on`, `runner::foreign_holder_refusal`,
  `runner_android::live_foreign_holder`, `live_foreign_holder_in` and
  `foreign_holder_refusal` are gone; `holder_gate::android_gate` and
  `ios_gate` take their place.
- **`reconcile::Outcome::Refused`.** A close refused because somebody
  else's run is on the device, or because whose it is could not be read.
  `reconcile::execute` stops at the first one; `execute_with` takes the
  close as a function.
- **`smix_lease::holder::HolderUnreadable::device` is a `holder::UnreadDevice`**
  (new: `Id`, or `BehindPort { port, ledger }`) where it was a `String`.
- **`smix_lease::CleanupExecutor::execute` and `reconcile::execute` take the
  device whose ledger owes the closes, before the actions.** An
  implementation of the trait changes its signature; a runner is closed by
  that device's own row.
- **`runner_android::down`, `down_with` and `uninstall` take no port.**
  An Android device has one runner, and `down` already acted on every
  forward onto it whatever port it was given; `uninstall` now removes those
  same forwards instead of the one port it was handed.
  `runner_android::ForwardReceipt`, `forward_receipt`, `down_verdict` and
  `settle_android_rows` are new, and `runner_rows::stop_forwards` stops an
  iOS runner's port forwarder and drops its row only once it stopped.
- **`smix_lease::store::identify` and `store::probe` are gone.** They read
  a process the table could not answer for as gone; use
  `holder::identify_checked` and `holder::probe_checked`. The new
  `store::proc_row` turns one `identify_checked` of a process just started
  into its ledger row, or an error.
- **`LeaseDir::device_ids`, `CheckoutLedgers::device_ids` and
  `store::survey` return `Result`.** A directory that does not exist is
  `Ok(vec![])`; one that cannot be read, or holds an entry whose name is not
  UTF-8, is an error.
- **`held::join` and `held::leave` take `alive` as
  `Fn(&ProcIdentity) -> Result<bool, String>`**, and return
  `LeaseError::Unverifiable` when it is an `Err`, writing nothing.
- **`smix_target::Host::port`, `target` and `recorded_runner_port` return
  `Result<_, TargetError>`.** `TargetError` gains `PortUnreadable { device,
  ledger, source }` with a typed `PortReadError`, `NoPlatform` and `BadEnvPort`. `Sources` has a `probe`
  method (defaulting to `holder::probe_checked`). `smix_target::env_port`,
  `env_port_here`, `BadEnvPort` and `RUNNER_PORT_ENV` are new.
- **`smix_sdk::runner_port_for` returns `Result<u16, smix_target::TargetError>`.**
- **smix-node: `new SmixNodeDriver(port)` throws for a port past 65535**
  instead of wrapping it to another port.
- **`smix_lease::scope::until_label` returns `Result<String, String>`**, an
  error for a `+N` span too large to count from now. `Scope::settle`,
  `Scope::acquire` and `Scope::renew` return `Result` for the same reason;
  `Scope::touch` still returns `bool`.
- **`smix_lease::scope::ScopeDir` fails with `smix_lease::scope::ScopeError`**
  in place of a `String`: `update`, `update_declared`, `remove`, `names`
  and `peek`, and `scope::valid_name`, which moved beside `ScopeDir` and
  keeps its path. The variants are `BadName`, `Undeclared`, `Absent`, `Io`,
  `Malformed`, `Unwritable` and `Unsettled`; displaying one gives the
  sentence the `String` held.
- **`smix_capsule::device_fence::check` fails with
  `smix_capsule::device_fence::Refused`** (`NoLedgerHome`, `LedgerUnread`,
  `Unanswered`) in place of a `String`; it converts into the same `String`.
- **`smix_simctl::keyboard::KeyboardError::Refused` is gone**: in its place
  `NotSet` and `NoClient` (the words CoreSimulator or SimulatorKit said, when
  it said any), `NoKeyMessage` and `NoLockMessage` (a message smix's own call
  did not make). Each keeps the fields its sentence is built from; the
  sentences are unchanged.
- **`smix_adb::AdbClient::start_emulator`, `start_emulator_on`,
  `start_emulator_on_with` and `start_emulator_on_without_window` fail with
  `smix_adb::EmulatorStartError`** (`NotAConsoleSerial`, `NoSdk`, `Spawn`) in
  place of `AdbError`.
- **`smix_lease::owners::runner_bundle_prefix`'s `path`, `record`,
  `recorded` and `forget` fail with `PrefixError`** (`BadId`, `DotId`,
  `NotAPrefix`, `Io`, `NotHeld`, `StillThere`) in place of a `String`;
  displaying one gives the sentence the `String` held.
- **`RecorderErrorReason::SerializeFailed` (`"serialize-failed"`)** in
  smix-authoring-ir. The maestro generator gives it when the YAML writer
  fails on a flow built from valid actions; it gave `MalformedAction`
  before, the same reason as a selector maestro YAML cannot express. With
  `--json`, `authoring generate` and `capture-taps` report it as
  `cause: "smix"`.
- **`AmendError::EmitFlow`** in smix-authoring-propose. `propose_and_amend`
  emits the flow's own steps before it asks the local `claude`; a step the
  flow file holds that maestro YAML cannot write back (a selector with
  `index`, for one) fails there, without a `claude` run. `AmendError::Emit`
  is left for steps the proposal changed. With `--json`, `authoring
  propose` reports the first as `cause: "flow"` and a selector the proposal
  brought in as `cause: "host"`; the message is the same `propose:
  Emit(…)` sentence for both.
- **`role: textField` also matches an iOS multi-line field.** A
  `UITextView` or SwiftUI `TextEditor`, which the iOS runner reports as
  `textView`, had no role, so no role selector matched it and a fill
  whose words were also a heading's could tap the heading. It now has the
  role `textField`, as Android's multi-line `EditText` already did; a
  `role: textField` selector on a screen with both kinds matches both, the
  first in tree order winning; pick one with `index:` or `id:`.

- **A fill or clear of a field that is not on screen fails, and types and
  clears nothing.** Every named field (`smix fill`, the SDK's `fill` /
  `clear`, `inputText` with `localizedText:`) is looked for as long as
  `tap` looks for its target, and a miss is `ELEMENT_NOT_FOUND` with the
  elements on screen, on both platforms; so does `smix_fill`. A flow that relied on
  the old result names the field it means, or taps it and then types with
  the scalar `inputText`.

- **For the library crates: `Driver::tap_for` is the method an
  implementation writes, and `tap` is provided.** `tap_for(selector,
  include, look_for)` is `tap` with how long to look for the element; the
  provided `tap` calls it with `TargetLook::usual()`. A type implementing
  `Driver` renames its `tap` to `tap_for` and takes the bound.
  `smix_sdk::tap_then_capture_with(driver, selector, look_for)` takes the
  same bound as its third argument.

- **`SMIX_TAP_OCR_POLL_MS` is gone.** A run that sees it set reports that it has no effect. The chain has one fixed default lookup bound and cadence.
- **A point in a fallback chain must come last.** A point before another layer is refused at parse time. The last point is touched only if the bound ends without a named match, or after one pass with a zero bound. A chain with only a point taps it immediately.
- **Nine Rust SDK methods take a lookup duration.** Pass a final `look_for: Duration` to `App::tap`, `tap_then_capture`, `tap_by_text_ocr`, `long_press`, `fill`, `locate`, `drag_between`, `assert_visible` and `assert_not_visible`. `TargetLook::usual()` is the 5 s bound, and `Duration::ZERO` looks once.
- **Eight more Rust SDK methods take a lookup duration.** Pass a final `look_for: Duration` to `App::double_tap`, `tap_burst`, `long_press_capturing`, `clear`, `set_text`, `swipe_from`, `copy_text_from` and `tap_with_mode`, as `App::tap` takes it. Under them, `Driver::double_tap`, `tap_burst`, `tap_with_mode`, `set_text` and `clear` take the same duration as their last argument. Code generated by the recorder passes `TargetLook::usual()`, the bound these methods used before.
- **`Driver` implementations provide `long_press_for` and `fill_for`.** Both take a final lookup duration. The trait's `long_press` and `fill` use `TargetLook::usual()`.
- **`smix_driver::locate_for` replaces `smix_driver::locate`.** Pass a lookup duration as the last argument.
- **Swift, Kotlin and TypeScript `fill` empty the field first and return
  the reading.** `fill` no longer accepts the focused selector and fails
  for an element without an identifier. To type where the focus is, or after what a
  field holds, tap and call the new `inputText`. A `NodeDriver` of your own
  needs the new method `fill`.

- **A named fill or clear types or deletes only when the runner saw the
  keyboard focus in the field it tapped, on both platforms.** smix tells
  the runner what it tapped: its identifier and label and the place of the
  tap, and on Android the element's words and bounds too. The
  runner clears and types only in a focused field that is that element,
  under it or drawn inside it, or, when no element carries those any
  more, at the place it was tapped: on iOS a focused element whose frame
  holds the point, on Android a focused field inside the bounds. When
  several fields share a name, it is the one whose frame holds the place
  of the tap: give each field an identifier of its own. A fill or clear that
  names a frame or a caption whose identifier a field also carries is refused,
  with this version's runner, when the tap does not put the focus in a field
  at that place: name the field itself. Swift, Kotlin and
  TypeScript `fill`, and their `inputText` given the id that was tapped, send
  only the identifier: when the runner still sees several fields with it as
  the wait for the focus ends, it refuses the request. These SDKs' `fill` is
  refused before the tap when, of what the selector matched, nothing with the
  identifier it would send is or holds what smix reads as a text field, and
  another element carries that identifier; when the runner sees two or more text
  fields with it, the runner refuses instead. Give the field an identifier of its own and
  fill by it. A TypeScript or Kotlin caller who
  passes a `resolver` of their own and calls `fill` passes a `fillResolver`
  too. Every
  other look is made again for up to 6 s, and then `fill`, `clear`, flow
  `inputText`, `setText` (Android only), the Rust SDK's `fill` and
  `clear`, and Swift, Kotlin and TypeScript `fill` fail with `ELEMENT_NOT_FOUND`, with
  nothing sent in that request. An iOS fill first allows 2 s for any
  focus or keyboard to appear, and stops there when neither does. On
  Android a field needs a focused node
  that takes text; a fill fails with `ELEMENT_NOT_FOUND` whether the clear
  or the typing after it was refused, and one whose clear went through
  says what the clear did to the field. In 26 a fill or clear could act on
  another field and still report success. Each Android
  set and each batch of delete keys goes out only while the field still
  holds the focus, and a clear that lost it answers `focus_left` and sends nothing more. On iOS
  `--force-key-events` sends the keys anyway after one look: the result
  is then not verified, and text the field already held may remain. On
  Android the flag does not change the refusal. The answer of a 26 runner
  does not say where the focus was: it is read as not verified, and the
  warning gives the commands that replace it.
- **`inputText` into words found by OCR or into an anchored place can fail
  where it typed before.** smix taps the place once and looks for it once
  more; when that second look fails or finds nothing, the point that was
  tapped is the one checked. The text is typed only when the focused field's
  frame holds that place, on Android a focused field that takes text.
  Otherwise the step fails with `ELEMENT_NOT_FOUND` and types nothing. On iOS
  `--force-key-events` sends it even then, appended to whatever holds the
  focus with nothing cleared, and the result is not verified. Otherwise such
  a step replaces the field's text, as one aimed at a named field does: the
  field is emptied first, and the clear goes only where the text would.
  To keep adding to what the field holds, tap the place, then use the plain
  form `inputText: "text"`. `method: setText` at a place is Android only, as
  it is at a field.
- **Rust: `Driver` and `AppLike` have new required methods.** `Driver`
  implementors must add `fill_at`. `AppLike` implementors must add `fill_at`
  and `set_text_at`. `PlaceTap::Make` asks for the tap; a caller that tapped
  the place itself passes `PlaceTap::made(platform).await`. `Driver::fill_at` takes `clear_first`; the place forms
  of a flow and of `App` always pass `true`.
- **The iOS runner's `/fill`, `/clear` and `/input-text` refuse before any
  key when the focus is not seen in the target.** `tapped` names the
  target by `identifier`, `label` or `point`; the refusals are
  `focus_not_in_target`, which can carry `tappedSeen: false`, and
  `focus_not_seen`. A selector that
  names a field is taken as the target of the request. A named field that
  matched and could not be read answers `field_not_read`. The three
  routes read `Input-Dispatch-Mode` on each request; with `key-events`
  and a look that does not see the focus in the target, the answer is
  `unread` with `unreadBecause: "focus_not_judged"` and the look's
  `focusJudged`.
- **A hint about a runner older than this smix gives the two commands that
  replace it.** On iOS `smix runner up`, with `--force` or without, keeps a
  runner that answers for the same device and app, whatever its version, so
  the hint is `smix runner down --device <device>` and then `smix runner up`,
  on both platforms. Where the platform is known the command is the one for
  it; elsewhere it says `--platform android` is for an Android device that is
  not registered. For the library crates: `smix_runner_wire::bring_up` holds
  the sentences, and `smix_driver` re-exports it.
- **For the library crates: `HttpRunnerClient::input_text_at` and
  `clear_text_at` are gone.** They named a field by a point that no
  runner reads. Use `input_text_in` and `clear_text_in`, which name it by
  its box and what was tapped.
- **For the library crates: `HttpRunnerClient::input_text_in`,
  `set_text_in_tapped` and `clear_text_in` take one more argument,
  `field_note`**, the number a fill's focus tap answered, and
  `smix_runner_wire::typed::Tapped` has a new public field, `shared`, so a
  struct literal of it outside the crate needs the field. Pass `None` and
  `false` for what they did before.
- **For the library crates: `ExpectationFailure` has a new public field,
  `advice_beside_key_events`**, so a struct literal of it outside the
  crate needs the field. It keeps the part of `hint` that is not about
  key events, so each surface can name its own option
  (`--force-key-events`, `forceKeyEvents`, `with_force_key_events(true)`)
  or leave it out, as on Android.
- **For the library crates: `smix-mcp`'s `resolve_use` and `resolve_use_on`
  return a `Target`** (`id`, `kind`, `port`) in place of a UDID and a port,
  `Bound` has a new public field, `kind`, and `SessionState::from_env` takes
  an `Option<Target>`. `tap_report::read_once` takes the platform the app
  drives as its last argument, and `ReadBack::of_release` takes a `Released`
  in place of a `Stopped`.
- **For the library crates: `HttpRunnerClient::set_orientation` is
  removed.** Nothing in smix called it. Use `turn_answer` on an iOS
  runner, which returns an orientation reported otherwise as
  `TurnAnswer::ReadOtherwise` rather than a `Refused` error, or `turn` on
  an Android runner.
- **A tap by identifier names how long the runner looks for the element.**
  For the library crates: `HttpRunnerClient::tap` and `tap_by_id` are gone;
  use `tap_within` and `tap_by_id_within`, which take the bound as their last
  argument, and read `.ok` of what `tap_by_id_within` returns for the old
  `bool`. `BindingDriver::tap_by_id` takes `look_for: Duration` after the id.
  UniFFI's `tap_by_id` takes `look_bound_ms` after the id, so Swift's
  `SmixSession.tapById` is `tapById(id:lookBoundMs:cancel:)`; Kotlin's
  `Session.tapById` takes `lookFor: Duration` and refuses a negative one; the
  Node addon's `SmixNodeDriver.tapById` and the TypeScript `NodeDriver.tapById`
  take `lookBoundMs` and refuse one that is not a whole number of
  milliseconds from zero up. A bound longer than the runner lets one request
  run is refused unsent. `Duration::ZERO` or `0` looks once. `App.tap` and
  `App.fill` in the three SDKs pass what is left of their timeout, at most
  that longest bound, and need no change.

- **An odd number of launch arguments is refused on Android.** The arguments
  of `launchApp` and `smix sim launch` are string extras there, a name and
  then its value, and one left without a value was dropped without a word:
  `["--debug"]` started the app with nothing. The set is refused before
  the app is stopped or cleared. A name or value with a space, a quote or a
  `$` now arrives as it is, where the device's shell used to split or
  expand it, and so does an activity whose class name has a `$`.

### Changed

- **An `optional: true` block does not skip a launch, a stop or a turn that
  reads back as something else.** `launchApp`, `stopApp`, `killApp` on a
  simulator or an Android device, and `setOrientation` on an iPhone or iPad
  simulator that does not fold, passed in 26 without a read. A reading that differs now fails the step with
  `ASSERTION_FAILED`, `read` and `judgesTheScreen: false`, inside an optional
  block too. A `setEnvironment` setting read back as another value, and an
  Android turn that did not take, failed such a block in 26 as well, as
  `DRIVER_ERROR`; the code is now `ASSERTION_FAILED`. `TAP_MISSED` and a
  typing step whose field reads other text also carry `read`, and an optional
  block still skips them. In Rust, `ExpectationFailure::judges_the_screen`
  says this of one failure.

- **The record of a capsule is kept by the machine**, in
  `capsules/<UDID>.json` under the machine directory, not in the checkout's
  store, so `smix capsule down` works from any directory. While a checkout
  holds a capsule record an older smix wrote, `capsule up` there refuses, and
  `capsule down` names it and stops nothing when this smix has no capsule there.
- **A runner's command refuses a device in the platform table's words.**
  `smix runner cycle` and `supervise` on Android, `runner uninstall` on iOS,
  `runner forward` anywhere but on a physical iPhone or iPad, and `capsule up` and `down`
  anywhere but on a simulator say `<device> cannot do this: …` and `Instead:
  …`. `runner forward` on a simulator or an Android device named usbmux. The
  exit code stays 1 and the cause `flow`.
- **A device ledger that does not parse is no longer said to be yours to
  delete.** The error told its reader to inspect the file and delete it. It
  says now that every smix on the machine reads it, that the person at the
  machine decides, and that `smix lease clear` sets it aside.
- **`smix_use` lets the device it was driving go before it takes another.** 26
  left the first device's runner up and its lease in this session's name. Now
  the runner is stopped when this session drove it, the structured result says
  under `released` whether it was read to be gone, and the switch is refused,
  with the session still on the first device, when that one cannot be let go or
  somebody holds the next.
- **`smix_devices` lists more than simulators.** The answer is an array as
  before, and each row has five more keys, `kind`, `platform`, `alias`,
  `usable` and `why`: running Android emulators and every registered device
  are in it. `udid` is `null` for a registered emulator that is not up. A
  list that could not be read is said in a second text; it was an error.
- **A release that failed leaves the device bound.** A `smix_release` that
  could not stop the runner forgot the device all the same, so
  `smix_session_state` said nothing was bound and a second `smix_release` had
  nothing to release. The device now stays bound and the error says what may
  still be there; an idle release that failed is tried again after as long.
- **An idle device that is not the session's to give back is only unbound.**
  The MCP server stopped the runner of a device `SMIX_UDID` named even when no
  tool had driven it and somebody else had started that runner. An Android
  device is given back when the session holds its lease; an iOS one also when a
  tool has driven it since it was bound.
- **`smix_use` says what to run for a device it does not drive.** An
  unregistered phone, an iPhone, and an alias whose emulator is not up each
  have their own sentence.
- **The refusal of a destructive action on a phone says whose decision it
  is.** Before it names `smix sim allow-destructive` it says that this is for
  the phone's owner to decide and that whoever acts for them asks first. The
  command line, flows, the SDK and the MCP tools give the same sentence.
- **A tool refused because another session holds the device names that
  session** by its process and since when it runs, and says to wait, to ask
  whoever runs it or to use another device. It no longer advises
  `--take-over`; the command line still does.
- **A Compose text field in an app that carries the probe has the role
  `textField`.** It had none unless the app gave it one, so `role: textField`
  passed it by; through the accessibility tree it always had the role. A
  role the app gave is kept. Its `rawType` was `Other` and is
  `android.widget.EditText`, which accessibility says too of a field without
  a role of its own; of one with a role it can say that role's class, such
  as `android.widget.Spinner`. A `fill` by a name that a caption and such a
  field share goes to the field.
- **A `fill` on Android that names a container taps the one field in it, a
  Compose field that the probe read included.** Those did not count, so the
  container itself was tapped, or the one `EditText` beside them. What counts
  now is a field with the role `textField`, `secureTextField` or
  `searchField`, and a Compose field that the probe read with a role of its
  own, as a drop-down has. A native `AutoCompleteTextView` does not count, as
  before, nor, without the probe, a Compose field with a drop-down's role.
  With two or more, the container itself is tapped, as before.
- **A fill of a container that holds several inputs says which one, on both
  platforms.** A refusal, of a clear too, names each input by its id, else its
  label or placeholder, else its role. A fill that went in has a `warning`
  that names the field that took the text, or says that smix did not see
  which one. The runners say it in `focused` of the answer to `/fill` and
  `/input-text`. A fill through the Swift, Kotlin or TypeScript SDK does not
  name the inputs yet.
- **`smix --help` lists every command by family, each `smix sim` command's
  help says which kinds of device it works on, and `smix run --help` says
  how many flow verbs there are.** The three are worked out from the
  command tree, the platform tables and the verb table. The list of
  categories in 26 left out twenty commands. `smix sim keychain-reset`,
  `smix lease release --device` and `smix lease renew` describe what they
  take, `smix sim install` no longer says it refuses an iPhone, and `smix
  sim locale` says which of its words are about a simulator.
- **Every `smix sim` refusal says why and what to do instead.** `boot`,
  `shutdown`, `delete`, `erase`, `repair`, `posture`, `lock`,
  `notification`, `orientation`, `accessibility`, `settings`, `locale`,
  `navigation`, `split`, `keyboard`, `push` and `exec` said only that the
  command `has no path to` the device and which kinds it works on. They now
  answer `<device> cannot do this: <why>` and `Instead: <what to do>`, as
  the other `sim` commands do. Exit code and cause are unchanged.
  `erase`, `delete`, `repair` and `exec` on a phone still ask for its
  opt-in first.
- **An unregistered reference is no longer refused as an iOS Simulator.**
  `sim reverse`, `wake`, `stay-awake`, `frontmost`, `navigation` and
  `split` read the kind of device before resolving it, so a phone's serial
  got a simulator's refusal. They now print what `smix sim resolve` prints
  for the reference.
- The platform table's cell for `send_push` on an emulator is `Works`. It
  said Android had no such facility while the SDK sent the broadcast the
  app's receiver answers.
- **A fill fails when the field settles on other text.** In 26 a fill
  could succeed without its final text having been read. In 27, on both
  platforms, a fill fails when two reads in a row agree on other text.
  While the field shows nothing of the expected text yet, or only its
  beginning, smix first keeps reading, for up to 3 s by default. This
  also applies to flow typing steps, including
  `pasteText` on iOS. Android now reports `ASSERTION_FAILED` and cause
  `app` in place of `DRIVER_ERROR` and cause `smix`. An enclosing
  `runFlow` or `repeat` with `optional: true` now skips a typing
  mismatch and records the reading.
- **Android verifies a fill on two equal reads 100 ms apart.** A field
  that takes the text at once costs one extra read and one 100 ms pause
  in the host-side runner test. With `reads`, Android skips the
  per-chunk checks and does not resend dropped keys.
- **Long field readings are cut in messages and structured results.**
  Messages give the full length in Unicode code points.
- **Typing returns a reading to Rust callers.** `App::fill`,
  `App::set_text` and `App::paste_text` return `TypedRead`.
  `App::fill_with`, `App::set_text_with`, `App::paste_text`,
  `Driver::fill_for`, `Driver::set_text` and `Driver::clear` take
  `&TypedAsk`. `Driver::clear` and
  `App::clear` return `Cleared`. `AppLike` uses the corresponding
  signatures. `BindingDriver::input_text` takes `&TypedAsk` and the
  tapped id and returns `TypedRead`. UniFFI `input_text` and Node
  `inputText` take `reads`, `secret` and the tapped id and return the
  reading. `ExpectationFailure` has new public `typed` and
  `typed_verb` fields for typing failures, and a new public `focus`
  field, set when the runner answers `focus_not_in_target` or
  `focus_not_seen`: whether it said that what was tapped was missing
  from its view, what held the keyboard focus, and how long it waited.
- **`HttpRunnerClient` typing and clearing methods return
  `TypedAnswer`.** The methods are `fill`, `fill_paced`, `clear`,
  `clear_text`, `clear_text_in`, `input_text`, `input_text_in`,
  `set_text`, `set_text_in` and `set_text_in_tapped`. Use the new public `ReadBounds` type to
  supply the applicable read and focus intervals to the methods that
  take it. `paced_fill_budget` now takes the read, clear and focus
  bounds. `clear_budget` computes the iOS clear budget from the
  clear and focus bounds.
- **Android's `/input-text` replaces five reply keys.** `text`,
  `textLength`, `before`, `held` and `lastRead` give way to
  `typedLength`, `beforeLength`, `heldLength` and `lastReadLength`.
  `heldText` is available for a plain field that differs or is still
  changing when the request does not declare a secret.
- **Android `fill`, `fill --set-text`, flow `inputText` and
  `setText`, and `clear` prefer an input field among selector
  matches**, as on iOS. `fill` and `inputText` on both platforms, and
  `fill --set-text` and `setText`, which only Android has, fail with
  `ELEMENT_NOT_FOUND` if the runner does not see the focus in what they
  tapped after looking for up to 6 s, and nothing is sent in that request. On iOS that is before any key; an
  Android fill sends its clear first, and one refused after it says what the clear
  did to the field.
  Swift, Kotlin and TypeScript `fill` fail with `ELEMENT_NOT_FOUND`
  and type nothing when the runner did not see the focus in what they
  tapped; on Android the field may already have been emptied.
  `App::clear` is refused with `ELEMENT_NOT_FOUND` and deletes nothing
  when the runner does not see the focus in the element it tapped.
  A fill of a field with an identifier or a label whose focus is already
  where the tap went adds no request or wait to judge focus, unless two or
  more fields carry its name or lie under an element that does: the tree is
  then read once more after the tap. So it is when the selector names an
  element that is no field and holds none, such as a frame beside its input,
  and another element has that name.
- **A clear that leaves text repeats once.** The Android `/clear-text`
  route can take 31 s, up from 19 s: 2 s for the second clear and 10 s for
  the keys of the first.
- **An Android clear deletes by keys, and an app can notice.** `fill`,
  `clear` and a flow's `inputText` with a target select all the text
  (`Ctrl+A`) and press Delete, except in a Compose field and before Android
  14, where the text is set to nothing as before. An app that acts on those
  keys itself hears them; `fill --set-text` sends no key, and fails on a
  field that refuses to have its text set. A fill's result says `clearedBy`,
  and a `--reads` failure after a clear by a set says that a keyboard that
  has just started can have refused the first keys. In Rust,
  `HttpRunnerClient::clear_text` and `clear_text_in` take one more argument,
  `set_first`. See
  [migrating to 27](docs/migrating-to-27.md#an-android-clear-deletes-by-keys).

- **`ocrText:` targets get the same 5 s default lookup as tree selectors**, including in taps that used to look once.
- **Fallback chains share one 5 s lookup bound.** Previously, each layer in a flow tap could spend 5 s and a chain without OCR made only one pass. Now every pass tries the layers in order and stops at the first present layer.
- **A covered layer counts as absent on that pass** when the tap walks a fallback chain.
- **A tap on an element under the keyboard's row of suggestions touches nothing.** On iOS the keyboard now covers the row drawn above its keys as well as the keys. Before, a tap on a button between the two pressed a suggestion and answered `verified: true`; now it touches the part above the row, or, when none shows, fails with `NOT_VISIBLE` and touches nothing. Keys, suggestions and point taps are touched as before.
- **A push the simulator drops for an app with no answer to its notification prompt says it has not asked, or its answer was reset**, since the simulator reads the same for both.
- **Drag looks for both ends together within one bound**, including OCR ends, and uses the centre of the visible part of a partly off-screen tree element.
- **An anchored `tapOn` waits up to 5 s for its anchor.**
- **A swipe over an element waits up to 5 s for it.** With an OCR target, both endpoints come from the same OCR read.
- **A pinch about an element waits up to 5 s for it.**
- **Clearing the focused field does not tap.** `App::clear` can clear the current focus directly.
- **`inputSecret` with an `ocrText:` target uses the same lookup and focus path as `inputText`.**
- **`smix_assert_not_visible` waits up to 5 s for a target to leave**, and `App::assert_not_visible` takes a caller-supplied duration for that wait. An already absent target passes on the first look.
- **`copyTextFrom` waits up to 5 s for its source.**
- **`App::swipe_from` waits up to 5 s for the starting element.**
- **Swift `App.tap` honours its `timeout` and `App.fill` takes one**, with a 5 s default and zero for one look.
- **Kotlin `App.tap` honours its `timeout` and `App.fill` takes one**, with a 5 s default and zero for one look.
- **TypeScript `App.tap` honours its `timeoutMs` option and `App.fill` takes one**, with a 5 s default and zero for one look.
- **The Rust SDK's issued-action ledger omits taps and fills whose named targets were never found.**
- **`inputText`, `setText` and `inputSecret` fail as not found for a missing `ocrText:` or anchored target, and type nothing.**


- **`smix runner up` on iOS refuses a port that is recorded for another
  device's runner or port forward while that process is running, also when
  nothing answers there.** It exits 1 with `cause: host` before a runner is
  built or started, names the device, and says how to go on: another
  `--runner-port`, or `smix runner down --device <UDID>` for the other one.
  26.16.0 started a second runner there, and after that a command given the
  port could stop neither. Two bring-ups started at the same moment on one port
  no longer both stay. Rust: the new error variants can break an exhaustive
  `match`; see [Migrating to smix 27](docs/migrating-to-27.md).
- **A port with two running runners recorded on it is refused with a command
  for each.** The sentence names the port, the devices and their pids, and
  `smix runner down --device <UDID>` for each in place of one general hint.
- A failed `runner up` on iOS, `capsule up` or `runner cycle` that
  started something adds a line after its own words naming what it
  leaves: the simulator it booted (`Left on <udid>: the simulator this
  command booted stays booted`), the runner up and recorded on its port,
  a supervisor no row records, a capture with no rollback token, a runner
  and capture with no capsule state for `capsule down` to find, or that
  the runner a cycle stopped was not replaced. Exit codes are unchanged.

- **`smix run --fail-fast` answers for the flows it did not run.** With
  `--json` each flow after the one that stopped the run prints `flow`,
  `runOutcome: "notRun"` and `because` (the path of the flow that stopped
  the run); it has no `ok` and no `cause`, because it did not fail. With
  `--junit` it is a `<testsuite>` with `skipped="1"`, `failures="0"` and a
  `<skipped>` case. In every format stderr says once how many flows were
  not run and where the run stopped. 26 printed nothing for them. For the
  library crates: `smix_adapter_maestro::junit_not_run` is new.
- **`smix run --nodes --junit` prints one JUnit document.** Each node
  prints its own and this machine merges them into one `<testsuites>`,
  each `<testsuite>` naming its node in `hostname`; a node's device that
  exited non-zero and printed no suite is a suite holding `<error>`. 26
  ignored `--junit` here and printed the JSON document.
- **In the `run --nodes` document, a node that failed and answered for no
  flow says so.** Beside `cause` and `flows: []` it has `runOutcome:
  "failure"` and `error`, the names a flow stopped before its first step
  uses; the sentence ends `none of its flows reached a step`.
- **A command sent with `--host` names its kind to the machine's lock.**
  Where the other machine has `bench-lock`, the lock is taken with `--key
  smix:<project>:<command>`: the project is the owner (`--owner` /
  `SMIX_OWNER`) up to its first colon, `-` without one, and the command is
  its words joined by `-` (`smix:shop:tap` for the owner
  `shop:q477acc`, `smix:-:sim-boot` with none; the declaration kept
  while a booted device stays up is `smix:shop:sim-boot-keeper`), the
  same on every run. A non-empty `BENCH_LOCK_KEY` where `smix` is called
  is used as the command's key instead, unchanged, and the declaration
  takes it with `-keeper` added. A boot on the machine itself under
  `SMIX_BOOT_LOCK` is given no key. For a command that boots nothing, the
  lock's `--until` note names the command by its words (`smix runner
  down`), without the first argument typed after it. An `--owner` typed
  with `--host` is checked before anything is sent, and the note of a
  boot names it.
- **An MCP tool that changes something says whether the change was read
  back.** `smix_tap`, `smix_tap_then_screenshot`, `smix_long_press`,
  `smix_fill`, `smix_scroll`, `smix_swipe`, `smix_drag`, `smix_press_key`,
  `smix_use`, `smix_release`, `smix_launch_app` and `smix_stop_app` end
  their text with `verified: true` or `verified: false — <why>` and carry
  `ok`, `verified` and `why` in the structured result. A tap is verified by
  the check of where it landed (in a fallback chain, on the layer that
  answered), a fill by the field's value, read by the runner at two looks
  in a row (on iOS a value equal to the placeholder cannot be told from
  the placeholder, so that fill is not verified), a scroll by
  the look that found the element wholly in view, a launch and a stop by
  the simulator's list of running apps, `smix_use` by the runner's port
  answering `/health`, and `smix_release` by that port refusing a
  connection — a read that timed out or answered another status verifies
  neither, and a release with nothing bound is `verified: false`.
  `smix_swipe` and `smix_drag` are always `verified: false`, with
  the reason `smix swipe` and `smix drag` give;
  `smix_press_key` is verified by the focused element being another one
  after the key where the runner reports the keyboard state, and gives
  `smix press-key`'s reason otherwise; `smix_long_press` is always
  `verified: false`, because the check of where it
  landed reaches the caller only as a failure. The `not verified: <why>`
  line of `smix_tap` and `smix_tap_then_screenshot` is now that last line.

- **On an iPhone or iPad, tab, escape, the arrows and key combinations are
  hardware keys, and a hardware keyboard is connected by a setting.**
  `smix sim settings --device <udid> hardware-keyboard=on|off` connects or
  disconnects an iPhone or iPad simulator's hardware keyboard through
  CoreSimulator (the Mac's Simulator.app preferences are not written) and
  is read back through a runner on the device; with no runner up it is
  sent and reported `verified: false`. `on` is also written down on this
  machine and `off` removes it: a key is a hardware key only on a
  simulator whose keyboard was set on through smix and that reports one
  connected. A keyboard the device reports that smix did not set sends no
  hardware key (the read form shows `off` with a note), and one set on
  that the device no longer reports fails the key and reads as unknown,
  each with its sentence. `pressKey`, `smix press-key` and
  `smix_press_key` route by that state and never change it: connected, every keyboard key (return,
  delete, tab, space, escape, the arrows) and every combination
  (`shift+tab`, `cmd+a`) is pressed from the Mac as Simulator.app sends
  its keys, so Tab and Shift-Tab move focus between groups of controls,
  the arrows inside a group, and Return and Escape reach the app's key
  commands; not connected, return, space and delete stay the software
  keyboard's keys, and tab, escape, the arrows and combinations fail with
  a sentence naming the setting. Before, tab, escape and the arrows were
  sent as text — a typed character or nothing — and reported as pressed,
  and iOS refused every combination. A physical iPhone or iPad is treated
  as not connected (hardware keys are not measured there); Apple TV and
  Apple Watch keys are unchanged. `smix press-key` and `smix_press_key`
  take a combination, and on an iPhone or iPad `smix press-key` prints how
  the key was sent and the focused element before and after it
  (`before.focused`, `after.focused`, `after.hardwareKeyboard`,
  `after.hardwareKeyboardSet`, `after.sentAs`), `verified: true` only when
  both reads read the focus and it is on another element.
  The setting is refused by name on Apple Watch, Apple TV and Apple Vision
  Pro simulators, on Android and on physical devices, and is not kept as
  a `--default`. See
  [the migration guide](docs/migrating-to-27.md#tab-escape-and-the-arrows-on-an-iphone-or-ipad-are-hardware-keys).
- **`smix sim keyboard <keys>` is refused beside a runner only while Full
  Keyboard Access is on.** With it off, keys are sent with a runner up as
  without one. It takes digits and `f1`–`f12` besides the letters, and it
  sends keys without connecting a hardware keyboard.

- **Every command spells a device, an app, the runner's port and a
  duration one way.** A script written for 26 needs its `smix` lines
  changed; a 26 spelling exits 2 with one sentence that names the
  replacement. [Migrating to smix 27](docs/migrating-to-27.md) has each one
  with an example.
  - **Device.** The bare device argument of the `sim` commands, `runner
    up`, `runner down`, `runner forward`, `lease status`, `lease reconcile`,
    `lease claim`, `lease release`, `record start`, `record stop`, `record
    status`, `capsule up` and `capsule down` is `--device <DEVICE>`. `sim
    register --udid` and `sim budget --for` are `--device`. `sim create
    --device`, a hardware profile, is `--profile`. `smix run` reads
    `SMIX_DEVICE` where it read `SMIX_UDID`.
  - **App.** The bare bundle id of `sim launch`, `sim terminate`, `sim
    uninstall`, `sim clear-data` and `sim permission` is `--app <APP>`, and
    so are `--bundle` (`runner up`, `capsule up`, `sim push`, `sim
    notification list`, `sim notification tap`), `--bundle-id` (`run`) and
    `--app-id` (`authoring`). `authoring propose --bundle`, a directory, is
    `--bundle-dir`.
  - **Runner port.** `--port` on the acting, reading and authoring commands,
    `sim notification tap` and `sim orientation` is `--runner-port`; `run`
    no longer takes `--port` as a second name for it. `runner forward
    --port`, the port on the device, is `--device-port`.
  - **Durations are in milliseconds and say so.** `wait-for --timeout` and
    `sim log --timeout` (seconds) are `--timeout-ms`; `sim boot --wait` and
    `sim budget --wait` (seconds) are `--wait-ms`; `lease acquire
    --max-wait` (seconds) is `--max-wait-ms` and `lease acquire --idle`
    (minutes) is `--idle-ms`; the authoring recorders' `--duration` and
    `--duration-secs` (seconds) are `--duration-ms`; `run
    --gate-signal-timeout`, already milliseconds, is
    `--gate-signal-timeout-ms`.
  - **Merged, renamed, removed.** `smix init` is `smix sim register <ALIAS>
    --device <DEVICE>`, and its `--app` is `smix sim install`. `smix sim
    migrate` is `smix lease migrate`. `authoring tap-record` is `authoring
    capture-taps` and `authoring record` is `authoring sample-tree`.
    `smix run-script` is gone: a shell script of `smix` commands, or a flow,
    does the same. `smix swipe <DIRECTION>` is `smix swipe --direction`
    with the opposite word, because the direction is the finger's now (see
    the swipe entry above). `sim boot --no-window`, which did nothing, is gone.
  - **Every command takes `--json` and prints one object.** `ok` sits beside
    the command's own fields, with nothing wrapped around them. `sim exec`,
    `runner forward`, `runner supervise` and `guard lifecycle` are the four
    without it. Six more commands printed a bare array and now print it as
    a field: `sim list --json` and `sim list --registered --json` under
    `devices`, `sim crashes --json` under `crashes`, `sim notification list
    --json` under `notifications`, `system-popups --json` under `popups`,
    `lease history --json` under `departures`, and `lease status --scope
    --json` with no name under `scopes`. A script
    reads the field; every row keeps the fields it had, and a `sim list`
    row gains `id` and `kind`; a `sim list --registered` row spells `kind`
    with the same words (`physical-ios`, not `physicalIos`). `sim frontmost
    --json` prints `package` and
    `activity` as `null` where it printed a bare `null`. A command with
    nothing of its own to print, and one that failed before it had a
    result, prints `{"ok", "verb"}`, and what a runner's bring-up says
    as it goes is on stderr; `find --json` prints `exists`, `selector` and
    `reachable`, `wait-for --json` prints `found` and `waitedMs`, `migrate
    --json` prints `migrated` and `warnings`. `sim log
    --json` prints one object a line. `sim screenshot … - --json` is
    refused, since both would write to stdout. `describe --compact --json`
    prints the object.
  - **A command that changes something prints whether the change was read
    back.** With `--json`, the commands that touch, type and gesture (`tap`,
    `long-press`, `fill`, `scroll`, `hide-keyboard`, `system-popup-action`,
    `window-size`, `press-key`, `swipe`, `pinch`, `rotate-crown`, `drag`,
    `hover`) print one result: `ok`, `device` (`id` and `kind`, or `null`),
    `verb`, `before`, `after`, `verified` and `why`. `verified` is the hit
    check for `tap` and `long-press`, the field read again for `fill`, the
    tree read again for `hide-keyboard` (until the keyboard is out of it,
    for up to 2 s: a keyboard still leaving is in the tree for a moment
    after the runner answers), the popups listed again for
    `system-popup-action`, the size read back for `window-size` (in dp and
    in the runner's pixels), what the runner saw of the screen for
    `press-key back` (true only for a title or screen it saw change), the
    tree read after the last swipe for `scroll` (a target found by OCR is
    not verified); `swipe`, `pinch`, `rotate-crown`, `drag`, `hover` and
    every key but `back` say `verified: false` and why nothing can be
    read. A command addressed by runner port alone names the device whose
    runner this machine recorded on that port. How a result that differs
    or could not be judged ends is in the Breaking entry "A reading that
    differs fails its command".
  - **The `sim` commands that change a device print the same result.** `sim boot`,
    `shutdown`, `create`, `delete`, `install`, `uninstall`, `launch`,
    `terminate`, `repair`, `register`, `unregister`, `allow-destructive`
    and `notification tap` read the device list, the package list, the
    process list, the registry on disk or the notification list after they
    act; `sim clear-data` reads a simulator's sandbox and says why Android
    is not read; `sim erase`, `openurl`, `push` and `keychain-reset` say
    `verified: false` and why nothing can be read (`openurl` on Android
    carries the app in front afterwards as `after.front`). `sim settings`,
    `accessibility`, `locale`, `permission`, `lock`, `wake`, `stay-awake`,
    `navigation`, `split`, `reverse`, `orientation`, `posture` and
    `keyboard --full-access` carry what was read in `before` and `after`.
    The exit code of a read that disagrees or could not be judged is in
    the Breaking entry "A reading that differs fails its command"; a
    script that used exit 0 as proof that the change took reads
    `verified`. `sim locale --reboot` does not reboot a simulator whose
    locale does not read as asked. `sim permission` on Android refuses a
    permission only iOS has (exit 2), where 26 sent nothing and exited 0.
    On a simulator it refuses `bluetooth`, `health`, `faceid` and
    `homekit` by name (exit 2, where 26 exited 1) and sends nothing:
    `simctl privacy` has no service for them, and its `Operation not
    permitted` was all the command had to say. A flow's `setPermissions`
    refuses the same four the same way: the step fails with `cause: flow`
    and nothing is sent.
    `sim settings --json` and `sim accessibility --json` name `device` as
    `{"id", "kind"}`, and the forms that change a setting print the result
    with the settings under `before` and `after`.
  - **`smix sim boot` says `booted:` last.** The line is printed after
    `locale:` and `settings:`, once smix's own calls on the device are
    done; when one of them fails it is not printed, the command exits 1
    and says the device is still running. An emulator is asked once more
    for its boot id before the line, and one that no longer answers as the
    boot that came up fails the command. A simulator whose last read is not
    `Booted` fails the command, exit 1, with the state in `read`. An emulator
    found running and not yet booted is waited for, up to 180 s.
  - **An Android `sim boot` is `verified: true` only once the system
    services answer.** While the emulator holds its boot, `dumpsys power`
    and `dumpsys window` are each asked until they answer with their own
    dump under that boot id, before smix's own calls; an emulator found
    running whose services do not answer at once is waited for like one
    still booting. A boot that held while one of them had not answered
    when its 180 s ran out says `ok: true, verified: false`, and `why`
    names the service. Before, `verified: true` rested only on the boot
    reading, and `dumpsys power` or `dumpsys window` could fail right
    after it.
  - **The commands that change what this machine holds read it again.**
    `runner up`, `runner cycle` and `runner down` read the device's ledger
    and ask the port's `/health` (`answers` is `null` for a port that
    accepted and did not answer, and for one an iOS `runner down --device`
    did not ask because another device is recorded on it or a ledger could
    not be read; an Android `runner down` also asks the
    device for the runner's process, `running`; a cycle carries the runner
    process's `pid` and `startedAt` and the service's `startedAtMs` before
    and after, and is read back by the start its runner's `/health` says,
    so a restart inside the same process is verified too; the same start
    at the last two looks of up to 8 s is `differs`, a look before that
    read something else is `unread` with `lastReads`). `runner install` reads the
    version stamp, `runner uninstall` the package list, `capsule up` and
    `capsule down` the capsule's record and its runner's port, `record
    start` and `record stop` the ledger's recording row (`record stop`
    also the recorder's process: `pid`, `running`), the `lease` commands
    the scope's file or the ledger they wrote (`lease reconcile` is
    verified over a free ledger and over one that keeps a runner left
    serving for the next command, and then lists each row it left in
    `kept`: `device`, `kind`, `pid`, `port`, `startedAtMs`, `why`), `down` the ledgers a second
    sweep would settle (`held` lists the devices left to a live holder),
    `cleanup` what a second cleanup would close. `migrate`, `annotate` and
    the `authoring` commands that write a file say `verified: false` and
    why. Exit codes are as they were. `record stop` that did not stop
    cleanly names what did not close in its error.
  - **`smix run --format` is `--json` and `--junit`.** `--format json` and
    `--format junit` exit 2 with a sentence naming the two flags. The
    `--json` object gains `ok`, `skipped` and `expandedSubflows`, and its
    `failure` gains `stepIndex`, `null` for a failure after the last step.
    A flow stopped before its first step prints `ok`, `flow`, `runOutcome`
    and `error`, so every flow of a batch, of `--parallel` and of `--nodes`
    answers. A flow that failed, in a step or outside one, names whose
    failure it is in `cause` beside `ok`, and a step's `failure` carries
    it as `failure.cause`. `--parallel --junit` exits 2.
  - **Field names are camelCase throughout.** `is_available` in a `sim
    list` row is `isAvailable`, `expanded_subflows` in the summary line of
    `smix run` is `expandedSubflows`, and the failing step's number is
    `stepIndex`. `smix_simctl::SimctlDevice` and `SimctlRuntime` serialize
    and deserialize the field as `isAvailable`.
  - **`smix sim push --via fcm`** names delivery through Firebase Cloud
    Messaging and fails saying smix cannot send that way; without `--via`
    the push is delivered as before. A flow's `sendPush: { via: fcm }` is
    refused with the same sentence.
  - **`smix status` answers what five commands answered.** `smix lease
    list`, `smix lease owner`, `smix runner list`, `smix runner
    list-sessions` and `smix session state` are gone. `smix status` lists
    every device and, in `runners`, every runner including the ones no
    ledger records; `smix status --device <DEVICE>` adds who answers for
    the device and what its runner has open. `status --json` prints one
    object, `{ok, devices, runners, hidden}`, where it printed an array: a
    script reads `.devices`. Each row gains `kind`, `owner`, `holder`,
    `runnerPorts` and `sessions`, and `claimedAt` on a claimed device. Who answers for a device is the `owner`
    field (`"smix"`, `"claim"`, `"scope"` or `null`) and no longer an exit
    code: `status --device` exits 0 for a device nobody booted, where
    `lease owner` exited 3, and for one in a scope somebody else holds,
    where it exited 4. A row whose device is off, whose holder has exited
    and whose ledger's `heartbeatAt` is more than 5 days old is counted in
    `hidden` and not listed, and a runner row only that ledger names goes
    with it; `status --all` lists every row. `heartbeatAt` is set when a
    holder takes the ledger, adds to it or renews it, and not when a row
    is removed from it. Sessions are asked through the runners a device's
    ledger records, so a runner no ledger records is listed without them.
    A checkout ledger that cannot be read, which `runner list` listed as
    `unreadable`, is named on stderr, `ok` is `false` and the exit code is
    1; so is `lsof` or `pgrep` when it cannot be run, where `runner list`
    read that as nothing listening. `session state` also said which port
    the call would dial; nothing says that now.
  - **`smix lease prune` deletes ended runner rows.** `runner list
    --prune` is gone. `lease prune` deletes an Android runner's row whose
    recorded process has ended when the ledger's holder is not alive, and `--dry-run`
    reports each row and deletes nothing. It still deletes a whole ledger
    whose holder has exited, with nothing it started running and its
    device off, which `runner list --prune` never did.
  - **`smix sim appearance` is `smix sim settings appearance=<light|dark>`**,
    which reads the value back on a simulator as well as on an emulator.
    On an Android emulator the wait is shorter than it was: `sim
    appearance` returned once `am get-config` showed the new night
    qualifier, the configuration apps redraw from, and failed after 10 s
    without it; `sim settings` returns once `cmd uimode night` reads back
    the stored setting, which can be before a resumed activity has the
    new configuration.

- **The binaries are built with serde_json 1.0.157**, which fixes
  RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659 (1.0.154 was
  locked). The library crates never pinned it.

- **Clearing a text field on Android no longer waits for the device to go
  idle before reading the field back**, and the wait for a focused text
  field polls without an idle wait between looks. Both already end on what
  the field says. On an Android 17 emulator clearing a field took 31 ms
  where it took 599 ms (median of 20), and a field that takes focus late
  was answered in 529 ms where it took 564 ms (95th percentile 577 ms,
  was 1073 ms); every one of the 40 answers was read back correct.
- **An Android run spends three `adb shell settings` commands on the
  animation scales, where it spent four**: one to read them, one to set
  them to zero and read them back, one to put them back and read them
  back. Putting them back is now read back too, in the same command.
  Each command starts an adb process, about 20 ms.
- **`runner up`, `runner down`, `runner cycle`, `smix down` and `capsule
  down` stop when the holder of a device cannot be read**: a ledger that is
  not JSON or cannot be opened, or a pid the process table does not answer
  for. These used to read as "nobody holds it" and went ahead. The refusal
  names the device and the reason and gives the commands to check by hand
  (`smix status --device <device>`, `cat <ledger>`, `ps -o pid,lstart,command -p <pid>`).
- **`--take-over` replaces only a holder that was read.** On Android it
  used to skip the read altogether; a holder that cannot be read is now
  refused with or without it.
- **`smix down` reads each device's ledger once** and judges the boot row
  and the holder from that one read. A device it cannot read is left as it
  is, the rest of the sweep goes on, and `smix down` exits non-zero listing
  each one. A runner it cannot stop no longer ends the sweep early.
- **`smix down` no longer stops recordings or motion loops on a device it
  will not shut down**: one somebody else holds, one smix did not boot, or
  one whose ledger cannot be read. It used to signal every registered
  device.
- **`capsule down` stops when the runner is refused**, before the capture,
  the shutdown and the record. It shuts the simulator down only when the
  device's ledger says smix booted it and nobody is on it, and keeps the
  capsule record when any step failed.
- **`capsule down` no longer takes `.smix/capsule/<UDID>.state.json` for a
  capsule that is up.** That file is where an smix from before the
  workspace's store kept a capsule. `capsule down` read it, took down what
  it named and never removed it, so every run exited 0 with `after.active:
  true` and `why: the capsule's record is still there`. `after.active` now
  comes from the store's record alone, and nothing is stopped or shut down
  on the old file's word. While the file is there the result carries
  `oldRecord`, its path, and without `--json` one line names it: this
  version neither writes nor deletes it, and it can be deleted by hand.
  The runner port it names is still asked. A runner answering there is
  not stopped, since the file is the only record of it: the command exits
  1 with `ok: false` and `after.answers: true`, and its `why` names the
  file and `smix runner down --runner-port <N> --include-unrecorded`,
  which stops the runner by its port.
- **`capsule down --runner-port <N>` is no longer read and dropped.** The
  capsule's record names the runner that is taken down; the flag never
  chose it. A port typed on the command line that is not the recorded one
  is now a usage error (exit 2) that names both ports, before anything is
  stopped. `SMIX_RUNNER_PORT` naming another port does not refuse: the
  recorded port is worked on, the result carries `environmentRunnerPort`
  (the port that was not used), and a `note:` line on stderr names both.
  With no capsule recorded at all, a typed port has nothing to be
  compared against: nothing on it is asked or stopped, and a `note:` line
  on stderr says the port was not used.
  An old file that does not read stops the command before anything is
  asked or stopped (exit 1, `cause: host`, the file named), and an old
  file whose path is not UTF-8 is named in `oldRecord` as the text line
  shows it.
- **On iOS, `runner down` no longer drops a runner's ledger row or sends
  SIGKILL when the process table cannot say whether the runner exited.**
- **A scope directory that cannot be read refuses device commands.** It
  used to list as empty, so every command ran as if no scope covered its
  device. The refusal names the directory and says to check it with
  `ls -l`. The same goes for a command given only a port, when the ledger
  that says which device answers on it cannot be read, and for
  `smix_use` in smix-mcp. A scope holder whose process cannot be looked up
  keeps the scope until its idle limit, and the refusal says so.
- **`sim boot`, `runner up` on iOS, `sim register --app`, `capsule up` and
  `smix_use` do not boot a simulator whose state cannot be read.** Whether it was already on
  decides whether smix records the boot as its own; a failed listing used
  to read as "it was off", and a later `smix down` then shut down a device
  somebody else had turned on. A boot whose wait ran out and whose state
  then cannot be read is not recorded.
- **`sim lock`, `sim settings`, `sim accessibility`, `sim locale`, `sim
  appearance` on a simulator, `sim orientation` and `sim split` take the
  device's lease when they change something.** A device somebody else is
  running on, or whose holder cannot be read, is refused with the holder
  named; reading settings takes no lease. `sim permission` and `sim push`
  act on one app and take none.
- **`cleanup --owner` and `cleanup --orphans` leave a device alone when
  whether its holder still runs cannot be read**, say why, and count it as
  a failure. They used to read it as gone and close what it had open.
- **`cleanup --orphans` fails when it cannot read whether a device left
  behind is running.** A simulator list or an emulator list that could not
  be read used to count as a list with nothing running: the device was
  skipped and the command exited 0. It now prints `could not reclaim <id>:
  whether <id> is running was not read: simctl could not list the
  simulators: …` (`could not put back <id>'s settings: …` for settings a
  killed run left changed), leaves the device and exits 1. Only a device
  that would be reclaimed or put back if it ran is asked about, so a list
  that cannot be read on a machine without that tool fails nothing else.
  Which list a device is asked of is its kind in the registry; a
  registered physical device, or a ledger whose device nothing on the
  machine tells the kind of, is asked of neither. Settings a killed run
  left changed on one are left, and that is not a failure: stdout has one
  line for every such row, `left <id>'s settings as they are: …` with
  what each was before, and the `--json` result lists them in
  `settingsLeft`, one `{ "device", "kind", "reason", "why" }` each with
  `kind` `null` for a device of no known kind. The list has every
  settings row the command read and kept: `reason` is `physical`,
  `kind-unknown`, `holder-running` (its holder still runs), `not-running`
  (the simulator or emulator is off), `dry-run`, or one of the three that
  fail the command, `running-unread`, `holder-unread` and
  `put-back-failed`. A row kept for a device that is off or still held is
  now a `left <id>'s settings as they are: …` line as well. The list is
  in every `cleanup --orphans` result, and a run that exits 1 now prints
  a result too, `ok: false` with `why` and the same list.

- **An Android `runner up` whose runner answers and sees no app window
  takes the runner back.** The command failed and left the
  instrumentation it had started running under a ledger row. It now
  stops that instrumentation, reads from the device that its process is
  gone, removes the forward of the host port and drops the row, as it
  does for a runner that never answers. When something could not be
  taken back the error says `Left on <serial>: the runner behind host
  port <port>, recorded as pid <pid>`, the row is kept for `runner
  down`, and the `--json` result of the failed command carries
  `runnerLeft: { "device", "port", "pid" }` (`null` when nothing was
  left, `{ "device", "unread" }` when the ledger did not read after the
  failure, so an unread ledger is not said as nothing left). A failed
  Android `runner up --json` prints a result with `ok:
  false` where it printed `{ "ok": false, "verb" }`; the exit code is 1
  as before. The refusal no longer ends with `smix runner down`: the
  runner it is about has been stopped, so it says `nothing of it is
  running on <serial>` (the runner's package stays installed) and names
  `smix runner up` as the way on, and "The runner is fine" reads "The
  runner was not at fault". An `up` that cannot stop
  the runner it is replacing (another version's, or a rebuilt APK's)
  says `Still on <serial>: the runner that answered on host port <port>
  before this command`, and that it installed, forwarded and recorded
  nothing. An `up` whose `adb forward` is refused after the runner's
  package installed says that nothing was started and that the package
  stays on the device. On iOS, a `runner up` that has to stop the runner
  it started (it never became usable, or speaks another wire schema or
  version) and finds it still running says `Left on <udid>: the runner
  behind port <port>, recorded as pid <pid>`; the row is kept for
  `runner down`.

- **`smix --version` and `smix-mcp --version` name the commit they were
  built from**: `smix 27.0.0 (1a2b3c4d5e6f)`. A build from a crates.io
  source package uses the commit recorded in it; a build with neither
  says `commit unknown`. Scripts that read the version should take the
  second word of the line rather than compare the whole line.
- **Android `runner down` exits non-zero when the force-stop or the removal
  of a forward fails**, lists the host ports still forwarded and the reason
  for each, and keeps the device's ledger row so the next `runner down`
  sees it. It used to drop both results, print only the ports it removed,
  clear the row and exit 0. A forward list adb could not give is a failure
  too, not "no forward to close".
- **`runner up` on Android stops when the runner it is replacing cannot be
  force-stopped**, instead of installing over one that is still serving.
- **`runner uninstall` reports an error when the device's package list
  cannot be read**, instead of saying the package is not installed, and
  when the runner cannot be stopped or its forwards removed.
- **iOS `runner down` keeps the port forwarder's ledger row when the ledger
  cannot be read or the forwarder did not stop**, and exits non-zero naming
  it. It used to skip the forwarder when the ledger could not be read and
  drop its row either way. A signal `kill` could not deliver to the
  runner's supervisor or to an unrecorded session is reported too.
- **`smix down` leaves registered emulators alone when adb cannot list the
  running devices**, names each of them, and exits non-zero. It used to
  read the failed listing as "none running" and say nothing.
- **`lease reconcile` and `cleanup` report a failure when adb cannot say
  whether an emulator is still running**, instead of "already stopped".
  A supervisor that outlived SIGTERM and could not be sent SIGKILL is a
  failure, not "escalated".
- **A recording whose ledger row could not be written says whether stopping
  it worked.** When the stop failed too, the error carries both reasons and
  the recorder pid that is still writing; it used to say "stopped it again"
  either way.
- **The HLS live view counts the frames it actually wrote into the
  encoder.** Padding that failed partway used to count every frame it
  meant to write, and a segment whose decode failed partway counted none
  of those it had written; the padding loop now ends with an error when
  the encoder stops accepting frames.
- **`smix --host` says when it could not remove its staging directory on
  the other machine** (with the command to remove it by hand), when the
  command over there could not be stopped, when a remote output stream was
  cut short, and when an output could not be brought back because its
  local directory could not be created. The exit code is still the remote
  command's.
- **`SMIX_RUNNER_PORT` set to something that is not a port is an error** in
  every command, in smix-mcp (which exits at start) and in the SDK. It used
  to read as unset, so the command dialled the default or the registered
  port.
- **A device nothing classifies is no longer taken for Android because its
  name starts with `emulator-`.** A serial adb does not list and the
  registry does not hold needs `--platform`, as any other name does.
- **`smix run` stops before it starts when the project's device pointer or
  the registry cannot be read, or the device's alias does not resolve.** It
  used to run on the iOS default, or pass the alias on as if it were a
  UDID.
- **A device ledger, or the directory of them, that cannot be read is said
  and counted.** `status` shows it on the device's row and exits 1;
  `cleanup` and the settings restore count it as a failure and name the
  ledger to `cat`; `lease prune` and `lease migrate` stop with the reason;
  `runner down` by port refuses. These used to skip the device without a
  word.
- **A runner port picked from the ledger stops when the ledger, or whether
  the runner in it still runs, cannot be read**, instead of falling through
  to the registered or default port.
- **`status` shows a process the table could not answer for as
  `unverifiable` with the reason**, not as gone; `lease prune` leaves its
  row. In `status --json`, `holder.alive` is `null` then.
- **`runner up`, `record start` and the SDK's `start_recording` stop the
  process they just started when it cannot be recorded in the ledger**
  (runner, supervisor, port forwarder, Android instrumentation, recording)
  and exit non-zero. They used to write a row no later command could match,
  or none at all.
- **The Android animation settings are not put back, and a new run does not
  take them over, while a holder's process cannot be looked up.**
- **A `notVisible` wait for an element that is not there says it waited
  for nothing.** `extendedWaitUntil: { notVisible: ... }` passes at once
  when the element is absent as the wait begins, which is right, and is
  also how a wait for an id no screen carries ends up written as a pause
  that never pauses. The step still passes; the run now warns, names the
  element, and points at what to wait for instead.
- **A step's warnings are printed when the step ends.** They were printed
  once the whole run had passed, so a run that failed at a later step
  never showed them — the case where a warning about an earlier step,
  such as a wait that did not wait, is most needed — and a subflow's
  warnings were never printed at all. `--format json` still carries them.
- **Android `/probe/tree` answers with a non-200 status and the reason when
  it has no tree**: 404 when no app was named, the app carries no smix
  probe or asking it threw an `IllegalArgumentException`, 503 when the probe
  answered without a tree, 500 when asking it failed in another way. It used
  to answer 200 with an empty list. `smix tree --reader semantics` carries the runner's reason in its error.
- **Stopping an app reports a stop that did not happen.** `stopApp`,
  the stop `launchApp` does first, `sim settings` restarting the app and
  the MCP `smix_stop_app` treated every failure of `simctl terminate` as
  "the app was not running", so a device that had shut down or a serial
  adb no longer knew went unreported and the launch carried on. Only
  simctl's own answer for an app that is not running ("found nothing to
  terminate", exit 3) counts as stopped; `adb shell am force-stop` already
  exits 0 for one. On a physical iPhone, which cannot end an app by its
  bundle id, `launchApp` launches and adds a warning that the app was not
  stopped, and an explicit `stopApp` fails with the same refusal.
- **`smix sim budget` says why a device's start time is unknown** when its
  ledger cannot be read, as the owner column already did.
- **An emulator restoring its boot snapshot is no longer recorded as
  gone.** After the snapshot loads, adb can list the emulator as
  `offline` for several seconds, and at times not at all for about a
  second. The check that runs before each device command counted only
  `device` rows, so it could remove the ledger row of an emulator that
  was still starting, and `runner up` then answered that the AVD was not
  running. A device adb lists in any state is still here, and an emulator
  adb does not list is still here when its console answers with the
  recorded AVD name.
- **`smix sim boot` no longer hands on an emulator whose kernel is about
  to restart.** After a snapshot restore, the emulator's kernel sometimes
  restarts a few seconds later, and `sys.boot_completed` reads 1 both
  before and after; a `runner up` sent in between exited 255. `sim boot`
  now returns once the emulator has reported a completed boot, from one
  kernel boot id and with no failed reading, for ten seconds in a row.
  Every Android boot takes about ten seconds longer.
- **`lease acquire` and `lease renew` refuse a `--until +N` too large to
  count from now** with exit 2, before the scope is touched. smix used to
  crash on it.
- **Reads that used to fail quietly now say so.** `sim accessibility`
  exits non-zero when the runner the ledger records for the device does
  not answer, instead of skipping the check of what an app reads; booting
  a registered simulator stops when its current locale cannot be read,
  instead of rebooting it to set one; the device budget (`sim boot`,
  `smix budget`) is an error when the simulators cannot be listed on a
  Mac, instead of counting the machine as empty; `budget` and `cleanup`
  say "owner unreadable" when the owners ledger cannot be read, not "no
  owner"; Device Hub is "cannot tell" when `pgrep` cannot run, so a hard
  capsule is refused rather than granted; registering a running emulator
  stops when it will not say which AVD it is; and a machine registry that
  cannot be read, or a process whose start time cannot be read for its
  ledger row, is said on stderr.

- **`smix --help` and `smix run --help` point at what exists.** They no
  longer point at a master guide page that is not in the repository (the
  run help now points at `docs/ai-guide/05-cli.md`), no longer show
  `find --selector-id`, a flag `find` never had, and no longer give a
  verb count. They say that the runner and `sim` commands also manage
  Android emulators and registered devices, and which devices each `sim`
  command acts on.
- **The `smix run` flag table in the CLI reference matches the flags.**
  The `--trace-dir` row is gone (`smix run` has no such flag; per-step
  output is `--debug-output`), `--bundle-id` is no longer shown as read from
  `SMIX_BUNDLE_ID`, and `--check` is listed as the flag with `--dry-run` as
  its alias.
- **The MCP guide lists every tool**, `smix_devices`, `smix_use` and
  `smix_release` included, and says which devices the MCP server drives.
- **`llms.txt` states the device rules as they are**: a physical device is
  driven once registered, destructive actions on it need a one-time opt-in,
  and coordinates are taken by `tap_at_coord`, `swipe_at_coord`,
  `pinch: { at: }` and `point:`. It no longer says the MCP server cannot
  start a runner: `smix_use` brings one up.
- **The YAML reference no longer offers `evalScript` as runnable** or shows
  `tapOn: { anchor: …, below: … }`, a key the parser rejects.
- **Android: a failure that says the app has no launcher, or is not
  installed, ends with what the package manager answered.** After
  `What was read:` comes each query (`cmd package resolve-activity`,
  `dumpsys user`, `dumpsys package <app>`) with its exit and its answer;
  for `dumpsys package` that is how many lines it wrote, the line about the
  package, its `Activity Resolver Table:` section (at most 8 lines, the
  rest counted) and what it wrote on stderr, such as `DEAD_OBJECT`. A dump
  cut short by a system still starting can be told from an app without a
  launcher by reading it. `runner up --app` says the same for an app with
  no launcher, and for one the launcher lookup found gone. The code, cause
  and exit are as before. The Rust types changed with it (see Breaking).

### Added

- **`tapOn`, `doubleTapOn`, `repeatTap` and `longPressOn` take `timeout: <ms>`
  in a flow**: how long the element is looked for, 5 s when not given, and
  `timeout: 0` looks once. On a `fallback:` chain it is the bound of the whole
  chain. An `optional: true` tap on a button that is often not there no longer
  has to cost 5 s.
- **`doubleTapOn` and `longPressOn` take `optional: true`**, and a step an
  optional tap skipped says why in `untouched` in `--json` and
  `run-summary.json`: not there, off the screen, covered and by what, or
  still moving.
- **`smix runner cycle` works on Android**, on an emulator and on a registered
  phone. The instrumentation is stopped and started again on the same port, and
  the app it was brought up for comes to the front without being relaunched.
  Nothing is started when it could not be stopped, and nothing is done while
  another device's running runner is recorded on the port.
- **`smix runner supervise` works on Android.** After three probes of the
  runner's port in a row that fail it restarts the runner, and it ends when the
  registration of the phone it watches is removed.
- **`smix runner uninstall` works on a simulator.** It stops the runner recorded
  there, removes its two apps and reads back that they are gone. On a physical
  iPhone or iPad it is refused.
- **`smix runner up --device emulator-5554` brings the Android runner up**
  without `--platform android`, registered or not. An unregistered serial was
  taken for a simulator.
- **`smix runner install --platform android`** extracts the Android runner's
  sources, for a machine that builds them with no network. It took the iOS
  ones alone.
- **The capability matrix has the runner's commands**, each on each kind of
  device. In Rust: `smix_sdk::device_control::RUNNER_PLATFORMS` and
  `runner_availability`.
- **`smix lease clear --device <ID>` takes away a device's row that nothing
  else settles**: of a phone that is gone, or of a device nobody registered.
  It prints the row, sends the device nothing, and refuses while the holder
  or a process the row names is alive, or while an emulator or simulator is on
  that the row says a run changed. A ledger that does not parse is kept
  under another name.
- **`smix_session_state` says the bound device's `kind` and `platform`**
  beside its `udid` and `port`: `simulator` and `ios`, or `emulator` and
  `android`.
- **The MCP server drives an Android emulator.** `smix_use` with an
  emulator's serial or alias brings its runner up, and the other tools then
  drive it; `SMIX_UDID` may name one too. It does not boot one: start it with
  `smix sim boot`. An emulator smix did not start, and one that another
  session holds, are refused, by `smix_use` and by the first tool that drives
  one `SMIX_UDID` named.
- **The MCP server drives a registered Android phone.** `smix_use` and
  `SMIX_UDID` take one by its alias or serial. An iPhone or iPad is refused as
  before. A phone that is not registered is refused with whose decision that
  is before the command: an agent asks the phone's owner and does not register
  it on its own. The registry is asked
  again before every tool and before each request one sends the runner: once
  the phone is unregistered, or while the registry cannot be read, a session
  already bound to it is refused with nothing more sent, a tool that is
  waiting ends so too, and `smix_release` only unbinds the phone and leaves
  its runner.
- **`smix_clear_app_data` empties an app's data and starts the app again.** On
  an iOS simulator the app's folders are read before it starts, and `verified`
  is true when nothing was in them. On a phone it is refused until the phone is
  opted in with `smix sim allow-destructive`, which no tool does. When the app
  does not start again, the error says first that its data is gone; so does
  `clearAppData` in a flow. In the Rust
  SDK it is `App::clear_app_data_reading`, which answers a `ClearedApp`.
- **`smix_hide_keyboard` puts the keyboard away** over MCP and reads the tree
  until no keyboard is in it, for up to 2 s, as `smix hide-keyboard` does. One
  still there at every read is an error. Rust: that read is
  `smix_driver::keyboard_left`.
- **`smix_double_tap` taps an element or a point twice as one gesture** over
  MCP. A miss is an error, unless `SMIX_TAP_HIT_MISMATCH=warn` accepts it; one
  that went is `verified: false`.
- **`smix_open_url` opens a web address or an app's own link** over MCP. It is
  always `verified: false`: what a URL opens is the app's or the system's
  choice.
- **The MCP guide lists what is not a tool**, each with the command or the
  flow step that does it.
- Rust API: `smix_sdk::App::lazy_for(kind, id, port)` builds an app for a
  device of any kind without probing the runner, and
  `smix_sdk::device_control::for_kind(kind, id)` is the control of a kind. A
  phone's asks for the opt-in `smix sim allow-destructive` records.
  `smix_simctl::registry::DeviceKind::word` spells a kind as `--json` does.
- **`smix_screen::is_text_field`** says whether an element is a text field, by
  its role or its Android class, and **`field_value`** gives what a text field
  holds: `None` for the `value` of any other element, which on Android is its
  state.
- **`smix sim launch --front <APP>`** names the app expected in front after the
  launch, for one that hands over to another. The read is then about that app
  alone. In a flow it is `front:` of `launchApp`.
- **A run that fails carries its warnings in `--json` too.** `warnings` was on
  a passing run's object alone, so what a step had said before the one that
  failed was on stderr only. A failed run lists what its steps warned of up
  to where it stopped; one stopped before its first step has `[]`.
  `run-summary.json` has it as well. In Rust, `Adapter::warnings`.

- **`smix sim screenshot --window` keeps only the app's desktop window**, as
  a flow's `takeScreenshot: { window: true }` does: the Android runner says
  where the window sits and the picture is cut there, the caption bar
  included; a window in front of it is in the picture too. `--app
  <package>` names the app; without it, the app in front. An app that fills
  the display is refused, and so is an Apple device. A window on another
  display than the main one is refused, in a flow too, where the same place
  was cut out of the main display's picture.

- **Two guide pages written from the code**:
  [`cli-reference.md`](docs/ai-guide/cli-reference.md), every command and
  argument, and
  [`capability-matrix.md`](docs/ai-guide/capability-matrix.md), what works
  on each kind of device and operating system, and why and what instead
  where it does not. `smix guard lifecycle`, `smix runner forward`, `smix
  runner supervise` and `smix sim exec` say in `--help` why they have no
  `--json`.

- **`llms-full.txt` carries every migration guide and every page
  `docs/README.md` links**, so an agent that reads only that file has the
  guide from 26 to 27, the command reference and the capability matrix.
  `llms.txt` lists the twelve migration guides, 27 first.
- **The CLI guide says what stays the same through 27.x**
  ([the section](docs/ai-guide/05-cli.md#what-stays-the-same-through-27x)):
  the names and meanings of `--json` fields, and the few lines of text a
  script may match.

- **A flow's typing step can ask for key-events mode on its own.**
  `forceKeyEvents: true` in the mapping form of `inputText` (with `text:` or
  `secret:`) and of `pasteText` does for that one step what
  `--force-key-events` does for the whole run. `inputText: { text: "…",
  forceKeyEvents: true }` with no element named types into whatever holds
  the focus: the form for a field the accessibility tree cannot report. It
  is a parse error beside `method: setText`, and `eraseText` does not take
  it. A typing step that can take the key and fails because the focus was
  not seen names it in its hint; on Android, a text that cannot be sent as
  keys is refused naming the key when the step gave it. The
  warning of a fill typed unverified in that mode says
  ``typed with --force-key-events or `forceKeyEvents` ``.

- **Both runners' `/health` say when their service began serving, as
  `startedAtMs`** (milliseconds since the epoch). A restart of the service
  inside the same process gives another value. Rust:
  `smix_runner_wire::HealthResponse` has `started_at_ms: Option<u64>`,
  `None` from a runner older than 27.0.0.

- **smix-probe says the window each root is drawn in.** Each root of
  `/probe/tree` carries `windowFrame`, `[left, top, right, bottom]`: the
  frame of its window where the window's root View is drawn, at that
  View's size, read once per window. A window the keyboard pans up has
  its frame moved up with the nodes' `bounds`, so a field keeps its place
  relative to the frame. Every root of one window, one row of a list
  or a Compose view below an app bar, carries the same frame. The key is
  optional: a host reads a probe without it as before, and an older host
  ignores it. `smix tree --json` shows it on those roots as `windowFrame`
  (`{x, y, w, h}`), and `smix_screen::A11yNode` has the field
  `window_frame`; a struct literal adds it.
- **`smix runner supervise --device <device>`** watches the runner that
  device's own ledger records, whatever else is recorded on its port. A
  `--runner-port` beside it has to be that runner's. `smix_capsule` has
  `runner::supervise_device` for it, and `SuperviseError` has the variants
  `DeviceNotRecorded`, `MovedPort { udid, watched, recorded }` and
  `Replaced { udid, watched, recorded }`.
- **`smix sim terminate --device <device> --app <app> --signal KILL`** ends
  an Android app with SIGKILL, in front or in the background, and prints the
  exit record the system made of it. The app reads `REASON_SIGNALED` with
  status 9 in its `ApplicationExitInfo`, where a plain `terminate` and
  `--reclaim` are both recorded as the user's request. Exits 1 when the app
  is not running, or when the system recorded something else, saying what.
  With `--json` the record is in `after.exits`, in a failure only when the
  system recorded something else, and the pids the signal is known to have
  been sent to are in `signalled`, in a failure too; where adb lost the
  device during the `kill`, `message` says that it is not known. Emulators with a root shell only
  (an image with Google APIs and without the Play Store); a simulator or an
  Android phone is refused with exit 2. Rust: `smix_sdk::android_signal`,
  `smix_adb::exit_info` and `AdbClient::{pidof, exit_info_dump,
  kill_as_root, pid_is_there}`.

- **A `verified: true` read at one look says `readOnce: true`.** Ten
  read-backs read a state the device can undo after the answer; seven were
  read on a device after a `verified: true`. These answer at their first
  look and now say so beside `verified` in `--json` results:
  `hide-keyboard`, `sim launch` with a runner up,
  `system-popup-action` on iOS, `sim terminate`
  (with or without `--reclaim`, not with `--signal`), `sim accessibility` where an app read the
  setting, and `press-key` where the focus was read; the MCP tools
  `smix_launch_app` and `smix_stop_app` say it in their structured result.
  `window-size` on Android says it too. It was not read on a device, and
  `sim launch` with a runner up had no verified launch in the rounds read,
  so whether their state is undone is not known. On Android,
  `hide-keyboard` right after the tap that raised the keyboard was followed
  by a keyboard read up in 10 of 10 rounds, six of them answered
  `verified: true`: read again there when a later step depends on it.
  `sim wake` and `sim lock` say it too: they were read in part, not enough
  to tell whether their state is undone.
  The CLI guide's table lists each read, what can undo it and what was
  read. The Android runner's `/foreground`, `/hide-keyboard`, `/clear-text`
  and `/window-size`, and the iOS runner's `/hide-keyboard`, add
  `readOnce: true` when one observation confirms the requested state.
- **The Android runner's `/hide-keyboard` answer says what it did, as
  `saw`,** the field the iOS runner's answer has: no keyboard was up at the
  first look and no key was pressed, the keyboard was dismissed by the back
  key, or the key was pressed and the keyboard was still up at the last
  look. `smix hide-keyboard` on a bare `--runner-port` with no platform
  said prints it after `keyboard hidden —`. A failure's message does not
  repeat it: it is as before.
- **`smix sim revoke-destructive --device <ALIAS|UDID>` takes back
  `sim allow-destructive`.** An opt-in stayed for good once it was given.
  The revoke clears it from every alias of the device, reads the registry
  again and is `verified` only when no alias still allows destructive
  actions; `before` and `after` carry `alias` and `destructiveAllowed`. On
  a device that had no opt-in it succeeds and changes nothing, and a device
  nobody registered is refused by name. The refusals that name
  `allow-destructive` name this command too. `smix sim list --registered`
  shows `allowed` or `refused` for each physical device in a last column,
  `DESTRUCTIVE`; its `--json` rows already had `destructiveOptIn`. The
  registry's format is unchanged, so 26.16.0 reads what this writes. Rust
  API: `SimRegistry::revoke_destructive`.
  The next protected action reads the opt-in again, even during an active
  run. When a write fails part way, the error names the aliases that still
  have the opt-in and the command to run again.

- **`smix clear <selector>` empties a field.** It names, taps and reads
  back the field as `smix fill` does; a field read empty is
  `verified: true`, and `--json` gives `before`, `focusJudged` and
  `warning`. A field that still holds text, and one that did not take the
  keyboard focus, fail with exit 1; with `--force-key-events` on iOS the
  second is not refused, and the result is not verified, with exit 0.
- **Key events can be asked for one fill or clear.** `smix fill
  --force-key-events` and `smix clear --force-key-events`, `forceKeyEvents`
  in `smix_fill`, `App::clear_with` and the new `TypedAsk::key_events` in
  Rust send that one request in key-events mode. On iOS the runner then
  looks for the focus once and, when it does not see it in the field,
  sends the keys anyway: 4 delete keys when it clears, then the text, to
  whichever element holds the focus. The result is then not verified
  (`focus_not_judged`, with `focusJudged` saying what the look saw) and
  its warning says that text the field already held may remain. On
  Android the flag changes how the characters are sent and not whether
  the focus is checked.
- **A fill can specify the value the field should read.** Use
  `--reads` or `--reads-env` in the CLI, `reads` or `readsSecret`
  in a flow, and `reads` and `secret` in `smix_fill` and the SDKs.
- **Fill results give the field reading.** `before` gives the
  original length, `identifiedBy` names how the field was identified,
  and `focusJudged` describes where the keyboard focus was judged to
  be. `read` gives the reading on a mismatch. `lastReads` gives the
  last two readings when the field is still changing at the bound.
  `App::clear` returns `Cleared` with its before and after readings,
  `focus_judged` and `warning`.

- **`chainHit` records every walked fallback chain** in `smix run --json` and `run-summary.json`, on success or failure. A run that fails before its first step has an empty list. Each item has `step`, `layer`, `selector`, `pass` and `outcome` (`hit`, `missed` or `failed`). Hits and layer failures name the layer, selector and pass. Misses, including optional skips, have null layer and selector and the number of passes walked. The console reports each outcome, and `--debug-output` includes the object in `steps[]` without `step`. Chain taps and `smix_assert_visible` return it in structured MCP results or error `data`.
- **A command that reads back a setting it wrote says where it read it,
  as `after.read`.** `sim orientation` and `window-size` say
  `runner-set-value`, `sim settings`, `sim locale` and `sim stay-awake`
  say `settings-store`, `sim permission` says `grant-record`, and `sim
  reverse` says `forward-list`; `sim orientation` on a foldable iOS
  simulator says `devicectl-display`, as `devicectl` read the lit screen
  there and not the runner. The word is there whenever `after` is.
  `sim orientation` on an iPhone or iPad that does not fold also reads the
  app's frame once after the orientation and adds `after.appFrame` and
  `after.appTurned`: the orientation it verifies is the one the runner has
  just set, and an app that supports portrait only stays in portrait with
  `verified: true` and `appTurned: false`. A script that compares `after`
  of these commands as a whole object sees the new keys.
- **Eight MCP selector tools honour `timeoutMs`.** Use zero for one look. `smix_find` looks once and refuses the field, pointing to `smix_assert_visible`.


- **Rust API: `smix_screen::Role::takes_text`, `Role::text_inputs` and
  `Role::ALL`.** Whether a role is a field text is typed into is decided
  once, on the role (text, secure text and search fields); `ALL` lists
  every role in declaration order.
- **`sim notification tap` and `system-popup-action` take `--timeout-ms`.**
  Each read its list once before acting, so a `sim notification tap` one
  second after `sim push` exited 1 with "it has none" while the same pair
  2.3 s apart passed. With `--timeout-ms <ms>` the list is read every
  100 ms until the notification or the popup is in it or the time has
  passed. Both default to 5 s. Set `--timeout-ms 0` to read the list once
  as before. `find`
  looks once and refuses `--timeout-ms` by name: exit 2, nothing asked of
  the runner, and the sentence ``find looks once and takes no --timeout-ms;
  to wait for an element use `smix wait-for <selector> --timeout-ms <ms>` ``.
  That holds wherever the flag stands and whatever follows it: `find
  --timeout-ms id:x`, which reads `id:x` as the flag's value, and `find
  --timeout-ms` with no selector are refused with the same sentence, where
  they printed clap's "required arguments were not provided"; `find --help`
  shows the selector as `[SELECTOR]`, and `find` with neither still exits
  2 asking for it.
- **`tap` takes `--timeout-ms` for named selectors.** It sets the lookup
  bound for tree and `ocrText:` targets on both iOS and Android. Zero
  looks once. A tap whose element was not there says how long it looked: its `message` ends `(looked once)` or `(looked for up to <ms> ms)`, and
  `--json` has `lookedMs` and `lookedOnce`. A `point:` refuses the flag.
  A daemonProxy tap (`TapMode::DaemonProxySynthesize`, `tapOn: { dispatch:
  daemonProxy }`) still looks for its target for `TargetLook::usual()` (5 s),
  the tree row of the table, and takes no bound of its own.
  For the library crates: `smix_driver::TargetLook`, the table of how long a
  command looks for its target by kind of selector (`default_bound`, `of`,
  `usual`, and `USUAL_MS`, the usual bound in milliseconds);
  `IosDriver::tap_for`; and `smix_error::FailureCode::ends_a_look`, which
  says whether a failure with that code is one where the looking ran out.
  `smix_driver::TargetLook` is also re-exported as `smix_sdk::TargetLook`.

- **`smix sim log` reads a registered physical Android device's logcat.**
  A phone registered with `smix sim register --kind physical-android` is
  read through adb with the same arguments as an emulator; an unregistered
  phone is refused with the sentence `sim resolve` gives, where it was
  called an iOS Simulator. A physical iPhone or iPad and an iOS Simulator
  are refused by name (exit 1, `cause: "flow"`): the message says why and
  where to read that log instead (`xcrun simctl spawn <udid> log stream`
  for a simulator, Console.app for a phone), where it said only that the
  command works on an Android emulator. Not yet measured on a real phone.
  For the library crates: `smix_sdk::device_control::COMMAND_PLATFORMS`
  (the platform cells of the CLI commands that are not `DeviceControl`
  methods, 17 rows), `command_availability`, `RefusalRule` and
  `Availability::refusal` in `smix_sdk::device_control` are new.
- `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1`: the device budget that `smix sim
  boot` weighs a boot against counts only the emulators whose AVD this AVD
  home holds (an `<avd>.ini` in `ANDROID_AVD_HOME`, else `~/.android/avd`).
  Memory is shared by every emulator on the machine, and emulators of other
  AVD homes still use it while they are left out of the count: the variable
  exists so that a run can weigh only the emulators it started itself.
  Unset or `0`, every emulator process on the machine counts, as before;
  any other value is refused with exit 1 and the variable named. Set to `1`
  while neither `ANDROID_AVD_HOME` nor `HOME` is set, the budget is refused
  with exit 1 (`cause: "flow"`) instead of counting no emulator at all. For
  the library crates: `smix_capsule::budget::RoomError::BadAvdHomeOnly`,
  `smix_capsule::budget::RoomError::NoAvdHome` and
  `smix_capsule::budget::avd_home_only` are new. `smix sim budget` says
  when the variable is in effect and names the running emulators it left
  out of the count: a line of its own in text, also with `--device`, and
  `avdHomeOnly`, `avdHome` and `notCounted` (each with `serial` and `avd`)
  with `--json`.
  For the library crates: `smix_capsule::budget::weighed`, which returns
  `smix_capsule::budget::Weighed` (what `running` returns, with
  `avd_home_only: Option<AvdHomeOnly>`), and the structs
  `smix_capsule::budget::AvdHomeOnly` (`home`, `not_counted`) and
  `smix_capsule::budget::NotCounted` (`serial`, `avd`) are new.

- `smix --version --json` prints one object and exits 0: `ok`, `version`,
  `commit` (`null` where the build does not know it), `wireSchema.supports`
  (the wire schemas this smix speaks to a runner) and `runnerSources.ios` /
  `runnerSources.android` (the stamp of each runner project the binary
  carries). `--json` is read before or after `--version` or `-V`. Until now
  a `--json` after `--version` was not read and the text line was printed;
  one before it was a usage error. The text line is unchanged, and its
  beginning, `smix <version>`, stays as it is through 27.x.

- The selectors guide has "Text over several lines": a line break in a label
  is a character like any other for `text:` and `label:`, in every verb
  that takes a selector, `assertNotVisible` included; which YAML styles
  carry one; and how a regex crosses lines (`(?s)`, `[\s\S]`, `(?m)`).
  Both fixture apps have a screen of such elements (iOS `-lines`, Android
  `LinesActivity`), driven by
  `scripts/dev/a-label-with-a-newline-is-matched-e2e.sh`.

- `smix runner up --runner-bundle-prefix <PREFIX>` and `smix sim register
  --kind physical-ios --runner-bundle-prefix <PREFIX>`: on a physical
  iPhone the runner is signed as `<PREFIX>.SmixRunner` and
  `<PREFIX>.SmixRunnerUITests`, bundle ids of the signing team's own,
  instead of `dev.smix.*`. The flag wins over the registered prefix; with
  neither the ids are the ones they were. `sim register`'s result and
  `sim list --registered --json` show a registered prefix as
  `runnerBundlePrefix`, and `runner up --json` says which prefix the
  runner now serving was built under, read from the build's record: a
  runner already up is not built again, and a `--team` or a prefix,
  given or registered, that differs from the ones it was built with is
  refused before anything is started, naming the value given and the
  value in effect (`runner down` first, then `runner up`, builds it as
  asked; with `--force` too). A runner whose build left no record, one an
  smix before 27.0 started, refuses any such value the same way. The flag
  typed for a simulator or an Android device is a usage error, exit 2, in
  `runner up` and in `sim register`. The
  registered prefix is a file of its own in the machine
  directory, `runner-bundle-prefix/<UDID>`, and no part of the device's
  registry row, so an smix 26.x installed on the same machine reads and
  writes that row as before. Registering an alias again without the
  flag removes the file; another alias for the same device registered
  without it leaves the prefix, and a registration that changes it under
  another alias says so. Only a physical iPhone's id is ever read as the
  name of that file. `sim unregister` of the device's last alias
  removes it and `runner-builds/<UDID>.json`, and names a file it could
  not remove. A file that does not hold a prefix is an error that names
  it. A prefix for a simulator or an Android device, and a value that
  is not a reverse-DNS string, are refused by name. The runner project
  writes every target's bundle id through one build setting,
  `SMIX_RUNNER_BUNDLE_PREFIX`.
- When a physical iPhone already has a runner signed by another team and
  refuses the install, `runner up` names the team of the installed
  runner, the team that signed the build, and the two ways out (a prefix
  of your own, or `smix sim uninstall` of the installed runner after
  `smix sim allow-destructive`). A device build that stops on a signing
  error names the prefix setting.
- `setEnvironment` with `locale` or `timeZone` after `launchApp` on an iOS
  simulator is still refused, and the refusal now names the command that
  sets the whole simulator's language (`smix sim settings --device <udid>
  language=ja region=JP`), or says that `smix sim settings` sets no time
  zone on a simulator. The command is spelled by the parser `smix sim
  settings` reads a tag with (`smix_target::environment::tag`), so a tag
  that command refuses as a language is not offered as one.
- `smix_target::environment::set_and_read` and `ReadBack`: set a device
  setting and answer whether it read back, where `put` fails.
- `smix_capsule::read_health` and `HealthRead`: `/health` on a runner's
  port as `Answers`, `Refused` (nothing listens) or `Inconclusive` with the
  reason, where `health_ok` answers false for all but the first.
- `Adapter::with_settings_adb`: the `adb` command a flow's `setEnvironment`
  reads and sets Android settings through, in place of this machine's.
- `travel` reads `speedMps`, the spelling the reference documents; only
  `speed_mps` was read before, and `speedMps` was dropped.
- `locales:` beside a string `ocrText:` is read; it used to be read only
  inside `ocrText: { text, locales }`.
- `ParseError::flow_is_invalid()`: true for a flow file that is wrong (yaml
  that does not read, an unknown key or value, a missing field, an unknown
  verb, a `runFlow` cycle), false when a file could not be read.
- The YAML reference ends with a table of every key a flow file takes, and
  a gate keeps it equal to the parser's own table.

- **`smix sim create --ios`** makes a simulator through simctl
  (`--device` is the device type, `--runtime` defaults to the newest
  available iOS runtime) and prints its UDID. `--ios` and `--android` are
  one of two; `--image` is Android's and `--runtime` is iOS's.
- **`smix sim delete <device>`** removes a simulator or AVD that `smix sim
  create` made, refusing one that is running, held, or that smix did not
  create, and one whose state cannot be read. It is a destructive verb and
  goes through the same governance as `erase`. smix-lease has
  `owners::created::{record_created, created, created_by_smix, forget_created}` for
  the record it reads, and `holder::keeper::{record_keeper, stop_keeper,
  KeeperStop}` for the watch below.
- `smix_sdk::device_control` has `DeviceOs` (iOS, Android, tvOS, watchOS,
  visionOS), `VERB_PLATFORMS` and `verb_availability(verb, os)`: whether a
  driving verb works on a device's operating system or is refused by name
  there. It has a row for each of twelve `Driver` methods. An answer is a
  `VerbCell`: `Measured(Availability)`, or `NotMeasured`, which every
  visionOS cell is. smix-input has the sentences, in `platform_refusal` and
  `tv_swipe`.
- Rust API: `smix_sdk::App::fill_at` types into the field that took the
  focus at a normalized point, and `App::set_text_at` sets the text there
  without the keyboard, on Android only. Both take a `smix_sdk::PlaceTap`.
  Under them, `smix_driver::Driver::fill_at` takes `clear_first` and a
  `smix_driver::Entry`, `Type` or `Set`.
- Rust API: `smix_driver::settle::Aim` and `smix_driver::Aimed` carry a
  `HitElement` directly, and `smix_driver::settle::with_runner_check` no
  longer takes an aim. A tap by selector is always aimed at an element.
  The change applies only to the Rust API.
- Rust API: `smix_simctl::keyboard::Locked` adds `ReadUnlocked`,
  `smix_simctl::posture::Folded` adds `ReadOtherwise` with the observed
  screens, and `smix_simctl::posture::Turned` adds `ReadOtherwise`
  with the observed orientation.
  Each carries the existing reason. Command output is unchanged.
- Rust API: `smix_adb::system_ui::Switched` replaces its `unread` field with
  `not_as_asked: Option<NotSwitched>`. `NotSwitched` distinguishes an unread
  navigation mode from a different mode, with its observed setting and bar
  height. `Resumed`, `parse_resumed`, and `AdbClient::resumed` distinguish
  a named activity, explicit absence, and a missing observation.
  Command output is unchanged.
- Rust API: `smix_capsule::android_app_window::await_listed` returns
  `Result<(), NotListed>`. `NotListed` distinguishes how the app was
  found absent, elsewhere, or could not be read. `NotListed::why()` gives
  the existing reason. Command output is unchanged.
- Rust API: `smix_target::environment::ReadBack` provides methods for its
  result in place of its public fields. `smix_adapter_maestro::SettingReadBack`
  exposes `not_verified` and provides `verified()` and `why()` methods.
  Command and flow output are unchanged.
- Rust API: `smix_mcp::read_back::ReadBack::unread` and `ReadBack::differs`
  replace `ReadBack::unverified`. MCP tool output is unchanged.
- Rust API: `smix_runner_wire::ReadOutcome` names the three outcomes of a
  read-back. `smix_runner_wire::ReadValue` wraps the value read as JSON.
- Rust API: `smix_driver::looked::{Unverified, Differs, NotRead}` describe
  why a change could not be verified. `Differs::read()` gives the value
  read, and `Differs::words()` gives the explanation.

### Fixed

- **iOS `hideKeyboard` works on a text view.** A `UITextView` that takes
  the keyboard down when it is dragged was not counted among what scrolls,
  so with nothing scrolling around it no drag was tried and the keyboard
  stayed. The form around a text view is dragged first, as before, then the
  text view. In a text view Return and Done, which write a new line there
  unless the app takes them, are now the last thing tried, not the first. A
  text view whose text is another one afterwards is a failure that says so,
  `keyboard_text_changed`, whether or not the keyboard went.
- **An Android command asked of a device still starting says so.** `sim
  lock`, `sim wake` and every other command that sends a key, a touch or a
  setting failed with `cmd: Can't find service: input` and no cause. It now
  says that the device has not finished starting and what to do, cause
  `device`. Nothing is sent again.
- **Android `sim launch` of an app that is not installed says that.** After
  a restart that lost the app, the package manager still described it, and
  smix said the description had no activity table. It now asks the list of
  installed packages too.
- **An unregistered AVD or simulator name is told what it needs.** It was
  refused with "a simulator or emulator needs no registration"; the refusal
  now says that a UDID and `emulator-<port>` need none, that a name does,
  and gives the command for each.
- **`sim create --ios` says when a model needs a newer iOS.** simctl's
  refusal came through alone, cause `unknown`. smix now names the version
  the model needs and the runtimes this Mac has; the cause is `host` when
  none of them will do and `flow` when `--runtime` named an older one.
- **`smix sim clear-data`, `clearState`, `clearAppData` and
  `clearUserDefaults` take an iOS app's old preferences away.** They asked
  the simulator to delete the preferences under the bundle's name, and it
  finds no installed app's there: it answered "not found", smix took that for
  done, and the app's next start read its old values again (20 of 20 clears
  on iOS 27.0, 5 of 6 on 26.5). A value the app then set unchanged was not
  written to its new container at all. smix now names the preferences by
  their path in the app's container, also when the file is gone already, so a
  simulator an older smix cleared is put right by the next clear. When the
  file still holds what `defaults` did not find, the command fails and says
  so. `sim clear-data` then asks the simulator for the app's preferences:
  `verified: true` says that it answered with none, an answer with some fails
  the command, and no answer is `false` with the reason. A flow that relied on
  an old preference staying behind now starts without it.
- **`smix sim settings --app` names the language an iOS app set for
  itself.** It asked by the bundle's name too, and said `ownLanguage: null`
  of an app that had one. A language that could not be read now fails the command
  instead of reading as none.
- **`sim settings` says when a simulator's setting could not be read.** Any
  failure of `defaults` was taken for a key nobody had written: with
  CoreSimulator not answering, the listing said every switch was off, the
  text size large and the hour cycle the region's, and exited 0. A setting
  put back to `auto` passed though the old value had not been deleted. Now
  only `defaults` saying that the key or its domain is not there means the
  default; any other failure fails the command with the simulator's words.
  `SimctlClient::accessibility` and `settings_snapshot` return that error.
- **On iOS a launch is read back in its own time while another client asks
  for the tree.** The runner asks XCUITest one thing at a time, and a tree
  read made while the app was being started held it for 64 s; the launch
  waited behind it for 56 s. The runner now answers `/app/launched` within
  7 s of its arrival, the time in line included, with `seen:
  "not-answered"` when XCUITest gave no word by then, and the launch is
  `verified: false`, `readOutcome: "unread"`. A look that lost some of its
  5 s in line says `running-foreground` when it sees the app in front and
  `not-answered` for any other state, which a slow start would also read. With an older runner, or one
  that does not answer at all, the host gives up after 22 s. In
  `SmixRunnerCore`, `AppRunningWaiter` takes the moment to stop looking (a
  `Date`) where it took a number of seconds; only a runner implements it.

- **`smix runner up` on Android takes no port from another device.** adb gives
  a host port to one device at a time, and a runner brought up on the port of
  another emulator's running runner put that one out of reach without a word.
  It is refused, exit 1, naming the device that has the port. A device ledger
  that does not read is named, and the runner comes up. Rust API:
  `AndroidUpError` gains `PortShared`.
- **An Android emulator is called off only when its process is gone.** adb
  can stop listing one that still runs, and 26 took that for off. `smix sim
  shutdown --device emulator-<port>` said `was already shut down`, dropped the
  boot record and exited 0; `lease reconcile`, `cleanup` and `down` cleared
  the ledger. All of them, and a shutdown whose emulator left adb's list and
  stayed, now wait up to 30 seconds for it to quit or return, then end the
  process the ledger says smix started (same pid, same start time) or fail,
  name the pid and keep the record. `sim boot` by serial starts no second
  emulator on the port, `sim delete` does not delete the AVD of one that
  runs, `lease prune` keeps its ledger, `status` shows it as running, no
  departure is recorded, and `cleanup --orphans` keeps its settings row as
  `not-answering` and reclaims one nobody holds. A boot that fails after 180
  seconds ends the emulator it started also when that never reached adb. A
  process table that could not be read is said, and no emulator is shut down,
  started again, deleted or forgotten on the strength of it; `status` shows
  such an emulator as off and says that it was not read. An emulator that took
  the port of one smix started, once that one had quit, is left alone: `sim
  shutdown` refuses and names `smix lease clear`, which takes the old record
  away, and `sim boot` that finds it running does not call its boot smix's.
  Settings recorded for the first are not put on the second when it is of
  another AVD: what they were before is said and their row goes. The record of
  changed settings outlives a boot by smix, which dropped it unsaid, so
  `cleanup --orphans` still puts them back.
  Rust API: `smix_capsule::emulator_process`, `smix_adb::process_on` and
  `process_of_avd`, `smix_adb::shutdown::listed`, `smix_lease::holder::end`.
- **`smix runner down --runner-port` ends no runner of a phone that was
  unregistered.** The interrupt has the runner close its session on the
  phone. The command exits 1 with `cause: flow` and leaves it running.
- **A long session notices a newer iOS runner's `/keyboard-state`.** A driver
  that once met a runner without the route never asked again, so after the
  runner was replaced its keys still went out as if no hardware keyboard
  could be set. It asks again after 30 seconds;
  `with_keyboard_state_asked_again_after` on `IosDriver` and `BindingDriver`
  gives another time.
- **An Android emulator started by hand without `-port` counts in the device
  budget.** It held its memory and was left out, so a boot could be let in
  beside it that had no room. `smix sim budget` lists it as `avd:<name>` and
  says that nothing tells who owns it.
- **A command that is running reaches no phone whose registration was
  removed.** `smix run`, `runner forward`, `runner supervise` and `sim log
  --follow` asked the registry once, when they began. They now ask while they
  run and end by name with a non-zero exit: a flow fails and is not retried,
  the flows after it are not run, the forward closes its port and what runs
  through it, the supervisor restarts nothing. Every other command that acts
  on a phone asks before each `adb`, `devicectl` or `xcodebuild` it starts, so
  `runner up` and `runner cycle` stop between two steps, and a build under way
  is ended. Nothing more is sent to the phone, not even to clean up, and the
  message says what is left there. A registry that cannot be read ends them
  the same way.
  Rust API: `smix_target::Phone`; `smix_lease::reach` holds what says whether
  a device may be reached, for everything in the process that starts a tool
  against it or asks its runner; `HttpRunnerClient::with_reach_check` asks before each request
  and before it sends one again; `smix_usbmux::forward` and `forward_with`
  take what says whether the device may be reached, and `ReadWrite` gained `shutdown_both`;
  `SuperviseError` gained `Unregistered`; `AdbError`, `DeviceControlError`,
  `AttemptError`, `CycleError` and `AndroidUpError` gained `Refused`.
- **The help of `--ocr-locale` says what is read without it.** It said the
  recogniser works out the language itself. iOS reads the text as English, and
  Android reads Latin script whatever is named.
- **An OCR tap that finds nothing on Android no longer blames Apple Vision.**
  The hint, from the SDK, a flow and the MCP server, names ML Kit there and
  says that it reads Latin script only.
- **A `--host` command stopped with Ctrl-C exits 130.** It exited 143, the code
  of SIGTERM, whichever signal had stopped it, or 255 when the ssh at the
  same terminal ended first.
- **A warning does not show a secret the flow typed.** `expect: { logClean:
  true }` quotes the app's log lines in its warnings, and a line that held a
  value typed with `secret:` had it in full on stderr. It is `***` there once
  the flow has typed it, and always in `warnings`. Logs kept from runs of an earlier version
  can hold such a value: look for `log-hygiene:` in them.
- **A passing run's `warnings` hold a subflow's.** A `runFlow` of a file kept its
  warnings to itself: they were on stderr and not in `--json`.

- **On Android a double tap and a long press touch nothing when a view drawn
  later lies wholly over their element.** Only a tap was held back; these two
  went in and landed on that view. The tree now says
  in what order the views of a window are drawn (`drawingOrder`) and which
  act on a touch (`takesTouches`), and the host reads both before it sends
  anything: it touches a part of the element that shows, or, when none does
  by the end of the look, fails with `NOT_VISIBLE` naming the view. A layer
  that is the element itself by the rule that judges where a press landed is
  pressed as before. The tap a fill makes goes to a part of the field that
  shows, and to its centre as before when none does: an app may lay a layer
  over its field and pass the focus on, and the check of the focus decides.
  A tree from a runner older than 27, or from an app's
  probe older than 27, is read as before; so is a View that Compose hosts, and
  what holds it, in the probe's tree, which cannot say where they are drawn. Rust:
  `A11yNode::drawing_order`, `A11yNode::takes_touches`,
  `smix_host_coord_resolver::Covering::Element`, `same_element`,
  `touch_point_inside`, `touch_point_through_elements`.

- **The plugin's guard against raw `adb` names commands that run.** It
  offered `smix fill --device …` and `smix find --device …` without the
  selector both need.

- **Folding or turning a simulator refuses on a macOS without the functions
  it needs, instead of ending the process.** smix linked two functions of
  Apple's that no header declares, `xpc_endpoint_create_mach_port_4sim` and
  `xpc_connection_enable_sim2host_4sim`. They are looked up when they are
  needed, and a missing one is named in the failure.

- **An iOS tap by identifier that swiped waits for the scrolling to end
  before it touches.** When the element was still out of reach as the
  swipes ended and the glide brought it into reach a look later, the runner
  touched it at once: on a simulator the answer was `ok: true` and the app
  counted no press. It now waits for the screen to come to rest at whichever
  look the element becomes reachable, and touches only where a touch still
  reaches it. The wait also reads the position up and down; it read only the
  one to the side, so scrolling up or down was taken for still after three
  reads. An element still moving when the looks end is not touched and is
  reported `not-hittable`, with the new optional key `stillMoving: true` in
  the `/tap-by-id` answer (`still_moving` in the Rust `TapByIdAnswer`), and
  the message says `nothing pressed: it was still moving after <ms> ms`
  rather than that it was off the screen or covered. A tap that swiped nothing waits no longer than it
  did.
- **The native libraries in the Swift and Android SDKs no longer hold the
  home directory of the machine they were built on.** A panic in one now names
  a dependency's file under `/cargo/registry/src/`.
- **A fill on Android no longer loses its first keys to a keyboard that has
  just started.** The clear before the text set the field's text to nothing,
  which makes a View's keyboard start its input again; one that had itself
  just started did so late, and the app refused the keys typed until then.
  The clear now deletes by keys, after which nothing starts again. It can
  still happen after a clear by a set, and then a failed `--reads` says so.
- **`smix run --metro-log-url -` reads what is piped into it.** No line of
  a pipe was ever read: the input was opened anew every 100 ms and sought
  in, which a pipe refuses, and every `expect: signal` reported a line
  never seen. A pipe is now read from its first byte, once, across the
  flows of the command; the run ends with its flows whether the pipe is
  open or closed. A regular file given as input is tailed from its end, as
  before. A terminal is not read, with a warning.
- **A ledger leaves out the whole of a value with spaces in it.** The
  values of `--env` and `--child-env` are kept out of the ledger and of
  what `smix status` prints, but only their first word was.
- **A command no longer lets adb or simctl read its caller's input.** A
  child was given smix's own standard input, and `adb shell` reads what it
  is given to the end: a `while read` loop around a smix command lost its
  other lines, and a run that reads a pipe would have lost its log.
- **`metroLog` in `.smix/config.yaml` is read.** The documentation and the
  failure of an `expect: signal` with no source sent a reader there, and
  nothing read it. `url` is the source when `--metro-log-url` is not given,
  `allowlist` the lines `expectLogClean` lets pass. An unknown key, a wrong
  type, a pattern that does not compile and a file that is not YAML are
  refused before the run (exit 2). `Rust API:` `FlowArgs` has
  `metro_log_allowlist`. A run started with `--host`, `--nodes` or
  `--parallel` is handed what the file here says, never on a command line,
  and reads no such file of its own.
- **The fixture registry is named by its flag.** The guide and the failure of
  a `fixture:` step said `fixturesRegistry` in the configuration file, which
  nothing reads: it is `--fixture-registry <PATH>`.
- **`smix run --parallel` and `--nodes` hand on `--metro-log-url`.** Both
  left it out without a word, so `expect: signal` had no log to read. `-`
  is refused with both and `file://` with `--nodes`, exit 2, by name: the
  input and the file are this command's and this machine's.
- **The PIN of `smix sim boot --unlock-pin` is in no argument list of adb.**
  It was an argument of `adb shell input text`, which every process on this
  machine could read while it ran. It now goes over adb's standard input.
  On the emulator it is still an argument of the `input` that types it. A
  password may hold any printable ASCII character, the space included, up
  to 16 of them; it had to be letters and digits.
- **`smix sim accessibility --device <d>` fails with `cause: device`, not
  `smix`, when a setting and what an app reads of it disagree.** Both are
  readings of the device. A runner whose read failed keeps its own cause.
  When a disagreement and a failed runner read come together, the
  disagreement decides: `device`, where it was the runner's `host`. The
  failure lists every row in `misses`, and the sentence gives both values:
  "the system setting reads <a>; an app is told <b>".
- **A value sent with `--host` or `run --nodes` is in no process list.**
  `--host` wrote the value of every variable it sends (`--text-env`,
  `--reads-env`, a bare `--env NAME` or `--child-env NAME`, and the
  `SMIX_*` settings) into the line given to ssh, and `run --nodes` gave
  each node a bare `--env NAME` as `--env NAME=VALUE`: the values stood in
  the process list of both machines while the command ran, in 26.16, the
  release that brought `--host` and a bare `--env NAME`. They now go on ssh's standard input, ahead of
  the caller's own input, which the command over there still gets byte for
  byte; the line holds their names only. Values that do not arrive whole
  run nothing there (exit 255, and a sentence on stderr says so). A name
  the shell over there cannot set is refused before anything is sent
  (exit 2). A node's run under `--nodes` no longer reads this run's input.
  `run --parallel` passes a bare `--env NAME` to each device's run by its
  name, where it gave the value. `--reads-env` is now sent with `--host`
  as `--text-env` is; before, the command over there did not find it.

- **`--metro-log-url file://` naming a fifo is refused before the run.**
  A fifo nobody wrote to kept `smix run` from exiting after it had printed
  its result. A `file://` path that is there and is not a regular file is
  now refused before anything runs (exit 2), as `--log-file` is; `-` and
  `stdin://` are not looked at.

- **A ledger keeps no value of `--child-env` or of what `fill` types.**
  A device ledger records the command line that holds the device, and
  `smix status`, `smix lease`, `smix down` and `smix cleanup` show it. The
  values of `--child-env NAME=VALUE`, and of `--text` and `--reads` on a
  `fill`, were kept and shown as typed; now it is `--child-env NAME=…` and
  `--text …`, as it was for `--env` and `--unlock-pin`. A ledger written with one is rewritten without it the
  first time it is read.

- **smix-probe sees all of a View while the keyboard has pushed the window
  up.** With `adjustPan` the system moves the screen's content up when the
  keyboard opens, and the probe reported every View as that much shorter
  than it is: a field 118 pixels high as 37, and a label shorter than the
  move as not on the screen at all, so a find by its id had no candidates.
  The probe now places what shows of a View where the View is drawn, and
  counts what the move pushed above the window as not shown; it does the
  same for Compose nodes and for the area an opaque window covers. Apps
  must be built with the new probe to get this. 26.16.0 has the fault:
  while the keyboard has pushed the window up, short View elements are
  "not there", so an absence check on one can pass though it is on the
  screen.
- **An Android fill whose field the keyboard moves away from the place of the
  tap is written, not refused after 6 s.** The runner notes the field under
  the point of a fill's tap before the touch, and takes the focused field for
  the one tapped when it is that field, still reading as it did and, in a list
  of Views, at the same row and column, wherever it has moved. The tap
  sends the frame of the field's window with the field's box, so a field in
  a window still sliding in is noted where it stands in its window; for a
  field read through smix-probe that is the `windowFrame` of the field's
  root, and an app built with an older probe has its field compared on the
  screen. A form whose
  fields scroll above the keyboard was filled when the runner looked before
  the scroll and refused when it looked after it. A frame, a caption or an icon
  whose tap makes the app focus a field away from the place of the tap is
  still refused. The text can reach another row where a list gives the
  focused field another row's data and the field reads as it did: see the
  fill's notes in the actions guide.
- **An Android fill looks for the focus without reading every window each
  time.** A field that carries the name and holds the place of the tap, or the
  field the tap noted, is taken with no walk of the windows; a refusal the look
  before gave about the same field standing where it stood is given again
  until the wait ends, and then walked once more; a walk reads the
  application windows, the focused field's window and any window that takes
  touches at the place of the tap, and the rest only when those leave the
  answer open. On Android 14 and later the nodes are read fresh after one
  clear of the cache.
- **An iOS fill or clear empties a field whose caret the tap put inside its
  text.** The runner clears a field with backward delete keys, which take only
  the text before the caret, and a tap on a long field leaves the caret where
  it lands. The text after the caret stayed: earlier 27.0 builds then refused
  the fill or clear with `field_not_empty` after the text before the caret was
  already deleted. When the fill or clear tapped a point (words read off the
  screen, an anchored place, a point, or the centre of the field it names),
  and the field still holds text half a second after a clear and reads
  shorter than before that clear, the runner now taps again at the same place
  in the field, placed in the frame the field has at that read, and then
  sends as many backward delete keys as the field still holds plus four. The
  tap goes only while the focus is still in the field that was cleared and
  only inside its frame, and it repeats while each clear leaves the field
  shorter, until `clearBoundMs` has passed since the first clear. The tap
  goes only where neither the keyboard, the bar above its keys and the row
  of Emoji and dictation keys under them included, nor another window of
  the app shorter than the app covers that place, read in the same look as
  the field's frame. The keyboard covers that much whichever window it
  hangs in; a container of the app that holds the whole field is
  never taken for the bar. A window that spans the app, such as the one
  holding the keyboard's input view, covers nothing beyond its keyboard. A
  covered place gets no tap and no later tap in that fill or clear: the
  clear goes on with its backward delete keys and ends as it would have
  without the tap, and the read's `fill-clear-read` line says
  `decision=covered`. Every read that looked before a tap again also says
  `cover=` (the frame that holds the place, or `none`) and `point=` (the
  place). A field the
  first clear empties gets the same keys as before; a fill or clear that
  tapped no point is cleared once more with backward delete keys only, as
  before. The `fill-clear-end` line of the runner log counts these taps as
  `retaps=`. 26.16.0 read the field's length once (or used the length it
  had counted from earlier fills), sent that many backward delete keys plus
  four, and typed without reading the field back: on such a field it could
  leave the text after the caret, type the new text in front of it, and answer
  `ok: true`; a clear could leave the same text and answer `ok: true` too.
- **A declared secret is masked where it is an element's identifier too.** A
  field whose identifier mirrors what it holds put the secret in the
  `visibleElements` of a failure, and in what a refused or forced fill says
  about the field that held the keyboard focus. Such an identifier reads `***`
  now in every output of `smix fill`, `smix run`, `smix_fill` and the SDKs;
  the element's type is still said. The warning of a fill's missed tap under
  `SMIX_TAP_HIT_MISMATCH=warn` is masked the same way. A secret that
  holds a `"`, a `\` or a control character can stay visible inside a name.
- **The failure a run or a fill ends with hides two more spellings of a
  secret.** When a run, `smix fill` or the MCP fill ends with a failure of an
  action on the device, the message, hint and suggestions of that failure also
  hide a declared secret of four characters or more where the whole of it is
  written the way Rust's `{:?}` prints it (`"` as `\"`, `\` as `\\`, a line
  break as `\n`), and its first three or more characters, as they are, right
  before a `…`. A secret can still stay in part where the mask of another
  secret has already taken some of it, and the `STEP` lines, the step records
  of `--debug-output` and some errors about the flow or the command line
  itself are not covered.
- **A runner's error body that is shortened says so.** A body without a
  `message` was cut at 200 characters without a sign; `…` stands after them
  now when more than white space was left off.
- **A failure and a warning quote an element's identifier.** A missed, covered
  or moving tap said `id=form-submit-button`; it says
  `id="form-submit-button"` now, as a selector is written in the same
  sentence.
- **Rust: the issued-action ledger no longer lists a `set_text` that changed
  nothing.** One that iOS refuses, or that is refused because the keyboard
  focus was not in the field, was listed as a fill. A `fill` or `set_text` of
  a named field, or at a place, is left out when its target was refused before
  or by the touch (not found, gone, hidden, covered, missed, or a point that
  could not be placed in the space the screen is read in), when the keyboard
  focus was not in it, when the driver cannot do what was asked, and when no
  runner was on the port. A failure that carries a reading, and any other
  failure, stays listed. One that names `focused` is always listed.
- **A flow expression refused for what it compares no longer prints the
  value of a variable.** `assertTrue: "${E2E_PASSWORD > 3}"` failed with the
  password in its message. The failure still quotes the expression as
  written, and gives a string as `String(..)`, an empty one as `String("")`;
  numbers are printed as before.
- **Rust: `{:?}` no longer prints a typed text or a variable's value.** It
  hides them in the arguments of a flow's steps (`inputText` into a field,
  `setText`, `pasteText`, the variables of `runFlow` and `runScript`), in
  `TypedRead` and `Held`, in `SessionAppLifecycleRequest` and in what a `RecordedEvent`
  carries, whose keys it still prints.
- **A message that gives an iOS `smix runner up` to type gives it with
  `--app`.** The command is refused without one by default, and the hints for a port
  nothing answers on, a runner older than this smix, a device with no
  runner to cycle and a Mac with several signing teams left it out, as did
  some guides.
- **In the Swift and Kotlin SDKs `tree()` and every call that names an
  element failed, whatever was on the screen.** `tap` and `fill` ended at
  once with `DRIVER_ERROR` and `invalid tree JSON: missing field rawType`;
  `tree()` and every check of a `find` ended with `tree JSON decode failed`.
  Calls that name no element, such as `tapAtCoord` and `pressKey`, were not
  touched. The native library's `SmixDriver.tree` answered the tree inside
  an object that says which reader it came from, and the SDKs took that
  answer for the tree itself. It answers the tree's root again. The first
  release that fails is 11.0.0.
- **In the TypeScript SDK every call that names an element failed from
  10.0.0 on, for the same reason.** `tap` and `fill` rejected with the
  resolver's `invalid tree JSON` error, the checks of a `find` with
  `DRIVER_ERROR`, and `snapshotTree` gave the object instead of the tree.
  The SDK now takes the root from it. This follows from the code and was
  not read on a device.
- **The Kotlin SDK's `toBeVisible`, `toContainText`, `toHaveLabel` and
  `toHaveCount` failed on any screen with an element that is not selected,**
  with an `invalid tree JSON` error that names a missing field. They wrote
  the tree out again before resolving the selector in it, without the
  fields that held their default. They now resolve in the tree as the
  library answered it, as `tap` and `fill` do. From 11.0.0 on, the failure
  of `tree()` above ended these checks first.
- **`smix sim boot` of an Android emulator no longer fails when simctl
  does.** On a Mac every such boot ran `xcrun simctl list devices -j` twice,
  and ended in simctl's error when it failed. An emulator that is already
  running is now booted without asking simctl. Starting one that is off
  lists the simulators once, because they share the machine's memory with
  it; when that list cannot be read, the emulator starts without that check:
  neither the memory running simulators hold nor the rule that a Vision Pro
  or an Apple TV runs alone is applied, and stderr says both and why.
  Devices left behind are looked for in simctl's list only when one of them
  is a simulator, and `smix run` on a registered Android phone no longer
  asks for the list.
- **A check of the ledgers that simctl did not answer is said.** Before
  `run`, `runner`, `sim` and `lease` commands smix looks whether the
  simulators it has ledgers for are still there; when simctl could not list
  them it went on in silence, and now prints a warning with the reason.
- **`killApp` on a physical iPhone or iPad failed with `terminate is not
  available on a physical device … Instead: do it through the runner
  session`, inside a flow that was already in one, and `stopApp` passed
  there without stopping the app.**
  devicectl cannot end an app by its bundle id. On a phone the step now
  asks the runner to end the app its session was opened for
  (`POST /session/terminate-app`), which reads the app's state back: a state
  read as running (`runningBackgroundSuspended`, `runningBackground`,
  `runningForeground`) fails the step with `cause: device`, and an answer
  that gives no state, or `ok: false`, passes with a warning that the stop
  was not read back. Another app on a phone is refused by name
  (`cause: flow`), with `--app <that app>` as the way to reach it. `killApp`
  and `stopApp` still stop the app the same way as each other. `launchApp`
  stops the app before it launches it through the same runner call, read
  back the same way; with no session open for the app it launches the app
  as it is and its warning names how to have it stopped first. A simulator
  and an Android device stop the app as before. Rust API: `App::terminate`
  returns `Option<String>`, the warning when the stop was not read back.
- **`smix run --app-log` on a physical iPhone or iPad ran, read nothing,
  and failed every `expect: signal` as a line never seen.** The app's log
  was read with `simctl spawn <udid> log stream`, which cannot start for a
  phone. The flag is now refused for a registered physical iPhone or iPad
  before the run starts, as a usage error (exit 2, `cause: flow`), and the
  sentence says what there is instead: Console.app on this Mac, with the
  device chosen in its sidebar.
- **`smix run --log-file` on a fifo, a directory, a socket or a device ran,
  read nothing, and failed every `expect: signal` as a line never seen.** A
  tail starts at the file's end, and only a regular file has one. A path
  that is there and is not a regular file is now refused by name before the
  run starts, as a usage error (exit 2, `cause: flow`). A file that does not
  exist yet is tailed once it does, as before.
- **The program `--app-log` reads the app's log from ended without a word
  when it failed, and was killed as soon as its output ended or held a
  line that was not UTF-8.** Its standard error went to `/dev/null`, so a
  `simctl spawn … log stream` that could not start on its device said
  nothing, and every later `expect: signal` reported only a line never
  seen. When its output ended, or a line could not be read as UTF-8, the
  program was killed at once, a program that had only closed its output
  and kept running too, nothing was said, and its exit was collected at
  no set time after. Now its standard error is read beside its output: a
  program that ends with a failing status before the run stops it is said
  on standard error once, with its exit status and up to 64 KiB of what it
  said there (`stderr cut short` when there was more, or when something
  it started still held standard error half a second after it exited). A
  line that is not UTF-8 is kept with the bad bytes replaced. Output that
  cannot be read ends the program and says the error. A program that
  closes its output is no longer killed at once: it runs until it exits or
  the run stops. The run stops each log program and waits for it to end
  before it closes the runner session.
- **`smix runner down --device` stops that device's runner also when another
  device is recorded on the same port.** It was refused with `the ledger has 2
  running runners on one port`, and the command that message advised was the one
  just refused; a port forward of the other device was stopped with this one's.
  Now the other device keeps its runner, its forward and its records, with
  `--take-over` and `--include-unrecorded` too. The port is not asked then: the
  result is exit 0 with `verified: false` and `after.answers: null`, and `why`
  names the other device. `smix capsule down`, `smix cleanup`,
  `smix lease reconcile` and the MCP tool `smix_release` stop their own device's
  runner in the same way, and `smix_release` gives its device back where it kept
  it. `smix runner cycle --device` on such a port cycles nothing and names both
  ways out.
- **A command that takes a device over from a session that ended no longer
  stops another device's runner.** `smix run`, `smix sim uninstall` and the
  other commands that take a device, and the MCP tool `smix_use`, first close
  what that session left. When its runner had ended and another device's runner
  was running on the same port, the other device's runner was stopped. It now
  keeps running, and the line printed for the close names it.
- **The sidecar of `smix runner up --supervise` no longer restarts another
  device's runner.** Once its own runner had ended and another iOS
  device's was running on the same port, it watched and restarted that one. It
  now ends, says whose port it is and sends nothing to it.
- **A supervisor that restarted its runner is still the only one, and `smix
  runner down` stops it, also after a restart during a `smix run`.** A restart
  through `xcodebuild` started a second supervisor and recorded that one, so
  the first went on unrecorded, and `runner down` could refuse because of it.
  The first now goes on with the new runner and is the one recorded, also when
  it was started by hand with `smix runner supervise`; a sidecar recorded
  before is ended. A supervisor that cannot be recorded ends, and says that the
  runner is up and nothing watches it. `smix runner cycle` is as before: it
  keeps the runner and its sidecar when the runner restarts in place, and
  replaces both when it has to go through `xcodebuild`. When the supervisor's
  restart came during a `smix run`, the end of the run dropped the new runner
  from this machine's records: `smix runner down` did not find it. The runner and its supervisor now stay recorded
  and the next `smix run` goes on with them. `App::release_device_lease` in
  `smix-sdk` keeps the records of a runner that was up before the device was
  taken in the same way.
- **An iOS runner that ended while a run held its simulator no longer makes the
  next command restart that simulator.** A `smix run` that has a device
  (`--device`, or the project's default one) and `App::release_device_lease` in
  `smix-sdk` left the ended runner recorded, and the next command that took the
  device shut down a simulator smix had booted. They now drop it. A runner and a
  supervisor that were both recorded before stay recorded while either of them
  runs, and an Android runner always does; when that runner has ended, the next
  command that takes the device still shuts down a device smix booted.
- **A restart no longer stops a runner that another command started on the same
  simulator or phone before the restart had stopped the old one, and a failed
  `runner up` no longer drops the record of another command's runner.** `smix
  runner cycle`, `smix runner up --force` and a supervisor could stop that one,
  and `smix runner down` did not find one whose record was dropped. A restart
  that finds another runner recorded in place of the one it has to stop now
  leaves it alone, starts nothing, names its process and exits 1. A supervisor
  whose new runner is not the recorded one any more stops the one it started,
  and ends.
- **The commands a refusal gives to look at a holder that could not be read can
  be run as printed.** `smix runner down --runner-port <port>` said `smix status
  --device the device behind port <port>`. It now gives the id of the ledger
  that did not read, and `smix status` when none can be named. A path or an id
  with a space in it is quoted.
- **`smix run --parallel` and `--nodes` dropped `--app-log` and
  `--log-file` without a word**, for every kind of device, so
  `expect: signal` read no log at all. With `--parallel` each device's
  run now reads its own app log and tails the same files, and refuses
  `--app-log` for a physical iPhone or iPad as a run on one device does.
  `--nodes` passes `--app-log` to every node and refuses `--log-file` as
  a usage error (exit 2, `cause: flow`): the file is on this machine and
  every flow runs on another.
- **`setPosture` on a physical iPhone or iPad said `this device is Ios`.**
  It now says the device is a physical iPhone or iPad.
- **A phone this machine's registry cannot answer for is refused.** When that
  registry did not load, the opt-in in a checkout's old book was taken in its
  place. The refusal says the registry could not be read.
- **A checkout's book cannot make a phone of this machine's something else.**
  Since 2.3.0 the destructive-action gate passed when a book row gave a
  registered phone's identifier as a simulator's, an emulator's, or with no
  kind. No route was found by which a destructive action then reached a real
  phone: simctl does not list a phone, and an emulator row is addressed through
  a running AVD of that name. The phone is now a phone under every name. A
  device only a book calls virtual is taken as a simulator when simctl lists
  it, and as an emulator only when its identifier has the `emulator-<port>`
  shape adb gives emulators; adb's listing is not read for it.
- **`smix lease migrate`, `smix sim allow-destructive` and `smix sim unregister`
  hold the registry from reading it to writing it.** They read it, let go and
  wrote back, so what somebody else changed in between could be undone.
  `migrate` now writes only the rows it adds.
- **`smix lease migrate` leaves this machine's aliases where they are.** An alias
  a book gave to another device went to the one whose identifier sorted first,
  which could take it from the machine's. The book's device is recorded under a
  name with the start of its identifier after it.
- **`smix lease migrate` writes nothing into the checkout it reads.** It folded
  the checkout's `sims.json` into a store beside it.
- **Registering an alias again keeps the phone's opt-in, and says what it
  recorded.** It was reset to refused, under that alias only, and another alias
  registered for an allowed phone was refused beside it.
- **`smix sim unregister` with `SMIX_SIMS_JSON` keeps the runner bundle id prefix
  of a device this machine's own registry still names.**
- **`smix sim allow-destructive` is read back from this machine's registry.**
  It was read from that registry merged with the checkout's old book, and
  reported `verified: false` in a checkout whose book withheld the opt-in. It
  is now verified, with a note that the book still refuses there and the way
  past it. When the registry could not be read again it says the opt-in was
  written and not read back, in place of `destructive actions allowed`.
- **`smix sim allow-destructive --device <word>` goes to the device the same
  word names in every other command:** an alias comes before another
  device's name. It took the first row that had the word as either, so the
  opt-in could land on a different device.
- **The runner on a physical iPhone died with `Accept(24): Too many open
  files` after a dozen or so flows.** The host reaches a phone's runner
  through the port forward `runner up` starts, one tunnel per connection.
  When the host closed a connection, the forward did not pass the close on,
  so the runner, which keeps a connection open for its next request until
  the client ends it, held one descriptor for every request it had ever
  answered. The forward now ends the tunnel's sending side as soon as the
  host's side closes, and the runner closes its end. A simulator's runner
  is reached without the forward and was not affected. A forward started
  by smix 26 or earlier keeps leaking until it is restarted: `smix runner
  down --device <udid>`, then `smix runner up --device <udid> --app
  <bundle-id>`.
- **`waitForAnimationToEnd` on a physical iPhone or iPad failed every time
  with `capture_bgra is not available on a physical device`.** The step
  compares frames until two in a row match, and took them by surface
  capture, which only a simulator has. On a phone the frames now come from
  the runner on the device (`GET /screenshot`, the same route
  `smix_tap_then_screenshot` uses), compared by the same rule, with the
  same ceiling and no fixed sleep; a runner capture is slower than a
  simulator's, so each look takes longer. A runner that took no picture
  fails the step with the runner's own reason, and a runner older than the
  route is told to be brought up again. `App::capture_bgra` gives the
  runner's PNG frame on a phone in the same way. A simulator's frames are
  taken as before.
- **`runner up` on a physical iPhone stopped with `"SmixRunnerUITests"
  requires a provisioning profile`, whatever the team.** smix 26 passed the
  team and `-allowProvisioningUpdates` to `xcodebuild` and no signing
  style; the runner project sets none, and Xcode then signed the test
  target manually. A build for a phone now also passes
  `CODE_SIGN_STYLE=Automatic`, which signs every target of the runner
  automatically under the team, with no copy of the runner project and no
  `--runner-project`. A simulator build is given nothing about signing, as
  before.
- **`runner up` on a physical iPhone whose test runner timed out turning on
  automation mode says the likely reason.** When `xcodebuild` ends after
  `The test runner failed to initialize for UI testing. (Underlying Error:
  Timed out while enabling automation mode.)`, the failure begins `likely:
  UI Automation is off on <device> (Settings → Developer → Enable UI
  Automation)`, then gives `xcodebuild`'s line as written and the log tail,
  with `cause: device`, as for a phone that is locked or does not trust
  this Mac. Before, the failure was the log tail with `cause: unknown`. A
  simulator's log is read as before.

- **A fill or clear is judged by what the field reads.** The field is read
  before the clear and after the keys, so text that was already there is
  not taken for a rewrite. On iOS 27.0 a field emptied by the delete keys
  gives no value, and two such reads in a row are taken as empty. On
  Android, a failed final check keeps what the field read.
- **A named fill or clear checks where the tap put focus.** When the
  runner sees no focus in the tapped field, a fill or clear sends nothing
  more on either platform, unless iOS is given `--force-key-events`; an
  Android fill whose clear went out first says what that clear did.
- **Long Android typing stops once the field has lost the focus.** Text
  longer than one chunk of 32 characters is typed chunk by chunk, and a
  field read without the focus after a chunk stops the typing with
  `focus_left`, naming the chunk.

- **Android `runner up --app` (`--bundle` in 26) did not start an app whose
  applicationId differs from its namespace.** The launcher class of such an app lies
  outside its package and the package manager names it in full
  (`com.example.cpplus/com.example.nativeapp.MainActivity`); `runner up`
  put a dot in front of that name, so `am start` asked for
  `com.example.cpplus/.com.example.nativeapp.MainActivity`, a class that
  does not exist. It now starts the class the device names, as `sim launch`
  and `launchApp` already did. An `activity:` named in an apps config is
  still used as given.

- **A zero-time scroll succeeds when the first look finds the target wholly in view.** Previously `smix_scroll` with `timeoutMs: 0` and `scrollUntilVisible` with `timeout: 0` required a second look even when the first found the whole target. Both now look once and send no swipe. If the target falls short of the required visibility, the failure says it looked once and did not swipe.


- **An emulator forking a child is counted once.** While an emulator had
  forked a child that had not yet started another program, the process
  table held two rows with the emulator's command line and smix read both
  as emulators: `sim boot` / `sim budget` added the emulator's memory twice
  and could refuse a boot that fits; `sim budget`'s `notCounted` could list
  one emulator twice; `smix status`'s memory column could read the child
  instead of the emulator and under-report. A process-table row whose
  parent has the identical command line is that child and is left out.
  smix-adb has `emulators_of`, which reads each row's arguments kept apart.

- **A command that wraps an emulator is not counted as a second one.** A
  process whose command line quotes the emulator's (`sh -c 'qemu-system…
  -avd phone -port 5554; …'`, `caffeinate /…/qemu-system… -avd phone …`) was
  read as an emulator beside the real one: `sim budget` and the refusal of
  `sim boot` weighed the AVD twice, and `smix status` could read the
  wrapper's memory for the emulator's. An emulator is now a process whose
  own program is named `qemu-system…`. `-avd` and `-port` are read from its
  arguments and not from the joined line, so an AVD name with a space is
  read whole.

- **`sim boot` says when it did not record an emulator's process.** When
  the emulator `sim boot` started could not be found again in the process
  table under its AVD and port (or the device ledger could not be written),
  the boot said nothing and smix could later not end that process by its
  pid. The result now has `processNotRecorded`, naming the device and why,
  and the same sentence goes to stderr.

- **An emulator whose console does not answer no longer holds `sim shutdown`, `sim list`, `sim resolve` and `lease status`**: the `adb emu avd name` read of its AVD name ends after 5 s and the adb call is ended. That read follows smix's own question to the console, which is given 2 s, so a console that accepts the connection and never answers is said unread after about 7 s. `sim list` keeps the emulator with `avdUnread` (its text row says `AVD name unread: …`), a command that names that AVD says the serial did not say its name and why, and the departure check before `sim` and `lease` verbs says it could not check that emulator.
- **`sim register` and `sim boot` of a running emulator whose console does not answer `emu avd name` no longer wait on it**: the read ends after 5 s, the same bound `sim list` uses, and the adb call is ended. `sim register` refuses that emulator (it used to wait up to 300 s) and says its console did not answer within 5 s, that the emulator itself may be fine, what `adb get-state` read of it at that moment, and that the same command may be run again. `sim boot` of such an emulator boots it, says on stderr that its AVD was not read and that the device ledger records the boot without the AVD's name, and its `--json` result carries the reason in `after.avdUnread`.
- **No adb call holds a command for as long as adb stays silent.** Stopping an emulator (`sim shutdown`, `cleanup`, `down`, `lease reconcile`) waited with no limit, or for 300 s, on an `adb emu kill` the console never answered. Every adb call that does its work and ends now has a limit, its adb is ended when that passes, and the failure says what `did not answer in <n> s`, with `cause: "host"`, as an emulator that does not say its AVD name has: 60 s for `emu kill` and any other console command, and for a shell command or a removed reverse route that had no limit (the shell commands that were given 300 s keep it); 30 s for what the adb server on this machine answers (`devices`, `forward`); 5 s for a flow setting the emulator's console holds; 300 s for an uninstall or a screenshot; 600 s for installing the runner. A dump smix goes on without (`dumpsys` of the screen or the app in front) is given 10 s and stderr names it. `sim log` without `--follow` ends after 60 s with nothing new from adb. `sim log --follow`, a running recording and the Android runner's own session run until they are stopped.
- **An `xcrun simctl list devices` that fails is no longer read as a machine with no simulators.** `smix status` names it in `unreadable` (`cause: "host"`) and exits 1, where it printed `ok: true` with every simulator off; `smix status --device` says it only for a simulator. `smix doctor` marks its `device` check `skipped` and points at `xcrun simctl list devices`, where it said no simulator is available and proposed `simctl create`, and says the check for simulators started outside smix was not read. `smix run` on a simulator smix neither booted nor was told to take on exits 1 with `cause: "host"`, where it drove it: whether it runs outside smix was not known. A command naming a UDID nobody registered says simctl did not list it, with `cause: "host"`, where it said simctl does not know it; `capsule up` stops before it starts anything. A command on an emulator or a phone no longer asks simctl for this check, and a host without `xcrun` answers as before. On a Mac with only the Command Line Tools, where `xcrun` is there and `xcrun simctl` exits 72, `smix status` now exits 1 with `ok: false`, also for someone who drives only Android devices.
- **An adb that cannot be started (permission denied when smix runs it) is no longer read as no devices.** `smix sim list`, `smix status` and `smix runner up` on an Android device exit 1 with `cause: "host"` and say why adb could not start, where they said there were no devices. A machine with no adb on it still has none.
- **An `adb devices` that runs out of time or ends in failure is no longer read as a machine with no Android devices.** The command that needed the list fails with `cause: "host"` and says that `adb devices` did not answer in 30 s, or how it exited and in what words: `runner up` on an Android device (it would have said there is no such device), `sim register` of an emulator serial (it would have recorded a running emulator as off), `sim boot` of an emulator (it would have started a second one), and a command naming an emulator serial nobody registered without `--platform` (it would have said adb lists no such device). `sim list` prints the simulators, says the Android devices are not in the list and exits 1; `status` names the running emulators and their memory in `unreadable` and exits 1; `doctor` says the check for devices started outside smix was not read; the check of the ledgers before a `sim`, `run`, `runner` or `lease` command says on stderr that it could not look for the Android devices. A command on an emulator's alias says that where it is running could not be read, where it said the AVD is not running and to start it with `sim boot` (`cause: "device"`), and a verb on such an alias no longer dials the registered or default runner port instead. A machine with no adb reads as before: it has no Android devices.
- **`sim boot` of an emulator ends at the first `adb devices` that gives no list.** With an adb that never answers it looked four times by alias, 120 s, and twice by serial, once more each when a device ledger named an Android device; it now fails after one look, 30 s, and starts nothing.
- **Android says why the app's probe gave no tree.** `/probe/tree` answered 503 `<app>'s probe answered without a tree` whatever the reason. A probe from 27.0.0 gives its reason and it now follows (`smix tree --reader semantics` prints it): it refused the caller, the app's main thread did not take the read in time, or the app's code threw, with the class of what it threw. From an older probe it says only that the probe answered with an error, because that text could hold what was on the screen. For the same reason the messages of what the app's code threw are no longer in a tap's `readerError` or in the 404 and 500 of `/probe/tree`, which name the class.
- **smix-probe reports the elements a View draws itself.** A chart that
  tells accessibility about its bars through an `AccessibilityNodeProvider`
  (`ExploreByTouchHelper` is one) had them in `smix tree --reader a11y` and
  nowhere in what a flow reads once the app carried the probe, so `tapOn`
  answered `ELEMENT_NOT_FOUND`. They are now in the probe's tree under the
  View that draws them, with id, label, text and place, whether each is
  selected and, for one that can be checked, whether it is checked. Name them
  by the short id, `bar-1` for `com.example:id/bar-1`, as every View's. A tap
  on one is a touch at the centre of its rectangle; where that point is inside
  several of them, the result of `smix tap` is `verified: false` and names
  them, because only the app knows which it acted on. A flow's `tapOn` passes
  there and says nothing of it, and a tap judged from the accessibility tree
  (no probe) is `verified: true`. With a probe, `verified: true` can still be
  wrong where one of the elements that overlap at the point was left out; the
  CLI guide says when. System controls with such a
  provider (`NumberPicker`) list their parts too, so a search by text can find
  more than before. It takes API 34; on API 33 a command that reads the app
  through the probe says on stderr, once a run, that they are missing and what
  lists them. A `WebView`'s page is not read. What an element
  marked as a password says (text, description, hint) is masked with `•`.
  A provider that throws when the
  probe asks it fails the probe's read of the whole screen (`the probe could
  not read the tree: …`), and smix reads that screen from the accessibility
  tree; 26 did not ask it. The change is in the probe: raise the app's
  dependency and rebuild. Rust: `smix_runner_wire::TapAtCoordResult` has a new
  field, `several`, holding the new `DrawnElement`, so a struct literal of it
  no longer compiles without `several` or `..Default::default()`.
- **`runner down --include-unrecorded` signals only the `xcodebuild` session of the runner on that port.** The session was the first process `pgrep -f` found with the words, so a shell, `pgrep` or `log` run with the same words could be taken for it and interrupted, and so could the session of another runner on the same device; `status` showed its pid too. A session is now a process whose program is `xcodebuild`, whose arguments ask for `test` or `test-without-building` and whose `-destination` names the device, and not its copy in a child that has not yet run its own program; somebody's `xcodebuild build` of the same scheme for the same device is left alone. A session that started after the process holding the port, or that the device ledger records for another port, is not that runner's: a runner on 22095 that outlived its session no longer has the session of the same device's runner on 22096 interrupted in its place. When which session drives the runner cannot be told (two of them name the device; the device has another runner on another port and no record says whose the session is; a start time, a process or the ledger was not read), `runner down` signals none and fails with `cause: "host"`, naming the pids, the reason and how to end the right one; `status` gives that runner no `sessionPid` and says the same in its `note`.
- **A runner teardown keeps a refusal after an earlier problem.** If a port
  forward was stopped or could not be stopped before an unrecorded runner
  refused the teardown, the command reports what happened and then reports
  the refusal. If a recorded runner was partly stopped and the ownership
  recheck refuses the rest, the earlier problems likewise come first.
  `capsule down` and the session reconciler stop that device's plan on
  either refusal. A port whose recorded runner was stopped considers only
  the session recorded for it, so a colleague's earlier `xcodebuild test`
  of the same device is left alone. If that port still answers, the command
  says its app still serves. When a port has no record and `pgrep` could not
  be run, the command says which check it could not make. `xcodebuild test
  -enumerate-tests` lists tests without driving the runner. A session that
  began after another port's runner app was already up cannot drive that
  app and can still be considered for this port.
- **Automatic cleanup checks for sessions before shutting down an iOS
  simulator.** `smix down`, `smix capsule down`, and reconciliation,
  including reconciliation when the Rust SDK acquires a lease, check the
  device lease and then look at runner listeners on every port. If a
  session drives the simulator, might drive it, or the process survey
  could not answer, the shutdown is refused and the reason is reported.
  `smix down` leaves a device whose teardown was refused running and
  continues with the other devices. `smix down` waits for the runner port's
  teardown result before any iOS shutdown, so a refusal that cannot name a
  device leaves every iOS simulator running. Android emulator cleanup still
  uses the device lease.
- **Rust: which session drives a runner is a type.** `smix_capsule::runner_view::Session` (`NotFound`, `Pid`, `Unclear`) replaces `Option<u32>`: `Listener::session_pid` is `Listener::session`, `Seen::ProcessOnly`'s `session_pid` is `session`, and `Seen::Both`'s `live_session_pid` is `live_session`. `smix_capsule::runner::decide_unrecorded` takes `Vec<Session>`, `Unrecorded` has a new variant `Unclear`, and `runner_view::Unclear` and `runner::unclear_refusal` are new. `smix_lease::procinfo` gains `args` and `started`. See `docs/migrating-to-27.md`.
- **A simulator's memory in `status` no longer counts processes that only name it.** Any process with `launchd_sim` and the device's UDID in its command line was counted with all its children; now the program has to be `launchd_sim`, wherever it is run from, a path with a space in it (`…/iOS 26.0.simruntime/…`) included.
- **A device whose shell does not answer no longer holds `sim list`**: each release and form-factor read `sim list` makes of a device ends after 5 s and the adb call is ended; the device stays listed without that field and stderr names the device and the question. `doctor` no longer asks any device its release.

- **A read the runner took and never answered no longer says the runner
  answered with an error.** `sim settings hardware-keyboard` and `sim
  accessibility` said `answered with an error: … operation timed out`
  where the runner took the request and said nothing; `why` now says
  `took the /keyboard-state request and did not answer within 153 s (3
  tries of 51 s)`, with the route's wait and the tries made, then one
  possible reason (the app under test keeping the runner waiting, for
  example on a busy main thread) and what to look at next. A failure built
  from that error carries the same reason and next step as its `hint`. A
  recorded runner nothing answered on is said as `the runner recorded on
  port <port> could not be reached, so <what> was not read`, so the two
  read differently. Against a runner that never answers `sim settings
  hardware-keyboard` takes about 306 s (one read before the change, one
  after). For the library crates: a read (`GET`) that timed out on every
  try returns the new `RunnerTransportError::NoAnswerWithin { endpoint,
  tries, each }` with `did_not_answer()`, where it returned `FetchFailed`,
  and `smix_runner_client::NO_ANSWER_NEXT` is the reason and next step. A
  read whose tries did not all time out returns `FetchFailed` carrying the
  try that failed another way (refused, reset or closed), where it carried
  the last try's timeout, so its `cause` is that try's: `"host"` for a
  refused or reset connection, `"smix"` for one closed without an answer.

  The `cause` of a read never answered changes from `"smix"` to `"host"`:
  this side stopped waiting, as for an action sent once and not answered.
  The commands it changes for were listed from the code: the runner
  client's `GET` methods that send through its retry (`/tree`, `/probe`,
  `/system-popups`, `/accessibility`, `/keyboard-state`, `/display`,
  `/screenshot`, `/coordinate-space`, `/record/poll`), each call of them
  outside the client, and the command that runs each call whose failure
  keeps the error's cause:
  - `tree` (`/tree`, `/display`);
  - every command and flow step that reads the screen through a driver
    (`find`, `tap`, `fill`, the assertions, `system-popup-action`, `smix
    run`), the MCP server's tools, the Rust SDK and the Swift, Kotlin and
    TypeScript bindings (`/tree`, `/system-popups`, `/display`);
  - `press-key`, the flow step `pressKey`, the MCP tool `smix_press_key`,
    the Rust SDK's `App::press_key` and `App::press_key_saying`, and the
    Swift, Kotlin and TypeScript bindings' key presses built on them, all
    on iOS (`/keyboard-state`);
  - `tap --then-screenshot` and the MCP tool `smix_tap_then_screenshot`
    (`/screenshot`);
  - `sim notification list` and `sim notification tap` (`/tree`);
  - `sim accessibility` without a setting (`/accessibility`), which said
    `"smix"` for every failed read of what an app reads and now takes the
    cause from the runner's error.

  The reads of `/coordinate-space`, `/record/poll` and `/probe?app=` have no
  caller whose failure carries the error's cause, a `/probe` read that
  failed is said as the probe's absence or passed over for the
  accessibility tree, and `sim settings
  hardware-keyboard` and `orientation` answer `verified: false` with the
  sentence and no cause, as before.

- **A `/health` or `/screenshot` the runner answered with an error is
  `cause: "smix"`.** The Rust SDK's `App::connect_to_runner` and
  `App::connect_to_runner_android` (so `smix run` too) for a `/health` that
  is not 2xx, and `tap --then-screenshot` and the MCP tool
  `smix_tap_then_screenshot` for a runner without the `/screenshot` route,
  said `"host"` where every other read of such an answer says `"smix"`.
  Nothing answering the port stays `"host"`.

- **A stdout that cannot be written ends smix with exit 1 and a sentence.**
  A write to stdout that fails for a reason other than a reader that
  stopped reading (a full disk, `/dev/full`) panicked, exit 101 with a
  Rust message; `sim log --json` and `run --parallel --json`, which hand
  on lines from another process, panicked a second time on the first.
  smix now prints `error: stdout could not be written: <the system's
  words>` on stderr and exits 1. `--host` dropped the lines it could not
  write and went on, and `sim screenshot -` ended as a failure of the host
  saying `write stdout: …`; both now end the same way. `--host` first
  stops the command on the other machine and its ssh, and
  `run --parallel --json` first stops the runs it started and waits for
  them, so none of them goes on after smix has ended. A reader that
  stopped reading is unchanged: smix stops writing and the work decides
  the exit code.
- **`run --check` and `cleanup --orphans` say whose failure ended them.**
  `run --check --json` over a flow that is not there or does not parse
  prints the failure object with `cause: "flow"` and, as `message`, the
  stderr line of the first flow that failed, where it printed the object
  of a command that said nothing (`cause: "unknown"`); the exit code is
  unchanged. `cleanup --orphans --json` whose machine ledgers could not be
  found or listed says `cause: "host"`, and an `SMIX_IDLE_DEVICE_SECS`
  that is no number of seconds `cause: "flow"`, where both said
  `"unknown"`.
- **`sim launch`, `sim notification tap` and `fill` do not answer
  `verified: true` on one read of a state the device can take back.** `sim
  launch` on a simulator (the app's process) and on Android without a
  runner (the resumed app), and `sim notification tap` on Android (the
  resumed app), answer `verified: true` only when the state was read as
  asked at every look for 0.5 s on end, so each takes about 0.5 s longer
  when it is verified. An app read as running or resumed and then not is
  judged by the last two looks: not running or resumed at both fails the
  command, exit 1; a state still changing is `verified: false`, exit 0.
  Either way `why` names both readings (`… and
  it did not stay so for 0.5 s on end (once in the 3 s it was looked for):
  …`). `fill` and the MCP tool `smix_fill` answer `verified: true` at the
  second read in a row that reads the text typed, 0.1 s after the first:
  an input whose app writes its own value back shows the text typed for
  one read. For the library crates: `smix_sdk::looked::until_kept_or_settled`.
- **`sim orientation` answers `verified: true` only for an orientation
  that stayed.** A device can read the orientation asked for at one look
  and be another way after it: an emulator answered `verified: true` 2 s
  into a turn to landscape and every screenshot of the next 15 s was
  portrait (once in fifteen turns; what turned it back was not found). The read-back answered at the first read that agreed. On an
  emulator and on an iPhone or iPad that does not fold it now answers
  `verified: true` only when the orientation was read as asked at every
  look for 0.5 s on end, so a verified turn takes at least 0.5 s. An
  orientation read and lost fails the command, exit 1, when the last two
  looks read the same other orientation, and is `verified: false`, exit
  0, when they differ; `why` names
  what was read and what is read now: on iOS `the runner read the device
  as portrait and it did not stay so for 0.5 s on end (once in the 3 s it
  was looked for): it now reads the device as landscapeRight`, on Android
  `the turn was made and the display's rotation reads otherwise: the
  display read rotation 1 and did not stay there: it reads 0 (asked for
  1)` followed by what the app in front asks for. The longest the Android
  runner's `/set-orientation` route may take to answer, and the host waits
  for it, went from 10.3 s to 14.3 s: a look begun past the route's budget
  can be the first to read the rotation asked for, and one more look reads
  whether it stayed. For the library crates:
  `smix_sdk::looked::until_it_stays`, its span `STAYS`, how it ended
  (`Stayed`) and the sentence `and_did_not_stay` are new and public.

- **A read-back of a change the device finishes a moment later reads
  until it is so, for up to 3 s** (not `sim terminate --signal`, which looks
  for up to 15 s and then fails). `system-popup-action` listed the popups
  once after the press, read the popup it had pressed still in the list
  and answered `verified: false` about a popup that then left. It, `sim
  terminate`, `sim launch`, `sim notification tap` on Android, `runner
  down` on Android and `sim settings` now read again until they read what
  was asked for; after 3 s the answer is `verified: false` with what was
  last read, and `why` says `after looking until the 3 s bound`. The same holds of
  the MCP tool `smix_stop_app` (which said it read the list once), of
  what an app reads after `sim accessibility` changed
  a switch, and of the orientation the iOS runner reads after `sim
  orientation`. `sim accessibility` and `sim locale` set through the same
  path as `sim settings` and read the same way. The focus read after a key
  (`press-key`, `smix_press_key`) is still made once: a key press asks for
  no state of the focus that a longer look could wait for.
  `smix_stop_app` says `<bundle> is still among the simulator's running
  apps after looking until the 3 s bound`.
- **`sim settings`, `sim accessibility` and `sim locale` answer at the
  second read of a setting the device keeps at another value than the one
  set.** They read for the 3 s only while the setting still reads its
  value from before the change or two reads in a row differ. Two reads in
  a row of the same other value answer `verified: false`, and `why` says
  `<setting> was set to <value> and reads <read>, and read the same at two
  looks in a row`.
- **Rust: `smix_driver::looked` (also `smix_sdk::looked`)** is the one
  implementation of that rule: `until(look, asked)` makes the read `look`
  until `asked` holds of what was read or `BOUND` (3 s) has passed and
  returns the last read, ending at once on a read that fails;
  `for_the_bound(read)` is the sentence for a last read that was not what
  was asked. `until_settled(look, answered, on_its_way, same)` is the read
  of a state that can come to rest on something else: it also ends when
  two reads in a row are the `same` thing that is not `on_its_way`, and
  returns how it ended (`Ended::{Answered, Settled, Bound}`), for which
  `as_it_ended(ended, read)` is the sentence. `smix_mcp::read_again::after_a_stop` is the
  read the MCP server makes with it.

- **`smix sim boot` does not start a second emulator of an AVD whose
  emulator is already on the machine.** After a `sim boot` has returned,
  adb can stop listing an emulator's serial for some seconds while its
  process stays; one such gap was read as a kernel restart (a new boot
  id), and what started that restart was not read. A `sim boot` of its
  alias in those seconds started another emulator of the same AVD. It now writes `waiting up to
  30s for the emulator of <AVD> to answer adb as device: …` with the pid
  to stderr, and when the emulator returns goes on as for one already
  running; when it does not, it exits 1 naming the AVD and the pid, and
  starts nothing.
- **`smix sim shutdown` ends an emulator smix started whose process is
  left running while adb does not list it.** It exited 1 and the process
  kept its share of the device budget. It now waits up to 30 seconds for
  the emulator to return to adb (then shuts it down as usual), and after
  that ends the process by its pid, SIGTERM then SIGKILL, when this
  machine's ledger says smix started that process (same pid and start
  time) and no other live process holds the device. The result carries
  `after.endedBy: "process"`, `after.pid` and `after.snapshotSaved:
  false`; `verified` is read from the process table and adb. Without that
  record it exits 1 as before, names the pid and says why nothing was
  ended. Only an emulator booted by 27 has the record: `sim boot` writes
  the process into the device ledger, in a field 26 does not read.

- **A boot that waits for room says what it waits for.** `smix sim boot
  --wait-ms` and `smix sim budget --device … --wait-ms` looked every ten
  seconds and wrote nothing until the time ran out, so a script that gave
  it ten minutes saw a command that did not return and no reason. The
  first look that finds no room now writes `waiting up to <n> s for room
  to boot <device>, looking again every 10 s:` and what is running, whose
  it is and since when, on stderr; `still waiting …` follows when that
  changes and once a minute while it does not.

- iOS: a fill waits for focus that arrives a moment after the tap
  (`ELEMENT_NOT_FOUND: runner /fill returned status 404` on a slow
  simulator). The runner looks every 0.1 s for up to 2 s for any focus or
  keyboard; focus already there costs one look. When neither appears the
  fill fails as `… was tapped and did not take keyboard focus, so nothing
  was typed`, with how many looks over how long and the elements on
  screen, and `/fill`'s 404 carries the same reading in `saw`.
- iOS: `hideKeyboard` reads the keyboard once more before answering
  `keyboard_did_not_close`. Each strategy watched for about a second, and
  a dismissal that finished just after the last one's look was reported
  as a keyboard that stayed.
- Android: an emulator alias whose emulator is on the machine and not
  answering adb is no longer told `which is not running. Start it with
  smix sim boot`. The refusal says what is there: the state adb lists the
  emulator in when it is not `device`, the pid of an emulator process adb
  does not list, or an emulator adb lists that did not say which AVD it
  runs. Only an AVD with no emulator on the machine is told to start one.
  In Rust, `EmulatorAddress` gains the variant `NotAnswering`, and
  `smix_target::Sources` the methods `listed_emulators` and
  `emulator_processes`, which is a `Result`: an unread process table is no
  machine without emulators. `smix_adb::emulator_processes_read` says so too,
  and `AdbError` gains `ProcessesUnread`.
- Android: a device without a PIN, pattern or password is no longer said to
  be locked while it starts. Its user is `RUNNING_LOCKED` for a while on
  every boot, also after `sys.boot_completed` is 1, and `smix sim launch`,
  `smix runner up --app` and `launchApp` said `is locked — its PIN, pattern
  or password has not been entered since it booted`. They now ask `dumpsys
  lock_settings` whether a credential is set: without one the device `has
  not finished starting`, with one the sentence is the same as before, and
  when the device does not say, the failure says that its user is not
  unlocked yet and that whether a credential is set was not read. `smix sim
  boot` asked for a PIN on an Android 11 to 13 emulator that has none, whose
  dump writes `None` where later versions write `NONE`, on a device that did
  not name its credential, and for one that had just been entered while the
  user was still being unlocked or its lock screen still leaving; it does
  none of the three now. With `SMIX_UNLOCK_PIN` set, a device that did not
  name its credential and has none was said to be locked with no bouncer
  coming up; it now passes once it opens. In Rust,
  `smix_adb` gains `credential_is_set`, `Launcher::LockUnread`,
  `UnlockError::CredentialUnread` and `UnlockError::StillUnlocking`,
  `DeviceControlError` gains `LockUnread`, and
  `smix_capsule::AppUnsettled` gains `LockUnread`.
- Android: starting an app on a device whose system has not finished
  starting says so, with each query asked and what it answered. The
  package service not being registered yet, or answering nothing, was
  reported as `has no MAIN activity in LAUNCHER or LEANBACK_LAUNCHER`; a
  user in `RUNNING_UNLOCKING`, or in `RUNNING_LOCKED` before
  `sys.boot_completed` was 1, was reported as locked with a PIN that had
  not been entered. A package the package manager does not have is
  reported as not installed, where it was also reported as having no
  launcher. A package the package manager described in a dump with no
  `Activity Resolver Table:` section was reported as having no MAIN
  activity; such a dump does not say whether it has one, and a dump cut
  short looks the same, so it is now said as described without the table
  and whether it has a launcher as not read. Such a dump, formerly said
  as "no MAIN activity" with cause `app`, is now this failure with cause
  `unknown`. The failure code is `APP_NOT_RUNNING` as before. In
  Rust, `smix_adb::Launcher` gains `NotInstalled`, `NotStarted` and
  `TableAbsent`, `DeviceControlError` gains `DeviceStarting` and
  `LauncherTableAbsent`, and `smix_capsule::app_unsettled::AppUnsettled` gains
  `LauncherTableAbsent`.
- iOS: a text or label selector finds a UIKit element whose label has a
  line break in it. The runner's lookup missed it, so `assertVisible`,
  `tapOn` and `wait-for` failed for an element on screen and
  `assertNotVisible` passed for it.
- A `text:` or `label:` selector that misses because it holds a backslash
  and an `n` where an element on screen has a line break says so, and how
  to write the break: `\n` between double quotes or a `|-` block in a flow,
  `$'…\n…'` on the command line. The near-miss line it replaces printed the
  element's label with `\n` in it, identical to what had been asked for.
  It is said where writing the break would make the selector match: a
  `text:` is held to the comparison text is matched with (case, typeset
  quotes, the element's text and id as well as its label), a `label:` to
  the label as written, and a regular expression, where `\n` is a break
  already, is not told so.
- `language=zh-hans` (and a flow's `setEnvironment`) reads a script typed in
  any case as the script it names, `zh-Hans`; it was passed on as typed.
- The selectors guide named NSRegularExpression and `java.util.regex` as the
  regex syntax. A pattern is matched on the host with the Rust `regex` crate
  on both platforms; the guide says so, and that a regex is a search.
- The YAML reference showed `text: "Item.*"` and `text: "Sub.*"` as regex
  patterns. A bare string is a literal unless it contains `|`; both examples
  are written `text: { regex: … }`.

- **A `runner up` on a physical iPhone or iPad that ends without a runner
  stops the port forwarder it started.** The forwarder is a process of its
  own (`smix runner forward`) so that it outlives a `runner up` that
  worked; after a failed build, a runner that never answered or a version
  mismatch it stayed on the port with nothing behind it. It is now stopped
  and its ledger row dropped before the command returns, and the error
  says so.
- **`runner down` finds a port forward recorded with no runner.**
  `runner down --runner-port <port>` and `runner down --device <device>`
  stop it by the pid the ledger recorded and drop its row, after asking
  who holds the device (a forward on a device another live process is
  driving is refused by name; `--take-over` stops it). By port it used to
  report the port closed and leave the forwarder; by device it said no
  runner was recorded. With `--json` the result of an iOS `runner down`
  has `before.forward` and `after.forward`, the forwarder's pid or `null`,
  and is not verified while a forward is still recorded.
- **`runner up` on a phone refuses to start a second port forwarder for a
  device whose ledger records one that is still running**, naming its pid
  and port. A second one could not bind the port the first holds, the
  bring-up went on through the first, and the ledger's one row was
  rewritten to name a process that had already exited.
- **`runner cycle`, the `--supervise` sidecar and `runner up --force`
  rebuild a physical iPhone's runner as it was built.** A hard cycle
  started `xcodebuild` for a simulator destination with the phone's id and
  no signing team. `runner up` now records the team and the bundle id
  prefix it built with in a file of the device's own in the machine
  directory, `runner-builds/<UDID>.json`, and every rebuild reads them
  there: `platform=iOS`, the same team, the same prefix. The device's
  ledger gains no row for it, so an smix 26.x installed on the same
  machine reads that ledger as before. `runner down` removes the file
  with the runner, as does a `runner up` that ends without one. The file
  names the runner process it was written for, so a runner an smix 26.x
  brought up after it took that one down is not rebuilt, or compared, as
  the one the file describes. A phone's runner with no such record,
  whether its forwarder's row is still in the ledger or only the registry
  says the device is a phone, is not rebuilt on a guess: the cycle stops
  before it stops anything and names `runner down` then `runner up --team
  <TEAM> [--runner-bundle-prefix <PREFIX>]`; a record that is there and
  cannot be read stops it the same way and is named by its path, and is
  not written over. A `runner down` that could not remove the record
  says so and exits 1. A soft
  cycle, which builds nothing, is unchanged.
- **iOS `runner down` prints `port <N> closed` only when the port refuses
  the connection.** A port that took the connection and did not answer
  `/health` was reported closed. The command now prints `port <N> was not
  refused after teardown` with what the read came to; it still exits 0,
  and its result is `verified: false` as before. A `runner down` that
  attempted the stop and did not finish (the port still answers
  `/health`, a forwarder that did not stop) exits 1 as before, and with
  `--json` now prints the result too, `ok: false`, with what was read
  after the stop.
- **`runner down --device <device> --runner-port <port>` on a device with
  a port forward recorded and no runner says so** when the port is not
  the forward's, instead of naming a runner the ledger does not record;
  `runner cycle --device` on such a device says there is no runner to
  cycle and how to stop the forward.
- **`runner up` on a phone refuses a port that already takes connections**
  when the ledger records no running forwarder for the device. The
  forwarder could not bind it, and the wait for the port was satisfied by
  whoever held it.
- **`capsule up` on a physical iPhone names a command that exists**: the
  refusal offered `runner up --physical`, a flag `runner up` never had.
- **An Android `runner up` whose instrumentation ends early or never
  answers takes back what it started**: the `am instrument` it launched,
  the runner's process on the device, the `adb forward` of the host port
  and the ledger row. It used to leave the forward and the row, and after
  a timeout the `am instrument` as well.

- Android `sim delete` refuses deletion when a listed emulator has an unknown
  AVD name. It keeps the ownership record if avdmanager leaves the AVD index
  or device directory behind.

- Android `smix sim push` and Maestro `sendPush` verify that the target package
  registers a receiver for the requested action and that Android completes the
  broadcast. Receiver lookup errors now reach the caller.

- Android runs check all three animation scales before changing them. A partial
  change triggers rollback. Overlapping runs serialize the device reads and
  writes, and a failed restore keeps the saved settings available for retry.
- The Android SDK records into a fresh device file for each capture. An
  encoder or transfer failure preserves the previous host recording and
  reports the error to the caller.
- On Android, `smix sim terminate --reclaim` propagates process-query
  errors. A silent `pidof` miss still reports that the app is not running.
- On iOS and Android, `sendPush` expands flow variables in string values of inline notifications and APNs payload files, including nested data.
- `smix sim list` no longer creates the machine's device registry when
  there is none (`smix_store::Store::open_existing` opens a store only if
  it is there).
- A device smix shuts down no longer keeps a watch (started under
  `SMIX_DEVICE_HOLD`) running for up to 30 seconds afterwards: the watch
  runs in a process group of its own, recorded under the machine
  directory, and `sim shutdown`, `smix down` and `capsule down` end it.
- **Swift, Kotlin and TypeScript `tap` and `fill` fail when the runner did
  not tap the element, or when the element has no identifier.** Read in
  host tests; not read on a device.

## [26.16.0] — 2026-11-29

26.15.0 was a version number on develop only (3d1254233); its changes are listed here.

### Added

- **Selectors take a state: `enabled`, `selected` and `checked`.** Each is
  `true` or `false` and keeps only the matches in that state, on iOS and
  Android alike: `assertVisible: { id: tab-info, selected: true }` asks
  which tab is the selected one, `checked: false` that a switch is off. A
  value that is not a boolean is refused when the flow is read. On iOS a
  switch, checkbox or radio counts as checked when its value is 1. On
  Android the runner now reports `checked` for nodes that can be checked,
  and smix-probe reports `selected` and `checked` from the View and from
  Compose semantics, where it used to say `selected: false` for every
  node. Compose is read the way Compose announces it to TalkBack: a
  `selectable` tab is selected, any other `selectable` is checked. The Kotlin, Swift and TypeScript SDKs carry the three fields and
  `.enabled()`, `.selected()`, `.checked()` on a selector.

- **`smix sim clear-data <device> <app>`** empties an app's data and leaves
  it installed: on a simulator its container's files and its preferences,
  with the app stopped first if it is running; on an emulator or an
  Android phone `pm clear`, which takes the permission grants too. A
  physical Android device needs `allow-destructive` first; a physical
  iPhone is refused, since devicectl cannot empty a container in place.

- **`stays` and `shown`: a condition held over time, and how much of an
  element is on screen.** `shown: { <selector>, atLeast | below: <fraction> }`
  is the share of the element's frame on screen (Android: what the reader
  says shows; iOS: the frame cut to the screen), in `extendedWaitUntil`
  and in the new `stays`, which holds `visible`, `notVisible` or `shown`
  at every reading `for: <duration>` or `during: [<steps>]` and fails at
  the first reading that breaks it, saying what it read and when. Together
  they test a timer from both sides: a floating button that docks itself
  at the edge when idle stays visible throughout, and `stays` then
  `extendedWaitUntil` say "not before 3.5 s, docked by 5 s". There is still
  no step that just waits.

- **`smix sim settings` sets an emulator's conditions.** network-speed and
  network-delay (the emulator's own names, edge, umts, lte …, or
  kbit/s and ms), airplane-mode, battery-level, charging, battery-saver,
  dont-keep-activities, background-process-limit and auto-rotate, each
  read back after the change like every other setting. The network and
  the battery are the emulator's virtual hardware, so an app sees a slow
  link or a draining battery as on a phone. `battery-saver=on` while the
  device charges is refused with `add charging=off`: Android keeps
  battery saver off on the charger. A simulator has none of these, and
  says why for each.

- **A device booted without an owner says so.** `smix status` and the
  device budget's refusal show `booted without --owner or SMIX_OWNER`
  instead of a bare `—` for a device smix booted, so whoever waits for
  room learns what the booting command left out.

- **`smix sim accessibility <device>`** reads, or changes and reads back, the
  accessibility settings apps on a simulator or emulator see: screen
  reader, switch control, reduce motion, reduce transparency, bold text,
  increase contrast, text size. On a simulator apps read VoiceOver and
  Switch Control as running (the simulator runs neither); on an emulator
  they are TalkBack and Switch Access themselves. With a smix runner on the
  device, the command also says what an app reads (`GET /accessibility` on
  both runners) and fails where that differs. Physical devices are refused.
- **The MCP server takes a simulator's alias or device name.** `smix_use`
  and `SMIX_UDID` accept what `--device` accepts on the CLI, and without a
  `port` find the runner the same way: `SMIX_RUNNER_PORT`, the runner smix
  already brought up on it, its registered `runnerPort`, then 22087. An
  Android emulator or a physical device is refused by what it is.
- **`smix_sdk::runner_port_for(device)`** gives a Rust test the runner's port
  by the same rules; tests generated by the recorder use it.
- **`SMIX_TIMING=1` says where a command's time went.** Any smix command
  prints, on stderr, one line per timed span — device resolution, ledger
  and registry reads, each host tool it ran, each request to the runner,
  and the phases of each step — then the total and the part no span
  covered. Unset, nothing is recorded.

- **`--host <machine>` runs a command on another machine over ssh.** A
  simulator or emulator on a runner is driven from where the agent types:
  files the command reads are sent there first, files it writes come back
  to the paths given, its output names those paths, and the scope check,
  registry and device ledger are that machine's. Where the machine has
  `bench-lock`, a command that drives a device runs under
  `bench-lock heavy`; one that drives none or only waits (`lease acquire
  --wait`, the room a `sim boot --wait` waits for) holds no lock while it
  waits, and a device booted with `--host` is declared with `bench-lock hold`
  from the moment it is up until it is shut down. Stopping the command here stops it there. The MCP server
  runs on another machine as `ssh <machine> smix-mcp`.

- **`smix sim settings <device> [name=value …]`** reads every user setting a
  test may vary, or changes some and reads them all back, failing on a
  mismatch: accessibility, each Android animator scale, display size,
  appearance, language, region, hour cycle, first weekday and units (iOS),
  time zone (Android) and forced right-to-left (Android). A setting a
  platform cannot take is refused with the reason. `--app` adds what an
  app sees (its own language overrides the device's), `--relaunch`
  restarts it, `--json` records the state, `--list` names every setting.
- **A device starts in the settings this machine chose, not the Mac's.**
  `smix sim settings --default language=en region=US` (or
  `SMIX_DEFAULT_LOCALE`) is applied by every `smix sim boot` here; with
  none, a boot says the language and region the device came up with.

- **A machine can put every boot under its own lock.** `SMIX_BOOT_LOCK`
  and `SMIX_DEVICE_HOLD` name command prefixes (e.g. `bench-lock heavy
  --until`, `bench-lock hold --until`): `smix sim boot`, however it is run,
  waits for room with no lock, boots under the first, and keeps the device
  declared under the second until it is shut down.

### Changed

- **`sim accessibility` and `sim locale` are `sim settings` under other
  names.** Each now reads and writes through the settings table, so the
  three agree on every device. `sim locale` reaches an Android emulator
  too, sets the region when the tag carries one (`ja-JP`), and refuses
  `--reboot` there, where apps see a new locale at once.

- **Commands no longer run `ps` or `footprint` to learn about a process.**
  Start time, state, command line, parent and memory are read from the
  kernel in-process (libproc on macOS, `/proc` on Linux). `smix status`
  went from 1.6 s to 0.2 s on a Mac running one simulator; the memory it
  reports is the same physical footprint as before.
- **A ledger's process start time no longer depends on the locale.** It
  was `ps -o lstart=` in whatever locale the command ran under, so a
  command under `ja_JP` and one under `en_US` disagreed about whether the
  same holder was alive. It is now always the C-locale spelling, which
  is what ledgers written under English locales already hold.
- **A scope check no longer queues behind the scope's holders.** A device
  command on a device no scope covers reads the scope files without
  taking their lock, and the names a scope's devices go by are looked up
  once per command (the registry once, adb's running emulators once)
  instead of once per device per scope.
- **One command, one look at simctl's device list.** The ledger check that
  runs before device commands and the command's own listing share it.
- **Finding out whether adb starts no longer waits 50 ms.**
- **An Android tap returns about half a second sooner.** The runner waited
  for half a second without accessibility events after every tap, which a
  tap that changes anything always produces. With the app's main thread
  busy every frame, a tree read right after the tap saw its effect ten
  times in ten without the wait as with it; a flow's next step already
  waits for what it reads. Needs the runner from this release
  (`smix runner install --force`).
- **A tap on an element reads the tree once.** The second reading that
  makes sure the target has stopped moving now happens in the runner, the
  moment before the touch, against the frame the host aimed at: a target
  that is not where it was seen is not touched, and the host aims again,
  as long as before (3 s). A tap went from about 885 ms to 650 ms on an iOS
  simulator and from 840 ms to 225 ms on an Android emulator, with the
  idle wait above. An older runner, which does not say it checks the
  frame (`X-Smix-Aim`), is still read twice. The iOS runner also makes the
  coordinate-space check before each touch from the snapshot it already
  took, so a tap no longer asks `/coordinate-space` first (76-98 ms); a
  touch whose point would be read in another space is refused with the
  same COORDINATE_SPACE_MISMATCH as before.
- **Android touches and keys go in without waiting on the app.** The
  runner puts its own events in instead of `UiDevice`'s, which waited for
  the app before or between them:
  - a tap holds the finger down one frame, not 100 ms. A View button, a
    plain View with a click listener, a check box, a Compose button,
    `clickable`, `detectTapGestures`, `combinedClickable` and a button in a
    web page each took presses of 0 to 100 ms as one click and none as a
    long press. The tap request went from about 139 ms to 43 ms
  - a swipe takes 300 ms, as on iOS, one move a frame, each stamped at its
    planned time. It took about 1.7 s on an idle screen, and longer on a
    busy one, with the finger at a fifth of the speed it has on iOS, so a
    list scrolled less per swipe on Android than on iOS. A swipe request
    went from about 1680 ms to 340 ms
  - a key, a key with modifiers and `hideKeyboard` no longer wait for the
    screen to go quiet before the key goes in, which on a screen that
    animates every frame took ten seconds. A key went from about 520 ms to
    32 ms
  - after a double tap, a long press, a swipe, a drag, a pinch, a mouse
    gesture, a key, a tap by id or a system dialog's button, the runner no
    longer waits half a second for the screen to go quiet; the flow's next
    step waits for what it reads. A double tap went from about 560 ms to
    250 ms
  Needs the runner from this release (`smix runner install --force`).
- **A look at the screen is one round trip.** It asked `/probe` whether the
  app in front carries the semantics probe, then read the tree; an app
  without the probe paid that question on every look of a flow (3-6 ms on
  an idle emulator, 36-70 ms on a busy one). The Android runner now answers
  it inside `/tree` (`hollow=@probe`, header `X-Smix-Probe`) while the
  probe's tree is asked for beside it. An iOS runner and an older Android
  runner, which do not answer it, are read in one round trip too, unless
  the app carries the probe on a runner that predates this.
- **adb's own questions no longer start the adb client.** Which devices
  adb has and which local ports it forwards are asked of the adb server's
  socket, and which AVD an emulator runs of the emulator's console, as the
  adb client itself does; each start of the client was ~10 ms. On a
  machine with a scope declared, the scope check before a device command
  went from 31 ms to 9 ms, and an Android tap no longer spends 11 ms on
  `adb forward --list`. With no adb server running, the client is started
  as before, which starts the server.
- **Fewer host tools per command.** An iOS runner names its simulator in
  `/health` (`X-Smix-Device`), so a command asks the port which device it
  reaches in one loopback request instead of listing the machine's
  listening sockets (`lsof`, then `ps` per listener: 40-60 ms); an older
  runner is still checked the old way. That an adb binary starts is
  remembered against the file, so `adb version` is not run by every
  command. An Android run reads, sets and puts back the animation scales
  in one shell each: four round trips where it took twelve.
- **`SMIX_TIMING=1` sees inside the runner.** Both runners send what each
  stage of a request took (`X-Smix-Stages`), shown as
  `runner <route> <stage>` — for a tap, the aim, the touch and, on iOS, the
  frame and snapshot reads.
- **One command reads the device registry once.** Which device a name is,
  what kind, which port and which names a scope check matches are decided
  against one look at the host (crate `smix-target`), shared by the CLI,
  the MCP server and flow runs. A `smix tap --device` opened the registry
  five to nine times before.

### Fixed

- **`sim settings` on a shut-down simulator no longer reads as every
  default.** A simulator that is off answers no `defaults` read, and each
  silence was taken for "never set". It now reads its language and region
  from the preferences file, writes them there when asked, and refuses any
  other setting until it boots, naming it.

- **A control at the end of a row that runs past the screen's edge takes a
  tap.** A tab in a horizontal scroll view, of which only the left part
  showed, was refused as "offscreen": smix judged whether it was on the
  screen by the middle of its whole frame, which was past the edge, though
  the middle of the part that shows was on it. It is now judged and
  touched by the part its scrolling container shows, as the rest of the
  aim already was.

- **`setOrientation` in a flow turns an emulator's sensor-following
  activities.** An activity declared `sensorLandscape` or `fullSensor`
  follows the gravity sensor and ignores the rotation the runner sets, so
  the step failed with `rotation_did_not_take` on it, while `smix sim
  orientation` (which also lays the sensor) turned it. The flow step now
  lays the emulator's gravity sensor for the side asked for before the
  runner turns the display, as the command does. A handset is turned by
  the runner alone. `DeviceControl::lay_for_orientation` is the new
  device-level call that does it (and `Leased::lay_for_orientation`).

- **An iOS control taller than the scroll view it is in takes a tap.** A
  filter chip 44 points high in a horizontal scroll view 36 high was cut
  to the scroll view when smix read the screen, and that cut frame went
  with the touch; the runner, checking just before the touch, read the
  chip's whole frame, took the difference for movement, and refused every
  tap with "kept moving". On iOS the touch now carries the frame the
  runner reads; it still lands on the part of the control that shows.
  Android, whose runner reads the part that shows, is unchanged.

- **`smix sim locale` sets the locale of a simulator that is shut down.**
  It wrote through `simctl spawn defaults`, which a shut-down simulator
  refuses, so the command failed and the simulator kept the host's
  language. A shut-down simulator now has `AppleLanguages` and
  `AppleLocale` written into its global preferences file, and starts with
  them; the command says which of the two happened.

- **A simulator whose first boot outlasts `smix sim boot`'s wait can be
  shut down with smix.** A new simulator migrates its data on first boot
  and ran past the two minutes the boot waits; the command failed before
  writing who booted the device, and `smix sim shutdown` then refused it
  as someone else's. The boot is now recorded whenever the simulator is
  coming up, and the error says to run `smix sim boot` again to wait or
  `smix sim shutdown` to stop it. The same holds for `runner up` and
  `capsule up`, which boot a simulator the same way.

- **An app put back on a simulator no longer starts with the last one's
  preferences.** The simulator's cfprefsd kept an app's defaults domain
  after `simctl uninstall`, and the next install of the same bundle wrote
  it into its new container the first time it set a preference. `smix sim
  uninstall`, `launchApp: { clearState: true }` and `clearAppData` now
  delete the domain through cfprefsd as well.

- **A simulator UDID is no longer refused as an unregistered phone when
  simctl is slow.** The device list now has 60 s instead of the 10 s a
  process table gets: CoreSimulator answers slowly while a simulator
  boots, and on a CI runner the list ran past 10 s, so every command
  found no simulators and refused a fresh simulator as a phone nobody
  had registered. When simctl gives no answer at all, the refusal now
  says that simctl did not answer, rather than asking for a
  registration.

- **`longPressOn`, `doubleTapOn`, `inputText: { id, text }` and `drag` no
  longer wait 5 s before looking for an element.** Each takes a point, an
  `ocrText` or an anchor as well, and asked for one of those first, for
  the whole implicit wait, even when the selector named an element; a long
  press by id began to look 5 s after the step started. An element is now
  resolved in the tree at once.

- **An Android tap by id reaches a control that sticks out past the
  screen's edge.** The host handed the runner the element's whole frame and
  the runner compared it with the part on screen, so a button docked
  half off the edge read as moved before every touch and the tap gave up
  after 5 s with "kept moving". Both sides now compare the part that
  shows. Measured on an emulator with a View button pushed past the right
  edge with `translationX` (178 px wide, 100 on screen): 26.16.0 failed,
  this taps it, and again with all but its last few pixels on screen.
- **`smix sim boot` under `SMIX_BOOT_LOCK` no longer fails after a good
  boot.** The process that handed the boot to the lock read the machine's
  devices before it and not again, so it reported the device it had just
  booted as not running and exited 1.

- **A secret passed with `--env` no longer shows up in `smix status`.**
  The device ledgers recorded the holding command line as it was, so a
  `--env QA_PASSWORD=…` was printed to anyone who ran `smix status`,
  `smix lease`, `smix down` or `smix cleanup`. The values of `--env` and
  `--unlock-pin` are now left out wherever a command line is written (the
  holder and every process row of a device ledger, and scope leases) or
  shown. A ledger an older smix wrote with one is rewritten without it the
  first time it is read. A bare `--env NAME` (and `--child-env NAME`) takes
  the value from the environment, so it need not be on the command line at
  all; `--host` sends such a variable along, and the one `smix fill
  --text-env VAR` names.

- **`smix sim permission` reads the device back and means the same on both
  platforms.** With no action it says what the permission is; after one it
  fails when the device does not read as asked. On Android a revoke only
  took the grant away, which an app reads as never asked; it is now also
  marked as the user's decline (`USER_FIXED`), as iOS keeps one, and a
  reset clears that mark so the next request prompts. Measured on an
  emulator and a simulator: camera, microphone, photos and notifications
  read granted / denied / not asked after grant / revoke / reset.

- **An emulator turns to both landscapes for an activity that follows its
  sensor.** `sim orientation` and `setOrientation` set the user's rotation,
  which `sensorLandscape` ignores, so landscapeRight was refused
  (`rotation_did_not_take`). The emulator's gravity sensor is now laid for
  the side asked for first; measured on the fixture's sensorLandscape
  screen, both landscapes are reached and read back.
- **A boot over `--host` waits for room with no lock, then boots under
  `bench-lock heavy`.** It booted with no lock at all, so a benchmark
  measuring on that machine had a simulator start in the middle of it.
  `smix sim budget --for <device> --wait <s>` is the wait on its own.

- **`smix sim boot --wait` sees a device go away while it waits.** Each
  look after the first read the simulators as the command first saw them,
  so a simulator shut down during the wait was counted until the wait ran
  out. Measured: a boot waiting on a 9 GiB simulator started 8 s after it
  was shut down, where 26.16's own build waited out its limit and refused.

- **`smix sim resolve` is not refused by a scope somebody else holds.**
  Naming a device drives nothing, and an agent asking which serial an alias
  runs as was told to wait for the scope.

- **`smix lease owner` no longer answers 0 for another session's device.**
  An emulator or simulator smix booted for a session that holds a scope
  over it answered "booted by smix", exit 0, which scripts read as "mine to
  drive": a gate picking a device took another session's emulator, and only
  the scope check stopped it. It now exits 4 and says which scope and
  holder, unless `SMIX_LEASE_HOLDER` is that holder.

- **TalkBack and Switch Access run while an Android runner is up.** The
  runner's UiAutomation connection suppressed every other accessibility
  service, so an app under test never read its screen reader as on. It
  now asks not to (`FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES`).

- **A flow takes a phone registered on this machine for a phone.** The flow
  runner read devices only from the checkout's registry, which stopped
  being written in 4.0, so a phone registered since then was driven as a
  simulator — and without the guard that keeps a flow from changing its
  owner's clipboard, location, photos and animations unless the phone was
  opted in.
- **A process of another user, root's included, is read like any other.**
  Ledger checks read process facts from the kernel's process record, the
  one `ps` reads.

## [26.14.0] — 2026-11-26

### Added

- **`smix sim create --android --image <package> --device <profile> --name <avd>`**
  makes a new Android AVD from a system image installed in the SDK whose
  emulator smix starts, and refuses a name that already exists. It only
  creates: `smix sim register … --avd <avd>` and `smix sim boot` take it
  from there. avdmanager is kept in that SDK even when
  `cmdline-tools/latest` links to a Homebrew install, which on its own
  checks images in Homebrew's SDK instead.
- **A holder driving a device no scope covers is told so.** A device
  command run with `SMIX_LEASE_HOLDER` set, on a device that is in no
  scope, prints a note: the command neither renews that holder's scope
  nor keeps the scope's next holder off the device, so the device should
  be added with `smix lease scope`. `smix_lease::scope::check` returns
  the same three answers (refused, covered, uncovered) to library users.
- **`smix sim log <emulator>`** prints the emulator's logcat, narrowed with
  `--app <package>` (by the app's uid), `--since 10m` or `--since 14:05`,
  `--grep <regex>` and `--level W`; `--follow --timeout <seconds>` keeps
  printing until the time runs out. Emulators only, and under the same scope
  rules as every other device command.
- **`smix sim split <emulator> --primary <pkg> [--secondary <pkg>] [--ratio r]`**
  puts two apps side by side, the primary on the left (on top when the
  screen is upright), and prints each app's window size in dp; `--exit
  [--keep <pkg>]` ends the split. `--ratio` drags the divider to the
  primary's share and fails, saying where it stopped, when the device
  settled it more than 0.05 away (a stock tablet stops at 1/3, 1/2 and
  2/3). The drag waits until the divider takes touches, which it does a
  moment after it is drawn. Emulators only.
- **`touchBounds` in `smix tree --json` (Android).** Where a parent View's
  `TouchDelegate` gives a control a larger touch area than it draws, the
  tree reports that area on the control as `touchBounds`, beside `bounds`,
  in the same unit and cut to the parent. Read from the accessibility
  tree, and added to the probe's tree by the runner, so an app's existing
  smix-probe needs no update. `A11yNode::touch_bounds` carries it.
- **`local-network` permission** (`android.permission.ACCESS_LOCAL_NETWORK`,
  Android 17): `smix sim permission <device> <app> local-network grant|revoke`
  and `launchApp.permissions` / `setPermissions` in flows. On a simulator the
  command refuses it by name; a flow skips it there, as it does `storage`.

### Fixed

- **On iOS a full-window overlay no longer marks the whole app as not
  hittable.** An app that keeps a screen-sized view over its content for a
  badge or a floating button had every element in `smix tree --json` at
  `hittable: false`, because the overlay's frame was taken as the area it
  covers. A screen-sized layer that holds other elements now covers only
  where those elements are; a smaller layer (a sheet) and a screen-sized one
  with nothing inside (a dimming view) still cover their whole frame. On
  iOS `hittable` is stated only when something may cover the element:
  `false` means a layer or a modal is drawn over its centre, and an absent
  field means nothing is.
- **An Android permission change is read back.** `pm grant` / `pm revoke`
  can exit 0 without changing anything; on Android 17 revoking
  `ACCESS_LOCAL_NETWORK` from an app the system granted it to (flag
  `REVOKE_WHEN_REQUESTED`) is one such case. smix used to report it done.
  It now reads the app's runtime state afterwards and fails with the
  device's own line, through the new `DeviceControlError::NotApplied`.
- **`smix runner up` on iOS says why xcodebuild exited early.** The
  runner test's own error lines come first, and when the app under test
  is not installed on the simulator it says so in one sentence. It used to
  print only the end of the log, which after XCTest's automatic restart
  is twenty lines of "Executed 0 tests" and never the reason.

## [26.13.0] — 2026-11-25

### Changed

- **`smix lease acquire --wait --until "+60m …"`** turns the span into a
  clock time when the scope is granted, not when the holder joined the
  queue; an hour spent waiting used to leave a holder whose end time had
  already passed.

### Added

- **`smix lease renew … --until <when>`** replaces the holder's end time.

### Fixed

- **A `ps` or `pgrep` that never answers no longer hangs smix.** Every
  call that asks the host about its processes is given up after 10 s with
  a warning, where it used to wait for good: on a Linux host whose `/proc`
  reads block on a stuck task, `ps` never returns, and neither did a
  command or test that needed to know who owns a runner's port.

## [26.12.0] — 2026-11-24

### Added

- **`smix sim push <device> --bundle <id> --payload <file|->`** delivers a
  whole payload: APNs on a simulator, an FCM message on an emulator, handed
  to the app's own `FirebaseMessagingService`. It exits 4 when the app is
  not installed, 5 when it may not show notifications, and 6 when the
  payload is not one the platform takes, saying why.
- **`smix sim notification list | tap`** lists an app's notifications and
  opens one — from a banner, a folded group, the notification centre or
  shade, or the lock screen, with the app in the background or not running.
- **`smix sim permission <device> <bundle> notifications allow`** works on a
  simulator, without a prompt, where it used to be refused; and `allow` /
  `deny` are taken beside `grant` / `revoke`.
- **`smix sim terminate … --reclaim`** ends a background Android app the way
  the system does, so its notifications stay and pushes still reach it.
- **`smix sim lock <device>`** locks a simulator or turns an emulator's
  screen off.

## [26.11.0] — 2026-11-24

### Added

- **`smix lease status --scope <name> --json`** prints the scope: its
  devices, holder (null when free), queue and automatic releases. A bare
  `--scope` prints an array of them.
- **`smix lease scope <name> … --require-holder`** refuses device commands
  on the scope while nobody holds it, as well as while somebody else does.
- **`smix lease scope <name> --remove`** deletes a scope, and exits 3 while
  somebody holds or waits for it.

### Changed

- `acquire`, `renew`, `release` and `status` on a scope nobody declared are
  an error naming the scopes there are. `status` used to call a misspelt
  scope free, and `acquire` used to take one that covered no device.

## [26.10.0] — 2026-11-23

### Added

- **`smix sim keyboard <device> [keys…]` presses keys on a simulator's
  hardware keyboard**, and `--full-access on|off [--reboot]` switches Full
  Keyboard Access. Tab, Shift-Tab, the arrows, Space, Return, Escape and
  letters, with modifiers as in `shift+tab`, reach controls the way a
  person's keyboard does. It is refused while a runner is up on the
  simulator, because a UI-test session keeps Full Keyboard Access from
  taking any key after the first.

## [26.9.0] — 2026-11-23

### Added

- **`smix lease acquire / renew / scope`, and `status` / `release` with
  `--scope`: devices shared by several agents, given out in turn.** A scope
  names a group of devices (`smix lease scope qa --device sim-qa --device
  qa-android-01`). `acquire --wait` queues in the order holders asked and
  returns on this holder's turn; without `--wait` a held scope exits 75 and
  names the holder, and `--max-wait` gives up the same way. A holder asking
  again keeps its place. Every device command run with
  `SMIX_LEASE_HOLDER=<holder>` renews the hold, as does `lease renew`, and
  a hold left quiet for `--idle` minutes (default 20) is released to the
  next in line and recorded; `--pid` also ends it when a named process
  exits. While a scope is held, a device command on one of its devices from
  anyone else is refused with exit 3 before it touches the device: `sim`
  commands, anything given `--device`, `smix run`, `runner up`/`down`,
  commands given only `--port` (matched through the runner smix started on
  it), and the MCP server's `smix_use`.

## [26.8.0] — 2026-11-23

### Fixed

- **An Android long press holds the finger down for the duration given,
  and nothing else.** The runner used to hold a press by sending a move
  every 5 ms and waiting for the app to process each one. A 1500 ms
  press took about 10 s and lasted that long in the app, and on an app
  slow to process the moves it failed with `/long-press-at-norm-coord
  answered ok:false`. It is now one touch down, a wait, and one touch up
  at the same point: a 1500 ms press is held 1500 ms by the app's own
  touch times, a view with a long-press handler gets the long press, and
  one with only a click handler is clicked on release. A tap held with
  `holdMs` on `/tap-at-norm-coord` is pressed the same way. Bring the Android runner up with
  `--force` once to install it.

## [26.7.0] — 2026-11-21

### Added

- **`smix tree --json` says what its `bounds` are measured in.** A new
  top-level `unitsPerPoint` is how many of the tree's units make one
  point (iOS) or dp (Android): `1` on iOS, whose tree is in points, and
  the device's density on Android, whose readers report pixels (`2.75` on
  a 440dpi emulator). A spacing or size check reads it from the same
  output instead of asking the device for its density separately.

## [26.6.1] — 2026-11-20

### Changed

- **The warning that an app's smix-probe is behind fires only when the
  probe has changed since that app's version.** It used to fire whenever
  the probe's version number differed from smix's, although most releases
  leave the probe untouched: the probe source today is the one 22.1.0
  shipped, so an app on `smix-probe:22.1.0` or later is current and is no
  longer told to upgrade. An older probe is told which release to depend
  on at least.

## [26.6.0] — 2026-11-18

### Added

- **`smix sim navigation <device> [three-button|gesture]` on an Android
  emulator.** Switches the system navigation between three buttons and
  gestures, and returns once both the `navigation_mode` setting and the
  navigation bar the window manager lays out have changed (a 48 dp bar
  with three buttons on a phone, a 24 dp gesture handle). Without a mode
  it prints the one in use, including `two-button` on an image still set
  to it. A physical phone is refused: its navigation is its owner's.

## [26.5.0] — 2026-11-16

### Added

- **`smix sim list --json` says whether each device is a phone or a
  tablet.** Every row a device can answer for carries `formFactor`:
  `phone`, `tablet`, `watch`, `tv` or `vision`. A simulator is read from
  its device type. A running emulator or registered phone is a tablet,
  tv or watch when `ro.build.characteristics` says so; otherwise it is a
  tablet when its smallest width is 600 dp or more (the size apps are
  given, so `wm size` overrides count) and a phone below that. An
  attached phone nobody registered, and an Android device that answers
  neither question, have no `formFactor` (an emulator that is off is not
  listed at all).

## [26.4.1] — 2026-11-15

### Fixed

- **An Android rotation the foreground app pins now says so.** When the
  app in front asks for a fixed orientation (a phone app locked to
  portrait, the launcher), Android keeps the display where it is, and
  `setOrientation` / `smix sim orientation` failed with only "the action
  did not happen". The refusal now names the app and the orientation it
  asks for. The new message comes with the Android runner, so
  `smix runner install --force` brings it.

## [26.4.0] — 2026-11-15

### Added

- **`smix sim appearance` on an Android emulator.** `light` / `dark` sets
  the system night mode and returns once the configuration apps receive
  has changed, so a screenshot taken right after it is already in the
  new mode. No runner is needed.

### Fixed

- **A smix process that started a child on one thread while opening its
  store on another could be refused** with "kevy data dir … is already
  open in another engine". The child briefly held a copy of the store's
  locks; the open now waits for it.

## [26.3.0] — 2026-11-14

### Added

- **`smix sim orientation <device> <orientation>`** turns a simulator or
  emulator from the command line, the same turn as the flow step
  `setOrientation`, through the device's runner.

### Fixed

- **`setOrientation` on an Android tablet.** `PORTRAIT` was sent as
  rotation 0, which on a tablet whose screen is landscape at rest is
  landscape; the read-back agreed with that number, so the step said ok
  and the screen did not turn. Rotations are now counted from the
  display's natural axis, on phones and tablets alike.
- **A verb's `--device` given as an alias** was compared, as the alias,
  with the UDID or serial that holds the runner's port, and refused as
  "port … reaches emulator-5584, and the command named <alias>". The
  alias is resolved through the registry first.

## [26.2.0] — 2026-11-13

### Added

- **An Android emulator can be registered while it is off.** `smix sim
  register <alias> --udid emulator-<port> --kind emulator --avd <AVD>`
  checks that the AVD is on this machine and records it; `smix sim boot
  <alias>` then starts it on that port. Registering used to read the AVD
  off a running emulator, so a new AVD had to be started outside smix
  first — which the device lifecycle fence in 26.1.0 refuses.

## [26.1.0] — 2026-11-13

### Added

- **A fence around the device lifecycle.** An agent started an emulator
  with a bare `emulator -avd`; it came up as a window, stopped on its PIN
  screen, and nothing had a record of it. Devices are now started, stopped,
  erased and created through smix, in two places:
  - the plugin's hook refuses `simctl boot|shutdown|erase|create|delete|clone`,
    `emulator -avd` / `emulator @name`, `qemu-system-*`, `adb … emu kill` and
    `avdmanager create|delete` before they run, and names the smix command to
    use. The judgement is the binary's (`smix guard lifecycle`), so later rule
    changes ship with smix and do not wait on a plugin update;
  - `smix runner up`, `smix run` and MCP `smix_use` refuse a running
    simulator or emulator that smix neither booted nor was told to take on —
    the device a script started where no hook could see it. `smix sim list`
    (`startedOutsideSmix` in `--json`) and `smix doctor` name such devices.

  The ways past are explicit and logged to `fence-exceptions.jsonl` in the
  machine directory: `smix lease claim <device> --reason "<why>"`, and
  `SMIX_FENCE_EXCEPTION="<why>"` in front of one command.
- **`smix doctor` marks a smix plugin older than the CLI**, and says how to
  update it; so does every refusal from the hook.

### Changed

- **An Android emulator boots with no window unless `--window` asks for
  one.** `--no-window` and `SMIX_EMULATOR_NO_WINDOW` are still accepted and
  change nothing.
- **`smix lease claim` takes `--reason`, and requires it.** The reason is
  kept in the ledger and shown by `lease status`.

## [26.0.0] — 2026-11-12

### Fixed

- **An MCP session that goes quiet gives its device back.** A consumer's
  MCP server bound a simulator and then had no command for fourteen hours;
  their release round met its lease on every one of 31 flows and ran none.
  A session with no command for 30 minutes now takes its runner down and
  releases the lease, as `smix_release` does, and its next tool call says
  so and names `smix_use`. `SMIX_MCP_IDLE_RELEASE` sets the limit (`45m`,
  `2h`, `90s`, `off`).
- **A device an MCP server gave back is free while the server runs.**
  Releasing kept the boot row, and the ledger went on naming the server —
  still alive — as the device's user: after `smix_release` every `smix run`
  against it was refused until the server exited. A live holder with only a
  boot row left no longer stands in the way, and a process that starts a
  runner under such a holder becomes the holder.
- **`smix run` refused because another session holds the device exits 7**,
  and says how long since that session last wrote the device's ledger. A
  script running flow after flow can stop at the first refusal instead of
  failing every flow on the same holder. The MCP server writes the ledger
  as it serves commands, so for an MCP holder that is how long it has been
  quiet.
- **A selector typed with a straight quote finds text set with a curly
  one.** Android's permission dialog says `Don’t allow` and iOS's alerts
  `Don’t Allow`; `tapOn: "Don't allow"` matched nothing. Curly and straight
  quotes are now the same character to every text match.
- **Android: a set into a field that submits itself is done, not "did not
  land".** `inputText: { method: setText }` into a six-digit code field that
  submits on the sixth digit and takes the page away read the gone field back
  as empty and failed `text_did_not_land`, "held \"\" and holds \"\"",
  while the app had the code. A set the field accepted, whose field then
  left the screen, now passes and says it could not be read back
  (`readBack: unread`), as typing has since 11.0.
- **A password typed with plain `inputText` is masked like a secret.** Only
  a value named with `secret:` was kept out of what a run writes, and a
  keyboard that offered a typed password back in its suggestion strip put
  it in the next failure's saved tree. When the field holding the focus
  after `inputText` or `setText` is a password field (a secure field, or
  one showing only bullets), the value is now masked as `***` everywhere
  the run writes from then on.
- **iPad: a tap takes the match a touch reaches.** A form sheet on an iPad
  is a card over the screen that presented it, and that screen's rows stay
  in the tree. A consumer's device search had a row on the card and rows
  behind it under one identifier; `tapOn` took the first match, behind the
  card and the keyboard, and the result was never picked. Of several
  matches, the ones a touch reaches are now taken first — not reported
  covered by the runner, the centre on the screen, and not under the
  keyboard or the bar above it (a row showing one point at the bottom edge
  was taken next, its centre off the screen); when none is, the step still
  fails `NOT_VISIBLE`. `smix tree` marks a covered element, and shows one
  whose centre is off the screen as not visible.
- **iPad: `hideKeyboard` on a card uses the keyboard's own key.** With the
  return key named for an action (Search), the next way down was a touch
  above the keyboard where nothing acts — and on an iPad that touch landed
  outside a popover card, on the region that closes it, and the card went
  with the keyboard. The keyboard's Hide keyboard key is now tried before
  any touch, and a popover's dismiss region counts as something that acts.
  `smix hide-keyboard` says how the keyboard went (`keyboard hidden —
  dismissed by key:Hide keyboard (the field keeps its focus)`). Rust:
  `Driver::hide_keyboard_saying`; `HttpRunnerClient::hide_keyboard` returns
  what the runner said.
- **iOS: `dispatch: xcui` takes the match a touch reaches.** Two elements
  under one identifier — a list's back button and a card's — were refused by
  XCUITest as several matches, read as not found. The runner now looks at
  every match and takes the first a touch reaches.
- **A short value is masked as a word, not inside other words.** A `smix
  fill` of `d` that failed masked every d on the screen in its report
  ("To***ay"). Values under four characters are now masked only where no
  letter or digit touches them.
- **A fallback chain that found nothing says how long it looked**, and its
  per-layer trace no longer reads "optional … skipped" for a step that was
  not optional. It said "after 0ns poll" when every layer had waited.
- **iOS: a row scrolled out of its list is not visible, and is not tapped
  through what is over it.** XCUITest gives an element in a scroll view,
  table or collection view its whole frame wherever the content puts it.
  A row scrolled up past its list's top edge — under a navigation bar, or a
  header above the list — read as fully visible, and a tap at its centre
  went to the bar and was reported as tapped. Elements are now cut to what
  their scrolling containers show: a row partly past the edge is aimed at
  in the part that shows, and a row wholly past it is not visible — a tap
  on it fails saying it is scrolled out of its list, to be scrolled to.
  Rust: `smix_screen::clip_to_scrollers`; `is_visible_enough` is false for
  a node whose `visible_bounds` is empty.
- **`smix tree` with the system's window in front says so.** With
  Android's permission dialog in front it opened with a note about the
  app's Compose dialogs and told an app that already carried the probe to
  add it. It now names the dialog, lists its buttons and gives the commands
  that press one.
- **iOS: what a tap says it landed inside is the screen in front.** With a
  photo picker presented over a sheet over a page, the line read
  `"Camera" < PXGGridLayout-Info < card-result < "Photos" < … <
  screen-search`, mixing in the rows of both screens under the picker as if
  they held the cell. The runner now marks each element under a later
  layer that also holds something at the point, and `aimed inside:` (CLI),
  "the tapped point is inside" (MCP) and a miss's "inside … instead" list
  only the front layer. Whether a tap landed is still judged on every
  element at the point. Rust: `HitChainEntry::behind`,
  `HitElement::behind`, `ActOutcome::in_front`.

### Added

- **`setEnvironment: { appearance, textSize, locale, timeZone, network }`.**
  A flow names the settings it needs; each is read, set and read back, and
  when the run ends — however it ends — each is put back. The values from
  before are kept in the device's ledger as they change, so `smix cleanup
  --owner` and `--orphans` put back what a killed run left, and `smix
  status` shows a device as changed, by whom and from what. iOS simulators
  set appearance and text size on the device and give a language and a time
  zone to the app's launches; Android sets all five, network conditions on
  emulators only (`offline`, `slow`). Rust: `smix_lease::environment`,
  `Resource::Environment`, `CleanupAction::RestoreEnvironment`,
  `LaunchAppOptions::environment`, `Adapter::with_device_id`.
- **`assertVideoPlaying` / `assertVideoFrozen: { <selector>, within? }`.**
  Whether the picture inside an element is moving: screenshots taken one
  after another and compared inside the element's box. Playing passes at
  the first frame that differs (default `within` 10 s) and records how long
  that took as the step's `firstChange` phase; frozen passes when no frame
  differs for `within` (default 2 s). Frames come about two a second on an
  iOS simulator and an Android emulator.
- Rust: `smix_lease::beat` (`beat`, `idle_secs`, `spoken`),
  `smix_lease::holds_something`, `smix_mcp::idle`, `SessionState::let_go`.

### Changed (breaking)

- `smix_sdk::leased::AdmissionError::InUse` has an `idle_secs` field.
- `smix_lease::STALE_AFTER_SECS` is gone: nothing read it, and its comment
  described a heartbeat no holder writes.
- `smix_mcp::SessionState::require` returns `Result<Bound, String>`.
- `smix_lease::CleanupAction` has `RestoreEnvironment`, and
  `smix_sdk::LaunchAppOptions` has `environment`.

## [25.1.0] — 2026-11-10

### Added

- **The runner drives Apple Watch and Apple TV simulators.** It builds for
  watchOS and tvOS, and `runner up` picks the build from the device. On a
  watch: taps, swipes, scrolls and the new `rotateCrown`; on a television
  every act goes through the remote — a tap moves the focus onto its target
  and selects it, `pressKey` presses the remote's buttons, and the tree
  marks the focused element. What either does not have — keys a watch has
  no button for, text recognition on a watch, a crown on a television — is
  refused by name rather than answered as done.
- **`rotateCrown`** (flow) and **`smix rotate-crown`** turn the Digital
  Crown of an Apple Watch or Apple Vision Pro: `rotateCrown: 1`, or
  `{ rotations, velocity }`. Any other device refuses by name. Rust:
  `Driver::rotate_crown` (defaulted to that refusal), `App::rotate_crown`,
  `smix_driver::crown_turn_check`.

### Fixed

- **On Android a tap goes around what is drawn over its element.** A
  consumer's menu button had a toast across its lower part, the toast's
  close button over the button's centre: the tap went to the close button
  and was judged missed afterwards. The runner now reads before the touch
  what a touch would reach; when something covers the aimed point it
  touches the part of the element that shows, and when nothing shows it
  touches nothing and the step fails `NOT_VISIBLE` naming the cover — where
  it used to press a sheet's scrim and close the sheet. Rust:
  `smix_runner_client::target_covered_before_touch`.
- **A scroll stops on a target only once it is clear of the status bar.** A
  row half under it was taken as reached; on a watch such a row took no tap
  at all, so the tap after `scrollUntilVisible` did nothing. A target the
  screen cannot bring further than that (a header under the status bar at
  the top of its list) is still taken as far as it goes.
- **A runner on a device other than a phone no longer ends itself asking
  for the wrong system UI.** Looking for which app was in front, a watch
  asked for a headset's system process, and XCTest ended the runner on a
  query for an app that was not running.

- **A touch at a point no longer waits out the limit on a screen with a
  video playing.** The wait for two screenshots in a row to agree counted
  every change on the screen, so a live video anywhere held every point
  touch to the full 3 s. A part of the screen away from the point that
  keeps changing for over a second is now left out as playing, and the
  answer names where it was; motion near the point still counts. Rust:
  `ScreenAtTouch::StillApartFrom { waited, playing: ScreenRegion }`.

- **`runner up` on an Android device behind its lock screen says so, and
  how to open it.** With a runner already answering, the refusal guessed at
  "a lock screen, or a crashed instrumentation" — saying smix does not
  unlock a device, which `sim boot --unlock-pin` has done since 23.3 — and
  then offered `--force`. It now reads `isKeyguardShowing` and, with the
  lock screen up, names `smix sim boot <serial> --unlock-pin <pin>`.

- **A tap refused as missed says why.** The hint said "the element moved
  between the tree fetch and the tap" for every miss, including one where
  the element stayed exactly where it was and a toast added over it took
  the touch. On a miss the screen is now read again, by the reader the
  touch was aimed from, and the hint says whether the element moved (with
  both places), went, or is still there under what it names.

## [25.0.0] — 2026-11-10

### Breaking

- **Rust API: a touch aimed at a point returns what the screen was doing.**
  `Driver::tap_at_norm_coord`, `double_tap_at_norm_coord` and
  `long_press_at_norm_coord`, `AppLike::tap_at_coord`,
  `double_tap_at_coord` and `long_press_at_coord`, and the `App` methods of
  the same names return `ScreenAtTouch` (`Still`, `Moving` or `Unseen`)
  instead of `()`. An implementor of either trait returns one; a caller
  that ignored the `()` can ignore this too.
- **Rust API: `smix_lease::Resource::AndroidRunner` gains `bundle`.** A
  struct pattern over it needs `..` or the field.
- **Rust API: `smix_screen::collect_visible_summaries` lists an element
  once.** A label inside a button that carries the button's name, and an
  element reported twice in a row, are left out; counts taken from it are
  smaller on such screens.

### Fixed

- **A point touch waits for the screen to stop moving.** `tapOn: { point }`,
  `smix tap point:…`, `smix_tap { point }`, and the coordinate double tap
  and long press waited for nothing: sent while a pushed screen was still
  coming in, the touch was dropped and answered `tapped`. It now waits,
  as a selector tap does, for the app to have a frame and then for two
  screenshots in a row to agree, for up to 3 s (`--settle-max-ms`;
  `--settle-frames 1` turns it off). A screen that never stops is touched
  at the limit and the answer says it was still moving — in the CLI's
  output, the MCP result and the flow's warnings. A screen still arriving
  that draws nothing new until it has arrived cannot be seen to be
  arriving; wait for something on it by selector.
- **A point touch straight after `launchApp` no longer ends the iOS
  runner.** The app had no frame yet, the point scaled by it was not on
  the screen, and XCTest's assertion took the runner down. The touch waits
  for the frame, and the runner refuses such a touch instead of crashing.
- **A text miss offers the row that reads its title and value as one.**
  A row whose accessibility label is `"Time Zone, JST"` does not match
  `text: Time Zone`; the failure now offers it first, with
  `text: { regex: "^Time Zone\b" }`, which does. Near-name suggestions
  come from the whole screen rather than the first ten elements, and the
  failure lists every element on the screen that carries words — ten in
  full, the rest on one line.
- **MCP errors name what an MCP caller can pass.** `smix_use` without
  `bundleId` says `bundleId`, not the CLI's `--bundle`; a tool called with
  no device bound says to call `smix_use` first, not to set `SMIX_UDID`.
- **A command that finds no runner names the whole `runner up`.** With
  `--device`, the error ends `start it with: smix runner up <device>
  --platform android --bundle <app>`, the app taken from the last runner
  the device's ledger records.
- **`smix sim shutdown` on a device already off says so.** It said the
  device "is running" and that smix had not booted it; it now answers
  `was already shut down; nothing to do` and exits 0.
- **`--port` help states where an unset port comes from.** Every verb that
  dials a runner still said "defaults to SMIX_RUNNER_PORT env or 22087"
  after 24.0.0 changed the order; it now names it: `SMIX_RUNNER_PORT`, the
  runner smix brought up on `--device`, the registered `runnerPort`, then
  22087 on iOS or 28080 on Android.

### Added

- **`smix describe --compact` and `smix_describe { compact: true }`**: one
  line per element — role, name, id — without bounds, around a tenth of
  the size of the full description.
- **The CLI takes a selector as a flag.** `tap`, `find`, `wait-for`,
  `fill`, `scroll` and `long-press` read `--id x`, `--text y`, `--label`,
  `--role` and `--ocr-text` as `id:x`, `text:y` and the rest; on `fill`,
  `--text` stays the text to type. Both forms at once is refused.
- **`smix sim budget [--need <kind>…]`**: what is running, what each holds
  and how much of the device budget is free; with `--need`, whether the
  devices about to be booted fit, and how many GiB are short when not.

## [24.0.0] — 2026-11-08

### Breaking

- **Rust API: `smix_adb::Unlock` gains `Dismissed`, and `UnlockError` gains `NeedsCredentialAgain` and `LockScreenStayed`.**
  A match over either needs the new arms: `Dismissed` is a lock screen
  with no credential that was dismissed, `NeedsCredentialAgain` a lock
  screen that came back over an unlocked user with no PIN given, and
  `LockScreenStayed` a lock screen that did not go after the PIN or the
  dismissal.

### Fixed

- **`smix sim boot --unlock-pin` leaves the emulator unlocked, lock screen
  included.** Once its PIN has been entered an emulator's user stays
  unlocked, but the lock screen comes back whenever the screen goes off.
  `sim boot` judged by the user alone, so on an emulator whose lock screen
  was back it printed `booted` having entered nothing, and on a cold boot
  it answered while the lock screen was still on its way out. It now
  answers once the user is unlocked and the lock screen is gone: a lock
  screen that came back has the PIN entered again, one without a PIN is
  dismissed, and one given no PIN fails with "shows its lock screen
  again".
- **`--unlock-pin` works with the Android runner up.** The PIN pad was
  looked for with `uiautomator dump`, which is killed while the runner
  holds the device's UI automation; it is now read from system UI's own
  state.
- **A verb given `--device` and no port dials the runner that was brought
  up on that device.** The port came from the registry's `runnerPort` or
  the iOS default, so a runner brought up on Android's 28080, or on a port
  of its own, was unreachable from `long-press`, `drag`, `tap`, `run` and
  the rest until `--port` was given. The order is now: the flag or
  `SMIX_RUNNER_PORT`, the runner smix brought up on the device (while its
  process is still the one recorded), the registered `runnerPort`, then
  22087 on iOS and 28080 on Android. `runner up` on Android binds the
  registered `runnerPort` when one is set, as on iOS.
- **An app under the lock screen is reported as being under the lock
  screen.** A step on Android failed with "in the background … the home
  screen"; it now says the lock screen is showing over the app and how to
  unlock it. `runner up`'s advice for a locked device names `sim boot
  --unlock-pin` rather than saying smix does not unlock devices.

### Changed

- **`--platform` is needed only when nothing knows the device.** A device
  not in the registry is classified by what it is — an emulator adb
  lists, a simulator simctl lists — so `long-press`, `drag`, `run` and the
  other verbs drive an unregistered emulator without `--platform android`.
- **`smix runner down` takes the device positionally**, as `runner up`
  does; `--device` still works.
## [23.5.0] — 2026-11-06

### Added

- **Drag: press, hold, move, rest, lift, as one touch.** A flow writes
  `drag: { from: …, to: … }`, the command line `smix drag <from> <to>`, and
  MCP `smix_drag`. Each end is an element's centre or a point
  (`"50%,12%"`); a flow's ends may also be `ocrText` or `anchorRelative`.
  The finger stays still for `hold` (default 500 ms), moves for `duration`
  (800 ms), rests for `release` (300 ms) and lifts — what a home screen or
  a launcher needs before an item comes loose and before a drop target
  such as Android's Remove notices it. Both runners take it as one
  request (`POST /drag-at-norm-coord`). Driven on an iOS 26.5 home screen
  (an icon carried to a new place) and a Pixel launcher (a widget dragged
  from the widget list onto the home screen, resized by its handle, and
  removed). On an iOS home screen a hold of 700 ms or more opens the
  icon's menu first, and the move then picks a menu item.
- **Long press from the command line and MCP, and at a point.**
  `smix long-press <target> --duration-ms N` and `smix_long_press` press an
  element or a point; a flow's `longPressOn` takes `point: "X%,Y%"` for a
  place with nothing nameable, such as an empty spot on a home screen.

### Changed

- **`smix_screenshot` writes the PNG to a file and returns its path**,
  pixel size and byte count instead of the image as base64 text: an
  iPhone frame came back as 775,008 characters, more than a tool result
  may hold, and was cut. `maxWidth` also returns a copy scaled to that
  width as an image; `path` chooses the file. `smix_tap_then_screenshot`
  writes its frame to a file the same way.

## [23.4.0] — 2026-11-05

The first release on any registry since 23.0.0: 23.1.0, 23.2.0 and
23.3.0 were not published, so their entries below are part of what this
one brings to crates.io, npm, Maven Central and the Swift package.

### Added

- **The iOS runner drives a visionOS simulator.** `smix runner up <udid>
  --platform ios` builds and starts it on an Apple Vision Pro simulator,
  and `tree`, `describe`, `tap`, `fill`, `sim screenshot` and flows with
  `launchApp`, `tapOn`, `inputText`, `extendedWaitUntil` and
  `assertVisible` work there. A tap is made with XCUI's element tap,
  because the event synthesis iOS uses is refused on visionOS ("invalid
  scene ID"). `setOrientation` is refused there: a headset has no device
  orientation. A window keeps its own shape (a 1280×800 window was turned
  portrait, and everything right of x=800 read as off screen), and a
  system alert such as a notification permission prompt — hosted by
  RealityNotifications, not as an alert element — is listed by `smix
  system-popups` and pressed by `smix system-popup-action`. tvOS is not
  supported yet.

### Changed

- The runner's xcodebuild destination for a simulator is `id=<udid>`
  alone, so xcodebuild reads the platform from the device.
- `smix tree`'s note about Compose dialogs is printed only for a device
  known to be Android, not for one whose platform was not given.
- **The plugin's adb guard lets a phone be administered.** smix serves
  app development, and the guard now keeps only that off a phone: a
  command naming a physical device by its serial written out (`adb -s
  1A2B3C4D`) that does not change an app — `dumpsys`, `settings`, `cmd
  appops`, `cmd role`, `pm grant`/`enable`, `pm list`, `logcat`, `reboot`
  — is no longer refused. Changing an app on a phone still is: install,
  uninstall, push, `am start` / `startservice` / `force-stop` /
  `instrument` / `set-debug-app`, `pm clear` / `install-existing` /
  `reset-permissions`, `run-as`, `monkey`, `input`. A serial held in a
  variable (`-s "$SERIAL"`) is a script's, and only reading passes there.
  Without `-s`, those app changes are refused unless an emulator is named;
  several of them (`pm clear`, `am start`) were not checked unpinned
  until now.
- The plugin's device guards read a heredoc's body as the language of the
  command it is written on. In `bash -n x.sh && python3 - <<EOF` the
  body is python and is no longer judged as shell; it was, because the
  line's first word was taken for its consumer.

### Fixed

- **A runner that does not answer is no longer met with a script you do
  not have.** The hint said `bash scripts/smix-runner-health.sh`, which is
  in no install. It now says to start one with `smix runner up <device>`,
  or, when one is up on another port, to set `SMIX_RUNNER_PORT` to it —
  the usual way to reach this error is a verb reading the default port
  while the runner listens elsewhere.
- **A failed `claude` call now says why.** When the CLI printed a warning
  on stderr (a sign-in about to end) and the actual reason on stdout (a
  usage limit), the error kept the warning and dropped the reason. It now
  carries both, stderr first, so a limit or an expired login is named.
- **A boot is no longer refused for swap left over from earlier.** The
  device budget refused every boot once swap in use reached half of
  physical memory, but macOS keeps swap long after the pressure that grew
  it is gone, so a Mac that once filled it refused boots for days with
  half its memory free. A boot is now refused when the kernel reports
  critical memory pressure (`kern.memorystatus_vm_pressure_level`), or
  under 15% of memory free, as before.
- **A foldable that does not turn says what it showed instead.** When
  `setOrientation` on an iPhone Duo times out, the error now lists each
  orientation devicectl read while it waited, with when, and how many
  times the report was sent — so a device that never moved reads
  differently from one that moved elsewhere or could not be read.

## [23.3.0] — 2026-11-04

### Added

- **`smix sim boot --unlock-pin <pin>`** (`SMIX_UNLOCK_PIN` as the
  default): an Android emulator with a lock-screen PIN or password is
  unlocked once it is up — the bouncer raised, the PIN typed, no window on
  the host — and `booted` is printed only when its user is unlocked. A
  locked emulator booted without one fails with "is locked" and what to
  pass; a wrong one fails with "still locked"; a pattern is refused by
  name. The PIN is never written to the ledger or anywhere else.

### Fixed

- **`optional: true` on `assertVisible`, `assertNotVisible`,
  `extendedWaitUntil` and `expect` was dropped when the flow was read**, so
  a miss failed the flow — at the top of a flow and inside `runFlow` alike.
  A miss on an optional check is now a skip that names the element it
  looked for. A skip inside a block, `optional` `tapOn` included, is listed
  among the run's warnings; it used to leave no trace in the report.
  `optional` that is not `true` or `false` is refused.
- **An Android `launchApp` no longer guesses `<package>/.MainActivity`.**
  An apps config without `activity:` named `.MainActivity` on the app's
  behalf, so the device was never asked; omitted now means the device
  says. When the package manager cannot resolve the launcher, smix reads
  the package's own filter table (`dumpsys package`): a phone's `LAUNCHER`
  entry first, a TV's `LEANBACK_LAUNCHER` when there is none.
- **A locked Android device says it is locked.** With a PIN set and not
  entered since the boot, no app that is not direct-boot aware can start,
  and the launch failed with `am start … exited 1`. It now fails with
  `APP_NOT_RUNNING`, "<device> is locked", and the hint to unlock it.
- **The Android runner no longer guesses `.MainActivity` either.**
  `launchApp` with `stopApp: false`, and the session routes, started
  `<package>/.MainActivity` when `getLaunchIntentForPackage` had no answer —
  always, for an app that only has a TV launcher. The runner now starts the
  `LAUNCHER` activity, else the `LEANBACK_LAUNCHER` one, and with neither
  refuses with `no_launcher`, which reaches a flow as `APP_NOT_RUNNING`.

## [23.2.0] — 2026-11-03

### Added

- **Owners: whose a device is.** `--owner <task>` (or `SMIX_OWNER`) on any
  command records what it boots or brings up — the boot, a runner, a
  recording, a forward — as that task's, beside the device's ledger, and
  the record goes when the resource does. The boot stays with whoever
  turned the device on; a later task's runner on it is the later task's.
  No owner given is recorded as none, never guessed. A name is 1–64
  letters, digits, `.`, `_`, `-`, `:`; anything else is refused up front.
- **`smix status`: the whole machine.** Every simulator and emulator
  running here and every device smix keeps a ledger for, with its owner,
  whether smix booted it, since when, who holds it and whether that
  process is alive, the runner port, and its memory — `phys_footprint`
  summed over the simulator's processes, or the emulator's `qemu`.
  `--json` for the same rows.
- **`smix cleanup --owner <task>`** closes one task's runners, recordings,
  forwards and the devices it booted, by the graceful path a reconcile
  uses, device last, and leaves everything else with the reason: another
  owner's, no owner, or a device whose holder is still running. Runtimes
  and images are never touched. `--dry-run` lists and closes nothing.
- **`smix cleanup --orphans`** closes the devices smix booted that nobody
  holds and no command has touched for `SMIX_IDLE_DEVICE_SECS` (30
  minutes; `0` for never).

### Changed

- **`smix sim boot` first asks whether the machine has room.** It weighs
  every running simulator and emulator — iPhone and iPad 9 GiB, Apple TV
  4, Vision Pro 12, Apple Watch 3, Android phone 7, tablet 8 — against 60%
  of physical memory (`SMIX_DEVICE_BUDGET_GIB`), keeps a Vision Pro or
  Apple TV alone (`SMIX_HEAVY_DEVICES_ALONE=0` to share), and boots
  nothing while swap in use has reached half of physical memory or less
  than 15% of memory is free. Refused, it names each running device, its
  owner and since when; `--wait <seconds>` queues instead. Before
  weighing, it reclaims devices left behind (see `cleanup --orphans`) and
  says each one it closed. Two tasks once booted eleven devices on one
  64 GiB Mac and nearly stopped it.

### Fixed

- **A reconcile, and now a cleanup, could not stop an emulator smix
  booted.** It shut every device down with `simctl`, which answered
  "Invalid device" for an emulator; it now stops one with `adb emu kill`
  and waits for adb to stop listing it.
- **The 23.1.0 tree failed two of its own checks**: the guide gate could
  not run the new Notifications examples, and clippy flagged two lines of
  the not-in-front work. Neither changed what 23.1.0 does.

## [23.1.0] — 2026-11-03

### Added

- **A step on an app that is not in front fails at once, with its own
  code: `APP_NOT_IN_FOREGROUND`.** On iOS a tap, find, fill or tree read
  on an app in the background waited while XCUITest looked for the app's
  window — 31 s an attempt, three attempts — and then failed as a driver
  error. The runner now reads the app's state first and answers
  immediately, naming the state and the app SpringBoard shows in front.
  On Android a step that found nothing and no window of the app on screen
  says so, naming the app windows that are there, instead of timing out
  as `ELEMENT_NOT_FOUND`. A step that waits keeps looking for three
  seconds first, so a notification just sent has time to show before a
  tap on it is refused. `?include=all-windows` and system popups are not held. The code
  is in the three SDKs' failure-code lists.

- **`sendPush`: a notification delivered to the app under test.** Inline
  (`title`, `body`, `data` for the app's own keys) or an APNs payload file
  (`payload:`). iOS hands it to `simctl push`. Android has no local push
  service, so smix sends the app the broadcast `dev.smix.PUSH` and a
  receiver in the app's debug build posts the notification; the YAML
  reference has the receiver, and a step on an app without one says so.
- **The notification banner can be tapped by its title.** On iOS a
  SpringBoard banner is now one of the system popups `tapOn` falls back
  to, including over an app in the background, and `/system-popups` lists
  it with type `notification`. `assertVisible` looks there too: words on
  a system popup or a banner, absent from the app's tree, are on screen. On Android the heads-up was already in the
  tree; a tap into SystemUI now waits until its target has been on screen
  for 0.7 s, because a heads-up still sliding in drops the touch
  (measured: no tap within 150 ms of it appearing opened the app, every
  tap from 500 ms did).

### Changed

- **Android: a tap's verdict no longer calls a miss what a non-clickable
  layer over the target cannot decide.** Read from the accessibility
  tree, a node that does not say it acts on a touch (clickable,
  long-clickable, checkable) is no longer assumed to take every touch. It
  changes nothing about where the tap is aimed; a tap that would have been
  `TAP_MISSED` only because such a layer is on top is reported as one the
  runner could not confirm. SystemUI's notification window holds a
  full-screen keyguard container over the heads-up, and a tap that opened
  the app was failing as a miss.
- **A tap whose target moved now waits for a slow effect instead of
  failing.** With `until`, a target that moved or left after the tap means
  the tap landed; until now the step failed once the first `within` ran
  out, and on a loaded machine a transition that was only slow failed with
  it. Each retry left is now spent waiting another `within` without doing
  the action again, so the step gives the effect `within × (retries + 1)`
  either way. The failure also says which case it was — the target stayed
  put and nothing changed, or it moved and the effect is late or different
  — and how long it waited from the first tap. The old message could say
  the target "is still where it was" after the last retry without having
  looked.

### Fixed

- **`smix runner up <android alias>` went to simctl.** `--platform`
  defaulted to iOS, so a registered emulator named without it failed with
  `Invalid device` from `simctl bootstatus`. A registered device's own kind
  now decides, as it already did for `run`, `tap`, `find` and the rest;
  `--platform` still overrides, and an unregistered id is still iOS.

## [23.0.0] — 2026-11-03

### Added

- **A tap or key with the effect it should have: `until`, `within`,
  `retries` on `tapOn` and `pressKey`.** The action is done, then `until`
  (`visible:` or `notVisible:` and a selector) is waited for `within` ms;
  while it has not shown and the target stands where it stood — for a key,
  the same field still holds focus — the action is done again, at most
  `retries` more times. A tap whose effect shows is never repeated, and a
  target that moved is not touched again. When the effect never shows the
  step says how often the action was done and that it landed while the
  screen did not change. This replaces a fixed wait and a second, optional
  tap, which tapped twice when the first only took a moment.
- **The app's own log as a signal source: `smix run --app-log`.** The iOS
  unified log for the app's subsystem, or Android's logcat for the app's
  uid, read live from the start of the run, so `expect: { signal }`
  matches a line the app writes — a link handled with nothing shown, a
  push received. `--log-file <path>` (repeatable) adds files, such as a dev
  server's log; every source feeds the same signal.

### Fixed

- **`text: "1"` in a date picker found another month's day on a tablet.**
  The platform's picker keeps the months beside the shown one in its tree,
  each page reported hidden and its days visible; centred on a tablet,
  their boxes fall on the screen. A candidate under a hidden ancestor now
  yields to one that is not; a match that stands alone is found as before.

### Breaking

- **Rust API: `smix_adapter_maestro::FlowArgs` gains `app_log` and
  `log_files`.** Code that builds it with a struct literal adds the two
  fields (`false`, `Vec::new()` for the old behaviour).

## [22.1.0] — 2026-11-02

### Added

- **A secret typed from the environment: `inputText: { secret: E2E_PASSWORD }`.**
  The value is named, not written: it comes from `--env` or the process
  environment and never enters the flow. Every secret a run types is shown
  as `***` wherever smix writes anything — a failure, its hint and visible
  elements, `--format json`, the step records and saved trees under
  `--debug-output` — and so is any quoted piece of one: a field that held
  part of it, or a keyboard's suggestion strip, which on Android showed the
  last piece of a typed password. `smix fill --text-env NAME` keeps the
  value off the command line.
- **`SMIX_EMULATOR_NO_WINDOW=1`** makes every `smix sim boot` of an Android
  emulator start it with no window, as `--no-window` does for one boot. An
  emulator already running is left as it is rather than refused.

### Fixed

- **A mistaken `smix fill` printed what it was to type.** A forgotten
  `--text` made the argument parser report the text as a stray argument —
  a password, in one consumer's log. `fill`'s values are masked in that
  refusal, and a runner's refusal that quotes the text is masked too.
- **A Compose password field was written out with what it held.** The
  semantics tree carries a masked field's typed text, and a failure's list
  of visible elements printed it. Such a field is now recognised (its shown
  text is all bullets) and written out as bullets everywhere; matching still
  reads it. The Android runner no longer sends what was typed into a masked
  field back on the wire.
- **With two simulators running, a one-shot verb read the wrong one.**
  `smix tree`, `find`, `tap`, `describe` and the rest built their runner
  connection without checking which device the port reached, so
  `--device B` on a port held by A read and tapped A. They now refuse, as
  `smix run` always did, naming both devices, before anything is sent.
- **A tap inside a dialog card over a scrim popup failed TAP_MISSED.** The
  probe stacked windows in the order they were added, and a scrim popup
  attached to the activity and shown after the dialog read as the window on
  top. A sub-window now stands just over the window it belongs to. The app
  needs the new `smix-probe`.
- **A tap right after a sheet came or went.** The default tap refused an
  element still covered by a sheet sliding away, at the first look; it now
  waits for the cover to leave, within the tap's wait. A `dispatch: xcui`
  tap did not wait at all: on a sheet still sliding in it answered ok and
  landed where the button had been. It now waits for its target to appear,
  stand still and be uncovered.
- **Android `openLink` dropped every parameter after the first `&`**, which
  the device's shell took as the end of the command, and did not expand
  `${…}`. The link is quoted and expanded.
- **Android `launchApp` did not start an app whose entry activity is named
  in full** (a namespace that differs from the applicationId): a dot was put
  in front of the full name.

## [22.0.0] — 2026-11-02

### Added

- **Right click, wheel and drag with a mouse on Android: `rightClickOn`,
  `mouseWheel`, `mouseDrag`.** An app in a Chromebook or Android desktop
  window opens menus on a secondary click, scrolls and zooms on the wheel
  and drags with the mouse, and none of these could be sent: `adb shell
  input` has no buttons or wheel. `rightClickOn: { id: row }` clicks the
  secondary button on the element's centre; `mouseWheel: { on: { id: list },
  direction: down, notches: 3 }` turns the wheel over it, with `ctrl: true`
  for zoom; `mouseDrag: { from: { id: card }, to: { id: column } }` drags
  with the primary button, or `by: { x: 96, y: 0 }` in dp. iOS refuses each
  by name. Underneath, `smix_input::Mouse` gains `SecondaryClick`, `Wheel`,
  `Drag` and `DragBy`. The Android 14 desktop emulator image sends wheel
  turns and button presses to the view at the wrong height (its
  `ViewGroup` reads the event's y from its x); the guide says so, and these
  steps are checked on Android 16.
- **Key combinations: `pressKey: ctrl+s`.** A key written with `+` is
  pressed with the modifiers held (`ctrl`, `shift`, `alt`, `meta`) on
  Android, which is how an app's keyboard shortcuts are reached; iOS
  refuses a combination by name. Underneath, `smix_input::KeyCombo`,
  `Driver::press_key_combo` and `App::press_key_combo`; the Android runner
  serves `POST /press-key-combo`.
- **A screenshot of just the app's window: `takeScreenshot: { window:
  true }`.** On a desktop display the app is one window among others; the
  screenshot is cut to the window the window manager places, its caption
  bar included. A fullscreen app and iOS are refused by name. Underneath,
  `Driver::window_bounds`, `App::window_bounds` and
  `smix_sdk::crop_to_window`; the Android runner serves
  `POST /window-bounds`.

### Fixed

- **`setWindowSize` on Android 16.** It read the display's app area under
  the name Android 14 gives it and refused every size on Android 16, which
  names it differently.

### Breaking

- **Rust API: `smix_adapter_maestro::Step::TakeScreenshot` gains a
  `window` field and is `#[non_exhaustive]`.** Code that builds the variant
  outside the crate, or matches it without `..`, no longer compiles; match
  it with `..`.

## [21.0.0] — 2026-11-02

### Added

- **Hover with a mouse pointer on Android: `hoverOn` and `hoverAway`.** A
  Chromebook or Android desktop window draws a hover style under the
  pointer, and nothing could put a pointer there: `adb shell input` has no
  hover, and every smix gesture was a touch. `hoverOn: { id: row }` rests
  the pointer on the element's centre with mouse events, and `hoverAway`
  takes it off the app so nothing stays hovered. `smix hover <selector>`
  and `smix hover --away` do the same from the command line. iOS refuses
  both by name. Underneath, `Driver::mouse`, `App::mouse` and
  `smix_input::Mouse`; the Android runner serves `POST /mouse-at-norm-coord`.
- **Resize an Android desktop window: `setWindowSize`.** An app in a
  Chromebook or Android desktop window lays itself out by the window's
  width, and its breakpoints could only be reached by dragging the window.
  `setWindowSize: { width: 1024, height: 768 }` (or `1024x768`, or one of
  the named sizes `compact`, `medium`, `expanded`) sets the
  window in dp, caption bar included, and reads it back: a window that
  reads back at another size fails naming it, and a size below the
  system's smallest window or larger than the display is refused naming
  the limit. `smix window-size 839x768` does the same from the command
  line. A fullscreen app and iOS are refused by name. Underneath,
  `Driver::set_window_size`, `App::set_window_size` and
  `smix_input::WindowSize`; the Android runner serves `POST /window-size`.
- **`smix sim boot <emulator> --no-window`** runs an Android emulator with
  no window on the desktop, so a test run does not take the screen of the
  person at the machine. Refused on an emulator already running, which
  keeps the window it was started with, and on a phone.
- **`tapOn` presses a button on a system popup.** A permission prompt
  belongs to the system, so `tapOn: "Allow"` found nothing in the app and
  failed. When a `text:` or `label:` tap has no match in the app, the
  system popups on screen are asked for a button with that name; exactly
  one is pressed, and the run says which popup it answered. A straight
  apostrophe matches the popup's typographic one (`"Don't Allow"`).
- **`smix sim repair <device>`** rebuilds a simulator's PosterBoard store
  when PosterBoard cannot load it. A running simulator is shut down and
  booted again, which is refused unless smix booted it and nobody holds it.
- `DeviceControlError::PosterStore`, for a broken store that could not be
  removed before a boot.

### Breaking

- **Rust API: `smix_adapter_maestro::selector_support::Slot` and
  `UnreadableForm` are `#[non_exhaustive]`.** `hoverOn` added a slot (`HoverTarget`) to an
  enum a caller could match exhaustively, which is what makes this release
  a major. A `match` on either outside the crate now needs a `_` arm; the
  next verb that adds a slot will not be a breaking change. `Support`
  stays exhaustive: it is the two-way answer callers match on.

### Fixed

- **A simulator whose PosterBoard crashes at every start is mended at its
  next boot.** PosterBoard can leave a poster configuration it cannot load
  (a commit of its own fails and is rolled back incompletely), and from
  then on it dies in `-[PRPosterDescriptor _initWithPath:]` each time it
  starts, with a crash report on the Mac's desktop each time; erasing the
  simulator only bought a couple of weeks. Every boot through smix now
  checks the store first and, on a simulator that is off, removes a broken
  one so PosterBoard writes a new one. Only the wallpaper and clock face
  return to their defaults. A broken store on a running simulator is
  reported with the command that mends it.
- The warning about a process crashing in a loop no longer says each crash
  shows a dialog; where CrashReporter is set to notify, it is a notification.

- **iOS: `setPermissions` with `notifications` says why it fails.** iOS 27
  simulators refuse the grant (`simctl privacy`: "Operation not
  permitted"). The step now says so and points to answering the prompt
  with `tapOn`, rather than passing simctl's words through bare.
- **Reading system popups waits out the runner's pace.** The runner
  answers a popup read within 500 ms of the last with 429 and how long to
  wait; the client now waits that long and asks again, where it used to
  fail the step (an `openLink` that dismissed its own prompt could).
- **Two smix processes starting a runner at once no longer remove each
  other's runner sources.** Each checked for the sources, and one that
  found none went on to clear the path even when the other had just put
  the right sources there, deleting a tree the other was about to build
  in. The path is now checked again before anything is cleared.

## [20.1.0] — 2026-10-31

### Added

- **`smix sim posture <device> closed|half-open|open` and the flow step
  `setPosture: closed | halfOpen | open`.** Fold or unfold a foldable iOS
  simulator (iPhone Duo). The hinge angle goes to the simulator the way
  Xcode's Device Hub sends it from its own hinge control, so nothing
  appears on screen and no permission is needed. The command returns once
  the screen the posture lights is the lit one: the outer screen when
  closed, the inner one when half-open or open. A device with one screen
  is refused ("it has one screen, so it does not fold"); Android devices
  are refused by name. `SimctlClient::set_posture` and `App::set_posture`
  in Rust.

### Fixed

- **iOS: a foldable simulator is photographed on its lit screen.**
  `smix sim screenshot` on an iPhone Duo returned the inner screen's
  framebuffer whatever the posture, which is black while folded; plain
  `simctl io screenshot` refuses to choose between the two screens. The
  lit screen is now read from `devicectl` and photographed.
- **iOS: an app laid out landscape on an unfolded foldable is touched
  where it is drawn.** Unfolding a Duo leaves its inner screen turned a
  quarter, and XCTest reports the app's frame in the screen's own portrait
  shape while the app is laid out landscape. Taps landed in the wrong
  place, and every element right of the portrait width was reported as
  off screen and refused when asked for by name. The runner now takes the
  app's space from the way the app says it is laid out.
- **iOS: `setOrientation` turns a foldable simulator.** An iPhone Duo
  ignores the system call smix makes, folded or not, so the step passed
  and nothing turned. On a foldable it is now turned the way Device Hub's
  orientation picker turns it and read back from the device. The
  orientation is measured against the lit screen. Folded,
  `PORTRAIT_UPSIDE_DOWN` cannot be reached, and unfolded, `LANDSCAPE_LEFT`
  cannot: either is refused by name rather than ignored.
- **Android: `launchApp` is done when the app has drawn.** The launch
  returned as soon as the intent was delivered. On a loaded device the app
  could take longer than the next step's whole wait to draw its first
  frame, and that step then failed reading the screen the app was opening
  over, naming the status bar as what was on screen. The launch now waits
  for the first frame, up to 20 s. An app that has not drawn by then is
  left running and the step carries a warning saying so.
  `AdbClient::start_activity_until_drawn` in Rust.

## [20.0.1] — 2026-10-31

### Fixed

- **iOS: touches and screenshots reach the screen a foldable's app is on.**
  On a foldable unfolded, every tap, swipe and pinch the runner synthesised
  went to the main screen, which is the dark outer panel: the step reported
  the touch as delivered and nothing on the inner screen moved. The runner
  now addresses the panel whose size matches the app, and the runner's
  screenshot and OCR read that panel too. One-screen devices are unchanged.

## [20.0.0] — 2026-10-30

### Added

- **`smix run --settle-max-ms` and `--settle-frames`.** A tap, double tap
  or long press waits for its target to stop moving before touching it;
  these set how long it may wait (3000 ms by default) and how many readings
  in a row, one every 100 ms, must agree (2 by default; 1 touches the target
  where it was found). `Settle`, `until_settled` and `Driver::set_settle`
  in `smix-driver`, `App::with_settle` in `smix-sdk`.
- **`smix run --give-up-when-still-ms`.** A wait for an element that is
  not coming ran its whole timeout — 30 to 120 s in a consumer's flows —
  on a screen that had stopped changing at the start. With this set, the
  wait ends once the screen has been unchanged that long with the element
  still not on it, and says so. Off by default: a screen that stays still
  while the app waits on a server ends the wait too. `Stillness` and
  `Driver::set_give_up_when_still` in `smix-driver`,
  `App::with_give_up_when_still` in `smix-sdk`.

### Changed

- **A wait looks every 100 ms for its first second, then every 300 ms.**
  It looked every 250 ms throughout. Most waits end on their first or
  second look, so the ones that missed once paid up to a quarter of a
  second for nothing; a wait still going after a second is waiting on the
  app, and looking less often then reads the screen less.
- **An iOS fill is one request.** The text went one character per
  request, 50 ms apart, so that a React Native field heard each key; each
  request cost a round trip, about 0.33 s on a simulator. The whole text
  now goes in one request, which the runner types at 10 keystrokes a
  second. `/fill` takes `typingFrequency`.

### Fixed

- **Two `runner up`s that build the Android runner at once no longer
  break each other's build.** Both ran gradle in the same directory, and
  one deleted the other's `output-metadata.json` mid-build. The build now
  holds a lock on the runner's directory; the second start waits, finds
  the APK the first built, and builds nothing.

### Breaking

- **Rust API: `smix_adapter_maestro::FlowArgs` has two new public fields,
  `settle` and `give_up_when_still`.** Code that builds `FlowArgs` with a
  struct literal adds both; `None` keeps the earlier behaviour.
- An iOS runner from an earlier release, asked to fill by a host at this
  release, receives the whole text in one request and types it at its own
  speed rather than ten keys a second; bring the runner up from this
  release.

What to change, and nothing else: [docs/migrating-to-20.md](docs/migrating-to-20.md).

## [19.0.0] — 2026-10-30

### Added

- **Text can go into a field without the keyboard.** `inputText` takes
  `method: setText` — with a target, which is emptied first, or without
  one, for the focused field — and `smix fill` takes `--set-text`. On
  Android the field is given its new content through `ACTION_SET_TEXT`,
  so no input method sees a key, and it is read back as a typed one is.
  A keyboard in a Chinese, Japanese or Korean input mode composes typed
  Latin keys into its own script (`probe@example.test` landed as
  `probe@买票了.` on a Samsung S22); a set cannot be composed. It is never
  chosen for you, uses no pasteboard, and iOS refuses it by name.
- `Driver::set_text`, `App::set_text`, `AppLike::set_text`,
  `Step::SetText`, and `HttpRunnerClient::set_text` / `set_text_in`.
  `/input-text` takes `method: "type" | "setText"` and answers with the
  `method` it used.

### Changed

- **A fill the keyboard rewrote says so.** When typed text left
  characters past ASCII in the field, `text_did_not_land` used to say
  only that characters were there that nothing typed. It now says the
  keyboard on screen composed them, names the input method's package,
  and points at `method: setText`.
- On Android, text past ASCII that does not land after being set answers
  `text_did_not_land` with a message (whether the node took the action,
  what the field held), where it answered `ok: false` with no reason.

### Breaking

- **Rust API: the `Driver` trait has a new required method, `set_text`.**
  A `Driver` implemented outside smix must add it, and one with no way
  around the keyboard refuses rather than typing.
- **Rust API: the flow adapter's `AppLike` trait has a new required method,
  `set_text`.** Test doubles that implement it add one that records or
  ignores the call.
- A host at this release refuses to set text through an Android runner
  from an earlier one, which would type it instead; bring the runner up
  from this release.

What to change, and nothing else: [docs/migrating-to-19.md](docs/migrating-to-19.md).

## [18.1.0] — 2026-10-29

### Added

- **`smix run` says where the time went.** Every step is timed, whatever
  the output: stderr ends each step with its time
  (`STEP 3: tapOn → ok (412 ms)`) and the run with
  `time: … — setup …, steps …, teardown …`. `--format json` and
  `--debug-output`'s `run-summary.json` carry a `timing` object: the whole
  run, the time before the first step and after the last, and each step's
  time with the phases the driver marked inside it — `find`, `settle` and
  `touch` for a tap, `launch` and `appear` for `launchApp` — and the steps
  it ran under it. See "Where the time went" in the CLI guide.
- `run_flow_outcome`, `FlowOutcome`, `junit_document`, `StepTiming` and
  `RunTiming` in `smix-adapter-maestro`; `smix_driver::phases`.

### Fixed

- **`--format junit` reports how long each flow took.** Every testcase said
  `time="0"`, a number that was never measured, and a dashboard showed
  every flow as instant. It is now the flow's run in seconds.
- **`--format junit` with several flows is one document.** Each flow
  printed a whole XML document of its own, end to end, which no XML reader
  takes; they are now one `<testsuites>`. A flow `--retry` ran more than
  once appears once, as its last attempt.
- **`--format json` with `--debug-output` lists the steps.** Its `steps`
  was empty even then; it now carries the same records as
  `run-summary.json`. Without `--debug-output`, `timing.steps` has every
  step.
- **`smix run --help` describes `--debug-output` as it is.** It said
  per-step files were still to come; they have been written for a long
  time.

## [18.0.0] — 2026-10-29

### Added

- **`pinch` takes `runUp:` (`--run-up` on the CLI): `spread`, `slide` or
  `none`.** An app's recognizer counts a pinch from where it begins, and
  recognizers begin at different moments: on a consumer's Samsung S22 a
  `ScaleGestureDetector` counted from the touch and read `from: 1, to: 3` as
  3.8x. `spread`, the default and what 17.0.0 did, suits UIKit and
  Android's stock `ScaleGestureDetector`; `slide` suits Compose's transform
  detector and a recognizer that counts from the touch. The guide lists what
  each one measured on each recognizer.

### Fixed

- **Android: a View laid over a Compose screen is in the tree.** A window
  that holds a `ComposeView` was reported as that root's semantics and the
  Views it hosts, so a View the app put beside it — an environment badge on
  `android.R.id.content` — was found by neither `smix tree` nor `find`, while
  the accessibility dump listed it. Such Views are now under the Compose
  root, in the order the window draws them, and the Compose roots of one
  window come out in that order too. Needs the app built against this
  release's `smix-probe`.

### Breaking

- **Rust API: `smix_input::Pinch` and `smix_input::Pan` are
  `#[non_exhaustive]`.** Build them with `Pinch::new` and its `with_*`
  methods, and `Pan::new`; `Pinch` has a new field, `run_up`.
- **Rust API: `Step::Pinch` has a new field, `run_up`.** A pattern that
  names every field adds it, or ends in `..`.

What to change, and nothing else: [docs/migrating-to-18.md](docs/migrating-to-18.md).

## [17.0.0] — 2026-10-29

### Added

- **`pinch` — two fingers in one gesture, on iOS and Android.** A flow can
  zoom: `pinch: { over: { id: player }, from: 1, to: 3 }` pinches about an
  element's centre, `at: "50%,50%"` about a point, `fromSpan`/`toSpan` give
  the finger distances directly, and `pan:` drags both fingers before they
  lift. On the command line, `smix pinch id:player --from 1 --to 3`. Both
  runners serve `POST /pinch-at-norm-coord`. A finger that would leave the
  screen is refused by name rather than clipped. Each finger comes down a
  few points short of its start and moves there first, so the app's
  recognizer is already counting when the pinch begins: 1 → 3 measures
  about 3.0x on iOS and 3.1x on Android.

### Breaking

- **Rust API: the `Driver` trait has a new required method, `pinch`.** A
  `Driver` implemented outside smix must add it.
- **Rust API: the flow adapter's `AppLike` trait has a new required method,
  `pinch`.** Test doubles that implement it add one that records or ignores
  the call.
- **Rust API: `selector_support::Slot` has a new variant, `PinchTarget`.**
  The two variants after it moved by one; a `match` on `Slot` adds an arm.

What to change, and nothing else: [docs/migrating-to-17.md](docs/migrating-to-17.md).

## [16.3.1] — 2026-10-19

### Fixed

- **iOS: `hideKeyboard` right after a tap on a field waits for the keyboard
  that is on its way.** On a simulator just booted, the first keyboard comes
  up slowly; a `tapOn` on a field followed at once by `hideKeyboard` found no
  keyboard yet, answered that there was nothing to hide, and the keyboard
  then arrived and stayed. When a field holds focus and no keyboard is in the
  tree, `hideKeyboard` now waits up to 2 s for it. With nothing holding focus
  it still answers at once.

## [16.3.0] — 2026-10-18

### Fixed

- **Android: text past ASCII reaches the runner as it was sent.** The
  runner decoded every request body as US-ASCII — what its HTTP library
  does when the Content-Type names no charset — so a selector's name or
  the text to type with characters past ASCII arrived as replacement
  characters. A row named `カフェ☕ Wi-Fi` was found and its tap refused
  ("had left the point"), and `inputText` of Japanese typed nothing.
  Bodies are now read as UTF-8.
- **Android: `inputText` types text past ASCII.** `input text` throws on
  such characters, so that text is set on the focused field
  (`ACTION_SET_TEXT`: what it held, then the new text) and read back as
  before. A masked field that already holds text refuses it, since what
  it holds cannot be read back to keep.
- **`smix runner down --device <device>` stops that device's runner.**
  Without `--platform android` the device was not read and the iOS runner
  on 22087 was stopped. The platform now comes from the device; on iOS the
  port is the one its runner is recorded on, and a device with no recorded
  runner stops nothing.
- A refused touch ("had left the point") on Android says what the runner
  was told to look for after what it found.

### Changed

- **`anchored:` refuses a point off the screen** (`NOT_VISIBLE`) instead of
  touching the nearest edge and reporting success. `dx` and `dy` are
  fractions of the screen's width and height; the guide had shown them as
  pixels.
- iOS `hideKeyboard` that answers `keyboard_did_not_close` names the
  field's return key when it is one it does not press (Go, Search, …), and
  the hint says `pressKey: enter` presses it.

### Added

- **`smix runner up` on a simulator says when a process there keeps
  crashing.** A process that has crashed three times or more inside ten
  minutes within the last hour, and crashed again within the last ten, is
  named on stderr with the count and the times — on a simulator that is a
  system process dying as it starts and being restarted, each time with a
  crash report dialog on this Mac's desktop, which nothing in the runner's
  answers shows. The runner comes up as before; `smix sim crashes <udid>`
  lists the reports. A loop that ended earlier is not repeated here.
- `smix_adb::crash_loops` and `crash_loops_at`: the judgement `smix sim
  crashes` and `runner up` share, over any device's `CrashReport`s.
  `smix_simctl::crash_report::IpsReport::summary` gives a simulator
  report's one-line summary.

## [16.2.0] — 2026-10-14

### Changed

- **Every dependency is on its latest stable release.** Rust (UniFFI
  0.32, rmcp 3, reqwest 0.13, png 0.18 among them), the Android runner and
  SDK (Android Gradle Plugin 9.4, Gradle 9.8, Kotlin 2.4, compileSdk 37,
  current AndroidX), the Swift runner (FlyingFox 0.27) and the JavaScript
  packages (TypeScript 7, Vitest 5). What a reader may need to do:
  - **`smix runner up --platform android` builds the runner with AGP 9.4,
    so the machine needs the Android 37 SDK platform and JDK 17 or later.**
    An app's own build is not affected.
  - The published `smix-sdk` and `smix-probe` still ask an app for
    compileSdk 33 or later and still carry Kotlin 2.0 metadata, as 16.1
    did: AGP 9 would otherwise have written compileSdk 37 into them, and
    Kotlin 2.4 its own metadata version, which older Kotlin compilers
    cannot read.
  - The Swift and Kotlin bindings were regenerated with UniFFI 0.32. The
    types and methods an app calls are unchanged; UniFFI's own low-level
    converters (`lift`, `lower`, `NoPointer`) now pass handles, not
    pointers. The two error enums gained `Equatable`, `Hashable` and
    `LocalizedError`.

### Added

- **`smix sim crashes` reads a simulator.** Every simulator's crash reports
  land in this machine's `~/Library/Logs/DiagnosticReports` (and `Retired/`),
  which is why it used to refuse; but each report names the simulator it ran
  in, so only that one's are listed now — its system processes as well as the
  app. A process that crashed three times or more inside ten minutes is named
  on a line of its own with the count and the times: on a simulator, that is a
  system process dying as it starts, being restarted and dying again, each
  time with a crash report dialog on this Mac's desktop. Processes ended at
  shutdown for not exiting in time are counted apart, not as crashes.

## [16.1.0] — 2026-10-14

### Changed

- **`hideKeyboard` on iOS refuses on a form it cannot put the keyboard
  away from without acting on it.** A form whose only ways out are its
  return key or a button — nothing to drag, nothing that ends editing on
  a touch elsewhere — now answers `keyboard_did_not_close`, naming the
  field that holds focus. Before, it answered `ok: true` while the
  keyboard stayed up or came back a moment later (see Fixed). Submit such
  a form with `pressKey: enter`, or tap its button.
- **`hideKeyboard` on iOS presses only Return or Done.** Before, it
  pressed the first of Return, Done, Continue, Search, Go, Next or Enter
  it found; Go, Search, Continue and Next are the field's submit — on a
  password field Go signs in — so a flow's `hideKeyboard` could submit
  the form. Its last resort, a touch 15% down the screen whatever was
  there, is gone as well.

### Fixed

- **`hideKeyboard` on iOS no longer presses the keyboard's Passwords bar
  or the form's own button, and no longer reports a keyboard that came
  back as put away.** On a sign-in field the keyboard carries a bar above
  its keys that XCUITest's keyboard frame leaves out. Where the form was
  too short to drag, the touch "just above the keyboard" landed on
  Passwords; the keyboard left the tree for about a second, the step
  answered success, the keyboard came back, and the flow's next tap was
  swallowed — every step green, the screen unmoved. The touch now goes to
  the nearest empty spot above the whole keyboard, never on a button,
  field, link or other control (a submit button pinned to the keyboard is
  exactly where "just above" used to land), and the keyboard counts as put
  away only once it is gone and no field holds focus.

### Added

- **A successful `hideKeyboard` on iOS says how.** The runner's answer
  carries `saw: "dismissed by <strategy>"`.

## [16.0.0] — 2026-10-14

### Breaking

- **Rust API: `smix_screen::WindowInfo` has a new field,
  `touchable_rects`.** It lists each rectangle where a window takes
  touches; `touchable` stays the one rectangle around them. A struct
  literal outside the crate needs `touchable_rects: Vec::new()`.

### Fixed

- **A keyboard that takes touches in pieces covers only the pieces.** After
  a stylus stroke in a field, Gboard switches to handwriting: its window
  takes touches on a toolbar beside the field and on a strip at the bottom,
  and a touch between them goes to the app. smix took the rectangle around
  both for where the keyboard takes touches. The host refused a tap on a
  button between the pieces as under the keyboard (`NOT_VISIBLE`), and the
  runner, picking the window a touch goes to by its bounds, judged a tap
  that reached the app as delivered outside every window (`TAP_MISSED`).
  The Android runner now reports each rectangle (`touchableRects` on each
  window in the tree, beside `touchable`), and both judge by them. A host
  talking to an older runner reads `touchable` as before.

- **On a simulator, XCUITest's query log stays out of the app's log.**
  XCUITest logs every query it answers from inside the app whose tree it
  reads, under the subsystem `com.apple.dt.xctest`; on a consumer's app it
  was half of the app's log, and on the fixture 400 of 656 lines over 20
  tree reads. `smix runner up` on a simulator turns that subsystem off
  (`log config --mode level:off`); reads answer the same. The setting stays
  with the simulator; `xcrun simctl spawn <udid> log config --reset
  --subsystem com.apple.dt.xctest` puts it back. When the simulator refuses,
  `runner up` says so in a warning and goes on.

## [15.1.0] — 2026-10-13

### Fixed

- **The Android probe's stillness no longer grows while the app is not
  looking.** `quietMs` counted from the last change to now; the sampler that
  sees changes runs on the app's main thread, so on a starved device the
  number kept growing between samples. It now runs from the last change to
  the last sample, and `/probe` also reports how late the sampler is
  (`sampleLateMs`) and whether a Compose root has an animation or
  recomposition waiting for a frame (`framesPending`).

- **`runner up` in a smix checkout no longer starts another runner when the
  checkout's Android runner does not build.** It said it was building the
  runner from the working tree and, when the build failed, started the
  installed one; it now stops with gradle's error.

- **Waits judge their deadline by when their last look began.** Bringing a
  runner up, waiting for its port forward, for a stopped process to go, for
  an emulator to finish booting or to quit, for the app's window to settle
  and for OCR text all checked the clock either before a look (skipping the
  one that would have seen the change) or after it (ending on a look that
  began in time and came back late). On a loaded device one look takes
  seconds; the waits now end only when a look begun after the deadline
  still says "not yet". `smix_adb::wait::Deadline` is that rule.
- **A shell command the Android runner starts has a time limit.** A batch
  of delete keys or a piece of typed text that hung held its request open
  indefinitely; past ten seconds it is stopped and named in the error.

- **A tap is not sent at a point its target has already left.** The runner
  reads what is under the point just before it touches; it now also knows
  what the host aimed at (`aimedAt` in the request) and, when that is no
  longer there, does not touch and answers 409 `target_gone_before_touch`
  naming what is there instead. The host aims again for up to 5 s and then
  fails with `ELEMENT_NOT_FOUND`, saying the element kept leaving and that
  nothing was touched. A player's "go live" pill that hid itself between
  the aim and the touch used to send the touch to the picture under it. A
  target that leaves after the point was read is still touched: on Android
  that is the time the system takes to deliver the touch to the app (62 ms
  median, 124 ms at most over 200 taps on an emulator); on iOS the runner
  reads the point from a snapshot of the app, so it is that snapshot's
  duration as well (about 360 ms on the fixture). New: `smix_runner_client::TapTarget`,
  `HttpRunnerClient::tap_at_norm_coord_aimed_at`,
  `smix_runner_client::target_gone_before_touch`.

- **A wait for text that never appeared on iOS says why text can be on
  screen and in no tree.** A consumer's toast scheduled its fade-out with
  `UIView.animate(withDuration:delay:)` the moment it appeared, which sets
  its alpha to 0 at once: the card stays on screen for the delay and is
  not accessible all that time. The failure now names that, a view that
  lists its own `accessibilityElements`, and `ocrText:` as the way to wait
  by pixels.

- **`smix record stop` checks that it stopped a movie.** It said
  `stopped:` once the recorder process had ended, about a file that could
  be empty or cut short; it now fails, naming the file, when the file is
  missing, empty or has no `moov` box, and when the recorder did not stop
  cleanly.
- **`smix sim list` on a host without Xcode lists its Android devices.** It
  failed on the missing `xcrun` before reaching them; it now says no iOS
  simulators are listed and why.

- **A flow on a registered iPhone no longer stops before it starts.** The
  run quietened the device's animations first, devicectl has no way to, and
  every flow on a phone failed there unless `--animations` was passed. A
  registered phone's animations are its owner's on iOS as on Android, and
  are left as they are.

- **After `launchApp` on iOS, the next step no longer finds the app "not
  running".** The host launches the app itself, and XCUITest learns of the
  new process on its own time: on a slow machine the app was in front a
  second before XCUITest saw it, and the step after `launchApp` failed with
  `APP_NOT_RUNNING` about an app on screen (a CI corpus run, twice in a
  row). `launchApp` now waits, up to 5 s, until the runner sees the app in
  front, through the new route `POST /app/launched`
  (`HttpRunnerClient::app_launched`), and says so as a warning when it
  does not. An older runner has no such route and the run goes on as
  before.

### Changed

- **A registered phone's own state needs the same opt-in as erasing it.**
  `setClipboard`, `setLocation`, `travel`, `addMedia` and quieting
  animations change things the phone's owner keeps after the test — the
  clipboard reaches their other devices — and on a registered phone they are
  now refused until `smix sim allow-destructive <device>`. Simulators and
  emulators are unchanged. New: `smix_sdk::user_state::UserStateGuard`.
- **`SmixRunnerCore.SmixRunnerServer.TapAtCoordHandler` takes the aimed-at
  target and returns whether it was gone.** Only a runner constructs this
  server.
- **An Android look asks one question fewer.** Once the app's probe has
  answered, a look reads its tree and the rest of the screen at once
  without first asking whether it is there, and the runner reads the
  other windows after emptying the accessibility cache once rather than
  refreshing every node (API 34 and later). On the fixture,
  `neverVisible` over a 1.1 s span looked 110–114 times (49–53 before),
  longest gap 20–30 ms (37–39); on an emulator stopped 85% of the time,
  longest gap 195–223 ms (225–409).
- **`ProbeStatus::idle` now has a value.** `HttpRunnerClient::probe_status`
  reads it from the probe's report through the new
  `smix_runner_client::settled`: settled when the tree has held still for
  300 ms, the sampler is on time and nothing waits for a frame. A probe
  older than this release leaves it `None`, as before.

## [15.0.1] — 2026-10-13

### Fixed

- **Two more Android taps the app answered are no longer reported
  `TAP_MISSED`.** With 15.0.0, a consumer's suite still had three:
  - a full-size `AndroidView` drawn over another (a player's chrome over its
    picture) was read as taking the touch. Compose shares a touch on a
    hosted View with what is drawn under it; the probe no longer counts
    pointer input that shares as taking one, and the Views inside decide;
  - a Compose node whose semantics offer a click, with no gesture of its own,
    was read as taking the touch. A polygon zone editor puts such a box on
    each zone's bounding rectangle over a gesture layer that picks the zone
    by its polygon, and the tap was given to the overlapping box drawn on
    top. A Compose node now takes a touch only when it has pointer input —
    `clickable`, `toggleable`, `selectable`, `draggable`, `scrollable` and
    `pointerInput` all give it one — and where nothing under the point takes
    it, every layer there is listed as one the touch went through.

  Both need the probe from this release.

## [15.0.0] — 2026-10-12

### Breaking

- **Rust API: `smix_runner_wire::TapAtCoordResult` has a new field,
  `uncertain`.** It carries the runner's reason when it could not be sure
  where a touch went. A struct literal outside the crate needs the field or
  `..Default::default()`.

### Fixed

- **An Android tap is judged to land where the toolkit sends the touch.**
  A consumer's suite on 14.2.0 had five taps the app answered reported
  `TAP_MISSED`. Read from their screens the moment before, the judgement
  had gone wrong four ways, each now read the way Android dispatches a
  touch:
  - a Compose child is reached wherever it is placed, not only inside its
    parent: a sheet's panel sits below the short container that holds it,
    and only the scrim was found;
  - a Compose node with a pointer-input modifier takes the touch though its
    semantics carry no action: a polygon handle that drags was passed
    through to the zone under it (named as a limitation in 14.1.1);
  - a View hosted in Compose takes a touch only when it is clickable,
    scrolls, or decides in code of its own; a full-size View that is none of
    these lets it through, as it did to a player's "GO LIVE";
  - the layers a touch went through on its way are listed with where it
    stopped, so a label inside a card is under the point when the card opens.

  A View whose own code decides (it overrides `onTouchEvent`, or carries a
  touch listener) cannot be read from outside. When the judgement had to
  take one to keep the touch over something under it, a tap that does not
  find its target there is reported as not confirmable, with that View
  named, rather than as a miss. The probe reports how each node handles a
  touch; the first point holds with an older probe, the rest need this
  one.

## [14.2.0] — 2026-10-12

### Fixed

- **A control in a list row below the screen is off screen, on iOS 27.**
  UIKit lists every row of a table or collection view to accessibility,
  and iOS 27 gives the controls inside an off-screen row a frame that is
  not theirs — the list's origin, a copy of the first visible row's frame
  — while the row's cell keeps its own. smix took that frame: the control
  read as on screen over the first row, `scrollUntilVisible` stopped
  without scrolling, a swipe over it opened the first row's actions, and
  `tapOn` landed on the first row and reported success. A control that
  does not touch its off-screen cell now takes the cell's frame, in the
  tree, in what a tap reports it landed inside, and in the runner's
  on-screen check. Rows on screen are left as they are, swipe actions
  held past the screen's edge included.
- **A miss on an element the tree holds off screen says so.** It said
  "matched 0 nodes in the current a11y tree; check selector", sending the
  reader to rename something that was there; it now says how many nodes
  matched off screen, where the first one is, and to scroll to it.
- **A `launchApp` inside a block launches the flow's app.** A bare
  `launchApp` inside `runFlow: { commands }`, `repeat`, `retry` or
  `neverVisible` was left without an app id — only top-level steps were
  given the flow's `appId:` or resolved `app:` — and reached the device as
  `simctl launch <udid> ""`, failing with `The request to open "" failed`.
  Every depth is filled now. A subflow file run through `runFlow: file:`
  whose header names its app with `app:` is resolved with the same
  `--apps-config` as the top-level flow. A `launchApp` that still has no
  app id is refused before anything is sent to the device, saying why.

## [14.1.1] — 2026-10-12

### Fixed

- **A tap under a Compose layer that does nothing with a touch is judged to
  land on what is below it.** A consumer's player draws its detection boxes
  in a full-size layer composed after the "GO LIVE" pill; the tap went back
  to live and was reported `TAP_MISSED`, "inside id=box-detection". The
  judgement took the later of two overlapping siblings as the one a touch
  goes to; Compose gives it to the topmost node that acts on it, and the
  boxes act on nothing. A layer that does take touches — a clickable scrim —
  still stands over what is below it. A Compose node that handles gestures
  without any semantics action is not recognised as taking the touch.
- **The probe no longer answers a busy main thread with an old reading.**
  14.1.0 answered a read its main thread did not take within 250 ms with
  the last reading made there, however old; on a screen that never stops
  changing that could be a screen from seconds before. It now gives that
  reading only when the screen has not changed since it was taken, and the
  tree a tap is judged from is always read afresh, waiting up to three
  seconds for the main thread. A read whose wait ends with a layout still
  pending is declined rather than taken half-placed. Apps should build with
  this release's probe.

## [14.1.0] — 2026-10-11

Apps built with the 14.0 probe should move to this one: the probe change
below takes effect only once an app carries it.

### Fixed

- **The probe reads an Android app's screen on the app's main thread.** It
  walked Compose's tree from the binder thread the question arrived on, and
  could meet a layout pass half done. A consumer's walkthrough `tapOn`
  advanced the walkthrough and was reported `TAP_MISSED`, two runs in
  sixteen: the tree read to judge where the touch would land held the
  screen's outer containers and a video player and none of the content the
  button was in. On a screen that rebuilds part of itself every frame,
  about half of such reads came back incomplete, and one run of them
  crashed the app inside `LayoutNode.remeasure`. Every read now runs on the
  main thread, after any pending layout. When the main thread is busy, the
  probe answers within 250 ms with the last screen it read there; a busy
  main thread is not drawing, so that is still the screen on display.
- **`back` on a loaded Android emulator no longer fails on a screen it could
  not see.** A screen opened just before `back` was listed for about three
  seconds with nothing readable in it, and `back` pressed the key against a
  picture of the status bar alone, then answered `couldNotSee`. It now waits
  until every app window on screen can be read, for up to six seconds,
  before the key goes in.
- **iOS `runner down` no longer stops a runner on a simulator another
  process is driving.** It found the runner by port and stopped it, ending
  the `smix run`, MCP session or SDK program driving that simulator. It now
  refuses and prints the driver's command line, as the Android path has
  done since 10.0; `--take-over` stops it deliberately. `smix down` names
  such a runner and leaves it; `runner cycle` still restarts it, for whoever
  is driving it.
- **`runner up` says why the app stopped at launch.** When the app crashes
  before the runner can drive it, the error now starts with what the
  newest crash report for that app says: the exception and the function it
  was thrown in, with the report's path. An app that iOS 27 stops for still
  making its window in the app delegate is named as such, with what iOS 27
  wants instead.

## [14.0.0] — 2026-10-10

A major release because a public Rust enum gained variants (below); flows,
the CLI and the SDKs keep working. What answers differently is in
[docs/migrating-to-14.md](docs/migrating-to-14.md).

### Breaking

- **Rust API: `smix_adb::AdbError` has three new variants and is
  `#[non_exhaustive]`.** `CannotStart` (the adb in use does not start),
  `TimedOut` (an adb command did not return within its limit) and `NoSdk`
  (no Android SDK anywhere smix looks). Code outside the crate matching
  `AdbError` needs a wildcard arm, and a variant added later is not a
  breaking change.

### Fixed

- **The 13.1 probe could crash the app it was built into.** Asking which
  windows are the app's had a ViewGroup list its children for accessibility
  on a binder thread, into a scratch list the window shares with the main
  thread; when the main thread was answering the accessibility service at
  the same moment, the app died with an `IndexOutOfBoundsException` inside
  `ViewGroup` — once in fifteen cold starts of a Compose screen hosting a
  View, under the reads a run makes. The window ids are now read without
  populating anything. Apps built with the 13.1 probe should move to this
  one.
- **A page an Android app paints over another hides it.** An app that pushes
  each page as a full-screen dialog with an opaque background keeps the page
  below laid out, and the probe reported it: `assertNotVisible` on it
  failed, a tap on a list row went to the row of the covered list, and a
  wait for the page below passed with another page in front. Nodes lying
  wholly inside an opaque window above them are now left out.
- **The window in front is the topmost one that takes every touch.** smix
  took whichever of the app's windows every other one contained for the
  dialog in front. A sheet smaller than the pages around it was taken for
  it while a full-screen page stood over it, and the page on top vanished
  from the tree; a Compose activity's root is as small as its content, so a
  dialog page over one was dropped instead. The probe now says which
  windows take every touch, and the topmost of them hides what stands below.
  An app built with an older probe is judged as before.
- **smix runs the Android SDK's own adb, and says when an adb cannot
  start.** adb used to be the first one on `PATH`. On a Mac driven over ssh
  that was Homebrew's, which carries `com.apple.quarantine`; its first
  launch waited for a Gatekeeper answer nobody was there to give, and a run
  waited 26 minutes on its first flow. adb now comes from `ANDROID_HOME`,
  `ANDROID_SDK_ROOT` or the SDK's default location before `PATH`; whether it
  starts is asked once, with a time limit, and a quarantined binary is named
  with the way out; the adb commands a flow sends carry a time limit.
  `smix doctor` says which adb is in use and which rule found it.
- **The Android runner is built without `ANDROID_HOME` set.** smix passes the
  SDK it found to gradle; with none anywhere, it says where it looked
  instead of a caller seeing only that `runner up` failed.
- **Three refusals read without a hole of spaces in the middle**, where a
  wrapped message had lost its line join.

### Added

- **The single-shot verbs take `--platform`** — `tap`, `find`, `wait-for`,
  `fill`, `press-key`, `scroll`, `swipe`, `hide-keyboard`, `tree`,
  `run-script` — for a device this machine has not registered, as
  `smix run --platform` already did.
- **A run whose app carries another release's probe says so once.** The
  probe is built into the app and stays the release the app was built with;
  its fixes reach a run only once the app depends on the new
  `jp.golia.smix:smix-probe` and is rebuilt.
- **Running smix on another Mac over ssh** is described in the CLI guide.

## [13.1.0] — 2026-10-10

### Fixed

- **A look at a busy Android app does not wait for it.** A flow reads a
  probe-carrying app through two trees side by side: the probe's, and the
  accessibility tree with the app's own windows left hollow. The hollow
  read still fetched each app window's root to learn whose it was, and a
  root is answered by the app's main thread, so every look waited for the
  app to be idle — 3.5 s on the fixture with its main thread held, about
  six seconds a look on a consumer's screen that copies video frames. The
  probe now names its windows by the id the accessibility service knows
  them by, and those windows are reported from the window alone: 20 ms on
  the same screen. An app built with an older probe is read as before;
  rebuild it with this version's probe to get the difference.
- **`runner up` on Android does not offer `--force` for a window in front
  of the app.** Replacing the runner cannot move the window; the refusal
  now says only what is in front and how to clear it. The platform's
  focused-window title for an overlay starts with its window type
  (`Sys2038:`), which was taken for part of the package name.
- **`runner up` on Android says when the system gave up starting the
  runner's process.** On a heavily loaded machine the activity manager can
  kill a process that did not attach in time, and the failure showed only
  `failed to attach` in a log tail.

## [13.0.0] — 2026-10-10

A major release because a public Rust enum gained a variant (below); flows,
the CLI and the SDKs keep working. What answers differently is in
[docs/migrating-to-13.md](docs/migrating-to-13.md).

### Breaking

- **Rust API: `smix_capsule::android_foreground::Step` has a new variant,
  `Covered`, and is `#[non_exhaustive]`.** It is what `runner up` decides
  when a window of another package holds the focus in front of an app that
  cannot be read. Code outside the crate matching `Step` needs a wildcard
  arm, and a variant added later is not a breaking change.
- **A run leaves a physical Android device's animation settings as they
  are.** It used to set them to zero and never put them back. The run says
  so in one line; flows on a phone run with the phone's own settings.
- **A `SMIX_RUNNER_UP_TIMEOUT_SECS` that is not a whole number of seconds is
  refused.** It used to be ignored in silence, so a caller waited the
  default believing they had changed it. It now applies on Android too.

### Fixed

- **A view set GONE or INVISIBLE is not on screen.** The Android probe
  walked Views without reading their visibility and took the size a View
  last had for the size it has. A `LinearLayout` never lays out a GONE
  child again, so a status line hidden after it showed kept its size and
  text, and `assertNotVisible` on it waited out its timeout and failed. A
  parent that lays out every child by hand gives a GONE empty-state layer
  the whole list, and a tap on a row under it was reported as `TAP_MISSED`
  on an unnamed element while the row took the touch. The accessibility
  reader also leaves out a node whose view has gone.
- **A scroll that runs out of time says what the time went on.**
  `scrollUntilVisible` compared a target with where it had been before the
  swipe that brought it in. When one look at the screen took longer than
  two seconds, which a loaded machine reaches, the first sighting after a
  swipe was always judged still moving, and a failure at the limit said
  the target had been "still moving on every look". Only looks taken since
  the last swipe are compared now, and the failure gives the time spent,
  the number of looks and how long each took.
- **Reading an Android probe's tree does not wait for the app to be idle.**
  The probe routes read every window to work out which app to ask even
  when the request named it, and an app window is answered by that app's
  main thread. A flow names its app on every request; on a screen whose
  main thread is busy, each read of the probe's tree waited seconds for a
  tree the probe served in milliseconds.
- **`runner up` on Android names what is in front of the app.** A window
  of another package holding the focus — a password manager's save prompt,
  a keyboard's stylus introduction — left no readable app window, and
  `runner up` waited out its settle and then blamed a crashed
  instrumentation. It now reports the package and the platform's focused
  window after three seconds, and lists every window including those
  whose contents cannot be read. It does not dismiss the window.
- **`runner up` on Android stops once the instrumentation has ended.** An
  instrumentation that exited before `/health` answered was waited on for
  the whole 180 s; `runner up` now fails as soon as it exits and names a
  UiAutomation connection another client already holds.
  `SMIX_RUNNER_UP_TIMEOUT_SECS` now applies on Android, and on both
  platforms a value that is not a whole number of seconds is refused
  rather than ignored.
- **A text input that did not land says where the focus went.** When
  another app's window took the input focus while a field was typed into,
  `text_did_not_land` and `focus_left` now name the package holding it.
- **A run puts an Android emulator's animation scales back.** `smix run`
  zeroes `window_animation_scale`, `transition_animation_scale` and
  `animator_duration_scale` before its first step and nothing ever put
  them back, so an app that reads `animator_duration_scale == 0` as the
  reduce-motion preference stayed in reduced motion on the emulator after
  one run. The scales are now put back to exactly what they were when the
  run ends — after a failed flow and after Ctrl-C too — and a scale the
  emulator never had is deleted rather than set to `1`, which it never
  was. What they were is recorded on the machine, per device, with every
  run holding the change; concurrent runs on one emulator restore once,
  when the last of them leaves, and a run killed before it could restore
  is made good by the next run on that emulator, which takes the recorded
  originals over the zeros it finds. A physical Android device is no
  longer written at all: its settings are its owner's, and the run says
  it is leaving them as they are. `--animations` is unchanged.
  `DeviceControl::set_animations_quiet(_, false)` on Android now restores
  the recorded originals instead of writing `1`.

## [12.1.0] — 2026-10-02

### Fixed

- **`hideKeyboard` on iOS closes a keyboard that is still on its way in.**
  12.0.0 let `hideKeyboard` succeed when the keyboard was below the screen,
  and took one look to decide that. Right after typing, a simulator that
  minimizes its keyboard holds it still below the screen for about a second
  and then shows it in one step, so a `hideKeyboard` straight after
  `inputText` answered "minimized" without trying anything and the keyboard
  came up and stayed. A keyboard below the screen now counts as minimized
  only after it has kept the same frame for 2.5 seconds; one that comes up
  meanwhile is dismissed as before. The step can take up to 4 seconds longer
  when the keyboard really is minimized.
- **An iOS tap at an element covered by a page sheet is refused.** A page
  sheet is not an alert, dialog or sheet element to XCUITest: it is a
  second container the window draws after the content it covers, and smix
  only refused taps under those three types. A `tapOn` aimed at a row under
  the sheet sent the touch, which landed on whatever the sheet drew at that
  point, and the step succeeded. An element whose centre lies under a layer
  the window draws after it is now marked not hittable in the tree, and a
  tap at it fails with `NOT_VISIBLE` and touches nothing — unless XCUITest,
  asked about that element by its identifier, says a touch there reaches
  it, which is how a layer that lets touches through is told apart.

### Added

- **Runner route `POST /hittable`** and
  `smix_runner_client::HttpRunnerClient::element_hittable`: whether XCUITest
  says a touch at the element with a given identifier would reach it.
  Nothing is touched.

## [12.0.0] — 2026-09-30

A major release for two changes to the Rust API (below); flows, the CLI and
the SDKs keep working. What answers differently, and what the Rust change
asks of a caller, is in [docs/migrating-to-12.md](docs/migrating-to-12.md).

### Breaking

- **Rust API: `route_limits::Route` has a new public field, `android_looks`,
  and `Route` and `Longest` are `#[non_exhaustive]`.** The field is how many
  polls a route's Android handler can reach, each adding one look to the
  time the host waits. The table is this crate's own: code outside it can
  no longer build a `Route` with a struct literal or match `Longest`
  exhaustively, so a field or variant added later is not a breaking change.
  Read a route's wait with `route_wait` / `wait_for_request`.
- **Rust API: `smix_adapter_maestro::Step::Back` is `Step::Back(BlockOptions)`**,
  carrying the `label:` and `optional:` a flow can now give it.
- **A `back` that did not go back fails with `TIMEOUT`.** It was
  `DRIVER_ERROR` for every refusal. `TIMEOUT` is the key going in and the
  screen reading the same for the whole wait; `DRIVER_ERROR` stays for a
  back smix could not read. The runner's own word and readings are in the
  message.

### Fixed

- **The Android probe reads the screen in front.** An app that carries the
  smix probe and had a Compose activity stopped behind the one in front —
  a screen the user had left — was read as that screen: the probe took every
  Compose root whose window was still attached, and a stopped activity's
  window stays attached. `tapOn` then looked for the front screen's
  elements in the one behind it. Only roots that are shown are read now.
- **The Android runner survives the app it reads dying.** The runner asked
  the app's probe through a stable provider reference, and Android kills
  every holder of a stable reference when the provider's process dies. A
  `stopApp` that landed while the runner was reading the probe — most often
  right as `launchApp` started the app again — took the runner down with
  it (`depends on provider … in dying proc`), and every later step found no
  runner. The probe is now asked over an unstable connection released after
  each call; a death mid-call reads as "the probe did not answer".
- **An Android `back` inside one Compose activity is seen.** A detail drawn
  over a list in the same activity closed, and `back` answered `gaveUp`:
  the runner's quick readings end at the view that hosts Compose, so every
  Compose window reads the same there, open detail or not. When they see no
  change by the deadline, a whole-tree reading of the app's windows before
  the key and one after decide; a tree that would not hold still before the
  key cannot decide either way and answers `couldNotSee`. A back the app
  swallows still answers `gaveUp`.
- **An Android `back` that ran out of route time says it did not look.**
  It answered `gaveUp` — "the screen never changed" — from no look at all.
- **An Android tap on a Compose node that hosts a View is judged a hit.**
  The probe hung every `AndroidView`'s View off the root, after all the
  Compose nodes, so the tap's verdict took the View as drawn over
  everything: a tap on a card whose face is a video player, and a tap on a
  button Compose draws over the player, were both reported as landing on
  the player and failed as `TAP_MISSED` while the app did what they asked.
  A hosted View now sits under the Compose node that holds it, beneath that
  node's own children. Needs the probe from this release.
- **`scrollUntilVisible` stops on a target taller than a swipe's glide.**
  A swipe leaves a list gliding, and the scroll judged the target on the
  first look after it — mid-glide, where a card on its way in reads as
  short of the mark. The next swipe went out on top of the glide and
  carried the card from partly below the screen to partly above it, past
  every position where it was wholly in view: a 379-point card on an
  874-point screen was never stopped on in 36 swipes, with or without
  `centerElement`. After each swipe the scroll now waits for two looks
  that agree on where everything is (up to 2 s, so a screen that never
  stops moving can still be scrolled) before it judges.
- **`hideKeyboard` on iOS succeeds when the keyboard is below the screen.**
  A simulator that minimizes its keyboard keeps one in the tree, below the
  display, while a field has focus. `hideKeyboard` counted it as up, tapped
  keys nobody could reach, and failed with `keyboard_did_not_close`. A
  keyboard none of which is on screen covers nothing, so the step succeeds
  and says the keyboard is minimized and which field keeps focus; a
  strategy that leaves the keyboard below the screen counts as having
  dismissed it.
- **The Swift package builds `SmixIndigoHID` again.** Since 10.1.0 the
  target imported `SmixDeveloperDir`, which the package manifest consumers
  resolve never declared, so a consumer depending on the `SmixIndigoHID`
  product could not compile it. The manifest declares it now.
- **`back: { optional: true }` is applied.** The mapping after `back` was
  accepted and ignored. `label:` and `optional:` are read as maestro reads
  them, and an optional back that did not go back is reported as skipped.
- **The capsule guard asks Device Hub the right question on Xcode 27.**
  Device Hub shows only the simulator selected in it, and shows that one
  again the moment it boots — so booting the simulator Device Hub is
  showing puts it on screen. The guard used to count Device Hub's windows
  through System Events, which always answered zero: `DeviceHub.app`
  starts through a trampoline that exits, and System Events holds its dead
  pid. It now finds Device Hub by its real pid, reads its on-screen windows
  (no permission needed), and with the Accessibility permission reads
  which simulator it shows. Showing this one, or unable to tell, makes the
  capsule soft and says why; `--require-hard` refuses instead. Another
  simulator shown in Device Hub leaves the capsule hard.
- **Settings that are not set read as not set on iOS 27.** `defaults` in
  the iOS 27 runtime (and macOS 27) words a missing key as `Could not find
  key 'K' in domain 'D'.` and a missing domain as `Domain 'D' not found.`;
  smix recognised only the older `does not exist`, so reading Reduce Motion,
  keyboard minimisation or the locale, and deleting a user default, failed
  where the answer was "not set". Both wordings are recognised.
- **`smix-mcp` keeps stray output off the JSON-RPC channel.** `smix_release`
  runs `runner down`, which printed `runner down: port N closed` on stdout —
  the MCP channel. The client could not parse it and the server then died
  on a broken pipe. The server now gives the channel a descriptor of its
  own and sends descriptor 1 to stderr, so no library print can reach it.
- **A launch through devicectl reads the pid from its JSON.** Xcode 27's
  `devicectl device process launch` prints no `pid:` (measured against a
  simulator), so smix reported 0; it now asks for `--json-output` and reads
  `result.process.processIdentifier`, and still reads the prose an older
  devicectl prints.
- **`capsule up` prints a stream address that exists.** It printed
  `/live=<server>/live/<udid>`, a path the capture server does not have;
  it now prints `stream=<server>/streams/<udid>/index.m3u8`, the HLS
  playlist the server serves.
- **A fill on Android keeps its first characters when the keyboard has
  only just started.** With Gboard freshly started (API 36, google_apis) the
  first key events of a fill were lost — `cold1-first` arrived as
  `old1-first` — and the fill failed as "characters missing from the
  middle". Two changes: clearing a field that is already empty no longer
  sets its text, which made the keyboard restart its input session right
  before typing (the loss went from 2 in 5 to 0 in 5 with that alone); and
  a chunk whose end landed without its start is repaired by deleting what
  landed and typing the chunk again, the way a dropped end already was.
  With the keyboard stopped before every fill, 7 of 8 fills now land whole
  where 0 of 8 did; the eighth ran out of the time the host allows and
  says so, with what the field holds.
- **A runner's error reaches the caller whole.** The host cut every error
  body at 200 characters, and a runner's explanation puts what happened
  last: "The field held … and holds …" arrived as "The field he". A body
  the runner wrote as `{"error", "message"}` is kept whole; anything else
  is still cut.
- **`smix tree` on iOS no longer prints the Android note** about Compose
  dialogs and `smix-probe`, which has no meaning there.
- **`smix sim boot emulator-5554` no longer starts whichever AVD it
  reaches first.** An emulator serial names a console port, and every AVD
  that has run on that port was registered at the same serial. With the
  emulator off, `sim boot` took the AVD from the first registry row it
  found for that string — which could be another project's AVD registered
  under an alias spelled like the serial — and started it. A serial now
  names the AVD only when every row registered at that port agrees on
  one; otherwise `sim boot` refuses and lists each alias with its AVD, so
  the caller boots the one they mean by alias. Booting by alias is
  unchanged.
- **An Android `back` that could not read the app's window says so.** When
  the app's window gave no content for the whole wait — measured on a
  loaded API 36 emulator with a Compose screen — and only the status bar
  could be compared, `back` answered `gaveUp`, "the screen did not
  change", about a screen it had not seen. It now answers `couldNotSee`.
- **An Android `back` sent right after a step that navigates is judged
  against the screen that step arrived at.** The runner read the screen
  once before the key and answered by whether it changed afterwards. When
  the previous step's navigation was still landing, that one reading was
  of the transition — the system bars and no window of the app — the
  app's window arrived while the key was being watched, and a key the app
  swallowed was answered `ok: true`, `settledBy: screenChanged`. The
  runner now waits, up to 1.5 s, for the screen to read the same for
  0.3 s before the key goes in; a screen that never holds still is
  answered `couldNotSee`, not guessed at. The host waits correspondingly
  longer for `/back` on Android, and `saw` counts the looks taken before
  the key (`beforeLooks`).
- **An iOS tap lands where it was aimed in both landscapes.** A touch is
  delivered in the device's space, and the runner turned the point it
  aimed at by reading the app's frame — which says the app is wide, not
  which way it was turned. In one of the two landscapes every tap went to
  the opposite corner of the screen: aimed at (214,56) in an 874x402 app
  turned landscapeLeft, the touch arrived at (660,346), and the step
  reported success. The runner now reads the app's own interface
  orientation (and the device's when the app's cannot be read), so taps,
  swipes and presses by id land in portrait and in either landscape,
  including on a screen that supports one landscape while the device is
  held the other way. `/coordinate-space`'s `eventRecordOrientation`
  stays `portrait`: it names the orientation the event is stamped with,
  which is not what turns the point.
- **`hideKeyboard` on iOS closes the keyboard on a form that only lets a
  drag take it down, and no longer types into the field while it tries.**
  On a SwiftUI `ScrollView` with `.scrollDismissesKeyboard(.interactively)`
  whose email field's return key is Next, a touch outside the keyboard does
  nothing and return moves focus, so every strategy ran and the step failed
  with `keyboard_did_not_close`. The last of them swiped down on the
  keyboard itself, which the keyboard reads as slide typing: on an empty
  field it typed `gu` and left the keyboard up. That swipe is gone. A new
  strategy, `drag-into-keyboard`, drags the focused field's scroll view from
  just above the keyboard into the keyboard's upper half, before the two
  touches (on a form a touch can land on the other field). It runs only when
  a scroll view holds the field, and it stops short of the pull that
  refreshes a list at its top. The answer's `tried` list names it.

- **A keyboard wait that runs out no longer blames the keyboard
  minimization setting.** 11.0.0 said that with
  `com.apple.keyboard.preferences AutomaticMinimizationEnabled` on "a
  focused field shows no keyboard and this wait cannot succeed". With it on,
  one iOS 27 simulator showed the keyboard for a focused field — after
  relaunching the app and after rebooting — and another (24A434) kept it
  below the screen, so the sentence could put a timeout with another cause
  on the setting. The failure still mentions
  the setting when it is on, and how to delete it, as a fact about the
  simulator rather than as the reason; the timeout is reported as before.
- **An Android route that polls answers before the host stops waiting.**
  A poll gives up only after a look begun past its budget still says "not
  yet", and on a loaded emulator one look has taken seconds, so a route
  could keep working after the host had given up and reported a step that
  "may have acted" — `clearText` on an emulator under load did. The host now
  waits one look (4 s) longer past each poll a route makes. The routes that
  poll — `/clear-text`, `/hide-keyboard`, `/back`, `/tap-by-id`,
  `/foreground`, `/set-orientation` — keep to that same limit themselves:
  no step starts once it is spent, and the delete keys `clearText` sends go
  in batches so each batch is one such step. A `clearText` that ran out
  answers `route_limit_spent` with the step it stopped before and how long
  each step took, where it used to time out with nothing. `inputText` no
  longer starts typing a piece of the text whose read-back no longer fits in
  its budget.
- **A `clearText` that fails says why.** The runner's reason — the field
  kept text, no field had focus, the route ran out of time — reaches the
  error instead of a bare "refused".

### Added

- The Android runner logs one line per request to the device log, tag
  `smix-route`: the route, its HTTP status, how long it took, and for a
  route with a time limit, the limit and each step's time
  (`adb logcat -s smix-route`).

## [11.0.0] — 2026-09-28

Most flows need no change. Five things can make one behave differently:
an unread key in `runFlow:` / `repeat:` / `when:` / `while:` / a selector
map / `assertScreenshot` / `takeScreenshot` is now a parse error,
`scrollUntilVisible` stops when the target is wholly visible rather than
merely overlapping, an Android step whose touch silently failed now fails
where it happens, `when: { visible: }` / `notVisible:` fail when the
runner could not answer instead of reading that as the element being
absent, and `pressKey: lock / volumeUp / volumeDown` fails on iOS by name
rather than being skipped. If you call the Rust crates, several signatures
moved and `Step` is now `#[non_exhaustive]`.
[Migrating to smix 11.0](docs/migrating-to-11.md) is short, and
`smix run --check <flow>` names anything in a flow that has to change.

### Breaking

- **Breaking (Rust API): `LaunchAppOptions.permissions`,
  `App::set_permission` and `App::set_permissions` take the
  cross-platform `Permission`, not the iOS `SimctlPermission`.** The
  whole path from the yaml key to the backend was typed as the iOS
  enum, so `storage` — implemented and tested in the Android backend —
  could not be named from a flow on either platform. `launchApp:
  { permissions: { storage: allow } }` now reaches
  `WRITE_EXTERNAL_STORAGE`. A name with no counterpart on the device in
  front of you is a no-op there, as it always was for the others;
  `Permission::from_simctl` is gone with its last caller.

- **Breaking (Rust API): `Step::Repeat` carries `times` / `while_` /
  `while_expr` and `Step::RunScript` carries `when` / `env` / `opts`;
  `RepeatMode` is gone.** The mode enum encoded the either-or this
  release removes.

- **A key smix does not act on is a parse error in `runFlow:`, `repeat:`,
  `when:`, `while:` and selector maps.** Before, such a key was dropped
  without a word, and the most common case was a condition:
  `when: { platform: Android }` read as no condition at all, so the block
  ran on iOS too. A misspelt key (`platfrom:`), `when.optional` (which
  maestro accepts and never applies) and a selector's unquoted `true:` or
  numeric key now stop the flow at parse time, naming the key and the
  keys that are read there. A `when:` with nothing to check (`{}`, or only
  `label`) is refused as well.

- **Rust API: the scroll surface moved.** `Driver::scroll` is gone,
  replaced by `smix_driver::scroll_until(driver, selector, direction,
  &ScrollUntil)`; `Driver` gains `confirm_on_screen`. `App::scroll` and
  `AppLike::scroll` take a `&ScrollUntil`, and `Step::ScrollUntilVisible`
  carries `until` and `opts`.

- **Rust API: `Step::RunFlowConditional`, `Step::RunFlowInline` and
  `Step::Repeat` changed shape.** The two runFlow variants carry
  `when: Option<FlowCondition>`, `env` and `opts: BlockOptions` in place of
  `when_visible` / `when_not_visible`; `Repeat` carries `opts`. `AppLike`
  has a new required method, `platform()`. `RepeatMode` went through
  `WhileCondition(Box<FlowCondition>)` during this line and is gone in
  the released shape — see the `Step::Repeat` entry above for what
  replaced it.

- **Rust API: `smix_adapter_maestro::Step` is `#[non_exhaustive]`, and has
  two new variants, `RememberBounds` and `AssertBoundsUnchanged`.** Outside
  this crate a `match` on `Step` needs a `_` arm now; in exchange, the next
  verb added is not a breaking change for you. The attribute is itself a
  major change, so it came in a release that was major anyway.
- **`assertScreenshot` and `takeScreenshot` refuse keys they do not read.**
  maestro's `cropOn` and `thresholdPercentage` were walked past without a
  word — a `cropOn` flow compared the whole frame here and passed. They are
  carried out now (see Added); `label` and `optional`, and on
  `takeScreenshot` any key but `path` / `name` / `annotate` / `cropOn`, are
  refused by name.
- **Rust API: `App::assert_screenshot`, `AppLike::assert_screenshot` and
  `assert_screenshot_inner` take one `ScreenshotCheck`** — baseline, how to
  compare (`ScreenshotCompare::Hash { max_hamming }` or `::Pixels {
  min_match_percent }`), masks and an optional `CropTo` — instead of three
  positional arguments. `AssertScreenshotOutcome` gains `MatchedPixels {
  percent }` and is no longer `Eq`. `Step::AssertScreenshot` carries a
  `ScreenshotThreshold` and `crop_on`; `Step::TakeScreenshot` a `crop_on`.
  `AppLike` and `Driver` gain a required `pixels_per_point`, and
  `MaskRegion` is now the SDK's `ScreenMask` under its old name.
- **Rust API: `KeyName` has a new variant, `Back`; `Step::PressKey` holds a
  `KeyName`, not a `String`; `RunError::UnknownKey` is gone.** A key name is
  read when the flow is, so an unknown one is a parse error (exit 2), no
  longer a runtime one (exit 4). `smix_cli::act::parse_key_name` is gone:
  `KeyName::from_name` is the one reader.
- **Rust API: `HttpRunnerClient::double_tap` and `long_press` are gone, and
  the iOS runner no longer serves `/double-tap` or `/long-press`.** Both
  gestures are `/tap-at-norm-coord` now (below). `TapAtCoordResult` gains
  the three held-touch bounds and `press()`.

- **Rust API: `smix_capsule::runner_android::up_with` and `up_with_takeover`
  are gone; `up_with_options(root, serial, port, &UpOptions)` takes their
  place.** Adding the app under test and whether to relaunch it would have
  made eight positional arguments. `parse_resumed_package` is gone too:
  it was a second reader of what is in front, with the opposite rule to
  `smix_adb::parse_resumed_activity`, and the two are one now.
  `parse_resolved_activity` moved from `smix-sdk` to `smix-adb`; the old
  path still re-exports it.

- **Rust API: `smix_lease::Resource` has a new variant, `Emulator { avd,
  console_log }`, and `smix_adb::AdbClient::start_emulator_on` takes the
  path to write the emulator's console to.** A `match` over `Resource`
  needs an arm for it (it names a device and opens nothing, so teardown
  has nothing to close); a caller of `start_emulator_on` passes a path.

- **Rust API: `A11yNode` has two more fields, `window` and
  `unreadable_windows`; `FailureInit` and `ExpectationFailure` have
  `visible_total`, `windows` and `unreadable_windows`.** A struct literal
  of any of them needs the new fields (`None` / empty); `FailureInit`
  built with `..Default::default()` needs nothing. Build a failure's
  screen with `FailureInit::with_screen(smix_screen::screen_facts(&tree,
  10))`, or `with_screen_from(&earlier)` when restating another failure.

- **Rust API: `tap_landed_within` takes a `ChainCoverage`, and
  `TapAtCoordResult` has `complete`.** Whether a chain lists every
  element under the point decides what an unnamed target's absence
  means. `smix_driver::landing_outcome` is the one judgement both
  platforms use. `HttpRunnerClient::double_tap_at_norm_coord` and
  `long_press_at_norm_coord` return the `TapAtCoordResult` the runner
  answered with.
- **Rust API: the iOS runner's record is the device's lease.**
  `smix_lease::Resource::Runner` has two more fields, `bundle` and `log`
  (both optional; rows written before them still read).
  `smix_capsule::runner::down` and `down_including_unrecorded` take a port
  and no workspace root; `supervise` takes the port it watches;
  `up_on_with` and `BringUpAttempter::attempt` take the ledger;
  `decide_already_serving` takes the checkout's old record as evidence, and
  `AlreadyServing::Recover` carries the runner it is about.
  `RunnerState::log` is an `Option`. `runner_state::{read, write, clear,
  Platform}` are gone; `runner_state::find` and `legacy_evidence` replace
  them.
- **Rust API: cleanup no longer takes a workspace root.**
  `smix_lease::CleanupExecutor::execute`, `smix_capsule::reconcile::execute`,
  `smix_sdk::leased::Leased::acquire` and `App::hold_device_lease` drop the
  `root` / `workspace_root` parameter. It was used for one thing, the
  checkout's runner record, and that record is no longer written.
- **Rust API: `Driver::confirm_on_screen` returns `Result<bool,
  ExpectationFailure>`.** A live check the runner could not answer is an
  error now, not a confirmation (see Fixed). `smix_sdk::PressCapture`
  gains `capture_stopped`, the reason a capture ended early.

- **`pressKey: lock / volumeUp / volumeDown` on iOS fails the step, naming
  why, instead of being skipped.** The iOS runner answers `/press-key` for
  these three with `{ok: false, error: "no_such_button", saw: <why>}`:
  XCUIDevice has no lock button on any iOS target, the simulator has no
  volume buttons, and on a physical iPhone this runner has never been
  measured pressing them. A flow that ran on both platforms and passed
  with a step that did nothing now fails on iOS; press them inside
  `runFlow` with `when: { platform: Android }`.

- **Rust API: `smix_runner_sources::extract_android_to` is gone, and
  `smix_capsule::runner::ensure_installed_runner_synced` takes the machine
  directory.** Runner sources now go into a directory of their own per set
  of sources (see Changed): `ensure_tree(root, RunnerPlatform)` is the one
  way in, and `tree_dir` says where. `SyncOutcome::Extracted` carries the
  tree's `dir` and the trees the rotation `pruned`, in place of
  `previous_version` / `backup`. `extract_to(dir, force)` stays, for an
  explicit destination.

- **Rust API: `smix_adb::AdbError` has a new variant, `StillListed {
  serial, waited }`, and `AdbClient::stop_emulator` waits for the emulator
  to quit.** `stop_emulator` returned as soon as `emu kill` was accepted;
  it now returns once adb no longer lists the serial (up to a minute), and
  `stop_emulator_within` takes the wait. A `match` over `AdbError` needs
  an arm for the new variant: an emulator still listed when the wait ran
  out, to which nothing further was sent.

- **A `--nodes` roster names each device's platform.** Write
  `devices: [{ device: sim-smix-001, platform: ios }]` (or
  `platform: android`); the bare-string form `devices: [sim-smix-001]` is
  a parse error that names the device and the new shape. The run on each
  node is given `--platform`. A node's smix reads a device's platform
  from its own registry and refuses a device it has not registered, so a
  roster naming such a device was refused on every run — since 6.2, when
  the platform stopped defaulting to iOS — and nothing on the scheduler
  said why. The roster is now where it is declared.

### Added

- **`smix sim boot <alias> --cold`: an Android emulator boots from scratch.**
  An emulator resumes its Quick Boot snapshot by default, and the snapshot
  keeps the state the device stopped in — a system UI killed after an error
  comes back dead on every boot, with a black screen that no runner can draw
  an app on. `--cold` passes the emulator's `-no-snapshot-load`. It is
  refused, by name, on an iOS simulator or a phone (there is no snapshot to
  skip) and on an emulator that is already running (stop it first).
  `runner up` names this command when it finds the system UI gone.

- **`smix lease status <DEVICE> --json` says who holds the device.**
  `heldBy` is `{pid, cmd, alive}` when a new claim would be refused and
  `null` when the device is free — smix's own verdict, so a script need
  not judge the holder's liveness from the stored lease itself.

- **`smix lease status <DEVICE> --json`.** `{device, path, lease}`: the
  device's ledger as it is stored (null when there is none) and the file
  it lives in. A script reads that instead of building the path — four of
  ours built it, three from the checkout, where ledgers have not been kept since 4.0.

- **`clearLocation` — the way back from `setLocation` and `travel`.**
  A simulated location outlives the flow that set it; on a registered
  iPhone it outlives the cable. There was no verb that put it back, so a
  device smix had moved stayed moved and smix could not undo it. smix's
  own verb — maestro has none. On an Android emulator it stops a route
  in progress and leaves the device where it stands: the console has no
  inverse of a position fix and there is no real position to return to,
  and the verb-parity table says so per platform.

- **`repeat` takes `times` and `while` together.** maestro runs the body
  while the condition holds AND the count is unspent
  (`YamlRepeatCommand`, `Orchestra.kt`); smix accepted exactly one of
  them, so "up to five times, while the spinner is up" could not be
  written. Giving neither is now a parse error naming both keys — a loop
  that says nothing about when it ends is not a loop anyone wrote.

- **`runScript` takes maestro's mapping form, `when:` included.** A
  script meant for one platform is skipped on the other instead of
  failing there. smix still has no JS runtime, so one whose condition
  holds fails saying exactly that; `when:` decides whether it is
  reached. `env:` and `label` / `optional` parse and travel with the
  step rather than being dropped at the parser.

- **`GET /screenshot` on the Android runner**, the wire contract iOS has
  served all along: raw PNG bytes, `503` when the capture produced
  nothing. `smix tap --then-screenshot` answered `501 not_implemented`
  on Android for as long as the flag existed, while the same capture was
  already being taken one function away for OCR. The host now asks the
  runner on both platforms — the frame comes from the process that
  tapped — and a runner too old to serve the route is told apart from a
  capture that failed: the first is answered with "bring the runner up
  again", the second with the device's own words.

- **`/system-popups` reports any window that is over the app, not just
  the ones that look like app dialogs.** A window counts when it belongs
  to somebody other than the app under test, took the focus, and carries
  something a caller can press. Measured on emulator-5554: a permission
  dialog (`com.android.permissioncontroller`) and a crash dialog
  (package `android`) were both reported as nothing at all, because the
  rule only considered `TYPE_APPLICATION` windows and then compared a
  height against a number that was neither a width nor a height. The
  keyboard is never a popup (its verb is `hideKeyboard`), and neither is
  the navigation bar — which does carry four clickable, named buttons,
  and never takes the focus.

- **`no_focused_field` says what was on top.** The failure now ends with
  the foreign window holding the focus, says when the app under test has
  no window in the stack at all, and carries the whole stack as
  `windows`. A consumer lost six seconds and a screenshot to a message
  that described only the focus while their keyboard's own promotion
  dialog sat over the field.

- **Five verbs for arranging and reading an Android device**, each one
  taking the device explicitly and reading the result back from it.
  Waking a screen, holding it awake, granting a runtime permission,
  reading the frontmost activity and reading the crash buffer were all
  reachable only through raw `adb`, and raw `adb` against a physical
  serial is refused by the plugin's guard — correctly. Four of the five
  had no smix entry at all.

  ```bash
  smix sim wake <DEVICE>                              # screen on (does NOT unlock)
  smix sim stay-awake <DEVICE> on|off                 # keep it on while charging
  smix sim permission <DEVICE> <BUNDLE> camera grant  # grant / revoke / reset
  smix sim frontmost <DEVICE> [--json]                # which app is in front
  smix sim crashes <DEVICE> [--app PKG] [--json]      # what the device recorded
  ```

  None of them reports the command it sent: `wake` polls `dumpsys power`
  until the screen is on, `stay-awake` reads
  `stay_on_while_plugged_in` back and fails if it disagrees with what was
  asked, and `permission` surfaces the package manager's own refusal when
  an app never requested the permission. `crashes` exits 0 whether or not
  it finds anything — a read that found nothing is not a failure — and
  with `--app` says how many of the reports named that process, so "none
  of them was yours" reads differently from "the device recorded none".

  `wake`, `stay-awake`, `frontmost` and `crashes` are Android-only and
  refuse by name elsewhere: no `simctl` or `devicectl` verb exists for
  any of them, a simulator's screen never sleeps, and a simulator's crash
  reports land in a host folder that is not divided by device.
  `permission` also works on a simulator through `simctl privacy`.

- **`launchApp.permissions:` accepts `post-notifications`.** The yaml
  name table was a second copy of the permission spellings and had
  drifted from the enum it named; folding it into one list made the
  Android-only `POST_NOTIFICATIONS` reachable from a flow for the first
  time.

- **`smix sim reverse` — let an Android device reach a service on this
  machine.** An app under test that talks to a stub server on the host
  had one address on an emulator (`10.0.2.2`) and none at all on a phone
  on the cable: a consumer's suite starts a local server and so could
  not run on a phone, since raw `adb reverse` against a physical serial
  is refused by the plugin's adb guard — rightly, because nothing would
  have recorded what it opened.

  ```bash
  smix sim reverse <DEVICE> 8080            # device dials 127.0.0.1:8080 → this machine's 8080
  smix sim reverse <DEVICE> 8080 --to 3000  # → this machine's 3000
  smix sim reverse <DEVICE> 8080 --remove   # close it
  ```

  The same verb on an emulator and on a registered phone, so a flow
  never has to know which it is driving. What it opens outlives the
  command, the runner and the flow — it is written into the device's
  ledger beside the runner and the recording, so a route left behind by
  a session that died is closed by the next teardown rather than
  lingering until somebody notices. A simulator and a physical iPhone
  refuse it and say why: the first already shares this machine's
  loopback, the second has no channel in that direction.

- **The Compose probe sees the Views that Compose hosts.** An
  `AndroidView` puts a real View inside a composition; the probe walked
  the semantics tree and nothing else, so those controls were absent from
  it — and since a flow reads the probe's tree whenever an app carries
  one, adding the probe to an app *removed* controls the accessibility
  reader could see. A consumer's player chrome
  (`R.id.btn_player_fullscreen` and its siblings) answered `exists=true`
  to `smix find` and `ELEMENT_NOT_FOUND` inside a flow, on the same
  screen, at the same moment. Hosted Views are now walked and reported
  with their own resource id, their content description, their text, and
  the role the accessibility reader would have given them — named by the
  one table that maps Android classes to roles, in the runner, rather
  than a second copy of it in the probe.

- **`failure.judgesTheScreen` in `smix run --format json`, and
  `FailureCode::judges_the_screen()`.** Whether a failure is an answer
  about the app (`ELEMENT_NOT_FOUND`, `TIMEOUT`, …) or smix unable to look
  (`DRIVER_ERROR`, `APP_NOT_RUNNING`, …). One list, in `smix-error`;
  `optional:` reads it, and so can a script that judges a run by its
  exit status.

- **`assertScreenshot: { cropOn, thresholdPercentage }`, as maestro
  carries them out.** `cropOn` takes a selector, waits for it, and compares
  only that element's region; the baseline recorded on a first run is the
  cropped image, and `takeScreenshot: { cropOn }` writes one.
  `thresholdPercentage` is maestro's comparison — the share of pixels whose
  colour is within 10% of the baseline's — and a screenshot of a different
  size fails. It is a different measure from `threshold` (a perceptual
  hash's bit distance), so writing both is an error; a flow that writes
  neither still compares by hash, where maestro would compare pixels at 95.
- **`back` is a key.** `pressKey: back`, `smix press-key back` and the MCP
  `smix_press_key` with `back` all do what the `back` verb does — Android's
  system back, iOS's navigation-bar back — and fail when nothing went back.
  Measured under gesture navigation, where there is no back button on screen
  to `tapOn`: each of the three closes the system share sheet (read from the
  device's window stack). A consumer looking for back had found it in none
  of the places they looked.
- **One key table.** `pressKey`, `smix press-key`, `smix_press_key` and the
  Node / UniFFI bindings read a key's name through `KeyName::from_name`:
  maestro's spellings (`Enter`, `Backspace`, `Volume Up`), the wire names
  and the shorthands, regardless of case, spaces, `_` or `-`. Three hand
  copies had drifted — MCP did not know `home`, the CLI did not know
  `volume up` with a space, none knew `back`. maestro's TV remote and TV
  input keys are refused by name; `Power` points to `lock`.

- **`neverVisible: { <selector>, during: [<steps>] }` — the element is on
  screen at no moment while the inner steps run.** smix's own verb; maestro
  has none. `assertNotVisible` answers about one instant, and a loading
  state that flashed for 200 ms between two steps is gone by any instant
  after them. The inner steps run as they do anywhere else; beside them a
  watch asks the question `assertNotVisible` asks, as fast as the device
  answers, and looks at least once after every inner step before the next
  begins. One sighting fails it with the time since the span began, the
  inner step that was running and the screen just after; a pass says how
  many times it looked and the longest stretch nobody was looking. A watch
  whose every look failed fails — nothing is known about a screen nobody
  read — and an inner step's failure is reported as itself. Measured on
  the fixture: about 48 looks a second on an iOS simulator, longest gap
  under 60 ms; on an Android emulator (API 33, an app carrying the probe)
  5 to 10 a second, longest gap 170 to 545 ms at host load 8, the longest
  while a tap is being made. A flash shorter than the reported gap can go
  unseen, which is why a pass reports it. `optional: true` turns a sighting
  into a skip; `label:` is the element's label here, as on every verb with
  a selector.
- **`smix_sdk::screen_facts`** is re-exported, so a failure built outside
  the driver can carry the same "whose windows, how many elements" facts.

- **`rememberBounds` / `assertBoundsUnchanged`: a flow can say nothing
  moved between two steps.** `rememberBounds: { <selector>, as: name }`
  keeps an element's box; `assertBoundsUnchanged: { <selector>, was: name,
  within: dp }` fails if any edge moved more than `within` (default 0). Boxes
  are compared in device-independent pixels — points on iOS, pixels divided
  by the display density on Android, which the Android runner now answers at
  `GET /display` — so a tolerance means the same on every phone. A failure
  prints both boxes and how far each edge moved. smix's own verbs; maestro
  has none. Asserting `visible` in each state passed whether or not the
  layout jumped between them.
- **`assertScreenshot`'s `mask:` is applied.** It was parsed, carried to the
  runtime and dropped there with a warning. Masked regions now read one flat
  value in both frames before hashing, so a video playing or a clock ticking
  inside one cannot count.

- **`smix sim resolve` says which book answered, and `--json` gives a harness
  something to read instead of a file.** The identifier alone still goes to
  stdout; stderr names this machine's registry, a checkout's legacy book, or
  the one `SMIX_SIMS_JSON` names. `--json` prints `ref`, `id`, `alias`,
  `source` (`kind` and `path`), `deviceKind`, and an emulator's `avd`.

- **`smix runner up --platform android` takes `--bundle` and `--no-launch`,
  with the meaning they have on iOS: it finishes with that app in front.**
  Restarted on a fresh bring-up, only brought forward with `--no-launch`
  or when the runner was already up, and said in one line when it
  happens. It used to refuse `--bundle` as iOS-only, so after an `adb
  install` stopped the app there was nothing to say "bring it back" with,
  and the next flow's first step found the launcher. A package that is
  not installed is refused by name. Without `--bundle`, nothing is ever
  brought forward: which app belongs in front is the caller's to say.

- **A device that leaves while a ledger describes it is kept as a fact:
  `smix lease history`.** The next `run`, `runner`, `sim` or `lease`
  command compares the ledgers with what adb and simctl say is here, and
  records each device that is gone — when it was noticed, when its
  ledger last heard from it, who held it, whether smix booted it, what
  answers on its port now, and for an emulator smix started, the last
  lines of its console. An emulator smix starts now writes its console to
  `~/.local/share/smix/emulator-console/` instead of `/dev/null`. It could
  not be said before whose emulator had exited, or when, or why.
- **`smix lease prune --device <DEVICE>` prunes one ledger and no other.**


- **A `fallback` chain takes any selector, plus `point`.** `label`,
  `role` with `name`, modifiers such as `below:`, and an element naming
  two things at once are all valid chain entries now. The chain had a
  parser of its own that read six forms and not `label` — and `label` is
  how smix reaches an Android `contentDescription`, the only name an
  icon-only button has there. So a flow could not say "this control,
  under either name the two phones give it":

  ```yaml
  - tapOn:
      fallback:
        - text: "Pause"
        - label: "Pause"
  ```

  A chain inside a chain is refused by name (it says nothing a flat
  chain does not), and an unknown key in a chain entry lists the
  selector keys that are read, from the same list every other selector
  uses. Measured on both platforms: see "One control, two phones" in the
  selectors guide.

- **A keyboard wait on a simulator that keeps its keyboard minimized says
  so.** With `com.apple.keyboard.preferences AutomaticMinimizationEnabled`
  on, a focused field shows no software keyboard, and `extendedWaitUntil` /
  `assertVisible` on `role: keyboard` could only time out — with nothing
  pointing at the device. The failure now names the setting and the
  command that turns it off; smix does not change it. How a simulator gets
  into that state is not known: `pressKey` and `inputText` did not do it
  on a clean one.

### Changed

- **Eight commands that talk to a runner say so in their help.**
  `runner cycle`, `runner list-sessions`, `capsule up`, `capsule down`,
  `diagnostic dump`, `sim screenshot`, `down` and `doctor` read
  `SMIX_RUNNER_PORT` and did not offer `--runner-port`; each takes the flag
  now, with the variable as its default, as every other runner command
  does. What they reach is unchanged.

- **`tapOn` waits for its target to stop moving before it taps.** The
  point was worked out from one reading of the screen; on a screen still
  coming in, the touch landed where the element had been — once in five
  runs on an Android Compose screen's entrance, reported as
  `TAP_MISSED`. smix now re-reads the element every 100 ms until two
  readings agree (every edge within one point / dp), for up to 3 s, as
  maestro does. Where maestro then taps the last position anyway, smix
  fails with `TIMEOUT` and names the target's last two positions, which
  differ. A target that is gone from the screen at the end of the wait is
  not moving: it fails with `ELEMENT_NOT_FOUND`, saying where it was last
  seen, with the screen's elements and near misses as any other not-found
  failure carries them. Both platforms, and `doubleTapOn` / `longPressOn`.
  A tap on a still screen takes one extra reading.

- **`smix tree` takes `--reader auto|probe|a11y`.** `auto` is the
  default and is what a flow does. Naming one asks that one and fails if
  it cannot answer, rather than quietly handing back the other — a tool
  comparing the two readers that is silently given the same tree twice
  reports perfect agreement.

- **A probe node's rectangle is the part of it on screen.** It was
  `positionOnScreen + size`: where the layout put the node, whether or
  not any of it is showing. A consumer measured a `LazyColumn` row
  reported at `[0,533,1080,743]` with the screen showing it nowhere, and
  at `[284,1466,795,1550]` after scrolling to it; `scrollUntilVisible`
  stopped at once on the first number and the tap that followed landed
  on whatever was really there. The rectangle is now clipped by every
  ancestor, so a half-scrolled row reports the half that shows, and a
  row scrolled past reports an empty rectangle with `visible: false`.

  **A node the toolkit has measured but never placed is no longer
  reported at all** — the state a lazy list leaves a prefetched row in.
  Its only position is one it has never had, and reporting it was how
  the wrong rectangle got out. A flow that asserted such a node was
  visible was passing on something that was not on screen, and will now
  fail.

  Both halves need the probe upgraded to take effect
  (`debugImplementation("jp.golia.smix:smix-probe:…")`); an older probe
  is read exactly as before.

- **`back` on Android answers whether anything went back.** It used to
  answer `UiDevice.pressBack()`, whose boolean is neither the key going
  in nor the screen changing: it waits up to a second for any window to
  emit `TYPE_WINDOW_CONTENT_CHANGED`, so a ticking clock satisfies it
  and a navigation that lands late does not. A consumer reported
  `ok:false` twice with the screenshot showing the app had navigated;
  measured here it is wrong in the other direction too — on a screen
  whose app swallows the key while a label ticks, the old answer was
  `ok:true`. Now the key goes in by injection and the screen is read
  afterwards, 50 ms at a time for up to 2 s, comparing which nodes are
  on screen and not what they say (a clock is not a navigation). The
  reply carries `settledBy` (`screenChanged` / `couldNotSee` /
  `gaveUp` / `notInjected`), `saw` with the readings behind it, and
  `injected` — the old boolean, kept as a diagnostic because "the key
  never went in" and "it went in and nothing moved" are different
  problems. The key is injected directly rather than through
  `UiDevice`, whose press calls wait for the screen to go idle first:
  measured, one `/back` on a screen with a ticking label spent 30
  seconds in those waits while its own settle budget is 2.

- **`setOrientation: portraitUpsideDown` actually turns an Android
  display over.** UiAutomator has no upside-down call, and the
  emulation here — natural, then two left rotations — lands at rotation
  1, not 2. Nothing checked, so the verb has been doing something else
  and reporting success. It now goes through the display setting that
  does arrive, and every orientation is read back from
  `displayRotation` before the route answers.

- **A physical iPhone can be photographed without a runner.** Xcode 27's
  `devicectl` has `device capture screenshot`, and smix drives it:
  `smix sim screenshot <phone> out.png` asks the phone what it offers and,
  when it lists CoreDevice's screenshot capability, takes the picture
  directly — nothing has to be up. Under Xcode <= 26, or for a phone
  `devicectl` cannot reach, the picture still comes from the runner, as
  before. Which route is taken is decided from the capability the phone
  lists, before anything is tried, not by trying one and falling back.
  Driven and read back on an iPhone on iOS 26.6.2 (1179x2556).

- **Screen recording through `devicectl`, where the device offers it.**
  `start_recording` / `stop_recording` on a physical-iOS backend run
  `devicectl device capture screen-record` until interrupted and leave a
  playable `.mp4` — the only container devicectl writes; any other
  extension is refused before anything starts, naming the path.
  `start_recording` returns when devicectl says `Recording started.` and
  not on the spawn: measured, that line comes 0.6 s after the spawn on a
  quiet machine and seconds later on a busy one, and a recording
  interrupted before it is an empty file with no complaint. A device that
  does not list the screen-recording capability is refused by name before
  anything is started. A booted simulator lists it and records; **an
  iPhone on iOS 26.6.2 does not**, and says so — that is the only phone
  this was measured on.

- **The clipboard verbs work on a registered iPhone.** `setClipboard`,
  `copyTextFrom` and `pasteText` with no text go through Xcode 27's
  `devicectl device pasteboard copy` (text on stdin) and `paste` (text on
  stdout). What is read back is held against the byte count `devicectl`
  reports and must be UTF-8 — it is the user's data, so nothing is
  replaced with `U+FFFD` on the way. Written and read back byte for byte
  on an iPhone on iOS 26.6.2, multi-byte characters and an inner newline
  included. `DevicectlClient::on_pasteboard(name)` addresses a named
  pasteboard instead of the general one. A phone's general pasteboard
  travels by Universal Clipboard: setting it sets the one on the Mac
  beside it too.

- **`setLocation` and `travel` work on a registered iPhone.** Through
  Xcode 27's `devicectl device simulate location coordinate` and `route`.
  Coordinates are passed as `--latitude=<n>`: the spaced form is refused
  for a negative number, which `devicectl` reads as another option. A
  route goes in as a route file rather than `--waypoints`, a variadic
  option that swallows every argument after it; without a speed it runs
  at 20 m/s with a fix every second, which is what `simctl location start`
  does when told nothing. `travel` returns at once (0.4 s on the phone)
  and the device keeps moving. `devicectl` cannot read a simulated
  location back, so its own account of what it set is held against what
  was sent, and a disagreement is an error. **A simulated location
  outlives the flow that set it and the cable**; `clearLocation` (below)
  puts the phone back. Driven on an iPhone on iOS 26.6.2.

- **`when:` reads every condition maestro defines.** `platform`
  (`Android` / `iOS` / `Web`, any case) and `true` (a template, false when
  it expands to blank, `false`, `undefined`, `null` or zero) join
  `visible` and `notVisible`, and `label` names the condition in the
  skip line. All present conditions must hold, checked in maestro's
  order, so a block for the other platform never looks at the screen.
  `repeat.while` takes the same conditions.

- **`runFlow` reads `env`, `label` and `optional`; `repeat` reads `label`
  and `optional`.** `env` names values for the block only, each expanded
  in the caller's scope on entry. `optional: true` reports a failure on
  what the block checked as a skip carrying the failure's message, and
  the flow goes on; a failure of the device, the runner or the flow file
  still fails the step. Until now these keys were read by nobody: a
  `runFlow` with `env:` ran its subflow without the values and reported
  green.

- **`scrollUntilVisible` reads every key maestro gives it.**
  `visibilityPercentage` (1-100, default 100), `centerElement`, `timeout`,
  `label` and `optional` now take effect; until now they were dropped
  without a word, so a flow asking to stop at 60% got the default and a
  flow marked `optional` failed. `visibilityPercentage` is taken at its
  word — maestro divides it with integers, where every value under 100
  means "any match at all". `speed` and `waitToSettleTimeoutMs` are
  refused by name: one swipe is a fixed gesture on both runners.

- **`smix scroll` and `smix_scroll` (MCP) take `ocrText:` and fallback
  chains.** Both refused them because the loop behind them read only the
  accessibility tree. It does not any more — the refusals went with it.

- **An Android act route's answer now reaches the host.**
  `/tap-at-norm-coord`, `/swipe-at-norm-coord` and `/swipe-once`
  computed whether their events were injected and wrote it into a
  `status` string that nothing on the host reads — the host looks for
  `ok` and treats its absence as success, so a touch that was never
  injected arrived as a passing tap. `/press-key`,
  `/double-tap-at-norm-coord` and `/long-press-at-norm-coord` discarded
  the result outright. All six answer `ok` now, and `/press-key`'s
  answer is read on the host side as well. `/foreground` reports
  whether the named package owns the foreground afterwards rather than
  that an `am start` was run, and `/clear-text` reports whether the
  field is empty — with `held`, the number of characters it found —
  rather than which method it attempted. **A flow that was passing on
  an injection that silently failed will now fail where it happens.**

- **`visible` and `notVisible` in one `when:` combine instead of being
  refused.** Both must hold, as in maestro.

- **`repeat.while` checks visibility the way `runFlow.when` does.** It
  asked the accessibility tree only, so an `ocrText` selector (alone or in
  a `fallback:` chain) never matched and the loop ended on its first
  check; it now goes through the same check as the `runFlow` gate, which
  fires OCR for those selectors.

- **Seven refusals on a physical iPhone became capabilities.** The
  platform table's physical-iOS column refused seventeen actions; it
  refuses ten. `location_set`, `location_start`, `pasteboard_set` and
  `pasteboard_get` now say `Works`, as do `screenshot`,
  `start_recording` and `stop_recording`, and a test
  holds the list of what the backend carries out against the table in
  both directions — for an afternoon during this work the code
  implemented `screenshot` while the table still refused it, and every
  test was green.

- **The "no runner is answering" message says when it is true.** It said a
  physical device "has no other way to be seen — Apple exposes no screen
  capture for one through simctl or devicectl". Under Xcode 27 that is
  false for a connected iPhone. It now says the device does not offer
  devicectl's screenshot capability, and which Xcode that depends on.

- **A scroll stops when its target is wholly on screen and has stopped
  moving.** Before, it stopped as soon as the target was in the tree and
  overlapped the screen at all — on Android that was the whole rule, and
  iOS added a live "is it on screen" query to it. A row crossing the
  bottom edge satisfied both with its middle below the edge, so
  `scrollUntilVisible` returned and the `tapOn` after it failed with
  `CentroidOutOfFrame` (reported by a consumer at `ny: 1.02`; reproduced
  on the Compose fixture at `ny: 1.0175`). The rule is now maestro's:
  the visible share of the element must reach `visibilityPercentage`,
  100% by default. The scroll also waits for the content to settle —
  two looks in the same place — because a tap sent into a list that is
  still gliding is spent stopping it, which looks exactly like a tap
  that worked.

- **One scroll loop for iOS, Android and OCR.** There were three, and the
  fix for this defect had only ever been in the iOS one. The host-side
  loop now lives in `smix_driver::scroll_until`, the stop rule is a pure
  function (`smix_host_coord_resolver::verdict`), and what differs per
  platform is only whether a tree match needs a live on-screen query.
  A swipe-count limit (30) is gone: `timeout` was always the other limit,
  and two limits are two stopping rules.

- **Commands no longer print the store's replay line.** Every `smix`
  command opened the embedded store and printed
  `kevy: AOF … replayed N commands from M bytes in K ms (clean)` on
  stderr — into terminals, CI logs and AI transcripts, once per command.
  It is gone. A replay that lost bytes (a partial last write, a corrupt
  frame) is still reported, as a `kevy WARN:` line naming the file and
  what was dropped. If a script filtered the line out with
  `grep -v '^kevy:'`, the filter now selects nothing — and an exit status
  read after such a pipeline was the filter's all along, not smix's.


- **`smix runner up` on Android puts a pulled-down notification shade
  away before it answers.** Only system UI held the focus and no app
  window could be read; `runner up` collapses the shade, says so, and
  asks again, reading the device back rather than waiting a fixed time.
  If system UI is still all there is afterwards, it refuses and names
  both things that can be: a lock screen, or a crashed-and-restarted
  instrumentation.

- **`smix sim boot` starts an emulator on a free console port when the one
  it was registered on is answering for another AVD.** It used to refuse:
  the identity is the AVD name, and the port is only where it answers
  today. It says which port it chose and what holds the registered one.
- **`smix lease prune` judges an emulator's ledger by asking adb.** It
  asked simctl only, so every emulator was "cannot tell whether it is
  still on" and kept for ever.


- **An Android tap is judged.** The runner reports what the touch was
  about to be delivered to — every element under the point, named or
  not, read from the topmost window before the touch goes in — and the
  step fails with `TAP_MISSED` when the element aimed at is not there.
  Until now every Android tap came back unjudged, printed `not verified`,
  and passed; that is how a dialog dismissed by a misplaced touch was
  reported as confirmed. `doubleTapOn` and `longPressOn` on Android are
  judged the same way.
- **A runner that reports nothing about where a touch went fails the
  step** (`DRIVER_ERROR`, naming the runner and `smix runner up --force`).
  It used to be "could not be judged" and pass. A touch aimed at a point
  rather than an element — a raw coordinate, text found by OCR — still
  has nothing to be compared with and still passes with its reason
  printed.
- **A failure says whose screen it happened on.** It used to print
  "visible elements (top 10)", and on Android those ten were the status
  bar or the navigation bar — each is a window of its own and the runner
  lists them first — whether or not the app was on screen. A consumer
  read that list as the screen and built a detector on it that called
  every Android failure blind. Now the failure carries one line naming
  the windows the screen held, whose they are and which holds the focus,
  and how many could not be read; the list says what it was cut from
  (`10 of 79`) and puts the focused app's elements first, the system's
  last. In the JSON: `windows`, `visibleTotal` and `unreadableWindows`,
  each omitted when there is nothing to say. iOS answers the same
  sentence: its tree is the app you named, so `windows` holds that app.

- **Runner sources live in a directory per set of sources.**
  `~/.local/share/smix/runner-sources/ios/<version>-<digest>/` and
  `…/android/<version>-<digest>/`, in place of one shared `runner/` and
  `android-runner/`. Two smix builds on one machine — an installed release
  beside one a checkout builds — each had to replace the other's tree to
  bring a runner up, and one doing so while the other's gradle build ran
  left that build finding another version's APK. Now neither touches the
  other's. The two most recently used other trees are kept, and any used
  in the last hour; the old `runner/` and `android-runner/` are not read,
  moved or removed — releases before this one still use them.
- **A runner that saw the app gone answers `APP_NOT_RUNNING`.** The iOS
  runner reads `XCUIApplication.state` and says `not-running` or
  `crashed-during-init`; that reached flows as `DRIVER_ERROR`, the code for
  smix being broken. The other causes (a tree that came back empty or
  stale, a lost driver) stay `DRIVER_ERROR`. Both codes say smix could not
  look at the screen (`judgesTheScreen: false`), so `optional:` treats them
  alike.

### Removed

- **`POST /scroll` on the iOS runner.** Scrolling to an element is one
  loop on the host and has been since the three loops were unified; the
  runner-side loop behind this route was a second implementation with
  its own idea of "visible", and nothing had called it. A route that
  exists and that nobody walks reads, to anyone writing a client, like a
  path. `RunnerScrollSelector` and `ScrollResponse` go with it.

### Fixed

- **No wait gives up on a look that began before its time was up.**
  Every wait that polls — `tapOn`'s wait for its target to hold still and
  to be found, `extendedWaitUntil`, `assertVisible`/`assertNotVisible`
  and their OCR forms, `scrollUntilVisible`, the fallback chains,
  `smix wait-for`, `smix sim wake`, and in the runners the back key, keyboard
  dismissal, field clearing and typing read-back, focus, rotation,
  foreground and launch waits, and the Swift SDK's `Locator` — checked
  the clock after each look. A look that began inside the budget and
  returned after it, as one read of a busy device can take seconds, was
  taken as the final "not yet" about a screen that had already changed.
  A wait now ends only once a look begun after its budget still says no;
  it can overrun its budget by that one look.
- **Android `/back` no longer answers `gaveUp` about a screen that went
  back while it was looking.** One look at every window takes about two
  seconds on a loaded emulator, measured. A look begun before the key
  landed read the old screen, ended after the two-second budget, and the
  route gave up on that reading alone. "The screen never changed" now
  rests on a look begun once the budget was over. The answer's `saw`
  says how many looks were taken and how long they took
  (`looks=… tookMs=… budgetMs=…`).

- **An AI-tier step whose `claude` CLI fails says why.** The error quoted
  the CLI's stderr only, and the CLI reports a usage limit on stdout with
  stderr empty — so the step failed with `the claude CLI exited 1: ` and
  nothing after the colon. The tail of stdout is quoted when stderr is
  empty, and a CLI that printed nothing is said to have printed nothing.

- **A runner record smix cannot read is named as unreadable, not taken
  for no record.** When `runner up` finds its port already serving and
  cites the checkout's old runner record as evidence, a store that would
  not open, a key that would not decode or a `state.json` that is not a
  runner state was passed over in silence, and the refusal read as if
  there were nothing there. Each is now quoted with its error.

- **On iOS, every touch of a repeated tap arrives, at the interval
  asked for.** `tapOn: { repeat, delay }` and `repeatTap` sent their
  touches as one synthesised event with a pointer path each, and paths
  in one event are separate fingers whose start offsets were not kept:
  touches asked for 1000 ms apart reached the app 0.06-0.12 s apart,
  and a Button counted one fewer than were sent — 2 gave 1, 10 gave 9.
  Each touch is now delivered on its own at its scheduled time. One
  delivery takes about 280 ms, so a shorter interval arrives as that.
  `doubleTapOn` still sends its two touches in one event, which is what
  makes them one double tap.

- **An iOS step no longer fails as "sent and no answer came back" when
  the request never left.** The iOS runner's server closes a connection
  once it has answered, unless the request asked for keep-alive, and does
  not say so in the response; smix kept the connection for the next
  request, which could be written onto it as it closed. That request never
  reached the runner, and smix — which since this version does not send
  an action twice when it may have arrived — reported the step as sent and
  unanswered. On a simulator a flow of `pressKey: enter` and `swipe` steps
  failed this way three runs in three, on a random step; the runner's log
  shows the failing request never arrived. Every request to a runner now
  goes on a connection of its own. 10.1 had the same race and hid it by
  sending the request again. That was one of two causes; the next entry
  is the other.
- **`hideKeyboard` on iOS is waited for as long as it may take, and a step
  that went unanswered says why.** On a slow simulator (a GitHub macOS
  runner, iOS 26.2) the step failed as "sent and no answer came back"
  and passed on a retry. That run kept no runner log, so which part of the
  dismissal was slow is not known; a later run on the same machines showed
  one XCUITest query taking 18 s (next entry). Dismissing tries up to four
  strategies, each followed by up to a second of looking, so the chain can
  also run long on its own. The host now tells the runner a budget
  (`budgetMs`, 20 s), the runner
  starts no strategy once it is spent and answers
  `keyboard_did_not_close` naming what it tried and that the time ran out,
  and the host waits for that budget and a margin. A request that still
  goes unanswered says which way: `the host stopped waiting before the
  runner answered`, or `the connection closed before an answer came`,
  followed by every cause underneath rather than only reqwest's first
  line — and the hint differs, a busy device for the first, a runner that
  stopped for the second. A connection that could not be made at all is
  still sent again: nothing reached the runner.
- **On a slow machine an action is no longer given up on while the runner
  is still doing it.** The host waited 15 s for every request, and several
  routes' own waits add up to more: an iOS `back` tries five strategies
  with up to 20.5 s of settling between them; the SDK's `relaunch_app`,
  its app-data clear with a relaunch, and a soft cycle are an XCUITest
  terminate and launch, which each wait up to 30 s; a foreground and a
  session renewal each make one such call; an Android `clearText` waits up
  to 11 s; and with `--activate` any iOS step may first bring the app to
  the front. Each of these could
  fail as "sent and no answer came back" with the runner mid-way, and pass
  on a retry. Every runner route now states the longest it waits, the host
  waits that long plus a margin, and a tap burst or a long press is waited
  for as long as the request makes it — `tapOn: { repeat: 10, delay: 200 }`
  included. On iOS that longest includes one stall of the automation
  itself: on a GitHub macOS runner a single XCUITest query inside
  `inputText` took 18 s where the queries after it took 0.2 s, and the
  step failed at 15 s. And the iOS runner's HTTP server no longer applies
  its own 15 s limit to every handler — it answered 500 in the handler's
  place when that ran out, however long the host was prepared to wait, so
  a longer wait on the host alone changed nothing for the slow routes. It
  now lets a handler run 10 minutes, longer than the host waits for any
  route; the host is the clock. A route with no waits of its own on
  Android, or one that only reads the runner's state on iOS, is still
  waited for 15 s.
  A request whose own length would make the host wait as long as the
  runner lets any request run — the SDKs' `input_text` with more than
  about 2,100 characters, a tap burst of thousands — is not sent: it fails
  at once, says nothing reached the device, and names the wait and the
  limit, where it would otherwise have been cut off by a 500 minutes
  later. A flow's `inputText` into a named field on iOS is sent a
  character at a time and has no such limit.
- **Stale runner rows no longer block a runner on their port.** When
  several devices' ledger rows named one runner port, every lookup of that
  port was refused, though a port is held by one process and the other
  rows were left by runners that had since gone. Each row's runner is now
  asked whether it is still the process that was recorded, and only the
  live ones count: one live row is the runner on the port, and the
  lookup is refused, naming them, only when several are alive. No other
  device's row is removed by the lookup.
- **A field this version does not know survives it writing the device
  ledger back.** A row whose kind was unknown was already kept whole; a
  field unknown to a row, holder or lease this version does know was
  dropped on the next write, which is how a 10.1.0 command took the `log`
  and `bundle` off an 11.0 runner's row. Such fields are now written back
  as they were found, as long as the part they sit in is unchanged — a
  row this version replaces is written as it knows it. 10.x still strips
  them, and never clears a ledger holding a row it cannot name: see
  "Upgrade every smix on the machine at once" in `docs/migrating-to-11.md`.

- **The Swift package and the Android SDK carry this release's native
  library.** Both link a prebuilt copy of `smix-ffi` that ships in the
  repository, and that copy had not been rebuilt since 2026-07-18: every
  release since drove through the core of that day, whatever its notes
  said. It is rebuilt for 11.0.0, with bindings that match it. Each
  library now carries a digest of the sources it was built from
  (`smix_ffi_source_stamp()` returns it); CI fails when the bindings are
  not what the crate generates or the four libraries were not built
  together, and a release stops when they were built from other sources
  than the tree it ships.

- **`smix runner supervise` attaches to a runner whose record lost its
  log path.** The device ledger is shared by every smix on the machine,
  and a 10.x one rewrites an iOS runner's row without the fields it does
  not know — so one 10.1.0 command left an 11.0 runner that `supervise`
  refused, telling the user to `runner cycle` it, which does not write
  the path back. When the row has no path, `supervise` now asks the
  runner process where its output goes, and refuses only when that is
  not a file, with a remedy that records one.

- **Stopping an iOS runner takes seconds and leaves nothing running
  behind it.** An interrupted `xcodebuild test` collected simulator
  diagnostics before exiting, so `runner down` waited around 20 seconds
  — past its 30-second limit on a busy machine, where it fell back to a
  kill and left a `simctl diagnose` running for up to ten minutes. The
  runner is now started with `-collect-test-diagnostics never`, and the
  same stop measured 1.5 seconds. A bring-up that timed out and was
  retried also left its first `xcodebuild` running, unrecorded, beside
  the second; it is now stopped and confirmed gone before the retry
  starts, and `runner down` reports an error if the runner it stopped is
  still running.

- **An iOS run no longer refuses its own runner because another program
  touched the same port number.** Before driving a runner port, smix asks
  which simulator or device the process on that port belongs to. It asked
  about every socket using the number — including a browser or chat app
  whose outgoing connection happened to be given it as a local port — and
  read any `id=` in those programs' arguments as a device. The run then
  stopped with "port … is claimed by 2 at once", naming a number that was
  no device. Only processes listening on the port are asked now, and a
  device is read only from a simulator container path or an `xcodebuild
  -destination … id=` whose value has the shape of an Apple device id.

- **`runner up` on Android says why the screen shows no app, instead of
  blaming the runner.** A runner that answers `/health` while its
  automation sees no application window was always reported as a
  crashed-and-restarted instrumentation, with `runner down` and up again
  as the remedy. The device is now read first: a display that is off
  (`smix sim wake`), a lock screen, a system "isn't responding" dialog
  over everything, or a system UI that is not running at all — the last
  survives an emulator's Quick Boot snapshot and needs a cold boot — are
  each named, and the runner is blamed only when the screen is on,
  unlocked and none of these.

- **On Android, `inputText` with no field named types without touching
  the screen.** It resolved "the focused element" and tapped its centre
  first. A consumer's reset code arrived as `112345`: the tap, measured
  with the pointer overlay at (138, 1731), was the `1` key of the number
  pad, while the field sat at y≈546. That point was not reproduced here,
  on the same system image and keyboard, so which node it was taken
  from is not known — and a field nobody named has nothing to aim at
  anyway. The runner types into the field that holds input focus and
  reads it back; with none, the step fails as nothing to type into.
  `focused` also never matches a node of the keyboard's own window, on
  either platform: whatever the keyboard reports, it is not the field.

- **A field that submits itself no longer gets its text typed into the
  next one.** A code field that submits when full and leaves the screen
  was read back as empty, the text was taken as a dropped tail, and it
  was typed again three times — into whatever held focus next. On the
  fixture the app received `4321`, the step failed, and the address field
  above it held `432143214321`, three runs out of three. The readback now
  asks whether the node is still there and still focused. A field that
  left once everything was sent answers `ok` with `readBack: "unread"`;
  one that left with text still to send, or lost focus with a chunk
  short, stops typing and fails as `field_left` / `focus_left`.

- **Long text typed on Android under load arrives whole.** `inputText`
  sent the whole string as one `input text`, and on a busy machine it
  lost characters: 120 characters landed whole 2 times in 10 at load
  11–15, arriving as 101, 97 or 68, while 64 held every time. The runner
  now types 32 characters at a time and reads each chunk back; a chunk
  whose end did not arrive has only the missing part typed again. A
  chunk missing characters from its middle, or holding one nobody typed,
  still fails, naming the chunk and what the field held. `/input-text`
  answers with `chunks` and `retyped`.

- **Long text typed on Android is no longer cut off by the host's
  15-second limit.** Typing costs time per character — 120 characters
  took 11–15 s on an emulator at load 9 — and every request to the runner
  was given the same 15 s, so a long `inputText` on a busy machine ended
  with the host reporting that the action might have happened while the
  runner was still typing. The wait for `/input-text` now grows with the
  text (15 s plus 250 ms a character), and the runner is sent that budget
  as `budgetMs`: once it is spent the runner types nothing more and fails
  with `text_budget_spent`, naming the chunk it stopped before and how
  much of the text the field holds. Each chunk is also about 0.7 s
  quicker; 120 characters measured 9–11 s.

- **`smix down` no longer fails because someone else has a runner up.**
  Its last step lists smix-shaped processes still running, and it looked
  across the whole machine: another project's runner on its own
  simulator counted as this teardown's leftover, and `down` exited with
  `STILL RUNNING` whenever anyone else on the machine was driving a
  device. A process on a device held by another live smix, or on a
  device none of this sweep's ledger or registry names, is now listed as
  "not this sweep's" and not counted — the same holder rule the earlier
  steps already used to leave that device alone.

- **Android `/clear-text` with no field in focus answers
  `no_focused_field` in about 8 s, where it took 12 and said
  `field_not_empty`.** The second look waited for focus on a budget of its
  own inside the route's, so the bound was not the one written down; and
  "no field was found to ask" was reported as a field with text left in it.
- **A simulator smix boots, or finds booting, has finished booting before
  anything is started on it.** The wait ended when the device list said
  `Booted`, which it says while SpringBoard is still coming up — measured
  up to 8.9 s early. An iOS runner started in that gap could not launch its
  app and exited with status 65 having run no test; `smix_use` (MCP),
  `runner up`, `sim boot` and `capsule up` all waited this way. The wait is
  now `simctl bootstatus`, which also covers a device someone else booted a
  moment before; on a device already up it adds about 0.1 s. `smix_use`
  also records the boot it does, so `smix down` turns off a simulator it
  turned on.
- **`smix down` after `smix capsule up` no longer shuts down a simulator
  that was already running.** `capsule up` decided whether it had booted
  the device from how the boot answered, and the boot answers the same
  whether the device was off or already on — so every simulator it touched
  was recorded as smix's to shut down, whoever had it running. It now reads
  whether the device was running before booting, by the rule `smix sim
  boot` uses. `smix init --app` boots a shut-down simulator to install the
  app and now records that it did, so `smix down` turns it off again; it
  recorded nothing, which the claim above had been hiding.
- **`tapOn` takes maestro's `repeat` and `delay`.** The target is found
  once and tapped `repeat` times, `delay` ms apart (100 when not given) —
  the same act as `repeatTap`. On Android a repeated tap read the screen
  and waited for its target to hold still before every touch, so the gaps
  ran past what a gesture gated on "ten taps, each within 1.5 s" allows; the
  Android runner now takes the burst in one request, as the iOS runner
  does, and ten taps 200 ms apart arrive about half a second apart. On
  both platforms the target is waited for to hold still before the burst,
  and the first touch is judged as a tap is — on iOS a repeated tap
  (`repeatTap` too) was neither: it touched wherever the first reading put
  the target and reported success whatever took the touch. A `repeat` that
  is not a whole number from 1 to 4294967295, a `delay` that is not a whole
  number of milliseconds, a `delay` without `repeat`, and `repeat` beside
  `point`, `optional` or `dispatch` are refused by name. `repeatTap` reads
  `times`, `intervalMs` and `holdMs` by the same rule. It used to accept
  `times: 0`, cut a number too large for the wire down to a small one
  (4294967296 became 0), and treat an `intervalMs` or `holdMs` that was a
  fraction or a word as though it were absent; each is now refused,
  naming the key.
- **A tap aims at the part of its target that nothing is over.** An app
  drawn edge to edge — every app on Android 15 and later — lays its content
  under the status bar, and a field whose top half sat there had its centre
  there too: the touch went to the status bar and was reported `TAP_MISSED`,
  three runs in three on the fixture on API 36. smix now aims at the
  element's centre when that shows and nothing takes the touch there, and
  otherwise at the middle of the largest part of it that shows and that no
  window above its own takes touches over; on iOS the keyboard and the
  status bar, where the tree has them, count the same way. An element with
  no such part is refused as `NOT_VISIBLE`, naming what covers it, and
  nothing is touched. An element that is in the tree and shows nowhere
  at all — scrolled out, clipped to nothing — is waited for as one not on
  screen yet, and reported as not found when it does not appear; its
  centre is no longer touched. The Android runner's tree now says, for each window,
  its `layer` in the stack and where it takes touches (`touchable`), which
  is not its bounds: with the keyboard up, the input method's window spans
  the whole screen below the status bar and takes touches only on the keys.
- **A tap on a control drawn over a sibling is judged by what is drawn on
  top.** Where a tap landed was read by walking into the last child that
  held the point, in list order. A view group that sets its own drawing
  order (`getChildDrawingOrder`, or a child raised in Z) draws, and hands
  touches to, its children in another order: a consumer's player controls
  and a card's buttons, drawn over a wide layer, were each pressed and
  reported `TAP_MISSED` with the point inside the layer. The accessibility
  reader now takes the child with the highest drawing order the platform
  reports for it, and the semantics probe lists an app's Views in the
  order they are drawn, elevation first.
- **A tap on an Android screen still coming in is no longer reported as
  a miss while it landed.** The point was aimed from the app's semantics
  tree and where it landed was read from the accessibility tree, and the
  two disagree for a moment on a screen coming in: measured on the
  fixture's Compose screen, the semantics tree had the field 150-300 ms
  before the accessibility tree did, and a tap in that gap focused the
  field every time (8 of 8) and failed as `TAP_MISSED`. Where a tap
  landed is now read from the tree it was aimed from, one pairing decided
  in one place: the host says which tree it aimed from and the runner
  answers from that tree, or says it could not — it does not fall back
  to the other. A touch that misses in the tree it was aimed from still
  fails. `TAP_MISSED` now names the point touched, normalised and in
  pixels, and the tree it was judged from. The semantics probe lists an
  app's windows bottom of the stack first, so mid-way from one activity
  to the next the incoming one is read as the one on top; it listed them
  in no order, and the outgoing activity was read as on top. An app
  built with an older probe still lists them unordered. iOS aims and
  judges from its one tree, as before.
- **An Android runner's short replies arrive with their header.** The
  runner's HTTP server writes a reply's header and body separately with
  Nagle's algorithm on, so a small body waited for the header to be
  acknowledged: on a kept-alive connection a 78-byte `/probe` reply
  arrived 100 to 230 ms after its header, and every read of a screen
  carrying the probe paid it. The runner now sends at once (0 to 4 ms),
  and the probe's tree and the rest of the screen are asked for together
  rather than one after the other.
- **Reading a screen through the semantics probe no longer walks the
  app's window twice.** The accessibility reader is asked for every
  window but the app's, whose place the probe's tree takes (`/tree?hollow=`).
  On the fixture a read went from 30 to 19 ms, and `neverVisible` looked
  18–19 times over a span it had looked at 12.

- An emulator alias now resolves to the device it names, not to the port
  that device answered on when it was registered. `emulator-<port>` is a
  slot: whoever boots first takes 5554, so a registry row holding only a
  serial named whichever emulator was there today — on a shared machine,
  possibly somebody else's. The AVD name has been recorded at
  registration all along and `smix sim boot` already starts devices by
  it; resolution now reads it too. An alias whose AVD moved slots is
  followed (and says so); one whose AVD is not running is refused, naming
  whoever holds the port it used to have; a row that records only a port
  is refused with the command that repairs it. Physical Android serials
  and iOS UDIDs are identities already and are unchanged.

- The Android fixture's scrolling screen now works out where to put its
  rows so that one is always cut by the bottom edge with its middle
  below it. That state is what the scroll gates measure, and whether it
  existed used to depend on the screen's height: on a 2340px screen it
  was there by 41px, and about two screen heights in five had it
  nowhere. Only the gates were affected — nothing a consumer runs reads
  this fixture.

- **`back` could report that a screen had gone back when nothing had.**
  The route decides by comparing what is on screen before the key with
  what is on screen after it, and one look at the window list can come
  back missing a window whose contents would not read that instant. A
  window dropped from the reading and a window that had genuinely left
  produced the same answer, so a back key the app swallowed could be
  reported as `ok:true settledBy=screenChanged` — on a phone or emulator
  under load, and not reproducibly. Every window in the list now stays
  in the reading, with whatever did not read left empty, and the
  comparison is made window by window: a part that did not read is never
  evidence, either way. A whole budget in which nothing could be
  compared now answers `couldNotSee` rather than claiming the screen
  never changed.

- **A scroll stopped as soon as a sliver of the row showed, on any
  Compose screen carrying the probe.** The rule that decides when a
  scroll has arrived divides the part of the target inside the frame by
  the part that could ever be inside it — and the probe had begun
  reporting the rectangle already clipped to the frame, which makes that
  division one over one. A row showing sixty pixels of its two hundred
  and seventy-five read as wholly visible, the scroll stopped, and the
  tap that followed landed on whatever was really there. This is the
  defect a consumer reported as `CentroidOutOfFrame { ny: 1.02 }`, fixed
  host-side and re-opened from the probe's end one version later. The
  probe now reports two rectangles: `bounds`, what the node occupies,
  and `visibleBounds`, how much of it shows. Nodes nobody placed are
  still absent, and a node clipped away entirely still says
  `visible:false`.

- **`smix tree`, `smix find` and every other CLI verb read the tree the
  flow reads.** The probe was asked only when the caller named an app,
  and no CLI verb does, so a flow read the app's semantics tree while
  `smix tree` beside it read the accessibility projection — of the same
  screen, at the same moment, with neither saying the other existed. Two
  gates in this release had to bypass the CLI to see what the flow saw.
  The runner now answers about the window holding the focus when nobody
  named an app; a request that names one is unchanged, so flows behave
  exactly as before.

- **`launchApp: { clearState: true }` works on Xcode 27.** It cleared
  the sandbox by starting `/bin/rm` inside the simulator, and the iOS 27
  and 26.5 runtime roots carry `df` and `launchctl` and no `rm` — so it
  exited 111 with `Invalid or missing Program` and took the whole
  `launchApp` with it. The container is a directory on the host and
  always was; the three sandbox directories are removed directly, with
  no process started on the device.

- **`smix sim launch`, `terminate` and `openurl` carry out on Android
  and on a registered iPhone what their backends had implemented all
  along.** The CLI kept its own list of which devices each verb reached,
  beside the platform table that is reconciled against the
  implementations; by 10.2 the two disagreed in five places, and every
  one of them was the CLI refusing something a backend does.
  `AndroidDeviceControl` had been running all three through `am` since
  Android support landed, `DevicectlClient::install` was wired in 10.2,
  and `keychain-reset` claimed a physical iPhone the table refuses. The
  CLI list is gone: a verb with a row in the platform table now takes
  its answer from that row, so the two cannot drift again. `install`
  therefore reaches a registered iPhone, `keychain-reset` no longer
  claims one, and `uninstall` on one goes to `devicectl` rather than to
  `simctl`, which lists no phones.

- **A refusal no longer claims a tool it knows nothing about, or gives
  advice about another verb.** `smix sim launch <android-device>` used
  to answer "this command runs through simctl … Android lifecycle goes
  through adb — `smix runner up …`" — false in its first half, about a
  different verb in its second, and a consumer read the pair as a report
  that the install they had just run had taken their runner down. A verb
  with no row in the platform table now says which devices it does work
  on and nothing more; one with a row answers in the table's own words.

- **`smix sim install` says when it stopped the app it replaced.**
  Reinstalling ends the running copy — `adb install -r` and `simctl
  install` both — and the runner is untouched by it. Only the app dies,
  so the next step reads the launcher and the runner looks guilty. The
  line is printed from a before-and-after reading of what is in front,
  so it appears when it happened and not otherwise.

- **`scrollUntilVisible` on Android stopped without swiping at all when
  the app carried the semantics probe.** The probe reports layout rather
  than what is on screen, so an off-screen row is in the tree with its
  real coordinates. See the stop rule above.

- **`pressKey: lock / volumeUp / volumeDown` are pressed on Android.** The
  flow runtime skipped all three on every platform with a reason true of
  the iOS simulator only; the Android runner maps them to `KEYCODE_POWER`
  and the volume keys and was never asked. Measured on an API 33
  emulator: two presses reach AudioService as two volume adjustments,
  and `lock` turns the display off.
- **Scripts and release gates drive the smix this tree builds.** Six
  release gates took the PATH's `smix` — on a development machine the
  last release installed — when run without `SMIX_BIN`; the ship's smoke
  ran that way too, and the corpus gate's flake classifier read the PATH
  binary's records. Every script now resolves its binary in
  `scripts/lib/e2e-binary.sh` (this tree's debug build unless `SMIX_BIN`
  names another), and a gate refuses a PATH lookup, a bare `smix` call, or
  a build path a script picks for itself.
- **The probe finds a View hosted in Compose without naming an internal
  class.** It compared against `AndroidViewHolder`'s class name, which is
  `internal` to Compose and could change in any release; it now walks
  down through Compose's own classes and reports the first View that is
  not one.

- **An empty Android field holds nothing, even while it shows its hint.**
  Since API 26 an empty `EditText` reports its hint as the accessibility
  node's text, and the runner read that as the field's content in four
  places: the tree gave the fixture's empty field `text: "type here"`, and
  `/clear-text` answered `field_not_empty` about it (`held: 9`), so every
  `fill` / `inputText` into an empty field with a hint was refused as "the
  clear did not happen" — on Settings' search box too (`held: 7`, the
  length of `Search…`). The refusal arrived with this cycle's clear
  read-back and was never in a published release; the hint-as-text tree
  was in every one. The hint now travels as `placeholderValue`, as it
  does on iOS, and `text:` still finds the field by it — in the app's
  probe tree as well, which used to carry neither.
- **A clear on a Compose field is read after it lands.** The read-back
  looked once, straight after the clear, and a Compose field publishes
  asynchronously: a fill naming a field that already held text was refused
  with the field about to read empty. It now watches for up to two
  seconds, as a fill's own read-back already did. Also new this cycle.
- **`smix lease list` no longer says something still writes a tree's old
  ledger.** A frozen `.smix/leases` disagrees with the machine's book for
  good, and the note turned that into a claim about a live writer. It
  says when the tree's copy was last written, and that this smix only
  reads it.
- **The `smix-runner-wire` docs no longer list a `/scroll` route.** The
  runner does not serve one, and the two types the row named do not
  exist. Twenty-one broken doc links across six crates are fixed, and
  `cargo doc` with warnings denied runs in CI, preflight and the ship.
- **A runner that could not answer no longer reads as "not visible".**
  `when: { visible: … }` / `notVisible:` took any failure to look as the
  element being absent, so a runner answering half a body skipped the
  block and the run went green; `extendedWaitUntil` and fallback chains
  with `ocrText` spent their whole budget "missing" and then reported a
  `TIMEOUT`. Both now fail at once under smix's own code; a wait still
  waits through `CAPTURE_BACKPRESSURE`, which means *not now*.
- **The iOS live on-screen check no longer confirms what it could not
  ask.** It exists because tree frames go stale, and a transport failure
  during it answered "on screen" — `assertVisible`, `scrollUntilVisible`
  and a wait could pass on a sick runner's say-so. It is a
  `DRIVER_ERROR` now; only a runner too old to have the route leaves the
  tree's answer standing.
- **`longPressOn captureDuring` says why no frame was taken.** "no frame
  was captured at all" now carries the capture's own error.
- **Two iOS runners brought up from one checkout keep one record each.**
  The record was one slot per platform per checkout, so the second
  `runner up` overwrote the first's, `runner down` on the second erased
  it, and `runner up --force` on the first then refused its own runner as
  unrecorded ("not killing blindly"). The record is now the device's lease
  in this machine's ledger — one row per device, found by port — and the
  checkout's old slot is never written; when a refusal has nothing else to
  go on it cites what that slot still says.
- **`smix runner down --runner-port P` stops the runner on port P.** It
  read the same slot without looking at the port, so with two runners it
  stopped whichever had been brought up last.
- **`smix runner up --supervise` watches the runner it was started with.**
  The sidecar read the same slot; with two runners, the first one's
  supervisor watched the second one's log. It is started as `smix runner
  supervise --runner-port <port>` and finds its runner by that port.
- **A failed `smix runner up` no longer leaves a runner row behind.** Its
  failure paths cleared the checkout's slot and left the ledger's row, so
  the two books disagreed about a runner that never came up.
- **`smix lease` and `smix record` work outside a workspace.** They asked
  for one only to pass it to a cleanup that did not use it.
- **iOS double tap and long press say what they landed on.** They went to
  `/double-tap` and `/long-press`, XCUI element actions that answered `ok`
  and nothing about where the touch went. They are now host-resolved and
  sent to `/tap-at-norm-coord` — a two-touch burst, or one touch held for
  the duration — and judged like a tap: delivered to something else is
  `TAP_MISSED`. The long press's timing bounds come from that route.
- **iOS `doubleTapOn` / `longPressOn` on a place (an OCR box, an anchor
  plus a shift) failed with a 404.** The driver posted to
  `/double-tap-at-norm-coord` and `/long-press-at-norm-coord`, which only
  the Android runner serves.
- **An `assertScreenshot` whose masks covered every point it samples
  passed whatever was on screen.** Both hashes read one flat value, so they
  were always equal. It is refused now, for both comparisons.

- **An alias that a checkout's `.smix/sims.json` gave to a different device
  than this machine's registry could drive the checkout's device.** When the
  two books disagreed, the merge kept whichever UDID sorted first, so the
  legacy book won half the time — and the note beside the answer said the
  alias was "not on this machine", which was false. The machine's registry is
  the authority now: a disagreement is refused, naming both files and both
  identifiers, and nothing is driven. `smix sim resolve`, `smix runner up`,
  `smix run --device` and every `smix sim` verb go through the same check.

- **Reading a checkout's legacy book wrote into the checkout.** Opening it
  created a store under `.smix/` and imported the JSON into it on every read.
  It is read as a file now, and nothing is written there.

- **`--help` told people the registry was `.smix/sims.json`.** The top-level
  help, `smix down`, `smix runner up --runner-port` and `smix sim locale` all
  said so; a harness written from them read a file smix no longer writes.
  They name this machine's registry now.

- **`smix runner up` misdiagnosed a pulled-down shade as a runner that had
  fallen behind.** With the shade over the screen, it said the runner's
  accessibility connection was behind the device and recommended
  `--force` — which cycles a working runner and leaves the shade where it
  was. Reproduced on an emulator; the runner was fine the whole time.
- **A screen between two apps is no longer read as a covered one.** For a
  moment after an app is started, the runner lists only system UI, just
  as it does under a shade; the two differ in whether system UI holds the
  focus. Read without that, a fresh `runner up --bundle` reported a
  crashed instrumentation with the app about to appear.

- **On Android, a tap on a dialog's button presses it.** Present in
  10.1.0 as well. A selector tap was turned into a share of the accessibility
  tree's root and back into pixels with the display; the root was the
  union of the windows that could be read, and with gesture navigation
  and a dialog in front nothing reached the bottom of the screen —
  measured on the fixture, 1080×1396 on a 1080×2340 display, and the
  confirm pressed at y=2122, below a dialog ending at 1341. The root is
  now the display, read in the one place the runner reads it, and the
  semantics probe's tree carries the same number. This also moved every
  other act aimed by a selector — `fill`'s focus tap, `doubleTapOn`,
  `longPressOn`, `swipe: { over: }` — and the "wholly visible" share
  `scrollUntilVisible` stops on.

- **The semantics probe sees an app's own native dialogs.** It only
  heard about Compose roots, so a Compose app confirming through
  `android.app.AlertDialog` had the dialog in its accessibility tree and
  not in the probe's: `smix find` found the confirm button and `tapOn`
  said it was not there. Every window of the app process is now read
  (`WindowInspector`, public API), and one no Compose root lives in is
  walked as Views. Button text is reported as drawn (`DELETE`), as the
  accessibility reader reports it, rather than as held (`Delete`).
- **The Android runner's sources on disk are always one version.** The
  project under `~/.local/share/smix/android-runner` was unpacked over
  whatever was there and no file was ever removed, so two builds of smix
  taking turns on one machine left the union of their sources — stamped
  as one of them — and `runner up` failed compiling a file from the other
  (`Unresolved reference 'WindowRules'`). Both runner trees are now built
  beside the destination, stamped, and moved in whole; the old tree
  becomes a backup, rotated to two as the iOS one already was. Gradle's
  output and caches are kept across a sync, so an upgrade does not cost a
  cold build.
- **A tap or a round of typing that went unanswered is not sent again.**
  The transport retry resent a request after a timeout or after the
  connection closed with the request already written — so a slow runner
  was asked to act twice: an `inputText` of `mock@…` left `mocmock@…`
  in the field (reproduced on an emulator under
  host load). A POST that may have reached the runner now fails at once
  with `SentWithoutAnswer`, saying the step may already have happened;
  a GET, which only reads, is still asked again, and a request whose
  connection was never made is still retried whatever it is.
- **`inputText` on Android notices characters it did not type.** A plain
  field was judged by whether it contained the typed text somewhere, so a
  field holding extra characters passed. It is now judged by whether it
  holds what it held before with the text put in once (at the caret, not
  necessarily the end), and a failure quotes both. `/input-text` answers
  with `before` and `held` (a masked field: `beforeLength` and
  `heldLength` only).
- **The probe reports whether a View has focus and is enabled.** Its walk
  of hosted and whole-window Views wrote `focused: false` and `enabled:
  true` for every View, so in an app carrying the probe `tapOn` on a View
  field followed by `inputText` found nothing focused, every time.

- **Reading and writing a simulator's defaults works under Xcode 27.**
  `simctl spawn … /usr/bin/defaults` does not start there — the runtime
  root has no `/usr/bin` — while earlier runtimes refused the bare name.
  Locale reads and writes, clearing an app's defaults key, and the
  reduce-motion switch used the absolute path and failed; the locale read
  also took the failure for "not set". smix now tries both spellings, moves
  on only when one did not start, and reads "not set" only from `defaults`
  saying so.
- **Android: `inputText` after Enter in one field and a tap on the next
  types into the next.** The runner took the field `findFocus` returned as
  the focused one; on Compose, after Enter and a tap on the next field,
  that stayed the first field for seconds — a node that itself answered
  "not focused" — and the step was refused with `no_focused_field` four
  runs in five on the fixture. A node is taken as focused only when it
  says so.

- **On Android, an app carrying the probe no longer hides the keyboard
  from `role: keyboard`.** With the probe present the tree was the probe's
  alone, and the probe reads only the app — so the keyboard, the system
  bars and another app's dialog on top were absent rather than unread.
  `extendedWaitUntil: { visible: { role: keyboard } }` timed out with the
  keyboard on screen. The tree is now the whole screen: the
  app's windows from the probe, every other window from the accessibility
  reader, each saying whose it is. `source` still says `semantics`.

- **An emulator smix starts no longer dies with the terminal, script or
  tool that started it — the "Android Emulator quit unexpectedly" dialog.**
  It shared the caller's process group, so Ctrl-C, a deadline ending a
  script, or a harness ending a command signalled the emulator's launcher,
  which passed it on; the headless qemu aborted in its signal-time quit
  path and macOS showed the crash dialog. It now has a process group of
  its own, and `smix sim shutdown` / `smix down` return once it has quit
  rather than once it was asked to. `smix sim boot` records the boot as
  soon as it has started the emulator, so an emulator left running by a
  Ctrl-C during the wait is still one smix will stop; one that never comes
  up is stopped and the record withdrawn.

- **`smix sim list` no longer opens a shell on a phone nobody registered.**
  It read the Android release of every device adb listed, with `adb -s
  <serial> shell getprop`; an attached, unregistered phone is unreachable,
  a read included. It is listed from adb's own line, with `"registered":
  false` in `--json`, and its release is left unasked.

- **`smix record start` refuses a simulator that is not booted.** simctl
  answers "Recording started" on a shut-down simulator and later writes an
  empty file, so smix reported a recording that could never play — and the
  next ledger check said, correctly, that the device was not there. The
  simulator's state is now asked first and named in the refusal.

- **A command whose output is cut short no longer panics.** `smix … |
  head -1`, or any reader that stops early, made smix exit 101 with "failed
  printing to stdout: Broken pipe", so a script under `pipefail` read the
  command as failed. smix now stops writing to stdout and finishes; the
  exit code reports the work.

## [10.1.0] — 2026-09-19

### Changed

- **The capsule guard knows which simulator UI it is looking at.** Xcode 27
  removed Simulator.app and put Device Hub in its place; `smix capsule up`
  watched for a process named `Simulator`, so on Xcode 27 the guard never
  fired and a hard capsule was reported whatever was on screen. Measured
  rather than assumed (2026-09-19): a Device Hub window does not move to a
  simulator that boots under it — neither its selection nor its title — so
  on Xcode 27 a boot touches nothing on screen and there is nothing for the
  guard to refuse. The guard now probes both (`pgrep -x Simulator`, and
  Device Hub with its window count), decides from one table
  (`window_on_screen`), and says so in its messages: Simulator.app on
  Xcode <= 26 is the window that pops; Device Hub on Xcode 27 is reported
  and never counts. The refusal no longer prescribes `pkill -INT Simulator`,
  which kills nothing on Xcode 27. The capsule state record's field
  `simulator_app_was_running` is now `window_was_on_screen`; a record
  written under the old name still loads, since `capsule down` reads what
  an older `capsule up` wrote.

- **The Swift bridge's host tools find Xcode where it is.** Two developer
  tools under `swift-bridge/` — not the runner, not `tap_at_coord`, which
  goes through the runner's own event path and never broke — carried Xcode
  internals as fixed strings. `smix-host-hid` dlopened SimulatorKit from
  `Contents/Developer/Library/PrivateFrameworks/`, a directory Xcode 27 no
  longer has (the framework moved to `Contents/SharedFrameworks/`), so on
  Xcode 27 every `tap` and `probe` failed at dlopen. The location is now an
  ordered candidate list derived from `xcode-select -p` — the Xcode 27
  layout first, the Xcode <= 26 layout second — and a failure names every
  path it tried. `smix-capture-host` passed a literal
  `/Applications/Xcode.app/Contents/Developer` to CoreSimulator; it now
  asks `xcode-select -p` through a new one-file target, `SmixDeveloperDir`,
  that both tools share instead of each carrying its own copy.

- **Six refusals on a physical iPhone stop claiming devicectl cannot.**
  `smix` refuses `screenshot`, `start_recording`, `pasteboard_set`,
  `pasteboard_get`, `location_set` and `location_start` on a phone, and
  the reason each gave was that `devicectl` had no verb for it. Xcode 27's
  `devicectl` has one for each — `device capture screenshot`, `device
  capture screen-record`, `device pasteboard copy` / `paste`, `device
  simulate location coordinate` / `route`. The six actions are still
  refused on a phone: smix does not drive those verbs yet, and none has
  been exercised on hardware. What changed is the sentence, which now
  names the verb and says exactly that. A gate,
  `a-refusal-devicectl-outgrew`, asks the installed `devicectl` so a
  refusal cannot outlive the fact it rests on again. Driving the six is
  the next capability, not this release.

### Fixed

- **`smix run` no longer waits on whatever the machine has mounted.** Before
  it drives anything, smix asks `lsof` which process owns the runner's port
  — and asked it plainly, which lets `lsof` make the `stat` and `readlink`
  calls it uses for paths and mount points. A question about TCP listeners
  needs none of them, and any one of them can block. Measured inside this
  release's own dry-run: the query sat for 151 seconds at ~0% CPU while the
  same query with `-b` answered in 0.97 s with the same 264 lines, and three
  flows in a row died at their 120-second ceiling before printing a step —
  on a simulator that was healthy and showing the right screen. Both places
  smix asks (`smix run`'s port-owner check and `smix runner list`) now go
  through one constructor that passes `-b -w -nP`. `runner list` on the
  same machine went from 30–60 s to 2 s. What made `lsof` block that
  morning was not identified — the machine has network volumes mounted,
  which is the usual cause — and the fix does not depend on knowing.

- **The embedded store moves to kevy 6.3.0.** smix has been on
  `kevy-embedded` 6.2.2. Nineteen kevy crates moved together and nothing
  in this workspace changed to meet them: kevy's upgrade note says every
  crate and binding goes from 6.2.2 to 6.3.0 with no code change, and the
  build agrees — the only edits are the version string and the lockfiles
  that follow it.

  Four things changed in 6.3.0 and none of them can reach smix, which is
  worth writing down rather than assuming. `CONFIG SET
  notify-keyspace-events` reaching the engine, five RESP3 replies
  carrying their real types, and `GEOPOS` answering a wrong-typed key
  with an error instead of an array containing one, are all changes to
  the wire; smix holds `kevy_embedded::{Config, Store}` in-process and
  opens no port. The fourth is `HRANDFIELD`, which adds a verb and takes
  nothing away.

  The half that could have broken quietly is the data already on disk,
  because 10.0.0 shipped against 6.2.2 and users have stores written by
  it. Verified rather than reasoned about, and in both directions: a
  store written by 6.2.2 — a JSON record, a value holding bytes that are
  not UTF-8, a singleton, a set, a capsule — was opened by 6.3.0 and
  answered with all five intact, and a store written by 6.3.0 was opened
  by 6.2.2 and did the same. Both append-only logs replayed six commands
  from 326 bytes and reported clean.

## [10.0.0] — 2026-08-28

**Compose apps can be driven by id everywhere, including inside a dialog** —
if the app opts in. Everything works exactly as before without it, and says
so rather than answering worse.

smix has always perceived through the accessibility tree. For React Native
that is a faithful mirror: N real views, one node each. For Jetpack Compose
it is not — the whole UI is one `AndroidComposeView` and the nodes are
synthesised from semantics, asynchronously and lossily. That assumption cost
a shipped regression at 6.4.0, where a consumer's Android suite went from
eleven passing to twenty red while every action it judged had worked.

### Added

- **An optional in-process probe: `jp.golia.smix:smix-probe`.** One line in
  an app's debug build (`debugImplementation`), no app code, no release
  footprint. smix then reads the semantics tree itself. Measured on the
  fixture: with a Compose dialog open the accessibility tree carries **zero**
  of the app's ids and the probe carries seventeen, and `smix find
  id:compose_submit` answered `exists=false` about a button plainly on
  screen.
- **`smix tree` says which reader answered**, in `--json` as `source` and in
  the outline as a header line naming what that reader cannot see.
- **A flow can be run from XCTest and from JUnit.** `SmixFlow.parse` in both
  Swift and Kotlin reads the report `smix run --format junit` already writes,
  so a failure arrives as whatever the host framework calls one and the flow
  executes on exactly the path CI uses.

### Changed

- **A tap that cannot land is refused instead of reported as a success.** On
  iOS a modal leaves what is behind it in the accessibility tree and the
  presentation swallows touches aimed there; smix exited 0 and the app did
  not move. It now fails and names what is covering the element. A runner
  that does not report hit-testing says nothing, and silence still proceeds.
- **`smix find` adds `reachable=false`** for an element that is on screen and
  covered. It still answers `exists=true`, because it is there.
- **The probe stages the screen; the touch stays real.** Its action surface
  is only what brings a node within reach of a real touch. A semantics
  `OnClick` fires the composable's lambda with no hit-testing at all —
  measured firing through a dialog's scrim onto a button a real touch could
  not reach — so it is refused, and the refusal names what to use instead.
- **With a modal open, what is behind it is not addressable through the
  probe.** The probe can see it; a user cannot touch it.

### Breaking

- **Reading the tree returns the reader with it.** `HttpRunnerClient::get_tree`
  hands back `PerceivedTree { source, root }`.
- **Screen nodes carry whether a touch would land.** `A11yNode` has a
  `hittable` field.
- **The TypeScript addon's tree arrives in the same envelope.**
  `snapshotTree()` returns `{ source, root }`. Take `.root` for the tree.

`PerceivedTree` is breaking on purpose: the compiler asking each call site
which reader answered is the mechanism, not a side effect. A screen the
accessibility reader has gone blind on and a screen with nothing on it print
identically otherwise.

## [9.0.0] — 2026-08-26

**Flows and CLI are unchanged.** The major is one Rust enum:
`RunnerTransportError` is now `#[non_exhaustive]` and has a variant for a
refusal that names itself. If you do not match on it in your own Rust,
this is a patch wearing a major's number.

### Changed

- **`hideKeyboard` says WHICH failure it was.** A consumer met
  `runner /hide-keyboard answered ok:false — the action did not happen`
  with the keyboard unmistakably on screen, and could not tell it from
  the answer they would have got for no keyboard at all. Three
  situations reached them as that one sentence: every dismiss strategy
  ran and the keyboard stayed, XCUITest raised while looking, and the
  request context was lost. They want opposite responses — look at the
  screen, look at the runner, or do nothing.

  The route names its case now (`keyboard_did_not_close` /
  `keyboard_state_unknown`), carries what it observed (which strategies
  ran, and which element still holds keyboard focus), and the failure
  hint points at the next step for that case. An exception is no longer
  reported as evidence the keyboard is up.

  The two successes stay one answer: whether the keyboard was already
  gone or was just dismissed, the caller's next step is the same.
  **`hideKeyboard` was already idempotent** — no keyboard is `ok:true`,
  and has been — so a guard around it was never needed. The old failure
  just made it look that way.

- **The outside touch aims at the keyboard's own edge.** The strategy
  that dismisses a React Native keyboard by touching outside it used a
  flat 15% of the app frame, which on a login form is where the *other*
  field is: the touch moved focus rather than releasing it, and the
  keyboard stayed. It now taps just above the keyboard's own top edge,
  and falls back to the fixed point only when the keyboard's frame reads
  as empty.

### Breaking

- **Transport errors are `#[non_exhaustive]`.** An exhaustive `match`
  on it needs a `_` arm.
- **A refusal can name itself: `RefusedNaming { endpoint, kind, saw }`.**
  Handled by the `_` arm above; match it if you want the detail.
- **The hide-keyboard handler returns an `Outcome`, not a `Bool`.**
  Swift only, and only if you construct the server yourself.

`#[non_exhaustive]` is the "pay once" move, and it is the right one here
for the reason it was wrong for `Step`: a transport error a caller has
not heard of lands in their `_` arm, which is where it would have landed
anyway — while a verb they have not heard of would be silently skipped.

## [8.0.1] — 2026-08-25

### Changed

- **A runner that went away says so, once, instead of leaking a socket
  error per step.** A consumer's Android instrumentation was killed
  mid-suite under memory pressure, and every step after that reported
  `error sending request for url (http://127.0.0.1:22089/tree)` — seven
  in a row, reading as seven problems when it was one. A refused
  connection now names the runner, the usual Android cause, and the way
  back, and says that the steps after it will report the same thing.
  Narrow: a timeout is a runner that IS there and struggling, and
  "restart it" is the wrong instruction for that.

### Documentation

- **`smix tree --json` says what `bounds` is measured in**, which is not
  the same on both platforms: iOS frames are **points** and Android
  bounds are **pixels**. A 44pt rule compares directly on iOS; a 48dp
  rule needs `px / (densityDpi / 160)` first, which on a 440dpi device
  makes it 132px. Ported without the conversion, a size checker either
  passes everything or fails everything, and both look like a working
  checker. Asked by a consumer porting theirs from Android to iOS.
- **`smix wait-for` is named beside `extendedWaitUntil`.** The flow verb
  was the only one documented, so a harness driving the runner from
  outside a flow wrote a one-step yaml to ask "is the app up" before
  finding `wait-for` in `--help`. The choice is "in a flow or around
  one", not which is better.
- **`swipe: { over: … }` takes `fallback:`**, with an example — a flow
  driving both platforms needs it when the same element is named
  differently on each. A consumer wrote it on a guess because neither
  the guide nor the support matrix said so.
- **A bare `from:`/`to:` share is the **y** axis** with `x` centred. The
  guide said "the axis" without naming it, and a horizontal drag written
  with bare numbers runs down the middle instead — two numbers that mean
  something else rather than an error.

## [8.0.0] — 2026-08-25

**Flows and CLI are unchanged.** No verb was renamed, no flag removed,
nothing moves on the wire. The major is four Rust signatures and six new
enum variants, and two answers that are different on purpose. If you
write YAML and run `smix`, read the two behaviours below; if you depend
on the crates, [Migrating to smix 8.0](docs/migrating-to-8.md) is short.

### Changed

- **A port is checked against the device you named, before anything is
  driven.** `--device` is what a caller aims with, and nothing checked
  that the port it was paired with went anywhere near that device. An
  adb forward can point a local port at a different emulator — or at a
  phone on the desk — while every guard in §9 #1 passes, because they
  all read the `--device` string rather than asking who answers.

  It cost an hour of this cycle to find out: an investigation ran
  against `localhost:28080` believing it was `emulator-5554`, and it was
  forwarded to `emulator-5556`. Two second-hand facts disagreed for that
  hour and both were telling the truth about different machines.

  The runner cannot settle it — both runners' `/health` are byte
  identical across devices — so the authority is host-side and live:
  `adb forward --list` on Android, the process bound to the device on
  Apple. Mismatch names both sides and says which device it would have
  acted on. It refuses only for that: something serving the port that
  cannot say which device it reaches (a tunnel, the behaviour gate's
  recording proxy) proceeds with a warning, and a port nothing holds at
  all is left to the connection, which reports "no runner is listening"
  — the sentence a reader can act on. Both narrowings were taught by a
  real setup this guard had wrongly stopped.

- **`inputText` on iOS refuses when nothing has focus.** It reported
  success — eighteen characters, no warnings, no field changed — while
  Android refused the same flow by name. The wire has carried
  `Input-Dispatch-Mode` since v1 and no runner read it, so
  `--force-key-events` changed nothing; and the condition deciding
  whether to resolve focus excluded `_focused_`, the one selector the
  mode is about. Both platforms now say the same sentence.

- **`waitForAnimationToEnd` tells "could not look" from "still
  moving".** Capture backpressure inside the wait is absorbed and
  retried; a capture that never succeeds is reported as such rather than
  as motion.

- **`DeviceControl::set_animations_quiet` no longer defaults to
  success.** It returned `Ok(())` three lines under a comment saying
  that a switch reporting success while the device keeps animating is
  worse than no switch. Every backend overrides it, so the default was
  waiting for the next one to inherit a silent no-op.

- **A ledger row written by a newer smix is now read, kept, and refused —
  not choked on.** 7.0.0's release notes described an older smix stopping
  dead against a device whose ledger held a claim, and called that the
  safe direction. It was, and it was also not the whole answer, because
  nothing stopped the same thing happening again at the next row.

  Being exact about which half was inherent: **for 6.x it was.**
  `Resource` is internally tagged, serde rejects a tag it has never heard
  of, and 6.x's parser had already shipped — no row 7.0.0 could write
  would have changed that. **For 7.x onward it is not.** Forward
  compatibility can only live in the reader, and can only be added before
  the writer needs it, so it is added now: a row this binary cannot name
  parses into `Row::Unnamed` holding the row's whole object.

  It keeps the object rather than just the tag, because a reader that
  remembers the name and forgets the contents destroys the row the next
  time it writes the file back. Every `retain` in the store defaults an
  unreadable row to kept for the same reason.

  What it does not do is act. An unnamed row withholds `may_shut_down`
  even from a holder that booted the device — something is open there that
  nothing here can close — it is not a service, so nothing adopts past it,
  it counts as possibly-alive rather than dead, and it appears in the
  cleanup plan as `CleanupAction::CannotClose { kind }`. A teardown
  carrying one reports `Outcome::Failed` naming the kind, because a plan
  that silently omitted what it could not read would report itself
  complete.

  Rust API: `Lease::resources` is `Vec<Row>` rather than `Vec<Resource>`,
  `Lease::known_resources()` iterates the ones this binary understands,
  `unnamed_kinds()` names the rest, and `CleanupAction` gained a variant.

### Added

- **`swipe: { over: <selector>, from: …, to: … }`** — a swipe aimed
  inside a named element, by shares of *its* box rather than of the
  screen. A consumer with a nameable timeline still had to measure it
  (45.3–50.5% of screen height on Android, 47.7–53.2% on iOS, 49% taken
  as the overlap, and a note that a differently shaped device would need
  measuring again). Both ends resolve from one tree read, and a missing
  element is refused rather than falling back to a share of the display
  — which is how a drag that missed comes to look like one that worked.

- **`role:keyboard` in the Android tree.** The runner already knew:
  `keyboardIsUp()` reads the window type and `hide-keyboard` decides on
  it. Nothing lifted it into the tree, which is the one place every verb
  can reach, so `extendedWaitUntil { visible: { role: keyboard } }`
  worked on iOS and timed out on Android with the keyboard on screen.

- **`ACTION_PLATFORMS`** — what each kind of device can and cannot do,
  in one table both backends read. §9 #1 has required a loud refusal
  since physical devices landed; `DevicectlClient` did refuse seventeen
  actions by name, but they were seventeen sentences in seventeen method
  bodies with nothing able to say whether the set was complete, and the
  other three kinds of device were never asked. Two answers per cell,
  never three, and "refuses by name" means it can say what, why, and
  what to do instead.

### Fixed

- **The embedded store moves to kevy 6.2.** smix has been on
  `kevy-embedded` 5.4.1; 6.2.2 is current. Two majors, and no API to
  change: kevy's own record says the 1,871 public names at 5.4.1 and at
  6.0.0 are the same set, none removed and none added, and that the major
  names a milestone rather than a break. 6.2.0's one behaviour change is
  that `-0` and `0` are a single score in a sorted set, as they are in
  Redis — smix keeps key-value state and an append-only log, and has no
  sorted set.
  
  The half that could have broken quietly is the data already on disk.
  Verified rather than reasoned about: the 10.0.0 binary, built against
  6.2.2, read this machine's existing 15 MB append-only log — written by
  5.4.1 — and answered with the lease rows in it.

- **`runner up` and `runner down` on Android stop when the device is
  somebody else's, and say whose.** An Android device has exactly one
  runner: one instrumentation package, one fixed device-side port, every
  host port forwarding onto the same in-process server. Neither verb was
  ever scoped by port -- `down` did not read its `port` argument at all
  -- so `runner down --device <serial>` ended whatever runner that
  device had. Measured: it printed `host ports 60752, 28080 closed`, and
  28080 belonged to a consumer's suite, mid-batch. The ledger had
  recorded whose it was the whole time; nothing on this path read it.
  Both verbs now refuse, printing the holder's command line, and
  `--take-over` is where somebody says they meant it.

- **"Already up" now means "ours is up".** A runner another install put
  on the device answers `/health` perfectly, and `up` reported success
  while driving it. Measured: this smix is 10.0.0, what answered was
  9.0.0, and v10's `/probe` came back `not_implemented` -- which read
  out as "the probe is missing from the fixture's build". The probe was
  in the fixture. `up` now compares the running runner's version with
  its own and replaces it on a mismatch; a runner too old to report one
  is left alone, as it always was.

- **Release gates no longer leave a runner behind for the next one to
  fight.** Two `xcodebuild test` sessions against one simulator terminate
  each other's runner app; the second `Activate` then waits for an app
  that keeps being killed until XCTest's watchdog ends the session.
  Measured: the corpus gate is 26/26 green run alone and 23/26 red run
  after a gate that left its runner up — every one of those failures
  saying `runner unreachable`, which was true and about the wrong thing.
  One gate had no teardown at all; another passed `--port`, which `runner
  down` does not accept, and the argument error had been going to
  /dev/null behind `|| true` since the day it was written.

- **On iOS, asking to foreground an app that is not on the device is now
  refused instead of hanging the runner.** XCUITest's `.activate()` does
  not fail on a missing bundle — it waits on the main actor for an app
  that will never arrive, so every later request waits with it while
  `/health` goes on reporting `ok:true`, until XCTest's watchdog kills the
  test. Measured: one flow naming an Android package took twenty-three
  later flows down with it, each reporting `runner unreachable` — true,
  and about the wrong thing. smix now asks the simulator whether the
  bundle is there before asking the runner to activate it, and answers
  `APP_NOT_RUNNING` naming the app and what to type next.

- A runner answering 404 with `{"error":"not_found"}` reached the reader
  as `DRIVER_ERROR` with the wire body attached. It is an element that
  was not found, and says so — narrowly, so a genuinely broken route
  stays a driver error.

- `known-unstable-scan` returned an empty list when its file was
  missing, looped over nothing and exited 0. An empty table states that
  nothing is excused; a missing file states nothing while the corpus
  gate goes on excusing.

- Both Android clipboard actions were documented as working and have
  been refused since Android 10 sealed the clipboard to the foreground
  app.

## [7.0.0] — 2026-08-24

**Nothing moves on the wire, in the YAML verb table, or on the CLI.** The
major is one Rust API change in `smix-lease`, which is not one of the ten
ABI-frozen crates: `Resource` gained a variant and became
`#[non_exhaustive]`. A flow, a runner, a `smix` command line and a data
directory written by 6.8.0 all mean exactly what they meant. If you do not
match on `smix_lease::Resource` in your own Rust, this is a patch wearing a
larger number, and the number is the arbiter's rather than a claim about
your upgrade.

This release began as a dependency move. The ship stopped forty minutes in
on a device gate that was right, and fixing what it found is the rest of it.

### Breaking

- **`smix_lease::Resource` is `#[non_exhaustive]` and gained `Claimed`.**
  This is the whole of the major. The list has grown five times
  and adding to an exhaustive public enum is what `cargo semver-checks`
  charges a major for, so the charge is paid once rather than again at the
  next kind of thing a holder can open. Downstream Rust matching on
  `Resource` needs a `_` arm; nothing else is affected.

  **An older smix stops against a device whose ledger holds a claim**, and
  it is worth being exact about this rather than calling it a parse
  detail. It does not skip the row: it reports `unknown variant
  'claimed'` and refuses the command. That is the safe direction — a
  reader that silently ignored a resource row it did not understand could
  tear down a device while blind to something still open — but on a
  machine running both versions, 6.x will stop on any device 7.x has
  claimed. Measured rather than reasoned about: a 6.8.0 on this machine
  refused `emulator-5554` the moment 7.0.0 claimed it.
  `smix lease release <device>` with the newer binary, or removing that
  device's file under `~/.local/share/smix/leases/`, restores it. Nothing
  else in a ledger is affected, and no data of yours is in one.

### Added

- **`smix lease claim <device>` / `smix lease release <device>` — answer for
  a device this machine did not boot.**

  Gates and scripts ask `lease owner` before driving anything, and the only
  answer that let them through was "smix booted it". So a machine's own
  dedicated emulator, started by hand and sitting idle, was drivable by
  nobody: the row that made a device drivable was the same row that made it
  shut-downable, and nothing may claim to have booted what it did not.

  The way past it was `SMIX_ANDROID_SERIAL`, a per-command environment
  variable — it records nothing, it is gone when the command exits, and so
  every run made the same decision again with no way to read the last one.

  A claim grants exactly one of the two things a boot row grants: **yours to
  drive, still not yours to switch off.** `may_shut_down` and every teardown
  path keep reading only the boot row, because the claim's own content is
  "nothing here booted this". It is refused while a live session holds the
  device, and the ledger ends it when the device goes off.

  `lease owner` answers `0` for a claim as well as a boot and says which in
  words, so callers acting on its exit code inherit this without changing —
  `pick-dev-emulator` and `pick-dev-sim` were not touched, and the Android
  instrumentation gate now passes with no environment pin at all. The
  refusal messages point at the claim first and say plainly that the
  environment variable records nothing.

### Changed

- **The embedded store is built against `kevy-embedded` 5.4.1.** 5.4's
  headline is the packed row — a declared table's row stored as one
  allocation rather than a per-row hash table — and the reason to mention
  it is that it does not reach an embed. `packed-rows` is a `[server]`
  config key in kevy's server binary; the published `kevy-embedded` does
  not contain the word, and the setter behind it is neither called nor
  re-exported by the facade. A declared table would be needed on top of
  that, and smix declares none. A row here keeps the general
  representation whatever the server's default becomes.

  Nothing moves on the wire or on disk, and that was checked rather than
  read off a release note — both directions, against the 7.3 MB store one
  machine has been writing for months rather than a fixture. 5.4.1 and 5.3
  each read the same bytes to the same 258 records, byte for byte; then
  5.4.1 wrote to a copy, 5.3 reopened it, replayed clean, and returned all
  35 keys, the only one changed being the record that write touches. **A
  6.8.0 smix still opens a data directory a 6.8.1 smix has written.**

### Gates

- **Every fuzz lockfile must still satisfy the manifests above it.** The
  kevy bump left four of them pinning 5.3.0 against a requirement that now
  reads 5.4.1, and a full green CI run said nothing: no gate read those
  files, and `--locked` appeared nowhere in the workflow. The bump before
  it left the same wreck and was tidied by the next release regenerating
  everything — which reads like a convention and is really the next
  person's cargo command rewriting a file nobody checked. An unsatisfiable
  lockfile pins nothing.

  The check is `cargo metadata --locked` over every `crates/*/fuzz`. It
  deliberately does not compare versions against the workspace lockfile:
  those trees resolve independently and 332 transitive packages differ
  between them today, every one of them a valid resolution.

  Two of the fifteen fuzz crates shipped with cargo-fuzz's default
  `.gitignore`, which ignores `Cargo.lock`. Both are tracked now —
  otherwise the way to pass this gate is to stop tracking the file.

- **The A4 window verdict can report what it finds.** It died as a
  `TypeError` with this release's own ship at thirty-one minutes:
  `sorted({...})` over window packages, one of which was `None`. A window
  whose root cannot be read has no package to report — which is also why
  the branch written to tell "not attached" from "attached but unreadable"
  could never be reached, since readability was only ever asked of windows
  already matched by package. Both are fixed, readability is asked first,
  and the judgement moved into `android-a4-verdict.py` so a self-test can
  drive it on the exact payload that killed it, with no device.

- **A4 waits for the window instead of assuming three seconds.** The same
  red was a race: nine seconds after the instrumentation gate finished
  driving the same emulator, the fixture's window was attached and its
  root not yet readable. It now polls to a deadline
  (`SMIX_A4_SETTLE_S`, 30s), so a red says the window never became
  readable rather than that nothing waited long enough.

## [6.8.0] — 2026-08-23

### Fixed

- **A field named by the layout around it can be typed into again.**
  6.7.1 asked the runner for a focused field containing the tap point,
  to stop a named fill reaching whichever field held focus before. An
  app that carries the contentDescription on the wrapping layout and
  nothing on the input — how hand-written Kotlin views are written —
  resolves to the wrapper, whose centre sits on whichever child is
  tallest. Tapping a label focuses nothing, so every fill in such an
  app answered `no_focused_field`. Reported against 6.7.1 the day it
  shipped.

  A fill aimed at something not itself typeable, holding exactly one
  thing that is, now taps that one — exactly one, because with two the
  choice is a guess. And the focus check takes the named element's box
  rather than its centre: the field meant is the one lying inside what
  was named, which is still not the field stacked below it.

### Added

- **Every verb now says what it does with every selector spelling.**
  `ocrText:`, `localizedText:` and `anchored:` describe something the
  accessibility tree cannot show, so a verb either reads them above the
  resolver or refuses them by name — and the refusal says what to write
  instead. Which verb does which is one table, generated into
  [the selector guide](docs/ai-guide/03-selectors.md) from the one the
  code decides by, so the two cannot drift apart.

  Eight cells that used to fail silently are dispatches now:
  `assertVisible`, `doubleTapOn`, `longPressOn` and `inputText` read
  OCR; `doubleTapOn`, `longPressOn` and `inputText` take an anchor and
  a shift; `repeatTap` reads a locale map. The rest refuse — an OCR
  miss is not evidence of absence, and `copyTextFrom` reads what an
  element holds rather than what its pixels look like.

- `App::double_tap_at_coord` and `App::long_press_at_coord`, the
  counterparts of `tap_at_coord` for the verbs that reach a place
  rather than an element.

### Changed

- **`anchored:` parses wherever a selector parses.** It used to be
  readable only inside a `fallback:` chain, so the same spelling was
  writable in one verb and a parse error in another, and nothing said
  which. Whether a verb *reads* it is now decided in the table rather
  than by which parser happened to see it.

- **`inputText`'s mapping form takes any selector, not only `id:`.**
  `text:` is what to type, so it cannot also name the element — but a
  field addressed by label, role, OCR or a fallback chain simply could
  not be typed into, and the guides said otherwise.

- A verb handed a form it does not read now fails with that reason
  before it does anything, rather than resolving against the tree,
  finding nothing, and reporting the target absent.

## [6.7.1] — 2026-08-22

### Fixed

- **`localizedText:` now works in every verb that takes a selector.** It
  is rewritten to a plain `Text` selector by a pure function of the
  current locale, and three of the twelve verbs called it — the rest
  handed the locale map to the resolver, which matches nothing against
  one. Measured: the same element found by `assertVisible` and not by
  `longPressOn`, same selector, same screen.

  The gate selectors are the more serious half. `when.visible` /
  `when.notVisible` probe through the same path, so a gate written
  against a locale map fired because the question went unasked — a
  wrong branch taken in silence rather than an error anyone sees.

- The guides said "any selector position accepts `ocrText:`" directly
  above the list of the four verbs that fire it. They now say which
  verbs read it, and what the others do instead.

## [6.7.0] — 2026-08-22

### Fixed

- **A fill into a masked field is no longer judged to have landed
  nowhere.** A password field's accessibility node reports one bullet
  per character and never the characters, so the read-back — which
  compares the node's text with what was typed — was false for every
  such fill that ever worked. Masked fields are now judged by how much
  longer they got, keyed on the node reporting itself as a password
  rather than on the text looking like a mask: a plaintext field holding
  `aaaa` is still checked by content.

- **A named fill goes to the field it names.** `fill` taps the field to
  focus it and then asks the runner to clear and type, and the runner
  acted on whatever held focus at that instant. Focus does not move
  synchronously with the tap, so both halves could still reach the
  previously focused field — the characters landed in the wrong field
  and the wrong field was emptied first. The request now carries where
  the caller tapped, and the runner waits for focus to reach that field.
  A scalar `inputText`, which names no field, still means "wherever
  focus is". `clear` had the same shape and is fixed with it.

- **A `fallback:` chain is tried layer by layer in every verb.** It
  worked in `extendedWaitUntil`, `tapOn` and the OCR probe, and matched
  nothing anywhere else — `assertVisible` with a chain failed on both
  platforms. Order is a promise: `[id, text]` prefers the id even when
  both match. Where a verb returns every match, a chain now gives the
  first layer that matched rather than the union. A layer whose pattern
  cannot compile no longer discards the layers after it.

- **A failure says which step it happened at.** Errors read
  `step N (verb): …`, and a `STEP N: verb → FAILED` line joins the
  skipped one. A subflow's inner step is named once; the `runFlow`
  containing it does not claim the failure.

### Changed

- **An absence check refuses to pass on a question it never asked.**
  `assertNotVisible` and `waitForNotVisible` now fail loudly when the
  selector contains `ocrText`, `localizedText` or `anchorRelative` —
  forms this layer does not read from the accessibility tree. They
  matched nothing, and "matched nothing" was reported as "absent":
  `assertNotVisible: { ocrText: 'smix fixture' }` passed against a
  screen showing those words. A chain counts too, since a chain that
  was not evaluated to the end says nothing either. `assertVisible`
  keeps failing as before but now says which part was never checked.

  If a flow relies on one of those passing, it was not checking
  anything; name the element by `id`, `text`, `label` or `role`, or use
  a verb that evaluates the form — `tapOn`, `extendedWaitUntil`,
  `scrollUntilVisible`.

- `localizedText` inside a `fallback:` chain is now desugared. The layer
  used to stay a locale map, match nothing, and let the chain fall
  through to the next one, so the locale the author wrote was never
  consulted.

### Added

- A test that every selector form either resolves or is listed as
  unresolvable with a reason — and that each listed reason is still
  true. `Fallback` spent its whole existence matching nothing because
  the resolver said the adapter would handle it and nothing checked.

- The Android behaviour gate drives a masked field (A9) and a fill that
  names a second field while another holds focus (A10). Its assertion
  count is derived rather than typed; it said 9/9 while the file held
  nine and would have gone on saying it while holding ten.

## [6.6.0] — 2026-08-21

### Added

- **`smix-contract`** — what an app owes, with an id, so coverage can be
  reconciled. It reads contract files and per-platform claims and
  answers three sets: which requirements nobody claims, which some but
  not all of the expected platforms claim, and which all of them do.

  It reports who **claimed** a requirement and never that anyone
  verified it. Those are different words: a claim says a suite means to
  cover something, not that the test is good, that it passed, or that
  two platforms' tests check the same thing — the last of which is not
  mechanically decidable. Reporting it as coverage would make this one
  more cheap signal standing in for the thing to be proven.

  What it refuses matters more than what it parses. An entry with no id
  cannot be claimed by anything. An entry with an empty statement passes
  a check for the field and stands for nothing. One id on two entries
  makes every claim on it ambiguous. A claim naming an id no contract
  carries leaves the requirement it meant looking unclaimed while
  somebody believes they are covering it. Each refusal names the field
  and where it was read.

  **A test declares what it covers in a comment:** `// covers: CTR-0001`,
  above the case. A comment rather than an annotation, because an
  annotation would require the product's unit-test target to depend on
  smix — which inverts what this is for. One line may claim several ids,
  case and spacing are forgiven, and `coverage:` is not: forgiving a
  different word would stop "looks like a claim" and "is a claim" being
  tellable apart.

  **The whole tree reconciles at once**, in every notation it holds —
  contracts in a file, claims in a file, claims in the source. A source
  file's platform is read from its path and refused when the path does
  not say, because guessing wrong makes a requirement covered on one
  platform read as covered on both.

  **A ratchet forbids losing coverage without demanding more of it.** A
  platform that used to claim a requirement and does not is a failure. A
  new requirement nobody covers yet is not — that is work to do, and
  calling it a failure would be a coverage target wearing another name.
  A deleted requirement is said out loud and does not block. The baseline
  lists ids and platforms rather than a count, so losing one shows up in
  a diff as a line with a name on it.

  **The verdict names what to act on and carries no percentage.** Each
  line gives the requirement, the sentence it stands for, which platform
  is missing, and where the claim that exists was read. There is no score,
  and a test asserts there is none: a percentage is met by writing claims
  rather than by covering anything, and adding one later should be a
  deliberate act against a test.

### Fixed

- **`back` now taps the way `tap` taps.** `XCUIElement.tap()` dispatches
  through Apple's gesture recognizer chain, and this repository has
  measured that chain failing to reach handlers a raw IOKit touch
  reaches — which is why `/tap` carries a synthesized-touch mode at all.
  `back` never had it.

  The failure it fixes was a corpus flow that failed on CI and passed
  everywhere else: the right button (identifier `BackButton`), hittable,
  tapped, and the title unmoved for the full budget on both strategies,
  while the same flow passed on retry. A hittable correct button that a
  tap does not move is the shape that mode exists for.

  It is a second strategy, not a replacement. The ordinary tap runs
  first and unchanged, so nothing that works today takes a different
  path.

- **`runner cycle` says it has no Android path instead of answering
  about iOS.** It took neither a platform nor a device, dispatched into
  the iOS path, and read iOS's `state.json` — so typed against an
  Android runner it looked in another platform's records, found
  nothing, and answered "no runner recorded". A consumer reported that
  sentence as a state problem, because that is what it reads as. The
  verb had never worked there: there is no `cycle` in the Android
  runner at all.

  It takes `--platform` now, the same shape `down` and `up` use, and
  refuses Android by name with the two commands that do the job.

- **`/back` says what it saw.** `settledBy: gaveUp` reported a spent
  budget and nothing else, covering "there was no back button", "it was
  tapped and the title never moved" and "the edge gesture did nothing"
  with one word. The response now carries a `saw` field — which button,
  whether it was hittable, the title before and last seen, and how many
  frames had no navigation bar — on every path, not only the refusals.
  A green run is where you find out which strategy carried it.

## [6.5.0] — 2026-08-21

6.4.0 replaced three answers that came back `ok` without being asked with
predicates that read the result back. On a Compose app those read-backs
returned false failures: a consumer's Android suite went from 11 of 20
passing to 20 of 20 red, and every action judged failed had in fact been
performed. That is worse than what it replaced — "did it and said it did
not" blocks everyone, where "did not and said it did" only misleads.

Three separate causes, each reproduced here on a Compose screen before
being touched:

- the read-back never refreshed the node, so it read the value the field
  held when the framework handed the node over — the value from before
  the typing. The tree walk in the same file has carried a comment about
  exactly this since it was written.
- `findFocus(FOCUS_INPUT)` is the wrong instrument on Compose, which
  keeps focus in its own semantics layer. On a freshly composed screen it
  comes back empty about a field the tree reports as focused in the same
  instant, with the IME already up. That is the "first fill on a screen"
  shape.
- `pressBack()` returns whether the key event was injected, not whether
  the keyboard went. It answered false with the IME gone from the window
  list one call later.

### Fixed

- **`/input-text` no longer refuses fills that landed.** The node is
  refreshed before it is read, the read is repeated until the characters
  are there or two seconds pass, and it is the same node that was typed
  into rather than a fresh focus query. A Compose field publishes to its
  accessibility node asynchronously; a consumer measured 17, 15 and 0
  characters from one action, so no single instant can answer the
  question.
- **`/input-text` finds focus a second way when the first has nothing.**
  The framework's input-focus query is still asked first. When it is
  empty, the window tree is walked for a focused node that accepts text —
  which is what the tree route already does, and it costs a traversal
  only where the cheap answer failed.
- **`/hide-keyboard` judges by the window list, not by `pressBack`.**
  The IME's own window is the evidence, and it is the same evidence the
  no-op decision already reads. The wait is because the dismissal is
  animated and outlives the key press by a frame or two.

### Changed

- **Step lines print as each step starts.** They were all written before
  the first one ran — a listing wearing the words "per-step progress".
  A failure then landed after the whole list and read as having happened
  at the last step; a consumer attributed a failure to the wrong verb on
  that evidence and reported it against the wrong route. The last `STEP`
  line in a log is now the step that was in flight. The count moves to
  one `flow: N steps` line, and `STEP N: … → SKIPPED: <reason>` is
  unchanged.
- **`hideKeyboard` answering `ok` now means the keyboard is gone**, not
  that a key event was injected. Flows that treated its `ok:false` as
  informational will see fewer of them.

### Notes

- The fixture app gained a Compose screen, and the release gates drive
  it. That is the root fix rather than a test addition: 6.4.0's gates
  only ever drove an `android.widget.EditText`, whose accessibility
  semantics are the simple case, so a predicate true of that and false
  of Compose could not be seen. A gate cannot find what its subject
  cannot exhibit.
- No migration. Nothing on disk or on the wire changed shape.

## [6.4.0] — 2026-08-19

Three answers that came back `ok` without having been asked anything. A
consumer driving a fresh Android emulator reported the first two; the
third turned up underneath them, and it is the one that had been hiding
the others.

`input text` types into whatever holds focus and cannot report that
nothing did, so the handler dispatched it and answered OK unconditionally
— a fill onto a screen with no focused field typed into nothing and said
success. `hideKeyboard` had no keyboard to hide and pressed back anyway,
which with nothing to close closes the app: `ok:true`, and the fixture
app on the launcher. And `runner up` read `/health`, which says the HTTP
server answers and nothing about whether the instrumentation still sees
the device — so a runner whose accessibility connection had gone stale
was reported as already up.

Underneath all three: the socket read those predicates are built on never
got an answer. It waited for a close the runner does not send, on a
deadline that raced the runner's own five-second one. `automation_sees_an_app`
has been passing everything since the day it was written, because it had
nothing to judge.

### Changed

- **`hideKeyboard` does nothing when no keyboard is up, instead of
  pressing back.** The old behaviour pressed back unconditionally; with a
  keyboard up that closes the keyboard, and with none it closes whatever
  is in front. A flow that dismisses a keyboard defensively — iOS needs
  it, the keyboard covers the button the next step taps — was backing out
  of the app on Android and reporting success. It now reads the IME's own
  window from the same list `/windows` serves, and still hides a keyboard
  that is up.
- **`/input-text` waits for a focused editable field and reads the field
  back afterwards.** It used to answer OK whatever happened. It now
  answers `no_focused_field` when nothing takes focus within two seconds
  — the tap that focuses it lands immediately before, and a cold IME
  needs a moment, which is why the second fill on a screen always worked
  — and `text_did_not_land` when the characters are not in the field
  afterwards. A flow whose fill was going nowhere now fails where it used
  to go green.
- **`runner up --platform android` refuses a runner whose view of the
  device is stale, and `--force` recovers it.** The flag was documented
  in the shared CLI help and never reached the Android path. The refusal
  names what is in front, what the runner sees instead, and the command
  that fixes it.

### Fixed

- **The runner-facing socket read now reads to `Content-Length` on a
  deadline past the runner's own.** It read to EOF, and the runner
  announces `Connection: close` and then leaves the socket open; its
  five-second deadline raced NanoHTTPD's five-second `SOCKET_READ_TIMEOUT`,
  which is how long a connection is held waiting for a second request on
  it. Every predicate built on that read has been answering "cannot tell"
  on every real device.

### Notes

- No migration. Nothing on disk or on the wire changed shape; the CLI
  surface gained no verb and lost none.
- Flows that were passing while typing nothing, or while backing out of
  the app, will now fail. That is the point of the release, and it is
  worth expecting: a green flow built on either defect was green without
  having done the thing it describes.

## [6.3.0] — 2026-08-18

A flow that ran green came back as `left no attempt record` in the middle
of a release, and the gate was right to stop: the record it reads had
been overwritten by another smix on the same machine.

Flow attempts were one machine-global blob, rewritten whole, on a write
that skipped itself when someone else held the store lock. Three ways to
lose a record fall out of that shape, and the gate cannot tell any of
them from a flow that never ran — a write skipped as busy, with no next
attempt to persist it, because `smix run` records once and exits; a
read-modify-write split across two lock intervals, so the second writer
put its own snapshot back over the first; and a 32-entry cap on a shared
list, where a neighbour's traffic could evict a record before its reader
arrived.

### Changed

- **A flow's attempt record moved from the shared blob `one:flow-attempts`
  to a key of its own, `attempt:<flowName>`.** Put, trim and sync now
  happen inside a single `Store::open` — blocking, not best-effort.
  Waiting a few milliseconds behind a neighbour is what makes the record
  exist at all. Two smix processes recording different flows no longer
  overwrite each other, and the cap evicts by age rather than by whoever
  wrote last.
- **Reads merge the old blob, so upgrading keeps the history.** The
  singleton is read, never rewritten — migrating it would mean writing a
  whole blob again, which is the shape being removed. Records written
  before this version have no timestamp and are treated as the oldest.
- **Downgrading is one-way for this data.** A 6.2.x smix reads only the
  old blob, so diagnostic records written by 6.3.0 are not visible to it.
  Nothing else is affected: this is `smix diagnostic dump`'s recent-flows
  section and the retry attribution a release gate reads from it. Older
  records stay readable in both directions.
- **kevy-embedded 5.1 → 5.3.** Both intervening releases state nothing
  changed on the wire and that a 5.1 data directory opens as-is in either
  direction; what moved is the wasm feature set and the Lua dialect, and
  smix uses neither.

### Gates

- Two concurrency gates that fail on the parent commit with their own
  wording rather than a compile error: a neighbour's record surviving
  this process recording its own, and a record written while a neighbour
  holds the store lock.
- The cap gate cannot be red on the parent commit — the old in-process
  cap satisfied it — so its three assertions were each falsified by
  mutation instead: raising the limit, reversing the trim order, and
  reversing the returned order.

`subprocess_ring` keeps its best-effort write. It runs after every
`xcrun simctl` call, losing one diagnostic record there is acceptable,
and blocking that path behind another process is not.

## [6.2.0] — 2026-08-17

Two releases in one. The device under your hand belongs to someone, and
Android was being driven as if it were an iOS simulator with a different
name.

A second person driving smix on the same machine took its emulator out
from under a release a dozen times in one day, and two release gates
picked their device instead of ours — because the ledger that answers
"did smix boot this" existed for simulators and had no Android half.
Separately, a consumer moving an app off raw adb hit five gaps that were
two design faults wearing five hats: the platform was an argument that
defaulted to iOS rather than a property of the device you named, and the
same capability was reachable through a flow and refused from the CLI.

The v6.1 device-ownership work is folded into this release and is not
published on its own.

### Added

- **The boot-ownership ledger covers Android emulators.** "Did smix boot
  this device, and may it stop it" had an answer for simulators and none
  for Android: `Boot` and `Shutdown` were `simctl`-only, so an emulator
  had no smix-owned boot path and nothing recorded who started it. smix
  now boots and shuts an emulator it owns, records that it did, and
  refuses to stop one a person booted by hand. The ledger was already
  platform-neutral; only the wiring was missing.
- **`smix session state`** — a read-only report of which device the
  session is bound to (`bound` / `udid` / `port`). It is the one verb
  that answers without a bound app, reading the session directly rather
  than through an open app.
- **`smix diagnostic dump`** — surfaces what the bound runner has open,
  as a thin pass-through to the runner's diagnostic endpoint.
- **MCP `diagnostic-dump` and `session-state` tools** — the two verbs
  above through the external-agent surface. `session-state` is the only
  tool that answers unbound; neither opens nor closes a session, so they
  do not overlap the write path `launch_app` already owns.
- **`smix run --platform` is optional and inferred from `--device`.**
  When omitted, the platform is read from the named device's registered
  kind — emulator or physical-Android to Android, simulator or
  physical-iOS to iOS. An explicit `--platform` still wins, for a device
  that is not registered.
- **A dedicated device per project, resolved without `--device`.** `smix
  init`'s alias, omitted, is now derived from the project directory's
  name rather than always `"dev"` (two projects no longer register as the
  same alias), and init records that alias as the project's default. The
  record is a pointer, not a fact: a `project-device:` namespace in the
  machine store maps the project's path to an alias string. What the
  alias resolves to (UDID, kind, opt-in) stays in the machine registry —
  the pointer may live with a project, the facts may not (§9 #9), and it
  is machine-scoped, not committed. `smix run` with no `--device` then
  resolves the project's default: explicit `--device` wins, then the
  pointer, then the old iOS-default behaviour for anyone without one. It
  never reaches for whatever is attached, and the platform is still read
  from the resolved device.

### Changed

- **`smix run` reads the platform from the device, not a default of iOS.**
  `--platform` used to default to iOS regardless of `--device`, so an
  Android flow's `launchApp` was dispatched to `simctl` (`Invalid
  device: emulator-5560`) even when the registry knew the device was an
  emulator. Naming an unregistered device with no `--platform` is now an
  error that says to register it or pass `--platform`, rather than
  silently guessing iOS. With the platform inferred, Android `launchApp`
  runs `am start` as it always could and brings the app to the front —
  the earlier `ok: true` with nothing foregrounded was the mis-inferred
  platform, not a missing capability.
- **CLI verbs dial their driver from the device, as flows always did.**
  `fill`, `find`, `tap`, `tap-then-screenshot`, `wait-for`, `scroll`,
  `swipe`, `swipe-between`, `press-key` and `hide-keyboard` went through
  a hardcoded simctl driver regardless of `--device`, so `smix fill` and
  `smix find text:` answered `501` on an Android runner while the same
  device's flow `inputText` worked. Each now selects the driver by the
  device's platform. `tree`, `describe` and system-popup reads stay
  platform-neutral — they already spoke the same wire on both.
- **`tree`'s human-readable outline prints element text.** It read only
  identifier and label, which was enough for iOS (whose serializer sends
  label/value/title and no `text`) and blind on Android (whose `text`
  attribute carries the words, so a button reading "SUBMIT" showed
  nothing). Text now prints when non-empty; iOS output is unchanged.
- **A device is the ledger's answer or the caller's, never the first one
  `adb` lists.** Resolution no longer falls through to whatever emulator
  `adb` happens to enumerate first, and the six smoke scripts stopped
  defaulting to `emulator-5554` and `emu kill`-ing it on teardown,
  whoever it belonged to. One teardown rule now covers both platforms.
- **The `--device` help no longer claims it does not change dispatch.**
  For verbs that behave differently by platform, `--device` now decides
  the driver, and the help says so.
- **The MCP server says what smix drives, not just what it drives.** Its
  introduction opened "smix drives an iOS Simulator" — true of that one
  server (it binds one simulator via `SMIX_UDID`) but read as the whole
  product. It now says so: this server drives one iOS Simulator, and
  smix's CLI drives Android emulators and registered physical devices
  too, with a `--device` and the platform read from it.
- **The adb-guard refusal leads with smix.** Blocking an unpinned adb
  command, it now names smix first — the intended way to drive a device,
  which takes the device up front so a bare command cannot fall through to
  an attached phone — and keeps pinned raw adb as the fallback.

### Fixed

- **Landscape visibility is judged in the right space.** The tree
  serializer intersected a live landscape node's frame against a portrait
  `appFrame` cached at launch, so nodes past the portrait width were
  reported `visible: false` on a landscape-locked app (a counter at
  x=407 went false while siblings inside 402 stayed true). Visibility is
  now computed against the snapshot's own root frame, mirroring the
  Rust `is_visible_enough`, and the stale cached-frame path is removed.
  This is the sense-side companion to 6.0.0's act-side coordinate-space
  fix.
- **A stale lease no longer locks smix out of a device it owns.** Device
  ownership is decided through `smix_lease::assess`, which already
  distinguishes "someone is using it" from "someone used it and left",
  so a lease whose holder has exited no longer refuses a legitimate
  shutdown.
- **`smix sim shutdown` reads the boot row it claimed to.** A comment
  said the boot row recorded who may shut the device down; the code shut
  it down without ever reading the row. The rule now lives in the
  behaviour, not only in the prose.

### Gates

- `v6.1-c1-who-booted-this-emulator-e2e` — on a real device: smix boots,
  the ledger answers `booted by smix`, smix shuts it and the row
  disappears; the same emulator booted by hand is refused, `rc=1`, and
  stays up.
- `v6.1-c5-two-devices-one-is-not-yours-e2e` and
  `no-script-picks-a-device-by-accident` — a second person's device is
  not the one a smix script reaches for.
- `contract-scan` runs on a bare checkout — a gate that reads the
  development record used to error where that record is absent, which is
  any clone but the development machine.
- `v6.2-c1-platform-from-device-e2e` — a byte-identical flow (only the
  appId differs) runs on iOS and Android with no `--platform` and both
  foreground the app.
- `v6.2-c3-capability-parity-e2e` — `fill` and `find` reach the CLI on
  Android (`rc` 0, not `501`) exactly as through a flow.
- `v6.2-c4-env-interpolation-e2e` — `--env` and `${NAME}` on both sides:
  a supplied variable lands as its value, an undefined one fails with
  `undefined variable` and leaves the field untouched rather than typing
  the literal. Both sides are proved by mutation. (The single-machine
  interpolation path was already sound on `develop`; the symptom a
  consumer reported was against a 5.1.0 build that was never published.
  This gate keeps the path from regressing.)
- `v6.2-c5-tree-text-e2e` — the outline carries `text` on Android and
  does not sprout an empty `text=` where a node has none.
- `generated-artifacts-are-load-bearing` and `napi-dts-fresh` — every
  file that declares itself auto-generated is covered by a freshness
  gate. The napi loader's `index.d.ts` drifted between two ships
  (`swipeAtCoord` reached the Rust binding and not the `.d.ts`) with no
  gate watching it; now regenerate-and-diff catches that shape.
- `v6.2-c6c-landscape-visible-e2e` — three nodes on a landscape stage
  assert `visible: true`; the pre-fix portrait rectangle makes the gate
  red.
- `v6.2-c6d-attach-on-device-e2e` — the attach retry, watched on a
  simulator through a compile-time injection seam (`up_on_with`, not a
  runtime switch on the shipped path): an injected first-attempt timeout
  drives a real `simctl launch` foreground and a real second attach, and
  the runner it brings up then drives the fixture. This closes the
  [5.0.0] "not watched on a device" note.
- `v6.2-c7-two-platform-flow-e2e` — the exit gate: one byte-identical
  flow (only the appId differs, portable selectors only) runs end to end
  on both platforms, with no `--platform`, threading launch-to-front,
  platform inference, CLI `fill`/`find`, `--env` supply, and Android's
  text-bearing outline.
- `project-pointer-holds-no-facts` — the per-project device pointer holds
  only the alias string; a paired scan refuses any device fact (UDID,
  kind, opt-in, runner port, lease) in its writer, so the pointer cannot
  quietly become a second place facts live.

## [6.0.0] — 2026-08-16

A tap that reported success while nothing moved, and the half of an
escape hatch that never reached a surface.

A consumer drove a landscape screen and watched every `smix tap` answer
`landed inside: <the button>` while a pixel-by-pixel diff found the
screen byte-identical. Six rotation mappings, all reasonable, all
useless — because the error is applied *after* the caller's input.

The point is computed against `XCUIApplication.frame`, which is the
app's own landscape space, and the synthesised event was stamped
`.portrait` at six call sites. That stamp decides which space the
coordinates are read in, so `x = 437` of an 874-wide layout arrived read
against a 402-wide screen. The device had not rotated at all: the
framebuffer stays portrait with the app's landscape layout drawn rotated
inside it.

Which repair it took was not the one the analysis pointed at. Stamping
the event with the app's orientation — the obvious move — changes
nothing at all on a device. `XCSynthesizedEventRecord`'s interface
orientation does not participate in mapping coordinates. What lands is
rotating the point into the device's space and leaving the stamp alone.

### Breaking

- **`FailureCode` is `#[non_exhaustive]`, and gained `COORDINATE_SPACE_MISMATCH`.**
  A `match` over every arm no longer
  compiles without a catch-all; add one. `cargo semver-checks` called
  this a major and it is right — an exhaustive public enum cannot grow.

  The attribute is the reason this is the last time. Two codes arrived in
  two releases, and on an exhaustive enum each one costs a major, which
  is the wrong price for smix naming a failure more precisely. From here
  a new code is additive.

  The guard that made a new variant fail to compile moved inside
  `smix-error`, because from outside `non_exhaustive` would have made it
  accept anything — an escape hatch nobody checks the far side of.

- **`DriverError`'s discriminant moved from 9 to 10.**
  Only matters to code that transmutes or persists the numeric value; the wire form is
  the SCREAMING_SNAKE string and is unchanged.

### Fixed

- **Landscape taps reach the app.** Every synthesised touch — tap, tap
  by id, long press, swipe, system-popup buttons, and the RN daemon-proxy
  path — now converts its point from the app's space to the device's
  before delivery.

### Added

- **`swipe` takes coordinates, on every surface.** `smix swipe --from
  50%,80% --to 50%,20%`, `swipe_from` / `swipe_to` through MCP,
  `swipeAtCoord` in the TypeScript SDK and the napi binding. Section 9 #3
  of the charter authorises two coordinate escape hatches on the same
  grounds; `tap`'s reached the surfaces at 5.0.0 and `swipe`'s did not,
  while `docs/ai-guide/verb-parity.md` ticked both platforms for it. A
  reader following the guide wrote a flow that could not be written.
- **`GET /coordinate-space`** on the runner — read-only, synthesises
  nothing. Reports the app frame, the snapshot root frame, the device
  orientation, the orientation stamped on synthesised events, and
  whether a point will be read in the space it was computed for. The
  runner could describe the screen and touch the screen and had no way
  to say whether those were the same space.
- **`COORDINATE_SPACE_MISMATCH`**, a failure code of its own. Distinct
  from `TAP_MISSED` because the two send a reader somewhere different: a
  miss invites another attempt with a better point, and here there is no
  better point.

### Changed

- **`aimed inside`, not `landed inside`.** What the runner computes is
  geometry — every named element whose frame contains the point, as the
  snapshot describes it. It is evidence about the aim and never was
  evidence of arrival. Two guide passages claimed the stronger thing;
  one of them told the reader that an unchanged screen meant the fault
  was in their app.

### Gates

- `a-tap-proves-aim-not-arrival` — no surface may say a successful tap
  proves the touch arrived, and the surfaces must state what it does
  prove. Both halves, because banning phrasings is satisfied by silence.
- `an-authorised-hatch-reaches-every-surface` — every hatch §9 #3
  authorises is present on all four surfaces (CLI, MCP, TypeScript SDK,
  napi), and every coordinate API it does not authorise is absent from
  all of them. The second half is what keeps the gate from reading as a
  licence to add more.

## [5.0.1] — 2026-08-14

Help text, and a gate for the axis it was on.

A reader of 5.0.0 found `smix tap --help` describing `--ocr-locale` with
`--port`'s sentence while `--port` itself was blank. It was not a typo:
`--port`'s doc comment sat above the field *before* it, because a field
had been inserted between a comment and the thing it described, and clap
reads the comment as the new field's. Nineteen more flags were blank the
same way — the reader saw the ones on commands they happened to run.

### Fixed

- **Twenty flags and positional arguments now say what they do.**
  `--port` on twelve commands, `--json` on three, and `--text`,
  `--direction`, `--udid`, `<MODE>` and `<ARGS>`, each of which sat first
  in its variant where the `///` above it belongs to the command.

### Gates

- `every-flag-says-what-it-does` — every `#[arg]` field carries a
  description, `hide = true` exempted by name. It found five of the
  twenty by reading the source rather than the rendered help, which is
  where the last five were invisible.

## [5.0.0] — 2026-08-14

**The major is the arbiter's, not the plan's.** Everything here is
additive, and `cargo semver-checks` still says major: two public structs
gained public fields, so any code constructing them with an exhaustive
struct literal no longer compiles. Nothing was added to justify the
number — the number was read off the gate, and the two structs are named
under **Breaking** below. If you never wrote either literal, this is a
minor release wearing a bigger number.

The content is one consumer report, answered. A team driving a simulator
for a day sent four things they had hit; three were defects and one was a
capability that did not exist. What the first one cost them is the shape
worth reading: `/health` answered 200, `/tree` was dead, and
`smix runner up` read only the first and returned success — so the one
command that could have recovered the runner was the one refusing to.
They worked around it three times by hand. The runner had been saying
"reinstalled out from under the runner" the whole time; nothing asked it.

### Breaking

- **`smix_capsule::runner::UpOptions` has a new public field**,
  `force_recover`. Constructing it with `..Default::default()` is
  unaffected; an exhaustive literal needs the field. This one was
  avoidable — the file's own comment says a new field breaks every
  existing literal, and says it next to the function that exists because
  of exactly that.
- **`smix_mcp::SelectorParams` has three new public fields**: `point`,
  `fallback`, `locales`. Same rule, same fix. These are what let a
  coordinate, a chain and a recognition language be named over MCP at
  all, so there is no version of this release without them.

### Changed

- **`smix runner up` no longer reports success when the session behind
  `/health` is unusable.** It used to print `runner already up` and exit
  0 whenever the port answered. It now asks whether the session works,
  and when it does not it exits non-zero naming both facts and the
  command that recovers it. `--force` runs that recovery for you — the
  same in-place cycle `smix runner cycle` does, and it does **not** reach
  a runner recorded for another device or one the store has no record of.
- **A bring-up that runs out of time now tries once more**, with the app
  foregrounded first and the runner attaching to it rather than launching
  it. At most once, and the second attempt starts a fresh clock, so the
  worst case is twice `SMIX_RUNNER_UP_TIMEOUT_SECS` rather than once. It
  does not happen on a physical device (no `simctl launch` to foreground
  with), without `--bundle`, or when the attempt already was
  `--no-launch` — each says which it is rather than skipping quietly.
- **`smix_use` answers `already driving` only when the session works**,
  for the same reason, and names `smix runner cycle` when it does not.

### Added

- **`smix tap --then-screenshot <OUT>`** and **`smix_tap_then_screenshot`** —
  tap and frame in one call, for UI that does not wait. What this saves is
  measured rather than assumed: the wire is 423 ms (a tap 336, a frame
  from the runner 88) and the UI that prompted it lives 3000, so what it
  removes is the turn between two calls, not a round trip. On a simulator
  it also takes the frame from the process that tapped — 88 ms rather
  than the ~325 ms of going out to device tooling. It reports which route
  took the frame and how many milliseconds after the tap it landed. A tap
  that fails writes nothing.
- `smix_capsule::runner::probe_session` / `probe_session_for` /
  `SessionProbe` — "can this session be driven", as a question that can
  be asked, optionally about a named app.
- `smix_capsule::runner::decide_already_serving` /
  `decide_after_timeout` — the two judgements above as pure functions, so
  every row of them is reachable without a device.
- `smix_sdk::tap_then_capture_with` / `App::tap_then_capture` /
  `CapturedAfterTap`, and `smix_runner_client::HttpRunnerClient::screenshot`.
- `smix_driver::transport_to_failure` is now public — what a transport
  error means to a caller, in one place rather than two that drift.

### Gates

Three, each with a harness of its own and each rule removed once to watch
its case go red:

- `health-is-not-a-session-check` — every `health_ok` call site says
  whether it is making a decision, and the ones that are must also ask
  whether the session works. Silence is not a way to become exempt.
- `probes-name-the-app` — a probe either names the app it is asking
  about or carries a reason it cannot.
- `tap-then-capture-is-one-path` — the combined action has one
  implementation, both surfaces reach it, and the frame comes from the
  runner. None of that is visible to a behaviour test.

`mcp-cli-parity-scan` also asks a stricter question now: a declaration
ending in a flag is checked by the flag being listed in that command's
help, rather than by the command running with `--help` appended — which
a value-taking flag cannot survive.

## [4.2.0] — 2026-08-12

A rule changed on 6 August and four things went on saying the old one.
`llms.txt` — the first file an agent reads — still opened with
"simulator-only ... never a physical device" two majors after physical
devices became a first-class backend. A guard meant to keep an install
off a physical phone let one through. A device left running had nothing
on the machine able to say who turned it on. And the document that says
what is being worked on had a shape the contract could not describe, so
its absence read as carelessness rather than as waiting.

None of it was failing. Every gate was green, and each was right about
what it asked.

### Added

- `smix lease prune` asks whether the device is actually on. Three
  answers rather than two: on keeps the ledger, off clears it, and
  *this machine cannot tell* keeps it. An Android serial and a phone
  are not in `simctl`'s list at all, and unlisted must never collapse
  into off.
- `smix_lease::prune_verdict` / `PruneVerdict`, the judgement above as
  a pure function — fed the device's state rather than going for it.

### Changed

- `smix runner up` boots the simulator itself and records that it did.
  It came up either way, because `xcodebuild test -destination platform=
  iOS Simulator,id=…` boots it as a side effect — but nothing then said
  who turned it on, so `smix lease owner` exited 3 for a device that was
  plainly running. Anything reading that code, including release
  tooling, saw a working simulator as busy.
- `smix down` keeps the ledger when a close fails. It used to delete it
  regardless, which meant a failed shutdown left the device running and
  removed the only record of it. `smix lease reconcile` has always drawn
  this line; the two verbs now answer the same situation the same way.
- The plugin's adb guard judges **one command at a time**. It matched a
  pattern against the whole Bash call and then read a word out of the
  whole Bash call, and the two could land on different commands:

      adb -s emulator-5554 shell getprop sys.boot_completed
      adb -s <a physical serial> install -r app.apk

  was allowed, because the emulator pin on the first answered for the
  second. Five shapes of that were reproduced, including `rm -rf` on a
  phone. The mirror image refused honest work: a `curl -s <url>` beside
  a legitimate device command had its URL read as the device name.

  **A script that relied on one command's `-s` covering the next will
  now be refused.** Pin each command that touches a device. An exported
  `ANDROID_SERIAL` still carries, because in shell it genuinely does; a
  `VAR=value cmd` prefix does not, because it applies to that command
  alone.
- `llms.txt` describes what smix drives today. It said "simulator-only"
  and "never a physical device" from 3.x into 4.1.

### Fixed

- The ways a boot record could be lost or never written. Two of the six
  suspected sites turned out to be sound and are documented as such.
- Booting a device that is already up no longer un-says who turned it on.
  Both boot rows are the same kind of row and the ledger replaces rows by
  kind, so a second `smix sim boot` of a simulator smix had already
  booted rewrote "smix booted this" into "smix found it running". The
  next teardown then found a row not worth keeping a file for, and the
  file went while the device stayed up. `by_us` describes one transition
  — off to on — and a later call that finds the device already up learns
  nothing about it.

## [4.1.0] — 2026-08-12

4.0 made a physical Android device registrable, addressable and
drivable, and left no way to put an app on it. This closes that, and the
loop it was part of: the adb guard refuses a bare install and names smix
as the way through, while smix routed the install to simctl and said to
use adb. A consumer chasing a crash that only exists in a minified
release build on real camera hardware moved all eight copies of the
guard aside to get their build onto a phone.

### Added

- `smix sim install` reaches Android. A simulator still goes through
  `simctl`; an emulator or an Android phone goes through `adb`. A
  physical iPhone is refused rather than attempted — installing on one
  needs `devicectl` and a provisioning profile, which nothing here
  wires up, and §9 #1 ③ asks for that to be said rather than degraded
  into silence.
- `smix sim uninstall` reaches every kind of device smix can address.

### Changed

- Taking an app off a physical device is refused until that device has
  been opted in with `smix sim allow-destructive`. Registering one has
  always printed that this gate exists; until now nothing could reach
  it, because erase and keychain-reset are simctl and Apple. An Android
  phone is the first device it has ever had to refuse.
- The plugin's adb guard no longer judges text that is being written
  rather than run. Its patterns are shell syntax, and a heredoc body fed
  to anything but a shell cannot be the shell command those patterns
  describe — so keeping it could only ever refuse prose, which it did:
  a document mentioning a device command could not be saved, placeholder
  serials included. A body read by `bash` is still judged.
- The same guard allows read-only adb against a physical serial —
  `devices`, `get-state`, `logcat`, `shell getprop`. Its header has
  always said read-only was untouched and its behaviour did not agree,
  so a `getprop` came back as a policy refusal that reads like a typo.
  `shell` alone is not read-only: `shell pm uninstall`, `shell rm` and
  `shell settings put` still stop.

## [4.0.0] — 2026-08-11

Device records moved, and two published Rust signatures moved with them.
If you have an SDK integration written against 3.x, read
[Migrating to smix 4.0](docs/migrating-to-4.md) — it is short, and most
of it is one command you run once.

If you drive smix by hand or from YAML flows, there is nothing to undo:
`smix sim migrate` and `smix lease migrate` copy your existing records
into place, and the old locations keep being read until you do.

### A device belongs to the machine, not to the checkout you are standing in

A simulator is an operating-system object. Its UDID, its runtime version,
whether it is booted, who booted it and which port a runner holds on it do not
change when you `cd`. They were stored in whichever `.smix/` sat above the
working directory, so a machine with four checkouts held four answers about the
same simulators — and a runner could hold a port while the tree asking about it
saw an empty ledger and could neither confirm it an orphan nor stop it.

Device records now resolve under `$XDG_DATA_HOME/smix/devices`, and leases under
`.../leases`, beside the runner tree that already lived there. A checkout's
registry still resolves as a read-only fallback and says so; a checkout's
ledgers are read and never obeyed.

**Added**

- `smix runner list` — every runner on this machine: its port, its device, and
  whether the ledgers know about it. Reads only; always exits 0.
- `smix lease owner <device>` — who booted it. Exit 0 recorded, 3 no record,
  1 the question could not be asked. Not a teardown permission: it answers
  "did smix boot this", which is not "did *you*".
- `smix lease migrate [--from DIR] [--dry-run]` and
  `smix sim migrate [--from DIR] [--dry-run]` — fold a checkout's books into
  this machine's. They add and never remove; a second run does nothing.
- `smix lease prune [--dry-run]` — drop ledgers that no longer describe
  anything. A record that can only be added to stops describing the machine.
- `smix sim unregister <alias>` — forget a name, not a device.
- `smix sim list --registered` — the devices smix has recorded, and whether
  each record is the machine's or one checkout's.

**Changed**

- `smix down` closes a ledger when its holder is gone or is this process, and
  names and leaves the rest. It used to close every ledger it found, which was
  sound while the ledgers were per checkout and is not now that the directory
  holds other people's sessions.
- A live holder that has stopped updating its heartbeat is refused rather than
  reclaimed. The heartbeat is written when the ledger is touched, so a holder
  that takes a device and then serves for hours is silent by design; treating
  that as wedged would let any `lease reconcile`, from any checkout, tear down
  a live session. `StaleReason::HeartbeatExpired` remains as a name and is no
  longer produced.
- A zombie process no longer passes the liveness check. `<defunct>` answers
  `ps -o lstart=` with the time the process it used to be started, so the
  (pid, start time) identity matched and a ledger reported a live runner on a
  device that had none.
- `smix lease reconcile` refuses on a device whose checkout ledger disagrees
  with the machine's, naming both paths and the one command that ends the
  state.
- A device record no longer falls back to `.smix/sims.json` in the working
  directory when the machine location cannot be resolved. There is no good
  place to put such a record silently.

**Breaking**

- `smix_lease::store::lease_dir` is gone. It built `.smix/leases` from a
  workspace root, which is the thing that no longer happens.
- `smix_sdk::leased::Leased::acquire` and `smix_sdk::App::hold_device_lease`
  each take one more argument: the ledger directory. The tree they were given
  used to mean two things — where the ledger is, and where a dead holder's
  build products would be settled — and only the second is still a tree.

**Library**

- `smix_lease::store` takes a `LeaseDir` rather than a workspace root. The
  argument used to be a root the functions appended `.smix/leases` to; changing
  what it meant left every call site compiling and still writing into trees, so
  it is a type the compiler can check. `CheckoutLedgers` is the read-only
  counterpart.
- `smix_lease::store::machine_root()` is the single resolver for where this
  machine keeps smix's data. Six functions worked it out for themselves and
  three reached through `dirs::home_dir()`, which does not consult
  `XDG_DATA_HOME` — so with that variable set, the runner tree and the
  press-timing table landed in different places.

## [3.0.0] — 2026-08-11

A round of consumer feedback found fourteen things. Under them were four
gaps, and two of those change what code you already have does. If you
have flows or an SDK integration written against 2.x, read
[Migrating to smix 3.0](docs/migrating-to-3.md) — it is short, and it is
only about the two.

### Changed

- **`fill` replaces the field it names.** It appended, so returning to a
  form and filling the same field again left both values concatenated.
  In a password field that is invisible — the dots look right — and it
  surfaces as a login rejecting a correct password.

  The rule is now stateable: **you can only replace a field you named.**
  `fill(id:…)` and `inputText: {id, text}` empty the field first; typing
  into whatever holds focus (the scalar `inputText:`, `pasteText`,
  `App::fill(&focused(), …)`) still appends, because there is no named
  field to empty — which is also what maestro's verbs of that shape do,
  so a ported flow still means what it meant.

  The guides have described this verb as replacing since it existed. The
  default flipped rather than gaining a flag, because a flag leaves the
  bug in place for everyone who does not know to set it. On the wire it
  is `clearFirst` on `POST /fill`, default true; a runner too old to
  know the field appends, which is what it did before.

- **`describe` no longer enumerates the software keyboard's keys, and
  `tree` collapses them.** A summary per letter plus `Next keyboard`,
  `Dictate`, shift and delete is around sixty elements that are the same
  sixty on every screen of every app, in output an AI pays for by the
  token. `smix tree --keyboard` includes them; the keyboard element
  itself always appears, because a keyboard covering the thing you
  wanted to tap is the explanation for a failure.

- **`smix capsule` refuses a device it cannot act on, and says which
  command can.** It ran `simctl boot` against an Android emulator and
  sat there until it timed out 120 seconds later, reporting the timeout
  rather than the mistake. Every `smix sim` verb now declares which
  device kinds it supports, in a match the compiler checks: a new verb
  does not build until it says.

- **`Driver::fill` and `HttpRunnerClient::fill` take `clear_first`.**
  `cargo semver-checks` calls this a major break, and it is; `App::fill`
  is unchanged and derives the flag from whether the selector names a
  field.

- **The state log compacts itself.** kevy compacts on a growth rule
  whose baseline is re-read at every open, and smix is a one-shot CLI:
  each process saw a log that had not grown since it started. A working
  install had reached 100,501,372 bytes holding three keys, replayed in
  full at the start of every command. `Store::open` compacts past 16
  MiB — that install became 35,923 bytes. Reported upstream; the replay
  banner itself is kevy's and cannot be silenced from here.

### Added

- **The Android runner ships with the install.** `runner up --platform
  android` used to end at an error naming
  `android-runner/app/build/outputs/apk/…` — a path relative to the
  caller's working directory, which is the project being driven, not
  smix. That directory exists only in a clone of this repository, so
  everyone who had merely installed smix was told there was no APK and
  concluded the product had no Android support. The capability was
  there the whole time, gated behind an artifact nothing shipped.

  What ships is the project, not the artifact — the same bargain the
  iOS side makes with Xcode. The APK is 51 MB; the sources that produce
  it are 94 KB, and a machine that drives an Android device already has
  the SDK that builds them. First run extracts to
  `~/.local/share/smix/android-runner/` and builds; later runs find it
  built. Staleness is decided by a content digest, with the same gate
  the Swift sources have.

- **`POST /clear-text` on the Android runner.** Emptying a field was
  fifty `/press-key DELETE` posts from the host — fifty sequential round
  trips over the adb forward, on every fill once fill began clearing
  first, and still wrong for a field longer than fifty characters. One
  request now: `ACTION_SET_TEXT` on the focused node, exact at any
  length, falling back to bounded deletes in a single shell exec when no
  focused editable node answers. The response names which path ran,
  because one is exact and the other is not.

- **`not-running` as an app-unavailable reason.** A terminated or
  reinstalled app was reported as `crashed-during-init`, which sent the
  reader to look for a crash report that does not exist. The runner also
  falls back to the bundle it was started with when a request names
  none, instead of answering `unknown` about an app it has known since
  `runner up --bundle`.

- **`smix sim list` lists Android devices**, with a `platform` field in
  `--json`. Android entries are not dressed in simctl's clothes: there
  is no runtime identifier on an emulator, and inventing one would make
  the listing agree with a schema by lying about the device.

- **`smix runner down --runner-port`.** `up` has taken it all along and
  `down` read `SMIX_RUNNER_PORT` instead, so a teardown written as the
  obvious mirror of the bring-up failed its argument parse and left the
  runner running.

- **`GET /windows` on the Android runner**, and an `unreadableWindows`
  count on the tree's root. A window whose root cannot be read was
  skipped in silence, and a window missing from the tree looks exactly
  like an app with no accessibility nodes — which is what a consumer
  concluded, after several rounds of driving by pixel. The two are
  different problems and now say which they are.

- **A third-party fixture app for the Android gates**
  (`test-fixtures/android-app`). Every Android e2e drove Settings, a
  system app, so anything specific to an ordinary app's window was
  invisible to all of them.

- **`smix runner up --device`**, which `runner down` has always taken.
  The adb guard and the guides suggested the flag form, and `runner up`
  answered "a similar argument exists: '--supervise'".

- **`smix tree --keyboard`**, and `docs/migrating-to-3.md`.

### Fixed
- **`/find`, `/fill` and `/clear` read `App-Bundle-Id`.** A request says
  which app it means with that header, and these three never looked at
  it — they used whichever app the runner booted with. A flow whose
  `appId` differed from `runner up --bundle` could not find anything,
  and `fill` was worse than a failed lookup: it typed into the wrong app
  and reported success. If you drive more than one app in a flow, this
  is the difference between it working and it silently working on
  something else.
- **The iOS runner starts from a fresh install.** `Package.swift`
  declared a 49 MB binary target the archive deliberately excludes, and
  SwiftPM resolves the whole package graph before building anything —
  so `smix runner up` failed on any machine that had not built smix from
  source before, with `local binary target 'SmixCoreFFI' … does not
  contain a binary artifact`. The tarball now carries the manifest the
  runner builds rather than the whole workspace's.
- **Destructive verbs meet the governance gate, and `exec` is one of
  them.** On a physical device, `sim erase`, `uninstall` and
  `keychain-reset` were refused by the transport layer — "this command
  runs through simctl, and that is a phone" — which reads as "this is
  impossible" and sends you looking for another route. The rule now
  speaks first and says how to lift it. `smix sim exec` runs an
  arbitrary command on the device and was not gated at all.


- **A filled value no longer reaches the transcript.** `smix fill` and
  the MCP tool echoed the text they typed, so a password read from a
  file into a shell variable — deliberately, to keep it out of the
  session record — was printed into that record anyway. Both now report
  the length and nothing else. Not a `--secret` flag: a default that is
  only safe when you remember to ask for safety is not a safe default.

- **`--runner-port` works on Android.** The forward mapped host port to
  the same device port while the runner listens on a compiled-in 28080,
  so any port but the default forwarded into silence and the health
  wait timed out with the runner running perfectly. Every Android caller
  in this repository passed 28080, which is why it never showed.

- **`runner down` closes the forward adb actually has**, read back from
  `adb forward --list` rather than assumed from the port passed in. Run
  from a directory with no workspace state it fell back to the default,
  announced a port closed, and left the real forward pointing at a dead
  runner.

- **The instrumentation APK follows its sources.** It was rebuilt only
  when absent, so a source sync left the artifact behind and the runner
  answered `not_implemented` for a route whose Kotlin sat one directory
  away. It carries a stamp of the digest it was built from; the working
  tree's APK is rebuilt when older than `app/src`; and `runner up` no
  longer reads "something answers /health" as "we are up", since the
  device port is fixed and an instrumentation from an older APK answers
  it perfectly.

- **The unregistered-device refusal states the actual rule.** It said
  "neither simctl nor adb calls it one of theirs" about a phone `adb
  devices` lists by name. The rule is registration, not visibility —
  being plugged in is not registration, which is the whole point.

- **`sim register` says where it wrote** on every device kind, not only
  simulators. **`sim resolve` accepts an adb serial**, which also fixes
  `lease reconcile` on an emulator.

- **The plugin's version warning says which side is behind and what
  follows.** The two directions are not alike: a newer smix costs
  nothing, a newer plugin can name a tool that does not exist. It also
  names the command to update the plugin, and that a restart is needed —
  reloading re-reads the version you have.

- **The skill-parity gate checks the direction it was missing.** It
  verified that skills name real commands; it could not see a skill that
  promised a capability and never taught it, which `drive` did for
  Android across two releases. Which terms count as capabilities is read
  out of the product — subcommands, flag values, tool names — not from a
  list somebody maintains.

## [2.3.0] — 2026-08-07

### Added

- **Physical devices — an iPhone or an Android phone, driven the same way a
  simulator is.** They were refused on principle until now, and the reason was
  never capability: it was that smix had no concept of owning a device, so
  every non-business action was an unowned one-shot call. On a simulator that
  costs a crash-report dialog; on somebody's phone it costs their phone. Three
  constraints hold, and each is a code path rather than a policy. A device must
  be **registered before it can be addressed**, so "whichever one happens to be
  plugged in" is never a target. Destructive actions are **refused per device**
  until allowed once, recorded rather than confirmed per command. And a
  capability a phone does not have is a **loud error, never a silent no-op** —
  of the 25 device operations smix offers on a simulator, six reach a phone
  through `devicectl`, three through the runner, two do not apply, and fourteen
  have no equivalent at all.

- **A ledger of what is open on each device** — `smix lease list|show|reconcile`.
  One record per device naming who holds it and what they opened: runner,
  recording, boot, supervisor, Android runner, port forward. Identity is the
  pair (pid, start time), because a pid alone is reissued to strangers and a
  command line is identical across concurrent runs. Teardown now closes what
  the ledger says was opened rather than what a process listing looks like,
  which used to fail in both directions — killing another project's runner, and
  missing the one whose command line read differently. **A kill that had no
  graceful path gets one at the next startup**, which is what the crash-report
  dialog was always about.

- **`smix record start|stop|status`** — recording lived in one process's memory,
  so "is this device recording, and where is the file" had no one to ask, and a
  killed holder left `simctl` writing an mp4 that would never gain a trailer.
  `status` reports the path, not just the fact: knowing a recording exists
  without knowing which file it is leaves you guessing in a directory listing.

- **A tunnel to a physical iOS device, written here rather than depended on** —
  `smix runner forward`. usbmux is Apple's own daemon, so what a third party
  would supply is the protocol, and that is exactly the part that can be
  written. `smix runner up <phone>` raises the forward before `xcodebuild`,
  because the runner listens on the *device's* loopback and a health probe
  against a pipe that is not there yet reads as "the runner did not start".

- **Screenshots reach every device smix can address.** The CLI dispatched to
  `simctl` unconditionally, so a registered Android device had no screenshot at
  all even though the adb path had been implemented the whole time. Android now
  goes through `adb`, and a physical iPhone through a new `GET /screenshot` on
  the runner — Apple exposes no screen capture for a phone through `simctl` or
  `devicectl`, but `XCUIScreen` runs inside the runner and works on both. A
  failure there answers 503 with a reason rather than 200 with an empty body: a
  zero-byte PNG on disk is a file every later step treats as a picture of the
  screen.

- **`smix sim register --kind`**, and `--kind emulator` now succeeds. It could
  not before: every non-physical kind had to pass a CoreSimulator UDID shape
  check that no adb serial can pass, so the flag had no input that worked. Each
  virtual kind is now checked against the catalogue its own platform keeps —
  simulators against `simctl`, emulators against `adb` — and only a phone is
  taken as given, because nothing here can enumerate the world's phones.

### Changed

- **`smix runner down` no longer ends a runner it has no record of.** It reports
  it and stops, naming the process and `--include-unrecorded` for when it should
  go. `runner up` had refused the same situation for a year — "not killing
  blindly" — while `down`, one keystroke away, did it silently. Both commands
  now give the same answer about the same fact.

- **A raw identifier has to be one the platform claims.** Passing a UDID used to
  skip the registry entirely, which was safe only because `simctl` refuses to
  recognise a phone. That stopped being true the day a `devicectl` path existed:
  a CoreDevice UUID wears the same 8-4-4-4-12 shape a simulator's does. A raw
  identifier now has to be a simulator `simctl` lists or an `emulator-<port>`
  serial; anything else is refused before the command runs, naming the
  registration that lifts it.

- **Apple identifiers are normalised and adb serials are not.** `devicectl`
  rejects the lower-case spelling of a UDID it accepts in upper case, so
  upper-casing rescues a typed-in identifier; `adb` matches serials byte for
  byte, so the same move broke them — a registered `emulator-5554` came back
  from `sim resolve` as `EMULATOR-5554`, which is not a device.

- **The installed runner sources re-extract when their content changes**, not
  when the version string does. Between two releases the version does not move,
  so a rebuilt tarball compared equal to whatever was already on disk and was
  never extracted: the device kept running the old runner while the repository
  showed the new, and what that looks like from outside is a new route
  returning 404.

### Fixed

- **`--supervise` did nothing, for every runner new enough to report a wire
  schema — which is all of them.** The success branch returned from the middle
  of the function and the sidecar block lives at the end, so the flag was
  accepted, nothing was spawned, and nothing said so. Found only because giving
  the supervisor a ledger row required there to be one.

- **`smix down` shut down devices it had not booted.** Its last pass treated
  "registered" as "ours to turn off", so a sweep took away a simulator someone
  else's dev server was using. The ledger's boot row records who booted it, and
  only that entitles a shutdown.

- **A recording could report success while writing nothing.** The `simctl`
  child's output was piped to a reader that went away once the recording had to
  outlive its starter, so it died of SIGPIPE on its next log line, leaving a
  zero-byte file behind a success message.

- **`runner up` then `run` works — the lease is adopted, not a wall.** A
  finished `runner up` leaves a runner serving and its own pid in the
  ledger; admission read "live service under a dead holder" as occupied
  and refused every later command, including the quickstart's own
  pairing, on every device kind. A dead holder whose surviving resources
  are all services now hands the lease over as-is; a live holder still
  refuses, and a live recording is never adopted past.

- **`runner down` stops the port forwarder it recorded.** The forwarder
  is deliberately its own process, and teardown dropped its ledger row
  without signalling it — one outlived a passing test run by five hours,
  still holding the port and still wired to the phone. Teardown now
  reads the ledger before forgetting it, and release keeps rows it
  inherited rather than erasing the ledger's memory of processes that
  are still serving.

- **`smix sim boot` returned before the device could be drawn.** Screenshots
  then failed with "Timeout waiting for screen surfaces", and `recordVideo`
  reported success while producing nothing — the boot is now waited out.

## [2.2.0] — 2026-07-26

### Changed

- **The embedded store moves to kevy 4.** A data directory written by an
  earlier smix opens with no migration step. The AOF's record format is
  new in kevy 4, and it upgrades lazily rather than at open: an existing
  log keeps appending in the old format until something rewrites it, and
  **that rewrite is one-way** — afterwards the directory can no longer be
  opened by a smix built against kevy 3.

  So there is a window in which downgrading is still just installing the
  older smix, and it closes the first time the log compacts. Two things
  worth knowing about that window, both honest limitations rather than
  advice: smix does not expose kevy's rewrite policy, so you cannot hold
  the window open; and smix cannot currently tell you which side of it
  you are on, because the engine does not expose the format to embedders.
  If keeping a downgrade path matters more than the upgrade, copy the
  directory before running 2.2.0. Nothing in the smix API changes,
  and the store holds the same things it always did — the device
  registry, runner handles, and the server's stream sessions. What the
  upgrade buys is per-record checksums on the durable log, and an engine
  whose global state now lives in the instance, which is the shape smix
  already relies on when it runs several runners at once.
- **Store failures carry kevy's own error rather than a flattened
  string.** `StoreError::Open` and `StoreError::Op` hold a
  `kevy_embedded::KevyError`, so a caller can still tell an I/O failure
  from a missing key from an engine refusal. This is a breaking change
  for anyone matching on those fields; nothing in the CLI or the SDKs
  exposes them.

### Fixed

- **`smix-mcp` answers `--version`.** Asked for its version, the MCP
  server treated an empty stdin as a request and printed a JSON-RPC parse
  error on stdout — and the plugin's readiness hook filtered that output
  down to digits, produced "2.032700" out of the `-32700` error code, and
  told every session there was a version mismatch with the plugin. The
  server now answers before anything touches stdio, and the hook matches a
  version shape instead of inventing one from whatever it was handed. When
  a binary is present but says nothing recognisable, it says exactly that.

## [2.1.0] — 2026-07-26

smix installs without a Rust toolchain, tells you what to run next, and
ships as a Claude Code plugin. Two loops are closed and tested apart: what
smix does on its own, and what it does inside a session.

### Added

- **The CLI and MCP server as prebuilt binaries** — `npm install -g @goliapkg/smix-cli`. Getting smix meant `cargo install smix-cli --locked`: a Rust toolchain and a 27-crate compile, asked of someone whose app is Swift or Kotlin. Platform resolution refuses what it has no binary for, naming the platform and the source build that still works, because a binary for the wrong architecture installs cleanly and fails later at exec with a loader error that mentions neither smix nor the mismatch.
- **`smix init`** — registers a simulator under an alias, creating the `.smix` registry that alias-form device refs resolve against. With `--app`, it also boots the device and installs the app, reading the bundle id out of the bundle so the command it prints next is runnable as it stands. It does not choose between devices, and never repoints an alias that already exists: an alias is what every later command resolves through.
- **`smix doctor` says what to run next**, and `--json` gives the same verdict as `{ready, checks[], next}`. Checks stop at the first blocked one — telling someone with no Xcode command-line tools to run `smix init` sends them to a command that cannot succeed. It also checks whether the capture server is running, and suggests the `capsule up` invocation that works on the machine it is speaking about.
- **A Claude Code plugin** — `/plugin marketplace add goliajp/smix`. It carries the MCP server, three skills (driving, turning a session into a flow, reading a failure), the device guards, a readiness hook that speaks when smix is not installed, and a monitor that reports a runner going away instead of leaving it to surface as a missing element. It adds initiative, not capability: every verb a skill teaches can be typed in a terminal, and a test compares each one against what the CLI and server actually offer.
- **The MCP session picks its own device** — `smix_devices`, `smix_use`, `smix_release`. `SMIX_UDID` is now a default rather than a requirement; the device is chosen inside the conversation instead of in the client's config file before it started. `smix_use` opens the driving session as well as starting the runner, since a runner on a port is not yet something the other tools can use.
- **`smix authoring record --app-id`** — a recording names the app it was taken against, so it can be run back without an edit.
- **`smix_ai_tier::ask_with_attachments`** — the AI primitive takes attachments rather than assuming whoever answers can open local files.

### Fixed

- **A tap that opened a screen reported itself a miss.** The hit chain was snapshotted after the touch, so a tap that navigated had the destination under its own coordinate by the time the snapshot returned — the successful taps were exactly the ones it called misses. It is now read immediately before the touch. What that cannot see: a screen moving during the snapshot can leave the target under the point when it is read and gone when the touch lands, which reads as confirmed. That errs towards accepting a working tap rather than failing one.
- **A failure message used two definitions of visible at once.** The assertion judged geometry; the "visible elements" list under it judged Apple's flag. A zero-bounds node satisfied one and not the other, and appeared in the same message as both absent and present.
- **`smix doctor` claimed smix supports "iOS Simulator only"**, which stopped being true when the Android emulator lane landed. The first command a new user runs was telling them their platform was unsupported.
- **`authoring record` asserted on the application element itself** — a step that tests nothing and cannot pass, so every recording carried one that failed.
- **`smix runner down` stops the runner on the port it was given, and no others.** After dealing with its own recorded handle it swept anything matching `xcodebuild.*SmixRunner`, which is every runner on the machine — so a teardown pinned to one port stopped a resident runner on another, belonging to a different workspace. `--parallel` and `--nodes` both put several runners up at once, so the sweep contradicted capabilities smix already shipped. The port is now resolved to the session that holds it: the process listening on it is the runner app inside the simulator, whose executable path names the device, and the `xcodebuild` session driving that device is the one that gets the SIGINT. A wedged session that answers on no port is no longer swept — it has to be stopped by hand, which is the price of not being able to tell whose it was.

## [2.0.0] — 2026-07-25

The first major release: the v1 accretions are consolidated into one deliberate surface. Breaking; `smix migrate` rewrites v1 flow yaml, and the runner keeps answering wire schema 1 so v1.x clients still negotiate.

### Breaking

- **Sessions are mandatory** — the iOS driving surface always operates inside a runner session; the loose per-request app binding is gone.
- **Wire schema negotiation** — the runner reports the schema versions it speaks on `/health` (`[1, 2]`); clients negotiate the newest shared version instead of assuming one.
- **`SMIX_*` escape-hatch env vars removed** — behaviour that was env-toggled is now the default or a config field; unknown `SMIX_*` vars warn by name.
- **Selector model merged** — the `Modifier`/`Modifiers` split and the dual `open_url` forms collapse into the single selector model the resolver actually implements.
- **`smix-recorder-ir` renamed to `smix-authoring-ir`** — the crate name now matches what it holds.
- **smix-server needs no database and no valkey.** Stream sessions and the capturing set both live in an embedded store. `DATABASE_URL` and `REDIS_URL` are no longer read; setting either prints a line saying so, rather than being ignored, so nobody keeps a postgres or a valkey running for a server that stopped connecting to them. `SMIX_SERVER_STORE_ROOT` says where the store lives (default `.smix/server`).
- **Unknown keys in a selector mapping are refused.** They used to be read past in silence, which is how every spatial modifier could be dropped without a single flow failing. A flow carrying a key smix does not implement — `enabled:` was one, documented and never wired — now fails to parse, naming the key and listing the legal set.
- **YAML verb table frozen at v2** — verb renames land through `smix migrate`; identity rows that shadowed maestro aliases (`doubleTapOn`, `longPressOn`) are gone, so canonical maestro spellings survive the codemod.
- **The Android launch activity is resolved, not assumed** — every Android launch used to run `am start -n <pkg>/.MainActivity`, which is what an app generated from a template is called and what almost nothing else is; an AOSP app, or one whose entry point had been renamed, did not start and the response said nothing about why. The package manager is asked instead — `cmd package resolve-activity` on the host side, `getLaunchIntentForPackage` in the runner — and `.MainActivity` remains only as the answer when both come back empty, so no device that worked before is worse off. `apps.yaml`'s `activity:` key is honoured as an override; it had been parsed, defaulted and dropped since it was added. **Callers who implement `DeviceControl` themselves must change a signature**: `launch_with_args` takes an `activity: Option<&str>`, and `LaunchAppOptions` and `Flow` each carry a `launch_activity` field, so struct literals need the extra member. Flow yaml is unaffected.
- **Animations are quietened by default** — a run now asks the device to stop animating before it foregrounds the app, and reads the setting back to check it took. How far it gets differs by platform and the wording does not paper over it: Android's `window`, `transition` and `animator` scales go to zero, which is off; **iOS is not quietened at all**, because nothing on the host can do it: `simctl ui` offers appearance, increase_contrast and content_size and no motion option; `simctl spawn … defaults write` answers `Could not write domain` for every domain tried; and XCUITest runs in a separate process, so `UIView.setAnimationsEnabled(false)` cannot reach the app. This shipped claiming Reduce Motion and was corrected the first time it met a device. `--animations` runs with the device's own settings instead. **If you record `assertScreenshot` baselines, they were captured with animations running and may no longer match**; pass `--animations` on those flows or re-record. `waitForAnimationToEnd` still earns its place on iOS, where Reduce Motion is not the same as zero duration; on Android it now has little left to wait for.
- **A tap that lands outside its target says so** — `tapOn` resolves a selector to an element, takes its centre and synthesises a touch there. It used to report success once the touch was synthesised, which meant "a touch happened at that coordinate" and was read as "the element was tapped"; a consumer watched it succeed ten times against a button whose counter never moved. The runner now reports every named element containing the tapped point, and a tap that landed in none of them fails with `TAP_MISSED`, naming what was aimed at and what was there. The usual cause is the screen moving between the tree fetch and the tap — wait for it to settle first. `SMIX_TAP_HIT_MISMATCH=warn` downgrades it for a whole run while a suite migrates. **This does not detect an element covered by something else**: a scrim contains the tapped point exactly as the button does, and the a11y snapshot carries no z-order. `FailureCode` gains `TAP_MISSED` across all four SDKs.
- **A long press now holds for the duration it was given** — `longPressOn: { duration: N }` synthesises the touch instead of calling `XCUIElement.press(forDuration:)`, which was measured taking a constant ~2.6s on iOS 26.5 for every hold from 500ms to 6000ms. Flows that relied on the old fixed hold need their real duration written down.

### Added
- **Single-shot verbs can name a device** — `smix tap`, `find`, `wait-for`, `fill`, `press-key`, `scroll`, `hide-keyboard`, `tree`, `describe`, `system-popups`, `system-popup-action`, `run-script` and the four `smix authoring` actions take `--device`. They read `--port` and `SMIX_RUNNER_PORT` and stopped there, so the `.smix` registry's per-sim `runnerPort` was unreachable from them: in a workspace with a sim registered on 22088, `smix run` dialled 22088 and `smix tap` dialled 22087. `--device` here finds the port and nothing else — a runner is a process on a port, so the port already says which device the call reaches.
- **Relational operators in assertTrue expressions** — `<`, `<=`, `>` and `>=`. The expression grammar's tightest comparison was `==`, so the documented `assertTrue: ${output.userCount > 0}` failed to lex. Two numbers compare by value and two strings in order; comparing a string to a number is refused rather than converted, because an assertion that answers on a reading you did not intend is worse than one that stops. Note that `output.*` always holds strings — `extractWithAI` and `runFlow: {as: name}` are its only writers.
- **An explicit regex form for text selectors** — `text: { regex: "^Help$" }`. `Pattern` has serialized to `{regex, flags}` all along, but the yaml side read `text:` as a string, so a mapping fell through and only a `|` in a plain string ever produced a pattern. `^Help$` was matched as eight literal characters and found nothing. Metacharacter detection was deliberately not widened: `Delete?` and `3.5` are ordinary labels.

- `smix sim register <alias> --udid <UDID>` — creates and populates the `.smix/sims.json` device registry (previously there was no bootstrap for alias-form device refs).
- `smix system-popup-action <popup-id> <button-id>` — CLI verb for the runner's `/system-popup-action` route.
- Bare `- eraseText` parses with maestro's default of 50 characters.
- `POST /tap` returns the matched element's label, frame, app frame, and per-stage timings at the top level (`TapResult`); the previous nested emission deserialized to empty and the resolve mode's frame never actually arrived.
- FFI driving surface (`SmixDriver` / `SmixSession` / `CancelToken`) — the Swift and Kotlin SDKs drive through one Rust wire client instead of three per-language HTTP clients.
- `llms.txt` / `llms-full.txt`, generated from the verb table and guides, gated for freshness at ship.
- `inputText: { id, text }` types into a named field, not just the focused one — the SDK's targeted fill existed all along; only the yaml wiring was missing.
- `openLink: { link: <url> }` mapping form. maestro's `browser:` / `autoVerify:` options are refused loudly rather than accepted and ignored.
- `webViewEval` is accepted alongside `webviewEval` / `webview_eval`.
- Bare `- killApp` and bare `- clearState` act on the current app, resolved from the last launched bundle.
- `App::connect_to_runner_lazy` — build a client without a startup health probe, for hosts whose lifecycle starts before the runner's.
- `smix runner up --platform android` / `smix runner down --platform android` bring the Kotlin runner up and down: install the instrumentation APK, forward the port, start the server, wait for `/health`. Every adb call names its device with `-s`.

#### Folded capabilities (v2.8–v2.12)

The v2.1-additive and Beyond-v2 roadmap work was folded into 2.0.0 rather than shipped incrementally. The user-visible surface it adds:

- **TypeScript SDK drives real simulators** (v2.9) — the RN/Node SDK reached devices through a napi-rs addon (`@goliapkg/smix-node`, the napi peer of the Swift/Kotlin UniFFI surface). `Smix.launchApp` and the `App` driving methods (`tap`, `fill`, `swipe`, `snapshotTree`, `systemPopups`, …) drive a live sim instead of throwing; selectors resolve host-side through the same stone resolver the other SDKs use. (The napi binary's npm publishing is gated on the ship authorization — see Known limitations.)
- **Cross-platform recorder** (v2.10) — a recording captured on iOS (`RecordingApp`), Android (`UiAutomation` accessibility events) or the web (Playwright DOM injection) emits the same `smix-authoring-ir::IRAction` stream, and `smix authoring generate` turns it into a byte-identical maestro or rust flow across all three legs. `smix authoring tap-record --platform android` records a live Android session and generates a flow from it.
- **LLM-in-the-loop authoring** (v2.11) — `smix authoring propose <flow> --bundle <dir> -o <out>` reads a failed run's on-disk bundle, asks the local `claude` CLI to propose structured edits over the real `Step`/`Selector` vocabulary, applies them, and writes an amended flow. Single-provider, local CLI only; fenced (deletable, opt-in, non-deterministic) exactly like the AI-assertion tier.
- **Distributed run federation** (v2.12) — `smix run <flows…> --nodes <roster.yaml>` shards flows across the devices of N machines, runs each shard remotely over ssh, and merges the per-node reports into one JSON document with a worst-of-nodes exit code (an ssh transport failure surfaces as `255`). Nodes run simulators/emulators only — the simulator-only invariant holds across machines.
- **Faster and wider** (v2.8) — in-process runner soft-cycle (~4× faster reset than relaunch), resident IOSurface screenshot capture (~45× faster diff-loop frame grab), `smix run --parallel N` across multiple sims on one machine, an Android parity pass (`ScreenshotPacer` / `AppAliveCache`), a baseline-relative `smix bench` regression layer, and a real-sim stress corpus.

### Fixed
- **The tap routes resolve id and label** — `/tap`, `/double-tap` and `/long-press` decoded only `selector.text`, so `dispatch: daemonProxy` — the escape hatch for React Native views whose `Pressable` swallows the ordinary gesture path — could only ever address an element by its visible label, which is exactly what an RN `testID` is not. The actions guide has documented that pairing with an `id` since it was written and it had never worked. `text`'s meaning is byte-for-byte what it was; `id` and `label` are new and exact.
- **smix authoring suggest searches every readable string** — a bare-string search looked at `text`, `value` and `title` only, and a real iOS tree carries labels: a captured Settings tree has 33 non-empty labels and no text or title at all, so the example printed in the command's own help returned nothing on the platform smix exists for.
- **Underscored arrow key names** — `pressKey: ARROW_UP` and its three siblings. The guides write key names in SCREAMING_SNAKE, which worked for `VOLUME_UP` and not for the arrows, so a reader following the convention landed on "unknown key".

- **Spatial selector modifiers reach the resolver.** `near`, `below`, `above`, `leftOf`, `rightOf`, `inside`, `ancestor`, `nth`, `first` and `last` are implemented in `Modifiers`, honoured by the resolver and documented in the selector guide, and the yaml parser read none of them — every arm built `Modifiers::default()`, and `tapOn` honoured one, spelled `index:`. A dropped modifier cannot fail, it only widens the match, so a flow written to disambiguate silently resolved against everything. `nth:` (the documented spelling) and `index:` both work. Verified on a real simulator: an assertion anchored the true way passes and the same assertion anchored the wrong way fails, which is the only evidence that separates "the modifier arrives" from "the modifier is used".
- **CLI state moved out of hand-written JSON.** The device registry, runner handles, capsule records and the three diagnostic buffers were six JSON files written with unchecked `std::fs::write`; they are one embedded store under `.smix/kv/` now. An existing `.smix/sims.json` (or runner/capsule state) is imported on first use and **left on disk** — downgrading to a pre-2.1 smix still finds it. `smix diagnostic store` prints the whole store as JSON, so state stays as readable as `cat` made it.
- **Concurrent `smix sim register` no longer loses an alias.** Registering read the whole registry, inserted a row and wrote the whole file back; two processes doing that at once kept only the later write. Each record is written on its own now, behind an exclusive lock on the store.
- **The iOS and Android runners stop overwriting each other.** Both wrote `.smix/runner/state.json` through their own copy of the path helper, so bringing one up replaced the other's record and `smix runner down` tore down whichever had won. `down` with no arguments still means iOS and `--device` still means Android.
- **Damaged state is reported instead of read as absent.** Every load used `.ok()?` or `let Ok(x) = .. else { return }`, so a corrupt file was indistinguishable from no file — and the next write erased the evidence. Corruption now names the key it could not read.
- **Diagnostic writes that fail say so.** The subprocess ring, the resetAppData counters and the flow attempts discarded their write results. They still never fail the `xcrun simctl` call they accompany — that was always the right call — but a failure is now visible instead of silent.
- **A flow's own `appId:` opens its session.** `run_flow` opened the session and foregrounded before parsing the yaml, using only the CLI bundle — which defaulted to the placeholder `com.example.app`. The README's own quickstart form, `smix run flow.yaml --device X` with no `--bundle-id`, could not drive a real app at all.
- **Running a flow against an app that is not installed** reports `APP_NOT_RUNNING` naming the bundle and what to type next, instead of a raw `xcrun simctl get_app_container … NSPOSIXErrorDomain code=2`.
- **The MCP server survives a runner that is not up yet.** MCP clients launch their server at client startup, almost always before `smix runner up`; it died there, leaving a dead server for the whole session. It now connects on first use and reports the runner state then.
- **A runner that was never reached is reported unreachable, not dead.** `last_seen_ms = 0` produced "runner died mid-session", sending first-time users after a crash that never happened.
- **`back` waits for the navigation bar to change** instead of sleeping a fixed 500 ms and reporting success unconditionally; an end-to-end flow measured 1811 ms → 1433 ms.
- **The Android runner reads the whole request body.** Unread POST bytes prefixed the next request line on a keep-alive connection, producing `HTTP verb {}GET unhandled`.

### Known limitations

- **The napi backend of the TypeScript SDK is not yet on npm.** The TS driving code is wired, but `@goliapkg/smix-node` (and its per-triple prebuilt addons) is not published, so a plain `npm install @goliapkg/smix` cannot drive a device until that publishing step lands. Swift, Kotlin and the CLI are unaffected.
- **Recording captures user interaction on Android and the web, but not on iOS.** The iOS leg records the SDK's own driving calls (`RecordingApp`), not passive user taps — an accessibility notification carries no action intent, so reconstructing tap/fill/clear from it is a separate research problem.
- **Web recordings generate native flows; they do not replay in the browser.** The web leg is a capture source (Playwright bridge), not an execution target.
- **`App.screenshot()` / `App.openUrl()` / `App.launchFresh()` are not exposed as SDK methods** on any SDK (they need runner-wire or host-side routes that are a separate checkpoint). Screenshots are available as the `takeScreenshot` flow verb; `smix sim openurl` covers URL opening from the CLI.

## [1.0.27] — 2026-07-13

Two issues that flows had been working around at the yaml level move to the runner level where they belong: per-key user-defaults deletion (deep-link replay-state neutralization) and live on-screen visibility confirmation.

### `clearUserDefaults` verb: per-key NSUserDefaults deletion

expo-dev-launcher persists the most recent custom-scheme deep link and re-delivers it after EVERY JS bundle load — always AFTER any URL the flow sends post-relaunch, so flow-side neutralizer URLs and post-relaunch closes all lose the ordering race. App-side replay gates misclassified legit deep links and failed whole batches.

New verb — surgical, host-side, ordering-race-free (runs between terminate and relaunch, no app cooperation needed):

```yaml
- stopApp
- clearUserDefaults:
    keys:
      - "expo.devlauncher.pendingDeepLink"   # whatever key your investigation names
    bundleId: com.acme.app                   # optional; default = flow appId
- launchApp
```

- iOS: `simctl spawn <udid> defaults delete <bundle> <key>` — goes through the sim's cfprefsd so the deletion is coherent with the app's next launch (host-side plist editing would race the cache).
- Contract: "ensure keys absent" — already-absent keys (or a missing domain) are success, not errors.
- Android: explicit unsupported error (SharedPreferences has no host-side per-key path; `clearAppData` remains the whole-store option).
- The generic decision split per the three-layer model: smix owns the deletion capability; WHICH keys encode replay state is app knowledge that stays with the test author.

### Tree-tier visibility agrees with tapOn (live on-screen confirmation)

Under iOS 26.5 + RN 0.86 Fabric, XCUITest SNAPSHOTS report below-the-fold elements with drifted in-viewport frames and `visible=true`. The resolver's frame∩viewport filter passes them, so `extendedWaitUntil` false-greened, `scrollUntilVisible` returned without scrolling, and `tapOn` then honestly failed on the same selector — three verbs, two answers.

Fix — live on-screen confirmation at the driver layer:

- When a tree probe matches a node, the driver issues ONE live `/find` with the new `requireOnScreen: true` flag, using the matched node's `identifier` (else `label`) as the probe handle. The live XCUI query re-resolves current layout — live frames don't drift.
- Confirmed ⇒ hit (one extra live query per successful wait, ~ms). Refuted ⇒ treated as not-yet-visible: `wait_for` keeps polling, `scrollUntilVisible` keeps swiping (exactly the state another swipe fixes), `find`/`runFlow.when`/`wait_for_not_visible` return false.
- On `wait_for` timeout after refuted confirms, the failure hint states it explicitly: "the a11y tree matched this selector but the LIVE on-screen check refuted it every time … use scrollUntilVisible … or an ocrText tier."
- **Frame∩viewport, deliberately NOT `isHittable`** — hittability is false for elements under floating overlays (QA bubbles), which are genuinely visible and assertable; hittability-strict checks would false-negative overlay-tolerant assertions.
- Matched nodes with neither identifier nor label can't be live-confirmed → tree verdict stands (pre-v1.0.27 semantics; OCR tiers remain the play for handle-less degraded trees). Live-probe transport errors also let the tree verdict stand — a flaky probe must not turn a real hit into a miss.
- The live `/find` fast path (simple literal Text selectors) now also requires on-screen, so `find`-based paths agree without a second round-trip.
- Android untouched: its tree is live per-node-refreshed (`AccessibilityNodeInfo.refresh()`), so snapshot drift doesn't arise.

### Regex Text selectors no longer burn the live-route budget

Found while wiring the live-confirmation work: `can_use_find_route` admitted regex-pattern Text selectors, but `Pattern::Regex` serializes as an object the runner's `/find` decode rejects with 400 — a regex Text selector dispatched there would burn the full transport-retry budget (~8 s) and fail with a DriverError instead of evaluating. Regex patterns now host-resolve like other complex shapes.

### Supervisor health-unreachable auto-cycle

A dogfood batch observed a runner death with no `** TEST INTERRUPTED **` banner (warm derived-data reuse after a downgrade sync) — the log-marker supervisor sat through it. `smix runner supervise` now also probes `GET /health` every ~10 s; 3 consecutive failures (~30 s unreachable) triggers a cycle through the same cooldown + storm accounting as the log markers, emitting `{"event":"RunnerCycled","reasonMatched":"health-unreachable x3", …}`.

### Wire compatibility

- `POST /find` gains optional `requireOnScreen` (absent = pre-v1.0.27 exists-only). `FindHandler` typealias gains the param (runner + CLI ship together via the version-mismatch gate).
- `Step::ClearUserDefaults` new enum variant; `clearUserDefaults` new verb key — additive.
- `DeviceControl::user_defaults_delete` new trait method with an explicit-error default impl (Android inherits the honest unsupported error).
- CLI flags unchanged.

### Ship gate

- 81 parser (+4 clearUserDefaults) + 90 runtime_mock (+2 dispatch) tests green; 360 swift-bridge tests green (now a NON-BYPASSABLE ship.sh gate — a stale test asserting the pre-v1.0.11 aliveCache contract had sat failing unnoticed for 15+ releases because this suite was never in the gate; corrected).
- Full workspace + Swift build green.
- Real-sim smoke: wait/scroll/tap agreement + clearUserDefaults key deletion on Preferences.

## [1.0.26] — 2026-07-13

**Systematic polish sweep** — audit of the v1.0.14 → v1.0.25 rapid-patch arc for consumer-specific design leakage, iOS/Android parity drift, and documented-but-unimplemented yaml shapes. No single-consumer feedback drove this cycle; the charter was "sweep everything before moving on."

### De-consumer-ization (generic semantics replace hardcoded values)

- **Interactive-probe default ignore list** (Swift runner): the bundled default contained a specific consumer's bundle id. Replaced with the generic semantic — the target app's OWN bundle id is now always merged into the ignore set dynamically at probe time (the application root node carries `identifier == bundleId` on every app; counting it toward `minIdentifierCount` was a semantic bug, not a per-consumer config concern). Default ignore is now `["SplashScreenLogo"]` (generic Expo splash artifact) only. Consumers with explicit `.smix/config.yaml interactiveProbe.ignore` are unaffected; consumers relying on defaults get strictly more correct behavior.
- **`.ips` snapshot heuristic** (`smix run` crash attribution): the no-bundle-id fallback matched a hardcoded consumer app name. Now matches ALL `.ips` files when the bundle is unknown — the before/after diff around the flow run already time-bounds relevance; name-filtering was both consumer-specific and lossy.

### iOS/Android parity

- **Android runner `/tree` snapshot-freshness headers** — `X-Tree-Snapshot-Refresh-Count` + `X-Tree-Snapshot-Wall-Ms` now emitted by the Kotlin runner (v1.0.23 shipped them iOS-only).
- **Android runner version string** — `SmixRunner.VERSION` had frozen at an old build id (`v6.0-c3b`) for multiple releases while the workspace advanced; `/health` lied about the running version. Now tracks the workspace version, and `scripts/release/ship.sh` gates on BOTH the Kotlin `VERSION` and the gradle `mavenCentralVersion` matching the ship version — the drift class is mechanically closed.
- **`elementTypeRaw` documented as iOS-only** (`wire-format.md`): Android has no `XCUIElement.ElementType` numeric; payloads omit the field and deserialize to the default `1`. Android's equivalent triage signal is the full a11y class name in `rawType` plus the runner-emitted `role`.

### Documented-but-unimplemented yaml shapes (docs promised, parser rejected)

- **`tapOn: { dispatch: xcui | daemonProxy }`** — docs described a `mode: pathA|pathB` tap override that never parsed. Implemented as `dispatch:` with the real mechanism names: `xcui` = XCUIElement-anchored dispatch (required for SwiftUI `.sheet`/`.alert`/`.confirmationDialog`/`.fullScreenCover` dismiss bindings; requires `id:`; cross-platform via the runner's id-anchored tap), `daemonProxy` = XCTRunnerDaemonSession synthesize (stubborn RN Pressables; iOS-only). This is the GENERIC surface for what the `v2-*` fixture-namespace auto-routing heuristics did for smix's own selftest — those heuristics remain (scoped to smix's own id namespace, zero third-party blast radius) but are frozen; new yaml uses `dispatch:`.
- **`waitForAnimationToEnd: { timeout: N }`** — maestro-canonical map form now parses (docs showed it; parser only accepted bare/integer forms).
- **`anchorRelative:`** — accepted as alias of `anchored:` in `tapOn` and fallback-chain elements (3 docs pages promised the alias since v5.20).
- **`runFlowConditional:`** — was documented as a verb name in 2 places but never parsed (it's the internal enum variant name). Docs corrected to the canonical `runFlow: { when: …, file|commands: … }` shape.

### Docs alignment sweep

- `02-yaml-reference.md` — `waitForAnimationToEnd` described as "blocks until UI quiescent" (wrong since ever; it's a fixed sleep). Rewritten. Added `runFlow.when.notVisible`, OCR-in-verbs section, `SMIX_AUTO_OCR_FALLBACK` + `SMIX_TAP_OCR_POLL_MS` env docs.
- `04-actions.md` — OCR fallback tap + poll semantics, OCR-aware scrollUntilVisible, real `dispatch:` surface replacing the fictional pathA/pathB.
- `05-cli.md` — `--dry-run`/`--check`, `--retry`, `--debug-output` flags + env var table.
- `06-fixtures.md` — the `- fixture:` verb host-app contract (the `qa-bubble-toggle` toggle id, chip testIDs, completion-signal registry shape) was only documented in non-public notes; now in the public guide with the registry JSON verified against `smix-fixture`'s actual wire shape.
- `verb-parity.md` — version-at-freeze refreshed, `extendedWaitUntil` poll cadence corrected (250 ms, not 100 ms), OCR-in-fallback + snapshot-header rows updated.
- `wire-format.md` — `elementTypeRaw`, `role`, snapshot-freshness headers documented.
- `08-cookbook.md` — conditional-flow recipe corrected to the real verb shape + `notVisible` idempotency example.

### Test-infra fix

- v1.0.23's `SMIX_AUTO_OCR_FALLBACK` parser tests mutated process env under a Mutex — which serialized the env-touching tests against each other but still raced every OTHER parallel test parsing a bare-string selector (observed as flaky failures on two fixture tests). Replaced with a thread-local override seam (`set_auto_ocr_fallback_override`, `#[doc(hidden)]`); tests no longer touch process env at all. 3× consecutive full-bucket runs green.

### Ship gate

- 77 parser tests (+5 new: dispatch ×3 shapes, anchorRelative alias, waitForAnimationToEnd map form ×2) + 88 runtime_mock tests (+3 new dispatch-routing tests) green.
- Full workspace green; Swift build + Android Kotlin compile green.
- Real-sim smoke on Preferences (iOS) for the probe-ignore change.

## [1.0.25] — 2026-07-13

Two follow-up fixes to the v1.0.24 D1/D2 OCR-visibility work, from validating a conditional-gate ceremony (`runFlow when.notVisible: qa-bubble file: qa-gate-passcode.yaml`) on a real batch:

### `SMIX_AUTO_OCR_FALLBACK` splits regex-OR strings per alternative on OCR tier

Pre-v1.0.25, bare-string `visible: 'A|B'` under the v1.0.23 auto-lift became:
```
fallback: [text: /A|B/i, ocrText: 'A|B']
```
Text tier's regex worked; OCR tier's literal `"A|B"` was never on screen — Apple Vision doesn't interpret pipes. Observed in the field: a launch flow used `visible: 'Log in to MyApp|Device'` (legacy regex OR), the auto-lift silently misfired OCR, and the launch chain timed out at 45 s.

Fix: split on top-level `|` and emit one `OcrText` tier per alternative AFTER the single regex text tier:
```
'A|B'       → fallback: [Text('/A|B/i'), OcrText('A'), OcrText('B')]
'A|B|C'     → fallback: [Text('/A|B|C/i'), OcrText('A'), OcrText('B'), OcrText('C')]
'Sign In'   → fallback: [Text('Sign In'), OcrText('Sign In')]      # unchanged, no pipe
```

Tree tier still covers "either A or B" in one probe (cheap); OCR now has real strings per alternative. Character classes (`[A|B]`) and escaped pipes (`\|`) are respected — split only on top-level pipes. Empty alternatives (`|A|` → just `A`) filtered.

4 new parser tests locked (`parse_visible_bare_string_regex_or_splits_ocr_per_alternative`, `..._no_pipe_unchanged`, `..._three_alternatives`, `..._empty_alternatives_filtered`).

### Skipped diagnostic emitted to stderr per step

v1.0.24 improved the `RunStepReport::Skipped { reason }` string to include the selector + evaluation outcome, but the reason only surfaced in `--debug-output/step-N.json`. Under `stdio: inherit` consumers (a harness invoking `spawnSync(SMIX_BIN, ..., { stdio: 'inherit' })`) the diagnostic was invisible.

Fix: emit `STEP N: <verb-summary> → SKIPPED: <reason>` to stderr after each Skipped step. Non-Skipped outcomes stay quiet — no noise for the happy path.

For a batch of flows each short-circuiting on `runFlow when.notVisible: qa-bubble`, consumers now see:
```
STEP 3: runFlow qa-gate-passcode.yaml (conditional) → SKIPPED: runFlow when.notVisible visible=true ({ id="qa-bubble" }); skipped subflow qa-gate-passcode.yaml
```

### Wire compatibility

- The auto-lift shape change only affects yaml parsed under `SMIX_AUTO_OCR_FALLBACK=1`. Pre-v1.0.25 (and OCR-off) parses unchanged.
- Stderr lines are emitted only when a Skipped outcome occurs. Silent for Ok / ExpandedSubflow / errored outcomes.
- CLI / Rust wire types / other subsystems byte-identical to v1.0.24.

### Ship gate

- 70 total parser tests green (+4 new tests, Mutex-serialized env-touching helper reused).
- 119 workspace test-result-ok buckets green (unchanged bucket count).
- CLI smoke on `visible: 'Log in|Device'` under `SMIX_AUTO_OCR_FALLBACK=1` — dry-run parses to 3-tier fallback as spec.

## [1.0.24] — 2026-07-12

**`runFlow.when.visible` + `inputText` silently no-op — fixed.** Root cause: the tree-only visibility check in `runFlow.when.visible` silently drops `Selector::OcrText` at the tree resolver, so a `fallback: [text, ocrText]` gate under iOS 26.5 + RN 0.86 Fabric a11y drop returns false and the whole conditional body is skipped without any signal. `inputText` never fires because the conditional never enters. 3 fixes land:

### `runFlow.when.visible` fires OCR when selector contains OcrText

Runtime dispatch for `Step::RunFlowInline` and `Step::RunFlowConditional` now goes through `check_selector_visible` (introduced in v1.0.23 as the shared "probe once via tree + OCR" primitive) instead of tree-only `App::find`. When the gate selector contains any `OcrText` sub-selector, OCR fires; when it doesn't, tree resolver runs unchanged. Fast path preserved for OCR-free gates.

Concrete scenario from the field:
```yaml
- runFlow:
    when:
      visible:
        fallback:
          - text: 'For internal testers only'
          - ocrText: 'For internal testers only'
    commands:
      - tapOn: { id: 'qa-passcode' }
      - inputText: '0429'
```
Pre-v1.0.24: `text:` misses under Fabric drop → OCR silently skipped → gate returns false → whole body skipped → `inputText` never fires → passcode field stays empty → 45 s wait inside the (never-entered) conditional appears as ~0 s STEP wall.

Post-v1.0.24: OCR fires on the `ocrText` layer → gate returns true → body runs → `tapOn` + `inputText` deliver as expected.

### `runFlow.when.notVisible` inverse gate

Idempotency pattern: "only enter the conditional if the target state hasn't been reached." Enables:
```yaml
- runFlow:
    when:
      notVisible:              # ← NEW — enter gate only if not already past it
        id: 'qa-bubble'
    file: enter-qa-mode.yaml
```
- Runtime: fires the conditional when the selector is NOT visible.
- Same OCR-aware `check_selector_visible` under the hood — no wire divergence from the `visible` gate.
- Mutually exclusive with `when.visible` at parse time (both Some → parse error with clear message).
- Same `#[serde(default, skip_serializing_if = "Option::is_none")]` treatment — additive on the enum.

### Better `runFlow` Skipped diagnostic

Pre-v1.0.24 message: `runFlow when.visible=false; skipped inline body (5 steps)`. Told consumers nothing about WHAT was checked. Now the reason includes the selector's `describe_selector` form:
```
runFlow when.visible=false ({ fallback=[{ text="For internal testers only" }, { ocr_text="For internal testers only" }] }); skipped inline body (5 steps)
```
For `notVisible`:
```
runFlow when.notVisible visible=true ({ id="qa-bubble" }); skipped subflow enter-qa-mode.yaml
```
Consumers get selector shape + evaluation outcome in one line — sufficient to grep the runner log + know if the gate misfired.

### Wire compatibility

- `Step::RunFlowConditional.when_not_visible` + `Step::RunFlowInline.when_not_visible` new fields, both `Option<Selector>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`. Pre-v1.0.24 serialized flows deserialize with `when_not_visible: None` = unchanged behaviour.
- `runFlow.when.notVisible` parser is additive on the accept-set. Any yaml that parsed before still parses.
- Runtime `evaluate_run_flow_gate` shared method centralizes the gate evaluation for both variants and both gate types.
- No wire / HTTP surface changes.
- CLI / other subsystems byte-identical to v1.0.23.

### Ship gate

- 3 new parser tests: `parse_run_flow_conditional_when_not_visible`, `parse_run_flow_inline_when_not_visible`, `parse_run_flow_when_visible_and_not_visible_together_rejects`. 66 total parser tests green (+3 new).
- Full workspace `cargo check` + `cargo test` green (119 test-result-ok buckets, unchanged bucket count).
- Real-sim empirical validation pending on the next dogfood batch — the failing case (a qa-gate ceremony wrapped in `runFlow.when.visible` with `fallback: [text, ocrText]`) is ready to test.

## [1.0.23] — 2026-07-12

**4 new fixes extending the v1.0.22 OCR-runtime work** to `tapOn` / `scrollUntilVisible`, plus a snapshot-freshness diagnostic and an ergonomic bare-string auto-OCR opt-in. The v1.0.22 OCR-fallback path was validated on real workload (a bootstrap batch that passed 3/3 on v1.0.22 vs 0/3 on v1.0.21 with the same yaml), and the auto-captured `.smix/timeouts/*.png` cut triage-per-failure from 4-5 turns down to 1.

### `tapOn: fallback` implicit poll window when OcrText present

Pre-v1.0.23 `run_tap` fallback was one-shot: try every sub-selector once, exit. On iOS 26.5 + RN 0.86 Fabric the tap moment often races the app's post-transition mount — OCR misses because Vision snapshots BEFORE the target text is visible, not because it isn't there.

Fix: when the fallback contains any `OcrText` sub-selector, the whole chain is now polled within `SMIX_TAP_OCR_POLL_MS` (default 3000 ms) at 250 ms cadence. First hit wins. Fast path (no OCR anywhere) unchanged: single pass, no poll — pre-v1.0.23 semantics preserved for tree-only selectors.

The failure hint now names the poll budget for consumer visibility: `v1.0.23 poll budget (SMIX_TAP_OCR_POLL_MS, default 3000 ms) activates automatically when Fallback contains OCR — bump it if your post-transition mount is slower than 3 s.`

### `scrollUntilVisible` fires OCR between scroll strokes

Pre-v1.0.23 `Step::ScrollUntilVisible` delegated to `driver.scroll`, whose tree-only resolver couldn't see off-screen targets in degraded a11y trees (RN 0.86 Fabric LazyColumn/LazyRow drops off-screen items on iOS 26.5).

Fix: new adapter path `scroll_until_visible_with_ocr` — activates when the selector contains any `OcrText`. Per iteration: probe via `App::find` (tree) AND `App::find_by_text_ocr` (OCR); first hit stops the scroll. `scroll_screen(direction)` swipes between iterations. 30-swipe budget + 20 s wall (matches driver's `driver.scroll`). Fast path (no OCR anywhere) unchanged.

Shared helper `check_selector_visible` used by both the tapOn poll and the scroll poll — single implementation of "probe this selector once via tree + OCR".

### `X-Tree-Snapshot-Refresh-Count` + `X-Tree-Snapshot-Wall-Ms` response headers on /tree

Consumers debugging `--all` batch snapshot drift want a signal that the runner is (or isn't) doing fresh work. Fix — two additive headers, wire body byte-identical:

- `X-Tree-Snapshot-Refresh-Count` — cumulative /tree successful serves since runner boot (monotonic UInt64). Consumers subtracting between calls detect stalls.
- `X-Tree-Snapshot-Wall-Ms` — how long THIS `snapshotHandler` invocation took end-to-end. Trending upward across a batch = XCUITest bogging down under sustained JS reload pressure.

An alternative proposal — adding `snapshotAgeMs` / `snapshotRefreshCount` to the JSON body under a wrapping `root` field — was rejected: a wire body wrap would break every existing consumer that parses the top-level as an A11yNode. Headers are additive — pre-v1.0.23 consumers see zero change; new consumers add a single header read.

### `SMIX_AUTO_OCR_FALLBACK=1` bare-string auto-lift

In a real consumer corpus, every flow spelled out the 3-line `visible: fallback: [text, ocrText]` form. Fix — env-opt-in `SMIX_AUTO_OCR_FALLBACK=1` lifts bare-string `visible: 'X'` to `visible: fallback: [text: X, ocrText: X]` at parse time. Reduces yaml boilerplate ~40% for degraded-tree callers; portable back down to versions with less-degraded trees (bare form still parses without the env).

Accepted truthy values: `1`, `true`, `TRUE`, `yes`. Anything else (including unset) leaves bare strings as `Selector::Text` — pre-v1.0.23 semantics preserved.

Reading the env at PARSE time (not RUN time) keeps the emitted Selector shape stable across a flow — you can't have "sometimes this yaml parses to Text, sometimes to Fallback" depending on runtime state, which would violate the parser's determinism contract.

4 new parser tests locked (`parse_visible_bare_string_default_stays_text`, `..._with_env_lifts_to_fallback`, `..._with_env_true`, `..._with_env_zero_stays_text`) + Mutex-serialized to survive Cargo's default parallel test execution.

### Wire compatibility

- `X-Tree-Snapshot-Refresh-Count` + `X-Tree-Snapshot-Wall-Ms` headers additive — pre-v1.0.23 consumers see zero change.
- `SMIX_AUTO_OCR_FALLBACK` env-off ⇒ bare-string `visible: 'X'` still parses to `Selector::Text`.
- tapOn / scrollUntilVisible without any OCR in the selector: fast path preserved — no polling, no perf change.
- CLI / other subsystems byte-identical to v1.0.22.

### Ship gate

- 119 test-result-ok buckets across the workspace green (63 parser + 56 elsewhere; +4 new parser tests for the auto-lift).
- Full workspace `cargo check` green + Swift build green.
- Real-sim empirical validation pending on the next dogfood batch — failing cases for both tapOn OCR (a force-update Skip flake) and scrollUntilVisible OCR (an off-screen deeplink panel) are ready.

## [1.0.22] — 2026-07-12

**iOS 26.5 + RN 0.86 Fabric tree-degradation triage upgrade.** On Xcode 26.6 + iOS 26.5 sim + RN 0.86 New Arch (Fabric), `GET /tree` returns every child under the app root with empty `identifier` and empty `label` — nodes visibly showing (e.g.) a login button that carries JSX `testID` + `accessibilityLabel` + `accessibilityRole="button"` + `accessible={true}`. Bootstrap flows time out on the first `extendedWaitUntil` regardless of resetAppData / clearAppData choice, and the `fallback: [ocrText]` last resort silently never fires. Three fixes land:

### `extendedWaitUntil.visible.fallback: [ocrText: ...]` now actually calls OCR

Parser accepted `ocrText` in fallback since v1.0.20, but the runtime dispatched every selector through `App::wait_for` which uses the tree resolver — the tree resolver skips `Selector::OcrText` (correct behavior in isolation; OCR is meant to be dispatched at the adapter layer). Consumers who spelled `fallback: [id, text, ocrText]` got 45 s of pure `/tree` polls and never a single Vision call.

New adapter method `wait_for_visible_with_ocr` splits the fallback per poll iteration:
- Tree-resolvable sub-selectors (Id / Text / Label / Role / LocalizedText / Anchor / AnchorRelative / Focused / Point) fire via `App::find`.
- `OcrText` sub-selectors fire via `App::find_by_text_ocr`.
- First hit wins. OCR members run LAST in each iteration so tree hits pre-empt OCR cost.
- Standalone `Selector::OcrText` at top level: polls `find_by_text_ocr` on the same 250 ms cadence as the driver.
- Fast path: selectors without any `OcrText` anywhere still delegate to `App::wait_for` unchanged.

Timeout emits a per-layer trace: `L1 id=btn-…: MISS; L2 text=Log in: MISS; L3 ocrText=Log in: MISS`.

### Screenshot + tree JSON always captured on `extendedWaitUntil` timeout

Pre-v1.0.22 required `--debug-output <dir>` to get a fail PNG + tree snapshot. Consumers debugging a tree-degradation regression in CI didn't have that wired; every timeout left them blind. Now every `extendedWaitUntil` timeout auto-captures both.

Sink resolution:
1. `--debug-output <dir>` if set (same convention as per-step debug).
2. Else `<CWD>/.smix/timeouts/` (repo-scoped triage; already in typical gitignores).
3. Else `~/.local/share/smix/timeouts/`.

File names: `timeout-extendedWaitUntil-<epoch-ms>.png` + `.tree.json`. The written paths are appended to the failure's existing hint (`v1.0.22 timeout capture: screenshot=<path> tree=<path>`) so AI-readable output surfaces them.

Best-effort: any screenshot / tree / I/O error is logged to stderr and does not affect the failure verdict.

### `A11yNode.elementTypeRaw` numeric on wire (partial fix for RN Fabric tree gap)

The root-cause diagnosis: iOS 26.5 XCUITest returns empty `identifier` and empty `label` for RN 0.86 Fabric-mounted views despite the JSX setting `testID` and `accessibilityLabel`. That's an app-side (RN → UIAccessibility bridge) issue, not a smix serializer bug. But smix consumers had no way to see that from the wire: `rawType` was the only exposed type info, and the numeric `XCUIElement.ElementType.rawValue` was lost.

Now `A11yNode.elementTypeRaw: u64` ships on every wire payload. Consumer client-side triage:
- `elementTypeRaw != 1 && identifier == "" && label == ""` ⇒ iOS types this as a real element (`.button`, `.textField`, `.staticText`, ...) but the a11y bridge dropped its name — app-side fix needed (RN 0.86 Fabric accessibility bridge on iOS 26.5).
- `elementTypeRaw == 1` (`.other`) ⇒ plain wrapper view, expected to be nameless.

Consumers can now distinguish "smix bug" from "RN bridge dropped the name" in one field lookup.

Additive on the A11yNode wire; `#[serde(default = "default_element_type_raw")]` returns 1 (`.other`) for pre-v1.0.22 payloads.

### Wire compatibility

- `DiagnosticDumpResponse` unchanged.
- `A11yNode.elementTypeRaw: u64` new (default 1) — pre-v1.0.22 consumers ignoring it see zero behaviour change.
- `extendedWaitUntil` semantics preserved for selectors without OCR anywhere.
- Timeout capture is additive — hint on the failure gets extra lines; the failure code / message / structure otherwise unchanged.

### Ship gate

- 119 test-result-ok buckets across the workspace (all pre-existing + new); no regressions.
- Full workspace `cargo check` green.
- Real-sim empirical validation pending on the next dogfood batch: the failing case — `fallback: [id, text, ocrText]` yaml + a screen where the a11y tree is degraded — is ready. If OCR fires and the tree-JSON capture surfaces at timeout, the first two fixes are proved. The numeric type field informs the app-side fix or the choice to fall through to OCR.

## [1.0.21] — 2026-07-12

**iOS 26.5 UIAlertController button role mapping fixed.** Dogfooding reported `tapOn: { role: button, name: 'Reload' }` (newly-parsing in v1.0.20) regressed 3/3 flows on iOS 26.5 sim — the wire and parser are correct, but iOS 26.5 XCUITest now exposes `UIAlertController` action buttons with `elementType == .other` (rawValue 1) instead of `.button` (rawValue 9). Same failure mode expected for SwiftUI `.confirmationDialog`, `.actionSheet`, keyboard `return`/`done` bar buttons on iOS 26+.

### Swift-side action-container button promotion

Fixed at the perception layer (`swift-bridge/Sources/SmixRunnerCore/TreeRoute.swift`, `nodeToDict`). When emitting a tree snapshot, if a node is inside an `.alert` / `.dialog` / `.sheet` ancestor at any depth AND has a non-empty label AND its own elementType is `.other` (1) or `.staticText` (48), the wire `rawType` is promoted to `"button"`. This preserves `role: button` semantics across iOS versions without requiring per-consumer yaml patches.

- Promotion is **ancestor-scoped**, not global — a `.other` node outside an action container stays `"other"`.
- Promotion requires a **non-empty label** — decorative background views under an alert are not swept up.
- Promotion **never demotes** — a real `.button` (rawValue 9) inside an action container stays `"button"`.
- Nested containers (a sheet inside an alert) don't loop-double-promote; we track a single boolean.

### Wire compatibility

- `rawType` field on the wire is unchanged in shape (still `String`).
- Existing yaml `role: alert` / `role: dialog` / `role: sheet` targeting the container itself is unaffected — we only touch descendant elementTypes, not the container's own.
- Pre-v1.0.21 consumers that were matching alert-buttons via `text:` or `id:` still see the same match — text and id fields aren't touched.
- CLI / adapter parser is byte-identical to v1.0.20.

### Ship gate

- 7 new Swift unit tests in `TreeRouteTests` (`test_serialize_alertOtherChildWithLabel_promotedToButton`, `..._alertStaticTextChildWithLabel_...`, `..._dialogNestedButton_...`, `..._alertOtherChildNoLabel_notPromoted`, `..._otherOutsideActionContainer_notPromoted`, `..._realButtonUnderAlert_stillButton`, `..._sheetOtherChild_...`) — 26 TreeRoute tests total, all green.
- Real-sim empirical verification pending on the next dogfood batch (the failing 3/3 case — an alert-button `role: button, name: 'Reload'` yaml — is ready and will confirm v1.0.21 resolves it).

## [1.0.20] — 2026-07-12

**3 docs/impl gaps closed.** The v1.0.19 observability wins (`lastInteractiveNamedIds` at top-level + `AppUnavailableReason` disambiguation) held up on real workload — bootstrap batch flow completion reached 2/3 passing, with the remaining failure isolated to a downstream app-side native race (`expo::setProperty` / `ConstantDefinition.buildDescriptor`), not smix.

### `extendedWaitUntil.visible` accepts every selector key `tapOn` does

`docs/ai-guide/03-selectors.md` promised `ocrText:` as a first-class selector everywhere. Reality: `visible_to_selector` in `crates/smix-adapter-maestro/src/parser.rs` only accepted `text` and `id`. Fixed — now accepts every base selector form: `text`, `id`, `label`, `role` (+ optional `name`), `ocrText`, `localized_text`, `fallback`.

All 8 verbs that route through `visible_to_selector` benefit at once: `extendedWaitUntil.visible/.notVisible`, `assertVisible`, `assertNotVisible`, `scrollUntilVisible`, `copyTextFrom`, `runFlow.when.visible`, `tapOn.anchored.anchor`.

### `tapOn: {role, name}` + `tapOn: {label}` parse

`Selector::Role` wire type exists (since v5.x); the yaml parser just wasn't wiring it. Fixed — `parse_tap_on` now accepts:

```yaml
- tapOn:
    role: button        # camelCase (wire) or lowercase (docs-friendly) — both work
    name: 'Submit'      # optional Pattern (literal or |-alternation regex)

- tapOn:
    label: 'Home tab'   # accessibilityLabel strict equal (Selector::Label)
```

Role parser tolerates docs-friendly aliases: `role: textfield` → `Role::TextField`; `role: checkbox` → `Role::CheckBox`; `role: heading` → `Role::StaticText` (nearest wire equivalent since iOS/SwiftUI has no `.header` XCUIElement type). Unknown roles emit an actionable error listing every accepted variant.

### `smix run --dry-run` alias for `--check`

`--check` already existed with the exact "parse-only, no runner, no simulator" semantics consumers asked for, but `--dry-run` is the idiomatic name in most CLI tools. Added `--dry-run` as a clap alias for `--check`; output prefix changed to neutral `smix run: parse OK/FAIL <path> (N steps)` so it reads correctly under either name. Also appends a summary line: `smix run: parse OK — N flow(s), M total step(s)`.

### Wire compatibility

- `smix_selector::Role` re-exported at crate root (was `pub use smix_screen::Role` internally) — adapter crates can now `use smix_selector::Role` without pulling `smix-screen` directly.
- All parser changes are additive on the accept-set — no yaml that parsed before still fails.
- Docs updated in `docs/ai-guide/03-selectors.md §4 Role` to enumerate every supported role and note the "role works anywhere a selector map does" broader guarantee.

### Ship gate

- 59 parser tests (5 new: `parse_extended_wait_until_visible_ocr_text`, `..._role_name`, `..._label`, `parse_tap_on_role_name`, `..._role_lowercase_alias`, `..._role_unknown_errors_actionably`, `..._label`) + 25 CLI runner tests + all pre-existing green across touched crates.
- CLI dry-run smoke on 3-step yaml with `tapOn: {role, name}` + `extendedWaitUntil.visible: {ocrText}` + `tapOn: {label}` — parses clean, reports "3 steps, 1 flow".
- Unknown role smoke — emits full accepted-roles list, exit 2.

## [1.0.19] — 2026-07-12

**Post-mortem triage QoL.** Real-workload validation of v1.0.18 confirmed:
- Both v1.0.18 wins (D1 per-session `interactiveNamedIds` + D2 `waitForAnimationToEnd: N`) landed cleanly.
- **`.ips` growth 36→36 across 5 consecutive batches** — native cold-boot crash chain closed decisively (v1.0.14 → v1.0.18).
- Flow depth advanced 6–8 steps in every case; remaining stalls all on target-screen `waitFor { text: … }` (downstream RN Fabric a11y-label propagation, not smix).

### Top-level `lastInteractiveNamedIds` on `/diagnostic/dump`

Per-session `interactiveNamedIds` (v1.0.18) goes with the session when `close-all` teardown fires. Post-batch triage often runs AFTER teardown, so the sample vanishes right when consumers want it.

Wire additions (all `#[serde(default)]`, backward-compat):
- `DiagnosticDumpResponse.last_interactive_named_ids: Vec<String>` — most-recent non-empty sample across all `launchApp` completions since runner boot. Survives session close.
- Swift `SessionRoute.DiagnosticSnapshot.lastInteractiveNamedIds: [String]`; runner-side `LastInteractiveIdsBox` holder updated on every non-empty launch outcome.
- `smix diagnostic dump` (text mode) prints one line: `lastInteractiveNamedIds (N): id1, id2, ...` or `[]  # no launch has completed with a non-empty sample yet`.
- `smix diagnostic dump --json` emits the same field on the top-level `runner` object.

Per-session `sessions[n].interactiveNamedIds` from v1.0.18 remains — this new top-level field is the "last-values-standing" post-teardown observation surface, not a replacement.

### Wire compatibility

- `DiagnosticDumpResponse.last_interactive_named_ids` is `#[serde(default)]` + on a `#[non_exhaustive]` struct — pre-v1.0.19 consumers ignoring it see zero behaviour change.
- No new HTTP routes. No CLI flag changes. No yaml schema changes.

### Ship gate (real-sim, iOS 26.5 Preferences)

- Baseline v1.0.18 behaviour unchanged; every previous assertion still holds.
- **Verified**: after 1 launch of Preferences, `curl -s -X POST /diagnostic/dump | jq '.lastInteractiveNamedIds'` returns the same 8-name sample as `sessions[0].interactiveNamedIds` and as the launch-app response. After closing that session via `/session/close-all`, `sessions` becomes empty but `lastInteractiveNamedIds` still holds the 8-name sample.

## [1.0.18] — 2026-07-12

**Two QoL additions**, landed alongside real-workload validation of v1.0.17:
- v1.0.17 crash fix confirmed working (0 test_runForever failures, 0 "Failed to get matching snapshot" entries)
- `launchAppReachedInteractive: 6/6` — every launch reached probeable tree
- `.ips` growth 36→36 — native crash triple stays fully closed
- Remaining flow failures **not a smix bug** — RN Fabric a11y-exposure lag during animation (post-tapOn transitions); downstream timeouts + testIDs + `waitForAnimationToEnd` are the knobs

### Per-session `interactiveNamedIds` in `session/list` + `/diagnostic/dump`

Previously only surfaced on `/session/launch-app` response body. The counter alone doesn't tell "probe fired on dev-bubble" from "probe fired on splash-screen artifacts."

Wire additions (all `#[serde(default)]`, backward-compat):
- Swift `SessionRoute.SessionSummary.interactiveNamedIds: [String]` (default empty).
- Swift `SessionEntry.lastInteractiveNamedIds: [String]` on the session table — updated on every `launchApp` completion.
- `session/list` + `/diagnostic/dump` JSON both now include `sessions[n].interactiveNamedIds`.

### `waitForAnimationToEnd` numeric override + doc

Consumers weren't sure if `waitForAnimationToEnd` was a no-op under `SmixQuiescenceSwizzle.m`. Reality: it never went through XCTest idle-wait in the first place — it's always been a fixed 400 ms `tokio::time::sleep`. Undocumented.

Fix:
- yaml accepts `- waitForAnimationToEnd: 500` (integer = ms sleep). Bare form still parses to 400 ms default (maestro-compat).
- `Step::WaitForAnimationToEnd { duration_ms: u64 }` — struct variant.
- Runtime dispatch sleeps the requested milliseconds.
- Docstring on the variant explicitly names that it's a fixed sleep, NOT XCTest quiescence.

2 new parser tests locked (`bare_default_400ms`, `numeric_override`).

### Wire compatibility

- `SessionSummary.interactiveNamedIds` is `#[serde(default)]` — pre-v1.0.18 consumers ignoring the field see zero behaviour change.
- `Step::WaitForAnimationToEnd` variant became `{ duration_ms }` — consumers of the yaml wire (yaml → Step conversion, not `Step` construction in user code) unaffected. Test fixtures using struct literal `Step::WaitForAnimationToEnd` updated.
- No runner-side HTTP surface changes.

### Ship gate (real-sim, iOS 26.5 Preferences)

- Baseline: `POST /session/launch-app` still returns `reachedInteractive:true` + 8 sample ax-ids as v1.0.17.
- **Verified**: after launch, `session/list` and `/diagnostic/dump` both surface `sessions[0].interactiveNamedIds: ["Settings","AdditionalDimmingOverlay","com.apple.settings.primaryAppleAccount",…8]`. Same 8-name sample as the launch-app response.

682 workspace cargo tests (+2 new parser tests for D2) + all pre-existing green. No wire regressions.

## [1.0.17] — 2026-07-12

**Hotfix: v1.0.16 introduced a hard-crash mode in the interactive polling loop.** Root cause: `descendants(matching:).element(boundBy: i)` is XCTest-lazy — the element resolves at access time against the CURRENT tree. When the tree shrunk mid-iteration (a `stopApp + openLink dev-launcher` between test phases), XCTest raised an unrecoverable assertion "No matches found for Element at index N" that killed `test_runForever` and the runner process, taking subsequent flows down with it.

**Before this crash surfaced, the v1.0.16 snapshot-refresh DID help** — `force-update.yaml` reached STEP 47/47 vs the previous max of 34, and `.ips` growth stayed at 36 → 36 (native crash triple stays fully closed).

### Walk frozen `XCUIElementSnapshot` instead of live-query enumeration

Replaces:
```swift
_ = try? entry.app.snapshot()
let query = entry.app.descendants(matching: .any)
for i in 0..<query.count {
  let el = query.element(boundBy: i)   // lazy resolution at access → hard-fail on shrink
  ...
}
```

with:
```swift
guard let snap = try? entry.app.snapshot() else { return [] }
collectInteractiveIds(snap.dictionaryRepresentation, ignore, ids, ...)
```

- `snap.dictionaryRepresentation` returns a frozen in-memory tree that we walk recursively, collecting non-empty `accessibilityIdentifier` values not in the ignore list. Same pattern the runner already uses for modal popup collection (see `collectPopupNodes`) and keyboard focus detection (see `FocusedIdentifier.find`).
- `snapshot()` itself still forces XCUITest to re-scrape the a11y hierarchy from scratch (v1.0.16 fix for the Fabric mount-item-drain race). The walk over the returned snapshot is safe against any subsequent tree mutation.
- Pathological-tree stall guard: walk stops at 200 enumerated nodes (guards against runaway lists).

### Ship gate (real-sim, iOS 26.5 Preferences)

- Baseline: `POST /session/launch-app waitForInteractiveMs:15000` → `HTTP 200, reachedInteractive:true, interactiveNamedIds:["Settings","AdditionalDimmingOverlay",…8]`. Snapshot-walk yields the same result as v1.0.15/v1.0.16 on the working Preferences case.
- **Stress test — 3 rapid terminate + launch cycles** to trigger the tree-shrink race pattern observed in the field. Every cycle returned `reachedInteractive:true` and runner stayed reachable after all cycles. `/health` still returning 200. v1.0.16 in the same scenario would have crashed after 1-2 cycles.

### Wire compatibility

- No wire changes. All v1.0.15 wire shape unchanged.
- Runner-side behavior change is invisible to consumers unless polling was hitting the tree-shrink race, in which case runner-death → runner-alive is the observation flip.

680 workspace tests + all pre-existing tests green.

## [1.0.16] — 2026-07-12

**Hotfix: v1.0.15's interactive polling had a stale-snapshot bug on RN Fabric + iOS 26.5 sim.** The exact race: RN 0.86 Fabric New Arch populates the a11y tree via `RCTMountItemProtocol` as mount items drain, NOT during layout. XCUITest's snapshot cache holds the sparse pre-drain tree, and `descendants(matching:)` returned the same cached snapshot every poll iteration.

### Swift snapshot-refresh in interactive polling

- `launchApp` handler now calls `_ = try? entry.app.snapshot()` on every polling iteration before reading `descendants(matching:)`. Forces XCUITest to re-scrape the a11y hierarchy from scratch, catching mount-item-drain updates.
- No `waitForQuiescenceIncludingAnimations` call — smix's existing `SmixQuiescenceSwizzle.m` already no-ops that private XCTest daemon idle-wait for performance. Snapshot alone forces the invalidation.
- `.smix/config.yaml interactiveProbe:` schema unchanged. Config-driven ignore-list and minIdentifierCount still work as v1.0.15 shipped.

### yaml `launchApp: { waitForInteractiveMs }` marker

- Parser accepts the new field on the map form of `launchApp:`.
- `Step::LaunchApp.wait_for_interactive_ms: Option<u64>` — additive; `#[serde(default)]`.
- Runtime: emits a warning (non-fatal) explaining the SDK launch pathway (`simctl launch --args`) is host-side and can't route to `/session/launch-app`. Consumers who want interactive gating use the `clearAppData` yaml verb instead — its SDK path defaults `wait_for_interactive_ms: Some(30_000)` since v1.0.15. Full first-class routing lands in a follow-up release that unifies the two launch pathways.

### Ship gate (real-sim, iOS 26.5 Preferences)

- Baseline reproducibility check — the v1.0.16 snapshot-refresh doesn't regress the working Preferences case that v1.0.15 shipped on:

```
POST /session/launch-app  {sessionId, waitForForegroundMs:15000, waitForInteractiveMs:15000}
→ HTTP 200
→ reachedInteractive:true
→ interactiveNamedIds:["Settings","AdditionalDimmingOverlay",
                       "com.apple.settings.primaryAppleAccount", …8]
```

Real-world validation (a consumer bootstrap batch on RN Fabric + iOS 26.5) happens downstream — launch-fresh flows migrate to `clearAppData` (which gets the interactive probe with v1.0.15's default and now v1.0.16's snapshot-refresh) and rerun.

### Wire compatibility

- No wire changes (v1.0.15 wire shape unchanged).
- Runner-side behavior change is invisible to consumers unless the polling loop was hitting the stale-snapshot case; when it was, the observation flip is (a) v1.0.15 always saw `reachedInteractive:false` on Fabric or (b) v1.0.16 sees `reachedInteractive:true` once the tree actually populates.

680 workspace tests + all pre-existing tests green.

## [1.0.15] — 2026-07-11

**Interactive-probe polling + app-unavailable reason disambiguation + retry attribution — the v1.0.14 deferred work.** Wire scaffolding from v1.0.14 now populated with the Swift + CLI implementation.

### Interactive-probe polling (Swift-side)

- Wire: `SessionAppLifecycleRequest.wait_for_interactive_ms: Option<u64>` (additive; `#[serde(default)]`).
- Wire response: `SessionAppLifecycleResponse.reached_interactive: bool` + `interactive_named_ids: Vec<String>` (up to 8 sample ax-ids captured at fire moment).
- Runner: after `.state == .runningForeground` is observed, the `launchApp` handler polls `entry.app.descendants(matching: .any)` at 500 ms cadence, counts descendants with non-empty `accessibilityIdentifier` NOT in the ignore-list, fires `reachedInteractive` on ≥ `minIdentifierCount`, or times out and increments `launchAppTimedOutBeforeInteractive`.
- Config file: `.smix/config.yaml interactiveProbe: { minIdentifierCount: 3, ignore: [SplashScreenLogo, com.example.app] }`. CLI reads via `serde_norway`, JSON-encodes, forwards to runner as `TEST_RUNNER_SMIX_INTERACTIVE_PROBE_JSON`. Runner falls back to bundled defaults when absent.
- SDK: `App::clear_app_data_with_launch` defaults `wait_for_interactive_ms: Some(30_000)` — consumers using yaml `clearAppData` automatically see `launchAppReachedInteractive` counter delta with zero yaml migration.
- Counter fields `launch_app_reached_interactive` + `launch_app_timed_out_before_interactive` in `SessionLifecycleCounters` are now populated by the runner (were 0 in v1.0.14 wire-scaffold).

### `AppUnavailableReason` enum + hint field on `/tree` unavailable envelope

- Swift `TreeRoute.unavailable(reason:hint:)` variant emits enriched `{"ok":false,"error":"snapshot_unavailable","reason":"alive-but-tree-empty","hint":"…"}` body. Legacy `TreeRoute.unavailable()` still present for compat.
- Swift `AppUnavailableReason` enum: `crashedDuringInit` / `aliveButTreeEmpty` / `aliveButTreeStale` / `driverDisconnected` / `unknown`. Each carries a `defaultHint: String` steering downstream tooling.
- Runner-side detection in `SmixRunnerServer.swift` `/tree` handler:
  - Cache-suppressed short-circuit → `crashed-during-init` (observed XCTIssue about app not running).
  - Snapshot handler returned nil → consults `currentUnavailableReasonInferer` task-local closure. UITest target reads `XCUIApplication.state` for the current bundle: `.notRunning` → `crashed-during-init`; foreground/background running → `alive-but-tree-empty`; unknown → `.unknown` fallback.
  - Fallback (guarded closure threw entirely) → `driver-disconnected`.
- Wire in `smix-runner-client`: `RunnerTransportError::AppUnavailable` gains `category: Option<String>` + `hint: Option<String>` fields. `classify_error_body` discriminates v1.0.15 category values (`crashed-during-init` etc.) from legacy free-form `reason` strings; both populate cleanly for backward compat.
- Pre-v1.0.15 runners emitting legacy `{"ok":false,"error":"snapshot_unavailable"}` land in `category: None, hint: None` — the consumer's error message stays functional either way.

### `smix run --retry N` + per-flow attempt attribution

- CLI: new `--retry <N>` flag on `smix run` (default 1 = pre-v1.0.15 behaviour).
- Runtime: each flow wrapped in an attempt loop; retries only fire on non-zero exit; first success short-circuits.
- Per-attempt tracking captures `attempt_index`, `status` (`ok`/`timeout`/`error`), `error_class` (`TIMEOUT`/`DRIVER_ERROR`/`EXPECTATION_FAILURE`/`RUNNER_UNREACHABLE`), `wall_ms`, and any new `.ips` filename that appeared under `~/Library/Logs/DiagnosticReports/` during the attempt's window (attribution vs whole batch).
- Persistence: `~/.local/share/smix/flow-attempts.json` (last 32 flows) via new `smix-simctl::set_flow_attempts_persist_path` (parallels the v1.0.7 `subprocess_ring` and v1.0.14 `reset_app_data_counters` patterns).
- CLI dump overlay: `smix diagnostic dump` (non-JSON) renders a new `=== recent flows (retry attribution) ===` section per flow with per-attempt lines; `--json` payload gets `runner.recentFlows: Vec<FlowAttemptRecord>` (wire type land in v1.0.14).

### Wire compatibility

- All new request/response fields carry `#[serde(default)]`. Pre-v1.0.15 clients see zero behaviour change.
- `SessionAppLifecycleRequest.wait_for_interactive_ms: Option<u64>` — opt-in.
- `SessionAppLifecycleResponse.reached_interactive: bool` + `interactive_named_ids: Vec<String>` — additive.
- `TreeRoute.unavailable(reason:hint:)` — new variant; legacy `unavailable()` kept.
- `RunnerTransportError::AppUnavailable.category` + `.hint` — additive Option fields.
- `SessionLifecycleCounters.launch_app_reached_interactive` + `launch_app_timed_out_before_interactive` — already in v1.0.14 wire; v1.0.15 populates.
- `DiagnosticDumpResponse.recent_flows` — already in v1.0.14 wire; v1.0.15 populates via CLI overlay.

### Ship gate (real-sim, iOS 26.5)

```
$ smix --version                                     → smix 1.0.15
$ smix runner install --force                       → extracted 303 files at v1.0.15
$ /health.runnerVersion                              → "1.0.15"

$ curl -X POST /session/open …
$ curl -X POST /session/launch-app -d '{"sessionId":"…","waitForForegroundMs":15000,"waitForInteractiveMs":15000}'
→ HTTP 200
→ reachedInteractive: true
→ interactiveNamedIds: ["Settings", "AdditionalDimmingOverlay", "com.apple.settings.primaryAppleAccount", …8 sampled]

$ smix diagnostic dump | grep -A1 interactive
  interactive: reachedInteractive=1 timedOutBeforeInteractive=0  # timedOut>0 → process foreground but a11y tree unusable

$ /diagnostic/dump payload sessionCounters
  launchAppReachedInteractive: 1
  launchAppTimedOutBeforeInteractive: 0
```

680 workspace tests + all pre-existing tests green. `smix run --retry` mechanism not exercised in real-sim gate (needs a yaml with flaky expectations to fail-then-retry, out of scope for Preferences smoke); implementation locked by static tests.


## [1.0.14] — 2026-07-11

**resetAppData verb (URL-scheme JS-wipe) + external metro log tail (`--metro-log <path>`) + verb-selection guide.**

Version jump 1.0.11 → 1.0.14 (no interim v1.0.12 or v1.0.13 published).

### `resetAppData` verb (URL-scheme JS-wipe)

Fixes the "dev-fixture ceremony cost" problem: every prior `clearAppData` wiped the app's container INCLUDING expo-dev-client's persisted metro URL + Metro bundle cache + dev-tools state — replaying a 15-30 s dev-client cold-boot ceremony every launch.

New verb: `resetAppData` fires an app-owned URL scheme on the host (`simctl openurl <UDID> <url>`), optionally waits for a completion signal on the external metro log tail, then returns. No container tear. Consumer app decides scope (typically `mmkv.clearAll()` + `console.log('[dev] reset-complete token=<uuid>')`).

yaml shapes:

```yaml
# short form
- resetAppData: 'myapp://dev-mutate?action=reset'

# map form
- resetAppData:
    via: url-scheme            # only 'url-scheme' today; extensible
    url: 'myapp://dev-mutate?action=reset'
    waitFor:
      logLinePattern: '\[myapp-dev\] reset-complete token='
      # OR: sleepMs: 500 (best-effort fallback when --metro-log unset)
    timeoutMs: 5000
```

- `Step::ResetAppData { url, wait_for, timeout_ms }` in `smix-adapter-maestro`; parser accepts short-form + map-form.
- `smix_sdk::ResetAppDataWaitFor` enum (`LogLinePattern(String)` / `Sleep(u64)`) shared between adapter Step and SDK.
- Runtime dispatch fires `simctl openurl` via `App::open_url`, then either sleeps or awaits a `smix_metro_log::MetroLogTail::await_signal` match — the tail is provided by `smix run --metro-log <path>`.
- `smix-simctl::increment_reset_app_data_total()` + `increment_reset_app_data_timed_out()` counters, persisted to `~/.local/share/smix/reset-app-data-counters.json` so `smix diagnostic dump` (later, separate process) surfaces the counts.

Wire counter fields in `SessionLifecycleCounters`: `reset_app_data_total`, `reset_app_data_timed_out`. CLI-side populated (host-side dispatch, no runner HTTP round-trip for the reset itself).

### External metro log tail (`--metro-log <path>` on `smix diagnostic dump`)

Fixes the "log gate skipped — metro was already running externally" problem: consumers who spawn metro externally (`nohup bun dev > /tmp/metro.log`) couldn't see JS-side log signal when a flow stalled.

- New CLI flags on `smix diagnostic dump`:
  - `--metro-log <path>` — tail the last N lines from this file at dump time.
  - `--metro-log-tail-lines <N>` — default 200.
- New `tail_lines(path, n)` helper — seeks from EOF in 8 KB chunks, splits on `\n`, handles UTF-8 split across chunk boundaries, files smaller than one chunk, files with no trailing newline. 6 unit tests locked.
- New wire field `DiagnosticDumpResponse.metro_log_tail: Vec<String>` — CLI-side populated at dump time (not runner). Backward-compat additive.
- CLI display gains a `=== metro log tail (last N of file) ===` section when populated.
- Also lands `smix diagnostic dump` sections for `resetAppData` counters + `interactive` counters (v1.0.15 will populate the latter).

For runtime tail during `smix run` (used by v1.0.14's `resetAppData waitFor: { logLinePattern }` and pre-existing `expect.signal` verbs), the existing `smix-metro-log FileTailSubscriber` + `MetroLogTail` continue to serve — no new subscriber design required.

### Verb-selection guide

- A verb-selection guide — decision tree + comparison matrix for `clearAppData` vs `resetAppData` vs `clearState + clearKeychain`, plus a migration crib from pre-v1.0.14 yaml to the split baseline + fast-path pattern.

### Forward-compat wire scaffolding (populated in v1.0.15)

Wire types added in v1.0.14, Swift/impl side deferred to v1.0.15 so consumers get a coherent interactive-probe release rather than a half-populated one:

- `SessionLifecycleCounters.launch_app_reached_interactive` + `launch_app_timed_out_before_interactive` (interactive-probe counters; Swift-side polling not yet wired — always 0).
- `FlowAttemptRecord` + `FlowAttempt` types + `DiagnosticDumpResponse.recent_flows: Vec<FlowAttemptRecord>` (retry attribution; --retry N mechanism not yet wired — always empty).
- All `#[serde(default)]` — a v1.0.14 consumer ignoring the fields sees zero behaviour change; v1.0.15 populates the same fields without a wire migration.

### Wire compatibility

- New request/response fields carry `#[serde(default)]` everywhere.
- `Step::ResetAppData` is a new parser entry — pre-v1.0.14 yaml unaffected.
- `SessionLifecycleCounters` gains 4 fields (2 populated by `resetAppData`, 2 scaffolded for the interactive probe).
- `DiagnosticDumpResponse` gains 2 fields (`metroLogTail` populated CLI-side, `recentFlows` scaffolded).
- No route path changes; no HTTP method changes; no runner-side behaviour change (all v1.0.14 work is on the CLI + host side).

### Ship gate observations (real-sim, iOS 26.5)

```
$ smix --version                                                              # → smix 1.0.14
$ smix runner install --force                                                 # → extracted 303 files at v1.0.14
$ cat ~/.local/share/smix/runner/.smix-runner-version                         # → 1.0.14
$ smix runner up FFC57DAE-4B26-4B0C-9FAD-4F5735C0C2B1 --bundle com.apple.Preferences
runner up: http://localhost:22087/health = 200 (runner v1.0.14)
$ curl -s http://127.0.0.1:22087/health | jq .runnerVersion                   # → "1.0.14"

# --metro-log tail render
$ echo -e "line-1\nline-2\nline-3\nline-4\nline-5" > /tmp/test-metro.log
$ smix diagnostic dump --metro-log /tmp/test-metro.log --metro-log-tail-lines 3
=== metro log tail (last 3 of file) ===
  line-3
  line-4
  line-5

# New counter sections render
$ smix diagnostic dump | head
  resetAppData: total=0 timedOut=0  # timedOut>0 → URL scheme fired but reset-complete log-line never arrived
  interactive: reachedInteractive=0 timedOutBeforeInteractive=0  # timedOut>0 → process foreground but a11y tree unusable
```

680 workspace cargo tests + 3 new clearAppData parser tests + 3 new resetAppData parser tests + 6 new `tail_lines` unit tests + 1 new reset-app-data-counters roundtrip test green.


## [1.0.11] — 2026-07-11

**launchApp launchArgs/launchEnv + wait-for-foreground + always-emit aliveCache + terminate-outcome counters.**

### The three v1.0.10 followup gaps closed

- **`aliveCache: null` in `/diagnostic/dump`.** Root cause: `SessionHandlers.diagnostic` closure read `SmixRunnerServer.currentAppAliveCache` (task-local); FlyingFox's per-request task spawn wasn't propagating the `withValue` scope around `server.run()`. Fix: `test_runForever()` now extracts `AppAliveCache` to a named local `localAppAliveCache` and the diagnostic handler closure captures the reference directly (not via task-local). The dump payload always emits `aliveCache` with a `wired: bool` sentinel + all-zero counters when unwired, so consumers can distinguish "runner has no cache" from "cache present, workload didn't fire".
- **Expo SDK 57 dev-launcher server picker blocking business flow.** `clearAppData` wipes the dev-client's persisted metro URL, next launch shows the picker, SDK 57 URL scheme no longer auto-navigates. Fix: `launchApp` HTTP endpoint (and yaml `clearAppData` step) accept optional `launchArgs: []` and `launchEnv: {}` fields; forwarded to `XCUIApplication.launchArguments` / `.launchEnvironment` before launch. Consumers steer the picker via `-EXInternalMetroPort` launchArg or `EX_DEV_CLIENT_METRO_URL` launchEnv (fixture57 accepts both).
- **`bug_type: 309 exec_terminated_before_ready` `.ips` writes during clearAppData.** Diagnosis: `XCUIApplication.launch()` returns after launch is dispatched, not when the app has signalled launchd ready. Caller's next step (or a batch retry firing another clearAppData) hits terminate mid-launch → XCUIApplication times out cooperative-terminate → falls back to hard kill → launchd catches `exec_terminated_before_ready` → `.ips`. Fix: `launchApp` endpoint accepts `waitForForegroundMs: Option<u64>`. When set, the runner polls `XCUIApplication.state` every 250 ms until `.runningForeground` or the deadline. `App::clear_app_data` defaults to 15 s. Response body carries `waitedMs` + `terminalState` (0 unknown / 1 notRunning / 2 runningBackgroundSuspended / 3 runningBackground / 4 runningForeground) so `/diagnostic/dump` can surface `launchAppReachedForeground` vs `launchAppTimedOutBeforeForeground` counters.

### CLI (Rust)

- **`SessionAppLifecycleRequest` gains `args`, `env`, `wait_for_foreground_ms`** (`#[serde(default)]`; pre-v1.0.11 callers see zero behaviour change). Non-`#[non_exhaustive]` on the request side (consumers construct) but IS on the response (consumers read).
- **`SessionAppLifecycleResponse` gains `waited_ms`, `terminal_state`, `terminated_cooperatively`** (additive).
- **`DiagnosticDumpResponse` gains `alive_cache: AliveCacheCounters`** (always emitted, `wired: bool` sentinel) **and `session_counters: SessionLifecycleCounters`** (cumulative — survive close). Client-side `smix diagnostic dump` (non-JSON) renders both under new sections.
- **`App::clear_app_data_with_launch(args, env)` SDK method** — `clear_app_data()` becomes a thin wrapper. yaml `clearAppData: { launchArgs, launchEnv }` (with `args` / `env` short aliases) parses to `Step::ClearAppData { launch_args, launch_env }` and threads through.

### Runner-side (Swift)

- `SessionRoute.AliveCacheCounters.wired: Bool` sentinel; `SessionRoute.DiagnosticSnapshot.aliveCache` is non-Optional and always emitted; `SessionLifecycleCounters` embedded alongside.
- `SessionRoute.AppLifecycleRequest` decoder accepts `args`, `env`, `waitForForegroundMs`; falls back to pre-v1.0.11 shape (bare `sessionId`) so older clients still work.
- `launchApp` handler applies `entry.app.launchArguments = req.args` + `.launchEnvironment = req.env` before `.launch()`, then polls `.state` for `.runningForeground` up to `req.waitForForegroundMs` (250 ms cadence). Reports `waitedMs`, `terminalState`, `terminatedCooperatively` (always false on launch) in outcome.
- `terminateApp` handler observes `app.state == .notRunning` after `.terminate()` returns; sets `terminatedCooperatively` accordingly. `terminateAppViaXCUIApplication` counter advances when cooperative; `terminateAppViaFallback` advances when XCUIApplication timed out and fell back. `> 0 fallback` is the smoking-gun for the `.ips` diagnosis.
- Cumulative `LifecycleCounters` local (class + NSLock, no actor overhead for the sync mutations) advanced on every `open`, `close`, `relaunchApp`, `terminateApp`, `launchApp`; snapshotted into every diagnostic response.

### Wire compatibility

- All new fields carry `#[serde(default)]`. Pre-v1.0.11 clients see zero change.
- New request fields default to empty — a pre-v1.0.11 SDK still sends bare `{sessionId}` and gets pre-v1.0.11 launch semantics.
- New response fields default to zero — a pre-v1.0.11 SDK ignoring them keeps working.

### Documentation

- A standing note explaining what `AppAliveCache` protects, what `unknown` descendants mean, and how to distinguish "app dead + retry-spam broken by cache" from "app alive but a11y sparse" (the case observed on Expo SDK 57 dev-launcher).

### Ship gate

Real-sim observations (iOS 26.5) at v1.0.11:

```
POST /session/launch-app  {sessionId, args: ["-AppleLanguages","(en)"], env: {SMIX_TEST_ENV:"hello"}, waitForForegroundMs: 15000}
→ HTTP 200 {"ok":true, "wallMs":2786, "waitedMs":0, "terminalState":4, "terminatedCooperatively":false}

POST /session/terminate-app  {sessionId}
→ HTTP 200 {"ok":true, "wallMs":1050, "waitedMs":0, "terminalState":1, "terminatedCooperatively":true}

POST /diagnostic/dump
→ aliveCache: {wired: true, markAliveTotal: 1, ...}
→ sessionCounters: {openedTotal: 1, terminateAppTotal: 1, terminateAppViaXCUIApplication: 1, terminateAppViaFallback: 0, launchAppTotal: 1, launchAppReachedForeground: 1, launchAppTimedOutBeforeForeground: 0, ...}
```

`terminatedCooperatively: true` + `terminateAppViaFallback: 0` — the cooperative pathway went through cleanly on Preferences. Consumer real-app validation (Expo 57 dev-launcher bypass) happens downstream after upgrading the CLI + regenerating runner sources via the v1.0.10 auto-sync path.

667 workspace cargo tests + 6 Swift SmixRunnerCore tests + 3 new clearAppData parser tests green. Corpus gate infrastructure landed in v1.0.10.


## [1.0.10] — 2026-07-11

**Systemic fix for the CLI-vs-runner distribution drift that made v1.0.4–v1.0.9 patches silently no-op on stale on-disk runner sources.**

### Root cause (confirmed with hard evidence)

`cargo install smix` used to ship only the Rust binary; the Swift `SmixRunner.xcodeproj` + `Sources/SmixRunnerCore/` + `SmixRunnerUITests/` sources were obtained separately at consumer install time, never version-synced afterward. A consumer's on-disk `~/.local/share/smix/runner/SmixRunnerUITests/SmixRunnerUITests.swift` was 2212 lines with zero references to `sessionHandlers` / `/session/open` / `SessionHandlers` while the current repo file was 2669 lines (v1.0.9) with them present. That's why 6 consecutive CLI patches (v1.0.4–v1.0.9) shipped session lifecycle + observability + crash-dialog fixes but that consumer's runner stayed frozen at a pre-v1.0.3 revision — `/session/open` 404 100% of the time, `clearAppData` unusable, a11y-cache re-probe log line never emitted.

Secondary root cause: `GET /health` route always called `HealthRoute.response()` (legacy `{"ok":true}` since v0.x). The `runnerVersion` field CHANGELOG v1.0.2 claimed was never emitted, so version drift has been invisible client-side across every prior release.

### New crate — `smix-runner-sources`

- Ships the Swift runner project as a checked-in gzipped tarball baked into the `smix-cli` binary via `include_bytes!`.
- Regenerated by `scripts/release/build-runner-tarball.sh` (`gzip -n` reproducible).
- Excludes the 13 MB `SmixCoreFFI.xcframework` binary — that continues to be fetched separately.
- `SOURCES_VERSION = env!("CARGO_PKG_VERSION")` — matches the workspace and every ecosystem publish.

### CLI (Rust)

- **Runner project auto-sync.** `resolve_runner_project` (called by every `smix runner up`) now reads `~/.local/share/smix/runner/.smix-runner-version` before dispatching xcodebuild. On drift OR missing, the embedded tarball extracts in place, backing up any prior tree to `~/.local/share/smix/runner.bak-<ts>/`. Zero user migration on upgrade. First-run consumers get sources populated transparently.
- **`smix runner install [--force] [--path <dir>]` verb.** Explicit sync for troubleshooting, first-time-setup, or `--force` re-extract when the tree has been hand-edited. Idempotent when already current.
- **CLI forwards `TEST_RUNNER_SMIX_RUNNER_VERSION=<CARGO_PKG_VERSION>` env.** Xcode strips the `TEST_RUNNER_` prefix; runner reads `SMIX_RUNNER_VERSION` via `ProcessInfo`.
- **Client-side version-mismatch gate at `runner up`.** After `/health` returns 200, parses `runnerVersion` field; refuses boot with actionable message ("run `smix runner install --force`") on mismatch. Legacy-body runners (pre-v1.0.10) get a warning but no refusal so existing consumers aren't broken by the upgrade.
- **Subprocess-ring persistence.** `smix-simctl::set_subprocess_ring_persist_path` (called at CLI startup with `~/.local/share/smix/subprocess-ring.json`) writes-through every simctl invocation record atomically. The v1.0.7 empty-`diagnostic dump`-payload-after-supervisor-cycles gap is closed — the file survives cycles; post-mortem tools read the file, not in-memory state.

### Runner-side (Swift)

- **`/health` route wires `HealthRoute.responseDetail`.** Returns `{ok, runnerVersion, uptimeMs, lastRequestAtMs, sessionsOpen, activationsTotal}`. `runnerVersion` sourced from `SMIX_RUNNER_VERSION` env (fallback `"unknown"`).
- **`AppAliveCache` observability counters.** `markDeadTotal`, `markAliveTotal`, `suppressHitTotal`, `suppressMissTotal`, `reprobeAttemptedTotal`, `reprobeSucceededTotal`, `reprobeInvalidatedEarly`, `reprobeExhaustedWindow`. Every mutation on the actor advances the paired counter.
- **Re-probe path wired to counters.** The v1.0.9 background Task now calls `noteReprobeAttempted` at spawn, `noteReprobeSucceeded` on invalidate-alive, `noteReprobeInvalidatedEarly` when external `markAlive` beat the probe, `noteReprobeExhaustedWindow` on the 6-iteration exhaustion path. The grep-for-log-line problem is now a numeric check on `/diagnostic/dump` counter deltas.
- **`/diagnostic/dump` extended.** `DiagnosticSnapshot.aliveCache: AliveCacheCounters?` — `nil` when the runner opted out; JSON body omits the field to preserve wire compatibility.

### Wire

- `HealthResponse` fields were already declared in v1.0.2's wire crate but never populated — this release makes them non-zero.
- `DiagnosticSnapshot` gains optional `aliveCache` object; parsers ignoring unknown fields keep working.

### Infrastructure

- **`scripts/release/corpus-gate.sh`.** Runs every yaml under `SMIX_CORPUS_DIR` (defaults to a bootstrap-corpus fixture directory under `crates/smix-cli/tests/fixtures/`). Fails the release on any yaml failure. Dumps `smix diagnostic dump --json` on teardown into `.tmp/release-gate/<ts>/`.

### Tests

- `smix-runner-sources`: 7 tests (extract round-trip, version file write, xcframework-excluded regression guard, backup-on-force, refuse-on-non-empty, version-file read).
- `smix-cli::runner`: 3 auto-sync tests (extract on missing, re-extract on stale, no-op when current) + 1 env test (`TEST_RUNNER_SMIX_RUNNER_VERSION` set correctly).
- `smix-simctl::subprocess_ring`: 1 persist round-trip test simulating supervisor cycle.
- Swift `AppAliveCacheCountersTests`: 6 tests covering mutation counters + diagnostic JSON serialisation + null-cache omission.

### Ship-gate observations (real-sim, iOS 26.5)

Observations satisfying the RFC's real-sim gate:

1. `smix runner install` — extracted 303 files at v1.0.10, previous 2212-line SmixRunnerUITests.swift (pre-v1.0.3) → 2706-line v1.0.10; xcframework preserved from backup tree via the carry-over patch.
2. `GET /health` — `{"ok":true,"runnerVersion":"1.0.10","uptimeMs":16105,"lastRequestAtMs":0,"sessionsOpen":0,"activationsTotal":0}` — the field CHANGELOG v1.0.2 claimed but never emitted is now real.
3. `POST /session/open` (bundleId `com.apple.Preferences`, activate=false) — HTTP 200 + `{"sessionId":"6F7C4A73-…","activatedOnce":false,"serverTimeMs":1783746973931}`. **The chronic 404 that spanned v1.0.4-v1.0.9 is permanently closed.**
4. `POST /diagnostic/dump` — `aliveCache:{"markDeadTotal":0,"markAliveTotal":1,…}` — counters wire end-to-end (markAliveTotal:1 came from the /session/open handler's `cache.markAlive` per D2 §"successful open re-establishes the target").

The consumer app was not installed on the validation sim (unrelated to smix), so the corpus gate remains for a follow-up validation with a real consumer app installed. The systemic fix itself — the CLI-vs-runner drift closure — was observed working on real sim before publish.


## [1.0.9] — 2026-07-11

App-alive cache adaptive re-probe + supervisor RunnerCycled log context. Closes the two named v1.0.8 deferrals.

### Runner-side (Swift)

- **App-alive cache adaptive re-probe.** When an XCTIssue "Application X is not running" is observed, the cache still marks the bundle dead for 20 s. Now the runner spawns a background `Task` that polls `XCUIApplication.state` every 3 s during the window; on the first observation of a non-`.notRunning` state, calls `markAlive` immediately + emits `smix-runner: app-alive cache re-probe hit <bundle> state=<n>; early invalidate` on stderr. Fixes a reported failure mode where slow-bootstrap apps sat blocked for the full 20 s while they were actually alive again.
- Bounded to 6 iterations (18 s) — matches the cache window minus one probe interval for slack. If the app is still `.notRunning` after 6 probes the cache expires naturally.

### CLI (Rust)

- **Supervisor `RunnerCycled` event with log context.** The JSON emitted on every cycle now carries a `context` field with ±5 lines around the matched trigger:
  ```json
  {"event":"RunnerCycled","reasonMatched":"** TEST INTERRUPTED **","context":["2026-07-11 …", "…"],"atMs":1720689124321}
  ```
  Consumers get cycle-cascade classification data without needing a separate `grep` pass on the runner log. Best-effort — if the log rotated between the match and the read the `context` array comes back empty.

### Wire + ABI compatibility

- No wire changes.
- No SDK ABI changes.
- Runner behaviour change is invisible to consumers not observing stderr.
- Supervisor JSON gains a new optional `context` field; parsers ignoring unknown fields keep working.

### Deferred (still)

- **`launchApp: clearState: true` deprecation + auto-expand** — waiting on downstream corpora to migrate to `clearAppData` first. Once migration is confirmed, v1.0.10 will emit the WARN + auto-expand.



Eliminate the "app quit unexpectedly" ReportCrash system dialog that fired during in-place data clears.

### Root cause revisited

v1.0.4 replaced `simctl uninstall + install` with an in-place clear (`Terminate + PrivacyResetAll + SandboxClearInPlace + Launch`). Dogfooding reported the dialog STILL fired. Diagnosis: even without the uninstall, `simctl terminate` sends SIGKILL to the target, which `com.apple.ReportCrash` on iOS 26.5 sim treats as a crash. The whole `simctl` termination pathway is what triggers the dialog — not just the uninstall.

The systemic answer: move termination + launch INSIDE the XCUITest runner process via `XCUIApplication.terminate()` / `.launch()` (cooperative via `testmanagerd`; does NOT signal ReportCrash). The sandbox wipe stays on the host via `SimctlClient::clear_app_sandbox` but ONLY after the cooperative terminate, so ReportCrash was never signalled.

### Runner-side (Swift)

- **`POST /session/terminate-app { sessionId }`** → cooperative `XCUIApplication.terminate()` on the session's cached binding. testmanagerd stop; no SIGKILL; no ReportCrash signal.
- **`POST /session/launch-app { sessionId }`** → cooperative `XCUIApplication.launch()`. Fresh instance sees whatever sandbox state the SDK left for it.
- Both are additive routes; v1.0.7 runners return 404 and consumers should either upgrade the runner or route through the legacy `Session::relaunch_app`.

### CLI + adapter (Rust)

- **New yaml verb `clearAppData`** — session-scoped in-place data clear. Bare verb, no args. Maps to `App::clear_app_data` which orchestrates the 3 steps host-side. Requires an open session (auto-populated by `smix run`).
- **`App::clear_app_data() → Result<wall_ms>`** on the Rust SDK. Grabs `session_id` + `bundle_id` from the driver + `udid` from `App::require_udid`; calls `runner.terminate_session_app` → `simctl.clear_app_sandbox` → `runner.launch_session_app`.
- **`Session::reset_app_data()`** — thin ergonomic wrapper on `App::clear_app_data`, for consumers who hold a `Session` handle directly.
- **`launchApp: clearState: true` NOT yet deprecated** in this cycle — legacy shape still runs the pre-v1.0.8 `LaunchFreshOp` sequence. Consumers migrating to `clearAppData` get the crash-dialog fix; consumers who keep the legacy shape stay unaffected until v1.0.9 flips the default.

### Wire additions

- `SessionAppLifecycleRequest` / `SessionAppLifecycleResponse` in `smix-runner-wire`.
- `HttpRunnerClient::terminate_session_app(req)` / `launch_session_app(req)` on the Rust client.

### Deferred to v1.0.9

- **Adaptive app-alive cache re-probe** (parked because the crash-dialog fix is enough to unblock downstream gates and the a11y-cache work has its own testing surface).
- **Supervisor `RunnerCycled` reason with log context.**
- **Deprecation of `launchApp: clearState: true`** — emit WARN + auto-expand to `clearAppData + launchApp: {}`. Deferred because the deprecation needs a full-corpus consumer migration, and consumers should migrate their subflows first on their own timeline.

### Wire + ABI compatibility

- Additive routes; v1.0.7 runners return 404 on the new endpoints.
- Additive `Step::ClearAppData` variant on the yaml Step enum; `#[non_exhaustive]` was already in play (via yaml deserialization), so consumers using pattern matching are unaffected.



Systemic observability + subprocess integrity. Three reported symptoms shared one root cause: smix was opaque about its own runtime.

### Subprocess integrity

- **`SimctlClient::clear_app_sandbox` uses `/bin/rm`** (not `"rm"`). `xcrun simctl spawn <UDID> <cmd>` uses `posix_spawn` inside the sim; PATH resolution is NOT run, so a bare command name fails `NSPOSIXErrorDomain code 2: No such file or directory` on iOS 17+ sims. This was the direct root cause of a reported ENOENT failure on `launchApp: clearState: true` mid-flow. `current_locale` + `set_locale` similarly use `/usr/bin/defaults`.
- **`SimctlError::NonZeroExit` extended with `argv: Vec<String>` + `wall_ms: u64`**. Display impl now surfaces every arg simctl was asked to run — `xcrun simctl spawn <UDID> /bin/rm -rf /Users/.../Documents ... exited 2 (312ms): ...` — instead of just the subcommand name. Consumers reading the error know exactly what smix asked simctl to do.
- `SimctlError` marked `#[non_exhaustive]`; `SimctlError::non_zero_exit(sub, code, stderr)` helper for callers translating foreign errors.

### Observability surface

- **Ring buffer of recent `simctl` invocations** (capped 128; oldest evicted). Public accessor `smix_simctl::recent_subprocesses() -> Vec<SubprocessRecord>` — `argv`, `exit_code`, `wall_ms`, `stderr_head` (first 256 bytes), `timestamp`.
- **`POST /diagnostic/dump`** runner-side route — snapshot of `{ sessions, simHealth, supervisorPid, uptimeMs, recentSubprocesses }`.
- **`smix diagnostic dump [--json]`** CLI verb — calls `/diagnostic/dump` on the runner, merges with the client-side ring, pretty-prints a runtime post-mortem view. `--json` for CI consumption. Legacy runners (v1.0.6-) return 404; CLI degrades gracefully to client-side ring only.
- `HttpRunnerClient::diagnostic_dump()` Rust client method.

### Streaming discipline

- **`smix runner supervise` flushes stdout after every `RunnerCycled` JSON event**. Supervisor events now reach the consumer's parser even when the outer flow crashes fast right after a cycle.

### Cold-rebuild progress banner

- **`smix runner up` prints an explicit cold vs warm banner**. Detects warm by checking `.smix/runner/derived-data-<UDID>/` presence + populated. Cold path prints `COLD REBUILD expected up to 10 minutes` and emits a `xcodebuild still working (Ns elapsed)` heartbeat every 30 s. Warm path prints `warm rebuild ~3 s expected`. Fixes the reported case where a consumer harness's `spawnSync` timeout (300 s) tripped during cold recompile after a version bump with no visible progress signal.

### Related regression fix

- `smix-sdk/tests/launch_fresh_plan.rs` was pre-v1.0.4; asserted `Uninstall+Install` on the default clear_state path. v1.0.4 flipped the default to in-place (`Terminate + PrivacyResetAll + SandboxClearInPlace + Launch`); tests updated to match shipping behaviour. Force-reinstall path exercised via `plan_launch_fresh_calls_v2(true)`.

### Wire + ABI compatibility

- All wire additions additive. `POST /diagnostic/dump` on runners < v1.0.7 returns 404; CLI degrades gracefully.
- `SimctlError` is `#[non_exhaustive]`; construction sites updated to fill new fields via `non_zero_exit` helper.



Sidecar supervise + symmetric down-cascade + rust 1.97 baseline. Follow-up to v1.0.5 folding the supervisor's spawn-and-teardown into the runner lifecycle so consumers who want automatic `TEST INTERRUPTED` recovery just add `--supervise` to their existing `smix runner up`.

### CLI (Rust)

- **`smix runner up --supervise`** — after `/health` returns 200, spawn a detached `smix runner supervise` process, redirect stdout/stderr to `.smix/runner/supervise-<UDID>.log`, and record its pid in `state.json` under a new `supervisorPid` field. Sidecar runs in its own process group so a ctrl-C on the CLI doesn't tear it down.
- **`smix runner down` cascades supervisor teardown.** Before the xcodebuild SIGINT, `down` reads `state.json` and if a `supervisorPid` is present + still matches a `smix runner supervise` process, sends SIGTERM (5 s), escalates to SIGKILL if needed. `down` invoked from inside the supervisor itself (re-entrant case, during auto-cycle) skips the self-kill.
- **`smix runner cycle` preserves the sidecar flag.** If the pre-cycle `state.json` records a supervisor, the post-cycle `up` re-attaches one. Consumers who ran `up --supervise` get supervision back automatically after a cycle.

### Runner state schema (backward-compatible)

- `state.json` gains optional `supervisorPid: u32` field via `#[serde(default)]`. State files written by v1.0.5 or earlier deserialize without change.

### Workspace hygiene

- `rust-version = "1.97"` in the workspace `Cargo.toml`. Baseline bump for the `if let` chain stabilizations + std ergonomics. Consumers on `cargo install` see no change (prebuilt binary); consumers building from source now need rustc 1.97+.

### Documentation

- CHANGELOG format going forward groups entries under `### CLI (Rust)`, `### Runner-side (Swift)`, `### SDK — all four`, `### Documentation`, `### Deferred`. First entry using the new pattern; retroactive edit of v1.0.4/v1.0.5 not required.

### Deferred (v1.0.7+)

- **Opportunistic 1.97 idiom cleanups.** A handful of nested `if let` sites collapse under 1.97's chain stabilizations. Not a functional change; queued as a hygiene sweep for a slow release cycle.

### Wire + ABI compatibility

- No wire additions.
- No SDK ABI additions.
- CLI additions are opt-in via `--supervise`; the classic path is unchanged.



Session persistence across XCTest lifecycle, host-side XCTest supervisor daemon, runner idle-close sweep, and the release smoke gate script. Closes the three v1.0.4 deferrals + the "shipped on build-green only" gap.

### Added — session persistence

- **`POST /session/list`** → `{sessions: [{sessionId, bundleId, openedAtMs, lastActivatedAtMs}]}`. Rust: `HttpRunnerClient::list_sessions()`. CLI: `smix runner list-sessions` (pretty-printed table).
- **`Session::still_valid()` on all 4 SDKs** — probes `/session/list` and returns `true` iff the runner still knows this session id. Consumers wire it after a `Session::state` transition to `Cycling` or `Dead` to decide whether to keep using the session (§D1 preserves them across cycles) or reopen.
- **Runner-side persistence** — session table serializes to `~/Documents/smix-sessions.json` inside the sim on every mutation via `Data.write(.atomic)` (atomic-rename write). Boot rehydrates whatever's there, rebuilding each `XCUIApplication(bundleIdentifier:)` fresh (no `.activate()` call — the client's next request drives that). `smix runner cycle` preserves the file, so consumer `Session-Id` survives the cycle transparently.

### Added — supervisor daemon

- **`smix runner supervise [--runner-project <path>]`** — foreground process that tails `.smix/runner/runner-<UDID>.log`, matches interrupt patterns (`** TEST INTERRUPTED **`, `SchemeActionResultOperation started unexpectedly`), and auto-invokes `runner::cycle()` on hit. Backoff: 60 s per-cycle cooldown. Circuit breaker: 5 cycles in 10 minutes → exit non-zero so a monitoring layer can escalate. Emits `{"event":"RunnerCycled","reasonMatched":"...","atMs":N}` JSON on stdout per cycle.

### Added — idle-close sweep

- **Runner-side session idle-close** — `SessionEntry` gains `lastAccessedAt`; `resolveApp()` refreshes it on every `Session-Id` hit. Detached `Task.detached` in `test_runForever` reaps sessions whose `lastAccessedAt` is older than 60 s every 15 s. Half-orphaned client sessions (SIGKILL wipes client without close) vanish within 60-75 s instead of accumulating until runner restart. Emits a stderr line on non-zero reap for operator visibility.

### Added — release smoke gate + ship script

- **`scripts/release/smoke-v1.smoke.sh` + `.smoke.yaml`** — real-sim gate exercising every net-new v1.0.4/v1.0.5 code path: pacer floor (`takeScreenshot × 10`), `--debug-output` `fail.tree.json` emit on a deliberate `assertVisible` fail, `runner cycle` + `/session/list` persistence, supervisor 5 s alive check. Requires jq + a booted sim.
- **`scripts/release/ship.sh <version> [--i-know-what-im-doing]`** — DAG-ordered 4-ecosystem publisher, refuses to run unless the smoke gate has passed in the last hour. Bypass flag is an audit-visible knob, not a silent default.

### Wire + ABI compatibility

- All additions are additive (routes, response fields, CLI verbs).
- v1.0.5 clients work against v1.0.4 runners (missing `/session/list` → 404; SDK `Session::still_valid()` propagates the error and consumers treat as invalid).
- v1.0.4 clients keep working against v1.0.5 runners.



Studio protection + gate-hardening. Motivation: a downstream gate loop running against a v1.0.3 runner triggered a `SimRenderServer` `brk 1` assertion inside the `com.apple.display.captureservice` dispatch queue, cascading into shutdown_stall and forced macOS restarts. This release closes the full gate-hardening feedback plus the SimRenderServer stress fix, plus lifecycle-safe-exit primitives.

### Added — sense layer

- **`smix-sim-health` — new stone crate.** Watches SimRenderServer + xcodebuild pids + `/health` age + rolling screenshot wall times. State machine `Healthy | Degraded | Dead`; transitions broadcast on a `tokio::sync::broadcast` channel. Business-unaware; SDK-facing state is exposed via `Session::state` (below), driver-side auto-cycle policies live per driver.
- **`HttpRunnerClient::with_sim_health(monitor)`** — `/health` outcomes feed `SimHealthMonitor::record_health_ok`/`record_health_fail`. `HttpRunnerClient::sim_health()` accessor.

### Added — act layer

- **`smix-simctl` screenshot pacer.** Adaptive interval floor: 100 ms in the fast path (recent wall < 800 ms), 1500 ms in the slow path (recent wall ≥ 800 ms). Circuit breaker: any recent wall ≥ 1500 ms or any failure trips a 3 s hold that surfaces the new typed error `SimctlError::CaptureBackpressure { retry_after }`. Consumers whose gates already screenshot at ≥ 200 ms cadence are unaffected; tight loops slow to the pacer floor. This is the direct fix for the `SimRenderServer` `brk 1` triggering pattern on iOS 26.5.2 (25F84).
- **`SimctlClient::with_screenshot_pacer(cfg)`** builder + **`SimctlClient::with_sim_health(monitor)`** builder — wire the pacer's observations back to the sim-health monitor for global state classification.

### Added — CLI

- **`smix runner cycle`** — new verb. Reads the current runner state, tears down (SIGINT + wait, preserves per-udid `derived-data-<udid>/`), brings up on the same device + port + bundle. Warm re-up in ~3 s vs cold ~15 s. Errors if no `state.json` exists (`runner up` for a cold start).
- **`smix runner up` bundle validation** — refuses to boot without `--bundle`, prints a clear error + example. `SMIX_RUNNER_UP_ALLOW_DEFAULT_BUNDLE=1` bypasses the guard (opts back into the legacy Preferences default with an explicit warning). With `--bundle` set, logs `[runner] target bundle-id: <id>` at boot.
- **`smix run --gate-signal <regex>` + `--gate-signal-timeout <ms>`** — prepends an implicit `expect.signal { regex, timeoutMs }` step at the START of the flow (index 0), blocking until the regex is observed in the metro log tail. Requires `--metro-log-url` also set. Symmetric to the existing `--await-signal` end-of-flow gate. Default timeout 60 s; zero disables. Replaces the node-side wait-for-metro-signal helper consumers had to write.

### Added — debug output

- **`--debug-output <dir>/step-<N>-<verb>.tree.json`** — on step failure, alongside the fail PNG the adapter now writes a full a11y-tree snapshot captured at the moment the step's expectation was evaluated. Turns "screenshot shows the text but assertVisible failed" mysteries into "here's exactly what the runner saw."
- **`run-summary.json` per-step trace** — the summary now carries `steps: [{n, verb, verdict, wallMs, jsonPath, pngPath?, treePath?, failureKind?, failureMessage?}]`. Populated for both success and failure runs (partial trace on failure preserved via a snapshot taken before the `?`-return early-exit).

### Added — session lifecycle

- **`POST /session/close-all`** — closes every open session on the runner. Idempotent (`{ok, closed:N}`). Rust: `HttpRunnerClient::close_all_sessions()`.
- **`POST /session/relaunch-app {sessionId}`** — runner does `terminate() + launch()` on the session's cached `XCUIApplication` binding IN PLACE, preserving the session id and XCUITest binding. Returns `{ok, wallMs}`. Recovers from a downstream app crash without cycling the runner. Rust: `HttpRunnerClient::relaunch_session_app(&req)`; SDK: `Session::relaunch_app()` (Rust), `session.relaunchApp()` (TS / Swift / Kotlin).
- **`Session::state` + state stream/flow/event across all 4 SDKs.** The runner emits `X-Sim-Health: healthy|degraded|cycling|dead` on every response; SDKs parse it and surface transitions to consumers:
  - Rust — `Session::state() -> SessionState`.
  - TypeScript — `session.state` + `session.on('state', listener)`.
  - Swift — `session.state` + `session.stateStream: AsyncStream<SessionState>`.
  - Kotlin — `session.state` + `session.stateFlow: StateFlow<SessionState>`.

### Added — extended health

- **Extended `GET /health` body** now includes `simRenderServer: {alive, pid}` and `xcodebuildTestHost: {alive, pid, restartCount}`. Legacy clients that only read `{ok:true}` continue to work.

### Added — safe-exit cascade

- **`smix run` SIGINT / SIGTERM handling.** `tokio::signal::ctrl_c()` and SIGTERM race against the flow execution; on signal the CLI aborts the in-flight flow, runs a best-effort `/session/close` under a 2 s timeout, prints `interrupted (SIGINT|SIGTERM) — running session-close cascade` on stderr, and exits with POSIX-conventional 130 (SIGINT) / 143 (SIGTERM). The Rust adapter's `--debug-output` partial-trace file still fires on interrupt so the last-attempted step is captured. Solves the "ctrl-C leaves a session hanging until runner idle-close fires" complaint.

### Fixed — `openLink` URL preservation

- **`SimctlClient::open_url` argv preservation** — verified byte-identical URL passthrough (`openurl_argv` test helper + 3 unit tests covering percent-encoded schemes, query params with `&`/`#`, unicode). The dev-launcher picker behavior reported on `expo-dev-client 57.0.5` is upstream (not smix); the finding lives on expo-dev-client's side and is documented for the record.

### Documented — `--activate` per-request cost auto-resolution

- **`--activate` per-request cost** is auto-resolved for consumers who upgrade to v1.0.3 sessions (via `smix run` auto-session or explicit `Session.open`). The runner short-circuits `App-Activate: true` when a `Session-Id` header is present, so the 50-100 ms per-request main-actor hop described in earlier feedback no longer applies for session-mode flows. No code change needed; documented here so consumers know to prefer `--activate` inside a session rather than passing it per-request.

### Wire + ABI compatibility

- All additions are additive (routes, response fields, enum variants, SDK types).
- v1.0.4 clients work against v1.0.3 runners (missing routes → 404 → fall through; missing headers → `Session::state` stays `Healthy`).
- v1.0.3 clients work against v1.0.4 runners (extra fields / headers ignored).

### Verified builds

- Rust workspace (26 crates): fresh `cargo check --workspace --jobs 1` clean 3m06s.
- Swift Package: `swift build` clean; `xcodebuild build-for-testing -project SmixRunner.xcodeproj -scheme SmixRunner -destination 'generic/platform=iOS Simulator'` — `** TEST BUILD SUCCEEDED **`.
- Kotlin: `./gradlew :sdk:build` — BUILD SUCCESSFUL in 28s.
- TypeScript: `tsc --noEmit` clean.

### Deferred to v1.0.5 (independent charters)

- **Session-persistence across XCTest lifecycle.** Needs a separate design for state serialization.
- **Host-side XCTest supervisor** — auto-cycle-on-`TEST INTERRUPTED`. v1.0.4 provides the manual escape hatch (`smix runner cycle` verb) plus the programmatic detection surface (`Session::state` transitions via `X-Sim-Health` + `AppAliveCache` markDead from parsed XCTIssues); a fully-automatic supervisor daemon is v1.0.5 material.
- **Runner-side idle-close 120 s → 60 s tightening** — deferred; the client-side `smix run` SIGINT / SIGTERM cascade already covers the primary orphaned-session case.



Session lifecycle at the runner boundary. Building on v1.0.2's rate-limited activation, v1.0.3 lets consumers open a session at the start of a flow, run the entire flow against a cached `XCUIApplication` binding, and close on exit — no per-request activation. This is the systemic fix that supersedes the interim rate-limit; the legacy per-request path stays as a fallback.

### Added

- **Session routes on the iOS runner** — `POST /session/open {bundleId, activate}` returns `{sessionId, activatedOnce, serverTimeMs}`; `POST /session/close {sessionId}` (idempotent) returns `{ok}`; `POST /session/renew-activation {sessionId}` returns `{ok, activated}` subject to a 2 s per-session rate limit. Wire types available on `smix-runner-wire` since v1.0.2; runner-side handlers land in v1.0.3.
- **`Session-Id` header** on every runner request. When present, `resolveApp()` short-circuits to the session's cached binding — no per-request activation regardless of `App-Activate`.
- **Rust SDK `Session`** — `App::open_session(bundle_id, activate) -> Session`. Consumer flow: `let session = app.open_session("com.example.app", true).await?; session.app().tap(...).await?; session.close().await?;`. `Session::renew_activation()` for consumer-driven drift recovery.
- **TypeScript SDK `Session`** — `Session.open(runner, "com.example.app", { activate: true })` on any `HttpRunnerClient`-shaped runtime. Consumers pair with `try / finally { await session.close() }`.
- **Swift SDK `HttpSmixSimRuntime` + `Session`** — URLSession-backed `SmixSimRuntime` implementation speaking the SmixRunnerCore wire directly, with session-aware header attachment. `Session.open(runtime, activate: true)` acquires a session; `session.close()` releases. Every request from the runtime while the session is open carries `Session-Id`.
- **Kotlin SDK `HttpSmixSimRuntime` + `Session`** — java.net.HttpURLConnection-backed runtime (no additional dependencies beyond the existing kotlinx-serialization-json), same wire contract. `Session.open(runtime, activate = true)` / `session.close()`. Thread-safe on the session-id field via `AtomicReference`.
- **`smix run` opens a session automatically** — every CLI invocation opens a session at start, closes on exit. Runners that don't implement `/session/open` (v1.0.x pre-1.0.3) return non-2xx; the CLI emits a WARN and falls through to the legacy per-request path (rate-limited since v1.0.2, so still safe).

### Wire + ABI compatibility

- All new routes are additive
- All new SDK types are additive (`Session`, `SessionOpenRequest`, etc.)
- v1.0.x clients keep working against v1.0.3 runners (Session-Id header optional)
- v1.0.3 clients work against v1.0.2 runners with a WARN + legacy fallback

## [1.0.2] — 2026-07-09

### Fixed

- **Runner activation storm** — the XCUITest-side `resolveApp()` no longer calls `.activate()` on every request when `App-Activate: true` is set. Instead, `.activate()` runs at most once per bundle-id per 5 s. Long-running gates (visual / perf regression, ~340 s of continuous requests against the runner) previously accumulated ~1000+ activate calls, exhausting XCTest process arbitration on iOS 26.5+ and crashing `test_runForever()` mid-run. Recovery semantics preserved: after 5 s of silence a subsequent activate hint is honored, so a foreground steal by SpringBoard is auto-recovered within the same window.
- **Simulator screenshot PNG colorspace metadata** — `xcrun simctl io <udid> screenshot` on iOS 26.5 sub-builds started omitting the `sRGB` ancillary chunk from its PNG output. macOS Preview.app and other viewers fall back to Display P3 in the absence of an embedded ICC profile, over-saturating red and adding yellow anti-alias fringing on text. `SimctlClient::screenshot` now byte-splices a synthesized `sRGB` chunk (rendering intent = 0, perceptual) into the PNG stream immediately before the first IDAT when none is present. IDAT bytes are never decoded or modified — pixel-comparison consumers (dhash, hamming) see byte-identical decoded pixel arrays.

### Added

- **Runner liveness observability** (Rust client) — `HttpRunnerClient::with_liveness_window(N)` opts in to rolling-window request outcome tracking. If a majority of the last N requests failed, subsequent calls surface `RunnerTransportError::RunnerDegraded { window, non_success_recent, last_endpoint, last_error }` instead of returning silent stale bodies. Any transport-level `is_connect()` error additionally probes `/health` with a 1 s timeout; if the runner is unreachable, subsequent calls surface `RunnerTransportError::RunnerDied { last_seen_ms, last_error }`.
- **Extended `GET /health` body** — the runner-side JSON response now includes `runnerVersion`, `uptimeMs`, `lastRequestAtMs`, `sessionsOpen`, and `activationsTotal`. Legacy clients that jq-parse `{"ok":true}` continue to work — the extended body is a superset. The Rust client's `HttpRunnerClient::health_detail()` parses the new fields.
- **Wire types for session lifecycle** — `smix-runner-wire` exports `SessionOpenRequest / SessionOpenResponse / SessionCloseRequest / SessionCloseResponse / SessionRenewActivationRequest / SessionRenewActivationResponse`. The Rust client (`HttpRunnerClient::open_session`, `close_session`, `renew_session_activation`) can drive these when a runner implements the endpoints; the corresponding runner-side routes are queued for v1.0.3.

## [1.0.1] — 2026-07-09

### Fixed

- **Parser** — `smix run` now accepts the `expect: { visible: <selector>, timeoutMs?: N }` and `expect: { notVisible: <selector>, timeoutMs?: N }` shapes emitted by `smix migrate` for `extendedWaitUntil`. The `expect: { visible: ... }` shorthand (no timeout, equivalent to `assertVisible`) is likewise accepted. Previously the parser only recognized the top-level `expect: { text | id: ... }` maestro-alias form, so codemodded corpora failed at run time with `expected 'text' or 'id' key`. Regression tests in `smix-adapter-maestro/tests/parser.rs` pin every accepted shape.
- **`smix migrate --help`** — help text corrected to state that comments, copyright headers, and blank lines survive the codemod byte-identical (matches 1.0.0's actual behavior).

### Added

- **`smix run --check`** — parse-only pre-flight. Reads every listed flow YAML and reports parse or include errors without connecting to a runner or booting a simulator. Exit 0 on clean parse across every flow; non-zero (2) on any error. Suitable for CI without simulator infrastructure.

## [1.0.0] — 2026-07-08

First public release.

### Added

- **CLI** — `smix` binary with subcommands `run`, `sim`, `runner`, `migrate`, `annotate`, `authoring`, `tree`, `find`, `tap`, `fill`, `clear`, `scroll`, `screenshot`, `describe`, `doctor`.
- **Rust SDK** — `smix-sdk` crate exposing the `App`, `Selector`, `KeyName`, and `Runtime` types plus a fluent builder for connection configuration.
- **TypeScript SDK** — `@goliapkg/smix` on npm; Playwright-shape API surface mirrored to the Rust SDK.
- **Swift SDK** — Swift Package published as a GitHub Release; provides a prebuilt `SmixCoreFFI.xcframework`.
- **Kotlin SDK** — `jp.golia.smix:smix-sdk` on Maven Central; UiAutomator-backed runner for the Android Emulator.
- **YAML runtime** — Maestro-compatible YAML syntax accepted directly (both maestro-canonical `tapOn` and smix-canonical `tap` forms).
- **Codemod** — `smix migrate` rewrites YAML from maestro-canonical to smix-canonical while preserving comments, copyright headers, and blank lines byte-identical.
- **Fixture registry** — `--fixture-registry <file.ts|file.json>` enables the `- fixture: <id>` YAML verb.
- **Metro log signals** — `expect.signal`, `expect.signals`, `expectLogClean`, and the `--metro-log-url ws:// | file:// | -` transport with configurable allowlists.
- **Annotation** — bundled Inter Regular and Noto Sans SC fonts; the `takeScreenshot` verb accepts `annotate:` clauses composing `circle`, `line`, `arrow`, `text`, and `box` primitives; `smix annotate` standalone CLI.
- **Auto-annotate on failure** — `--debug-output` fail-step PNGs receive an automatic red circle, step label, and summary; opt out with `--no-fail-annotate`.
- **JUnit output** — `smix run --format junit --output report.xml` writes a JUnit-XML testsuite consumable by common CI pipelines.
- **Authoring tier** — `smix authoring suggest`, `capture-tree`, `diff-tree`, and `record` for authoring flows against a live simulator or emulator.
- **Standard subflows** — bundled `std/wipe-app-state.yaml`, `std/wait-metro-bundle.yaml`, `std/quit-qa-mode.yaml`, `std/dismiss-open-in.yaml`, and `std/ensure-locale.yaml`.
- **MCP server** — `smix mcp` subcommand exposes the SDK surface to Claude Code and other MCP-aware clients.

### Stability commitments

- Wire format frozen — any breaking wire change is a v2.0 release.
- ABI frozen for the ten core "stone" crates (`smix-error`, `smix-selector`, `smix-screen`, `smix-runner-wire`, `smix-input`, `smix-verbs`, `smix-metro-log`, `smix-fixture`, `smix-annotate`, `smix-migrate`) — additive changes only within v1.x.
- All CLI flags shipped in v1.0 remain accepted for the v1.x lifetime.
- The YAML verb table (`smix-verbs`) is the single source of truth; removing a verb is a major-version change.

See [`docs/ai-guide/wire-format.md`](./docs/ai-guide/wire-format.md) and [`docs/ai-guide/abi-stability.md`](./docs/ai-guide/abi-stability.md) for the full contracts.
