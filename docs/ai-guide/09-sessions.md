# 09 — Session lifecycle

Sessions solve the "activation storm" problem on long-running flows: without a session, every request that sets `App-Activate: true` triggers an `.activate()` call on the runner side, and hundreds of activations across a multi-minute gate can exhaust XCTest's process arbitration on iOS 26.5+ and crash `test_runForever()`.

With a session:

- The runner activates once at open time (or not at all — the client picks).
- Every subsequent request from the same client carries `Session-Id: <id>` and hits the session's cached `XCUIApplication` binding directly.
- No per-request activation regardless of what `App-Activate` says.
- The runner exposes an explicit `POST /session/renew-activation` escape hatch for drift recovery, rate-limited to at most one activation per 2 s per session.

Sessions are mandatory on iOS in v2 — the legacy per-request rebind path is gone. Driving without a session is a named error (`no session id on the client`), never a silent fall-back to the path the session model exists to remove. Android has no session concept and drives sessionless.

## When to use

- **`smix run`** — the CLI opens a session for you automatically at start, closes on exit. Zero yaml changes.
- **Rust SDK** — call `App::open_session(bundle_id, activate)` at the top of your flow, use `session.app()` for all subsequent calls, `session.close().await` at the end.
- **TypeScript SDK** — `Session.open(runner, bundleId, { activate: true })`, pair with `try / finally { await session.close() }`.
- **Swift SDK** — `Session.open(driver, bundleId:)` on a `SmixDriver`. Pair with `defer { Task { try? await session.close() } }`.
- **Kotlin SDK** — no public session handle; `Smix.launchApp` opens one and owns it. Pair with `try { ... } finally { app.terminate() }`.

## Rust SDK

```rust
use smix_sdk::{App, TargetLook, TypedAsk, id, text};

let udid = std::env::var("SMIX_UDID").expect("SMIX_UDID env var required");
let app = App::connect_to_runner(22087, Some(&udid)).await?
    .with_bundle_id("com.example.app");

let mut session = app.open_session("com.example.app", true).await?;
// Every call below carries `Session-Id` — no activation storm.
session.app_mut().tap(&text("Sign In"), TargetLook::usual()).await?;
let ask = TypedAsk { reads: Some("555-1234".into()), ..TypedAsk::default() };
let _reading = session.app_mut().fill_with(&id("phone"), "5551234", &ask, TargetLook::usual()).await?;
session.app_mut().assert_visible(&text("Dashboard"), TargetLook::usual()).await?;

// Explicit drift recovery (optional; rate-limited to 1 / 2 s).
if some_drift_condition {
    let _activated = session.renew_activation().await?;
}

// Release. Sends `POST /session/close`, clears the client-side header.
let _app = session.close().await?;
```

If you skip `close()`, `Drop` clears the client-side `Session-Id` header on a best-effort basis. It cannot `await` a network call, so the runner-side entry is only cleaned up on runner restart. Prefer explicit `close()`.

`App::fill` and `App::fill_with` return `TypedRead`. Use `fill` when
the field should read what was typed. `fill_with` takes `TypedAsk` to
set an expected value or declare a secret. `App::clear` returns
`Cleared` with the readings before and after the clear.

## Android

The Kotlin runner serves the same `/session/*` surface (open / close /
close-all / list / launch-app / terminate-app / relaunch-app /
renew-activation), backed by an in-memory table and `am` commands.
`smix run` still drives Android sessionlessly — the session surface is
there for the SDKs that open one explicitly.

## TypeScript SDK

Use `Smix.launchApp` with the native addon to open an app and drive it.

```ts
import { Smix, Selector, bundleId } from '@goliapkg/smix'

const app = await Smix.launchApp(bundleId('com.example.app'))
try {
  await app.fill(Selector.id('phone'), '5551234', { reads: '555-1234' })
} finally {
  await app.terminate()
}
```

