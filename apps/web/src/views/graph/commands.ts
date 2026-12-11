// Registro único de comandos do grafo (comandos.js do viewer): a paleta, a barra flutuante, o menu do nó no celular,
// os atalhos de teclado e a ajuda leem daqui. Cada comando diz quando está disponível e o que faz, sobre as ações
// que a tela oferece (`GraphActions`).
import type { Edge, Node } from "../../api";
import type { IconName } from "../../components/Icon";
import { T } from "../../i18n";
import { type HubInfo, LENSES, type LensId } from "./model";
import { type GraphState, type Layout, LAYOUTS } from "./state";

export type ExplorationMode = "mapa" | "foco" | "caminhos" | "impacto" | "dominio";
export const EXPLORATION_MODES: ExplorationMode[] = ["mapa", "foco", "caminhos", "impacto", "dominio"];
export const MODE_ICON: Record<ExplorationMode, IconName> = { mapa: "mapa", foco: "mira", caminhos: "rota", impacto: "pulso", dominio: "camadas" };

/** Modo de exploração vigente a partir do estado. */
export function activeMode(s: GraphState, isNode: (id: string) => boolean): ExplorationMode {
  if (s.group === "dominio") return "dominio";
  if (s.mode === "impacto") return "impacto";
  if (s.mode === "caminho") return "caminhos";
  if (s.sel && isNode(s.sel)) return "foco";
  return "mapa";
}

export interface CommandContext {
  state: GraphState;
  node?: Node;
  edge?: Edge;
  /** grupo selecionado (id do composto) */
  group?: string;
  groupCollapsed: boolean;
  hub?: HubInfo;
  pinned: boolean;
  canvasOpen: boolean;
  hasCanvases: boolean;
}

export interface GraphActions {
  setMode: (mode: ExplorationMode) => void;
  focus: (id: string) => void;
  impact: (id: string, direction: "impactados" | "dependencias") => void;
  path: (id: string) => void;
  toggleHub: (id: string) => void;
  toggleGroup: (gid: string) => void;
  select: (id: string) => void;
  unpin: (id: string) => void;
  copyId: (id: string) => void;
  /** pede um nó pela paleta antes de executar */
  pickNode: (purpose: string, then: (id: string) => void) => void;
  openPalette: () => void;
  focusSearch: () => void;
  fit: () => void;
  zoomBy: (factor: number) => void;
  center: () => void;
  reset: () => void;
  relayout: () => void;
  setLayout: (layout: Layout) => void;
  clearFilters: () => void;
  toggleSide: () => void;
  toggleInspector: () => void;
  toggleMinimap: () => void;
  chooseTheme: () => void;
  toggleColor: () => void;
  setLens: (lens: LensId) => void;
  toggleRegions: () => void;
  toggleMotion: () => void;
  openChanges: () => void;
  openCanvases: () => void;
  closeCanvas: () => void;
  frameCanvas: () => void;
  help: () => void;
}

export interface Command {
  id: string;
  label: string;
  section: "modo" | "layout" | "acao";
  /** atalho de teclado (tecla única) */
  key?: string;
  icon: IconName;
  /** aparece na barra flutuante da seleção e no menu do nó */
  toolbar?: boolean;
  /** fora da paleta (ex.: a própria paleta) */
  hidden?: boolean;
  available?: (c: CommandContext) => boolean;
  /** rótulo que depende do contexto (ex.: Expandir ou Recolher) */
  labelFor?: (c: CommandContext) => string;
  run: (c: CommandContext) => void;
}

