"""Cross-check the v0.1.0 to a8f0c05 upgrade using two real CLIs as judges."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from review import run, trials

HERE = Path(__file__).resolve()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode()


def observe(cli, manifest):
    code, ran, issues, raw = run(manifest, cli)
    passed = json.loads(raw)["passed"] if raw else None
    return [code, ran, issues, passed], raw


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def matrix(old, new, destination):
    destination.mkdir(parents=True, exist_ok=False)
    subjects = {"released": old, "candidate": new}
    hashes = {name: digest(path.read_bytes()) for name, path in subjects.items()}
    require(hashes["released"] != hashes["candidate"], "identical binaries")
    cases = list(trials())
    require(len(cases) == len({t[0] for t in cases}) == 18, "unexpected trial inventory")
    rows = {}
    expected_failures = []
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        for name, manifest, code, ran, issues in cases:
            expected = [code, ran, issues, None if code == 2 else code == 0]
            (root / (name + ".json")).write_bytes(encode(expected))
            row = {"expected": expected}
            for role, cli in subjects.items():
                row[role], raw = observe(cli, manifest)
                row[role + "_sha256"] = digest(raw) if raw else None
            if row["released"] != expected:
                expected_failures.append(name)
            else:
                require(row["released_sha256"] == row["candidate_sha256"],
                        "existing receipt changed: " + name)
            rows[name] = row
        require(len(expected_failures) == 13, "v0.1.0 control did not reproduce")
        for subject, cli in subjects.items():
            lines = ["version=1", "repetitions=2"]
            for name in rows:
                fixture = name + ".json"
                sha = digest((root / fixture).read_bytes())
                argv = [sys.executable, "-B", str(HERE), "--observe", str(cli), name]
                lines.extend(["[[case]]", f'name="{name}"', f'expected="{fixture}"',
                              f'pins={{"{fixture}"="{sha}"}}', "[[case.variant]]",
                              'name="observation"', "command=" + json.dumps(argv)])
            config = root / "gate.toml"
            config.write_text("\n".join(lines) + "\n")
            reference = None
            for judge, verifier in subjects.items():
                p = subprocess.run([verifier, "verify", config, "--offline"],
                                   capture_output=True, timeout=120)
                (destination / f"{judge}-judges-{subject}.json").write_bytes(p.stdout)
                report = json.loads(p.stdout)
                failures = expected_failures if subject == "released" else []
                require(p.returncode == int(bool(failures)) and
                        report["passed"] == (not failures), "unexpected outer verdict")
                require([c["name"] for c in report["cases"]] == list(rows), "case inventory")
                for c in report["cases"]:
                    name = c["name"]
                    variant, = c["variants"]
                    require(not c["issues"] and variant["issues"] ==
                            (["semantic_drift"] if name in failures else []), name)
                    require(variant["hashes"] == [digest(encode(rows[name][subject]))] * 2,
                            "inconsistent observation: " + name)
                require(reference is None or reference == p.stdout, "judges disagree")
                reference = p.stdout
                print(judge, "judges", subject, "mismatches", len(failures), digest(reference))
    require(hashes == {k: digest(v.read_bytes()) for k, v in subjects.items()}, "binary changed")
    (destination / "summary.json").write_bytes(encode({"binaries": hashes, "cases": rows}))


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--observe":
        manifest, = [t[1] for t in trials() if t[0] == sys.argv[3]]
        sys.stdout.buffer.write(encode(observe(Path(sys.argv[2]), manifest)[0]))
    elif len(sys.argv) == 4:
        matrix(*(Path(arg).resolve() for arg in sys.argv[1:]))
    else:
        raise SystemExit("usage: dogfood.py RELEASED_CLI CANDIDATE_CLI NEW_OUTPUT_DIRECTORY")
