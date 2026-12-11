//! Structural comparison of two stored canvas revisions.
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};

fn words(a: &str, b: &str) -> Vec<Value> {
    let a: Vec<_> = a.split_whitespace().collect();
    let b: Vec<_> = b.split_whitespace().collect();
    let mut positions: HashMap<&str, Vec<usize>> = HashMap::new();
    for (j, word) in b.iter().enumerate() {
        positions.entry(word).or_default().push(j);
    }
    let mut ranges = vec![(0, a.len(), 0, b.len())];
    let mut matches = Vec::new();
    while let Some((alo, ahi, blo, bhi)) = ranges.pop() {
        let (mut bi, mut bj, mut size) = (alo, blo, 0);
        let mut previous = HashMap::new();
        #[allow(clippy::needless_range_loop)]
        for i in alo..ahi {
            let mut next = HashMap::new();
            if let Some(js) = positions.get(a[i]) {
                for &j in js.iter().filter(|&&j| j >= blo && j < bhi) {
                    let n = previous.get(&j.wrapping_sub(1)).copied().unwrap_or(0) + 1;
                    next.insert(j, n);
                    if n > size {
                        bi = i + 1 - n;
                        bj = j + 1 - n;
                        size = n;
                    }
                }
            }
            previous = next;
        }
        if size > 0 {
            matches.push((bi, bj, size));
            if alo < bi && blo < bj {
                ranges.push((alo, bi, blo, bj));
            }
            if bi + size < ahi && bj + size < bhi {
                ranges.push((bi + size, ahi, bj + size, bhi));
            }
        }
    }
    matches.sort_unstable();
    matches.push((a.len(), b.len(), 0));
    let (mut i, mut j) = (0, 0);
    let mut result = Vec::new();
    for (x, y, n) in matches {
        if x > i {
            result.push(json!({"op":"-","texto":a[i..x].join(" ")}));
        }
        if y > j {
            result.push(json!({"op":"+","texto":b[j..y].join(" ")}));
        }
        i = x + n;
        j = y + n;
    }
    result
}

fn changed_fields(a: &Value, b: &Value, exclude: &[&str]) -> Vec<Value> {
    let keys: BTreeSet<_> = a
        .as_object()
        .into_iter()
        .flatten()
        .chain(b.as_object().into_iter().flatten())
        .map(|(k, _)| k.as_str())
        .filter(|k| !exclude.contains(k))
        .collect();
    keys.into_iter()
        .filter_map(|key| {
            let old = a.get(key).unwrap_or(&Value::Null);
            let new = b.get(key).unwrap_or(&Value::Null);
            if old == new {
                return None;
            }
            let mut result = json!({"campo":key,"de":old,"para":new});
            if let (Some(old), Some(new)) = (old.as_str(), new.as_str())
                && !old.trim().is_empty()
                && !new.trim().is_empty()
            {
                result["palavras"] = json!(words(old, new));
            }
            Some(result)
        })
        .collect()
}

fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn diff_items(before: &[Value], after: &[Value], sections: bool) -> Vec<Value> {
    let mut ids = Vec::new();
    for v in after.iter().chain(before) {
        if let Some(id) = v.get("id").and_then(Value::as_str)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    ids.into_iter()
        .map(|id| {
            let old = before.iter().position(|v| v["id"] == id);
            let new = after.iter().position(|v| v["id"] == id);
            let a = old.map(|i| &before[i]);
            let b = new.map(|i| &after[i]);
            let state = match (a, b) {
                (None, _) => "adicionado",
                (_, None) => "removido",
                (Some(a), Some(b)) if a != b => "alterado",
                _ => "igual",
            };
            let mut item = json!({"id":id,"estado":state});
            if let (Some(a), Some(b)) = (a, b) {
                if state == "alterado" {
                    item["campos"] = json!(changed_fields(
                        a,
                        b,
                        if sections { &["id", "blocos"] } else { &["id"] }
                    ));
                }
                if old != new && (!sections || state == "igual") {
                    item[if sections { "movida" } else { "movido" }] =
                        json!({"de":old.unwrap()+1,"para":new.unwrap()+1});
                }
            }
            let chosen = b.or(a).unwrap();
            if sections {
                item["titulo"] = chosen.get("titulo").cloned().unwrap_or(Value::Null);
                item["blocos"] = json!(diff_items(
                    list(a.and_then(|s| s.get("blocos"))),
                    list(b.and_then(|s| s.get("blocos"))),
                    false
                ));
            } else {
                item["tipo"] = chosen.get("tipo").cloned().unwrap_or(Value::Null);
            }
            item
        })
        .collect()
}

fn python_value(v: &Value) -> String {
    match v {
        Value::Null => "(removido)".into(),
        Value::String(s) => s.clone(),
        _ => python_repr(v),
    }
}

fn python_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::String(s) => {
            let quote = if s.contains('\'') && !s.contains('"') {
                '"'
            } else {
                '\''
            };
            let text = s
                .replace('\\', "\\\\")
                .replace(quote, &format!("\\{quote}"))
                .replace('\n', "\\n")
                .replace('\r', "\\r")
                .replace('\t', "\\t");
            format!("{quote}{text}{quote}")
        }
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(python_repr).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", python_repr(&json!(k)), python_repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Number(n) => n.to_string(),
    }
}

