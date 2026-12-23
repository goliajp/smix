# smix documentation

Everything here is written for someone **using** smix — an AI agent driving a
simulator, or a person writing flows and reading failures. Guides, reference,
cookbook, and the wire contracts an SDK implementor needs.

Design records, version plans, obtainability research, and internal ledgers are
**not** here, and are not in this repository at all — see [What is not in this
directory](#what-is-not-in-this-directory).

## Start here

| | |
|---|---|
| [`ai-guide/01-quickstart.md`](./ai-guide/01-quickstart.md) | First flow, end to end. |
| [`migrating-to-27.md`](./migrating-to-27.md) | Coming from 26.x. Commands and flags have new names, `smix swipe` goes the way the finger moves, `--json` prints one object, and exit codes 6 and 7 say more. |
| [`ai-guide/08-cookbook.md`](./ai-guide/08-cookbook.md) | Recipes for the situations that actually come up. |
| [`ai-guide/07-errors.md`](./ai-guide/07-errors.md) | What a failure means and what to change. |

## Reference

| | |
|---|---|
| [`ai-guide/02-yaml-reference.md`](./ai-guide/02-yaml-reference.md) | Every flow key. |
| [`ai-guide/03-selectors.md`](./ai-guide/03-selectors.md) | How to name an element, and which naming survives copy edits. |
| [`ai-guide/04-actions.md`](./ai-guide/04-actions.md) | Every action verb and its semantics. |
| [`ai-guide/05-cli.md`](./ai-guide/05-cli.md) | What the commands do and print, with examples. |
| [`ai-guide/cli-reference.md`](./ai-guide/cli-reference.md) | Every command and argument. |
| [`ai-guide/capability-matrix.md`](./ai-guide/capability-matrix.md) | What works on each kind of device, and why not elsewhere. |
| [`ai-guide/06-fixtures.md`](./ai-guide/06-fixtures.md) | The bundled fixture app to try things against. |
| [`ai-guide/09-sessions.md`](./ai-guide/09-sessions.md) | Session lifetime and reuse. |
| [`ai-guide/10-ai-assertions.md`](./ai-guide/10-ai-assertions.md) | Assertions that ask a model. |
| [`ai-guide/11-mcp.md`](./ai-guide/11-mcp.md) | Driving smix as an MCP server. |
| [`ai-guide/12-authoring.md`](./ai-guide/12-authoring.md) | Turning a manual session into a re-runnable flow. |

## Coming from an older major

Read every page between your version and this one, the oldest first.

| | |
|---|---|
| [`migrating-to-3.md`](./migrating-to-3.md) | Coming from 2.x. Three behaviours changed. |
| [`migrating-to-4.md`](./migrating-to-4.md) | Coming from 3.x. Device records moved to the machine; two SDK signatures changed. |
| [`migrating-to-8.md`](./migrating-to-8.md) | Coming from 7.x. Four Rust signatures, and two answers that changed: a port is checked against the device you named, and `inputText` no longer succeeds with nothing focused. |
| [`migrating-to-11.md`](./migrating-to-11.md) | Coming from 10.x. An unread key in a flow is now a parse error, a scroll stops when the target is wholly visible, a step that silently failed now fails, and a runner that could not answer is no longer read as "not visible". |
| [`migrating-to-12.md`](./migrating-to-12.md) | Coming from 11.x. `hideKeyboard` on iOS uses other gestures; two Rust API changes. |
| [`migrating-to-13.md`](./migrating-to-13.md) | Coming from 12.x. An Android emulator's animation scales are put back when a run ends; a Rust enum gained a variant. |
| [`migrating-to-14.md`](./migrating-to-14.md) | Coming from 13.x. A covered page of an Android app is not on screen; a Rust enum gained variants. |
| [`migrating-to-17.md`](./migrating-to-17.md) | Coming from 16.x. Rust API only: two traits gained a method. |
| [`migrating-to-18.md`](./migrating-to-18.md) | Coming from 17.x. On Android a View laid over a Compose screen is in the tree; two Rust structs gained a field. |
| [`migrating-to-19.md`](./migrating-to-19.md) | Coming from 18.x. Rust API only: two traits gained a method. |
| [`migrating-to-20.md`](./migrating-to-20.md) | Coming from 19.x. Rust API only: a struct gained two fields. |

## Contracts (for SDK and integration authors)

| | |
|---|---|
| [Results and exit codes](./ai-guide/05-cli.md#the-result-of-a-command-that-changes-something) | What every command prints under `--json`, its [exit codes](./ai-guide/05-cli.md#exit-codes), and [what stays the same through 27.x](./ai-guide/05-cli.md#what-stays-the-same-through-27x). |
| [`ai-guide/wire-format.md`](./ai-guide/wire-format.md) | Host↔runner wire shapes. |
| [`ai-guide/abi-stability.md`](./ai-guide/abi-stability.md) | Which crates are frozen and what a break costs. |
| [`ai-guide/verb-parity.md`](./ai-guide/verb-parity.md) | Verb coverage across platforms and against maestro. |
| [`ai-guide/activate-header-lifetime.md`](./ai-guide/activate-header-lifetime.md) | Per-request `--activate` / `--app` semantics. |
| [`ai-guide/schemas/`](./ai-guide/schemas/) | JSON schemas for machine-readable output. |

## What is in this directory

Everything here is written for someone using smix. Where a guide depends on
a conclusion — why a signal cannot be obtained, why an approach is not
taken — the conclusion is written out in full on the page.
