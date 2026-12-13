// Modelo da busca: facetas e filtros (URL ↔ rota do servidor), contagens, trechos com termos destacados e a regra do
// cartão de destaque (pagina-busca.js e busca.js do viewer). O ranking é do servidor (`kg_engine::search`).
import type { Edge, Graph, Node, SearchFilters, SearchHit, SearchReport } from "../../api";
import { effectiveStatus } from "../graph/model";

export const PAGE = 20;
/** limite da rota `/search` */
export const MAX_LIMIT = 200;
export const NO_DOMAIN = "sem-dominio";

export const FACETS = ["natureza", "tipos", "dominios", "status", "tarefa"] as const;
export type Facet = (typeof FACETS)[number];
export type Selection = Record<Facet, string[]>;

export const emptySelection = (): Selection => ({ natureza: [], tipos: [], dominios: [], status: [], tarefa: [] });
export const hasFilters = (s: Selection) => FACETS.some((k) => s[k].length > 0);
export const filterCount = (s: Selection) => FACETS.reduce((n, k) => n + s[k].length, 0);

// valores antigos do viewer (`natureza=no`, `status=ativo`) continuam abrindo
const LEGACY: Partial<Record<Facet, Record<string, string>>> = {
  natureza: { no: "node" },
  status: { ativo: "active", vencido: "expired", suspeito: "suspect", obsoleto: "obsolete" },
};

export function canonical(facet: Facet, values: string[]): string[] {
  const map = LEGACY[facet];
  return [...new Set(map ? values.map((v) => map[v] ?? v) : values)];
}

const TASK_PREFIX = /^(task|tarefa)-/;
export const isTaskTag = (t: string) => TASK_PREFIX.test(t);
export const taskName = (t: string) => t.replace(TASK_PREFIX, "");

/** Filtros da rota. Tarefa vira `tags` (qualquer uma das escolhidas), nas duas grafias da tag. */
export function toFilters(s: Selection): SearchFilters {
  return {
    natures: s.natureza,
    types: s.tipos,
    domains: s.dominios,
    statuses: s.status,
    tags: s.tarefa.flatMap((t) => [`task-${t}`, `tarefa-${t}`]),
  };
}

// ------------------------------------------------------------------ contagens das facetas

/** Valores de cada faceta num resultado (os nós não trazem tags na busca: vêm do grafo). */
export function facetValues(hit: SearchHit, nodes: Map<string, Node> | undefined): Selection {
  if (hit.nature === "canvas") return { natureza: ["canvas"], tipos: [], dominios: [], status: [], tarefa: (hit.tags ?? []).filter(isTaskTag).map(taskName) };
  const tags = nodes?.get(hit.id)?.tags ?? [];
  return {
    natureza: ["node"],
    tipos: [hit.type],
    dominios: [hit.domain || NO_DOMAIN],
    status: hit.status ? [hit.status] : [],
    tarefa: tags.filter(isTaskTag).map(taskName),
  };
}

/** Contagem por valor de cada faceta: `reports[k]` é a busca sem o filtro da própria faceta `k`. */
export function countFacets(reports: Record<Facet, SearchReport>, nodes: Map<string, Node> | undefined): Record<Facet, Map<string, number>> {
  const out = {} as Record<Facet, Map<string, number>>;
  for (const k of FACETS) {
    const counts = new Map<string, number>();
    for (const hit of reports[k].results) for (const v of new Set(facetValues(hit, nodes)[k])) counts.set(v, (counts.get(v) ?? 0) + 1);
    out[k] = counts;
  }
  return out;
}

/** Valores de uma faceta: os que têm resultados e os já marcados; mais resultados primeiro, depois por nome. */
export function facetOptions(counts: Map<string, number>, selected: string[]): [string, number][] {
  return [...new Set([...counts.keys(), ...selected])]
    .map((v): [string, number] => [v, counts.get(v) ?? 0])
    .sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
}

// ------------------------------------------------------------------ trechos

export interface Segment {
  text: string;
  match: boolean;
}

/** Trecho da rota (termos entre «») em segmentos; o texto nunca vira HTML. */
export function segments(snippet: string): Segment[] {
  const out: Segment[] = [];
  const re = /«([^»]*)»/g;
  let last = 0;
  for (let m = re.exec(snippet); m; m = re.exec(snippet)) {
    if (m.index > last) out.push({ text: snippet.slice(last, m.index), match: false });
    out.push({ text: m[1], match: true });
    last = m.index + m[0].length;
  }
  if (last < snippet.length) out.push({ text: snippet.slice(last), match: false });
  return out;
}

// ------------------------------------------------------------------ destaque

const RULES: [string, string, number][] = [
  ["coes", "cao", 5],
  ["oes", "ao", 5],
  ["aes", "ao", 5],
  ["ais", "al", 5],
  ["eis", "el", 5],
  ["ies", "y", 5],
  ["gens", "gem", 5],
  ["ores", "or", 5],
  ["ares", "ar", 5],
  ["sses", "ss", 5],
];

/** Radical de plural em português e inglês (busca.js do viewer). */
function stem(t: string): string {
  if (t.length < 4) return t;
  for (const [suffix, swap, min] of RULES) if (t.endsWith(suffix)) return t.length >= min ? t.slice(0, -suffix.length) + swap : t;
  if (t.endsWith("s") && !t.endsWith("ss") && !t.endsWith("us") && !t.endsWith("is")) return t.slice(0, -1);
  return t;
}

const stems = (text: string) =>
  (text.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().match(/[a-z0-9]+/g) ?? []).map(stem);

/** A consulta é o título, o identificador ou um apelido do nó (mesmos radicais, na mesma ordem). */
export function equalsQuery(node: Pick<Node, "id" | "title" | "aliases">, query: string): boolean {
  const target = stems(query);
  if (!target.length) return false;
  const same = (ts: string[]) => ts.length === target.length && ts.every((t, i) => t === target[i]);
  const slug = node.id.slice(node.id.indexOf(":") + 1);
  return [node.title, slug, ...(node.aliases ?? [])].some((x) => same(stems(x)));
}

/** O primeiro resultado vira cartão de destaque quando é um nó claramente melhor que o segundo. */
export function featuredHit(report: SearchReport | undefined, query: string, nodes: Map<string, Node> | undefined, onlyCanvas: boolean): SearchHit | undefined {
  const [a, b] = report?.results ?? [];
  if (!a || a.nature !== "node" || a.status !== "active" || onlyCanvas || !query.trim()) return undefined;
  const node = nodes?.get(a.id);
  if (node && effectiveStatus(node, Date.now()) !== "active") return undefined;
  const equal = node ? equalsQuery(node, query) : equalsQuery({ id: a.id, title: a.title }, query);
  return equal || !b || a.score >= 1.5 * b.score ? a : undefined;
}

export interface Neighbor {
  edge: Edge;
  node: Node;
  /** a relação sai do nó em destaque */
  out: boolean;
}

/** Até 6 vizinhos do nó (relações e nós ativos), os mais próximos primeiro. */
export function neighborsOf(graph: Graph, nodes: Map<string, Node>, id: string, now: number, max = 6): Neighbor[] {
  return graph.edges
    .filter((e) => (e.from === id || e.to === id) && effectiveStatus(e, now) === "active")
    .map((edge) => ({ edge, out: edge.from === id, node: nodes.get(edge.from === id ? edge.to : edge.from) }))
    .filter((n): n is Neighbor => !!n.node && effectiveStatus(n.node, now) === "active")
    .sort((p, q) => q.edge.proximity - p.edge.proximity || (p.node.id < q.node.id ? -1 : 1))
    .slice(0, max);
}
