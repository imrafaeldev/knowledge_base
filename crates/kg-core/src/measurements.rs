//! Measurements: numbers taken over time, kept on the node that carries them and described by the
//! metric catalog in the schema (legacy `medicoes.py`).
//!
//! A measurement is history, not content: recording one never touches the node's review cycle.
//! The same metric, target, instant, environment and conditions are the same measurement, so
//! sending it again corrects it.

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::model::{Graph, Node, Source, Status};
use crate::ops::Ctx;
use crate::schema::Schema;
use crate::{KgError, Result, secrets, sources, tasks};

/// Field of a node with its measurements.
pub const NODE_FIELD: &str = "measurements";
/// Field of the schema with the metric catalog.
pub const SCHEMA_FIELD: &str = "metrics";
const MAX_ENVIRONMENT: usize = 120;

static METRIC_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$").expect("regex"));
static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^[0-9]{4}-[0-9]{2}-[0-9]{2}(?:T[0-9]{2}:[0-9]{2}(?P<seconds>:[0-9]{2}(?:\.[0-9]{1,6})?)?(?P<offset>Z|[+-][0-9]{2}:[0-9]{2})?)?$",
    )
    .expect("regex")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MetricDirection {
    LowerBetter,
    HigherBetter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metric {
    /// Kebab-case, unique in the catalog.
    pub id: String,
    pub name: String,
    pub unit: String,
    pub direction: MetricDirection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    pub metric: String,
    /// Node measured.
    pub target: String,
    pub unit: String,
    pub value: f64,
    /// ISO date or date-time, as given.
    pub at: String,
    pub environment: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub conditions: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub source: Source,
}

/// What [`record`] takes. `target` defaults to the node that carries it, `unit` to the metric's.
#[derive(Debug, Clone, Deserialize)]
pub struct NewMeasurement {
    pub node: String,
    pub metric: String,
    pub value: f64,
    pub at: String,
    pub environment: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub conditions: BTreeMap<String, String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(deserialize_with = "source_or_short")]
    pub source: Source,
}

