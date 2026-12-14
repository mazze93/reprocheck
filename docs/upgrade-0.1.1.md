# Upgrade decision for 0.1.1

Recommend the patch for hosted validation. Keep 0.1.0 in place until CI runs
the candidate on both platforms and compares its two reports.

The control was the downloaded macOS arm64 release for a662e7e. The candidate
was built offline from a8f0c05 with the package version changed to 0.1.1.
Both action scripts were run locally against the original action archive's
example consumer. The original and revised reports matched both platform
reports downloaded from [run 49249539805](https://github.com/mazze93/reprocheck/actions/runs/49249539805).
Their SHA-256 was `3112e9476ba9abba1f3a81ac10c35cc2d544e31674a123cd2aae4085448da2ce`.

## Reproduce the behavioral comparison

Use a verified copy of the 0.1.0 executable for the first argument. Use a
new directory for each run.

```sh
cargo build --release --offline --locked
python3 -B tests/dogfood.py dist/v0.1.0/reprocheck target/release/reprocheck dist/upgrade-run
```

Each CLI acts as a judge for both subjects. Each judge runs each scenario
twice in new temporary directories. The expected JSON is derived from the
test contract before observing either program. The adapter records exit code,
whether a producer ran, the set of issues and the report's pass flag. The
outer verifier compares this JSON with pinned expectations. Both judges must
emit identical reports for a given subject. The script also compares a direct
raw receipt for every unchanged case. Run `tests/review.py` separately for
same-build raw receipt repeatability.

| Subject | 0.1.0 judge | 0.1.1 judge |
| --- | --- | --- |
| 0.1.0 | 13 mismatches | 13 mismatches |
| 0.1.1 | 0 mismatches | 0 mismatches |

Seven original passes were incorrect under the reviewed contract. Four
non-finite assertions and one malformed pointer now fail configuration.
Two cross-case file changes now fail verification. Six additional cases
already failed but required better diagnostics or earlier rejection.
All five conforming cases retained identical raw receipts.

This is an intentionally selected regression set. Both judges share code
and test expectations. The comparison does not measure production failure
frequency or verify a new Linux binary. Consumers that previously supplied
malformed pointers or non-finite expectations must correct their manifests.
The new input checks also add file reads. No throughput claim is made.
