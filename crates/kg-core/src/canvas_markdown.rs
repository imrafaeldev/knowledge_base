//! Canvas to Markdown (port of the legacy `canvas_markdown.py`).
//!
//! Walks the validated DSL (not the rendered HTML) and is deterministic: the same canvas always gives the
//! same text, byte for byte as the legacy converter. Text blocks become the equivalent Markdown; visual
//! blocks, diagrams and graph cuts become their textual equivalent (entities and relations as lists, chart
//! data as a table with the unit, numbered steps), with the provenance of each item and a link to the
//! viewer. The result never contains HTML: a `<` that would open a tag is escaped outside code.
//!
//! The text is canvas content, so the labels stay in Portuguese ("Elementos:", "Fontes", ...) as in the
//! legacy converter; errors are English like the rest of the Rust API.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::{KgError, Result, canvas_dsl};

pub const DEFAULT_BASE: &str = "http://127.0.0.1:8765/";
/// The export formats `canvas_export` knows.
pub const FORMATS: [&str; 1] = ["md"];

// ------------------------------------------------------------------ graph view

/// A node of the graph as the export sees it.
#[derive(Debug, Clone)]
pub struct GraphNode {
    /// Id shown in the text (the legacy id when the project was imported).
    pub id: String,
    pub title: String,
    /// Not obsolete.
    pub active: bool,
}

/// An edge of the graph as the export sees it.
#[derive(Debug, Clone)]
pub struct GraphEdge {
    /// Canonical node ids.
    pub from: String,
    pub to: String,
    /// Kind shown in the text.
    pub kind: String,
    /// Another spelling of the kind that also matches a block's `relacoes` filter.
    pub alt_kind: Option<String>,
    pub description: String,
    /// Not obsolete.
    pub active: bool,
}

/// What the export needs from the graph: titles of the cited nodes and the edges for `grafo` cuts.
#[derive(Debug, Clone, Default)]
pub struct GraphView {
    /// Canonical id → node.
    pub nodes: HashMap<String, GraphNode>,
    /// Any known spelling of an id → canonical id (the canonical ids are not repeated here).
    pub aliases: HashMap<String, String>,
    pub edges: Vec<GraphEdge>,
}

impl GraphView {
    fn canon<'a>(&'a self, id: &'a str) -> &'a str {
        self.aliases.get(id).map(String::as_str).unwrap_or(id)
    }

    fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.get(self.canon(id))
    }
}

// ------------------------------------------------------------------ python-like text helpers

static NULL: Value = Value::Null;

fn g<'a>(v: &'a Value, k: &str) -> &'a Value {
    v.get(k).unwrap_or(&NULL)
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// Python truthiness.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(t) => !t.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `str.isspace` (Python): Unicode white space plus the ASCII separators `\x1c`..`\x1f`.
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// `" ".join(text.split())`.
fn squash(text: &str) -> String {
    text.split(is_space)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Python `repr` of a float.
fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let e = format!("{f:e}");
    let (mant, exp) = e.split_once('e').expect("exponent");
    let exp: i32 = exp.parse().expect("exponent digits");
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
    let sign = if neg { "-" } else { "" };
    if (-4..16).contains(&exp) {
        if exp >= 0 {
            let int_len = exp as usize + 1;
            let (int, frac) = if digits.len() > int_len {
                (digits[..int_len].to_string(), digits[int_len..].to_string())
            } else {
                (
                    format!("{digits}{}", "0".repeat(int_len - digits.len())),
                    "0".to_string(),
                )
            };
            format!("{sign}{int}.{frac}")
        } else {
            format!("{sign}0.{}{digits}", "0".repeat((-exp - 1) as usize))
        }
    } else {
        let m = if digits.len() > 1 {
            format!("{}.{}", &digits[..1], &digits[1..])
        } else {
            digits
        };
        format!(
            "{sign}{m}e{}{:02}",
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    }
}

/// Python `repr` of a string.
fn string_repr(t: &str) -> String {
    let quote = if t.contains('\'') && !t.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(quote);
    for c in t.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn py_repr(v: &Value) -> String {
    match v {
        Value::String(t) => string_repr(t),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, x)| format!("{}: {}", string_repr(k), py_repr(x)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => py_str(other),
    }
}

/// Python `str(value)` of a JSON value.
fn py_str(v: &Value) -> String {
    match v {
        Value::String(t) => t.clone(),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => i.to_string(),
            (_, Some(u)) => u.to_string(),
            _ => float_repr(n.as_f64().unwrap_or(f64::NAN)),
        },
        other => py_repr(other),
    }
}

/// `format(f, ".{prec}g")`.
fn fmt_g(f: f64, prec: usize) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0" } else { "0" }.into();
    }
    let e = format!("{:.*e}", prec - 1, f);
    let (mant, exp) = e.split_once('e').expect("exponent");
    let exp: i32 = exp.parse().expect("exponent digits");
    let strip = |t: &str| -> String {
        if t.contains('.') {
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            t.to_string()
        }
    };
    if exp < -4 || exp >= prec as i32 {
        format!(
            "{}e{}{:02}",
            strip(mant),
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    } else {
        strip(&format!("{:.*}", (prec as i32 - 1 - exp) as usize, f))
    }
}

/// Python `sum()` of numbers: exact for ints, compensated (Neumaier) once a float shows up.
fn py_sum(values: &[Value]) -> f64 {
    let mut ints: i128 = 0;
    let mut i = 0;
    while i < values.len() {
        match values[i].as_i64() {
            Some(n) => ints += n as i128,
            None => break,
        }
        i += 1;
    }
    if i == values.len() {
        return ints as f64;
    }
    let mut total = ints as f64 + values[i].as_f64().unwrap_or(0.0);
    let mut c = 0.0f64;
    for v in &values[i + 1..] {
        let x = v.as_f64().unwrap_or(0.0);
        let t = total + x;
        if !t.is_finite() {
            total = t;
            continue;
        }
        if total.abs() >= x.abs() {
            c += (total - t) + x;
        } else {
            c += (x - t) + total;
        }
        total = t;
    }
    if c != 0.0 && c.is_finite() {
        total += c;
    }
    total
}

// ------------------------------------------------------------------ escaping

/// Does an HTML-looking tag open right at `p` (the char after `<`)?
fn tag_follows(c: &[char], p: usize) -> bool {
    let Some(&first) = c.get(p) else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || matches!(first, '/' | '!' | '?')) {
        return false;
    }
    // autolinks `<https://…>` and `<mailto:…>` are not HTML
    for prefix in ["http://", "https://", "mailto:"] {
        let pc: Vec<char> = prefix.chars().collect();
        if c.len() >= p + pc.len() && c[p..p + pc.len()] == pc[..] {
            let q = p + pc.len();
            let mut r = q;
            while r < c.len() && !is_space(c[r]) && c[r] != '<' && c[r] != '>' {
                r += 1;
            }
            if r > q && r < c.len() && c[r] == '>' {
                return false;
            }
        }
    }
    true
}

