#!/usr/bin/env python3
"""Drive an MCP server over stdio, one awaited request at a time.

These calls depend on each other — `smix_find` has nothing to find until
`smix_use` has brought a runner up — and MCP requests are handled
concurrently. Written to the pipe all at once, `smix_release` answered
"nothing was bound" while `smix_use` was still inside xcodebuild, and
closing the pipe on that answer killed the call that mattered. A real
client waits for the reply it is about to act on, so this does too.

Writes every message it sees to <workdir>/out.jsonl, and what the device
said for itself around a step to <workdir>/looks.jsonl, so a failure can be
read afterwards rather than re-run to be seen. It judges nothing: a step
that answers an error is followed by the next one, and
mcp-session-judge.py says what each came to.

Usage: mcp-session-driver.py <mcp-binary> <device> <port> <bundle-id> <workdir> <session> [name=value ...]

<device> is a simulator's UDID or an emulator's serial; <session> one of the
sessions of _mcp_sessions.py; a name=value fills in a name of its table. The
command line some looks are made with is $SMIX_BIN.
"""

import json
import os
import subprocess
import sys

from _mcp_looks import Looks
from _mcp_sessions import INITIALIZE, SESSIONS, TOOLS_LIST, filled, id_of


def main() -> int:
    if len(sys.argv) < 7 or sys.argv[6] not in SESSIONS:
        print(__doc__, file=sys.stderr)
        return 2
    mcp, device, port, bundle, work, session = sys.argv[1:7]
    ctx = {"device": device, "port": int(port), "bundle": bundle, "work": work}
    for pair in sys.argv[7:]:
        name, _, value = pair.partition("=")
        ctx[name] = int(value) if value.isdigit() else value

    err_log = os.path.join(work, "err.log")
    err = open(err_log, "wb")
    proc = subprocess.Popen(
        [mcp],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=err,
        cwd=work,
        text=True,
        bufsize=1,
    )
    transcript = open(os.path.join(work, "out.jsonl"), "w")
    seen = open(os.path.join(work, "looks.jsonl"), "w")
    looks = Looks(ctx, os.environ.get("SMIX_BIN", "smix"), err_log)

    def send(msg: dict) -> None:
        assert proc.stdin is not None
        proc.stdin.write(json.dumps(msg) + "\n")
        proc.stdin.flush()

    def read_until(msg_id: int, what: str) -> dict:
        assert proc.stdout is not None
        while True:
            line = proc.stdout.readline()
            if not line:
                raise SystemExit(f"the server closed the stream before answering {what}")
            transcript.write(line)
            transcript.flush()
            try:
                msg = json.loads(line)
            except json.JSONDecodeError:
                continue
            if msg.get("id") == msg_id:
                return msg

    def look(msg_id: int, names: tuple, when: str) -> None:
        for name in filled(names, ctx):
            seen.write(json.dumps({"id": msg_id, "look": name, "when": when, "read": looks.take(name)}) + "\n")
            seen.flush()

    send(
        {
            "jsonrpc": "2.0",
            "id": INITIALIZE,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "e2e", "version": "0"},
            },
        }
    )
    read_until(INITIALIZE, "initialize")
    send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    send({"jsonrpc": "2.0", "id": TOOLS_LIST, "method": "tools/list"})
    read_until(TOOLS_LIST, "tools/list")

    for index, step in enumerate(SESSIONS[session]):
        msg_id = id_of(index)
        for name in filled(step.arrange, ctx):
            looks.arrange(name)
        look(msg_id, step.looks, "before")
        send(
            {
                "jsonrpc": "2.0",
                "id": msg_id,
                "method": "tools/call",
                "params": {"name": step.tool, "arguments": filled(step.args, ctx)},
            }
        )
        read_until(msg_id, step.tool)
        look(msg_id, step.looks, "after")

    transcript.close()
    seen.close()
    assert proc.stdin is not None
    proc.stdin.close()
    try:
        proc.wait(timeout=30)
    except subprocess.TimeoutExpired:
        proc.kill()
    err.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
