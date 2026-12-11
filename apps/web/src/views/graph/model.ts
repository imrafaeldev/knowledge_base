// Modelo puro do grafo (porte de busca.js, dados.js, lentes.js, exploracao.js e grupos.js do viewer), sem DOM e sem
// cytoscape: índices, status efetivo, saúde, lentes, filtros com contagem facetada, impacto, caminho, vizinhos a dois
// saltos, agrupamento (Louvain determinístico), agregação de arestas e hubs. Tudo é calculado uma vez por troca de
// dados ou de filtro (a tela memoriza) e nunca a cada quadro.
import type { CanvasIndexEntry, Edge, Graph, Node, Schema } from "../../api";
import { relationLabel, T, typeLabel } from "../../i18n";

// ------------------------------------------------------------------ vocabulário

export type StatusId = "active" | "expired" | "suspect" | "obsolete";
export const STATUSES: StatusId[] = ["active", "expired", "suspect", "obsolete"];
export const DEFAULT_STATUS: StatusId[] = ["active", "expired", "suspect"];

export type Category = "dependency" | "production" | "structure" | "knowledge" | "contextual";
export const CATEGORIES: Category[] = ["dependency", "production", "structure", "knowledge", "contextual"];

/** Categoria de cada relação (CATEGORIA do viewer). */
export const CATEGORY: Record<string, Category> = {
  "depends-on": "dependency",
  calls: "dependency",
  consumes: "dependency",
  "persists-to": "dependency",
  publishes: "production",
  exposes: "production",
  "part-of": "structure",
  implements: "structure",
  "applies-rule": "knowledge",
  "decided-by": "knowledge",
  "documented-in": "knowledge",
  "related-to": "contextual",
  replaces: "contextual",
};
export const categoryOf = (type: string): Category => CATEGORY[type] ?? "contextual";

/** Token de cor da categoria (themes.css) e forma da seta (SETA_CAT do viewer). */
export const CATEGORY_TOKEN: Record<Category, string> = {
  dependency: "--cat-dependencia",
  production: "--cat-producao",
  structure: "--cat-estrutura",
  knowledge: "--cat-conhecimento",
  contextual: "--cat-contextual",
};
export const CATEGORY_ARROW: Record<Category, string> = {
  dependency: "triangle",
  production: "triangle-backcurve",
  structure: "diamond",
  knowledge: "vee",
  contextual: "triangle-tee",
};

/** DO: mudança no destino afeta a origem; OD: na origem afeta o destino; BOTH: os dois; NONE: não propaga. */
type Propagation = "DO" | "OD" | "BOTH" | "NONE";
export const PROPAGATION: Record<string, Propagation> = {
  "depends-on": "DO",
  calls: "DO",
  consumes: "DO",
  "persists-to": "DO",
  implements: "DO",
  "applies-rule": "DO",
  "decided-by": "DO",
  "part-of": "OD",
  "documented-in": "OD",
  publishes: "BOTH",
  exposes: "BOTH",
  "related-to": "NONE",
  replaces: "NONE",
};
export const defaultImpactTypes = () => Object.keys(PROPAGATION).filter((t) => PROPAGATION[t] !== "NONE");

/** Fontes verificáveis (procedência). */
const VERIFIABLE = new Set(["code", "doc"]);
export const NO_DOMAIN = "sem-dominio";
const DAY = 86_400_000;
export const HUB_DEFAULT = 12;
/** folhas acima disso recolhem sozinhas (FOLHAS_COLAPSO) */
export const AUTO_COLLAPSE = 30;
export const LIMIT_DEFAULT = 600;

// ------------------------------------------------------------------ índice

export interface GraphIndex {
  graph: Graph;
  schema: Schema;
  now: number;
  nodes: Map<string, Node>;
  edges: Map<string, Edge>;
  edgesOf: Map<string, Edge[]>;
  degree: Map<string, number>;
  status: Map<string, StatusId>;
  /** limiar de alto grau: max(8, p90 do grau) */
  highDegree: number;
  domains: string[];
  domainName: (id?: string) => string;
  tagFreq: Map<string, number>;
  reposOf: Map<string, string[]>;
  canvasesOf: Map<string, CanvasIndexEntry[]>;
  /** autores mais frequentes (lente Autor) */
  authors: string[];
  bands: Map<string, Map<string, Band>>;
  /** instante mais recente entre criações, atualizações e validações */
  updatedAt?: string;
}

export function effectiveStatus(item: { cycle: { status: string; nextReviewAt: string } }, now: number): StatusId {
  const s = item.cycle.status;
  if (s === "obsolete" || s === "suspect") return s;
  const next = +new Date(item.cycle.nextReviewAt);
  return !isNaN(next) && next <= now ? "expired" : "active";
}

export function authorOf(n: Node): string | null {
  if (n.provenance?.updatedBy) return n.provenance.updatedBy;
  if (n.provenance?.createdBy) return n.provenance.createdBy;
  const h = (n.cycle.history ?? []).filter((e) => e.by).sort((a, b) => a.at.localeCompare(b.at));
  return h.length ? h[h.length - 1].by! : null;
}

function reposOfNode(n: Node): string[] {
  const out = new Set<string>();
  for (const s of n.sources ?? []) if (s.repo) out.add(s.repo);
  return [...out].sort();
}

/** Ids legados citados por canvases e pelo diário → ids atuais. */
export type IdResolver = (id: string) => string;

