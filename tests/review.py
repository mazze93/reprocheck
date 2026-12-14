"""Run synthetic receipt checks against any built reprocheck CLI."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

HEADER = "version=1\nrepetitions=2\n"
BASE = '{"a/b":{"~":[false,null]},"bad~2":true}\n'
HASH = hashlib.sha256(BASE.encode()).hexdigest()
READ = "from pathlib import Path; "
MARK = "Path('ran').touch(); "
EMIT = "print(Path('first').read_text().strip())"
PIN = 'pins={"input"="' + HASH + '"}'
EDIT = "Path('second').write_text('0\\n'); "


def case(name="first", script=EMIT, options=""):
    argv = json.dumps([sys.executable, "-I", "-c", READ + MARK + script])
    return f'''[[case]]
name="{name}"
expected="{name}"
{options}
[[case.variant]]
name="candidate"
command={argv}
'''


def run(manifest, cli):
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        for file in ("first", "second", "input"):
            (root / file).write_text(BASE)
        (root / "check.toml").write_text(HEADER + manifest)
        p = subprocess.run([cli, "verify", root / "check.toml"], capture_output=True,
                           timeout=15, check=False)
        report = json.loads(p.stdout) if p.stdout else {}
        issues = set()
        for item in report.get("cases", []):
            issues.update(item["issues"])
            for variant in item["variants"]:
                issues.update(variant["issues"])
        return p.returncode, (root / "ran").exists(), sorted(issues), p.stdout


def trials():
    yield "escaped-pointer", case(options='assertions={"/a~1b/~0/0"=false}'), 0, True, []
    yield "malformed-pointer", case(options='assertions={"/bad~2"=true}'), 2, False, []
    for number in ("nan", "inf", "-inf"):
        yield number, case(options='assertions={"/a~1b/~0/1"='+number+'}'), 2, False, []
    yield "nested-nan", case(options='assertions={"/a~1b/~0"=[false,nan]}'), 2, False, []
    yield "literal-tilde", case(options='assertions={"/bad~02"=true}'), 0, True, []
    yield "dangling-escape", case(options='assertions={"/bad~"=true}'), 2, False, []
    yield "numeric-string", case(options='assertions={"/bad~02"="nan"}'), 1, True, ["assertion_failed"]
    yield "stable-pins", case(options=PIN) + case("second", options=PIN), 0, True, []
    yield "removed-baseline", case(script="Path('first').unlink(); print(0)"), 1, True, ["provenance_mismatch"]
    yield "missing-field", case(options='assertions={"/absent"=false}'), 1, True, ["assertion_failed"]
    yield "rewritten-current", case(script="print(Path('first').read_text().strip()); Path('first').write_text('0\\n')"), 1, True, ["provenance_mismatch"]
    yield "rewritten-next", case(script=EDIT + EMIT) + case("second", "print(0)"), 1, True, ["provenance_mismatch"]
    yield "invalid-later", case() + case("missing"), 2, False, []
    yield "bad-pin-later", case() + case("second", options=PIN.replace(HASH, "0"*64)), 1, False, ["provenance_mismatch"]
    yield "failed-writer", case(script="Path('input').write_text('0'); raise SystemExit(1)", options=PIN), 1, True, ["command_failed", "provenance_mismatch"]
    yield "later-writer", case(options=PIN) + case("second", "Path('input').write_text('0'); "+EMIT), 1, True, ["provenance_mismatch"]


def main(cli):
    failed = []
    for label, manifest, code, ran, issues in trials():
        actual = run(manifest, cli)
        repeat = run(manifest, cli)
        if actual[:3] != (code, ran, issues) or actual != repeat:
            failed.append(label)
            print(label, "observed", actual[:3], "expected", (code, ran, issues))
    print(f"{len(failed)} failures in {len(list(trials()))} scenarios")
    return bool(failed)


if __name__ == "__main__":
    sys.exit(main(Path(sys.argv[1]).resolve()))
