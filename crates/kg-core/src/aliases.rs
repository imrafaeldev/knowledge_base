//! High-precision aliases generated from acronym titles, known expansions, and renamed titles.
use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

use crate::{ops::clean_aliases, text};

static EXPLICIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.{2,60}?)\s*\(([A-Z][A-Za-z0-9]{1,9})\)(.*)$").unwrap());
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z]+").unwrap());
static ACRONYM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Z]{2,6}\b").unwrap());
static SUGGESTION_TERM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-zÀ-ÿ0-9]+").unwrap());

const EXPANSIONS: &[(&str, &str)] = &[
    ("KYC", "Know Your Customer"),
    ("AML", "Anti-Money Laundering"),
    ("API", "Application Programming Interface"),
    ("SDK", "Software Development Kit"),
    ("CLI", "Command Line Interface"),
    ("HTTP", "HyperText Transfer Protocol"),
    ("REST", "REpresentational State Transfer"),
    ("CRUD", "Create Read Update Delete"),
    ("ORM", "Object-Relational Mapping"),
    ("ACID", "Atomicity Consistency Isolation Durability"),
    ("RBAC", "Role-Based Access Control"),
    ("SLA", "Service Level Agreement"),
    ("TTL", "Time To Live"),
    ("TPS", "Transactions Per Second"),
    ("QPS", "Queries Per Second"),
    ("CQRS", "Command Query Responsibility Segregation"),
    ("PCI", "Payment Card Industry"),
    ("RTP", "Real-Time Payments"),
    ("GRPC", "gRPC"),
    ("KPI", "Key Performance Indicator"),
];

/// The Portuguese ↔ English term pairs the alias suggestions translate with.
pub fn translation_pairs() -> &'static [(&'static str, &'static str)] {
    TRANSLATIONS
}

const TRANSLATIONS: &[(&str, &str)] = &[
    ("saque", "withdrawal"),
    ("carteira", "wallet"),
    ("aposta", "bet"),
    ("saldo", "balance"),
    ("jogador", "player"),
    ("usuario", "user"),
    ("pessoa", "person"),
    ("pagamento", "payment"),
    ("cobranca", "billing"),
    ("transferencia", "transfer"),
    ("deposito", "deposit"),
    ("limite", "limit"),
    ("regra", "rule"),
    ("regra de negocio", "business rule"),
    ("servico", "service"),
    ("modulo", "module"),
    ("arquivo", "file"),
    ("evento", "event"),
    ("tabela", "table"),
    ("fila", "queue"),
    ("topico", "topic"),
    ("mensagem", "message"),
    ("notificacao", "notification"),
    ("conta", "account"),
    ("transacao", "transaction"),
    ("idempotencia", "idempotency"),
    ("chave", "key"),
    ("segredo", "secret"),
    ("senha", "password"),
    ("token", "token"),
    ("autenticacao", "authentication"),
    ("autorizacao", "authorization"),
    ("permissao", "permission"),
    ("papel", "role"),
    ("sessao", "session"),
    ("configuracao", "config"),
    ("implantacao", "deployment"),
    ("build", "build"),
    ("teste", "test"),
    ("cobertura", "coverage"),
    ("erro", "error"),
    ("falha", "failure"),
    ("excecao", "exception"),
    ("repeticao", "retry"),
    ("tentativa", "attempt"),
    ("latencia", "latency"),
    ("disponibilidade", "availability"),
    ("saude", "health"),
    ("monitoramento", "monitoring"),
    ("metrica", "metric"),
    ("registro", "log"),
    ("auditoria", "audit"),
    ("rastreamento", "tracing"),
    ("rota", "route"),
    ("requisicao", "request"),
    ("resposta", "response"),
    ("carga", "payload"),
    ("lote", "batch"),
    ("banco de dados", "database"),
    ("dados", "data"),
    ("migracao", "migration"),
    ("esquema", "schema"),
    ("indice", "index"),
    ("consulta", "query"),
    ("busca", "search"),
    ("filtro", "filter"),
    ("projeto", "project"),
    ("repositorio", "repository"),
    ("revisao", "review"),
    ("versao", "version"),
    ("release", "release"),
    ("recurso", "resource"),
    ("cota", "quota"),
    ("preco", "price"),
    ("custo", "cost"),
    ("taxa", "fee"),
    ("comissao", "commission"),
    ("apostador", "bettor"),
    ("cotacao", "odds"),
    ("banca", "book"),
    ("casa", "house"),
    ("cliente", "customer"),
    ("consumidor", "consumer"),
    ("produtor", "producer"),
    ("assinante", "subscriber"),
    ("administrador", "admin"),
    ("gerente", "manager"),
    ("dono", "owner"),
    ("data", "date"),
    ("hora", "hour"),
    ("dia", "day"),
    ("semana", "week"),
    ("mes", "month"),
    ("ano", "year"),
    ("intervalo", "interval"),
    ("prazo", "deadline"),
    ("atraso", "delay"),
    ("expiracao", "expiry"),
    ("documento", "document"),
    ("pagina", "page"),
    ("secao", "section"),
    ("cabecalho", "header"),
    ("texto", "text"),
    ("imagem", "image"),
    ("video", "video"),
    ("audio", "audio"),
    ("diagrama", "diagram"),
    ("grafico", "chart"),
    ("narrativa", "narrative"),
    ("roteiro", "storyboard"),
    ("vencido", "overdue"),
    ("suspeito", "stale"),
    ("revalidacao", "revalidation"),
    ("fonte", "source"),
    ("decisao", "decision"),
    ("pesquisa", "research"),
    ("fluxo", "flow"),
    ("conceito", "concept"),
    ("dominio", "domain"),
    ("vizinho", "neighbor"),
    ("grafo", "graph"),
    ("no", "node"),
    ("aresta", "edge"),
    ("snapshot", "snapshot"),
    ("consistencia", "consistency"),
    ("transacional", "transactional"),
    ("kyc", "kyc"),
];

