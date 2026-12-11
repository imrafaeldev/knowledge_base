//! Corpus associations and optional embedding providers for hybrid search.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::search::corpus::Corpus;
use crate::search::ranking::{QueryTerm, round4, saturate, tfn};

const RRF_K: usize = 60;
const MAX_ASSOCIATES: usize = 8;
const MIN_NPMI: f64 = 0.3;
const MIN_COOCCURRENCE: u32 = 3;
const ASSOCIATION_WEIGHT: f64 = 0.5;
const MAX_SEMANTIC_HITS: usize = 100;
const TIMEOUT: Duration = Duration::from_secs(5);

/// stem → associated stems with their NPMI, strongest first.
pub(crate) type Associations = HashMap<String, Vec<(String, f64)>>;

static VECTOR_CACHE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
pub(crate) enum Provider {
    Command { command: String, model: String },
    Url { url: String, model: String },
    Refused { url: String, model: String },
    Invalid { value: String, model: String },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticStatus {
    pub layer: String,
    pub provider: Option<String>,
    pub refused: bool,
    pub cache: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct SemanticHit {
    pub id: String,
    pub rank_score: f64,
    pub similarity: f64,
    pub associated_terms: Vec<String>,
}

pub(crate) fn provider_from_env() -> Option<Provider> {
    provider_from_values(
        std::env::var("KG_EMBEDDINGS_CMD")
            .ok()
            .filter(|s| !s.is_empty()),
        std::env::var("KG_EMBEDDINGS_URL")
            .ok()
            .filter(|s| !s.is_empty()),
        std::env::var("KG_EMBEDDINGS_MODELO")
            .ok()
            .filter(|s| !s.is_empty()),
        std::env::var("KG_EMBEDDINGS_REMOTO").as_deref() == Ok("1"),
    )
}

fn provider_from_values(
    command: Option<String>,
    url: Option<String>,
    model: Option<String>,
    allow_remote: bool,
) -> Option<Provider> {
    if let Some(command) = command {
        return Some(Provider::Command {
            command,
            model: model.unwrap_or_else(|| "local".into()),
        });
    }
    let url = url?;
    let model = model.unwrap_or_else(|| "padrao".into());
    match reqwest::Url::parse(&url) {
        Ok(parsed) if is_local_host(parsed.host_str()) || allow_remote => {
            Some(Provider::Url { url, model })
        }
        Ok(_) => Some(Provider::Refused { url, model }),
        Err(_) if allow_remote => Some(Provider::Invalid { value: url, model }),
        Err(_) => Some(Provider::Refused { url, model }),
    }
}

fn is_local_host(host: Option<&str>) -> bool {
    matches!(
        host.map(str::to_ascii_lowercase).as_deref(),
        Some("localhost" | "127.0.0.1" | "::1")
    )
}

fn model_name(model: &str) -> String {
    let name: String = model
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        "default".into()
    } else {
        name
    }
}

pub(crate) fn cache_file(project: &str, model: &str) -> PathBuf {
    let root = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(|| PathBuf::from(".cache"));
    root.join("kg")
        .join(project)
        .join(".semantica")
        .join(format!("{}.jsonl", model_name(model)))
}

fn cache_count(path: &Path) -> usize {
    read_cache(path).map_or(0, |cache| cache.len())
}

pub fn status(project: &str) -> SemanticStatus {
    match provider_from_env() {
        None => SemanticStatus {
            layer: "associations (built-in)".into(),
            provider: None,
            refused: false,
            cache: 0,
        },
        Some(provider) => {
            let (label, model, refused) = match &provider {
                Provider::Command { command, model } => (format!("cmd: {command}"), model, false),
                Provider::Url { url, model } => (format!("url: {url}"), model, false),
                Provider::Refused { url, model } => (format!("url: {url}"), model, true),
                Provider::Invalid { value, model } => (format!("url: {value}"), model, false),
            };
            SemanticStatus {
                layer: "associations + embeddings".into(),
                provider: Some(label),
                refused,
                cache: cache_count(&cache_file(project, model)),
            }
        }
    }
}

fn cache_hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn read_cache(path: &Path) -> std::io::Result<HashMap<String, Vec<f64>>> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(e) => return Err(e),
    };
    let mut cache = HashMap::new();
    for line in contents.lines() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(hash) = entry.get("hash").and_then(Value::as_str) else {
            continue;
        };
        let Some(vector) = entry
            .get("vector")
            .or_else(|| entry.get("vetor"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        let Some(values) = vector.iter().map(Value::as_f64).collect::<Option<Vec<_>>>() else {
            continue;
        };
        cache.insert(hash.to_owned(), values);
    }
    Ok(cache)
}

