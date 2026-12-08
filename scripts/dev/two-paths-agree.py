#!/usr/bin/env python3
"""The two ways smix can see a screen must agree, or differ for a named reason.

smix has perceived through the accessibility tree since it existed. On a
Compose app that tree is a projection: the whole UI is one
`AndroidComposeView` and the nodes are synthesised from semantics. v10 adds
an in-process probe that reads the semantics tree itself, and two ways of
seeing one screen is two ways of being wrong about it.

So they are reconciled. Every node either appears on both sides, or its
absence falls under a rule that says why — and each rule has to point at a
real member, because a rule that excludes nothing still prints that it
considered something (§14.7; `fact-scan` carried four such for two majors).

The rules key on MECHANISM, not on names. "The tag starts with
compose_dialog_" would pass by recognising the fixture; "the node belongs
to a Compose root other than the one the opt-in was set on" is the actual
reason, and it holds in an app nobody here has seen.

Usage:
  two-paths-agree.py --device <serial> --port <runner port> [--app dev.smix.fixture]
  two-paths-agree.py --a11y a11y.json --semantics probe.json
  two-paths-agree.py --prove-differences-exhibited ...   (also require each
                                                          rule to match)
"""

import argparse
import json
import os
import re
import subprocess
import time
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import _probe_wire  # noqa: E402
import _e2e_binary  # noqa: E402
from _two_paths import (
    problems,
    report,
    a11y_tags,
    a11y_windows,
    compose_area,
    contains_any,
    inside_any,
    semantics_tags,
    in_secondary_root,
    _primary_root,
    clipped_away,
    hosts_a_view,
    RULES,
    reconcile,
    superset,
    rect_of,
    probe_rect,
    centre,
    holds,
    bounds_agree,
    STATE_KEYS,
    state_agrees,
)


def sh(*cmd):
    r = subprocess.run(cmd, capture_output=True, text=True)
    return r.stdout if r.returncode == 0 else None


def fetch_a11y(binary, device, port):
    # `--reader a11y`, and the flag is load-bearing. Since I1 was closed
    # `smix tree` asks the probe first — it is what a flow does — so a
    # plain call on a probe-carrying app hands back the semantics tree,
    # and this gate would compare that tree with itself and find perfect
    # agreement on every screen forever.
    out = sh(binary, "tree", "--device", device, "--runner-port", str(port), "--json",
             "--reader", "a11y")
    if out is None:
        return None
    body = out
    try:
        payload = json.loads(body)
    except json.JSONDecodeError:
        return None
    return unwrap(payload)


def unwrap(payload):
    """Take the tree out of the envelope smix now answers with.

    Since v10 `smix tree --json` emits `{"source": …, "root": …}`. A reader
    that walks the envelope as if it were the tree finds no `identifier`
    anywhere and reports every tag as missing from the accessibility side —
    which is what this did for the length of one checkpoint while its own
    self-test stayed green, because the payloads it was recorded from
    pre-dated the envelope. Recorded fixtures go stale in silence; the
    shape is asserted below rather than assumed.
    """
    if isinstance(payload, dict) and "root" in payload and "children" not in payload:
        return payload["root"]
    return payload


