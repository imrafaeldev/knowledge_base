//! Query expansion and BM25F-style scoring (port of `_expandir`, `_tfn`, `pontuar` in `busca.py`).

use super::corpus::{
    B, CENTRALITY, Corpus, Doc, EXACT_BONUS, EXPANSION_CORRECTION, EXPANSION_EXACT,
    EXPANSION_PREFIX, EXPANSION_SYNONYM, K1, Kind, tokens,
};
use kg_core::text;

/// A query term with the vocabulary terms it stands for and its inverse document frequency.
#[derive(Debug, Clone)]
pub(crate) struct QueryTerm {
    pub term: String,
    pub stem: String,
    /// `(vocabulary term, weight)` sorted by term.
    pub expansion: Vec<(String, f64)>,
    pub idf: f64,
}

/// A document that matches at least one term, before filters.
#[derive(Debug, Clone)]
pub(crate) struct Scored {
    /// Index in `Corpus::docs`.
    pub doc: usize,
    pub coverage: usize,
    /// Indices of the covered query terms.
    pub covered: Vec<usize>,
    pub score: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct Scoring {
    pub terms: Vec<QueryTerm>,
    pub candidates: Vec<Scored>,
}

/// Rounds half up to four decimals (`arredondar`).
pub(crate) fn round4(x: f64) -> f64 {
    (x * 10000.0 + 0.5).floor() / 10000.0
}

/// Restricted Damerau–Levenshtein distance, `limit + 1` when it exceeds the limit.
pub(crate) fn distance(a: &[u8], b: &[u8], limit: usize) -> usize {
    let (la, lb) = (a.len(), b.len());
    if la.abs_diff(lb) > limit {
        return limit + 1;
    }
    let mut prev2: Option<Vec<usize>> = None;
    let mut prev: Vec<usize> = (0..=lb).collect();
    for i in 1..=la {
        let mut cur = vec![0usize; lb + 1];
        cur[0] = i;
        let mut least = i;
        for j in 1..=lb {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if let Some(p2) = &prev2
                && i > 1
                && j > 1
                && a[i - 1] == b[j - 2]
                && a[i - 2] == b[j - 1]
            {
                v = v.min(p2[j - 2] + 1);
            }
            cur[j] = v;
            least = least.min(v);
        }
        if least > limit {
            return limit + 1;
        }
        prev2 = Some(prev);
        prev = cur;
    }
    if prev[lb] <= limit {
        prev[lb]
    } else {
        limit + 1
    }
}

/// Vocabulary terms a query stem stands for, with their weights: exact, synonym, prefix, typo.
pub(crate) fn expand(corpus: &Corpus, q: &str) -> Vec<(String, f64)> {
    let vocab = &corpus.vocab;
    let mut exp: std::collections::BTreeMap<String, f64> = Default::default();
    let mut put = |t: &str, w: f64| {
        let e = exp.entry(t.to_string()).or_insert(0.0);
        if w > *e {
            *e = w;
        }
    };
    let i = vocab.partition_point(|t| t.as_str() < q);
    if i < vocab.len() && vocab[i] == q {
        put(q, EXPANSION_EXACT);
    }
    for s in corpus.synonyms.get(q).into_iter().flatten() {
        if vocab.binary_search(s).is_ok() {
            put(s, EXPANSION_SYNONYM);
        }
    }
    if q.len() >= 3 {
        let mut j = i;
        while j < vocab.len() && vocab[j].starts_with(q) {
            if vocab[j] != q {
                put(&vocab[j], EXPANSION_PREFIX);
            }
            j += 1;
        }
    }
    if q.len() >= 4 {
        let k = if q.len() <= 7 { 1 } else { 2 };
        let first = &q[..1];
        let mut j = vocab.partition_point(|t| t.as_str() < first);
        while j < vocab.len() && vocab[j].starts_with(first) {
            let t = &vocab[j];
            if t != q
                && t.len().abs_diff(q.len()) <= k
                && distance(q.as_bytes(), t.as_bytes(), k) <= k
            {
                put(t, EXPANSION_CORRECTION);
            }
            j += 1;
        }
    }
    exp.into_iter().collect()
}

/// Weighted, length-normalized term frequency of an expansion in a document.
pub(crate) fn tfn(corpus: &Corpus, doc: &Doc, expansion: &[(String, f64)]) -> f64 {
    let weights = doc.kind.weights();
    let mut total = 0.0;
    for (field, weight) in weights.iter().enumerate() {
        let counts = &doc.counts[field];
        if counts.map.is_empty() {
            continue;
        }
        let mut tf = 0.0;
        for (t, w) in expansion {
            if let Some(n) = counts.map.get(t) {
                tf += w * f64::from(*n);
            }
        }
        if tf > 0.0 {
            let mean = corpus.mean(doc.kind, field);
            total += weight * tf / (1.0 - B + B * f64::from(counts.total) / mean);
        }
    }
    total
}

pub(crate) fn saturate(idf: f64, tfn: f64) -> f64 {
    idf * tfn * (K1 + 1.0) / (tfn + K1)
}

pub(crate) fn idf(docs: usize, df: usize) -> f64 {
    (1.0 + (docs as f64 - df as f64 + 0.5) / (df as f64 + 0.5)).ln()
}

/// The terms of the query (normalized, one per stem) with their expansion.
pub(crate) fn prepare(corpus: &Corpus, query: &str) -> Vec<QueryTerm> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for term in tokens(query) {
        let stem = text::radical(&term);
        if !seen.insert(stem.clone()) {
            continue;
        }
        let expansion = expand(corpus, &stem);
        out.push(QueryTerm {
            term,
            stem,
            expansion,
            idf: 0.0,
        });
    }
    out
}