fn write_cache(path: &Path, cache: &HashMap<String, Vec<f64>>) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or_else(|| Path::new(".")))?;
    let tmp = path.with_extension(format!("jsonl.{}.tmp", std::process::id()));
    {
        let mut file = fs::File::create(&tmp)?;
        let mut entries: Vec<_> = cache.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (hash, vector) in entries {
            serde_json::to_writer(&mut file, &json!({"hash": hash, "vetor": vector}))
                .map_err(std::io::Error::other)?;
            file.write_all(b"\n")?;
        }
        file.sync_all()?;
    }
    fs::rename(tmp, path)
}

fn provider_error(message: &str) -> String {
    format!("providerUnavailable: {message}; continuing with associations")
}

async fn call_provider(provider: &Provider, texts: &[String]) -> Result<Vec<Vec<f64>>, String> {
    let (body, url) = match provider {
        Provider::Command { command, model } => {
            let args =
                shlex::split(command).ok_or_else(|| "invalid command configuration".to_owned())?;
            let Some((program, args)) = args.split_first() else {
                return Err("empty command configuration".into());
            };
            let body = serde_json::to_vec(&json!({"modelo": model, "textos": texts}))
                .map_err(|_| "could not encode provider request".to_owned())?;
            let mut child = tokio::process::Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .map_err(|_| "could not start command provider".to_owned())?;
            let output = tokio::time::timeout(TIMEOUT, async {
                if let Some(mut stdin) = child.stdin.take() {
                    stdin
                        .write_all(&body)
                        .await
                        .map_err(|_| "could not write provider request".to_owned())?;
                }
                child
                    .wait_with_output()
                    .await
                    .map_err(|_| "command provider failed".to_owned())
            })
            .await
            .map_err(|_| "provider timed out after 5 seconds".to_owned())??;
            if !output.status.success() {
                return Err("command provider returned a failure status".into());
            }
            let response: Value = serde_json::from_slice(&output.stdout)
                .map_err(|_| "command provider returned invalid JSON".to_owned())?;
            return parse_vectors(response.get("vetores"), texts.len());
        }
        Provider::Url { url, model } => {
            let parsed = reqwest::Url::parse(url).map_err(|_| "invalid endpoint URL".to_owned())?;
            let body = json!({"model": model, "input": texts});
            (body, parsed)
        }
        Provider::Refused { .. } => {
            return Err(
                "external endpoint requires KG_EMBEDDINGS_REMOTO=1; no data was sent".into(),
            );
        }
        Provider::Invalid { .. } => return Err("invalid endpoint URL".into()),
    };
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "could not create HTTP client".to_owned())?;
    let response = client
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|_| "HTTP request failed or timed out".to_owned())?
        .error_for_status()
        .map_err(|_| "HTTP provider returned an error status".to_owned())?;
    let response: Value = response
        .json()
        .await
        .map_err(|_| "HTTP provider returned invalid JSON".to_owned())?;
    let data = response
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "HTTP provider response has no data array".to_owned())?;
    let vectors: Vec<_> = data
        .iter()
        .filter_map(|entry| entry.get("embedding"))
        .cloned()
        .collect();
    parse_vector_values(&vectors, texts.len())
}

fn parse_vectors(value: Option<&Value>, expected: usize) -> Result<Vec<Vec<f64>>, String> {
    let vectors = value
        .and_then(Value::as_array)
        .ok_or_else(|| "provider response has no vector array".to_owned())?;
    parse_vector_values(vectors, expected)
}

