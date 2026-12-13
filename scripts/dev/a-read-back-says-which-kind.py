#!/usr/bin/env python3
"""Reconcile production read-back decisions with scripts/dev/read-backs.tsv."""

import argparse
import re
import subprocess
from collections import Counter, defaultdict
from itertools import zip_longest
from pathlib import Path
from typing import NamedTuple

from _rust_production import balanced, strip_comments, without_test_items

ROOT = Path(__file__).resolve().parents[2]
LEDGER = "scripts/dev/read-backs.tsv"
CAUSE_FILE = "crates/smix-error/src/cause.rs"
TREES = (
    "crates/smix-cli/src", "crates/smix-mcp/src", "crates/smix-adapter-maestro/src",
    "crates/smix-target/src", "crates/smix-sdk/src", "crates/smix-driver/src",
    "crates/smix-runner-wire/src",
)
DEFINITION_FILES = (
    "crates/smix-driver/src/looked/unverified.rs",
    "crates/smix-cli/src/outcome/verified.rs",
    "crates/smix-target/src/environment.rs",
)
MCP_READ_BACK = "crates/smix-mcp/src/read_back.rs"
CONSTRUCTOR_FILES = (*DEFINITION_FILES, MCP_READ_BACK)

CONSTRUCTORS = {
    "unread": "unread", "still_changing": "unread", "read_failed": "unread",
    "differs": "differs", "differs_allowed_by": "allowed", "as_it_ended": "as-ended",
}
UNREAD_CLASSES = ("R", "by-design", "failed", "true-by-design", "passes-on", "temporary")
VALUE_CLASSES = {"differs": ("D", "carried"), "allowed": ("allowed",), "as-ended": ("by-ending",)}
CLASSES = {"unread": UNREAD_CLASSES, **VALUE_CLASSES}
CAUSES = ("smix", "app", "host", "device", "server", "flow", "carried")
READ_FORMS = ("flag", "word", "of", "chars", "from")
CTOR_NAMES = "|".join(name for name in CONSTRUCTORS if name != "read_failed")
SITE = re.compile(rf"\b(?:(?:Verified|Unverified|ReadBack|Self)::(?:{CTOR_NAMES})|Miss::read_failed)\b")
VARIANT = re.compile(r"\b(Verified|Unverified|ReadOutcome)::(?:Unread|Differs)\b")
RETIRED = re.compile(r"\b(?:Verified::No|ReadBack::unverified|fn\s+unverified)\b")
QUALIFIED = r"(?:::)?(?:[A-Za-z_]\w*::)*"
READ = re.compile(rf"{QUALIFIED}ReadValue::(\w+)\s*\(")
STRING_LITERAL = re.compile(r'"(?:\\.|[^"\\])*"', re.S)
FROM = re.compile(r"from ([^\s:]+)::((?:\w+::)?\w+)")
ARG_TOKEN = re.compile(r'"(?:\\.|[^"\\])*"|\x27(?:\\.|[^\x27\\])\x27|[([{,]', re.S)
HEADER = ("# file\tconstructor\tclass\twhose\tread\tsource line, trimmed\t"
          "what the sentence says (checked by scripts/dev/a-read-back-says-which-kind.py)")


class Site(NamedTuple):
    path: str
    constructor: str
    whose: str
    read: str
    line: str
    number: int
    classification: str

    @property
    def key(self):
        return self.path, self.constructor, self.line, self.whose

    @property
    def location(self):
        return f"{self.path}:{self.number}"

    def tsv(self):
        return "\t".join((*self[:2], self.classification, self.whose, self.read, self.line, ""))


class Row(NamedTuple):
    path: str
    constructor: str
    classification: str
    whose: str
    read: str
    line: str
    reason: str
    number: int

    @property
    def key(self):
        return self.path, self.constructor, self.line, self.whose

    @property
    def location(self):
        return f"{LEDGER}:{self.number}"


def production(source):
    return without_test_items(strip_comments(source))


def tracked(root):
    listing = subprocess.run(
        ["git", "ls-files", "-z", "--", *TREES], cwd=root, check=True,
        capture_output=True, text=True,
    ).stdout
    return (path for path in listing.split("\0")
            if path.endswith(".rs") and Path(path).name != "tests.rs"
            and "tests" not in Path(path).parts[2:-1])


def bodies(source, names):
    for name in re.finditer(rf"\bfn\s+(?:{names})\s*\(", source):
        start = balanced(source, name.end() - 1)
        brace = re.search(r"[{;]", source[start:])
        if brace and brace[0] == "{":
            opening = start + brace.start()
            yield opening, balanced(source, opening)


