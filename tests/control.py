"""Exercise the real ordered serializer, without changing any baseline."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

manifest = Path("reprocheck.toml")
text = manifest.read_text()
marker = '"preserve-order", "--example", "record"]'
if text.count(marker) != 1:
    raise SystemExit("ordered variant missing")
broken = text.replace(marker, marker[:-1] + ', "--", "--unsorted"]')
if sys.argv[1] == "--inject":
    if not (Path(".git").exists() and __import__("os").environ.get("GITHUB_ACTIONS") == "true"):
        raise SystemExit("injection requires a CI checkout")
    manifest.write_text(broken)
else:
    with tempfile.NamedTemporaryFile(mode="w", dir=".", suffix=".toml") as f:
        f.write(broken)
        f.flush()
        run = subprocess.run([sys.argv[1], "verify", f.name], stdout=subprocess.PIPE)
    report = json.loads(run.stdout)
    case, = report["cases"]
    variants = case["variants"]
    if not (run.returncode == 1 and report["passed"] is False
            and case["issues"] == ["cross_variant_drift"]
            and len(variants) == 4
            and all(len(v["hashes"]) == 2 and len(set(v["hashes"])) == 1 for v in variants)
            and [(v["name"], v["issues"]) for v in variants if v["issues"]]
            == [("ordered", ["representation_drift"])]):
        raise SystemExit("unexpected negative control result")
    print("Verified stable variants with cross-build representation drift")