fn parse_vector_values(values: &[Value], expected: usize) -> Result<Vec<Vec<f64>>, String> {
    if values.len() != expected {
        return Err(format!(
            "provider returned {} vectors for {expected} texts",
            values.len()
        ));
    }
    values
        .iter()
        .map(|value| {
            value
                .as_array()
                .and_then(|vector| vector.iter().map(Value::as_f64).collect::<Option<Vec<_>>>())
                .ok_or_else(|| "provider returned an invalid vector".to_owned())
        })
        .collect()
}

async fn cached_vectors(
    provider: &Provider,
    texts: &[String],
    path: &Path,
    warnings: &mut Vec<String>,
) -> HashMap<String, Vec<f64>> {
    let mut cache = {
        let _guard = VECTOR_CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        match read_cache(path) {
            Ok(cache) => cache,
            Err(_) => {
                warnings.push(provider_error("could not read embedding cache"));
                HashMap::new()
            }
        }
    };
    let mut missing_texts = Vec::new();
    let mut missing_hashes = Vec::new();
    let mut seen = HashSet::new();
    for text in texts {
        let hash = cache_hash(text);
        if !cache.contains_key(&hash) && seen.insert(hash.clone()) {
            missing_hashes.push(hash);
            missing_texts.push(text.clone());
        }
    }
    if !missing_texts.is_empty() {
        match call_provider(provider, &missing_texts).await {
            Ok(vectors) => {
                let _guard = VECTOR_CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                if let Ok(current) = read_cache(path) {
                    cache = current;
                }
                for (hash, vector) in missing_hashes.into_iter().zip(vectors) {
                    cache.insert(hash, vector);
                }
                if write_cache(path, &cache).is_err() {
                    warnings.push(provider_error("could not write embedding cache"));
                }
            }
            Err(message) => warnings.push(provider_error(&message)),
        }
    }
    cache
}

pub(crate) async fn warm(corpus: &Corpus, project: &str) -> Value {
    let Some(provider) = provider_from_env() else {
        return json!({
            "vectors": 0,
            "warnings": ["no provider configured (KG_EMBEDDINGS_CMD or KG_EMBEDDINGS_URL); associations remain available"]
        });
    };
    let texts: Vec<_> = corpus.docs.iter().map(|doc| doc.embedding_text()).collect();
    let model = provider_model(&provider);
    let path = cache_file(project, model);
    let mut warnings = Vec::new();
    let before = cache_count(&path);
    let cache = cached_vectors(&provider, &texts, &path, &mut warnings).await;
    json!({"vectors": cache.len().saturating_sub(before), "model": model, "warnings": warnings})
}

pub(crate) fn provider_model(provider: &Provider) -> &str {
    match provider {
        Provider::Command { model, .. }
        | Provider::Url { model, .. }
        | Provider::Refused { model, .. }
        | Provider::Invalid { model, .. } => model,
    }
}

