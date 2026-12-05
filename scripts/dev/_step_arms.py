"""The `Step::X` arms of the flow runtime, wherever they live.

`run_step` used to hold all of them. It can also route each variant to a
method of the same signature that holds that family's arms:

    Step::TapOn { .. } | Step::HoverAway => self.run_tap_step(step, warnings).await,

rustfmt's form, one alternative per line, reads the same.

Both shapes read the same: `arms(root)` gives `{variant: arm text}` and
`{variant: the method that holds its arm}`, plus the problems that make
the answer untrustworthy. A gate that gets problems back says so instead
of judging arms it could not find.

An arm is the run of lines from a 12-space `Step::X` (inside a method that
takes `&mut self, step: &Step, warnings: &mut Vec<String>`, or the first two
of those for a family none of whose arms writes a warning) up to the next
arm, the `_ =>` arm, or the end of the `match step {`.
"""

from __future__ import annotations

import os
import re


SRC = os.path.join("crates", "smix-adapter-maestro", "src")
SIGNATURE = ["&mut self", "step: &Step", "warnings: &mut Vec<String>"]
FN = re.compile(r"^    (?:pub(?:\([a-z]+\))? )?async fn ([a-z_]\w*)\(", re.M)
ARM_START = re.compile(r"^            (\| )?(Step::[A-Za-z]+|_ =>)")
ALT = re.compile(r"^\|?\s*Step::([A-Za-z]+)(?: \{ \.\. \}| ?\(\.\.\))?$")
ROUTE_RHS = re.compile(r"^self\.([a-z_]\w*)\(step(?:, warnings)?\)\.await$")
TEST_BLOCK = re.compile(r"^#\[cfg\(test\)\]\n(#\[allow\([^)]*\)\][^\n]*\n)?mod tests \{\n.*?^\}\n", re.M | re.S)


def files(root: str, src: str = SRC) -> list[str]:
    """runtime.rs and every .rs under runtime/, relative to root."""
    base = os.path.join(root, src)
    out = [os.path.join(src, "runtime.rs")]
    for d, _, names in os.walk(os.path.join(base, "runtime")):
        for n in sorted(names):
            if n.endswith(".rs"):
                out.append(os.path.relpath(os.path.join(d, n), root))
    return sorted(out)


def production(text: str) -> str:
    m = TEST_BLOCK.search(text)
    return text[: m.start()] + text[m.end():] if m else text


def methods(text: str):
    """(name, body lines) of every method with run_step's signature."""
    for m in FN.finditer(text):
        close = text.find(") ->", m.end())
        params = [p.strip() for p in text[m.end():close].replace("\n", " ").split(",") if p.strip()]
        if params not in (SIGNATURE, SIGNATURE[:2]) or params != SIGNATURE and m.group(1) == "run_step":
            continue
        lines = text[m.start():].split("\n")
        end = next(i for i in range(1, len(lines)) if lines[i] == "    }")
        yield m.group(1), lines[: end + 1]


def segments(lines: list[str]) -> list[list[str]]:
    """The arms of the method's `match step {`, `_ =>` included, each as its lines."""
    try:
        start = lines.index("        match step {")
    except ValueError:
        return []
    end = next(i for i in range(start + 1, len(lines)) if lines[i] == "        }")
    out: list[list[str]] = []
    for line in lines[start + 1:end]:
        # `| Step::Y` under a pattern that has not reached its `=>` is the same arm
        joins = line.startswith("            | ") and out and not any("=>" in l for l in out[-1])
        if ARM_START.match(line) and not joins:
            out.append([])
        if out:
            out[-1].append(line)
    return out


def route_of(seg: list[str]):
    """The variants and target of a routing arm, or None when the arm does work."""
    text = " ".join(l.strip() for l in seg).rstrip(",")
    if " => " not in text:
        return None
    pat, rhs = text.split(" => ", 1)
    target = ROUTE_RHS.match(rhs)
    alts = [a.strip() for a in pat.split(" | ")]
    names = [ALT.match(a) for a in alts]
    if not target or not all(names):
        return None
    return [n.group(1) for n in names], target.group(1)


def arms(root: str):
    """({variant: arm text}, {variant: method holding the arm}, problems)."""
    out, held, _, problems = read(root)
    return out, held, problems


def read(root: str, src: str = SRC):
    """arms() plus {variant: file holding the arm}; `src` is the crate's src directory."""
    found: dict[str, list[tuple[str, str, str]]] = {}
    routes: dict[str, str] = {}
    problems: list[str] = []
    saw_run_step = 0
    for rel in files(root, src):
        try:
            text = production(open(os.path.join(root, rel), encoding="utf-8").read())
        except OSError as e:
            problems.append(f"{rel} could not be read: {e}")
            continue
        for name, lines in methods(text):
            saw_run_step += name == "run_step"
            for seg in segments(lines):
                head = seg[0].strip()
                if head.startswith("_ =>"):
                    if name == "run_step":
                        problems.append(f"run_step ({rel}) has a `_ =>` arm: a variant can reach it unrouted")
                    continue
                r = route_of(seg) if name == "run_step" else None
                if r:
                    for v in r[0]:
                        if v in routes:
                            problems.append(f"Step::{v} is routed twice in run_step ({rel})")
                        routes[v] = r[1]
                    continue
                v = re.match(r"^(?:\| )?Step::([A-Za-z]+)", head).group(1)
                found.setdefault(v, []).append((name, "\n".join(seg), rel))
    if saw_run_step != 1:
        problems.append(f"found {saw_run_step} `async fn run_step(` with the step signature under {src}/runtime*")
    out: dict[str, str] = {}
    held: dict[str, str] = {}
    files_of: dict[str, str] = {}
    for v, places in sorted(found.items()):
        if len(places) != 1:
            problems.append(f"Step::{v} has {len(places)} arms: in {', '.join(p for p, _, _ in places)}")
            continue
        holder, body, files_of[v] = places[0]
        want = routes.get(v, "run_step")
        if holder != want:
            problems.append(f"Step::{v} is routed to {want} and its arm is in {holder}")
        out[v], held[v] = body, holder
    for v, target in sorted(routes.items()):
        if v not in found:
            problems.append(f"Step::{v} is routed to {target}, which has no arm for it")
    real_routed = sum(1 for v in found if v in routes)
    if routes and real_routed != len(routes):
        problems.append(f"{len(routes)} variants routed, {real_routed} of them have an arm")
    return out, held, files_of, problems


def enum_variants(root: str) -> list[str]:
    """The variants of `pub enum Step` in the production module tree, or [] when it cannot be read."""
    from _rust_production import declaration_source

    try:
        src = declaration_source(os.path.join(root, SRC, "lib.rs"), r"pub enum Step\s*\{")
    except (OSError, ValueError):
        return []
    m = re.search(r"^pub enum Step \{\n(.*?)^\}", src, re.M | re.S)
    return re.findall(r"^    ([A-Z][A-Za-z]+)(?: \{|\(|,)", m.group(1), re.M) if m else []
