//! Impact of a Change on the graph and conflicts between active Changes: deterministic, read-only
//! (port of `normas/impacto.py`).
//!
//! Degrees: `direto` (declared link), `transitivo` (typed dependency in the graph), `inferido` (generic relation, shared
//! file or probable direction) and `desconhecido` (cited but missing). Every result keeps its path and reason; what the
//! graph does not know becomes a gap: the report never claims full coverage when there are gaps.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::model::{Specs, arr, requirement_of, requirement_ref, s, strs};
use crate::{Graph, Source, Status, lifecycle, sources, text, time::Timestamp};

pub const DEFAULT_DEPTH: i64 = 3;
pub const MAX_DEPTH: i64 = 6;
const MAX_ENTITIES: usize = 300;
pub const ACTIVE: &[&str] = &[
    "rascunho",
    "proposta",
    "aprovada",
    "em-implementacao",
    "verificada",
];

/// Relation type → directions in which a change propagates: (affected end, degree).
fn directions(kind: &str) -> &'static [(&'static str, &'static str)] {
    // the graph stores the English relation types; the legacy Portuguese names still appear in imported documents
    match kind {
        "depende-de" | "implementa" | "aplica-regra" | "decidido-por" | "consome" | "chama"
        | "persiste-em" | "depends-on" | "implements" | "applies-rule" | "decided-by"
        | "consumes" | "calls" | "persists-to" => &[("origem", "transitivo")],
        "expoe" | "publica" | "exposes" | "publishes" => {
            &[("origem", "transitivo"), ("destino", "inferido")]
        }
        "parte-de" | "part-of" => &[("destino", "inferido")],
        "documentado-em" | "documented-in" => &[("origem", "inferido")],
        "relacionado-a" | "related-to" => &[("origem", "inferido"), ("destino", "inferido")],
        "substitui" | "replaces" => &[],
        _ => &[("origem", "inferido")],
    }
}

fn strength(degree: &str) -> u8 {
    match degree {
        "direto" => 0,
        "transitivo" => 1,
        "inferido" => 2,
        _ => 3,
    }
}

fn file_of_source(src: &Source) -> Option<String> {
    if !src.is_local() {
        return None;
    }
    let path = src.path.as_deref().filter(|p| !p.is_empty())?;
    Some(match src.repo.as_deref() {
        Some(r) if r != "workspace" => format!("{r}:{path}"),
        _ => path.to_string(),
    })
}

/// `repo:path` (or `path`) of a local source, in short notation or the legacy object shape.
pub fn file_of(v: &Value) -> Option<String> {
    sources::from_legacy(v)
        .ok()
        .as_ref()
        .and_then(file_of_source)
}

/// For each affected requirement: operations and proposed plus current links.
pub fn requirements_of_change(contract: &Value, specs: &Specs) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = Vec::new();
    for d in arr(contract, "deltas") {
        let r = requirement_ref(s(d, "capacidade"), s(d, "requisito"));
        let current = requirement_of(specs.get(s(d, "capacidade")), s(d, "requisito"))
            .cloned()
            .unwrap_or(json!({}));
        let new = d.get("conteudo").cloned().unwrap_or(json!({}));
        let idx = match out.iter().position(|(k, _)| *k == r) {
            Some(i) => i,
            None => {
                out.push((
                    r.clone(),
                    json!({"ref": r, "operacoes": [], "nos": [], "fontes": []}),
                ));
                out.len() - 1
            }
        };
        let item = &mut out[idx].1;
        item["operacoes"]
            .as_array_mut()
            .unwrap()
            .push(d["operacao"].clone());
        let mut nodes = strs(item, "nos");
        nodes.extend(strs(&new, "nos"));
        nodes.extend(strs(&current, "nos"));
        item["nos"] = dedup(nodes).into();
        let mut srcs: Vec<Value> = arr(item, "fontes").to_vec();
        srcs.extend(
            arr(&new, "fontes")
                .iter()
                .chain(arr(&current, "fontes"))
                .filter(|f| file_of(f).is_some())
                .cloned(),
        );
        let mut seen = Vec::new();
        srcs.retain(|f| {
            if seen.contains(f) {
                false
            } else {
                seen.push(f.clone());
                true
            }
        });
        item["fontes"] = srcs.into();
    }
    out
}