def outside_constructors(path, source, stats, problems):
    if path not in CONSTRUCTOR_FILES:
        return source
    parts, start = [], 0
    for opening, end in bodies(source, CTOR_NAMES):
        stats["bodies"] += 1
        if re.search(r"\bCause::", source[opening:end]):
            line = source.count("\n", 0, opening) + 1
            problems.append(f"{path}:{line}: write Cause:: at the call site, outside constructor bodies")
        parts.extend((source[start:opening], re.sub(r"[^\n]", " ", source[opening:end])))
        start = end
    return "".join((*parts, source[start:]))


def arguments(source, opening):
    end = balanced(source, opening) - 1
    start = cursor = opening + 1
    while token := ARG_TOKEN.search(source, cursor, end):
        cursor = token.end()
        if token[0] in ("(", "[", "{"):
            cursor = balanced(source, token.start())
        elif token[0] == ",":
            yield " ".join(source[start:token.start()].split())
            start = cursor
    if source[start:end].strip():
        yield " ".join(source[start:end].split())


def cause_word(expression):
    if cause := re.fullmatch(rf"{QUALIFIED}Cause::(\w+)", expression):
        return cause[1].lower()
    if code := re.fullmatch(rf"{QUALIFIED}FailureCode::(\w+)\.usual_cause\(\)", expression):
        return f"code:{code[1]}"
    return "carried"


def provisional_class(name, whose):
    if name == "read_failed":
        return "failed"
    constructor = CONSTRUCTORS[name]
    if constructor == "differs" and whose == "carried":
        return "carried"
    return CLASSES[constructor][0]


def scan_sites(path, raw, source, stats, problems):
    lines = raw.splitlines()
    for hit in SITE.finditer(source):
        owner, name = hit[0].split("::")
        if owner == "Self" and path != MCP_READ_BACK:
            continue
        call = re.match(r"\s*\(", source[hit.end():])
        if not call and name == "read_failed":
            continue
        number = source.count("\n", 0, hit.start()) + 1
        location = f"{path}:{number}"
        if not call:
            stats["handed"] += 1
            if name != "unread":
                problems.append(f"{location}: {hit[0]} must be called at the site")
                continue
        constructor = CONSTRUCTORS[name]
        whose = read = "-"
        if constructor != "unread":
            args = list(arguments(source, hit.end() + call.end() - 1))
            cause_index = 0 if constructor == "differs" else 1
            if len(args) <= cause_index + 1:
                problems.append(f"{location}: {hit[0]} needs a cause and a read value")
                continue
            cause = args[cause_index]
            whose, read = cause_word(cause), args[cause_index + 1]
            if whose == "carried" and re.search(r"\bCause::Unknown\b", cause):
                problems.append(f"{location}: a carried cause expression contains Cause::Unknown")
        yield Site(path, constructor, whose, read, lines[number - 1].strip(),
                   number, provisional_class(name, whose))


def outcome_read(source, hit, matches_macros):
    start = source.rfind("\n", 0, hit.start()) + 1
    end = source.find("\n", hit.end())
    if end == -1:
        end = len(source)
    before = source[start:hit.start()].rstrip()
    after = source[hit.end():end]
    line = (before + hit[0] + after).strip()
    return (
        "=>" in after or line.startswith("|") or line.endswith("|")
        or source[end:].lstrip().startswith("|") or before.endswith(("==", "!="))
        or any(begin < hit.start() < finish for begin, finish in matches_macros)
    )


def check_variants(path, source, stats, problems):
    macros = [(match.end() - 1, balanced(source, match.end() - 1))
              for match in re.finditer(r"\bmatches!\s*\(", source)]
    for hit in VARIANT.finditer(source):
        if hit[1] == "ReadOutcome" and outcome_read(source, hit, macros):
            continue
        if path in DEFINITION_FILES:
            stats[path] += 1
        else:
            stats["variants outside"] += 1
            line = source.count("\n", 0, hit.start()) + 1
            problems.append(f"{path}:{line}: {hit[0]} belongs in its definition file")


def scan(root, stats, problems):
    for path in tracked(root):
        raw = (root / path).read_text(encoding="utf-8")
        source = production(raw)
        for retired in RETIRED.finditer(source):
            number = source.count("\n", 0, retired.start()) + 1
            problems.append(f"{path}:{number}: retired spelling {retired[0]}")
        stats["unread definitions"] += len(re.findall(r"\bfn\s+unread\b", source))
        check_variants(path, source, stats, problems)
        yield from scan_sites(path, raw, outside_constructors(path, source, stats, problems),
                              stats, problems)


def file_source(root, path):
    file = root / path
    return production(file.read_text(encoding="utf-8")) if file.is_file() else ""