export function buildIndex(graph: Graph, schema: Schema, canvases: CanvasIndexEntry[], resolve: IdResolver, now = Date.now()): GraphIndex {
  const nodes = new Map(graph.nodes.map((n) => [n.id, n]));
  const edges = new Map(graph.edges.map((e) => [e.id, e]));
  const edgesOf = new Map<string, Edge[]>(graph.nodes.map((n) => [n.id, []]));
  const degree = new Map<string, number>(graph.nodes.map((n) => [n.id, 0]));
  for (const e of graph.edges) {
    for (const end of e.from === e.to ? [e.from] : [e.from, e.to]) {
      if (!edgesOf.has(end)) continue;
      edgesOf.get(end)!.push(e);
      degree.set(end, degree.get(end)! + 1);
    }
  }
  const status = new Map<string, StatusId>();
  let updated = "";
  const bump = (iso?: string) => {
    if (iso && iso > updated) updated = iso;
  };
  for (const item of [...graph.nodes, ...graph.edges]) {
    status.set(item.id, effectiveStatus(item, now));
    bump(item.provenance?.updatedAt);
    bump(item.cycle.createdAt);
    bump(item.cycle.validatedAt);
  }
  const degrees = [...degree.values()].sort((a, b) => a - b);
  const p90 = degrees.length ? degrees[Math.min(degrees.length - 1, Math.floor(degrees.length * 0.9))] : 0;
  const tagFreq = new Map<string, number>();
  for (const n of graph.nodes) for (const t of n.tags ?? []) tagFreq.set(t, (tagFreq.get(t) ?? 0) + 1);
  const domains = schema.domains.map((d) => d.id);
  const names = new Map(schema.domains.map((d) => [d.id, d.name]));
  const canvasesOf = new Map<string, CanvasIndexEntry[]>();
  for (const c of canvases) {
    for (const raw of c.nos ?? []) {
      const id = resolve(raw);
      if (!canvasesOf.has(id)) canvasesOf.set(id, []);
      if (!canvasesOf.get(id)!.includes(c)) canvasesOf.get(id)!.push(c);
    }
  }
  const authorCount = new Map<string, number>();
  for (const n of graph.nodes) {
    const a = authorOf(n);
    if (a) authorCount.set(a, (authorCount.get(a) ?? 0) + 1);
  }
  const authors = [...authorCount]
    .sort((x, y) => y[1] - x[1] || (x[0] < y[0] ? -1 : 1))
    .slice(0, 7)
    .map(([a]) => a);
  return {
    graph,
    schema,
    now,
    nodes,
    edges,
    edgesOf,
    degree,
    status,
    highDegree: Math.max(8, p90),
    domains,
    domainName: (id) => (id && names.get(id)) || T.graph.noDomain,
    tagFreq,
    reposOf: new Map(graph.nodes.map((n) => [n.id, reposOfNode(n)])),
    canvasesOf,
    authors,
    bands: new Map(),
    updatedAt: updated || undefined,
  };
}

export const domainOf = (n: Node) => n.domain || NO_DOMAIN;

export interface Health {
  status: StatusId;
  high: boolean;
  critical: boolean;
  badge: "" | "critical" | "suspect" | "expired";
}

export function health(idx: GraphIndex, n: Node): Health {
  const status = idx.status.get(n.id) ?? "active";
  const high = (idx.degree.get(n.id) ?? 0) >= idx.highDegree;
  const critical = high && (status === "expired" || status === "suspect");
  return { status, high, critical, badge: critical ? "critical" : status === "suspect" ? "suspect" : status === "expired" ? "expired" : "" };
}

// ------------------------------------------------------------------ lentes (lentes.js)

export type LensId = "tipo" | "confianca" | "idade" | "procedencia" | "autor" | "cobertura";
export const LENSES: LensId[] = ["tipo", "confianca", "idade", "procedencia", "autor", "cobertura"];
export const lensActive = (lens: string) => lens !== "tipo";

export interface Band {
  id: string;
  label: string;
  order: number;
  risk: boolean;
  /** token de cor (`--lente-1`, `--st-vencido`, `--tipo-…`) */
  token: string;
  /** descrição do valor do nó (inspector) */
  value: string;
  /** todas as faixas do nó (a cobertura admite várias) */
  ids: string[];
}

type BandDef = Omit<Band, "value" | "ids">;
const B = (id: string, label: string, order: number, token: string, risk = false): BandDef => ({ id, label, order, token, risk });
const TYPE_TOKEN = (t: string) => `--tipo-${TYPE_SLUG[t] ?? "outro"}`;
const TYPE_SLUG: Record<string, string> = {
  service: "servico",
  module: "modulo",
  file: "arquivo",
  concept: "conceito",
  "business-rule": "regra-negocio",
  flow: "fluxo",
  endpoint: "endpoint",
  event: "evento",
  table: "tabela",
  decision: "decisao",
  research: "pesquisa",
  runbook: "runbook",
};
export const typeToken = TYPE_TOKEN;

function fixedBands(lens: LensId): BandDef[] {
  const L = T.graph.lensBands;
  switch (lens) {
    case "confianca":
      return [
        B("consolidado", L.consolidated, 0, "--lente-1"),
        B("ativo", L.active, 1, "--lente-2"),
        B("sem-revisao", L.unreviewed, 2, "--lente-5"),
        B("vencido", L.expired, 3, "--st-vencido", true),
        B("suspeito", L.suspect, 4, "--st-suspeito", true),
        B("obsoleto", L.obsolete, 5, "--st-obsoleto"),
      ];
    case "idade":
      return [
        B("0-7", L.age7, 0, "--lente-1"),
        B("8-30", L.age30, 1, "--lente-2"),
        B("31-90", L.age90, 2, "--lente-3"),
        B("90+", L.ageOld, 3, "--lente-4", true),
        B("sem-data", L.ageNone, 4, "--texto-3", true),
      ];
    case "procedencia":
      return [
        B("alta", L.provHigh, 0, "--lente-1"),
        B("media", L.provMid, 1, "--lente-2"),
        B("baixa", L.provLow, 2, "--lente-3"),
        B("nenhuma", L.provNone, 3, "--lente-4"),
        B("sem-fontes", L.provNoSources, 4, "--texto-3"),
      ];
    case "cobertura":
      return [
        B("ilhado", L.isolated, 0, "--st-suspeito", true),
        B("sem-dominio", L.noDomain, 1, "--st-vencido", true),
        B("sem-canvas", L.noCanvas, 2, "--texto-3"),
        B("sem-apelidos", L.noAliases, 3, "--lente-2"),
        B("completo", L.complete, 4, "--lente-1"),
      ];
    default:
      return [];
  }
}

