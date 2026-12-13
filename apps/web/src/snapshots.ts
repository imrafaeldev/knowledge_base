import type {
  CanvasDoc,
  CanvasIndexEntry,
  CanvasText,
  Graph,
  HomeData,
  Project,
  Schema,
  SearchFilters,
  SearchReport,
} from "./api";
import { changeEntry } from "./api";
import { noteResponse } from "./offline";
import { localSearch } from "./searchOffline";
import * as db from "./replica";
import { same, reconcile, type Mutation, type Pending, type Row } from "./merge";

export interface Snapshot {
  database: string;
  cursor: number;
  queue: Pending[];
  contracts: Row[];
  journal: Row[];
  specs: Row;
  lists: Row;

  project: Project;
  generation: number;
  graph: Graph;
  schema: Schema;
  home: HomeData;
  idMap: Record<string, string>;
  documents: CanvasDoc[];
  canvasIndex: CanvasIndexEntry[];
  canvasTexts: CanvasText[];
  saved: string;
}

const OWNER = "kg.offline.owner";
let owner = "";

export function privateSession() {
  return owner !== "" && owner !== "null";
}

if (typeof window !== "undefined")
  window.addEventListener("storage", (event) => {
    if (event.key === OWNER && owner && event.newValue !== owner) location.reload();
  });
let current: Snapshot | undefined;
const downloads = new Map<string, Promise<void>>();
export function key(project: string) {
  return JSON.stringify([owner, project]);
}
export async function savedProjects(): Promise<string[]> {
  if (!owner || !globalThis.indexedDB) return [];
  const keys = await db.keys();
  return keys
    .map((k) => JSON.parse(String(k)) as [string, string])
    .filter(([account]) => account === owner)
    .map(([, name]) => name);
}

export async function clearSnapshots() {
  const previous = owner || localStorage.getItem(OWNER);
  owner = "";
  current = undefined;
  reading = undefined;
  indexed = undefined;
  worker?.terminate();
  worker = undefined;
  epoch++;
  downloads.clear();
  localStorage.removeItem(OWNER);
  if (globalThis.caches) void caches.delete("kg-dados");
  if (previous && globalThis.indexedDB) await db.clearClean(previous);
}

export async function setAccount(account: string | null) {
  const next = JSON.stringify(account);
  const previous = localStorage.getItem(OWNER);
  if (previous && previous !== next) await clearSnapshots();
  owner = next;
  if (globalThis.indexedDB && (await savedProjects()).length) localStorage.setItem(OWNER, next);
}

export async function reopenOffline() {
  owner = localStorage.getItem(OWNER) ?? "";
  return (await savedProjects()).length > 0;
}

export function download(project: string): Promise<void> {
  const running = downloads.get(project);
  if (running) return running;
  const account = owner;
  const pending = (async () => {
    const response = await fetch("/api/projects/" + encodeURIComponent(project) + "/offline", {
      cache: "no-store",
    });
    if (!response.ok) throw new Error("Falha ao baixar projeto");
    const snapshot: Snapshot = await response.json();
    if (
      !account ||
      account !== owner ||
      snapshot.project.name !== project ||
      snapshot.graph.revision !== snapshot.project.revision
    )
      throw new Error("Projeto alterado");
    snapshot.saved = new Date().toISOString();
    const { api } = await import("./api");
    const [tasks, changes, specs, roadmap, pending] = await Promise.all(
      [
        api.tasks(project),
        api.changes(project),
        api.specs(project),
        api.roadmap(project),
        api.pending(project),
      ].map((p) => p.catch(() => undefined)),
    );
    snapshot.lists = { tasks, changes, specs, roadmap, pending };
    if (account !== owner) throw Error("Sessão alterada");
    await db.replace(key(project), snapshot);
    if (owner === account) {
      localStorage.setItem(OWNER, account);
      changed(project);
    }
  })().finally(() => downloads.delete(project));
  downloads.set(project, pending);
  return pending;
}

