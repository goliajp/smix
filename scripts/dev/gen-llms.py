#!/usr/bin/env python3
"""Generate llms.txt + llms-full.txt from source, and gate their freshness.

The AI-facing index is a *projection* of single sources of truth — never a
hand-maintained file that drifts:

  - the verb table is read from `smix_verbs::VERB_TABLE` (the same table a
    reviewer test forces every parser-dispatched verb to appear in),
  - the selector taxonomy is read from the `Selector` enum,
  - the Maven coordinate's version is read from the workspace `Cargo.toml`,
  - `llms-full.txt` concatenates the pages `_llms_pages.py` lists, which are
    every migration page and every page `docs/README.md` links, but for those
    it leaves out by name.

This mirrors `route-conformance.py` (regex over Rust source, no restated
list) and `ffi-bindings-fresh.sh` (regenerate + diff). `--check` regenerates
in memory and diffs against the committed files, exiting non-zero when they
differ so a stale index cannot ship.

If generation reads fewer than the known-minimum rows from a source it FAILS
rather than writing a near-empty index that would pass by knowing nothing.

Usage:
    python3 scripts/dev/gen-llms.py            # write llms.txt + llms-full.txt
    python3 scripts/dev/gen-llms.py --check     # diff committed vs regenerated
"""

import os
import re
import sys

from _llms_pages import (
    INDEX,
    UPGRADING,
    full_text,
    linked_pages,
    migration,
    migration_pages,
    problems,
)
from _rust_production import declaration_source

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))

VERBS_RS = "crates/smix-verbs/src/lib.rs"
SELECTOR_RS = "crates/smix-selector/src/lib.rs"
CARGO_TOML = "Cargo.toml"

LLMS = "llms.txt"
LLMS_FULL = "llms-full.txt"

# Shape guards — if a source is refactored so the regex reads far fewer rows
# than the table actually holds, fail loudly instead of shipping a stub.
MIN_VERBS = 30
MIN_SELECTORS = 8

# `v("tapOn", "tap", VerbCategory::Tap, ArgShape::Selector)` — rustfmt wraps
# these across lines, so the pattern spans whitespace. The `const fn v(...)`
# definition never matches: its first argument is `maestro_name`, not a
# quoted literal.
VERB_ROW = re.compile(
    r'v\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*,'
    r'\s*VerbCategory::(\w+)\s*,\s*ArgShape::(\w+)',
)

# A `Name {` variant line at 4-space indent inside the enum body.
SELECTOR_VARIANT = re.compile(r"^    ([A-Z][A-Za-z]*)\s*\{")


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as fh:
        return fh.read()


def workspace_version():
    for line in read(CARGO_TOML).splitlines():
        m = re.match(r'^version\s*=\s*"([^"]+)"', line)
        if m:
            return m.group(1)
    sys.exit("gen-llms: no workspace version in Cargo.toml")


def read_verbs():
    """Every (maestro, smix, category, arg_shape) row in VERB_TABLE order."""
    src = declaration_source(os.path.join(ROOT, VERBS_RS), r"pub static VERB_TABLE\b")
    start = src.index("pub static VERB_TABLE")
    end = src.index("];", start)
    rows = VERB_ROW.findall(src[start:end])
    if len(rows) < MIN_VERBS:
        sys.exit(
            f"gen-llms: read only {len(rows)} verbs from VERB_TABLE "
            f"(< {MIN_VERBS}) — the table shape moved; refusing to write a "
            "stub index"
        )
    return rows


def read_selectors():
    """Every Selector variant + its first doc line, in enum order."""
    src = declaration_source(os.path.join(ROOT, SELECTOR_RS), r"pub enum Selector\b")
    start = src.index("pub enum Selector {")
    body = src[start:]
    variants = []
    pending_doc = None
    prev_was_doc = False
    for line in body.splitlines()[1:]:
        stripped = line.strip()
        if stripped.startswith("///"):
            if not prev_was_doc:
                pending_doc = stripped[3:].strip()
            prev_was_doc = True
            continue
        m = SELECTOR_VARIANT.match(line)
        if m:
            variants.append((m.group(1), pending_doc or ""))
            pending_doc = None
            prev_was_doc = False
            continue
        if stripped == "}" and not line.startswith(" "):
            break
        prev_was_doc = False
    if len(variants) < MIN_SELECTORS:
        sys.exit(
            f"gen-llms: read only {len(variants)} Selector variants "
            f"(< {MIN_SELECTORS}) — the enum shape moved; refusing to write "
            "a stub index"
        )
    return variants