/** Faixas da lente na ordem da legenda. */
export function lensBands(idx: GraphIndex, lens: LensId): BandDef[] {
  if (lens === "autor") {
    const list = idx.authors.map((a, i) => B(`autor:${a}`, a, i, `--dom-${i + 1}`));
    list.push(B("outros", T.graph.lensBands.otherAuthors, list.length, "--texto-3"), B("desconhecido", T.graph.lensBands.unknownAuthor, list.length + 1, "--lente-5"));
    return list;
  }
  if (lens === "tipo") {
    return [...new Set(idx.graph.nodes.map((n) => n.type))].sort().map((t, i) => B(t, typeLabel(t), i, TYPE_TOKEN(t)));
  }
  return fixedBands(lens);
}

function daysSinceValidation(n: Node, now: number): number | null {
  const t = +new Date(n.cycle.validatedAt);
  if (isNaN(t)) return null;
  return Math.max(0, Math.floor((now - t) / DAY));
}

export function provenanceOf(n: Node) {
  const all = n.sources ?? [];
  const ok = all.filter((s) => VERIFIABLE.has(s.kind)).length;
  return { ok, total: all.length, pct: all.length ? Math.round((ok / all.length) * 100) : 0 };
}

function coverageGaps(idx: GraphIndex, n: Node): string[] {
  const gaps: string[] = [];
  if ((idx.degree.get(n.id) ?? 0) === 0) gaps.push("ilhado");
  if (!n.domain) gaps.push("sem-dominio");
  if (!idx.canvasesOf.has(n.id)) gaps.push("sem-canvas");
  if (!n.aliases?.length) gaps.push("sem-apelidos");
  return gaps;
}

function computeBand(idx: GraphIndex, n: Node, lens: LensId): Band {
  const V = T.graph.lensValue;
  const find = (id: string) => lensBands(idx, lens).find((b) => b.id === id)!;
  const make = (def: BandDef, value: string, ids?: string[]): Band => ({ ...def, value, ids: ids ?? [def.id] });
  switch (lens) {
    case "tipo":
      return make(B(n.type, typeLabel(n.type), 0, TYPE_TOKEN(n.type)), typeLabel(n.type));
    case "confianca": {
      const st = idx.status.get(n.id) ?? "active";
      const level = n.cycle.level ?? 0;
      const id = st === "active" ? (level >= 3 ? "consolidado" : level >= 1 ? "ativo" : "sem-revisao") : STATUS_BAND[st];
      return make(find(id), V.confidence(st, level));
    }
    case "idade": {
      const d = daysSinceValidation(n, idx.now);
      if (d === null) return make(find("sem-data"), V.noValidation);
      const id = d <= 7 ? "0-7" : d <= 30 ? "8-30" : d <= 90 ? "31-90" : "90+";
      return make(find(id), V.age(d));
    }
    case "procedencia": {
      const p = provenanceOf(n);
      if (!p.total) return make(find("sem-fontes"), V.noSources);
      const id = p.pct >= 75 ? "alta" : p.pct >= 50 ? "media" : p.pct >= 1 ? "baixa" : "nenhuma";
      return make(find(id), V.provenance(p.ok, p.total, p.pct));
    }
    case "autor": {
      const a = authorOf(n);
      const id = !a ? "desconhecido" : idx.authors.includes(a) ? `autor:${a}` : "outros";
      return make(find(id), a ?? V.noAuthor);
    }
    case "cobertura": {
      const gaps = coverageGaps(idx, n);
      return make(find(gaps[0] ?? "completo"), gaps.length ? gaps.map((g) => V.gap[g]).join(", ") : V.noGaps, gaps.length ? gaps : ["completo"]);
    }
  }
}

const STATUS_BAND: Record<StatusId, string> = { active: "ativo", expired: "vencido", suspect: "suspeito", obsolete: "obsoleto" };

/** Faixa do nó na lente; o mapa de todos os nós é calculado uma vez por lente. */
export function bandOf(idx: GraphIndex, n: Node, lens: LensId): Band {
  let m = idx.bands.get(lens);
  if (!m) {
    m = new Map(idx.graph.nodes.map((x) => [x.id, computeBand(idx, x, lens)]));
    idx.bands.set(lens, m);
  }
  return m.get(n.id) ?? computeBand(idx, n, lens);
}

// ------------------------------------------------------------------ filtros e contagem facetada (dados.js)

export interface Filters {
  status: string[];
  types: string[];
  rel: string[];
  tags: string[];
  repos: string[];
  domains: string[];
  levelMin: number;
  levelMax: number;
  prox: number;
  due: number | null;
  limit: number;
  lens: LensId;
  band: string;
}

interface Criteria {
  st: StatusId;
  status: boolean;
  types: boolean;
  tags: boolean;
  repos: boolean;
  domains: boolean;
  band: boolean;
  rest: boolean;
}

/** `tarefa-<id>` (dados importados) e `task-<id>` marcam a mesma tarefa. */
export const canonicalTag = (tag: string) => tag.replace(/^tarefa-/, "task-");

function criteria(idx: GraphIndex, n: Node, f: Filters): Criteria {
  const st = idx.status.get(n.id) ?? "active";
  let due = true;
  if (f.due !== null) {
    const limit = idx.now + f.due * DAY;
    due = !(st === "obsolete" || +new Date(n.cycle.nextReviewAt) > limit);
  }
  return {
    st,
    status: f.status.includes(st),
    types: !f.types.length || f.types.includes(n.type),
    tags: !f.tags.length || (n.tags ?? []).some((t) => f.tags.some((x) => canonicalTag(x) === canonicalTag(t))),
    repos: !f.repos.length || (idx.reposOf.get(n.id) ?? []).some((r) => f.repos.includes(r)),
    domains: !f.domains.length || f.domains.includes(domainOf(n)),
    band: !lensActive(f.lens) || !f.band || bandOf(idx, n, f.lens).ids.includes(f.band),
    rest: n.cycle.level >= f.levelMin && n.cycle.level <= f.levelMax && due,
  };
}