function taskReport(s: Snapshot, id: string) {
  const record = s.graph.tasks[id];
  const index = s.lists?.tasks?.find((t: Row) => t.task === id);
  if (!record && !index) return;
  const tags = ["task-" + id, "tarefa-" + id];
  const linked = (n: Row) => tags.some((tag) => n.tags?.includes(tag));
  const nodes = s.graph.nodes.filter(linked).map((n) => ({ ...n, nature: "node", status: n.cycle.status }));
  const ids = new Set(nodes.map((n) => n.id));
  const edges = s.graph.edges
    .filter((e) => ids.has(e.from) && ids.has(e.to))
    .map((e) => ({ ...e, nature: "edge", status: e.cycle.status, title: e.description }));
  const canvases = s.documents.filter(linked).map((c) => ({
    id: c.id,
    nature: "canvas",
    title: c.titulo,
    summary: c.descricao,
    revision: c.revisao,
    status: c.estado,
  }));
  const specs = Object.values(s.specs)
    .filter(linked)
    .map((c) => ({
      capability: c.capacidade,
      purpose: c.proposito,
      revision: c.revisao,
      project: s.project.name,
    }));
  const pending = nodes.filter((n) => n.status === "suspect"),
    obsolete = nodes.filter((n) => n.status === "obsolete");
  const byType: Record<string, number> = Object.create(null);
  for (const node of nodes) byType[node.type] = (byType[node.type] ?? 0) + 1;
  return {
    task: id,
    tag: tags[0],
    period: index?.period ?? {},
    authors: index?.authors ?? [],
    record,
    projects: [s.project.name],
    counts: {
      nodes: nodes.length,
      edges: edges.length,
      canvases: canvases.length,
      specs: specs.length,
      pending: pending.length,
      obsolete: obsolete.length,
      byType,
    },
    excerpt: { nodes, edges },
    decisions: nodes.filter((n) => n.type === "decision"),
    rulesAndFlows: nodes.filter((n) => ["flow", "business-rule"].includes(n.type)),
    knowledge: nodes.filter((n) => !["flow", "business-rule", "decision"].includes(n.type)),
    canvases,
    specs,
    pending,
    obsolete,
  };
}

export async function localQuery(key: unknown[]) {
  const [route, project, id, filters, limit] = key;
  if (route === "projectsLight" || route === "projects") {
    if (!owner || localStorage.getItem(OWNER) !== owner) return;
    const names = await savedProjects();
    if (names.length) return names.map((name) => ({ name }));
  }
  if (typeof project !== "string") return;

  const snapshot = await read(project);
  if (!snapshot) return;
  const { graph, schema } = snapshot;
  let value: unknown = snapshot.lists?.[String(route)];
  if (route === "change" && !filters) {
    const c = snapshot.contracts.find((c) => c.contrato.id === id);
    if (c) value = (await import("./api")).changeView({ ...c.contrato, ...c.estado, canvas: c.canvas });
  }
  if (route === "spec" && typeof id === "string" && snapshot.specs[id])
    value = (await import("./api")).specView(snapshot.specs[id]);
  if (route === "task" && typeof id === "string") value = taskReport(snapshot, id);
  if (route === "journal" || route === "journalRange") {
    const opts: Row = typeof id === "string" ? { since: id } : (id ?? {});
    const bound = (v: string | undefined, def: number) => {
      if (!v) return def;
      const m = /^(\d+)([hdw])$/.exec(v);
      return m ? Date.now() - Number(m[1]) * 3600000 * ({ h: 1, d: 24, w: 168 } as Row)[m[2]] : Date.parse(v);
    };
    const start = bound(opts.since, -Infinity),
      end = bound(opts.until, Infinity);
    const entries = snapshot.journal
      .filter((e) => Date.parse(e.at) >= start && Date.parse(e.at) < end)
      .slice(0, opts.limit ?? 10000);
    value =
      route === "journal"
        ? entries
        : {
            eventos: entries.map((e) => ({
              em: e.at,
              operacao: e.operation,
              id: e.id,
              natureza: e.nature,
              por: e.by,
              sessao: e.session,
              tarefa: e.task,
            })),
            resumo: {
              total: entries.length,
              itens: entries
                .filter((e) => ["delete", "remove"].includes(e.operation))
                .map((e) => ({ id: e.id, natureza: e.nature, removido: true })),
            },
          };
  }
  switch (route) {
    case "graph-start":
      value = { page: { ...graph, totalNodes: graph.nodes.length, nextOffset: null }, schema };
      break;
    case "graph+schema":
      value = { graph, schema };
      break;
    case "home":
      if (id === undefined) value = snapshot.home;
      break;
    case "canvas":
      if (!filters) value = snapshot.documents.find((doc) => doc.id === id);
      break;
    case "search":
      value =
        typeof filters === "object" && filters
          ? await search(snapshot, String(id), filters as SearchFilters, Number(limit))
          : (await search(snapshot, String(id), {}, filters === "destino" ? 12 : filters === "paleta" ? 20 : 60))
              .results;
      break;
    case "canvasIndex":
    case "canvasTexts":
    case "idMap":
    case "graph":
    case "schema":
      value = snapshot[route];
      break;
  }
  if (value !== undefined) noteResponse(new Headers({ "x-kg-cache": "1", "x-kg-salvo-em": snapshot.saved }));
  return value;
}

