#!/usr/bin/env python3
"""Files and functions over the size limit may only get shorter.

A source file stays within 500 lines and a function within 200. The ones
already over are listed in `scripts/dev/size-ceilings.tsv`, one line each:
`file` or `fn`, the key, and the line count it may not exceed. A listed
entry that shrinks must have its ceiling lowered to the new count, and one
that is back within the limit (or gone) must be removed, so the list keeps
saying what the tree holds.

Read from `git ls-files`: rs, swift, kt, ts, py, sh. Left out are files
that are wholly tests (under a `tests/` directory, `tests.rs`, `*.test.*`,
`*.selftest.sh`) and the two UniFFI outputs marked `// CODEGEN: uniffi` on line one.
A Rust file's trailing `#[cfg(test)] mod tests` block, or its
`#[cfg(test)] mod tests;` declaration, is not production code and is not
counted. Functions are measured in rs, swift, kt and ts,
from the signature line to the closing brace, after comments, strings and
character literals are blanked so a brace inside one is not counted.

    python3 scripts/dev/sizes-only-shrink.py [--root DIR] [--write-ceilings]
"""

import argparse
import os
import re
import subprocess
import sys

FILE_LIMIT = 500
FN_LIMIT = 200
EXTS = (".rs", ".swift", ".kt", ".ts", ".py", ".sh")
FN_EXTS = (".rs", ".swift", ".kt", ".ts")
CEILINGS = os.path.join("scripts", "dev", "size-ceilings.tsv")
UNIFFI_OUTPUTS = {
    "swift-bridge/Sources/SmixCoreFFIBindings/Generated/smix.swift",
    "android-runner/sdk/src/main/kotlin/uniffi/smix/smix.kt",
}
TEST_BLOCK = re.compile(
    r"^#\[cfg\(test\)\]\n(#\[allow\([^)]*\)\][^\n]*\n)?mod tests \{\n.*?^\}\n", re.M | re.S
)
# a test module kept in its own file: the declaration is not production either
TEST_DECL = re.compile(r"^#\[cfg\(test\)\]\nmod tests;\n", re.M)
SIGNATURE = {
    ".rs": re.compile(r"\bfn\s+([A-Za-z_]\w*)"),
    ".swift": re.compile(r"\bfunc\s+([A-Za-z_]\w*)"),
    ".kt": re.compile(r"\bfun\s+(?:<[^>]*>\s*)?(?:[\w.]+\.)?([A-Za-z_]\w*)(?=\s*\()"),
    ".ts": re.compile(r"\bfunction\s*\*?\s*([A-Za-z_$][\w$]*)"),
}
# a declaration without a body ends where the next one starts
NEXT_DECL = re.compile(r"\b(?:fn|func|fun|var|let|val|case|init|function)\b")


def is_test(rel):
    name = os.path.basename(rel)
    return ("/tests/" in f"/{rel}" or name == "tests.rs" or ".test." in name
            or name.endswith(".selftest.sh"))


def production(rel, text):
    if not rel.endswith(".rs"):
        return text
    for rx in (TEST_BLOCK, TEST_DECL):
        m = rx.search(text)
        text = text[: m.start()] + text[m.end():] if m else text
    return text


def _quoted(src, i, out, quote, raw_hashes=None):
    """Blank a string starting at src[i] (its opening delimiter); return the index after it."""
    n = len(src)
    hashes = raw_hashes or ""
    close = quote + hashes
    j = i
    while j < n:
        if raw_hashes is None and src[j] == "\\":
            j += 2
            continue
        if src.startswith(close, j):
            j += len(close)
            break
        j += 1
    for k in range(i, min(j, n)):
        if src[k] != "\n":
            out[k] = " "
    return j


def blank(src, ext):
    """The source with comments, strings and char literals turned to spaces, lines kept."""
    out = list(src)
    n = len(src)
    i = 0
    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            for k in range(i, j):
                out[k] = " "
            i = j
        elif src.startswith("/*", i):
            depth, j = 0, i
            while j < n:
                if src.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif src.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                    if depth == 0 or ext == ".ts":
                        break
                else:
                    j += 1
            for k in range(i, min(j, n)):
                if src[k] != "\n":
                    out[k] = " "
            i = j
        elif ext == ".rs" and re.match(r"(?<![\w])b?r#*\"", src[i:i + 40]) and (
            i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")
        ):
            m = re.match(r"b?r(#*)\"", src[i:])
            i = _quoted(src, i + m.end(), out, '"', m.group(1))
        elif ext == ".swift" and re.match(r"#+\"", src[i:i + 40]):
            m = re.match(r"(#+)(\"\"\"|\")", src[i:])
            i = _quoted(src, i + m.end(), out, m.group(2), m.group(1))
        elif ext in (".swift", ".kt") and src.startswith('"""', i):
            i = _quoted(src, i + 3, out, '"""', "" if ext == ".kt" else None)
        elif c == '"' or (ext == ".ts" and c in "'`"):
            i = _quoted(src, i + 1, out, c)
        elif c == "'" and ext in (".rs", ".kt"):
            m = re.match(r"'(\\(?:u\{[0-9a-fA-F]+\}|u[0-9a-fA-F]{4}|x[0-9a-fA-F]{2}|.)|[^\\\n])'", src[i:i + 16])
            if m:
                for k in range(i, i + m.end()):
                    out[k] = " "
                i += m.end()
            else:
                i += 1  # a lifetime
        else:
            i += 1
    return "".join(out)


