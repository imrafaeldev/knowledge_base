// Modelo puro da tela Roadmap: ordem da linha, filtros, relações e panorama (as partes puras de roadmap.js do viewer).
import type { ChangeState, RoadmapChange, RoadmapData } from "../../api";
import { T } from "../../i18n";

export const NO_PHASE = "sem-fase";

/** Change da linha: `dependents` é recalculado como a inversa das dependências que existem no roadmap. */
export interface RmChange extends RoadmapChange {
  dependents: string[];
}

export interface Line {
  /** ordem topológica estável; as cíclicas vêm ao final */
  changes: RmChange[];
  cyclic: string[];
  byId: Map<string, RmChange>;
}

export interface Filter {
  states: Set<string> | null;
  ready: boolean;
}

/** Ordem topológica estável (desempate pela ordem das raias); dependentes sempre a inversa das dependências. */
export function orderLine(data: RoadmapData): Line {
  const all: RmChange[] = data.phases.flatMap((f) => f.changes.map((c) => ({ ...c, dependents: [] as string[] })));
  const byId = new Map(all.map((c) => [c.id, c]));
  const pending = new Map<string, number>();
  for (const c of all) {
    const deps = [...new Set(c.dependencies)].filter((id) => byId.has(id));
    pending.set(c.id, deps.length);
    for (const id of deps) byId.get(id)!.dependents.push(c.id);
  }
  const index = new Map(all.map((c, i) => [c.id, i]));
  const free = all.filter((c) => !pending.get(c.id));
  const changes: RmChange[] = [];
  while (free.length) {
    const c = free.shift()!;
    changes.push(c);
    for (const id of c.dependents) {
      pending.set(id, pending.get(id)! - 1);
      if (!pending.get(id)) free.push(byId.get(id)!);
    }
    free.sort((a, b) => index.get(a.id)! - index.get(b.id)!);
  }
  const cyclic = all.filter((c) => pending.get(c.id)! > 0);
  return { changes: [...changes, ...cyclic], cyclic: cyclic.map((c) => c.id), byId };
}

export const isFiltered = (f: Filter) => !!f.states || f.ready;

export function applyFilter(changes: RmChange[], f: Filter): RmChange[] {
  return changes.filter((c) => (!f.states || f.states.has(c.state)) && (!f.ready || c.ready));
}

/** Progresso de um conjunto de Changes: quantas já foram arquivadas. */
export function progressOf(changes: { state: string }[]) {
  const done = changes.filter((c) => c.state === "arquivada").length;
  return { done, total: changes.length, pct: changes.length ? Math.round((done / changes.length) * 100) : 0 };
}

/** Rótulo curto de uma Change: o prefixo "t-204" de "t-204-appointments", ou o id inteiro. */
export const shortId = (id: string) => (/^([a-z]+-\d+)-/.exec(id) || [null, id])[1] as string;

/** Título sem o prefixo "T-204 · " e sem crases (o viewer mostra só o texto). */
export const plainTitle = (t: string) => t.replace(/^T-\d+\s*·\s*/, "").replace(/`([^`]+)`/g, "$1");

export const isNoPhase = (c: RmChange) => c.phase.id === NO_PHASE;
export const phaseTag = (c: RmChange) => (isNoPhase(c) ? T.roadmap.noPhase : c.phase.id);
export const phaseName = (c: { id: string; name?: string | null }) => (c.id === NO_PHASE ? T.roadmap.noPhase : c.name || c.id);

/** Onde o projeto está agora: a que está em implementação, senão a primeira pronta, senão a primeira não arquivada. */
export function nowChange(line: Line): RmChange | undefined {
  const c = line.changes;
  return c.find((x) => x.state === "em-implementacao") ?? c.find((x) => x.ready) ?? c.find((x) => x.state !== "arquivada") ?? c[0];
}

/** Estados que aparecem como filtro: os do ciclo com Changes, na ordem da rota (mais os desconhecidos ao final). */
export function presentStates(data: RoadmapData): ChangeState[] {
  const counts = data.totals.byState;
  const known = data.states.filter((s) => counts[s]);
  const extra = (Object.keys(counts) as ChangeState[]).filter((s) => counts[s] && !known.includes(s));
  return [...known, ...extra];
}

export const links = (changes: RmChange[]) => changes.reduce((n, c) => n + c.dependencies.length, 0);

/** Frase "aguarda N Changes" só vale para Changes ainda não iniciadas e sem dependência ausente. */
export const showsWaiting = (c: RmChange) => c.blockedBy.length > 0 && !["arquivada", "cancelada", "verificada", "em-implementacao"].includes(c.state);

export const tasksText = (c: RmChange) => (c.tasks.total ? T.roadmap.tasks(c.tasks.done, c.tasks.total) : null);
export const tasksPct = (c: RmChange) => (c.tasks.total ? Math.round((c.tasks.done / c.tasks.total) * 100) : 0);

/** Linha de metadados do plano principal: "t-204 · em implementação · 2 de 5 tarefas · 1 dependência · 0 dependentes". */
export function focusMeta(c: RmChange, stateLabel: string): string {
  return [shortId(c.id), stateLabel, tasksText(c), T.roadmap.depsLong(c.dependencies.length, c.dependents.length)].filter(Boolean).join(" · ");
}

export const pad2 = (n: number) => String(n).padStart(2, "0");