def code_causes(root):
    mapping = defaultdict(list)
    source = impl_source(file_source(root, CAUSE_FILE), "FailureCode")
    for start, end in bodies(source, "usual_cause"):
        for codes, word in re.findall(r"((?:FailureCode::\w+\s*\|\s*)*FailureCode::\w+)"
                                      r"\s*=>\s*Cause::(\w+)", source[start:end]):
            for code in re.findall(r"FailureCode::(\w+)", codes):
                mapping[code].append(word.lower())
    return mapping


def count_cause(where, whose, mapping, stats, problems):
    word = whose
    if whose.startswith("code:"):
        code = whose.removeprefix("code:")
        choices = mapping[code]
        if len(choices) != 1:
            problems.append(f"{where}: {whose} resolves through {len(choices)} usual_cause arms")
            return
        word = choices[0]
        stats[whose] += 1
    if word == "unknown":
        stats["unknown"] += 1
    if word not in CAUSES:
        problems.append(f"{where}: cause {whose} resolves to forbidden {word}")
    else:
        stats[word] += 1


def read_ledger(root, problems):
    file = root / LEDGER
    if not file.is_file():
        problems.append(f"{LEDGER}: ledger is missing")
        return
    for number, line in enumerate(file.read_text(encoding="utf-8").splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 7 or any(not field.strip() for field in fields):
            problems.append(f"{LEDGER}:{number}: expected seven nonempty TSV columns")
        else:
            yield Row(*fields, number)


def impl_source(source, owner):
    sections = []
    for impl in re.finditer(rf"\bimpl\s+{owner}\s*\{{", source):
        start = impl.end() - 1
        sections.append(source[start:balanced(source, start)])
    return "\n".join(sections)


def check_source(root, text, location, purpose, problems):
    origin = FROM.match(text)
    if not origin or (purpose == "read" and origin.end() != len(text)):
        problems.append(f"{location}: {purpose} needs from <path>::<name>")
        return
    path, qualified = origin.groups()
    source = file_source(root, path)
    if not (root / path).is_file():
        problems.append(f"{location}: source file {path} does not exist")
        return
    owner, _, name = qualified.rpartition("::")
    scope = impl_source(source, owner) if owner else source
    if purpose == "read":
        parameter = re.search(rf"\b{name}\s*:\s*&?\s*ReadValue\b", scope)
        function = re.search(rf"\bfn\s+{name}\b", scope)
        if not (parameter or function):
            problems.append(f"{location}: {path} lacks function or ReadValue parameter {qualified}")
        if not re.search(r"\bReadValue\b", source):
            problems.append(f"{location}: {path} never names ReadValue")
    else:
        functions = list(bodies(scope, name))
        if not functions:
            problems.append(f"{location}: {path} lacks function {qualified}")
        if any(re.search(r"\bCause::Unknown\b", scope[start:end]) for start, end in functions):
            problems.append(f"{location}: {path}::{qualified} holds Cause::Unknown")


def check_row(root, row, problems):
    if row.classification not in CLASSES.get(row.constructor, ()):
        problems.append(f"{row.location}: constructor {row.constructor} disagrees with class "
                        f"{row.classification}")
    if row.constructor == "unread":
        valid = row.whose == "-"
        if row.read != "-":
            problems.append(f"{row.location}: unread needs '-' for read")
    elif row.classification == "carried":
        valid = row.whose == "carried"
        check_source(root, row.reason, row.location, "cause", problems)
    else:
        valid = row.whose in CAUSES[:-1] or re.fullmatch(r"code:\w+", row.whose)
    if not valid:
        problems.append(f"{row.location}: class {row.classification} cannot have cause {row.whose}")
    if row.classification == "temporary" and not re.match(r"until \S+:", row.reason):
        problems.append(f"{row.location}: temporary needs until <step>:")


def check_value(root, site, row, stats, problems):
    value = site.read
    if re.search(r"\b(?:format|format_args)\s*!|\bwhy\b", value) or any(
        " " in literal[0] for literal in STRING_LITERAL.finditer(value)
    ):
        problems.append(f"{site.location}: a sentence dressed as a value: {value}")
    if re.fullmatch(rf"{QUALIFIED}ReadValue::of\s*\(\s*serde_json::Value::Null\s*,?\s*\)", value):
        problems.append(f"{site.location}: ReadValue::of requires a non-null value: {value}")
    form = READ.match(value)
    if form:
        if form[1] in READ_FORMS[:-1]:
            stats[form[1]] += 1
        else:
            problems.append(f"{site.location}: unrecognized ReadValue constructor: {value}")
        if row and row.read != value:
            problems.append(f"{site.location}: code read {value}; {row.location} has {row.read}")
    elif row:
        if row.read.startswith("from "):
            stats["from"] += 1
            check_source(root, row.read, row.location, "read", problems)
        else:
            problems.append(f"{site.location}: a value with no source: write it at the site, "
                            "or name where it is built")


def pair_values(found, listed):
    # The same constructor line can lead into different values on subsequent lines.
    by_value = defaultdict(list)
    for row in reversed(listed):
        by_value[row.read].append(row)
    exact, unmatched = [], []
    for site in found:
        matching = by_value[site.read]
        if matching:
            exact.append((site, matching.pop()))
        else:
            unmatched.append(site)
    remainder = sorted((row for rows in by_value.values() for row in rows),
                       key=lambda row: row.number)
    return exact + list(zip_longest(unmatched, remainder))


def compare(root, sites, rows, stats, problems):
    code = defaultdict(list)
    ledger = defaultdict(list)
    for site in sites:
        code[site.key].append(site)
    for row in rows:
        ledger[row.key].append(row)
        check_row(root, row, problems)
    mapping = code_causes(root)
    for key in sorted(code.keys() | ledger.keys()):
        for site, row in pair_values(code[key], ledger[key]):
            if site is None:
                problems.append(f"{row.location}: row has no site ({row.constructor}, {row.whose}): "
                                f"{row.path}: {row.line}")
                if row.whose.startswith("code:"):
                    count_cause(row.location, row.whose, mapping, Counter(), problems)
                continue
            if row is None:
                problems.append(f"{site.location}: site has no row ({site.constructor}, {site.whose}): "
                                f"{site.line}")
            if site.constructor != "unread":
                count_cause(site.location, site.whose, mapping, stats, problems)
                check_value(root, site, row, stats, problems)
            elif row and site.classification == "failed" and row.classification != "failed":
                problems.append(f"{row.location}: Miss::read_failed requires class failed")


def report(root, sites, rows, stats, problems):
    for path in DEFINITION_FILES:
        if not (root / path).is_file():
            problems.append(f"definition file is missing: {path}")
        if not stats[path]:
            problems.append(f"variants named: 0 in {path}")
    variant_count = sum(stats[path] for path in DEFINITION_FILES)
    print(f"variants named: {variant_count} in {len(DEFINITION_FILES)} definition files, "
          f"{stats['variants outside']} elsewhere")
    print(f"constructor bodies left out: {stats['bodies']}")
    if not stats["bodies"]:
        problems.append("0 constructor bodies left out")
    print(f"handed on as a function: {stats['handed']}")
    if stats["unread definitions"] < 3:
        problems.append(f"expected at least 3 fn unread definitions, found {stats['unread definitions']}")

    valued = sum(site.constructor != "unread" for site in sites)
    codes = sorted(key.removeprefix("code:") for key in stats if key.startswith("code:"))
    code_count = sum(stats[f"code:{code}"] for code in codes)
    cause_counts = ", ".join(f"{word} {stats[word]}" for word in CAUSES)
    print(f"causes: {cause_counts}; unknown {stats['unknown']} "
          f"(by code: {code_count} of them, {', '.join(codes)})")
    if not valued or sum(stats[word] for word in CAUSES) != valued:
        problems.append(f"causes must account for all {valued} value sites, with at least one found")
    print("read values: " + ", ".join(f"{stats[form]} {form}" for form in READ_FORMS))
    if not valued or sum(stats[form] for form in READ_FORMS) != valued:
        problems.append(f"read values must account for all {valued} value sites, with at least one found")

    classes = Counter(row.classification for row in rows)
    unread = sum(classes[name] for name in UNREAD_CLASSES)
    unread_counts = ", ".join(f"{classes[name]} {name}" for name in UNREAD_CLASSES)
    value_classes = [name for names in VALUE_CLASSES.values() for name in names]
    other_counts = ", ".join(f"{classes[name]} {name}" for name in value_classes)
    print(f"read-backs: {len(sites)} sites: {unread} unread ({unread_counts}), {other_counts}")
    if not sites or unread + sum(classes[name] for name in value_classes) != len(sites):
        problems.append(f"read-backs: row totals do not account for {len(sites)} sites")
    print(f"temporary: {classes['temporary']}")
    for row in rows:
        if row.classification == "temporary":
            print(f"  {row.path}: {row.line} {row.reason}")


def check(root, sites, stats, problems):
    rows = list(read_ledger(root, problems))
    compare(root, sites, rows, stats, problems)
    report(root, sites, rows, stats, problems)
    for problem in problems:
        print(problem)
    return int(bool(problems))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list", action="store_true", help="print draft ledger rows as TSV")
    args = parser.parse_args()
    stats, problems = Counter(), []
    sites = list(scan(ROOT, stats, problems))
    if args.list:
        if not sites:
            problems.append("0 read-back sites to list")
        if problems:
            parser.exit(1, "\n".join(problems) + "\n")
        print(HEADER)
        for site in sites:
            print(site.tsv())
        return 0
    return check(ROOT, sites, stats, problems)


if __name__ == "__main__":
    raise SystemExit(main())
