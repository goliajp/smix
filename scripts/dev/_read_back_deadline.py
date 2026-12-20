"""What a differing read is worth at the end of its looking: the ledger's `at the deadline`."""

import re
import subprocess

from _rust_production import balanced, strip_comments

# what a differing read is worth at a deadline: read once, one of two values
# so that two looks not as asked are the same, or held against the look before
DEADLINES = ("one-look", "two-valued", "compares")
JUDGED_CLASSES = ("D", "by-ending")
LOOKS_AGAIN = re.compile(r"\bsleep\s*\(|\b(?:until|until_for|until_it_stays|until_settled"
                         r"|until_kept_or_settled)\s*\(")
JUDGES_TWO = re.compile(r"\bUnverified::(?:at_the_deadline|as_it_ended)\s*\(")
PINNED_BY = re.compile(r"\btest: (\w+)$")


def looks_again(source):
    """Whether the function around a place looks again: it, or one of this file it calls."""
    functions = [(name[1], start, end) for name in re.finditer(r"\bfn\s+(\w+)", source)
                 for start, end in body_after(source, name.end())]
    polls = {name for name, start, end in functions if LOOKS_AGAIN.search(source, start, end)}
    calls = re.compile(rf"\b(?:{'|'.join(polls) or '(?!)'})\s*\(")

    def at(place):
        around = [(start, end) for _, start, end in functions if start <= place < end]
        return any(LOOKS_AGAIN.search(source, start, end) or calls.search(source, start, end)
                   for start, end in around)
    return at


def judges_two(source):
    """Whether the function around a place holds its last look against the one before."""
    bodies = [body for name in re.finditer(r"\bfn\s+\w+", source)
              for body in body_after(source, name.end())]
    return lambda place: any(JUDGES_TWO.search(source, start, end)
                             for start, end in bodies if start <= place < end)


def body_after(source, name_end):
    brace = re.compile(r"[{;]").search(source, name_end)
    if brace and brace[0] == "{":
        yield brace.start(), balanced(source, brace.start())


def check_deadline(root, row, problems):
    if row.classification not in JUDGED_CLASSES:
        if row.deadline != "-":
            problems.append(f"{row.location}: class {row.classification} has no deadline to judge at")
        return
    if row.deadline not in DEADLINES:
        problems.append(f"{row.location}: at the deadline needs one of {', '.join(DEADLINES)}")
    elif row.deadline == "one-look" and row.classification == "by-ending":
        problems.append(f"{row.location}: a site judged by its last two looks is not one-look")
    elif row.deadline in ("two-valued", "compares"):
        pinned = PINNED_BY.search(row.reason)
        if not pinned and row.deadline == "two-valued":
            problems.append(f"{row.location}: two-valued ends its sentence with test: <name>")
        elif pinned and not names_a_test(root, pinned[1]):
            problems.append(f"{row.location}: no test is named {pinned[1]}")


def check_site_deadline(site, row, problems):
    if row.deadline == "one-look" and site.looks_again:
        problems.append(f"{site.location}: {row.location} says one-look and the function "
                        "looks again")
    if row.deadline == "compares" and not site.judges_two and not PINNED_BY.search(row.reason):
        problems.append(f"{site.location}: {row.location} says compares and the function does not "
                        "hold two looks against each other: end the sentence with test: <name>")


def names_a_test(root, name):
    """Whether a function of this name carries `#[test]` or `#[tokio::test]`."""
    found = subprocess.run(
        ["git", "grep", "-lE", rf"fn {name}\(", "--", "crates/*.rs"],
        cwd=root, capture_output=True, text=True,
    )
    test = re.compile(rf"#\[(?:tokio::)?test(?:\([^\]]*\))?\]\s*(?:#\[[^\]]*\]\s*)*"
                      rf"(?:async\s+)?fn\s+{name}\(")
    return any(test.search(strip_comments((root / path).read_text(encoding="utf-8")))
               for path in found.stdout.splitlines())
