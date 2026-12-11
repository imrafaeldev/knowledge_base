// Cache e hooks de dados. Toda tela lê a API por aqui:
//
//   const tasks = useApi("tasks", project);              // uma rota de `api` (chave = nome + argumentos)
//   const home = useQuery(["inicio", project], () => Promise.all([...]));   // combinação de rotas
//   return <Async of={tasks}>{(list) => ...}</Async>;   // carregamento, erro e "tentar de novo" (components/ui.tsx)
//
// - Pedidos iguais em andamento são deduplicados; a resposta fica em memória e é reaproveitada entre telas.
// - Depois de `STALE_MS` a tela mostra o que tem e busca de novo em segundo plano (`refreshing`).
// - `invalidate(prefixo)` descarta respostas (ex.: `invalidate()` quando a rede volta) e recarrega as telas abertas.
// - `key` nula desliga a consulta (ex.: sem termo de busca ainda).
import { useCallback, useEffect, useSyncExternalStore } from "react";
import { api, ApiError, type Graph, type Schema } from "./api";

const STALE_MS = 30_000;

interface Entry<T = unknown> {
  data?: T;
  error?: ApiError;
  at: number;
  promise?: Promise<void>;
  load: () => Promise<T>;
  listeners: Set<() => void>;
  /** estado imutável entregue ao React (muda de identidade a cada mudança) */
  snap: Snapshot<T>;
}

interface Snapshot<T> {
  data?: T;
  error?: ApiError;
  loading: boolean;
  refreshing: boolean;
}

const cache = new Map<string, Entry>();
const IDLE: Snapshot<never> = { loading: false, refreshing: false };

function toApiError(e: unknown): ApiError {
  return e instanceof ApiError ? e : new ApiError(e instanceof Error ? e.message : String(e), 0, "client");
}

function publish(entry: Entry) {
  const loading = !!entry.promise && entry.data === undefined && entry.error === undefined;
  entry.snap = { data: entry.data, error: entry.error, loading, refreshing: !!entry.promise && !loading };
  entry.listeners.forEach((l) => l());
}

function fetchEntry(entry: Entry) {
  if (entry.promise) return entry.promise;
  entry.promise = entry.load().then(
    (data) => {
      entry.data = data;
      entry.error = undefined;
    },
    (e) => {
      entry.error = toApiError(e);
    },
  ).finally(() => {
    entry.at = Date.now();
    entry.promise = undefined;
    publish(entry);
  });
  publish(entry);
  return entry.promise;
}

function entryFor<T>(key: string, load: () => Promise<T>): Entry<T> {
  let entry = cache.get(key) as Entry<T> | undefined;
  if (!entry) {
    entry = { at: 0, load, listeners: new Set(), snap: { loading: true, refreshing: false } };
    cache.set(key, entry as Entry);
  } else {
    entry.load = load;
  }
  return entry;
}

/** Busca (ou reaproveita) uma resposta fora do React; a mesma chave de `useQuery`. */
export function fetchQuery<T>(key: unknown[], load: () => Promise<T>): Promise<T> {
  const entry = entryFor(JSON.stringify(key), load);
  if (entry.data !== undefined && Date.now() - entry.at < STALE_MS) return Promise.resolve(entry.data);
  return fetchEntry(entry as Entry).then(() => {
    if (entry.error) throw entry.error;
    return entry.data as T;
  });
}

/**
 * Descarta as respostas cujas chaves começam por `prefix` (todas, sem argumento). As telas abertas buscam de novo
 * e continuam mostrando o dado antigo até a resposta chegar.
 */
export function invalidate(...prefix: unknown[]) {
  const p = prefix.length ? JSON.stringify(prefix).slice(0, -1) : "";
  for (const [key, entry] of cache) {
    if (p && !key.startsWith(p)) continue;
    entry.at = 0;
    if (entry.listeners.size) void fetchEntry(entry);
    else cache.delete(key);
  }
}

export interface Resource<T> extends Snapshot<T> {
  /** busca de novo, mantendo o dado atual na tela; a promessa se cumpre quando a resposta chega */
  reload: () => Promise<void>;
}

/** Consulta com cache. `key` identifica a resposta (use o nome da rota e os argumentos); `null` desliga. */
export function useQuery<T>(key: unknown[] | null, load: () => Promise<T>): Resource<T> {
  const k = key ? JSON.stringify(key) : "";
  const subscribe = useCallback(
    (cb: () => void) => {
      if (!k) return () => {};
      const entry = entryFor(k, load);
      entry.listeners.add(cb);
      return () => {
        entry.listeners.delete(cb);
      };
    },
    // a função `load` muda a cada render; a chave é que identifica a consulta
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [k],
  );
  const getSnapshot = () => (k ? entryFor(k, load).snap : IDLE) as Snapshot<T>;
  const snap = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
  useEffect(() => {
    if (!k) return;
    const entry = entryFor(k, load);
    if (!entry.promise && (entry.at === 0 || Date.now() - entry.at > STALE_MS)) void fetchEntry(entry);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [k]);
  const reload = useCallback(() => {
    const entry = k ? cache.get(k) : undefined;
    return entry ? fetchEntry(entry) : Promise.resolve();
  }, [k]);
  return { ...snap, reload };
}

type Api = typeof api;
type Routes = { [K in keyof Api]: Api[K] extends (...args: never[]) => Promise<unknown> ? K : never }[keyof Api];

/** Uma rota de `api` com cache: `useApi("task", projeto, id)`. A chave é `[nome, ...argumentos]`. */
export function useApi<K extends Routes>(name: K, ...args: Parameters<Api[K]>): Resource<Awaited<ReturnType<Api[K]>>> {
  return useQuery([name, ...args], () => (api[name] as (...a: unknown[]) => Promise<Awaited<ReturnType<Api[K]>>>)(...args));
}

// ------------------------------------------------------------------ grafo do projeto (grafo + schema)

export type ProjectGraph = { graph: Graph; schema: Schema };

const graphKey = (project: string) => ["graph+schema", project];
const loadGraph = (project: string) => () =>
  Promise.all([api.graph(project), api.schema(project)]).then(([graph, schema]) => ({ graph, schema }));

/** Grafo e schema juntos; compartilhados entre o grafo, o painel do nó e os blocos de canvas. */
export function useProjectGraph(project: string): Resource<ProjectGraph> {
  return useQuery(graphKey(project), loadGraph(project));
}

export function loadProjectGraph(project: string): Promise<ProjectGraph> {
  return fetchQuery(graphKey(project), loadGraph(project));
}