let worker: Worker | undefined;
let indexed: Snapshot | undefined;
let sequence = 0;
async function search(data: Snapshot, term: string, filters: SearchFilters, limit: number) {
  if (typeof Worker === "undefined") return localSearch(data, term, filters, limit);
  const w = (worker ??= new Worker(new URL("./search.worker.ts", import.meta.url), { type: "module" }));
  const id = ++sequence;
  return new Promise<SearchReport>((resolve) => {
    const clean = () => {
      w.removeEventListener("message", onMessage);
      w.removeEventListener("error", fallback);
    };
    const onMessage = (e: MessageEvent) => {
      if (e.data.id === id) {
        clean();
        resolve(e.data.result);
      }
    };
    const fallback = () => {
      clean();
      worker = undefined;
      indexed = undefined;
      resolve(localSearch(data, term, filters, limit));
    };
    w.addEventListener("message", onMessage);
    w.addEventListener("error", fallback);
    w.postMessage({
      id,
      term,
      filters,
      limit,
      snapshot:
        indexed === data
          ? undefined
          : { graph: { nodes: data.graph.nodes }, schema: data.schema, canvasTexts: data.canvasTexts },
    });
    indexed = data;
  });
}
export const uuid = () =>
  crypto.randomUUID?.() ??
  Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
const channel =
  typeof window !== "undefined" && typeof BroadcastChannel !== "undefined"
    ? new BroadcastChannel("kg-replica")
    : null;
let epoch = 0;
function changed(project: string, broadcast = true) {
  current = undefined;
  epoch++;
  if (broadcast) channel?.postMessage(key(project));
  window.dispatchEvent(new CustomEvent("kg-replica", { detail: project }));
}
if (channel)
  channel.onmessage = ({ data }) => {
    const [account, project] = JSON.parse(data);
    if (owner === account) changed(project, false);
  };
