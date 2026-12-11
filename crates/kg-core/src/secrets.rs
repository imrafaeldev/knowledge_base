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
