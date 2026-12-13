// Rotas por hash e estado na URL. Ponto único de navegação do app: nenhuma tela mexe em `location` diretamente.
//
// Formato: `#/` (projetos) e `#/p/<projeto>/<tela>[/<arg>][?<parâmetros>]`. `<tela>` é o id de `screens.tsx`;
// `<arg>` pode ter barras (ex.: capacidade de spec `visualizador/roadmap`).
// - Link para uma tela: `href(projeto, "tasks", id)`; para um nó do grafo: `nodeHref(projeto, id)`.
// - Estado compartilhável da tela (filtros, aba, busca): `useUrlParam`, `useUrlList`, `useUrlNumber` — trocam o
//   parâmetro sem criar entrada no histórico (use `{ push: true }` quando o Voltar deve desfazer a mudança).
// - Links antigos do viewer (`#sel=`, `#c=`, `#t=`, `#mud=`…) viram `#/p/<projeto>/graph?...` (`legacyTarget`).
import { useCallback, useSyncExternalStore } from "react";

export interface Route {
  /** projeto da URL; ausente na lista de projetos */
  project?: string;
  /** id da tela (`screens.tsx`); "projects" sem projeto */
  view: string;
  /** resto do caminho depois da tela (id da tarefa, da Change, da spec, do canvas) */
  arg?: string;
  query: URLSearchParams;
}

/** Telas renomeadas: o endereço antigo continua abrindo a tela certa. */
const VIEW_ALIAS: Record<string, string> = { canvases: "canvas", change: "changes", inicio: "home", grafo: "graph" };

