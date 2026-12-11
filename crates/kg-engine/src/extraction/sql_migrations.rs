//! Tables in SQL migrations: `CREATE TABLE`, `ALTER TABLE` (including `RENAME TO`) and `DROP TABLE`.
//! Port of the legacy `extracao/migracoes_sql.py`.
//!
//! Migrations are read in file-name order, each one only up to the "down" marker (goose,
//! sql-migrate, dbmate); a table dropped at the end of the sequence is not extracted. The schema
//! comes from the qualified name (`wallet.saldos`) or from the last `SET search_path` of the
//! sequence (`public` = no schema), and enters the key to tell same-named tables of different
//! databases apart (`table:wallet-saldos`). Generated text stays in Portuguese (see `go_routes`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::contract::{
    Cache, Extracted, ExtractorOptions, Item, SQL_MIGRATIONS, Uninterpreted, safe_id,
};
use super::lexicon::{self, Scanned};

pub const DEFAULT_FILES: [&str; 3] = [
    "**/migrations/**/*.sql",
    "**/migrations/*.sql",
    "**/migration/*.sql",
];

const NAME: &str = r#"((?:"[^"]+"|[\w$]+)(?:\s*\.\s*(?:"[^"]+"|[\w$]+))?)"#;

static COMMANDS: LazyLock<Regex> = LazyLock::new(|| {
    let inner = &NAME[1..NAME.len() - 1];
    Regex::new(&format!(
        r"(?i)\bSET\s+(?:SESSION\s+)?search_path\s*(?:TO|=)\s*([^;]+)|\bCREATE\s+(?:(?:GLOBAL\s+|LOCAL\s+)?(TEMP|TEMPORARY)\s+|UNLOGGED\s+)?TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?{NAME}|\bALTER\s+TABLE\s+(?:IF\s+EXISTS\s+)?(?:ONLY\s+)?{NAME}|\bDROP\s+TABLE\s+(?:IF\s+EXISTS\s+)?((?:{inner})(?:\s*,\s*(?:{inner}))*)"
    ))
    .expect("regex")
});
static IDENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z_][a-z0-9_$]*$").expect("regex"));
static PARTITION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*PARTITION\s+OF\b").expect("regex"));
static RENAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bRENAME\s+TO\s+("?[\w$]+"?)"#).expect("regex"));
static SPLIT_NAMES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*,\s*").expect("regex"));
/// goose, sql-migrate and dbmate keep the "down" in the same file as the "up": what follows the
/// marker undoes the migration.
static DOWN_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)^[ \t]*--[ \t]*(?:\+goose[ \t]+Down|\+migrate[ \t]+Down|migrate:down)\b")
        .expect("regex")
});

type Table = (Option<String>, String);

struct State {
    path: String,
    line: u32,
    alive: bool,
}

fn command_start(m: &str, pos: usize) -> bool {
    m[..pos]
        .trim_end_matches([' ', '\t', '\r', '\n'])
        .chars()
        .next_back()
        .is_none_or(|c| c == ';')
}

fn parts(name: &str) -> (Option<String>, String) {
    let parts: Vec<String> = name
        .split('.')
        .map(|p| p.trim().trim_matches('"').to_lowercase())
        .collect();
    if parts.len() == 2 {
        (Some(parts[0].clone()), parts[1].clone())
    } else {
        (None, parts[0].clone())
    }
}

fn command_end(m: &str, pos: usize) -> usize {
    m[pos..].find(';').map_or(m.len(), |p| p + pos)
}

fn table_name(
    bruto: &str,
    pos: usize,
    current_schema: &Option<String>,
    scanned: &Scanned,
    rel: &str,
    uninterpreted: &mut Vec<Uninterpreted>,
) -> Option<Table> {
    let (schema, table) = parts(bruto);
    if !IDENT.is_match(&table) || schema.as_deref().is_some_and(|s| !IDENT.is_match(s)) {
        let line = scanned.line(pos);
        uninterpreted.push(Uninterpreted {
            extractor: SQL_MIGRATIONS.into(),
            file: rel.into(),
            line,
            snippet: scanned.snippet(line, 120),
            reason: "nome de tabela não literal".into(),
        });
        return None;
    }
    let schema = schema.or_else(|| current_schema.clone());
    Some((schema.filter(|s| s != "public"), table))
}

