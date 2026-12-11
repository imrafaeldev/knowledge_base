//! Kafka topics in Go: topic constants, producers and consumers. Port of the legacy
//! `extracao/topicos_kafka.py`.
//!
//! - Constants: `TopicX = "x.y"` (name matching the constant pattern) declare the topic; aliases
//!   (`TopicX = pkg.TopicX`) and concatenations of constants (`TopicX + DLQSuffix`) are resolved by
//!   the constant table of the repository itself and of those in `constantsFrom` (the shared
//!   library that defines the topics, for instance).
//! - Use: the `Topic:`/`Topics:` field inside a literal whose type looks like a producer
//!   (`ProducerConfig`, `Writer`…) or consumer (`ConsumerConfig`, `ReaderConfig`…), and
//!   `NewWriter`/`NewProducer`/`NewDLQProducer` (publish) and `NewReader`/`NewConsumer`/`Subscribe`
//!   (consume) calls with the topic as argument.
//!
//! Only files importing Kafka (kafka-go, sarama, confluent or the shared library, by import path)
//! or belonging to a Kafka package count. A call counts when the receiver is the Kafka package (or
//! is local in a Kafka package) or when the argument is a topic constant of a Kafka package.
//! Composite literals (`XConfig{Topic: ...}`) need the type of a Kafka package. A topic from an
//! unresolved expression is reported as not interpreted. Generated text stays in Portuguese.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock};

use regex::Regex;

use super::contract::{
    Cache, Extracted, ExtractorOptions, Item, KAFKA_TOPICS, Uninterpreted, safe_id,
};
use super::lexicon::{self, Scanned};

pub const DEFAULT_CONSTANT_PATTERN: &str = r"^Topic|Topic$";

static CONST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)^[ \t]*(?:(?:const|var)[ \t]+)?([A-Za-z_]\w*)(?:[ \t]+[A-Za-z_][\w.]*)?[ \t]*=[ \t]*""#,
    )
    .expect("regex")
});
static ALIAS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^[ \t]*(?:(?:const|var)[ \t]+)?([A-Za-z_]\w*)[ \t]*=[ \t]*([A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?)[ \t]*$",
    )
    .expect("regex")
});
const TERM: &str = r#"(?:"[^"\n]*"|`[^`]*`|[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?)"#;
static SIMPLE_EXPR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^{TERM}(?:\s*\+\s*{TERM})*$")).expect("regex"));
static TOPIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._-]+$").expect("regex"));
static EVENTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"[{}]|\bTopics?\s*:\s*|\b(NewWriter|NewReader|NewProducer|NewConsumer|NewDLQProducer|NewPublisher|NewSubscriber|Subscribe)\s*\(",
    )
    .expect("regex")
});
static PRODUCER_TYPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)producer|writer|publisher").expect("regex"));
static CONSUMER_TYPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)consumer|reader|subscriber").expect("regex"));
static IS_KAFKA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)kafka|sarama").expect("regex"));
static SINGLE_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^import[ \t]+(?:([\w.]+)[ \t]+)?"([^"]+)""#).expect("regex")
});
static IMPORT_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?ms)^import[ \t]*\((.*?)^\)").expect("regex"));
static IMPORT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*(?:([\w.]+)[ \t]+)?"([^"]+)""#).expect("regex")
});
static PACKAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^package[ \t]+(\w+)").expect("regex"));
static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^v\d+$").expect("regex"));
static SIMPLE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?$").expect("regex"));

const HINTS: [&str; 4] = ["Topic", "kafka", "Kafka", "sarama"];

fn package_name(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').filter(|x| !VERSION.is_match(x)).collect();
    let Some(last) = parts.last() else {
        return String::new();
    };
    let name = last.strip_suffix("-go").unwrap_or(last);
    name.rsplit('-').next().unwrap_or(name).replace('.', "_")
}

/// Aliases of the Kafka packages imported by the file, and whether the file is itself in one.
fn kafka_context(text: &str) -> (HashSet<String>, bool) {
    let mut imports: Vec<(String, String)> = SINGLE_IMPORT
        .captures_iter(text)
        .map(|c| (c.get(1).map_or("", |m| m.as_str()).to_string(), c[2].to_string()))
        .collect();
    for block in IMPORT_BLOCK.captures_iter(text) {
        imports.extend(IMPORT_LINE.captures_iter(&block[1]).map(|c| {
            (c.get(1).map_or("", |m| m.as_str()).to_string(), c[2].to_string())
        }));
    }
    let aliases = imports
        .into_iter()
        .filter(|(a, c)| IS_KAFKA.is_match(c) && a != "_" && a != ".")
        .map(|(a, c)| if a.is_empty() { package_name(&c) } else { a })
        .collect();
    let in_kafka_package = PACKAGE
        .captures(text)
        .is_some_and(|p| IS_KAFKA.is_match(&p[1]));
    (aliases, in_kafka_package)
}

