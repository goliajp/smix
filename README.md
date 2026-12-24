# smix

[![License](https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue?style=flat-square)](#license)
[![Rust](https://img.shields.io/badge/rust-stable-orange?style=flat-square&logo=rust)](#)
[![Swift Package](https://img.shields.io/github/v/release/goliajp/smix?label=Swift%20Package&logo=swift&style=flat-square)](https://github.com/goliajp/smix/releases/latest)
[![npm](https://img.shields.io/npm/v/@goliapkg/smix?label=npm%20%40goliapkg%2Fsmix&logo=npm&style=flat-square)](https://npmjs.com/package/@goliapkg/smix)
[![crates.io](https://img.shields.io/crates/v/smix-cli?label=crates.io%20smix-cli&logo=rust&style=flat-square)](https://crates.io/crates/smix-cli)
[![Maven Central](https://img.shields.io/maven-central/v/jp.golia.smix/smix-sdk?label=Maven%20Central%20jp.golia.smix&logo=apachemaven&style=flat-square)](https://central.sonatype.com/artifact/jp.golia.smix/smix-sdk)

AI-native UI automation for the iOS Simulator — and the Apple Watch, Apple TV and Apple Vision Pro simulators — the Android Emulator, and, once registered, physical iPhones and Android devices. Written in Rust; distributed as a CLI (`smix`), a Rust SDK, and native SDKs for Swift and Kotlin. A TypeScript package ships the same typed API surface and drives a device through the napi addon; three surfaces (`App.screenshot`, `App.openUrl`, `App.launchFresh`) still throw `SmixNotImplementedError` pending their transport — see the [npm package README](./npm/smix-rn/README.md).

Designed for LLM-authored test flows:

- Explicit selectors (`id` / `text` / `label` / `role` / `anchor`) — no XPath, no coordinate guessing
- AI-readable failure messages with visible-element context and edit-distance suggestions
- Playwright-shape API surface mirrored across the SDKs
- Host-side selector resolution + native event injection (IOHID + XCUIElement chain on iOS, UiAutomator on Android)
- MCP server entry for direct Claude Code integration
- Physical devices are a first-class target, held to three rules: a device must be **registered before it can be addressed** (so "whichever phone is plugged in" is never one), destructive actions are **refused per device** until allowed once, and a capability a phone does not have is a **loud error, never a silent no-op**

## Install

Pick the SDK that matches your test harness. All ship the same wire-level primitives.

```bash
# CLI + MCP server, prebuilt — no Rust toolchain needed
npm install -g @goliapkg/smix-cli

# Rust CLI + SDK, from source
cargo install smix-cli --locked

# Swift Package Manager
# add https://github.com/goliajp/smix (product: SmixSDK, from: "27.0.0")

# Gradle / Maven (Kotlin / Java)
# implementation("jp.golia.smix:smix-sdk:27.0.0")

# Optional, Android only, debug builds only: lets smix read Compose's own
# semantics tree instead of the accessibility projection of it, so a control
# inside a dialog can be addressed by id. Everything works without it.
# debugImplementation("jp.golia.smix:smix-probe:27.0.0")

# TypeScript / Node / Bun (drives a simulator through the native addon)
npm install @goliapkg/smix
```

Prerequisites: macOS with Xcode + Simulator (iOS testing); Android SDK with an emulator image (Android testing). For a physical device, USB and a paired phone — plus, on iOS, an Apple Development signing identity and a phone that stays unlocked, because a locked one parks `xcodebuild` rather than failing it.

Coming from 26.x? Commands and flags have new names, `smix swipe` goes the
way the finger moves, and `--json` prints one object: [Migrating to smix
27.0](docs/migrating-to-27.md) starts with the table of what to rename.

Coming from 10.x? An unread key in a flow is now a parse error, a scroll
stops when its target is wholly visible rather than merely overlapping,
an Android step whose touch silently failed now fails where it happens,
and `pressKey: lock / volumeUp / volumeDown` fails on iOS by name instead
of being skipped — [Migrating to smix 11.0](docs/migrating-to-11.md) is short, and
`smix run --check <flow>` names anything that has to change.

Coming from 3.x? Device records and leases moved to the machine, so one
checkout no longer holds answers the next cannot see. Run `smix sim
migrate` and `smix lease migrate` once — they copy and never remove —
and read [Migrating to smix 4.0](docs/migrating-to-4.md) if you call the
Rust crates: two signatures changed.

## Quick start

Register a **dedicated device for your project**, then run a YAML flow — `smix
run` needs no `--device` after that, because `smix sim register` records the
project's default:

```bash
smix doctor                                       # says what is missing, and the command for it
smix sim register dev --device <UDID>              # registers this project's device
smix sim boot --device dev                         # an install needs the device running
smix sim install --device dev ./MyApp.app          # puts the app on it
smix capsule up --device dev --app <your.bundle.id>     # starts the runner
smix run examples/hello.yaml                       # no --device: resolves the project's default
```

`smix doctor` prints the next command at every point along that sequence, so
the order above is what it walks you through rather than something to memorise.

Equivalent Rust SDK:

```rust
use smix_sdk::{App, TargetLook, text, KeyName};
use std::time::Duration;

let udid = std::env::var("SMIX_UDID").expect("SMIX_UDID env var required");
let app = App::connect_to_runner(22087, Some(&udid)).await?
    .with_bundle_id("com.example.app");
app.launch("com.example.app").await?;
app.wait_for(&text("Dashboard"), Duration::from_secs(5)).await?;
app.tap(&text("Sign In"), TargetLook::usual()).await?;
app.fill(&text("Email"), "user@example.com", TargetLook::usual()).await?;
app.press_key(KeyName::Return).await?;
app.assert_visible(&text("Dashboard"), TargetLook::usual()).await?;
```

The TypeScript package declares the same shape and drives through the
napi addon, which `Smix.launchApp` loads for the running platform.
`App.screenshot`, `App.openUrl` and `App.launchFresh` are the three that
still throw `SmixNotImplementedError`, each waiting on a transport of
its own.

See [`docs/ai-guide/01-quickstart.md`](./docs/ai-guide/01-quickstart.md) for a full walkthrough.

### A physical device

Registration is the deliberate act — it is what makes the device addressable
at all, and nothing on this machine can enumerate the world's phones to check
it for you:

```bash
smix sim register phone --device <UDID> --kind physical-ios
smix runner up --device phone --app com.example.app     # --team <TEAM_ID> if you have more than one
smix sim screenshot --device phone shot.png                # Xcode 27: straight from devicectl, no runner needed; Xcode <= 26: through the runner
```

Erasing, uninstalling, clearing an app's data and keychain resets are refused on
it, from a command, a flow, an MCP tool or the SDK, until its owner decides to run
`smix sim allow-destructive --device phone` — recorded once, not confirmed per command,
because a confirmation typed every time ends up pasted into a script; it holds for
the phone under all its names, and no checkout's old book gives it — and again after `smix sim revoke-destructive --device phone`. So are
the flow steps that change the phone's own state and outlive the test:
`setClipboard`, `setLocation`, `travel`, `addMedia` and quieting animations.
A flow's `clearState` and a forced reinstall do not ask for it.

Full surface: [docs/ai-guide/05-cli.md](docs/ai-guide/05-cli.md#physical-devices).

## Documentation

| Topic | Location |
|---|---|
| Quickstart | [`docs/ai-guide/01-quickstart.md`](./docs/ai-guide/01-quickstart.md) |
| YAML reference | [`docs/ai-guide/02-yaml-reference.md`](./docs/ai-guide/02-yaml-reference.md) |
| Selectors | [`docs/ai-guide/03-selectors.md`](./docs/ai-guide/03-selectors.md) |
| Actions | [`docs/ai-guide/04-actions.md`](./docs/ai-guide/04-actions.md) |
| CLI | [`docs/ai-guide/05-cli.md`](./docs/ai-guide/05-cli.md) |
| Command reference | [`docs/ai-guide/cli-reference.md`](./docs/ai-guide/cli-reference.md) |
| Capability matrix | [`docs/ai-guide/capability-matrix.md`](./docs/ai-guide/capability-matrix.md) |
| Fixtures | [`docs/ai-guide/06-fixtures.md`](./docs/ai-guide/06-fixtures.md) |
| Errors | [`docs/ai-guide/07-errors.md`](./docs/ai-guide/07-errors.md) |
| Cookbook | [`docs/ai-guide/08-cookbook.md`](./docs/ai-guide/08-cookbook.md) |
| Wire format | [`docs/ai-guide/wire-format.md`](./docs/ai-guide/wire-format.md) |
| ABI stability | [`docs/ai-guide/abi-stability.md`](./docs/ai-guide/abi-stability.md) |
| Verb parity matrix | [`docs/ai-guide/verb-parity.md`](./docs/ai-guide/verb-parity.md) |
| App activation lifetime | [`docs/ai-guide/activate-header-lifetime.md`](./docs/ai-guide/activate-header-lifetime.md) |

## Stability commitments

`smix` follows semantic versioning at the wire, ABI, and CLI surface.

- **Wire format** — versioned by schema negotiation: the runner answers `GET /health` with the schema versions it speaks (currently `[1, 2]`), and each client negotiates the newest both ends share. Any change that would break a spoken schema adds a new version instead.
- **Stone crate ABI** — the core crates (`smix-error`, `smix-selector`, `smix-screen`, `smix-runner-wire`, `smix-input`, `smix-verbs`, `smix-metro-log`, `smix-fixture`, `smix-annotate`, `smix-migrate`) are ABI-stable within the 2.x series; additive changes only. `cargo-semver-checks` gates every release.
- **CLI surface** — `smix run` flags shipped in 2.0 remain accepted for the 2.x lifetime.
- **YAML verb parity** — the verb table is a single source of truth (`smix-verbs`). Removing a verb is a major-version change.

Compatibility matrix:

| Client | Runner | Compatible |
|---|---|---|
| v2.x | v2.x | yes (wire schema 2) |
| v1.x | v2.x | yes — negotiates down to wire schema 1 |
| v1.x YAML flows | v2.x | run `smix migrate` for the renamed verbs; unknown spellings warn and pass through |

## License

Licensed under either of

- Apache License, Version 2.0 ([`LICENSE-APACHE`](./LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([`LICENSE-MIT`](./LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.
