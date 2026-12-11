// Vocabulário legado (canvas e dados importados) → vocabulário atual da API. Espelha `kg-legacy` (node_type, relation_type, node_id).

const NODE_TYPES: Record<string, string> = {
  servico: "service",
  modulo: "module",
  arquivo: "file",
  conceito: "concept",
  "regra-negocio": "business-rule",
  fluxo: "flow",
  evento: "event",
  tabela: "table",
  decisao: "decision",
  pesquisa: "research",
};

const RELATION_TYPES: Record<string, string> = {
  "depende-de": "depends-on",
  chama: "calls",
  publica: "publishes",
  consome: "consumes",
  "persiste-em": "persists-to",
  implementa: "implements",
  "aplica-regra": "applies-rule",
  "documentado-em": "documented-in",
  "parte-de": "part-of",
  expoe: "exposes",
  "decidido-por": "decided-by",
  substitui: "replaces",
  "relacionado-a": "related-to",
};

export const nodeType = (t: string) => NODE_TYPES[t] ?? t;
export const relationType = (t: string) => RELATION_TYPES[t] ?? t;

/** `modulo:foo` → `module:foo` (o resto do id é conteúdo e não muda). */
export function nodeId(id: string): string {
  const i = id.indexOf(":");
  return i < 0 ? id : `${nodeType(id.slice(0, i))}:${id.slice(i + 1)}`;
}

/** Id atual de um nó citado por um canvas: mapa de ids do projeto primeiro, depois a tradução do prefixo. */
export function currentId(id: string, map: Record<string, string> = {}): string {
  return map[id] ?? nodeId(id);
}

/** Slug seguro para âncora de seção/bloco. */
export const anchor = (kind: "secao" | "bloco", id: string) => `${kind}-${id}`;
