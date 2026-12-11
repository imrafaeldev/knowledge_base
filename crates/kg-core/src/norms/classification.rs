//! Task classification rubric: risk and structure of the work, never the length of the description
//! (port of `normas/classificacao.py`). Each criterion goes from 0 (none) to 3 (maximum); in `testabilidade`,
//! 0 is easy to test and 3 almost impossible. The orchestrator coordinates and is not a level.

use serde_json::{Map, Value, json};

use super::model::{LEVELS, err};
use crate::Result;

pub const CRITERIA: &[&str] = &[
    "risco",
    "ambiguidade",
    "alcance",
    "concorrencia",
    "criticidade",
    "testabilidade",
];

pub fn check_criteria(criteria: &Value) -> Result<Map<String, Value>> {
    let bad = || {
        err(
            "CLASSIFICACAO_INVALIDA",
            "invalid criteria",
            "criterios",
            &format!("Use {} with values from 0 to 3", CRITERIA.join(", ")),
        )
    };
    let o = criteria.as_object().ok_or_else(bad)?;
    if o.keys().any(|k| !CRITERIA.contains(&k.as_str())) {
        return Err(bad());
    }
    let mut out = Map::new();
    for k in CRITERIA {
        let v = o.get(*k).cloned().unwrap_or(json!(0));
        match v.as_i64() {
            Some(n) if (0..=3).contains(&n) && !v.is_boolean() => {
                out.insert((*k).into(), json!(n));
            }
            _ => {
                return Err(err(
                    "CLASSIFICACAO_INVALIDA",
                    format!("{k} must be an integer from 0 to 3"),
                    &format!("criterios.{k}"),
                    "",
                ));
            }
        }
    }
    Ok(out)
}

/// `(suggested level, reasons)` by the rubric's rules.
pub fn suggest(criteria: &Value) -> Result<(&'static str, Vec<String>)> {
    let c = check_criteria(criteria)?;
    let v = |k: &str| c[k].as_i64().unwrap_or(0);
    let over = |rules: &[(&str, i64)]| -> Vec<String> {
        rules
            .iter()
            .filter(|(k, min)| v(k) >= *min)
            .map(|(k, _)| format!("{k}={}", v(k)))
            .collect()
    };
    let r = over(&[("concorrencia", 2), ("criticidade", 3), ("risco", 3)]);
    if !r.is_empty() {
        return Ok(("complexo", r));
    }
    let r = over(&[
        ("alcance", 2),
        ("risco", 2),
        ("criticidade", 2),
        ("ambiguidade", 3),
        ("testabilidade", 3),
    ]);
    if !r.is_empty() {
        return Ok(("alto", r));
    }
    let limits = [
        ("risco", 1),
        ("ambiguidade", 1),
        ("alcance", 0),
        ("concorrencia", 0),
        ("criticidade", 0),
        ("testabilidade", 1),
    ];
    let r: Vec<String> = limits
        .iter()
        .filter(|(k, max)| v(k) > *max)
        .map(|(k, _)| format!("{k}={}", v(k)))
        .collect();
    if !r.is_empty() {
        return Ok(("medio", r));
    }
    Ok((
        "simples",
        vec!["localized, reversible and testable change".into()],
    ))
}

/// `{justificativa, criterios?, nivel, sugerido?}` validated from the agent's proposal.
pub fn classify(data: &Value) -> Result<Value> {
    let Some(o) = data.as_object() else {
        return Err(err(
            "CLASSIFICACAO_INVALIDA",
            "a classification is an object",
            "classificacoes",
            "",
        ));
    };
    let reason = o
        .get("justificativa")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if reason.is_empty() {
        return Err(err(
            "CLASSIFICACAO_SEM_MOTIVO",
            "the classification needs a justification",
            "justificativa",
            "Explain risk, ambiguity, reach, concurrency, criticality or testability",
        ));
    }
    let mut out = Map::new();
    out.insert(
        "justificativa".into(),
        reason.chars().take(1000).collect::<String>().into(),
    );
    let mut suggested = None;
    if let Some(c) = o.get("criterios").filter(|c| !c.is_null()) {
        out.insert("criterios".into(), Value::Object(check_criteria(c)?));
        suggested = Some(suggest(c)?.0);
    }
    let level = o
        .get("nivel")
        .and_then(Value::as_str)
        .filter(|l| !l.is_empty())
        .or(suggested);
    let Some(level) = level.filter(|l| LEVELS.contains(l)) else {
        return Err(err(
            "CLASSIFICACAO_INVALIDA",
            format!(
                "invalid level: {}",
                o.get("nivel")
                    .map(|v| v.to_string())
                    .unwrap_or("None".into())
            ),
            "nivel",
            &format!(
                "Use {} (the orchestrator is not a level)",
                LEVELS.join(", ")
            ),
        ));
    };
    out.insert("nivel".into(), level.into());
    if let Some(sg) = suggested.filter(|sg| *sg != level) {
        out.insert("sugerido".into(), sg.into());
    }
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rubric() {
        assert_eq!(suggest(&json!({"concorrencia": 2})).unwrap().0, "complexo");
        assert_eq!(suggest(&json!({"alcance": 2})).unwrap().0, "alto");
        assert_eq!(
            suggest(&json!({"risco": 1, "alcance": 1})).unwrap().0,
            "medio"
        );
        assert_eq!(suggest(&json!({})).unwrap().0, "simples");
        let c =
            classify(&json!({"justificativa": "x", "criterios": {"alcance": 2}, "nivel": "medio"}))
                .unwrap();
        assert_eq!(c["sugerido"], "alto");
        assert_eq!(
            classify(&json!({"nivel": "medio"})).unwrap_err().code,
            "CLASSIFICACAO_SEM_MOTIVO"
        );
    }
}
