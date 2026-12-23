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


RELEASE = os.path.join(os.path.dirname(HERE), "release")
sys.path.insert(0, RELEASE)
from _mac_side_fixture import WORKFLOW, prove  # noqa: E402


def make_repo(dirty=False, workflow=WORKFLOW, proved=True):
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
    os.makedirs(os.path.join(root, "scripts", "release"))
    for path in (GATE, os.path.join(HERE, "_ci_jobs.py"), os.path.join(RELEASE, "mac_side_manifest.py")):
        shutil.copy(path, os.path.join(root, os.path.relpath(path, os.path.dirname(os.path.dirname(HERE)))))
    os.makedirs(os.path.join(root, ".github", "workflows"))
    with open(os.path.join(root, ".github", "workflows", "ci.yml"), "w") as fh:
        fh.write(workflow)
    # importing the helper must not leave a cache the clean-tree check sees
    with open(os.path.join(root, ".gitignore"), "w") as fh:
        fh.write("__pycache__/\ntarget/\n")
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    subprocess.run(["git", "config", "user.email", "t@t"], cwd=root, check=True)
    subprocess.run(["git", "config", "user.name", "t"], cwd=root, check=True)
    with open(os.path.join(root, "f"), "w") as fh:
        fh.write("x")
    subprocess.run(["git", "add", "-A"], cwd=root, check=True)
    subprocess.run(["git", "commit", "-qm", "c"], cwd=root, check=True)
    if proved:
        head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root, check=True,
                              capture_output=True, text=True).stdout.strip()
        prove(root, head)
    if dirty:
        with open(os.path.join(root, "untracked"), "w") as fh:
            fh.write("y")
    return root


def stub_gh(runs_json, jobs_tsv, fail=False, cancelled_run=None, skipped_run=None, red_run=None, push_run=None):
    """A `gh` on PATH that answers `run list` and `api .../jobs`.

    `cancelled_run` names a run id whose jobs all answer `cancelled`, so a
    gate that reads that run instead of setting it aside goes red.
    `skipped_run` names one whose ubuntu job answers `skipped`.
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
                '"build\\tskipped\\n"; exit 0;; esac\n'
            )
        if red_run:
            cancelled += (
                f'case "$*" in *"/runs/{red_run}/"*) printf '
                '"rust-and-swift\\tfailure\\nbuild\\tsuccess\\n"; exit 0;; esac\n'
            )
        if push_run:
            cancelled += (
                f'case "$*" in *"/runs/{push_run}/"*) printf '
                '"rust-and-swift\\tskipped\\nmac-prebuilds\\tskipped\\nbuild\\tsuccess\\n"; exit 0;; esac\n'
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
         cancelled_run=None, skipped_run=None, workflow=WORKFLOW, proved=True, red_run=None, push_run=None):
    root = make_repo(dirty=dirty, workflow=workflow, proved=proved)
    code, out = run(root, stub_gh(runs, jobs, fail=gh_fails, cancelled_run=cancelled_run,
                                  skipped_run=skipped_run, red_run=red_run, push_run=push_run))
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
    ok &= case("a dirty worktree is not what CI judged", 1, "never saw",
               dirty=True, runs=GREEN_RUN, jobs="build\tsuccess")
    ok &= case("no run for this commit", 1, "no ci.yml run for HEAD", runs="[]")
    ok &= case("no run, and how a release branch gets one", 1, "gh workflow run ci.yml --ref", runs="[]")
    # `gh run list` says the run succeeded; a job inside it did not
    ok &= case("a green run with a red job inside it", 1, "continue-on-error",
               runs=GREEN_RUN, jobs="build\tfailure")
    ok &= case("a run still going", 1, "still",
               runs='[{"databaseId":778,"conclusion":null,"status":"in_progress"}]', jobs="build\t")
    ok &= case("a run with no jobs in it", 1, "agrees with everything", runs=GREEN_RUN, jobs="")
    ok &= case("gh cannot answer", 2, "CANNOT RUN", runs=GREEN_RUN, gh_fails=True)
    ok &= case("a workflow with no macOS job", 2, "CANNOT RUN", runs=GREEN_RUN, jobs="build\tsuccess",
               workflow="jobs:\n  build:\n    runs-on: ubuntu-latest\n", proved=False)

    two = ('[{"databaseId":%d,"conclusion":"%s","status":"completed"},'
           '{"databaseId":777,"conclusion":"success","status":"completed"}]')

    skipped = "rust-and-swift\tskipped\nmac-prebuilds\tskipped\nbuild\tsuccess"
    ok &= case("a push, and our own Mac's proof", 0, "rust-and-swift, mac-prebuilds not asked for",
               runs=GREEN_RUN, jobs=skipped)
    ok &= case("a push without the proof", 1, "no macOS manifest for",
               runs=GREEN_RUN, jobs=skipped, proved=False)
    ok &= case("hosted Macs green do not stand for the proof", 1, "no macOS manifest for",
               runs=GREEN_RUN, jobs=skipped.replace("skipped", "success"), proved=False)
    ok &= case("hosted Macs green beside the proof", 0, "rust-and-swift, mac-prebuilds green too",
               runs=GREEN_RUN, jobs=skipped.replace("skipped", "success"))
    ok &= case("a hosted Mac that never came", 0, "rust-and-swift, mac-prebuilds asked for and cancelled",
               runs=GREEN_RUN, jobs=skipped.replace("skipped", "cancelled"))
    ok &= case("a push, and a run whose Macs were asked for", 0,
               "own; on GitHub rust-and-swift, mac-prebuilds green too\n",
               runs=two % (781, "success"), jobs=skipped.replace("skipped", "success"), push_run=781)
    ok &= case("a hosted macOS job that was asked for and failed", 1, "failure\trust-and-swift",
               runs=GREEN_RUN, jobs=skipped.replace("skipped", "failure", 1))
    ok &= case("an ubuntu job that was cancelled", 1, "cancelled\tbuild",
               runs=GREEN_RUN, jobs=skipped.replace("success", "cancelled"))
    ok &= case("an ubuntu job that is not in the run", 1, "has no job named build",
               runs=GREEN_RUN, jobs="rust-and-swift\tskipped\nmac-prebuilds\tskipped")
    ok &= case("a run that skipped an ubuntu job", 1, "skipped\tbuild", runs=GREEN_RUN, skipped_run=777)
    ok &= case("such a run beside a full one", 1, "skipped\tbuild",
               runs=two % (779, "success"), jobs=skipped, skipped_run=779)
    ok &= case("a red run behind a green one", 1, "failure\trust-and-swift",
               runs='[{"databaseId":777,"conclusion":"success","status":"completed"},'
                    '{"databaseId":780,"conclusion":"failure","status":"completed"}]',
               jobs=skipped, red_run=780)

    # Two push runs for one commit, the first cancelled by the second.
    ok &= case("a cancelled duplicate beside a green run", 0, "clean — run 777",
               runs=two % (778, "cancelled"), jobs=skipped, cancelled_run=778)
    ok &= case("a macOS job that failed in a run cancelled after it", 1, "failure\trust-and-swift",
               runs=two % (780, "cancelled"), jobs=skipped, red_run=780)
    ok &= case("every run cancelled", 1, "all of them cancelled",
               runs='[{"databaseId":778,"conclusion":"cancelled","status":"completed"}]',
               jobs="build\tsuccess", cancelled_run=778)

    print(f"=== ci-is-green-on-this-commit.test: {'PASS' if ok else 'FAIL'} ===")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
