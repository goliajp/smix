# Migrating to smix 27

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
