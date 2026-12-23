# smix-android-sdk (`dev.smix.sdk`)

Playwright-style Android emulator UI automation SDK for Kotlin, packaged
as an Android library module. Brings smix's Rust-core selector resolver
to Kotlin via UniFFI 0.32 bindings + a lazy lambda injection pattern.

## Installation

```kotlin
// android-runner/app/build.gradle.kts (consumer side)
dependencies {
    androidTestImplementation("jp.golia.smix:smix-sdk:27.0.0")
}
```

## `smix-probe` — letting smix read the semantics tree

A second, optional artifact under the same coordinate. On Compose the
accessibility tree is a lossy projection: `testTagsAsResourceId` is a
property of the subtree it is written on, so a dialog's own controls arrive
as unnamed views and cannot be addressed by id.

```kotlin
dependencies {
    debugImplementation("jp.golia.smix:smix-probe:27.0.0")
}
```

Debug only, never in a release build, and no app code — a content provider
arms it before `Application.onCreate`, ahead of the first `setContent`.
Without it everything works as before, and smix says which tree answered
rather than quietly giving the lesser one.

It answers three callers: adb, the host app, and smix's own instrumentation.
Anything else is refused by name — what it reports includes a password
field's actual characters, and a debug build is not a reason to hand those
to whatever else is installed.

Maven `groupId` is `jp.golia.smix` (reverse DNS of the `smix.golia.jp`
subdomain of GOLIA K.K.). The Kotlin import qualifier `dev.smix.sdk` is
the AAR's internal package namespace per the gradle `android.namespace`
config — intentional mismatch to keep the import stable across coordinate
changes.

This module is intended for test targets only
(`androidTestImplementation` / `debugImplementation` gate) — never
bundled into a production app release variant via gradle build variant +
`consumer-rules.pro`.

## Quick start

The SDK talks to a running smix runner over HTTP — bring one up first
(`smix runner up --device <serial> --platform android`), then:

```kotlin
import dev.smix.sdk.*
import kotlin.time.Duration.Companion.seconds

class LoginFlowTest {
    @Test
    fun testLoginFlow() = runBlocking {
        val app = Smix.launchApp(AppTarget.BundleId("com.example.MyApp"))

        app.tap(Selector.Id("btn-login"))
        app.fill(Selector.Id("input-username"), "alice")

        val welcome = app.find(Selector.Text(Pattern.Literal("Welcome back")))
        welcome.toBeVisible(timeout = 5.seconds)
    }
}
```

`launchApp` also takes `port: UShort = Smix.defaultRunnerPort` when the
runner is not on the default, and `resolver` / `labelsResolver` for
tests that want to substitute the FFI selector resolver.

## API surface

### Selector

```kotlin
// Base discriminators (untagged JSON wire shape — matches Rust smix-selector)
Selector.Id("btn-login")
Selector.Text(Pattern.Literal("Sign In"))
Selector.Text(Pattern.Regex("^Sub", flags = "i"))
Selector.Label("Settings")
Selector.Role("button")
Selector.Role("button", name = Pattern.Literal("Submit"))
Selector.Focused
Selector.Anchor(AnchorBox(below = Selector.Text(Pattern.Literal("Total"))), IndexModifiers(nth = 0))
Selector.LocalizedText(mapOf("en" to "Submit", "ja" to "送信"))

// Fluent modifier chaining
Selector.Id("btn").below(Selector.Text(Pattern.Literal("Address")))
Selector.Label("Edit").nth(0)
Selector.Text(Pattern.Literal("Item")).above(Selector.Text(Pattern.Literal("Footer"))).first()
Selector.Role("button").near(Selector.Text(Pattern.Literal("Confirm"))).ancestor(Selector.Role("dialog"))
```

Wire JSON (untagged + flatten — byte-identical to Rust smix-selector):

```json
{"id": "btn-login", "below": {"text": "Address"}, "nth": 0}
```

