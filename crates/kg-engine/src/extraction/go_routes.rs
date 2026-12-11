//! HTTP routes in Go: net/http (including Go 1.22 `"METHOD /route"` patterns), chi, gin and echo.
//! Port of the legacy `extracao/rotas_go.py`.
//!
//! Group prefixes are followed: `r.Route("/api", func(r chi.Router) { ... })` by its brace block and
//! `v1 := r.Group("/v1")` (gin/echo) by the variable. When the prefix comes from an expression the
//! route is registered relative and marked partial. Routes whose path is an expression are reported
//! as not interpreted.
//!
//! The generated text (summaries and descriptions) stays in Portuguese on purpose: it is stored in
//! the graph, and a project imported from the Python version must find the same text and change
//! nothing on the next extraction.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use sha2::{Digest, Sha256};

use super::contract::{
    Cache, Extracted, ExtractorOptions, Item, ReadProblem, RouteInfo, ROUTES_GO, Uninterpreted,
    safe_id,
};
use super::lexicon::{self, Scanned};

const METHODS: [(&str, &str); 19] = [
    ("Get", "GET"),
    ("Post", "POST"),
    ("Put", "PUT"),
    ("Delete", "DELETE"),
    ("Patch", "PATCH"),
    ("Head", "HEAD"),
    ("Options", "OPTIONS"),
    ("Connect", "CONNECT"),
    ("Trace", "TRACE"),
    ("GET", "GET"),
    ("POST", "POST"),
    ("PUT", "PUT"),
    ("DELETE", "DELETE"),
    ("PATCH", "PATCH"),
    ("HEAD", "HEAD"),
    ("OPTIONS", "OPTIONS"),
    ("CONNECT", "CONNECT"),
    ("TRACE", "TRACE"),
    ("Any", "ANY"),
];
/// chi `Method`/`MethodFunc` and echo `Add`: `(method, route, handler)`.
const WITH_METHOD: [&str; 3] = ["Method", "MethodFunc", "Add"];
/// net/http and chi: `(route, handler)`; gin: `(method, route, handler)`.
const GENERIC: [&str; 2] = ["Handle", "HandleFunc"];
const HINTS: [&str; 20] = [
    ".Get(",
    ".Post(",
    ".Put(",
    ".Delete(",
    ".Patch(",
    ".GET(",
    ".POST(",
    ".PUT(",
    ".DELETE(",
    ".PATCH(",
    ".Handle(",
    ".HandleFunc(",
    ".Method(",
    ".MethodFunc(",
    ".Any(",
    ".Add(",
    ".Head(",
    ".HEAD(",
    ".Options(",
    ".OPTIONS(",
];

static CALL: LazyLock<Regex> = LazyLock::new(|| {
    let names: Vec<&str> = METHODS
        .iter()
        .map(|(n, _)| *n)
        .chain(WITH_METHOD)
        .chain(GENERIC)
        .collect();
    Regex::new(&format!(r"\.({})\s*\(", names.join("|"))).expect("regex")
});
static EVENTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[{}]|\.(Route|Group)\s*\(").expect("regex"));
static NEW_ROUTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(\w+)\s*:?=\s*&?(?:chi\.NewRouter|chi\.NewMux|gin\.New|gin\.Default|echo\.New|http\.NewServeMux|mux\.NewRouter)\s*\(",
    )
    .expect("regex")
});
static ROUTER_PARAM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(\w+)\s+\*?(?:chi\.(?:Router|Mux)|gin\.(?:IRouter|IRoutes|Engine|RouterGroup)|echo\.(?:Echo|Group)|http\.ServeMux)\b",
    )
    .expect("regex")
});
static GROUP_VAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\w+)\s*:?=\s*[\w.]+$").expect("regex"));
static DERIVED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\w+)\s*:?=\s*[\w.]+\.(?:With|Route|Group)\s*\(").expect("regex")
});
static ROUTE_PARAM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\{([A-Za-z_]\w*)(?::[^{}]*(?:\{[^{}]*\}[^{}]*)*)?\}|:([A-Za-z_]\w*)|\*([A-Za-z_]\w*)",
    )
    .expect("regex")
});
static HTTP_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:([A-Z]+)\s+)?(/\S*)\n?$").expect("regex"));
static UPPER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]+$").expect("regex"));

/// Canonical route: parameters as `{name}` (gin/echo `:name`, chi `{name:regex}`, `*name`).
pub fn canonical(route: &str) -> String {
    ROUTE_PARAM
        .replace_all(route, |c: &regex::Captures| {
            let name = c
                .get(1)
                .or_else(|| c.get(2))
                .or_else(|| c.get(3))
                .map_or("", |m| m.as_str());
            format!("{{{name}}}")
        })
        .into_owned()
}