/// A source object or its short form (`conversation:bench-1`).
fn source_or_short<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Source, D::Error> {
    use serde::de::Error;

    match Value::deserialize(d)? {
        Value::String(short) => sources::parse_short(&short).map_err(D::Error::custom),
        other => serde_json::from_value(other).map_err(D::Error::custom),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Recorded {
    pub node: String,
    pub measurement: Measurement,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub metric: String,
    #[serde(default)]
    pub targets: Vec<String>,
    /// Only measurements carried by nodes of this task.
    #[serde(default)]
    pub task: Option<String>,
    #[serde(default)]
    pub environments: Vec<String>,
    #[serde(default)]
    pub conditions: BTreeMap<String, String>,
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub include_obsolete: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Point {
    #[serde(flatten)]
    pub measurement: Measurement,
    /// Node that carries the measurement.
    pub node: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub target: String,
    pub unit: String,
    /// Oldest first.
    pub points: Vec<Point>,
    pub last: f64,
    /// Per the metric's direction.
    pub best: f64,
    /// Last minus the one before it.
    pub change: Option<f64>,
    /// `change` over the one before it; none when that was zero.
    pub change_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub metric: Metric,
    /// One per target, sorted by it.
    pub series: Vec<Series>,
}

/// Every problem of a schema's metric catalog.
pub fn catalog_errors(schema: &Schema) -> Vec<KgError> {
    let Some(value) = schema.extra.get(SCHEMA_FIELD) else {
        return Vec::new();
    };
    let Some(metrics) = value.as_array() else {
        return vec![
            KgError::invalid(format!("schema: '{SCHEMA_FIELD}' must be a list")).at(SCHEMA_FIELD),
        ];
    };
    let mut errors = Vec::new();
    let mut seen = HashSet::new();
    for (i, metric) in metrics.iter().enumerate() {
        let path = format!("{SCHEMA_FIELD}[{i}]");
        let Some(metric) = metric.as_object() else {
            errors.push(KgError::invalid(format!("schema: {path} must be an object")).at(path));
            continue;
        };
        let text = |field: &str| metric.get(field).and_then(Value::as_str);
        let mut push = |field: &str, message: String| {
            errors.push(KgError::invalid(message).at(format!("{path}.{field}")));
        };
        match text("id") {
            Some(id) if METRIC_ID.is_match(id) => {
                if !seen.insert(id) {
                    push("id", format!("schema: duplicated metric {id:?}"));
                }
            }
            other => push(
                "id",
                format!(
                    "schema: invalid metric id {:?} (kebab-case)",
                    other.unwrap_or_default()
                ),
            ),
        }
        for field in ["name", "unit"] {
            if text(field).is_none_or(|t| t.trim().is_empty()) {
                push(field, format!("schema: {path} requires '{field}'"));
            }
        }
        let direction = metric.get("direction").cloned().unwrap_or_default();
        if serde_json::from_value::<MetricDirection>(direction).is_err() {
            push(
                "direction",
                format!("schema: {path}: direction must be lower-better or higher-better"),
            );
        }
    }
    errors
}

/// The metrics in declaration order; an invalid catalog is an error.
pub fn catalog(schema: &Schema) -> Result<Vec<Metric>> {
    if let Some(error) = catalog_errors(schema).into_iter().next() {
        return Err(error);
    }
    let Some(value) = schema.extra.get(SCHEMA_FIELD) else {
        return Ok(Vec::new());
    };
    serde_json::from_value(value.clone())
        .map_err(|e| KgError::invalid(format!("schema: {e}")).at(SCHEMA_FIELD))
}

/// Declares a metric. Fails, leaving the schema alone, when the id exists or the metric is invalid.
pub fn add_metric(schema: &mut Schema, metric: Metric) -> Result<Vec<Metric>> {
    let mut metrics = catalog(schema)?;
    if let Some(known) = metrics.iter().find(|m| m.id == metric.id) {
        return Err(KgError::conflict(format!(
            "metric {:?} is already declared (name: {:?})",
            known.id, known.name
        ))
        .at("id"));
    }
    metrics.push(metric);
    let mut next = schema.clone();
    next.extra.insert(SCHEMA_FIELD.into(), json!(metrics));
    if let Some(error) = catalog_errors(&next).into_iter().next() {
        return Err(error);
    }
    *schema = next;
    Ok(metrics)
}

fn find_metric<'a>(metrics: &'a [Metric], id: &str) -> Result<&'a Metric> {
    metrics.iter().find(|m| m.id == id).ok_or_else(|| {
        let mut known: Vec<&str> = metrics.iter().map(|m| m.id.as_str()).collect();
        known.sort_unstable();
        let known = if known.is_empty() {
            "none".to_string()
        } else {
            known.join(", ")
        };
        KgError::invalid(format!("unknown metric: {id:?}"))
            .at("metric")
            .hint(format!("known: {known}; declare another with kg_metrics"))
    })
}

/// The instant an ISO date (midnight UTC) or date-time (UTC unless it has an offset) names.
fn instant(text: &str) -> Result<DateTime<Utc>> {
    let invalid = || KgError::invalid(format!("invalid ISO date: {text:?}"));
    let parts = ISO_DATE.captures(text).ok_or_else(invalid)?;
    let full = if text.len() == 10 {
        format!("{text}T00:00:00Z")
    } else {
        let offset = parts.name("offset").map_or("", |m| m.as_str());
        let clock = &text[..text.len() - offset.len()];
        let seconds = if parts.name("seconds").is_some() {
            ""
        } else {
            ":00"
        };
        format!(
            "{clock}{seconds}{}",
            if offset.is_empty() { "Z" } else { offset }
        )
    };
    DateTime::parse_from_rfc3339(&full)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| invalid())
}

fn validate(m: &Measurement, metrics: &[Metric], targets: &HashSet<&str>) -> Result<()> {
    let metric = find_metric(metrics, &m.metric)?;
    if !targets.contains(m.target.as_str()) {
        return Err(
            KgError::not_found(format!("measurement target not found: {:?}", m.target))
                .at("target"),
        );
    }
    if m.unit != metric.unit {
        return Err(KgError::invalid(format!(
            "the unit of {} must be {:?}",
            metric.id, metric.unit
        ))
        .at("unit"));
    }
    if !m.value.is_finite() {
        return Err(KgError::invalid("'value' must be a finite number").at("value"));
    }
    instant(&m.at).map_err(|e| e.at("at"))?;
    if m.environment.trim().is_empty() || m.environment.chars().count() > MAX_ENVIRONMENT {
        return Err(KgError::invalid(format!(
            "'environment' must have 1 to {MAX_ENVIRONMENT} characters"
        ))
        .at("environment"));
    }
    if m.conditions.keys().any(|k| k.trim().is_empty()) {
        return Err(KgError::invalid("'conditions' must not have an empty key").at("conditions"));
    }
    Ok(())
}

