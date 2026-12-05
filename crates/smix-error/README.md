# smix-error

[![Crates.io](https://img.shields.io/crates/v/smix-error?style=flat-square&logo=rust)](https://crates.io/crates/smix-error)
[![docs.rs](https://img.shields.io/docsrs/smix-error?style=flat-square&logo=docs.rs)](https://docs.rs/smix-error)
[![License](https://img.shields.io/crates/l/smix-error?style=flat-square)](#license)

Shared failure codes, the serialized failure discriminator, secret masking
and string similarity for smix diagnostics. The codes distinguish a verdict
about the screen from an operation that could not inspect it.

```rust
use smix_error::FailureCode;

let code = FailureCode::ElementNotFound;
assert_eq!(code.as_str(), "ELEMENT_NOT_FOUND");
assert!(code.judges_the_screen());
```

Use `smix_sdk::ExpectationFailure` to report a failed SDK operation. Its
selector, visible elements, ranked suggestions and prompt rendering are
implemented in `smix_selector_resolver::failure`.

## License

Dual-licensed under either:

- [Apache License 2.0](../../LICENSE-APACHE)
- [MIT License](../../LICENSE-MIT)

at your option.
