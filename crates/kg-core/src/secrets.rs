//! Secret detection: nothing that looks like a credential is written without the client's explicit
//! confirmation, call by call (port of the legacy `segredos.py`). Detection is a safety latch, not a ban:
//! the agent asks the client (without echoing the value) and repeats the call with `secretConfirmed`.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::{KgError, Result};

struct Patterns {
    named: Vec<(&'static str, Regex)>,
    assignment: Regex,
    env_line: Regex,
    constant: Regex,
    identifier: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        named: vec![
            ("chave privada", Regex::new(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----").unwrap()),
            ("token GitHub", Regex::new(r"\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})").unwrap()),
            ("chave AWS", Regex::new(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b").unwrap()),
            ("chave de API (sk-)", Regex::new(r"\bsk-(?:[A-Za-z0-9_-]{2,}-)?[A-Za-z0-9]{24,}").unwrap()),
            ("token Slack", Regex::new(r"\bxox[abposr]-[A-Za-z0-9-]{10,}").unwrap()),
            ("JWT", Regex::new(r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}").unwrap()),
        ],
        // the legacy pattern starts with a (?<![a-z]) look-behind, checked by hand in `suspicious_assignment`
        assignment: Regex::new(
            r#"(?i)(senha|password|passwd|pwd|secret|segredo|token|api[_-]?key|client[_-]?secret)\b["']?\s*[:=]\s*["']?([^\s"'`,;)}\]]+)"#,
        )
        .unwrap(),
        env_line: Regex::new(r"(?m)^\s*(?:export\s+)?[A-Z][A-Z0-9_]{2,}=\S+").unwrap(),
        constant: Regex::new(r"^[A-Z_]+$").unwrap(),
        identifier: Regex::new(r"^[a-z]+(?:[A-Z][a-z0-9]*)+\(?$").unwrap(),
    })
}

const TYPE_WORDS: &[&str] = &[
    "string",
    "str",
    "number",
    "int",
    "integer",
    "bool",
    "boolean",
    "true",
    "false",
    "null",
    "none",
    "nil",
    "required",
    "optional",
    "obrigatorio",
    "obrigatória",
    "obrigatoria",
    "env",
    "string[]",
    "bytes",
    "uuid",
    "redacted",
    "omitido",
    "xxx",
    "***",
    "<redacted>",
];

fn suspicious_assignment(text: &str) -> bool {
    let p = patterns();
    let mut pos = 0;
    while pos <= text.len() {
        let Some(c) = p.assignment.captures_at(text, pos) else {
            break;
        };
        let whole = c.get(0).unwrap();
        let start = whole.start();
        let next = start
            + text[start..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
        if text[..start]
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_ascii_alphabetic())
        {
            pos = next;
            continue;
        }
        pos = whole.end().max(next);
        let value = &c[2];
        if value.chars().count() < 8 || TYPE_WORDS.contains(&value.to_lowercase().as_str()) {
            continue;
        }
        if value.starts_with(['<', '$', '%', '{', '[', '('])
            || value.starts_with("os.")
            || value.contains("process.env")
        {
            continue;
        }
        if p.constant.is_match(value) || p.identifier.is_match(value) {
            continue; // a variable/constant name or identifier, not a secret literal
        }
        return true;
    }
    false
}

/// Kind of secret found in `text`, if any.
pub fn detect(text: &str) -> Option<&'static str> {
    let p = patterns();
    if let Some((name, _)) = p.named.iter().find(|(_, r)| r.is_match(text)) {
        return Some(name);
    }
    if suspicious_assignment(text) {
        return Some("atribuição de credencial com valor literal");
    }
    if p.env_line.find_iter(text).count() >= 3 {
        return Some("conteúdo semelhante a arquivo .env");
    }
    None
}

fn walk(value: &Value, path: String, out: &mut Vec<(String, &'static str)>) {
    match value {
        Value::String(s) => {
            if let Some(kind) = detect(s) {
                out.push((path, kind));
            }
        }
        Value::Object(o) => {
            for (k, v) in o {
                if k == "hash" || k == "commit" {
                    continue;
                }
                walk(
                    v,
                    if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    },
                    out,
                );
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                walk(v, format!("{path}[{i}]"), out);
            }
        }
        _ => {}
    }
}

/// `(field path, kind)` of every possible secret, never the value.
pub fn scan(value: &Value) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    walk(value, String::new(), &mut out);
    out
}

/// Rejects possible credentials unless the client explicitly confirmed this write.
pub fn require_confirmation(value: &Value, confirmed: bool, label: &str) -> Result<()> {
    if confirmed {
        return Ok(());
    }
    let found = scan(value);
    if found.is_empty() {
        return Ok(());
    }
    let details = found
        .iter()
        .map(|(path, kind)| format!("field '{path}': {kind}"))
        .collect::<Vec<_>>()
        .join("; ");
    Err(KgError::new(
        "SEGREDO_DETECTADO",
        format!("{label}: possible secret detected ({details})"),
    )
    .at(found[0].0.clone())
    .hint(HINT)
    .with(
        "matches",
        json!(
            found
                .iter()
                .map(|(path, kind)| json!({"path": path, "kind": kind}))
                .collect::<Vec<_>>()
        ),
    ))
}

/// What the agent must do when a secret is found (shared by every write path).
pub const HINT: &str = "Nada foi gravado. Pergunte ao cliente (sem repetir o valor) se quer guardar este segredo, avisando que o kg \
pode ser versionado/sincronizado e o valor ficar em histórico e backups; com um sim claro, repita com secretConfirmed; \
senão remova o valor";

/// `.env` files (but not `.env.example`).
pub fn is_env_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name == ".env" || name.starts_with(".env.") {
        return !name.ends_with(".example");
    }
    name.ends_with(".env")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn detects_like_the_legacy() {
        assert_eq!(
            detect("token ghp_abcdefghijklmnopqrstuvwxyz0123"),
            Some("token GitHub")
        );
        assert_eq!(detect("AKIAABCDEFGHIJKLMNOP"), Some("chave AWS"));
        assert_eq!(
            detect("password = hunter2hunter2"),
            Some("atribuição de credencial com valor literal")
        );
        assert_eq!(detect("password: string"), None);
        assert_eq!(detect("password = ${DB_PASSWORD}"), None);
        assert_eq!(detect("password = DB_PASSWORD"), None);
        assert_eq!(detect("api_key = getApiKey("), None);
        assert_eq!(
            detect("mypassword = abcdefghijk"),
            None,
            "look-behind: preceded by a letter"
        );
        assert_eq!(
            detect("A_B=1\nC_D=2\nE_F=3"),
            Some("conteúdo semelhante a arquivo .env")
        );
        assert_eq!(detect("a perfectly normal sentence"), None);
        let found = scan(
            &json!({"title": "x", "items": [{"text": "sk-abcdefghijklmnopqrstuvwxyz12"}], "hash": "password=abcdefghijk"}),
        );
        assert_eq!(
            found,
            vec![("items[0].text".to_string(), "chave de API (sk-)")]
        );
        assert!(
            is_env_file("a/.env")
                && is_env_file(".env.local")
                && !is_env_file(".env.example")
                && is_env_file("prod.env")
        );
    }

    #[test]
    fn secret_contracts_match_python_without_emitting_values() {
        use std::{path::Path, process::Command};

        let fixture = json!({
            "texts": {
                "private-key": "-----BEGIN RSA PRIVATE KEY-----",
                "github": "ghp_abcdefghijklmnopqrstuvwxyz0123",
                "aws": "AKIAABCDEFGHIJKLMNOP",
                "api": "sk-abcdefghijklmnopqrstuvwxyz012345",
                "slack": "xoxb-abcdefghijklm",
                "jwt": "eyJabcdefghijk.eyJabcdefghijk.abcdefghijk",
                "assignment": "password = synthetic-secret-value-12345",
                "template": "password = ${DB_PASSWORD}",
                "variable": "password = DB_PASSWORD",
                "identifier": "api_key = getApiKey(",
                "embedded-name": "mypassword = synthetic-secret-value",
                "env-two-lines": "A_B=1\nC_D=2",
                "env-three-lines": "A_B=1\nC_D=2\nE_F=3",
                "normal": "a perfectly ordinary sentence"
            },
            "item": {
                "description": "password = synthetic-secret-value-12345",
                "sources": [{
                    "hash": "password = ignored-secret-value",
                    "commit": "sk-abcdefghijklmnopqrstuvwxyz012345",
                    "note": "xoxb-abcdefghijklm"
                }],
                "nested": [{"text": "ghp_abcdefghijklmnopqrstuvwxyz0123"}]
            },
            "secret": {"description": "password = synthetic-secret-value-12345"},
            "paths": [
                ".env", "folder/.env.local", ".env.example", "prod.env",
                "folder/.env.example.env", "config"
            ]
        });
        let script = r#"
import json, sys
from kglib import segredos
f = json.loads(sys.argv[1])
def kind(text):
    return segredos.detectar(text)
findings = sorted(
    [[path, kind(text)] for path, text in segredos._textos(f["item"], "")
     if kind(text)],
    key=lambda item: item[0]
)
secret = f["secret"]["description"].split("=", 1)[1].strip()
try:
    segredos.exigir_sem_segredos(f["secret"], "fixture")
    blocked = False
    error_has_value = False
except Exception as error:
    blocked = True
    error_has_value = secret in str(error)
with segredos.confirmacao(True):
    segredos.exigir_sem_segredos(f["secret"], "fixture")
    confirmed_allowed = True
with segredos.confirmacao(False):
    segredos.exigir_sem_segredos({"description": "ordinary text"}, "fixture")
    safe_allowed = True
print(json.dumps({
    "detected": {name: kind(text) for name, text in f["texts"].items()},
    "findings": findings,
    "blocked": blocked,
    "confirmedAllowed": confirmed_allowed,
    "safeAllowed": safe_allowed,
    "errorHasValue": error_has_value,
    "envPaths": [segredos.eh_arquivo_env(path) for path in f["paths"]]
}))
"#;
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(fixture.to_string())
            .env("PYTHONPATH", project_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let python: Value = serde_json::from_slice(&output.stdout).unwrap();
        let detected = fixture["texts"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, text)| (name.clone(), json!(detect(text.as_str().unwrap()))))
            .collect::<serde_json::Map<_, _>>();
        let mut findings = scan(&fixture["item"])
            .into_iter()
            .map(|(path, kind)| json!([path, kind]))
            .collect::<Vec<_>>();
        findings.sort_by_key(|finding| finding[0].as_str().unwrap().to_string());
        let secret = fixture["secret"]["description"]
            .as_str()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .trim();
        let error = require_confirmation(&fixture["secret"], false, "fixture").unwrap_err();
        let actual = json!({
            "detected": detected,
            "findings": findings,
            "blocked": true,
            "confirmedAllowed": require_confirmation(&fixture["secret"], true, "fixture").is_ok(),
            "safeAllowed": require_confirmation(&json!({"description": "ordinary text"}), false, "fixture").is_ok(),
            "errorHasValue": error.to_string().contains(secret),
            "envPaths": fixture["paths"].as_array().unwrap().iter()
                .map(|path| is_env_file(path.as_str().unwrap())).collect::<Vec<_>>()
        });
        assert_eq!(actual, python);
    }
}