export function passes(idx: GraphIndex, n: Node, f: Filters): boolean {
  const c = criteria(idx, n, f);
  return c.status && c.types && c.tags && c.repos && c.domains && c.band && c.rest;
}

function edgePasses(idx: GraphIndex, e: Edge, f: Filters, visible: Set<string>): boolean {
  if (!visible.has(e.from) || !visible.has(e.to)) return false;
  if (f.rel.length && !f.rel.includes(e.type)) return false;
  if (e.proximity < f.prox) return false;
  return idx.status.get(e.id) !== "obsolete" || f.status.includes("obsolete");
}

export interface Visible {
  visible: Set<string>;
  edges: Edge[];
  /** nós que atendem aos filtros (antes do limite) */
  total: number;
  cut: boolean;
}

/** Nós e arestas visíveis: filtros, limite por grau e os nós forçados (seleção, modo, canvas). */
export function computeVisible(idx: GraphIndex, f: Filters, forced: Set<string>): Visible {
  let ids = idx.graph.nodes.filter((n) => passes(idx, n, f)).map((n) => n.id);
  const total = ids.length;
  let cut = false;
  if (ids.length > f.limit) {
    cut = true;
    ids = ids.sort((a, b) => idx.degree.get(b)! - idx.degree.get(a)! || (a < b ? -1 : 1)).slice(0, f.limit);
  }
  const visible = new Set(ids);
  for (const id of forced) if (idx.nodes.has(id)) visible.add(id);
  const edges = idx.graph.edges.filter((e) => edgePasses(idx, e, f, visible));
  return { visible, edges, total, cut };
}

export type Facets = Record<"status" | "types" | "rel" | "tags" | "repos" | "domains" | "band", Record<string, number>>;

/** Quantos itens ficariam visíveis com cada valor, dados os demais filtros. */
export function facets(idx: GraphIndex, f: Filters): Facets {
  const res: Facets = { status: {}, types: {}, rel: {}, tags: {}, repos: {}, domains: {}, band: {} };
  const withLens = lensActive(f.lens);
  const add = (o: Record<string, number>, k: string) => {
    o[k] = (o[k] ?? 0) + 1;
  };
  const ok = new Set<string>();
  const keys = ["status", "types", "tags", "repos", "domains", "band", "rest"] as const;
  for (const n of idx.graph.nodes) {
    const c = criteria(idx, n, f);
    const fails = keys.filter((k) => !c[k]);
    if (!fails.length) {
      ok.add(n.id);
      add(res.status, c.st);
      add(res.types, n.type);
      add(res.domains, domainOf(n));
      for (const t of n.tags ?? []) add(res.tags, t);
      for (const r of idx.reposOf.get(n.id) ?? []) add(res.repos, r);
      if (withLens) for (const b of bandOf(idx, n, f.lens).ids) add(res.band, b);
    } else if (fails.length === 1) {
      const k = fails[0];
      if (k === "status") add(res.status, c.st);
      else if (k === "types") add(res.types, n.type);
      else if (k === "tags") for (const t of n.tags ?? []) add(res.tags, t);
      else if (k === "repos") for (const r of idx.reposOf.get(n.id) ?? []) add(res.repos, r);
      else if (k === "domains") add(res.domains, domainOf(n));
      else if (k === "band" && withLens) for (const b of bandOf(idx, n, f.lens).ids) add(res.band, b);
    }
  }
  for (const e of idx.graph.edges) {
    if (!ok.has(e.from) || !ok.has(e.to) || e.proximity < f.prox) continue;
    if (idx.status.get(e.id) === "obsolete" && !f.status.includes("obsolete")) continue;
    add(res.rel, e.type);
  }
  return res;
}

// ------------------------------------------------------------------ exploração (exploracao.js)

function usable(idx: GraphIndex, e: Edge, includeObsolete: boolean): boolean {
  if (!includeObsolete && idx.status.get(e.id) === "obsolete") return false;
  const a = idx.nodes.get(e.from);
  const b = idx.nodes.get(e.to);
  if (!a || !b) return false;
  if (!includeObsolete && (idx.status.get(a.id) === "obsolete" || idx.status.get(b.id) === "obsolete")) return false;
  return e.from !== e.to;
}

export type Direction = "impactados" | "dependencias";

export interface ImpactResult {
  root: string;
  direction: Direction;
  depth: number;
  nodes: Map<string, { depth: number; pred: string; edge: Edge }>;
  truncated: boolean;
}

export function impact(idx: GraphIndex, id: string, opts: { direction: Direction; depth: number; types?: string[] | null; includeObsolete?: boolean }): ImpactResult {
  const depth = Math.max(1, Math.min(6, Math.floor(opts.depth)));
  const allowed = new Set(opts.types ?? defaultImpactTypes());
  const incl = !!opts.includeObsolete;
  const next = (node: string) => {
    const out: { v: string; e: Edge }[] = [];
    for (const e of idx.edgesOf.get(node) ?? []) {
      if (!allowed.has(e.type) || !usable(idx, e, incl)) continue;
      let p = PROPAGATION[e.type] ?? "BOTH";
      if (p === "NONE") p = "BOTH";
      const isTo = e.to === node;
      const isFrom = e.from === node;
      if (opts.direction === "impactados") {
        if (isTo && (p === "DO" || p === "BOTH")) out.push({ v: e.from, e });
        if (isFrom && (p === "OD" || p === "BOTH")) out.push({ v: e.to, e });
      } else {
        if (isFrom && (p === "DO" || p === "BOTH")) out.push({ v: e.to, e });
        if (isTo && (p === "OD" || p === "BOTH")) out.push({ v: e.from, e });
      }
    }
    return out;
  };
  const nodes = new Map<string, { depth: number; pred: string; edge: Edge }>();
  const seen = new Set([id]);
  let frontier = [id];
  let d = 0;
  while (frontier.length && d < depth) {
    d++;
    const nextFrontier: string[] = [];
    for (const u of frontier) {
      for (const x of next(u)) {
        if (seen.has(x.v)) continue;
        seen.add(x.v);
        nodes.set(x.v, { depth: d, pred: u, edge: x.e });
        nextFrontier.push(x.v);
      }
    }
    nextFrontier.sort();
    frontier = nextFrontier;
  }
  const truncated = d >= depth && frontier.some((u) => next(u).some((x) => !seen.has(x.v)));
  return { root: id, direction: opts.direction, depth, nodes, truncated };
}

