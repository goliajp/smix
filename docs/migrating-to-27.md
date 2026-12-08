# Migrating to smix 27

## The command line

27 spells the same thing the same way on every command. Scripts, CI jobs
and agent instructions written for 26 need their `smix` lines changed as
below. `--json` output and flow YAML keep their shape.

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

`SMIX_UDID` is still what `smix-mcp` and `smix-maestro` read, and what the
SDK snippets use as an example variable of their own; only the `smix`
command line renamed it.

### The app under test is always `--app`

| 26 | 27 |
|---|---|
| `smix sim launch dev com.example.app` | `smix sim launch --device dev --app com.example.app` |
| `smix sim terminate dev com.example.app` | `smix sim terminate --device dev --app com.example.app` |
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
only `--runner-port` now. `smix session state --port` is unchanged in this
release.

`smix runner forward --port` was a different port, the one on the device.
It is `--device-port`.

A runner port is a number from 1 to 65535 on every command, typed or read
from `SMIX_RUNNER_PORT`. 0 is refused when the command line is read; some
commands used to take it and fail later, at the connection.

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

### Commands merged, renamed and removed

| 26 | 27 |
|---|---|
| `smix init --device <UDID> --alias dev` | `smix sim register dev --device <UDID>` |
| `smix init … --app ./MyApp.app` | `smix sim install --device dev ./MyApp.app`, once the device is booted |
| `smix sim migrate` | `smix lease migrate`, which folds a checkout's registry along with its ledger |
| `smix authoring tap-record` | `smix authoring capture-taps` |
| `smix authoring record` | `smix authoring sample-tree` |
| `smix run-script <PATH>` | a shell script of `smix` commands, or `smix run` with a flow |
| `smix swipe up` | `smix swipe --direction up`, the spelling `scroll` already used |
| `smix sim boot --no-window` | leave it out: an emulator has no window unless `--window` asks |

`smix init` derived an alias from the directory name when none was given.
`smix sim register` takes the alias as its argument and does not make one up.
It records the first simulator or emulator registered from a project as that
project's default device, and never a physical device: a phone is named with
`--device` on every command that drives it.

`smix lease migrate` moves the ledgers and the registry separately: a device
with a ledger in two places is left alone and reported, the registry still
moves, and the command exits 1. `--from` takes the checkout, its `.smix` or
its `.smix/leases`.

`smix runner cycle --device <DEVICE> --runner-port <PORT>` is refused when
the port is not that device's runner, as `runner down` refuses it.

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

To match any payload, use `Step::TapAtPoint(..)`. When matching
`Step::TakeScreenshot(TakeScreenshotArgs { path, .. })`, keep the wildcard
because the argument struct is non-exhaustive. Existing unit variants and
variants that already had tuple payloads keep their Rust syntax. Flow authors
can continue using their existing YAML and serialized steps.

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

## Rust access to simctl

`App::simctl()` returns `Option<&SimctlClient>`. Use `if let Some(simctl) = app.simctl()`
for Apple simulator operations. On Android and on physical Apple devices the
accessor returns `None`. Use `app.device()` for shared device operations.

## Rust errors that describe a screen

SDK users can continue importing `ExpectationFailure`, `FailureInit`,
`FailureCode` and `build_suggestions` from `smix_sdk`. If you imported the
structured failure directly from `smix_error`, import `ExpectationFailure`,
`FailureInit` and `build_suggestions` from `smix_selector_resolver::failure`
and add the matching `smix-selector-resolver` dependency. `FailureCode`,
`False`, text masking and string similarity remain in `smix_error`.

## Rust telemetry readers and writers

Use `smix_store::telemetry` in place of `smix_simctl` when importing
`recent_subprocesses`, `recent_flow_attempts`, `reset_app_data_counters_snapshot`,
their record types, or the corresponding writers and path setters.
For example, `smix_store::telemetry::recent_flow_attempts()` returns
the stored flow attempts, including records written by the previous version.

## Device environment settings in Rust

Import `Adb`, `commands`, `current`, `put`, `restore` and `run` from
`smix_target::environment` when executing device settings operations. Their
arguments and results are unchanged. Ledger consumers continue to import
`EnvChange`, `record`, `recorded`, `with_change` and `forget` from
`smix_lease::environment`. Existing environment records remain readable.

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
| a verb's selector | another verb's option: `optional`, `dispatch`, `duration`, `captureDuring`, `times`, `intervalMs`, `holdMs`, `point` | keep it on the verb that reads it (`tapOn`, `longPressOn`, `repeatTap`); for `optional` elsewhere wrap the step in `runFlow: { optional: true, commands: [ … ] }` |
| `scroll`, `hideKeyboard`, `clearKeychain`, `stopRecording`, `expectLogClean`, `clearLocation`, `hoverAway` | any value | these take none. `scroll: { direction }` is `swipe: { direction }`; `scroll: { element: <selector> }` scrolls to an element |
| a verb with no mapping form (those above, `eraseText`, `pasteText`, `setClipboard`, `assertTrue`, `startRecording`, `addMedia`, `setOrientation`, `setPosture`) | `label`, `optional` | drop `label`; for `optional` wrap the step in `runFlow: { optional: true, commands: [ … ] }` |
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
