# Reprocheck

Compare trusted programs that emit one JSON value on stdout. A program can produce
the same bytes on every run and still disagree with a different build of itself.
Reprocheck checks both, then compares each run with a reviewed fixture.

## Try it

Use the release binary for your platform or build with stable Rust.
Verify downloaded files with `shasum -a 256 -c SHA256SUMS` in a directory
containing all release assets. Extract the binary archive for your platform.

```sh
cargo fetch --locked
cargo build --release --offline --locked
target/release/reprocheck verify reprocheck.toml --offline > report.json
target/release/reprocheck compare fixtures/reviewed.json fixtures/reviewed.json
python3 tests/control.py target/release/reprocheck
```

The included demonstration requires Python 3 and Node 24. It compares Rust with
two serde_json feature sets, Python, and TypeScript. The control temporarily
removes sorting in one Rust variant and requires exit 1 with representation
drift. Use the manual workflow input `negative_control=true` to see an
intentionally red CI run. A normal run checks the control internally.

## Add to another project

Commit a reviewed JSON file and a trusted `reprocheck.toml` alongside it.

```toml
version = 1
repetitions = 2
[[case]]
name = "summary"
expected = "reviewed.json"
forbidden_keys = ["raw_payload"]
canaries = ["SYNTHETIC-MARKER"]
[case.assertions]
"/attribution" = "unresolved"
[[case.variant]]
name = "current"
command = ["python3", "summary.py"]
```

Run `reprocheck verify` from any CI service. For GitHub Actions, extract the
verified action archive into `.github/actions/reprocheck/` and commit that
directory. After checkout and toolchain setup in the caller, use this step.

```yaml
- uses: ./.github/actions/reprocheck
  id: check
  with:
    config: reprocheck.toml
    offline: 'true'
```

The vendored action needs stable Cargo and a populated dependency cache for
offline builds. Prime it once with
`cargo fetch --locked --manifest-path .github/actions/reprocheck/Cargo.toml`.
Omit the offline input to allow downloads during the verifier build.
The step exposes `steps.check.outputs.report` and `steps.check.outputs.binary`
as runner-local paths. A caller with private action access can instead use
`mazze93/reprocheck@<full-reviewed-commit-sha>`. Keep consumer credentials out
of these jobs and use a job timeout. Release binaries avoid compiling the CLI.

## Contract

* See [the example](reprocheck.toml), [decoded TOML schema](schemas/config-v1.json)
  and [report schema](schemas/report-v1.json). The Rust parser additionally
  checks unique case and variant names, executable names and label canaries.
  Choose public labels. Paths and argv commands resolve from the manifest
  directory. Commands run serially 2–100 times, without shell expansion.
* Optional `[case.pins]` maps file paths to reviewed SHA-256 digests, checked
  before execution and after each successful sample. Include the baseline to
  detect accidental edits. Review manifest changes independently.
* Optional `[case.assertions]` maps JSON pointers beginning with / to expected
  TOML values. Missing fields fail. JSON null, false and absence are distinct.
  Array order matters. Duplicate keys and reserved $serde_json:: keys are
  rejected. Numeric comparison uses serde_json arbitrary precision and can
  distinguish numeric spellings. This is not RFC 8785 canonicalization.
* Strict mode rejects any byte difference including whitespace and final newline.
  `semantic_only = true` on a case tolerates stable representation differences
  between producers and baseline. It still rejects changed values and differing
  bytes across repeats of the same producer. Issues remain visible in the report.
* `verify` and `report` emit the same JSON. Exit 0 means pass, 1 means mismatch
  or producer failure, 2 means usage, configuration or baseline error.
  `compare` checks two files strictly and emits a comparison category.
* The verifier sets Cargo and npm offline flags for every producer, even without
  the CLI's optional `--offline` flag. Programs inherit the environment and can
  access files and networks. Use isolated runners for network or resource limits.
  Only run trusted manifests with bounded output. The CLI buffers both streams.
* Reports contain names, digests and issue codes. They omit command lines and
  raw streams. Canaries check raw JSON, decoded keys and strings, and stderr.
  Forbidden keys check nested JSON keys and literal stderr substrings.
  These checks cannot certify that arbitrary private data is absent. Review
  reports before sharing. The action logs the report.

The Rust API exposes `configure`, `verify`, `compare` and `digest`. The package
is private and is not published to crates.io.