/// Escapes every `<` that opens a tag; each preceding backslash is doubled so `\\<b>` stays escaped.
fn escape_tags(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\\' || c[i] == '<' {
            let mut j = i;
            while j < c.len() && c[j] == '\\' {
                j += 1;
            }
            if j < c.len() && c[j] == '<' && tag_follows(&c, j + 1) {
                for _ in 0..(j - i) {
                    out.push_str("\\\\");
                }
                out.push_str("\\<");
                i = j + 1;
                continue;
            }
            if j > i {
                out.extend(&c[i..j]);
                i = j;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// Splits into `(text, is_code)`: inline code is a run of backticks and the next run of the same length;
/// a backtick preceded by an odd number of backslashes is literal.
fn inline_parts(line: &str) -> Vec<(String, bool)> {
    let c: Vec<char> = line.chars().collect();
    let n = c.len();
    let (mut parts, mut i, mut start) = (Vec::new(), 0usize, 0usize);
    let text = |a: usize, b: usize| c[a.min(n)..b.min(n)].iter().collect::<String>();
    while i < n {
        if c[i] == '\\' {
            i += 2;
            continue;
        }
        if c[i] != '`' {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && c[j] == '`' {
            j += 1;
        }
        let (size, mut k, mut end) = (j - i, j, None);
        while k < n {
            if c[k] != '`' {
                k += 1;
                continue;
            }
            let mut m = k;
            while m < n && c[m] == '`' {
                m += 1;
            }
            if m - k == size {
                end = Some(m);
                break;
            }
            k = m;
        }
        let Some(end) = end else {
            i = j;
            continue;
        };
        if i > start {
            parts.push((text(start, i), false));
        }
        parts.push((text(i, end), true));
        i = end;
        start = end;
    }
    if start < n {
        parts.push((text(start, n), false));
    }
    parts
}

/// Opening fence of a line: up to 3 spaces, then 3+ backticks (no backtick in the info string) or 3+ tildes.
fn fence_open(line: &str) -> Option<String> {
    let c: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < 3 && c.get(i) == Some(&' ') {
        i += 1;
    }
    match c.get(i) {
        Some('`') => {
            let mut j = i;
            while j < c.len() && c[j] == '`' {
                j += 1;
            }
            (j - i >= 3 && c[j..].iter().all(|&x| x != '`')).then(|| "`".repeat(j - i))
        }
        Some('~') => {
            let mut j = i;
            while j < c.len() && c[j] == '~' {
                j += 1;
            }
            (j - i >= 3).then(|| "~".repeat(j - i))
        }
        _ => None,
    }
}

/// Does the line close the open fence (up to 3 spaces, the same mark at least as many times, then blanks)?
fn fence_closes(line: &str, fence: &str) -> bool {
    let c: Vec<char> = line.chars().collect();
    let mark = fence.chars().next().unwrap_or('`');
    let mut i = 0;
    while i < 3 && c.get(i) == Some(&' ') {
        i += 1;
    }
    let mut j = i;
    while j < c.len() && c[j] == mark {
        j += 1;
    }
    j - i >= fence.chars().count() && c[j..].iter().all(|&x| x == ' ' || x == '\t')
}

fn escape_paragraph(lines: &[&str]) -> String {
    inline_parts(&lines.join("\n"))
        .into_iter()
        .map(|(t, code)| if code { t } else { escape_tags(&t) })
        .collect()
}

/// Escapes every `<` that would open a tag, conservatively. Exempt: valid fences opened at the start of a
/// line (to the closing fence, or the end of the text, where one is added) and matched inline code inside a
/// paragraph (lines up to a blank one). Indented code is not exempt.
fn no_html(text: &str, fences: bool, first_line_loose: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut fence: Option<String> = None;
    let flush = |paragraph: &mut Vec<&str>, out: &mut Vec<String>| {
        if !paragraph.is_empty() {
            out.push(escape_paragraph(paragraph));
            paragraph.clear();
        }
    };
    for (i, line) in text.split('\n').enumerate() {
        if let Some(open) = &fence {
            if fence_closes(line, open) {
                fence = None;
            }
            out.push(line.to_string());
            continue;
        }
        let opened = if fences && !(first_line_loose && i == 0) {
            fence_open(line)
        } else {
            None
        };
        if let Some(open) = opened {
            flush(&mut paragraph, &mut out);
            fence = Some(open);
            out.push(line.to_string());
        } else if line.chars().all(is_space) {
            flush(&mut paragraph, &mut out);
            out.push(line.to_string());
        } else {
            paragraph.push(line);
        }
    }
    flush(&mut paragraph, &mut out);
    if let Some(open) = fence {
        out.push(open);
    }
    out.join("\n")
}

/// One line of text (titles, labels, items): no breaks and no HTML.
fn t(v: &Value) -> String {
    no_html(&squash(&py_str(v)), false, false)
}

fn ts(text: &str) -> String {
    no_html(&squash(text), false, false)
}

fn cell(v: &Value) -> String {
    t(v).replace('|', "\\|")
}

/// Number as the legacy converter prints it: integral floats without a decimal part, else `%.10g`.
fn num(v: &Value) -> String {
    match v {
        Value::Number(n) => {
            if let Some(f) = n.as_f64().filter(|_| n.is_f64()) {
                if f.is_finite() && f == f.trunc() && f.abs() < 1e15 {
                    return format!("{}", f as i64);
                }
                return fmt_g(f, 10);
            }
            fmt_g(n.as_f64().unwrap_or(f64::NAN), 10)
        }
        other => t(other),
    }
}

fn num_f(f: f64) -> String {
    num(&serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number))
}

fn indent(text: &str, prefix: &str) -> String {
    text.split('\n')
        .map(|l| {
            if l.chars().all(is_space) {
                l.to_string()
            } else {
                format!("{prefix}{l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn table(columns: &[String], rows: &[Vec<String>]) -> String {
    let mut out = vec![
        format!("| {} |", columns.join(" | ")),
        format!(
            "|{}|",
            columns
                .iter()
                .map(|_| " --- ")
                .collect::<Vec<_>>()
                .join("|")
        ),
    ];
    for row in rows {
        let mut r = row.clone();
        while r.len() < columns.len() {
            r.push(String::new());
        }
        out.push(format!("| {} |", r.join(" | ")));
    }
    out.join("\n")
}

/// Header cells and rows from JSON values (each cell goes through `cell`).
fn table_of(columns: &[Value], rows: &[Vec<Value>]) -> String {
    let c: Vec<String> = columns.iter().map(cell).collect();
    let r: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(cell).collect()).collect();
    table(&c, &r)
}

fn provenance_name(p: &str) -> &str {
    if p == "hipotetico" { "hipotético" } else { p }
}

fn prov(x: &Value) -> String {
    let p = g(x, "procedencia");
    if truthy(p) {
        format!(" _({})_", provenance_name(&py_str(p)))
    } else {
        String::new()
    }
}

fn runs(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut n = 0;
    for c in text.chars() {
        if c == '`' {
            n += 1;
        } else if n > 0 {
            out.push(n);
            n = 0;
        }
    }
    if n > 0 {
        out.push(n);
    }
    out
}

fn fenced(code: &str, language: &Value) -> String {
    let n = runs(code).into_iter().max().unwrap_or(0).max(2) + 1;
    let c = "`".repeat(n);
    let lang: String = if truthy(language) {
        py_str(language)
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '.' | '-'))
            .collect()
    } else {
        String::new()
    };
    format!("{c}{lang}\n{code}\n{c}")
}

/// Inline code of one line; the fence of backticks grows past the ones the text has.
fn code_span(v: &Value) -> String {
    let text = squash(&py_str(v));
    let n = runs(&text).into_iter().max().unwrap_or(0) + 1;
    let c = "`".repeat(n);
    format!("{c} {text} {c}")
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ------------------------------------------------------------------ viewer base URL

fn bad_base(base: &str) -> KgError {
    KgError::new(
        "CANVAS_BASE_INVALIDA",
        format!("invalid viewer URL: {}", string_repr(base)),
    )
    .at("base_url")
    .hint("Use an http(s) URL with a host, without spaces or ()<>[] (brackets only in an IPv6 host), like http://127.0.0.1:8765/")
}

/// `urlsplit(base)` as far as the check needs: `(scheme, hostname, port_ok)`, `None` when Python raises.
fn split_base(base: &str) -> Option<(String, Option<String>, bool)> {
    let url: String = base
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let (scheme, rest) = match url.find(':') {
        Some(i)
            if i > 0
                && url.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && url[..i]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) =>
        {
            (url[..i].to_ascii_lowercase(), url[i + 1..].to_string())
        }
        _ => (String::new(), url.clone()),
    };
    let netloc = if let Some(after) = rest.strip_prefix("//") {
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        after[..end].to_string()
    } else {
        String::new()
    };
    if (netloc.contains('[') && !netloc.contains(']'))
        || (netloc.contains(']') && !netloc.contains('['))
    {
        return None;
    }
    if let (Some(open), Some(close)) = (netloc.find('['), netloc.find(']')) {
        let inner = netloc.get(open + 1..close).unwrap_or_default();
        let ip = inner.split('%').next().unwrap_or_default();
        if ip.parse::<std::net::Ipv6Addr>().is_err() && !inner.starts_with(['v', 'V']) {
            return None;
        }
    }
    let hostinfo = netloc.rsplit('@').next().unwrap_or_default();
    let (host, port) = if let Some((_, bracketed)) = hostinfo.split_once('[') {
        let (host, after) = bracketed.split_once(']').unwrap_or((bracketed, ""));
        (host, after.split_once(':').map(|(_, p)| p))
    } else {
        match hostinfo.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hostinfo, None),
        }
    };
    let port = port.filter(|p| !p.is_empty());
    let port_ok = match port {
        None => true,
        Some(p) => {
            if !(p.chars().all(|c| c.is_ascii_digit())) {
                return None;
            }
            match p.parse::<u32>() {
                Ok(n) if n <= 65535 => n > 0,
                _ => return None,
            }
        }
    };
    let hostname = (!host.is_empty()).then(|| {
        let (h, pct, zone) = match host.split_once('%') {
            Some((h, z)) => (h, "%", z),
            None => (host, "", ""),
        };
        format!("{}{pct}{zone}", h.to_lowercase())
    });
    Some((scheme, hostname, port_ok))
}

/// Viewer URL used in the links: http(s) with a host and without characters that would break a Markdown link.
pub fn validate_base(base: Option<&str>) -> Result<String> {
    let Some(base) = base.filter(|b| !b.is_empty()) else {
        return Ok(DEFAULT_BASE.to_string());
    };
    let forbidden = base
        .chars()
        .any(|c| is_space(c) || matches!(c, '(' | ')' | '<' | '>' | '"' | '\'' | '`' | '\\'));
    let Some((scheme, host, port_ok)) = split_base(base) else {
        return Err(bad_base(base));
    };
    let without_host = match &host {
        Some(h) if h.contains(':') => base.replacen(&format!("[{h}]"), "", 1),
        _ => base.to_string(),
    };
    if !(port_ok && matches!(scheme.as_str(), "http" | "https") && host.is_some())
        || forbidden
        || without_host.contains(['[', ']'])
    {
        return Err(bad_base(base));
    }
    Ok(base.to_string())
}

// ------------------------------------------------------------------ context

struct Ctx<'a> {
    doc: &'a Value,
    base: String,
    graph: Option<&'a GraphView>,
    section: Option<String>,
}

