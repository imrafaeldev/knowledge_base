// Tela do grafo (porte do visualizador: app.js, ui.js, render.js e companhia). Desktop: barra do grafo, barra lateral
// (modos, canvases, trilhas, visão, filtros, legenda), palco (cytoscape, fundo, minimapa, controles, barra flutuante,
// cartão de hover, barra de status) e inspector (com o canvas encaixado em abas). Celular: o grafo ocupa a tela; a prévia
// do nó, o menu do nó (tocar e segurar) e as folhas Explorar, Detalhes e Canvas (layers.ts) fazem o resto.
//
// Estado: tudo o que define a visão está na URL (views/graph/state.ts); preferências do navegador à parte. O motor
// (views/graph/engine.ts) é criado uma vez e sincronizado por diferença; eventos do cytoscape não re-renderizam a tela.
import { type CSSProperties, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, ApiError, type CanvasIndexEntry, type GraphPage, idMap as loadIdMap, type Schema } from "../api";
import { nodeId, relationType } from "../canvas/ids";
import { announce, Async, writeClipboard } from "../components/ui";
import { useApi, useQuery } from "../data";
import { statusLabel, T, typeLabel } from "../i18n";
import { closeSheet, isMobile, openSheet, useMedia, useMobile } from "../layers";
import { currentRoute, href, navigate, setParams, useRoute } from "../router";
import { useTheme } from "../theme";
import { buildCommands, type CommandContext, isEditable } from "./graph/commands";
import { type ChangeMark, type ChangesInfo, createStore, GraphContext, type GraphCtx, type ScreenActions, type SearchInfo } from "./graph/context";
import { GraphEngine, type HoverInfo } from "./graph/engine";
import {
  buildIndex,
  buildView,
  computeVisible,
  facets as computeFacets,
  findPath,
  type GraphIndex,
  hiddenReason,
  impact as computeImpact,
  type IdResolver,
  passes,
} from "./graph/model";
import {
  clearFilters,
  DEFAULT_PANELS,
  type EdgeStyle,
  type GraphState,
  type Panels,
  parseState,
  prefersReducedMotion,
  readPref,
  stateParams,
  updateState,
  usePref,
  writePref,
} from "./graph/state";
import { GraphHeader } from "./graph/Header";
import { Sidebar } from "./graph/Sidebar";
import { InspectorArea } from "./graph/Inspector";
import { Stage } from "./graph/Stage";
import { HelpDialog, NodeMenu, Palette, type PaletteRequest } from "./graph/Dialogs";
import { TrailConductor } from "./graph/Trails";
import { MobilePreview } from "./graph/Mobile";
import "../styles/graph.css";

export const normalize = (s: string) =>
  s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase();

const NO_CANVASES: CanvasIndexEntry[] = [];
const NO_MAP: Record<string, string> = {};

export function GraphView({ project }: { project: string }) {
  const data = useQuery(["graph-start", project], async () => {
    const [page, schema] = await Promise.all([
      api.graphPage(project, 0, undefined, true).catch(async (error: unknown) => {
        if (!(error instanceof ApiError) || !["missing-route", "offline"].includes(error.kind)) throw error;
        const graph = await api.graph(project);
        return { ...graph, totalNodes: graph.nodes.length, nextOffset: null };
      }),
      api.schema(project),
    ]);
    return { page, schema };
  });
  return (
    <Async of={data} loading={T.graph.loading}>
      {({ page, schema }) => (
        <GraphPages key={`${project}:${page.revision}`} project={project} first={page} schema={schema} reload={data.reload} />
      )}
    </Async>
  );
}

function GraphPages({ project, first, schema, reload }: {
  project: string; first: GraphPage; schema: Schema; reload: () => Promise<void>;
}) {
  const [page, setPage] = useState(first);
  const [failure, setFailure] = useState<"load" | "revision">();
  const [attempt, setAttempt] = useState(0);
  const offset = page.nextOffset;
  useEffect(() => {
    if (first.nextOffset === null) setPage(first);
  }, [first]);
  const canvases = useApi("canvasIndex", project);
  const ids = useQuery(["idMap", project], () => loadIdMap(project));
  useEffect(() => {
    if (offset === null) return;
    const controller = new AbortController();
    // The initial ranked page paints immediately. Fetch the remaining detail in one
    // consistent snapshot instead of repeating the degree/rank query for every page.
    const frame = requestAnimationFrame(() => {
      void api.graph(project, controller.signal).then((graph) => {
        if (controller.signal.aborted) return;
        if (graph.revision !== first.revision) {
          setFailure("revision");
          return;
        }
        setPage({ ...graph, totalNodes: graph.nodes.length, nextOffset: null });
      }).catch(() => {
        if (!controller.signal.aborted) setFailure("load");
      });
    });
    return () => {
      controller.abort();
      cancelAnimationFrame(frame);
    };
  }, [project, first.revision, attempt]);

  const progress = offset === null ? null : failure ? (
    <button type="button" onClick={() => {
      if (failure === "revision") void reload();
      else {
        setFailure(undefined);
        setAttempt((n) => n + 1);
      }
    }}>
      {failure === "revision" ? T.graph.changedRetry : T.graph.batchRetry}
    </button>
  ) : <span role="status" className="muted">{T.graph.batchLoading(page.nodes.length, page.totalNodes)}</span>;
  return <GraphScreen project={project} graph={page} schema={schema} canvases={canvases.data ?? NO_CANVASES}
    idMap={ids.data ?? NO_MAP} resolvingIds={ids.loading} progress={progress} />;
}

