//! Highlighted snippets (port of `_trecho`, `_montar_trecho`, `_cortar` in `busca.py`).
//!
//! Positions are code points of the original text, so accents and emoji survive; the stem of each
//! word of the original text is compared to the stems the query expanded to.

use std::collections::HashSet;

use kg_core::text;

use super::corpus::{Doc, SNIPPET_BEFORE, SNIPPET_LEN};
use super::ranking::QueryTerm;

/// A character that belongs to a term: it normalizes to ASCII letters and digits only.
fn is_word(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric();
    }
    let n = text::normalize(&c.to_string());
    !n.is_empty() && n.chars().all(|x| x.is_ascii_alphanumeric())
}

/// Collapses ASCII whitespace runs into one space and trims spaces.
fn squash(value: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(value.len());
    let mut space = false;
    for c in value.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c' | '\x0b') {
            space = true;
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(c);
        }
    }
    if space {
        out.push(' ');
    }
    let start = out.iter().position(|c| *c != ' ').unwrap_or(out.len());
    let end = out.iter().rposition(|c| *c != ' ').map_or(start, |p| p + 1);
    out[start..end].to_vec()
}

/// `(start, end, stem)` of each word and the word-character flags.
fn words(chars: &[char]) -> (Vec<(usize, usize, String)>, Vec<bool>) {
    let marks: Vec<bool> = chars.iter().map(|c| is_word(*c)).collect();
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for i in 0..=marks.len() {
        let on = marks.get(i).copied().unwrap_or(false);
        match (on, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                let word: String = chars[s..i].iter().collect();
                out.push((s, i, text::radical(&text::normalize(&word))));
                start = None;
            }
            _ => {}
        }
    }
    (out, marks)
}

fn cut(len: usize, target: usize, marks: &[bool]) -> (usize, usize) {
    if len <= SNIPPET_LEN {
        return (0, len);
    }
    let mut start = target.saturating_sub(SNIPPET_BEFORE);
    while 0 < start && start < len && marks[start - 1] && marks[start] {
        start += 1;
    }
    while 0 < start && start < target && !marks[start] {
        start += 1;
    }
    let mut end = len.min(start + SNIPPET_LEN);
    while start < end && end < len && marks[end - 1] && marks[end] {
        end -= 1;
    }
    (start, end)
}

/// The text cut around the first match with each matching word wrapped in `«»`.
pub(crate) fn build(value: &str, targets: &HashSet<&str>) -> String {
    let chars = squash(value);
    let (words, marks) = words(&chars);
    let matched: Vec<(usize, usize)> = words
        .iter()
        .filter(|(_, _, stem)| targets.contains(stem.as_str()))
        .map(|(a, b, _)| (*a, *b))
        .collect();
    let (start, end) = cut(chars.len(), matched.first().map_or(0, |m| m.0), &marks);
    let mut out = String::new();
    let mut pos = start;
    for (a, b) in matched {
        if a < start || b > end {
            continue;
        }
        out.extend(&chars[pos..a]);
        out.push('«');
        out.extend(&chars[a..b]);
        out.push('»');
        pos = b;
    }
    out.extend(&chars[pos..end]);
    let body = out.trim_matches(' ');
    format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        body,
        if end < chars.len() { "…" } else { "" }
    )
}

/// Snippet and field of a document for the query: the field matching the most terms wins, the
/// preference order breaking ties; without a match, the default field unhighlighted.
pub(crate) fn of(doc: &Doc, terms: &[QueryTerm]) -> (String, usize) {
    let mut best: Option<usize> = None;
    let mut best_n = 0;
    for &field in doc.kind.snippet_order() {
        let counts = &doc.counts[field].map;
        let n = terms
            .iter()
            .filter(|q| q.expansion.iter().any(|(t, _)| counts.contains_key(t)))
            .count();
        if n > best_n {
            best = Some(field);
            best_n = n;
        }
    }
    let Some(field) = best else {
        let field = doc.kind.default_snippet();
        return (build(&doc.texts[field], &HashSet::new()), field);
    };
    let targets: HashSet<&str> = terms
        .iter()
        .flat_map(|q| q.expansion.iter().map(|(t, _)| t.as_str()))
        .collect();
    (build(&doc.texts[field], &targets), field)
}
