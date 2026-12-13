// Camada de dados: cliente tipado de todas as rotas HTTP do `kg serve` (crates/kg-server) usadas pela UI.
//
// - Uma função por rota em `api`; as telas não chamam `fetch`. Para ler numa tela use `useApi("<nome>", ...)` ou
//   `useQuery` (data.ts), que acrescentam cache, deduplicação e recarga.
// - Toda falha vira `ApiError` com `kind` (offline, not-found, forbidden, missing-route, invalid, conflict, server) e
//   mensagem em português pronta para a tela (`Failure` em components/ui.tsx).
// - Rotas novas (PROMPT-ROTAS: home, roadmap, tasks, changes, specs, source, Markdown) podem ainda não existir no
//   servidor; nesse caso o pedido cai no fallback da SPA (HTML) e vira `missing-route`, com o caminho na mensagem.
// - Tipos: derivados do que o viewer consome e do JSON do engine (`crates/kg-engine`). Changes e specs saem do engine
//   com campos em português (formato do Python); o resto em inglês.
import { privateSession } from "./snapshots";
import { noteResponse } from "./offline";
import { T } from "./i18n";

export type Status = "active" | "expired" | "suspect" | "obsolete";

export interface Source {
  kind: string;
  repo?: string;
  path?: string;
  lines?: [number, number];
  url?: string;
  reference?: string;
  hash?: string;
  commit?: string;
  uncommitted?: boolean;
  at?: string;
}

export interface HistoryEntry {
  at: string;
  result: "unchanged" | "changed" | "invalid" | "created" | "distinct" | string;
  by?: string;
  session?: string;
  note?: string;
}

export interface SuspectBy {
  id: string;
  cause: string;
  at: string;
  by?: string;
  session?: string;
}

export interface Cycle {
  createdAt: string;
  validatedAt: string;
  nextReviewAt: string;
  level: number;
  stableStreak: number;
  reviews: number;
  status: Status;
  history: HistoryEntry[];
  divergences?: string[];
  suspectBy?: SuspectBy[];
  statusBeforeSuspect?: Status;
}

export interface Provenance {
  createdBy: string;
  session?: string;
  updatedBy?: string;
  updatedAt?: string;
  updateSession?: string;
}

/** Medição guardada no nó (campo `measurements`). */
export interface Measurement {
  metric: string;
  target: string;
  unit: string;
  value: number;
  at: string;
  environment: string;
  conditions?: Record<string, string>;
  note?: string;
  source: Source;
}

export interface Metric {
  id: string;
  name: string;
  unit: string;
  direction: "lower-better" | "higher-better";
}

export interface Node {
  id: string;
  type: string;
  title: string;
  summary: string;
  details?: string;
  tags: string[];
  sources: Source[];
  domain?: string;
  domainOrigin?: "declared" | "inferred" | "none";
  aliases?: string[];
  aliasOrigin?: Record<string, string>;
  rejectedAliases?: string[];
  distinctFrom?: string[];
  measurements?: Measurement[];
  cycle: Cycle;
  provenance: Provenance;
}

export interface Edge {
  id: string;
  from: string;
  type: string;
  to: string;
  description: string;
  proximity: number;
  sources: Source[];
  extracted?: boolean;
  cycle: Cycle;
  provenance: Provenance;
}

export interface Task {
  id: string;
  state: "open" | "closed" | string;
  openedAt: string;
  openedBy?: string;
  session?: string;
  closedAt?: string;
}

export interface Graph {
  revision: number;
  nodes: Node[];
  edges: Edge[];
  tasks: Record<string, Task>;
}

export interface GraphPage extends Graph {
  totalNodes: number;
  nextOffset: number | null;
}

export interface Domain {
  id: string;
  name: string;
  description?: string;
}

export interface Schema {
  nodeTypes: string[];
  relationTypes: string[];
  domains: Domain[];
  maxSummary?: number;
  /** Catálogo de métricas (campo `metrics` do schema). */
  metrics?: Metric[];
}

/**
 * Trilha de leitura de um projeto no resumo de projetos (`trilhas` do `resumo_projetos` do viewer: título, domínio,
 * público, passos, minutos e estado). `state` vale "atual" ou "desatualizado" (canvas com fonte alterada).
 */
export interface Trail {
  id: string;
  title: string;
  description?: string;
  domain?: string | null;
  audience?: string | null;
  steps: number;
  minutes: number;
  state?: string;
}

/**
 * Projeto da lista (`GET /api/projects`, resumo do `projetos.json`). Os indicadores (`nodes` em diante) chegam
 * quando a rota devolve o resumo; o que faltar fica ausente e a tela mostra só o que veio.
 * `overdue` = vencidos, `suspect` = suspeitos (status efetivo), `openChanges` = Changes fora dos estados finais,
 * `writes7d` = escritas do diário nos últimos 7 dias.
 */
export interface Project {
  name: string;
  root?: string;
  revision: number;
  createdAt: string;
  nodes?: number;
  edges?: number;
  canvases?: number;
  overdue?: number;
  suspect?: number;
  openChanges?: number;
  writes7d?: number;
  trails?: Trail[];
}

export interface Stats {
  project: string;
  revision: number;
  nodes: number;
  edges: number;
  openTasks: number;
  byType: Record<string, number>;
  byStatus: Record<string, number>;
  byDomain: Record<string, number>;
}

/** Seção de canvas que casou com a busca (`snippet` traz os termos entre «»; `link` no formato do viewer: `#c=<id>&secao=<id>`). */
export interface SearchSection {
  id: string;
  title: string;
  snippet: string;
  link: string;
}

/** Resultado da busca unificada (`kg_engine::SearchHit`): nó ou canvas, com trecho (termos entre «») e seções. */
export interface SearchHit {
  id: string;
  nature: "node" | "canvas";
  /** tipo do nó; `canvas` para canvases */
  type: string;
  title: string;
  summary: string;
  /** estado efetivo do nó (ausente nos canvases) */
  status?: Status;
  expired?: boolean;
  level?: number;
  domain?: string;
  score: number;
  /** melhor campo, com os termos casados entre «» */
  snippet: string;
  snippetField?: string;
  link?: string;
  /** estado do canvas (`atual`, `desatualizado`) */
  state?: string;
  /** tags do canvas (os nós não trazem tags na busca) */
  tags?: string[];
  /** nós que o canvas cita */
  nodes?: string[];
  sections?: SearchSection[];
  /** `both` (léxico e semântico) ou `semantic` (só semântico) quando a camada semântica entrou */
  reason?: "both" | "semantic" | string;
  similarity?: number;
  associatedTerms?: string[];
}

/** Envelope da busca com `mode=auto` ou `hybrid` (no modo léxico a rota devolve só a lista). */
export interface SearchReport {
  facets?: Record<string, Record<string, number>>;
  domains?: Domain[];
  featuredNode?: Node;
  neighbors?: { edge: Pick<Edge, "id" | "type">; node: Pick<Node, "id" | "title">; out: boolean }[];
  references?: Pick<CanvasText, "id" | "titulo">[];
  results: SearchHit[];
  warnings: string[];
  /** termos da consulta que nenhum resultado cobre */
  missingTerms: string[];
  /** nenhum resultado tem todos os termos */
  partial: boolean;
  /** correspondências antes do limite */
  total: number;
}

