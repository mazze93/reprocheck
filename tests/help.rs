use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reprocheck"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn help_is_available_without_running_a_manifest() {
    let overview = cli(&["--help"]);
    assert!(overview.status.success());
    assert_eq!(overview.stdout, cli(&["-h"]).stdout);
    assert_eq!(overview.stdout, cli(&[]).stderr);
    for topic in ["verify", "compare", "report"] {
        let result = cli(&[topic, "--help"]);
        assert!(result.status.success() && result.stderr.is_empty());
        assert_eq!(result.stdout, cli(&["help", topic]).stdout);
    }
    assert!(String::from_utf8(cli(&["help", "xcode"]).stdout)
        .unwrap()
        .contains("xcrun"));
    assert!(String::from_utf8(cli(&["help", "semantic_drift"]).stdout)
        .unwrap()
        .contains("array order"));
    let error = cli(&["help", "unknown"]);
    assert_eq!(error.status.code(), Some(2));
    assert!(error.stdout.is_empty());
}

#[test]
fn documented_shell_examples_return_the_expected_verdicts() {
    for (topic, code) in [("verify", 0), ("compare", 1)] {
        let text = String::from_utf8(cli(&["help", topic]).stdout).unwrap();
        let begin = text.find("printf ").unwrap();
        let example = text[begin..].split_once("\n\n").unwrap().0;
        let dir =
            std::env::temp_dir().join(format!("reprocheck-example-{}-{topic}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = std::env::join_paths(
            std::iter::once(
                std::path::Path::new(env!("CARGO_BIN_EXE_reprocheck"))
                    .parent()
                    .unwrap(),
            )
            .chain([
                std::path::Path::new("/usr/bin"),
                std::path::Path::new("/bin"),
            ]),
        )
        .unwrap();
        let output = Command::new("/bin/sh")
            .args(["-ec", example])
            .current_dir(&dir)
            .env("PATH", path)
            .output()
            .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(output.status.code(), Some(code));
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        if code == 0 {
            assert_eq!(report["passed"], true);
        } else {
            assert_eq!(report["comparison"], "representation_drift");
        }
    }
}