impl Ctx<'_> {
    fn link(&self, section: Option<&str>) -> String {
        let mut h = format!("c={}", percent_encode(s(&self.doc["id"])));
        if let Some(sec) = section.filter(|s| !s.is_empty()) {
            h.push_str(&format!("&secao={}", percent_encode(sec)));
        }
        format!("{}index.html#{h}", self.base)
    }

    fn node_title(&self, id: &str) -> String {
        self.graph
            .and_then(|g| g.node(id))
            .map(|n| n.title.clone())
            .unwrap_or_else(|| id.to_string())
    }

    fn node_label(&self, id: &str) -> String {
        format!("{} (`{id}`)", ts(&self.node_title(id)))
    }

    fn view_link(&self) -> String {
        format!(
            "_[Ver no visualizador]({})_",
            self.link(self.section.as_deref())
        )
    }
}

// ------------------------------------------------------------------ text blocks

fn trim_nl(v: &Value) -> String {
    py_str(v).trim_matches('\n').to_string()
}

fn b_markdown(b: &Value, _: &Ctx) -> String {
    no_html(&trim_nl(&b["texto"]), true, false)
}

fn b_heading(b: &Value, _: &Ctx) -> String {
    let level = g(b, "nivel").as_i64().unwrap_or(2);
    format!(
        "{} {}",
        "#".repeat((level + 2).min(6) as usize),
        t(&b["texto"])
    )
}