/** Cadeia de ids do nó até a raiz da análise (ex.: C → A → B). */
export function chainToRoot(res: ImpactResult, id: string): string[] {
  const out = [id];
  let cur = id;
  while (res.nodes.has(cur)) {
    cur = res.nodes.get(cur)!.pred;
    out.push(cur);
  }
  return out;
}

export interface PathStep {
  edge: Edge;
  from: string;
  to: string;
  reverse: boolean;
}

export interface PathResult {
  kind: "directed" | "undirected" | null;
  steps: PathStep[];
  nodes: string[];
}

function search(idx: GraphIndex, from: string, to: string, directed: boolean, incl: boolean): PathStep[] | null {
  const neighbors = (u: string) => {
    const out: { v: string; e: Edge; reverse: boolean }[] = [];
    for (const e of idx.edgesOf.get(u) ?? []) {
      if (!usable(idx, e, incl)) continue;
      if (e.from === u) out.push({ v: e.to, e, reverse: false });
      else if (!directed && e.to === u) out.push({ v: e.from, e, reverse: true });
    }
    return out;
  };
  const dist = new Map([[from, 0]]);
  let level = [from];
  const levels = [level];
  while (level.length && !dist.has(to)) {
    const next: string[] = [];
    for (const u of level) {
      for (const x of neighbors(u)) {
        if (dist.has(x.v)) continue;
        dist.set(x.v, dist.get(u)! + 1);
        next.push(x.v);
      }
    }
    next.sort();
    level = next;
    if (level.length) levels.push(level);
  }
  if (!dist.has(to)) return null;
  // entre os caminhos mais curtos, o de maior soma de proximidade (desempate determinístico)
  const best = new Map<string, { score: number; pred?: string; e?: Edge; reverse?: boolean }>([[from, { score: 0 }]]);
  for (const lvl of levels) {
    for (const u of lvl) {
      const bu = best.get(u);
      if (!bu) continue;
      for (const x of neighbors(u)) {
        if (dist.get(x.v) !== dist.get(u)! + 1) continue;
        const s = bu.score + (x.e.proximity || 0);
        const bv = best.get(x.v);
        const better = !bv || s > bv.score + 1e-9 || (Math.abs(s - bv.score) <= 1e-9 && (u < bv.pred! || (u === bv.pred && x.e.id < bv.e!.id)));
        if (better) best.set(x.v, { score: s, pred: u, e: x.e, reverse: x.reverse });
      }
    }
  }
  const steps: PathStep[] = [];
  let cur = to;
  while (cur !== from) {
    const b = best.get(cur)!;
    steps.unshift({ edge: b.e!, from: b.pred!, to: cur, reverse: !!b.reverse });
    cur = b.pred!;
  }
  return steps;
}

/** Caminho mais curto: dirigido primeiro e, sem ele, ignorando a direção (ou só sem direção, com `undirected`). */
export function findPath(idx: GraphIndex, from: string, to: string, opts: { includeObsolete?: boolean; undirected?: boolean } = {}): PathResult {
  const empty: PathResult = { kind: null, steps: [], nodes: [] };
  if (!idx.nodes.has(from) || !idx.nodes.has(to)) return empty;
  if (from === to) return { kind: "directed", steps: [], nodes: [from] };
  for (const directed of opts.undirected ? [false] : [true, false]) {
    const steps = search(idx, from, to, directed, !!opts.includeObsolete);
    if (steps) return { kind: directed ? "directed" : "undirected", steps, nodes: [from, ...steps.map((s) => s.to)] };
  }
  return empty;
}

/** Até `limit` nós a dois saltos (sem os vizinhos diretos), com o vizinho intermediário. */
export function twoHop(idx: GraphIndex, id: string, limit = 10): { id: string; via: string; score: number }[] {
  const direct = new Map<string, number>();
  for (const e of idx.edgesOf.get(id) ?? []) {
    if (!usable(idx, e, false)) continue;
    const v = e.from === id ? e.to : e.from;
    if (!direct.has(v) || direct.get(v)! < e.proximity) direct.set(v, e.proximity || 0);
  }
  const cand = new Map<string, { id: string; via: string; score: number }>();
  for (const [d, pd] of direct) {
    for (const e of idx.edgesOf.get(d) ?? []) {
      if (!usable(idx, e, false)) continue;
      const w = e.from === d ? e.to : e.from;
      if (w === id || direct.has(w)) continue;
      const s = pd * (e.proximity || 0);
      const c = cand.get(w);
      if (!c || s > c.score || (s === c.score && d < c.via)) cand.set(w, { id: w, via: d, score: s });
    }
  }
  return [...cand.values()].sort((x, y) => y.score - x.score || (x.id < y.id ? -1 : 1)).slice(0, limit);
}

/** Cadeia de "parte de" a partir do nó (maior proximidade, desempate por id), até 4 níveis. */
export function partOfChain(idx: GraphIndex, id: string): string[] {
  const chain = [id];
  let cur = id;
  for (let k = 0; k < 4; k++) {
    const next = (idx.edgesOf.get(cur) ?? [])
      .filter((e) => e.from === cur && e.type === "part-of" && !chain.includes(e.to))
      .sort((a, b) => b.proximity - a.proximity || (a.to < b.to ? -1 : 1))[0];
    if (!next) break;
    chain.push(next.to);
    cur = next.to;
  }
  return chain;
}

// ------------------------------------------------------------------ agrupamento (grupos.js)

export type GroupMode = "nenhum" | "dominio" | "repo" | "tipo" | "tag" | "comunidade";
export const GROUP_MODES: GroupMode[] = ["nenhum", "dominio", "repo", "tipo", "tag", "comunidade"];