export function parseHash(hash: string): Route {
  const raw = hash.replace(/^#/, "");
  const cut = raw.indexOf("?");
  const path = cut < 0 ? raw : raw.slice(0, cut);
  const query = new URLSearchParams(cut < 0 ? "" : raw.slice(cut + 1));
  const parts = path.split("/").filter(Boolean).map(safeDecode);
  if (parts[0] !== "p" || !parts[1]) return { view: "projects", query };
  const view = parts[2] ?? "home";
  return { project: parts[1], view: VIEW_ALIAS[view] ?? view, arg: parts.slice(3).join("/") || undefined, query };
}

function safeDecode(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

type Query = Record<string, string | number | boolean | string[] | undefined | null>;

function queryString(query?: Query | URLSearchParams): string {
  if (!query) return "";
  const q = query instanceof URLSearchParams ? new URLSearchParams(query) : new URLSearchParams();
  if (!(query instanceof URLSearchParams)) {
    for (const [k, v] of Object.entries(query)) {
      if (v === undefined || v === null || v === "" || v === false || (Array.isArray(v) && !v.length)) continue;
      q.set(k, Array.isArray(v) ? v.join(",") : String(v));
    }
  }
  const s = q.toString();
  return s ? `?${s}` : "";
}

/** Endereço de uma tela. `arg` com barras vira segmentos (cada um codificado). */
export function href(project: string, view = "home", arg?: string, query?: Query): string {
  const tail = arg ? `/${arg.split("/").map(encodeURIComponent).join("/")}` : "";
  return `#/p/${encodeURIComponent(project)}/${view}${tail}${queryString(query)}`;
}

/** Nó ou relação selecionados no grafo (o parâmetro é `sel`, como no viewer). */
export const nodeHref = (project: string, id: string, extra?: Query) => href(project, "graph", undefined, { sel: id, ...extra });

export const projectsHref = "#/";

// ------------------------------------------------------------------ assinatura e navegação

const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());
/** Avisa as telas de que o endereço mudou sem evento do navegador (`replaceState`). */
export const notifyRoute = emit;

/** Endereço vigente da tela (muda também por `replaceState`, que não gera evento): o Voltar que fecha uma camada o restaura. */
export let liveHref = typeof location === "undefined" ? "" : location.href;
if (typeof window !== "undefined") window.addEventListener("hashchange", () => (liveHref = location.href));

function subscribe(cb: () => void) {
  listeners.add(cb);
  window.addEventListener("hashchange", cb);
  window.addEventListener("popstate", cb);
  return () => {
    listeners.delete(cb);
    window.removeEventListener("hashchange", cb);
    window.removeEventListener("popstate", cb);
  };
}

const snapshot = () => location.hash;
let cached: { hash: string; route: Route } | undefined;

export function currentRoute(): Route {
  const hash = location.hash;
  if (cached?.hash !== hash) cached = { hash, route: parseHash(hash) };
  return cached.route;
}

/** Rota vigente; re-renderiza a cada troca de hash (link, Voltar ou `navigate`). */
export function useRoute(): Route {
  useSyncExternalStore(subscribe, snapshot, () => "");
  return currentRoute();
}

/** Vai para `url` (um `#/…`). `replace` troca a entrada atual do histórico em vez de criar outra. */
export function navigate(url: string, opts: { replace?: boolean } = {}) {
  const target = url.startsWith("#") ? url : `#${url}`;
  if (target === location.hash) return;
  if (opts.replace) {
    history.replaceState(history.state, "", `${location.pathname}${location.search}${target}`);
    liveHref = location.href;
    emit();
  } else {
    location.hash = target.slice(1);
  }
}

// ------------------------------------------------------------------ estado da tela na URL

function writeParams(mutate: (q: URLSearchParams) => void, push = false) {
  const route = currentRoute();
  const q = new URLSearchParams(route.query);
  mutate(q);
  const base = location.hash.replace(/^#/, "").split("?")[0] || "/";
  const s = q.toString();
  navigate(`#${base}${s ? `?${s}` : ""}`, { replace: !push });
}

/** Troca vários parâmetros de uma vez (valor vazio, `undefined` ou lista vazia remove o parâmetro). */
export function setParams(values: Query, opts: { push?: boolean } = {}) {
  writeParams((q) => {
    for (const [k, v] of Object.entries(values)) {
      if (v === undefined || v === null || v === "" || v === false || (Array.isArray(v) && !v.length)) q.delete(k);
      else q.set(k, Array.isArray(v) ? v.join(",") : String(v));
    }
  }, opts.push);
}

/** A prévia atualiza a URL sem substituir a consulta confirmada no histórico. */
export function setSearchTerm(term: string, confirmed: boolean) {
  const { view, query } = currentRoute();
  if (view !== "search") return;
  const current = query.get("q") ?? "";
  const { kgSearchCheckpoint, ...state } = history.state ?? {};
  if (term === current && (!confirmed || kgSearchCheckpoint === undefined)) return;

  const base = location.hash.split("?")[0];
  const urlFor = (value: string) => {
    const next = new URLSearchParams(query);
    if (value) next.set("q", value);
    else next.delete("q");
    return `${location.pathname}${location.search}${base}${queryString(next)}`;
  };
  const checkpoint: string = kgSearchCheckpoint ?? current;
  if (confirmed) {
    history.replaceState(state, "", urlFor(checkpoint));
    if (term !== checkpoint) history.pushState(null, "", urlFor(term));
  } else {
    history.replaceState({ ...state, kgSearchCheckpoint: checkpoint }, "", urlFor(term));
  }
  liveHref = location.href;
  emit();
}

type Setter<T> = (value: T, opts?: { push?: boolean }) => void;

/** Parâmetro de texto da URL; `fallback` quando ausente (e o valor igual ao padrão sai da URL). */
export function useUrlParam(name: string, fallback = ""): [string, Setter<string>] {
  const route = useRoute();
  const value = route.query.get(name) ?? fallback;
  const set = useCallback<Setter<string>>((v, opts) => setParams({ [name]: v === fallback ? undefined : v }, opts), [name, fallback]);
  return [value, set];
}

/** Lista separada por vírgulas (`?tipos=a,b`); `-` guarda a lista vazia quando o padrão não é vazio. */
export function useUrlList(name: string, fallback: string[] = []): [string[], Setter<string[]>] {
  const route = useRoute();
  const raw = route.query.get(name);
  const value = raw === null ? fallback : raw.split(",").filter((v) => v && v !== "-");
  const key = fallback.join(",");
  const set = useCallback<Setter<string[]>>(
    (v, opts) => setParams({ [name]: v.join(",") === key ? undefined : v.length ? v : "-" }, opts),
    [name, key],
  );
  return [value, set];
}

/** Número da URL, com limites opcionais. */
export function useUrlNumber(name: string, fallback: number, range?: [number, number]): [number, Setter<number>] {
  const route = useRoute();
  const raw = route.query.get(name);
  let value = raw !== null && raw !== "" && !isNaN(+raw) ? +raw : fallback;
  if (range) value = Math.min(range[1], Math.max(range[0], value));
  const set = useCallback<Setter<number>>((v, opts) => setParams({ [name]: v === fallback ? undefined : v }, opts), [name, fallback]);
  return [value, set];
}

// ------------------------------------------------------------------ links antigos do viewer

const LAST_PROJECT = "kg.projeto";

export function rememberProject(project: string) {
  try {
    localStorage.setItem(LAST_PROJECT, project);
  } catch {
    /* sem armazenamento */
  }
}

export function lastProject(): string | undefined {
  try {
    return localStorage.getItem(LAST_PROJECT) ?? undefined;
  } catch {
    return undefined;
  }
}

/** `#sel=…&c=…` (estado do grafo do viewer, sem `/` no começo) → o endereço do grafo no projeto dado. */
export function legacyTarget(hash: string, project: string): string | undefined {
  const raw = hash.replace(/^#/, "");
  if (!raw || raw.startsWith("/") || !raw.includes("=")) return undefined;
  return `${href(project, "graph")}?${new URLSearchParams(raw).toString()}`;
}

/**
 * Links que as rotas do kg devolvem no formato do viewer (`index.html#sel=…`, `canvas.html?id=…`, `tarefa.html?id=…`,
 * `changes.html#…`) convertidos para o endereço da tela equivalente.
 */
export function legacyHref(project: string, link: string): string {
  const [page, hash = ""] = link.split("#");
  const [file, search = ""] = page.split("?");
  const q = new URLSearchParams(search);
  const name = file.replace(/^.*\//, "");
  if (name === "" || name === "index.html") return hash ? `${href(project, "graph")}?${hash}` : href(project, "graph");
  if (name === "inicio.html") return href(project);
  if (name === "canvas.html") return q.get("id") ? href(project, "canvas", q.get("id")!) : href(project, "canvas");
  if (name === "tarefa.html") {
    const id = q.get("t") ?? q.get("id");
    return id ? href(project, "tasks", id) : href(project, "tasks");
  }
  if (name === "roadmap.html") return href(project, "roadmap", undefined, { m: new URLSearchParams(hash).get("m") });
  if (name === "busca.html") return href(project, "search", undefined, { q: q.get("q") ?? undefined });
  if (name === "changes.html") return legacyChangesHref(project, hash);
  return href(project);
}

const LEGACY_PAGE = /^\/([^/]+)\/((?:index|inicio|canvas|tarefa|roadmap|busca|changes)\.html)$/;

/**
 * Endereço de página do viewer aberto no app (`/<projeto>/index.html#c=…`, `/<projeto>/tarefa.html?t=…`: os links do
 * Markdown exportado) vira o endereço da tela, antes de o app ser desenhado.
 */
export function redirectLegacyPage() {
  const match = location.pathname.match(LEGACY_PAGE);
  if (!match) return;
  history.replaceState(null, "", `/${legacyHref(safeDecode(match[1]), `${match[2]}${location.search}${location.hash}`)}`);
  liveHref = location.href;
}

/** `changes.html#m=<id>&rev=&comparar=&secao=`, `#specs`, `#spec=<capacidade>&req=` e `#estado=&q=&previa=` do viewer. */
function legacyChangesHref(project: string, hash: string): string {
  const q = new URLSearchParams(hash);
  if (hash === "specs") return href(project, "specs");
  if (q.get("spec")) return href(project, "specs", q.get("spec")!, { req: q.get("req") });
  const id = q.get("m") ?? q.get("change") ?? undefined;
  return href(project, "changes", id, { rev: q.get("rev"), comparar: q.get("comparar"), secao: q.get("secao"), estado: q.get("estado"), q: q.get("q"), previa: q.get("previa") });
}
