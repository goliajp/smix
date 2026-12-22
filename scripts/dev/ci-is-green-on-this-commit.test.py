#!/usr/bin/env python3
"""Does the CI-green gate go red, and for the right reason?

Its three judgements are made against a git checkout and the GitHub API,
so each case builds a real throwaway repo and stubs `gh` and `git` on
PATH. Stubbing the API rather than reaching for it keeps the cases
offline and lets them describe a run this repository has never had —
notably the one that matters most: a run that is green at the run level
while one of its jobs is red, which is what a `continue-on-error` job
produces and what the previous check could not see.
"""

import os
import subprocess
import sys
import tempfile

# everything this script makes goes under one directory, removed when it ends
SCRATCH = tempfile.TemporaryDirectory(prefix="smix-ci-is-green-on-this-commit-test-")

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "ci-is-green-on-this-commit.py")


WORKFLOW = """jobs:
  rust-and-swift:
    runs-on: macos-15
  portable-corpus:
    runs-on: macos-15
  build:
    runs-on: ubuntu-latest
"""


def make_repo(dirty=False, workflow=WORKFLOW):
    """A checkout with the gate committed into it.

    The gate must be committed, not merely present: it locates its repo as
    parents[2] of its own path, so a copy dropped in afterwards leaves the
    worktree dirty and the first judgement swallows every later case. The
    first draft did exactly that, and six of seven cases failed on a
    verdict about the fixture rather than about their subject.
    """
    import shutil
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    root = os.path.join(d, "repo")
    os.makedirs(os.path.join(root, "scripts", "dev"))
    for path in (GATE, os.path.join(HERE, "_ci_jobs.py")):
        shutil.copy(path, os.path.join(root, "scripts", "dev", os.path.basename(path)))
    os.makedirs(os.path.join(root, ".github", "workflows"))
    with open(os.path.join(root, ".github", "workflows", "ci.yml"), "w") as fh:
        fh.write(workflow)
    # importing the helper must not leave a cache the clean-tree check sees
    with open(os.path.join(root, ".gitignore"), "w") as fh:
        fh.write("__pycache__/\n")
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    subprocess.run(["git", "config", "user.email", "t@t"], cwd=root, check=True)
    subprocess.run(["git", "config", "user.name", "t"], cwd=root, check=True)
    with open(os.path.join(root, "f"), "w") as fh:
        fh.write("x")
    subprocess.run(["git", "add", "-A"], cwd=root, check=True)
    subprocess.run(["git", "commit", "-qm", "c"], cwd=root, check=True)
    if dirty:
        with open(os.path.join(root, "untracked"), "w") as fh:
            fh.write("y")
    return root


def stub_gh(runs_json, jobs_tsv, fail=False, cancelled_run=None, skipped_run=None):
    """A `gh` on PATH that answers `run list` and `api .../jobs`.

    `cancelled_run` names a run id whose jobs all answer `cancelled`, so a
    gate that reads that run instead of setting it aside goes red.
    `skipped_run` names one whose macOS jobs answer `skipped`.
    """
    d = tempfile.mkdtemp(dir=SCRATCH.name)
    path = os.path.join(d, "gh")
    if fail:
        body = 'echo "not authenticated" >&2; exit 1'
    else:
        cancelled = (
            f'case "$*" in *"/runs/{cancelled_run}/"*) '
            'printf "build\\tcancelled\\n"; exit 0;; esac\n'
            if cancelled_run else ""
        )
        if skipped_run:
            cancelled += (
                f'case "$*" in *"/runs/{skipped_run}/"*) printf '
                '"rust-and-swift\\tskipped\\nportable-corpus\\tskipped\\nbuild\\tsuccess\\n"; exit 0;; esac\n'
            )
        body = (
            cancelled
            + 'if [ "$1" = "run" ]; then cat <<\'EOF\'\n'
            f"{runs_json}\n"
            "EOF\n"
            "else cat <<'EOF'\n"
            f"{jobs_tsv}\n"
            "EOF\n"
            "fi"
        )
    with open(path, "w") as fh:
        fh.write("#!/usr/bin/env bash\n" + body + "\n")
    os.chmod(path, 0o755)
    return d


def run(root, ghdir):
    env = dict(os.environ, PATH=ghdir + os.pathsep + os.environ["PATH"])
    p = subprocess.run(
        [sys.executable, os.path.join(root, "scripts", "dev", os.path.basename(GATE))],
        capture_output=True, text=True, env=env, cwd=root,
    )
    return p.returncode, p.stdout + p.stderr


