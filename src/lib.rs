//! Read-only comparison of JSON evidence. No normalization of original bytes.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};

pub type Check<T> = Result<T, &'static str>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    version: u32,
    repetitions: usize,
    case: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    expected: String,
    #[serde(default)]
    semantic_only: bool,
    #[serde(default)]
    pins: BTreeMap<String, String>,
    #[serde(default)]
    assertions: BTreeMap<String, Value>,
    #[serde(default)]
    forbidden_keys: Vec<String>,
    #[serde(default)]
    canaries: Vec<String>,
    variant: Vec<Variant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Variant {
    name: String,
    command: Vec<String>,
}

#[derive(Serialize)]
pub struct Report {
    pub version: u32,
    pub passed: bool,
    pub cases: Vec<CaseReport>,
}

#[derive(Serialize)]
pub struct CaseReport {
    pub name: String,
    pub baseline_sha256: String,
    pub issues: BTreeSet<&'static str>,
    pub variants: Vec<Run>,
}

#[derive(Serialize)]
pub struct Run {
    pub name: String,
    pub hashes: Vec<String>,
    pub issues: BTreeSet<&'static str>,
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn contains(text: &str, canaries: &[String]) -> bool {
    canaries.iter().any(|needle| text.contains(needle))
}

fn private(value: &Value, case: &Case) -> bool {
    match value {
        Value::Object(map) => map.iter().any(|(k, v)| {
            case.forbidden_keys.contains(k) || contains(k, &case.canaries) || private(v, case)
        }),
        Value::Array(items) => items.iter().any(|v| private(v, case)),
        Value::String(s) => contains(s, &case.canaries),
        _ => false,
    }
}

// A last-key-wins parse could hide a changed claim or a privacy canary.
// Validate the full document first so serde_json's recursion limit applies.
fn unique_keys(raw: &serde_json::value::RawValue) -> Check<()> {
    use serde::de::{MapAccess, Visitor};
    use serde_json::value::RawValue;
    struct Object;
    impl<'de> Visitor<'de> for Object {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("unique JSON object")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
            let mut keys = BTreeSet::new();
            while let Some((key, child)) = map.next_entry::<String, &RawValue>()? {
                if key.starts_with("$serde_json::") || !keys.insert(key) {
                    return Err(serde::de::Error::custom("ambiguous key"));
                }
                unique_keys(child).map_err(serde::de::Error::custom)?;
            }
            Ok(())
        }
    }
    let text = raw.get();
    if text.starts_with('{') {
        let mut parser = serde_json::Deserializer::from_str(text);
        serde::Deserializer::deserialize_map(&mut parser, Object).map_err(|_| "invalid_json")?;
    } else if text.starts_with('[') {
        let items: Vec<&RawValue> = serde_json::from_str(text).map_err(|_| "invalid_json")?;
        for child in items {
            unique_keys(child)?;
        }
    }
    Ok(())
}

fn parse(bytes: &[u8]) -> Check<Value> {
    let value = serde_json::from_slice(bytes).map_err(|_| "invalid_json")?;
    unique_keys(serde_json::from_slice(bytes).map_err(|_| "invalid_json")?)?;
    Ok(value)
}

fn inspect(case: &Case, bytes: &[u8]) -> Check<Value> {
    let text = std::str::from_utf8(bytes).map_err(|_| "invalid_json")?;
    if contains(text, &case.canaries) {
        return Err("privacy_violation");
    }
    let value = parse(bytes)?;
    if private(&value, case) {
        return Err("privacy_violation");
    }
    Ok(value)
}

fn compare_values(left: &Value, right: &Value, byte_equal: bool) -> &'static str {
    if left != right {
        "semantic_drift"
    } else if !byte_equal {
        "representation_drift"
    } else {
        "identical"
    }
}

pub fn compare(left: &[u8], right: &[u8]) -> Check<&'static str> {
    let a = parse(left)?;
    let b = parse(right)?;
    Ok(compare_values(&a, &b, left == right))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

// TOML has no null literal. Non-finite floats become JSON null when
// deserialized into Value, even inside arrays and inline tables.
fn valid_assertion(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(items) => items.iter().all(valid_assertion),
        Value::Object(map) => map.values().all(valid_assertion),
        _ => true,
    }
}

fn valid_pointer(pointer: &str) -> bool {
    let mut chars = pointer.chars();
    if chars.next() != Some('/') {
        return false;
    }
    while let Some(c) = chars.next() {
        if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
            return false;
        }
    }
    true
}

pub fn configure(text: &str) -> Check<Config> {
    let config: Config = toml::from_str(text).map_err(|_| "invalid_config")?;
    if config.version != 1 || !(2..=100).contains(&config.repetitions) || config.case.is_empty() {
        return Err("invalid_config");
    }
    let mut cases = BTreeSet::new();
    let public_label = |label: &str| {
        valid_name(label) && !config.case.iter().any(|c| contains(label, &c.canaries))
    };
    for case in &config.case {
        let mut variants = BTreeSet::new();
        if !public_label(&case.name)
            || !cases.insert(&case.name)
            || case.variant.is_empty()
            || case.canaries.iter().any(String::is_empty)
            || case
                .assertions
                .iter()
                .any(|(key, value)| !valid_pointer(key) || !valid_assertion(value))
            || case
                .pins
                .values()
                .any(|hash| hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()))
            || case.variant.iter().any(|v| {
                !public_label(&v.name)
                    || !variants.insert(&v.name)
                    || v.command.first().is_none_or(|cmd| cmd.trim().is_empty())
            })
        {
            return Err("invalid_config");
        }
    }
    Ok(config)
}

