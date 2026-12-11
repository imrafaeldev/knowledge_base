//! Strict, deterministic TOON (Token-Oriented Object Notation) codec — port of the legacy `toon.py`.
//!
//! Supported subset of TOON 4.4 and nothing more (the decoder rejects the rest with line and reason):
//! comma delimiter; 2-space indentation; no tabs, blank lines or trailing spaces; objects
//! (`key: value`), primitive arrays (`key[3]: a,b,c`), flat tabular arrays (`key[2]{a,b}:`),
//! list arrays (`- item`) and empty arrays (`key: []`, `key[0]:` is also read). Types round-trip:
//! string, integer, float (always written with a decimal point), boolean and null. Ambiguous data
//! (unquoted leading zero, stray quotes, wrong counts, repeated keys) is an error, never a guess.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Number, Value};

use crate::KgError;

pub const LIMIT_BYTES: usize = 2_000_000;
pub const MAX_DEPTH: usize = 32;
pub const MAX_ITEMS: usize = 50_000;

static SIMPLE_KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_.]*$").unwrap());
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?$").unwrap());
static LOOKS_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$").unwrap());
static ARRAY_HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[(0|[1-9][0-9]*)\]").unwrap());
static TABULAR_ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[[0-9]+\]\{").unwrap());
static OBJECT_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_.]*(:( |$)|\[)").unwrap());
static FIELD_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^([A-Za-z_][A-Za-z0-9_.]*|"(\\.|[^"\\])*")(:( |$)|\[)"#).unwrap()
});

fn err(message: impl Into<String>, path: impl Into<String>) -> KgError {
    KgError::new("TOON_INVALID", message).at(path)
}

fn limit(message: impl Into<String>, path: impl Into<String>) -> KgError {
    KgError::new("TOON_LIMIT", message).at(path)
}

// ------------------------------------------------------------------ encoding

fn is_primitive(v: &Value) -> bool {
    !matches!(v, Value::Array(_) | Value::Object(_))
}

fn check_text(v: &str, path: &str) -> Result<(), KgError> {
    for c in v.chars() {
        if (c as u32) < 32 && !matches!(c, '\n' | '\r' | '\t') {
            return Err(err(
                format!("control character U+{:04X} cannot be represented", c as u32),
                path,
            )
            .hint("remove the character"));
        }
    }
    Ok(())
}

fn needs_quotes(s: &str) -> bool {
    s.is_empty()
        || s != s.trim()
        || matches!(s, "true" | "false" | "null")
        || LOOKS_NUMBER.is_match(s.strip_prefix('+').unwrap_or(s))
        || s.starts_with('-')
        || s.starts_with('#')
        || s.chars().any(|c| ":\"\\[]{},\n\r\t".contains(c))
}

fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn float_text(f: f64) -> String {
    // Rust's Display gives the shortest round-trip digits without an exponent, like Python's Decimal 'f'
    let t = format!("{f}");
    if t.contains('.') { t } else { format!("{t}.0") }
}

fn value(v: &Value, path: &str) -> Result<String, KgError> {
    Ok(match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                let f = n.as_f64().unwrap_or(f64::NAN);
                if !f.is_finite() {
                    return Err(err("non-finite number", path).hint("use a finite number or null"));
                }
                float_text(f)
            }
        }
        Value::String(s) => {
            check_text(s, path)?;
            if needs_quotes(s) {
                quoted(s)
            } else {
                s.clone()
            }
        }
        _ => unreachable!("primitive"),
    })
}

fn key(k: &str, path: &str) -> Result<String, KgError> {
    check_text(k, path)?;
    Ok(if SIMPLE_KEY.is_match(k) {
        k.to_string()
    } else {
        quoted(k)
    })
}

fn tabular(arr: &[Value]) -> Option<Vec<String>> {
    let first = arr.first()?.as_object()?;
    if first.is_empty() {
        return None;
    }
    let fields: Vec<String> = first.keys().cloned().collect();
    let ok = arr.iter().all(|x| {
        x.as_object().is_some_and(|o| {
            !o.is_empty() && o.keys().eq(fields.iter()) && o.values().all(is_primitive)
        })
    });
    ok.then_some(fields)
}