export function mainRepo(n: Node): string {
  const count = new Map<string, number>();
  for (const s of n.sources ?? []) if (s.repo) count.set(s.repo, (count.get(s.repo) ?? 0) + 1);
  if (!count.size) return "workspace";
  return [...count].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))[0][0];
}

function mainTag(n: Node, freq: Map<string, number>): string {
  const tags = (n.tags ?? []).slice().sort((a, b) => (freq.get(b) ?? 0) - (freq.get(a) ?? 0) || (a < b ? -1 : 1));
  return tags[0] ?? "sem-tag";
}

interface Link {
  from: string;
  to: string;
  proximity?: number;
}

/** Louvain (movimentação local) determinístico; arestas sem direção, peso = proximidade amortecida por hub. */
export function communities(ids: string[], links: Link[]): Map<string, string> {
  const order = ids.slice().sort();
  const pos = new Map(order.map((id, i) => [id, i]));
  const n = order.length;
  const deg = new Array(n).fill(0);
  const valid = links.filter((a) => a.from !== a.to && pos.has(a.from) && pos.has(a.to));
  for (const a of valid) {
    deg[pos.get(a.from)!]++;
    deg[pos.get(a.to)!]++;
  }
  const adj = Array.from({ length: n }, () => new Map<number, number>());
  for (const a of valid) {
    const i = pos.get(a.from)!;
    const j = pos.get(a.to)!;
    const w = (a.proximity == null ? 0.5 : a.proximity + 0.05) / Math.log2(1 + Math.max(deg[i], deg[j]));
    adj[i].set(j, (adj[i].get(j) ?? 0) + w);
    adj[j].set(i, (adj[j].get(i) ?? 0) + w);
  }
  const k = adj.map((m) => [...m.values()].reduce((s, w) => s + w, 0));
  const m2 = k.reduce((a, b) => a + b, 0);
  const com = Array.from({ length: n }, (_, i) => i);
  const tot = k.slice();
  if (m2 > 0) {
    for (let pass = 0; pass < 30; pass++) {
      let moved = false;
      for (let i = 0; i < n; i++) {
        if (!adj[i].size) continue;
        const cur = com[i];
        const weights = new Map<number, number>();
        for (const [j, w] of adj[i]) weights.set(com[j], (weights.get(com[j]) ?? 0) + w);
        tot[cur] -= k[i];
        let best = cur;
        let gain = (weights.get(cur) ?? 0) - (tot[cur] * k[i]) / m2;
        for (const [c, w] of [...weights].sort((a, b) => a[0] - b[0])) {
          const g = w - (tot[c] * k[i]) / m2;
          if (g > gain + 1e-12) {
            gain = g;
            best = c;
          }
        }
        tot[best] += k[i];
        if (best !== cur) {
          com[i] = best;
          moved = true;
        }
      }
      if (!moved) break;
    }
  }
  const smallest = new Map<number, string>();
  for (let i = 0; i < n; i++) if (adj[i].size && !smallest.has(com[i])) smallest.set(com[i], order[i]);
  const out = new Map<string, string>();
  for (let i = 0; i < n; i++) out.set(order[i], adj[i].size ? smallest.get(com[i])! : "__isolados");
  return out;
}

export function assignGroups(mode: GroupMode, ids: string[], idx: GraphIndex, links: Link[]): Map<string, { key: string; label: string }> {
  const out = new Map<string, { key: string; label: string }>();
  const G = T.graph.groups;
  if (mode === "dominio") {
    for (const id of ids) {
      const d = domainOf(idx.nodes.get(id)!);
      out.set(id, { key: d, label: idx.domainName(d === NO_DOMAIN ? undefined : d) });
    }
  } else if (mode === "repo") {
    for (const id of ids) {
      const r = mainRepo(idx.nodes.get(id)!);
      out.set(id, { key: r, label: r === "workspace" ? G.workspace : r });
    }
  } else if (mode === "tipo") {
    for (const id of ids) {
      const t = idx.nodes.get(id)!.type;
      out.set(id, { key: t, label: typeLabel(t) });
    }
  } else if (mode === "tag") {
    for (const id of ids) {
      const t = mainTag(idx.nodes.get(id)!, idx.tagFreq);
      out.set(id, { key: t, label: t === "sem-tag" ? G.noTag : `#${t}` });
    }
  } else if (mode === "comunidade") {
    const com = communities(ids, links);
    const deg = new Map<string, number>();
    for (const a of links) for (const e of [a.from, a.to]) deg.set(e, (deg.get(e) ?? 0) + 1);
    const rep = new Map<string, string>();
    for (const id of ids.slice().sort()) {
      const c = com.get(id)!;
      const r = rep.get(c);
      if (!r || (deg.get(id) ?? 0) > (deg.get(r) ?? 0)) rep.set(c, id);
    }
    for (const id of ids) {
      const c = com.get(id)!;
      out.set(id, { key: c, label: c === "__isolados" ? G.isolated : G.community(idx.nodes.get(rep.get(c)!)!.title) });
    }
  }
  return out;
}

export interface Aggregated {
  id: string;
  from: string;
  to: string;
  real: string[];
  types: string[];
}

/** Agrega arestas reais que cruzam grupos recolhidos; nunca cria relação sem aresta real. */
export function aggregate(edges: Edge[], groupOf: Map<string, string>, collapsed: Set<string>): { real: Edge[]; aggregated: Aggregated[] } {
  const real: Edge[] = [];
  const agg = new Map<string, { id: string; from: string; to: string; real: string[]; types: Set<string> }>();
  const target = (id: string) => {
    const g = groupOf.get(id);
    return g && collapsed.has(g) ? g : id;
  };
  for (const e of edges) {
    const o = target(e.from);
    const d = target(e.to);
    if (o === e.from && d === e.to) {
      real.push(e);
      continue;
    }
    if (o === d) continue;
    const key = `__agg__:${o}→${d}`;
    if (!agg.has(key)) agg.set(key, { id: key, from: o, to: d, real: [], types: new Set() });
    const a = agg.get(key)!;
    a.real.push(e.id);
    a.types.add(e.type);
  }
  return { real, aggregated: [...agg.values()].map((a) => ({ ...a, types: [...a.types].sort() })) };
}

