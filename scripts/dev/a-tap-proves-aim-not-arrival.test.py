#!/usr/bin/env python3
"""Every rule in the aim-not-arrival gate can still refuse something.

Both directions are pinned. A gate over wording is one careless regex
away from refusing correct prose, and one missing half away from being
satisfied by silence — which is why the required-presence cases are
here at all: a file with nothing to say about taps passes a ban on
phrasings, and says nothing true.

Each mutation asserts that its edit landed before the verdict is read.
A substitution matching nothing produces the same green as a rule
carrying no weight.
"""

import pathlib
import subprocess
import sys

GATE = ["python3", "scripts/dev/a-tap-proves-aim-not-arrival.py"]

CLI = pathlib.Path("crates/smix-cli/src/act.rs")
DRIVER = pathlib.Path("crates/smix-driver/src/act_outcome.rs")
ACTIONS = pathlib.Path("docs/ai-guide/04-actions.md")
AUTHORING = pathlib.Path("docs/ai-guide/12-authoring.md")

# (name, file, before, after, must_refuse)
CASES = [
    ("the CLI line goes back to 'landed'", CLI, 'aimed inside: {}', 'landed inside: {}', True),
    (
        "the CLI line says neither",
        CLI,
        'println!("  aimed inside: {}", inside.join(" < "));',
        'println!("  inside: {}", inside.join(" < "));',
        True,
    ),
    (
        "a guide claims the touch reached the element",
        AUTHORING,
        'A green `tapOn` means "the point aimed at was inside the element named"',
        'A green `tapOn` means "a touch reached the element it aimed at"',
        True,
    ),
    (
        "a guide sends the reader into their own app",
        AUTHORING,
        "and it does not mean the app is where an unchanged screen came\nfrom",
        "and if the screen did not change, the no-op is downstream in the app",
        True,
    ),
    (
        "the actions guide asserts the touch landed inside",
        ACTIONS,
        "means **the aim was inside your target**",
        "means the touch landed inside your target",
        True,
    ),
    (
        "the driver's verdict doc says the touch landed",
        DRIVER,
        "/// The point aimed at was inside the element aimed at, as the",
        "/// The touch landed inside the element that was aimed at, as the",
        True,
    ),
    # The other direction. A gate that only bans words is satisfied by a
    # file that says nothing, and a gate that refuses correct prose is
    # worse than none.
    (
        "a guide that stops mentioning aim at all",
        AUTHORING,
        "the point aimed at was inside the element named",
        "the point touched was inside the element named",
        True,
    ),
    (
        "prose that describes the limit without claiming arrival",
        ACTIONS,
        "a weaker one than \"your element was\ntouched\"",
        "a weaker one than any claim about what the element received",
        False,
    ),
]


def holder(path: pathlib.Path, text: str) -> pathlib.Path:
    """The file of `path`'s module tree that holds `text`: act.rs, or a file under act/."""
    tree = [path, *sorted(path.with_suffix("").rglob("*.rs"))] if path.suffix == ".rs" else [path]
    return next((p for p in tree if text in p.read_text(encoding="utf-8")), path)


def moved_into_the_tree() -> "str | None":
    """The aim sentence only in a file under act/: still found. None when it passes."""
    src = holder(CLI, "aimed inside")
    original = src.read_text(encoding="utf-8")
    line = next((l for l in original.splitlines(keepends=True) if "aimed inside" in l), None)
    if line is None:
        return "the aim sentence is in no file of act.rs's tree — this case tested nothing"
    probe = CLI.with_suffix("") / "zz_moved_probe.rs"
    made_dir = not probe.parent.exists()
    probe.parent.mkdir(exist_ok=True)
    try:
        src.write_text(original.replace(line, "", 1), encoding="utf-8")
        probe.write_text(line, encoding="utf-8")
        result = subprocess.run(GATE, capture_output=True, text=True)
    finally:
        src.write_text(original, encoding="utf-8")
        probe.unlink()
        if made_dir:
            probe.parent.rmdir()
    if result.returncode != 0:
        return f"the sentence moved to {probe} was not found:\n{result.stdout}"
    print("  the aim sentence moved under act/ → allowed")
    return None


def driver_files_split_from_lib() -> "str | None":
    """An arrival claim in a file split out of the driver's lib.rs is read; one in aim.rs,
    which the list does not name, is not. None when both hold."""
    said = "    /// landed inside the element\n"
    for rel, must_refuse in (("crates/smix-driver/src/ios_driver/touch.rs", True),
                             ("crates/smix-driver/src/aim.rs", False)):
        path = pathlib.Path(rel)
        if not path.exists():
            return f"{rel} does not exist — this case tested nothing"
        original = path.read_text(encoding="utf-8")
        try:
            path.write_text(said + original, encoding="utf-8")
            result = subprocess.run(GATE, capture_output=True, text=True)
        finally:
            path.write_text(original, encoding="utf-8")
        if must_refuse and (result.returncode == 0 or rel not in result.stdout):
            return f"'landed inside' in {rel} was not named:\n{result.stdout}"
        if not must_refuse and result.returncode != 0:
            return f"'landed inside' in {rel}, a file the list does not name, was refused:\n{result.stdout}"
        print(f"  'landed inside' in {rel} → {'refused' if must_refuse else 'allowed'}")
    return None


def main() -> int:
    failures = []
    moved = moved_into_the_tree()
    if moved:
        failures.append(f"the aim sentence in a file under act/: {moved}")
    split = driver_files_split_from_lib()
    if split:
        failures.append(f"the driver's lib.rs split into files: {split}")

    for name, path, before, after, must_refuse in CASES:
        path = holder(path, before)
        original = path.read_text(encoding="utf-8")
        if before not in original:
            failures.append(f"{name}: the search string is not in {path} — this case tested nothing")
            continue
        path.write_text(original.replace(before, after, 1), encoding="utf-8")
        changed = path.read_text(encoding="utf-8") != original
        result = subprocess.run(GATE, capture_output=True, text=True)
        path.write_text(original, encoding="utf-8")

        if not changed:
            failures.append(f"{name}: the file came back unchanged")
        elif must_refuse and result.returncode == 0:
            failures.append(f"{name}: the gate stayed green — nothing depends on that rule")
        elif not must_refuse and result.returncode != 0:
            failures.append(f"{name}: the gate refused correct prose\n{result.stdout}")
        else:
            verdict = "refused" if result.returncode else "allowed"
            print(f"  {name} → {verdict}")

    if failures:
        print("a-tap-proves-aim-not-arrival.test: FAILED")
        for f in failures:
            print(f"  - {f}")
        return 1

    print(f"a-tap-proves-aim-not-arrival.test: {len(CASES) + 3} cases pass")
    return 0


if __name__ == "__main__":
    sys.exit(main())