`fill` taps the element, empties it and types, and returns what the
field read. `fill` requires a selector other than `focused`, and a match
that has an identifier. It fails with `ELEMENT_NOT_FOUND`, and types
nothing, when the keyboard focus was not seen in the element. On Android
the field may already have been emptied. A runner older than this SDK
can type without that judgement: unless `focusJudged` is `in` or
`inBox`, the text may then have gone to another field, and the reading
is not `matched`. To add to what holds the focus, call `inputText`. Use
`secret: true` to report lengths in place of the field's contents. For
session-only use, `Session.open` with an `HttpSimRuntime` sets its
`Session-Id` for you.

## Swift SDK

```swift
import SmixSDK

let app = try await Smix.launchApp(.bundleId("com.example.app"))
do {
    try await app.tap(.text("Sign In"))
    try await app.fill(.id("phone"), "5551234", reads: "555-1234")
    try await app.terminate()
} catch {
    try? await app.terminate()
    throw error
}
```

`SmixDriver` comes from the UniFFI-generated bindings and carries every sense / act call over the runner's HTTP surface. The Swift SDK holds no simulator I/O of its own.

`fill` taps the element, empties it and types, and returns what the
field read. `fill` requires a selector other than `focused`, and a match
that has an identifier. It fails with `ELEMENT_NOT_FOUND`, and types
nothing, when the keyboard focus was not seen in the element. A runner
older than this SDK can type without that judgement: unless
`focusJudged` is `in` or `inBox`, the text may then have gone to another
field, and the reading is not `matched`. To add to what holds the focus,
call `inputText`. Use `secret: true` to report lengths in place of the
field's contents.

## Kotlin SDK

```kotlin
import dev.smix.sdk.*

// Kotlin has no public session handle: Driver's implementation and
// App's session field are both `internal`. Smix.launchApp opens a
// session and owns it for the App's lifetime.
val app = Smix.launchApp(AppTarget.BundleId("com.example.app"))
try {
    app.tap(Selector.Id("btn-login"))
    app.fill(Selector.Id("phone"), "5551234", reads = "555-1234")
} finally {
    app.terminate()
}
```

Kotlin's driver wraps the same UniFFI-generated core the Swift SDK uses, so both languages speak one Rust wire client rather than a per-language HTTP client. It is `internal` on purpose — `Smix.launchApp` is the supported entry.

`fill` taps the element, empties it and types, and returns what the
field read. `fill` requires a selector other than `focused`, and a match
that has an identifier. It fails with `ELEMENT_NOT_FOUND`, and types
nothing, when the keyboard focus was not seen in the element. On Android
the field may already have been emptied. A runner older than this SDK
can type without that judgement: unless `focusJudged` is `in` or
`inBox`, the text may then have gone to another field, and the reading
is not `matched`. To add to what holds the focus, call `inputText`. Use
`secret = true` to report lengths in place of the field's contents.

## Session state + relaunch-app

Sessions expose a `state` classification driven by the runner's `X-Sim-Health` response header, and a `relaunch_app()` primitive for in-place app-crash recovery.

### State

`SessionState` values:

- `healthy` — all watched signals inside envelope
- `degraded` — screenshot slow-path, `/health` age between stale and dead thresholds, or `/system-popups` throttled
- `cycling` — runner supervisor is mid auto-restart; wait for `healthy` before retrying failed calls
- `dead` — SimRenderServer or xcodebuild is gone; bail out

Consumers subscribe:

```rust
// Rust
match session.state() {
    SessionState::Healthy => { /* proceed */ }
    SessionState::Degraded => { /* pause the gate loop */ }
    SessionState::Cycling => { /* wait for healthy */ }
    SessionState::Dead => { /* abort */ }
}
```

```ts
// TypeScript
session.on('state', (state) => {
  if (state === 'degraded') pauseGate()
  if (state === 'dead') abortGate()
  if (state === 'cycling') waitFor('healthy')
})
```

State observation exists in Rust (`session.state()`) and TypeScript
(`session.on('state', …)`, fed by `HttpSimRuntime.attachSessionState`).
The `SmixDriver`-backed Swift and Kotlin sessions carry no state
stream — poll `GET /health`, or watch the supervisor, for the same
signal there.

### Playbook — what to do on each transition

