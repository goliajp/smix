#!/usr/bin/env python3
"""Every Maven task the ship really runs must build its task graph.

The dry run publishes to the local Maven repo. `publishToMavenLocal` does
not prepare a Central Portal deployment, so it never touches the build
service that the real `publish` shares across projects — and 36 dry runs
went green on a release whose real Maven leg failed in the first second,
before it had signed or uploaded anything:

    Cannot set the value of task ':sdk:createStagingRepository' property
    'buildService' ... loaded with ...project-sdk(export)... using a
    provider of type ... loaded with ...project-probe(export).

Two sibling projects each naming `com.vanniktech.maven.publish` with its
version got two copies of the plugin's classes, and a build service cannot
cross that boundary. Either project alone published fine. The fix is to
declare the plugin once in the root build script with `apply false`; this
gate is what would have caught it, because `--dry-run` builds the complete
task graph — including the task that prepares the deployment (then
createStagingRepository, now prepareMavenCentralPublishing) — while
uploading nothing.

The task names are read out of ship.sh rather than written here again. A
third published artifact should extend this gate by being added to the
release, not by somebody remembering this file exists.
"""
import subprocess
import sys
from pathlib import Path

from _gradle_publish_tasks import publish_tasks

ROOT = Path(__file__).resolve().parents[2]
# A path argument is how the self-test hands this gate a ship.sh whose
# task list it has falsified. Without one it reads the real release.
SHIP = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "scripts" / "release" / "ship.sh"

try:
    tasks = publish_tasks(SHIP)
except (OSError, ValueError) as error:
    print("the-publish-graph-builds: FAIL")
    print(f"  - cannot read release tasks: {error}")
    sys.exit(1)

if not tasks:
    print("the-publish-graph-builds: FAIL")
    print("  - GRADLE_PUB_TASKS is empty, so this gate would run gradle with")
    print("    no tasks and pass on nothing. An empty predicate is not a")
    print("    predicate.")
    sys.exit(1)

proc = subprocess.run(
    ["./gradlew", "--dry-run", *tasks, "--console=plain"],
    cwd=ROOT / "android-runner",
    capture_output=True,
    text=True,
)
out = proc.stdout + proc.stderr

if proc.returncode != 0:
    print("the-publish-graph-builds: FAIL")
    print(f"  - `gradlew --dry-run {' '.join(tasks)}` exited {proc.returncode}.")
    print("    The real Maven leg of the release will fail the same way, an")
    print("    hour in, after crates.io and npm have already gone out.")
    print()
    for line in out.splitlines():
        print(f"    {line}")
    sys.exit(1)

# Exit 0 is not enough: gradle is content to build a graph for one project
# and say nothing about a task name it never resolved. Each project the
# release publishes has to appear in the plan by name.
missing = [t for t in tasks if t not in out]
if missing:
    print("the-publish-graph-builds: FAIL")
    print(f"  - gradle exited 0 but its plan never named: {', '.join(missing)}")
    print("    A task that does not appear in the dry-run plan is not one")
    print("    this gate has checked.")
    sys.exit(1)

# The task that takes the plugin's shared Central Portal build service is
# the kind that broke, and it runs only on the Central Portal path: under
# plugin 0.30 it was :createStagingRepository, under 0.37 it is
# :prepareMavenCentralPublishing. Its absence would mean this gate had
# quietly gone back to checking publishToMavenLocal's easier route.
CENTRAL = ":prepareMavenCentralPublishing"
prepared = [ln for ln in out.splitlines() if CENTRAL in ln]
if not prepared:
    print("the-publish-graph-builds: FAIL")
    print(f"  - the plan contains no {CENTRAL} task, so it is")
    print("    not the Central Portal path this gate exists for. Check that")
    print(f"    {', '.join(tasks)} still publish to Maven Central.")
    sys.exit(1)

print(f"the-publish-graph-builds: clean — {len(tasks)} publish tasks "
      f"({', '.join(tasks)}) build their graph, "
      f"{len(prepared)} Central Portal deployments prepared among them")
