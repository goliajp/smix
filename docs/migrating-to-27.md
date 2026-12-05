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