/// Semantic ranking of the corpus for a query (corpus associations and, with a provider,
/// embedding cosines), fused by reciprocal ranks and cut to the top.
pub(crate) async fn rank(
    corpus: &Corpus,
    terms: &[QueryTerm],
    query: &str,
    path: &Path,
    provider: Option<&Provider>,
    warnings: &mut Vec<String>,
) -> Vec<SemanticHit> {
    let docs = &corpus.docs;
    if docs.is_empty() {
        return Vec::new();
    }
    let associations = associations(corpus);
    let mut expansion: Vec<(String, f64)> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    for q in terms {
        for (associated, score) in associations.get(&q.stem).into_iter().flatten() {
            let weight = py_round(score * ASSOCIATION_WEIGHT, 4);
            if let Some(index) = positions.get(associated) {
                if weight > expansion[*index].1 {
                    expansion[*index].1 = weight;
                }
            } else if weight > 0.0 {
                positions.insert(associated.clone(), expansion.len());
                expansion.push((associated.clone(), weight));
            }
        }
    }

    let mut assoc_scores: HashMap<String, (f64, Vec<String>)> = HashMap::new();
    if !expansion.is_empty() {
        let mut weighted = Vec::new();
        for (term, weight) in &expansion {
            let single = [(term.clone(), *weight)];
            let values: Vec<f64> = docs.iter().map(|doc| tfn(corpus, doc, &single)).collect();
            let df = values.iter().filter(|value| **value > 0.0).count();
            weighted.push((
                term,
                values,
                crate::search::ranking::idf(docs.len(), df),
                *weight,
            ));
        }
        for (i, doc) in docs.iter().enumerate() {
            let mut score = 0.0;
            let mut matched = Vec::new();
            for (term, values, idf, weight) in &weighted {
                let value = saturate(*idf, values[i]);
                if value > 0.0 {
                    score += value * weight;
                    matched.push((*term).clone());
                }
            }
            if score > 0.0 {
                assoc_scores.insert(doc.id.clone(), (round4(score), matched));
            }
        }
    }

    let mut embedding_scores = HashMap::new();
    if let Some(provider) = provider {
        let mut texts: Vec<_> = docs.iter().map(|doc| doc.embedding_text()).collect();
        texts.push(query.to_owned());
        let cache = cached_vectors(provider, &texts, path, warnings).await;
        if let Some(query_vector) = cache.get(&cache_hash(query)) {
            for doc in docs {
                if let Some(vector) = cache.get(&cache_hash(&doc.embedding_text())) {
                    embedding_scores
                        .insert(doc.id.clone(), py_round(cosine(query_vector, vector), 4));
                }
            }
        }
    }
    if assoc_scores.is_empty() && embedding_scores.is_empty() {
        return Vec::new();
    }

    let positions_of = |scores: Vec<(String, f64)>| -> HashMap<String, usize> {
        let mut scores = scores;
        scores.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        scores
            .into_iter()
            .enumerate()
            .map(|(i, (id, _))| (id, i))
            .collect()
    };
    let assoc_positions = positions_of(
        assoc_scores
            .iter()
            .map(|(id, (score, _))| (id.clone(), *score))
            .collect(),
    );
    let embedding_positions = positions_of(
        embedding_scores
            .iter()
            .map(|(id, score)| (id.clone(), *score))
            .collect(),
    );

    let ids: BTreeSet<_> = assoc_positions
        .keys()
        .chain(embedding_positions.keys())
        .cloned()
        .collect();
    let mut hits: Vec<_> = ids
        .into_iter()
        .map(|id| {
            let assoc_rank = assoc_positions
                .get(&id)
                .map_or(0.0, |rank| 1.0 / (RRF_K + rank + 1) as f64);
            let embedding_rank = embedding_positions
                .get(&id)
                .map_or(0.0, |rank| 1.0 / (RRF_K + rank + 1) as f64);
            let (assoc_score, terms) = assoc_scores.get(&id).cloned().unwrap_or_default();
            SemanticHit {
                id: id.clone(),
                rank_score: py_round(assoc_rank + embedding_rank, 6),
                similarity: embedding_scores.get(&id).copied().unwrap_or(assoc_score),
                associated_terms: terms,
            }
        })
        .collect();
    hits.sort_by(|a, b| {
        b.rank_score
            .total_cmp(&a.rank_score)
            .then_with(|| a.id.cmp(&b.id))
    });
    hits.truncate(MAX_SEMANTIC_HITS);
    hits
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f64>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f64>().sqrt();
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na * nb)
    }
}

/// Python's `round(x, digits)`: correctly rounded decimal, ties to even.
fn py_round(value: f64, digits: usize) -> f64 {
    format!("{value:.digits$}").parse().unwrap_or(value)
}

/// Terms that may be associated: no code noise (short fragments, hashes).
fn hygienic(term: &str) -> bool {
    let bytes = term.as_bytes();
    bytes.len() >= 3
        && !(bytes.len() >= 4
            && bytes.iter().all(u8::is_ascii_hexdigit)
            && bytes.iter().any(u8::is_ascii_digit))
}

/// Stem associations by co-occurrence in documents (nodes, canvases and canvas sections):
/// normalized pointwise mutual information, at most [`MAX_ASSOCIATES`] per stem, deterministic.
/// Computed once per corpus.
pub(crate) fn associations(corpus: &Corpus) -> &Associations {
    corpus
        .associations
        .get_or_init(|| compute_associations(corpus))
}

