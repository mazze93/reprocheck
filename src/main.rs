use reprocheck::{compare, configure, verify, Check};
use std::{env, fs, path::Path, process::ExitCode};

const GUIDE: &str = include_str!("../docs/help.md");

fn help(topic: &str) -> Check<bool> {
    let mut sections = GUIDE.split("\n## ");
    let overview = sections.next().unwrap_or_default();
    let subject = if topic == "report" { "verify" } else { topic };
    let text = match subject {
        "" => overview,
        "all" => GUIDE,
        _ => sections
            .find_map(|section| {
                let (title, body) = section.split_once('\n')?;
                (title == subject).then_some(body)
            })
            .or_else(|| {
                GUIDE.lines().find(|line| {
                    line.starts_with("    ")
                        && line.split_whitespace().next() == Some(subject)
                        && subject.contains('_')
                })
            })
            .ok_or("usage")?,
    };
    for line in text.trim_matches('\n').lines() {
        if !matches!(line, "~~~sh" | "~~~") {
            println!("{}", line.strip_prefix("    ").unwrap_or(line));
        }
    }
    Ok(true)
}

fn execute(args: &[String]) -> Check<bool> {
    match args {
        [flag] if matches!(flag.as_str(), "--help" | "-h" | "help") => help(""),
        [flag, topic] if matches!(flag.as_str(), "help" | "--help") => help(topic),
        [op, flag]
            if matches!(op.as_str(), "verify" | "report" | "compare")
                && matches!(flag.as_str(), "-h" | "--help") =>
        {
            help(op)
        }
        [op, a, b] if op == "compare" => {
            let left = fs::read(a).map_err(|_| "file_unavailable")?;
            let right = fs::read(b).map_err(|_| "file_unavailable")?;
            let status = compare(&left, &right)?;
            println!("{}", serde_json::json!({"comparison":status}));
            Ok(status == "identical")
        }
        [op, rest @ ..] if op == "verify" || op == "report" => {
            let mut config = None;
            for arg in rest {
                if arg == "--offline" {
                    continue;
                }
                if arg.starts_with('-') || config.replace(arg.as_str()).is_some() {
                    return Err("usage");
                }
            }
            let path = Path::new(config.unwrap_or("reprocheck.toml"))
                .canonicalize()
                .map_err(|_| "config_unavailable")?;
            let data = fs::read_to_string(&path).map_err(|_| "config_unavailable")?;
            let report = verify(&configure(&data)?, path.parent().ok_or("invalid_config")?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|_| "report_error")?
            );
            Ok(report.passed)
        }
        [flag] if flag == "--version" => {
            println!("reprocheck {}", env!("CARGO_PKG_VERSION"));
            Ok(true)
        }
        _ => Err("usage"),
    }
}
fn main() -> ExitCode {
    if env::args_os().len() == 1 {
        eprintln!("{}", GUIDE.split("\n## ").next().unwrap_or_default().trim());
        return ExitCode::from(2);
    }
    match execute(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(code) => {
            eprintln!("reprocheck: {code}");
            if code == "usage" {
                eprintln!("Try 'reprocheck --help' for commands and examples.");
            } else {
                eprintln!("Try 'reprocheck help {code}' for a hint.");
            }
            ExitCode::from(2)
        }
    }
}
