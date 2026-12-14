# Reprocheck — check whether JSON output is reproducible

Start with the question you want to answer.

  Do two files match?             reprocheck compare before.json after.json
  Does my program still agree
  with a reviewed result?         reprocheck verify reprocheck.toml
  Can I save a receipt?           reprocheck report > receipt.json

verify and report both run commands from a trusted manifest. Review them first.
compare only reads files. Strict checks include key order and the final newline.

  reprocheck help verify          Set up a producer and read a report
  reprocheck help compare         Try a two-file experiment
  reprocheck help xcode           Run a Swift check with Claude in Xcode
  reprocheck help issues          Diagnose failures by issue code
  reprocheck help all             Read the complete guide
  reprocheck --version            Print the installed version

Exit codes   0 passed   1 difference or producer failure   2 input or usage error

## verify

    reprocheck verify [FILE.toml] [--offline]
    reprocheck report [FILE.toml] [--offline]

Both commands run the checks and print the same JSON. The default file is
reprocheck.toml in the current directory. Relative fixture paths and the
producer's working directory are based on the manifest's directory.

First check on macOS or Linux, in a new empty directory

~~~sh
printf '%s\n' '{"total":10}' > reviewed.json
printf '%s\n' '{"total":10}' > candidate.json
cat > reprocheck.toml <<'TOML'
version = 1
repetitions = 2
[[case]]
name = "summary"
expected = "reviewed.json"
[case.assertions]
"/total" = 10
[[case.variant]]
name = "current"
command = ["/bin/cat", "candidate.json"]
TOML
reprocheck verify
~~~

Expect passed=true and two hashes equal to baseline_sha256. Change just the
candidate total to 11 and run again. Expect assertion_failed and semantic_drift.

Replace /bin/cat and its argument with your trusted program and arguments.
Emit one JSON value on stdout. Add another [[case.variant]] to compare builds.
Use 2 to 100 repetitions. Pin reviewed inputs with a [case.pins] table mapping
paths to SHA-256 digests. Use JSON pointers for assertions. Within a key,
write ~1 for / and ~0 for ~. Missing fields fail even when you expect false.

Save a report separately from the inputs. Check passed, then cases[].issues
and cases[].variants[].issues. A report can contain nonfatal differences in
semantic_only mode. A configuration error may produce no JSON. Check the exit
code before reading redirected output.

Only run trusted manifests. Producers inherit the environment. Cargo and npm
offline flags are set even without --offline. Other network access is possible.

## compare

    reprocheck compare LEFT.json RIGHT.json

Compare two existing JSON files without executing a producer. Try this in a
new empty directory.

~~~sh
printf '%s\n' '{"a":1,"b":2}' > left.json
printf '%s\n' '{"b":2,"a":1}' > right.json
reprocheck compare left.json right.json
~~~

Expect {"comparison":"representation_drift"} and exit 1. The values agree
but the bytes differ. Compare left.json with itself for identical and exit 0.
Change a value for semantic_drift and exit 1. Invalid JSON returns exit 2.

## xcode

For a Mac with the local Swift demo installed, review Summary.swift and
reprocheck.toml in ~/.local/share/reprocheck/swift-demo first. Then run

    "$HOME/.local/bin/reprocheck" verify "$HOME/.local/share/reprocheck/swift-demo/reprocheck.toml" --offline

The demo runs /usr/bin/xcrun swift Summary.swift twice. Expect passed=true,
two hashes matching the baseline, and no issues. The assertions check a count
of 3 and a total of 10. The demo files are separate from the CLI archive.

Prompt for Claude Agent in Xcode

    Read the trusted reprocheck.toml and its producer commands. Run
    "$HOME/.local/bin/reprocheck" verify reprocheck.toml --offline
    from the project root before and after the edit. Report the exit codes,
    passed flags, changed hashes and issue codes. Preserve reviewed fixtures,
    pins and assertions. Explain any proposed contract change separately.

Use an absolute path to the manifest if the agent starts in another folder.
If a prompt requests permission, review the commands before approving.
Run ordinary build and test checks too. For a failed check, use
reprocheck help issues or reprocheck help followed by the issue code.

## issues

Read case issues and variant issues together. Keep the reviewed inputs intact
while diagnosing a mismatch. Try reprocheck help semantic_drift for one code.

    representation_drift  Check key order, whitespace, escaping and newline.
    semantic_drift        Compare values, types, missing keys and array order.
    cross_variant_drift   Compare the first hashes across builds or languages.
    not_repeatable        Compare one producer's repeats. Check time and ordering.
    assertion_failed      Check the pointer and expected value against the JSON.
    provenance_mismatch   Check for missing or changed pins and baseline edits.
    command_unavailable   Check the executable path, permissions and working dir.
    command_failed        Inspect the trusted program's exit status locally.
    privacy_violation     Inspect locally for forbidden keys or canary text.
    invalid_json          Emit one JSON value without logs or duplicate keys.
    invalid_config        Check TOML, version, repetitions, names and pointers.
    config_unavailable    Supply the path to a readable reprocheck.toml.
    baseline_unavailable  Check expected relative to the manifest directory.
    file_unavailable      Check both JSON paths and file permissions.

Strict mode fails on any byte difference. With semantic_only = true under
[[case]], stable formatting differences are allowed. Changing values or
nonrepeatable bytes still fail. Never weaken a check just to turn it green.
