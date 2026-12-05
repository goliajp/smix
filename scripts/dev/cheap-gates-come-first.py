#!/usr/bin/env python3
"""A gate that costs seconds must not sit behind one that costs minutes.

6.3.0 was stopped four times by second-level judgements — a stale
version number, an undefined variable, three platform packages left at
the previous version, an empty gpg key — each of them sitting at gate 50
of 53, and each costing ninety minutes of compiling and device work to
reach. The fix that release was to move them to the front. Nothing has
recorded the cost of the ones that remain, so the next gate added in the
wrong place is invisible until somebody pays for it.

The ship now writes a profile: seconds, then the gate's name, one line
each. This reads it and refuses an ordering where a cheap gate waits
behind an expensive one — with a tolerance, because two gates that both
take a second are not an ordering problem, and the expensive ones are
allowed to be late.

The ship writes the profile before its first publish leg. Without a
profile this check reports CANNOT RUN.

What a step costs is not what it took today. On 10.1.0 the ship's first
real run went red here and the ordering was right: load average was 95
because another session was compiling, and `the ci-green gate can still
go red` — seven seconds in every other run — read 275. One step ate the
whole tolerance and every cheap gate after it was reported as sitting
behind minutes of work. Nothing was wrong with the ship; the check had
mistaken a slow afternoon for a structural cost.

So a step's cost is the SMALLEST time it has ever been seen to take,
kept per machine (`$XDG_DATA_HOME/smix/gate-cost.tsv`). A minimum
cannot be inflated by load — no amount of contention makes a step
finish sooner — while an average or a single reading can. Today's
reading still counts for a step never seen before, and the first run on
a machine says it is establishing a baseline rather than pretending to
judge one.

Usage:
  scripts/dev/cheap-gates-come-first.py [profile.tsv] [ship.sh] [cost-history.tsv]
"""

import os
import sys

from _shell_lines import release_text
from _gate_order import (
    SELF,
    PRODUCES,
    PERMISSION,
    DEPENDENT,
    MIN_DEPENDENT,
    dependent_steps,
    OPENER,
    CLOSER,
    FUNC_DEF,
    LOG_LINE,
    always_logged,
    step_pattern,
    FIRST_PUBLISH,
    after_publish_steps,
)

PROFILE = sys.argv[1] if len(sys.argv) > 1 else "/tmp/smix-ship-profile.tsv"
# argv[2] is how the self-test hands this gate a ship.sh it has falsified.
SHIP_ARG = sys.argv[2] if len(sys.argv) > 2 else None

# A gate under this is cheap enough that reaching it should not cost
# anything. One that takes longer has earned its place further down.
CHEAP_SECONDS = 5
# How much expensive work a cheap gate may sit behind before it is worth
# saying so. Five minutes is the point where a failed ship stops being a
# re-run and starts being an afternoon.
PATIENCE_SECONDS = 300
# How many steps ship.sh must be read as logging on every run for the
# reading to be believable. Far below what it finds today and far above
# zero: a reader that stopped matching would otherwise ask the profile for
# nothing and agree with an empty one.
MIN_ALWAYS = 8
# How many of those must be judgements rather than builds, devices or
# exemptions — the comparison has to have had something to compare.
MIN_JUDGED = 3


def machine_dir() -> str:
    """Where this machine keeps what it has learned about itself.

    Not the checkout: what a step costs is a fact about this machine's
    disks and cores, and a second checkout would carry a stale copy of
    it into a run it knows nothing about.
    """
    base = os.environ.get("XDG_DATA_HOME") or os.path.join(
        os.path.expanduser("~"), ".local", "share"
    )
    return os.path.join(base, "smix")


COST_HISTORY = (
    sys.argv[3]
    if len(sys.argv) > 3
    else os.path.join(machine_dir(), "gate-cost.tsv")
)


def read_costs(path: str) -> dict:
    """The cheapest each step has ever been seen to be, on this machine."""
    out = {}
    if not os.path.isfile(path):
        return out
    for line in open(path, encoding="utf-8"):
        secs, _, name = line.rstrip("\n").partition("\t")
        if not name:
            continue
        try:
            out[name] = int(secs)
        except ValueError:
            continue
    return out


def write_costs(path: str, costs: dict) -> None:
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        for name in sorted(costs):
            fh.write(f"{costs[name]}\t{name}\n")