pub fn extract(repo_dir: &Path, options: &ExtractorOptions, cache: &mut Cache) -> Extracted {
    let mut state: HashMap<Table, State> = HashMap::new();
    let mut uninterpreted = Vec::new();
    let patterns: Vec<String> = if options.files.is_empty() {
        DEFAULT_FILES.iter().map(|s| s.to_string()).collect()
    } else {
        options.files.clone()
    };
    // the search_path holds for the migrations that follow (the runner uses one session)
    let mut current_schema: Option<String> = None;
    for rel in lexicon::list_files(repo_dir, &[".sql"], &options.ignore, Some(&patterns)) {
        let scanned = match cache.sql(&repo_dir.join(&rel)) {
            Ok(s) => s,
            Err(problem) => {
                uninterpreted.push(Uninterpreted {
                    extractor: SQL_MIGRATIONS.into(),
                    file: rel,
                    line: 1,
                    snippet: String::new(),
                    reason: problem.reason(),
                });
                continue;
            }
        };
        let m = scanned.mask.as_str();
        let limit = DOWN_MARKER
            .find(&scanned.text)
            .map_or(m.len(), |d| d.start());
        let visible = &m[..limit];
        for c in COMMANDS.captures_iter(visible) {
            let whole = c.get(0).expect("group 0");
            if let Some(path) = c.get(1) {
                // only the session SET (start of a command); a function's `SET search_path` does
                // not change the sequence
                if command_start(m, whole.start()) {
                    let schemas: Vec<String> = path
                        .as_str()
                        .split(',')
                        .map(|x| x.trim().trim_matches('"').to_lowercase())
                        .collect();
                    current_schema = schemas
                        .into_iter()
                        .find(|x| !matches!(x.as_str(), "pg_catalog" | "pg_temp" | "$user"));
                }
                continue;
            }
            let line = scanned.line(whole.start());
            if let Some(create) = c.get(3) {
                if c.get(2).is_some() {
                    continue; // temporary table
                }
                if PARTITION.is_match(&m[whole.end()..]) {
                    continue; // partition: the parent table already represents the structure
                }
                let key = table_name(
                    create.as_str(),
                    whole.start(),
                    &current_schema,
                    &scanned,
                    &rel,
                    &mut uninterpreted,
                );
                if let Some(key) = key
                    && !state.get(&key).is_some_and(|s| s.alive)
                {
                    state.insert(
                        key,
                        State {
                            path: rel.clone(),
                            line,
                            alive: true,
                        },
                    );
                }
            } else if let Some(alter) = c.get(4) {
                let Some(key) = table_name(
                    alter.as_str(),
                    whole.start(),
                    &current_schema,
                    &scanned,
                    &rel,
                    &mut uninterpreted,
                ) else {
                    continue;
                };
                let end = command_end(m, whole.end()).min(limit);
                let command = &m[whole.end()..end.max(whole.end())];
                if let Some(rename) = RENAME.captures(command) {
                    state.remove(&key);
                    let new = (key.0.clone(), rename[1].trim_matches('"').to_lowercase());
                    state.insert(
                        new,
                        State {
                            path: rel.clone(),
                            line,
                            alive: true,
                        },
                    );
                } else if !state.contains_key(&key) {
                    state.insert(
                        key,
                        State {
                            path: rel.clone(),
                            line,
                            alive: true,
                        },
                    );
                }
            } else if let Some(drop) = c.get(5) {
                for name in SPLIT_NAMES.split(drop.as_str().trim()) {
                    let key = table_name(
                        name,
                        whole.start(),
                        &current_schema,
                        &scanned,
                        &rel,
                        &mut uninterpreted,
                    );
                    if let Some(entry) = key.and_then(|k| state.get_mut(&k)) {
                        entry.alive = false;
                    }
                }
            }
        }
    }
    let repo = if options.repo.is_empty() {
        repo_dir
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    } else {
        options.repo.clone()
    };
    let mut tables: Vec<(Table, State)> = state.into_iter().filter(|(_, s)| s.alive).collect();
    tables.sort_by(|a, b| {
        (a.0.0.clone().unwrap_or_default(), &a.0.1).cmp(&(b.0.0.clone().unwrap_or_default(), &b.0.1))
    });
    let items = tables
        .into_iter()
        .map(|((schema, table), e)| {
            let title = match &schema {
                Some(s) => format!("{s}.{table}"),
                None => table,
            };
            Item {
                kind: "table".into(),
                key: format!("table:{}", safe_id(&title.replace('.', "-"))),
                summary: format!("Tabela SQL {title}, definida nas migrations."),
                description: format!(
                    "{repo} persiste dados na tabela {title} (migration {}).",
                    e.path
                ),
                title,
                path: e.path,
                lines: [e.line, e.line],
                relation: Some("persists-to".into()),
                extractor: SQL_MIGRATIONS.into(),
                route: None,
            }
        })
        .collect();
    Extracted {
        items,
        uninterpreted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_pieces() {
        assert_eq!(parts("Wallet.\"Saldos\""), (Some("wallet".into()), "saldos".into()));
        assert_eq!(parts("saldos"), (None, "saldos".into()));
        assert!(command_start("a;  \n SET", 7));
        assert!(!command_start("x SET", 2));
    }
}