/**
 * Forças (Fruchterman-Reingold) para os membros de um grupo, determinístico: semente em espiral por grau (hub no
 * centro) e gravidade que mantém o bloco compacto. Map id → {x, y} centrado na origem.
 */
export function localForces(ids: string[], links: Link[], distance = 80, gravity = 2.5): Map<string, { x: number; y: number }> {
  const order = ids.slice().sort();
  const n = order.length;
  const out = new Map<string, { x: number; y: number }>();
  if (!n) return out;
  if (n === 1) {
    out.set(order[0], { x: 0, y: 0 });
    return out;
  }
  const at = new Map(order.map((id, i) => [id, i]));
  const pairs: [number, number][] = [];
  const deg = new Array(n).fill(0);
  for (const a of links) {
    const i = at.get(a.from);
    const j = at.get(a.to);
    if (i == null || j == null || i === j) continue;
    pairs.push([i, j]);
    deg[i]++;
    deg[j]++;
  }
  const k = distance;
  const byDeg = order.map((_, i) => i).sort((a, b) => deg[b] - deg[a] || a - b);
  const x = new Float64Array(n);
  const y = new Float64Array(n);
  byDeg.forEach((i, r) => {
    const ang = r * 2.399963;
    const rad = k * 0.6 * Math.sqrt(r);
    x[i] = rad * Math.cos(ang);
    y[i] = rad * Math.sin(ang);
  });
  const iter = n > 300 ? 60 : n > 120 ? 150 : 300;
  const dx = new Float64Array(n);
  const dy = new Float64Array(n);
  let temp = k * 1.5;
  const cool = temp / (iter + 1);
  for (let it = 0; it < iter; it++) {
    dx.fill(0);
    dy.fill(0);
    for (let i = 0; i < n; i++)
      for (let j = i + 1; j < n; j++) {
        let ex = x[i] - x[j];
        let ey = y[i] - y[j];
        let d2 = ex * ex + ey * ey;
        if (d2 < 0.01) {
          ex = 0.1 * (((i * 7 + j) % 5) - 2) || 0.1;
          ey = 0.1;
          d2 = ex * ex + ey * ey;
        }
        const f = (k * k) / d2;
        dx[i] += ex * f;
        dy[i] += ey * f;
        dx[j] -= ex * f;
        dy[j] -= ey * f;
      }
    for (const [i, j] of pairs) {
      const ex = x[i] - x[j];
      const ey = y[i] - y[j];
      const d = Math.sqrt(ex * ex + ey * ey) || 0.01;
      const f = d / k;
      dx[i] -= ex * f;
      dy[i] -= ey * f;
      dx[j] += ex * f;
      dy[j] += ey * f;
    }
    for (let i = 0; i < n; i++) {
      dx[i] -= x[i] * gravity;
      dy[i] -= y[i] * gravity;
      const d = Math.sqrt(dx[i] * dx[i] + dy[i] * dy[i]) || 1;
      const step = Math.min(d, temp);
      x[i] += (dx[i] / d) * step;
      y[i] += (dy[i] / d) * step;
    }
    temp = Math.max(1, temp - cool);
  }
  let cx = 0;
  let cy = 0;
  for (let i = 0; i < n; i++) {
    cx += x[i];
    cy += y[i];
  }
  cx /= n;
  cy /= n;
  for (let i = 0; i < n; i++) out.set(order[i], { x: x[i] - cx, y: y[i] - cy });
  return out;
}

/** Empacota caixas em fileiras centralizadas (maiores primeiro) mirando a proporção da tela; sem sobreposição. */
export function pack(boxes: { id: string; w: number; h: number }[], gap = 60, ratio = 1.6): Map<string, { x: number; y: number }> {
  const list = boxes.slice().sort((a, b) => b.h - a.h || b.w - a.w || (a.id < b.id ? -1 : 1));
  const area = list.reduce((s, c) => s + (c.w + gap) * (c.h + gap), 0);
  const width = Math.max(...list.map((c) => c.w), Math.sqrt(area * (ratio > 0 ? ratio : 1.6)));
  const rows: { items: typeof list; w: number; h: number }[] = [];
  let row: (typeof rows)[number] | null = null;
  for (const c of list) {
    if (!row || (row.w + c.w > width && row.items.length)) {
      row = { items: [], w: 0, h: 0 };
      rows.push(row);
    }
    row.items.push(c);
    row.w += c.w + (row.items.length > 1 ? gap : 0);
    row.h = Math.max(row.h, c.h);
  }
  const out = new Map<string, { x: number; y: number }>();
  let yy = 0;
  const total = Math.max(0, ...rows.map((r) => r.w));
  for (const r of rows) {
    let xx = (total - r.w) / 2;
    for (const c of r.items) {
      out.set(c.id, { x: xx, y: yy + (r.h - c.h) / 2 });
      xx += c.w + gap;
    }
    yy += r.h + gap;
  }
  return out;
}

// ------------------------------------------------------------------ visão (o que vai para o cytoscape)

export interface ViewOptions {
  sel: string;
  group: GroupMode;
  collapsedGroups: string[];
  hub: number;
  collapsedHubs: string[];
  expandedHubs: string[];
  /** nós que não podem sumir dentro de um hub (seleção, forçados) */
  protect: Set<string>;
}

export interface ViewNode {
  id: string;
  kind: "node" | "group" | "group-collapsed";
  parent?: string;
  label: string;
  /** folhas recolhidas no hub (+N) */
  extra: number;
  node?: Node;
  members?: number;
}

export interface ViewEdge {
  id: string;
  source: string;
  target: string;
  edge?: Edge;
  aggregated?: Aggregated;
  interGroup: boolean;
}

export interface HubInfo {
  leaves: number;
  collapsed: boolean;
}