fn write_array(
    out: &mut Vec<String>,
    prefix: &str,
    arr: &[Value],
    level: usize,
    path: &str,
) -> Result<(), KgError> {
    if level > MAX_DEPTH {
        return Err(limit("nesting too deep", path));
    }
    let n = arr.len();
    let in_item = prefix.ends_with("- ");
    if n == 0 {
        out.push(if in_item {
            format!("{prefix}[0]:")
        } else if !prefix.trim().is_empty() {
            format!("{prefix}: []")
        } else {
            "[]".into()
        });
        return Ok(());
    }
    if arr.iter().all(is_primitive) {
        let vals: Result<Vec<String>, _> = arr
            .iter()
            .enumerate()
            .map(|(i, x)| value(x, &format!("{path}[{i}]")))
            .collect();
        out.push(format!("{prefix}[{n}]: {}", vals?.join(",")));
        return Ok(());
    }
    let fields = if in_item { None } else { tabular(arr) };
    let ind = "  ".repeat(level);
    if let Some(fields) = fields {
        let keys: Result<Vec<String>, _> = fields.iter().map(|c| key(c, path)).collect();
        out.push(format!("{prefix}[{n}]{{{}}}:", keys?.join(",")));
        for (i, row) in arr.iter().enumerate() {
            let o = row.as_object().expect("tabular");
            let cells: Result<Vec<String>, _> = fields
                .iter()
                .map(|c| value(&o[c], &format!("{path}[{i}].{c}")))
                .collect();
            out.push(format!("{ind}{}", cells?.join(",")));
        }
        return Ok(());
    }
    out.push(format!("{prefix}[{n}]:"));
    for (i, item) in arr.iter().enumerate() {
        let c = format!("{path}[{i}]");
        match item {
            Value::Array(a) => write_array(out, &format!("{ind}- "), a, level + 1, &c)?,
            Value::Object(o) => {
                if o.is_empty() {
                    out.push(format!("{ind}-"));
                    continue;
                }
                for (j, (k, v)) in o.iter().enumerate() {
                    let start = if j == 0 {
                        format!("{ind}- ")
                    } else {
                        "  ".repeat(level + 1)
                    };
                    write_field(out, &start, k, v, level + 1, &c)?;
                }
            }
            p => out.push(format!("{ind}- {}", value(p, &c)?)),
        }
    }
    Ok(())
}

fn write_field(
    out: &mut Vec<String>,
    start: &str,
    k: &str,
    v: &Value,
    level: usize,
    path: &str,
) -> Result<(), KgError> {
    if level > MAX_DEPTH {
        return Err(limit("nesting too deep", path));
    }
    let c = if path.is_empty() {
        k.to_string()
    } else {
        format!("{path}.{k}")
    };
    let kk = key(k, &c)?;
    match v {
        Value::Array(a) => write_array(out, &format!("{start}{kk}"), a, level + 1, &c),
        Value::Object(o) => {
            out.push(format!("{start}{kk}:"));
            for (k2, v2) in o {
                write_field(out, &"  ".repeat(level + 1), k2, v2, level + 1, &c)?;
            }
            Ok(())
        }
        p => {
            out.push(format!("{start}{kk}: {}", value(p, &c)?));
            Ok(())
        }
    }
}

/// Canonical serialization (ends with a newline). Key and item order is the one received.
pub fn encode(v: &Value) -> Result<String, KgError> {
    let mut out = Vec::new();
    match v {
        Value::Object(o) => {
            for (k, val) in o {
                write_field(&mut out, "", k, val, 0, "")?;
            }
        }
        Value::Array(a) => write_array(&mut out, "", a, 1, "")?,
        p => out.push(value(p, "")?),
    }
    let text = if out.is_empty() {
        String::new()
    } else {
        out.join("\n") + "\n"
    };
    if text.len() > LIMIT_BYTES {
        return Err(
            limit(format!("document larger than {LIMIT_BYTES} bytes"), "")
                .hint("split the content"),
        );
    }
    Ok(text)
}

// ------------------------------------------------------------------ decoding

struct Reader {
    /// (level, content, line number)
    lines: Vec<(usize, String, usize)>,
    i: usize,
    items: usize,
}

type R<T> = Result<T, KgError>;

