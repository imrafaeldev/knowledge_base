//! Lexical support of the extractors: comment/string masking, offset → line, call arguments and file
//! listing. Port of the legacy `extracao/_lexico.py`.
//!
//! The mask replaces comment contents with spaces and text literal contents with `x`, keeping the
//! length (in bytes) and the line breaks. Regular expressions then look for structure (calls,
//! braces) in the masked text without tripping over a `{` inside a string, and a literal's value is
//! read from the original text at the same offset. Offsets are byte offsets in both texts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use regex::Regex;

/// Original text, masked text and offset → line (1-based) conversion.
#[derive(Debug)]
pub struct Scanned {
    pub text: String,
    pub mask: String,
    starts: Vec<usize>,
    lines: Vec<String>,
}

impl Scanned {
    pub fn new(text: String, mask: String) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let lines = split_lines(&text);
        Self {
            text,
            mask,
            starts,
            lines,
        }
    }

    pub fn go(text: String) -> Self {
        let mask = mask_go(&text);
        Self::new(text, mask)
    }

    pub fn sql(text: String) -> Self {
        let mask = mask_sql(&text);
        Self::new(text, mask)
    }

    /// Line (1-based) of a byte offset, counting `\n` only (the legacy behaviour).
    pub fn line(&self, pos: usize) -> u32 {
        self.starts.partition_point(|&start| start <= pos) as u32
    }

    /// Byte offset where the line containing `pos` starts.
    pub fn line_start(&self, pos: usize) -> usize {
        self.starts[(self.line(pos) as usize).saturating_sub(1)]
    }

    /// The line trimmed and cut at `max` characters (with an ellipsis).
    pub fn snippet(&self, line: u32, max: usize) -> String {
        let text = match line {
            0 => "",
            n => self.lines.get(n as usize - 1).map_or("", |l| l.trim()),
        };
        if text.chars().count() <= max {
            text.to_string()
        } else {
            let mut cut: String = text.chars().take(max - 1).collect();
            cut.push('…');
            cut
        }
    }
}

/// Text as Python's universal newlines read it: `\r\n` and lone `\r` become `\n`.
pub fn normalize_newlines(raw: &str) -> String {
    if !raw.contains('\r') {
        return raw.to_string();
    }
    raw.replace("\r\n", "\n").replace('\r', "\n")
}

/// Decodes bytes as UTF-8 replacing invalid sequences and normalizes the line breaks.
pub fn decode(bytes: &[u8]) -> String {
    normalize_newlines(&String::from_utf8_lossy(bytes))
}