The state is a raw signal; the response is not one-size. The comments in the
snippets above compress to this runbook. "Gate loop" = the driving loop that
issues flow steps.

| State | What it means | Do | Why |
|---|---|---|---|
| `healthy` | every watched signal in envelope | proceed | nothing to recover from |
| `degraded` | one signal slow — screenshot slow-path, `/health` aging, popups throttled — but the runner is alive | **pause the gate loop, do not fail**; back off and re-check state before the next step | a step issued during a slowdown times out on latency, not on a real defect; failing it attributes the wrong cause |
| `cycling` | supervisor is mid auto-restart | **wait for `healthy`**, then re-issue the *last* step; do not count the interruption as a failed attempt | the runner is briefly absent by design; a call now fails transport, not the app |
| `dead` | SimRenderServer / xcodebuild is gone | **bail** — stop the gate loop and surface it; a fresh `runner up` (or supervisor cycle) is required before any step can succeed | nothing the gate does recovers a dead host; retrying only produces a wall of transport errors |

Two transitions deserve care beyond the table:

- **`healthy → degraded → healthy`** is normal flapping under load. Do not
  treat a single `degraded` as terminal; only escalate if it persists past your
  back-off budget.
- **`cycling → dead`** means the auto-restart itself failed. This is the one
  case to escalate immediately rather than keep waiting — the supervisor has
  given up, and so should the gate.

For an app crash *without* a host problem (state stays `healthy`, but the target
app is gone), the response is neither pause nor bail — it is
[`relaunch_app()`](#relaunch-app) below, which recovers in place without a
cycle.

### Relaunch app

When the target app crashes but the runner is still healthy, `relaunch_app()` does an in-place `terminate() + launch()` on the session's cached binding — session id + XCUITest binding preserved, no runner cycle needed.

```rust
// Rust
let wall_ms = session.relaunch_app().await?;
```

```ts
// TypeScript
const wallMs = await session.relaunchApp()
```

```swift
// Swift
let wallMs = try await session.relaunchApp()
```

```kotlin
// Kotlin
val wallMs = session.relaunchApp()
```

## CLI

`smix run` opens a session automatically. No new flags — the session is just there under the hood:

```bash
smix run visual.yaml --device ios-17 --activate --app com.example.app
```

Behind the scenes:

1. CLI POSTs `/session/open` with `{bundleId, activate}`, gets a session id.
2. Every subsequent request in the flow carries `Session-Id`.
3. On exit, CLI POSTs `/session/close`.

If `/session/open` returns a non-2xx — a runner too old to open one — `smix run` prints the reason and exits 1, with `cause: "host"` under `--json`: the runner answered, so this is not exit 6, which is for a port no runner answered on and for a runner that took the request and closed or reset the connection without answering it. That one stopped mid-request: the message says `the request was sent and no answer came back` and does not tell you to re-extract the runner. The message names the version the runner's `/health` gives beside this CLI's; a runner older than that field is said to give none. There is nothing to fall through to: smix drives iOS through a session or not at all. Re-extract the runner this CLI ships with (`smix runner install --force`) and retry.

## Wire

- `POST /session/open  {bundleId, activate}` → `200 {sessionId, activatedOnce, serverTimeMs}`
- `POST /session/close {sessionId}` → `200 {ok}` (idempotent)
- `POST /session/renew-activation {sessionId}` → `200 {ok, activated}` (activated=false when rate-limited); `404 not_found` when the session id is unknown.

Client header on subsequent requests: `Session-Id: <sessionId>`.

## Semantics

- **One session per bundle-id per client.** Opening a second session for the same bundle from the same client just gives you a new id — the runner tracks both bindings independently but they alias the same `XCUIApplication`.
- **Session is per-connection, not per-flow.** If you close and reopen your `HttpRunnerClient`, you need a fresh session; the runner has no way to associate two connections.
- **Runner restart drops all sessions.** A subsequent request with a stale `Session-Id` falls through to the legacy per-request rebind path (rate-limited).
- **Renew is rate-limited.** At most one `.activate()` per session per 2 s. If you call `renew_activation()` inside that window, `activated` comes back `false`; the session is still healthy.