/// Whether both are the same measurement, whatever their values.
fn same(a: &Measurement, b: &Measurement) -> bool {
    a.metric == b.metric
        && a.target == b.target
        && a.environment == b.environment
        && a.conditions == b.conditions
        && matches!((instant(&a.at), instant(&b.at)), (Ok(x), Ok(y)) if x == y)
}

/// The node's readable measurements (unreadable ones are reported by [`graph_errors`]).
pub fn of(node: &Node) -> impl Iterator<Item = Measurement> + '_ {
    node.extra
        .get(NODE_FIELD)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| serde_json::from_value(m.clone()).ok())
}

/// Every problem of the measurements stored in a graph whose metric catalog is valid.
pub fn graph_errors(graph: &Graph, schema: &Schema) -> Vec<KgError> {
    let Ok(metrics) = catalog(schema) else {
        return Vec::new();
    };
    let targets: HashSet<&str> = graph.nodes.iter().map(|n| n.id.as_str()).collect();
    let mut errors = Vec::new();
    for (i, node) in graph.nodes.iter().enumerate() {
        let Some(value) = node.extra.get(NODE_FIELD) else {
            continue;
        };
        let path = format!("nodes[{i}].{NODE_FIELD}");
        let Some(list) = value.as_array() else {
            errors.push(
                KgError::invalid(format!("node {}: {NODE_FIELD} must be a list", node.id)).at(path),
            );
            continue;
        };
        let mut seen: Vec<Measurement> = Vec::new();
        for (j, value) in list.iter().enumerate() {
            let check = || -> Result<Measurement> {
                let m: Measurement = serde_json::from_value(value.clone())
                    .map_err(|e| KgError::invalid(e.to_string()))?;
                validate(&m, &metrics, &targets)?;
                if m.source.is_local() && m.source.hash.is_none() {
                    return Err(KgError::invalid("local source is missing its hash").at("source"));
                }
                if seen.iter().any(|other| same(other, &m)) {
                    return Err(KgError::invalid("duplicated measurement"));
                }
                Ok(m)
            };
            match check() {
                Ok(m) => seen.push(m),
                Err(mut e) => {
                    e.message = format!("node {}: {}", node.id, e.message);
                    errors.push(e.within(&format!("{path}[{j}]")));
                }
            }
        }
    }
    errors
}

/// Records a measurement on a node, or corrects the one already there. The review cycle and the
/// provenance of the node stay as they are.
pub fn record(graph: &mut Graph, input: NewMeasurement, ctx: &Ctx) -> Result<Recorded> {
    let metrics = catalog(ctx.schema)?;
    let metric = find_metric(&metrics, &input.metric)?;
    if graph.node(&input.node).is_none() {
        return Err(KgError::not_found(format!("node not found: {:?}", input.node)).at("node"));
    }
    let mut m = Measurement {
        target: input.target.unwrap_or_else(|| input.node.clone()),
        unit: input.unit.unwrap_or_else(|| metric.unit.clone()),
        metric: input.metric,
        value: input.value,
        at: input.at,
        environment: input.environment,
        conditions: input.conditions,
        note: input.note,
        source: input.source,
    };
    let to_json =
        |v: &Measurement| serde_json::to_value(v).map_err(|e| KgError::invalid(e.to_string()));
    secrets::require_confirmation(&to_json(&m)?, ctx.secret_confirmed, "measurement")?;
    let targets: HashSet<&str> = graph.nodes.iter().map(|n| n.id.as_str()).collect();
    validate(&m, &metrics, &targets)?;
    m.source = sources::normalize(ctx.root, &m.source, ctx.now).map_err(|e| e.at("source"))?;

    let value = to_json(&m)?;
    let node = graph.node_mut(&input.node).expect("checked above");
    let list = node
        .extra
        .entry(NODE_FIELD.into())
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| {
            KgError::invalid(format!("node {}: {NODE_FIELD} must be a list", input.node)).at("node")
        })?;
    let existing = list.iter_mut().find(|stored| {
        serde_json::from_value::<Measurement>((**stored).clone()).is_ok_and(|s| same(&s, &m))
    });
    match existing {
        Some(stored) => *stored = value,
        None => list.push(value),
    }
    Ok(Recorded {
        node: input.node,
        measurement: m,
    })
}