fn quote_lines(text: &str) -> String {
    text.split('\n')
        .map(|l| {
            if l.is_empty() {
                ">".to_string()
            } else {
                format!("> {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn b_highlight(b: &Value, _: &Ctx) -> String {
    let mut parts = vec![format!("**{}**", t(&b["titulo"]))];
    if truthy(g(b, "subtitulo")) {
        parts.push(format!("_{}_", t(&b["subtitulo"])));
    }
    if truthy(g(b, "texto")) {
        parts.push(no_html(&trim_nl(&b["texto"]), true, false));
    }
    quote_lines(&parts.join("\n\n"))
}

fn b_notice(b: &Value, _: &Ctx) -> String {
    let name = match b.get("variante").and_then(Value::as_str).unwrap_or("info") {
        "sucesso" => "Sucesso",
        "atencao" => "Atenção",
        "perigo" => "Perigo",
        _ => "Nota",
    };
    let body = no_html(&trim_nl(&b["texto"]), true, true);
    let (first, rest) = match body.split_once('\n') {
        Some((a, r)) => (a.to_string(), Some(r.to_string())),
        None => (body, None),
    };
    let mut lines = vec![format!("> **{name}:** {first}")];
    if let Some(rest) = rest.filter(|r| !r.is_empty()) {
        lines.extend(rest.split('\n').map(|l| {
            if l.is_empty() {
                ">".to_string()
            } else {
                format!("> {l}")
            }
        }));
    }
    lines.join("\n")
}

fn b_list(b: &Value, _: &Ctx) -> String {
    let items = arr(&b["itens"]);
    if truthy(g(b, "ordenada")) {
        items
            .iter()
            .enumerate()
            .map(|(i, x)| format!("{}. {}", i + 1, t(x)))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        items
            .iter()
            .map(|x| format!("- {}", t(x)))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn b_checklist(b: &Value, _: &Ctx) -> String {
    arr(&b["itens"])
        .iter()
        .map(|i| {
            format!("- [ ] {}", t(&i["rotulo"]))
                + &if truthy(g(i, "detalhes")) {
                    format!(" — {}", t(&i["detalhes"]))
                } else {
                    String::new()
                }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn rows_of(v: &Value) -> Vec<Vec<Value>> {
    arr(v).iter().map(|r| arr(r).to_vec()).collect()
}

fn b_table(b: &Value, _: &Ctx) -> String {
    let tb = table_of(arr(&b["colunas"]), &rows_of(&b["linhas"]));
    if truthy(g(b, "legenda")) {
        format!("_{}_\n\n{tb}", t(&b["legenda"]))
    } else {
        tb
    }
}

fn b_code(b: &Value, _: &Ctx) -> String {
    let head = if truthy(g(b, "arquivo")) {
        format!("{}\n\n", code_span(&b["arquivo"]))
    } else {
        String::new()
    };
    head + &fenced(&py_str(&b["codigo"]), g(b, "linguagem"))
}

fn b_metric(b: &Value, _: &Ctx) -> String {
    let extra: String = if truthy(g(b, "variacao")) {
        py_str(&b["variacao"])
    } else {
        match g(b, "tendencia").as_str() {
            Some("alta") => "em alta".into(),
            Some("baixa") => "em baixa".into(),
            Some("estavel") => "estável".into(),
            _ => String::new(),
        }
    };
    let mut line = format!("- **{}:** {}", t(&b["rotulo"]), t(&b["valor"]));
    if !extra.is_empty() {
        line.push_str(&format!(" ({})", ts(&extra)));
    }
    if truthy(g(b, "contexto")) {
        line.push_str(&format!(" — {}", t(&b["contexto"])));
    }
    line
}

fn b_cards(b: &Value, ctx: &Ctx) -> String {
    arr(&b["itens"])
        .iter()
        .map(|it| {
            let mut head = format!("- **{}**", t(&it["titulo"]));
            if truthy(g(it, "rotulo")) {
                head.push_str(&format!(" ({})", t(&it["rotulo"])));
            }
            let mut parts = vec![head];
            if truthy(g(it, "texto")) {
                parts.push(indent(&no_html(&trim_nl(&it["texto"]), true, false), "  "));
            }
            if truthy(g(it, "no")) {
                parts.push(format!("  Nó do grafo: {}", ctx.node_label(s(&it["no"]))));
            }
            parts.join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn b_steps(b: &Value, _: &Ctx) -> String {
    arr(&b["itens"])
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let prefix = format!("{}. ", i + 1);
            let mut body = format!("{prefix}**{}**", t(&it["titulo"]));
            if truthy(g(it, "texto")) {
                body.push('\n');
                body.push_str(&indent(
                    &no_html(&trim_nl(&it["texto"]), true, false),
                    &" ".repeat(prefix.chars().count()),
                ));
            }
            body
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn b_comparison(b: &Value, _: &Ctx) -> String {
    let cols = arr(&b["colunas"]);
    let head: Vec<Value> = cols
        .iter()
        .map(|c| {
            Value::String(format!(
                "{}{}",
                py_str(&c["titulo"]),
                if truthy(g(c, "destaque")) {
                    " (destaque)"
                } else {
                    ""
                }
            ))
        })
        .collect();
    let mut rows: Vec<Vec<Value>> = Vec::new();
    if cols.iter().any(|c| truthy(g(c, "texto"))) {
        rows.push(
            cols.iter()
                .map(|c| {
                    g(c, "texto")
                        .as_str()
                        .map_or_else(|| Value::String(String::new()), |x| Value::String(x.into()))
                })
                .collect(),
        );
    }
    let longest = cols
        .iter()
        .map(|c| arr(g(c, "itens")).len())
        .max()
        .unwrap_or(0);
    for i in 0..longest {
        rows.push(
            cols.iter()
                .map(|c| {
                    arr(g(c, "itens"))
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| Value::String(String::new()))
                })
                .collect(),
        );
    }
    table_of(&head, &rows)
}

fn children(blocks: &Value, ctx: &mut Ctx) -> String {
    join_blocks(arr(blocks), ctx)
}

fn b_tabs(b: &Value, ctx: &mut Ctx) -> String {
    arr(&b["abas"])
        .iter()
        .map(|a| format!("**{}**\n\n{}", t(&a["titulo"]), children(&a["blocos"], ctx)))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn b_accordion(b: &Value, ctx: &mut Ctx) -> String {
    arr(&b["itens"])
        .iter()
        .map(|i| format!("**{}**\n\n{}", t(&i["titulo"]), children(&i["blocos"], ctx)))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn tree(n: &Value, level: usize) -> String {
    let mut line = format!("{}- {}", "  ".repeat(level), t(&n["rotulo"]));
    if truthy(g(n, "detalhes")) {
        line.push_str(&format!(" — {}", t(&n["detalhes"])));
    }
    let mut out = vec![line];
    out.extend(arr(g(n, "filhos")).iter().map(|f| tree(f, level + 1)));
    out.join("\n")
}

fn b_grid(b: &Value, ctx: &mut Ctx) -> String {
    let all_metrics = arr(&b["blocos"]).iter().all(|x| s(&x["tipo"]) == "metrica");
    let sep = if all_metrics { "\n" } else { "\n\n" };
    arr(&b["blocos"])
        .iter()
        .map(|x| convert_block(x, ctx))
        .filter(|c| !c.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

/// Nodes and edges of the cut: the cited ones and neighbours up to the depth, through the requested
/// relations (obsolete items stay out).
fn cut(b: &Value, ctx: &Ctx) -> (Vec<String>, Vec<usize>) {
    let rels: HashSet<String> = arr(g(b, "relacoes")).iter().map(py_str).collect();
    let empty = GraphView::default();
    let graph = ctx.graph.unwrap_or(&empty);
    let edges: Vec<(usize, &GraphEdge)> = graph
        .edges
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            (rels.is_empty()
                || rels.contains(&a.kind)
                || a.alt_kind.as_ref().is_some_and(|k| rels.contains(k)))
                && a.active
        })
        .collect();
    let cited: Vec<String> = arr(&b["nos"]).iter().map(py_str).collect();
    let mut ids = cited.clone();
    let mut canon: HashSet<String> = ids.iter().map(|i| graph.canon(i).to_string()).collect();
    let mut frontier: HashSet<String> = canon.clone();
    let depth = g(b, "profundidade").as_i64().unwrap_or(0);
    for _ in 0..depth {
        let mut next: HashSet<String> = HashSet::new();
        for (_, a) in &edges {
            for (x, y) in [(&a.from, &a.to), (&a.to, &a.from)] {
                if frontier.contains(x.as_str())
                    && !canon.contains(y.as_str())
                    && let Some(n) = graph.nodes.get(y.as_str())
                    && n.active
                {
                    ids.push(n.id.clone());
                    canon.insert(y.clone());
                    next.insert(y.clone());
                }
            }
        }
        frontier = next;
    }
    let kept = edges
        .iter()
        .filter(|(_, a)| canon.contains(a.from.as_str()) && canon.contains(a.to.as_str()))
        .map(|(i, _)| *i)
        .collect();
    (ids, kept)
}

fn b_graph(b: &Value, ctx: &Ctx) -> String {
    let (ids, edges) = cut(b, ctx);
    let mut parts = vec![format!(
        "Nós do grafo:\n{}",
        ids.iter()
            .map(|i| format!("- {}", ctx.node_label(i)))
            .collect::<Vec<_>>()
            .join("\n")
    )];
    if !edges.is_empty() {
        let graph = ctx.graph.expect("edges come from the graph");
        parts.push(format!(
            "Relações:\n{}",
            edges
                .iter()
                .map(|&i| {
                    let a = &graph.edges[i];
                    format!(
                        "- {} → {} → {}{}",
                        ts(&ctx.node_title(&a.from)),
                        a.kind,
                        ts(&ctx.node_title(&a.to)),
                        if a.description.is_empty() {
                            String::new()
                        } else {
                            format!(": {}", ts(&a.description))
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    parts.push(ctx.view_link());
    parts.join("\n\n")
}

// ------------------------------------------------------------------ diagram

fn entities(items: &[Value], extra: Option<&dyn Fn(&Value) -> String>) -> String {
    items
        .iter()
        .map(|x| {
            let mut line = format!("- **{}**", t(&x["rotulo"]));
            if let Some(f) = extra {
                let e = f(x);
                if !e.is_empty() {
                    line.push_str(&format!(" ({})", ts(&e)));
                }
            }
            line.push_str(&prov(x));
            if truthy(g(x, "detalhes")) {
                line.push_str(&format!(": {}", t(&x["detalhes"])));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Name lookup of a relation end: `None` prints as Python's `None`.
fn name_of(names: &HashMap<String, String>, id: &Value) -> String {
    ts(names.get(s(id)).map(String::as_str).unwrap_or("None"))
}

fn relations(
    rels: &[Value],
    names: &HashMap<String, String>,
    default_label: Option<&str>,
) -> String {
    rels.iter()
        .map(|r| {
            let mut line = format!(
                "- {} → {}",
                name_of(names, &r["de"]),
                name_of(names, &r["para"])
            );
            let label = if truthy(g(r, "rotulo")) {
                Some(py_str(&r["rotulo"]))
            } else {
                default_label.map(str::to_string)
            };
            if let Some(l) = label.filter(|l| !l.is_empty()) {
                line.push_str(&format!(": {}", ts(&l)));
            }
            line.push_str(&prov(r));
            if truthy(g(r, "detalhes")) {
                line.push_str(&format!(" — {}", t(&r["detalhes"])));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn label_map(items: &[Value]) -> HashMap<String, String> {
    items
        .iter()
        .map(|n| (s(&n["id"]).to_string(), py_str(&n["rotulo"])))
        .collect()
}

fn b_diagram(b: &Value, ctx: &Ctx) -> String {
    let nodes = arr(&b["nos"]);
    let names = label_map(nodes);
    let extra = |n: &Value| {
        [g(n, "natureza"), g(n, "grupo")]
            .into_iter()
            .filter(|x| truthy(x))
            .map(py_str)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut parts = vec![format!("Elementos:\n{}", entities(nodes, Some(&extra)))];
    let linked: Vec<&Value> = nodes.iter().filter(|n| truthy(g(n, "no"))).collect();
    if !linked.is_empty() {
        parts.push(format!(
            "Nós do grafo ligados:\n{}",
            linked
                .iter()
                .map(|n| format!("- {}: {}", t(&n["rotulo"]), ctx.node_label(s(&n["no"]))))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    if truthy(g(b, "arestas")) {
        parts.push(format!(
            "Conexões:\n{}",
            relations(arr(&b["arestas"]), &names, None)
        ));
    }
    parts.push(ctx.view_link());
    parts.join("\n\n")
}

// ------------------------------------------------------------------ visual patterns

fn p_anatomy(dd: &Value) -> String {
    let mut children: HashMap<String, Vec<&Value>> = HashMap::new();
    for p in arr(&dd["partes"]) {
        children
            .entry(g(p, "pai").as_str().unwrap_or("").to_string())
            .or_default()
            .push(p);
    }
    fn desc(p: &Value, level: usize, children: &HashMap<String, Vec<&Value>>) -> String {
        let mut line = format!("{}- **{}**{}", "  ".repeat(level), t(&p["rotulo"]), prov(p));
        if truthy(g(p, "detalhes")) {
            line.push_str(&format!(": {}", t(&p["detalhes"])));
        }
        let mut out = vec![line];
        if let Some(kids) = children.get(s(&p["id"])) {
            out.extend(kids.iter().map(|k| desc(k, level + 1, children)));
        }
        out.join("\n")
    }
    children
        .get("")
        .map(|roots| {
            roots
                .iter()
                .map(|p| desc(p, 0, &children))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn two_places(v: &Value) -> String {
    format!("{:.2}", v.as_f64().unwrap_or(0.0))
}

fn p_matrix(dd: &Value) -> String {
    let (ex, ey) = (&dd["eixos"]["x"], &dd["eixos"]["y"]);
    let rows: Vec<Vec<Value>> = arr(&dd["itens"])
        .iter()
        .map(|i| {
            vec![
                i["rotulo"].clone(),
                Value::String(two_places(&i["x"])),
                Value::String(two_places(&i["y"])),
                Value::String(match g(i, "procedencia").as_str() {
                    Some(p) if provenance_known(p) => provenance_name(p).to_string(),
                    _ => "não declarada".to_string(),
                }),
            ]
        })
        .collect();
    let head = [
        Value::String("Item".into()),
        ex["rotulo"].clone(),
        ey["rotulo"].clone(),
        Value::String("Procedência".into()),
    ];
    let scale = format!(
        "Eixo x: {} ({} a {}); eixo y: {} ({} a {}). Posições conceituais entre 0 e 1, não medidas.",
        t(&ex["rotulo"]),
        t(&ex["baixo"]),
        t(&ex["alto"]),
        t(&ey["rotulo"]),
        t(&ey["baixo"]),
        t(&ey["alto"])
    );
    format!("{scale}\n\n{}", table_of(&head, &rows))
}

fn provenance_known(p: &str) -> bool {
    matches!(p, "verificado" | "inferido" | "hipotetico")
}

fn p_state_machine(dd: &Value) -> String {
    let names = label_map(arr(&dd["estados"]));
    let initial = |e: &Value| -> String {
        if truthy(g(e, "inicial")) {
            "estado inicial".into()
        } else {
            String::new()
        }
    };
    let states = entities(arr(&dd["estados"]), Some(&initial));
    let transitions: Vec<Value> = arr(&dd["transicoes"])
        .iter()
        .map(|tr| {
            let mut tr = tr.clone();
            if truthy(g(&tr, "condicao")) {
                tr["rotulo"] = Value::String(format!(
                    "{} [{}]",
                    py_str(&tr["rotulo"]),
                    py_str(&tr["condicao"])
                ));
            }
            tr
        })
        .collect();
    let mut out = format!("Estados:\n{states}");
    if !transitions.is_empty() {
        out.push_str(&format!(
            "\n\nTransições:\n{}",
            relations(&transitions, &names, None)
        ));
    }
    out
}

fn p_exploded(dd: &Value) -> String {
    let layers: Vec<String> = arr(&dd["camadas"])
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut head = format!("{}. **{}**{}", i + 1, t(&c["rotulo"]), prov(c));
            if truthy(g(c, "detalhes")) {
                head.push_str(&format!(": {}", t(&c["detalhes"])));
            }
            let mut out = vec![head];
            if truthy(g(c, "partes")) {
                out.push(indent(&entities(arr(&c["partes"]), None), "   "));
            }
            out.join("\n")
        })
        .collect();
    format!("Camadas, da primeira à última:\n\n{}", layers.join("\n"))
}

fn p_sequence(dd: &Value) -> String {
    let names = label_map(arr(&dd["participantes"]));
    let messages: Vec<String> = arr(&dd["mensagens"])
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let mut line = format!(
                "{}. {} → {}: {}",
                i + 1,
                name_of(&names, &m["de"]),
                name_of(&names, &m["para"]),
                t(&m["rotulo"])
            );
            if truthy(g(m, "natureza")) {
                line.push_str(&format!(" ({})", py_str(&m["natureza"])));
            }
            line.push_str(&prov(m));
            if truthy(g(m, "detalhes")) {
                line.push_str(&format!(" — {}", t(&m["detalhes"])));
            }
            line
        })
        .collect();
    format!(
        "Participantes:\n{}\n\nMensagens em ordem:\n\n{}",
        entities(arr(&dd["participantes"]), None),
        messages.join("\n")
    )
}

fn p_cause(dd: &Value) -> String {
    let names = label_map(arr(&dd["fatores"]));
    let nature = |f: &Value| py_str(&f["natureza"]);
    format!(
        "Fatores:\n{}\n\nLigações:\n{}",
        entities(arr(&dd["fatores"]), Some(&nature)),
        relations(arr(&dd["ligacoes"]), &names, Some("leva a"))
    )
}

/// Python `round(x)` (half to even) for a float.
fn round_even(x: f64) -> i64 {
    x.round_ties_even() as i64
}

fn p_spectrum(dd: &Value) -> String {
    let e = &dd["eixo"];
    let lines: Vec<String> = arr(&dd["itens"])
        .iter()
        .map(|i| {
            let mut line = format!(
                "- **{}**: {}%{}",
                t(&i["rotulo"]),
                round_even(i["posicao"].as_f64().unwrap_or(0.0) * 100.0),
                prov(i)
            );
            if truthy(g(i, "detalhes")) {
                line.push_str(&format!(" — {}", t(&i["detalhes"])));
            }
            line
        })
        .collect();
    format!(
        "Eixo: {} (de {} a {}); a porcentagem indica o avanço rumo a “{}”.\n\n{}",
        t(&e["rotulo"]),
        t(&e["baixo"]),
        t(&e["alto"]),
        t(&e["alto"]),
        lines.join("\n")
    )
}

fn p_before_after(dd: &Value) -> String {
    let (before, after) = (&dd["antes"], &dd["depois"]);
    let all: Vec<Value> = arr(&before["itens"])
        .iter()
        .chain(arr(&after["itens"]))
        .cloned()
        .collect();
    let names = label_map(&all);
    let mut parts = vec![
        format!(
            "**{}**\n\n{}",
            t(&before["rotulo"]),
            entities(arr(&before["itens"]), None)
        ),
        format!(
            "**{}**\n\n{}",
            t(&after["rotulo"]),
            entities(arr(&after["itens"]), None)
        ),
    ];
    if truthy(g(dd, "mudancas")) {
        parts.push(format!(
            "**Mudanças**\n\n{}",
            relations(arr(&dd["mudancas"]), &names, Some("vira"))
        ));
    }
    parts.join("\n\n")
}

fn p_decision_tree(dd: &Value) -> String {
    let nodes: HashMap<String, &Value> = arr(&dd["nos"])
        .iter()
        .map(|n| (s(&n["id"]).to_string(), n))
        .collect();
    let mut exits: HashMap<String, Vec<&Value>> = HashMap::new();
    for r in arr(&dd["ramos"]) {
        exits.entry(s(&r["de"]).to_string()).or_default().push(r);
    }
    fn desc(
        id: &str,
        level: usize,
        via: Option<&Value>,
        nodes: &HashMap<String, &Value>,
        exits: &HashMap<String, Vec<&Value>>,
    ) -> String {
        let n = nodes[id];
        let prefix = via.map(|v| format!("{} → ", t(v))).unwrap_or_default();
        let kind = if s(&n["natureza"]) == "decisao" {
            "decisão"
        } else {
            "resultado"
        };
        let mut line = format!(
            "{}- {prefix}**{}** ({kind}){}",
            "  ".repeat(level),
            t(&n["rotulo"]),
            prov(n)
        );
        if truthy(g(n, "detalhes")) {
            line.push_str(&format!(": {}", t(&n["detalhes"])));
        }
        let mut out = vec![line];
        if let Some(rs) = exits.get(id) {
            out.extend(
                rs.iter()
                    .map(|r| desc(s(&r["para"]), level + 1, Some(&r["rotulo"]), nodes, exits)),
            );
        }
        out.join("\n")
    }
    desc(s(&dd["raiz"]), 0, None, &nodes, &exits)
}

fn p_data_flow(dd: &Value) -> String {
    let names = label_map(arr(&dd["etapas"]));
    let steps: Vec<String> = arr(&dd["etapas"])
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut line = format!(
                "{}. **{}** ({}){}",
                i + 1,
                t(&e["rotulo"]),
                py_str(&e["natureza"]),
                prov(e)
            );
            if truthy(g(e, "detalhes")) {
                line.push_str(&format!(": {}", t(&e["detalhes"])));
            }
            line
        })
        .collect();
    format!(
        "Etapas:\n\n{}\n\nFluxos de dados:\n{}",
        steps.join("\n"),
        relations(arr(&dd["fluxos"]), &names, None)
    )
}

fn p_annotated_code(dd: &Value) -> String {
    let head = if truthy(g(dd, "arquivo")) {
        format!("{}\n\n", code_span(&dd["arquivo"]))
    } else {
        String::new()
    };
    let notes: Vec<String> = arr(&dd["anotacoes"])
        .iter()
        .map(|a| {
            let (start, end) = (py_str(&a["inicio"]), py_str(&a["fim"]));
            let lines = if a["inicio"] == a["fim"] {
                format!("linha {start}")
            } else {
                format!("linhas {start}–{end}")
            };
            let mut line = format!("- {lines}: {}{}", t(&a["texto"]), prov(a));
            if truthy(g(a, "detalhes")) {
                line.push_str(&format!(" — {}", t(&a["detalhes"])));
            }
            line
        })
        .collect();
    format!(
        "{head}{}\n\nAnotações:\n{}",
        fenced(&py_str(&dd["codigo"]), g(dd, "linguagem")),
        notes.join("\n")
    )
}

fn p_timeline(dd: &Value) -> String {
    arr(&dd["eventos"])
        .iter()
        .map(|e| {
            let mut line = format!("- **{}** — {}{}", t(&e["quando"]), t(&e["rotulo"]), prov(e));
            if truthy(g(e, "detalhes")) {
                line.push_str(&format!(": {}", t(&e["detalhes"])));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn series_provenance(dd: &Value) -> String {
    let marked: Vec<String> = arr(&dd["series"])
        .iter()
        .filter(|x| truthy(g(x, "procedencia")))
        .map(|x| {
            let p = py_str(&x["procedencia"]);
            format!("{}: {}", t(&x["rotulo"]), provenance_name(&p))
        })
        .collect();
    if marked.is_empty() {
        String::new()
    } else {
        format!("\n\nProcedência das séries — {}", marked.join("; "))
    }
}

fn p_series(dd: &Value) -> String {
    let unit = g(dd, "unidade");
    let suffix = if truthy(unit) {
        format!(" ({})", py_str(unit))
    } else {
        String::new()
    };
    let mut head = vec![Value::String("Categoria".into())];
    head.extend(
        arr(&dd["series"])
            .iter()
            .map(|x| Value::String(format!("{}{suffix}", py_str(&x["rotulo"])))),
    );
    let rows: Vec<Vec<Value>> =
        arr(&dd["categorias"])
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut r = vec![c.clone()];
                r.extend(arr(&dd["series"]).iter().map(|x| {
                    Value::String(arr(&x["valores"]).get(i).map(num).unwrap_or_default())
                }));
                r
            })
            .collect();
    table_of(&head, &rows) + &series_provenance(dd)
}

fn p_pie(dd: &Value) -> String {
    let series = &arr(&dd["series"])[0];
    let values = arr(&series["valores"]);
    let total = py_sum(values);
    let unit = g(dd, "unidade");
    let rows: Vec<Vec<Value>> = arr(&dd["categorias"])
        .iter()
        .zip(values)
        .map(|(c, v)| {
            vec![
                c.clone(),
                Value::String(num(v)),
                Value::String(format!("{:.1}%", v.as_f64().unwrap_or(0.0) / total * 100.0)),
            ]
        })
        .collect();
    let head = [
        Value::String("Categoria".into()),
        Value::String(format!(
            "{}{}",
            t(&series["rotulo"]),
            if truthy(unit) {
                format!(" ({})", py_str(unit))
            } else {
                String::new()
            }
        )),
        Value::String("Parte do total".into()),
    ];
    table_of(&head, &rows) + &series_provenance(dd)
}

fn p_scatter(dd: &Value) -> String {
    let rows: Vec<Vec<Value>> = arr(&dd["pontos"])
        .iter()
        .map(|p| {
            vec![
                p["rotulo"].clone(),
                Value::String(num(&p["x"])),
                Value::String(num(&p["y"])),
                Value::String(match g(p, "procedencia").as_str() {
                    Some(x) if provenance_known(x) => provenance_name(x).to_string(),
                    _ => String::new(),
                }),
            ]
        })
        .collect();
    let axis = |k: &str, default: &str| {
        if truthy(g(dd, k)) {
            dd[k].clone()
        } else {
            Value::String(default.into())
        }
    };
    let head = [
        Value::String("Ponto".into()),
        axis("eixoX", "x"),
        axis("eixoY", "y"),
        Value::String("Procedência".into()),
    ];
    table_of(&head, &rows)
}

fn p_histogram(dd: &Value) -> String {
    let nums: Vec<f64> = arr(&dd["valores"])
        .iter()
        .map(|v| v.as_f64().unwrap_or(0.0))
        .collect();
    let lo = nums.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = nums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let unit = g(dd, "unidade");
    let suffix = if truthy(unit) {
        format!(" ({})", py_str(unit))
    } else {
        String::new()
    };
    let bands: Vec<(f64, f64, usize)> = if lo == hi {
        vec![(lo, hi, nums.len())]
    } else {
        let bins = g(dd, "bins");
        let n = if truthy(bins) {
            bins.as_i64().unwrap_or(1)
        } else {
            (nums.len() as f64).sqrt().ceil() as i64
        };
        let n = n.clamp(1, 20) as usize;
        let width = (hi - lo) / n as f64;
        let mut count = vec![0usize; n];
        for v in &nums {
            count[(n - 1).min(((v - lo) / width) as usize)] += 1;
        }
        (0..n)
            .map(|i| {
                (
                    lo + i as f64 * width,
                    lo + (i as f64 + 1.0) * width,
                    count[i],
                )
            })
            .collect()
    };
    let rows: Vec<Vec<Value>> = bands
        .iter()
        .map(|&(a, z, q)| {
            vec![
                Value::String(if a != z {
                    format!("{} a {}", num_f(a), num_f(z))
                } else {
                    num_f(a)
                }),
                Value::String(q.to_string()),
            ]
        })
        .collect();
    let note = if truthy(g(dd, "procedencia")) {
        let p = py_str(&dd["procedencia"]);
        format!("\n\nProcedência: {}", provenance_name(&p))
    } else {
        String::new()
    };
    let head = [
        Value::String(format!("Faixa{suffix}")),
        Value::String("Quantidade".into()),
    ];
    format!(
        "{} valores{suffix} em {} faixa(s).\n\n{}{note}",
        nums.len(),
        bands.len(),
        table_of(&head, &rows)
    )
}

type Pattern = fn(&Value) -> String;

fn pattern_converter(name: &str) -> Option<Pattern> {
    Some(match name {
        "anatomia" => p_anatomy,
        "matriz" => p_matrix,
        "maquina-estados" => p_state_machine,
        "vista-explodida" => p_exploded,
        "sequencia" => p_sequence,
        "causa-efeito" => p_cause,
        "espectro" => p_spectrum,
        "antes-depois" => p_before_after,
        "arvore-decisao" => p_decision_tree,
        "fluxo-dados" => p_data_flow,
        "codigo-anotado" => p_annotated_code,
        "linha-tempo" => p_timeline,
        "barras" | "linhas" | "area" => p_series,
        "pizza" => p_pie,
        "dispersao" => p_scatter,
        "histograma" => p_histogram,
        _ => return None,
    })
}

fn b_visual(b: &Value, ctx: &Ctx) -> String {
    let body =
        pattern_converter(s(&b["padrao"])).map_or_else(String::new, |convert| convert(&b["dados"]));
    format!("{body}\n\n{}", ctx.view_link())
}

fn b_norm(b: &Value, _: &Ctx) -> String {
    // only in an unresolved Change canvas: the content comes from the contract
    let items = arr(g(b, "itens"))
        .iter()
        .map(code_span)
        .collect::<Vec<_>>()
        .join(", ");
    let items = if items.is_empty() {
        "o contrato da Change".to_string()
    } else {
        items
    };
    format!(
        "_Visão normativa **{}** resolvida a partir de:_ {items}",
        t(&b["visao"])
    )
}

/// Block types with a converter.
pub const CONVERTED_TYPES: [&str; 20] = [
    "norma",
    "markdown",
    "cabecalho",
    "destaque",
    "aviso",
    "lista",
    "checklist",
    "tabela",
    "codigo",
    "metrica",
    "cartoes",
    "etapas",
    "comparacao",
    "abas",
    "sanfona",
    "arvore",
    "grade",
    "grafo",
    "visual",
    "diagrama",
];

fn convert_block(b: &Value, ctx: &mut Ctx) -> String {
    let kind = s(&b["tipo"]);
    let body = match kind {
        "norma" => b_norm(b, ctx),
        "markdown" => b_markdown(b, ctx),
        "cabecalho" => b_heading(b, ctx),
        "destaque" => b_highlight(b, ctx),
        "aviso" => b_notice(b, ctx),
        "lista" => b_list(b, ctx),
        "checklist" => b_checklist(b, ctx),
        "tabela" => b_table(b, ctx),
        "codigo" => b_code(b, ctx),
        "metrica" => b_metric(b, ctx),
        "cartoes" => b_cards(b, ctx),
        "etapas" => b_steps(b, ctx),
        "comparacao" => b_comparison(b, ctx),
        "abas" => b_tabs(b, ctx),
        "sanfona" => b_accordion(b, ctx),
        "arvore" => tree(&b["raiz"], 0),
        "grade" => b_grid(b, ctx),
        "grafo" => b_graph(b, ctx),
        "visual" => b_visual(b, ctx),
        "diagrama" => b_diagram(b, ctx),
        _ => {
            // a type registered after this conversion: neither loses content nor breaks the export
            return format!(
                "_Bloco `{}` do tipo `{kind}` sem equivalente em Markdown. {}_",
                py_str(&b["id"]),
                ctx.view_link()
            );
        }
    };
    if truthy(g(b, "titulo")) && !matches!(kind, "destaque" | "cabecalho") {
        format!("**{}**\n\n{body}", t(&b["titulo"]))
    } else {
        body
    }
}

fn join_blocks(blocks: &[Value], ctx: &mut Ctx) -> String {
    blocks
        .iter()
        .map(|b| convert_block(b, ctx))
        .filter(|c| !c.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

// ------------------------------------------------------------------ document

/// http(s) URL as an autolink; anything else becomes escaped text (never HTML).
fn url(v: &Value) -> String {
    let text = py_str(v);
    // Python's `$` also matches before a final newline
    let core = text.strip_suffix('\n').unwrap_or(&text);
    let safe = (core.starts_with("https://") || core.starts_with("http://"))
        && core.split_once("://").is_some_and(|(_, rest)| {
            !rest.is_empty()
                && rest.chars().all(|c| {
                    !is_space(c) && !matches!(c, '<' | '>' | '(' | ')' | '[' | ']' | '`' | '\\')
                })
        });
    if safe { format!("<{text}>") } else { ts(&text) }
}

fn source(f: &Value) -> String {
    if let Some(text) = f.as_str() {
        return if text.starts_with("http://") || text.starts_with("https://") {
            url(f)
        } else {
            ts(text)
        };
    }
    let lines = arr(g(f, "linhas"));
    let suffix = if lines.is_empty() {
        String::new()
    } else {
        let first = py_str(&lines[0]);
        let last = py_str(&lines[lines.len() - 1]);
        format!(
            ":{first}{}",
            if last != first {
                format!("-{last}")
            } else {
                String::new()
            }
        )
    };
    let field = |k: &str| -> String {
        if f.get(k).is_some() {
            py_str(&f[k])
        } else {
            String::new()
        }
    };
    match s(g(f, "tipo")) {
        "codigo" => code_span(&Value::String(format!(
            "{}:{}{suffix}",
            field("repo"),
            field("caminho")
        ))),
        "doc" => {
            if truthy(g(f, "url")) {
                url(&f["url"])
            } else {
                code_span(&Value::String(format!("{}{suffix}", field("caminho"))))
            }
        }
        _ => {
            if truthy(g(f, "url")) {
                url(&f["url"])
            } else {
                ts(&field("referencia"))
            }
        }
    }
}

fn section_block(sec: &Value, ctx: &mut Ctx) -> String {
    ctx.section = Some(s(&sec["id"]).to_string());
    let mut parts = vec![format!("## {}", t(&sec["titulo"]))];
    if truthy(g(sec, "pergunta")) {
        parts.push(format!("**Pergunta:** {}", t(&sec["pergunta"])));
    }
    if truthy(g(sec, "lead")) {
        parts.push(format!("_{}_", t(&sec["lead"])));
    }
    let body = join_blocks(arr(g(sec, "blocos")), ctx);
    if !body.is_empty() {
        parts.push(body);
    }
    ctx.section = None;
    parts.join("\n\n")
}

/// Ids of the sections of a canvas.
pub fn section_ids(doc: &Value) -> Vec<String> {
    arr(g(doc, "secoes"))
        .iter()
        .map(|x| s(&x["id"]).to_string())
        .collect()
}

/// Markdown of the whole canvas or of one section (`section` = id). `base`: viewer URL for the links;
/// `graph`: titles of the nodes and the edges for graph cuts.
pub fn export(
    doc: &Value,
    section: Option<&str>,
    base: Option<&str>,
    graph: Option<&GraphView>,
) -> Result<String> {
    let base_url = validate_base(base)?;
    let chosen = match section.filter(|x| !x.is_empty()) {
        None => None,
        Some(id) => Some(
            arr(g(doc, "secoes"))
                .iter()
                .find(|x| s(&x["id"]) == id)
                .ok_or_else(|| {
                    let ids = section_ids(doc);
                    KgError::new(
                        "SECAO_INEXISTENTE",
                        format!(
                            "section not found in {}: {}; sections: {}",
                            s(&doc["id"]),
                            string_repr(id),
                            if ids.is_empty() {
                                "(the canvas has no sections)".to_string()
                            } else {
                                ids.join(", ")
                            }
                        ),
                    )
                    .at("secao")
                })?,
        ),
    };
    let mut ctx = Ctx {
        doc,
        base: format!("{}/", base_url.trim_end_matches('/')),
        graph,
        section: None,
    };
    let revision = match g(doc, "revisao") {
        Value::Null => "?".to_string(),
        v => py_str(v),
    };
    let mut parts: Vec<String> = Vec::new();
    match chosen {
        None => {
            parts.push(format!("# {}", t(&doc["titulo"])));
            if truthy(g(doc, "descricao")) {
                parts.push(no_html(&py_str(&doc["descricao"]), true, false));
            }
            parts.push(format!(
                "_Canvas `{}`, revisão {revision}. [Abrir no visualizador]({})_",
                py_str(&doc["id"]),
                ctx.link(None)
            ));
            if truthy(g(doc, "blocos")) {
                parts.push(join_blocks(arr(&doc["blocos"]), &mut ctx));
            }
            for sec in arr(g(doc, "secoes")) {
                parts.push(section_block(sec, &mut ctx));
            }
        }
        Some(sec) => {
            parts.push(section_block(sec, &mut ctx));
            parts.push(format!(
                "_Do canvas **{}** (`{}`, revisão {revision}). [Abrir a seção no visualizador]({})_",
                t(&doc["titulo"]),
                py_str(&doc["id"]),
                ctx.link(Some(s(&sec["id"])))
            ));
        }
    }
    let sources = arr(g(doc, "fontes"));
    if !sources.is_empty() {
        parts.push(format!(
            "## Fontes\n\n{}",
            sources
                .iter()
                .map(|f| format!("- {}", source(f)))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    let nodes = match chosen {
        Some(sec) => canvas_dsl::cited_nodes(&serde_json::json!({"blocos": g(sec, "blocos")})),
        None => canvas_dsl::cited_nodes(doc),
    };
    if !nodes.is_empty() {
        parts.push(format!(
            "## Nós do grafo citados\n\n{}",
            nodes
                .iter()
                .map(|n| format!("- {}", ctx.node_label(n)))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    Ok(parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
        + "\n")
}

/// Block types and visual patterns the validator registers that the conversion does not cover.
pub fn types_without_converter() -> Vec<String> {
    let mut missing: Vec<String> = canvas_dsl::block_types()
        .into_iter()
        .filter(|t| !CONVERTED_TYPES.contains(t))
        .map(str::to_string)
        .collect();
    missing.extend(
        canvas_dsl::visual_patterns()
            .iter()
            .filter(|p| pattern_converter(p).is_none())
            .map(|p| format!("visual:{p}")),
    );
    missing
}

/// Legacy (Portuguese) name of a relation type, for graphs imported into the English vocabulary.
pub fn legacy_relation_name(kind: &str) -> &str {
    match kind {
        "depends-on" => "depende-de",
        "calls" => "chama",
        "publishes" => "publica",
        "consumes" => "consome",
        "persists-to" => "persiste-em",
        "implements" => "implementa",
        "applies-rule" => "aplica-regra",
        "documented-in" => "documentado-em",
        "part-of" => "parte-de",
        "exposes" => "expoe",
        "decided-by" => "decidido-por",
        "replaces" => "substitui",
        "related-to" => "relacionado-a",
        other => other,
    }
}

#[cfg(test)]
#[path = "canvas_markdown_tests.rs"]
mod tests;
