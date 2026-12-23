#!/usr/bin/env python3
"""What `a-runner-read-s-cause-is-read-in-one-place.py` must answer.

Its subject: a handler of a runner read's error that writes a cause of its
own, where every other read takes it from `smix_driver::transport_cause`.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GATE = os.path.join(ROOT, "scripts", "dev", "a-runner-read-s-cause-is-read-in-one-place.py")

CLIENT = "".join(
    f"impl C {{ pub async fn {n}(&self) -> Result<u8, RunnerTransportError> "
    f"{{ self.json_get(\"/{n}\").await }} }}\n"
    for n in ("tree", "shot", "keys", "space", "look")
) + "impl C { pub async fn tap(&self) -> Result<u8, RunnerTransportError> { self.post(\"/tap\").await } }\n"

MUST_FLAG = {
    "a map_err closure naming a cause": (
        "fn a(c: &C) -> R { c.tree().await.map_err(|e| said(Cause::Host, e)) }\n"
    ),
    "an Err arm naming a cause": (
        "fn b(c: &C) -> R { match c.shot().await { Ok(v) => v, Err(e) => { fail(Cause::Smix, e) } } }\n"
    ),
    "a function given a runner error naming a cause": (
        "fn d(e: RunnerTransportError) -> Failure { said(Cause::Smix, e) }\n"
    ),
}

MUST_PASS = {
    "the one translation": (
        "fn a(c: &C) -> R { c.tree().await.map_err(|e| said(transport_cause(&e), e)) }\n"
    ),
    "an action's handler": (
        "fn t(c: &C) -> R { c.tap().await.map_err(|e| said(Cause::Host, e)) }\n"
        "fn a(c: &C) -> R { c.tree().await.map_err(|e| said(transport_cause(&e), e)) }\n"
    ),
    "a cause outside the handler": (
        "fn f(c: &C) -> R { let v = c.keys().await.map_err(|e| own(&e))?; said(Cause::Flow, v) }\n"
    ),
}

problems: list[str] = []


def verdict(client: str, body: str) -> tuple[int, str]:
    with tempfile.TemporaryDirectory() as t:
        for rel, text in (("crates/smix-runner-client/src/lib.rs", client),
                          ("crates/demo/src/lib.rs", body)):
            path = os.path.join(t, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as fh:
                fh.write(text)
        r = subprocess.run([sys.executable, GATE, "--root", t], capture_output=True, text=True)
        return r.returncode, r.stdout + r.stderr


for name, body in MUST_FLAG.items():
    rc, out = verdict(CLIENT, body)
    if rc != 1 or "sets `Cause::" not in out:
        problems.append(f"not flagged: {name} (rc {rc}): {out}")
for name, body in MUST_PASS.items():
    rc, out = verdict(CLIENT, body)
    if rc != 0:
        problems.append(f"flagged: {name} (rc {rc}): {out}")
rc, out = verdict("", MUST_PASS["the one translation"])
if rc != 1 or "reading air" not in out:
    problems.append(f"no reads in the client was not called reading air (rc {rc}): {out}")
rc, out = verdict(CLIENT, "fn n() {}\n")
if rc != 1 or "no handler" not in out:
    problems.append(f"no handler anywhere was not called reading air (rc {rc}): {out}")

if problems:
    print("a-runner-read-s-cause-is-read-in-one-place.test: FAIL")
    for p in problems:
        print(f"  {p}")
    sys.exit(1)
print(
    f"a-runner-read-s-cause-is-read-in-one-place.test: {len(MUST_FLAG)} shapes flagged, "
    f"{len(MUST_PASS)} passed, 2 empty inputs refused"
)