fn join(prefix: &str, route: &str) -> String {
    if route.is_empty() || route == "/" {
        return if prefix.is_empty() { "/".into() } else { prefix.into() };
    }
    if prefix.is_empty() {
        return route.into();
    }
    format!("{}/{}", prefix.trim_end_matches('/'), route.trim_start_matches('/'))
}

/// The router receiving the call (ignoring chi's `.With(...)`), or `None` when the chain is not a
/// router's.
fn receiver(segs: &[String]) -> Option<String> {
    let mut names: Vec<&String> = segs.iter().collect();
    while names.last().is_some_and(|s| s.as_str() == "With()") {
        names.pop();
    }
    if names.is_empty() || names.iter().any(|s| s.ends_with("()") || s.is_empty()) {
        return None;
    }
    names.last().map(|s| (*s).clone())
}

type Arg = (usize, usize);

fn handler(scanned: &Scanned, args: &[Arg]) -> Option<String> {
    let (start, end) = *args.last()?;
    let text = scanned.text[start..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.starts_with("func") {
        return Some("função anônima".into());
    }
    Some(if text.chars().count() <= 80 {
        text
    } else {
        let mut cut: String = text.chars().take(79).collect();
        cut.push('…');
        cut
    })
}

/// The argument's value when it is only a text literal; `None` for an expression.
fn pure_literal(scanned: &Scanned, arg: Arg) -> Option<String> {
    let (value, _, end) = lexicon::literal_at(scanned, arg.0)?;
    scanned
        .mask
        .get(end..arg.1)
        .is_none_or(|rest| rest.trim().is_empty())
        .then_some(value)
}

enum Analysis {
    Dynamic,
    Route {
        method: String,
        route: String,
        handler_args: Vec<Arg>,
    },
}

fn method_of(name: &str) -> Option<&'static str> {
    METHODS.iter().find(|(n, _)| *n == name).map(|(_, m)| *m)
}

/// `(method, route, handler args)` of a recognized call, `Dynamic` when the route is an expression,
/// or `None`.
fn analyze_call(scanned: &Scanned, name: &str, args: &[Arg]) -> Option<Analysis> {
    if args.is_empty() {
        return None;
    }
    if let Some(method) = method_of(name) {
        let Some(route) = pure_literal(scanned, args[0]) else {
            return Some(Analysis::Dynamic);
        };
        if !route.starts_with('/') {
            return None;
        }
        return Some(Analysis::Route {
            method: method.into(),
            route,
            handler_args: args[1..].to_vec(),
        });
    }
    if WITH_METHOD.contains(&name) || GENERIC.contains(&name) {
        let first = pure_literal(scanned, args[0]);
        if let Some(first) = &first
            && UPPER.is_match(first)
            && args.len() >= 2
        {
            let Some(route) = pure_literal(scanned, args[1]) else {
                return Some(Analysis::Dynamic);
            };
            return route.starts_with('/').then(|| Analysis::Route {
                method: first.clone(),
                route,
                handler_args: args[2..].to_vec(),
            });
        }
        if WITH_METHOD.contains(&name) {
            return (first.is_none() || args.len() >= 2).then_some(Analysis::Dynamic);
        }
        let Some(first) = first else {
            return Some(Analysis::Dynamic);
        };
        let caps = HTTP_PATTERN.captures(&first)?;
        return Some(Analysis::Route {
            method: caps.get(1).map_or("ANY", |m| m.as_str()).to_string(),
            route: caps[2].to_string(),
            handler_args: args[1..].to_vec(),
        });
    }
    None
}

fn routers(mask: &str) -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    for re in [&*NEW_ROUTER, &*ROUTER_PARAM, &*DERIVED] {
        names.extend(re.captures_iter(mask).map(|c| c[1].to_string()));
    }
    names
}

/// Argument holding the route (the second one when the first is the method).
fn route_arg(scanned: &Scanned, args: &[Arg]) -> usize {
    match pure_literal(scanned, args[0]) {
        Some(first) if UPPER.is_match(&first) && args.len() >= 2 => args[1].0,
        _ => args[0].0,
    }
}

struct Call {
    pos: usize,
    receiver: Option<String>,
    args: Vec<Arg>,
    analysis: Analysis,
}

enum Event<'a> {
    Brace(usize, char),
    Group(usize, regex::Captures<'a>),
    Route(Call),
}

impl Event<'_> {
    fn pos(&self) -> usize {
        match self {
            Event::Brace(p, _) => *p,
            Event::Group(p, _) => *p,
            Event::Route(c) => c.pos,
        }
    }
}