fn check_pins(case: &Case, dir: &Path) -> bool {
    case.pins.iter().all(|(path, hash)| {
        fs::read(dir.join(path)).is_ok_and(|b| digest(&b).eq_ignore_ascii_case(hash))
    })
}

fn sample(dir: &Path, case: &Case, variant: &Variant) -> Check<(String, Value)> {
    let output = Command::new(&variant.command[0])
        .args(&variant.command[1..])
        .current_dir(dir)
        .env("CARGO_NET_OFFLINE", "true")
        .env("npm_config_offline", "true")
        .output()
        .map_err(|_| "command_unavailable")?;
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    if contains(&diagnostic, &case.canaries)
        || case.forbidden_keys.iter().any(|k| diagnostic.contains(k))
    {
        return Err("privacy_violation");
    }
    if !output.status.success() {
        return Err("command_failed");
    }
    let value = inspect(case, &output.stdout)?;
    Ok((digest(&output.stdout), value))
}

fn preflight(case: &Case, dir: &Path) -> Check<CaseReport> {
    let bytes = fs::read(dir.join(&case.expected)).map_err(|_| "baseline_unavailable")?;
    inspect(case, &bytes)?;
    let mut result = CaseReport {
        name: case.name.clone(),
        baseline_sha256: digest(&bytes),
        issues: BTreeSet::new(),
        variants: vec![],
    };
    if !check_pins(case, dir) {
        result.issues.insert("provenance_mismatch");
    }
    Ok(result)
}

fn unchanged(case: &Case, dir: &Path, result: &CaseReport) -> bool {
    fs::read(dir.join(&case.expected)).is_ok_and(|b| digest(&b) == result.baseline_sha256)
        && check_pins(case, dir)
}

fn verify_case(case: &Case, dir: &Path, repetitions: usize, result: &mut CaseReport) -> Check<()> {
    let Ok(bytes) = fs::read(dir.join(&case.expected)) else {
        result.issues.insert("provenance_mismatch");
        return Ok(());
    };
    if digest(&bytes) != result.baseline_sha256 || !check_pins(case, dir) {
        result.issues.insert("provenance_mismatch");
        return Ok(());
    }
    let baseline = inspect(case, &bytes)?;
    let mut first_variant = None;
    for variant in &case.variant {
        let mut run = Run {
            name: variant.name.clone(),
            hashes: vec![],
            issues: BTreeSet::new(),
        };
        for _ in 0..repetitions {
            let outcome = sample(dir, case, variant);
            if !unchanged(case, dir, result) {
                result.issues.insert("provenance_mismatch");
            }
            let (hash, value) = match outcome {
                Ok(sample) => sample,
                Err(reason) => {
                    run.issues.insert(reason);
                    break;
                }
            };
            if result.issues.contains("provenance_mismatch") {
                break;
            }
            if run.hashes.first().is_some_and(|first| first != &hash) {
                run.issues.insert("not_repeatable");
            }
            if run.hashes.is_empty() && first_variant.get_or_insert_with(|| hash.clone()) != &hash {
                result.issues.insert("cross_variant_drift");
            }
            if case
                .assertions
                .iter()
                .any(|(pointer, expected)| value.pointer(pointer) != Some(expected))
            {
                run.issues.insert("assertion_failed");
            }
            let change = compare_values(&baseline, &value, hash == result.baseline_sha256);
            if change != "identical" {
                run.issues.insert(change);
            }
            run.hashes.push(hash);
        }
        result.variants.push(run);
        if result.issues.contains("provenance_mismatch") {
            break;
        }
    }
    Ok(())
}

pub fn verify(config: &Config, dir: &Path) -> Check<Report> {
    let mut report = Report {
        version: 1,
        passed: true,
        cases: config
            .case
            .iter()
            .map(|case| preflight(case, dir))
            .collect::<Check<_>>()?,
    };
    if report.cases.iter().any(|case| !case.issues.is_empty()) {
        report.passed = false;
        return Ok(report);
    }
    for (case, result) in config.case.iter().zip(&mut report.cases) {
        verify_case(case, dir, config.repetitions, result)?;
        if result.issues.contains("provenance_mismatch") {
            break;
        }
    }
    for (case, result) in config.case.iter().zip(&mut report.cases) {
        if !unchanged(case, dir, result) {
            result.issues.insert("provenance_mismatch");
        }
        let fatal = |issue: &&str| {
            !case.semantic_only || !matches!(*issue, "representation_drift" | "cross_variant_drift")
        };
        if result.issues.iter().any(fatal)
            || result.variants.iter().any(|v| v.issues.iter().any(fatal))
        {
            report.passed = false;
        }
    }
    Ok(report)
}