impl Reader {
    fn new(text: &str) -> R<Self> {
        let mut raw: Vec<&str> = text.split('\n').collect();
        if raw.last() == Some(&"") {
            raw.pop();
        }
        let mut lines = Vec::with_capacity(raw.len());
        for (idx, line) in raw.iter().enumerate() {
            let n = idx + 1;
            let content = line.trim_start_matches(' ');
            let spaces = line.len() - content.len();
            if content.is_empty() {
                return Err(err("blank line", format!("line {n}")).hint("remove empty lines"));
            }
            if content.starts_with('\t') || line.contains('\r') {
                return Err(
                    err("tab in indentation or carriage return", format!("line {n}"))
                        .hint("use 2 spaces and LF line breaks"),
                );
            }
            if content != content.trim_end() {
                return Err(err("trailing space", format!("line {n}")));
            }
            if spaces % 2 != 0 {
                return Err(err(
                    "indentation is not a multiple of 2",
                    format!("line {n}"),
                ));
            }
            lines.push((spaces / 2, content.to_string(), n));
        }
        Ok(Reader {
            lines,
            i: 0,
            items: 0,
        })
    }

    fn fail<T>(&self, message: impl Into<String>, n: usize) -> R<T> {
        Err(err(message, format!("line {n}")))
    }

    fn count(&mut self, n: usize, line: usize) -> R<()> {
        self.items += n;
        if self.items > MAX_ITEMS {
            return Err(limit(
                format!("more than {MAX_ITEMS} items"),
                format!("line {line}"),
            )
            .hint("split the document"));
        }
        Ok(())
    }

    fn current(&self) -> Option<(usize, String, usize)> {
        self.lines.get(self.i).cloned()
    }

