#!/usr/bin/env python3
"""M3 ⑦: what the simulator's launchd lists after the MCP server's
`smix_launch_app` answered, read every 100 ms for <read-ms>.

  read-back-measure-mcp.py <smix-mcp> <smix> <udid> <runner port> <bundle> <rounds> <read-ms> <out dir>

The MCP server is started once with SMIX_UDID and SMIX_RUNNER_PORT, the way
a client's config binds it. Each round ends the app with `smix sim
terminate`, calls `smix_launch_app`, and reads `launchctl list` on the
simulator (what the tool's own read-back reads). One more round is the
control: once the first read is in, the script ends the app itself, and
the reads, twice as long, must see it gone. Prints `MEASURE M3-7 …` lines, and
`MEASURE-UNJUDGED M3-7 <why>` when the control did not read the change.
"""

import json
import os
import re
import subprocess
import sys
import time


class Server:
    def __init__(self, argv: list, env: dict, log):
        self.p = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=log, text=True, env=env)
        self.next_id = 0

    def ask(self, method: str, params: dict) -> dict:
        self.next_id += 1
        if not self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params}):
            return {"error": {"message": "the server had ended: the call could not be sent"}, "unanswered": True}
        while True:
            line = self.p.stdout.readline()
            if not line:
                return {"error": {"message": "the server closed its output"}, "unanswered": True}
            msg = json.loads(line)
            if msg.get("id") == self.next_id:
                return msg

    def send(self, msg: dict) -> bool:
        # a server that ended takes no more calls: the round it was asked in is not answered
        try:
            self.p.stdin.write(json.dumps(msg) + "\n")
            self.p.stdin.flush()
        except BrokenPipeError:
            return False
        return True

    def close(self) -> None:
        try:
            self.p.stdin.close()
        except BrokenPipeError:
            pass
        self.p.wait(timeout=30)


def running(udid: str, bundle: str) -> str:
    out = subprocess.run(["xcrun", "simctl", "spawn", udid, "launchctl", "list"],
                         capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if out.returncode != 0:
        return f"exit-{out.returncode}"
    rx = re.compile(r"^[0-9]+\s.*UIKitApplication:" + re.escape(bundle) + r"\[", re.M)
    return "running" if rx.search(out.stdout) else "stopped"


def reads(udid: str, bundle: str, secs: float, then=None) -> list:
    start = time.monotonic()
    said = []
    while not said or time.monotonic() - start <= secs:
        before = time.monotonic()
        said.append((int((before - start) * 1000), running(udid, bundle)))
        if then and len(said) == 1:
            then()
        rest = 0.1 - (time.monotonic() - before)
        if rest > 0:
            time.sleep(rest)
    return said


# what a launchd read says when it listed the processes; a failed read is no value, never the first one nor a change
VALUES = ("running", "stopped")


def summary(said: list) -> str:
    values = [(t, s) for t, s in said if s in VALUES]
    first = values[0][1] if values else "-"
    changed = [t for t, s in values if s != first]
    return (f"reads={len(said)} first={first} changed={len(changed)} "
            f"first_change_ms={changed[0] if changed else '-'} "
            f"seq={','.join(f'{t}:{s}' for t, s in said)}")


def main(argv: list) -> int:
    mcp, smix, udid, port, bundle, rounds, read_ms, out = argv
    secs = int(read_ms) / 1000
    env = dict(os.environ, SMIX_UDID=udid, SMIX_RUNNER_PORT=port)
    stop = [smix, "sim", "terminate", "--device", udid, "--app", bundle, "--json"]
    with open(os.path.join(out, "M3-7-mcp.err"), "w") as log:
        server = Server([mcp], env, log)
        init = server.ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                         "clientInfo": {"name": "measure", "version": "1"}})
        if "error" in init:
            print(f"MEASURE-UNJUDGED M3-7 the MCP server did not initialize: {init['error']}")
            return 0
        server.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        control = None
        for n in list(range(1, int(rounds) + 1)) + ["control"]:
            if n != "control":
                # started apart from its class: the job holds the rounds started to the rounds tallied
                with open(os.path.join(out, "tally"), "a") as f:
                    f.write("round\n")
            subprocess.run(stop, capture_output=True, stdin=subprocess.DEVNULL)
            t0 = time.monotonic()
            got = server.ask("tools/call", {"name": "smix_launch_app", "arguments": {"bundleId": bundle}})
            took = int((time.monotonic() - t0) * 1000)
            then = (lambda: subprocess.run(stop, capture_output=True, stdin=subprocess.DEVNULL)) \
                if n == "control" else None
            said = reads(udid, bundle, 2 * secs if then else secs, then)
            text = " ".join(c.get("text", "") for c in (got.get("result") or {}).get("content") or [])
            verified = (re.search(r"verified: (true|false)", text) or [None, "-"])[1]
            error = "yes" if "error" in got or (got.get("result") or {}).get("isError") else "no"
            values = [s for _, s in said if s in VALUES]
            # the answer claims the app is listed, and it was gone before the first read that said so
            early = " left_ms=0 left_to=stopped before_first_read=yes" \
                if verified == "true" and values[:1] == ["stopped"] else ""
            print(f"MEASURE M3-7 round={n} took={took} error={error} verified={verified} "
                  f"said=\"{' '.join((text or json.dumps(got.get('error')))[:200].split())}\" {summary(said)}{early}",
                  flush=True)
            # no read listed the simulator's processes, whatever the answer claimed
            why = "no read after its answer said a value" if not values else \
                "its answer claimed no change and no read had the value asked for" \
                if verified != "true" and "running" not in values else ""
            if n == "control":
                control = said
            else:
                # a round of its own, counted when the server answered the call with
                # one reply (a result or an error of its own); one with a `why` says
                # nothing of a change undone
                kind = "not_counted" if got.get("unanswered") else "unjudged" if why else "counted"
                if kind == "unjudged":
                    print(f"MEASURE-UNJUDGED M3-7 round={n} {why}", flush=True)
                with open(os.path.join(out, "tally"), "a") as f:
                    f.write(kind + "\n")
        server.close()
    if control and any(s == "stopped" for _, s in control[1:]) and control[0][1] == "running":
        print("MEASURE M3-7 control=read-the-app-go judged=yes")
        with open(os.path.join(out, "tally"), "a") as f:
            f.write("control\n")
    else:
        print(f"MEASURE-UNJUDGED M3-7 the control's reads did not see the app go after it was ended: "
              f"{summary(control) if control else 'no reads'}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