def functions(rel, text):
    """(name, lines) for every function with a body."""
    ext = os.path.splitext(rel)[1]
    src = blank(text, ext)
    found = []
    for m in SIGNATURE[ext].finditer(src):
        name = m.group(1)
        if name == "interface":
            continue
        depth, j, body = 0, m.end(), None
        while j < len(src):
            ch = src[j]
            if ch in "([":
                depth += 1
            elif ch in ")]":
                depth -= 1
            elif depth == 0 and ch == "{":
                body = j
                break
            elif depth == 0 and (ch == ";" or (ch == "=" and ext == ".kt" and src[j + 1] != ">")):
                break
            elif depth == 0 and ch == "}":
                break
            elif depth == 0 and ext != ".rs" and NEXT_DECL.match(src, j) and j > m.end():
                if not src[j - 1].isalnum():
                    break
            j += 1
        if body is None:
            continue
        level, k = 0, body
        while k < len(src):
            if src[k] == "{":
                level += 1
            elif src[k] == "}":
                level -= 1
                if level == 0:
                    break
            k += 1
        start = src.count("\n", 0, m.start())
        end = src.count("\n", 0, k)
        found.append((name, end - start + 1))
    return found


def measure(root, marker_errors=None):
    out = subprocess.run(["git", "ls-files"], cwd=root, capture_output=True, text=True,
                         check=True).stdout.split("\n")
    listed = [f for f in out if f.endswith(EXTS) and not is_test(f)]
    files = [f for f in listed if os.path.isfile(os.path.join(root, f))]
    sizes = {}
    for rel in files:
        with open(os.path.join(root, rel), encoding="utf-8") as fh:
            text = fh.read()
        marked = text.startswith("// CODEGEN: uniffi\n")
        if rel in UNIFFI_OUTPUTS:
            if marked:
                continue
            if marker_errors is not None:
                marker_errors.append(f"{rel}: missing first-line UniFFI generation marker")
        elif marked and marker_errors is not None:
            marker_errors.append(f"{rel}: not a managed UniFFI output")
        prod = production(rel, text)
        sizes[("file", rel)] = prod.count("\n")
        if rel.endswith(FN_EXTS):
            seen = {}
            for name, n in functions(rel, prod):
                seen[name] = seen.get(name, 0) + 1
                key = f"{rel}::{name}" + (f"#{seen[name]}" if seen[name] > 1 else "")
                sizes[("fn", key)] = n
    return files, sizes, sorted(set(listed) - set(files))


def read_ceilings(path):
    table, bad = {}, []
    if not os.path.isfile(path):
        return table, bad
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            cols = line.split("\t")
            if len(cols) != 3 or cols[0] not in ("file", "fn") or not cols[2].isdigit():
                bad.append(f"{CEILINGS}:{n}: needs `file` or `fn`, a key and a line count")
                continue
            table[(cols[0], cols[1])] = int(cols[2])
    return table, bad


def judge(sizes, table):
    limit = {"file": FILE_LIMIT, "fn": FN_LIMIT}
    problems = []
    for (kind, key), n in sorted(sizes.items()):
        ceiling = table.get((kind, key))
        if ceiling is None:
            if n > limit[kind]:
                problems.append(f"{key}: {n} lines, over the {limit[kind]}-line {kind} limit "
                                f"and not in the ceiling list — split it")
        elif n > ceiling:
            problems.append(f"{key}: grew from {ceiling} to {n} lines; a {kind} over the "
                            f"limit may only get shorter")
        elif n < ceiling and n > limit[kind]:
            problems.append(f"{key}: {n} lines, below its ceiling of {ceiling}; "
                            f"lower its ceiling to {n}")
    for (kind, key), ceiling in sorted(table.items()):
        n = sizes.get((kind, key))
        if n is None or n <= limit[kind]:
            now = "gone" if n is None else f"{n} lines"
            problems.append(f"{key}: in the ceiling list ({ceiling}) and now {now}, within "
                            f"the limit — remove its line")
    return problems


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=os.path.dirname(os.path.dirname(os.path.dirname(
        os.path.abspath(__file__)))))
    ap.add_argument("--write-ceilings", action="store_true")
    args = ap.parse_args()
    marker_errors = []
    files, sizes, unread = measure(args.root, marker_errors)
    if not files:
        print("sizes-only-shrink: no source file read — this is reading air, not a pass")
        return 1
    path = os.path.join(args.root, CEILINGS)
    if args.write_ceilings and marker_errors:
        print("\n".join(marker_errors))
        return 1
    if args.write_ceilings:
        limit = {"file": FILE_LIMIT, "fn": FN_LIMIT}
        over = sorted((k, key, n) for (k, key), n in sizes.items() if n > limit[k])
        with open(path, "w", encoding="utf-8") as f:
            f.write("# kind\tkey\tlines (may only go down; see sizes-only-shrink.py)\n")
            f.writelines(f"{k}\t{key}\t{n}\n" for k, key, n in over)
        print(f"sizes-only-shrink: wrote {len(over)} ceilings to {CEILINGS}")
        return 0
    table, bad = read_ceilings(path)
    if not os.path.isfile(path):
        bad.append(f"{CEILINGS} is not there — every file over the limit would read as unlisted")
    bad += [f"{rel} is tracked and could not be read" for rel in unread]
    problems = marker_errors + bad + judge(sizes, table)
    fns = sum(1 for k, _ in sizes if k == "fn")
    if problems:
        print(f"sizes-only-shrink: FAIL — {len(problems)} problem(s)")
        for p in problems:
            print(f"  - {p}")
        return 1
    skipped = [rel for rel in files if ("file", rel) not in sizes]
    print(f"sizes-only-shrink: clean — {len(files) - len(skipped)} files and {fns} functions read, "
          f"{len(table)} ceilings held, {len(skipped)} CODEGEN files skipped")
    for rel in skipped:
        print(f"  CODEGEN: {rel}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