/// Series of one metric, by target.
pub fn query(graph: &Graph, schema: &Schema, q: &Query) -> Result<Report> {
    let metrics = catalog(schema)?;
    let metric = find_metric(&metrics, &q.metric)?.clone();
    let bound = |value: &Option<String>, path: &str| match value.as_deref() {
        None | Some("") => Ok(None),
        Some(text) => instant(text).map(Some).map_err(|e| e.at(path)),
    };
    let (since, until) = (bound(&q.since, "since")?, bound(&q.until, "until")?);
    let task = match q.task.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(task) => Some(tasks::task_id(task)?.0),
        None => None,
    };
    let mut series: BTreeMap<String, Vec<(DateTime<Utc>, Point)>> = BTreeMap::new();
    for node in &graph.nodes {
        if node.cycle.status == Status::Obsolete && !q.include_obsolete {
            continue;
        }
        if task
            .as_ref()
            .is_some_and(|t| !tasks::has_task_tag(&node.tags, t))
        {
            continue;
        }
        for m in of(node) {
            let Ok(at) = instant(&m.at) else { continue };
            let wanted = m.metric == metric.id
                && (q.targets.is_empty() || q.targets.contains(&m.target))
                && (q.environments.is_empty() || q.environments.contains(&m.environment))
                && q.conditions
                    .iter()
                    .all(|(k, v)| m.conditions.get(k) == Some(v))
                && since.is_none_or(|s| at >= s)
                && until.is_none_or(|u| at <= u);
            if wanted {
                series.entry(m.target.clone()).or_default().push((
                    at,
                    Point {
                        measurement: m,
                        node: node.id.clone(),
                    },
                ));
            }
        }
    }
    let series = series
        .into_iter()
        .map(|(target, mut dated)| {
            dated.sort_by_key(|(at, _)| *at);
            let points: Vec<Point> = dated.into_iter().map(|(_, point)| point).collect();
            let values: Vec<f64> = points.iter().map(|p| p.measurement.value).collect();
            let better = match metric.direction {
                MetricDirection::LowerBetter => f64::min,
                MetricDirection::HigherBetter => f64::max,
            };
            let last = *values.last().expect("a series has at least one point");
            let previous = values.len().checked_sub(2).map(|i| values[i]);
            Series {
                target,
                unit: metric.unit.clone(),
                last,
                best: values.iter().copied().fold(last, better),
                change: previous.map(|p| last - p),
                change_percent: previous.filter(|p| *p != 0.0).map(|p| (last - p) / p),
                points,
            }
        })
        .collect();
    Ok(Report { metric, series })
}

// ---------------------------------------------------------------------- legacy vocabulary

const MEASUREMENT_FIELDS: &[(&str, &str)] = &[
    ("metric", "metrica"),
    ("target", "alvo"),
    ("unit", "unidade"),
    ("value", "valor"),
    ("at", "em"),
    ("environment", "ambiente"),
    ("conditions", "condicoes"),
    ("note", "nota"),
    ("source", "fonte"),
];
const METRIC_FIELDS: &[(&str, &str)] = &[
    ("name", "nome"),
    ("unit", "unidade"),
    ("direction", "sentido"),
];
const DIRECTIONS: &[(&str, &str)] = &[
    ("lower-better", "menor-melhor"),
    ("higher-better", "maior-melhor"),
];

fn pick<'a>(pairs: &[(&'a str, &'a str)], key: &str, to_legacy: bool) -> Option<&'a str> {
    pairs.iter().find_map(|&(ours, theirs)| match to_legacy {
        true => (ours == key).then_some(theirs),
        false => (theirs == key).then_some(ours),
    })
}