fn compute_associations(corpus: &Corpus) -> Associations {
    let index: HashMap<&str, u32> = corpus
        .vocab
        .iter()
        .enumerate()
        .map(|(i, t)| (t.as_str(), i as u32))
        .collect();
    let clean: Vec<bool> = corpus.vocab.iter().map(|t| hygienic(t)).collect();
    // each document keeps its terms sorted: indexes follow the sorted vocabulary
    let mut documents: Vec<Vec<u32>> = Vec::new();
    for doc in &corpus.docs {
        for d in std::iter::once(doc).chain(doc.sections.iter()) {
            let set: BTreeSet<u32> = d
                .counts
                .iter()
                .flat_map(|c| c.map.keys())
                .filter_map(|t| index.get(t.as_str()).copied())
                .collect();
            if !set.is_empty() {
                documents.push(set.into_iter().collect());
            }
        }
    }
    let n = documents.len() as f64;
    let mut frequency = vec![0u32; corpus.vocab.len()];
    let mut pairs: HashMap<u64, u32> = HashMap::new();
    for terms in &documents {
        let terms: Vec<u32> = terms
            .iter()
            .copied()
            .filter(|t| clean[*t as usize])
            .collect();
        for t in &terms {
            frequency[*t as usize] += 1;
        }
        for (i, a) in terms.iter().enumerate() {
            for b in &terms[i + 1..] {
                *pairs
                    .entry(u64::from(*a) << 32 | u64::from(*b))
                    .or_default() += 1;
            }
        }
    }
    let mut result: Associations = HashMap::new();
    for (key, count) in pairs {
        if count < MIN_COOCCURRENCE {
            continue;
        }
        let (a, b) = ((key >> 32) as usize, (key & 0xffff_ffff) as usize);
        let p_ab = f64::from(count) / n;
        let npmi = if p_ab >= 1.0 {
            1.0
        } else {
            (p_ab / ((f64::from(frequency[a]) / n) * (f64::from(frequency[b]) / n))).ln()
                / -p_ab.ln()
        };
        if npmi < MIN_NPMI {
            continue;
        }
        let value = py_round(npmi, 4);
        let (ta, tb) = (&corpus.vocab[a], &corpus.vocab[b]);
        result
            .entry(ta.clone())
            .or_default()
            .push((tb.clone(), value));
        result
            .entry(tb.clone())
            .or_default()
            .push((ta.clone(), value));
    }
    for values in result.values_mut() {
        values.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        values.truncate(MAX_ASSOCIATES);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use kg_core::Node;

    fn node(id: &str, title: &str, summary: &str) -> Node {
        serde_json::from_value(json!({
            "id": id, "type": "concept", "title": title, "summary": summary,
            "cycle": {"createdAt": "2026-01-01T00:00:00Z", "validatedAt": "2026-01-01T00:00:00Z",
                      "nextReviewAt": "2027-01-01T00:00:00Z", "level": 0, "stableStreak": 0,
                      "reviews": 0, "status": "active", "history": []}
        }))
        .unwrap()
    }

    fn corpus(nodes: &[Node]) -> Corpus {
        Corpus::build(nodes, &[], &[], &[], false)
    }

    #[test]
    fn associations_use_npmi_cooccurrence_hygiene_and_deterministic_limits() {
        let docs = vec![
            node("doc:1", "Reversal", "Estorno de retirada"),
            node("doc:2", "Reversal", "Estorno do pagamento"),
            node("doc:3", "Reversal", "Estorno após recusa"),
            node("doc:4", "Reversal", "Retirada"),
            node("doc:5", "Payments", "Provider ledger"),
        ];
        let first = compute_associations(&corpus(&docs));
        let second = compute_associations(&corpus(&docs));
        assert_eq!(first, second);
        // Matches `semantica.associacoes(busca.corpus(...))` for this fixture.
        assert_eq!(first["reversal"], vec![("estorno".into(), 0.4368)]);
        assert!(
            first["reversal"]
                .iter()
                .all(|(_, score)| *score >= MIN_NPMI)
        );

        let sparse = vec![
            node("doc:a", "estorno", "psp"),
            node("doc:b", "estorno", "retirada"),
            node("doc:c", "psp", "falha"),
        ];
        let sparse = compute_associations(&corpus(&sparse));
        assert!(
            !sparse
                .get("estorno")
                .is_some_and(|items| items.iter().any(|(term, _)| term == "psp"))
        );
        assert!(!hygienic("deadbeef1"));
        assert!(!hygienic("id"));
    }

    #[test]
    fn endpoint_gate_only_allows_loopback_without_consent() {
        assert!(matches!(
            provider_from_values(
                None,
                Some("http://127.0.0.1:8000/v1/embeddings".into()),
                None,
                false
            ),
            Some(Provider::Url { .. })
        ));
        assert!(matches!(
            provider_from_values(
                None,
                Some("https://example.org/v1/embeddings".into()),
                None,
                false
            ),
            Some(Provider::Refused { .. })
        ));
        assert!(matches!(
            provider_from_values(
                None,
                Some("https://example.org/v1/embeddings".into()),
                None,
                true
            ),
            Some(Provider::Url { .. })
        ));
        assert!(matches!(
            provider_from_values(None, Some("not a URL".into()), None, false),
            Some(Provider::Refused { .. })
        ));
    }

    #[test]
    fn cache_ignores_bad_jsonl_entries_and_sanitizes_model_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.jsonl");
        fs::write(
            &path,
            "{\"hash\":\"ok\",\"vector\":[1.0,2.0]}\nnot-json\n{\"hash\":2,\"vector\":[]}\n",
        )
        .unwrap();
        assert_eq!(read_cache(&path).unwrap().get("ok"), Some(&vec![1.0, 2.0]));
        assert_eq!(model_name("../../Model X"), ".._.._model_x");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn command_provider_uses_legacy_json_contract() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("stub.sh");
        fs::write(
            &script,
            "#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{\"vetores\":[[1,0]]}'\n",
        )
        .unwrap();
        let provider = Provider::Command {
            command: format!("sh {}", script.display()),
            model: "local".into(),
        };
        let vectors = call_provider(&provider, &["sample text".into()])
            .await
            .unwrap();
        assert_eq!(vectors, vec![vec![1.0, 0.0]]);
    }

    #[tokio::test]
    async fn local_http_provider_caches_vectors_for_later_searches() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let server_calls = calls.clone();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            server_calls.fetch_add(1, Ordering::SeqCst);
            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            let (header_end, content_length) = loop {
                let count = socket.read(&mut chunk).await.unwrap();
                assert_ne!(count, 0);
                request.extend_from_slice(&chunk[..count]);
                if let Some(end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&request[..end]);
                    let length = header
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(str::trim)
                                .and_then(|value| value.parse::<usize>().ok())
                        })
                        .unwrap();
                    if request.len() >= end + 4 + length {
                        break (end + 4, length);
                    }
                }
            };
            let request_body: Value =
                serde_json::from_slice(&request[header_end..header_end + content_length]).unwrap();
            let count = request_body["input"].as_array().unwrap().len();
            let body = json!({
                "data": (0..count).map(|_| json!({"embedding": [1.0, 0.0]})).collect::<Vec<_>>()
            })
            .to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".semantica/test.jsonl");
        let provider = Provider::Url {
            url: format!("http://{address}/v1/embeddings"),
            model: "test".into(),
        };
        let texts = vec!["first".into(), "second".into()];
        let mut warnings = Vec::new();
        let first = cached_vectors(&provider, &texts, &path, &mut warnings).await;
        assert_eq!(first.len(), 2);
        server.await.unwrap();

        let second = cached_vectors(&provider, &texts, &path, &mut warnings).await;
        assert_eq!(second, first);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(warnings.is_empty());
    }

    #[tokio::test]
    async fn unavailable_local_provider_warns_and_keeps_cached_vectors() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.jsonl");
        let text = "cached text".to_owned();
        write_cache(&path, &HashMap::from([(cache_hash(&text), vec![0.5, 0.5])])).unwrap();
        let provider = Provider::Url {
            url: format!("http://{address}/v1/embeddings"),
            model: "test".into(),
        };
        let mut warnings = Vec::new();
        let vectors = cached_vectors(
            &provider,
            &[text.clone(), "new text".into()],
            &path,
            &mut warnings,
        )
        .await;

        assert_eq!(vectors.get(&cache_hash(&text)), Some(&vec![0.5, 0.5]));
        assert!(warnings[0].contains("providerUnavailable"));
    }
}
