import type { SearchHit, SearchReport, SearchFilters } from "./api";
import type { Snapshot } from "./snapshots";
import { effectiveStatus } from "./views/graph/model";
import { FACETS, facetValues } from "./views/search/model";

// The worker keeps a single immutable snapshot until the next local write.
const normalized = new WeakMap<object, { title: string; text: string }>();
export function localSearch(data: Snapshot, term: string, filters: SearchFilters, limit: number): SearchReport {
  const normalize = (text: string) => text.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
  const words = normalize(term).split(/\s+/).filter(Boolean);
  const now = Date.now();
  const nodes = new Map(data.graph.nodes.map((n) => [n.id, n]));
  const hits: SearchHit[] = [];
  function add(source: object, hit: SearchHit, body: () => string) {
    let cached = normalized.get(source);
    if (!cached) {
      const title = normalize(hit.title);
      const text = normalize([title, hit.id, hit.summary, body(), ...(hit.tags ?? [])].join(" "));
      cached = { title, text };
      normalized.set(source, cached);
    }
    const { title, text } = cached;
    if (!words.every((w) => text.includes(w))) return;
    hit.score = 1 + words.filter((w) => title.includes(w)).length;
    hits.push(hit);
  }
  for (const n of nodes.values()) {
    const status = effectiveStatus(n, now);
    if (status === "obsolete" && !filters.statuses?.includes(status)) continue;
    add(
      n,
      {
        id: n.id,
        nature: "node",
        type: n.type,
        title: n.title,
        status,
        domain: n.domain,
        tags: n.tags,
        summary: n.summary,
        snippet: n.summary,
        score: 0,
      },
      () => [n.details, ...(n.aliases ?? [])].join(" "),
    );
  }
  for (const c of data.canvasTexts) {
    add(
      c,
      {
        id: c.id,
        nature: "canvas",
        type: "canvas",
        title: c.titulo,
        tags: c.tags,
        summary: c.descricao ?? "",
        snippet: c.texto.slice(0, 160),
        score: 0,
      },
      () => c.texto,
    );
  }
  const selected = {
    natureza: filters.natures,
    tipos: filters.types,
    dominios: filters.domains,
    status: filters.statuses,
    tarefa: filters.tags?.map((t) => t.replace(/^(task|tarefa)-/, "")),
  };
  const facets: Record<string, Record<string, number>> = {};
  for (const k of FACETS) facets[k] = Object.create(null);
  const results = hits
    .filter((hit) => {
      const values = facetValues(hit, nodes);
      const failed = FACETS.filter((k) => selected[k]?.length && !selected[k]?.some((v) => values[k].includes(v)));
      for (const k of FACETS) {
        if (failed.some((f) => f !== k)) continue;
        for (const value of new Set(values[k])) facets[k][value] = (facets[k][value] ?? 0) + 1;
      }
      return !failed.length;
    })
    .sort((a, b) => b.score - a.score || a.title.localeCompare(b.title));
  return {
    results: results.slice(0, limit),
    total: results.length,
    missingTerms: [],
    partial: false,
    warnings: [],
    facets,
    domains: data.schema.domains,
  };
}
