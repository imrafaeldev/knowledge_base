// Regras da tela Tarefas (pagina-tarefa.js do viewer), sem React: faixas de tempo, busca e filtro do índice, totais,
// destaque e seções da página da tarefa, e os endereços dos itens.
import type { TaskIndexEntry, TaskItem, TaskReport } from "../../api";
import { T, ago, shortDate } from "../../i18n";
import { href, nodeHref } from "../../router";

const DAY = 86_400_000;

// ------------------------------------------------------------------ índice

export type Band = "today" | "yesterday" | "week" | "month" | "older" | "none";
export type StateFilter = "all" | "open" | "closed";
export const STATE_FILTERS: StateFilter[] = ["all", "open", "closed"];

const time = (iso?: string | null) => {
  const t = Date.parse(iso ?? "");
  return Number.isFinite(t) ? t : undefined;
};

/** Faixa de tempo da última atividade: hoje, ontem, 6 dias, 29 dias; o resto é "anteriores". */
export function bandOf(iso: string | null | undefined, now: number): Band {
  const t = time(iso);
  if (t === undefined) return "none";
  const today = new Date(now);
  today.setHours(0, 0, 0, 0);
  const start = today.getTime();
  if (t >= start) return "today";
  if (t >= start - DAY) return "yesterday";
  if (t >= start - 6 * DAY) return "week";
  if (t >= start - 29 * DAY) return "month";
  return "older";
}

/** Tarefas na ordem recebida (já vem da mais recente para a mais antiga), uma lista por faixa. */
export function groupByBand(items: TaskIndexEntry[], now: number): { band: Band; items: TaskIndexEntry[] }[] {
  const groups: { band: Band; items: TaskIndexEntry[] }[] = [];
  for (const item of items) {
    const band = bandOf(item.period.to, now);
    const last = groups[groups.length - 1];
    if (last?.band === band) last.items.push(item);
    else groups.push({ band, items: [item] });
  }
  return groups;
}

/** Minúsculas e sem acento, para a busca. */
export const plain = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

export function filterTasks(items: TaskIndexEntry[], state: StateFilter, query: string): TaskIndexEntry[] {
  const q = plain(query.trim());
  const wanted = state === "all" ? undefined : state;
  return items.filter((t) => (!wanted || t.state === wanted) && (!q || plain(t.task).includes(q) || plain(t.highlight).includes(q)));
}

export const stateCount = (items: TaskIndexEntry[], state: "open" | "closed") => items.filter((t) => t.state === state).length;

export function totalsOf(items: TaskIndexEntry[]) {
  const sum = (k: "nodes" | "canvases" | "specs" | "pending") => items.reduce((s, t) => s + (t.counts[k] ?? 0), 0);
  return { nodes: sum("nodes"), canvases: sum("canvases"), specs: sum("specs"), pending: sum("pending") };
}

/** "há 3 dias"; passados 30 dias, a data. */
export function activity(iso: string | null | undefined, now: number): string {
  const t = time(iso);
  if (t === undefined) return T.tasks.noActivity;
  return now - t > 30 * DAY ? shortDate(iso) : ago(iso, now);
}

/** "2026-12-09 20:06Z": a data completa que o viewer mostra no título dos períodos. */
export const stamp = (iso?: string | null) => (iso ? iso.replace("T", " ").replace(/:\d\dZ$/, "Z") : T.tasks.notRecorded);

export const stateLabel = (state?: string | null) => (state ? (T.tasks.state[state] ?? state) : T.tasks.noRecord);

// ------------------------------------------------------------------ página da tarefa

/** Título que resume a tarefa: a primeira síntese; senão a primeira decisão; senão o primeiro nó. */
export function highlightOf(r: TaskReport): string {
  const syntheses = new Set(r.record?.syntheses ?? []);
  const nodes = [...r.decisions, ...r.rulesAndFlows, ...r.knowledge];
  return (nodes.find((n) => syntheses.has(n.id)) ?? r.decisions[0] ?? nodes[0])?.title ?? "";
}

export type SectionId = "decisions" | "rulesAndFlows" | "knowledge" | "nodes" | "canvases" | "specs" | "pending" | "edges" | "obsolete";

export interface Section {
  id: SectionId;
  label: string;
  count: number;
}

/** Seções que a página mostra, na ordem do viewer: grupos de nós com itens (ou "Nós" vazio), canvases, specs, pendentes, relações. */
export function sectionsOf(r: TaskReport): Section[] {
  const groups = (["decisions", "rulesAndFlows", "knowledge"] as const).filter((k) => r[k].length > 0);
  const sections: Section[] = groups.map((id) => ({ id, label: T.tasks.groups[id], count: r[id].length }));
  if (!groups.length) sections.push({ id: "nodes", label: T.tasks.groups.nodes, count: 0 });
  sections.push({ id: "canvases", label: T.tasks.groups.canvases, count: r.canvases.length });
  sections.push({ id: "specs", label: T.tasks.groups.specs, count: r.specs.length });
  if (r.pending.length) sections.push({ id: "pending", label: T.tasks.groups.pending, count: r.pending.length });
  sections.push({ id: "edges", label: T.tasks.groups.edges, count: r.excerpt.edges.length });
  if (r.obsolete.length) sections.push({ id: "obsolete", label: T.tasks.groups.obsolete, count: r.obsolete.length });
  return sections;
}

export const sectionDomId = (id: string) => `tarefa-sec-${id}`;

/** Itens exibidos por seção; o resto fica no grafo ("Ver todos no grafo"). */
export const SECTION_LIMIT = 50;

/** Projeto do item: o da página, salvo tarefa agregada de vários projetos. */
export const projectOf = (project: string, item: { project?: string }) => item.project ?? project;

export const itemNodeHref = (project: string, item: { id: string; project?: string }) => nodeHref(projectOf(project, item), item.id);
export const canvasReaderHref = (project: string, item: { id: string; project?: string }) => href(projectOf(project, item), "canvas", item.id);
export const canvasGraphHref = (project: string, item: { id: string; project?: string }) =>
  href(projectOf(project, item), "graph", undefined, { c: item.id });
export const specHref = (project: string, spec: { capability: string; project?: string }) => href(projectOf(project, spec), "specs", spec.capability);

/** Todos os nós da tarefa no grafo: o filtro por tag da tarefa. */
export const taskGraphHref = (project: string, report: TaskReport) => href(project, "graph", undefined, { tags: report.tag });

/** Nome dos nós da tarefa por projeto e id, para escrever as relações. */
export function nodeNames(nodes: TaskItem[]): Map<string, string> {
  return new Map(nodes.map((n) => [`${n.project ?? ""}:${n.id}`, n.title || n.id]));
}

/** Base dos links do Markdown copiado: a rota acrescenta `/<projeto>/<página>`, que o app abre na tela equivalente. */
export const markdownBase = () => location.origin;
