# Migrating to smix 27

## The command line

27 spells the same thing the same way on every command. Scripts, CI jobs
and agent instructions written for 26 need their `smix` lines changed as
below, and those that branch on an exit code should read
[Exit codes](#exit-codes). Flow YAML keeps its shape; what `--json` prints
changed for the commands listed under [`--json` output](#--json-output).

A 26 spelling is not accepted quietly and not guessed at: the command
exits 2 and prints one sentence naming the replacement, for example

```text
error: the positional device of smix sim boot (smix sim boot <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device
```

### The device is always `--device`

No command takes the device as a bare argument any more. This covers every
`smix sim …` command that acts on one device, `runner up`, `runner down`,
`runner forward`, `lease status`, `lease reconcile`, `lease claim`,
`lease release`, `record start`, `record stop`, `record status`,
`capsule up` and `capsule down`.

| 26 | 27 |
|---|---|
| `smix sim boot dev` | `smix sim boot --device dev` |
| `smix runner up dev --bundle com.example.app` | `smix runner up --device dev --app com.example.app` |
| `smix lease status dev` | `smix lease status --device dev` |
| `smix sim exec dev listapps` | `smix sim exec --device dev listapps` |
| `smix sim register dev --udid <UDID>` | `smix sim register dev --device <UDID>` |
| `smix sim budget --for dev` | `smix sim budget --device dev` |
| `SMIX_UDID=<UDID> smix run flow.yaml` | `SMIX_DEVICE=<UDID> smix run flow.yaml` |

The alias of `sim register` and `sim unregister` is still a bare argument:
it is the name being given, not the device being addressed.

`smix sim create` is the one place `--device` meant something else, a
hardware profile. It is `--profile` now:
`smix sim create --ios --profile "iPhone 16" --name x`.

`SMIX_UDID` is still what `smix-mcp` reads, and what the SDK snippets use as
an example variable of their own; only the `smix` command line renamed it.

### The app under test is always `--app`

| 26 | 27 |
|---|---|
| `smix sim launch dev com.example.app` | `smix sim launch --device dev --app com.example.app` |
| `smix sim terminate dev com.example.app` | `smix sim terminate --device dev --app com.example.app` |
| `smix sim terminate dev com.example.app --signal KILL` | `smix sim terminate --device dev --app com.example.app --signal KILL` |
| `smix sim uninstall dev com.example.app` | `smix sim uninstall --device dev --app com.example.app` |
| `smix sim clear-data dev com.example.app` | `smix sim clear-data --device dev --app com.example.app` |
| `smix sim permission dev com.example.app camera grant` | `smix sim permission --device dev --app com.example.app camera grant` |
| `--bundle` on `runner up`, `capsule up`, `sim push`, `sim notification list`, `sim notification tap` | `--app` |
| `smix run --bundle-id com.example.app` | `smix run --app com.example.app` |
| `--app-id` on `authoring generate` and the two authoring recorders | `--app` |

`smix sim install` still takes the path of the app as a bare argument:
`smix sim install --device dev ./MyApp.app`.

`smix authoring propose --bundle <DIR>` named a directory, not an app. It
is `--bundle-dir <DIR>`.

### The runner's port is always `--runner-port`

`--port` on the commands that talk to a runner (`tap`, `fill`, `find`,
`tree`, `swipe`, `scroll`, `screenshot`, `wait-for` and the rest of the
acting and reading commands, the authoring commands, `sim notification tap`,
`sim orientation`) is `--runner-port`. `smix run` accepted both; it takes
only `--runner-port` now.

`smix runner forward --port` was a different port, the one on the device.
It is `--device-port`.

A runner port is a number from 1 to 65535 on every command, typed or read
from `SMIX_RUNNER_PORT`. 0 is refused when the command line is read; some
commands used to take it and fail later, at the connection.

### `runner up --team` is for a physical iPhone only

`smix runner up --device <DEVICE> --app <BUNDLE> --team <TEAM_ID>` on a
simulator, an emulator or an Android phone took the team and dropped it: nothing signs
those runners. In 27 it exits 2 before anything is built, started or
stopped, and the sentence names the flag, the team typed and the kind of
device:

```text
error: --team ABCDE12345 applies to a physical iPhone only: a simulator's runner is built unsigned, so its bundle ids stay dev.smix.SmixRunner and dev.smix.SmixRunnerUITests. dev is not registered as a physical iPhone: drop --team.
```

The fix: pass `--team` only for a physical device registered with `--kind
physical-ios`. A script that drives simulators and phones with one
`runner up` line needs the flag on the phone's line only.

### `sim boot --window` is for an Android emulator only

`smix sim boot --device <DEVICE> --window` on an iOS simulator took the
flag and did nothing with it: `simctl boot` opens no window, and the boot
went ahead and exited 0. In 27 it exits 2 before anything is booted, and
the sentence names the flag and the kind of device:

```text
error: dev is an iOS simulator, and --window shows an Android emulator's window: `simctl boot` opens none. Boot it without --window.
```

The fix: pass `--window` only for an Android emulator. A script that boots
simulators and emulators with one `sim boot` line needs the flag on the
emulator's line only. An emulator that is already running refuses the
flag with exit 1, and a phone is refused for `sim boot` itself, exit 1.

### `capsule down` does not act on a capsule file from before the store

A workspace that still has `.smix/capsule/<UDID>.state.json` was last
brought up by an smix from before the workspace's store. 26 read that file
in `capsule down`, stopped the runner on the port it named and shut the
device down on its word, and left the file, so every later `capsule down`
reported a capsule still up. 27 stops nothing on that file's word. The
result names the file in `oldRecord`, and `after.active` is read from this
machine's record alone. If a runner still answers on the port the file
names, the command exits 1 and says how to stop it:

```
smix runner down --runner-port <N> --include-unrecorded
```

Delete the file once nothing it names is running; 27 neither writes nor
deletes it.
An old file that does not read stops `capsule down` before anything is
asked or stopped, a recorded capsule included: exit 1, `cause:
host`, the file named. Move or delete it, then run `capsule down` again.

### Capsule records are kept by the machine, not by the checkout

`capsule up` wrote its record into the store of the checkout it ran in, so
`capsule down` from another directory found no capsule. 27 keeps it in
`capsules/<UDID>.json` under the machine directory
(`~/.local/share/smix/`, or `SMIX_MACHINE_DIR`), and `capsule down` finds it
from any directory. Nothing is written to the checkout's store.

Take down every capsule that is up with the smix that brought it up, before you
upgrade. A record 26 left in a checkout is read and never written, deleted or
acted on. `capsule up` in that checkout refuses while it is there, exit 1,
`cause: "host"`, and starts nothing. `capsule down` there, with no capsule of 27
recorded for the simulator, names it and stops nothing, exit 0, with its path in
`oldRecord`; with one recorded, it takes that one down and does not
look at the store.

A capsule now ends what it started and nothing else:

- `capsule up` refuses while a runner that no capsule of 27 has is running on
  the simulator, exit 1, `cause: "host"`. 26 took the runner over and ended it
  with the capsule. After `runner up`, run `runner down` before `capsule up`.
- `capsule down` refuses, exit 1, when the runner on the simulator is not the
  one its capsule was brought up with.
- `capsule down` leaves a simulator on that was on before `capsule up`, or that
  was turned on again since. 26 shut it down when smix had booted it, `sim boot`
  included.

Do not use capsules of 26 and of 27 on one simulator. 26 does not read the
records of 27: its `capsule up` comes up on a simulator where a capsule of 27
is up, and its `capsule down` then stops the runner and shuts the simulator
down.

### `capsule down --runner-port` is checked against the capsule's record

`capsule down` took `--runner-port <N>` (and `SMIX_RUNNER_PORT`) and never
used it: the capsule's record names the runner, and that runner was the
one taken down whatever port was given. 27 says so. A port typed on the
command line that is not the recorded one is a usage error, exit 2, naming
both ports, and nothing is stopped; drop the flag, or stop the other
runner with `smix runner down --runner-port <N>`. `SMIX_RUNNER_PORT` set
to another port does not refuse the command, so a shell that exports it
for every command keeps working: the capsule's recorded port is worked
on, the result carries `environmentRunnerPort` with the port that was not
used, and stderr has one `note:` line naming both.
With no capsule recorded for the device, by 27 or in an old file,
a typed port has nothing to be checked against: nothing on it is asked
or stopped, the command exits 0, and a `note:` line on stderr says the
port was not used.

### Words OCR reads in two places are refused by a tap

On Android a tap on an `ocrText:` touched the first line that contained the
words, so `ocrText: "Allow"` could touch "Don't Allow". On iOS words read in
two places were answered as not on the screen. On both, lines that read
exactly the words now count before lines that contain them, words read in
several places are on the screen, and an act that needs one place fails with
`AMBIGUOUS` and names each. A flow whose tap relied on the first of several
writes more of the line, or names the element by `id`, `text` or `label`.
This is the runner's reading: a device that still runs an older runner answers
as before until `smix runner up` puts the new one there.

### Notification tap on iOS requires an app delivery record

`smix sim notification tap --app <bundle> --title <title>` now waits for the
specified app's delivered list to contain the notification. It waits up to
5 s by default. Use `--timeout-ms` to set the delivery deadline, or zero
for one lookup. An iOS simulator banner can show without a delivery
record, and SpringBoard does not identify the banner's bundle. If only
a same-title banner appears and no matching delivery arrives before the
deadline, the command exits 1 with `cause: "flow"` and sends no touch. It
previously touched the banner and reported `after.bannerOnScreen: false`
when the banner went away. A title-only banner disappearing does not
count as success in 27. To tap a visible banner by title, use the
[YAML `tapOn` step](ai-guide/02-yaml-reference.md#notifications), for example
`- tapOn: "Order shipped"`.

### Durations say their unit, and the unit is milliseconds

Each of these was renamed, and all but the last also changed unit, so the
number has to be converted, not only the flag:

| 26 | unit in 26 | 27 | example |
|---|---|---|---|
| `smix wait-for --timeout` | seconds | `--timeout-ms` | `--timeout 30` → `--timeout-ms 30000` |
| `smix sim log --timeout` | seconds | `--timeout-ms` | `--timeout 10` → `--timeout-ms 10000` |
| `smix sim boot --wait` | seconds | `--wait-ms` | `--wait 600` → `--wait-ms 600000` |
| `smix sim budget --wait` | seconds | `--wait-ms` | `--wait 120` → `--wait-ms 120000` |
| `smix lease acquire --max-wait` | seconds | `--max-wait-ms` | `--max-wait 900` → `--max-wait-ms 900000` |
| `smix lease acquire --idle` | minutes | `--idle-ms` | `--idle 20` → `--idle-ms 1200000` |
| `smix authoring tap-record --duration` | seconds | `authoring capture-taps --duration-ms` | `--duration 15` → `--duration-ms 15000` |
| `smix authoring record --duration-secs` | seconds | `authoring sample-tree --duration-ms` | `--duration-secs 5` → `--duration-ms 5000` |
| `smix run --gate-signal-timeout` | milliseconds | `--gate-signal-timeout-ms` | the number stays |

`smix lease acquire --wait` is a switch, not a duration, and keeps its name.

`smix sim notification tap` and `smix system-popup-action` look every
100 ms for up to 5 s by default before acting. Use `--timeout-ms` to
change the wait or `--timeout-ms 0` to read the list once, as in 26. `smix
find` looks once and refuses `--timeout-ms` with exit 2 and the sentence
``find looks once and takes no --timeout-ms; to wait for an element use
`smix wait-for <selector> --timeout-ms <ms>` ``; a script that wants to wait
for an element uses `wait-for`.

`smix tap` gained `--timeout-ms` for named targets. Tree and `ocrText:`
selectors now use the same 5 s default. To keep the previous single OCR
look, pass `--timeout-ms 0`. Point taps refuse the flag. A tap that
missed now ends its `message` with `(looked once)` or
`(looked for up to <ms> ms)`, with `lookedMs` and `lookedOnce` beside
it in `--json`. Scripts that matched the whole message can match its
start instead.

### Fallback chains share one wait

A `tapOn` chain used to run each layer as an ordinary tap, which could
spend 5 s per layer. A chain without OCR made only one pass. In 27, the
chain has one 5 s target lookup bound. Every pass tries the layers in
order and stops at the first one present. When two layers are present
on that pass, the earlier one wins. A covered target counts as absent.

Place a point at the end of the list. A point before another layer is
a parse error. The last point is used when the bound expires and no
element was found, or after the first pass if the bound is zero. A
chain with only a point taps it immediately.

Readers of `smix run --json` and `run-summary.json` can use
[`chainHit`](ai-guide/05-cli.md#output-formats) for every walked
chain, on successful and failed runs. The console trace now names
layers as `fallback[0]`, `fallback[1]` and so on, replacing `L1`,
`L2` and the following labels.

### `SMIX_TAP_OCR_POLL_MS` is gone

Remove this environment variable. A run that sees it set says that it
has no effect. OCR and tree layers share the fixed chain lookup bound
and polling cadence. Use `timeoutMs` to change the bound for a chain
tap in MCP, `--timeout-ms` for a single-selector CLI tap, or `timeout:`
in a flow.

### An optional tap skips whatever it could not touch

`optional: true` on a `tapOn` now skips the step whenever the screen was
read and no touch was sent. 26 did that only for an element that was not
there. `doubleTapOn` and `longPressOn` take the key too, with the same
rule. In every form, a `fallback:` chain and `dispatch:` included:

| what kept the touch off | 26 | 27 |
|---|---|---|
| the element is not there | skipped | skipped |
| it is off the screen | iOS: skipped. Android: failed `DRIVER_ERROR` | skipped |
| something covers it | failed `NOT_VISIBLE`. With `dispatch: xcui`, iOS: skipped, Android: tapped all the same; with `dispatch: daemonProxy` tapped all the same | skipped |
| it was still moving when the time ran out | failed `TIMEOUT`; tapped all the same with `dispatch:` | skipped |
| Android: the screen that was read did not hold the app | skipped as not there | fails `SCREEN_NOT_READ`, after 3 s of looking at least |
| Android: the screen held another app | skipped as not there | fails `APP_NOT_IN_FOREGROUND`, after 3 s of looking at least |
| the runner or the device failed | failed; with `dispatch: xcui` skipped as not there when the runner's own press failed | fails `DRIVER_ERROR` |
| the touch went in and missed its element | failed `TAP_MISSED` | fails |

A flow that relied on a covered or moving element failing an `optional`
tap has to say so: leave `optional:` out, or assert what the tap should
have changed. The step's `STEP n:` line says which reason it was and what
covered the element, and so does `untouched` in `--json` and
`run-summary.json` ([05-cli](ai-guide/05-cli.md#output-formats)).

A tap that is not optional is sent, or fails, as before, with `dispatch:`
too: that one still presses a moving element once its time is up, and a
covered one except with `xcui` on iOS. These failure codes changed, for whatever sends the touch —
`tapOn`, `doubleTapOn`, `longPressOn` and `repeatTap` in a flow, `smix tap`,
the MCP tools that tap, and the SDKs' `tap`, `double_tap`, `long_press` and
`tap_burst`:

| what happened | 26 | 27 |
|---|---|---|
| Android: the last look read a screen without the app | `ELEMENT_NOT_FOUND` | `SCREEN_NOT_READ` |
| Android: the last look read a screen that held another app | `ELEMENT_NOT_FOUND` | `APP_NOT_IN_FOREGROUND` |
| a tap by id, or with `dispatch: daemonProxy`, whose runner could not look or whose press failed | `ELEMENT_NOT_FOUND` | `DRIVER_ERROR` |
| Android: a tap by id found the element, which has no click and nothing to touch | `ELEMENT_NOT_FOUND` | `NOT_VISIBLE` |

A caller that retries on `ELEMENT_NOT_FOUND` should retry on the first two
as well.

`doubleTapOn` and `longPressOn` with a `fallback:` chain now try its layers
one after another, as `tapOn` does. `captureDuring:` with `ocrText` or
`anchored` is refused when the flow is read; it failed when the step ran.

In a `fallback:` chain, optional or not, a layer that
is moving, or on Android off the screen, counts as not there in that pass,
as a covered one does; it ended the chain before.

An optional tap looks for its element for 5 s before it is skipped, so a
flow with many optional back or menu buttons spends that on each one that
is not there. Give those steps `timeout: 0` to look once, or a short time
in milliseconds:

```yaml
- tapOn: { id: "btn-back", dispatch: xcui, optional: true, timeout: 0 }
```

`doubleTapOn`, `repeatTap` and `longPressOn` take `timeout:` too.

### Scroll with a zero timeout

`scrollUntilVisible: { timeout: 0, … }` and a `smix_scroll` target
with `timeoutMs: 0` look once and send no swipe. With the default
visibility settings an element already wholly in view succeeds.
Otherwise the failure says it looked once and did not swipe.

### Commands merged, renamed and removed

| 26 | 27 |
|---|---|
| `smix init --device <UDID> --alias dev` | `smix sim register dev --device <UDID>` |
| `smix init … --app ./MyApp.app` | `smix sim install --device dev ./MyApp.app`, once the device is booted |
| `smix sim migrate` | `smix lease migrate`, which folds a checkout's registry along with its ledger |
| `smix authoring tap-record` | `smix authoring capture-taps` |
| `smix authoring record` | `smix authoring sample-tree` |
| `smix run-script <PATH>` | a shell script of `smix` commands, or `smix run` with a flow |
| `smix swipe up` | `smix swipe --direction down`: the flag is the spelling `scroll` already used, and the word is swapped (see the next section) |
| `smix sim boot --no-window` | leave it out: an emulator has no window unless `--window` asks |
| `smix lease list` | `smix status` |
| `smix runner list` | `smix status`: its `runners` lists every runner, recorded or not |
| `smix runner list --prune` | `smix lease prune`, which also deletes a whole ledger whose holder has exited, with nothing it started running and its device off |
| `smix lease owner <DEVICE>` | `smix status --device <DEVICE> --json`, and read `owner` |
| `smix session state --device <DEVICE>` | `smix status --device <DEVICE>` |
| `smix session state --port <PORT>`, `smix runner list-sessions --runner-port <PORT>` | `smix status --device <DEVICE>`: status finds the runner by its device |
| `smix sim appearance --device <DEVICE> dark` | `smix sim settings --device <DEVICE> appearance=dark` |

`smix clear <selector>` is new: it empties a field and reads it back, which
in 26 only a flow or an SDK could do.

`smix init` derived an alias from the directory name when none was given.
`smix sim register` takes the alias as its argument and does not make one up.
It records the first simulator or emulator registered from a project as that
project's default device. A phone does not become the default: name it with
`--device` on every command that drives it.

`smix lease migrate` moves the ledgers and the registry separately: a device
with a ledger in two places is left alone and reported, the registry still
moves, and the command exits 1. `--from` takes the checkout, its `.smix` or
its `.smix/leases`. With `--json` the failure's `cause` is the first failed
half's (the ledgers before the registry), `message` says each failed half on
a line of its own, and `steps` lists each failed half as `{step, cause,
message}`: `step` is `ledgers` or `registry`, `cause` that half's own and
`message` its line.

`smix runner cycle --device <DEVICE> --runner-port <PORT>` is refused when
the port is not that device's runner, as `runner down` refuses it.

`smix status` answers what five commands answered. `--json` prints one
object, where 26 printed an array of device rows:

```json
{ "ok": true, "devices": [ … ], "runners": [ … ], "hidden": 0 }
```

A script that read the array reads `.devices`. Each device row keeps the
fields it had and gains `kind`, `owner` and `sessions`, `ownerWhy` when
`owner` is `"scope"`, and `claimedAt` on a claimed device. `sessionsUnread`
is there when a recorded runner did not say its sessions, and says why.
`holder.alive`, `true` or `false` in 26, is `null` when the process table
could not say, with the reason in `holder.unverifiable`. A row of
`runners` has `port`, `deviceId`, `seen`, `appPid`, `ledgerPid`,
`sessionPid` and `note`; `runner list` had no `--json`.

- **Who answers for a device is a field, not an exit code.** `smix lease
  owner` exited 0, 3 or 4. `smix status --device <DEVICE>` exits 0 whenever
  it could ask, and `owner` is `"smix"` (a ledger says smix booted it),
  `"claim"` (somebody claimed it), `"scope"` (a lease scope somebody else
  holds covers it; `ownerWhy` names the scope and its holder) or `null`
  (nobody here answers for it). A script that tested `$?` now reads the
  field: `[ "$(smix status --device "$D" --json | jq -r '.devices[0].owner')" = smix ]`.
  The time `lease owner` printed for a claim is `claimedAt`, and in the
  text of `status --device`.
- **A row long out of use is counted, not listed.** A device that is off,
  whose holder process has exited and whose ledger's `heartbeatAt` is more
  than 5 days old is left out of `devices` and counted in `hidden`.
  `heartbeatAt` is set when a holder takes the ledger, adds to it or renews
  it; removing a row from a ledger does not move it. A runner row that only
  such a ledger names (`ledger-only`, `process-gone`) is left out of
  `runners` with it, and `hidden` counts device rows only. `smix status
  --all` lists every row. No ledger is deleted by this; `smix lease prune`
  is the command that deletes.
- **What could not be read fails the command.** A checkout ledger that
  cannot be read, which `runner list` listed as `unreadable`, and `lsof` or
  `pgrep` when it cannot be run, are each named on stderr; `ok` is `false`
  and the exit code is 1.
- **Sessions are asked for one device.** `smix status --device <DEVICE>`
  asks each runner that device's ledger records what it has open. A runner
  no ledger records is listed in `runners` with its port, device and
  `seen: "process-only"`, and its sessions are not listed. `smix session
  state` with no device named answered for whichever runner the
  environment's port reached; `status` does not. `session state` also said
  which port the call would dial, and nothing says that now: a command
  dials `--runner-port`, else `SMIX_RUNNER_PORT`, else the port the
  device's ledger records, which is `runnerPorts` in `status --device`.
  The text of `status --device` gives each session's `openedAtMs` and
  `lastActivatedAtMs` as `runner list-sessions` did.
- **`smix lease list` also said, per device, `free`, `held` or `abandoned`
  and what a reconcile would close.** `smix status` says whether the holder
  is alive; `smix lease status --device <DEVICE>` still gives the rest.
- **`smix lease prune` deletes the runner rows `runner list --prune`
  deleted**, when the process a row records has ended and the ledger's own
  holder is not alive. `--dry-run` reports each row and deletes nothing. A
  row in a ledger whose holder is alive is reported and kept. `lease prune`
  does more than `runner list --prune` did: it deletes a whole ledger whose
  holder has exited, with nothing it started still running and its device
  off.
- **`smix sim settings appearance=` is the one way to set light or dark.**
  It reads the value back on both platforms; a device that does not have
  it is reported with `verified: false` and exit 0 (see
  [A change that could not be read back exits 0](#a-change-that-could-not-be-read-back-exits-0)).
  On an Android emulator `smix sim appearance` returned once
  `am get-config` showed the new night qualifier, the configuration apps
  redraw from, and failed after 10 s without it; `sim settings` returns
  once `cmd uimode night` reads back the stored setting, which can be
  before a resumed activity has the new configuration. A flow that asserts
  on colours right after it waits for the screen itself.

### `smix-maestro test` is `smix run`

`smix-maestro`, the second binary that ran a flow, runs nothing in 27. It says
what to write instead on stderr and exits 2; 28 drops it. `smix run` takes
everything it took:

| 26 | 27 |
|---|---|
| `smix-maestro test flow.yaml` | `smix run flow.yaml` |
| `smix-maestro test --udid <UDID>` | `smix run --device <UDID>` |
| `smix-maestro test --bundle-id com.example.app` | `smix run --app com.example.app` |
| `--runner-port`, `--no-launch`, `--platform`, `--apps-config` | the same on `smix run` |
| `SMIX_UDID` | `SMIX_DEVICE` |
| `SMIX_BUNDLE_ID` | `smix run --app` |

Without `--device`, `smix run` takes the project's default device from the
registry, where `smix-maestro` went by the runner's port alone; name the device.

The exit codes of a flow are those of `smix run`, which `smix-maestro` already
gave. A script that treats 2 as "no app to open" sees it for every call now.

### A phone's opt-in is given on this machine, once for all its names

Only `smix sim allow-destructive` turns on destructive actions on a physical
device. What changes for a script or a setup that worked in 26:

- **A phone only a checkout's `.smix` book allows is refused.** The command
  exits 1, and `smix lease migrate` no longer brings that opt-in along: it
  records the phone as refused and prints the command to run. Run `smix sim
  allow-destructive --device <alias>` once per phone.
- **A phone two of whose aliases disagree is refused.** A grant in 26 was
  recorded under the one alias it was given. Grant it again by any of them.
- **An opt-in in the `sims.json` beside the registry is not taken over**, which is
  also the file `SMIX_SIMS_JSON` may name. Grant it again.
- **`smix lease migrate` leaves this machine's answer as it is.** In 26 a book that
  refused a phone under the same alias narrowed this machine's opt-in. Now the
  phone stays allowed, and the text, `--dry-run` and `--json` name the phone, the
  book and `smix sim revoke-destructive --device <alias>`.
- **An alias both books have for different devices stays this machine's.** 26
  gave it to the device whose identifier sorted first.

Phones this machine's registry already allows stay allowed, including those an
earlier `smix lease migrate` copied from a checkout with no grant run here. Read
`smix sim list --registered` once after the upgrade and run `smix sim
revoke-destructive --device <alias>` for any that should not be open. An older smix
still in use on the same machine goes on copying opt-ins when it migrates.

The reset of an app's entire permission state requires opt-in on a physical
device. A single named permission can still be granted, revoked or reset with
`smix sim permission` or `setPermissions`, including `unset`. After a revoke,
`clearLocation` also needs opt-in, even if the running flow set the simulated
location earlier.

### Values sent with `--host` and `run --nodes` go on ssh's input

In 26.16, the release that brought `--host` and a bare `--env NAME`,
`--host` wrote the value of each variable it sends
(`--text-env`, `--reads-env`, a bare `--env NAME` or `--child-env NAME`,
every `SMIX_*` setting) into the line given to ssh, and `run --nodes`
gave each node a bare `--env NAME` as `--env NAME=VALUE`, so the values
could be read from the process list of both machines. Now they go on
ssh's standard input ahead of the caller's own, and the shell over there
sets them before anything else runs. What to look at:

- A shell startup file over there that reads standard input (a
  `.zshenv`, or a `.bashrc` that bash runs for ssh) would read the values
  instead of the caller's input. Nothing smix runs there reads it before
  they are set.
- A variable named with something other than letters, digits and `_`
  (`--text-env qa-pass`) is refused with `--host` and `--nodes` before
  anything is sent (exit 2): no shell can set it. Rename it.
- A node's run under `--nodes` gets no input from this run.
- To keep a value out of every process list, name a variable; a value
  typed as `--env NAME=VALUE` or `--text` is in the command line, on both
  machines with `--host`.

### `--json` output

Every command takes `--json` except `sim exec`, `runner forward`, `runner
supervise` and `guard lifecycle`, and prints one object with `ok` among its
fields. The fields of a command that had no `--json` in 26 are in
[the CLI reference](ai-guide/05-cli.md#--json-on-every-command). Three things
a 26 script has to change:

- **A bare array is now a field of an object.** Beside `smix status`
  (above):

  | Command | 26 printed | 27 prints |
  |---|---|---|
  | `smix sim list --json` | `[ … ]` | `{"ok": true, "devices": [ … ]}` |
  | `smix sim list --registered --json` | `[ … ]` | `{"ok": true, "devices": [ … ]}` |
  | `smix sim crashes --json` | `[ … ]` | `{"ok": true, "crashes": [ … ]}` |
  | `smix sim notification list --json` | `[ … ]` | `{"ok": true, "notifications": [ … ]}` |
  | `smix system-popups --json` | `[ … ]` | `{"ok": true, "popups": [ … ]}` |
  | `smix lease status --scope --json` | `[ … ]` | `{"ok": true, "scopes": [ … ]}` |
  | `smix lease history --json` | `[ … ]` | `{"ok": true, "departures": [ … ]}` |

  A script reads the field: `jq '.devices[]'` where it read `jq '.[]'`.
  Every row keeps the fields it had, but for `is_available` in a simulator's
  `sim list` row, which is `isAvailable` now. A `sim list` row gains `id` (the same
  value as `udid`) and `kind` (`simulator`, `emulator`, `physical-ios`,
  `physical-android`); a `sim list --registered` row gains `id`, and its
  `kind` uses the same four words: `physical-ios` where 26 printed
  `physicalIos`, `physical-android` where it printed `physicalAndroid`.
  The registry file itself is unchanged.
  On a Mac whose simulators simctl did not list, `sim list` exits 1 and
  prints `ok: false`, `cause` and `message` with the Android devices in
  `devices`. 26 printed the Android devices alone and exited 0 when there
  was no `xcrun`, and listed nothing when `xcrun` failed.
  When `adb devices` fails or does not answer in 30 s, `sim list` exits 1 and
  prints `ok: false`, `cause: "host"` and `message` with the simulators in
  `devices`; 26 listed no Android devices and exited 0 for an adb that failed,
  and waited on adb for as long as it stayed silent.
  An emulator whose console did not say its AVD name keeps its row, with
  `avdUnread` saying why.
  `smix sim frontmost --json` printed `null` when nothing was in front and
  prints `{"ok": true, "package": null, "activity": null}`.
- **`smix run --format` is gone.** `--format json` is `--json`, `--format
  junit` is `--junit`, and `--format human` was the default. `smix run
  --format …` exits 2 with one sentence saying so. The `--json` object
  gains `ok`, and on success `skipped` and `expandedSubflows`. A flow
  stopped before its first step printed nothing in 26 and prints `ok`,
  `flow`, `runOutcome` and `error`. `--parallel` ignored `--format`: with
  `--json` it now prints one object a flow, and with `--junit` it exits 2.
  26 ignored `--junit` with `--nodes` and printed the JSON document; 27
  prints one `<testsuites>` document with each node's name in `hostname`.
  With `--fail-fast`, 26 printed nothing for the flows after the one that
  stopped the run; 27 prints for each an object with `runOutcome:
  "notRun"` and no `ok` (a `<skipped>` suite with `--junit`), so read
  `runOutcome` before `ok`. In the `--nodes` document a node that failed
  and answered for no flow gains `runOutcome` and `error`.
- **Three field names became camelCase.** `is_available` in a `sim list`
  simulator row is `isAvailable`; `expanded_subflows` in the summary line
  `smix run` prints on stdout is `expandedSubflows`; the failing step's
  number, which the error guide showed as `step_index`, is `stepIndex`, in
  `failure` of `smix run --json`.

- **A command that changes something says whether the change was read
  back.** With `--json`, `tap`, `long-press`, `fill`, `scroll`,
  `hide-keyboard`, `system-popup-action`, `window-size`, `press-key`,
  `swipe`, `pinch`, `rotate-crown`, `drag` and `hover` print `ok`,
  `device`, `verb`, `before`, `after`, `verified` and `why`
  ([the CLI reference](ai-guide/05-cli.md#the-result-of-a-command-that-changes-something)
  says what each command reads). `ok: true` with `verified: false` is a
  command that acted and could not confirm it; a script that treated exit 0
  as "it happened" reads `verified` as well. What these commands do
  without `--json`, beside 26:
  - `smix window-size` still exits 1 when the window reads back at another
    size, which in 27 is the size of its last two looks, and it exits 1
    when no window is there to read back. When the window was still changing
    at its last two looks, or a runner older than 27 did not say enough to
    judge the size, it exits 0 and prints a line `not verified: …`.
  - `hide-keyboard` and `system-popup-action` read the screen once
    more after acting (`system-popup-action` also lists the popups once
    before pressing; a list that cannot be read does not stop the press),
    and `long-press`, `hide-keyboard`, `system-popup-action`,
    `scroll` and `press-key back` print `  not verified: <why>` when what
    was read does not confirm the change. Their exit codes are as in 26.
  - In 26 a fill could succeed without its final text having been read. In
    27, on both platforms, `fill` fails with exit 1 when two reads in a
    row agree on other text. While the field shows nothing of the expected
    text yet, or only its beginning, smix first keeps reading, for up to
    3 s by default. Use `--reads` to accept the expected reformatted
    value.

  The `sim` commands that change a device and the commands that change
  what this machine holds print the same result; several of them exited
  non-zero in 26 for a value read otherwise, as they still do, and now exit
  0 with `verified: false` where the value could not be read. They are
  listed in
  [A change that could not be read back exits 0](#a-change-that-could-not-be-read-back-exits-0).

A `setEnvironment` step's entry in `timing.steps[]` gains `readBack`, one
`{ "setting", "verified", "readOutcome", "why" }` for each setting it
named, with `read` beside a value read otherwise. A device setting that
reads back as another value still fails the step, now with
`ASSERTION_FAILED`, the cause of the read and `read`, the value read; the
step's entry and the `--json` failure keep the row of each setting set
before it failed. A setting that cannot be read after it was set passes
with `verified: false` and `readOutcome: "unread"`. A language or time zone
on an iOS simulator is a launch argument and is always `verified: false`.

`launchApp`, `stopApp` and `killApp` read back what they did: which app is
in front after a launch (the launched app, or the one `launchApp`'s new
`front:` key names), and whether the app still runs after a stop. In 26
these steps passed without a read (`killApp` on a physical iPhone
or iPad was refused). In 27 a read that differs fails the
step with `ASSERTION_FAILED`, the cause the read carries and `read`; one
that could not be read passes, and the step's entry has `verified: false`,
`readOutcome: "unread"` and `why`. A system alert over the app does not take
it out of front: on iOS the app under it still reads as in front, and on
Android a permission dialog in the app's own task is the app in front. An
app XCUITest sees in the background on iOS, or another app's task resumed
on Android for 2 s after the launch drew while the app still has a process,
is a reading that differs and fails with the cause of
`APP_NOT_IN_FOREGROUND` (`device`); an Android app with no process left
fails with the cause of `APP_NOT_RUNNING` (`app`), and a process run for
another user is unread.

`smix describe --compact --json` prints the JSON object; in 26 `--compact`
won. `smix sim push` takes `--via fcm`, which fails saying that smix cannot
send through Firebase Cloud Messaging; leave it out for the delivery 26
made. A flow's `sendPush` takes `via: fcm` the same way. `smix migrate
--json` carries the migrated flow in `migrated` and the warnings in
`warnings`; `smix find --json` has `reachable` beside `exists`.

A command that fails prints one object under `--json` as well. In 26 most
commands other than `run` printed nothing on stdout when they failed, or
text; a script that took empty stdout for failure reads `ok` instead. In
27 every command that ends in an error prints `ok: false`, `device`,
`verb`, `cause`, `code`, `message`, `hint`, `stepIndex`, `windows`,
`visibleTotal`, `visibleElements` and `suggestions`, and one decided by
a reading that differs also `readOutcome: "differs"`, `read` and `why`
([the CLI reference](ai-guide/05-cli.md) lists which errors carry which
`cause`). This holds for a command line that was refused, exit 2: stdout
was empty in 26 and carries the object in 27 when `--json` is among the
words typed, while the usage text stays on stderr. A line that stops
before any command (`smix --json`, `smix sim --json`) is one of these:
26 printed nothing on stdout for it, 27 prints the object, and
[the CLI reference](ai-guide/05-cli.md) says what its `verb` holds. A
result a command
builds itself that ends `ok: false` (`sim boot`, `runner up`, `runner
down`, `capsule down`, `cleanup --orphans`, `migrate`, `status`) has
`cause` beside `ok` as well; `migrate --json` gains `failed` and, when a
file fails, the result's own keys (`device`, `verb`, `before`, `after`,
`verified`, `why`) where 26 printed `ok` and `warnings`, and `status
--json` gains `unreadable`. `capsule down --json` that did not finish
says the first failed step's `cause` and gains `steps`, one `{step, cause,
message}` for each step that failed, in order, each with its own cause and
its own sentence. `cleanup --owner --json` that could not close everything
gains `steps` of the same shape, one for each thing it could not close
(`step` is the kind of close, or `ledger`, `owners` or `holder`; `message`
is the line text mode prints, which `--json` did not print), and its
`message` changes from `<owner>: <n> resource(s) could not be closed; each
is said on stderr (what stopped each close is not read into this object)`
to `<owner>: <n> resource(s) could not be closed; each is listed in steps
with its own cause and words`. `run --check --json` over a flow that is not
there or does not parse prints the failure object with `cause: "flow"`
and the stderr line of the first flow that failed as `message`.

With `--host` and `--json`, stdout is held until ssh has ended. In 26 the
command's output was passed on as it came, and an ssh that ended with 255
or by a signal after the command started left whatever part of the object
had arrived; in 27 that part goes to stderr and stdout is one failure
object with `cause: "host"` (exit 255, or 1 when a signal stopped
ssh, as in 26; 130 or 143 when the command was stopped here).

`smix --version --json` printed the text line in 26, `smix 26.16.0`, and
exited 0: `--json` was not read. In 27 it prints one object, `ok`,
`version`, `commit`, `wireSchema` and `runnerSources`
([the CLI reference](ai-guide/05-cli.md#which-smix-this-is-smix---version)
describes each), with `--json` before or after `--version`; 26 refused
`smix --json --version` as a usage error. The text line of `smix --version`
gains the commit in parentheses after the version, `smix 27.0.0
(0123456789ab)`, and still begins `smix <version>`. A script that has to
run on both reads the text line, which both print: `smix --version`
matched with `^smix (\d+)\.` gives `26` or `27`. A script that asks
`smix --version --json` can tell them apart by the first character of
stdout, `{` from 27 and `s` from 26.

### A failed `runner up`, `capsule up` or `runner cycle` says what it leaves

When one of these fails after it booted a simulator, brought a runner up,
started a capture or stopped the runner it was replacing, the error (and
`message` under `--json`) keeps 26's words and adds a line after them that
starts `Left on <udid>:` or `Nothing runs on <udid>`, naming what is still
there and the command that stops it. A script that compares the whole
message with 26's text compares its first line instead. The exit code is
the same. On Android, the result's `runnerLeft` (new in 27) is
`{ "device", "unread" }` when the ledger did not read after the failure.

### `--platform` beside a device has to be the device's own

`runner up`, `runner down`, `runner cycle` and `runner uninstall` went by
`--platform` whatever `--device` was. Now one that is not the device's is
refused with exit 2 before anything is done, for a registered device and for
one whose identifier says what it is (`emulator-5554`, a simulator's UDID):

```
error: --platform android was given, and my-sim is an iOS Simulator. Leave --platform out: the device says which runner it has.
```

Take `--platform` out of the command. `runner cycle --platform android`
without a device is exit 2 as well, where it was 1: an Android runner is
reached through its device, so name it with `--device`.

### `runner up` refuses a port another device is recorded on

In 26 `smix runner up` on iOS started on a port as long as nothing answered
there. In 27 it exits 1, with `cause: "host"` and no runner built or started, when
the ledgers record another device's runner or port forward on the port and that
process is still running. Give the runner another port with `--runner-port`, or
stop the other one first with the command the message names. On an Android device
26 moved the port to it from the other emulator, whose runner was then out of
reach; 27 refuses that in the same way.

The error of a port with two running runners recorded on it reads differently
too: 26 said `the ledger has 2 running runners on one port`, 27 says
`the ledger has 2 running runners on port <N>` and names one
`smix runner down --device <UDID>` for each. With `--device`, 27 stops that
device's runner there, exits 0 and answers `verified: false` with
`after.answers: null`, because the port was not asked.

### A flow that clears an app on a phone needs the phone's opt-in

`smix sim uninstall` and `sim clear-data` have been refused on a physical
device until `smix sim allow-destructive --device <device>`. A flow was not:
`clearState` on a registered Android phone ran `pm clear`, and a forced
reinstall uninstalled the app, with no consent given. In 27 the same consent is
asked for whichever way the action comes, on an iPhone and on an Android phone.

`smix run` exits 1 before its first step, with `cause: "flow"`, and names every
step that needs it: `launchApp` with `clearState` or `clearKeychain`,
`clearState`, `clearKeychain`, `clearAppData`, `clearUserDefaults`,
`resetAppData`, and the steps that change the phone's own state
(`setClipboard`, `pasteText` with a text, `copyTextFrom`, `setLocation`,
`clearLocation`, `travel`, `addMedia`), which in 26 failed when they were
reached. A step under a condition only the run can decide is refused when it
is reached, with nothing sent to the phone.

If the phone is one your tests may clear, allow it once; nothing else changes:

```
smix sim allow-destructive --device <device>
```

The consent is read when the action happens, not when the run starts, and one
that cannot be read refuses, with `cause: "host"` and the registry file named,
also when the device is given by a name that registry would hold. Simulators
and emulators are not asked about. Nodes of `smix run --nodes` each need 27: an
older smix on a node does not ask.

### A phone's registration can be removed during a run

26 asked whether a phone is registered when a command began. In 27 `smix run`,
`runner forward`, `runner supervise` and `sim log --follow` ask while they run,
the MCP server asks before each request, and every command asks before each
`adb`, `devicectl` or `xcodebuild` it starts against a phone. If you `smix sim unregister` a
phone meanwhile, nothing more is sent to it, also nothing to clean up: its
runner stays, with whatever the run had changed. The first four end with a
non-zero exit. So does any other command stopped before it had done what it was
asked; one that had, and could only not read it back, says `not verified` and
exits 0. Run
`smix runner down --device <device>` before you remove a registration.

### `smix run` refuses an iPhone that is not registered

26 drove it when a runner answered on the port. 27 exits 1 before the first
request, with the class `NOT_REGISTERED`. Register it once, if its owner agrees:

```
smix sim register <name> --device <UDID> --kind physical-ios
```

### A change that could not be read back exits 0

In 26 a command that changed a device and then read something else back
exited 1. In 27 it still does: a change that reads back as another value
fails, exit 1, and with `--json` the result says `"ok": false`, `cause`,
`"readOutcome": "differs"` and the value read in `read`. New in 27 is a
change whose read-back could not be judged (nothing could be read, or
what was read still changed when the looking ended): it exits 0, prints
`  not verified: <why>`, and with `--json` carries `"verified": false`,
`"readOutcome": "unread"` and `why`. A command that could not act at all
(the device did not answer, the write was refused, somebody else holds the
device) still exits non-zero.

**A script that used the exit code of one of these as proof that the
change took must read `verified` now:**

```bash
smix sim settings --device "$D" appearance=dark --json | jq -e '.verified' >/dev/null
```

`jq -e` exits non-zero on `false`, which also fails a change that could
not be read back.

These exited 1 in 26 in the case named. In 27 they exit 1 when the value
is read otherwise, as in 26, and exit 0 with `verified: false` when it
could not be read or was still changing at the bound:

| Command | The case that was exit 1 |
|---|---|
| `smix sim settings --device <d> name=value …` | a setting that reads back as another value; with `--app`, an app that sees another language than the one asked for |
| `smix sim accessibility --device <d> --<setting> …` | a setting that reads back as another value; an app that reads a switch otherwise; a runner on the device that does not answer when asked what an app reads |
| `smix sim locale --device <d> <tag>` | a language or region that reads back as another value. With `--reboot`, the simulator is then not rebooted |
| `smix sim permission --device <d> --app <a> <name> grant\|revoke\|reset` | a state that reads back as another one, on a simulator and on Android; on Android also a change `pm` accepted and did not make; a read that failed after the change |
| `smix sim lock --device <d>` | Android: the screen still on 5 s after being put to sleep, or a read that failed after the key (27 also waits for the keyguard to show on a device that has a lock screen, and reports a keyguard still hidden the same way). iOS simulator: not locked 5 s after the lock button, or a lock state that could not be read after it |
| `smix sim wake --device <d>` | the screen not on within 2 s of the wake key, or a read that failed after it |
| `smix sim stay-awake --device <d> on\|off` | `stay_on_while_plugged_in` reading back as another value, or not readable after it was set |
| `smix sim navigation --device <d> <mode>` | the setting or the navigation bar not changed 10 s after the switch was sent, or a read that failed after it |
| `smix sim split --device <d> …` | a screen that did not split into the two apps; a divider still moving 10 s after the drag; a divider that stopped more than 0.05 from `--ratio`; a screen no longer split after the drag; with `--exit`, a screen still split |
| `smix sim posture --device <d> <posture>` | the posture's screen not lit 15 s after the hinge report, or the device's screens not readable after it |
| `smix sim orientation --device <d> <orientation>` | Android: the turn was made and the display's rotation reads otherwise. Foldable iOS simulator: `devicectl` does not read the lit screen facing the way asked |
| `smix window-size <WxH>` | the window reading back at another size |
| a flow's `setEnvironment` | a device setting reading back as another value (`readBack` in `timing.steps[]`) |

The other direction, a case that was accepted and is now refused with exit
2: `smix sim permission` on an Android device with a permission only iOS
has (`faceid`, `homekit`, `health`, `reminders`) says `<name> is an iOS
permission; an Android device has nothing to set for it` and sends
nothing.

`smix sim permission` on a simulator with `bluetooth`, `health`, `faceid`
or `homekit` exited 1 in 26, after `simctl privacy` refused the change
(`Operation not permitted`). 27 does not ask `simctl`: it exits 2, a usage
error (see [Exit codes](#exit-codes)), with `<name> cannot be
set on a simulator: the simulator's privacy tool (`simctl privacy`) has no
service for <name>, and smix has no other way to change it there. Nothing
was sent`. A script that matched `simctl`'s words matches these instead.
A flow's `setPermissions` naming one of the four failed in 26 with
`simctl`'s words as well; in 27 the step fails with this sentence and
`cause: flow`, and nothing is sent.

`smix sim boot` differs by platform. On an iOS simulator, a boot whose
last read of simctl's device list is not `Booted` fails, exit 1, with
`cause: device` and the state in `read`.
On an Android emulator, a boot that never finishes fails with exit 1 and
prints no `booted:`: the device does not come up within 180 s, as in 26,
or, new in 27, it no longer answers as booted with the same boot id once
smix's own calls on it (the unlock, the default settings) are done. 26
printed `booted:` without that last read and exited 0. Its
`verified: true` also says, new in 27, that `dumpsys power` and
`dumpsys window` each answered while the boot held, before smix's own
calls; the boot waits for them up to its 180 s, and one that has not
answered by then leaves the boot `verified: false` naming it, with
`booted:` printed and exit 0. 26 read neither service.

**Lines that moved or changed.** A script that reads smix's text:

- `smix sim boot` prints `booted: <id>` as its last line, after `locale:`
  (iOS) and `settings:`. In 26 it was printed before them. The line itself
  is unchanged. When the locale or the default settings could not be put
  in place the line is not printed, the command exits 1, and the error
  begins `<id> is not reported as booted because …` and says the device is
  still running. A default setting that reads back as another value is
  such a case, and its `--json` result lists every default that missed in
  `misses`. Defaults that could not be read back, none of them reading
  otherwise, do not stop the boot: it exits 0, `booted:` is printed, the
  result lists them in `misses`, and one line on stderr says `settings:
  <id>: <why> (not read back)`. `runner up` on iOS treats the defaults of a
  simulator it boots the same way.
- An emulator that `smix sim boot` finds running and not yet booted is
  waited for, up to 180 s, before smix unlocks it or writes its settings;
  26 made those calls at once.
- A change that was sent and not read as asked changes the command's
  first line from the result to the request: `lock: <id> was told to
  sleep` (a simulator: `was sent the lock button`), `wake: <id> was sent
  the wake key`, `stay-awake: <id> was asked for on`, `navigation: <id>
  was asked for gesture`, `orientation: <device> was sent landscapeLeft`,
  `posture: <udid> was sent open`, `split on <id>: <a> | <b> was asked
  for`. When the value was read otherwise, `error: <why>` follows on
  stderr and the command exits 1; when it could not be read or still
  changed at the bound, `  not verified: <why>` follows on stdout and the
  command exits 0.
- `smix sim locale --reboot` whose locale does not read as asked prints
  `  not rebooted: the locale does not read as asked, and <id> is left as
  it was read`.
- `smix sim permission` words a permission it cannot read with the reason:
  `  not read back: iOS keeps location outside the simulator's privacy
  database, where smix does not read`. The read form prints the same
  reason in brackets after `—`, and for `health` and `faceid` it is `smix
  maps no TCC service for health, so the simulator's privacy database is
  not read for it`.
- `smix sim repair` on a simulator that is off still prints `repaired: …`
  and adds `  not verified: …`: the store is removed and the new one is
  written at the next boot.
- `smix sim launch` on Android with a runner up for the device returns
  once the runner's window list has the app's window, up to 20 s later; a
  window that does not appear is `not verified`, exit 0. Another app that
  is resumed instead and stays so is a reading that differs, exit 1.
- `smix record stop` that did not stop the recording cleanly names what
  did not close in the error itself (`… was not stopped cleanly:
  <reason>`); in 26 the error pointed at the lines above it.

**`--json` shapes that changed.** Only two of these commands had `--json`
in 26:

- `smix sim settings --device <d> name=value --json` printed `device`,
  `platform`, `settings`, `notOnThisPlatform` and `app` at the top. It
  prints the result: `settings` is under `before` and `after`, `app` under
  `after`, `device` is `{"id", "kind"}`, and `platform` and
  `notOnThisPlatform` are printed only by the read form. A script reads
  `.after.settings.language` where it read `.settings.language`.
- `smix sim settings --device <d> --json` (the read form) keeps its
  fields and gains `ok`; `device` is `{"id", "kind"}` where it was the id
  as a string. A script reads `.device.id`.
- `smix sim accessibility … --json` changed the same way: the read form
  names `device` as an object, and the form that changes a setting prints
  the result with the switches and `textSize` under `before` and `after`
  and what an app reads under `after.app`.

Every other command in the three tables of
[the CLI reference](ai-guide/05-cli.md#the-result-of-a-command-that-changes-something)
had no `--json` in 26 and prints the result in 27.

### A setting read back says where it was read

`sim orientation`, `sim settings`, `sim locale`, `sim stay-awake`, `sim
permission`, `sim reverse` and `window-size` add `read` to `after`: one of
`runner-set-value`, `settings-store`, `grant-record`, `forward-list`,
`devicectl-display`, fixed for each command except `sim orientation`,
which says `devicectl-display` on a foldable iOS simulator and
`runner-set-value` elsewhere. On an iPhone or iPad that does not fold, `sim
orientation` adds `after.appFrame` and `after.appTurned` as well.
`verified` means what it meant: on iOS it is the orientation the runner
has just set (`XCUIDevice.shared.orientation`), not the app's layout. A
script that waited for an app to turn should read `after.appTurned`; one
that compared `after` of these commands to a whole object compares the
fields it needs instead:

```bash
smix sim orientation --device "$D" landscape --json | jq -e '.after.appTurned' >/dev/null
```

### A read-back at its bound names the bound; the time is in `lookedMs`

A read-back that reads again until 3 s have passed ended its `why` with
`after looking for 3 s`; it now ends with `after looking until the 3 s
bound`. A script that matched `after looking for 3 s` no longer matches
anything and must match the new words instead:

```bash
smix sim terminate --device "$D" --app "$APP" --json \
  | jq -e '.why // "" | test("after looking until the 3 s bound$")'
```

How long the looking really took is in `lookedMs` (whole milliseconds), on
every result of a read-back that reads again, however it ended; a
read-back that reads once has no `lookedMs`, so read it as optional:

```bash
smix sim terminate --device "$D" --app "$APP" --json | jq '.lookedMs // empty'
```

Rust code that called `smix_sdk::looked::until` and its siblings takes
the last read from `.read` of the returned `Looked`; `.took` is the time.

### At the bound, the last two looks decide

A read-back that looked until its bound without reading what was asked
for judges its last two looks. The same other value at both is
`readOutcome: "differs"`. Two different values are
`readOutcome: "unread"`, and `lastReads` gives both, older first. A
single look, or a last look with no read before it, is `unread` without
`lastReads`, and `why` ends `(no read before the last is known, so whether
it still changes is not known)`. `window-size` on Android whose window was
read at two different sizes at its last two looks is now `unread` with
`lastReads`; a runner older than 27.0.0, which does not say the size at
the look before, gives `unread`. A script that tells a reading that
settled on another value from one still moving reads `readOutcome` and
`lastReads`, never `why`:

```bash
smix window-size 839x768 --device "$D" --app "$APP" --json \
  | jq -r '.readOutcome, (.lastReads // empty | tostring)'
```

Rust: `Unverified::as_it_ended` (in `smix_sdk::looked`) takes the last
look and the one before it, a function giving each its `ReadValue`, the
words for each `AtDeadline` (`Same`, `Changed(older)`, `OneLook`) and the
comparison; `Unverified::at_the_deadline` judges the two looks alone.
`Looked` carries the look before the last in `previous`.
`HttpRunnerClient::window_size_judged` and
`AndroidDriver::set_window_size_judged` return `Resized { got, same_px,
previous }`, `previous` being an `Earlier { size, same_bounds }`.
`TurnAnswer::ReadOtherwise` is `{ read, previous }`, where it held the
read alone, and `HttpRunnerClient::turn` returns the Android runner's
answer as `Turn::Read` or `Turn::ReadOtherwise { saw, rotation, previous
}`.

### `sim terminate --signal KILL` with `--json` is one object

The line it prints on success and the record it takes for success are those
of 26.16.3. The device and the app are named
by `--device` and `--app`. With `--json`, which 26 did not have for this
command, what the line says is in fields:

```bash
smix sim terminate --device "$D" --app "$APP" --signal KILL --json \
  | jq -e '.ok and all(.after.exits[]; .reason == 2 and .status == 9 and .inFront)'
```

A failure is the failure shape with `signalled` beside it: the pids the
signal is known to have been sent to. These differ from 26.16.3 without
`--json` too:

| what happened | 26.16.3 | 27 |
|---|---|---|
| the device is a simulator | refused, exit 1 | refused, exit 2, and the sentence goes on to say why |
| the device is an Android phone | refused, exit 1 | refused with the same sentence, exit 2 |
| no device has the name | `… is an iOS Simulator; nothing was sent to it` | the name is said to be unknown, as without `--signal`; exit 1 in both |
| the device did not answer, or not with a user id, when asked for a root shell | `… gives no root shell …` | adb's own words, or that the answer does not read |
| `pidof` failed on the device | `… is not running …` | adb's own words |
| the exit records the app already has do not read | the signal was sent, and an old record could be printed as the new one | a failure that says so; no signal is sent |
| adb did not come back from the `kill` in time, or failed without a word from the device (`error: closed`) | `no signal reached pid …` | `whether the signal reached pid … is not known: …` |
| the device's answer to whether the process is there does not read | the command could succeed on the exit record alone | a failure that says so |

Where no exit code is given, 27 exits 1.

### `press-key` answers each key by what it asks

On an iPhone or iPad only tab, return and shift+tab are read back: the
focused element is read until it is another one or 3 s have passed, and a
focus that stayed says `…, after looking until the 3 s bound; what else
the key did is the app's state`. Every other key, and every combination
but shift+tab, answers at once with `verified: false` and a `why` that names the kind of key, such
as `an arrow key has no read-back: it may move a caret, a selection or
nothing`. A script that treated `verified: false` after an arrow key as
"the focus did not move" reads the screen instead:

```bash
smix press-key down --json | jq -r '.why'   # an arrow key has no read-back: …
smix tree --json | jq '.'                   # what the key did
```

Rust code that builds a `KeyPressed` sets `asks` (`smix_sdk::KeyAsks::of`)
and `looked`.

### An emulator whose process is up while adb does not list it

After `smix sim boot` has returned, adb can stop listing an emulator's
serial for some seconds while the emulator process stays. One such gap
was read as a kernel restart (a new boot id); what started that restart
was not read.

- `smix sim boot --device <alias>` in 26 started a second emulator of the
  same AVD. In 27 it waits up to 30 seconds for the first one to return
  (stderr says what it waits for), then goes on as for an emulator already
  running, or exits 1 naming the AVD and the process id. A script that
  retried `sim boot` on failure keeps working; one that relied on the
  second emulator has to shut the first one down.
- `smix sim shutdown --device <alias>` in 26 exited 1 and left the process.
  In 27 it waits up to 30 seconds, and if adb still does not list the
  emulator it ends the process by its pid, when the device ledger says
  smix started that process and no other live process holds the device.
  The exit code is then 0 and the result has `after.endedBy: "process"`
  and `after.snapshotSaved: false`: the next boot of that AVD starts from
  the snapshot it had before. An emulator booted by 26, or started outside
  smix, has no such record and is refused as in 26 (exit 1), with the pid
  and the reason. The record is a `proc` field in the emulator row of the
  device ledger. 26.16 reads such a row as the emulator row it knows and
  ignores the field; when it writes that ledger again the field is gone,
  and a later `sim shutdown` by 27 refuses as for any emulator without the
  record.
- `smix sim shutdown --device emulator-<port>` in 26 said `was already shut
  down`, dropped the boot record and exited 0 when adb did not list the
  emulator, also while its process ran. In 27 it does as for an alias:
  waits, ends the process smix started, or exits 1 with the pid and keeps
  the record. `lease reconcile`, `cleanup` and `down` do the same, and `sim
  boot --device emulator-<port>` starts no second emulator on the port.
- An emulator on the port of one smix started, once that one has quit, is
  not smix's: `sim shutdown` refuses it, exit 1, and `lease reconcile`,
  `cleanup` and `down` leave it on. `smix lease clear --device
  emulator-<port>` takes the old record away. An emulator 26 booted has only
  its AVD on record, so one of the same AVD that was started by hand on that
  port since is still taken for it.

### An `adb devices` that gives no list is not "no devices"

When `adb devices` exits in failure, 26 went on as on a machine with no
Android devices. In 27 the commands that need the list exit 1 with
`cause: "host"` and adb's own words, as they do when it has not answered
in 30 s:

- a command naming an emulator's alias, which said the AVD is not running
  (`cause: "device"` in 27 when adb did list its devices) or dialled the
  registered or default runner port
- `smix runner up`, `smix sim register --kind emulator` and `smix sim boot`
  of an emulator; `sim boot` fails after the first list it did not get and
  starts nothing
- `smix sim list`, which keeps the simulators, and `smix status`, which names
  what it did not read in `unreadable`

`smix doctor` still exits 0; its check for devices started outside smix is
`skipped`. `adb kill-server`, or an adb that runs, ends all of these. A
machine with no adb reads as it did.

### A `simctl list devices` that fails is not "no simulators"

When `xcrun simctl list devices` fails, 26 went on as if this Mac had no
simulators. In 27:

- `smix status` exits 1 and names the list in `unreadable`; with `--device`
  only for a simulator
- `smix run` on a simulator smix neither booted nor was told to take on
  exits 1 with `cause: "host"` and starts nothing: a simulator running
  outside smix could not be told from one that is off. One that smix booted,
  or that `smix lease claim` took on, runs as before
- `smix doctor` still exits 0; its `device` check is `skipped` and
  `next.command` is `xcrun simctl list devices`
- `smix capsule up` exits 1 before it starts a runner or a capture
- A command naming a simulator UDID nobody registered says simctl did not
  list it, `cause: "host"`, where it said simctl does not know it, `cause: "flow"`
- On a Mac with only the Command Line Tools, `xcrun` is there and
  `xcrun simctl` exits 72: that is a list that failed, so `smix status` exits
  1 with `ok: false` even for someone who drives only Android devices.
  Installing Xcode, or `xcode-select` pointing at it, ends it

An adb that cannot be started at all (permission denied when smix runs it)
is a list that failed too: `smix sim list`, `smix status` and `smix runner up`
on an Android device exit 1 with `cause: "host"`, where 26 said there were no
devices. A machine with no adb on it still has no Android devices.

### `sim log` on a phone

- `smix sim log --device <alias>` for a physical Android device registered
  with `--kind physical-android` exited 1 in 26 (`… is a physical Android
  device, and this command has no path to it`). In 27 it prints that
  device's logcat, as for an emulator.
- An unregistered reference that is not an emulator serial was refused in
  26 as `<ref> is an iOS Simulator, and this command has no path to it`.
  In 27 it is refused with the sentence `smix sim resolve --device <ref>`
  gives for it, which says how to register a phone. The exit code (1) and
  `cause: "flow"` are unchanged.
- A physical iPhone or iPad, and an iOS Simulator, are still refused with
  exit 1 and `cause: "flow"`; the message is now `<device> cannot do this:
  <why>` followed by `Instead: <what to do>`. A script that matched the 26
  sentence has to match the new one.

### Tab, escape and the arrows on an iPhone or iPad are hardware keys

In 26 `pressKey: TAB` (and `smix press-key tab`, `smix_press_key`) on an
iPhone or iPad sent a tab through the runner's text path, and escape and
the arrows went the same way: a character typed into the field being
edited, or nothing at all. The step passed either way.

In 27 a keyboard key goes where the simulator's keyboard state says, and
that state is a setting the caller makes:

```bash
smix sim settings --device <udid> hardware-keyboard=on    # off to disconnect
```

| Key | Hardware keyboard set on through smix and reported connected | Not set through smix |
|---|---|---|
| tab, escape, the four arrows | a hardware key pressed from the Mac: Tab and Shift-Tab move focus between groups of controls, the arrows inside a group, Escape and Return reach the app's key commands | the step fails and names the setting above |
| return, space, delete | a hardware key | the software keyboard's key, as in 26 |
| a combination (`shift+tab`, `cmd+a`) | a hardware key; in 26 iOS refused every combination | the step fails and names the setting |
| home, lock, volumeUp, volumeDown, back | as in 26 | as in 26 |

- The left column needs both: the setting turned on with the command
  above on this machine (smix writes the simulator's UDID down under its
  machine directory, and `off` removes it), and the device reporting a
  keyboard connected. A keyboard the device reports that smix did not set
  is the right column, whatever the device says. Set on through smix and
  no longer reported by the device, every keyboard key fails and says to
  set it again. `after.hardwareKeyboardSet` in `smix press-key --json`
  says which it was; `after.hardwareKeyboard` stays what the device
  reports.
- A flow that pressed TAB, ESCAPE or an arrow on an iPhone or iPad
  simulator turns the setting on before the run. With a hardware keyboard
  connected the software keyboard no longer shows; `fill` still types.
- A flow that pressed TAB to put a tab character into a field no longer
  can with `pressKey`. `fill` sends its text to the same text path the key
  used; whether a tab inside that text arrives as a character was not
  measured for this release.
- A physical iPhone or iPad is treated as not connected: tab, escape, the
  arrows and combinations are refused there, and hardware keys on a
  physical device are not measured.
- Apple TV and Apple Watch are unchanged: the remote's and the watch's
  buttons go through the runner as before.
- `smix press-key <key>` on an iPhone or iPad prints `sent as:` and the
  focused element before and after; with `--json`, `before.focused`,
  `after.focused`, `after.hardwareKeyboard` and `after.sentAs`, and
  `verified` is true only when focus is on another element afterwards.
  `smix press-key` and `smix_press_key` take a combination.
- `smix sim keyboard <keys>` is refused beside a runner only while Full
  Keyboard Access is on; in 26.16 it was refused beside any runner. It
  sends keys and does not connect a keyboard.
- In a combination `delete` is forward delete and `backspace` deletes
  backwards (`ctrl+backspace`); `smix press-key delete` and
  `pressKey: DELETE` alone delete backwards, as in 26. `smix sim keyboard`
  keeps its own key words: its modifiers are `ctrl`, `shift`, `alt` and
  `cmd` only, and `ctrl+delete` there is Ctrl-Backspace.
- Rust: `App::press_key` and `App::press_key_combo` keep their signatures
  and route the same way; `App::press_key_saying` returns a `KeyRead`:
  `Key` with how the key was sent and the keyboard state read before and
  after it, `Back` with the reading the runner settled back by
  (`BackPressed::seen` judges it, as `smix press-key back` does), or
  `Nothing` for any other key on Android.

### A swipe direction is the way the finger moves

In 26 a `swipe` direction meant two things: in a flow, the way the finger
moves; everywhere else, the content to bring into view. In 27 it is the way
the finger moves everywhere: `up` takes the finger up the screen, the content
follows it, and what is below comes into view.

**None of these calls is refused. A call left as it was runs and swipes the
other way.** Swap `up` with `down` and `left` with `right` in each:

| 26 | 27 |
|---|---|
| `smix swipe down` | `smix swipe --direction up` |
| MCP `smix_swipe` with `"direction": "down"` | `"direction": "up"` |
| Rust `app.swipe_once(SwipeDirection::Down)`, `app.swipe_from(SwipeDirection::Down, &row, look_for)` | `SwipeDirection::Up` |
| Swift `app.swipe(.down)` | `app.swipe(.up)` |
| Kotlin `app.swipe(SwipeDirection.DOWN)` | `app.swipe(SwipeDirection.UP)` |
| TypeScript `app.swipe('down')`, `SmixNodeDriver.swipe('down')` | `'up'` |
| FFI session `swipeOnce("down")` | `swipeOnce("up")` |

On an Apple TV there is no finger, and in 27 a swipe there is refused by
name instead of pressing an arrow in its place (as `smix swipe`,
`smix_swipe` and the SDKs' directional swipes did in 26) or sending an
unverified touch (as a flow's `swipe` did). Write the arrow the refusal
names:

| 26, on tvOS | 27 |
|---|---|
| flow `- swipe: { direction: UP }` | `- pressKey: arrowDown` |
| flow `- swipe: { direction: DOWN }` | `- pressKey: arrowUp` |
| flow `- swipe: { direction: LEFT }` | `- pressKey: arrowRight` |
| flow `- swipe: { direction: RIGHT }` | `- pressKey: arrowLeft` |
| `smix swipe down` | `smix press-key arrowDown` |
| MCP `smix_swipe` with `"direction": "down"` | `smix_press_key` with `"key": "arrowDown"` |
| Rust `app.swipe(SwipeDirection::Down)` | `app.press_key(KeyName::ArrowDown)` |
| Swift `app.swipe(.down)` | `app.pressKey(.arrowDown)` |
| Kotlin `app.swipe(SwipeDirection.DOWN)` | `app.pressKey(KeyName.ARROW_DOWN)` |
| TypeScript `app.swipe('down')` | `app.pressKey('arrowDown')` |
| `SmixNodeDriver.swipe('down')` | `pressKey('arrowDown')` on that driver; its refusal is worded for `App`, which most callers hold |

The Swift, Kotlin and TypeScript SDKs' `KeyName` gains the keys the Rust one
already had: the four arrows, `home`, `lock`, `volumeUp`, `volumeDown` and
`back`.

`scrollUntilVisible` on tvOS is unchanged: it presses arrows toward what it
looks for. A flow's bare `- scroll` stays as it is written: it names no
finger, and on tvOS it now presses the remote's down arrow once, where in 26
it sent an unverified touch.

A bare `scroll` goes to the runner on a route of its own in 27,
`/scroll-screen`, on every platform; on a phone, a tablet, a watch and
Android the gesture is the one it always made. A runner that was brought up
by an earlier smix does not have the route, and the step fails saying the
runner answered that it has no `/scroll-screen` route, with the version the
runner's `/health` reports beside this smix's. Bring it up again:
`smix runner down --device <device>`, then
`smix runner up --device <device> --app <bundle-id>` (with `--platform android`
for an Android device that is not registered).

What does not change:

- A flow's `swipe: { direction: DOWN }` always meant the finger.
- `scroll`, `scrollUntilVisible`, `smix scroll --direction`, the MCP tool
  `smix_scroll`, `App::scroll` and `App::scroll_screen`: the direction is
  which way to look for content. `down` brings what is below into view, and
  the finger moves up.

A directional swipe is the same gesture everywhere now, from 70% to 30% of
the screen along its axis. A flow's `swipe` made it in 26 too; `smix swipe`,
the MCP tool and the SDKs used XCUITest's own swipe on iOS, which travels
further and faster, so a list one of them moved a screenful moves less in 27. Use `scroll` to stop at an element.

### `role: textField` matches an iOS multi-line field

On iOS a `UITextView` or SwiftUI `TextEditor` (reported as `textView`) had no
role in 26, so `role: textField` matched only one-line fields. In 27 it has the
role `textField`, as Android's multi-line `EditText` already had. On a screen
with both kinds, a `role: textField` selector now matches both and the first
in tree order wins, and `assertNotVisible: {role: textField}` fails where only
a multi-line field is shown. Pick the field with `id:` or `index:`.

### A configuration file that cannot be read stops `smix run`

`smix run` reads `metroLog` in `.smix/config.yaml`, which nothing read
before. A file that is not YAML was taken as no file, its `switches` too,
and the run went on without them. It is refused before the run now (exit
2), also when nothing in it is about the Metro log:

```
error: smix run: <dir>/.smix/config.yaml: not valid YAML: <what the parser says, with the line>
```

With `--host` the sentence begins `error: --host:`.

An unknown key in `metroLog`, a value of another type and a pattern that
does not compile are refused the same way, each by its name.
`--metro-log-url -` is refused with `--parallel` and `--nodes`, and
`file://` with `--nodes` (exit 2); the flag was dropped without a word
there. With `--host`, `-` is refused when standard input is a file or a
terminal. Pipe the new lines in.

### A fill names the field it types into

In 26 a fill or clear could act on another field and still report success.
In 27 `smix fill`, the SDK's `fill` / `clear` and `inputText` with a target
fail as `ELEMENT_NOT_FOUND`, on both platforms, when no element on screen
matches the field they name, and nothing is typed or cleared. MCP
`smix_fill` does the same on the iOS simulators it drives; for Android use
the CLI. Name the field that is there, or tap it and type with
the scalar `inputText: "…"`. `--force-key-events` does not change which
field is looked for. On iOS, tap a hidden field and, while a keyboard is
up, type with the scalar `inputText: "…"`; on Android the scalar form
needs a focused field that takes text. Send `Input-Dispatch-Mode` as
`a11y` or `key-events` only (`InputDispatchMode::Auto` is gone, and both
runners answer an unknown value `400`).
On Android, for a field with an identifier or a label, the tap point and the
bounds used to check focus come from the same tree read that found the field;
a field with neither, even one that holds text, is looked for once more after
the tap, for its bounds; so is a target whose name two or more fields carry or
lie under, and one that is no field and holds none when another element has its
name. `--force-key-events` refuses
an `inputText` step with `method: setText`, and any text that is not plain
ASCII, with `400` and enters nothing; drop the flag in either case. A fill
that names a field may already have emptied it then, and the failure says
so.

On both platforms a fill that names a field is refused with
`ELEMENT_NOT_FOUND` when the runner does not see the keyboard focus in
the tapped element; it looks for up to 6 s (see the next section). On iOS that is
before any key. An Android
fill sends its clear as a request of its own first; when the refusal
comes at the typing, after that clear, the failure says what the clear
did to the field.
On Android, `fill`, `fill --set-text`, flow `inputText` and `setText`,
and `clear` now prefer an input field among the selector matches to a
heading or label with the same words.

`App::clear(selector)` now returns `Err` with code
`ELEMENT_NOT_FOUND` and deletes nothing when the runner does not see
the focus in the matched element for 6 s. Name the field
itself. On iOS,
clear also fails when the field still holds text after its 2 s read
bound.

Swift, Kotlin and TypeScript `fill` now throw `ELEMENT_NOT_FOUND` and
type nothing when the runner does not see the focus in the element they
tapped.
All three take optional `reads` and `secret`.

### A fill or clear needs the focus in its field

The runner sends keys only once it has seen the keyboard focus in the
field it tapped; when several fields share the name that was tapped, that
is the one at the place of the tap. When the focus is elsewhere, or no element holds it, the
fill or clear fails with `ELEMENT_NOT_FOUND` and no keys are sent in that
request. The runner looks for the focus in the tapped field for up to
6 s. An iOS fill first allows 2 s for any focus or keyboard to appear, and
stops there when neither does. The message says where the focus was, or that no element
held it. A step that passed in 26 can fail here. When several fields share
a name and the keyboard scrolls the screen, a fill chosen by `index` can be
refused: give each field an identifier of its own, and do not give a frame the
identifier of another field. A fill or clear that names a frame or a caption
whose identifier a field also carries is refused, with this version's runner,
when the tap does not put the focus in a field at that place: name the field
itself. Swift, Kotlin and
TypeScript `fill`, and their `inputText` given the id that was tapped, send only the
identifier: when the runner still sees several fields with it as the wait for
the focus ends, it refuses the request.

A fill or clear that names an element holding two or more text fields, such
as a form or a scroll view, is refused with `ELEMENT_NOT_FOUND` on both
platforms when the tap does not land in the field that has the focus, also
when one of those fields already had it, and nothing is typed. In 26 the
text went into whichever field held the focus. Name the field itself.

Swift, Kotlin and TypeScript `fill` also throw `ELEMENT_NOT_FOUND` before the
tap, with nothing typed, when, of what the selector matched, nothing with the
identifier it would send is or holds what smix reads as a text field, and
another element carries that identifier. When the runner sees two or more text
fields with it, the runner refuses instead. These fills passed in 26 and can be refused
now:

- A label, words or an index that match the frame of a field, when the field
  carries the frame's identifier too, or a field in another row does. Give the
  field an identifier that nothing else carries and fill by it.
- A label, words or an index that match a caption or an icon, when the field
  beside it, or what holds that field, carries the same identifier. Give the
  field an identifier of its own and fill by it.
- Any selector, the identifier included, when several elements carry the
  identifier and smix reads none of them as a text field: on Android an
  `AutoCompleteTextView` (a search box, a drop-down) that shares its
  identifier with a caption or an icon. Give that editor an identifier of its
  own and fill by it.

A fill by the field's own identifier works as before, also when a caption or a
frame carries it too, as long as smix matches the field; which element is
tapped has not changed, so the fill still fails when that tap does not put the
focus in the field. When smix matches only another element, one that does not
hold the field, the fill is refused: for example when the field's centre is off
the screen or under the keyboard and the caption's is not, or, on iOS, when a
button, link, cell or menu item beside the field carries its identifier.
Give the field an identifier of its own. Two rows with one label and one
identifier, filled by that label without an index, match the frame of the first
row and the field of the second, and the second row's field is the one written:
fill by an identifier of its own.

In TypeScript and Kotlin, a caller who passes a `resolver` of their own to
`Smix.launchApp` (or, in TypeScript, to `new App`) and calls `fill` now passes
a `fillResolver` too; without it `fill` throws and says so. In TypeScript
`loadNodeResolver()` returns one. Nothing else needs it.

Fix the step the way the message says: name the input field itself, or
wait for the screen to settle before the fill. On iOS, a field whose
focus the accessibility tree cannot report can be filled with
`--force-key-events` (`forceKeyEvents: true` on one step of a flow and in
`smix_fill`,
`with_force_key_events(true)` in Rust). The runner then looks once and,
when it does not see the focus in the field, sends 4 delete keys and the
text anyway. The result is not verified, and text the field already held
may remain: 4 delete keys do not empty a longer field. On Android the
flag does not change this. On iOS, a field that shows no focus can also
be tapped and then typed into by `inputText: "…"` with no selector, while
a keyboard is up: this types after what the field holds and clears
nothing. On Android, typing with no selector needs a focused field that
takes text too.

A limit 27.0.0 still has: when the fields of a list's rows share one
identifier, the text can go into another row's field and the step can still
pass. On iOS this happens when the app moves or reuses the rows between
smix's tap and its typing; on Android when the app gives the focused field
another row's data (a view reused in place), while a field the list moved to
another row is refused. Give each field an identifier of its own, or fill
once the list has stopped moving.

`inputText` into words found by OCR (`ocrText:`) or into an anchored place
(`anchored:`) is checked in the same way. smix taps it once and looks for it
once more; when that second look fails or finds nothing, the point that was
tapped is the one checked. The text is typed only when the focused field's
frame holds that place, on Android a focused field that takes text.
Otherwise the step fails with `ELEMENT_NOT_FOUND` and types nothing. Aim such
a step at the field itself, not at a label beside it. On iOS
`--force-key-events` sends the text even then, appended to whatever holds
the focus with nothing cleared, and the result is not verified. Otherwise
such a step now replaces the field's text, as one aimed at a named field
does: the field is emptied first, and the clear goes only where the text
would. To keep adding to what the field holds, tap the place, then use
the plain form `inputText: "text"`. `method: setText` at a place is Android
only, as it is at a field.

### Typing steps fail when the field reads other text

On iOS in 27, `inputText` (including `inputText: { secret: NAME }`)
and `pasteText` fail when the field settles on other text. The
`method: setText` option is Android-only and uses the
same read-back as typing. On Android the failure now has code
`ASSERTION_FAILED` and cause `app`. In 26 it had code `DRIVER_ERROR`
and cause `smix`. Use `reads:` for expected rewrites and
`readsSecret:` to name the variable holding an expected secret.

A typing step takes no `optional:` key. In 27 a mismatch in a
`runFlow` or `repeat` with `optional: true` skips that block on
both platforms and the block's result records what the field read.

### An iOS fill or clear empties a field with the caret inside its text

A tap on a long iOS field puts the caret where the tap lands, often inside the
text. Backward delete keys take only the text before the caret. 26.16.0 read
the field's length (or used the length it had counted from earlier fills),
sent that many backward delete keys plus four, and typed without reading the
field back: on such a field it could leave the text after the caret, type the
new text in front of it, and have `fill` answer `ok: true`; `clear` could leave
the same text and answer `ok: true` too. Earlier 27.0 builds read the field after the
clear and failed the step with `field_not_empty`, with the text before the
caret already deleted and nothing typed.

In 27.0 the runner reads the field again after the first clear. When the
step tapped a point (words read off the screen, an anchored place, a point,
or the centre of the field it names), and the field is still the one that
was cleared and still holds the focus, still holds text half a second later,
and is shorter than before the clear, the runner taps again at the same
place in the field, placed where the field is at that moment, and sends as
many backward delete keys as the field still holds plus four. The rest of
the text starts where the field starts after the first clear, so that tap
puts the caret further back in it, mostly at its end. The tap goes only
inside the field's frame, and it repeats while each clear leaves the field
shorter, until `clearBoundMs` has passed since the first clear. A field the
first clear empties gets the same keys as in 26. A field the first clear did
not shorten, and a step that tapped no point, is cleared once more with
backward delete keys only.

### An Android clear deletes by keys

Before typing, 26 emptied an Android field by setting its text to nothing.
In a View that makes the keyboard start its input again, and a keyboard whose
process had just started, and which the fill's own tap showed for the first
time, did so late: the app refused the first keys typed and the text landed
without them. On an API 36 emulator with Gboard it refused keys in 20 fills of
20, and in none of 26 when that keyboard had been shown before the tap.

In 27 the runner selects all the text with `Ctrl+A`, and when the field then
reads all of it selected, presses Delete. A Compose field is still cleared
by a set. So is a field whose text the keys did not select or delete, and
every field before Android 14 (API 34), where the runner cannot read past its
cached window list to see that the keys go to the field's window. The
result of a `fill` says which it was in `clearedBy`; the values are in the
[CLI guide](ai-guide/05-cli.md). What an app can notice:

- the selection changes before the text does. A listener of the selection
  (React Native's `onSelectionChange`) hears one more event
- key listeners, `onKeyPress` and a web page's `keydown` handlers hear
  `Ctrl+A` and Delete, and an app that has its own action on either runs it:
  a list that selects all its rows, a field of chips or a row of code boxes
  that removes or steps back
- text watchers hear a deletion, not a replacement by the empty text
- undo can bring the cleared text back
- when Delete did nothing and the field refuses the set as well, all its
  text stays selected, and the next text typed replaces it

For an app that this upsets, `smix fill --set-text`, or `method: setText` on
a flow's `inputText`, clears and writes without any key. A field that
refuses to have its text set then keeps it, and the fill fails; 26 pressed
delete keys there.

React Native fields and web inputs were not measured: whether the first keys
now land in them is not known. A Compose version whose nodes do not list
`androidx.compose.ui.semantics.id` in their extra data is cleared by keys.

`TypedRead` in Rust has `cleared_by()`, and the readings of the Swift,
Kotlin and TypeScript SDKs have `clearedBy`; Swift and Kotlin code that
builds a `TypedRead` itself passes it. `smix_runner_client`'s
`TypedAnswer` has the new field `cleared_by`, and `clear_text` and
`clear_text_in` take one more argument, `set_first`: `true` asks for a clear
that sends no key.

### Rust and binding calls return readings

`App::fill` returns `TypedRead`, and `App::fill_with` takes a
`&TypedAsk` to specify the expected value or declare a secret.
`Driver::fill_for` and `Driver::set_text` take `&TypedAsk` and return
`TypedRead`. `Driver::clear` and `App::clear` return `Cleared`.
Implementations of `AppLike` take the same typing options and return
the corresponding readings. `BindingDriver::input_text` takes the
ask and an optional tapped id. UniFFI's `input_text` and the Node
addon's `inputText` take `reads`, `secret` and the tapped id, and
return the typed reading.

Swift, Kotlin and TypeScript `fill` empty the field first and return the
reading. `fill` no longer accepts the focused selector and fails for an
element without an identifier.
`tap` and `fill` now throw `ELEMENT_NOT_FOUND` when the
element has no identifier or the runner did not tap it. To type where the
focus is, or after what a field holds, tap and call the new `inputText`:

| SDK | type after what the field holds |
|---|---|
| Swift | `try await app.tap(field); try await app.inputText("more")` |
| Kotlin | `app.tap(field); app.inputText("more")` |
| TypeScript | `await app.tap(field); await app.inputText('more')` |

### Android runner replies to `/input-text` use length keys

| 26.16.0 key | 27 |
|---|---|
| `text` (echoed input for a plain field) | removed. Use `typedLength` |
| `textLength` (masking fields only) | `typedLength`, present for either kind of field |
| `before` (text from a plain field) | `beforeLength` |
| `held` (text from a plain field) | `heldLength`. `heldText` is available on a mismatch or while the value is still changing, for a plain field with no `secret` |
| `lastRead` (text when the field left) | `lastReadLength` |
| `status: "text_did_not_land"` in a successful HTTP response | the same status plus `error: "text_did_not_land"` and the runner's mismatch verdict |

| Version pairing | What the host reports |
|---|---|
| 27 host and a 26.16 runner that reports success | `verified: false` with a warning once per command or run, and `before` and `after` are null. The warning gives the commands that replace the runner |
| 27 host and a 26.16 Android runner that reports `ok: false` with `status: "text_did_not_land"` | `DRIVER_ERROR` with cause `smix` and a hint with the commands that replace the runner. The host does not use the old text keys |
| Older host and a 27 runner | The host sends no tapped identity. It reports success when the runner verifies the fill or cannot judge it. A mismatch or a clear that leaves text fails with `DRIVER_ERROR` and cause `smix` |

### A tap under the keyboard touches nothing

On iOS the keyboard covers more than the element the tree calls the
keyboard: the row drawn above the keys (suggestions, the Passwords key)
takes touches too. In 26 a tap on a button between the keys and that row
touched it, the touch pressed a suggestion, and the tap answered
`verified: true` with nothing done in the app. In 27 `smix tap`, MCP
`smix_tap` and a flow's `tapOn` touch the part of the target above the
row when there is one; when every part that shows is under the keyboard
they touch nothing and fail with `NOT_VISIBLE` (exit 1), as for a target
under the keys. Put the keyboard away first (`hideKeyboard`, `smix
hide-keyboard`). A key or a suggestion is touched as before, and so is a
point (`tap point:…`, the SDK's `tap_at_coord`), wherever it falls.

### An Android press under a view drawn later touches nothing

In 26 the Android runner refused a tap at an element that a view of the
same window lies wholly over, while a double tap and a long press went in
and landed on that view. In 27 the tree carries each node's `drawingOrder`
and `takesTouches`, and both follow the tap: the touch goes to a part of the element that shows; when
there is none, smix aims again until the look runs out and then fails with
`NOT_VISIBLE` (exit 1), naming the view, with nothing touched. Only a view
that says it acts on a touch counts; one that lets touches through does
not, and neither does a layer that is the element itself by the rule that
judges where a press landed (the same id, else the same label, else both
unnamed in one place). With a runner older than 27, or an app whose probe
is, only the tap is refused, as before; the same goes for a View that
Compose hosts (`AndroidView`) in an app with the probe. Take away what covers the element
first, or press the view on top of it if that is what you meant.

The tap a fill makes is not refused. It goes to a part of the field that
shows, and to the field's centre, as in 26, when none does; whether the
field then has the focus decides the fill, as before. An app may lay a
layer over its field and pass the focus on.

### A tap by identifier waits for its element to become hittable

On iOS a tap by identifier is a flow's `tapOn` with `dispatch: xcui`, the
Swift and TypeScript SDKs' `tap` and `fill`, and the Rust SDK's
`tap_xcui`. In 26 the runner gave up at once when it found the element and
no touch reached it, for example a button still sliding in or covered until
an animation ends. The tap failed with `ELEMENT_NOT_FOUND` and the hint
asked to check the spelling of the id, though most of the timeout was left.
In 27 the runner looks again until the timeout. When the element is still
not hittable at the last look, nothing is touched and the tap fails with
`NOT_VISIBLE`: `tap_by_id: saw id="<id>", not hittable after <ms> ms`.
Code that caught `ELEMENT_NOT_FOUND` for this case catches `NOT_VISIBLE`.
The Swift and TypeScript SDKs throw `ExpectationFailure` with that code.
Through the bindings, `tapById` fails with code `NOT_VISIBLE` instead of
answering `false`. An element that is not there at all still fails with
`ELEMENT_NOT_FOUND`, and so does any failed tap through a runner older than
27, which does not say what it saw. On Android the runner still clicks a
node it finds through its accessibility action, whether or not something
is drawn over it.

In 27 a tap by identifier also has a limit past its timeout. The iOS
runner goes on for at most 14098 ms after the timeout, and the Android
runner for its own limit for the route; then it presses nothing, and the
answer says the time ran out (`timeRanOut: true`). On a loaded machine,
where every look is slow, this replaces a host that gave up waiting while
the runner might still press. What the tap fails with depends on what the
last look that was read saw:

| last look | CLI, flows and the Rust drivers | bindings and the Swift and TypeScript SDKs |
|---|---|---|
| saw the element | `NOT_VISIBLE`, `tap_by_id: saw id="<id>", nothing pressed: the time past the bound ran out after <ms> ms` | the same failure |
| found nothing (iOS) | `ELEMENT_NOT_FOUND`, `tap_by_id: element not found — id="<id>"; the time past the bound ran out after <ms> ms` | `tapById` answers `false`; the SDKs' `tap` and `fill` throw `ELEMENT_NOT_FOUND` as for any element not tapped |
| none was read (iOS) | `SCREEN_NOT_READ`, `tap_by_id: could not tell whether id="<id>" is there, nothing pressed: the time past the bound ran out after <ms> ms before a look was read` | the same failure; `tapById` throws it rather than answer `false` |

The hint of each says to give the tap a longer timeout. A tap that fails
this way on a loaded machine passes with a longer timeout, or once the
machine is less loaded. The Kotlin SDK's `tap` and `fill` throw the
session's failure as they do for `NOT_VISIBLE`.

### `setOrientation` on a physical device is refused

In 26 `smix sim orientation` refused a physical device and the flow step
`setOrientation` did not: it was sent to the phone's runner. In 27 both
refuse, on a physical iPhone or iPad and on a physical Android device,
before anything is sent. The step fails with `DRIVER_ERROR` (exit 3) and
cause `flow`, and says `<device> cannot do this: <why>` and `Instead: <what
to do>`, the words the command prints. The turn goes through the runner and
smix has not checked one on a physical device. `when: { platform: … }`
does not tell a phone from a simulator, so in a flow that runs on both put
the step under a condition the caller decides, or turn the phone by hand
before the run:

```yaml
- runFlow:
    when:
      true: ${VIRTUAL == 'yes'}
    commands:
      - setOrientation: LANDSCAPE_LEFT
```

Run it with `--env VIRTUAL=yes` on simulators and emulators and without it on
a phone: a variable nobody set does not meet the condition, and the run says
so in a warning. In Rust, `App::set_orientation` returns the same failure.

### An odd number of launch arguments is refused on Android

`launchApp: { arguments: … }` and `smix sim launch … -- …` give an Android
app its arguments as string extras of the intent, a name and then its value.
An odd one at the end was dropped and the app started without it; now the
step or command fails, naming it, before the app is stopped or cleared. Give
it a value:

```yaml
- launchApp:
    arguments: ["verbose", "true"]
```

A name or value with a space, a quote or a `$` was also split or expanded by
the device's shell. The string arrives as it is now, so quotes added to get a space through become part of
the value; take them out. iOS is unchanged.

### `sendPush` on a physical Android device is refused

In 26 `smix sim push` refused a physical Android device and the flow step
`sendPush` did not: it sent the app the broadcast `dev.smix.PUSH` through
adb. In 27 both refuse, in the same words, before anything is sent; the
step fails with `DRIVER_ERROR` (exit 3) and cause `flow`. That broadcast is
no push from a service: a handset takes those from Google's, and smix has
no credentials for it. Instead, one of:

- send a real push through the app's own service from the host, before or
  beside the run
- open what the notification would open, with `openLink` and the app's deep
  link
- send that broadcast yourself, the values quoted for the device's shell:
  `adb -s <SERIAL> shell "am broadcast -a dev.smix.PUSH -p <PACKAGE> --es
  title '<TITLE>' --es body '<BODY>' --es data '<JSON>'"`. `data` holds the
  payload's keys other than `aps` as a JSON object, `{}` where it has none

An emulator is sent the broadcast as before. In Rust, `App::send_push` and
`AndroidDeviceControl::send_push` return the same failure.

### A `sim` command a device cannot take says why

In 26 most of the `smix sim` commands that do not reach a kind of device
answered `<device> is <kind>, and this command has no path to it.` and
`It works on: <kinds>.` In 27 every one of them answers `<device> cannot do
this: <why>` followed by `Instead: <what to do>`. The exit code (1) and
`cause: "flow"` are unchanged. A script that matched the 26 sentence has to
match the new one. `erase`, `delete`, `repair`, `exec`, `keychain-reset`
and `clear-data` on a phone that was not opted in still ask for the opt-in
first.

A reference nobody registered that is no simulator or emulator of this
machine, such as the serial of a phone, was refused by `sim reverse`,
`wake`, `stay-awake`, `frontmost`, `navigation`, `split` and `log` as if it
were an iOS Simulator. In 27 these print the sentence `smix sim resolve
--device <ref>` prints for it, as the other `sim` commands do. `sim delete`
still says first that smix did not make the device.

In Rust:

| 26 | 27 |
|---|---|
| `Availability::RefusedByName { why, instead }` | `Availability::RefusedByName { rule, why, instead }`; `rule` is a `RefusalRule`. Match with `..` where the rule is not read |
| `availability("send_push", DeviceKind::Emulator)` is a refusal | it is `Works`: the app's receiver takes the broadcast, as it did in 26 |

### A verb a device's system cannot do says one sentence

A `drag` on an Apple TV passed in 26: the runner sent a touch to a device
with no touch screen and answered that it went in. In 27 it is refused with
`DRIVER_ERROR` and cause `flow`, as a swipe there is. Use the arrow keys of
the remote (`pressKey: arrowDown`), which move the focus.

The other verbs one system cannot do were refused in 26 too, each in words
of its own. In 27 the sentence is the platform table's. The language
bindings offer none of these verbs:

| Step | Refused on | 26 said | 27 says |
|---|---|---|---|
| `rotateCrown` | iPhone, iPad, Apple TV, Android | `rotateCrown: an iPhone or iPad has no Digital Crown; …`, `rotateCrown: an Apple TV has …`, `rotateCrown: this device has …` | `rotateCrown is refused here: only an Apple Watch or an Apple Vision Pro has a Digital Crown, …` |
| `hoverOn`, `hoverAway` and the other mouse steps | iPhone, iPad, Apple TV, Apple Watch | `IosDriver::mouse: … is Android-only; …` | `a mouse pointer is moved on Android only: …` |
| `setWindowSize`, `smix window-size` | the same | `IosDriver::set_window_size: … is Android-only (a desktop window); …` | `an app's window is resized on Android only (a desktop window): …` |
| `takeScreenshot` with `window: true` | the same | `IosDriver::window_bounds: a screenshot of an app's own window is Android-only (a desktop window); …` | `a screenshot of an app's own window is Android-only (a desktop window): …` |
| `inputText` with `method: setText` | the same | `IosDriver::set_text: …` | `a field's text is set without the keyboard on Android only: …` |
| `ocrText` | Apple Watch | the runner's sentence | `text is not read from the pixels on an Apple Watch: watchOS has no text recognition` |

The hint says what to do instead, and where the runner refused, its own
words follow in the hint. The exit code and the code `DRIVER_ERROR` are
unchanged. The cause is `flow` for all of them; for `ocrText` on a watch it
was `unknown`.

In Rust, `smix_sdk::device_control::verb_availability(verb, os)` answers
which system refuses a verb and with which sentence. An implementor of `Driver` writes
`double_tap_at_norm_coord`, `long_press_at_norm_coord`, `drag`, `mouse`,
`set_window_size`, `window_bounds` and `press_key_combo` itself; they had a
default that refused.

### `setOrientation` on an iPhone or iPad reads the orientation back

In 26 the flow step `setOrientation` on an iPhone or iPad simulator that
does not fold set the device's orientation, waited 0.2 s and passed without
reading anything. In 27 the runner reads the orientation back for up to 3 s, and
a step whose device reported another orientation fails with
`ASSERTION_FAILED` (exit 1) and cause `device`, the message naming the
orientation reported. In Rust, `App::set_orientation` returns that
failure with `read` holding the orientation reported, and
`App::last_read` says what the turn read. `smix sim orientation` answers the same turn with
exit 0 and `verified: false`, the orientation reported in
`after.orientation` (a result that passes prints no cause). The
read is of the device's orientation, the value the runner has just set,
not of the app's layout: a flow against an app that only lays out
portrait passes as before. A flow that needs the app to have turned
asserts on something the turned layout shows.

`HttpRunnerClient::set_orientation` is gone. Call
`HttpRunnerClient::turn_answer` on an iOS runner, which returns the
orientation reported as `TurnAnswer::ReadOtherwise` in place of a
`Refused` error, or `HttpRunnerClient::turn` on an Android runner.

Some turns that failed in 26 now pass, because nothing that can be judged
was read: a foldable simulator whose facing was still changing when the
wait ended, or whose screens could not be read after the turn, and an
Android turn whose display rotation the runner did not read. An iPhone or
iPad runner answer that holds a single reading of another orientation
passes the same way, since one reading cannot tell a turn still under way
from one that did not happen. In Rust, `App::last_read` gives each of these
as `ReadOutcome::Unread`, the reason in `why`.

The iOS runner's `/set-orientation` answer gains `orientation` and
`read`; a host reads `read` as optional. In Rust,
`smix_runner_client::RunnerTransportError::Refused` has a second field,
`saw: Option<String>`, the orientation reported for a turn; code that
builds the variant adds `saw: None`, and a pattern that names its fields
adds `saw` or `..`.

### A text search can find elements a View draws itself

Once an Android app is rebuilt with the 27 probe, the bars of a chart and
the parts of a system control such as `NumberPicker` are in the tree a flow
reads, when the View describes them to accessibility (Android 14 and later).
A `text:`, `label:` or `role:` selector that matched one element can match
one of these as well, and an `assertNotVisible` can find one. Name the
element with `id:`, or narrow the selector. An app that keeps its older
probe reads as before.

A View whose provider throws while the probe asks it now fails the probe's
read of the whole screen (`the probe could not read the tree: …`), where 26
did not ask it; smix then reads that screen from the accessibility tree,
until the provider is fixed.

In Rust, `smix_runner_wire::TapAtCoordResult` has a new field, `several`: for
each View that draws more than one element at the tapped point itself, those
elements, as `DrawnElement`. A struct literal adds `several: Vec::new()` or
ends in `..Default::default()`.

### A text search on Android can find a control by its state

In 27 an element that is not a text field carries its `stateDescription` as
`value`, as an iOS switch carries its own, and `text:` matches `value`. A
switch says `On` or `Off`, a custom control what its app set. So `text: "On"`
can match an element it did not match in 26, and `assertNotVisible: "On"` can
fail on one. Name the element by `id:`, or narrow the selector with `role:`
or a spatial modifier.

A Compose text field in an app that carries the probe now has the role
`textField`, as every `EditText` has, so `role: textField` can match a field
it passed by in 26. Pick the field with `id:` or `index:`. Its `rawType` is
`android.widget.EditText`, where 26 said `Other`.

A `fill` finds that field as well. A name that a caption and a Compose field
share goes to the field, and the name of a container goes to the one field in
it. What counts is a field with the role `textField`, `secureTextField` or
`searchField`, and a Compose field that the probe read with a role of its own,
as a drop-down has. A native `AutoCompleteTextView` does not count, as in 26,
nor, without the probe, a Compose field with a drop-down's role. With two or
more fields in the container, name the field itself: 26 tapped the `EditText`
beside a Compose field that the probe read, and 27 taps the container and
leaves the choice to the app. When the text then goes into one of them the fill passes with a `warning`
that names it; when it goes into none the failure names them all.

- `smix authoring diff-tree` reports drift against a baseline saved with 26.
  Save the baseline again with 27.
- `smix authoring suggest` can offer a state as a `text:` selector; take the
  `id:` one.
- With `--give-up-when-still-ms`, a control whose state changes keeps the
  screen from counting as still.

An app that carries the probe has to be rebuilt with the 27 probe for its
states to be read.

### A popup pressed on Android must stay gone

`system-popup-action` on an emulator or an Android phone answers
`verified: true` only once the popup has been read gone at every look for
0.5 s; a popup that an app puts back at once answers `verified: false`,
`why` naming the read that found it gone and the one that found it listed
again. A verified press therefore takes at least 0.5 s longer than in 26.

### A result read at one look says `readOnce`

A `--json` result whose `verified: true` came from a read made once, of a
state the device can undo after it (a keyboard a field brings back, an app
something starts again), carries `readOnce: true` beside `verified`. A
reader that lists a result's fields expects it there; one that reads
`verified` alone is unchanged. On Android, `hide-keyboard` right after a
tap on a field is one to read again: the keyboard was up at the first read
after the answer in every such round. The CLI guide's table names each
such read and what was seen to undo it.

### A launch fails when its stop reads the app still running

In 26 the stop `launchApp` makes before it starts the app (also with
`clearState`, `clearKeychain` or an environment) was not read back. In 27,
on a simulator, an emulator or an Android phone, an app that still has a
process after that stop, such as one the system starts again, fails the
step with `ASSERTION_FAILED`, cause `device` and `read: true`, the message
naming the process; the start is not made. A stop that could not be read
goes on and says so in a warning.

On a physical iPhone or iPad 26 stopped no app: `killApp` was refused, and
`stopApp` and the stop `launchApp` makes passed without stopping anything. In
27 the runner stops the app its session was opened for, and one it then reads
as running fails the step with `ASSERTION_FAILED`, its `read` naming the state
(`runningForeground`, ...). `killApp` and `stopApp` of another app are refused
by name; `launchApp` of another app starts it without stopping it first and
says so in a warning.

### An optional block does not skip a launch, a stop or a turn that did not take

In 26 `launchApp`, `stopApp`, `killApp` on a simulator or an Android device,
and `setOrientation` on an iPhone or iPad simulator that does not fold, passed
without reading back what they did. In 27 a reading that differs fails the step with `ASSERTION_FAILED`, and an
`optional: true` around it does not skip that: the run fails. This block
passed in 26 when the app was running again after the stop, and fails in 27:

```yaml
- runFlow:
    optional: true
    commands:
      - stopApp
```

A `setEnvironment` setting read back as another value, and an Android turn
that did not take, failed such a block in 26 too; only the code changed, from
`DRIVER_ERROR` to `ASSERTION_FAILED`.

`TAP_MISSED` and a typing step whose field reads other text carry `read`
too; an optional block still skips them.

### A name that was never set is undefined, not an error, in a condition

In 26 a `${…}` that met a name nobody set, `output.missing` or a bare
`NAME`, failed the step with `DRIVER_ERROR` and `undefined variable`. In 27
the name reads as undefined, as in maestro:

| flow | 26 | 27 |
|---|---|---|
| `when: { true: "${output.x == 'yes'}" }` | the flow stops | the block is skipped |
| `repeat: { while: "${output.x}" }` | the flow stops | no pass runs |
| `repeat: { while: "${output.stat != 'done'}" }`, the name misspelt | the flow stops before the first pass | runs all its `times`, or without them fails after 1000 passes, naming `output.stat` |
| `assertTrue: ${output.x == 'yes'}` | `DRIVER_ERROR` | `ASSERTION_FAILED` with cause `flow`, naming `output.x` |
| the same `assertTrue` inside an `optional: true` block | the run stops | the block is skipped and the run goes on |
| `assertTrue: ${output.x != ''}` | `DRIVER_ERROR` | passes, with a warning |
| `inputText: ${NAME \|\| 'guest'}` | `DRIVER_ERROR` | types `guest` |
| `inputText: ${NAME}` | `DRIVER_ERROR` | the same |

A text that comes to undefined still fails the step by the name, so nothing
types the letters `undefined`; `.contains()` of such a name does too. The
exit code of a step that fails is 3 in every row.

A misspelt name in a condition no longer stops the flow. The step says it
instead: ``step 2, runFlow.when.true: `output.x` was never set, so it reads
as undefined``. That line is on stderr when the step ends, for a `repeat`
after its last pass, and in the `warnings` of `--json`, whether the run passes
or fails. A flow that counted on the stop, or on `!=` failing for a name nobody set,
has to look for that line. The guide says how each operator reads such a
name, under `assertTrue`.

### Clearing an iOS app's data takes its preferences too

`smix sim clear-data`, `clearState`, `clearAppData` and `clearUserDefaults`
left an app's old preferences in the simulator, and its next start read them
again. Now they go. A flow that relied on one staying behind, for example a
finished onboarding or a stored login after `clearState`, starts without it:
set that state in the flow.

### An absence is judged only on a screen that holds the app

On Android an absence check (`assertNotVisible`, `extendedWaitUntil: {
notVisible }`, `neverVisible`, `stays`, `when:` and `while:` with
`visible` or `notVisible`, `until: { notVisible }`, `smix wait-for
--absent`, the MCP absence tools and the SDKs' `toHaveCount(0)`) no
longer passes, or takes or skips a branch, on a tree that has no window of
the app, or an application window the runner could not read. `smix find`,
the MCP `smix_find` and the Rust SDK's `App::find`, `find_one`, `find_all`
and `find_norm_coord` can now fail with `SCREEN_NOT_READ` where they
answered not found (`false`, `None`, an empty list): a look at such a tree
is made again for up to 3 s. `App::assert_enabled` fails with
`SCREEN_NOT_READ` there rather than `ELEMENT_NOT_FOUND`. A
look that read the app answers at once, as before. It looks
again, and fails with the new code `SCREEN_NOT_READ` (`cause: device`)
when its last look did not read the app (`neverVisible` and `stays`:
when none did). A script that branches on failure codes adds
it; Swift `ExpectationFailure.Code.screenNotRead`, Kotlin
`FailureCode.SCREEN_NOT_READ` and TypeScript `'SCREEN_NOT_READ'` are new
members of the code sets.

`smix wait-for --absent --json` carries `applicationWindows` and
`unreadLooks` on a pass and `unreadLooks` on a failure, `smix tree --json` carries `applicationWindows`
beside `source`, and `smix tree` may begin with a `# no application
window is in this tree: …` line, before the other notes. The MCP
`smix_describe` answer may carry `unread` as its first field. The Android
runner's `/tree` root gains `unreadableApplicationWindows`.

### `sim screenshot --window` cuts to the app's window

In 26 only a flow could cut the picture to an app's desktop window
(`takeScreenshot: { window: true }`). `smix sim screenshot --device
<DEVICE> --window <out.png>` does the same from the command line, with
`--app <package>` for an app other than the one in front. It needs the
Android runner up; a script that photographed the display and cut the
window out itself can drop that step. The picture is of the main display,
cut where the window sits: a window in front of the named one is in it
too. A window on another display is refused, here and in a flow, where 26
cut the same place out of the main display.

## Exit codes

In 27 an exit code means one thing, whichever command exits with it. A
script that branches on a code needs these changes:

| What happened | Command | 26 | 27 |
|---|---|---|---|
| the scope is held by somebody else, `--wait` not given | `smix lease acquire` | 75 | 7 |
| `--wait --max-wait-ms` ran out | `smix lease acquire` | 75 | 7 |
| a device in a scope somebody else holds, or in a `--require-holder` scope nobody holds | every command that acts on a device | 3 | 7 |
| the command starts, stops, erases or creates a device outside smix | `smix guard lifecycle` | 3 | 7 |
| the scope is held or waited for | `smix lease scope <name> --remove` | 3 | 7 |
| a live session holds the device | `smix lease claim` | 3 | 7 |
| the holder does not hold the scope | `smix lease renew` | 3 | 1 |
| a value typed for a kind of device it cannot apply to, refused before anything is sent: a permission only the other platform has, or one a simulator cannot be told | `smix sim permission` | 1 (0 on Android, which sent nothing) | 2 |
| the same, for `--cold` or `--unlock-pin` on a simulator (a phone is refused for `sim boot` itself, 1 in both) | `smix sim boot` | 1 | 2 |
| the same, for `--window` on a simulator, which 26 took, did nothing with and booted | `smix sim boot` | 0 | 2 |
| the same, for `--child-env` on anything but a simulator, `--reclaim` on an Android phone, `--reboot` on an emulator | `smix sim launch`, `smix sim terminate`, `smix sim locale` | 1 | 2 |
| the same, for `--signal` on a simulator or an Android phone | `smix sim terminate` | 1 | 2 |
| the same, for a setting the device's platform does not have, or a value only the other platform takes | `smix sim settings`, `smix sim accessibility`, `smix sim locale` | 1 | 2 |
| the same, for `--runner-project` or `--supervise` with `--platform android` | `smix runner up` | 1 | 2 |
| the same, for `--avd` with a `--kind` other than `emulator` | `smix sim register` | 1 | 2 |
| which device the command acts on could not be read while a scope exists | every command that acts on a device | 3 | 1 |
| the flow is YAML that does not parse, or has an unknown key, verb or value | `smix run`, `smix run --check` | 2 | 4 |
| a `runFlow` cycle | `smix run` | 2 or 5 | 4 |
| a direction a step does not know | `smix run`, `smix run --check` | 2 or 4 | 4 |
| the flow file, or a file it names, could not be read | `smix run`, `smix run --check` | 2 or 5 | 1 |
| a file a step writes could not be written | `smix run` | 5 | 1 |
| no runner answered on the runner port the command resolved | `tap`, `find`, `wait-for`, `fill`, `press-key`, `scroll`, `swipe`, `drag`, `long-press`, `pinch`, `hover`, `rotate-crown`, `window-size`, `hide-keyboard`, `tree`, `describe`, `system-popups`, `system-popup-action`, `sim orientation`, `sim notification tap`, `sim screenshot` of a phone or of a desktop window, `authoring` | 1 | 6 |
| a runner that had answered took the request and closed or reset the connection without answering it: it stopped mid-request | the commands in the row above; `smix run` in a step, or bringing the app to the front before the first step; `smix run` reaching the runner or opening its session | 1; 3 for `smix run` in a step or bringing the app to the front; 6 for `smix run` reaching the runner or opening its session | 6 |
| a runner that had answered refused the connection at every try, with its `/health` not answering healthy (2xx) within a second: it is gone (`runner died mid-session`) | the commands in the no-runner row; `smix run` reaching the runner or opening its session; `smix run` in a step, or bringing the app to the front before the first step | 1; 6 for `smix run` reaching the runner or opening its session (no change); 3 for `smix run` in a step or bringing the app to the front | 6 |
| the runner port reaches another device than the one named | `smix run` | 6 | 1 |
| the runner answered and could not open a session (a runner too old for this CLI) | `smix run` | 6 | 1 |
| the app is not installed | `smix sim push` | 4 | 1 |
| the app may not show notifications | `smix sim push` | 5 | 1 |
| the payload is not one the platform takes, or could not be read | `smix sim push` | 6 | 1 |
| the trees differ | `smix authoring diff-tree` | 2 | 1 |
| no selector matched what was typed | `smix authoring suggest` | 1 | 0 (`--json`: `ok: true`, `suggestions: []`; the line on stderr is kept) |
| a flow could not be read, migrated or written | `smix migrate` | 2 or 3 | 1 |
| the devices left behind could not be reclaimed | `smix cleanup --orphans` | 2 | 1 |
| whether a device left behind is running could not be read (simctl or adb could not list) | `smix cleanup --orphans` | 0 | 1 |
| `--team` given for a simulator, an emulator or an Android phone | `smix runner up` | 0 (the team was dropped) | 2 |
| stdout could not be written for a reason other than a reader that stopped reading (a full disk, `/dev/full`): a panic in 26, `error: stdout could not be written: <the system's words>` on stderr in 27 | every command | 101 | 1 |

The whole set, with the codes that did not change:

| Code | 26 | 27 |
|---|---|---|
| 0 | success | success |
| 1 | general failure; also `authoring suggest` that found nothing | the command ran and did not do what was asked |
| 2 | usage error; also a flow that did not parse, a difference found by `authoring diff-tree`, a failure of `migrate` or `cleanup --orphans` | usage error only: the command line was refused before anything ran |
| 3 | a flow step failed at runtime; also a refusal by a held lease scope, by `guard lifecycle`, by `lease renew`, `lease scope --remove` and `lease claim` | a flow step failed at runtime (`smix run`) |
| 4 | `smix run`: a direction a step does not know; `smix sim push`: the app is not installed | the flow file is invalid, in any way (`smix run` and `run --check`) |
| 5 | `smix run`: a `runFlow` cycle or file IO; `smix sim push`: the app may not show notifications | not used |
| 6 | `smix run`: no runner answered, the runner port reaches another device, or the runner could not open a session; `smix sim push`: the payload was refused | no runner answered on the runner port the command resolved, from the commands that do their work through a runner |
| 7 | another live session holds the device | somebody else holds the device, the lease scope it is in, or a run the command would end |
| 75 | `smix lease acquire`: the scope is held | not used |
| 130 | `smix run` ended by SIGINT | the same, and any command under `--host` stopped by SIGINT, which gave 143, or 255 when the ssh at the same terminal ended first |
| 143 | `smix run` ended by SIGTERM; a command under `--host` stopped by any signal | `smix run` ended by SIGTERM; a command under `--host` stopped by SIGTERM or SIGHUP |
| 255 | `--host` or `run --nodes`: ssh could not reach the machine; also `--host` stopped with Ctrl-C when ssh ended first | `--host` or `run --nodes`: ssh could not reach the machine |

`smix lease owner`, which answered in codes 0, 3 and 4, is gone: `smix
status --device <DEVICE>` exits 0 and answers in its `owner` field (see
"Commands merged, renamed and removed"). `smix lease status` exits as it did.

`smix diagnostic dump` lists each attempt of the flows `smix run` ran, with
an `errorClass` (`runner.recentFlows[].attempts[].errorClass` under
`--json`). The classes follow the codes above:

| `errorClass` | 26 | 27 |
|---|---|---|
| `EXPECTATION_FAILURE` | exit 3 | exit 3 from a step that ran and failed; a run stopped before its first step is `PREPARE_FAILED` |
| `PREPARE_FAILED` | not written: such a run was `EXPECTATION_FAILURE` | the device could not be made ready before the first step (animations could not be turned off, the app could not be brought to the front); the run's exit code is unchanged, except a runner that hung up on bringing the app to the front: exit 6, `RUNNER_UNREACHABLE` |
| `PARSE_ERROR` | exit 2: YAML that does not parse | exit 4: the flow file is invalid, in any way |
| `UNKNOWN_VERB` | exit 4 | not written: it is `PARSE_ERROR` |
| `FLOW_IO_ERROR` | exit 5: a `runFlow` cycle or file IO | exit 1, and only a file that could not be read or written |
| `OPT_IN_REFUSED` | not written | exit 1: the physical device's opt-in was taken back, or could no longer be read, between two flows of one command, and the next flow needs it |
| `REGISTRY_UNREADABLE` | not written | exit 1, `cause: host`: the device registry could no longer be read when a flow of the command began, and the device is neither an `emulator-*` serial nor a UDID `simctl` lists; nothing was sent to it |
| `SIMCTL_UNANSWERED` | not written | exit 1, `cause: host`: `simctl` had to say whether the device is a simulator (the registry could not be read, or does not hold the device and the flow needs a phone's opt-in) and could not be asked; nothing was sent to it |
| `RUNNER_REFUSED` | not written | exit 1: the runner port reaches another device, or the runner answered and did not let the run start (a `/health` that is not 2xx, a session it did not open) |
| `RUNNER_UNREACHABLE` | exit 6, the two refusals above included | exit 6: no runner answered, or a runner that had answered took a request and hung up without answering it, or refused the connection with its `/health` not answering healthy (2xx) within a second, before the first step or in a step (a step's failure was `EXPECTATION_FAILURE`) |
| `SIGNAL` | exit 130, 143 | unchanged |
| `EXIT_<n>` | any other code | any other code |

`status` (`ok`, `error`, `interrupted`) is unchanged.

`smix sim push` exits 1 for every refusal. A script that branched on 4, 5
or 6 runs it with `--json` and reads the failure's `cause` and `code`:
`app` / `APP_NOT_RUNNING` for an app that is not installed, `device` for
one that may not show notifications, `flow` for a payload the platform does
not take (`host` when the payload file could not be read). The sentence on
stderr is as it was.

Commands that do their work through a runner exit 6 when none answered on
the port they resolved, as `smix run` always has; 26 exited 1. Commands
that start, stop or probe a runner keep their own answers, as in 26:
`doctor`, `diagnostic dump`, `down`, `capsule up`, `capsule down`, `runner
cycle`, `runner supervise`, `runner up`, `runner down`, `runner forward`. A script that treated 1
from `tap` or `tree` as "start the runner and try again" tests for 6
instead: `smix tap …; [ $? -eq 6 ] && smix runner up --device <DEVICE> --app <BUNDLE>`
(with `--platform android` for an Android device that is not registered).
1 now means a runner answered and the command still did not do what was
asked. That includes a runner that answered its `/health` check with a
status that is not 2xx: the message is `runner /health returned status
<status>: <body>` and `cause` is `smix`.

What counts as "no runner answered" is decided by what the command read
from the port, never by the words of a message. Nothing listening is 6.
A port that takes the connection and closes it without the command ever
having read an answer from it is 6 as well; for an action that is not sent
twice the message ends `the request was sent once and not sent again`,
and exit 6 does not show that the action did not happen. A runner that
answered anything, its `/health` included, and then took a request and
closed or reset the connection without answering it is 6 as well: it
stopped mid-request, and the action may have happened. `smix run` exits
6 for it in a step and in bringing the app to the front before the first
step, where 26 exited 3, and while reaching the runner or opening its
session, as 26 did. A wait this side gave up on is not that one, and
stays 1. A runner that answered and then refused the connection at every
try, with its `/health` not answering healthy (2xx) within a second, is gone and is 6 with `cause: host`:
the message says `runner died mid-session`. Every command other than
`smix run` exited 1 for it in 26. `smix run` exits 6 for it while
reaching the runner or opening its session, as 26 did, and in a step and
in bringing the app to the front before the first step, where 26 exited
3. A connection refused at every try while `/health` still answers healthy is a
runner that is there and refused the request: never 6, `cause: host`.
In every command, a step whose connection the runner refused or reset
after it had answered, or which found it gone (`runner died
mid-session`), says `cause: host`. For the library crates: `RunnerTransportError::the_runner_reset_the_connection` is
new, and `smix_driver::transport_cause` returns `Cause::Host` for
`RunnerDied` and for a `FetchFailed` or `SentWithoutAnswer` whose
connection was reset. A read the runner took and did not answer within
any of its tries is the new `NoAnswerWithin`, for which
`transport_cause` returns `Cause::Host`: such reads were `cause: smix`
and are now `cause: host`, exit 1, with the message `the runner took the
<route> request and did not answer within <N> s (<k> tries of <m> s)`.

`sim accessibility`, `sim settings`, `sim notification list` and `sim
launch` ask a runner only when this machine records one for the device, and
finish without one that does not answer: they exit by their own outcome,
never 6. What was not read is said as `the runner recorded on port <port>
could not be reached, so <what> was not read`, printed by the read forms and, with
`--json`, in `notRead` (`notRead.app`, `notRead["hardware-keyboard"]`,
`notRead.where`); a change is `verified: false` and its `why` carries the sentence.

`smix run` exits 6 only when no runner answered. A harness that read 6
from `smix run` as "the runner is too old" or "the port is another
device's" now gets 1 for both, and reads `cause` and the message: `cause`
is `host` for each, the message of the first names the runner's version
and this CLI's and says `smix runner install --force`, the message of the
second names the device the port reaches and the one the command named.
Starting a runner on 6 is now always the right answer to 6.

A harness that stops a batch on 7 now also stops when a lease scope is
held by somebody else; in 26 that was one failed flow. The plugin's hook
reads both 7 and 3 from `smix guard lifecycle` as a refusal, so a plugin
updated before the binary keeps refusing.

## MCP tools that change something

The twelve MCP tools that change the device, the app or the session
(`smix_tap`, `smix_tap_then_screenshot`, `smix_long_press`, `smix_fill`,
`smix_scroll`, `smix_swipe`, `smix_drag`, `smix_press_key`, `smix_use`,
`smix_release`, `smix_launch_app`, `smix_stop_app`) add one last line to
their text, `verified: true` or `verified: false — <why>`, and carry
`{ "ok": true, "verified": …, "why": … }` as the structured result. A
client that matched the whole text of a result matches its first lines
instead. `smix_tap` and `smix_tap_then_screenshot` said `not verified:
<why>` on their own line in 26; the same reason is now in the `verified:
false — <why>` line and in `why`. A `smix_release` with nothing bound
still succeeds with `nothing was bound` and is `verified: false`: nothing
was done, so nothing was read. `smix_press_key` is verified by the focused
element being another one after the key, where the runner reports the
keyboard state, and back by the runner seeing the title or the screen
change after it; it takes a combination such as `shift+tab`.

A reading that differs from what was asked is an error on these tools,
JSON-RPC code -32603, whose `data` holds `ok: false`, `cause`,
`readOutcome: "differs"`, `verb` (the tool), `read` and `why`;
`smix_fill`'s `data` has `code`, `before` and `after` in place of `why`.
Read `data.read`, not the message. This covers `smix_launch_app` whose read
list lacks the app, `smix_stop_app` whose app is listed at the last two
reads, `smix_use` whose runner port refuses the connection, and
`smix_release` whose runner still answers `/health`; a client that took
these for `verified: false` results handles the error. A stop whose last
two reads differ answers `verified: false` with `lastReads`. A tap whose
hit check `SMIX_TAP_HIT_MISMATCH=warn` accepts stays a result, with
`read` and `allowedBy`.

`smix_devices` listed simulators, each of which `smix_use` took. It now lists
Android emulators and registered devices too: read `usable` and `kind` of each
row before its `udid`, which is `null` for a registered emulator that is not
up. A list that could not be read was an error; the call now succeeds with the
devices it could read, and a second text says which list is missing.

A `smix_release` whose runner did not stop left nothing bound in 26. The device
now stays bound: call `smix_release` again.

A session with no command for `SMIX_MCP_IDLE_RELEASE` stopped the runner of its
device whatever had been done with it. A device `SMIX_UDID` named that no tool
has driven since is now only unbound, and its runner goes on: stop it with
`smix runner down`.

In 26 only `smix_use` asked whether the device was in a scope of `smix lease
acquire`. Every tool that drives the bound device now does, on iOS as on
Android, and is refused while somebody else holds the scope, while nobody holds
one declared with `--require-holder`, and while the scope cannot be read. This
also meets a server whose device `SMIX_UDID` named, and one whose device came
into somebody's scope after `smix_use`. `smix_release` on such a device, and
the server once the device is idle, leave its runner running where 26 stopped
it: they unbind the device and give the server's lease back, and `smix_release`
answers `verified: false`. To drive the devices of a scope you hold, set
`SMIX_LEASE_HOLDER=<holder>` in the server's `env`, with the name given to
`smix lease acquire --holder`.

Eight MCP selector tools now honour a caller's `timeoutMs`.
`smix_find` refuses it by name and tells callers to use
`smix_assert_visible` to wait. See [the lookup table](ai-guide/11-mcp.md#target-lookup-with-timeoutms)
for where to put the field and each default. The new `smix_double_tap`
takes it too. `smix_assert_not_visible`
now waits up to 5 s for the element to leave and succeeds on the first
look if it is already absent. Use `timeoutMs: 0` for the old single
look. A fallback-chain tap shares one 5 s default wait, and the result
or error carries `chainHit`.

Four tools are new: `smix_hide_keyboard`, `smix_double_tap`,
`smix_open_url` and `smix_clear_app_data`. A client that ran `smix
hide-keyboard`, `smix sim openurl` or `smix sim clear-data` beside the server
can call them instead. `smix_clear_app_data` starts the app again after it,
and on a phone it is refused until the phone's owner has allowed it with `smix
sim allow-destructive`. [The MCP
guide](ai-guide/11-mcp.md#what-is-deliberately-absent) lists what is still a
command.

## Rust SDK methods now take a target lookup duration

Pass a final `look_for: Duration` argument to these `smix_sdk::App`
methods. `smix_sdk::TargetLook::usual()` gives the usual 5 s target
lookup. `Duration::ZERO` makes a single look, including when preserving
the old single-look absence check.

| Method | Arguments after `&self` |
|---|---|
| `tap` | `selector, look_for` |
| `tap_then_capture` | `selector, look_for` |
| `tap_by_text_ocr` | `text, locales, look_for` |
| `long_press` | `selector, duration, look_for` |
| `fill` | `selector, text, look_for` |
| `locate` | `target, look_for` |
| `drag_between` | `from, to, hold_ms, duration_ms, release_ms, look_for` |
| `assert_visible` | `selector, look_for` |
| `assert_not_visible` | `selector, look_for` |
| `double_tap` | `selector, look_for` |
| `tap_burst` | `selector, times, interval_ms, hold_ms, look_for` |
| `tap_with_mode` | `selector, mode, look_for` |
| `long_press_capturing` | `selector, duration, look_for` |
| `clear` | `selector, look_for` |
| `set_text` | `selector, text, look_for` |
| `swipe_from` | `direction, from, look_for` |
| `copy_text_from` | `selector, look_for` |

An absence assertion succeeds at the first look where the target is
absent. The issued-action ledger omits taps and fills that failed
because their named target was never found. It also omits a fill or
`set_text` of a named field, or at a place, when the target was refused
before or by the touch (not found, gone, hidden, covered, missed, or a
point that could not be placed in the space the screen is read in), when
the keyboard focus was not in it, when the driver cannot do what was
asked, such as `set_text` on iOS, and when no runner was on the port. A
failure that carries a reading, and any other failure, stays listed. One
that names `focused` is always listed.

## Swift, Kotlin and TypeScript target lookup

The existing tap timeout now controls how long the SDK looks for a
target. Fill gains an optional timeout. All three SDKs default to 5 s
and treat zero as one look. Calls that omit the timeout still compile.

| SDK | Tap | Fill |
|---|---|---|
| Swift | `app.tap(selector, timeout: .seconds(2))` | `app.fill(selector, value, timeout: .seconds(2))` |
| Kotlin | `app.tap(selector, timeout = 2.seconds)` | `app.fill(selector, value, timeout = 2.seconds)` |
| TypeScript | `app.tap(selector, { timeoutMs: 2000 })` | `app.fill(selector, value, { timeoutMs: 2000 })` |

### Tapping by identifier through a session or a driver

A tap by identifier now says how long the runner looks for the element.
Zero looks once. Code that calls `App.tap` or `App.fill` needs no change:
they pass what is left of their timeout.

| 26 | 27 |
|---|---|
| Rust `HttpRunnerClient::tap(selector, mode, include)` | `tap_within(selector, mode, include, look_bound)` |
| Rust `HttpRunnerClient::tap_by_id(id)` → `bool` | `tap_by_id_within(id, look_bound)`, and read `.ok` of its answer |
| Rust `BindingDriver::tap_by_id(id)` | `tap_by_id(id, look_for)` |
| Swift `session.tapById(id: id, cancel: nil)` | `session.tapById(id: id, lookBoundMs: 2000, cancel: nil)` |
| Kotlin `session.tapById(id)` | `session.tapById(id, 2.seconds)`; a negative bound is refused |
| TypeScript `driver.tapById(id)` on a `NodeDriver` or `SmixNodeDriver` | `driver.tapById(id, 2000)`; a bound that is not a whole number of milliseconds from zero up is refused |

A bound longer than the runner lets one request run, about eight minutes,
is refused before anything is sent.

## Maestro steps in Rust

The 61 named-field variants of `smix_adapter_maestro::Step` now each wrap a
public argument struct. Import that struct from the crate root. For example,
in 26 the constructor was `Step::TapAtPoint { nx: 0.25, ny: 0.75 }`. In 27
the constructor and corresponding pattern are:

```rust
use smix_adapter_maestro::{Step, TapAtPointArgs};

fn main() {
    let step = Step::TapAtPoint(TapAtPointArgs { nx: 0.25, ny: 0.75 });
    match step {
        Step::TapAtPoint(TapAtPointArgs { nx, ny }) => assert_eq!((nx, ny), (0.25, 0.75)),
        _ => panic!("unexpected Step"),
    }
}
```

`RunStepReport` has a fourth variant, `Set(Vec<SettingReadBack>)`, which a
`setEnvironment` step returns in place of `Ok`; a `match` over the enum
needs an arm for it. `StepTiming` has `read_back` for the same list.

To match any payload, use `Step::TapAtPoint(..)`. When matching
`Step::TakeScreenshot(TakeScreenshotArgs { path, .. })`, keep the wildcard
because the argument struct is non-exhaustive. Existing unit variants and
variants that already had tuple payloads keep their Rust syntax. Flow authors
can continue using their existing YAML and serialized steps.

## Rust: a phone's consent

`smix_sdk::App` asks for a physical device's opt-in before anything that takes
data away or changes the owner's state, whatever `DeviceControl` it was built
with. An `App` on a phone that nobody opted in gets
`FailureCode::DriverError` with `cause: flow`, before the app is stopped:
`uninstall`, `launch_fresh`, `launch_app_with_options`, `clear_app_data`,
`clear_user_defaults`, `set_clipboard`, `set_location` and the rest. 26 asked
only for the owner's state, and only where the CLI had wrapped the control.

- `UserStateGuard::new(inner, device, opted_in)` is `UserStateGuard::new(inner)`
  and reads the device registry at each action. A `bool` could not be taken
  back during a run. A caller that keeps its consent elsewhere passes how to
  read it: `UserStateGuard::reading(inner, |device| Consent::Given)`; the
  closure is called for every action that asks. Give the guard to
  `App::with_device_control` and the app uses that reading.
- A type that implements `DeviceControl` adds `fn is_physical(&self, udid:
  &str) -> bool`. `allows`, which asks for the consent, is provided.
- `App::may(action)` asks without doing; `App::reset_app_data_at(url)` opens
  the URL an app wipes itself on, and asks first.
- A type that implements `smix_adapter_maestro::AppLike` adds `async fn
  reset_app_data_at(&self, url: &str)`, which a `resetAppData` step calls. One
  that cannot reach a physical device returns `self.open_url(url).await`; one
  that can asks for the opt-in first, as `App::reset_app_data_at` does.
- `DeviceControlError` gains `OptInMissing` and `OptInUnread`. The refusal of
  a change to the owner's state was `NonZeroExit` with `cause: unknown`, and is
  `OptInMissing` with `cause: flow`.

A control used with neither an `App` nor a guard is not asked about: it carries
out what it is told.

## Rust implementations of `Driver`

A type that implements `smix_driver::Driver` renames its `tap` to `tap_for`
and takes a third argument, `look_for: Duration`, how long to look for the
element; `tap` is provided and passes `TargetLook::usual()`. A caller of
`smix_sdk::tap_then_capture_with` passes the same bound as its third
argument.

Implement `long_press_for(selector, duration, include, look_for)` and
`fill_for(selector, text, include, clear_first, look_for)` in place of
`long_press` and `fill`. The trait provides the old caller methods
with `TargetLook::usual()`. `double_tap`, `tap_burst`, `tap_with_mode`,
`set_text` and `clear` take `look_for: Duration` as their last argument,
and a caller passes `TargetLook::usual()` for the bound they used before.
`Driver` implementors must add `fill_at`. `AppLike` implementors must add
`fill_at` and `set_text_at`. `PlaceTap::Make` asks for the tap; a
caller that tapped the place itself passes
`PlaceTap::made(platform).await`. `Driver::fill_at` takes `clear_first`;
the place forms of a flow and of `App` always pass `true`.

Use
`smix_driver::locate_for(places, target, look_for)` in place of
`smix_driver::locate`. For drag, both ends share one lookup, and the
centre of the visible part of a clipped tree element is used.

## Rust: absence

`smix_driver::Driver` has a provided method `look(selector)`, which answers
`smix_driver::absence::Look`; `wait_for_not_visible` waits through
`smix_driver::absence::wait`, the one place that decides an element is
gone. `AppLike` has the provided methods `look` and `absent`. New fields,
each `None` where there is nothing to say:
`smix_screen::A11yNode::unreadable_application_windows`,
`smix_screen::A11yNode::window_frame`,
`ScreenFacts::application_windows`, `ScreenDescription::unread`,
`ExpectationFailure::unread_looks`. A struct literal of any of them adds
the field. `smix_error::FailureCode::ScreenNotRead` is a new variant; a
`match` over `FailureCode` adds an arm. `smix_screen::reading_of` and
`unread_note` say whether a tree read the app.

The FFI and napi bindings export `screen_unread(tree_json)`
(`screenUnread`): `null` when the tree read the app, else the sentence
saying what it did not read. A TypeScript `App` built by hand, or
launched with its own `resolver` and `labelsResolver`, may pass it as
`screenReading` (the seventh constructor argument; the one
`loadNodeResolver()` returns). Without it the `@goliapkg/smix-node` addon
is loaded on the first `toHaveCount(0)`, and that count fails where the
addon has no build for the platform; nothing else loads the addon.

## Rust: what an MCP session is bound to

`smix_mcp::resolve_use` and `smix_mcp::session::resolve_use_on` return a
`Target` in place of `(String, u16)`: read `.id` and `.port` where the code
read `.0` and `.1`. `Target::kind` and the new field `Bound::kind` are the
device's `smix_simctl::registry::DeviceKind`, so a struct literal of `Bound`
names it. `SessionState::from_env` takes that `Target`, or `None` for a
session with nothing bound, in place of a UDID and a port.

`smix_mcp::tap_report::read_once` takes the platform the app drives as its
last argument: `app.driver().platform()`.

`smix_mcp::read_back::ReadBack::of_release` takes a `smix_mcp::Released` in
place of `smix_capsule::runner::Stopped`: `Released::Apple(stopped)` for an
iOS runner, `Released::Android` for an Android one.

## Rust clients that check the identity of a runner

Callers constructing an HTTP runner client directly can import
`OwnerProbe` from `smix_target::port_owner`. Pass the platform's check
to the client when constructing it. The check runs on the first request.

```rust
use smix_runner_client::HttpRunnerClient;
use smix_target::port_owner::OwnerProbe;

fn client(port: u16, device: String) -> HttpRunnerClient {
    HttpRunnerClient::new(port)
        .with_port_owner_check(Some(device), OwnerProbe::Android.checker())
}
```

For the iOS runner, use `OwnerProbe::Ios.checker()`. Consumers that call
`App::connect_to_runner_lazy` continue to use the existing SDK entry point.

When handling a refused request, replace a match on
`RunnerTransportError::WrongDevice { reason }` with
`RunnerTransportError::Preflight { source }`. With the platform checker,
`source.downcast_ref::<smix_target::TargetError>()` gives the target diagnosis.
`PortOwner` includes the requested device, the port and the ownership
observations. A custom check can supply its own shared error type. The
transport caches a refusal for subsequent requests on the same client.

In `TargetError::PortUnreadable`, the former text field `why` becomes
`source: PortReadError`. Match `Lease` for a ledger read failure or
`Process` for the recorded PID, port and process-table failure. Displaying
the error still gives the device, ledger path and recovery advice.

## Rust errors of the iOS runner bring-up

`smix_capsule::runner::up`, `up_on`, `up_on_with`, `cycle`, `cycle_with`,
`supervise` and `resolve_runner_project` return error enums
(`UpError`, `CycleError`, `SuperviseError`, `ProjectMissing`) where they
returned `String`, and so does `BringUpAttempter::attempt`
(`AttemptError`): an implementation of the trait changes its return type,
and returns `Attempt::Up { runner }`, the `smix_lease::ProcIdentity` of the
`xcodebuild` it started. `up_on_with`, `up_on` and `bring_up::bring_up` give
that process back, or `None` when they started none, where they returned `()`;
`bring_up` gives `None` for an Android runner.
`error.to_string()` gives the sentence the `String` held. A `match` on
`AlreadyServing::Refuse { message }` adds `..` or reads the new `by`
field. `BringUpError::Fenced` and `BringUpError::Runner` hold
`device_fence::Fence` and `UpError` where they held a `String`.
`BringUpError`, `AttemptError` and `CycleError` have a variant
`Left { error, left }`: a failure after the step booted a simulator,
recorded a runner or stopped the runner it was replacing. A `match`
reads `error` for the failure itself; `left` (`smix_capsule::left::Left`)
says what stays on the device. A `match` on `UpError::GaveUp { message }`
or `AfterTimeout::GiveUp { message }` adds `..` or reads the new `waited`
field (`StillWaiting::ForTheServer`: the runner's server never answered;
`StillWaiting::ForTheSession { gap }`: it answered and the app session
never bound). A `match` on `SuperviseError::Storm { cycles, window }`
adds `..` or reads the new `trigger` field (`CycleTrigger::Health` or
`CycleTrigger::XcodebuildLog { line }`). `ServedBy::ThisUnusable` is
matched as `ServedBy::ThisUnusable { .. }` or with its `probe`
(`SessionProbe::Gone` or `SessionProbe::Silent`); `ServedBy` is no longer
`Copy`, so a value used twice is cloned. A port recorded for another device is
`UpError::PortRecordedForAnother { port, device, what, pid, message }` when
no runner was started and `AttemptError::PortRecordedForAnother` when the other
was recorded during the start; `cycle_device` cycles a device's own runner and
ends in `CycleError::PortShared` or `CycleError::DeviceNotRecorded` when it
cannot. `supervise_device` watches a device's own runner, and a `match` on
`SuperviseError` adds `DeviceNotRecorded`, `MovedPort` and
`Replaced`.

## Rust errors of the Android runner bring-up

`smix_capsule::runner_android::up` and `up_with_options` return
`AndroidUpError` where they returned `String`, and
`BringUpError::Android` holds an `AndroidUpError`. `error.to_string()`
gives the sentence the `String` held. A failure after the
instrumentation was started is `AndroidUpError::TakenBack { error, back }`:
`error` is the failure, `back` what the bring-up took back, and the
`Display` is the failure's sentence followed by the one for `back`.
The other variants carry their step's own type, each new and matched
exhaustively: `Apk` holds an `ApkError` (`Build` holds a `BuildError`),
`App` holds a `smix_capsule::app_unsettled::AppUnsettled`, `Start` holds a
`StartError`, and `NoApp`'s screen reads with `no_app_screen` as a `NoAppScreen`.
`runner_view_is_current` returns `ViewBehind` where it returned
`String`. `AndroidUpError::Ended` and `NotHealthy` carry
`because: EndedBecause`, with `EndedBecause::Unrecognised` when the
instrumentation's log names no cause smix knows and
`EndedBecause::Unread(String)` when the log could not be read (the
system's words). `EndedBecause` is `Clone` and not `Copy`, and
`EndedBecause::says(&self)` returns `Option<String>` (`None` for
`Unrecognised`; for `Unread`, "The instrumentation's log could not be
read: <words>."). `StartError::NotRecorded(String)` is three variants:
`Exited { port, because, tail, abandoned }` when the instrumentation
ended before it could be recorded (its log read as for `Ended`),
`Unwritable { error, abandoned }` when the device ledger could not be
written (`error` is `Unwritable::NoPlace(String)` or
`Unwritable::Ledger(smix_lease::store::LeaseError)`), and
`Unreadable { error, abandoned }` when the process table did not answer
(`smix_lease::procinfo::ProcUnreadable`); `abandoned` (`Abandoned`:
`pid`, `host`, `device`) says how it was stopped on the host and on the
device. `to_string()` of the last two gives the words `NotRecorded` held;
an `Exited` gives the `Ended` sentence for the same log followed by
"Its process ended before it could be recorded in the device ledger",
and with `--json` its `cause` is the one `Ended` gives for that log
where it was `"host"`. In `smix_adb`, `packages::install_test_apk`,
`forwarding::install` and `start_launcher_activity` return
`InstallError`, `ForwardError` and `LaunchError` where they returned
`String`, each `NotRun` when adb did not run and `Refused` when it ended
in failure; `to_string()` gives the same words. With `--json`, a failed
`runner up` on Android says whose failure it is in `cause` where it said
`"unknown"`; a script that read `"unknown"` there reads the cause. It
stays `"unknown"` for an instrumentation that ended, or whose server
never answered `/health` in time, when its log names no cause smix
recognises or could not be read.

## Errors of the native bindings

The Swift and Kotlin SDKs' `DriveError.Transport` (Kotlin
`DriveException.Transport`) has three new fields after `detail`: `code`, the
failure code the CLI gives the same error (`DRIVER_ERROR`,
`ELEMENT_NOT_FOUND`, …, or none for a key name or swipe direction refused
before any request); `whose`, the CLI's `cause` (`smix`, `app`, `server`,
`host`, `device`, `flow` or `unknown`); and `hint`. A Swift
`case let .Transport(detail)` becomes
`case let .Transport(detail, code, whose, hint)`, or binds only what it reads.
`detail` holds the words it held in 26.

The napi addon `@goliapkg/smix-node` rejects with an `Error` whose `message`
is unchanged and which has `code`, `cause` and `hint` properties (`code` and
`hint` are `null` where there is none). Read `err.cause` where code matched
words in `err.message`.

In Rust, `smix_ffi::driving::DriveError` converts from
`smix_driver::binding::BindingFailure` and no longer from
`RunnerTransportError`; `BindingDriver::told(result)` gives the
`BindingFailure` of a runner error.
`smix_runner_client::RunnerTransportError::variant()`, which names the
variant, is new and hidden from the docs; it is for tests, not code to rely on.

## Rust: which session drives a runner

`smix_capsule::runner_view::Session` says which `xcodebuild` test session
drives a runner: `NotFound`, `Pid(pid)`, or `Unclear(Unclear { pids, why })`
when sessions that may drive it were found and it cannot be told that one
does. `Listener::session` and `Seen::ProcessOnly`'s `session` hold it where
`session_pid: Option<u32>` was, and `Seen::Both`'s `live_session` where
`live_session_pid` was: `Some(pid)` is `Pid(pid)`, `None` is `NotFound`.
`smix_capsule::runner::decide_unrecorded` takes `Vec<Session>` where it took
`Vec<u32>`, and `Unrecorded` has a variant more, `Unclear(Unclear)`, for
sessions no teardown may choose between.

`smix_capsule::holder_gate::DownError::Refused(String)` is now
`DownError::Refused { device, why }`. The `device` is the iOS simulator UDID
or Android emulator serial, or `None` when the command could not identify
the device. Match `DownError::Refused { why, .. }` to read the old message.
Use `DownError::refused(device, why)` to construct a refusal from an optional
`&str`. Replace conversion from `AndroidDownError` via `Into<DownError>`
with `error.for_device(serial)`. The refusal ends the rest of the plan for
that device. Any problems from earlier steps appear before the refusal.

`smix_lease::holder::HolderUnreadable::device` is a `holder::UnreadDevice`
where it was a `String`: `Id(id)`, or `BehindPort { port, ledger }` for a holder
looked up by a port. `"<id>".into()` makes the first, and its `Display` is the
text the `String` held.

## Rust errors of a close

`smix_capsule::reconcile::Outcome::Failed(String)` is now
`Outcome::Failed(CloseFailure)`. A `match` binds the `CloseFailure` and
reads its variant (`ProcessUnread`, `RecordingNotInterrupted`,
`RecordingIgnoredInterrupt`, `RunnerLauncherUnread`, `RunnerNotStopped`,
`SupervisorNotKilled`, `ForwardNotSignalled`, `ForwardIgnoredTerm`,
`Shutdown`, `NewerRow`, `SettingsStillListed`, `SettingsNotRestored`,
`ReverseNotRemoved`, `EmulatorNotStopped`, `AndroidRunnerUnread`,
`AndroidRunnerNotStopped`); `why.to_string()` gives the sentence the
`String` held. `Outcome::line()` returns a `String` where it returned
`&str`, and `Outcome` no longer derives `Clone`, `PartialEq` or `Eq`.

`smix_lease::CleanupExecutor::execute(&self, actions)` is now
`execute(&self, device_id, actions)`, and `smix_capsule::reconcile::execute`
takes the same `&str` first: the device whose ledger the actions come from. An
implementation of the trait adds the parameter; one that stops a runner stops
the one recorded for that device, since the port in the action may be another
device's by then.

The errors these variants wrap are typed too. `SettingsNotRestored` holds
`Vec<smix_target::environment::NotPutBack>` where it held `Vec<String>`,
`ReverseNotRemoved` holds `smix_adb::forwarding::ReverseError` and
`EmulatorNotStopped` holds `smix_adb::shutdown::StopError`, each where it
held a `String`. The functions behind them changed the same way:

| function | returned | returns |
|---|---|---|
| `smix_adb::shutdown::stop_if_listed` | `Result<Stop, String>` | `Result<Stop, StopError>` |
| `smix_adb::forwarding::remove_reverse` | `Result<ReverseRemoval, String>` | `Result<ReverseRemoval, ReverseError>` |
| `smix_target::environment::restore` | `Vec<String>` | `Vec<NotPutBack>` |

`StopError` is `NoAdb`, `NotListed { serial, why: InventoryError }`,
`KillNotRun`, `KillRefused { serial, stderr }`,
`NotListedAfterKill { serial, why }` or `StillListed { serial }`;
`InventoryError` is `NotRun`, `Exited { status, stderr }`, `NotText` or
`Unread(AdbError)`. `ReverseError` is `NoAdb`,
`NotRun { serial, device_port, error }` or
`Refused { serial, device_port, stderr }`. `NotPutBack` has `setting`,
`before` and `why: PutFailure`; `PutFailure` is `NoCommand`,
`Step(StepFailure)`, `ReadsBack { setting, value, now }` or
`NotReadBack { setting, value, why: ReadFailure }`; `ReadFailure` is
`NoCommand`, `Step(StepFailure)` or `Unparsed(Unparsed)`; `StepFailure` is
`NoAdb`, `NotStarted { args, error }` or `Answered { args, stdout, stderr }`;
`Unparsed` is `Answer { setting, answer }` or `NetworkSetElsewhere`.
`to_string()` on each gives the sentence the `String` held, and `cause()`
on `NotPutBack`, `PutFailure`, `ReadFailure` and `StepFailure` gives the
`smix_error::Cause` `smix cleanup` and `smix run` print for it.
`environment::run`, `current`, `parse`, `set_and_read` and `put` keep
their `String` errors.

A run whose settings could not be put back when it ended said
`cause: "host"` for each; it now says the cause above, the one `cleanup`
gives the same setting. A script that read `"host"` there reads
`"device"`, `"smix"` or `"unknown"` too.

## Rust: what the Android launcher lookup read

`smix_adb::Launcher`, `smix_adb::UnlockError` and
`smix_capsule::AppUnsettled` have new variants, so a `match` that names every
one needs an arm for `Launcher::LockUnread`, `UnlockError::CredentialUnread`,
`UnlockError::StillUnlocking` and `AppUnsettled::LockUnread`: the device's
user is not unlocked yet, and the device did not say whether a credential is
set or was still unlocking the user when the wait ended.

`smix_adb::Launcher::Missing` and `Launcher::NotInstalled` now carry the
readings of the package queries (`Vec<Reading>`); a match on them binds or
ignores the value (`Launcher::Missing(_)`). `DeviceControlError::NoLauncher`
has a new field `readings: String` and `DeviceControlError::AppNotInstalled`
a new field `readings: Option<String>`, `None` on iOS;
`smix_capsule::AppUnsettled::NotInstalled` a new field
`readings: Option<String>`. Code that builds these variants sets the field;
a pattern that names every field adds it or ends with `..`.

## Rust errors of the simulator list

`smix_simctl::devices::list_blocking` and `runtime_for_device` return
`DeviceControlError::ListExited { subcommand, code, stderr }` when
`xcrun simctl list devices` exits non-zero, where they returned
`Malformed { subcommand, detail }` with the same words in `detail`. A
`match` that read `Malformed` for both reads `ListExited` for the exit;
`to_string()` gives the same sentence. `code` is `None` when a signal
ended simctl. With `--json`, `cleanup --orphans` whose list of running
simulators could not be read says `"unknown"` for the exit and `"smix"`
for an answer that is not the list, where it said `"unknown"` for both;
`sim settings hardware-keyboard=… --json` says `"unknown"` for the exit,
where it said `"smix"`.

## Rust: the destructive opt-in

`MergedRegistry::consent(device_ref)` is the one reader of the opt-in. It answers
`Consent::Allowed`, `Consent::Refused(Refusal)` or `Consent::Unregistered`; the
last is no permission, and a caller goes on only with a device simctl or adb
itself lists as virtual. `MergedRegistry::of_machine(path)` reads one registry and
nothing else.

- `RegisteredSim::destructive_opt_in` is a `RowOptIn`, one row's own record, which
  cannot be read as an answer. Write `Default::default()` where you wrote `false`;
  `SimRegistry::register` records no opt-in it is handed, and a row for a phone the
  registry has takes the phone's answer.
- `MergedRegistry` has private fields. Build it with `open_all`, `open_books`,
  `of_machine` or `default()`.
- `MigrationReport` has `opt_ins_left` and `refusals_left`; `narrowed` names
  simulators and emulators only.
- `smix_lease::may_destroy` and `DeviceClass::destructive_opt_in` are gone.
  `DestructiveRefused::on(device)` builds the refusal.
- `RegistryError` has `StillAllowed`.

## Rust errors of a push

`smix_sdk::android_fcm::PushRefused::Device(String)` is gone. A `match`
on it reads `NoReceiver(String)` (the app declares no receiver for the FCM
broadcast), `Stopped(String)` (the app was force-stopped), `NoRoot(String)`
(the device gives no root shell), `Adb { error, hint }` (a failed adb
call, with `smix_adb::AdbError`) and `Simctl(DeviceControlError)` (a
failed simctl call). `error.to_string()` gives the sentence the `String`
held. `PushRefused` no longer derives `Clone`, `PartialEq` or `Eq`.

## Rust: where OCR read a text

`find_text_by_ocr` of `HttpRunnerClient` and of `Driver`, and
`App::find_by_text_ocr`, return `OcrRead` in place of `Option<OcrFrame>`:
`Absent`, `At(frame)` or `Several(frames)`. `is_seen()` answers what
`is_some()` did; `smix_driver::ocr::one_place` gives the one place or the
`AMBIGUOUS` failure. A type that implements `Driver` returns
`option.into()`.

## Rust: a device that has not finished starting

`AdbError::Starting` and `DeviceControlError::ServiceNotUp` are new: a shell
command that exited because a system service every booted device has was not
found. In 26 both were a `NonZeroExit` with the shell's words. The command
did nothing (of several joined with `&&`, those before the one that failed
were carried out), and its failure's cause is `device`.

## Rust access to simctl

`App::simctl()` returns `Option<&SimctlClient>`. Use `if let Some(simctl) = app.simctl()`
for Apple simulator operations. On Android and on physical Apple devices the
accessor returns `None`. Use `app.device()` for shared device operations.

`SimctlClient::lock` returns `DeviceControlError::LockButton { source }`
when the lock button could not be pressed; `source` is the
`smix_simctl::keyboard::KeyboardError`. In 26 it was a `NonZeroExit` whose
`stderr` held that error's sentence. `Leased::start_recording` returns
`DeviceControlError::RecordingNotInLedger { why, pid, stopped }` when the
recorder could not be written into the device's ledger, where 26 returned a
`NonZeroExit`. Both print the words the `NonZeroExit` printed; code that
matched `NonZeroExit` for these two failures matches the new variants.

`SimctlClient::delete_app_defaults` is gone: it deleted the preferences under
the bundle's name, where a simulator keeps none of an installed app's.
`clear_app_sandbox` deletes them, and `app_prefs_remain` asks afterwards
whether the simulator still has any.

## Rust errors that describe a screen

SDK users can continue importing `ExpectationFailure`, `FailureInit`,
`FailureCode` and `build_suggestions` from `smix_sdk`. If you imported the
structured failure directly from `smix_error`, import `ExpectationFailure`,
`FailureInit` and `build_suggestions` from `smix_selector_resolver::failure`
and add the matching `smix-selector-resolver` dependency. `FailureCode`,
`False`, text masking and string similarity remain in `smix_error`.

Every failure now carries `cause`, the word for whose failure it is, and
`FailureInit` has no `Default`. Replace `..Default::default()` with
`..FailureInit::caused_by(cause)`, where `cause` is a `smix_error::Cause`;
`code.usual_cause()` is the cause a code usually has. A reader that
deserializes failure JSON into `ExpectationFailure` needs the `cause` key
to be there; JSON written by smix 26 does not have it.

`A11yNode` has two more fields: `drawing_order: Option<u32>` and
`takes_touches: Option<bool>`, `None` from a reader that does not say.
Code that writes the struct out in full adds both. A `match` on
`smix_host_coord_resolver::Covering` needs an arm for `Element(node)`, an
element of the same window drawn over the target.

## Rust authoring errors

`smix_authoring_ir::RecorderErrorReason` has a sixth variant,
`SerializeFailed` (wire string `"serialize-failed"`). A `match` over the
reasons needs an arm for it. The maestro generator returns it when the YAML
writer fails; that failure was `MalformedAction` before.

`smix_authoring_propose::AmendError` has a new variant, `EmitFlow(EmitError)`.
`propose_and_amend` returns it when the flow's own steps cannot be written
back as maestro YAML, before the local `claude` is asked. `Emit` now means
only that the amended steps could not be written.

## Rust telemetry readers and writers

Use `smix_store::telemetry` in place of `smix_simctl` when importing
`recent_subprocesses`, `recent_flow_attempts`, `reset_app_data_counters_snapshot`,
their record types, or the corresponding writers and path setters.
For example, `smix_store::telemetry::recent_flow_attempts()` returns
the stored flow attempts, including records written by the previous version.

## Device environment settings in Rust

Import `Adb`, `commands`, `current`, `put`, `restore` and `run` from
`smix_target::environment` when executing device settings operations. Their
arguments and results are unchanged. `set_and_read` sets a value and
answers a `ReadBack { verified, why }` where `put` fails. Ledger consumers continue to import
`EnvChange`, `record`, `recorded`, `with_change` and `forget` from
`smix_lease::environment`. Existing environment records remain readable.

## Lease scopes and the device fence in Rust

`smix_lease::scope::ScopeDir`'s `update`, `update_declared`, `remove`,
`names` and `peek`, and `scope::valid_name`, return
`Result<_, smix_lease::scope::ScopeError>`. Match `BadName`, `Undeclared`
or `Absent` for a scope name that is not one or names no scope, `Io`,
`Malformed` or `Unsettled` for a scope file of the machine, `Unwritable`
for a scope that did not turn into text. Code that kept the `String` calls
`.to_string()`: the words are the same. `smix_capsule::device_fence::check`
returns `Result<(), smix_capsule::device_fence::Refused>`, which converts
into the `String` it returned before.

`smix_lease::owners::runner_bundle_prefix`'s `path`, `record`, `recorded`
and `forget` return `Result<_, PrefixError>` in place of a `String`; code
that kept the `String` calls `.to_string()`, the words are the same.
`smix_adb::AdbClient`'s four `start_emulator*` functions fail with
`smix_adb::EmulatorStartError` (`NotAConsoleSerial`, `NoSdk`, `Spawn`) in
place of `AdbError`. `smix_simctl::keyboard::KeyboardError::Refused` is
split into `NotSet`, `NoClient`, `NoKeyMessage` and `NoLockMessage`; match
the four where `Refused` was matched.

## The device budget in Rust and in `sim budget --json`

`smix_capsule::budget::RoomError` has two variants more, `BadAvdHomeOnly`
(`SMIX_DEVICE_BUDGET_AVD_HOME_ONLY` set to a value other than `0` or `1`)
and `NoAvdHome` (set to `1` while neither `ANDROID_AVD_HOME` nor `HOME` is
set); a `match` over `RoomError` adds the two. To learn which emulators the
count left out, call `smix_capsule::budget::weighed` in place of `running`:
it returns `smix_capsule::budget::Weighed`, whose `running` is what
`running` returns and whose `avd_home_only` is
`Option<smix_capsule::budget::AvdHomeOnly>`: `home`, the AVD home counted
by, and `not_counted`, a list of `smix_capsule::budget::NotCounted`
(`serial`, `avd`). `smix sim budget --json`, with or without `--device`,
prints three fields more: `avdHomeOnly` (`true` or `false`), `avdHome`
(`null` when the variable is not in effect) and `notCounted` (a list of
`serial` and `avd`, empty when the variable is not in effect).

An emulator started under a wrapper that carries its command line
(`sh -c 'qemu-system… -avd phone …; …'`, `caffeinate …`) was weighed twice in
26 and is weighed once in 27. A budget raised with `SMIX_DEVICE_BUDGET_GIB`
to make room for the second can go back. A script of your own that stands in
for an emulator counts only when its first argument, the program name, is
`qemu-system…` (`exec -a`).

## Flow files: a key smix does not read stops the flow

Until 27 a flow could carry keys the parser walked past: a maestro header
key, an option written on a verb that does not take it, a value given to a
verb that takes none. The flow ran and the key did nothing. In 27 every key
is read, refused by name with what to write instead, or refused as unknown
with the keys that are read there, and the flow stops before its first step.
`smix migrate <file>` prints each key it finds that the parser refuses by
name, with the parser's sentence, then parses the flow it wrote and prints
the parser's first complaint if there is one — so run it over your flows
first; the full table of what each verb reads is in the
[YAML reference](ai-guide/02-yaml-reference.md#every-key-a-flow-file-takes).

What was accepted and ignored, and is refused now:

| Where | Was ignored | Write instead |
|---|---|---|
| header | every key except `appId`, `app`, `steps` — `name`, `tags`, `env`, `onFlowStart`, `onFlowComplete`, `jsEngine`, `ext` are refused by name | `smix run --env NAME=value` for `env`; put hook steps first / last in the step list; drop the rest |
| any selector | `focused`, `pattern`, `recognition_level`, `timeout`, `requireOnScreen` | drop the key; to wait, `extendedWaitUntil: { visible: <selector>, timeout: <ms> }` |
| any selector | `locales` without `ocrText`; `name` without `role` | `locales` goes beside `ocrText`, `name` beside `role` |
| any selector | `ocrText`, `localizedText`, `fallback` or `anchored` beside `id` / `label` / `text` / `role` or beside each other (the first was read, the rest dropped); a `role` beside `id` / `label` / `text` (dropped) | a way of finding stands alone — to try one and then another write `fallback: [ { id: … }, { ocrText: … } ]`; `role` beside a name is read now and narrows the match |
| any selector | both spellings of one key (`nth` and `index`, `anchored` and `anchorRelative`, `localizedText` and `localized_text`); any key beside `fallback` or `anchored` | keep one spelling; put modifiers on the selectors inside |
| any key | a value of the wrong type, which used to read as the default: `clearState: "yes"`, `nth: one`, `first: "1"`, `timeoutMs: soon`, `id: 5`, `order: sideways` | write the type the key takes; quote an id or text that is a number |
| a verb's selector | another verb's option: `optional`, `dispatch`, `duration`, `captureDuring`, `times`, `intervalMs`, `holdMs`, `point` | keep it on the verb that reads it (`tapOn`, `doubleTapOn`, `longPressOn`, `repeatTap`); for `optional` elsewhere wrap the step in `runFlow: { optional: true, commands: [ … ] }` |
| `scroll`, `hideKeyboard`, `clearKeychain`, `stopRecording`, `expectLogClean`, `clearLocation`, `hoverAway` | any value | these take none. `scroll: { direction: UP }` is `swipe: { direction: DOWN }` — a swipe's word is the finger's, the opposite of where a scroll looks; `scroll: { element: <selector> }` scrolls to an element |
| a verb with no mapping form (those above, `eraseText`, `setClipboard`, `assertTrue`, `startRecording`, `addMedia`, `setOrientation`, `setPosture`) | `label`, `optional` | drop `label`; for `optional` wrap the step in `runFlow: { optional: true, commands: [ … ] }` |
| any verb | a form it does not take — a bare verb that needs a value, a list or a scalar where it takes neither | the forms each verb takes are in the reference's verb table |
| `swipe` | `duration`; `from` / `to` beside `direction` | a swipe is a fixed gesture; the slow, held move is `drag` |
| `travel` | `speedMps` (the documented spelling was not read; only `speed_mps` was) | both spellings are read now |
| `extendedWaitUntil`, `launchApp`, `clearAppData`, `clearUserDefaults`, `resetAppData`, `killApp`, `clearState`, `retry`, `setLocation`, `travel`, `fixture`, `waitForAnimationToEnd`, `extractTextWithAI`, `webViewEval`, `expect` | any key the verb does not read, `label` included; `resetAppData.via` | drop the key |
| nested mappings | unknown keys in `ocrText: { text, locales }`, `anchored: { anchor, dx, dy }`, `text: { regex, flags }`, `{ x, y }`, `expect.signal`, `expect.window`, `resetAppData.waitFor`, a `travel` point, an `assertScreenshot` mask, an annotation of `takeScreenshot` and its positions | drop the key |
| nested mappings | two keys of which one was read: `resetAppData.waitFor` with both `logLinePattern` and `sleepMs`; `timeoutMs` or `window` inside `expect.signal` and beside it; an annotation position with both `x, y` and `nx, ny`; a `fallback` item with `point` and a selector | keep one |

Some spellings changed meaning rather than being refused. `stopApp`,
`killApp` and `terminate` (what `smix migrate` writes for both) take the
same values now: bare they stop the flow's app, and with an app id —
`terminate: com.other.app` or `terminate: { appId: com.other.app }` — they
stop that app. `terminate: <appId>` used to stop the flow's own app and drop
the id. `scroll` with an `element` is `scrollUntilVisible`, and
`expect: { shown: { <selector>, atLeast: 0.5 }, timeoutMs: <ms> }` is
`extendedWaitUntil` with `shown`, so what `smix migrate` writes for those
two verbs parses. `expect: { window: … }` with a window smix cannot read is
refused; it used to fall back to the whole run.

`smix migrate` rewrites one line at a time. It renames a verb's keys in a
block mapping and in a mapping written on the step's own line; a flow-style
mapping that runs over several lines keeps its maestro keys, and the parse
of the output names the first of them.

In Rust, `ParseError::flow_is_invalid()` tells a flow file that is wrong
from one that could not be read, `SCROLL_UNTIL_VISIBLE_KEYS` and
`smix_verbs::SELECTOR_KEYS`' per-verb entries are gone (a verb's keys are
`smix_verbs::verb_keys(verb)`), and `MigrateReport` gains `refused_keys`.
The nested mappings are `smix_verbs::NESTED`.
