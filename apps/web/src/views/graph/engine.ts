// Motor do grafo: UMA instância do cytoscape por montagem da tela, sincronizada por diferença (render.js do viewer).
// - `render(view, …)` adiciona, remove e atualiza só o que mudou (assinatura por elemento), dentro de `cy.batch`;
//   filtros, lentes e agrupamentos nunca recriam a instância.
// - Layout determinístico (cose com Math.random trocado por um gerador semeado, anéis de hubs, empacotamento de grupos,
//   por domínio), cache de posições por chave (agrupamento|layout|repulsão) e posicionamento incremental em espiral.
// - Classes de estado por diferença (`applyClasses`), rótulos inteligentes com grade de colisão, ícones por tipo,
//   pulso, câmera, nó mais próximo (toque tolerante) e vizinho na direção (setas).
// Eventos do cytoscape não passam pelo React: o motor chama os `handlers`, e quem desenha por quadro (minimapa, fundo,
// barra flutuante) assina `onViewport`.
import cytoscape, { type Core, type EdgeSingular, type NodeSingular } from "cytoscape";
import { iconPaths, typeIcon } from "../../components/Icon";
import { relationLabel } from "../../i18n";
import { cssToken, TYPE_SHAPE } from "../../theme";
import {
  bandOf,
  categoryOf,
  CATEGORY_ARROW,
  CATEGORY_TOKEN,
  domainOf,
  type GraphIndex,
  type GraphView,
  health,
  lensActive,
  localForces,
  NO_DOMAIN,
  pack,
  shortLabel,
  typeToken,
} from "./model";
import type { EdgeStyle, GraphState } from "./state";

// coleção genérica (nós, arestas ou os dois): os tipos do cytoscape não aceitam NodeCollection onde pedem Collection
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Collection = cytoscape.Collection<any, any>;
/** `updateStyle` existe nas coleções do cytoscape, mas falta nos tipos publicados. */
const restyle = (eles: unknown) => (eles as { updateStyle: () => void }).updateStyle();

export const MANY = 800;
const SPACE = 64;
const MOBILE_LEGIBLE_ZOOM = 0.6;
const TOUCH_RADIUS = 24;

// ------------------------------------------------------------------ utilidades determinísticas