const PHRASES: &[(&str, &str)] = &[
    ("withdrawal limits", "limites de saque"),
    ("business rule", "regra de negocio"),
    ("betting house", "casa de aposta"),
    ("player balance", "saldo do jogador"),
    ("payment flow", "fluxo de pagamento"),
    ("edge case", "caso de borda"),
    ("health check", "checagem de saude"),
    ("dead letter", "carta morta"),
    ("rate limit", "limite de taxa"),
    ("time out", "tempo esgotado"),
    ("retry queue", "fila de reprocessamento"),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AliasSuggestion {
    pub alias: String,
    pub reason: String,
}

fn suggestion_key(value: &str) -> String {
    value
        .nfkd()
        .filter(|c| c.is_ascii())
        .collect::<String>()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn add_suggestion(
    out: &mut Vec<AliasSuggestion>,
    seen: &mut HashSet<String>,
    existing: &HashSet<String>,
    alias: &str,
    reason: String,
) {
    let key = suggestion_key(alias);
    if !key.is_empty() && !existing.contains(&key) && seen.insert(key) {
        out.push(AliasSuggestion {
            alias: alias.to_string(),
            reason,
        });
    }
}

/// Translation, phrase and project-synonym hints for a node's title. Hints are never stored.
pub fn suggested(
    title: &str,
    existing_aliases: &[String],
    synonyms: &[Vec<String>],
) -> Vec<AliasSuggestion> {
    let title_key = suggestion_key(title);
    let mut existing: HashSet<String> = std::iter::once(title)
        .chain(existing_aliases.iter().map(String::as_str))
        .map(suggestion_key)
        .collect();
    let terms: Vec<&str> = SUGGESTION_TERM
        .find_iter(title)
        .map(|m| m.as_str())
        .collect();
    existing.extend(terms.iter().map(|term| suggestion_key(term)));
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for (english, portuguese) in PHRASES {
        for (source, target) in [(*english, *portuguese), (*portuguese, *english)] {
            let phrase = format!(" {} ", suggestion_key(source));
            if format!(" {title_key} ").contains(&phrase) {
                add_suggestion(
                    &mut out,
                    &mut seen,
                    &existing,
                    target,
                    format!("traducao de {source}"),
                );
            }
        }
    }
    for term in &terms {
        let key = suggestion_key(term);
        for group in synonyms {
            if group.iter().any(|item| suggestion_key(item) == key) {
                for other in group {
                    if suggestion_key(other) != key {
                        add_suggestion(
                            &mut out,
                            &mut seen,
                            &existing,
                            other,
                            format!("sinonimo de projeto de {}", term.to_lowercase()),
                        );
                    }
                }
            }
        }
    }
    for term in terms {
        let key = suggestion_key(term);
        if let Some((_, english)) = TRANSLATIONS
            .iter()
            .find(|(source, _)| *source == key.as_str())
        {
            add_suggestion(
                &mut out,
                &mut seen,
                &existing,
                english,
                format!("traducao de {}", term.to_lowercase()),
            );
        } else if let Some((portuguese, _)) = TRANSLATIONS
            .iter()
            .find(|(_, target)| *target == key.as_str())
        {
            add_suggestion(
                &mut out,
                &mut seen,
                &existing,
                portuguese,
                format!("traducao de {}", term.to_lowercase()),
            );
        }
    }
    out
}

fn initials(text: &str) -> String {
    WORD.find_iter(text)
        .filter_map(|word| word.as_str().chars().next())
        .collect::<String>()
        .to_uppercase()
}

/// Expands every known acronym in title order, including repeated occurrences.
pub fn acronym_expansions(title: &str) -> Vec<String> {
    let normalized_title = suggestion_key(title);
    ACRONYM
        .find_iter(title)
        .filter_map(|found| {
            EXPANSIONS
                .iter()
                .find(|(abbr, expansion)| {
                    *abbr == found.as_str()
                        && !normalized_title.contains(&suggestion_key(expansion))
                })
                .map(|(_, expansion)| (*expansion).to_string())
        })
        .collect()
}

/// Returns raw generated aliases and their rules, before applying node-level validation.
pub fn generated(
    title: &str,
    previous: Option<&str>,
    rejected: &[String],
) -> Vec<(String, String)> {
    let rejected: Vec<String> = rejected.iter().map(|x| suggestion_key(x)).collect();
    let mut out = Vec::new();
    let key = suggestion_key(title);
    if let Some(previous) =
        previous.filter(|p| !p.is_empty() && !title.is_empty() && suggestion_key(p) != key)
        && crate::similarity::osa_distance(&suggestion_key(previous), &key, 3) > 2
        && !rejected.contains(&suggestion_key(previous))
    {
        out.push((previous.to_string(), "titulo-anterior".into()));
    }
    if let Some(caps) = EXPLICIT.captures(title) {
        let expansion = caps[1].trim();
        let acronym = caps[2].trim();
        if !expansion.is_empty()
            && !expansion.contains(acronym)
            && initials(expansion) == acronym.to_uppercase()
        {
            out.push((acronym.to_string(), "sigla-do-titulo".into()));
            out.push((expansion.to_string(), "sigla-do-titulo".into()));
        }
    }
    for expansion in acronym_expansions(title) {
        out.push((expansion, "expansao-de-sigla".into()));
    }
    out.retain(|(alias, _)| !rejected.contains(&suggestion_key(alias)));
    out
}

/// Adds only high-confidence generated aliases. User aliases remain first and retain their display form.
pub fn apply(
    title: &str,
    previous: Option<&str>,
    aliases: &[String],
    rejected: &[String],
) -> (Vec<String>, BTreeMap<String, String>) {
    let mut all = aliases.to_vec();
    let mut origins = BTreeMap::new();
    for (alias, rule) in generated(title, previous, rejected) {
        let k = text::key(&alias);
        if k.len() >= 2 && k.chars().count() <= 80 && !all.iter().any(|a| text::key(a) == k) {
            origins.insert(alias.clone(), rule);
            all.push(alias);
        }
    }
    (clean_aliases(&all, title), origins)
}
