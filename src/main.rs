use reprocheck::{compare, configure, verify, Check};
use std::{env, fs, path::Path, process::ExitCode};

fn execute(args: &[String]) -> Check<bool> {
    match args {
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
        [flag] if flag == "--help" => {
            println!("reprocheck verify|report [FILE.toml] [--offline]\nreprocheck compare LEFT.json RIGHT.json");
            Ok(true)
        }
        _ => Err("usage"),
    }
}
fn main() -> ExitCode {
    match execute(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(code) => {
            eprintln!("reprocheck: {code}");
            ExitCode::from(2)
        }
    }
}