export interface SearchFilters {
  types?: string[];
  domains?: string[];
  tags?: string[];
  statuses?: string[];
  natures?: string[];
  repos?: string[];
  authors?: string[];
  task?: string;
  obsolete?: boolean;
  mode?: string;
}

export interface PendingItem {
  id: string;
  nature: "node" | "edge";
  title: string;
  status: Status;
  nextReviewAt: string;
  divergences?: string[];
}

export interface JournalEntry {
  at: string;
  operation: string;
  id: string;
  nature: string;
  by?: string;
  session?: string;
  task?: string;
  [extra: string]: unknown;
}

/** `diario.json` (rota /live, formato do Python): eventos crus e resumo do período. */
export interface JournalRange {
  eventos: { em: string; operacao: string; id: string; natureza: string; por?: string; sessao?: string; tarefa?: string }[];
  resumo: {
    total: number;
    porOperacao: Record<string, number>;
    porNatureza: Record<string, number>;
    porTipo: Record<string, number>;
    porDominio: Record<string, number>;
    itens: { id: string; natureza: string; operacoes: string[]; eventos: number; ultimo: string; removido: boolean }[];
  };
  periodo: { desde: string | null; ate: string | null };
}

export interface JournalFilters {
  since?: string;
  until?: string;
  domain?: string;
  task?: string;
  by?: string;
  nature?: string;
  operation?: string;
}

export interface Neighborhood {
  center: Node;
  nodes: Node[];
  edges: Edge[];
}

export interface DocumentMeta {
  kind: string;
  id: string;
  contentType: string;
  updatedAt: string;
}

export interface Document extends DocumentMeta {
  body: string;
}

// ------------------------------------------------------------------ Início (`/home`, engine `Kg::home`)

/**
 * Painel de atividade (`inicio.painel` do viewer): `byDay` tem um item por dia da janela (`days`, UTC);
 * `week` compara os últimos 7 dias (`events`) com os 7 anteriores (`previous`); `byDomain`/`byAgent`/`byTask` são
 * os maiores da semana (nome e escritas); `recent` são os itens mais recentes, um por item (verbos em `operations`).
 */
export interface HomeData {
  generatedAt: string;
  days: number;
  totals: { nodes: number; edges: number; canvases: number };
  byDay: { day: string; events: number; byNature: { node: number; edge: number; canvas: number } }[];
  week: { events: number; previous: number; items: number; created: number; agents: number };
  byDomain: { name: string; events: number }[];
  byAgent: { name: string; events: number }[];
  byTask: { name: string; events: number }[];
  recent: {
    id: string;
    nature: "node" | "edge" | "canvas" | string;
    type: string;
    title: string;
    operations: string[];
    events: number;
    last: string;
    by?: string | null;
    task?: string | null;
    removed: boolean;
    /** link no formato do viewer (`index.html#sel=…`): converta com `legacyHref` (router.ts) */
    link?: string | null;
  }[];
}

// ------------------------------------------------------------------ Roadmap (`/roadmap`, engine `Tx::roadmap`)

/** Estados do ciclo de uma Change (valores do engine). */
export type ChangeState = "rascunho" | "proposta" | "aprovada" | "em-implementacao" | "verificada" | "arquivada" | "cancelada";

export interface RoadmapPhase {
  id: string;
  name?: string | null;
}

export interface RoadmapChange {
  id: string;
  title: string;
  state: ChangeState;
  revision: number;
  dependencies: string[];
  /** inversa de `dependencies`, já devolvida pela rota (ordenada) */
  dependents: string[];
  /** estado ainda não iniciado e todas as dependências arquivadas (regra do gate de `kg_change_iniciar`) */
  ready: boolean;
  /** dependências que existem e ainda não foram arquivadas */
  blockedBy: string[];
  /** dependências que não existem no projeto */
  missingDependencies: string[];
  tasks: { total: number; done: number };
  updatedAt?: string | null;
  /** fase (capítulo) da Change: a raia em que a rota a entrega; "sem-fase" quando não tem */
  phase: RoadmapPhase;
}

export interface RoadmapData {
  generatedAt: string;
  /** estados do ciclo, na ordem em que a tela os lista */
  states: ChangeState[];
  totals: { changes: number; ready: number; byState: Partial<Record<ChangeState, number>> };
  phases: { id: string; name?: string | null; changes: RoadmapChange[] }[];
}

// ------------------------------------------------------------------ Tarefas (`/tasks`, engine `tasks_multi` e `task_report_multi`)

export interface TaskCounts {
  nodes: number;
  obsolete: number;
  edges: number;
  canvases: number;
  specs: number;
  pending: number;
  byType: Record<string, number>;
}

export interface TaskIndexEntry {
  task: string;
  period: { from?: string | null; to?: string | null };
  authors: string[];
  counts: TaskCounts;
  state?: "open" | "closed" | null;
  highlight: string;
  projects?: string[];
}

export interface TaskItem {
  id: string;
  nature: "node" | "edge" | "canvas";
  title: string;
  status: Status | string;
  type?: string;
  summary?: string;
  from?: string;
  to?: string;
  description?: string;
  proximity?: number;
  revision?: number;
  state?: string;
  sources: Source[];
  project?: string;
}

export interface TaskSpec {
  capability: string;
  linked: boolean;
  exists: boolean;
  purpose: string;
  revision?: number | null;
  requirements: number;
  cites: { requirement: string; name: string; nodes: string[] }[];
  project?: string;
}

export interface TaskReport {
  task: string;
  tag: string;
  period: TaskIndexEntry["period"];
  authors: string[];
  counts: TaskCounts;
  excerpt: { nodes: TaskItem[]; edges: TaskItem[] };
  record: { state: "open" | "closed" | string; syntheses?: string[]; specs?: string[]; openedAt?: string; openedBy?: string; closedAt?: string } | null;
  project?: string | null;
  projects: string[];
  decisions: TaskItem[];
  rulesAndFlows: TaskItem[];
  knowledge: TaskItem[];
  canvases: TaskItem[];
  specs: TaskSpec[];
  pending: TaskItem[];
  obsolete: TaskItem[];
}

/** Resposta de `/tasks` e `/tasks/{id}` como a rota pode devolvê-la: `id` no lugar de `task`, grupos em `groups`. */
type RawTask = Omit<TaskIndexEntry, "task"> & { task?: string; id?: string };
type RawTaskReport = Omit<TaskReport, "task" | "decisions" | "rulesAndFlows" | "knowledge"> & {
  task?: string;
  id?: string;
  groups?: Partial<Pick<TaskReport, "decisions" | "rulesAndFlows" | "knowledge">>;
} & Partial<Pick<TaskReport, "decisions" | "rulesAndFlows" | "knowledge">>;

function taskEntry(t: RawTask): TaskIndexEntry {
  const { id, task, ...rest } = t;
  return { ...rest, task: task ?? id ?? "", authors: rest.authors ?? [], highlight: rest.highlight ?? "" };
}

function taskReport(r: RawTaskReport): TaskReport {
  const { id, task, groups, ...rest } = r;
  const group = (k: "decisions" | "rulesAndFlows" | "knowledge") => groups?.[k] ?? r[k] ?? [];
  return {
    ...rest,
    task: task ?? id ?? "",
    decisions: group("decisions"),
    rulesAndFlows: group("rulesAndFlows"),
    knowledge: group("knowledge"),
    authors: rest.authors ?? [],
    excerpt: rest.excerpt ?? { nodes: [], edges: [] },
    projects: rest.projects ?? [],
  };
}