fn routes_in_file(
    scanned: &Scanned,
    rel: &str,
    repo: &str,
    ignore_routes: &[String],
) -> (Vec<Item>, Vec<Uninterpreted>) {
    let mask = scanned.mask.as_str();
    let known = routers(mask);
    let mut calls = Vec::new();
    for call in CALL.captures_iter(mask) {
        let whole = call.get(0).expect("group 0");
        let name = &call[1];
        let segs = lexicon::chain_before(mask, whole.start());
        let receiver = receiver(&segs);
        // only known routers: a variable made by a router constructor, `Group`/`Route`/`With`, a
        // parameter typed as a router, or `http` (DefaultServeMux) in Handle/HandleFunc —
        // `client.Get("/x")` is not a route
        match receiver.as_deref() {
            Some("http") => {
                if !GENERIC.contains(&name) {
                    continue;
                }
            }
            Some(r) if known.contains(r) => {}
            _ => continue,
        }
        let (args, _) = lexicon::arguments(mask, whole.end());
        let Some(analysis) = analyze_call(scanned, name, &args) else {
            continue;
        };
        calls.push(Call {
            pos: whole.start(),
            receiver,
            args,
            analysis,
        });
    }

    let mut events: Vec<Event> = EVENTS
        .captures_iter(mask)
        .map(|c| {
            let whole = c.get(0).expect("group 0");
            match whole.as_str() {
                "{" => Event::Brace(whole.start(), '{'),
                "}" => Event::Brace(whole.start(), '}'),
                _ => Event::Group(whole.start(), c),
            }
        })
        .collect();
    events.extend(calls.into_iter().map(Event::Route));
    // at the same offset the events (braces, groups) come before the routes
    events.sort_by_key(|e| (e.pos(), matches!(e, Event::Route(_))));

    let mut stack: Vec<(String, bool)> = vec![(String::new(), false)];
    let mut pending: Option<(String, bool)> = None;
    let mut var_prefix: HashMap<String, (String, bool)> = HashMap::new();
    let (mut items, mut uninterpreted) = (Vec::new(), Vec::new());
    for event in events {
        match event {
            Event::Brace(_, '{') => {
                let top = pending.take().unwrap_or_else(|| stack[stack.len() - 1].clone());
                stack.push(top);
            }
            Event::Brace(..) => {
                if stack.len() > 1 {
                    stack.pop();
                }
            }
            Event::Group(pos, c) => {
                let whole = c.get(0).expect("group 0");
                let (args, _) = lexicon::arguments(mask, whole.end());
                let segs = lexicon::chain_before(mask, pos);
                let receiver = receiver(&segs);
                let base = receiver
                    .as_ref()
                    .and_then(|r| var_prefix.get(r))
                    .cloned()
                    .unwrap_or_else(|| stack[stack.len() - 1].clone());
                let Some(first) = args.first() else { continue };
                let literal = pure_literal(scanned, *first);
                if literal.is_none() && mask[first.0..first.1].trim().starts_with("func") {
                    continue; // chi Group(func(r chi.Router) {...}): no prefix
                }
                let new = match literal {
                    Some(l) => (join(&base.0, &l), base.1),
                    None => (base.0.clone(), true),
                };
                if &c[1] == "Route" {
                    pending = Some(new);
                } else {
                    // gin/echo: `v1 := r.Group("/v1")` — the assignment that ends at this call
                    let from = scanned.line_start(pos);
                    let before = mask[from..pos].trim_end();
                    if let Some(assign) = GROUP_VAR.captures(before) {
                        var_prefix.insert(assign[1].to_string(), new);
                    }
                }
            }
            Event::Route(call) => {
                let line = scanned.line(call.pos);
                let (method, route, handler_args) = match call.analysis {
                    Analysis::Dynamic => {
                        uninterpreted.push(Uninterpreted {
                            extractor: ROUTES_GO.into(),
                            file: rel.into(),
                            line,
                            snippet: scanned.snippet(line, 120),
                            reason: "rota montada a partir de uma expressão, não de um literal"
                                .into(),
                        });
                        continue;
                    }
                    Analysis::Route {
                        method,
                        route,
                        handler_args,
                    } => (method, route, handler_args),
                };
                let (prefix, partial) = call
                    .receiver
                    .as_ref()
                    .and_then(|r| var_prefix.get(r))
                    .cloned()
                    .unwrap_or_else(|| stack[stack.len() - 1].clone());
                let full = canonical(&join(&prefix, &route));
                if ignore_routes.iter().any(|p| lexicon::matches_whole(&full, p)) {
                    continue;
                }
                let literal = lexicon::literal_at(scanned, route_arg(scanned, &call.args));
                let end_line = literal.map_or(line, |l| scanned.line(l.1));
                let slug = Some(safe_id(&full))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "raiz".into());
                let handler = handler(scanned, &handler_args);
                let title = format!("{method} {full}");
                let mut summary = format!("Rota HTTP {title}");
                if let Some(h) = &handler {
                    summary.push_str(&format!(", tratada por {h}"));
                }
                summary.push('.');
                if partial {
                    summary.push_str(" Rota parcial: o prefixo do grupo não foi resolvido.");
                }
                let description = format!(
                    "{repo} expõe a rota {title}{} em {rel}.",
                    handler.as_ref().map_or(String::new(), |h| format!(" ({h})"))
                );
                items.push(Item {
                    kind: "endpoint".into(),
                    key: format!("endpoint:{}-{}-{slug}", safe_id(repo), method.to_lowercase()),
                    title,
                    summary,
                    path: rel.into(),
                    lines: [line, line.max(end_line)],
                    relation: Some("exposes".into()),
                    description,
                    extractor: ROUTES_GO.into(),
                    route: Some(RouteInfo {
                        method,
                        route: full,
                        partial,
                    }),
                });
            }
        }
    }
    (items, uninterpreted)
}