/// Constants of a repository: name → values, name → referenced names, and the declarations.
#[derive(Debug, Default)]
pub struct Constants {
    texts: HashMap<String, Vec<String>>,
    aliases: HashMap<String, Vec<String>>,
    declarations: Vec<(String, String, String, u32)>,
}

fn push_unique(map: &mut HashMap<String, Vec<String>>, key: &str, value: String) {
    let values = map.entry(key.to_string()).or_default();
    if !values.contains(&value) {
        values.push(value);
    }
}

fn constants(
    repo_dir: &Path,
    ignore: &[String],
    cache: &mut Cache,
    uninterpreted: &mut Vec<Uninterpreted>,
) -> Arc<Constants> {
    let key = (repo_dir.to_path_buf(), ignore.to_vec());
    if let Some(found) = cache.constants.get(&key) {
        return found.clone();
    }
    let mut out = Constants::default();
    for rel in lexicon::list_files(repo_dir, &[".go"], ignore, None) {
        let scanned = match cache.go(&repo_dir.join(&rel), &["="]) {
            Ok(Some(s)) => s,
            Ok(None) => continue,
            Err(problem) => {
                uninterpreted.push(Uninterpreted {
                    extractor: KAFKA_TOPICS.into(),
                    file: rel,
                    line: 1,
                    snippet: String::new(),
                    reason: problem.reason(),
                });
                continue;
            }
        };
        let m = scanned.mask.as_str();
        for c in CONST.captures_iter(m) {
            let whole = c.get(0).expect("group 0");
            let Some((value, _, end)) = lexicon::literal_at(&scanned, whole.end() - 1) else {
                continue;
            };
            let rest = m[end..].split('\n').next().unwrap_or("").trim();
            if !rest.is_empty() && rest != ")" {
                continue; // only `Name = "literal"` alone on the line
            }
            push_unique(&mut out.texts, &c[1], value.clone());
            out.declarations
                .push((c[1].to_string(), value, rel.clone(), scanned.line(whole.start())));
        }
        for a in ALIAS.captures_iter(m) {
            if !matches!(&a[2], "nil" | "true" | "false" | "iota") {
                let target = a[2].rsplit('.').next().unwrap_or(&a[2]).to_string();
                push_unique(&mut out.aliases, &a[1], target);
            }
        }
    }
    let out = Arc::new(out);
    cache.constants.insert(key, out.clone());
    out
}

struct Resolver<'a> {
    /// In priority order (the repository itself first).
    tables: Vec<&'a Constants>,
}

impl Resolver<'_> {
    fn name(&self, name: &str, depth: u32) -> Option<String> {
        if depth > 5 {
            return None;
        }
        for table in &self.tables {
            if let Some(values) = table.texts.get(name) {
                return (values.len() == 1).then(|| values[0].clone()); // ambiguous: no guess
            }
            let target = table
                .aliases
                .get(name)
                .filter(|a| a.len() == 1)
                .map(|a| a[0].as_str());
            if let Some(target) = target
                && target != name
            {
                return self.name(target, depth + 1);
            }
            // `TopicX = pkg.TopicX`: the same name comes from another table (the shared library)
        }
        None
    }

    /// Value of a literal, constant (`X`, `pkg.X`) or concatenation of them; `None` if unresolved.
    fn expression(&self, scanned: &Scanned, start: usize, end: usize) -> Option<String> {
        let text = scanned.mask.get(start..end)?;
        let mut out = String::new();
        let mut pos = start;
        for piece in text.split('+') {
            let piece_start = pos + piece.len() - piece.trim_start().len();
            let p = piece.trim();
            pos += piece.len() + 1;
            if p.is_empty() {
                return None;
            }
            if p.starts_with(['"', '`']) {
                out.push_str(&lexicon::literal_at(scanned, piece_start)?.0);
            } else if SIMPLE_NAME.is_match(p) {
                out.push_str(&self.name(p.rsplit('.').next().unwrap_or(p), 0)?);
            } else {
                return None;
            }
        }
        Some(out)
    }
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

/// Type of the composite literal whose `{` is at `pos`, qualified (`kafka.ProducerConfig{`).
fn type_before(m: &str, pos: usize) -> String {
    let b = m.as_bytes();
    let mut j = pos as isize - 1;
    while j >= 0 && matches!(b[j as usize], b' ' | b'\t') {
        j -= 1;
    }
    let mut k = j;
    while k >= 0 && (is_word(b[k as usize]) || b[k as usize] == b'.') {
        k -= 1;
    }
    if j < 0 {
        return String::new();
    }
    m.get((k + 1) as usize..(j + 1) as usize).unwrap_or("").to_string()
}