// ------------------------------------------------------------------ Changes e specs (`/changes`, `/specs`; engine `changes/read.rs`)
//
// O servidor entrega estes JSON com campos em inglês (`title`, `goal`, `tasks.done`…) e os estados do ciclo também em
// inglês (`in-progress`). Os normalizadores abaixo aceitam esse formato e o do engine/Python (`titulo`, `tarefas.concluidas`,
// `em-implementacao`) e devolvem sempre o modelo da tela. O canvas da Change é conteúdo livre (DSL em português): chega
// intacto, ou, se o tradutor de campos da rota o atravessou, é restaurado por `restoreCanvas`.

export interface ChangePhase {
  id: string;
  name?: string;
}

/** Linha de `GET /changes` (`Tx::index`). */
export interface ChangeIndexEntry {
  id: string;
  title: string;
  goal: string;
  state: ChangeState;
  revision: number;
  /** situação do canvas da Change: atual, desatualizada, ausente, historica */
  presentation: string;
  phase: ChangePhase | null;
  tasks: { total: number; done: number };
  capabilities: string[];
  blockingConflicts: number;
  updatedAt: string | null;
  imported: boolean;
  verificationOutdated: boolean;
}

export interface ChangeRevision {
  revision: number;
  at?: string;
  by?: string;
  hash?: string;
}

export interface ChangeApproval {
  approvedBy: string;
  registeredBy?: string;
  at: string;
  revision: number;
}

export interface ChangeVerification {
  result: string;
  by?: string;
  at?: string;
  revision?: number;
  summary?: Record<string, number>;
}

/** Registro de auditoria de uma Change (operação, sessão, tarefa). */
export interface ChangeHistoryEntry {
  at: string;
  operation: string;
  revision?: number;
  by?: string;
  session?: string;
  from?: string;
  to?: string;
  task?: string;
  note?: string;
}

/** `GET /changes/{id}?revision=` (`Tx::view`): contrato, canvas resolvido, progresso e histórico. */
export interface ChangeView {
  id: string;
  title: string;
  goal: string;
  state: ChangeState;
  revision: number;
  currentRevision: number;
  revisions: ChangeRevision[];
  presentation: string;
  warning: string | null;
  phase: ChangePhase | null;
  /** canvas da Change com as normas resolvidas (mesmo formato de um canvas do leitor) */
  canvas: CanvasDoc;
  tasks: { total: number; done: number };
  approval: ChangeApproval | null;
  verification: ChangeVerification | null;
  verificationOutdated: boolean;
  blocking: number;
  history: ChangeHistoryEntry[];
}

export type ChangeDiffKind = "adicionado" | "removido" | "alterado";

/** `GET /changes/{id}/diff?from=&to=`: diferenças semânticas do contrato entre duas revisões. */
export interface ChangeDiff {
  id: string;
  from: number;
  to: number;
  changes: { section: string; id?: string; kind: ChangeDiffKind | string; fields: string[]; before: unknown; after: unknown }[];
}

export interface SpecIndexEntry {
  id: string;
  purpose: string;
  revision: number;
  /** requisitos com nome (a rota completa os traz; a resumida só a contagem) */
  requirements: { id: string; name: string; revision?: number }[];
  requirementCount: number;
  /** requisitos removidos; ausente quando a rota não informa */
  removed: number | null;
}

export interface SpecIndex {
  /** quem tem a autoridade sobre as specs: kg, em-transicao ou nenhuma; ausente quando a rota não informa */
  authority: string | null;
  specs: SpecIndexEntry[];
}

export interface SpecScenario {
  id: string;
  name: string;
  mandatory: boolean;
  steps: string[];
}

export interface SpecRequirement {
  id: string;
  name: string;
  revision: number;
  statement: string;
  scenarios: SpecScenario[];
  nodes: string[];
  sources: string[];
  depends: string[];
  updatedByChange?: string;
  updatedAt?: string;
}

export interface SpecHistoryEntry {
  revision: number;
  change?: string;
  by?: string;
  at?: string;
  operations: { operation: string; requirement: string }[];
}

export interface Spec {
  capability: string;
  purpose: string;
  revision: number;
  requirements: SpecRequirement[];
  removed: { id: string; name?: string; reason?: string; byChange?: string; at?: string }[];
  history: SpecHistoryEntry[];
  /** Changes que tocam a capacidade (a rota `/specs/{cap}` as traz) */
  changes: { id: string; state: ChangeState }[];
}