def gen_llms():
    version = workspace_version()
    verbs = read_verbs()
    selectors = read_selectors()

    out = []
    out.append("# smix")
    out.append("")
    out.append(
        "> smix is a UI test runner for iOS and Android, built as a Claude "
        "Code sub-product. Tests are authored in maestro-compatible yaml (or "
        "the Rust / TypeScript / Swift / Kotlin SDKs) and driven through an "
        "accessibility-first sensing stack — a11y tree, Vision OCR, then a "
        "local-`claude` AI-assertion tier. Simulators, emulators and physical "
        "devices are all addressable; a physical one must be registered by "
        "hand first, wiping it needs a second per-device opt-in, and a verb a "
        "phone has no equivalent for errors rather than quietly doing nothing. "
        "Failures are AI-readable: every miss carries visible elements and "
        "suggested fixes."
    )
    out.append("")
    out.append(
        "This file is generated by `scripts/dev/gen-llms.py` from "
        "`smix_verbs::VERB_TABLE`, the `Selector` enum, and the workspace "
        "version. Do not edit by hand — the ship gate regenerates and diffs it."
    )
    out.append("")

    out.append("## Verbs")
    out.append("")
    out.append(
        f"The canonical yaml verb table ({len(verbs)} entries). Each verb "
        "carries the maestro-surface name test authors know and the "
        "smix-canonical form.")
    out.append("")
    out.append("| maestro | smix | category | arg shape |")
    out.append("| --- | --- | --- | --- |")
    for maestro, smix, category, shape in verbs:
        out.append(f"| `{maestro}` | `{smix}` | {category} | {shape} |")
    out.append("")

    out.append("## Selectors")
    out.append("")
    out.append(
        f"The `Selector` taxonomy ({len(selectors)} variants) — the target "
        "language for every find / tap / assert. The base forms resolve on "
        "the a11y tree; the later layers add locale text, Vision OCR, "
        "anchor-relative coordinates, a raw normalized point, and a "
        "first-hit fallback chain. See `docs/ai-guide/03-selectors.md`.")
    out.append("")
    for name, doc in selectors:
        if doc:
            out.append(f"- **{name}** — {doc}")
        else:
            out.append(f"- **{name}**")
    out.append("")

    out.append("## Install")
    out.append("")
    out.append("```bash")
    out.append("# Rust CLI + SDK")
    out.append("cargo install smix-cli --locked")
    out.append("")
    out.append("# TypeScript / Node / Bun")
    out.append("npm install @goliapkg/smix")
    out.append("")
    out.append("# Swift Package Manager")
    out.append(
        "# add https://github.com/goliajp/smix "
        f'(product: SmixSDK, from: "{version}")')
    out.append("")
    out.append("# Gradle / Maven (Kotlin / Java) — current release:")
    out.append(f'# implementation("jp.golia.smix:smix-sdk:{version}")')
    out.append("```")
    out.append("")
    out.append(
        "Prerequisites: macOS with Xcode + Simulator (iOS); Android SDK with "
        "an emulator image (Android).")
    out.append("")

    out.append("## MCP")
    out.append("")
    out.append(
        "smix exposes an iOS simulator, an Android emulator or a registered Android "
        "phone to an agent over "
        "MCP — launch, look, tap, type, assert, with no yaml in between. "
        "`smix_use` brings the device's runner up. Full setup + client JSON config: "
        "`docs/ai-guide/11-mcp.md`.")
    out.append("")

    out.append("## Iron rules")
    out.append("")
    out.append(
        "- **A physical device is driven only once registered.** Destructive "
        "actions on it need a one-time opt-in; a capability it lacks is an "
        "error, never a silent fallback.")
    out.append(
        "- **Sensing is a11y-first, then OCR, then AI.** No multi-provider "
        "VLM abstraction — the AI tier is a local `claude` CLI.")
    out.append(
        "- **No coordinates or xpath in the selector surface.** Coordinates, "
        "normalized 0..1, are taken only by `tap_at_coord`, `swipe_at_coord`, "
        "`pinch: { at: }` and the `point:` target.")
    out.append("- **No bare `sleep` verb.**")
    out.append(
        "- **Failures must be AI-readable** — every failure carries visible "
        "elements and suggestions.")
    out.append("")

    out.append("## Guides")
    out.append("")
    out.append("- [Quickstart](docs/ai-guide/01-quickstart.md): first flow, first run")
    out.append("- [YAML reference](docs/ai-guide/02-yaml-reference.md): the full verb grammar")
    out.append("- [Selectors](docs/ai-guide/03-selectors.md): the target taxonomy in depth")
    out.append("- [Actions](docs/ai-guide/04-actions.md): tap / fill / scroll / OCR fallback semantics")
    out.append("- [CLI](docs/ai-guide/05-cli.md): `smix run`, `smix runner`, `smix diagnostic`")
    out.append("- [Command reference](docs/ai-guide/cli-reference.md): every command and argument")
    out.append("- [Capability matrix](docs/ai-guide/capability-matrix.md): what works on each kind of device")
    out.append("- [Fixtures](docs/ai-guide/06-fixtures.md): the host-app fixture contract")
    out.append("- [Errors](docs/ai-guide/07-errors.md): the AI-readable failure format")
    out.append("- [Cookbook](docs/ai-guide/08-cookbook.md): recipes for common flows")
    out.append("- [Sessions](docs/ai-guide/09-sessions.md): session lifecycle across the runner")
    out.append("- [AI assertions](docs/ai-guide/10-ai-assertions.md): the fenced `assertWithAI` tier")
    out.append("- [MCP](docs/ai-guide/11-mcp.md): drive a simulator, an emulator or a registered Android phone over MCP")
    out.append("- [Wire format](docs/ai-guide/wire-format.md): the runner wire schema")
    out.append("- [ABI stability](docs/ai-guide/abi-stability.md): the FFI + wire compatibility contract")
    out.append("- [Verb parity](docs/ai-guide/verb-parity.md): maestro ↔ smix ↔ platform coverage")
    out.append("- [Activate header](docs/ai-guide/activate-header-lifetime.md): what `--activate` and `--app` do per request")
    out.append("")
    # Named in the index, not only carried in the full text. An agent
    # reading this file to find out what smix is may be holding flows or
    # an integration written against an older major, and nothing else
    # here would tell it that anything moved.
    out.append("## Upgrading")
    out.append("")
    for major, moved in sorted(UPGRADING.items(), reverse=True):
        out.append(f"- [To {major}.0]({migration(major)}): {moved}")
    out.append("")

    return "\n".join(out)


