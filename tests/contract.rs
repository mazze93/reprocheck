use reprocheck::{compare, configure, digest, verify};
use std::{fs, path::Path, process::Command};

#[test]
fn distinguishes_changes() {
    for (other, status) in [
        (r#"{"a":1,"b":null}"#, "identical"),
        (r#"{"b":null, "a":1}"#, "representation_drift"),
        (r#"{"a":1}"#, "semantic_drift"),
        (r#"{"a":"1","b":null}"#, "semantic_drift"),
    ] {
        assert_eq!(
            compare(br#"{"a":1,"b":null}"#, other.as_bytes()),
            Ok(status)
        );
    }
    assert_eq!(compare(b"[1,2]", b"[2,1]"), Ok("semantic_drift"));
    assert_eq!(
        compare(b"123456789012345678901234", b"123456789012345678901235"),
        Ok("semantic_drift")
    );
    for raw in [
        r#"{"x":1,"\u0078":2}"#,
        r#"[{"b":1,"b":2}]"#,
        r#"{"$serde_json::private::Number":"1"}"#,
        "",
        "NaN",
    ] {
        assert!(compare(raw.as_bytes(), b"{}").is_err());
    }
}

fn config(script: &str) -> String {
    format!(
        r#"version = 1
repetitions = 2
[[case]]
name = "trial"
expected = "fixtures/reviewed.json"
canaries = ["PRIVATE-CANARY"]
forbidden_keys = ["token"]
[case.assertions]
"/attribution" = "unresolved"
[[case.variant]]
name = "candidate"
command = ["python3","-c",{}]"#,
        serde_json::to_string(script).unwrap()
    )
}

fn check(text: &str) -> reprocheck::Report {
    verify(&configure(text).unwrap(), Path::new(".")).unwrap()
}

#[test]
fn assertions_are_independent_of_baseline_and_pins_are_enforced() {
    let correct = config("print(open('fixtures/reviewed.json').read().strip())");
    assert!(check(&correct).passed);
    let wrong = check(&correct.replace("\"unresolved\"", "\"verified\""));
    assert!(!wrong.passed);
    assert!(wrong.cases[0].variants[0]
        .issues
        .contains("assertion_failed"));
    let hash = digest(&fs::read("fixtures/reviewed.json").unwrap());
    let pinned = correct.replace(
        "[case.assertions]",
        &format!("[case.pins]\n\"fixtures/reviewed.json\" = \"{hash}\"\n[case.assertions]"),
    );
    assert!(check(&pinned).passed);
    let rejected = check(&pinned.replace(&hash, &"0".repeat(64)));
    assert!(!rejected.passed && rejected.cases[0].variants.is_empty());
    assert!(configure(&correct.replace("version = 1", "version = 2")).is_err());
    assert!(configure(&correct.replace("repetitions", "typo")).is_err());
    assert!(configure(&correct.replace("candidate", "PRIVATE-CANARY")).is_err());
    assert!(configure(&correct.replace("trial", "PRIVATE-CANARY")).is_err());
}

#[test]
fn semantic_mode_allows_only_stable_representation_changes() {
    let config = config(r#"print('{"counts":[5,8],"attribution":"unresolved"}')"#);
    assert!(!check(&config).passed);
    let relaxed = config.replace("[[case]]", "[[case]]\nsemantic_only = true");
    assert!(check(&relaxed).passed);
    assert!(!check(&relaxed.replace("[5,8]", "[5]")).passed);
}

#[test]
fn no_private_output_in_cli_diagnostics() {
    let dir = std::env::temp_dir().join(format!("reprocheck-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("fixtures")).unwrap();
    fs::copy("fixtures/reviewed.json", dir.join("fixtures/reviewed.json")).unwrap();
    for (script, reason) in [
        ("print('PRIVATE-CANARY')", "privacy_violation"),
        (
            "import sys; print('PRIVATE-CANARY',file=sys.stderr)",
            "privacy_violation",
        ),
        (
            r#"print('{"nested":[{"token":"hidden"}]}')"#,
            "privacy_violation",
        ),
        ("print('not-json')", "invalid_json"),
        ("raise SystemExit(7)", "command_failed"),
        (
            "from pathlib import Path; p=Path('flag'); print(int(p.exists())); p.touch()",
            "not_repeatable",
        ),
    ] {
        let path = dir.join("test.toml");
        fs::write(&path, config(script)).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_reprocheck"))
            .arg("verify")
            .arg(path)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(
            stdout.contains(reason)
                && !stdout.contains("PRIVATE-CANARY")
                && !stdout.contains("hidden")
                && out.stderr.is_empty()
        );
    }
    fs::remove_dir_all(dir).unwrap();
}