/// Translates each object of a list, renaming its fields and then passing each value to `value`
/// with our name for the field. Anything that is not a list of objects is left for validation.
fn translate(
    list: &Value,
    fields: &[(&str, &str)],
    to_legacy: bool,
    value: impl Fn(&str, Value) -> Value,
) -> Value {
    let Some(items) = list.as_array() else {
        return list.clone();
    };
    let item = |item: &Value| {
        let Some(object) = item.as_object() else {
            return item.clone();
        };
        let translated: Map<String, Value> = object
            .iter()
            .map(|(key, current)| {
                let renamed = pick(fields, key, to_legacy).unwrap_or(key);
                let ours = if to_legacy { key } else { renamed };
                (renamed.to_string(), value(ours, current.clone()))
            })
            .collect();
        Value::Object(translated)
    };
    Value::Array(items.iter().map(item).collect())
}

/// A node's `medicoes` in our vocabulary; `id` translates node ids.
pub fn from_legacy(list: &Value, id: impl Fn(&str) -> String) -> Value {
    translate(
        list,
        MEASUREMENT_FIELDS,
        false,
        |field, value| match field {
            "target" => value.as_str().map_or(value.clone(), |v| json!(id(v))),
            "source" => sources::from_legacy(&value)
                .ok()
                .and_then(|s| serde_json::to_value(s).ok())
                .unwrap_or(value),
            _ => value,
        },
    )
}

/// A node's measurements as the legacy `medicoes`; `id` translates node ids.
pub fn to_legacy(list: &Value, id: impl Fn(&str) -> String) -> Value {
    translate(list, MEASUREMENT_FIELDS, true, |field, value| match field {
        "target" => value.as_str().map_or(value.clone(), |v| json!(id(v))),
        "source" => serde_json::from_value::<Source>(value.clone())
            .map(|s| sources::to_legacy(&s))
            .unwrap_or(value),
        _ => value,
    })
}

fn catalog_vocabulary(list: &Value, to_legacy: bool) -> Value {
    translate(list, METRIC_FIELDS, to_legacy, |field, value| {
        match value.as_str().filter(|_| field == "direction") {
            Some(v) => json!(pick(DIRECTIONS, v, to_legacy).unwrap_or(v)),
            None => value,
        }
    })
}

/// The legacy `metricas` catalog in our vocabulary.
pub fn catalog_from_legacy(list: &Value) -> Value {
    catalog_vocabulary(list, false)
}

