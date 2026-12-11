// Modelo da tela de Changes e specs: ciclo de vida, filtros, indicadores e textos derivados. Sem React.
import type { ChangeIndexEntry, ChangeState, SpecIndexEntry } from "../../api";
import { normalizeText } from "../../canvas/semantics";
import { T } from "../../i18n";

/** Fases do ciclo de vida, na ordem; `cancelada` sai do trilho. */
export const CYCLE: ChangeState[] = ["rascunho", "proposta", "aprovada", "em-implementacao", "verificada", "arquivada"];
export const STATES: ChangeState[] = [...CYCLE, "cancelada"];

export const stateLabel = (s: string) => T.changes.states[s] ?? s.replace(/-/g, " ");
export const stateSense = (s: string) => T.changes.senses[s] ?? "";
export const presentationLabel = (p: string) => T.changes.presentations[p] ?? p;

/** Instante exato como o viewer escreve: "2026-12-01 15:02 UTC". */
export const when = (iso?: string | null) => (iso ? iso.replace("T", " ").replace(/:\d\dZ$/, " UTC") : "—");

export const percent = (done: number, total: number) => (total ? Math.round((100 * done) / total) : 0);

/** "grafo-conhecimento/ciclo-de-vida" → "Ciclo de vida"; o id técnico continua visível ao lado. */
export function pretty(slug: string): string {
  const t = (slug.split("/").pop() ?? "").replace(/[-_]+/g, " ").trim();
  return t.charAt(0).toUpperCase() + t.slice(1);
}

/** Domínio de uma capacidade: o que vem antes da barra, ou "geral". */
export const domainOf = (capability: string) => (capability.includes("/") ? capability.split("/")[0] : "");

export interface Alert {
  id: "presentation" | "conflicts" | "verification";
  label: string;
}

/** Alertas de uma Change: canvas desatualizado, conflito bloqueante e verificação desatualizada. */
export function alertsOf(c: Pick<ChangeIndexEntry, "presentation" | "blockingConflicts" | "verificationOutdated">): Alert[] {
  const out: Alert[] = [];
  if (c.presentation !== "atual") out.push({ id: "presentation", label: T.changes.presentations[c.presentation] ?? c.presentation });
  if (c.blockingConflicts) out.push({ id: "conflicts", label: T.changes.conflicts(c.blockingConflicts) });
  if (c.verificationOutdated) out.push({ id: "verification", label: T.changes.verificationOutdated });
  return out;
}

export const hasAlert = (c: ChangeIndexEntry) => alertsOf(c).length > 0;

/** Mais recente primeiro. */
export const byRecent = (a: ChangeIndexEntry, b: ChangeIndexEntry) => String(b.updatedAt ?? "").localeCompare(String(a.updatedAt ?? ""));

export function countOf(all: ChangeIndexEntry[], state: string): number {
  return all.filter((c) => c.state === state).length;
}

export interface Totals {
  changes: number;
  open: number;
  done: number;
  tasks: number;
  capabilities: number;
  alerts: number;
}

export function totalsOf(all: ChangeIndexEntry[]): Totals {
  return {
    changes: all.length,
    open: all.filter((c) => c.state !== "arquivada" && c.state !== "cancelada").length,
    done: all.reduce((s, c) => s + c.tasks.done, 0),
    tasks: all.reduce((s, c) => s + c.tasks.total, 0),
    capabilities: new Set(all.flatMap((c) => c.capabilities)).size,
    alerts: all.filter(hasAlert).length,
  };
}

const norm = (s: string) => normalizeText(s);

/** Texto pesquisável de uma Change: título, id, objetivo e capacidades. */
export const changeHaystack = (c: ChangeIndexEntry) => norm([c.title, c.id, c.goal, ...c.capabilities].join(" "));

export interface ChangeGroup {
  state: ChangeState;
  items: ChangeIndexEntry[];
}

/** Changes agrupadas por estado (na ordem do ciclo), já filtradas por estado e busca; grupos vazios saem. */
export function groupChanges(all: ChangeIndexEntry[], state: string, query: string): ChangeGroup[] {
  const q = norm(query.trim());
  const visible = all.filter((c) => !state || c.state === state);
  return STATES.map((s) => ({
    state: s,
    items: visible.filter((c) => c.state === s && (!q || changeHaystack(c).includes(q))),
  })).filter((g) => g.items.length);
}

/** Texto pesquisável de uma spec: capacidade, propósito e nomes dos requisitos. */
export const specHaystack = (s: SpecIndexEntry) => norm([s.id, s.purpose, ...s.requirements.map((r) => r.name)].join(" "));

export interface SpecDomain {
  domain: string;
  items: SpecIndexEntry[];
}

/** Specs por domínio (ordem do índice), filtradas pela busca. */
export function groupSpecs(all: SpecIndexEntry[], query: string): SpecDomain[] {
  const q = norm(query.trim());
  const map = new Map<string, SpecIndexEntry[]>();
  for (const s of all) {
    if (q && !specHaystack(s).includes(q)) continue;
    const d = domainOf(s.id) || T.specs.generalDomain;
    map.set(d, [...(map.get(d) ?? []), s]);
  }
  return [...map].map(([domain, items]) => ({ domain, items }));
}

/** Revisões ordenadas e o par "menor-maior" que a URL guarda em `comparar`. */
export function parseCompare(value: string): [number, number] | undefined {
  const m = /^(\d+)-(\d+)$/.exec(value);
  if (!m) return undefined;
  const a = Number(m[1]);
  const b = Number(m[2]);
  return a && b ? [a, b] : undefined;
}

export const compareParam = (a: number, b: number) => `${Math.min(a, b)}-${Math.max(a, b)}`;
