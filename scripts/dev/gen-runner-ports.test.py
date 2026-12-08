#!/usr/bin/env python3
"""Check that changing the wire contract changes the compiled declarations."""
from pathlib import Path
import re
import runpy
from shutil import copy2
from tempfile import TemporaryDirectory

gate = runpy.run_path(str(Path(__file__).with_name("gen-runner-ports.py")))
with TemporaryDirectory() as scratch:
    root = Path(scratch)
    for path in [gate["WIRE"], *(row[1] for row in gate["DECLARATIONS"])]:
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        copy2(gate["ROOT"] / path, root / path)
    wire = root / gate["WIRE"]
    wire.write_text(re.sub(
        r"(pub const DEFAULT_(?:IOS|ANDROID)_RUNNER_PORT: u16 = )(\d+);",
        lambda match: f"{match[1]}{int(match[2]) % 65535 + 1};", wire.read_text()))
    assert gate["generate"](root, check=True) == 1
    assert gate["generate"](root, check=False) == 0
    assert gate["generate"](root, check=True) == 0
    for _, path, declaration, _ in gate["DECLARATIONS"]:
        assert (root / path).read_bytes() != (gate["ROOT"] / path).read_bytes(), path
    swift = root / gate["DECLARATIONS"][0][1]
    swift.write_text(swift.read_text().replace("static let defaultPort:", "static let otherPort:"))
    try:
        gate["generate"](root, check=True)
    except ValueError as error:
        assert str(swift.relative_to(root)) in str(error)
    else:
        raise AssertionError("a missing Swift declaration passed")