export function buildCommands(a: GraphActions): Command[] {
  const C = T.graph.cmd;
  const withNode = (purpose: string, fn: (id: string) => void) => (c: CommandContext) => (c.node ? fn(c.node.id) : a.pickNode(purpose, fn));
  const hasNode = (c: CommandContext) => !!c.node;
  return [
    ...EXPLORATION_MODES.map<Command>((m) => ({ id: `modo:${m}`, label: T.graph.modes[m], section: "modo", icon: MODE_ICON[m], run: () => a.setMode(m) })),
    ...LAYOUTS.map<Command>((l) => ({ id: `layout:${l}`, label: C.layout(T.graph.layouts[l]), section: "layout", icon: "rede", run: () => a.setLayout(l) })),
    { id: "focar", label: C.focus, section: "acao", key: "f", icon: "mira", toolbar: true, available: hasNode, run: withNode(C.pickFocus, a.focus) },
    {
      id: "impacto",
      label: C.impact,
      section: "acao",
      key: "i",
      icon: "pulso",
      toolbar: true,
      available: hasNode,
      run: withNode(C.pickImpact, (id) => a.impact(id, "impactados")),
    },
    {
      id: "dependencias",
      label: C.dependencies,
      section: "acao",
      key: "d",
      icon: "garfo",
      toolbar: true,
      available: hasNode,
      run: withNode(C.pickDependencies, (id) => a.impact(id, "dependencias")),
    },
    { id: "caminho", label: C.path, section: "acao", key: "p", icon: "rota", toolbar: true, available: hasNode, run: withNode(C.pickPath, a.path) },
    {
      id: "hub",
      label: C.hub,
      section: "acao",
      icon: "expandir",
      toolbar: true,
      available: (c) => !!c.hub && !!c.node,
      labelFor: (c) => (c.hub?.collapsed ? C.hubExpand : C.hubCollapse),
      run: (c) => c.node && a.toggleHub(c.node.id),
    },
    {
      id: "grupo",
      label: C.group,
      section: "acao",
      icon: "camadas",
      toolbar: true,
      available: (c) => !!c.group,
      labelFor: (c) => (c.groupCollapsed ? C.groupExpand : C.groupCollapse),
      run: (c) => c.group && a.toggleGroup(c.group),
    },
    { id: "ir-origem", label: C.toSource, section: "acao", icon: "voltar", toolbar: true, available: (c) => !!c.edge, run: (c) => c.edge && a.select(c.edge.from) },
    { id: "ir-destino", label: C.toTarget, section: "acao", icon: "avancar", toolbar: true, available: (c) => !!c.edge, run: (c) => c.edge && a.select(c.edge.to) },
    { id: "desafixar", label: C.unpin, section: "acao", key: "u", icon: "alfinete", toolbar: true, available: (c) => c.pinned && !!c.state.sel, run: (c) => a.unpin(c.state.sel) },
    { id: "copiar-id", label: C.copyId, section: "acao", icon: "copiar", toolbar: true, available: (c) => !!c.state.sel, run: (c) => a.copyId(c.state.sel) },
    { id: "paleta", label: C.palette, section: "acao", key: "Ctrl+K", icon: "comando", hidden: true, run: () => a.openPalette() },
    { id: "buscar", label: C.search, section: "acao", key: "/", icon: "lupa", run: () => a.focusSearch() },
    { id: "ajustar", label: C.fit, section: "acao", key: "0", icon: "ajustar", run: () => a.fit() },
    { id: "aproximar", label: C.zoomIn, section: "acao", key: "+", icon: "mais", run: () => a.zoomBy(1.25) },
    { id: "afastar", label: C.zoomOut, section: "acao", key: "-", icon: "menos", run: () => a.zoomBy(0.8) },
    { id: "centralizar", label: C.center, section: "acao", key: "c", icon: "mira", run: () => a.center() },
    { id: "redefinir", label: C.reset, section: "acao", key: "r", icon: "redefinir", run: () => a.reset() },
    { id: "reorganizar", label: C.relayout, section: "acao", icon: "rede", run: () => a.relayout() },
    {
      id: "proximo-layout",
      label: C.nextLayout,
      section: "acao",
      key: "l",
      icon: "rede",
      run: (c) => a.setLayout(LAYOUTS[(LAYOUTS.indexOf(c.state.layout) + 1) % LAYOUTS.length]),
    },
    { id: "limpar-filtros", label: C.clearFilters, section: "acao", icon: "filtro", run: () => a.clearFilters() },
    { id: "painel-filtros", label: C.toggleSide, section: "acao", key: "[", icon: "menu", run: () => a.toggleSide() },
    { id: "painel-inspector", label: C.toggleInspector, section: "acao", key: "]", icon: "painel", run: () => a.toggleInspector() },
    { id: "minimapa", label: C.minimap, section: "acao", key: "m", icon: "mapa", run: () => a.toggleMinimap() },
    { id: "tema", label: C.theme, section: "acao", icon: "paleta", run: () => a.chooseTheme() },
    { id: "cor", label: C.color, section: "acao", icon: "olho", available: (c) => c.state.filters.lens === "tipo", run: () => a.toggleColor() },
    ...LENSES.map<Command>((l) => ({ id: `lente-${l}`, label: C.lens(T.graph.lenses[l][0]), section: "acao", icon: "olho", run: () => a.setLens(l) })),
    { id: "regioes", label: C.regions, section: "acao", icon: "camadas", run: () => a.toggleRegions() },
    { id: "reduzir-movimento", label: C.motion, section: "acao", icon: "pulso", run: () => a.toggleMotion() },
    { id: "changes", label: C.changes, section: "acao", icon: "garfo", run: () => a.openChanges() },
    { id: "canvases", label: C.canvases, section: "acao", icon: "documento", available: (c) => c.hasCanvases, run: () => a.openCanvases() },
    { id: "fechar-canvas", label: C.closeCanvas, section: "acao", icon: "fechar", available: (c) => c.canvasOpen, run: () => a.closeCanvas() },
    { id: "enquadrar-canvas", label: C.frameCanvas, section: "acao", icon: "ajustar", available: (c) => c.canvasOpen, run: () => a.frameCanvas() },
    { id: "ajuda", label: C.help, section: "acao", key: "?", icon: "ajuda", run: () => a.help() },
  ];
}

export const commandLabel = (cmd: Command, c: CommandContext) => cmd.labelFor?.(c) ?? cmd.label;
export const commandAvailable = (cmd: Command, c: CommandContext) => !cmd.available || cmd.available(c);

/** Campo de texto ou seleção com foco: atalhos de tecla única não valem. */
export const isEditable = (t: EventTarget | null) => {
  const el = t as HTMLElement | null;
  return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable);
};
