"""The read-back ledger, scripts/dev/read-backs.tsv: one row per production read-back decision."""

from typing import NamedTuple

LEDGER = "scripts/dev/read-backs.tsv"


class Row(NamedTuple):
    path: str
    constructor: str
    classification: str
    whose: str
    read: str
    line: str
    deadline: str
    reason: str
    number: int

    @property
    def key(self):
        return self.path, self.constructor, self.line, self.whose

    @property
    def location(self):
        return f"{LEDGER}:{self.number}"


def read_ledger(root, problems):
    file = root / LEDGER
    if not file.is_file():
        problems.append(f"{LEDGER}: ledger is missing")
        return
    for number, line in enumerate(file.read_text(encoding="utf-8").splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 8 or any(not field.strip() for field in fields):
            problems.append(f"{LEDGER}:{number}: expected eight nonempty TSV columns")
        else:
            yield Row(*fields, number)
