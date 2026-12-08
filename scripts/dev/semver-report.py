#!/usr/bin/env python3
"""Record one release compatibility verdict and the original evidence per member."""
import argparse
from collections import Counter
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[2]
LIB_TARGETS = {"lib", "rlib", "cdylib", "dylib", "staticlib", "proc-macro"}


def get(url):
    request = Request(url, headers={"User-Agent": "goliajp/smix release verification"})
    with urlopen(request, timeout=45) as response:
        return response.read()


def stable(version):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError(f"expected a stable release version, got {version}")
    return tuple(map(int, version.split(".")))


def baseline(name, candidate):
    if len(name) < 4:
        raise ValueError(f"unsupported short workspace crate name {name}")
    url = f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}"
    try:
        body = get(url)
    except HTTPError as error:
        if error.code != 404:
            raise
        return None, f"{url} returned 404"
    entries = [json.loads(line) for line in body.splitlines()]
    releases = [e for e in entries if e["name"] == name and not e["yanked"]
                and re.fullmatch(r"\d+\.\d+\.\d+", e["vers"])
                and stable(e["vers"]) <= stable(candidate)]
    if not releases:
        raise ValueError(f"no eligible stable baseline at {url}")
    return max(releases, key=lambda e: stable(e["vers"])), url


def baseline_has_library(name, version, checksum):
    import tomllib

    archive = get(f"https://static.crates.io/crates/{name}/{name}-{version}.crate")
    if hashlib.sha256(archive).hexdigest() != checksum:
        raise ValueError("published baseline archive checksum differs from the index")
    prefix = f"{name}-{version}/"
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as files:
        manifest = tomllib.loads(files.extractfile(prefix + "Cargo.toml").read().decode())
        return "lib" in manifest or (manifest["package"].get("autolib", True)
                                     and prefix + "src/lib.rs" in files.getnames())


def inspect(pkg, out):
    name, version = pkg["name"], pkg["version"]
    row = dict(name=name, version=version, source="cargo metadata", baseline=None)
    if pkg["publish"] == []:
        return dict(row, verdict="private", reason="publish = false")
    if not any(LIB_TARGETS.intersection(t["kind"]) for t in pkg["targets"]):
        return dict(row, verdict="no-library", reason="no library target in candidate")
    try:
        entry, row["source"] = baseline(name, version)
        if entry is None:
            return dict(row, verdict="unpublished", reason=row["source"])
        old = row["baseline"] = entry["vers"]
        row["baseline_sha256"] = entry["cksum"]
        log = out / f"{name}.log"
        cmd = ["cargo", "semver-checks", "check-release", "--color", "never", "-p",
               name, "--baseline-version", old, "--release-type", "patch"]
        with log.open("w") as stream:
            rc = subprocess.run(cmd, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT).returncode
        evidence = log.read_text()
        row.update(log=log.name, exit_code=rc, command=cmd)
        doc_failure = re.search(r"^error: failed to build rustdoc for crate (\S+) v(\S+)$", evidence, re.M)
        if rc and doc_failure and doc_failure.groups() == (name, old):
            if not baseline_has_library(name, old, entry["cksum"]):
                return dict(row, verdict="baseline-no-library", reason="verified published manifest and archive")
        if rc and doc_failure:
            raise ValueError(doc_failure[0])
        if not re.search(rf"^\s*Checking\s+{re.escape(name)} v{re.escape(old)} -> v{re.escape(version)} ", evidence, re.M):
            raise ValueError("tool did not compare the requested versions")
        if not re.search(r"^\s*Checked\s+\[[^\]]+\]\s+[1-9]\d* checks:", evidence, re.M):
            raise ValueError("tool did not finish any compatibility checks")
        if not re.search(rf"^\s*Finished\s+\[[^\]]+\]\s+{re.escape(name)}$", evidence, re.M):
            raise ValueError("tool did not finish the package comparison")
        if rc == 0 and re.search(r"^\s*Summary\s+no semver update required$", evidence, re.M):
            return dict(row, verdict="compatible", reason="completed patch-level comparison")
        change = re.search(r"^\s*Summary\s+semver requires new (major|minor) version:", evidence, re.M)
        if rc != 100 or not change:
            raise ValueError(f"tool exited {rc} without a conclusive compatibility verdict")
        before, after = stable(old), stable(version)
        allowed = after[0] > before[0] or (after[1] > before[1] and
                  (change[1] == "minor" or before[0] == 0))
        if before[:2] == (0, 0) and after > before:
            allowed = True
        return dict(row, verdict="covered" if allowed else "breaking", reason=change[0].strip())
    except (ValueError, OSError, URLError, tarfile.TarError, KeyError, ImportError) as error:
        return dict(row, verdict="undetermined", reason=str(error))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="run-", dir=args.out)).resolve()
    meta = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--no-deps",
                                              "--format-version", "1"], cwd=ROOT))
    rows = []
    tool = subprocess.run(["cargo", "semver-checks", "--version"], capture_output=True, text=True, cwd=ROOT)
    (out / "tool.log").write_text(tool.stdout + tool.stderr)
    tool.check_returncode()
    print(f"semver-report: {out}", flush=True)
    for pkg in sorted(meta["packages"], key=lambda p: p["name"]):
        if pkg["id"] in meta["workspace_members"]:
            row = inspect(pkg, out)
            rows.append(row)
            print(f"{row['name']}: {row['verdict']} ({row['reason']})", flush=True)
    (out / "report.json").write_text(json.dumps(rows, indent=2) + "\n")
    counts = Counter(r["verdict"] for r in rows)
    return int(bool(counts["breaking"] or counts["undetermined"]
                    or not (counts["compatible"] + counts["covered"])))


if __name__ == "__main__":
    raise SystemExit(main())