export function records(s: Snapshot, entity: string): Row[] {
  switch (entity) {
    case "nodes":
      return s.graph.nodes;
    case "edges":
      return s.graph.edges;
    case "domains":
      return (s.schema.domains ??= []);
    case "metrics":
      return ((s.schema as Row).metrics ??= []);
    case "tasks":
      return Object.values(s.graph.tasks);
    case "canvases":
      return s.documents;
    case "measurements":
      return s.graph.nodes.flatMap((n: Row) => (n.measurements ?? []).map((m: Row) => ({ ...m, node: n.id })));
    case "workflow":
      return s.contracts.map((c) => ({
        id: c.contrato.id,
        revision: c.estado.revisao,
        state: c.estado.estado,
        hash: c.estado.hash,
        tasks: c.estado.tarefas,
      }));
    default:
      return s.contracts.map((c) => ({
        id: c.contrato.id,
        contract: c.contrato,
        revision: c.estado.revisao,
        canvas: c.canvas,
      }));
  }
}
function overlay(s: Snapshot, op: Mutation) {
  const { entity, entityId: id, action, patch } = op;
  const now = new Date().toISOString();
  if (entity === "workflow") return;
  if (entity === "tasks") {
    const tasks: Row = s.graph.tasks;
    tasks[id] = { ...tasks[id], id, state: action === "delete" ? "closed" : "open" };
    if (action === "update") {
      for (const group of ["nodes", "canvases", "specs"]) {
        const rows = group === "specs" ? Object.values(s.specs) : records(s, group);
        const add = new Set(patch[group] ?? []),
          remove = new Set(patch.remove?.[group] ?? []);
        for (const r of rows) {
          const k = r.id ?? r.capacidade;
          if (add.has(k)) r.tags = [...new Set([...(r.tags ?? []), "task-" + id])];
          if (remove.has(k))
            r.tags = (r.tags ?? []).filter((t: string) => t !== "task-" + id && t !== "tarefa-" + id);
        }
      }
    }
    if (s.lists?.tasks) {
      const item = s.lists.tasks.find((t: Row) => t.task === id);
      if (item) item.state = tasks[id].state;
      else
        s.lists.tasks.unshift({
          task: id,
          state: tasks[id].state,
          period: { from: now },
          authors: [],
          highlight: "Local",
          counts: { nodes: 0, edges: 0, canvases: 0, specs: 0, pending: 0, byType: {} },
        });
    }
    return;
  }
  if (entity === "measurements") {
    const n: Row | undefined = s.graph.nodes.find((n) => n.id === id);
    if (n) {
      const entries = (n.measurements ?? []).filter((m: Row) => !same(m, op.base));
      n.measurements = action === "delete" ? entries : [...entries, { ...op.base, ...patch }];
    }
    return;
  }
  if (entity === "changes" || entity === "specs") {
    const old = s.contracts.find((c) => c.contrato.id === id);
    const c = old ?? { estado: { revisao: 1, estado: "proposta" }, contrato: { id } };
    if (action === "delete") c.estado.estado = "cancelada";
    if (patch.contract) c.contrato = patch.contract;
    if (patch.canvas) c.canvas = patch.canvas;
    if (!old) s.contracts.push(c);
    if (s.lists?.changes) {
      const item = s.lists.changes.find((v: Row) => v.id === id);
      const entry = {
        id,
        title: c.contrato.titulo,
        goal: c.contrato.objetivo,
        state: action === "delete" ? "cancelada" : (item?.state ?? "proposta"),
        revision: c.estado.revisao,
      };
      if (item) Object.assign(item, entry);
      else
        s.lists.changes.unshift(
          changeEntry({ ...entry, tasks: { done: 0, total: c.contrato.tarefas?.length ?? 0 }, updatedAt: now }),
        );
    }
    return;
  }
  const rows = records(s, entity);
  const i = rows.findIndex((r) => r.id === id);
  if (action === "delete") {
    if (i >= 0) rows.splice(i, 1);
    if (entity === "nodes") s.graph.edges = s.graph.edges.filter((e) => e.from !== id && e.to !== id);
  } else if (i >= 0) Object.assign(rows[i], patch);
  else
    rows.push({
      tags: [],
      sources: [],
      aliases: [],
      cycle: { createdAt: now, validatedAt: now, status: "active", history: [], level: 0 },
      provenance: { createdAt: now, createdBy: "local" },
      ...op.base,
      ...patch,
      id,
    });
  if (entity === "canvases") {
    s.canvasIndex = s.canvasIndex.filter((c) => c.id !== id);
    s.canvasTexts = s.canvasTexts.filter((c) => c.id !== id);
    const doc = rows.find((c) => c.id === id);
    if (doc) {
      const info = {
        estado: "ativo",
        apoioSuspeito: [],
        trilhasReferenciando: [],
        tags: [],
        nos: [],
        citados: [],
        secoes: [],
        ...doc,
        id,
        titulo: doc.titulo,
        revisao: doc.revisao ?? 1,
      };
      s.canvasIndex.push({ ...info, secoes: info.secoes.length });
      s.canvasTexts.push({ ...info, texto: JSON.stringify(doc.blocos) } as CanvasText);
    }
  }
}
export function hasPending(project: string) {
  return current?.project.name === project && !!current?.queue.length;
}
let reading: { key: string; epoch: number; promise: Promise<Snapshot | undefined> } | undefined;
export async function read(project: string): Promise<Snapshot | undefined> {
  if (!owner || !globalThis.indexedDB || localStorage.getItem(OWNER) !== owner) return;
  if (current?.project.name === project) return current;
  const k = key(project);
  if (reading?.key === k && reading.epoch === epoch) return reading.promise;
  const start = epoch;
  const promise = db.load(k).then((s: Snapshot | undefined) => {
    if (k !== key(project)) return;
    if (start !== epoch) return read(project);
    if (s) {
      for (const item of s.queue) overlay(s, item.op);
      current = s;
    }
    return s;
  });
  reading = { key: k, epoch, promise };
  return promise;
}
export async function queue(project: string, op: Mutation, replace?: string) {
  const k = key(project);
  if (!owner || !(await db.get("projects", k))) throw Error("Baixe o projeto primeiro");
  let saved = false;
  await db.updateQueue(k, (items) => {
    if (replace) {
      if (!items.some((p) => p.op.operationId === replace && p.error && !p.sent)) return items;
      saved = true;
      return items.map((p) =>
        p.op.operationId === replace
          ? { op: { ...op, dependencies: p.op.dependencies } }
          : {
              ...p,
              op: { ...p.op, dependencies: p.op.dependencies.map((id) => (id === replace ? op.operationId : id)) },
            },
      );
    }
    saved = true;
    const body = JSON.stringify(op.patch);
    const dependencies = items
      .filter(({ op: p }) => p.entityId === op.entityId || body.includes(JSON.stringify(p.entityId)))
      .map(({ op }) => op.operationId);
    return [...items, { op: { ...op, dependencies } }];
  });
  if (!saved) throw Error("A pendência mudou em outra aba. Confira a fila.");
  changed(project);
  schedule(project);
}
export async function decide(project: string, item: Pending, choices?: Record<string, "local" | "remote">) {
  const { op, remote } = item;
  await db.updateQueue(key(project), (items) =>
    items
      .flatMap((p) => {
        if (p.op.operationId !== op.operationId || p.sent) return [p];
        if (!choices) return [];
        const resolution = reconcile(op, remote ?? null, choices);
        if (resolution.conflicts.length) return [p];
        return [{ op: resolution.op }];
      })
      .map((p) =>
        !choices && !p.sent
          ? { ...p, op: { ...p.op, dependencies: p.op.dependencies.filter((x) => x !== op.operationId) } }
          : p,
      ),
  );
  changed(project);
  schedule(project);
}