type Rec = Record<string, unknown>;
const rec = (v: unknown): Rec => (v && typeof v === "object" && !Array.isArray(v) ? (v as Rec) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const pick = (o: Rec, ...keys: string[]): unknown => {
  for (const k of keys) if (o[k] !== undefined && o[k] !== null) return o[k];
  return undefined;
};
const str = (v: unknown, fallback = ""): string => (typeof v === "string" ? v : v == null ? fallback : String(v));
const num = (v: unknown, fallback = 0): number => (typeof v === "number" && isFinite(v) ? v : fallback);
const strs = (v: unknown): string[] => arr(v).map((x) => str(x)).filter(Boolean);

const STATE_FROM_EN: Record<string, ChangeState> = {
  draft: "rascunho",
  proposed: "proposta",
  approved: "aprovada",
  "in-progress": "em-implementacao",
  verified: "verificada",
  archived: "arquivada",
  cancelled: "cancelada",
};

/** Estado do ciclo de uma Change nos dois formatos (`in-progress` ou `em-implementacao`) → o do engine. */
export const changeState = (v: unknown): ChangeState => (STATE_FROM_EN[str(v)] ?? str(v)) as ChangeState;

function phaseOf(v: unknown): ChangePhase | null {
  if (typeof v === "string") return v ? { id: v } : null;
  const o = rec(v);
  const id = str(pick(o, "id"));
  return id ? { id, name: str(pick(o, "name", "nome")) || undefined } : null;
}

const progressOf = (v: unknown) => {
  const o = rec(v);
  return { total: num(o.total), done: num(pick(o, "done", "concluidas", "completed")) };
};

export function changeEntry(raw: unknown): ChangeIndexEntry {
  const r = rec(raw);
  return {
    id: str(r.id),
    title: str(pick(r, "title", "titulo")) || str(r.id),
    goal: str(pick(r, "goal", "objetivo")),
    state: changeState(pick(r, "state", "estado")),
    revision: num(pick(r, "revision", "revisao"), 1),
    presentation: str(pick(r, "presentation", "apresentacao"), "atual"),
    phase: phaseOf(pick(r, "phase", "fase")),
    tasks: progressOf(pick(r, "tasks", "tarefas")),
    capabilities: strs(pick(r, "capabilities", "capacidades")),
    blockingConflicts: num(pick(r, "blockingConflicts", "conflitosBloqueantes")),
    updatedAt: str(pick(r, "updatedAt", "atualizadoEm")) || null,
    imported: Boolean(pick(r, "imported", "importada")),
    verificationOutdated: Boolean(pick(r, "verificationOutdated", "verificacaoDesatualizada")),
  };
}

/** Estados do ciclo na ordem do viewer (usada quando a rota não devolve `states`). */
const CYCLE_ORDER: ChangeState[] = ["rascunho", "proposta", "aprovada", "em-implementacao", "verificada", "arquivada", "cancelada"];

/**
 * `GET /roadmap` (`Tx::roadmap`, `roadmap.json` do Python): aceita os campos em inglês da rota (`phases`, `title`,
 * `tasks.done`, estados `in-progress`) e os do engine/Python (`fases`, `titulo`, `tarefas.concluidas`, `em-implementacao`).
 */
export function roadmapData(raw: unknown): RoadmapData {
  const r = rec(raw);
  const totals = rec(pick(r, "totals", "totais"));
  const byState: Partial<Record<ChangeState, number>> = {};
  for (const [k, v] of Object.entries(rec(pick(totals, "byState", "porEstado")))) byState[changeState(k)] = num(v);
  const phases = arr(pick(r, "phases", "fases")).map((p) => {
    const lane = rec(p);
    const id = str(lane.id) || "sem-fase";
    const name = str(pick(lane, "name", "nome")) || null;
    const phase: RoadmapPhase = { id, name };
    return {
      id,
      name,
      changes: arr(lane.changes).map((c): RoadmapChange => {
        const x = rec(c);
        const own = pick(x, "phase", "fase");
        const t = rec(pick(x, "tasks", "tarefas"));
        return {
          id: str(x.id),
          title: str(pick(x, "title", "titulo")) || str(x.id),
          state: changeState(pick(x, "state", "estado")),
          revision: num(pick(x, "revision", "revisao"), 1),
          dependencies: strs(pick(x, "dependencies", "dependencias")),
          dependents: strs(pick(x, "dependents", "dependentes")),
          ready: Boolean(pick(x, "ready", "pronta")),
          blockedBy: strs(pick(x, "blockedBy", "bloqueadaPor")),
          missingDependencies: strs(pick(x, "missingDependencies", "dependenciasAusentes")),
          tasks: { total: num(t.total), done: num(pick(t, "done", "concluidas", "completed")) },
          updatedAt: str(pick(x, "updatedAt", "atualizadoEm")) || null,
          phase: (own ? phaseOf(own) : null) ?? phase,
        };
      }),
    };
  });
  const states = arr(r.states).map(changeState);
  return {
    generatedAt: str(pick(r, "generatedAt", "geradoEm")),
    states: states.length ? states : CYCLE_ORDER,
    totals: { changes: num(totals.changes), ready: num(pick(totals, "ready", "prontas")), byState },
    phases,
  };
}

// campos que o tradutor de campos das rotas troca de nome (e o inverso), para devolver o canvas à DSL em português
const CANVAS_KEYS: Record<string, string> = {
  title: "titulo",
  goal: "objetivo",
  scope: "escopo",
  state: "estado",
  revision: "revisao",
  currentRevision: "revisaoAtual",
  revisions: "revisoes",
  warning: "aviso",
  presentation: "apresentacao",
  phase: "fase",
  tasks: "tarefas",
  updatedAt: "atualizadoEm",
  capabilities: "capacidades",
  history: "historico",
  capability: "capacidade",
  purpose: "proposito",
  requirements: "requisitos",
  removed: "removidos",
  name: "nome",
  text: "texto",
  nodes: "nos",
  scenarios: "cenarios",
  given: "dado",
  when: "quando",
  then: "entao",
  changes: "mudancas",
  from: "de",
  to: "para",
  updatedBy: "atualizadoPor",
  createdAt: "criadoEm",
  createdBy: "criadoPor",
  authority: "autoridade",
  schema: "esquema",
};

/** Nomes de campos e estados de volta ao formato da DSL e do contrato, em português. */
function restoreKeys(v: unknown, key?: string): unknown {
  if (Array.isArray(v)) return v.map((x) => restoreKeys(x));
  if (v && typeof v === "object") return Object.fromEntries(Object.entries(v).map(([k, x]) => [CANVAS_KEYS[k] ?? k, restoreKeys(x, k)]));
  return key === "state" && typeof v === "string" ? (STATE_FROM_EN[v] ?? v) : v;
}

/** Desfaz a tradução de campos feita pela rota dentro do canvas (só age quando o documento chegou traduzido). */
export function restoreCanvas(raw: unknown): CanvasDoc {
  const doc = rec(raw);
  if (doc.title === undefined || doc.titulo !== undefined) return doc as CanvasDoc;
  return restoreKeys(doc) as CanvasDoc;
}

function historyEntry(raw: unknown): ChangeHistoryEntry {
  const r = rec(raw);
  return {
    at: str(pick(r, "em", "at")),
    operation: str(pick(r, "operacao", "operation")),
    revision: pick(r, "revisao", "revision") === undefined ? undefined : num(pick(r, "revisao", "revision")),
    by: str(pick(r, "por", "by")) || undefined,
    session: str(pick(r, "sessao", "session")) || undefined,
    from: str(pick(r, "de", "from")) || undefined,
    to: str(pick(r, "para", "to")) || undefined,
    task: str(pick(r, "tarefa", "task")) || undefined,
    note: str(pick(r, "nota", "note")) || undefined,
  };
}

export function changeView(raw: unknown): ChangeView {
  const r = rec(raw);
  const approval = pick(r, "approval", "aprovacao");
  const verification = pick(r, "verification", "verificacao");
  const a = rec(approval);
  const v = rec(verification);
  return {
    id: str(r.id),
    title: str(pick(r, "title", "titulo")) || str(r.id),
    goal: str(pick(r, "goal", "objetivo")),
    state: changeState(pick(r, "state", "estado")),
    revision: num(pick(r, "revision", "revisao"), 1),
    currentRevision: num(pick(r, "currentRevision", "revisaoAtual"), num(pick(r, "revision", "revisao"), 1)),
    revisions: arr(pick(r, "revisions", "revisoes")).map((x) => {
      const o = rec(x);
      return { revision: num(pick(o, "revision", "revisao")), at: str(pick(o, "em", "at")) || undefined, by: str(pick(o, "por", "by")) || undefined, hash: str(o.hash) || undefined };
    }),
    presentation: str(pick(r, "presentation", "apresentacao"), "atual"),
    warning: str(pick(r, "warning", "aviso")) || null,
    phase: phaseOf(pick(r, "phase", "fase")),
    canvas: restoreCanvas(r.canvas),
    tasks: progressOf(pick(r, "tasks", "tarefas")),
    approval: approval
      ? {
          approvedBy: str(pick(a, "approvedBy", "aprovadoPor")),
          registeredBy: str(pick(a, "registeredBy", "registradoPor")) || undefined,
          at: str(pick(a, "em", "at")),
          revision: num(pick(a, "revision", "revisao")),
        }
      : null,
    verification: verification
      ? {
          result: str(pick(v, "resultado", "result")),
          by: str(pick(v, "por", "by")) || undefined,
          at: str(pick(v, "em", "at")) || undefined,
          revision: pick(v, "revision", "revisao") === undefined ? undefined : num(pick(v, "revision", "revisao")),
          summary: pick(v, "resumo", "summary") ? (rec(pick(v, "resumo", "summary")) as Record<string, number>) : undefined,
        }
      : null,
    verificationOutdated: Boolean(pick(r, "verificationOutdated", "verificacaoDesatualizada")),
    blocking: num(pick(r, "blocking", "bloqueios")),
    history: arr(pick(r, "history", "historico")).map(historyEntry),
  };
}

export function changeDiff(raw: unknown): ChangeDiff {
  const r = rec(raw);
  return {
    id: str(r.id),
    from: num(pick(r, "from", "de")),
    to: num(pick(r, "to", "para")),
    changes: arr(pick(r, "changes", "mudancas")).map((x) => {
      const o = rec(x);
      return {
        section: str(pick(o, "secao", "section")),
        id: str(o.id) || undefined,
        kind: str(pick(o, "mudanca", "kind"), "alterado"),
        fields: strs(pick(o, "campos", "fields")),
        before: restoreKeys(pick(o, "antes", "before")),
        after: restoreKeys(pick(o, "depois", "after")),
      };
    }),
  };
}

/** Aceita a resposta completa do engine (`{autoridade, specs}`) e a resumida da rota (lista de `{id, purpose, revision, requirements}`). */
export function specIndex(raw: unknown): SpecIndex {
  const wrapped = !Array.isArray(raw);
  const list = wrapped ? arr(rec(raw).specs) : (raw as unknown[]);
  return {
    authority: wrapped ? str(pick(rec(raw), "authority", "autoridade")) || null : null,
    specs: list.map((x) => {
      const o = rec(x);
      const reqs = pick(o, "requirements", "requisitos");
      const named = Array.isArray(reqs) ? reqs.map((q) => ({ id: str(rec(q).id), name: str(pick(rec(q), "name", "nome")) || str(rec(q).id), revision: num(pick(rec(q), "revision", "revisao")) })) : [];
      const removed = pick(o, "removed", "removidos");
      return {
        id: str(pick(o, "id", "capability", "capacidade")),
        purpose: str(pick(o, "purpose", "proposito")),
        revision: num(pick(o, "revision", "revisao"), 1),
        requirements: named,
        requirementCount: Array.isArray(reqs) ? reqs.length : num(reqs),
        removed: Array.isArray(removed) ? removed.length : typeof removed === "number" ? removed : null,
      };
    }),
  };
}

function scenario(raw: unknown): SpecScenario {
  const o = rec(raw);
  const given = arr(pick(o, "given", "dado")).map((p) => `GIVEN ${str(p)}`);
  const when = arr(pick(o, "when", "quando")).map((p) => `WHEN ${str(p)}`);
  const then = arr(pick(o, "then", "entao")).map((p) => `THEN ${str(p)}`);
  const steps = strs(pick(o, "passos", "steps"));
  return {
    id: str(o.id),
    name: str(pick(o, "name", "nome")) || str(o.id),
    mandatory: pick(o, "obrigatorio", "mandatory") !== false,
    steps: steps.length ? steps : [...given, ...when, ...then],
  };
}

function sourceText(v: unknown): string {
  if (typeof v === "string") return v;
  const o = rec(v);
  return str(pick(o, "referencia", "reference", "caminho", "path", "url")) || JSON.stringify(v);
}

function requirement(raw: unknown): SpecRequirement {
  const o = rec(raw);
  return {
    id: str(o.id),
    name: str(pick(o, "name", "nome")) || str(o.id),
    revision: num(pick(o, "revision", "revisao"), 1),
    statement: str(pick(o, "enunciado", "statement", "text", "texto")),
    scenarios: arr(pick(o, "scenarios", "cenarios")).map(scenario),
    nodes: strs(pick(o, "nodes", "nos")),
    sources: arr(pick(o, "fontes", "sources")).map(sourceText),
    depends: strs(pick(o, "depende", "depends")),
    updatedByChange: str(pick(o, "atualizadoPorChange", "updatedByChange")) || undefined,
    updatedAt: str(pick(o, "atualizadoEm", "updatedAt")) || undefined,
  };
}

export function specView(raw: unknown): Spec {
  const r = rec(raw);
  // a rota entrega `requirements` (quantidade) e `requirementList`; o engine entrega `requisitos` (lista)
  const listed = pick(r, "requirementList", "requisitos") ?? (Array.isArray(r.requirements) ? r.requirements : []);
  return {
    capability: str(pick(r, "capability", "capacidade")),
    purpose: str(pick(r, "purpose", "proposito")),
    revision: num(pick(r, "revision", "revisao"), 1),
    requirements: arr(listed).map(requirement),
    removed: arr(pick(r, "removed", "removidos")).map((x) => {
      const o = rec(x);
      return {
        id: str(o.id),
        name: str(pick(o, "name", "nome")) || undefined,
        reason: str(pick(o, "motivo", "reason")) || undefined,
        byChange: str(pick(o, "removidoPorChange", "removedByChange", "change")) || undefined,
        at: str(pick(o, "em", "at")) || undefined,
      };
    }),
    history: arr(pick(r, "history", "historico")).map((x) => {
      const o = rec(x);
      return {
        revision: num(pick(o, "revision", "revisao")),
        change: str(o.change) || undefined,
        by: str(pick(o, "por", "by")) || undefined,
        at: str(pick(o, "em", "at")) || undefined,
        operations: arr(pick(o, "operacoes", "operations")).map((p) => ({ operation: str(pick(rec(p), "operacao", "operation")), requirement: str(pick(rec(p), "requisito", "requirement")) })),
      };
    }),
    changes: arr(r.changes).map((x) => ({ id: str(rec(x).id), state: changeState(pick(rec(x), "state", "estado")) })),
  };
}

// ------------------------------------------------------------------ canvases (rotas /live, formato do Python)

/** Fonte citada por um canvas (campo `fontes`; nomes do formato em português da DSL). */
export interface CanvasSource {
  tipo: string;
  caminho?: string;
  repo?: string;
  linhas?: [number, number];
  commit?: string;
  hash?: string;
  url?: string;
  referencia?: string;
}

/** Documento de canvas (DSL do kg); os blocos são lidos por components/CanvasBlocks.tsx. */
export interface CanvasDoc {
  id?: string;
  titulo?: string;
  descricao?: string;
  revisao?: number;
  estado?: string;
  tags?: string[];
  nos?: string[];
  blocos?: unknown[];
  secoes?: { id?: string; titulo?: string; pergunta?: string; lead?: string; blocos?: unknown[] }[];
  historico?: { revisao: number; em: string; por: string; nota?: string }[];
  fontes?: CanvasSource[];
  /** divergências dos nós explicados, quando o canvas está desatualizado */
  divergencias?: string[];
  /** termos que o autor marcou para realce de leitura */
  semantica?: { termos?: { texto: string; papel: string }[] };
  tema?: string;
  apresentacao?: { foco?: boolean; perfil?: string };
  roteiro?: unknown;
  documentacao?: unknown;
  criadoPor?: string;
  atualizadoEm?: string;
  atualizadoPor?: string;
  [extra: string]: unknown;
}

export interface CanvasIndexEntry {
  id: string;
  titulo: string;
  descricao?: string;
  revisao: number;
  atualizadoEm?: string;
  atualizadoPor?: string;
  criadoPor?: string;
  tags: string[];
  nos: string[];
  citados: string[];
  estado: "atual" | "desatualizado" | string;
  apoioSuspeito: string[];
  secoes: number;
  trilhasReferenciando: string[];
  trilha?: Record<string, unknown>;
  /** coleção deep: papel (indice ou pagina), nível e estado da revisão */
  papelDeep?: string;
  nivelDeep?: number;
  estadoDeep?: string;
}

export interface CanvasText {
  id: string;
  titulo: string;
  descricao?: string;
  tags: string[];
  estado: string;
  nos: string[];
  texto: string;
  secoes?: { id: string; titulo: string; texto: string }[];
}

export interface CanvasRevisions {
  atual: number;
  revisoes: { revisao: number; guardada: boolean; em: string | null; por: string | null }[];
}

export interface DiffField {
  campo: string;
  de: unknown;
  para: unknown;
  palavras?: { op: "+" | "-"; texto: string }[];
}

export interface DiffItem {
  id: string;
  estado: "adicionado" | "removido" | "alterado" | "igual";
  campos?: DiffField[];
  tipo?: string | null;
  titulo?: string | null;
  movido?: { de: number; para: number };
  movida?: { de: number; para: number };
  blocos?: DiffItem[];
}

export interface CanvasDiff {
  de: unknown;
  para: unknown;
  topo: DiffField[];
  blocos: DiffItem[];
  secoes: DiffItem[];
  resumo?: string[];
}

// ------------------------------------------------------------------ prévia de fonte (`/source`, porte de fonte_previa.py)

export interface SourcePreview {
  item: string;
  nature: string;
  index: number;
  source: Source;
  /** confere, movida, alterada, removida, indisponivel ou nao-local */
  state: string;
  currentLines?: [number, number];
  excerpt?: { n: number; text: string }[];
  editor?: string;
  remote?: string;
}

// ------------------------------------------------------------------ painel de configuração (`kg config panel`)

export interface PanelRole {
  provedor?: string;
  modelo?: string;
  esforco?: string;
  /** só no perfil efetivo: de onde vale (`global` ou `projeto`) */
  origem?: string;
}

/** Papéis do perfil de um harness (`simples`, `medio`, `alto`, `complexo`, `orquestrador`). */
export interface HarnessRoles {
  [role: string]: PanelRole;
}

export interface PanelModel {
  id: string;
  nome: string;
  esforcos: string[];
}

export interface PanelProvider {
  id: string;
  catalogo?: boolean;
  /** o modelo pode ser digitado (id ou apelido), além dos do catálogo */
  entradaLivre?: boolean;
  padraoModelo?: string;
  modelos: PanelModel[];
  esforcos: string[];
}

export interface HarnessCapabilities {
  harness: string;
  instalado: boolean;
  versao?: string | null;
  provedores: PanelProvider[];
  limitacoes: string[];
  avisos: string[];
  delegacao: { suportada: boolean; mecanismo: string };
  comandos: { formato: string; local: string };
}

/** Situação da aplicação num escopo (`usuario` ou `projeto`). */
export interface HarnessSituation {
  harness?: string;
  escopo?: string;
  destino?: string;
  aplicado?: boolean;
  problemas?: string[];
  estado?: string;
}

export interface ConfigHarness {
  capacidades: HarnessCapabilities;
  global: HarnessRoles;
  override: HarnessRoles;
  efetivo: HarnessRoles;
  situacao: Record<string, HarnessSituation>;
}

export interface ConfigState {
  projeto: string;
  diretorio: string;
  arquivo: string;
  revisao: number;
  papeis: string[];
  harnesses: Record<string, ConfigHarness>;
  escalonamento?: unknown;
  paralelismo?: unknown;
}

/** Problema de uma combinação (`caminho` = `<harness>.<papel>.<campo>`). */
export interface PanelProblem {
  codigo?: string;
  caminho?: string;
  mensagem: string;
  dica?: string;
}

export interface PanelValidation {
  valido: boolean;
  problemas: PanelProblem[];
  avisos: string[];
  faltando?: string[];
}

export interface PanelSaved {
  harness: string;
  projeto: string | null;
  revisao: number;
  mudou: boolean;
  papeis: HarnessRoles;
  avisos: string[];
}

export interface PanelFile {
  arquivo: string;
  relativo: string;
  /** `criar`, `atualizar`, `igual` ou `conflito` (arquivo que não é do kg) */
  acao: string;
  diff?: string;
}

export interface PanelPlan {
  harness: string;
  escopo: string;
  destino: string;
  arquivos: PanelFile[];
  /** assinatura do que o preview mostrou; o `aplicar` recusa se algo mudou */
  plano: string;
  avisos: string[];
  conflitos: string[];
}

export interface PanelApplied {
  harness: string;
  escopo: string;
  destino: string;
  mudou: boolean;
  alterados: string[];
  backups: string[];
  avisos: string[];
}

export interface PanelReverted {
  harness: string;
  destino: string;
  revertidos: string[];
  avisos: string[];
}

// ------------------------------------------------------------------ erros

export type ApiErrorKind = "offline" | "not-found" | "forbidden" | "missing-route" | "invalid" | "conflict" | "server" | "client";

export class ApiError extends Error {
  readonly kind: ApiErrorKind;
  constructor(
    message: string,
    readonly status: number,
    readonly code?: string,
    readonly hint?: string,
    kind?: ApiErrorKind,
    readonly path?: string,
  ) {
    super(message);
    this.kind = kind ?? kindOf(status);
  }
}

function kindOf(status: number): ApiErrorKind {
  if (status === 0) return "offline";
  if (status === 404) return "not-found";
  if (status === 401 || status === 403) return "forbidden";
  if (status === 409) return "conflict";
  if (status >= 400 && status < 500) return "invalid";
  return "server";
}

/** Lê o erro da API: `{error:{code,message,hint}}` (rotas /api) ou `{codigo,mensagem,dica}` (rotas /live e painel). */
export async function readError(response: Response, path?: string): Promise<ApiError> {
  let body: Record<string, unknown> = {};
  try {
    body = await response.json();
  } catch {
    /* sem corpo JSON */
  }
  const e = (body.error ?? {}) as { code?: string; message?: string; hint?: string };
  const detail = e.message ?? (body.mensagem as string | undefined);
  const kind = kindOf(response.status);
  const message = detail ? `${T.errors[kind]} ${detail}` : T.errors[kind];
  return new ApiError(message, response.status, e.code ?? (body.codigo as string | undefined), e.hint ?? (body.dica as string | undefined), kind, path);
}

// ------------------------------------------------------------------ transporte

type Params = Record<string, string | number | boolean | undefined | null>;

function url(path: string, params?: Params): string {
  const query = new URLSearchParams();
  for (const [k, v] of Object.entries(params ?? {})) if (v !== undefined && v !== null && v !== "") query.set(k, String(v));
  const s = query.toString();
  return `/${path}${s ? `?${s}` : ""}`;
}

async function send(path: string, params: Params | undefined, init: RequestInit): Promise<Response> {
  const target = url(path, params);
  let response: Response;
  try {
    const headers = new Headers(init?.headers);
    if (privateSession()) headers.set("x-kg-private","1");
    response = await fetch(target, { credentials: "same-origin", cache: privateSession() ? "no-store" : "default", ...init, headers });
  } catch {
    throw new ApiError(T.errors.offline, 0, "OFFLINE", T.errors.offlineHint, "offline", target);
  }
  noteResponse(response.headers);
  if (!response.ok) throw await readError(response, target);
  return response;
}

/** O servidor responde com o `index.html` da SPA para caminhos que não conhece: é uma rota que ainda não existe. */
function missingRoute(response: Response, target: string): ApiError | undefined {
  const type = response.headers.get("content-type") ?? "";
  if (!type.includes("text/html")) return undefined;
  return new ApiError(T.errors.missingRoute(target.split("?")[0]), 404, "ROUTE_MISSING", T.errors.missingRouteHint, "missing-route", target);
}

async function json<T>(path: string, params?: Params, headers?: Record<string, string>, signal?: AbortSignal): Promise<T> {
  const response = await send(path, params, { headers: { Accept: "application/json", ...headers }, signal });
  const missing = missingRoute(response, url(path, params));
  if (missing) throw missing;
  return response.json() as Promise<T>;
}

async function text(path: string, params?: Params): Promise<string> {
  const response = await send(path, params, { headers: { Accept: "text/markdown, text/plain" } });
  const missing = missingRoute(response, url(path, params));
  if (missing) throw missing;
  return response.text();
}

const enc = encodeURIComponent;
const p = (project: string) => `api/projects/${enc(project)}`;
const live = (project: string) => `live/${enc(project)}`;
const list = (v?: string[]) => (v?.length ? v.join(",") : undefined);

// ------------------------------------------------------------------ painel de configuração: sessão e transporte
//
// O painel (`kg config panel`) é um servidor à parte, só em loopback. Ele confere `Host`, exige o token no cabeçalho
// `X-KG-Token`, só aceita escrita com `Origin` igual ao dele e não manda cabeçalhos CORS. Por isso a tela só funciona
// quando a página é servida pelo próprio painel (mesma origem, `base` vazio); de outra origem (ex.: `kg serve`) o
// navegador bloqueia as chamadas e a tela explica o motivo. Nada aqui contorna essas checagens.

const TOKEN_KEY = "kg-config:t";
const BASE_KEY = "kg-config:u";

/** Como a tela fala com o painel: `base` vazio = a própria origem da página; senão `http://127.0.0.1:<porta>`. */
export interface PanelConnection {
  base: string;
  token: string;
}

const LOOPBACK = new Set(["127.0.0.1", "localhost", "[::1]"]);

/** Endereço do painel (`http://127.0.0.1:<porta>/#t=<token>`) → origem e token; `undefined` se não for loopback. */
export function parsePanelAddress(text: string): { base: string; token: string } | undefined {
  let u: URL;
  try {
    u = new URL(text.trim());
  } catch {
    return undefined;
  }
  if ((u.protocol !== "http:" && u.protocol !== "https:") || !LOOPBACK.has(u.hostname)) return undefined;
  const hash = u.hash.slice(1);
  const params = new URLSearchParams(hash.includes("?") ? hash.slice(hash.indexOf("?") + 1) : hash);
  return { base: u.origin, token: params.get("t") ?? new URLSearchParams(u.search).get("t") ?? "" };
}

/** Origem do painel sem barra final; a da própria página vira "" (mesma origem). */
function panelBase(base?: string | null): string {
  const b = (base ?? "").replace(/\/$/, "");
  return b === location.origin ? "" : b;
}

/**
 * Sessão do painel: o token e a origem chegam em `?t=` e `?u=` da rota de configuração (a tela os tira da URL) ou
 * da cola do endereço; ficam só na sessão do navegador.
 */
export function panelSession(fromUrl?: { token?: string | null; base?: string | null }): PanelConnection {
  try {
    if (fromUrl?.token) {
      sessionStorage.setItem(TOKEN_KEY, fromUrl.token);
      if (fromUrl.base) sessionStorage.setItem(BASE_KEY, fromUrl.base);
      else sessionStorage.removeItem(BASE_KEY);
      return { token: fromUrl.token, base: panelBase(fromUrl.base) };
    }
    return { token: sessionStorage.getItem(TOKEN_KEY) ?? "", base: panelBase(sessionStorage.getItem(BASE_KEY)) };
  } catch {
    return { token: fromUrl?.token ?? "", base: panelBase(fromUrl?.base) };
  }
}

export function clearPanelSession() {
  try {
    sessionStorage.removeItem(TOKEN_KEY);
    sessionStorage.removeItem(BASE_KEY);
  } catch {
    /* sem armazenamento */
  }
}

/** Erro do painel, com o corpo `{codigo, mensagem, caminho, dica, erros?, ...}` que a tela usa (409, 422). */
export class PanelError extends ApiError {
  constructor(
    message: string,
    status: number,
    readonly body: { codigo?: string; caminho?: string; dica?: string; erros?: PanelProblem[] },
    kind?: ApiErrorKind,
  ) {
    super(message, status, body.codigo, body.dica, kind);
  }
}

async function panel<T>(route: string, conn: PanelConnection, body?: unknown): Promise<T> {
  const target = `${conn.base}/api/${route}`;
  let response: Response;
  try {
    response = await fetch(target, {
      method: body === undefined ? "GET" : "POST",
      cache: "no-store",
      credentials: "omit",
      referrerPolicy: "no-referrer",
      headers: { "X-KG-Token": conn.token, Accept: "application/json", ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    const message = conn.base ? T.config.errors.crossOrigin(conn.base, location.origin) : T.config.errors.unreachable;
    throw new PanelError(message, 0, { codigo: "PANEL_UNREACHABLE", dica: T.config.errors.unreachableHint }, "offline");
  }
  if ((response.headers.get("content-type") ?? "").includes("text/html")) {
    throw new PanelError(T.config.errors.notPanel(location.origin), 404, { codigo: "PANEL_ABSENT", dica: T.config.errors.notPanelHint }, "missing-route");
  }
  let data: Record<string, unknown> = {};
  try {
    data = await response.json();
  } catch {
    /* resposta sem JSON */
  }
  if (!response.ok) {
    const e = data as { mensagem?: string; codigo?: string; caminho?: string; dica?: string; erros?: PanelProblem[] };
    const kind: ApiErrorKind = response.status === 409 ? "conflict" : response.status === 403 ? "forbidden" : response.status >= 500 ? "server" : "invalid";
    throw new PanelError(e.mensagem ?? `HTTP ${response.status}`, response.status, e, kind);
  }
  return data as T;
}

// ------------------------------------------------------------------ rotas

function searchQuery(q: string, limit: number, f: SearchFilters) {
  return {
    // a rota exige `q`; "url()" descarta o valor vazio, então a consulta vazia (listar tudo) vai como um espaço
    q: q || " ",
    limit,
    types: list(f.types),
    domains: list(f.domains),
    tags: list(f.tags),
    statuses: list(f.statuses),
    natures: list(f.natures),
    repos: list(f.repos),
    authors: list(f.authors),
    task: f.task,
    mode: f.mode,
    obsolete: f.obsolete ? true : undefined,
  };
}

/** Estados da prévia de fonte: a rota os dá em inglês; o selo e o texto da tela usam os do viewer. */
const SOURCE_STATE: Record<string, string> = {
  matches: "confere",
  moved: "movida",
  changed: "alterada",
  removed: "removida",
  unavailable: "indisponivel",
  "not-local": "nao-local",
};
const sourceState = (state: string) => SOURCE_STATE[state] ?? state;

export const api = {
  health: () => json<{ ok: boolean; backend: string; version: string }>("api/health"),
  projects: () => json<Project[]>("api/projects"),
  projectsLight: () => json<Project[]>("api/projects", { light: true }),
  stats: (project: string) => json<Stats>(p(project)),
  schema: (project: string) => json<Schema>(`${p(project)}/schema`),
  graph: (project: string, signal?: AbortSignal) => json<Graph>(`${p(project)}/graph`, undefined, undefined, signal),
  graphPage: (project: string, offset = 0, signal?: AbortSignal, preview = false) =>
    json<GraphPage>(`${p(project)}/graph/page`, { offset, preview: preview || undefined }, undefined, signal),
  node: (project: string, id: string) => json<Node>(`${p(project)}/nodes/${enc(id)}`),
  neighbors: (project: string, id: string, depth = 1) => json<Neighborhood>(`${p(project)}/nodes/${enc(id)}/neighbors`, { depth }),
  search: (project: string, q: string, limit = 30, f: SearchFilters = {}) => json<SearchHit[]>(`${p(project)}/search`, searchQuery(q, limit, f)),
  /** Busca unificada com envelope (total, termos ausentes, resultado parcial): `mode=auto`, no limite de 200 da rota. */
  searchReport: (project: string, q: string, limit = 20, f: SearchFilters = {}, signal?: AbortSignal) =>
    json<SearchReport>(`${p(project)}/search`, { ...searchQuery(q, limit, { mode: "auto", ...f }), facets: true }, undefined, signal),
  pending: (project: string) => json<PendingItem[]>(`${p(project)}/pending`),
  journal: (project: string, opts: { limit?: number; since?: string; until?: string } = {}) => json<JournalEntry[]>(`${p(project)}/journal`, opts),
  documents: (project: string, kind?: string) => json<DocumentMeta[]>(`${p(project)}/documents`, { kind }),
  document: (project: string, kind: string, id: string) => json<Document>(`${p(project)}/document`, { kind, id }),

  // rotas novas (PROMPT-ROTAS): podem responder `missing-route` até a frente de rotas entregar
  home: (project: string, days?: number) => json<HomeData>(`${p(project)}/home`, { days }),
  roadmap: async (project: string, includeCancelled = false) =>
    roadmapData(await json<unknown>(`${p(project)}/roadmap`, { includeCancelled: includeCancelled || undefined })),
  tasks: async (project: string) => (await json<RawTask[]>(`${p(project)}/tasks`)).map(taskEntry),
  task: async (project: string, id: string) => {
    // o engine devolve `{data, markdown}`; a rota pode devolver só `data` (com `id` no lugar de `task` e os grupos de nós em `groups`)
    const r = await json<RawTaskReport | { data: RawTaskReport }>(`${p(project)}/tasks/${enc(id)}`);
    return taskReport("data" in r ? r.data : r);
  },
  taskMarkdown: (project: string, id: string, base?: string) => text(`${p(project)}/tasks/${enc(id)}.md`, { base }),
  changes: async (project: string) => (await json<unknown[]>(`${p(project)}/changes`)).map(changeEntry),
  change: async (project: string, id: string, revision?: number) => changeView(await json<unknown>(`${p(project)}/changes/${enc(id)}`, { revision })),
  changeDiff: async (project: string, id: string, from: number, to: number) => changeDiff(await json<unknown>(`${p(project)}/changes/${enc(id)}/diff`, { from, to })),
  specs: async (project: string) => specIndex(await json<unknown>(`${p(project)}/specs`)),
  spec: async (project: string, capability: string) => specView(await json<unknown>(`${p(project)}/specs/${capability.split("/").map(enc).join("/")}`)),
  canvasMarkdown: (project: string, id: string, opts: { section?: string; base?: string } = {}) =>
    text(`${p(project)}/canvas/${enc(id)}.md`, opts),
  source: async (project: string, item: string, index: number) => {
    const r = await json<Record<string, unknown>>(`${p(project)}/source`, { item, index });
    // nomes do Python (`fonte.json`) aceitos enquanto a rota não fixa os campos em inglês
    return {
      item: (r.item as string) ?? item,
      nature: (r.nature ?? r.natureza) as string,
      index: Number(r.index ?? r.indice ?? index),
      source: (r.source ?? r.fonte) as Source,
      state: sourceState((r.state ?? r.estado) as string),
      currentLines: (r.currentLines ?? r.linhasAtuais) as [number, number] | undefined,
      excerpt: ((r.excerpt ?? r.trecho) as { n?: number; line?: number; text?: string; texto?: string }[] | undefined)?.map((l) => ({ n: l.line ?? l.n ?? 0, text: l.text ?? l.texto ?? "" })),
      editor: r.editor as string | undefined,
      remote: (r.remote ?? r.remoto) as string | undefined,
    } satisfies SourcePreview;
  },

  // canvases e diário (rotas /live, que leem o mesmo banco)
  canvasIndex: (project: string) => json<CanvasIndexEntry[]>(`${live(project)}/canvas/indice.json`),
  canvasTexts: (project: string) => json<CanvasText[]>(`${live(project)}/canvas/textos.json`),
  canvas: (project: string, id: string) => json<CanvasDoc>(`${live(project)}/canvas/${enc(id)}.json`),
  canvasRevisions: (project: string, id: string) => json<CanvasRevisions>(`${live(project)}/canvas/${enc(id)}/revisoes.json`),
  canvasRevision: (project: string, id: string, revision: number) => json<CanvasDoc>(`${live(project)}/canvas/${enc(id)}/revisao/${revision}.json`),
  /** Diferenças estruturais entre duas revisões de um canvas (`kg_core::canvas_diff`). */
  canvasDiff: (project: string, id: string, from: number, to: number) => json<CanvasDiff>(`${live(project)}/canvas/${enc(id)}/diff.json`, { de: from, para: to }),
  /** Diário com filtros e resumo do período (`since`: ISO, `24h`, `7d`, `30d`). */
  journalRange: (project: string, f: JournalFilters = {}) =>
    json<JournalRange>(`${live(project)}/diario.json`, {
      desde: f.since,
      ate: f.until,
      dominio: f.domain,
      tarefa: f.task,
      por: f.by,
      natureza: f.nature,
      operacao: f.operation,
    }),

  // painel de configuração (servidor do `kg config panel`, com token da sessão)
  configState: (conn: PanelConnection, refresh = false) => panel<ConfigState>(`estado${refresh ? "?atualizar=1" : ""}`, conn),
  configValidate: (conn: PanelConnection, body: { harness: string; papeis: Record<string, PanelRole> }) => panel<PanelValidation>("validar", conn, body),
  configSave: (conn: PanelConnection, body: { harness: string; revisao: number; override: boolean; papeis: Record<string, PanelRole | null> }) =>
    panel<PanelSaved>("salvar", conn, body),
  configPreview: (conn: PanelConnection, body: { harness: string; escopo: string }) => panel<PanelPlan>("preview", conn, body),
  configApply: (conn: PanelConnection, body: { harness: string; escopo: string; plano: string; forcar: boolean }) => panel<PanelApplied>("aplicar", conn, body),
  configRevert: (conn: PanelConnection, body: { harness: string; escopo: string }) => panel<PanelReverted>("reverter", conn, body),
};

// ------------------------------------------------------------------ documentos importados

export const CANVAS_KIND = "legacy/canvas";

/** Corpo JSON de um documento do projeto. */
export async function documentJson<T = Record<string, unknown>>(project: string, kind: string, id: string): Promise<T> {
  return JSON.parse((await api.document(project, kind, id)).body) as T;
}

/** Mapa de ids legados para os atuais (documento `legacy/id-map`); vazio quando o projeto não o tem. */
export async function idMap(project: string): Promise<Record<string, string>> {
  try {
    return await documentJson<Record<string, string>>(project, "legacy", "id-map");
  } catch (e) {
    if (e instanceof ApiError && e.kind === "offline") throw e;
    return {};
  }
}