fn line_item(item: &Value, kind: &str) -> Option<String> {
    let id = item["id"].as_str().unwrap_or("");
    match item["estado"].as_str().unwrap_or("") {
        "igual" => item
            .get("movido")
            .map(|m| format!("{kind} {id} movido para a posição {}", m["para"])),
        "adicionado" => Some(format!("{kind} {id} adicionado")),
        "removido" => Some(format!("{kind} {id} removido")),
        "alterado" => {
            let fields = list(item.get("campos"))
                .iter()
                .filter_map(|x| x["campo"].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            Some(format!(
                "{kind} {id} alterado ({fields}){}",
                if item.get("movido").is_some() {
                    " e movido"
                } else {
                    ""
                }
            ))
        }
        _ => None,
    }
}

pub fn compare(before: &Value, after: &Value) -> Value {
    let excluded = [
        "id",
        "revisao",
        "criadoEm",
        "atualizadoEm",
        "criadoPor",
        "atualizadoPor",
        "historico",
        "estado",
        "divergencias",
        "impressoes",
        "apoioSuspeito",
        "secoes",
        "blocos",
    ];
    let top = changed_fields(before, after, &excluded);
    let blocks = diff_items(list(before.get("blocos")), list(after.get("blocos")), false);
    let sections = diff_items(list(before.get("secoes")), list(after.get("secoes")), true);
    let mut summary: Vec<String> = top
        .iter()
        .map(|c| {
            format!(
                "{}: {}",
                c["campo"].as_str().unwrap_or(""),
                python_value(&c["para"])
            )
        })
        .collect();
    for block in blocks
        .iter()
        .chain(sections.iter().flat_map(|s| list(s.get("blocos"))))
    {
        if let Some(line) = line_item(block, "bloco") {
            summary.push(line);
        }
    }
    for section in &sections {
        if let Some(line) = line_item(section, "seção") {
            summary.push(line);
        } else if let Some(m) = section.get("movida") {
            summary.push(format!(
                "seção {} movida para a posição {}",
                section["id"].as_str().unwrap_or(""),
                m["para"]
            ));
        }
    }
    let meta = |doc: &Value| json!({"revisao":doc.get("revisao"),"em":doc.get("atualizadoEm"),"por":doc.get("atualizadoPor")});
    json!({"de":meta(before),"para":meta(after),"topo":top,"blocos":blocks,"secoes":sections,"resumo":summary})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_and_moves() {
        assert_eq!(
            words("a b c d", "a x c e"),
            vec![
                json!({"op":"-","texto":"b"}),
                json!({"op":"+","texto":"x"}),
                json!({"op":"-","texto":"d"}),
                json!({"op":"+","texto":"e"})
            ]
        );
        let a = json!({"revisao":1,"secoes":[{"id":"a","titulo":"A","blocos":[]},{"id":"b","titulo":"B","blocos":[]}]});
        let b = json!({"revisao":2,"secoes":[{"id":"b","titulo":"B","blocos":[]},{"id":"a","titulo":"A","blocos":[]}]});
        let result = compare(&a, &b);
        assert_eq!(result["secoes"][0]["movida"], json!({"de":2,"para":1}));
        assert_eq!(
            python_value(&json!(["one",true,null,{"name":"two"}])),
            "['one', True, None, {'name': 'two'}]"
        );
    }
}