/// The metric catalog as the legacy `metricas`.
pub fn catalog_to_legacy(list: &Value) -> Value {
    catalog_vocabulary(list, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Actor;
    use crate::{lifecycle, time};

    fn schema() -> Schema {
        let mut schema = Schema::default();
        for (id, unit, direction) in [
            ("suite-time", "s", MetricDirection::LowerBetter),
            ("test-count", "t", MetricDirection::HigherBetter),
        ] {
            let metric = Metric {
                id: id.into(),
                name: format!("Name of {id}"),
                unit: unit.into(),
                direction,
            };
            add_metric(&mut schema, metric).unwrap();
        }
        schema
    }

    fn graph(schema: &Schema) -> Graph {
        let now = time::parse("2026-11-01T00:00:00Z").unwrap();
        let node = |id: &str| Node {
            id: id.into(),
            kind: id.split_once(':').unwrap().0.into(),
            title: id.into(),
            summary: "fixture".into(),
            details: None,
            tags: Vec::new(),
            sources: Vec::new(),
            domain: None,
            domain_origin: None,
            aliases: Vec::new(),
            alias_origin: Default::default(),
            rejected_aliases: Vec::new(),
            distinct_from: Vec::new(),
            cycle: lifecycle::new_cycle(schema, now),
            provenance: Default::default(),
            extra: Default::default(),
        };
        Graph {
            nodes: ["research:bench", "service:wallet", "service:payment"]
                .map(node)
                .into(),
            ..Default::default()
        }
    }

    fn input(extra: Value) -> NewMeasurement {
        let mut base = json!({
            "node": "research:bench", "metric": "suite-time", "target": "service:wallet", "value": 330,
            "at": "2026-11-18T10:00:00Z", "environment": "ci", "source": "conversation:bench-1"
        });
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(base).unwrap()
    }

    fn ctx<'a>(schema: &'a Schema, root: &'a std::path::Path) -> Ctx<'a> {
        Ctx {
            schema,
            root,
            now: time::parse("2026-11-21T00:00:00Z").unwrap(),
            actor: Actor::new("tester", None),
            secret_confirmed: false,
        }
    }

    #[test]
    fn recording_is_idempotent_and_leaves_the_cycle_alone() {
        let schema = schema();
        let mut g = graph(&schema);
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(&schema, dir.path());
        let before = g.node("research:bench").unwrap().clone();

        record(&mut g, input(json!({})), &ctx).unwrap();
        // the same instant in another offset corrects the value; other conditions are another point
        let fixed = json!({"value": 312.5, "at": "2026-11-18T07:00-03:00", "note": "warm cache"});
        record(&mut g, input(fixed), &ctx).unwrap();
        record(&mut g, input(json!({"conditions": {"jobs": "8"}})), &ctx).unwrap();

        let node = g.node("research:bench").unwrap();
        let stored: Vec<Measurement> = of(node).collect();
        assert_eq!(stored.len(), 2);
        assert_eq!((stored[0].value, stored[0].unit.as_str()), (312.5, "s"));
        assert!(stored[0].source.at.is_some(), "the source is normalized");
        assert_eq!(node.cycle, before.cycle);
        assert_eq!(node.provenance, before.provenance);
        assert!(graph_errors(&g, &schema).is_empty());
    }

    #[test]
    fn invalid_measurements_are_refused_with_the_field() {
        let schema = schema();
        let mut g = graph(&schema);
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(&schema, dir.path());
        for (extra, path) in [
            (json!({"node": "research:none"}), "node"),
            (json!({"metric": "nope"}), "metric"),
            (json!({"target": "service:none"}), "target"),
            (json!({"unit": "ms"}), "unit"),
            (json!({"at": "18/11/2026"}), "at"),
            (json!({"at": "2026-13-40"}), "at"),
            (json!({"environment": " "}), "environment"),
            (json!({"environment": "x".repeat(121)}), "environment"),
            (json!({"conditions": {" ": "x"}}), "conditions"),
            (json!({"source": "code:workspace:missing.rs"}), "source"),
        ] {
            let error = record(&mut g, input(extra.clone()), &ctx).unwrap_err();
            assert_eq!(error.path.as_deref(), Some(path), "{extra}");
        }
        let secret = json!({"note": "password = confirmed-secret-value-123"});
        let error = record(&mut g, input(secret), &ctx).unwrap_err();
        assert_eq!(error.code, "SEGREDO_DETECTADO");
        assert!(g.node("research:bench").unwrap().extra.is_empty());
    }

    #[test]
    fn stored_problems_are_reported_by_graph_validation() {
        let mut schema = schema();
        let mut g = graph(&schema);
        let ok = json!({"metric": "suite-time", "target": "service:wallet", "unit": "s", "value": 1.0,
            "at": "2026-11-18", "environment": "ci", "source": {"kind": "conversation", "reference": "x"}});
        let with = |key: &str, value: Value| {
            let mut m = ok.clone();
            m[key] = value;
            m
        };
        g.nodes[0].extra.insert(
            NODE_FIELD.into(),
            json!([
                ok,
                with("at", json!("2026-11-18T00:00:00Z")),
                with("value", json!("fast")),
                with(
                    "source",
                    json!({"kind": "code", "repo": "workspace", "path": "a.rs"})
                ),
            ]),
        );
        g.nodes[1].extra.insert(NODE_FIELD.into(), json!({}));
        let report = crate::ops::validate_graph_report(&g, &schema).errors;
        let paths: Vec<&str> = report
            .iter()
            .filter_map(|e| e.path.as_deref())
            .filter(|p| p.contains(NODE_FIELD))
            .collect();
        assert_eq!(
            paths,
            [
                "nodes[0].measurements[1]",
                "nodes[0].measurements[2]",
                "nodes[0].measurements[3].source",
                "nodes[1].measurements"
            ]
        );

        schema.extra.insert(
            SCHEMA_FIELD.into(),
            json!([{"id": "Bad Id", "name": "", "unit": "s", "direction": "sideways"}, 3]),
        );
        let paths: Vec<_> = schema.errors().into_iter().filter_map(|e| e.path).collect();
        assert_eq!(
            paths,
            [
                "metrics[0].id",
                "metrics[0].name",
                "metrics[0].direction",
                "metrics[1]"
            ]
        );
    }

    /// The graph shared with the Python and JavaScript readers, through both implementations.
    #[test]
    fn series_match_python_on_the_same_fixture() {
        use std::path::Path;
        use std::process::Command;

        let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let fixture_path = project_root.join("tests/fixtures/kg_medicoes.json");
        let fixture: Value =
            serde_json::from_str(&std::fs::read_to_string(&fixture_path).unwrap()).unwrap();
        let queries = json!([
            {"metrica": "duracao-suite"},
            {"metrica": "duracao-suite", "alvos": ["servico:enginex-wallet"]},
            {"metrica": "duracao-suite", "ambiente": ["ci"]},
            {"metrica": "duracao-suite", "ambiente": ["ci", "local"], "incluir_obsoletos": true},
            {"metrica": "duracao-suite", "tarefa": "IE-582"},
            {"metrica": "duracao-suite", "tarefa": "other"},
            {"metrica": "duracao-suite", "condicoes": {"commons": "v0.19.4"}},
            {"metrica": "duracao-suite", "desde": "2026-11-19", "ate": "2026-11-20"},
            {"metrica": "duracao-suite", "desde": "2026-11-18T07:00-03:00"},
            {"metrica": "contagem-testes"},
        ]);
        let script = r#"
import json, sys
from kglib import medicoes
fixture = json.load(open(sys.argv[1]))
out = []
for q in json.loads(sys.argv[2]):
    r = medicoes.consultar(fixture["grafo"], fixture["schema"], q)
    out.append([{
        "target": s["alvo"], "unit": s["unidade"],
        "points": [[p["no"], p["em"], float(p["valor"]), p["ambiente"], p["fonte"]["referencia"]] for p in s["pontos"]],
        "numbers": [s["ultimo"], s["melhor"], s["variacao"], s["variacaoPercentual"]],
    } for s in r["series"]])
print(json.dumps(out))
"#;
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(&fixture_path)
            .arg(queries.to_string())
            .env("PYTHONPATH", project_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: Value = serde_json::from_slice(&output.stdout).unwrap();

        let mut schema = Schema::default();
        schema.extra.insert(
            SCHEMA_FIELD.into(),
            catalog_from_legacy(&fixture["schema"]["metricas"]),
        );
        let mut g = graph(&schema);
        let template = g.nodes[0].clone();
        g.nodes = fixture["grafo"]["nos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|legacy| {
                let mut node = template.clone();
                node.id = legacy["id"].as_str().unwrap().into();
                node.tags = serde_json::from_value(legacy["tags"].clone()).unwrap();
                if legacy["ciclo"]["status"] == "obsoleto" {
                    node.cycle.status = Status::Obsolete;
                }
                if let Some(list) = legacy.get("medicoes") {
                    let ours = from_legacy(list, str::to_string);
                    assert_eq!(&to_legacy(&ours, str::to_string), list, "round trip");
                    node.extra.insert(NODE_FIELD.into(), ours);
                }
                node
            })
            .collect();
        assert_eq!(
            catalog_to_legacy(&schema.extra[SCHEMA_FIELD]),
            fixture["schema"]["metricas"]
        );
        assert!(graph_errors(&g, &schema).is_empty());

        let text = |v: &Value| v.as_str().map(str::to_string);
        let list = |v: &Value| serde_json::from_value(v.clone()).unwrap_or_default();
        let actual: Vec<Value> = queries
            .as_array()
            .unwrap()
            .iter()
            .map(|q| {
                let query_ = Query {
                    metric: text(&q["metrica"]).unwrap(),
                    targets: list(&q["alvos"]),
                    task: text(&q["tarefa"]),
                    environments: list(&q["ambiente"]),
                    conditions: serde_json::from_value(q["condicoes"].clone()).unwrap_or_default(),
                    since: text(&q["desde"]),
                    until: text(&q["ate"]),
                    include_obsolete: q["incluir_obsoletos"] == true,
                };
                let report = query(&g, &schema, &query_).unwrap();
                json!(
                    report
                        .series
                        .iter()
                        .map(|s| json!({
                            "target": s.target, "unit": s.unit,
                            "points": s.points.iter().map(|p| json!([
                                p.node, p.measurement.at, p.measurement.value, p.measurement.environment,
                                p.measurement.source.reference,
                            ])).collect::<Vec<_>>(),
                            "numbers": [Some(s.last), Some(s.best), s.change, s.change_percent],
                        }))
                        .collect::<Vec<_>>()
                )
            })
            .collect();
        assert_eq!(json!(actual), expected);
        assert!(!actual[0].as_array().unwrap().is_empty());
    }
}