def fetch_semantics(device, app):
    # Through the shared reader: three gates each carried this parse, and
    # all three broke the day the probe added a field beside the tree.
    return _probe_wire.probe_tree(device, app)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--device")
    ap.add_argument("--port", help="the port of the runner the caller brought up; required unless both --a11y and --semantics name files")
    ap.add_argument("--app", default="dev.smix.fixture")
    # Default: the one resolver's answer (this tree's debug build unless
    # SMIX_BIN names another). It was `./target/release/smix`, relative to
    # wherever the gate was started, while the e2e beside it drove debug.
    ap.add_argument("--binary")
    ap.add_argument("--a11y")
    ap.add_argument("--semantics")
    ap.add_argument("--prove-differences-exhibited", action="store_true")
    ap.add_argument(
        "--activity", default=".ComposeActivity",
        help="which screen to put in front before reading it. The reader "
             "drove one screen for two majors, and the defects it exists "
             "to catch were on the screens it never saw.",
    )
    ap.add_argument(
        "--min-bounds-compared", type=int, default=1,
        help="how many elements must have a rectangle on both sides.",
    )
    ap.add_argument(
        "--min-both", type=int, default=1,
        help="how many tags must appear on BOTH sides. A count rather than "
             "'more than none': a screen that quietly stopped rendering half "
             "of itself still has some.",
    )
    ap.add_argument(
        "--focus",
        help="a tag to tap before reading, so that one field holds focus and "
             "the two readers are asked about a focus that exists.",
    )
    ap.add_argument(
        "--superset-only", action="store_true",
        help="assert only that the probe sees everything the accessibility "
             "path sees. True on every screen state including the ones where "
             "the a11y path has gone blind, so it is the half that keeps "
             "meaning something after the blindness is fixed.",
    )
    args = ap.parse_args()
    if not (args.a11y and args.semantics) and not args.port:
        ap.error("--port is required when reading a device")
    if args.device and not args.binary:
        args.binary = _e2e_binary.this_tree_smix()

    # Put the subject on screen before reading it.
    #
    # The other v10 device gates do this and this one did not, so in the
    # ship it would go red on whatever the previous gate happened to leave
    # in front — "only 0 tags on both sides" is true and is about the wrong
    # thing. A gate that depends on the one before it having tidied up is a
    # gate that fails for reasons nobody can act on.
    if args.device and not (args.a11y or args.semantics):
        subprocess.run(["adb", "-s", args.device, "shell", "am", "force-stop", args.app],
                       capture_output=True, text=True)
        subprocess.run(["adb", "-s", args.device, "shell", "am", "start", "-n",
                        f"{args.app}/{args.activity}"], capture_output=True, text=True)
        # Wait for the screen, do not guess at it. This was `sleep(2)`,
        # which is enough on an idle machine and not enough after two and
        # a half hours of ship -- and then the accessibility side reads
        # the system status bar while the probe, which lives in the app's
        # process, answers with the app's tags whatever is in front. The
        # reconciliation compares two different screens and blames the
        # feature. Measured 2026-08-29: sixteen tags "on the semantics
        # side and not the accessibility side", and the app was not up.
        if _probe_wire.wait_for_front(args.device, args.app) is None:
            print("two-paths-agree: FAIL")
            print(f"  - {args.app} never came to the front on {args.device} "
                  f"within 30s, so the two trees would be of different "
                  f"screens. This is about the app starting, not about "
                  f"what the two readers see.")
            return 1
        # The resumed activity is set before Compose has projected itself
        # into the accessibility tree. Measured 2026-08-29 on this
        # emulator: at t=0 the tree is 40 nodes of system UI, at t=1 it is
        # 72 with the app's; the ids the readers share appear about three
        # seconds after a force-stop. What was here was `sleep(2)` --
        # right on that boundary, so it passed on an idle machine and
        # failed after two and a half hours of ship, and then the gate
        # said sixteen tags were "on the semantics side and not the
        # accessibility side": a sentence about the release's headline
        # feature, about a screen that had not arrived.
        #
        # Waiting for the tree to STOP CHANGING does not work either --
        # the system-only tree is perfectly stable too. A stable wrong
        # state looks exactly like a stable right one.
        #
        # So wait for the thing that actually distinguishes them: one id
        # present on BOTH sides, which is what "the two readers are
        # looking at the same screen" means. It is strictly weaker than
        # what this gate asserts (all of them, with every difference
        # named), and if it never happens the loop simply ends and the
        # reconciliation below runs and reports it exactly as before. The
        # wait removes the race; it does not remove the finding.
        for _ in range(60):
            early_a11y = fetch_a11y(args.binary, args.device, args.port)
            early_sem = fetch_semantics(args.device, args.app)
            if early_a11y is not None and early_sem is not None:
                shared = set(a11y_tags(early_a11y)) & set(semantics_tags(early_sem))
                if shared:
                    break
            time.sleep(0.5)

    if args.focus and args.device and not (args.a11y or args.semantics):
        subprocess.run([args.binary, "tap", "--device", args.device, "--runner-port",
                        str(args.port), f"id:{args.focus}"],
                       capture_output=True, text=True)
        # The keyboard coming up is what focus looks like on the device,
        # and it takes a moment; read once both readers could have seen it.
        for _ in range(20):
            early_a11y = fetch_a11y(args.binary, args.device, args.port)
            node = a11y_tags(early_a11y or {}).get(args.focus) or {}
            if node.get("hasFocus"):
                break
            time.sleep(0.5)
        # Focus is not the end of what it does to the screen: on the Compose
        # screen a row appears above `compose_result` after the field takes
        # focus, and everything below moves 47 px (measured 2026-10-18, 4.4 s
        # after the tap). Read in the middle of that, one reader saw the rows
        # before and the other after, and the gate named nine tags in two
        # places. The screen and the focus are already established here, so
        # what is waited for is the layout settling: both readers giving the
        # same places twice running.
        last = None
        for _ in range(20):
            settled_a11y = fetch_a11y(args.binary, args.device, args.port)
            settled_sem = fetch_semantics(args.device, args.app)
            places = (
                {t: n.get("bounds") for t, n in a11y_tags(settled_a11y or {}).items()},
                {t: n.get("bounds") for t, (n, _) in semantics_tags(settled_sem or []).items()},
            )
            if places == last:
                break
            last = places
            time.sleep(0.5)

    if args.a11y and args.semantics:
        a11y_tree = unwrap(json.load(open(args.a11y)))
        sem_roots = json.load(open(args.semantics))
    elif args.device:
        a11y_tree = fetch_a11y(args.binary, args.device, args.port)
        sem_roots = fetch_semantics(args.device, args.app)
        # Named separately: "the runner is not up" and "the probe is not in
        # this build" want opposite fixes, and one message for both is the
        # failure this release spent a major on.
        if a11y_tree is None:
            problems.append(
                f"the accessibility tree did not come back — is a runner up on "
                f"port {args.port} for {args.device}?"
            )
        if sem_roots is None:
            problems.append(
                f"the probe did not answer on {args.device} — is "
                f"`debugImplementation(\"jp.golia.smix:smix-probe\")` in "
                f"{args.app}'s build, and is the app in the foreground? "
                f"({_probe_wire.calls_said()})"
            )
        if problems:
            report()
            return 1
    else:
        ap.error("give --device, or both --a11y and --semantics")

    if args.superset_only:
        return superset(a11y_tree, sem_roots)
    both, matched = reconcile(a11y_tree, sem_roots, args.prove_differences_exhibited)
    compared = bounds_agree(a11y_tree, sem_roots, args.min_bounds_compared)
    states = state_agrees(a11y_tree, sem_roots, args.focus)
    # The presence half, and the ONLY one: a first draft also carried an
    # `if not both` check, which never fired on its own because this
    # count's default of 1 already covered it. Two predicates saying one
    # thing means one of them is never the reason for a red, and a
    # mutation sweep found exactly that.
    if both < args.min_both:
        problems.append(
            f"only {both} tags on both sides, expected at least "
            f"{args.min_both} — a reconciliation over an empty set agrees "
            f"with anything, and a screen half of which stopped answering "
            f"still has some. Is this the screen it was pointed at, and are "
            f"both readers answering?"
        )
    if problems:
        report()
        return 1
    named = ", ".join(f"{n}×{c}" for n, c in matched.items())
    print(
        f"two-paths-agree: {both} tags on both sides, {compared} of them "
        f"in the same place, {states} focus/enablement readings the same"
        f"{f' (with `{args.focus}` focused)' if args.focus else ''}, "
        f"differences all named ({named})"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