/// Python's `str.splitlines()` over text without `\r`.
pub fn split_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        if matches!(
            c,
            '\n' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}'
                | '\u{2029}'
        ) {
            lines.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn blank(out: &mut Vec<u8>, segment: &[u8], fill: u8) {
    out.extend(segment.iter().map(|&b| if b == b'\n' { b } else { fill }));
}

fn find_from(bytes: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > bytes.len() {
        return None;
    }
    bytes[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

fn find_byte(bytes: &[u8], needle: u8, from: usize) -> Option<usize> {
    bytes
        .get(from..)?
        .iter()
        .position(|&b| b == needle)
        .map(|p| p + from)
}

fn into_string(out: Vec<u8>) -> String {
    // Masked regions start and end at ASCII delimiters and are replaced byte by byte with ASCII,
    // so the output is always valid UTF-8; the lossy fallback only guards the invariant.
    String::from_utf8(out)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// End of a quoted body (`"` or `'`): escapes pair up and a line break ends the body.
fn quoted_body_end(b: &[u8], from: usize, quote: u8) -> usize {
    let mut i = from;
    while i < b.len() {
        let c = b[i];
        if c == b'\\' && i + 1 < b.len() && b[i + 1] != b'\n' {
            i += 2;
        } else if c != quote && c != b'\\' && c != b'\n' {
            i += 1;
        } else {
            break;
        }
    }
    i.min(b.len())
}

/// Masks Go comments (spaces) and text literals (`x`), keeping delimiters, size and line breaks.
pub fn mask_go(text: &str) -> String {
    let b = text.as_bytes();
    let n = b.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    loop {
        let mut j = i;
        let start = loop {
            if j >= n {
                break None;
            }
            match b[j] {
                b'/' if j + 1 < n && (b[j + 1] == b'/' || b[j + 1] == b'*') => break Some(j),
                b'"' | b'`' | b'\'' => break Some(j),
                _ => j += 1,
            }
        };
        let Some(ini) = start else {
            out.extend_from_slice(&b[i..]);
            return into_string(out);
        };
        out.extend_from_slice(&b[i..ini]);
        let end = match b[ini] {
            b'/' if b[ini + 1] == b'/' => {
                let end = find_byte(b, b'\n', ini).unwrap_or(n);
                blank(&mut out, &b[ini..end], b' ');
                end
            }
            b'/' => {
                let end = find_from(b, b"*/", ini + 2).map_or(n, |p| p + 2);
                blank(&mut out, &b[ini..end], b' ');
                end
            }
            b'`' => {
                let close = find_byte(b, b'`', ini + 1);
                let end = close.map_or(n, |p| p + 1);
                literal(&mut out, b, ini, end, 1, close.is_some());
                end
            }
            quote => {
                let body = quoted_body_end(b, ini + 1, quote);
                let closed = body < n && b[body] == quote;
                let end = if closed { body + 1 } else { body };
                literal(&mut out, b, ini, end, 1, closed);
                end
            }
        };
        i = end;
    }
}

/// Delimiters kept, content (except line breaks) replaced by `x`.
fn literal(out: &mut Vec<u8>, b: &[u8], ini: usize, end: usize, open: usize, closed: bool) {
    literal_n(out, b, ini, end, open, open, closed);
}

fn literal_n(
    out: &mut Vec<u8>,
    b: &[u8],
    ini: usize,
    end: usize,
    open: usize,
    close: usize,
    closed: bool,
) {
    let content_end = if closed { end - close } else { end };
    out.extend_from_slice(&b[ini..ini + open]);
    blank(out, &b[ini + open..content_end], b'x');
    out.extend_from_slice(&b[content_end..end]);
}

/// `$tag$` opening at `pos` (`$` letters/underscores `$`), if any.
fn dollar_tag(b: &[u8], pos: usize) -> Option<usize> {
    let mut j = pos + 1;
    while j < b.len() && (b[j].is_ascii_alphabetic() || b[j] == b'_') {
        j += 1;
    }
    (j < b.len() && b[j] == b'$').then_some(j + 1)
}

/// Masks SQL comments (`--`, `/* */`), `'text'` (with `''`) and `$tag$ … $tag$` bodies.
pub fn mask_sql(text: &str) -> String {
    let b = text.as_bytes();
    let n = b.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    loop {
        let mut j = i;
        let start = loop {
            if j >= n {
                break None;
            }
            match b[j] {
                b'-' if j + 1 < n && b[j + 1] == b'-' => break Some(j),
                b'/' if j + 1 < n && b[j + 1] == b'*' => break Some(j),
                b'\'' => break Some(j),
                b'$' if dollar_tag(b, j).is_some() => break Some(j),
                _ => j += 1,
            }
        };
        let Some(ini) = start else {
            out.extend_from_slice(&b[i..]);
            return into_string(out);
        };
        out.extend_from_slice(&b[i..ini]);
        let end = match b[ini] {
            b'-' => {
                let end = find_byte(b, b'\n', ini).unwrap_or(n);
                blank(&mut out, &b[ini..end], b' ');
                end
            }
            b'/' => {
                let end = find_from(b, b"*/", ini + 2).map_or(n, |p| p + 2);
                blank(&mut out, &b[ini..end], b' ');
                end
            }
            b'\'' => {
                let mut k = ini + 1;
                let close = loop {
                    match find_byte(b, b'\'', k) {
                        Some(p) if p + 1 < n && b[p + 1] == b'\'' => k = p + 2,
                        other => break other,
                    }
                };
                let end = close.map_or(n, |p| p + 1);
                literal(&mut out, b, ini, end, 1, close.is_some());
                end
            }
            _ => {
                let tag_end = dollar_tag(b, ini).expect("checked while scanning");
                let tag = &b[ini..tag_end];
                let close = find_from(b, tag, tag_end);
                let end = close.map_or(n, |p| p + tag.len());
                literal_n(&mut out, b, ini, end, tag.len(), tag.len(), close.is_some());
                end
            }
        };
        i = end;
    }
}

// ------------------------------------------------------------------ literals and arguments

pub fn skip_spaces(m: &str, mut i: usize) -> usize {
    let b = m.as_bytes();
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    i
}

/// A Go text literal starting at `pos` (after spaces): `(value, start, end)`.
pub fn literal_at(scanned: &Scanned, pos: usize) -> Option<(String, usize, usize)> {
    let m = scanned.mask.as_bytes();
    let i = skip_spaces(&scanned.mask, pos);
    if i >= m.len() || !matches!(m[i], b'"' | b'`') {
        return None;
    }
    let end = find_byte(m, m[i], i + 1)?;
    let mut value = scanned.text.get(i + 1..end)?.to_string();
    if m[i] == b'"' {
        value = value.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    Some((value, i, end + 1))
}

/// Splits the arguments of a call whose `(` ends at `pos`: `([(start, end)], end of the call)`.
pub fn arguments(m: &str, pos: usize) -> (Vec<(usize, usize)>, usize) {
    let b = m.as_bytes();
    let mut args = Vec::new();
    let (mut depth, mut start, mut i) = (0usize, pos, pos);
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                if depth == 0 {
                    if !m[start..i].trim().is_empty() {
                        args.push((start, i));
                    }
                    return (args, i + 1);
                }
                depth -= 1;
            }
            b',' if depth == 0 => {
                args.push((start, i));
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    (args, b.len())
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

/// Identifier byte; bytes of non-ASCII characters count as letters.
fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

/// Segments of the chain ending at the `.` at `pos` (`r.With(x).Post` → `["r", "With()"]`).
pub fn chain_before(m: &str, pos: usize) -> Vec<String> {
    let b = m.as_bytes();
    let mut segs = Vec::new();
    let mut i = pos as isize;
    loop {
        let mut j = i - 1;
        while j >= 0 && is_space(b[j as usize]) {
            j -= 1;
        }
        let mut call = false;
        if j >= 0 && b[j as usize] == b')' {
            let mut depth = 0;
            while j >= 0 {
                match b[j as usize] {
                    b')' => depth += 1,
                    b'(' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j -= 1;
            }
            j -= 1;
            call = true;
        }
        let mut k = j;
        while k >= 0 && is_ident(b[k as usize]) {
            k -= 1;
        }
        let name = if j >= 0 {
            m.get((k + 1) as usize..(j + 1) as usize).unwrap_or("")
        } else {
            ""
        };
        segs.push(format!("{name}{}", if call { "()" } else { "" }));
        i = k + 1;
        j = i - 1;
        while j >= 0 && is_space(b[j as usize]) {
            j -= 1;
        }
        if !name.is_empty() && j >= 0 && b[j as usize] == b'.' {
            i = j;
            continue;
        }
        break;
    }
    segs.reverse();
    segs
}

// ------------------------------------------------------------------ files and patterns

fn glob_regex(pattern: &str) -> Regex {
    let mut parts = String::new();
    let mut rest = pattern;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("**/") {
            parts.push_str("(?:.*/)?");
            rest = r;
        } else if let Some(r) = rest.strip_prefix("**") {
            parts.push_str(".*");
            rest = r;
        } else {
            let c = rest.chars().next().expect("not empty");
            match c {
                '*' => parts.push_str("[^/]*"),
                '?' => parts.push_str("[^/]"),
                other => parts.push_str(&regex::escape(&other.to_string())),
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    Regex::new(&format!("^(?:{parts})$")).expect("an escaped glob is a valid regex")
}

static GLOBS: LazyLock<Mutex<HashMap<String, Regex>>> = LazyLock::new(Default::default);

fn with_glob<T>(pattern: &str, f: impl FnOnce(&Regex) -> T) -> T {
    let mut cache = GLOBS.lock().unwrap_or_else(|e| e.into_inner());
    let rx = cache
        .entry(pattern.to_string())
        .or_insert_with(|| glob_regex(pattern));
    f(rx)
}

/// Glob over the whole text (`*` does not cross `/`, `**` does), as in `ignoreRoutes`.
pub fn matches_whole(text: &str, pattern: &str) -> bool {
    with_glob(pattern, |rx| rx.is_match(text))
}

/// `dir/` matches a directory (by name, or by path when it has a `/`); without `/` it matches the
/// file name; with `/`, the whole relative path (`**/` = any depth).
pub fn matches(relative: &str, pattern: &str) -> bool {
    let trimmed = pattern.trim_end_matches('/');
    let parts: Vec<&str> = relative.split('/').collect();
    with_glob(trimmed, |rx| {
        if pattern.ends_with('/') {
            let with_slash = trimmed.contains('/');
            return (1..parts.len()).any(|n| {
                let target = if with_slash {
                    parts[..n].join("/")
                } else {
                    parts[n - 1].to_string()
                };
                rx.is_match(&target)
            });
        }
        if !pattern.contains('/') {
            return rx.is_match(parts[parts.len() - 1]);
        }
        rx.is_match(relative)
    })
}

/// Repository files (relative POSIX paths, sorted) with one of the extensions and not ignored.
/// Directories are not followed through symbolic links, and a linked file counts only when it
/// resolves inside the repository.
pub fn list_files(
    repo_dir: &Path,
    extensions: &[&str],
    ignore: &[String],
    include: Option<&[String]>,
) -> Vec<String> {
    let canonical_root = repo_dir.canonicalize().ok();
    let ignored_dirs: Vec<&String> = ignore.iter().filter(|p| p.ends_with('/')).collect();
    let mut found = Vec::new();
    let mut pending: Vec<(PathBuf, String)> = vec![(repo_dir.to_path_buf(), String::new())];
    while let Some((dir, rel_dir)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if file_type.is_dir() {
                let probe = format!("{rel_dir}{name}/x");
                if !ignored_dirs.iter().any(|p| matches(&probe, p)) {
                    pending.push((entry.path(), format!("{rel_dir}{name}/")));
                }
                continue;
            }
            let regular = if file_type.is_symlink() {
                // never read through a link that leaves the repository
                match (entry.path().canonicalize(), &canonical_root) {
                    (Ok(target), Some(root)) => target.is_file() && target.starts_with(root),
                    _ => false,
                }
            } else {
                file_type.is_file()
            };
            if !regular || !extensions.iter().any(|e| name.ends_with(e)) {
                continue;
            }
            let rel = format!("{rel_dir}{name}");
            if ignore.iter().any(|p| matches(&rel, p)) {
                continue;
            }
            if include.is_some_and(|inc| !inc.iter().any(|p| matches(&rel, p))) {
                continue;
            }
            found.push(rel);
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_is_linear_with_open_comment() {
        let text = format!("/*{}{}{}", "a\n".repeat(50_000), "'".repeat(5000), "\"".repeat(5000));
        let started = std::time::Instant::now();
        assert_eq!(mask_go(&text).len(), text.len());
        assert_eq!(mask_sql(&text).len(), text.len());
        assert!(started.elapsed().as_secs() < 2);
        assert_eq!(mask_sql("'a'' b' x"), "'xxxxx' x");
        assert_eq!(mask_go("x := \"a{\" /* {"), "x := \"xx\"     ");
    }

    #[test]
    fn mask_keeps_byte_length_with_multibyte_text() {
        let text = "// ação\nx := \"olá {\" + `ç`\n";
        let mask = mask_go(text);
        assert_eq!(mask.len(), text.len());
        assert!(!mask.contains('{'));
        assert_eq!(mask.matches('\n').count(), 2);
    }

    #[test]
    fn sql_masks_dollar_quoting_and_comments() {
        let text = "SELECT $$ a;b $$; -- c\nSELECT $fn$ x $fn$;";
        let mask = mask_sql(text);
        assert_eq!(mask.len(), text.len());
        assert!(mask.starts_with("SELECT $$xxxxxxx$$;"));
        assert!(mask.contains("\n"));
        assert!(!mask.contains("-- c"));
    }

    #[test]
    fn line_numbers_and_snippets() {
        let scanned = Scanned::go("a\n  bb  \nc".into());
        assert_eq!(scanned.line(0), 1);
        assert_eq!(scanned.line(2), 2);
        assert_eq!(scanned.line(9), 3);
        assert_eq!(scanned.snippet(2, 120), "bb");
        assert_eq!(scanned.snippet(9, 120), "");
        let long = Scanned::go("x".repeat(200));
        assert_eq!(long.snippet(1, 120).chars().count(), 120);
    }

    #[test]
    fn split_lines_matches_python() {
        assert_eq!(split_lines("a\n\n"), vec!["a", ""]);
        assert_eq!(split_lines("a\u{c}b\n"), vec!["a", "b"]);
        assert!(split_lines("").is_empty());
        assert_eq!(normalize_newlines("a\r\nb\rc"), "a\nb\nc");
    }

    #[test]
    fn arguments_and_chains() {
        let (args, end) = arguments("(a, f(b, c), [d, e])x", 1);
        assert_eq!(args, vec![(1, 2), (3, 11), (12, 20)]);
        assert_eq!(end, 21);
        let m = "r.With(auth).Get(";
        assert_eq!(chain_before(m, 12), vec!["r", "With()"]);
        assert_eq!(chain_before("a.b.c(", 3), vec!["a", "b"]);
    }

    #[test]
    fn glob_matching() {
        assert!(matches("vendor/x/a.go", "vendor/"));
        assert!(matches("a/vendor/x.go", "vendor/"));
        assert!(!matches("a/avendor/x.go", "vendor/"));
        assert!(matches("a/b_test.go", "*_test.go"));
        assert!(matches("a/b/.hidden/x.go", ".*/"));
        assert!(matches("migrations/001.sql", "**/migrations/**/*.sql"));
        assert!(matches_whole("/health/live", "/health/*"));
        assert!(!matches_whole("/health/live/x", "/health/*"));
        assert!(matches_whole("/a/b/c", "/a/**"));
    }

    #[test]
    fn listing_does_not_follow_links_out_of_the_repository() {
        let repo = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join("src")).unwrap();
        std::fs::write(repo.path().join("src/a.go"), "package a").unwrap();
        std::fs::write(outside.path().join("secret.go"), "package s").unwrap();
        std::fs::create_dir_all(outside.path().join("dir")).unwrap();
        std::fs::write(outside.path().join("dir/b.go"), "package b").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(outside.path().join("secret.go"), repo.path().join("src/link.go")).unwrap();
            symlink(outside.path().join("dir"), repo.path().join("linkdir")).unwrap();
            symlink(repo.path().join("src/a.go"), repo.path().join("src/inside.go")).unwrap();
        }
        let files = list_files(repo.path(), &[".go"], &[], None);
        assert!(files.contains(&"src/a.go".to_string()));
        #[cfg(unix)]
        {
            assert!(files.contains(&"src/inside.go".to_string()));
            assert!(!files.iter().any(|f| f.contains("link.go") || f.contains("linkdir")));
        }
    }
}