/// Every document that matches at least one term; with a blank query, every document at 0.
pub(crate) fn score(corpus: &Corpus, query: &str) -> Scoring {
    let mut terms = prepare(corpus, query);
    let docs = &corpus.docs;
    if terms.is_empty() {
        let candidates = if query.trim().is_empty() {
            (0..docs.len())
                .map(|doc| Scored {
                    doc,
                    coverage: 0,
                    covered: Vec::new(),
                    score: 0.0,
                })
                .collect()
        } else {
            Vec::new()
        };
        return Scoring { terms, candidates };
    }
    let mut rows: Vec<Vec<f64>> = Vec::with_capacity(terms.len());
    for q in terms.iter_mut() {
        let row: Vec<f64> = docs
            .iter()
            .map(|d| {
                if q.expansion.is_empty() {
                    0.0
                } else {
                    tfn(corpus, d, &q.expansion)
                }
            })
            .collect();
        let df = row.iter().filter(|v| **v > 0.0).count();
        q.idf = idf(docs.len(), df);
        rows.push(row);
    }
    let target: Vec<&str> = terms.iter().map(|q| q.stem.as_str()).collect();
    let mut candidates = Vec::new();
    for (i, d) in docs.iter().enumerate() {
        let covered: Vec<usize> = (0..terms.len()).filter(|j| rows[*j][i] > 0.0).collect();
        if covered.is_empty() {
            continue;
        }
        let mut s = 0.0;
        for j in &covered {
            s += saturate(terms[*j].idf, rows[*j][i]);
        }
        if d.exact
            .iter()
            .any(|e| e.iter().map(String::as_str).eq(target.iter().copied()))
        {
            s *= EXACT_BONUS;
        }
        if d.kind == Kind::Node {
            s *= 1.0 + CENTRALITY * (1.0 + d.degree as f64).ln();
        }
        candidates.push(Scored {
            doc: i,
            coverage: covered.len(),
            covered,
            score: round4(s),
        });
    }
    Scoring { terms, candidates }
}
