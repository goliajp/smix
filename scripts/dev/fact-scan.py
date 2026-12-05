#!/usr/bin/env python3
"""Check that user-facing surfaces state facts the source agrees with.

hygiene-scan answers "does this read as internal?"; this answers "is it
true?". The gap between the two is how a landing page shipped a tool
count double the real one and three install coordinates nobody could
install: hygiene-scan strips quoted spans before matching, and every
visitor-visible word on a web page is a quoted span, so the whole
marketing surface was structurally exempt — and no gate compared any
number against the code it described.

Checks:
  1. Version coordinates — every version-bearing install coordinate on a
     user-facing surface equals the workspace version.
  2. Tool-count claims — every "N tools" / "N MCP tools" claim equals
     the number of #[tool(...)] registrations in smix-mcp.
  3. User-facing string noise — the hygiene noise patterns, run WITHOUT
     quote-stripping, over the surfaces whose quoted strings are the
     product (web/, dashboard/ sources).
  4. Installability — the DEPLOYED site tells visitors to install the
     workspace version. If no release tag for it exists, the site is
     promising a package the registries do not serve, so the page must
     say so. Checks 1-3 all passed while smix.golia.jp shipped
     "npm install @goliapkg/smix@2.0.0" against a registry whose latest
     was 1.0.27: matching the workspace version is not the same as being
     installable.

  5. Swept coordinates — checks 1's patterns, found across the tree
     rather than read off a hand-written file list. The list is how the
     Kotlin SDK README kept telling readers to depend on
     jp.golia.smix:smix-sdk:0.1.0 from 1.x into 2.0: nobody added that
     file to it. Paths exempt from the sweep must say why, out loud.
  6. Swift product names — a coordinate can name the wrong THING as
     easily as the wrong version. llms.txt, the file agents read, spent
     two minor lines pointing at `product: Smix`, which Package.swift
     has never offered.

Exit non-zero on any mismatch, so it can gate a release.
"""

import os
import pathlib
import re
import subprocess
import sys

from _rust_production import declaration_source
from _fact_sources import (
    VERSION_COORDINATES,
    DISCOVERED_COORDINATE_PATTERNS,
    COORDINATE_EXEMPT,
    SPM_PRODUCT_CLAIM,
    CONSTANT_CLAIM,
    PINS,
    CONSTANT_SURFACES,
    TOOL_COUNT_CLAIM,
    STRING_SURFACES,
    STRING_EXTS,
    NOISE,
    TOOL_CLAIM_SURFACES,
    UNRELEASED_MARKERS,
    VERB_COUNT_CLAIM,
    PROSE_CLAIMS,
)

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


def workspace_version():
    m = re.search(r'^version = "([^"]+)"', read("Cargo.toml"), re.M)
    if not m:
        raise SystemExit("fact-scan: no workspace version in Cargo.toml")
    return m.group(1)


def spm_products():
    """Product names Package.swift actually declares."""
    return set(re.findall(r'\.library\(name:\s*"([^"]+)"', read("Package.swift")))