function schedule(project: string) {
  const job = running.get(key(project));
  void (job ?? Promise.resolve())
    .catch(() => {})
    .then(() => refreshSnapshot(project))
    .catch(() => {});
}
const running = new Map<string, Promise<void>>();
export const syncProblem = new Map<string, string>();
export function refreshSnapshot(project: string): Promise<void> {
  const k = key(project);
  if (!navigator.onLine || !owner || !globalThis.indexedDB || localStorage.getItem(OWNER) !== owner)
    return Promise.resolve();
  const prior = running.get(k);
  if (prior) return prior;
  const run = async () => {
    const base = "/api/projects/" + encodeURIComponent(project) + "/sync/";
    const deviceId = localStorage.getItem("kg.device") ?? uuid();
    localStorage.setItem("kg.device", deviceId);
    const valid = () => key(project) === k && owner === localStorage.getItem(OWNER);
    const request = async (path: string, body?: Row) => {
      if (!valid()) throw Error("Sessão alterada");
      const response = await fetch(base + path, {
        cache: "no-store",
        signal: AbortSignal.timeout(45000),
        ...(body
          ? {
              method: "POST",
              headers: { "content-type": "application/json", "x-kg-sync": "1" },
              body: JSON.stringify({ ...body, deviceId }),
            }
          : {}),
      });
      if (!valid()) throw Error("Sessão alterada");
      if (response.status === 409 && path.startsWith("pull")) return null;
      if (path === "push" && response.status === 413 && body) {
        return {
          results: body.operations.map((op: Mutation) => ({
            id: op.operationId,
            result: {
              status: "invalid",
              error: { message: "Edição grande demais para o servidor. Reduza o conteúdo." },
            },
          })),
        };
      }
      if (!response.ok)
        throw Error(response.status === 401 ? "Entre novamente" : "Sincronização HTTP " + response.status);
      return response.status === 204 ? {} : response.json();
    };
    let meta = await db.get<Snapshot>("projects", k);
    if (!meta) return;
    if (!meta.database) {
      await download(project);
      meta = (await db.get<Snapshot>("projects", k))!;
    }
    if (privateSession()) {
      const session = await fetch("/api/auth/session", { cache: "no-store" }).then((r) => r.json());
      if (!session.authenticated || JSON.stringify(session.account) !== owner)
        throw Error("Entre com a conta que criou esta cópia");
    }
    const database = meta.database;
    let cursor = meta.cursor;
    let dirty = false;
    async function pull() {
      for (;;) {
        const page = await request("pull?cursor=" + cursor + "&database=" + encodeURIComponent(database));
        if (
          !page ||
          page.events.some(
            (e: Row) =>
              !["nodes", "edges", "projects", "tasks", "journal", "documents", "skip"].includes(e.entity),
          )
        ) {
          const status = await request("status");
          if (status.database !== database)
            throw Error("O banco mudou. Exporte as pendências antes de trocar de banco.");
          await download(project);
          cursor = (await db.get<Snapshot>("projects", k))!.cursor;
          dirty = true;
          break;
        }
        if (page.events.length) {
          const lists: Row = {};
          const { api } = await import("./api");
          const refresh: Promise<void>[] = [];
          if (page.normative) {
            refresh.push(
              api.specs(project).then((v) => {
                lists.specs = v;
              }),
              api.roadmap(project).then((v) => {
                lists.roadmap = v;
              }),
              api.changes(project).then((v) => {
                lists.changes = v;
              }),
            );
          }
          if (page.events.some((e: Row) => e.entity === "tasks"))
            refresh.push(
              api.tasks(project).then((v) => {
                lists.tasks = v;
              }),
            );
          await Promise.allSettled(refresh);
          await db.delta(k, cursor, page.events, page.revision, page.normative, lists);
          cursor = page.cursor;
          dirty = true;
          changed(project);
        }
        if (!page.more) break;
      }
    }
    await pull();
    // Freeze a batch in IndexedDB before sending. On a lost response the
    // exact same payload must be replayed for the server receipt to match.
    for (;;) {
      const todo = (await db.get<Pending[]>("outbox", k)) ?? [];
      const pendingIds = new Set(todo.map((item) => item.op.operationId));
      const ready = todo
        .filter((p) => !p.error && !p.op.dependencies.some((id) => pendingIds.has(id)))
        .slice(0, 20);
      if (!ready.length) break;
      const staged = new Map<string, Pending>();
      let bytes = 0;
      for (const item of ready) {
        const { op } = item;
        let next = item;
        if (!item.sent) {
          const remote = await db.confirmed(k, op);
          const merged = reconcile(op, remote);
          next = merged.conflicts.length
            ? { op, remote, conflicts: merged.conflicts, error: "Alterações simultâneas" }
            : { op: merged.op, sent: true };
        }
        bytes += new Blob([JSON.stringify(next.op)]).size;
        if (bytes > 1000000 && staged.size) break;
        staged.set(op.operationId, next);
      }
      const batch: Mutation[] = [];
      await db.updateQueue(k, (items) =>
        items.map((item) => {
          const next = staged.get(item.op.operationId);
          if (!next || item.error) return item;
          if (next.sent) batch.push(next.op);
          return next;
        }),
      );
      changed(project);
      if (!batch.length) continue;
      const before = cursor;
      const { results } = await request("push", { database, cursor, operations: batch });
      if (!Array.isArray(results) || results.length !== batch.length)
        throw Error("Resposta incompleta do servidor");
      await pull();
      let retry = false;
      const outcomes = new Map<string, Row>(results.map(({ id, result }: Row) => [id, result]));
      await db.updateQueue(k, (items) =>
        items.flatMap((item): Pending[] => {
          const { op } = item;
          const result = outcomes.get(op.operationId);
          if (!result) return [item];
          if (result.status === "applied") {
            dirty = true;
            return [];
          }
          if (result.status === "blocked" || result.status === "retry") {
            retry = true;
            return [item];
          }
          if (result.status === "conflict" && before !== cursor) return [{ op }];
          return [{ op, error: result.error?.message ?? "Edição inválida" }];
        }),
      );
      changed(project);
      if (retry) throw Error("Aguardando confirmação");
    }
    if (dirty || localStorage.getItem("kg.ack." + database + k) !== String(cursor)) {
      await request("ack", { database, cursor });
      localStorage.setItem("kg.ack." + database + k, String(cursor));
    }
  };
  const job = (navigator.locks ? navigator.locks.request("kg:" + k, run) : db.leased(k, uuid(), run))
    .then(() => {
      syncProblem.delete(k);
    })
    .catch((e) => {
      syncProblem.set(k, e.message);
      throw e;
    })
    .finally(() => {
      running.delete(k);
      window.dispatchEvent(new Event("kg-sync-status"));
    });
  running.set(k, job);
  return job;
}