fn route_of(item: &Item) -> (&str, &str) {
    let r = item.route.as_ref().expect("route items carry their route");
    (r.method.as_str(), r.route.as_str())
}

/// Different routes with the same slug (`/a-b` × `/a/b`, `/u/{id}` × `/u/id`) get a stable suffix
/// from the hash of the canonical route; if they still collide they become not interpreted.
fn disambiguate(items: Vec<Item>, uninterpreted: &mut Vec<Uninterpreted>) -> Vec<Item> {
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, Vec<Item>> = HashMap::new();
    for item in items {
        if !by_key.contains_key(&item.key) {
            order.push(item.key.clone());
        }
        by_key.entry(item.key.clone()).or_default().push(item);
    }
    let mut kept = Vec::new();
    for key in order {
        let group = by_key.remove(&key).expect("grouped");
        let mut routes: Vec<(&str, &str)> = group.iter().map(route_of).collect();
        routes.sort();
        routes.dedup();
        if routes.len() == 1 {
            kept.extend(group);
            continue;
        }
        for mut item in group {
            let (method, route) = route_of(&item);
            let digest = Sha256::digest(format!("{method} {route}").as_bytes());
            let suffix: String = digest.iter().take(3).map(|b| format!("{b:02x}")).collect();
            item.key = format!("{key}-{suffix}");
            kept.push(item);
        }
    }
    let mut final_routes: HashMap<&str, std::collections::HashSet<(&str, &str)>> = HashMap::new();
    for item in &kept {
        final_routes.entry(&item.key).or_default().insert(route_of(item));
    }
    let ambiguous: std::collections::HashSet<String> = final_routes
        .iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(k, _)| k.to_string())
        .collect();
    for item in kept.iter().filter(|i| ambiguous.contains(&i.key)) {
        uninterpreted.push(Uninterpreted {
            extractor: ROUTES_GO.into(),
            file: item.path.clone(),
            line: item.lines[0],
            snippet: item.title.clone(),
            reason: format!("id ambíguo mesmo com sufixo de hash: {}", item.key),
        });
    }
    kept.into_iter().filter(|i| !ambiguous.contains(&i.key)).collect()
}

pub fn extract(repo_dir: &Path, options: &ExtractorOptions, cache: &mut Cache) -> Extracted {
    let repo = if options.repo.is_empty() {
        repo_dir
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    } else {
        options.repo.clone()
    };
    let (mut items, mut uninterpreted) = (Vec::new(), Vec::new());
    for rel in lexicon::list_files(repo_dir, &[".go"], &options.ignore, None) {
        match cache.go(&repo_dir.join(&rel), &HINTS) {
            Ok(None) => {}
            Ok(Some(scanned)) => {
                let (i, n) = routes_in_file(&scanned, &rel, &repo, &options.ignore_routes);
                items.extend(i);
                uninterpreted.extend(n);
            }
            Err(problem) => uninterpreted.push(unreadable(&rel, &problem)),
        }
    }
    let items = disambiguate(items, &mut uninterpreted);
    Extracted {
        items,
        uninterpreted,
    }
}

fn unreadable(rel: &str, problem: &ReadProblem) -> Uninterpreted {
    Uninterpreted {
        extractor: ROUTES_GO.into(),
        file: rel.into(),
        line: 1,
        snippet: String::new(),
        reason: problem.reason(),
    }
}