export interface GraphView {
  nodes: ViewNode[];
  edges: ViewEdge[];
  /** ids de nós reais no canvas */
  ids: string[];
  realEdges: Edge[];
  groupOf: Map<string, string>;
  groups: Map<string, { label: string; members: string[] }>;
  collapsed: Set<string>;
  hubs: Map<string, HubInfo>;
  /** folhas visíveis de cada hub (anéis em volta do hub no layout) */
  hubLeaves: Map<string, string[]>;
  /** por que um nó filtrado-visível não está no canvas: recolhido num hub ou num grupo */
  hidden: Map<string, { kind: "hub" | "group"; id: string }>;
  vis: Visible;
}

export const groupId = (mode: GroupMode, key: string) => `__grupo__:${mode}:${key}`;

export function buildView(idx: GraphIndex, vis: Visible, o: ViewOptions): GraphView {
  // hubs e folhas
  const deg = new Map([...vis.visible].map((id) => [id, 0]));
  for (const e of vis.edges) {
    if (e.from === e.to) continue;
    deg.set(e.from, deg.get(e.from)! + 1);
    deg.set(e.to, deg.get(e.to)! + 1);
  }
  const single = new Map<string, string>();
  for (const e of vis.edges) {
    if (e.from === e.to) continue;
    if (deg.get(e.from) === 1) single.set(e.from, e.to);
    if (deg.get(e.to) === 1) single.set(e.to, e.from);
  }
  const leavesOf = new Map<string, string[]>();
  for (const [leaf, hub] of [...single].sort()) {
    if (deg.get(hub)! >= o.hub && deg.get(leaf) === 1) {
      if (!leavesOf.has(hub)) leavesOf.set(hub, []);
      leavesOf.get(hub)!.push(leaf);
    }
  }
  const hubOf = new Map<string, string>();
  const extra = new Map<string, number>();
  const hubs = new Map<string, HubInfo>();
  for (const [hub, leaves] of [...leavesOf].sort()) {
    const manual = o.collapsedHubs.includes(hub);
    const auto = leaves.length > AUTO_COLLAPSE && !o.expandedHubs.includes(hub);
    let n = 0;
    if (manual || auto) {
      for (const l of leaves)
        if (!o.protect.has(l)) {
          hubOf.set(l, hub);
          n++;
        }
    }
    if (n) extra.set(hub, n);
    hubs.set(hub, { leaves: leaves.length, collapsed: n > 0 });
  }
  const hidden = new Map<string, { kind: "hub" | "group"; id: string }>();
  for (const [l, hub] of hubOf) hidden.set(l, { kind: "hub", id: hub });
  const ids = [...vis.visible].filter((id) => !hubOf.has(id)).sort();
  const idSet = new Set(ids);
  let edges = vis.edges.filter((e) => idSet.has(e.from) && idSet.has(e.to));
  const hubLeaves = new Map<string, string[]>();
  for (const [hub, leaves] of leavesOf) {
    const v = leaves.filter((x) => idSet.has(x));
    if (v.length >= 3 && idSet.has(hub)) hubLeaves.set(hub, v);
  }

  // grupos
  const groupOf = new Map<string, string>();
  const groups = new Map<string, { label: string; members: string[] }>();
  const collapsed = new Set<string>();
  let aggregated: Aggregated[] = [];
  if (o.group !== "nenhum") {
    const att = assignGroups(o.group, ids, idx, edges);
    for (const id of ids) {
      const g = att.get(id)!;
      const gid = groupId(o.group, g.key);
      groupOf.set(id, gid);
      if (!groups.has(gid)) groups.set(gid, { label: g.label, members: [] });
      groups.get(gid)!.members.push(id);
    }
    for (const gid of o.collapsedGroups) if (groups.has(gid)) collapsed.add(gid);
    const r = aggregate(edges, groupOf, collapsed);
    edges = r.real;
    aggregated = r.aggregated;
    for (const [gid, info] of groups) if (collapsed.has(gid)) for (const m of info.members) hidden.set(m, { kind: "group", id: gid });
  }

  const nodes: ViewNode[] = [];
  for (const [gid, info] of groups) {
    const col = collapsed.has(gid);
    nodes.push({ id: gid, kind: col ? "group-collapsed" : "group", label: `${info.label} (${info.members.length})`, extra: 0, members: info.members.length });
  }
  const shownIds: string[] = [];
  for (const id of ids) {
    const gid = groupOf.get(id);
    if (gid && collapsed.has(gid)) continue;
    const node = idx.nodes.get(id)!;
    shownIds.push(id);
    nodes.push({ id, kind: "node", parent: gid, label: node.title, extra: extra.get(id) ?? 0, node });
  }
  const viewEdges: ViewEdge[] = edges.map((e) => ({
    id: e.id,
    source: e.from,
    target: e.to,
    edge: e,
    interGroup: groupOf.size > 0 && groupOf.get(e.from) !== groupOf.get(e.to),
  }));
  for (const a of aggregated) viewEdges.push({ id: a.id, source: a.from, target: a.to, aggregated: a, interGroup: true });
  return { nodes, edges: viewEdges, ids: shownIds, realEdges: edges, groupOf, groups, collapsed, hubs, hubLeaves, hidden, vis };
}

/** Por que um nó não está no canvas: filtro, limite, hub ou grupo recolhido. */
export function hiddenReason(idx: GraphIndex, view: GraphView, f: Filters, id: string): { kind: "filter" | "limit" | "hub" | "group"; id?: string } | null {
  const n = idx.nodes.get(id);
  if (!n) return null;
  const h = view.hidden.get(id);
  if (h) return h;
  if (view.vis.visible.has(id)) return null;
  return passes(idx, n, f) ? { kind: "limit" } : { kind: "filter" };
}

/** Rótulo curto para o canvas (o título inteiro vai no cartão e no inspector). */
export function shortLabel(title: string, max = 28): string {
  return title.length <= max ? title : `${title.slice(0, max - 1).trimEnd()}…`;
}

export const relationText = (e: Edge, idx: GraphIndex) =>
  `${idx.nodes.get(e.from)?.title ?? e.from} → ${relationLabel(e.type)} → ${idx.nodes.get(e.to)?.title ?? e.to}`;
