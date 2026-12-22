# smix-adapter-maestro

Maestro YAML adapter for smix — parses Maestro test flow YAML and
translates each `Step` into a `smix-sdk` action call, so any consumer
of Maestro YAML flows can shell out to smix instead of the Maestro
Kotlin CLI.

## Usage

```bash
smix run --device <device> path/to/flow.yaml
```

`smix run` (in the `smix-cli` crate) calls this library: it parses the
yaml, walks each step and dispatches to `smix-sdk` actions. `--json` and
`--junit` choose what it prints on stdout. A program can link the library
and call `run_flow`.

## Design

`smix-adapter-maestro` is a thin translation layer: the yaml schema is
Maestro's, `smix-sdk` is the runtime. Each `Step` variant maps to one or
more `smix-sdk` API calls (tap / fill / clear / wait / press_key / etc.).
The adapter holds zero business knowledge.

For the yaml schema, see the Maestro project documentation. For the
supported subset, see the `Step` enum in `src/lib.rs`.