def main() -> int:
    if not os.path.isfile(PROFILE):
        print("cheap-gates-come-first: CANNOT RUN")
        print(f"  - no profile at {PROFILE}. The ship writes one as it goes, so")
        print("    an absent profile inside a ship means the writing broke, not")
        print("    that the ordering is fine. Refusing rather than agreeing:")
        print("    a check that passes when it has read nothing is not a check.")
        return 2

    rows = []
    for line in open(PROFILE, encoding="utf-8"):
        secs, _, name = line.rstrip("\n").partition("\t")
        if not name:
            continue
        try:
            rows.append((int(secs), name))
        except ValueError:
            continue

    problems = []
    unrecorded = []

    # The exemptions are checked from the other side: a name here that
    # ship.sh no longer logs is excusing nothing, and would go on
    # excusing it silently.
    scripts = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    ship = SHIP_ARG or os.path.join(scripts, "release", "ship.sh")
    if not os.path.isfile(ship):
        print("cheap-gates-come-first: CANNOT RUN")
        print(f"  - no ship.sh at {ship}. The exemptions are all verified")
        print("    against it, so without it this check would judge every")
        print("    device gate as a misplaced one.")
        return 2
    if True:
        try:
            ship_src = release_text(ship)
        except (OSError, ValueError) as error:
            print(f"cheap-gates-come-first: CANNOT RUN — {error}")
            return 2
        for name, why in {**PRODUCES, **PERMISSION}.items():
            if name not in ship_src:
                problems.append(
                    f"`{name}` is exempt on the grounds that {why} — but ship.sh no "
                    f"longer logs a step by that name. Re-verify the exemption."
                )
        # Asked of ship.sh rather than of the profile, because this gate
        # runs in the MIDDLE of a ship: publishing comes after it, so the
        # profile it reads has never yet contained a publish step. Checking
        # there made the gate red on every real run while passing on the
        # complete profile a finished ship leaves behind — which is what it
        # was verified against.
        depends = dependent_steps(ship_src)
        if len(depends) < MIN_DEPENDENT:
            problems.append(
                f"only {len(depends)} of ship.sh's steps parse as depending on "
                f"something built or booted, fewer than {MIN_DEPENDENT}. The "
                f"reader has stopped matching, and every device gate is back in "
                f"a budget it cannot be moved out of."
            )

        always = always_logged(ship_src)
        if len(always) < MIN_ALWAYS:
            problems.append(
                f"only {len(always)} of ship.sh's steps read as logged on every "
                f"run, fewer than {MIN_ALWAYS}. The reader has stopped matching, "
                f"and a profile missing its steps would go unnoticed."
            )
        missing = [
            n for n in always
            if not any(step_pattern(n).match(name) for _, name in rows)
        ]
        if missing:
            # Not load: a step that was never written is not a slow one, so
            # this stays red on a machine with no cost history too.
            unrecorded.append(
                f"the profile lacks {len(missing)} step(s) ship.sh logs on every "
                f"run: {', '.join(missing[:6])}{' …' if len(missing) > 6 else ''}. "
                f"Either the ship stopped early or the profile is not being written — "
                f"and an ordering check over what was never recorded agrees with everything."
            )

        after_publish = after_publish_steps(ship_src)
        if after_publish is None:
            problems.append(
                "no `cargo publish -p` call found in ship.sh, so this check "
                "cannot tell which steps come after the release. It would "
                "otherwise judge the post-publish verification as a misplaced "
                "gate — which is where it must be."
            )
            after_publish = set()

    # How many rows the comparison actually looked at. A check that
    # examined nothing and printed "clean" is the shape this repository
    # keeps finding: found by making the comparison always false, which
    # left the summary unchanged.
    # What each step costs structurally: the least it has ever taken
    # here. A first run has nothing to compare against and says so.
    known = read_costs(COST_HISTORY)
    updated = dict(known)
    for secs, name in rows:
        if name not in updated or secs < updated[name]:
            updated[name] = secs
    baseline_is_new = not known

    judged = 0
    spent = 0
    for secs, name in rows:
        # Today's reading is an upper bound on the cost; the history is
        # the estimate. They differ when the machine is busy, and that
        # difference is exactly what used to be charged to the ordering.
        secs = min(secs, updated.get(name, secs))
        if name in PERMISSION:
            # Not added to `spent`: see PERMISSION.
            continue
        if name in after_publish:
            # Not added to `spent`: see FIRST_PUBLISH.
            continue
        if name in depends:
            # Not added to `spent`: see DEPENDENT. Its seconds are not
            # seconds an earlier judgement could have been paid before —
            # moving it earlier means building or booting earlier, which
            # is not earlier.
            continue
        if name in SELF or name in PRODUCES:
            # Not added to `spent`, for the reason written above PRODUCES:
            # a build is not a judgement, so its minutes are not minutes a
            # later judgement could have been paid before. Counting them
            # asked the device gates to run ahead of the binary they drive
            # -- five runs of chasing that, and the last one had them five
            # minutes late behind their own dependency.
            continue
        judged += 1
        if secs <= CHEAP_SECONDS and spent >= PATIENCE_SECONDS:
            problems.append(
                f"`{name}` takes {secs}s and sits behind {spent // 60}m of work. "
                f"A judgement this cheap belongs where it can be paid for in "
                f"seconds — at the front, with the version and credential checks."
            )
        spent += secs

    write_costs(COST_HISTORY, updated)

    if unrecorded:
        print("cheap-gates-come-first: FAIL")
        for p in unrecorded + problems:
            print(f"  - {p}")
        return 1

    if problems:
        if baseline_is_new:
            # Nothing to compare against yet, so every one of these
            # could be today's load rather than the ordering. Say that
            # rather than failing a ship over a number with no second
            # reading behind it.
            print("cheap-gates-come-first: CANNOT RUN")
            print(
                f"  - this machine has no cost history yet, so {len(problems)} "
                f"apparent misplacement(s) may be this run's load rather than the "
                f"ordering. Baseline written to {COST_HISTORY}; run the ship again "
                f"and this will judge against the cheaper of the two."
            )
            for p in problems:
                print(f"      (would have said) {p}")
            return 2
        print("cheap-gates-come-first: FAIL")
        for p in problems:
            print(f"  - {p}")
        print(
            f"  read from {PROFILE}; total {spent // 60}m across {len(rows)} gates"
        )
        return 1

    # The comparison has to have run. Exemptions could grow to cover the
    # whole profile, or the condition could stop being asked, and either
    # way the sentence below would go on saying nothing is waiting.
    if judged < MIN_JUDGED:
        print("cheap-gates-come-first: FAIL")
        print(
            f"  - only {judged} of {len(rows)} rows were compared against the "
            f"budget; the rest are exempt or were never asked. A verdict about "
            f"ordering that examined {judged} steps is not one."
        )
        return 1

    print(
        f"cheap-gates-come-first: clean — {len(rows)} gates ({judged} judged), "
        f"{spent // 60}m total, "
        f"no seconds-long judgement waiting behind minutes of work"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