def release_tag_exists(version):
    """Is there a tag for this version? Tagging is what publishes.

    Raises when the checkout has no tags at all, rather than answering
    "no". `actions/checkout` fetches none by default, so in CI this
    function saw an empty list and concluded every shipped version was
    unpublished — it turned every run red the moment 5.0.1's
    pre-release banner came out, and it would have said the same about
    a release that had been live for a year. An absent list is not an
    empty one, and the difference is the whole verdict.
    """
    any_tags = subprocess.run(
        ["git", "tag", "--list", "swift-v*"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if not any_tags.stdout.strip():
        raise RuntimeError(
            "this checkout has no release tags at all, so whether "
            f"{version} is published cannot be read from it. In CI, give "
            "the checkout `fetch-tags: true` (or `fetch-depth: 0`); "
            "locally, `git fetch --tags`."
        )
    result = subprocess.run(
        ["git", "tag", "--list", f"v{version}", f"swift-v{version}"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    return bool(result.stdout.strip())


def mcp_tool_count():
    return sum(read(os.path.relpath(os.path.join(d, n), ROOT)).count("#[tool(") for d, _, ns in os.walk(os.path.join(ROOT, "crates/smix-mcp/src")) for n in ns if n.endswith(".rs"))


def verb_table_count():
    """Count the canonical verbs claimed by the site's hand-curated subset and llms.txt."""
    try:
        src = declaration_source(os.path.join(ROOT, "crates/smix-verbs/src/lib.rs"), r"pub static VERB_TABLE\b")
    except ValueError:
        return 0
    marker = "pub static VERB_TABLE: &[VerbEntry] = &["
    if marker not in src:
        return 0
    body = src.split(marker, 1)[1].split("\n];", 1)[0]
    return len(re.findall(r"^\s{4}v\(", body, re.M))


def iter_surface_files():
    for base in STRING_SURFACES:
        full = os.path.join(ROOT, base)
        if os.path.isfile(full):
            yield base
            continue
        for dirpath, _, names in os.walk(full):
            for name in names:
                if name.endswith(STRING_EXTS):
                    rel = os.path.relpath(os.path.join(dirpath, name), ROOT)
                    yield rel


def check_prose_claims(failures):
    for rel, boundary, claims in PROSE_CLAIMS:
        text = read(rel)
        if boundary not in text:
            failures.append(
                f"{rel}: no longer contains {boundary!r}, which bounds the "
                f"section these claims are about — the check went blind"
            )
            continue
        section = text.split(boundary)[0]
        for needle, want_present, why in claims:
            if (needle in section) != want_present:
                failures.append(f"{rel}: {why}")


def swept_texts(files):
    """(path, text) for each file not exempt from the sweep and readable as text."""
    for rel in files:
        if any(rel.startswith(pre) for pre, _ in COORDINATE_EXEMPT):
            continue
        try:
            yield rel, read(rel)
        except (OSError, UnicodeDecodeError):
            continue


def check_constants(tracked, failures, pins=PINS):
    """Check 7: every documented constant matches the source literal its pin names."""
    constant_claims, used = 0, set()
    docs = [rel for rel in tracked if rel.endswith(".md") and rel.startswith(CONSTANT_SURFACES)]
    for rel, text in swept_texts(docs):
        doc_lines = text.splitlines()
        for lineno, line in enumerate(doc_lines, 1):
            # A pin's subject is looked for around the claim, not on its
            # own line: prose wraps, and "more than the default 300 s"
            # sits a line below the sentence that says what it is the
            # timeout for.
            context = "\n".join(doc_lines[max(0, lineno - 4) : lineno + 2])
            for groups in CONSTANT_CLAIM.findall(line):
                # One regex, three alternations: whichever matched
                # leaves its three groups filled and the rest empty.
                filled = [g for g in groups if g]
                if len(filled) != 3:
                    continue
                if filled[0].isdigit():
                    number, unit, keyword = filled
                else:
                    keyword, number, unit = filled
                keyword = keyword.lower()
                unit = unit.lower()
                unit = "s" if unit == "seconds" else unit
                # Exact (keyword, unit): a looser match let "first N
                # seconds" borrow the pin for "first N nodes" and report
                # a drift where the real answer is "nothing pins this".
                matching = [
                    p
                    for p in pins
                    if p[0] == keyword
                    and p[1] == unit
                    and (len(p) < 5 or re.search(p[4], context, re.I))
                ]
                if not matching:
                    failures.append(
                        f"{rel}:{lineno}: states `{keyword} {number} {unit}` and no "
                        f"pin says which source literal decides it — add one to PINS "
                        f"so the number cannot drift unnoticed"
                    )
                    continue
                constant_claims += 1
                used.update(map(id, matching))
                # Backed by at least one pinned source, not by all of them:
                # `runner up`'s wait and `scrollUntilVisible`'s limit are
                # both "default N s", and a claim about one is not a lie
                # about the other.
                said = []
                for pin in matching:
                    src_rel, src_pattern = pin[2], pin[3]
                    if not os.path.isfile(os.path.join(ROOT, src_rel)):
                        failures.append(f"{rel}:{lineno}: states `{keyword} {number} "
                                        f"{unit}`, pinned to {src_rel}, no such file")
                        continue
                    literals = re.findall(src_pattern, read(src_rel))
                    said.append((src_rel, literals))
                    if number in literals:
                        break
                else:
                    if said:
                        failures.append(
                            f"{rel}:{lineno}: states `{keyword} {number} {unit}`, "
                            + "; ".join(f"{src} says {lits or 'nothing matching'}"
                                        for src, lits in said))
    failures += [f"pin {p[0]} {p[1]} → {p[2]} pins nothing: no documented claim uses it"
                 for p in pins if id(p) not in used]
    if constant_claims == 0:
        failures.append(
            "no documented constants found — the claim pattern stopped "
            "matching and this check would pass by knowing nothing"
        )


def main():
    failures = []
    version = workspace_version()
    check_prose_claims(failures)

    for rel, pattern in VERSION_COORDINATES:
        text = read(rel)
        stated = re.findall(pattern, text)
        if not stated:
            failures.append(
                f"{rel}: expected a version coordinate matching /{pattern}/ "
                f"and found none — the coordinate moved and this check went blind"
            )
            continue
        for v in stated:
            if v != version:
                failures.append(
                    f"{rel}: states version {v}, workspace is {version} (/{pattern}/)"
                )

    tools = mcp_tool_count()
    if tools == 0:
        failures.append("crates/smix-mcp/src/: zero #[tool(] found — extraction broke")
    for rel in TOOL_CLAIM_SURFACES + [f for f in iter_surface_files()]:
        path = os.path.join(ROOT, rel)
        if not os.path.isfile(path):
            continue
        for lineno, line in enumerate(read(rel).splitlines(), 1):
            for m in TOOL_COUNT_CLAIM.finditer(line):
                if int(m.group(1)) != tools:
                    failures.append(
                        f"{rel}:{lineno}: claims {m.group(1)} tools, smix-mcp registers {tools}"
                    )

    verbs = verb_table_count()
    if verbs == 0:
        failures.append(
            "crates/smix-verbs/src/lib.rs: no VERB_TABLE entries found — "
            "extraction broke"
        )
    verb_claims = 0
    site_total_seen = False
    for rel in ["web/src/data/verbs.ts", "llms.txt", "llms-full.txt"]:
        if not os.path.isfile(os.path.join(ROOT, rel)):
            continue
        for lineno, line in enumerate(read(rel).splitlines(), 1):
            for m in VERB_COUNT_CLAIM.finditer(line):
                verb_claims += 1
                site_total_seen = site_total_seen or m.group(3) is not None
                stated = int(m.group(1) or m.group(2) or m.group(3))
                if stated != verbs:
                    failures.append(
                        f"{rel}:{lineno}: claims {stated} verbs, VERB_TABLE "
                        f"holds {verbs}"
                    )
    if not site_total_seen:
        failures.append(
            "web/src/data/verbs.ts: no `VERB_TABLE_TOTAL = N` found — the "
            "number the site renders is no longer compared with the table"
        )
    if verb_claims == 0:
        failures.append(
            "no surface states the verb table's size — the pattern stopped "
            "matching and this check would pass by knowing nothing"
        )

    for rel in iter_surface_files():
        for lineno, line in enumerate(read(rel).splitlines(), 1):
            for name, pattern in NOISE.items():
                if pattern.search(line):
                    failures.append(f"{rel}:{lineno}: {name} in user-facing copy")

    # Check 5 — swept coordinates.
    tracked = subprocess.run(
        ["git", "ls-files", "*.md", "*.ts", "*.tsx", "*.kts", "*.txt"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.split()
    swept = 0
    for rel, text in swept_texts(tracked):
        for pattern in DISCOVERED_COORDINATE_PATTERNS:
            for lineno, line in enumerate(text.splitlines(), 1):
                for stated in re.findall(pattern, line):
                    swept += 1
                    if stated != version:
                        failures.append(
                            f"{rel}:{lineno}: install coordinate says {stated}, "
                            f"workspace is {version}"
                        )
    if swept < len(VERSION_COORDINATES) // 2:
        failures.append(
            f"coordinate sweep found only {swept} coordinates — the patterns "
            f"stopped matching and this check would pass by knowing nothing"
        )
    for prefix, why in COORDINATE_EXEMPT:
        if not any(rel.startswith(prefix) for rel in tracked):
            failures.append(
                f"the exemption for `{prefix}` excuses nothing — no file the "
                f"sweep walks starts with it, so it reads as a decision that "
                f"was never made"
            )
            continue
        print(f"fact-scan: {prefix} — coordinates not swept ({why})")

    # Check 6 — SPM product names.
    products = spm_products()
    if not products:
        failures.append("Package.swift: no .library products found — extraction broke")
    product_claims = 0
    for rel, text in swept_texts(tracked):
        for lineno, line in enumerate(text.splitlines(), 1):
            # Only claims about THIS package's products.
            if "goliajp/smix" not in line and "package: \"smix\"" not in line:
                continue
            for claimed in SPM_PRODUCT_CLAIM.findall(line):
                product_claims += 1
                if products and claimed not in products:
                    failures.append(
                        f"{rel}:{lineno}: names Swift product `{claimed}`, "
                        f"Package.swift declares {sorted(products)}"
                    )
    if product_claims == 0:
        failures.append(
            "no Swift product claims found on any surface — the pattern "
            "stopped matching and this check would pass by knowing nothing"
        )

    check_constants(tracked, failures)

    site = "\n".join(read(rel) for rel in iter_surface_files() if rel.startswith("web/"))
    said_unreleased = [m for m in UNRELEASED_MARKERS if m in site.lower()]
    try:
        tagged = release_tag_exists(version)
    except RuntimeError as cannot_tell:
        # Refused, not guessed, and said in a sentence rather than a
        # traceback: a stack trace and a verdict leave the same exit
        # code, and the reader of a red build has to be told which one
        # this is.
        failures.append(str(cannot_tell))
        tagged = None
    if tagged is None:
        pass
    elif not tagged:
        if not said_unreleased:
            failures.append(
                f"web/: the site states {version} install coordinates, no release "
                f"tag for {version} exists, and no copy says so — visitors are "
                f"told to install a version the registries do not serve"
            )
    elif said_unreleased:
        # The other direction, and the one that lasted longer. The banner
        # above is what silences the check above it, so once written it
        # both told visitors the wrong thing AND kept the gate quiet about
        # it: through 4.0 and 4.1 the site said "4.1.0 is not published
        # yet ... the registries currently serve 1.0.27" while npm served
        # 4.1.0. An escape hatch nothing checks the far side of becomes
        # the place a falsehood hides.
        failures.append(
            f"web/: a release tag for {version} exists and the site still says "
            f"{said_unreleased[0]!r} — that copy exists to cover the gap before "
            f"a release and has to come out with it"
        )

    if failures:
        print(f"fact-scan: {len(failures)} falsehood(s) on user-facing surfaces")
        for f in failures:
            print(f"  {f}")
        return 1
    print(
        f"fact-scan: clean — coordinates all say {version}, "
        f"tool claims all say {tools}, {verb_claims} verb-count claims "
        f"all say {verbs}, no noise in user-facing strings"
    )
    return 0



if __name__ == "__main__":
    sys.exit(main())