fn dedup(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|x| seen.insert(x.clone()))
        .collect()
}

struct Entity {
    id: String,
    kind: String,
    title: Value,
    degree: &'static str,
    path: Vec<String>,
    reason: String,
    requirements: Vec<String>,
    files: Vec<String>,
}

/// Impact report of the revision: affected entities, paths, files, degrees and gaps.
#[allow(clippy::too_many_arguments)]
pub fn analyze(
    contract: &Value,
    revision: i64,
    hash: &str,
    specs: &Specs,
    graph: &Graph,
    trace: &Value,
    depth: Option<i64>,
    root: Option<&Path>,
    now: Timestamp,
) -> Value {
    let depth = depth
        .map(|d| d.clamp(0, MAX_DEPTH))
        .unwrap_or(DEFAULT_DEPTH);
    let nodes: HashMap<&str, &crate::Node> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let alive: HashSet<&str> = graph
        .nodes
        .iter()
        .filter(|n| lifecycle::effective_status(&n.cycle, now) != Status::Obsolete)
        .map(|n| n.id.as_str())
        .collect();
    let mut alive_sorted: Vec<&str> = alive.iter().copied().collect();
    alive_sorted.sort();
    let mut entities: Vec<Entity> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut gaps: Vec<(String, String)> = Vec::new();
    let mut files: Vec<(String, &'static str, Vec<String>, Vec<String>)> = Vec::new();

    let node_files = |id: &str| -> Vec<String> {
        let mut f: Vec<String> = nodes
            .get(id)
            .map(|n| n.sources.iter().filter_map(file_of_source).collect())
            .unwrap_or_default();
        f.sort();
        f.dedup();
        f
    };
    let register = |entities: &mut Vec<Entity>,
                    index: &mut HashMap<String, usize>,
                    id: &str,
                    degree: &'static str,
                    path: Vec<String>,
                    reason: String,
                    req: &str,
                    kind: Option<&str>,
                    title: Option<&str>|
     -> bool {
        if let Some(&i) = index.get(id) {
            let e = &mut entities[i];
            if !e.requirements.iter().any(|r| r == req) {
                e.requirements.push(req.into());
            }
            if (strength(degree), path.len()) < (strength(e.degree), e.path.len()) {
                e.degree = degree;
                e.path = path;
                e.reason = reason;
                return true;
            }
            return false;
        }
        if entities.len() >= MAX_ENTITIES {
            return false;
        }
        let node = nodes.get(id);
        index.insert(id.into(), entities.len());
        entities.push(Entity {
            id: id.into(),
            kind: kind
                .map(String::from)
                .or_else(|| node.map(|n| n.kind.clone()))
                .unwrap_or_else(|| "desconhecido".into()),
            title: title
                .map(Value::from)
                .or_else(|| node.map(|n| Value::from(n.title.clone())))
                .unwrap_or(Value::Null),
            degree,
            path,
            reason,
            requirements: vec![req.into()],
            files: node_files(id),
        });
        true
    };
    let file = |files: &mut Vec<(String, &'static str, Vec<String>, Vec<String>)>,
                name: &str,
                degree: &'static str,
                via: String,
                req: &str| {
        let idx = match files.iter().position(|f| f.0 == name) {
            Some(i) => i,
            None => {
                files.push((name.into(), degree, vec![], vec![]));
                files.len() - 1
            }
        };
        let f = &mut files[idx];
        if strength(degree) < strength(f.1) {
            f.1 = degree;
        }
        if !f.2.contains(&via) {
            f.2.push(via);
        }
        if !f.3.iter().any(|r| r == req) {
            f.3.push(req.into());
        }
    };

    let mut adjacent: HashMap<&str, Vec<(&str, &'static str, &crate::Edge)>> = HashMap::new();
    for e in &graph.edges {
        if lifecycle::effective_status(&e.cycle, now) == Status::Obsolete {
            continue;
        }
        for (side, degree) in directions(&e.kind) {
            let (affected, changed) = if *side == "origem" {
                (e.from.as_str(), e.to.as_str())
            } else {
                (e.to.as_str(), e.from.as_str())
            };
            adjacent
                .entry(changed)
                .or_default()
                .push((affected, degree, e));
        }
    }
    let touches: HashSet<&str> = graph
        .edges
        .iter()
        .flat_map(|e| [e.from.as_str(), e.to.as_str()])
        .collect();

    let reqs = requirements_of_change(contract, specs);
    let mut dependents: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (cap, sp) in specs {
        for r in arr(sp, "requisitos") {
            for d in strs(r, "depende") {
                dependents
                    .entry(d)
                    .or_default()
                    .push((requirement_ref(cap, s(r, "id")), s(r, "nome").to_string()));
            }
        }
    }
    let req_refs: HashSet<&str> = reqs.iter().map(|(k, _)| k.as_str()).collect();
    let mut truncated = false;
    for (r, info) in &reqs {
        let trail = trace.get(r).cloned().unwrap_or(json!({}));
        let mut declared = strs(info, "nos");
        declared.extend(strs(&trail, "nos"));
        let declared = dedup(declared);
        let req_files = dedup(
            arr(info, "fontes")
                .iter()
                .chain(arr(&trail, "fontes"))
                .filter_map(file_of)
                .collect(),
        );
        if declared.is_empty() && req_files.is_empty() {
            gaps.push((
                r.clone(),
                "requisito sem vínculo de implementação (nenhum nó nem fonte): impacto desconhecido"
                    .into(),
            ));
        }
        for name in &req_files {
            file(
                &mut files,
                name,
                "direto",
                format!("fonte do requisito {r}"),
                r,
            );
            if let Some(root) = root {
                let (repo, path) = match name.rsplit_once(':') {
                    Some((repo, path)) => (Some(repo.to_string()), path.to_string()),
                    None => (None, name.clone()),
                };
                let src = Source {
                    kind: if repo.is_some() {
                        crate::SourceKind::Code
                    } else {
                        crate::SourceKind::Doc
                    },
                    repo,
                    path: Some(path),
                    lines: None,
                    url: None,
                    reference: None,
                    hash: None,
                    commit: None,
                    uncommitted: false,
                    at: None,
                };
                if !sources::resolve(root, &src).exists() {
                    gaps.push((r.clone(), format!("fonte ausente no workspace: {name}")));
                }
            }
            for nid in &alive_sorted {
                if !declared.iter().any(|d| d == nid)
                    && nodes[nid]
                        .sources
                        .iter()
                        .any(|f| file_of_source(f).as_deref() == Some(name.as_str()))
                {
                    register(
                        &mut entities,
                        &mut index,
                        nid,
                        "inferido",
                        vec![format!("{r} → {name}")],
                        format!("cita o mesmo arquivo do requisito: {name}"),
                        r,
                        None,
                        None,
                    );
                }
            }
        }
        let mut queue: VecDeque<(String, &'static str, Vec<String>, i64)> = VecDeque::new();
        for nid in &declared {
            if !nodes.contains_key(nid.as_str()) {
                register(
                    &mut entities,
                    &mut index,
                    nid,
                    "desconhecido",
                    vec![r.clone()],
                    "nó citado pelo requisito não existe no grafo".into(),
                    r,
                    None,
                    None,
                );
                gaps.push((r.clone(), format!("nó inexistente: {nid}")));
                continue;
            }
            register(
                &mut entities,
                &mut index,
                nid,
                "direto",
                vec![r.clone()],
                "vínculo declarado no requisito".into(),
                r,
                None,
                None,
            );
            if !alive.contains(nid.as_str()) {
                gaps.push((r.clone(), format!("nó obsoleto: {nid}")));
            }
            if !adjacent.contains_key(nid.as_str()) && !touches.contains(nid.as_str()) {
                gaps.push((
                    nid.clone(),
                    "nó sem relações no grafo: consumidores desconhecidos".into(),
                ));
            }
            queue.push_back((nid.clone(), "direto", vec![r.clone(), nid.clone()], 0));
        }
        let mut visited: HashMap<String, (u8, i64)> = HashMap::new();
        while let Some((current, degree, path, level)) = queue.pop_front() {
            let mut neighbors = adjacent.get(current.as_str()).cloned().unwrap_or_default();
            neighbors.sort_by(|a, b| {
                (strength(a.1), a.0, a.2.id.as_str()).cmp(&(strength(b.1), b.0, b.2.id.as_str()))
            });
            if level >= depth {
                if neighbors
                    .iter()
                    .any(|(v, _, _)| alive.contains(v) && !index.contains_key(*v))
                {
                    truncated = true;
                }
                continue;
            }
            for (affected, g, edge) in neighbors {
                if !alive.contains(affected) || declared.iter().any(|d| d == affected) {
                    continue;
                }
                let mut new_degree = if strength(degree) >= strength(g) {
                    degree
                } else {
                    g
                };
                if new_degree == "direto" {
                    new_degree = "transitivo";
                }
                let key = (strength(new_degree), level + 1);
                if visited.get(affected).is_some_and(|v| *v <= key) {
                    continue;
                }
                visited.insert(affected.into(), key);
                let mut step = path.clone();
                step.push(edge.kind.clone());
                step.push(affected.into());
                let reason: String = format!(
                    "{} {} {}: {}",
                    edge.from, edge.kind, edge.to, edge.description
                )
                .chars()
                .take(300)
                .collect();
                register(
                    &mut entities,
                    &mut index,
                    affected,
                    new_degree,
                    step.clone(),
                    reason,
                    r,
                    None,
                    None,
                );
                queue.push_back((affected.into(), new_degree, step, level + 1));
            }
        }
        let mut pending = VecDeque::from([r.clone()]);
        let mut seen = HashSet::from([r.clone()]);
        while let Some(target) = pending.pop_front() {
            for (dep, name) in dependents.get(&target).cloned().unwrap_or_default() {
                if seen.contains(&dep) || req_refs.contains(dep.as_str()) {
                    continue;
                }
                seen.insert(dep.clone());
                register(
                    &mut entities,
                    &mut index,
                    &dep,
                    "transitivo",
                    vec![r.clone(), "depende".into(), dep.clone()],
                    format!("requisito vigente que depende de {target}"),
                    r,
                    Some("requisito"),
                    Some(&name),
                );
                pending.push_back(dep);
            }
        }
    }
    for e in &entities {
        for name in &e.files {
            let degree = if e.degree == "direto" {
                "transitivo"
            } else {
                e.degree
            };
            file(
                &mut files,
                name,
                degree,
                format!("fonte de {}", e.id),
                &e.requirements[0],
            );
        }
        if e.kind != "requisito" && e.degree != "desconhecido" && e.files.is_empty() {
            gaps.push((
                e.id.clone(),
                "nó afetado sem fonte: implementação não localizada".into(),
            ));
        }
    }
    for t in arr(contract, "tarefas") {
        if arr(t, "escopo").is_empty() {
            gaps.push((
                format!("tarefa:{}", s(t, "id")),
                "tarefa sem escopo de arquivos declarado".into(),
            ));
        }
    }
    if truncated {
        gaps.push((
            s(contract, "id").into(),
            format!("análise cortada na profundidade {depth}"),
        ));
    }
    // unique by (item, reason), keeping the position of the first and the value of the last (like a dict)
    let mut unique: Vec<(String, String)> = Vec::new();
    for g in gaps {
        if !unique.contains(&g) {
            unique.push(g);
        }
    }
    entities.sort_by(|a, b| {
        (strength(a.degree), a.path.len(), &a.id).cmp(&(strength(b.degree), b.path.len(), &b.id))
    });
    files.sort_by(|a, b| a.0.cmp(&b.0));
    json!({
        "change": s(contract, "id"), "revisao": revision, "hash": hash, "profundidade": depth,
        "entidades": entities.iter().map(|e| json!({"id": e.id, "tipo": e.kind, "titulo": e.title, "grau": e.degree, "caminho": e.path,
            "motivo": e.reason, "requisitos": e.requirements, "fontes": e.files})).collect::<Vec<_>>(),
        "arquivos": files.iter().map(|f| json!({"arquivo": f.0, "grau": f.1, "via": f.2, "requisitos": f.3})).collect::<Vec<_>>(),
        "lacunas": unique.iter().map(|(i, m)| json!({"item": i, "motivo": m})).collect::<Vec<_>>(),
        "truncado": truncated,
        "completo": if unique.is_empty() { Value::Null } else { Value::Bool(false) },
        "aviso": "A análise cobre só o que o grafo e as specs conhecem; ausência de resultado não prova ausência de impacto.",
    })
}

// ------------------------------------------------------------------ conflicts

struct Profile {
    ops: Vec<(String, HashSet<String>)>,
    names: Vec<((String, String), String)>,
    depends: Vec<(String, Vec<String>)>,
    files: HashSet<String>,
    nodes: HashSet<String>,
    texts: Vec<(String, HashSet<String>)>,
}

fn profile(contract: &Value) -> Profile {
    let mut p = Profile {
        ops: vec![],
        names: vec![],
        depends: vec![],
        files: HashSet::new(),
        nodes: HashSet::new(),
        texts: vec![],
    };
    for d in arr(contract, "deltas") {
        let r = requirement_ref(s(d, "capacidade"), s(d, "requisito"));
        match p.ops.iter_mut().find(|(k, _)| *k == r) {
            Some((_, set)) => {
                set.insert(s(d, "operacao").into());
            }
            None => p
                .ops
                .push((r.clone(), HashSet::from([s(d, "operacao").to_string()]))),
        }
        let name = d
            .get("novoNome")
            .or_else(|| d.get("nome"))
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty());
        if let Some(n) = name {
            let k = (s(d, "capacidade").to_string(), text::key(n));
            match p.names.iter_mut().find(|(x, _)| *x == k) {
                Some(e) => e.1 = r.clone(),
                None => p.names.push((k, r.clone())),
            }
        }
        let c = d.get("conteudo").cloned().unwrap_or(json!({}));
        for dep in strs(&c, "depende") {
            match p.depends.iter_mut().find(|(k, _)| *k == dep) {
                Some((_, v)) => {
                    if !v.contains(&r) {
                        v.push(r.clone())
                    }
                }
                None => p.depends.push((dep, vec![r.clone()])),
            }
        }
        p.files.extend(arr(&c, "fontes").iter().filter_map(file_of));
        p.nodes.extend(strs(&c, "nos"));
        if let Some(st) = c
            .get("enunciado")
            .and_then(Value::as_str)
            .filter(|x| !x.is_empty())
        {
            let words: HashSet<String> = text::normalize(st)
                .split_whitespace()
                .map(String::from)
                .collect();
            match p.texts.iter_mut().find(|(k, _)| *k == r) {
                Some(e) => e.1 = words,
                None => p.texts.push((r.clone(), words)),
            }
        }
    }
    for t in arr(contract, "tarefas") {
        p.files.extend(strs(t, "escopo"));
    }
    p
}

fn identify(kind: &str, target: &str, a: &(String, i64), b: Option<&(String, i64)>) -> String {
    let mut who: Vec<String> = [Some(a), b]
        .into_iter()
        .flatten()
        .map(|x| format!("{}@{}", x.0, x.1))
        .collect();
    who.sort();
    let mut parts = vec![kind.to_string(), target.to_string()];
    parts.extend(who);
    let h = format!("{:x}", Sha256::digest(parts.join("|").as_bytes()));
    format!("cf-{}", &h[..12])
}

/// Conflicts of `target` (`{contrato, estado}`) with the baseline and the other active Changes. A structural conflict
/// blocks (other people's drafts only warn); overlapping files, nodes or text is a warning to review, not proof.
pub fn conflicts(
    target: &Value,
    others: &[Value],
    specs: &Specs,
    resolutions: &Value,
) -> Vec<Value> {
    let contract = &target["contrato"];
    let state = &target["estado"];
    let me = (
        s(contract, "id").to_string(),
        state["revisao"].as_i64().unwrap_or(0),
    );
    if !ACTIVE.contains(&s(state, "estado")) {
        return vec![]; // archived or cancelled no longer competes
    }
    let mine = profile(contract);
    let mut out: Vec<Value> = Vec::new();
    let mut add = |kind: &str,
                   severity: &str,
                   target_ref: &str,
                   message: String,
                   other: Option<&Value>,
                   requirement: Option<&str>| {
        let who = other.map(|o| {
            (
                s(&o["contrato"], "id").to_string(),
                o["estado"]["revisao"].as_i64().unwrap_or(0),
            )
        });
        let id = identify(kind, target_ref, &me, who.as_ref());
        let (mut severity, mut message) = (severity.to_string(), message);
        if other.is_some_and(|o| s(&o["estado"], "estado") == "rascunho")
            && severity == "bloqueante"
        {
            severity = "aviso".into();
            message.push_str(" (a outra Change ainda é rascunho)");
        }
        let mut item = Map::new();
        item.insert("id".into(), id.clone().into());
        item.insert("tipo".into(), kind.into());
        item.insert("gravidade".into(), severity.clone().into());
        item.insert("mensagem".into(), message.into());
        item.insert(
            "outras".into(),
            json!(who.iter().map(|w| w.0.clone()).collect::<Vec<_>>()),
        );
        if let Some(r) = requirement {
            item.insert("requisito".into(), r.into());
        }
        let res = resolutions.get(&id).filter(|r| !r.is_null());
        if let Some(res) = res {
            item.insert("resolucao".into(), res.clone());
        }
        let resolved = res.is_some_and(|r| {
            other.is_some() && r.get("precedente").and_then(Value::as_str) == Some(me.0.as_str())
        });
        item.insert(
            "bloqueia".into(),
            (severity == "bloqueante" && !resolved).into(),
        );
        out.push(Value::Object(item));
    };
    for d in arr(contract, "deltas") {
        if s(d, "operacao") == "adicionar" {
            continue;
        }
        let r = requirement_ref(s(d, "capacidade"), s(d, "requisito"));
        let spec = specs.get(s(d, "capacidade"));
        let current = requirement_of(spec, s(d, "requisito"));
        if let Some(cur) = current {
            if d.get("base").and_then(|b| b.get("hash")) != cur.get("hash") {
                add(
                    "baseline-divergente",
                    "bloqueante",
                    &r,
                    format!(
                        "{r} mudou na baseline (revisão vigente {}): exige rebase",
                        cur["revisao"]
                    ),
                    None,
                    Some(&r),
                );
            }
        } else if spec.is_some_and(|sp| {
            arr(sp, "removidos")
                .iter()
                .any(|x| s(x, "id") == s(d, "requisito"))
        }) {
            add(
                "baseline-divergente",
                "bloqueante",
                &r,
                format!("{r} foi removido da baseline: exige rebase"),
                None,
                Some(&r),
            );
        }
    }
    let deps: HashMap<String, Vec<String>> = others
        .iter()
        .chain(std::iter::once(target))
        .map(|o| {
            (
                s(&o["contrato"], "id").to_string(),
                strs(&o["contrato"], "dependencias"),
            )
        })
        .collect();
    fn depends(
        deps: &HashMap<String, Vec<String>>,
        a: &str,
        b: &str,
        seen: &mut Vec<String>,
    ) -> bool {
        deps.get(a).is_some_and(|list| {
            list.iter().any(|d| {
                d == b || {
                    if seen.contains(d) {
                        false
                    } else {
                        seen.push(d.clone());
                        depends(deps, d, b, seen)
                    }
                }
            })
        })
    }
    for other in others {
        let oid = s(&other["contrato"], "id").to_string();
        if oid == me.0 || !ACTIVE.contains(&s(&other["estado"], "estado")) {
            continue;
        }
        if depends(&deps, &me.0, &oid, &mut vec![]) || depends(&deps, &oid, &me.0, &mut vec![]) {
            continue; // the order between them is declared: the dependent only moves after the other is archived
        }
        let theirs = profile(&other["contrato"]);
        let mut common: Vec<&String> = mine
            .ops
            .iter()
            .map(|(k, _)| k)
            .filter(|k| theirs.ops.iter().any(|(t, _)| t == *k))
            .collect();
        common.sort();
        for r in common {
            let a = &mine.ops.iter().find(|(k, _)| k == r).unwrap().1;
            let b = &theirs.ops.iter().find(|(k, _)| k == r).unwrap().1;
            if a.contains("adicionar") || b.contains("adicionar") {
                add(
                    "identidade-duplicada",
                    "bloqueante",
                    r,
                    format!("{oid} também usa a identidade {r}"),
                    Some(other),
                    Some(r),
                );
            } else if a.contains("remover") || b.contains("remover") {
                let who = if a.contains("remover") {
                    "esta Change remove".to_string()
                } else {
                    format!("{oid} remove")
                };
                add(
                    "remocao-incompativel",
                    "bloqueante",
                    r,
                    format!("{r}: {who} um requisito que a outra altera (com {oid})"),
                    Some(other),
                    Some(r),
                );
            } else {
                add(
                    "requisito-concorrente",
                    "bloqueante",
                    r,
                    format!("{oid} altera o mesmo requisito {r}"),
                    Some(other),
                    Some(r),
                );
            }
        }
        let mut names: Vec<&(String, String)> = mine
            .names
            .iter()
            .map(|(k, _)| k)
            .filter(|k| theirs.names.iter().any(|(t, _)| t == *k))
            .collect();
        names.sort();
        for k in names {
            let a = &mine.names.iter().find(|(x, _)| x == k).unwrap().1;
            let b = &theirs.names.iter().find(|(x, _)| x == k).unwrap().1;
            if a != b {
                add(
                    "identidade-duplicada",
                    "bloqueante",
                    &format!("{}:{}", k.0, k.1),
                    format!("{oid} usa o mesmo nome de requisito em {}: '{}'", k.0, k.1),
                    Some(other),
                    None,
                );
            }
        }
        let mut theirs_deps = theirs.depends.clone();
        theirs_deps.sort();
        for (r, who) in &theirs_deps {
            if mine
                .ops
                .iter()
                .any(|(k, ops)| k == r && ops.contains("remover"))
            {
                let mut w = who.clone();
                w.sort();
                add(
                    "dependencia-removida",
                    "bloqueante",
                    r,
                    format!(
                        "esta Change remove {r}, do qual {} ({oid}) depende",
                        w.join(", ")
                    ),
                    Some(other),
                    Some(r),
                );
            }
        }
        let mut my_deps = mine.depends.clone();
        my_deps.sort();
        for (r, who) in &my_deps {
            if theirs
                .ops
                .iter()
                .any(|(k, ops)| k == r && ops.contains("remover"))
            {
                let mut w = who.clone();
                w.sort();
                add(
                    "dependencia-removida",
                    "bloqueante",
                    r,
                    format!("{oid} remove {r}, do qual {} depende", w.join(", ")),
                    Some(other),
                    Some(r),
                );
            }
        }
        let mut files: Vec<&String> = mine.files.intersection(&theirs.files).collect();
        files.sort();
        if !files.is_empty() {
            let shown: Vec<&str> = files.iter().take(5).map(|s| s.as_str()).collect();
            let joined: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
            add(
                "sobreposicao-arquivos",
                "aviso",
                &joined.join(","),
                format!(
                    "{oid} cita os mesmos arquivos: {} (sobreposição, não conflito comprovado)",
                    shown.join(", ")
                ),
                Some(other),
                None,
            );
        }
        let mut nodes: Vec<&String> = mine.nodes.intersection(&theirs.nodes).collect();
        nodes.sort();
        if !nodes.is_empty() {
            let shown: Vec<&str> = nodes.iter().take(5).map(|s| s.as_str()).collect();
            let joined: Vec<&str> = nodes.iter().map(|s| s.as_str()).collect();
            add(
                "sobreposicao-nos",
                "aviso",
                &joined.join(","),
                format!("{oid} cita os mesmos nós: {}", shown.join(", ")),
                Some(other),
                None,
            );
        }
        let mut my_texts = mine.texts.iter().collect::<Vec<_>>();
        my_texts.sort_by(|a, b| a.0.cmp(&b.0));
        let mut their_texts = theirs.texts.iter().collect::<Vec<_>>();
        their_texts.sort_by(|a, b| a.0.cmp(&b.0));
        for (r, t) in &my_texts {
            for (r2, t2) in &their_texts {
                if r != r2 && !t.is_empty() && !t2.is_empty() {
                    let inter = t.intersection(t2).count() as f64;
                    let union = t.union(t2).count() as f64;
                    if inter / union >= 0.7 {
                        add(
                            "texto-semelhante",
                            "aviso",
                            &format!("{r}~{r2}"),
                            format!(
                                "enunciados parecidos: {r} e {r2} ({oid}); confira se não se contradizem"
                            ),
                            Some(other),
                            Some(r),
                        );
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| {
        (
            !a["bloqueia"].as_bool().unwrap_or(false),
            s(a, "tipo"),
            s(a, "id"),
        )
            .cmp(&(
                !b["bloqueia"].as_bool().unwrap_or(false),
                s(b, "tipo"),
                s(b, "id"),
            ))
    });
    out
}
