//! Unified diff of two texts (the format of `difflib.unified_diff`, three lines of context).

const CONTEXT: usize = 3;
/// Beyond this many cells the line-level alignment is skipped and the whole text is shown as replaced.
const MAX_CELLS: usize = 4_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Equal,
    Delete,
    Insert,
}

fn split_keeping_ends(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// Alignment as a sequence of operations over the lines of both texts (longest common subsequence).
fn align(a: &[&str], b: &[&str]) -> Vec<Op> {
    let (n, m) = (a.len(), b.len());
    if n * m > MAX_CELLS {
        return std::iter::repeat_n(Op::Delete, n)
            .chain(std::iter::repeat_n(Op::Insert, m))
            .collect();
    }
    let mut table = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[at(i, j)] = if a[i] == b[j] {
                table[at(i + 1, j + 1)] + 1
            } else {
                table[at(i + 1, j)].max(table[at(i, j + 1)])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut ops = Vec::with_capacity(n + m);
    while i < n && j < m {
        if a[i] == b[j] {
            ops.push(Op::Equal);
            i += 1;
            j += 1;
        } else if table[at(i + 1, j)] >= table[at(i, j + 1)] {
            ops.push(Op::Delete);
            i += 1;
        } else {
            ops.push(Op::Insert);
            j += 1;
        }
    }
    ops.extend(std::iter::repeat_n(Op::Delete, n - i));
    ops.extend(std::iter::repeat_n(Op::Insert, m - j));
    ops
}

fn format_range(start: usize, length: usize) -> String {
    // difflib reports the line before the range when it is empty, and omits ",1" for one line
    let beginning = start + 1;
    match length {
        1 => beginning.to_string(),
        0 => format!("{},0", beginning - 1),
        _ => format!("{beginning},{length}"),
    }
}

/// `--- from` / `+++ to` and the hunks; empty when the texts are equal.
pub fn unified(from_text: &str, to_text: &str, from_name: &str, to_name: &str) -> String {
    let a = split_keeping_ends(from_text);
    let b = split_keeping_ends(to_text);
    let ops = align(&a, &b);
    if ops.iter().all(|op| *op == Op::Equal) {
        return String::new();
    }
    // position of each operation in both texts
    let mut cursor = Vec::with_capacity(ops.len());
    let (mut i, mut j) = (0, 0);
    for op in &ops {
        cursor.push((i, j));
        match op {
            Op::Equal => {
                i += 1;
                j += 1;
            }
            Op::Delete => i += 1,
            Op::Insert => j += 1,
        }
    }
    // groups of operations: changes plus their context, merged when the contexts touch
    let changes: Vec<usize> = (0..ops.len()).filter(|k| ops[*k] != Op::Equal).collect();
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for k in changes {
        let start = k.saturating_sub(CONTEXT);
        let end = (k + CONTEXT + 1).min(ops.len());
        match groups.last_mut() {
            Some(last) if start <= last.1 => last.1 = end,
            _ => groups.push((start, end)),
        }
    }
    let mut out = format!("--- {from_name}\n+++ {to_name}\n");
    for (start, end) in groups {
        let (a_start, b_start) = cursor[start];
        let a_len = ops[start..end].iter().filter(|o| **o != Op::Insert).count();
        let b_len = ops[start..end].iter().filter(|o| **o != Op::Delete).count();
        out.push_str(&format!(
            "@@ -{} +{} @@\n",
            format_range(a_start, a_len),
            format_range(b_start, b_len)
        ));
        for k in start..end {
            let (ai, bi) = cursor[k];
            let (mark, line) = match ops[k] {
                Op::Equal => (' ', a[ai]),
                Op::Delete => ('-', a[ai]),
                Op::Insert => ('+', b[bi]),
            };
            out.push(mark);
            out.push_str(line);
            if !line.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::unified;

    #[test]
    fn creation_is_all_additions() {
        let d = unified("", "a\nb\n", "atual/x", "novo/x");
        assert_eq!(d, "--- atual/x\n+++ novo/x\n@@ -0,0 +1,2 @@\n+a\n+b\n");
    }

    #[test]
    fn change_keeps_three_lines_of_context() {
        let from = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let to = "1\n2\n3\n4\nX\n6\n7\n8\n9\n";
        let d = unified(from, to, "a", "b");
        assert_eq!(
            d,
            "--- a\n+++ b\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+X\n 6\n 7\n 8\n"
        );
        assert_eq!(unified(from, from, "a", "b"), "");
    }
}