fn value_end(m: &str, pos: usize) -> usize {
    let b = m.as_bytes();
    let (mut depth, mut i) = (0usize, pos);
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                if depth == 0 {
                    return i;
                }
                depth -= 1;
            }
            b',' | b'\n' if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

/// `[]string{` right at `pos`; returns where it ends.
fn string_list_at(m: &str, pos: usize) -> Option<usize> {
    let rest = m.get(pos..)?.strip_prefix("[]string")?;
    let trimmed = rest.trim_start();
    trimmed.starts_with('{').then(|| m.len() - trimmed.len() + 1)
}

/// Identifiers (optionally `pkg.`-qualified) not preceded by a word character or a dot; yields
/// `(qualifier, name)` where the qualifier is empty for a bare identifier.
fn identifiers(text: &str, qualified_only: bool) -> Vec<(String, String)> {
    let b = text.as_bytes();
    let ident_end = |from: usize| -> usize {
        let mut j = from;
        while j < b.len() && is_word(b[j]) {
            j += 1;
        }
        j
    };
    let starts_ident = |i: usize| i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'_');
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let blocked = i > 0 && (is_word(b[i - 1]) || b[i - 1] == b'.');
        if blocked || !starts_ident(i) {
            i += 1;
            continue;
        }
        let first_end = ident_end(i);
        let dotted = first_end < b.len() && b[first_end] == b'.' && starts_ident(first_end + 1);
        if dotted {
            let second_end = ident_end(first_end + 1);
            out.push((
                text[i..first_end].to_string(),
                text[first_end + 1..second_end].to_string(),
            ));
            i = second_end;
        } else {
            if !qualified_only {
                out.push((String::new(), text[i..first_end].to_string()));
            }
            i = first_end;
        }
    }
    out
}

fn role_of_call(name: &str) -> &'static str {
    match name {
        "NewWriter" | "NewProducer" | "NewDLQProducer" | "NewPublisher" => "publishes",
        _ => "consumes",
    }
}

fn role_of_type(kind: &str) -> Option<&'static str> {
    if PRODUCER_TYPE.is_match(kind) {
        Some("publishes")
    } else if CONSUMER_TYPE.is_match(kind) {
        Some("consumes")
    } else {
        None
    }
}

fn make_item(repo: &str, topic: &str, role: &str, rel: &str, line: u32, detail: &str) -> Item {
    let action = match role {
        "publishes" => format!("{repo} publica no tópico {topic}"),
        "consumes" => format!("{repo} consome o tópico {topic}"),
        _ => format!("{repo} declara o tópico {topic}"),
    };
    Item {
        kind: "event".into(),
        key: format!("event:{}", safe_id(topic)),
        title: topic.to_string(),
        summary: format!("Tópico Kafka {topic}."),
        path: rel.to_string(),
        lines: [line, line],
        relation: Some(role.to_string()),
        description: format!("{action} ({detail}, {rel})."),
        extractor: KAFKA_TOPICS.into(),
        route: None,
    }
}

