//! Differential tests of the search engine against the legacy Python one (`busca.py`).
//!
//! Python runs for real (`tests/support/search_reference.py`) over the same data: a versioned
//! fixture and copies of the real projects in `data/` (skipped when absent). Scores must match
//! within 1e-6 and the results come in the same order. The legacy ids differ from the Rust ones
//! in the type prefix (`servico:` / `service:`), which is also vocabulary of the `id` field: the
//! parity runs make Python search the translated ids, and one measurement runs it raw.

mod support;

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use kg_core::time::{self, Timestamp};
use kg_core::{Graph, Schema};
use kg_engine::{CanvasText, SearchMode, SearchNature, SearchOptions, search};
use serde_json::{Value, json};
use support::*;

/// `(id, reason, similarity, associated terms)` of a hybrid result.
type Layer = (String, Option<String>, Option<f64>, Vec<String>);

const NOW: &str = "2026-12-08T00:00:00Z";

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// Python filter keywords → engine options.
fn options(filters: &Value, limit: usize, now: Timestamp) -> SearchOptions {
    let f = |k: &str| strings(filters.get(k));
    SearchOptions {
        limit,
        types: f("tipos"),
        tags: f("tags"),
        domains: f("dominios"),
        repos: f("repos"),
        statuses: f("status"),
        authors: f("por"),
        task: filters
            .get("tarefa")
            .and_then(Value::as_str)
            .map(String::from),
        natures: f("natureza")
            .iter()
            .map(|n| n.parse::<SearchNature>().unwrap())
            .collect(),
        include_obsolete: filters
            .get("incluir_obsoletos")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        now: Some(now),
        ..Default::default()
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6
}

/// Compares one Rust report with the Python envelope; `ids` translates Rust ids to the Python ones.
fn compare(
    label: &str,
    report: &kg_engine::SearchReport,
    py: &Value,
    ids: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    let results = py["results"].as_array().unwrap();
    let got: Vec<String> = report.results.iter().map(|h| ids(&h.id)).collect();
    let want: Vec<String> = results
        .iter()
        .map(|r| r["id"].as_str().unwrap().into())
        .collect();
    if got != want {
        return Err(format!("{label}: ids {got:?} != {want:?}"));
    }
    for (h, r) in report.results.iter().zip(results) {
        let id = &h.id;
        if !close(h.score, r["score"].as_f64().unwrap()) {
            return Err(format!(
                "{label}: score of {id}: {} != {}",
                h.score, r["score"]
            ));
        }
        let nature = match h.nature {
            SearchNature::Node => "no",
            SearchNature::Canvas => "canvas",
        };
        if nature != r["nature"] {
            return Err(format!("{label}: nature of {id}"));
        }
        if r["snippet"] != h.snippet.as_str() {
            return Err(format!(
                "{label}: snippet of {id}: {:?} != {}",
                h.snippet, r["snippet"]
            ));
        }
        if h.link != r["link"].as_str().unwrap() {
            return Err(format!("{label}: link of {id}"));
        }
        let sections: Vec<Value> = h
            .sections
            .iter()
            .map(|s| json!([s.id, s.title, s.snippet, s.link]))
            .collect();
        if Value::Array(sections) != r["sections"] {
            return Err(format!(
                "{label}: sections of {id}: {:?} != {}",
                h.sections, r["sections"]
            ));
        }
    }
    let missing: Vec<&str> = report.missing_terms.iter().map(String::as_str).collect();
    let want_missing: Vec<&str> = py["missing"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if missing != want_missing
        || report.partial != py["partial"].as_bool().unwrap()
        || report.total as u64 != py["total"].as_u64().unwrap()
    {
        return Err(format!(
            "{label}: envelope ({missing:?}, {}, {}) != ({want_missing:?}, {}, {})",
            report.partial, report.total, py["partial"], py["total"]
        ));
    }
    Ok(())
}

fn now() -> Timestamp {
    time::parse(NOW).unwrap()
}

/// The legacy fixture: Python's own recorded expectations (ids, order, scores, snippets, sections).
#[tokio::test]
async fn the_versioned_fixture_matches_the_recorded_expectations() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/kg_busca.json");
    let fx: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let (graph, schema, canvases) = fixture_in_legacy_vocabulary(&fx).await;
    let at = time::parse(fx["agora"].as_str().unwrap()).unwrap();
    for q in fx["consultas"].as_array().unwrap() {
        let terms = q["termos"].as_str().unwrap();
        let filters = q.get("filtros").cloned().unwrap_or(json!({}));
        let o = options(&filters, 20, at);
        let report = search::search_texts(&graph, &schema, &canvases, terms, &o, "fixture").await;
        let ids: Vec<&str> = report.results.iter().map(|h| h.id.as_str()).collect();
        let want: Vec<&str> = q["esperado"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(ids, want, "{terms:?} {filters}");
        for (h, s) in report
            .results
            .iter()
            .zip(q["pontuacoes"].as_array().unwrap())
        {
            assert!(
                close(h.score, s.as_f64().unwrap()),
                "{terms:?}: score of {}",
                h.id
            );
        }
        let snippets: Vec<&str> = report.results.iter().map(|h| h.snippet.as_str()).collect();
        let want: Vec<&str> = q["trechos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(snippets, want, "{terms:?}");
        let sections: Vec<Value> = report
            .results
            .iter()
            .map(|h| {
                if h.nature == SearchNature::Canvas {
                    Value::Array(
                        h.sections
                            .iter()
                            .map(|s| json!([s.id, s.snippet]))
                            .collect(),
                    )
                } else {
                    Value::Null
                }
            })
            .collect();
        assert_eq!(Value::Array(sections), q["secoes"], "{terms:?}");
        let missing: Vec<&str> = report.missing_terms.iter().map(String::as_str).collect();
        let want: Vec<&str> = q["termosAusentes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(
            (missing, report.partial, report.total as u64),
            (
                want,
                q["parcial"].as_bool().unwrap(),
                q["total"].as_u64().unwrap()
            ),
            "{terms:?}"
        );
    }
}

/// The fixture graph through the importer, with the legacy ids and types restored so the engine
/// sees the vocabulary the expectations were recorded with.
async fn fixture_in_legacy_vocabulary(fx: &Value) -> (Graph, Schema, Vec<CanvasText>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("graph.json"), fx["grafo"].to_string()).unwrap();
    let t = kg_legacy::translate_dir(dir.path()).unwrap();
    let back: HashMap<String, String> = t
        .id_map
        .iter()
        .map(|(k, v)| (v.clone(), k.clone()))
        .collect();
    let kinds: HashMap<&str, &str> = fx["grafo"]["nos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap(), n["tipo"].as_str().unwrap()))
        .collect();
    let mut graph = t.graph;
    let legacy = |id: &str| back.get(id).cloned().unwrap_or_else(|| id.to_string());
    for n in &mut graph.nodes {
        n.id = legacy(&n.id);
        n.kind = kinds[n.id.as_str()].to_string();
    }
    for e in &mut graph.edges {
        e.from = legacy(&e.from);
        e.to = legacy(&e.to);
    }
    let schema = Schema {
        synonyms: fx["sinonimos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| strings(Some(g)))
            .collect(),
        ..Default::default()
    };
    let canvases = fx["canvases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| CanvasText {
            id: c["id"].as_str().unwrap().into(),
            title: c["titulo"].as_str().unwrap().into(),
            description: c["descricao"].as_str().unwrap().into(),
            tags: strings(c.get("tags")),
            state: c["estado"].as_str().unwrap().into(),
            nodes: strings(c.get("nos")),
            text: c["texto"].as_str().unwrap().into(),
            sections: c["secoes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| search::CanvasSection {
                    id: s["id"].as_str().unwrap().into(),
                    title: s["titulo"].as_str().unwrap().into(),
                    text: s["texto"].as_str().unwrap().into(),
                })
                .collect(),
            authors: BTreeSet::new(),
        })
        .collect();
    (graph, schema, canvases)
}

fn legacy_nodes(dir: &Path) -> Vec<NodeInfo> {
    let g: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("graph.json")).unwrap()).unwrap();
    g["nos"]
        .as_array()
        .unwrap()
        .iter()
        .map(NodeInfo::from_legacy)
        .collect()
}

