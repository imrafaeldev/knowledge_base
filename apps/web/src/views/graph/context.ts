// Contexto compartilhado pelos painéis da tela do grafo (barra lateral, inspector, sobreposições, diálogos).
// A tela (GraphView) monta o valor uma vez por render; os painéis só leem e chamam ações.
import { createContext, useContext } from "react";
import type { CanvasIndexEntry, JournalRange } from "../../api";
import type { Command, CommandContext, GraphActions } from "./commands";
import type { GraphEngine } from "./engine";
import type { Facets, Filters, GraphIndex, GraphView, IdResolver, ImpactResult, PathResult } from "./model";
import type { EdgeStyle, GraphState, Panels } from "./state";

export interface ChangeMark {
  criado: boolean;
  alterado: boolean;
  revalidado: boolean;
}

export interface ChangesInfo {
  period: string;
  loading: boolean;
  error?: string;
  /** eventos com ids atuais (`id`) e o id original do diário (`raw`) */
  events: (JournalRange["eventos"][number] & { raw: string })[];
  marks: Map<string, ChangeMark>;
  removed: Set<string>;
}

export interface SearchInfo {
  term: string;
  loading: boolean;
  error?: string;
  /** ids de nós encontrados, na ordem da busca */
  hits: { id: string; title: string; type: string; snippet?: string }[];
  /** posição do resultado atual (Enter / Shift+Enter) */
  current: number;
}

export interface ScreenActions extends GraphActions {
  selectId: (id: string, opts?: { center?: boolean; keepMode?: boolean }) => void;
  clearSelection: () => void;
  setFilters: (patch: Partial<Filters>) => void;
  setImpact: (patch: { direction?: "impactados" | "dependencias"; depth?: number; relImpact?: string[] | null }) => void;
  setPathTarget: (to: string) => void;
  setUndirected: (v: boolean) => void;
  exitMode: () => void;
  setChanges: (period: string) => void;
  goToEvent: (nature: string, id: string) => void;
  openCanvas: (id: string, section?: string) => void;
  openTrail: (id: string, step?: number, openTarget?: boolean) => void;
  trailStep: (n: number) => void;
  trailIntro: () => void;
  closeTrail: () => void;
  historyMove: (step: -1 | 1) => void;
  setSearch: (q: string) => void;
  searchStep: (delta: 1 | -1) => void;
  setPanels: (p: Partial<Panels>) => void;
  setEdgeStyle: (s: EdgeStyle) => void;
  setReducedMotion: (v: boolean) => void;
  setMinimap: (v: boolean) => void;
  openNodeMenu: (id: string) => void;
}

export interface GraphCtx {
  project: string;
  idx: GraphIndex;
  state: GraphState;
  view: GraphView;
  facets: Facets;
  engine: GraphEngine | null;
  mobile: boolean;
  canvases: CanvasIndexEntry[];
  /** nós (ids atuais) citados por um canvas */
  canvasNodes: (c: CanvasIndexEntry) => string[];
  resolve: IdResolver;
  idMap: Record<string, string>;
  impact?: ImpactResult;
  path?: PathResult;
  changes: ChangesInfo | null;
  search: SearchInfo;
  commands: Command[];
  cmdCtx: CommandContext;
  actions: ScreenActions;
  panels: Panels;
  layoutFocused: boolean;
  toggleLayoutFocus: () => void;
  edgeStyle: EdgeStyle;
  reducedMotion: boolean;
  minimap: boolean;
  history: { canBack: boolean; canForward: boolean };
  /** nós forçados à visão que não passam nos filtros */
  forcedOutside: Set<string>;
}

export const GraphContext = createContext<GraphCtx | null>(null);

export function useGraph(): GraphCtx {
  const ctx = useContext(GraphContext);
  if (!ctx) throw new Error("useGraph fora da tela do grafo");
  return ctx;
}

/** Valor observável mínimo: quem assina re-renderiza sozinho (ex.: o cartão de hover), sem passar pela tela. */
export interface Store<T> {
  get: () => T;
  set: (v: T) => void;
  subscribe: (cb: () => void) => () => void;
}

export function createStore<T>(initial: T): Store<T> {
  let value = initial;
  const listeners = new Set<() => void>();
  return {
    get: () => value,
    set: (v) => {
      if (v === value) return;
      value = v;
      listeners.forEach((l) => l());
    },
    subscribe: (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  };
}
