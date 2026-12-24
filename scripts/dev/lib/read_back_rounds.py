"""What the device measurements written in Python share: one bounded command,
one line a reading, and the words that say a thing was not read.

A command keeps its answer as $OUT/<tag>.out and $OUT/<tag>.err and adds a
line to $OUT/commands.tsv with its start, how long it took and its exit.

Needs SMIX (the binary) and OUT (the directory the readings go to).
"""

import json
import os
import re
import shutil
import signal
import subprocess
import time
from dataclasses import dataclass

TIMED_OUT = "timeout"


def out_path(name: str) -> str:
    return os.path.join(os.environ["OUT"], name)


def now_ms() -> int:
    return int(time.time() * 1000)


@dataclass
class Answer:
    rc: object  # the exit status, or TIMED_OUT
    out: str
    err: str
    start_ms: int
    end_ms: int

    @property
    def took_ms(self) -> int:
        return self.end_ms - self.start_ms

    @property
    def said(self) -> dict:
        """the JSON object it printed; {} when it printed none"""
        try:
            said = json.loads(self.out)
        except ValueError:
            return {}
        return said if isinstance(said, dict) else {}

    @property
    def last_words(self) -> str:
        lines = (self.err.strip() or self.out.strip()).splitlines()
        return lines[-1][:300] if lines else ""


def ask(tag: str, secs: float, argv: list) -> Answer:
    """argv in a process group of its own, ended whole at the bound"""
    start = now_ms()
    with open(out_path(f"{tag}.out"), "w+", errors="replace") as out, open(out_path(f"{tag}.err"), "w+", errors="replace") as err:
        try:
            child = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=out, stderr=err, start_new_session=True)
        except OSError as e:
            err.write(str(e))
            rc = 127
        else:
            try:
                rc = child.wait(timeout=max(secs, 0.1))
            except subprocess.TimeoutExpired:
                rc = TIMED_OUT
                end_group(child)
            except BaseException:
                end_group(child)
                raise
        out.seek(0)
        err.seek(0)
        answer = Answer(rc, out.read(), err.read(), start, now_ms())
    with open(out_path("commands.tsv"), "a") as f:
        f.write(f"{start}\t{answer.took_ms}\t{rc}\t{tag}\t{' '.join(map(str, argv))}\n")
    return answer


def end_group(child: subprocess.Popen) -> None:
    for sig in (signal.SIGTERM, signal.SIGKILL):
        try:
            os.killpg(child.pid, sig)
        except ProcessLookupError:
            break
        try:
            child.wait(timeout=3)
        except subprocess.TimeoutExpired:
            continue
    child.wait()


def smix(tag: str, secs: float, *words: str) -> Answer:
    """smix with --json, which stands before a `--`: the words after it are the app's"""
    words = list(words)
    at = words.index("--") if "--" in words else len(words)
    return ask(tag, secs, [os.environ["SMIX"], *words[:at], "--json", *words[at:]])


def reading(words: str) -> None:
    print(f"MEASURE {words}", flush=True)


def unjudged(words: str) -> None:
    print(f"MEASURE-UNJUDGED {words}", flush=True)


def keep(name: str, row: dict) -> None:
    """one line of $OUT/<name>, the file a judge reads"""
    with open(out_path(name), "a") as f:
        f.write(json.dumps(row) + "\n")


def rows_of(path: str) -> list:
    """the rows of a kept file; none when it was never written"""
    try:
        with open(path) as f:
            return [json.loads(line) for line in f if line.strip()]
    except FileNotFoundError:
        return []


def load1() -> float:
    return round(os.getloadavg()[0], 2)


def walk(node: dict):
    yield node
    for child in node.get("children") or []:
        yield from walk(child)


def node_of(tree: dict, ident: str):
    """the first element carrying the id (an Android id by its last part); None when there is none"""
    root = tree.get("root", tree)
    return next((n for n in walk(root) if (n.get("identifier") or "").split("/")[-1] == ident), None)


def words_of(node) -> str:
    return next((node[k] for k in ("label", "title", "text", "value") if (node or {}).get(k)), "")


def says_absent(err: str) -> bool:
    """`defaults` says itself that the key or its domain is not there; the second wording is that of iOS 27"""
    return "does not exist" in err or any(re.search(p, err) for p in (r"Could not find key '.*' in domain '", r"Domain ['(].*[')] not found\."))


def seconds_left(reserve: float = 0) -> float:
    """until MEASURE_END_AT (epoch seconds) less the reserve; endless when the job names none"""
    end = os.environ.get("MEASURE_END_AT")
    return float(end) - time.time() - reserve if end else float("inf")


# passes everything on as it came; of `defaults delete` it keeps the answer too
XCRUN = r'''#!/usr/bin/python3
import json, os, subprocess, sys
real, kept, argv = {real!r}, {kept!r}, sys.argv[1:]
if "defaults" not in argv or "delete" not in argv:
    os.execv(real, [real, *argv])
p = subprocess.run([real, *argv], capture_output=True)
with open(kept, "a") as f:
    f.write(json.dumps({{"argv": argv, "rc": p.returncode, "out": p.stdout.decode(errors="replace"), "err": p.stderr.decode(errors="replace")}}) + "\n")
sys.stdout.buffer.write(p.stdout)
sys.stderr.buffer.write(p.stderr)
sys.exit(p.returncode)
'''


def with_deletes_kept(run) -> tuple:
    """(what `run` gives, [the answer to each `defaults delete` in it]): for that long an `xcrun` that keeps them stands before
    the real one; deletes.jsonl has them word for word"""
    aside, kept, old = out_path("xcrun-kept"), out_path("deletes.jsonl"), os.environ["PATH"]
    if not os.path.exists(aside):
        os.mkdir(aside)
        with open(f"{aside}/xcrun", "w") as f:
            f.write(XCRUN.format(real=shutil.which("xcrun"), kept=kept))
        os.chmod(f"{aside}/xcrun", 0o755)
    known = len(rows_of(kept))
    os.environ["PATH"] = f"{aside}:{old}"
    try:
        got = run()
    finally:
        os.environ["PATH"] = old
    return got, [{"rc": s["rc"], "words": (s["err"].strip() or s["out"].strip())[:300]} for s in rows_of(kept)[known:]]