    /// Byte index after the closing quote and the decoded text; `start` is the opening quote.
    fn end_quote(&self, s: &str, start: usize, n: usize) -> R<(usize, String)> {
        let bytes = s.as_bytes();
        let mut out = String::new();
        let mut j = start + 1;
        while j < bytes.len() {
            let c = s[j..].chars().next().expect("char boundary");
            match c {
                '\\' => {
                    let next = s[j + 1..].chars().next();
                    let decoded = match next {
                        Some('\\') => '\\',
                        Some('"') => '"',
                        Some('n') => '\n',
                        Some('r') => '\r',
                        Some('t') => '\t',
                        _ => {
                            return Err(err("unknown escape", format!("line {n}"))
                                .hint(r#"accepted escapes: \\ \" \n \r \t"#));
                        }
                    };
                    out.push(decoded);
                    j += 2;
                }
                '"' => return Ok((j + 1, out)),
                c if (c as u32) < 32 => return self.fail("control character inside text", n),
                c => {
                    out.push(c);
                    j += c.len_utf8();
                }
            }
        }
        self.fail("unclosed quotes", n)
    }

    fn primitive(&self, token: &str, n: usize) -> R<Value> {
        if token.starts_with('"') {
            let (end, text) = self.end_quote(token, 0, n)?;
            if end != token.len() {
                return self.fail("content after the quoted text", n);
            }
            return Ok(Value::String(text));
        }
        if token.is_empty() {
            return Err(
                err("empty unquoted value", format!("line {n}")).hint(r#"use "" for empty text"#)
            );
        }
        if token != token.trim() {
            return self.fail("space around the value", n);
        }
        match token {
            "null" => return Ok(Value::Null),
            "true" => return Ok(Value::Bool(true)),
            "false" => return Ok(Value::Bool(false)),
            _ => {}
        }
        if NUMBER.is_match(token) {
            if token.contains(['.', 'e', 'E']) {
                let f: f64 = token
                    .parse()
                    .map_err(|_| err("number out of range", format!("line {n}")))?;
                if !f.is_finite() {
                    return self.fail("number out of range", n);
                }
                return Ok(Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or(Value::Null));
            }
            if let Ok(i) = token.parse::<i64>() {
                return Ok(Value::Number(i.into()));
            }
            if let Ok(u) = token.parse::<u64>() {
                return Ok(Value::Number(u.into()));
            }
            return self.fail("integer out of range", n);
        }
        if LOOKS_NUMBER.is_match(token) {
            return Err(
                err(format!("ambiguous number: {token}"), format!("line {n}"))
                    .hint("quote text with a leading zero"),
            );
        }
        if token.starts_with('-') || token.chars().any(|c| ":\"\\[]{}".contains(c)) {
            let short: String = token.chars().take(40).collect();
            return Err(err(
                format!("text that needs quotes: {short}"),
                format!("line {n}"),
            )
            .hint("put the text between quotes"));
        }
        check_text(token, &format!("line {n}"))?;
        Ok(Value::String(token.to_string()))
    }

    /// Comma-separated values, respecting quotes.
    fn split(&self, s: &str, n: usize) -> R<Vec<String>> {
        let bytes = s.as_bytes();
        let mut parts = Vec::new();
        let (mut j, mut start) = (0usize, 0usize);
        while j < bytes.len() {
            if bytes[j] == b'"' && j == start {
                let (end, _) = self.end_quote(s, j, n)?;
                j = end;
                if j < bytes.len() && bytes[j] != b',' {
                    return self.fail("expected a comma after the quoted text", n);
                }
                continue;
            }
            if bytes[j] == b',' {
                parts.push(s[start..j].to_string());
                start = j + 1;
            }
            j += 1;
        }
        parts.push(s[start..].to_string());
        Ok(parts)
    }

    /// (key, rest) from the start of a field.
    fn key<'a>(&self, s: &'a str, n: usize) -> R<(String, &'a str)> {
        if s.starts_with('"') {
            let (end, text) = self.end_quote(s, 0, n)?;
            return Ok((text, &s[end..]));
        }
        let j = s.find([':', '[', '{']).unwrap_or(s.len());
        let k = &s[..j];
        if !SIMPLE_KEY.is_match(k) {
            let short: String = k.chars().take(40).collect();
            return Err(err(format!("invalid key: {short:?}"), format!("line {n}"))
                .hint("keys outside [A-Za-z0-9_.] go between quotes"));
        }
        Ok((k.to_string(), &s[j..]))
    }

    fn object(&mut self, level: usize, mut dest: Map<String, Value>) -> R<Map<String, Value>> {
        while let Some((l, content, n)) = self.current() {
            if l != level || content.starts_with("- ") || content == "-" {
                break;
            }
            self.i += 1;
            self.field(&mut dest, &content, level, n)?;
        }
        if let Some((l, _, n)) = self.current()
            && l > level
        {
            return self.fail("unexpected indentation", n);
        }
        Ok(dest)
    }

    fn field(
        &mut self,
        dest: &mut Map<String, Value>,
        content: &str,
        level: usize,
        n: usize,
    ) -> R<()> {
        let (k, rest) = self.key(content, n)?;
        if dest.contains_key(&k) {
            return self.fail(format!("repeated key: {k}"), n);
        }
        self.count(1, n)?;
        let v = if rest.starts_with('[') {
            self.array(rest, level + 1, n)?
        } else if rest == ": []" {
            Value::Array(vec![])
        } else if rest == ":" {
            if level + 1 > MAX_DEPTH {
                return Err(limit("nesting too deep", format!("line {n}")));
            }
            Value::Object(self.object(level + 1, Map::new())?)
        } else if let Some(p) = rest.strip_prefix(": ") {
            self.primitive(p, n)?
        } else {
            return self.fail("expected ':' after the key", n);
        };
        dest.insert(k, v);
        Ok(())
    }

    fn array(&mut self, rest: &str, level: usize, n: usize) -> R<Value> {
        if level > MAX_DEPTH {
            return Err(limit("nesting too deep", format!("line {n}")));
        }
        let Some(m) = ARRAY_HEADER.captures(rest) else {
            return Err(err("invalid array header", format!("line {n}"))
                .hint("use [N] with the number of items"));
        };
        let total: usize = m[1]
            .parse()
            .map_err(|_| err("invalid array header", format!("line {n}")))?;
        let mut rest = &rest[m[0].len()..];
        self.count(total, n)?;
        let mut fields: Option<Vec<String>> = None;
        if rest.starts_with('{') {
            let mut list = Vec::new();
            let bytes = rest.as_bytes();
            let mut j = 1;
            loop {
                if j >= bytes.len() {
                    return self.fail("unclosed field list", n);
                }
                let name = if bytes[j] == b'"' {
                    let (end, name) = self.end_quote(rest, j, n)?;
                    j = end;
                    name
                } else {
                    let start = j;
                    while j < bytes.len() && bytes[j] != b',' && bytes[j] != b'}' {
                        j += 1;
                    }
                    let name = &rest[start..j];
                    if !SIMPLE_KEY.is_match(name) {
                        return self.fail(format!("invalid tabular field: {name:?}"), n);
                    }
                    name.to_string()
                };
                if list.contains(&name) {
                    return self.fail(format!("repeated tabular field: {name}"), n);
                }
                list.push(name);
                if j >= bytes.len() || (bytes[j] != b',' && bytes[j] != b'}') {
                    return self.fail("malformed field list", n);
                }
                j += 1;
                if bytes[j - 1] == b'}' {
                    break;
                }
            }
            rest = &rest[j..];
            fields = Some(list);
        }
        let Some(after) = rest.strip_prefix(':') else {
            return self.fail("expected ':' in the array header", n);
        };
        if !after.is_empty() {
            if fields.is_some() || !after.starts_with(' ') {
                return self.fail("unexpected content in the array header", n);
            }
            let vals: R<Vec<Value>> = self
                .split(&after[1..], n)?
                .iter()
                .map(|p| self.primitive(p, n))
                .collect();
            let vals = vals?;
            if vals.len() != total {
                return self.fail(
                    format!("array declares {total} items and has {}", vals.len()),
                    n,
                );
            }
            return Ok(Value::Array(vals));
        }
        let mut out = Vec::new();
        if total == 0 {
            if fields.is_some() {
                return self.fail("an empty array has no fields", n);
            }
            return Ok(Value::Array(out));
        }
        for _ in 0..total {
            let Some((_, content, ln)) = self.current().filter(|(l, _, _)| *l == level) else {
                let at = self.current().map(|c| c.2).unwrap_or(n);
                return self.fail(
                    format!(
                        "array declares {total} items and has {} (truncated document?)",
                        out.len()
                    ),
                    at,
                );
            };
            self.i += 1;
            if let Some(fields) = &fields {
                let cells = self.split(&content, ln)?;
                if cells.len() != fields.len() {
                    return self.fail(
                        format!(
                            "tabular row with {} cells; expected {}",
                            cells.len(),
                            fields.len()
                        ),
                        ln,
                    );
                }
                let mut row = Map::new();
                for (f, c) in fields.iter().zip(cells.iter()) {
                    row.insert(f.clone(), self.primitive(c, ln)?);
                }
                out.push(Value::Object(row));
                continue;
            }
            if content == "-" {
                out.push(Value::Object(Map::new()));
            } else if let Some(item) = content.strip_prefix("- ") {
                let v = self.item(item, level, ln)?;
                out.push(v);
            } else {
                return self.fail("expected a list item starting with '- '", ln);
            }
        }
        if let Some((l, _, ln)) = self.current()
            && l >= level
        {
            return self.fail(format!("items beyond the {total} declared"), ln);
        }
        Ok(Value::Array(out))
    }

    fn item(&mut self, content: &str, level: usize, n: usize) -> R<Value> {
        if content == "[]" {
            return Ok(Value::Array(vec![]));
        }
        if content.starts_with('[') {
            if TABULAR_ITEM.is_match(content) {
                return self.fail("a tabular header without key is only valid at the root", n);
            }
            return self.array(content, level + 1, n);
        }
        let is_object = if content.starts_with('"') {
            let (end, _) = self.end_quote(content, 0, n)?;
            matches!(content.as_bytes().get(end), Some(b':') | Some(b'['))
        } else {
            OBJECT_ITEM.is_match(content)
        };
        if !is_object {
            return self.primitive(content, n);
        }
        let mut dest = Map::new();
        self.field(&mut dest, content, level + 1, n)?;
        Ok(Value::Object(self.object(level + 1, dest)?))
    }
}

/// Value of a TOON document of the supported subset; an error with the line when invalid or truncated.
pub fn decode(text: &str) -> Result<Value, KgError> {
    if text.len() > LIMIT_BYTES {
        return Err(
            limit(format!("document larger than {LIMIT_BYTES} bytes"), "")
                .hint("split the content"),
        );
    }
    let mut r = Reader::new(text)?;
    let Some((level, first, n)) = r.lines.first().cloned() else {
        return Ok(Value::Object(Map::new()));
    };
    if level != 0 {
        return r.fail("the document starts indented", n);
    }
    let v = if first == "[]" {
        r.i = 1;
        Value::Array(vec![])
    } else if first.starts_with('[') {
        r.i = 1;
        r.array(&first, 1, n)?
    } else if r.lines.len() == 1 && !FIELD_START.is_match(&first) {
        r.i = 1;
        r.primitive(&first, n)?
    } else {
        Value::Object(r.object(0, Map::new())?)
    };
    if let Some((_, _, ln)) = r.current() {
        return r.fail("content after the end of the document", ln);
    }
    Ok(v)
}