const OPERATION_MARK: Record<string, keyof ChangeMark> = {
  criar: "criado",
  create: "criado",
  revalidar: "revalidado",
  revalidate: "revalidado",
  atualizar: "alterado",
  update: "alterado",
  ligar: "alterado",
  link: "alterado",
  obsoletar: "alterado",
  manutencao: "alterado",
  retype: "alterado",
  merge: "alterado",
};

const sameSet = (a: Set<string>, b: Set<string>) => a.size === b.size && [...a].every((x) => b.has(x));

function GraphScreen({
  project,
  graph,
  schema,
  canvases,
  idMap,
  resolvingIds,
  progress,
}: {
  project: string;
  graph: GraphPage;
  schema: Schema;
  canvases: CanvasIndexEntry[];
  idMap: Record<string, string>;
  resolvingIds: boolean;
  progress: ReactNode;
}) {
  const route = useRoute();
  const mobile = useMobile();
  const { theme } = useTheme();

  // ---------------------------------------------------------------- dados derivados (memorizados)

  const resolve = useMemo<IdResolver>(() => {
    const nodes = new Set(graph.nodes.map((n) => n.id));
    const edges = new Set(graph.edges.map((e) => e.id));
    const one = (id: string) => (nodes.has(id) ? id : (idMap[id] ?? nodeId(id)));
    return (id: string) => {
      if (!id || nodes.has(id) || edges.has(id)) return id;
      if (idMap[id]) return idMap[id];
      const parts = id.split("|");
      if (parts.length === 3) return `${one(parts[0])}|${relationType(parts[1])}|${one(parts[2])}`;
      return nodeId(id);
    };
  }, [graph, idMap]);

  const idx = useMemo<GraphIndex>(() => buildIndex(graph, schema, canvases, resolve), [graph, schema, canvases, resolve]);
  const queryKey = route.query.toString();
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const state = useMemo<GraphState>(() => parseState(route.query, resolve), [queryKey, resolve]);

  // links antigos (ids legados, `focus=`, chaves da tela anterior) viram o endereço atual, uma vez
  useEffect(() => {
    if (resolvingIds) return;
    const q = route.query;
    const p = stateParams(state);
    const legacy = ["focus", "perfil", "ocultos-tipo", "ocultos-dominio", "obsoletos", "pendentes"].some((k) => q.has(k));
    if (legacy || ["sel", "de", "para", "recolhidos", "expandidos", "tipos", "rel", "status"].some((k) => (q.get(k) ?? undefined) !== p[k])) setParams(p);
  }, [state, resolvingIds]); // eslint-disable-line react-hooks/exhaustive-deps

  const canvasNodes = useCallback((c: CanvasIndexEntry) => [...new Set((c.nos ?? []).map(resolve))], [resolve]);
  const openCanvasEntry = canvases.find((c) => c.id === state.canvas);

  // preferências do navegador
  const [desktopPanels] = usePref<Panels>("paineis", DEFAULT_PANELS);
  const compact = useMedia("(min-width: 768px) and (max-width: 1099px)");
  const [compactPanel, setCompactPanel] = useState<"side" | "inspector" | null>(() => state.sel || state.canvas ? "inspector" : "side");
  const [layoutFocused, setLayoutFocused] = useState(false);
  const panels = {
    ...desktopPanels,
    sideCollapsed: layoutFocused || (compact ? compactPanel !== "side" : desktopPanels.sideCollapsed),
    inspectorCollapsed: layoutFocused || (compact ? compactPanel !== "inspector" : desktopPanels.inspectorCollapsed),
  };
  const [edgeStyle, setEdgeStyle] = usePref<EdgeStyle>("tracado", "automatico");
  const [reducedMotion, setReducedMotion] = usePref<boolean>("movimento-reduzido", prefersReducedMotion());
  const [minimap, setMinimap] = usePref<boolean>("minimapa", true);

  // modo Mudanças: diário do período (ids legados traduzidos)
  const since = state.changes ? (state.changes.includes("-") ? `${state.changes}T00:00:00Z` : state.changes) : "";
  const journal = useQuery(since ? ["journalRange", project, since] : null, () => api.journalRange(project, { since }));
  const changes = useMemo<ChangesInfo | null>(() => {
    if (!state.changes) return null;
    if (!journal.data) return { period: state.changes, loading: journal.loading, error: journal.error?.message, events: [], marks: new Map(), removed: new Set() };
    const events = journal.data.eventos.map((e) => ({ ...e, raw: e.id, id: resolve(e.id) }));
    const marks = new Map<string, ChangeMark>();
    const mark = (id: string, m: keyof ChangeMark) => {
      if (!marks.has(id)) marks.set(id, { criado: false, alterado: false, revalidado: false });
      marks.get(id)![m] = true;
    };
    for (const e of events) {
      const m = OPERATION_MARK[e.operacao];
      if (!m) continue;
      if (e.natureza === "no" || e.natureza === "node") mark(e.id, m);
      else if (e.natureza === "aresta" || e.natureza === "edge") {
        const p = e.id.split("|");
        if (p.length === 3) {
          mark(p[0], "alterado");
          mark(p[2], "alterado");
        }
      }
    }
    const removed = new Set(journal.data.resumo.itens.filter((i) => i.removido).map((i) => `${i.natureza}:${resolve(i.id)}`));
    return { period: state.changes, loading: false, events, marks, removed };
  }, [state.changes, journal.data, journal.loading, journal.error, resolve]);

  // resultado do modo (impacto ou caminho)
  const includeObsolete = state.filters.status.includes("obsolete");
  const impactResult = useMemo(
    () =>
      state.mode === "impacto" && idx.nodes.has(state.sel)
        ? computeImpact(idx, state.sel, { direction: state.direction, depth: state.depth, types: state.relImpact, includeObsolete })
        : undefined,
    [idx, state.mode, state.sel, state.direction, state.depth, state.relImpact, includeObsolete],
  );
  const pathResult = useMemo(
    () =>
      state.mode === "caminho" && state.from && state.to
        ? findPath(idx, state.from, state.to, { includeObsolete, undirected: state.undirected })
        : undefined,
    [idx, state.mode, state.from, state.to, state.undirected, includeObsolete],
  );

  // trilha ativa (documento do canvas da trilha)
  const trailDoc = useQuery(state.trail ? ["canvas", project, state.trail] : null, () => api.canvas(project, state.trail));
  const trailSteps = useMemo(
    () => (trailDoc.data?.trilha as { passos?: { no?: string; canvas?: string; secao?: string; porque?: string }[] } | undefined)?.passos ?? [],
    [trailDoc.data],
  );

  // nós forçados à visão: seleção (e vizinhos, se filtrada), resultado do modo, canvas aberto, passo da trilha
  const forced = useMemo(() => {
    const out = new Set<string>();
    const sel = idx.nodes.get(state.sel);
    if (sel) {
      out.add(sel.id);
      if (!passes(idx, sel, state.filters)) for (const e of idx.edgesOf.get(sel.id) ?? []) out.add(e.from === sel.id ? e.to : e.from);
    }
    const edge = idx.edges.get(state.sel);
    if (edge) {
      out.add(edge.from);
      out.add(edge.to);
    }
    if (impactResult) for (const id of impactResult.nodes.keys()) out.add(id);
    if (pathResult) for (const id of pathResult.nodes) out.add(id);
    if (state.mode === "caminho" && idx.nodes.has(state.from)) out.add(state.from);
    if (openCanvasEntry) for (const id of canvasNodes(openCanvasEntry)) if (idx.nodes.has(id)) out.add(id);
    return out;
  }, [idx, state.sel, state.filters, state.mode, state.from, impactResult, pathResult, openCanvasEntry, canvasNodes]);
  const forcedRef = useRef(forced);
  if (!sameSet(forcedRef.current, forced)) forcedRef.current = forced;
  const stableForced = forcedRef.current;

  const filtersKey = JSON.stringify(state.filters);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const vis = useMemo(() => computeVisible(idx, state.filters, stableForced), [idx, filtersKey, stableForced]);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const counts = useMemo(() => computeFacets(idx, state.filters), [idx, filtersKey]);
  const protect = useMemo(() => new Set([...stableForced, state.sel].filter(Boolean)), [stableForced, state.sel]);
  const view = useMemo(
    () =>
      buildView(idx, vis, {
        sel: state.sel,
        group: state.group,
        collapsedGroups: state.collapsedGroups,
        hub: state.hub,
        collapsedHubs: state.collapsedHubs,
        expandedHubs: state.expandedHubs,
        protect,
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [idx, vis, state.group, state.collapsedGroups.join(","), state.hub, state.collapsedHubs.join(","), state.expandedHubs.join(","), protect],
  );
  const forcedOutside = useMemo(() => new Set([...stableForced].filter((id) => !passes(idx, idx.nodes.get(id)!, state.filters))), [idx, stableForced, state.filters]);

  // ---------------------------------------------------------------- busca do cabeçalho (rota de busca do servidor)

  const term = state.q.trim();
  const searchRes = useQuery(term.length >= 2 ? ["search", project, term] : null, () => api.search(project, term, 60));
  const [searchPos, setSearchPos] = useState(0);
  useEffect(() => setSearchPos(0), [term]);
  const search = useMemo<SearchInfo>(() => {
    const hits = (searchRes.data ?? [])
      .filter((h) => h.nature !== "canvas" && idx.nodes.has(resolve(h.id)))
      .map((h) => ({ id: resolve(h.id), title: h.title, type: h.type, snippet: h.snippet }));
    return { term, loading: searchRes.loading, error: searchRes.error?.message, hits, current: Math.min(searchPos, Math.max(0, hits.length - 1)) };
  }, [searchRes.data, searchRes.loading, searchRes.error, term, searchPos, idx, resolve]);

  // ---------------------------------------------------------------- motor (uma instância)

  const box = useRef<HTMLDivElement>(null);
  const totalNodes = useRef(graph.totalNodes);
  const [engine, setEngine] = useState<GraphEngine | null>(null);
  const hoverStore = useMemo(() => createStore<HoverInfo | null>(null), []);
  const handlers = useRef({
    tap: (_id: string | null) => {},
    dblTap: (_id: string) => {},
    hold: (_id: string) => {},
    hover: (_h: HoverInfo | null) => {},
    pinned: (_id: string) => {},
  });
  useEffect(() => {
    const e = new GraphEngine(
      box.current!,
      {
        tap: (id) => handlers.current.tap(id),
        dblTap: (id) => handlers.current.dblTap(id),
        hold: (id) => handlers.current.hold(id),
        hover: (h) => handlers.current.hover(h),
        pinned: (id) => handlers.current.pinned(id),
      },
      { edgeStyle: readPref("tracado", "automatico"), reducedMotion: readPref("movimento-reduzido", prefersReducedMotion()), mobile: isMobile() },
      totalNodes.current,
    );
    setEngine(e);
    return () => e.destroy();
  }, []);
  useEffect(() => {
    engine?.setOptions({ edgeStyle, reducedMotion, mobile });
  }, [engine, edgeStyle, reducedMotion, mobile]);

  const [relayoutToken, setRelayoutToken] = useState(0);
  const lastRelayout = useRef(0);
  const lastTheme = useRef(theme);
  const [densest, setDensest] = useState(false);
  // celular: o aviso "região mais conectada" é efêmero (como o aviso-movel do viewer): some em 6 s ou ao tocar no grafo
  useEffect(() => {
    if (!densest || !mobile) return;
    const hide = () => setDensest(false);
    const timer = setTimeout(hide, 6000);
    const el = box.current;
    el?.addEventListener("pointerdown", hide, { once: true });
    return () => {
      clearTimeout(timer);
      el?.removeEventListener("pointerdown", hide);
    };
  }, [densest, mobile]);
  useEffect(() => {
    if (!engine) return;
    if (lastTheme.current !== theme) {
      lastTheme.current = theme;
      engine.retheme();
    }
    const force = relayoutToken !== lastRelayout.current;
    lastRelayout.current = relayoutToken;
    const r = engine.render(idx, view, state, force, true);
    if (r.densest) setDensest(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [engine, idx, view, theme, relayoutToken, state.layout, state.rep, state.repInter, state.color, state.filters.lens, state.group]);

  // classes de estado (seleção, vizinhança, modo, busca, canvas, mudanças)
  const canvasIds = useMemo(() => new Set(openCanvasEntry ? canvasNodes(openCanvasEntry) : []), [openCanvasEntry, canvasNodes]);
  const searchIds = useMemo(() => new Set(search.hits.map((h) => h.id)), [search.hits]);
  useEffect(() => {
    if (!engine) return;
    const cls: Record<string, Set<string>> = {
      "viz-saida": new Set(),
      "viz-entrada": new Set(),
      destaque: new Set(),
      "busca-hit": new Set(searchIds),
      "impacto-direto": new Set(),
      "impacto-transitivo": new Set(),
      caminho: new Set(),
      contramao: new Set(),
      forcado: new Set(forcedOutside),
      "canvas-no": new Set(canvasIds),
      "mud-criado": new Set(),
      "mud-alterado": new Set(),
      "mud-revalidado": new Set(),
      "mud-fora": new Set(),
    };
    if (changes?.marks.size) {
      const marked = view.ids.filter((id) => changes.marks.has(id));
      if (marked.length) {
        for (const id of view.ids) {
          const m = changes.marks.get(id);
          if (!m) cls["mud-fora"].add(id);
          else cls[m.criado ? "mud-criado" : m.alterado ? "mud-alterado" : "mud-revalidado"].add(id);
        }
        for (const e of view.edges) if (!(changes.marks.has(e.source) && changes.marks.has(e.target))) cls["mud-fora"].add(e.id);
      }
    }
    let keep: Set<string> | null = null;
    if (impactResult) {
      keep = new Set([impactResult.root]);
      for (const [id, info] of impactResult.nodes) {
        (info.depth === 1 ? cls["impacto-direto"] : cls["impacto-transitivo"]).add(id);
        keep.add(id);
        cls.destaque.add(info.edge.id);
        keep.add(info.edge.id);
      }
    } else if (pathResult && pathResult.kind) {
      keep = new Set();
      for (const id of pathResult.nodes) {
        cls.caminho.add(id);
        keep.add(id);
      }
      for (const s of pathResult.steps) {
        cls.caminho.add(s.edge.id);
        if (s.reverse) cls.contramao.add(s.edge.id);
        keep.add(s.edge.id);
      }
    } else if (state.sel && engine.has(state.sel)) {
      const group = view.groups.get(state.sel);
      if (idx.nodes.has(state.sel) || group) {
        keep = new Set([state.sel, ...(group?.members ?? [])]);
        for (const e of view.edges) {
          if (e.source !== state.sel && e.target !== state.sel) continue;
          cls.destaque.add(e.id);
          keep.add(e.id);
          keep.add(e.source);
          keep.add(e.target);
          if (e.source === state.sel) cls["viz-saida"].add(e.target);
          if (e.target === state.sel) cls["viz-entrada"].add(e.source);
        }
      } else {
        const e = view.edges.find((x) => x.id === state.sel);
        if (e) {
          keep = new Set([e.id, e.source, e.target]);
          cls.destaque.add(e.id);
        }
      }
    }
    engine.applyClasses(cls, keep, state.sel);
    if (pathResult?.kind) engine.pulsePath(pathResult.steps.map((s) => s.edge.id));
    else engine.pulsePath([]);
  }, [engine, view, state.sel, impactResult, pathResult, searchIds, canvasIds, forcedOutside, changes, idx]);

  // câmera depois da seleção (centralizar e pulso do foco), pedida pela ação que selecionou
  // links com `sel=` abrem já com a câmera no nó
  const pending = useRef<{ center: boolean; pulse: boolean; fit?: string[] } | null>(state.sel ? { center: true, pulse: false } : null);
  useEffect(() => {
    const p = pending.current;
    if (!engine || !p) return;
    if (p.center && state.sel && !engine.has(state.sel) && (progress || resolvingIds)) return;
    pending.current = null;
    if (p.fit?.length) engine.goTo(p.fit, { fit: true });
    else if (state.sel && p.center) engine.goTo([state.sel], { zoomMin: 1.1 });
    if (state.sel && p.pulse && state.mode === "foco") engine.pulseFocus(state.sel);
  });

  // ---------------------------------------------------------------- histórico de seleção (voltar/avançar no inspector)

  const hist = useRef<{ stack: string[]; i: number; moving: boolean }>({ stack: [], i: -1, moving: false });
  const [, setHistVersion] = useState(0);
  useEffect(() => {
    const h = hist.current;
    const id = state.sel;
    if (!id) return;
    if (h.moving) {
      h.moving = false;
      return;
    }
    if (h.stack[h.i] === id) return;
    h.stack = h.stack.slice(0, h.i + 1).concat(id).slice(-20);
    h.i = h.stack.length - 1;
    setHistVersion((v) => v + 1);
  }, [state.sel]);

  // ---------------------------------------------------------------- diálogos

  const [palette, setPalette] = useState<PaletteRequest | null>(null);
  const [help, setHelp] = useState(false);
  const [menuFor, setMenuFor] = useState<string | null>(null);
  const searchInput = useRef<HTMLInputElement>(null);

  // ---------------------------------------------------------------- ações

  const actions = useMemo<ScreenActions>(() => {
    const isNode = (id: string) => idx.nodes.has(id);
    const selectId = (id: string, opts: { center?: boolean; keepMode?: boolean } = {}) => {
      const s0 = parseState(currentRoute().query, resolve);
      const reason = isNode(id) ? hiddenReason(idx, view, s0.filters, id) : null;
      pending.current = { center: !!opts.center, pulse: isNode(id) && !opts.keepMode };
      updateState(
        (s) => {
          s.sel = id;
          if (!opts.keepMode && s.mode !== "foco") s.mode = "foco";
          if (reason?.kind === "hub" && reason.id) {
            s.collapsedHubs = s.collapsedHubs.filter((h) => h !== reason.id);
            if (!s.expandedHubs.includes(reason.id)) s.expandedHubs.push(reason.id);
          } else if (reason?.kind === "group" && reason.id) {
            s.collapsedGroups = s.collapsedGroups.filter((g) => g !== reason.id);
          }
        },
        { push: true },
      );
    };
    const announceMode = (m: string) => announce(T.graph.announceMode(T.graph.modes[m]));
    const impact = (id: string, direction: "impactados" | "dependencias") => {
      pending.current = { center: false, pulse: false };
      updateState(
        (s) => {
          s.sel = id;
          s.mode = "impacto";
          s.direction = direction;
        },
        { push: true },
      );
      announceMode("impacto");
      if (compact) setPanels({ inspectorCollapsed: false });
    };
    const path = (id: string) => {
      updateState(
        (s) => {
          s.sel = id;
          s.mode = "caminho";
          s.from = id;
          s.to = "";
        },
        { push: true },
      );
      announceMode("caminhos");
      if (mobile) openSheet("details", null, "half");
      else if (compact) setPanels({ inspectorCollapsed: false });
    };
    const focus = (id: string) => {
      selectId(id, { center: false });
    };
    const pickNode = (purpose: string, then: (id: string) => void) => setPalette({ nodesOnly: true, title: T.graph.pickTitle(purpose), onPick: then });
    const toggleHub = (id: string) => {
      const info = view.hubs.get(id);
      if (!info) return;
      updateState((s) => {
        if (info.collapsed) {
          s.collapsedHubs = s.collapsedHubs.filter((h) => h !== id);
          if (!s.expandedHubs.includes(id)) s.expandedHubs.push(id);
        } else {
          s.expandedHubs = s.expandedHubs.filter((h) => h !== id);
          if (!s.collapsedHubs.includes(id)) s.collapsedHubs.push(id);
        }
      });
    };
    const toggleGroup = (gid: string) =>
      updateState((s) => {
        s.collapsedGroups = s.collapsedGroups.includes(gid) ? s.collapsedGroups.filter((g) => g !== gid) : [...s.collapsedGroups, gid];
      });
    const setPanels = (p: Partial<Panels>) => {
      if (p.sideCollapsed === false || p.inspectorCollapsed === false) setLayoutFocused(false);
      if (compact) {
        setCompactPanel((current) => {
          if (p.sideCollapsed === false) return "side";
          if (p.inspectorCollapsed === false) return "inspector";
          if ((current === "side" && p.sideCollapsed) || (current === "inspector" && p.inspectorCollapsed)) return null;
          return current;
        });
      } else {
        writePref("paineis", { ...readPref("paineis", DEFAULT_PANELS), ...p });
      }
    };
    const canvasList = () => {
      if (mobile) openSheet("canvas", null, "full");
      else {
        setPanels({ sideCollapsed: false });
        requestAnimationFrame(() => document.getElementById("sec-canvases")?.querySelector("input")?.focus());
      }
    };
    const a: ScreenActions = {
      setMode: (m) => {
        const sel = parseState(currentRoute().query, resolve).sel;
        if (m === "mapa") {
          updateState(
            (s) => {
              s.sel = "";
              s.mode = "foco";
              s.from = "";
              s.to = "";
              if (s.group === "dominio") {
                s.group = "nenhum";
                s.collapsedGroups = [];
              }
              if (!s.layers.includes("regioes")) s.layers = ["regioes", ...s.layers];
            },
            { push: true },
          );
        } else if (m === "dominio") {
          updateState(
            (s) => {
              s.group = "dominio";
              s.collapsedGroups = [];
            },
            { push: true },
          );
        } else if (m === "foco") {
          if (isNode(sel)) focus(sel);
          else pickNode(T.graph.cmd.pickFocus, focus);
          return;
        } else if (m === "caminhos") {
          if (isNode(sel)) path(sel);
          else pickNode(T.graph.cmd.pickPath, path);
          return;
        } else if (m === "impacto") {
          if (isNode(sel)) impact(sel, "impactados");
          else pickNode(T.graph.cmd.pickImpact, (id) => impact(id, "impactados"));
          return;
        }
        announceMode(m);
      },
      focus,
      impact,
      path,
      toggleHub,
      toggleGroup,
      select: (id) => selectId(id, { center: true }),
      selectId,
      clearSelection: () => {
        updateState((s) => {
          s.sel = "";
          s.mode = "foco";
        });
        if (mobile) closeSheet({ keepFocus: true });
      },
      unpin: (id) => {
        engine?.unpin(id);
        announce(T.graph.unpinned);
        setHistVersion((v) => v + 1);
      },
      copyId: (id) => {
        void writeClipboard(id).then(
          () => announce(T.graph.idCopied),
          () => announce(T.ui.copyFailed),
        );
      },
      pickNode,
      openPalette: () => setPalette({}),
      focusSearch: () => {
        if (mobile) setPalette({});
        else {
          searchInput.current?.focus();
          searchInput.current?.select();
        }
      },
      fit: () => engine?.fitAll(),
      zoomBy: (f) => engine?.zoomBy(f),
      center: () => engine?.centerOn(parseState(currentRoute().query).sel),
      reset: () => {
        updateState((s) => {
          s.sel = "";
          s.mode = "foco";
          s.from = "";
          s.to = "";
          s.relImpact = null;
          s.q = "";
        });
        requestAnimationFrame(() => engine?.fitAll());
      },
      relayout: () => setRelayoutToken((t) => t + 1),
      setLayout: (layout) => {
        updateState((s) => {
          s.layout = layout;
        });
        announce(T.graph.announceLayout(T.graph.layouts[layout]));
      },
      clearFilters: () => updateState(clearFilters),
      toggleSide: () => {
        if (mobile) openSheet("filters", null, "full");
        else setPanels({ sideCollapsed: !panels.sideCollapsed });
      },
      toggleInspector: () => {
        if (mobile) openSheet("details", null, "half");
        else setPanels({ inspectorCollapsed: !panels.inspectorCollapsed });
      },
      toggleMinimap: () => setMinimap(!readPref("minimapa", true)),
      chooseTheme: () => (document.querySelector(`button[aria-haspopup="dialog"][aria-label="${T.app.themeLabel}"]`) as HTMLButtonElement | null)?.click(),
      toggleColor: () =>
        updateState((s) => {
          s.color = s.color === "tipo" ? "dominio" : "tipo";
        }),
      setLens: (lens) => {
        updateState((s) => {
          s.filters.lens = lens;
          s.filters.band = "";
        });
        announce(T.graph.announceLens(T.graph.lenses[lens][0]));
      },
      toggleRegions: () =>
        updateState((s) => {
          s.layers = s.layers.includes("regioes") ? s.layers.filter((l) => l !== "regioes") : [...s.layers, "regioes"];
        }),
      toggleMotion: () => setReducedMotion(!readPref("movimento-reduzido", prefersReducedMotion())),
      openChanges: () => navigate(href(project, "changes")),
      openCanvases: canvasList,
      closeCanvas: () =>
        updateState((s) => {
          s.canvas = "";
          s.section = "";
          s.canvasFocus = false;
        }),
      frameCanvas: () => {
        const c = canvases.find((x) => x.id === parseState(currentRoute().query).canvas);
        if (c) engine?.goTo(canvasNodes(c), { fit: true });
      },
      help: () => setHelp(true),
      setFilters: (patch) =>
        updateState((s) => {
          s.filters = { ...s.filters, ...patch };
        }),
      setImpact: (patch) =>
        updateState((s) => {
          if (patch.direction) s.direction = patch.direction;
          if (patch.depth !== undefined) s.depth = Math.max(1, Math.min(6, Math.floor(patch.depth) || 3));
          if (patch.relImpact !== undefined) s.relImpact = patch.relImpact;
        }),
      setPathTarget: (to) => {
        updateState((s) => {
          s.to = to;
        });
        const from = parseState(currentRoute().query).from;
        pending.current = { center: false, pulse: false, fit: [from, to] };
      },
      setUndirected: (v) =>
        updateState((s) => {
          s.undirected = v;
        }),
      exitMode: () =>
        updateState((s) => {
          s.mode = "foco";
          s.from = "";
          s.to = "";
        }),
      setChanges: (period) => {
        updateState((s) => {
          s.changes = period;
        });
        if (!period) announce(T.graph.changesOff);
      },
      goToEvent: () => {},
      openCanvas: (id, section) => {
        updateState(
          (s) => {
            s.canvas = id;
            s.section = section ?? "";
          },
          { push: true },
        );
        if (mobile) openSheet("canvas", null, "full");
        else setPanels({ inspectorCollapsed: false });
      },
      openTrail: () => {},
      trailStep: () => {},
      trailIntro: () => {},
      closeTrail: () =>
        updateState((s) => {
          s.trail = "";
        }),
      historyMove: (step) => {
        const h = hist.current;
        const j = h.i + step;
        if (j < 0 || j >= h.stack.length) return;
        h.i = j;
        h.moving = true;
        selectId(h.stack[j], { center: true, keepMode: true });
        setHistVersion((v) => v + 1);
      },
      setSearch: (q) => setParams({ q: q || undefined }),
      searchStep: (delta) => {
        if (!search.hits.length) return;
        const next = (search.current + delta + search.hits.length) % search.hits.length;
        setSearchPos(next);
        selectId(search.hits[next].id, { center: true });
      },
      setPanels,
      setEdgeStyle,
      setReducedMotion,
      setMinimap,
      openNodeMenu: (id) => setMenuFor(id),
    };
    // eventos do diário: foca o nó (ou a relação) ou abre o canvas
    a.goToEvent = (nature, id) => {
      if (changes?.removed.has(`${nature}:${id}`)) return announce(T.graph.itemRemoved);
      if (nature === "canvas") {
        if (canvases.some((c) => c.id === id)) a.openCanvas(id);
        else announce(T.graph.canvasNotFound);
        return;
      }
      let target = id;
      if (nature === "aresta" || nature === "edge") {
        const p = id.split("|");
        if (!idx.edges.has(id)) target = p.find((x) => idx.nodes.has(x)) ?? "";
        else if (!engine?.has(id)) target = p[0];
      }
      if (!target || !(idx.nodes.has(target) || idx.edges.has(target))) return announce(T.graph.itemGone);
      selectId(target, { center: true });
    };
    // trilhas (canvases com `trilha`): o condutor guia passo a passo; progresso local
    const progress = (id: string) => readPref<{ step: number; seen: number[] }>(`trilha:${id}`, { step: 1, seen: [] });
    const saveStep = (id: string, n: number) => {
      const p = progress(id);
      writePref(`trilha:${id}`, { step: n, seen: [...new Set([...p.seen, n])].sort((x, y) => x - y) });
    };
    a.openTrail = (id, step = 1, openTarget = false) => {
      updateState(
        (s) => {
          s.trail = id;
          s.step = step;
          if (!openTarget) {
            s.canvas = id;
            s.section = "";
          }
        },
        { push: true },
      );
      saveStep(id, step);
      if (openTarget) requestAnimationFrame(() => a.trailStep(step));
      else if (mobile) openSheet("canvas", null, "full");
      else if (compact) setPanels({ inspectorCollapsed: false });
    };
    a.trailStep = (n) => {
      const s0 = parseState(currentRoute().query);
      const steps = trailSteps;
      const k = Math.max(1, Math.min(steps.length || 1, n));
      const p = steps[k - 1];
      saveStep(s0.trail, k);
      if (!p) {
        updateState((s) => {
          s.step = k;
        });
        return;
      }
      if (p.canvas) {
        updateState(
          (s) => {
            s.step = k;
            s.canvas = p.canvas!;
            s.section = p.secao ?? "";
          },
          { push: true },
        );
        if (mobile) openSheet("canvas", null, "full");
        else if (compact) setPanels({ inspectorCollapsed: false });
      } else if (p.no) {
        const target = resolve(p.no);
        pending.current = { center: true, pulse: true };
        updateState(
          (s) => {
            s.step = k;
            s.canvas = "";
            s.sel = target;
            s.mode = "foco";
          },
          { push: true },
        );
      }
    };
    a.trailIntro = () => {
      const s0 = parseState(currentRoute().query);
      if (s0.trail) a.openCanvas(s0.trail);
    };
    return a;
  }, [idx, view, resolve, mobile, compact, panels.sideCollapsed, panels.inspectorCollapsed, engine, canvases, canvasNodes, project, setEdgeStyle, setReducedMotion, setMinimap, search, changes, trailSteps]);

  // ---------------------------------------------------------------- comandos e eventos do motor

  const commands = useMemo(() => buildCommands(actions), [actions]);
  const selGroup = view.groups.has(state.sel) ? state.sel : undefined;
  const cmdCtx: CommandContext = {
    state,
    node: idx.nodes.get(state.sel),
    edge: idx.edges.get(state.sel),
    group: selGroup,
    groupCollapsed: !!selGroup && state.collapsedGroups.includes(selGroup),
    hub: view.hubs.get(state.sel),
    pinned: !!engine?.pinnedIds.has(state.sel),
    canvasOpen: !!state.canvas,
    hasCanvases: canvases.length > 0,
  };

  handlers.current = {
    tap: (id) => {
      if (!id) return actions.clearSelection();
      if (id.startsWith("__agg__:") || view.groups.has(id)) return updateState((s) => void (s.sel = id), { push: true });
      actions.selectId(id, { keepMode: false });
    },
    dblTap: (id) => {
      if (view.hubs.has(id)) actions.toggleHub(id);
      else if (view.groups.has(id)) actions.toggleGroup(id);
      else actions.focus(id);
    },
    hold: (id) => {
      if (!mobile) return;
      if (state.sel !== id) actions.selectId(id);
      setMenuFor(id);
    },
    hover: (h) => hoverStore.set(h),
    pinned: () => {
      announce(T.graph.pinned);
      setHistVersion((v) => v + 1);
    },
  };

  // teclado: atalhos do registro, setas entre vizinhos, Enter para o inspector, Esc limpa
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && (e.key === "k" || e.key === "K")) {
        e.preventDefault();
        setPalette({});
        return;
      }
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (document.querySelector('[aria-modal="true"], dialog[open]')) return;
      const target = e.target as HTMLElement | null;
      if (e.key === "Escape" && !isEditable(target)) {
        if (state.sel) actions.clearSelection();
        return;
      }
      if (isEditable(target)) return;
      if (target === box.current || target?.id === "grafo-palco") {
        const dir = ({ ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
        if (dir && engine) {
          e.preventDefault();
          const next = state.sel && idx.nodes.has(state.sel) ? engine.neighborInDirection(state.sel, dir[0], dir[1]) : engine.mostConnectedInView();
          if (next) {
            actions.selectId(next, { center: true, keepMode: state.mode !== "foco" });
            const n = idx.nodes.get(next);
            if (n) announce(T.graph.announceNode(n.title, typeLabel(n.type), statusLabel(idx.status.get(n.id) ?? "active")));
          }
          return;
        }
        if (e.key === "Enter") {
          e.preventDefault();
          if (mobile) {
            openSheet("details", box.current, "half");
          } else {
            if (panels.inspectorCollapsed) actions.setPanels({ inspectorCollapsed: false });
            requestAnimationFrame(() => {
              const tab = document.querySelector<HTMLElement>("#grafo-inspector [role=tab][aria-selected=true]") ?? document.getElementById("grafo-inspector");
              tab?.focus();
            });
          }
          return;
        }
      }
      const key = e.key === "=" ? "+" : e.key;
      const cmd = commands.find((c) => c.key === key);
      if (!cmd || (cmd.available && !cmd.available(cmdCtx))) return;
      e.preventDefault();
      cmd.run(cmdCtx);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  });

  // ---------------------------------------------------------------- composição

  const ctx: GraphCtx = {
    project,
    idx,
    state,
    view,
    facets: counts,
    engine,
    mobile,
    canvases,
    canvasNodes,
    resolve,
    idMap,
    impact: impactResult,
    path: pathResult,
    changes,
    search,
    commands,
    cmdCtx,
    actions,
    panels,
    layoutFocused,
    toggleLayoutFocus: () => setLayoutFocused((focused) => !focused),
    edgeStyle,
    reducedMotion,
    minimap,
    history: { canBack: hist.current.i > 0, canForward: hist.current.i < hist.current.stack.length - 1 },
    forcedOutside,
  };

  const side = !mobile && !panels.sideCollapsed;
  const inspectorOpen = !mobile && !panels.inspectorCollapsed;
  const style = {
    "--lf": `${panels.side}px`,
    "--lp": `${state.canvas ? panels.canvas : panels.inspector}px`,
  } as CSSProperties;

  return (
    <GraphContext.Provider value={ctx}>
      <div className={`grafo ${side ? "com-lateral" : ""} ${inspectorOpen ? "com-inspector" : ""}`} style={style}>
        <GraphHeader searchInput={searchInput} progress={progress} />
        <Sidebar />
        <Stage box={box} hover={hoverStore} densest={densest} onDensest={() => setDensest(false)} />
        <InspectorArea />
        {state.trail && <TrailConductor doc={trailDoc} />}
        {mobile && <MobilePreview />}
        {palette && <Palette request={palette} onClose={() => setPalette(null)} />}
        {help && <HelpDialog onClose={() => setHelp(false)} />}
        {menuFor && <NodeMenu id={menuFor} onClose={() => setMenuFor(null)} />}
      </div>
    </GraphContext.Provider>
  );
}