def case(name, want_code, must_say, dirty=False, runs="[]", jobs="", gh_fails=False,
         cancelled_run=None, skipped_run=None, workflow=WORKFLOW):
    root = make_repo(dirty=dirty, workflow=workflow)
    code, out = run(root, stub_gh(runs, jobs, fail=gh_fails, cancelled_run=cancelled_run,
                                  skipped_run=skipped_run))
    if code != want_code:
        print(f"  FAIL {name}: exit {code}, wanted {want_code}\n{out}")
        return False
    if "Traceback" in out:
        print(f"  FAIL {name}: red by raising, not by judging\n{out}")
        return False
    if must_say not in out:
        print(f"  FAIL {name}: does not say {must_say!r}\n{out}")
        return False
    print(f"  ok   {name}")
    return True


GREEN_RUN = '[{"databaseId":777,"conclusion":"success","status":"completed"}]'


def main():
    ok = True

    ok &= case(
        "a dirty worktree is not what CI judged",
        1, "never saw",
        dirty=True, runs=GREEN_RUN, jobs="build\tsuccess",
    )

    ok &= case(
        "no run for this commit",
        1, "no ci.yml run for HEAD",
        runs="[]",
    )

    # The one the previous check could not see. `gh run list` says the run
    # succeeded; a job inside it did not.
    ok &= case(
        "a green run with a red job inside it",
        1, "continue-on-error",
        runs=GREEN_RUN,
        jobs="rust-and-swift\tsuccess\nportable-corpus\tfailure",
    )

    ok &= case(
        "a run still going",
        1, "still",
        runs='[{"databaseId":778,"conclusion":null,"status":"in_progress"}]',
        jobs="rust-and-swift\tsuccess\nportable-corpus\t",
    )

    # A run reporting no jobs agrees with everything.
    ok &= case(
        "a run with no jobs in it",
        1, "agrees with everything",
        runs=GREEN_RUN, jobs="",
    )

    ok &= case(
        "gh cannot answer",
        2, "CANNOT RUN",
        runs=GREEN_RUN, gh_fails=True,
    )

    ok &= case(
        "every job green on a clean tree",
        0, "all 2 jobs green",
        runs=GREEN_RUN,
        jobs="rust-and-swift\tsuccess\nportable-corpus\tsuccess",
    )

    # Two push runs for one commit, the first cancelled by the second.
    ok &= case(
        "a cancelled duplicate beside a green run",
        0, "clean — run 777",
        runs='[{"databaseId":778,"conclusion":"cancelled","status":"completed"},'
             '{"databaseId":777,"conclusion":"success","status":"completed"}]',
        jobs="rust-and-swift\tsuccess\nportable-corpus\tsuccess", cancelled_run=778,
    )

    # What a push to a feature branch leaves: a run that says success and
    # never started a Mac.
    ok &= case(
        "a green run whose macOS jobs were skipped",
        1, "skipped rust-and-swift, portable-corpus",
        runs=GREEN_RUN, skipped_run=777,
    )

    ok &= case(
        "one macOS job skipped beside a green one",
        1, "skipped portable-corpus",
        runs=GREEN_RUN,
        jobs="rust-and-swift\tsuccess\nportable-corpus\tskipped",
    )

    ok &= case(
        "a macOS job cancelled in the queue",
        1, "cancelled\tportable-corpus",
        runs=GREEN_RUN,
        jobs="rust-and-swift\tsuccess\nportable-corpus\tcancelled",
    )

    ok &= case(
        "a skipped job does not hide a red one",
        1, "did not succeed",
        runs=GREEN_RUN,
        jobs="rust-and-swift\tskipped\nportable-corpus\tskipped\nbuild\tfailure",
    )

    ok &= case(
        "a macOS job that is not in the run",
        1, "has no job named portable-corpus",
        runs=GREEN_RUN,
        jobs="rust-and-swift\tsuccess\nbuild\tsuccess",
    )

    ok &= case(
        "a workflow with no macOS job",
        2, "CANNOT RUN",
        runs=GREEN_RUN, jobs="build\tsuccess",
        workflow="jobs:\n  build:\n    runs-on: ubuntu-latest\n",
    )

    ok &= case(
        "a run that skipped the Macs beside a full one",
        0, "clean — run 777",
        runs='[{"databaseId":779,"conclusion":"success","status":"completed"},'
             '{"databaseId":777,"conclusion":"success","status":"completed"}]',
        jobs="rust-and-swift\tsuccess\nportable-corpus\tsuccess", skipped_run=779,
    )

    ok &= case(
        "every run cancelled",
        1, "all of them cancelled",
        runs='[{"databaseId":778,"conclusion":"cancelled","status":"completed"}]',
        jobs="build\tsuccess", cancelled_run=778,
    )

    print(f"=== ci-is-green-on-this-commit.test: {'PASS' if ok else 'FAIL'} ===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