export function hash32(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

function prng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function hex(c: string): [number, number, number] | null {
  const m = c.trim().match(/^#([0-9a-f]{3,8})$/i);
  if (!m) return null;
  let h = m[1];
  if (h.length === 3 || h.length === 4) h = [...h.slice(0, 3)].map((x) => x + x).join("");
  return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
}

/** Mistura `b` sobre `a` na proporção `t` (cores do tema em hexadecimal). */
export function mix(a: string, b: string, t: number): string {
  const x = hex(a);
  const y = hex(b);
  if (!x || !y) return b;
  const c = x.map((v, i) => Math.round(v + (y[i] - v) * t));
  return `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

// ------------------------------------------------------------------ cores do tema

export interface Tokens {
  sup0: string;
  sup1: string;
  sup2: string;
  sup3: string;
  text: string;
  text2: string;
  text3: string;
  border: string;
  edge: string;
  grid: string;
  gridStrong: string;
  violet: string;
  st: Record<string, string>;
  est: Record<string, string>;
  aggregated: string;
  font: string;
  get: (token: string) => string;
}

function readTokens(): Tokens {
  const cache = new Map<string, string>();
  const get = (t: string) => {
    if (!cache.has(t)) cache.set(t, cssToken(t));
    return cache.get(t)!;
  };
  return {
    sup0: get("--sup-0"),
    sup1: get("--sup-1"),
    sup2: get("--sup-2"),
    sup3: get("--sup-3"),
    text: get("--texto"),
    text2: get("--texto-2"),
    text3: get("--texto-3"),
    border: get("--borda-forte"),
    edge: get("--aresta"),
    grid: get("--grade"),
    gridStrong: get("--grade-forte"),
    violet: get("--violeta"),
    st: { active: get("--st-ativo"), expired: get("--st-vencido"), suspect: get("--st-suspeito"), obsolete: get("--st-obsoleto") },
    est: {
      selection: get("--est-selecao"),
      path: get("--est-caminho"),
      impact: get("--est-impacto"),
      search: get("--est-busca"),
      out: get("--est-saida"),
      in: get("--est-entrada"),
      hover: get("--est-hover"),
      canvas: get("--est-canvas"),
    },
    aggregated: get("--cat-agregada"),
    // o cytoscape não aceita aspas nem system-ui em font-family
    font: "Helvetica Neue, Helvetica, Arial, sans-serif",
    get,
  };
}

export const domainToken = (domains: string[], id?: string) => {
  const i = id && id !== NO_DOMAIN ? domains.indexOf(id) : -1;
  return i < 0 ? "--dom-nenhum" : `--dom-${(i % 8) + 1}`;
};

// ------------------------------------------------------------------ tipos públicos

export interface HoverInfo {
  kind: "node" | "edge";
  id: string;
  /** posição na tela, relativa ao contêiner */
  x: number;
  y: number;
}

export interface EngineHandlers {
  tap: (id: string | null) => void;
  dblTap: (id: string) => void;
  hold: (id: string) => void;
  hover: (info: HoverInfo | null) => void;
  pinned: (id: string) => void;
}

export interface EngineOptions {
  edgeStyle: EdgeStyle;
  reducedMotion: boolean;
  mobile: boolean;
}

export interface RenderResult {
  first: boolean;
  /** no celular, o primeiro enquadramento ficou ilegível e a câmera foi para a região mais conectada */
  densest: boolean;
}

type Pos = { x: number; y: number };

interface ElementDef {
  group: "nodes" | "edges";
  kind: string;
  data: Record<string, unknown>;
  classes: string;
  parent?: string;
  sig: string;
}

// ------------------------------------------------------------------ motor

export class GraphEngine {
  readonly cy: Core;
  private handlers: EngineHandlers;
  private opts: EngineOptions;
  private tokens: Tokens;
  private epoch = 0;
  private idx: GraphIndex | null = null;
  view: GraphView | null = null;
  private byKey = new Map<string, Map<string, Pos>>();
  private positions = new Map<string, Pos>();
  private key: string | null = null;
  private fitted = new Set<string>();
  private hierRoot: string | null = null;
  readonly pinnedIds = new Set<string>();
  private recreated = 0;
  private icons = new Map<string, string>();
  private fills = new Map<string, string>();
  private labelFrame = 0;
  private labelTimer = 0;
  private hoverTimer = 0;
  private viewportListeners = new Set<() => void>();
  private viewportFrame = 0;
  private lastPathPulse = "";
  private holdAt = 0;
  private resizeObserver: ResizeObserver | null = null;

  constructor(container: HTMLElement, handlers: EngineHandlers, opts: EngineOptions, totalNodes: number) {
    this.handlers = handlers;
    this.opts = opts;
    this.tokens = readTokens();
    const largeGraph = totalNodes > MANY;
    this.cy = cytoscape({
      container,
      minZoom: 0.05,
      maxZoom: 4,
      wheelSensitivity: 0.3,
      hideEdgesOnViewport: largeGraph,
      textureOnViewport: largeGraph,
      pixelRatio: largeGraph ? 1 : undefined,
      style: this.style(),
      boxSelectionEnabled: false,
    });
    this.bind(container);
    // painéis redimensionados ou recolhidos mudam o tamanho do palco: o cytoscape precisa saber
    this.resizeObserver = new ResizeObserver(() => {
      this.cy.resize();
      this.viewportChanged();
    });
    this.resizeObserver.observe(container);
  }

  setHandlers(h: EngineHandlers) {
    this.handlers = h;
  }

  get many() {
    return (this.idx?.graph.nodes.length ?? 0) > MANY;
  }

  // -------------------------------------------------------------- eventos

  private bind(container: HTMLElement) {
    const cy = this.cy;
    cy.on("tap", "node", (e) => {
      // um toque logo após segurar (menu do nó) não seleciona de novo
      if (Date.now() - this.holdAt < 400) return;
      if (this.opts.mobile && e.originalEvent?.type.startsWith("touch") && this.tolerantTap(e.renderedPosition, true)) return;
      this.handlers.tap(e.target.id());
    });
    cy.on("tap", "edge", (e) => this.handlers.tap(e.target.id()));
    cy.on("tap", (e) => {
      if (e.target !== cy) return;
      if (this.opts.mobile && this.tolerantTap(e.renderedPosition)) return;
      this.handlers.tap(null);
    });
    cy.on("dbltap", "node", (e) => this.handlers.dblTap(e.target.id()));
    cy.on("taphold", "node", (e) => {
      if (!this.opts.mobile || e.target.isParent()) return;
      this.holdAt = Date.now();
      this.handlers.hold(e.target.id());
    });
    cy.on("mouseover", "node", (e) => {
      const n = e.target as NodeSingular;
      if (n.isParent()) {
        n.addClass("hover-grupo");
        return;
      }
      n.addClass("hover");
      if (cy.nodes().length <= MANY) n.connectedEdges().addClass("hover-aresta");
      this.scheduleHover("node", n);
    });
    cy.on("mouseout", "node", (e) => {
      (e.target as NodeSingular).removeClass("hover hover-grupo");
      cy.edges(".hover-aresta").removeClass("hover-aresta");
      this.clearHover();
    });
    cy.on("mouseover", "edge", (e) => {
      const ed = e.target as EdgeSingular;
      ed.addClass("hover-aresta");
      this.scheduleHover("edge", ed);
    });
    cy.on("mouseout", "edge", (e) => {
      (e.target as EdgeSingular).removeClass("hover-aresta");
      this.clearHover();
    });
    // qualquer interação direta interrompe a câmera
    cy.on("tapstart grab", () => {
      cy.stop();
      this.clearHover();
    });
    container.addEventListener("wheel", () => cy.stop(), { passive: true, capture: true });
    cy.on("dragfree", "node", (e) => {
      const n = e.target as NodeSingular;
      if (n.isParent()) return;
      this.positions.set(n.id(), { ...n.position() });
      this.pinnedIds.add(n.id());
      if (this.curved()) restyle(n.connectedEdges());
      this.handlers.pinned(n.id());
    });
    cy.on("viewport", () => this.viewportChanged());
    cy.on("position", "node", () => this.viewportChanged());
  }

  private scheduleHover(kind: "node" | "edge", ele: NodeSingular | EdgeSingular) {
    clearTimeout(this.hoverTimer);
    this.hoverTimer = window.setTimeout(() => {
      if (!ele.cy() || ele.removed()) return;
      const p = ele.isNode() ? (ele as NodeSingular).renderedPosition() : (ele as EdgeSingular).renderedMidpoint();
      this.handlers.hover({ kind, id: ele.id(), x: p.x, y: p.y });
    }, 300);
  }

  private clearHover() {
    clearTimeout(this.hoverTimer);
    this.handlers.hover(null);
  }

  /** Avisa quem desenha por quadro (minimapa, fundo, barra flutuante); no máximo uma vez por quadro. */
  onViewport(cb: () => void): () => void {
    this.viewportListeners.add(cb);
    return () => this.viewportListeners.delete(cb);
  }

  private viewportChanged() {
    if (this.viewportFrame) return;
    clearTimeout(this.labelTimer);
    cancelAnimationFrame(this.labelFrame);
    this.labelFrame = 0;
    // Como no viewer original, atualiza rótulos e ícones quando a câmera para.
    this.labelTimer = window.setTimeout(() => this.scheduleLabels(), 120);
    this.viewportFrame = requestAnimationFrame(() => {
      this.viewportFrame = 0;
      this.viewportListeners.forEach((l) => l());
    });
  }

  /** Toque no celular "quase em cima" de um nó: seleciona o mais próximo; num aglomerado, aproxima. */
  private tolerantTap(p: Pos | undefined, onNode = false): boolean {
    const z = this.cy.zoom();
    if (!p || (onNode && z >= MOBILE_LEGIBLE_ZOOM)) return false;
    let nearby = 0;
    let closest: string | undefined;
    let distance = TOUCH_RADIUS;
    this.cy.nodes(":childless:visible").forEach((n) => {
      const q = n.renderedPosition();
      const d = Math.hypot(q.x - p.x, q.y - p.y) - n.renderedOuterWidth() / 2;
      if (d <= TOUCH_RADIUS * 2) nearby++;
      if (d <= distance) {
        distance = d;
        closest = n.id();
      }
    });
    if (z < MOBILE_LEGIBLE_ZOOM && nearby >= 4) {
      this.zoomAt(p, Math.max(2.5, (MOBILE_LEGIBLE_ZOOM + 0.2) / z));
      return true;
    }
    if (onNode || !closest) return false;
    this.handlers.tap(closest);
    return true;
  }

  // -------------------------------------------------------------- opções e tema

  setOptions(opts: Partial<EngineOptions>) {
    const before = this.opts;
    this.opts = { ...this.opts, ...opts };
    if (before.edgeStyle !== this.opts.edgeStyle || before.reducedMotion !== this.opts.reducedMotion) {
      this.cy.style(this.style());
      if (this.curved()) restyle(this.cy.edges());
    }
    if (before.mobile !== this.opts.mobile) this.scheduleLabels();
  }

  /** Troca de tema: relê os tokens e regrava as cores dos elementos. */
  retheme() {
    this.tokens = readTokens();
    this.epoch++;
    this.icons.clear();
    this.fills.clear();
    this.cy.style(this.style());
  }

  get colors(): Tokens {
    return this.tokens;
  }

  private curved() {
    return this.opts.edgeStyle === "suaves" || this.opts.edgeStyle === "curvas";
  }

  private style(): cytoscape.StylesheetJson {
    const T = this.tokens;
    const style = this.opts.edgeStyle;
    const curve = this.curved();
    const many = this.many;
    const geometry: Record<string, unknown> = curve
      ? { "curve-style": "unbundled-bezier", "control-point-distances": (e: EdgeSingular) => curveDistance(e, style === "suaves"), "control-point-weights": 0.5 }
      : { "curve-style": style === "retas" || (style === "automatico" && many) ? "straight" : "bezier" };
    const trans = !this.opts.reducedMotion && !many;
    const tn = trans ? { "transition-property": "opacity, underlay-opacity, underlay-padding, outline-opacity, text-opacity", "transition-duration": 200 } : {};
    const te = trans ? { "transition-property": "opacity, underlay-opacity, line-color", "transition-duration": 200 } : {};
    // a ordem dos seletores define a precedência dos estados: do menos ao mais prioritário
    const blocks = [
      {
        selector: "node",
        style: {
          shape: "data(shape)",
          "background-color": "data(fill)",
          "background-image": "data(img)",
          "background-width": "100%",
          "background-height": "100%",
          "background-clip": "none",
          "background-image-containment": "over",
          "bounds-expansion": 6,
          "border-color": "data(border)",
          "border-width": "data(borderWidth)",
          "border-style": "data(borderStyle)",
          width: "data(size)",
          height: "data(size)",
          opacity: "data(opacity)",
          label: "data(label)",
          "font-size": 10,
          "font-family": T.font,
          color: T.text,
          "text-valign": "bottom",
          "text-margin-y": 4,
          "min-zoomed-font-size": 0,
          "text-background-color": T.sup0,
          "text-background-opacity": 0.85,
          "text-background-padding": 2,
          "text-background-shape": "round-rectangle",
          "underlay-opacity": 0,
          "underlay-shape": "ellipse",
          "outline-opacity": 0,
          "overlay-color": T.est.hover,
          "overlay-opacity": 0,
          "overlay-padding": 5,
          ...tn,
        },
      },
      { selector: "node.sem-icone", style: { "background-image": "none" } },
      {
        selector: ":parent",
        style: {
          "background-color": T.sup2,
          "background-opacity": 0.4,
          "background-image": "none",
          "border-width": 1,
          "border-style": "solid",
          "border-color": T.border,
          "border-opacity": 0.7,
          shape: "round-rectangle",
          padding: 26,
          "text-valign": "top",
          "text-halign": "center",
          "text-margin-y": -10,
          "font-size": 20,
          "font-weight": "bold",
          color: T.text2,
          opacity: 1,
          "text-background-opacity": 0,
        },
      },
      { selector: ":parent.hover-grupo", style: { "border-color": T.text3, "border-opacity": 1, color: T.text } },
      {
        selector: "node.grupo-colapsado",
        style: {
          shape: "round-rectangle",
          width: 64,
          height: 34,
          "background-color": T.sup3,
          "background-image": "none",
          "border-color": T.border,
          "border-width": 1.5,
          "border-style": "solid",
          "text-valign": "center",
          "text-margin-y": 0,
          "font-weight": "bold",
          "text-background-opacity": 0,
          "text-wrap": "none",
        },
      },
      { selector: "node.sem-rotulo", style: { label: "" } },
      {
        selector: "edge",
        style: {
          width: "data(width)",
          "line-color": T.edge,
          "target-arrow-color": T.edge,
          "target-arrow-shape": "data(arrow)",
          "arrow-scale": 0.6,
          ...geometry,
          opacity: 0.5,
          "font-size": 9,
          "font-family": T.font,
          color: T.text2,
          "text-rotation": "autorotate",
          "text-background-color": T.sup0,
          "text-background-opacity": 0.9,
          "text-background-padding": 2,
          "text-background-shape": "round-rectangle",
          "underlay-color": T.est.selection,
          "underlay-opacity": 0,
          "underlay-padding": 3,
          ...te,
        },
      },
      { selector: "edge.temporaria", style: { opacity: 0, events: "no" } },
      { selector: "edge.rot-tipo", style: { label: "data(typeLabel)" } },
      {
        selector: "edge.agregada",
        style: {
          "line-color": T.aggregated,
          "target-arrow-color": T.aggregated,
          "target-arrow-shape": "triangle",
          label: "data(aggLabel)",
          ...(style === "automatico" ? { "curve-style": "bezier" } : geometry),
          opacity: 0.7,
        },
      },
      { selector: "edge.obsoleto", style: { "line-style": "dotted", opacity: 0.3 } },
      { selector: "edge.inter-grupo", style: { opacity: 0.2 } },
      {
        selector: "edge.hover-aresta, edge.destaque, edge.caminho, edge:selected",
        style: { "line-color": "data(color)", "target-arrow-color": "data(color)", width: "data(widthHi)", "arrow-scale": 0.9 },
      },
      { selector: "edge.hover-aresta", style: { opacity: 0.95, "z-index": 9 } },
      {
        selector:
          "edge.vencido.destaque, edge.suspeito.destaque, edge.vencido.hover-aresta, edge.suspeito.hover-aresta, edge.vencido:selected, edge.suspeito:selected",
        style: { "line-style": "dashed" },
      },
      { selector: "node.alto-grau", style: { "outline-color": T.border, "outline-width": 1, "outline-offset": 3, "outline-opacity": 1, "outline-style": "solid" } },
      {
        selector: "node.risco-lente",
        style: { "outline-color": "data(riskColor)", "outline-width": 3.5, "outline-offset": 2, "outline-opacity": 1, "outline-style": "double" },
      },
      {
        selector: "node.mud-criado",
        style: {
          "outline-color": T.est.canvas,
          "outline-width": 4,
          "outline-offset": 3,
          "outline-opacity": 1,
          "outline-style": "solid",
          "underlay-color": T.est.canvas,
          "underlay-opacity": 0.22,
          "underlay-padding": 6,
        },
      },
      {
        selector: "node.mud-alterado",
        style: {
          "outline-color": T.est.impact,
          "outline-width": 3.5,
          "outline-offset": 3,
          "outline-opacity": 1,
          "outline-style": "dashed",
          "underlay-color": T.est.impact,
          "underlay-opacity": 0.22,
          "underlay-padding": 6,
        },
      },
      {
        selector: "node.mud-revalidado",
        style: {
          "outline-color": T.est.out,
          "outline-width": 3.5,
          "outline-offset": 3,
          "outline-opacity": 1,
          "outline-style": "dotted",
          "underlay-color": T.est.out,
          "underlay-opacity": 0.22,
          "underlay-padding": 6,
        },
      },
      { selector: "node.mud-fora", style: { opacity: 0.3, "text-opacity": 0.35 } },
      { selector: "edge.mud-fora", style: { opacity: 0.08 } },
      { selector: "node.obsoleto", style: { "background-opacity": 0.5 } },
      { selector: "node.hover", style: { "overlay-opacity": 0.08 } },
      { selector: "edge.destaque", style: { opacity: 1, "z-index": 10 } },
      { selector: "node.viz-saida", style: { "underlay-color": T.est.out, "underlay-opacity": 0.3, "underlay-padding": 7 } },
      { selector: "node.viz-entrada", style: { "underlay-color": T.est.in, "underlay-opacity": 0.3, "underlay-padding": 7 } },
      { selector: "node.busca-hit", style: { "underlay-color": T.est.search, "underlay-opacity": 0.3, "underlay-padding": 8 } },
      { selector: "node.impacto-transitivo", style: { "underlay-color": T.est.impact, "underlay-opacity": 0.25, "underlay-padding": 7 } },
      { selector: "node.impacto-direto", style: { "underlay-color": T.est.impact, "underlay-opacity": 0.45, "underlay-padding": 8 } },
      { selector: "node.caminho", style: { "underlay-color": T.est.path, "underlay-opacity": 0.45, "underlay-padding": 8 } },
      {
        selector: "edge.caminho",
        style: { width: 4, "z-index": 12, opacity: 1, "underlay-color": T.est.path, "underlay-opacity": 0.35, "underlay-padding": 4 },
      },
      { selector: "edge.contramao", style: { "underlay-color": T.st.expired, "underlay-opacity": 0.45, "underlay-padding": 4, "line-style": "dashed" } },
      {
        selector: "node.forcado",
        style: { "outline-width": 1.5, "outline-color": T.violet, "outline-style": "dotted", "outline-offset": 4, "outline-opacity": 0.9 },
      },
      {
        selector: "node.canvas-no",
        style: { "outline-width": 2.5, "outline-color": T.est.canvas, "outline-style": "dashed", "outline-offset": 6, "outline-opacity": 1 },
      },
      { selector: "node.canvas-no.forcado", style: { "outline-style": "dotted" } },
      {
        selector: "node.risco-lente.forcado, node.risco-lente.canvas-no",
        style: { "underlay-color": "data(riskColor)", "underlay-opacity": 0.35, "underlay-padding": 7 },
      },
      {
        selector: "edge:selected",
        style: { "underlay-color": T.est.selection, "underlay-opacity": 0.35, "underlay-padding": 4, label: "data(typeLabel)", opacity: 1 },
      },
      {
        selector: "node:selected",
        style: {
          "outline-color": T.est.selection,
          "outline-width": 2.5,
          "outline-offset": 3,
          "outline-opacity": 1,
          "outline-style": "solid",
          "underlay-color": T.est.selection,
          "underlay-opacity": 0.35,
          "underlay-padding": 11,
        },
      },
      { selector: "node.risco-lente:selected", style: { "underlay-color": "data(riskColor)", "underlay-opacity": 0.4, "underlay-padding": 11 } },
      { selector: ".esmaecido", style: { opacity: 0.18, "text-opacity": 0.18 } },
      { selector: "edge.esmaecido", style: { opacity: 0.06 } },
    ];
    return blocks as unknown as cytoscape.StylesheetJson;
  }

  // -------------------------------------------------------------- dados visuais

  private fill(base: string, strong: boolean) {
    const k = base + (strong ? "d" : "t");
    if (!this.fills.has(k)) this.fills.set(k, mix(this.tokens.sup2, base, strong ? 0.42 : 0.24));
    return this.fills.get(k)!;
  }

  /** Ícone do tipo desenhado no nó, com selo de status, marca de canvas e marca de risco da lente. */
  private icon(type: string, stroke: string, badge: string, canvas: string, risk: string) {
    const k = [type, stroke, badge, canvas, risk].join("|");
    let uri = this.icons.get(k);
    if (!uri) {
      const T = this.tokens;
      const extras = [
        badge ? `<circle cx="39" cy="9" r="6" fill="${badge}" stroke="${T.sup0}" stroke-width="2"/>` : "",
        canvas ? `<rect x="3" y="3" width="10" height="10" rx="2" fill="${canvas}" stroke="${T.sup0}" stroke-width="2"/>` : "",
        risk ? `<path d="M39 33l6 6-6 6-6-6z" fill="${risk}" stroke="${T.sup0}" stroke-width="2"/>` : "",
      ].join("");
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><g transform="translate(12 12)" fill="none" stroke="${stroke}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${iconPaths(typeIcon(type))}</g>${extras}</svg>`;
      uri = `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
      this.icons.set(k, uri);
    }
    return uri;
  }

  private nodeDef(idx: GraphIndex, state: GraphState, id: string, label: string, extra: number, parent?: string): ElementDef {
    const T = this.tokens;
    const n = idx.nodes.get(id)!;
    const h = health(idx, n);
    const lens = lensActive(state.filters.lens) ? state.filters.lens : null;
    const band = lens ? bandOf(idx, n, lens) : null;
    const lensColor = band ? T.get(band.token) : "";
    const accent = lensColor || T.get(typeToken(n.type));
    const byDomain = !lens && state.color === "dominio";
    const base = lensColor || (byDomain ? T.get(domainToken(idx.domains, domainOf(n))) : accent);
    const badge = h.badge === "expired" ? T.st.expired : h.badge ? T.st.suspect : "";
    const risk = band?.risk ? lensColor : "";
    const status = STATUS_CLASS[h.status];
    const data = {
      id,
      title: n.title,
      label: shortLabel(label) + (extra ? ` (+${extra})` : ""),
      shape: TYPE_SHAPE[n.type] ?? "ellipse",
      fill: this.fill(base, byDomain || !!lens),
      img: this.icon(n.type, accent, badge, idx.canvasesOf.has(id) ? T.est.canvas : "", risk),
      border: T.st[h.status],
      borderWidth: 1.5 + (n.cycle.level ?? 0) * 1.3,
      size: 22 + Math.min(idx.degree.get(id) ?? 0, 24) * 1.2,
      borderStyle: h.status === "suspect" ? "dashed" : h.status === "obsolete" ? "dotted" : "solid",
      opacity: h.status === "obsolete" ? 0.45 : 1,
      riskColor: risk || T.sup0,
      degree: idx.degree.get(id) ?? 0,
    };
    const classes = [status, h.high ? "alto-grau" : "", h.critical ? "critico" : "", risk ? "risco-lente" : ""].filter(Boolean).join(" ");
    return {
      group: "nodes",
      kind: "n",
      data,
      classes,
      parent,
      sig: [data.label, data.fill, data.img, data.border, data.borderWidth, data.size, data.borderStyle, classes, this.epoch].join("\u0001"),
    };
  }

  private defs(idx: GraphIndex, view: GraphView, state: GraphState): Map<string, ElementDef> {
    const T = this.tokens;
    const out = new Map<string, ElementDef>();
    for (const v of view.nodes) {
      if (v.kind === "node") {
        out.set(v.id, this.nodeDef(idx, state, v.id, v.label, v.extra, v.parent));
      } else {
        const collapsed = v.kind === "group-collapsed";
        out.set(v.id, {
          group: "nodes",
          kind: collapsed ? "gc" : "g",
          classes: collapsed ? "grupo-colapsado" : "grupo",
          data: { id: v.id, label: collapsed ? shortLabel(v.label, 22) : v.label, title: v.label, group: true, members: v.members, degree: v.members },
          sig: v.label,
        });
      }
    }
    for (const e of view.edges) {
      if (e.edge) {
        const a = e.edge;
        const st = STATUS_CLASS[idx.status.get(a.id) ?? "active"];
        const cat = categoryOf(a.type);
        const data = {
          id: a.id,
          source: a.from,
          target: a.to,
          typeLabel: relationLabel(a.type),
          color: T.get(CATEGORY_TOKEN[cat]),
          arrow: CATEGORY_ARROW[cat],
          width: 0.6 + a.proximity * 1.6,
          widthHi: 1.2 + a.proximity * 2.6,
          prox: a.proximity,
        };
        const classes = st + (e.interGroup ? " inter-grupo" : "");
        out.set(a.id, { group: "edges", kind: "e", data, classes, sig: [data.width, data.color, classes, this.epoch].join("|") });
      } else if (e.aggregated) {
        const g = e.aggregated;
        const w = Math.min(4, Math.log2(1 + g.real.length));
        out.set(g.id, {
          group: "edges",
          kind: "e",
          classes: "agregada",
          data: {
            id: g.id,
            source: g.from,
            target: g.to,
            typeLabel: `${g.real.length}×`,
            aggLabel: `${g.real.length}×`,
            color: T.aggregated,
            arrow: "triangle",
            width: 1 + w,
            widthHi: 1.5 + w,
            prox: 0.5,
          },
          sig: [g.real.length, g.real[0], this.epoch].join("|"),
        });
      }
    }
    return out;
  }

  // -------------------------------------------------------------- sincronização incremental

  private sync(defs: Map<string, ElementDef>) {
    const cy = this.cy;
    const pos = this.positions;
    cy.batch(() => {
      let remove = cy.collection();
      cy.elements().forEach((e) => {
        const d = defs.get(e.id());
        if (!d || (e.isNode() && e.scratch("_kind") !== d.kind)) remove = remove.union(e);
      });
      remove = remove.union(remove.nodes().connectedEdges());
      remove.nodes(":parent").forEach((p) => {
        (p as NodeSingular).children().forEach((c) => {
          if (!remove.contains(c)) (c as NodeSingular).move({ parent: null });
        });
      });
      this.recreated += remove.length;
      cy.remove(remove);
      const existing = new Set(cy.elements().map((e) => e.id()));
      const ordered = [...defs].sort((a, b) => (a[0] < b[0] ? -1 : 1));
      const z = cy.zoom();
      const withIcon = (d: ElementDef) => (d.kind === "n" && ((d.data.size as number) || 24) * z < 14 ? `${d.classes} sem-icone` : d.classes);
      const toAdd = (filter: (d: ElementDef) => boolean) =>
        ordered
          .filter(([id, d]) => !existing.has(id) && filter(d))
          .map(([id, d]) => {
            const o: cytoscape.ElementDefinition = { group: d.group, data: { ...d.data, id } as cytoscape.ElementDataDefinition, classes: withIcon(d) };
            if (d.parent) o.data.parent = d.parent;
            if (d.group === "nodes" && pos.has(id)) o.position = { ...pos.get(id)! };
            return o;
          });
      const mark = (added: Collection) => {
        added.forEach((e) => {
          const d = defs.get(e.id())!;
          e.scratch("_kind", d.kind);
          e.scratch("_sig", d.sig);
        });
        this.recreated += added.length;
      };
      const groups = toAdd((d) => d.kind === "g" || d.kind === "gc");
      if (groups.length) mark(cy.add(groups));
      const nodes = toAdd((d) => d.kind === "n");
      if (nodes.length) mark(cy.add(nodes));
      cy.nodes().forEach((e) => {
        const d = defs.get(e.id());
        if (!d) return;
        const current = e.parent().length ? e.parent().first().id() : null;
        if (d.kind === "n" && current !== (d.parent ?? null)) e.move({ parent: d.parent ?? null });
        if (e.scratch("_sig") !== d.sig) {
          e.data({ ...d.data });
          e.classes(withIcon(d));
          e.scratch("_sig", d.sig);
        }
      });
      const edges = toAdd((d) => d.group === "edges");
      if (edges.length) mark(cy.add(edges));
      cy.edges().forEach((e) => {
        const d = defs.get(e.id());
        if (d && e.scratch("_sig") !== d.sig) {
          e.data({ ...d.data });
          e.classes(d.classes);
          e.scratch("_sig", d.sig);
        }
      });
    });
  }

  // -------------------------------------------------------------- layout

  private radius(n: NodeSingular) {
    return ((n.data("size") as number) || 24) / 2 + 22;
  }

  /** Pós-passe determinístico: distância mínima entre pares próximos (× repInter entre grupos diferentes). */
  private removeOverlap(nodes: Collection, movable: Set<string> | null, gap: number, groupKey?: (id: string) => string, repInter = 1) {
    const list = nodes.toArray().sort((a, b) => (a.id() < b.id() ? -1 : 1)) as NodeSingular[];
    const g = groupKey && repInter > 1 ? new Map(list.map((n) => [n.id(), groupKey(n.id())])) : null;
    const p = new Map(list.map((n) => [n.id(), { ...n.position() }]));
    const r = new Map(list.map((n) => [n.id(), (n.hasClass("grupo-colapsado") ? 28 : this.radius(n)) * gap]));
    const cell = 64 * Math.max(gap, repInter);
    for (let it = 0; it < 120; it++) {
      const grid = new Map<string, string[]>();
      for (const n of list) {
        const q = p.get(n.id())!;
        const k = `${Math.floor(q.x / cell)},${Math.floor(q.y / cell)}`;
        if (!grid.has(k)) grid.set(k, []);
        grid.get(k)!.push(n.id());
      }
      let moved = false;
      for (const n of list) {
        const a = p.get(n.id())!;
        const cx = Math.floor(a.x / cell);
        const cy = Math.floor(a.y / cell);
        for (let gx = cx - 1; gx <= cx + 1; gx++)
          for (let gy = cy - 1; gy <= cy + 1; gy++) {
            for (const oid of grid.get(`${gx},${gy}`) ?? []) {
              if (oid <= n.id()) continue;
              const b = p.get(oid)!;
              const min = (r.get(n.id())! + r.get(oid)!) * (g && g.get(n.id()) !== g.get(oid) ? repInter : 1);
              let dx = b.x - a.x;
              let dy = b.y - a.y;
              let d = Math.hypot(dx, dy);
              if (d >= min) continue;
              const ma = !movable || movable.has(n.id());
              const mb = !movable || movable.has(oid);
              if (!ma && !mb) continue;
              if (d < 0.01) {
                const ang = ((hash32(n.id() + oid) % 360) * Math.PI) / 180;
                dx = Math.cos(ang);
                dy = Math.sin(ang);
                d = 1;
              }
              const push = min - d + 0.5;
              const ux = dx / d;
              const uy = dy / d;
              if (ma && mb) {
                a.x -= (ux * push) / 2;
                a.y -= (uy * push) / 2;
                b.x += (ux * push) / 2;
                b.y += (uy * push) / 2;
              } else if (ma) {
                a.x -= ux * push;
                a.y -= uy * push;
              } else {
                b.x += ux * push;
                b.y += uy * push;
              }
              moved = true;
            }
          }
      }
      if (!moved) break;
    }
    nodes.forEach((n) => {
      if (!movable || movable.has(n.id())) (n as NodeSingular).position(p.get(n.id())!);
    });
  }

  /** Folhas de hubs em anéis ao redor do hub, ordenadas por domínio, tipo e id. */
  private hubRings(view: GraphView, movable?: Set<string>) {
    const idx = this.idx!;
    const order = new Map(idx.domains.map((d, i) => [d, i]));
    const od = (x: string) => {
      const d = idx.nodes.get(x)?.domain;
      return d && order.has(d) ? order.get(d)! : 99;
    };
    for (const [hub, leaves] of view.hubLeaves) {
      const h = this.cy.getElementById(hub);
      if (!h.length) continue;
      const c = (h as NodeSingular).position();
      const sorted = leaves
        .filter((x) => !movable || movable.has(x))
        .sort((a, b) => {
          const ta = idx.nodes.get(a)!.type;
          const tb = idx.nodes.get(b)!.type;
          return od(a) - od(b) || (ta < tb ? -1 : ta > tb ? 1 : a < b ? -1 : 1);
        });
      let i = 0;
      let ring = 0;
      while (i < sorted.length) {
        const rr = 200 + ring * 90;
        const cap = Math.max(6, Math.floor((2 * Math.PI * rr) / SPACE));
        const q = Math.min(cap, sorted.length - i);
        for (let k = 0; k < q; k++) {
          const ang = (2 * Math.PI * k) / q + ring * 0.35;
          const n = this.cy.getElementById(sorted[i + k]);
          if (n.length && !this.pinnedIds.has(n.id())) (n as NodeSingular).position({ x: c.x + rr * Math.cos(ang), y: c.y + rr * Math.sin(ang) });
        }
        i += q;
        ring++;
      }
    }
  }

  /** cose semeado: sementes por setor de domínio, arestas temporárias até o líder do domínio, Math.random determinístico. */
  private seededCose(eles: Collection, box: { x1: number; y1: number; w: number; h: number } | null, seed: number, rep: number) {
    const cy = this.cy;
    const idx = this.idx!;
    const rand = prng(seed);
    const random = prng(seed ^ 0x9e3779b9);
    const nodes = (eles.nodes(":childless").toArray() as NodeSingular[]).sort((a, b) => (a.id() < b.id() ? -1 : 1));
    const slack = 1 + (rep - 1) * 0.45;
    const side = (box ? Math.max(box.w, box.h) : Math.sqrt(nodes.length) * 200) * (!box ? slack : 1);
    const ox = box ? box.x1 : -side / 2;
    const oy = box ? box.y1 : -side / 2;
    const order = new Map(idx.domains.map((d, i) => [d, i]));
    const k = idx.domains.length + 1;
    for (const n of nodes) {
      const node = idx.nodes.get(n.id());
      if (box || !node) {
        n.position({ x: ox + rand() * side, y: oy + rand() * side });
        continue;
      }
      const i = node.domain && order.has(node.domain) ? order.get(node.domain)! : k - 1;
      const ang = (2 * Math.PI * i) / k;
      n.position({ x: Math.cos(ang) * side * 0.32 + (rand() - 0.5) * side * 0.36, y: Math.sin(ang) * side * 0.32 + (rand() - 0.5) * side * 0.36 });
    }
    let temporary = cy.collection();
    if (!box) {
      const leader = new Map<string, string>();
      for (const n of nodes) {
        const node = idx.nodes.get(n.id());
        if (!node?.domain) continue;
        const l = leader.get(node.domain);
        if (!l || (idx.degree.get(n.id()) ?? 0) > (idx.degree.get(l) ?? 0)) leader.set(node.domain, n.id());
      }
      const defs: cytoscape.ElementDefinition[] = [];
      for (const n of nodes) {
        const node = idx.nodes.get(n.id());
        const l = node?.domain ? leader.get(node.domain) : undefined;
        if (l && l !== n.id()) defs.push({ group: "edges", data: { id: `__dom__:${n.id()}`, source: l, target: n.id(), prox: 0.85, width: 0.1, arrow: "none" }, classes: "temporaria" });
      }
      if (defs.length) {
        temporary = cy.add(defs);
        eles = eles.union(temporary);
      }
    }
    const isHub = (e: EdgeSingular) => !e.hasClass("temporaria") && (e.source().degree(false) >= 12 || e.target().degree(false) >= 12);
    const prox = (e: EdgeSingular) => (e.data("prox") == null ? 0.5 : (e.data("prox") as number));
    const original = Math.random;
    Math.random = random;
    try {
      const n = nodes.length;
      cy.layout({
        name: "cose",
        eles,
        animate: false,
        randomize: false,
        fit: false,
        padding: 30,
        numIter: n > 1200 ? 150 : n > 400 ? 400 : 1000,
        nodeRepulsion: (x: NodeSingular) => (45000 + 3000 * Math.min(x.degree(false), 20)) * rep,
        idealEdgeLength: (e: EdgeSingular) => (isHub(e) ? 320 : 110 + (1 - prox(e)) * 200) * slack,
        edgeElasticity: (e: EdgeSingular) => (isHub(e) ? 25 : 40 + prox(e) * 160),
        nodeOverlap: 40 * rep,
        componentSpacing: 160 * rep,
        gravity: 0.25 / rep,
        nestingFactor: 1.2,
        ...(box ? { boundingBox: { x1: box.x1, y1: box.y1, w: box.w, h: box.h } } : {}),
      } as unknown as cytoscape.LayoutOptions).run();
    } finally {
      Math.random = original;
      if (temporary.length) cy.remove(temporary);
    }
  }

  private fullLayout(view: GraphView, state: GraphState) {
    const cy = this.cy;
    const idx = this.idx!;
    const rep = state.rep;
    const slack = 1 + (rep - 1) * 0.45;
    const nodes = cy.nodes(":childless");
    const groupKey = (id: string) => view.groupOf.get(id) ?? idx.nodes.get(id)?.domain ?? NO_DOMAIN;
    if (state.layout === "concentrico") {
      cy.layout({
        name: "concentric",
        eles: cy.elements(),
        animate: false,
        fit: false,
        avoidOverlap: true,
        minNodeSpacing: 14 * rep,
        concentric: (n: NodeSingular) => idx.degree.get(n.id()) ?? 0,
        levelWidth: () => 2,
        startAngle: Math.PI * 1.5,
        spacingFactor: 0.9 * slack,
      } as unknown as cytoscape.LayoutOptions).run();
    } else if (state.layout === "hierarquico") {
      let roots = this.hierRoot && cy.getElementById(this.hierRoot).length ? [this.hierRoot] : null;
      if (!roots) {
        roots = nodes
          .filter((n) => (n as NodeSingular).incomers("edge").length === 0)
          .map((n) => n.id())
          .sort();
        if (!roots.length && nodes.length)
          roots = [(nodes.toArray() as NodeSingular[]).sort((a, b) => b.degree(false) - a.degree(false) || (a.id() < b.id() ? -1 : 1))[0].id()];
      }
      cy.layout({
        name: "breadthfirst",
        eles: cy.elements(),
        directed: true,
        roots: roots.map((r) => `#${CSS.escape(r)}`).join(","),
        animate: false,
        fit: false,
        avoidOverlap: true,
        spacingFactor: 1.15 * slack,
      } as unknown as cytoscape.LayoutOptions).run();
    } else if (state.layout === "dominio") {
      this.layoutByDomain(nodes, rep);
    } else if (state.group !== "nenhum") {
      this.layoutGrouped(nodes, view, state);
      return;
    } else {
      const seed = hash32(`${view.ids.join("|")}|${state.group}|${rep}|${state.repInter}`);
      this.seededCose(cy.elements(), null, seed, rep);
      this.hubRings(view);
    }
    this.removeOverlap(nodes, null, slack, state.repInter > 1 ? groupKey : undefined, state.repInter);
  }

  /** Agrupado + forças: cada grupo vira um bloco compacto (forças locais) e os blocos são empacotados em fileiras. */
  private layoutGrouped(nodes: Collection, view: GraphView, state: GraphState) {
    const cy = this.cy;
    const slack = 1 + (state.rep - 1) * 0.45;
    const byBlock = new Map<string, NodeSingular[]>();
    nodes.forEach((n) => {
      const node = n as NodeSingular;
      const g = node.parent().length ? node.parent().first().id() : node.id();
      if (!byBlock.has(g)) byBlock.set(g, []);
      byBlock.get(g)!.push(node);
    });
    const boxes: { id: string; w: number; h: number }[] = [];
    const blocks: { g: string; col: Collection; x1: number; y1: number }[] = [];
    for (const [g, members] of [...byBlock].sort((a, b) => (a[0] < b[0] ? -1 : 1))) {
      const ids = new Set(members.map((n) => n.id()));
      const inner = view.realEdges.filter((e) => ids.has(e.from) && ids.has(e.to));
      const pos = localForces([...ids], inner, 80 * slack);
      const col = cy.collection(members as unknown as cytoscape.CollectionArgument);
      col.forEach((n) => {
        (n as NodeSingular).position(pos.get(n.id())!);
      });
      if (members.length > 1) this.removeOverlap(col, null, slack);
      let x1 = Infinity;
      let y1 = Infinity;
      let x2 = -Infinity;
      let y2 = -Infinity;
      col.forEach((n) => {
        const node = n as NodeSingular;
        const p = node.position();
        const r = node.hasClass("grupo-colapsado") ? 34 : this.radius(node);
        x1 = Math.min(x1, p.x - r);
        y1 = Math.min(y1, p.y - r);
        x2 = Math.max(x2, p.x + r);
        y2 = Math.max(y2, p.y + r);
      });
      if (view.groups.has(g) && members[0].parent().length) {
        x1 -= 26;
        x2 += 26;
        y1 -= 44;
        y2 += 26;
      }
      boxes.push({ id: g, w: x2 - x1, h: y2 - y1 });
      blocks.push({ g, col, x1, y1 });
    }
    const place = pack(boxes, 70 * state.repInter, cy.width() / Math.max(1, cy.height()) || 1.6);
    for (const b of blocks) {
      const l = place.get(b.g)!;
      const dx = l.x - b.x1;
      const dy = l.y - b.y1;
      b.col.forEach((n) => {
        const p = (n as NodeSingular).position();
        (n as NodeSingular).position({ x: p.x + dx, y: p.y + dy });
      });
    }
  }

  /** Uma célula de grade por domínio (ordem do vocabulário, sem domínio por último), anéis por grau dentro. */
  private layoutByDomain(nodes: Collection, rep: number) {
    const idx = this.idx!;
    const slack = 1 + (rep - 1) * 0.45;
    const order = [...idx.domains, NO_DOMAIN];
    const by = new Map<string, NodeSingular[]>(order.map((d) => [d, []]));
    nodes.forEach((n) => {
      const node = idx.nodes.get(n.id());
      const d = node?.domain && by.has(node.domain) ? node.domain : NO_DOMAIN;
      by.get(d)!.push(n as NodeSingular);
    });
    const cells = order.filter((d) => by.get(d)!.length);
    if (!cells.length) return;
    const cols = Math.max(1, Math.ceil(Math.sqrt(cells.length)));
    const radiusOf = (q: number) => 60 + Math.sqrt(q) * 70;
    const size = (Math.max(...cells.map((d) => radiusOf(by.get(d)!.length))) * 2 + 90) * slack;
    cells.forEach((d, i) => {
      const cx = (i % cols) * size;
      const cy = Math.floor(i / cols) * size;
      const list = by.get(d)!.sort((a, b) => (idx.degree.get(b.id()) ?? 0) - (idx.degree.get(a.id()) ?? 0) || (a.id() < b.id() ? -1 : 1));
      list[0].position({ x: cx, y: cy });
      let at = 1;
      let ring = 1;
      while (at < list.length) {
        const r = ring * 90 * slack;
        const cap = Math.max(6, Math.floor((2 * Math.PI * r) / 80));
        const q = Math.min(cap, list.length - at);
        for (let k = 0; k < q; k++) {
          const a = (2 * Math.PI * k) / q + ring * 0.4;
          list[at + k].position({ x: cx + r * Math.cos(a), y: cy + r * Math.sin(a) });
        }
        at += q;
        ring++;
      }
    });
  }

  private partialLayout(missing: Collection, placed: Collection, view: GraphView, state: GraphState) {
    const rep = state.rep;
    const bb = placed.boundingBox();
    const side = Math.sqrt(missing.length) * 200 * (1 + (rep - 1) * 0.45);
    const box = { x1: bb.x2 + 100, y1: bb.y1, w: side, h: side };
    const eles = missing.union((missing as cytoscape.NodeCollection).connectedEdges().filter((e: EdgeSingular) => missing.contains((e as EdgeSingular).source()) && missing.contains((e as EdgeSingular).target())));
    const movable = new Set(missing.map((n) => n.id()));
    this.seededCose(eles, box, hash32([...movable].sort().join("|")), rep);
    this.hubRings(view, movable);
    this.removeOverlap(this.cy.nodes(":childless"), movable, 1 + (rep - 1) * 0.45);
  }

  /** Nós novos perto dos vizinhos já posicionados (espiral áurea até achar lugar livre). */
  private incremental(missing: Collection, nodes: Collection, view: GraphView) {
    const pos = this.positions;
    const taken = new Map<string, { x: number; y: number; r: number }[]>();
    const reg = (x: number, y: number, r: number) => {
      const k = `${Math.floor(x / 64)},${Math.floor(y / 64)}`;
      if (!taken.has(k)) taken.set(k, []);
      taken.get(k)!.push({ x, y, r });
    };
    const free = (x: number, y: number, r: number) => {
      for (let gx = Math.floor((x - 80) / 64); gx <= Math.floor((x + 80) / 64); gx++)
        for (let gy = Math.floor((y - 80) / 64); gy <= Math.floor((y + 80) / 64); gy++)
          for (const o of taken.get(`${gx},${gy}`) ?? []) if (Math.hypot(o.x - x, o.y - y) < o.r + r) return false;
      return true;
    };
    const missingSet = new Set(missing.map((n) => n.id()));
    nodes.forEach((n) => {
      if (!missingSet.has(n.id()) && pos.has(n.id())) reg(pos.get(n.id())!.x, pos.get(n.id())!.y, this.radius(n as NodeSingular));
    });
    const bb = nodes.filter((n) => !missingSet.has(n.id())).boundingBox();
    const center = { x: (bb.x1 + bb.x2) / 2 || 0, y: (bb.y1 + bb.y2) / 2 || 0 };
    for (const n of (missing.toArray() as NodeSingular[]).sort((a, b) => (a.id() < b.id() ? -1 : 1))) {
      const members = view.groups.get(n.id())?.members;
      const cand = members ?? n.neighborhood("node").map((v) => v.id());
      const ps = cand.filter((id) => pos.has(id)).map((id) => pos.get(id)!);
      const base = ps.length ? { x: ps.reduce((s, q) => s + q.x, 0) / ps.length, y: ps.reduce((s, q) => s + q.y, 0) / ps.length } : center;
      const r = n.hasClass("grupo-colapsado") ? 28 : this.radius(n);
      let p = base;
      for (let k = 0; k < 400; k++) {
        const ang = k * 2.399963;
        const rad = k === 0 ? 0 : 22 * Math.sqrt(k);
        const c = { x: base.x + rad * Math.cos(ang), y: base.y + rad * Math.sin(ang) };
        p = c;
        if (free(c.x, c.y, r)) break;
      }
      n.position(p);
      pos.set(n.id(), { ...p });
      reg(p.x, p.y, r);
    }
  }

  private runLayout(force: boolean, view: GraphView, state: GraphState, growing: boolean): boolean {
    const nodes = this.cy.nodes(":childless");
    if (!nodes.length) return false;
    if (force) {
      this.positions.clear();
      this.pinnedIds.clear();
    }
    const missing = nodes.filter((n) => !this.positions.has(n.id()));
    if (!missing.length) return false;
    const first = missing.length === nodes.length;
    const grouped = state.group !== "nenhum" && state.layout === "forcas";
    if (first) this.fullLayout(view, state);
    else if (!growing && missing.length >= 20 && missing.length > nodes.length * 0.3 && grouped) this.layoutGrouped(nodes, view, state);
    else if (!growing && missing.length >= 20 && missing.length > nodes.length * 0.3) this.partialLayout(missing, nodes.not(missing), view, state);
    else this.incremental(missing, nodes, view);
    nodes.forEach((n) => {
      this.positions.set(n.id(), { ...(n as NodeSingular).position() });
    });
    return first;
  }

  layoutKey(state: GraphState) {
    return (
      `${state.group}|${state.layout}` +
      (state.layout === "hierarquico" ? `|${this.hierRoot ?? ""}` : "") +
      (state.rep !== 1 ? `|rep${state.rep}` : "") +
      (state.repInter !== 1 ? `|repi${state.repInter}` : "")
    );
  }

  /** Sincroniza a visão, posiciona o que faltar e enquadra na primeira vez de cada chave de layout. */
  render(idx: GraphIndex, view: GraphView, state: GraphState, forceLayout = false, progressive = false): RenderResult {
    const cy = this.cy;
    const manyBefore = this.many;
    const growing = progressive && this.idx?.graph.revision === idx.graph.revision
      && this.idx.graph.nodes.length < idx.graph.nodes.length;
    this.idx = idx;
    if (manyBefore !== this.many) this.cy.style(this.style());
    this.view = view;
    if (state.layout === "hierarquico") {
      if (this.hierRoot === null || forceLayout) this.hierRoot = state.sel || "";
    } else this.hierRoot = null;
    const key = this.layoutKey(state);
    const changedKey = this.key !== null && this.key !== key;
    this.key = key;
    if (!this.byKey.has(key)) this.byKey.set(key, new Map());
    this.positions = this.byKey.get(key)!;
    const before = changedKey ? new Map(cy.nodes(":childless").map((n) => [n.id(), { ...(n as NodeSingular).position() }])) : null;
    const recreated = this.recreated;
    this.sync(this.defs(idx, view, state));
    if (changedKey) {
      cy.batch(() =>
        cy.nodes(":childless").forEach((n) => {
          const p = this.positions.get(n.id());
          if (p) (n as NodeSingular).position({ ...p });
        }),
      );
    }
    const first = this.runLayout(forceLayout, view, state, growing && !changedKey);
    if ((first || forceLayout || changedKey || recreated !== this.recreated) && this.curved()) restyle(cy.edges());
    let densest = false;
    if ((first && !this.fitted.has(key)) || (forceLayout && cy.nodes().length)) {
      densest = this.fitAll(!this.fitted.size && this.opts.mobile, false);
      this.fitted.add(key);
    }
    if (before && !this.opts.reducedMotion && cy.nodes().length <= MANY) {
      const target = cy.nodes(":childless").filter((n) => before.has(n.id()));
      const dest = new Map(target.map((n) => [n.id(), { ...(n as NodeSingular).position() }]));
      cy.batch(() =>
        target.forEach((n) => {
          (n as NodeSingular).position(before.get(n.id())!);
        }),
      );
      target.forEach((n) => {
        (n as NodeSingular).animate({ position: dest.get(n.id())! }, { duration: 500, easing: "ease-in-out-cubic" });
      });
    }
    this.viewportChanged();
    this.scheduleLabels();
    return { first, densest };
  }

  // -------------------------------------------------------------- classes de estado

  private diffClass(name: string, ids: Set<string>) {
    const cy = this.cy;
    cy.elements(`.${name}`).forEach((e) => {
      if (!ids.has(e.id())) e.removeClass(name);
    });
    for (const id of ids) {
      const e = cy.getElementById(id);
      if (e.length && !e.hasClass(name)) e.addClass(name);
    }
  }

  /** Aplica as classes de estado por diferença; com `keep`, o resto esmaece. */
  applyClasses(classes: Record<string, Set<string>>, keep: Set<string> | null, selected: string) {
    const cy = this.cy;
    cy.batch(() => {
      for (const [name, ids] of Object.entries(classes)) this.diffClass(name, ids);
      const fade = keep ? cy.elements().filter((e) => !keep.has(e.id()) && !(e.isNode() && (e as NodeSingular).isParent())) : cy.collection();
      cy.elements(".esmaecido").not(fade).removeClass("esmaecido");
      fade.not(".esmaecido").addClass("esmaecido");
      cy.elements(":selected").forEach((e) => {
        if (e.id() !== selected) e.unselect();
      });
      const s = selected ? cy.getElementById(selected) : cy.collection();
      if (s.length && !s.selected()) s.select();
    });
    this.scheduleLabels();
  }

  /** Pulso único no caminho novo, escalonado por salto. */
  pulsePath(edgeIds: string[]) {
    const key = edgeIds.join(">");
    if (key === this.lastPathPulse) return;
    this.lastPathPulse = key;
    if (!edgeIds.length) return;
    edgeIds.forEach((id, i) => this.pulse(this.cy.getElementById(id), 0.75, 450 - 60 * Math.min(edgeIds.length, 4), 60 * i));
  }

  /** Pulso nas conexões do nó em foco (sem mover nós nem zoom). */
  pulseFocus(id: string) {
    const n = this.cy.getElementById(id);
    if (!n.length || !n.isNode()) return;
    this.pulse((n as NodeSingular).connectedEdges(), 0.6, 450, 0);
  }

  private pulse(eles: Collection, peak: number, duration: number, delay: number) {
    if (this.opts.reducedMotion || !eles.length || this.cy.nodes().length > MANY) return;
    window.setTimeout(() => {
      eles.forEach((e) => {
        if (e.removed()) return;
        e.animation({ style: { "underlay-opacity": peak, "underlay-padding": 6 }, duration: duration / 2 } as cytoscape.AnimationOptions)
          .play()
          .promise()
          .then(() => e.animation({ style: { "underlay-opacity": 0, "underlay-padding": 3 }, duration: duration / 2 } as cytoscape.AnimationOptions).play().promise())
          .then(() => e.removeStyle("underlay-opacity underlay-padding"));
      });
    }, delay);
  }

  // -------------------------------------------------------------- rótulos inteligentes (rotulos.js)

  scheduleLabels() {
    clearTimeout(this.labelTimer);
    if (this.labelFrame) return;
    this.labelFrame = requestAnimationFrame(() => {
      this.labelFrame = 0;
      this.updateLabels();
    });
  }

  private updateLabels() {
    const cy = this.cy;
    if (cy.destroyed()) return;
    const z = cy.zoom();
    const ext = cy.extent();
    const pad = 60 / z;
    const inView = (p: Pos) => p.x >= ext.x1 - pad && p.x <= ext.x2 + pad && p.y >= ext.y1 - pad && p.y <= ext.y2 + pad;
    const nodes = cy.nodes(":childless").filter((n) => !n.hasClass("grupo-colapsado"));
    const priority = (n: NodeSingular) =>
      n.selected() ||
      n.hasClass("busca-hit") ||
      n.hasClass("caminho") ||
      n.hasClass("impacto-direto") ||
      n.hasClass("hover") ||
      n.hasClass("canvas-no") ||
      n.hasClass("forcado") ||
      ((n.hasClass("viz-saida") || n.hasClass("viz-entrada")) && z >= 0.5) ||
      (n.hasClass("impacto-transitivo") && z >= 0.7);
    const mobileSmall = this.opts.mobile && z < MOBILE_LEGIBLE_ZOOM;
    const onDemand = z < 0.9;
    const candidates: { n: NodeSingular; pri: boolean }[] = [];
    nodes.forEach((n) => {
      const node = n as NodeSingular;
      if (!inView(node.position())) return;
      const pri = priority(node);
      const deg = (node.data("degree") as number) ?? 0;
      if (mobileSmall ? deg >= 10 || node.selected() : !onDemand || pri || deg >= 10) candidates.push({ n: node, pri });
    });
    candidates.sort((a, b) => Number(b.pri) - Number(a.pri) || ((b.n.data("degree") as number) ?? 0) - ((a.n.data("degree") as number) ?? 0) || (a.n.id() < b.n.id() ? -1 : 1));
    const cell = 64;
    const grid = new Map<string, { x1: number; y1: number; x2: number; y2: number }[]>();
    const shown = new Set<string>();
    for (const { n, pri } of candidates) {
      const p = n.renderedPosition();
      const label = String(n.data("label") ?? "");
      const w = Math.max(20, label.length * 6 * Math.min(z, 1.6));
      const h = 14 * Math.min(z, 1.6);
      const top = p.y + (n.renderedHeight() / 2) + 4 * z;
      const box = { x1: p.x - w / 2, y1: top, x2: p.x + w / 2, y2: top + h };
      const cells: string[] = [];
      for (let gx = Math.floor(box.x1 / cell); gx <= Math.floor(box.x2 / cell); gx++)
        for (let gy = Math.floor(box.y1 / cell); gy <= Math.floor(box.y2 / cell); gy++) cells.push(`${gx},${gy}`);
      const hit = cells.some((c) => (grid.get(c) ?? []).some((o) => o.x1 < box.x2 && o.x2 > box.x1 && o.y1 < box.y2 && o.y2 > box.y1));
      if (hit && !pri) continue;
      shown.add(n.id());
      for (const c of cells) {
        if (!grid.has(c)) grid.set(c, []);
        grid.get(c)!.push(box);
      }
    }
    const edgeLabels = new Set<string>();
    if (z >= 1.6) {
      cy.edges()
        .filter((e) => !e.hasClass("agregada") && inView((e as EdgeSingular).midpoint()))
        .sort((a, b) => ((b.data("prox") as number) ?? 0) - ((a.data("prox") as number) ?? 0))
        .slice(0, 200)
        .forEach((e) => {
          edgeLabels.add(e.id());
        });
    }
    cy.batch(() => {
      nodes.forEach((n) => {
        const node = n as NodeSingular;
        const hide = !shown.has(node.id());
        if (hide !== node.hasClass("sem-rotulo")) node.toggleClass("sem-rotulo", hide);
        const small = ((node.data("size") as number) || 24) * z < 14;
        if (small !== node.hasClass("sem-icone")) node.toggleClass("sem-icone", small);
      });
      cy.edges().forEach((e) => {
        const on = edgeLabels.has(e.id());
        if (on !== e.hasClass("rot-tipo")) e.toggleClass("rot-tipo", on);
      });
    });
  }

  // -------------------------------------------------------------- câmera

  private animateTo(target: Record<string, unknown>, duration = 350) {
    const cy = this.cy;
    cy.stop(true, false);
    if (this.opts.reducedMotion) {
      if (target.fit) {
        const f = target.fit as { eles: Collection; padding: number };
        cy.fit(f.eles, f.padding);
      } else {
        if (target.zoom) cy.zoom(target.zoom as number);
        if (target.center) cy.center((target.center as { eles: Collection }).eles);
        if (target.pan) cy.pan(target.pan as Pos);
      }
      return;
    }
    cy.animate(target as cytoscape.AnimateOptions, { duration, easing: "ease-in-out-cubic" } as cytoscape.AnimationOptions);
  }

  private availableHeight() {
    const cy = this.cy;
    if (!this.opts.mobile) return cy.height();
    const container = cy.container()!;
    const overlay = container.closest(".grafo")?.querySelector(".previa-no") ?? document.querySelector(".folha.metade");
    const height = overlay ? overlay.getBoundingClientRect().top - container.getBoundingClientRect().top : cy.height();
    return Math.min(cy.height(), Math.max(1, height));
  }

  /** A câmera usa só a área descoberta quando a prévia ou os detalhes estão sobre o palco. */
  private mobileFrame(eles: Collection, padding: number | null, zoom = this.cy.zoom()) {
    const cy = this.cy;
    const width = cy.width();
    const height = this.availableHeight();
    const bb = eles.boundingBox();
    if (padding !== null) {
      zoom = Math.min(1.6, (width - 2 * padding) / Math.max(1, bb.w), (height - 2 * padding) / Math.max(1, bb.h));
      zoom = Math.max(cy.minZoom(), Math.min(cy.maxZoom(), zoom));
    }
    return { zoom, pan: { x: (width - (bb.x1 + bb.x2) * zoom) / 2, y: (height - (bb.y1 + bb.y2) * zoom) / 2 } };
  }

  /** Enquadra tudo; no celular, sem deixar ilegível (vai à região mais conectada). Devolve se foi para a região. */
  fitAll(legible = false, animate = true): boolean {
    const cy = this.cy;
    if (!cy.nodes().length) return false;
    cy.stop(true, false);
    if (this.opts.mobile) {
      let frame = this.mobileFrame(cy.elements(), 24);
      const partial = legible && frame.zoom < MOBILE_LEGIBLE_ZOOM;
      if (partial) {
        const hub = cy.nodes(":childless").max((n) => n.degree(false)).ele;
        frame = this.mobileFrame(hub.closedNeighborhood("node:childless"), null, MOBILE_LEGIBLE_ZOOM);
      }
      if (animate) this.animateTo(frame, 300);
      else cy.viewport(frame);
      return partial;
    }
    if (animate) this.animateTo({ fit: { eles: cy.elements(), padding: 40 } }, 300);
    else cy.fit(cy.elements(), 40);
    return false;
  }

  zoomBy(factor: number) {
    const cy = this.cy;
    this.zoomAt({ x: cy.width() / 2, y: this.availableHeight() / 2 }, factor);
  }

  private zoomAt(p: Pos, factor: number) {
    const cy = this.cy;
    cy.stop();
    const level = Math.max(cy.minZoom(), Math.min(cy.maxZoom(), cy.zoom() * factor));
    if (this.opts.reducedMotion) cy.zoom({ level, renderedPosition: p });
    else cy.animate({ zoom: { level, renderedPosition: p } } as unknown as cytoscape.AnimateOptions, { duration: 180 } as cytoscape.AnimationOptions);
  }

  /** Leva a câmera até os elementos (zoom mínimo 1,1 para um nó; `fit` enquadra o conjunto). */
  goTo(ids: string[], opts: { fit?: boolean; zoomMin?: number; padding?: number } = {}) {
    const cy = this.cy;
    let eles = cy.collection();
    for (const id of ids) eles = eles.union(cy.getElementById(id));
    if (!eles.length) return;
    const zoom = Math.max(cy.zoom(), opts.zoomMin ?? 1.1);
    if (this.opts.mobile) this.animateTo(this.mobileFrame(eles, opts.fit ? opts.padding ?? 24 : null, zoom));
    else if (opts.fit) this.animateTo({ fit: { eles, padding: opts.padding ?? 70 } });
    else this.animateTo({ center: { eles }, zoom });
  }

  /** Centraliza a seleção (ou tudo) sem forçar zoom. */
  centerOn(id: string) {
    const cy = this.cy;
    const el = id ? cy.getElementById(id) : cy.collection();
    const eles = el.length ? el : cy.elements();
    if (!eles.length) return;
    this.animateTo(this.opts.mobile ? this.mobileFrame(eles, null) : { center: { eles }, zoom: cy.zoom() });
  }

  /** Centraliza num ponto do modelo sem mudar o zoom (minimapa). */
  centerAt(p: Pos) {
    const cy = this.cy;
    cy.stop(true, false);
    const z = cy.zoom();
    cy.pan({ x: cy.width() / 2 - p.x * z, y: cy.height() / 2 - p.y * z });
  }

  panBy(dx: number, dy: number) {
    this.cy.panBy({ x: dx, y: dy });
  }

  /** Caixa do elemento na tela (relativa ao contêiner), para a barra flutuante. */
  renderedBox(id: string): { x1: number; y1: number; x2: number; y2: number } | null {
    const el = this.cy.getElementById(id);
    if (!el.length) return null;
    return el.renderedBoundingBox({ includeLabels: false, includeOverlays: false });
  }

  /** Vizinho visível mais próximo na direção (setor de ±60°, custo distância × (1 + desvio/45°)). */
  neighborInDirection(id: string, dx: number, dy: number): string | null {
    const cy = this.cy;
    const n = cy.getElementById(id);
    if (!n.length || !n.isNode()) return null;
    const p = (n as NodeSingular).position();
    let best: NodeSingular | null = null;
    let cost = Infinity;
    (n as NodeSingular).neighborhood("node").forEach((v) => {
      const node = v as NodeSingular;
      if (node.isParent()) return;
      const q = node.position();
      const vx = q.x - p.x;
      const vy = q.y - p.y;
      const d = Math.hypot(vx, vy);
      if (d < 0.01) return;
      const dev = (Math.acos(Math.max(-1, Math.min(1, (vx * dx + vy * dy) / d))) * 180) / Math.PI;
      if (dev > 60) return;
      const k = d * (1 + dev / 45);
      if (k < cost || (k === cost && best && node.id() < best.id())) {
        cost = k;
        best = node;
      }
    });
    return best ? (best as NodeSingular).id() : null;
  }

  /** O nó de maior grau dentro da visão (setas sem seleção). */
  mostConnectedInView(): string | null {
    const ext = this.cy.extent();
    const list = (this.cy.nodes(":childless").toArray() as NodeSingular[]).filter((n) => {
      const p = n.position();
      return p.x >= ext.x1 && p.x <= ext.x2 && p.y >= ext.y1 && p.y <= ext.y2;
    });
    list.sort((a, b) => b.degree(false) - a.degree(false) || (a.id() < b.id() ? -1 : 1));
    return list[0]?.id() ?? null;
  }

  has(id: string) {
    return this.cy.getElementById(id).length > 0;
  }

  unpin(id: string) {
    this.pinnedIds.delete(id);
  }

  destroy() {
    cancelAnimationFrame(this.labelFrame);
    cancelAnimationFrame(this.viewportFrame);
    clearTimeout(this.labelTimer);
    clearTimeout(this.hoverTimer);
    this.viewportListeners.clear();
    this.resizeObserver?.disconnect();
    this.cy.destroy();
  }
}

const STATUS_CLASS: Record<string, string> = { active: "ativo", expired: "vencido", suspect: "suspeito", obsolete: "obsoleto" };

function curveDistance(e: EdgeSingular, smooth: boolean): string {
  const a = e.source().position();
  const b = e.target().position();
  const dist = Math.hypot(b.x - a.x, b.y - a.y);
  const base = Math.max(smooth ? 12 : 30, Math.min(smooth ? 48 : 120, dist * (smooth ? 0.07 : 0.18)));
  const parallel = (e.parallelEdges().toArray() as EdgeSingular[]).sort((x, y) => x.id().localeCompare(y.id()));
  const i = Math.max(0, parallel.findIndex((x) => x.id() === e.id()));
  const side = i % 2 ? -1 : 1;
  const dir = e.source().id() <= e.target().id() ? 1 : -1;
  return `${dir * side * (base + Math.floor(i / 2) * (smooth ? 24 : 48))}px`;
}