fn legacy_canvases(dir: &Path) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir.join("canvas")) {
        for e in entries.flatten() {
            if e.path().extension().is_some_and(|x| x == "json")
                && let Ok(v) =
                    serde_json::from_str::<Value>(&std::fs::read_to_string(e.path()).unwrap())
            {
                let sections = v["secoes"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|s| s["titulo"].as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                out.push((v["titulo"].as_str().unwrap_or("").to_string(), sections));
            }
        }
    }
    out.sort();
    out
}

/// Real projects: every derived query must give Python's results, in Python's order.
#[tokio::test]
async fn real_projects_match_python_query_by_query() {
    let root = repo_root();
    let (mut checked, mut identical, mut overlap_sum) = (0usize, 0usize, 0.0);
    for project in ["enginex", "adgenda-ai", "crm", "kg"] {
        let src = root.join("data").join(project);
        if !src.join("graph.json").is_file() {
            eprintln!("skipping {project}: no data");
            continue;
        }
        let tmp = tempfile::tempdir().unwrap();
        copy_legacy(&src, tmp.path());
        let loaded = load(tmp.path(), "p").await;
        let queries = derive_queries(&legacy_nodes(tmp.path()), &legacy_canvases(tmp.path()), 12);
        let input = json!({"dir": tmp.path(), "now": NOW, "translate": true, "queries": queries.iter()
            .map(|(q, f)| json!({"q": q, "limit": 10, "filters": f})).collect::<Vec<_>>()});
        let Some(py) = python_reference(&input) else {
            eprintln!("skipping: no python3");
            return;
        };
        let mut failures = Vec::new();
        for ((q, f), p) in queries.iter().zip(&py) {
            let report = loaded
                .kg
                .search_report("p", q, &options(f, 10, now()))
                .await
                .unwrap();
            let label = format!("{project} {q:?} {f}");
            if let Err(e) = compare(&label, &report, p, &|id| id.to_string()) {
                failures.push(e);
            }
            let got: Vec<String> = report.results.iter().map(|h| h.id.clone()).collect();
            let want: Vec<String> = p["results"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["id"].as_str().unwrap().into())
                .collect();
            overlap_sum += overlap(&want, &got);
            identical += usize::from(got == want);
            checked += 1;
        }
        assert!(
            failures.is_empty(),
            "{} of {} queries differ in {project}:\n{}",
            failures.len(),
            queries.len(),
            failures
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    eprintln!(
        "PARITY queries={checked} identical_top10={identical} mean_overlap={:.1}%",
        100.0 * overlap_sum / checked.max(1) as f64
    );
}

/// The same data with the legacy ids searched raw by Python: the only differences are the type
/// words of the `id` field (`servico` / `service`). Measurement, not an assertion on equality.
#[tokio::test]
async fn raw_legacy_ids_differ_only_by_type_vocabulary() {
    let root = repo_root();
    let (mut checked, mut identical) = (0usize, 0usize);
    let (mut type_words, mut other_diffs) = (0usize, Vec::new());
    for project in ["enginex", "crm", "kg"] {
        let src = root.join("data").join(project);
        if !src.join("graph.json").is_file() {
            continue;
        }
        let tmp = tempfile::tempdir().unwrap();
        copy_legacy(&src, tmp.path());
        let loaded = load(tmp.path(), "p").await;
        let back: HashMap<String, String> = loaded
            .id_map
            .iter()
            .map(|(k, v)| (v.clone(), k.clone()))
            .collect();
        let queries = derive_queries(&legacy_nodes(tmp.path()), &legacy_canvases(tmp.path()), 12);
        let input = json!({"dir": tmp.path(), "now": NOW, "translate": false, "queries": queries.iter()
            .map(|(q, f)| json!({"q": q, "limit": 10, "filters": f})).collect::<Vec<_>>()});
        let Some(py) = python_reference(&input) else {
            return;
        };
        for ((q, f), p) in queries.iter().zip(&py) {
            let report = loaded
                .kg
                .search_report("p", q, &options(f, 10, now()))
                .await
                .unwrap();
            let got: Vec<String> = report
                .results
                .iter()
                .map(|h| back.get(&h.id).cloned().unwrap_or_else(|| h.id.clone()))
                .collect();
            let want: Vec<String> = p["results"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["id"].as_str().unwrap().into())
                .collect();
            checked += 1;
            if got == want {
                identical += 1;
            } else if q.trim().is_empty() // the final tie-break is the id itself, whose prefix differs
                || q.split_whitespace().any(|w| ["servico", "modulo", "arquivo", "conceito", "regra", "fluxo", "evento", "tabela", "decisao", "pesquisa", "service", "module", "file", "concept", "rule", "flow", "event", "table", "decision", "research", "business"].iter().any(|t| w.to_lowercase().starts_with(t)))
            {
                type_words += 1;
            } else {
                other_diffs.push(format!("{project} {q:?} {f}"));
            }
        }
    }
    eprintln!(
        "RAW queries={checked} identical_top10={identical} differ_on_type_words={type_words} other={}",
        other_diffs.len()
    );
    for d in &other_diffs {
        eprintln!("RAW unexplained: {d}");
    }
    // a difference in a query without type words would come from something else than the id vocabulary
    assert!(
        other_diffs.is_empty(),
        "unexplained differences: {other_diffs:#?}"
    );
}

/// The associations layer (hybrid mode without an embeddings provider) against Python.
#[tokio::test]
async fn hybrid_mode_matches_python_associations() {
    let root = repo_root();
    for project in ["crm", "kg"] {
        let src = root.join("data").join(project);
        if !src.join("graph.json").is_file() {
            continue;
        }
        let tmp = tempfile::tempdir().unwrap();
        copy_legacy(&src, tmp.path());
        let loaded = load(tmp.path(), "p").await;
        let queries: Vec<(String, Value)> =
            derive_queries(&legacy_nodes(tmp.path()), &legacy_canvases(tmp.path()), 5)
                .into_iter()
                .filter(|(_, f)| f.as_object().unwrap().is_empty())
                .collect();
        for mode in ["hibrido", "auto"] {
            let input = json!({"dir": tmp.path(), "now": NOW, "translate": true, "queries": queries.iter()
                .map(|(q, f)| json!({"q": q, "limit": 10, "filters": f, "mode": mode})).collect::<Vec<_>>()});
            let Some(py) = python_reference(&input) else {
                return;
            };
            for ((q, _), p) in queries.iter().zip(&py) {
                let o = SearchOptions {
                    mode: if mode == "auto" {
                        SearchMode::Auto
                    } else {
                        SearchMode::Hybrid
                    },
                    limit: 10,
                    now: Some(now()),
                    ..Default::default()
                };
                let report = loaded.kg.search_report("p", q, &o).await.unwrap();
                let got: Vec<Layer> = report
                    .results
                    .iter()
                    .map(|h| {
                        (
                            h.id.clone(),
                            h.reason.clone(),
                            h.similarity,
                            h.associated_terms.clone(),
                        )
                    })
                    .collect();
                let want: Vec<Layer> = p["results"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| {
                        (
                            r["id"].as_str().unwrap().to_string(),
                            r["reason"].as_str().map(|m| {
                                if m == "ambos" {
                                    "both".to_string()
                                } else {
                                    "semantic".to_string()
                                }
                            }),
                            r["similarity"].as_f64(),
                            strings(r.get("associated")),
                        )
                    })
                    .collect();
                assert_eq!(got.len(), want.len(), "{project} {mode} {q:?}");
                for (g, w) in got.iter().zip(&want) {
                    assert_eq!(
                        (&g.0, &g.1, &g.3),
                        (&w.0, &w.1, &w.3),
                        "{project} {mode} {q:?}"
                    );
                    assert_eq!(g.2.is_some(), w.2.is_some(), "{project} {mode} {q:?}");
                    if let (Some(a), Some(b)) = (g.2, w.2) {
                        assert!(close(a, b), "{project} {mode} {q:?}: similarity {a} != {b}");
                    }
                }
            }
        }
    }
}