def gen_llms_full():
    out = []
    out.append("# smix — evergreen guides (full text)")
    out.append("")
    out.append(
        "Generated by `scripts/dev/gen-llms.py`. The guides, the references and "
        "the migration pages, newest first, concatenated for a single-file "
        "read.")
    out.append("")
    for rel in full_text():
        out.append("")
        out.append(f"<!-- ===== {rel} ===== -->")
        out.append("")
        out.append(read(rel).rstrip("\n"))
        out.append("")
    return "\n".join(out) + "\n"


def write_file(rel, content):
    with open(os.path.join(ROOT, rel), "w", encoding="utf-8") as fh:
        fh.write(content if content.endswith("\n") else content + "\n")


def check_one(rel, generated):
    path = os.path.join(ROOT, rel)
    if not os.path.exists(path):
        print(f"gen-llms: {rel} does not exist — run `gen-llms.py` and commit")
        return False
    want = generated if generated.endswith("\n") else generated + "\n"
    have = open(path, encoding="utf-8").read()
    if have != want:
        print(
            f"gen-llms: {rel} is stale — a source it projects (VERB_TABLE / "
            "Selector / version / a guide) moved. Run `gen-llms.py` and commit."
        )
        return False
    return True


def main():
    check = "--check" in sys.argv
    wrong = problems(ROOT)
    for sentence in wrong:
        print(f"gen-llms: {sentence}")
    if wrong:
        return 1
    llms = gen_llms()
    full = gen_llms_full()

    if check:
        ok = check_one(LLMS, llms)
        ok = check_one(LLMS_FULL, full) and ok
        if ok:
            print(
                "gen-llms: fresh — llms.txt + llms-full.txt match source, with "
                f"{len(migration_pages(ROOT))} migration pages, "
                f"{len(linked_pages(ROOT))} pages of {INDEX}")
            return 0
        return 1

    write_file(LLMS, llms)
    write_file(LLMS_FULL, full)
    verbs = read_verbs()
    selectors = read_selectors()
    print(
        f"gen-llms: wrote {LLMS} ({len(verbs)} verbs, {len(selectors)} "
        f"selectors) + {LLMS_FULL} ({len(full_text())} pages)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