pub fn extract(repo_dir: &Path, options: &ExtractorOptions, cache: &mut Cache) -> Extracted {
    let repo = if options.repo.is_empty() {
        repo_dir
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    } else {
        options.repo.clone()
    };
    let pattern = Regex::new(
        options
            .constant_pattern
            .as_deref()
            .filter(|p| !p.is_empty())
            .unwrap_or(DEFAULT_CONSTANT_PATTERN),
    )
    .unwrap_or_else(|_| Regex::new(DEFAULT_CONSTANT_PATTERN).expect("regex"));
    let mut uninterpreted = Vec::new();
    let own = constants(repo_dir, &options.ignore, cache, &mut uninterpreted);
    let others: Vec<Arc<Constants>> = options
        .constants_dirs
        .iter()
        .map(|d| constants(d, &options.ignore, cache, &mut uninterpreted))
        .collect();
    let resolver = Resolver {
        tables: std::iter::once(&*own)
            .chain(others.iter().map(|c| &**c))
            .collect(),
    };
    let mut items = Vec::new();
    for (name, value, rel, line) in &own.declarations {
        if pattern.is_match(name) && TOPIC.is_match(value) && !safe_id(value).is_empty() {
            items.push(make_item(&repo, value, "related-to", rel, *line, &format!("constante {name}")));
        }
    }
    for rel in lexicon::list_files(repo_dir, &[".go"], &options.ignore, None) {
        let scanned = match cache.go(&repo_dir.join(&rel), &HINTS) {
            Ok(Some(s)) => s,
            Ok(None) => continue,
            Err(problem) => {
                uninterpreted.push(Uninterpreted {
                    extractor: KAFKA_TOPICS.into(),
                    file: rel,
                    line: 1,
                    snippet: String::new(),
                    reason: problem.reason(),
                });
                continue;
            }
        };
        let (aliases, kafka_package) = kafka_context(&scanned.text);
        if aliases.is_empty() && !kafka_package {
            continue; // file without Kafka: `strings.NewReader`, `bus.Subscribe` etc. are no topics
        }
        let from_kafka = |qualifier: &str| {
            if qualifier.is_empty() {
                kafka_package
            } else {
                aliases.contains(qualifier)
            }
        };
        let m = scanned.mask.as_str();
        let mut stack: Vec<String> = Vec::new();
        let mut usage = |start: usize,
                         end: usize,
                         role: &str,
                         origin: &str,
                         items: &mut Vec<Item>,
                         uninterpreted: &mut Vec<Uninterpreted>| {
            let line = scanned.line(lexicon::skip_spaces(m, start));
            let value = resolver.expression(&scanned, start, end);
            match value {
                Some(v) if TOPIC.is_match(&v) && !safe_id(&v).is_empty() => {
                    items.push(make_item(&repo, &v, role, &rel, line, origin));
                }
                _ => uninterpreted.push(Uninterpreted {
                    extractor: KAFKA_TOPICS.into(),
                    file: rel.clone(),
                    line,
                    snippet: scanned.snippet(line, 120),
                    reason: format!("tópico de {origin} vem de uma expressão não resolvida"),
                }),
            }
        };
        for e in EVENTS.captures_iter(m) {
            let whole = e.get(0).expect("group 0");
            match whole.as_str() {
                "{" => stack.push(type_before(m, whole.start())),
                "}" => {
                    stack.pop();
                }
                _ if e.get(1).is_some() => {
                    let call = &e[1];
                    let (mut qualifier, mut method) = (String::new(), false);
                    if whole.start() > 0 && m.as_bytes()[whole.start() - 1] == b'.' {
                        let segs = lexicon::chain_before(m, whole.start() - 1);
                        method = segs.len() != 1 || segs[0].ends_with("()");
                        if !method {
                            qualifier = segs[0].clone();
                        }
                    }
                    // Kafka receiver (imported package or local call in a Kafka package); otherwise
                    // only an argument that is a topic constant of a Kafka package counts
                    let kafka_receiver = !method && from_kafka(&qualifier);
                    let role = role_of_call(call);
                    let (args, _) = lexicon::arguments(m, whole.end());
                    for (start, end) in args {
                        let text = m[start..end].trim();
                        if !SIMPLE_EXPR.is_match(text) {
                            continue; // composite literal, call...: its Topic field is handled apart
                        }
                        let literal = text.starts_with(['"', '`']);
                        let looks_like_topic = if literal {
                            kafka_receiver
                                && lexicon::literal_at(&scanned, start)
                                    .is_some_and(|l| TOPIC.is_match(&l.0))
                        } else if kafka_receiver {
                            identifiers(text, false).iter().any(|(_, n)| pattern.is_match(n))
                        } else {
                            identifiers(text, true)
                                .iter()
                                .any(|(q, n)| aliases.contains(q) && pattern.is_match(n))
                        };
                        if looks_like_topic {
                            usage(start, end, role, &format!("chamada {call}"), &mut items, &mut uninterpreted);
                        }
                    }
                }
                field => {
                    let qualified = stack.last().cloned().unwrap_or_default();
                    let (qualifier, kind) = match qualified.rsplit_once('.') {
                        Some((q, t)) => (q, t),
                        None => ("", qualified.as_str()),
                    };
                    let Some(role) = role_of_type(kind) else { continue };
                    if !from_kafka(qualifier) {
                        continue;
                    }
                    if field.starts_with("Topics") {
                        let Some(list_start) = string_list_at(m, whole.end()) else {
                            continue;
                        };
                        let (args, _) = lexicon::arguments(m, list_start); // `}` closes like `)`
                        for (start, end) in args {
                            usage(start, end, role, &format!("campo Topics de {kind}"), &mut items, &mut uninterpreted);
                        }
                    } else {
                        usage(
                            whole.end(),
                            value_end(m, whole.end()),
                            role,
                            &format!("campo Topic de {kind}"),
                            &mut items,
                            &mut uninterpreted,
                        );
                    }
                }
            }
        }
    }
    Extracted {
        items,
        uninterpreted,
    }
}