### App (act)

```kotlin
app.tap(selector, timeout = 5.seconds)
app.fill(selector, "alice")       // empties the field first, returns the reading
app.inputText("more")             // types where the keyboard focus is, after what is there
app.pressKey(KeyName.RETURN)      // RETURN / DELETE / SPACE / TAB / ESCAPE / ARROW_UP … ARROW_RIGHT / HOME / LOCK / VOLUME_UP / VOLUME_DOWN / BACK
app.swipe(SwipeDirection.UP)      // the way the finger moves: UP / DOWN / LEFT / RIGHT
app.tapAtCoord(0.5, 0.8)          // 0..1, throws if out-of-range
app.terminate()
app.relaunch()
```

### App (sense)

```kotlin
val tree: A11yNode = app.tree()
val popups: List<SystemPopup> = app.systemPopups()
```

Screenshots, deep links and fresh-launch state wiping are CLI and
YAML-level capabilities (`smix screenshot`, `openLink:`, `launchApp:
{ clearState: true }`); the Kotlin surface is sense + act against a
session the runner already holds.

### Locator (assertions)

```kotlin
val loc = app.find(Selector.Text(Pattern.Literal("Welcome")))
loc.toBeVisible(timeout = 5.seconds)    // polls 250ms
loc.toContainText("alice", timeout = 5.seconds)
loc.toHaveLabel("Sign In", timeout = 5.seconds)
loc.toHaveCount(3, timeout = 5.seconds)
```

### ExpectationFailure (AI-readable JSON)

```kotlin
try {
    app.tap(Selector.Id("btn-missing"))
} catch (e: ExpectationFailure) {
    e.code              // ELEMENT_NOT_FOUND / NOT_VISIBLE / NOT_ENABLED / AMBIGUOUS / TIMEOUT / ASSERTION_FAILED / APP_NOT_RUNNING / SIMULATOR_NOT_BOOTED / DRIVER_ERROR
    e.message           // human-readable
    e.selectorJson      // original Selector encoded as JSON
    e.visibleElements   // List<A11yNode> — first 20 nodes from current tree
    e.suggestions       // List<String> — ["check accessibilityIdentifier...", ...]
    e.errorJson()       // single-line sorted-keys JSON for AI agent consumption
}
```

## Architecture: lazy lambda capture injection

The Kotlin SDK uses **SelectorResolver injection** (the default wraps
`uniffi.smix.resolveSelector` behind a lazy lambda) so a JVM unit test
can substitute its own resolver without triggering JNA initialization.
`libuniffi_smix.so` is Android-arch and unloadable on the host JVM;
deferring the class load to `.resolve()` keeps the default JNA-safe for
JVM tests, which never invoke it.

`SelectorResolver` is a `fun interface` — one method, so a lambda is a
complete implementation. A test that fills also passes a `fillResolver`,
which gives the identifier to fill by; without it `App.fill` throws. No
mock types ship with the SDK; supply your own.

```kotlin
// Production path (Android instrumentation) — resolver defaults to
// DefaultFfiResolver, which loads uniffi.smix.SmixKt via JNA:
val app = Smix.launchApp(AppTarget.BundleId("com.example.MyApp"))

// Test path (JVM unit test) — a lambda stands in, so the FFI default
// is never invoked and the .so is never loaded:
val app = Smix.launchApp(
    AppTarget.BundleId("com.example.MyApp"),
    resolver = { _, _ -> listOf("btn-login") },
    labelsResolver = { _, _ -> listOf("Sign In") },
    fillResolver = { _, _, _ -> "username_field" },
)
```

## Conformance

Cross-binary harness verifies SDK output byte-identical to Rust:

```bash
bash ../../scripts/sdk/run-cross-binary-harness.sh
# Summary: 24 / 24 fixtures byte-identical (Rust + Swift + TS)
```

## License

Apache-2.0 OR MIT (dual, at your option).
