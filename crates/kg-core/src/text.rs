//! Text normalization shared by ids, tags, aliases and search.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// NFKD without combining marks, lowercased (same as the legacy `normalizar`).
pub fn normalize(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

/// Singular form used by the legacy relation verb matcher and semantic indexing.
pub fn radical(term: &str) -> String {
    const RULES: [(&str, &str, usize); 10] = [
        ("coes", "cao", 5),
        ("oes", "ao", 5),
        ("aes", "ao", 5),
        ("ais", "al", 5),
        ("eis", "el", 5),
        ("ies", "y", 5),
        ("gens", "gem", 5),
        ("ores", "or", 5),
        ("ares", "ar", 5),
        ("sses", "ss", 5),
    ];
    if term.len() < 4 {
        return term.to_owned();
    }
    for (suffix, replacement, minimum) in RULES {
        if let Some(base) = term.strip_suffix(suffix) {
            return if term.len() >= minimum {
                format!("{base}{replacement}")
            } else {
                term.to_owned()
            };
        }
    }
    if term.ends_with('s')
        && !term.ends_with("ss")
        && !term.ends_with("us")
        && !term.ends_with("is")
    {
        term[..term.len() - 1].to_owned()
    } else {
        term.to_owned()
    }
}

/// Kebab-case ASCII slug: `"Revisão de Fontes!"` → `"revisao-de-fontes"`.
pub fn slugify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut dash = false;
    for c in normalize(text).chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else {
            dash = true;
        }
    }
    out
}

/// Comparison key for aliases and titles: normalized, inner whitespace collapsed.
pub fn key(text: &str) -> String {
    normalize(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Collapses runs of whitespace into one space and trims.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tags: slugified, unique, order preserved.
pub fn tags<I, S>(values: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut seen = Vec::new();
    for v in values {
        let t = slugify(v.as_ref());
        if !t.is_empty() && !seen.contains(&t) {
            seen.push(t);
        }
    }
    seen
}

/// Tag that ties an item to a task: `task-<slug>`.
pub fn task_tag(task: &str) -> Option<String> {
    let base = slugify(task);
    let base = base
        .strip_prefix("task-")
        .or_else(|| base.strip_prefix("tarefa-"))
        .unwrap_or(&base);
    (!base.is_empty()).then(|| format!("task-{base}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slugify("Revisão de Fontes!"), "revisao-de-fontes");
        assert_eq!(slugify("  --A_b  c-- "), "a-b-c");
        assert_eq!(normalize("Ação"), "acao");
        assert_eq!(radical("publicados"), "publicado");
        assert_eq!(radical(&normalize("lançamentos")), "lancamento");
        assert_eq!(tags(["Foo Bar", "foo-bar", "x"]), vec!["foo-bar", "x"]);
        assert_eq!(task_tag("Task ABC").as_deref(), Some("task-abc"));
        assert_eq!(key("  Olá   Mundo "), "ola mundo");
    }
}
