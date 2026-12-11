// Diagramas em SVG com layout automático (diagrama.js do viewer): zoom, ajuste, tela cheia, pinça e toque duplo no
// celular, seleção com atenuação do resto, painel do elemento e lista textual. A fonte nunca diminui: o que não cabe
// rola dentro de uma região nomeada. O desenho é um subárvore React estável; seleção, zoom e roteiro mexem no DOM
// de forma imperativa (classes `rt-*`, viewBox), por isso a árvore só é refeita quando o layout muda.
import { Fragment, useContext, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { CanvasCtx } from "../canvas/context";
import { type LabelSize, type LayoutResult, type Pt, layout, placeLabels } from "../canvas/layout";
import type { StepState } from "../canvas/script";
import { T } from "../i18n";
import { useMobile } from "../layers";
import { nodeHref } from "../router";
import { Hl } from "./Highlight";
import { NodeRef } from "./NodeRef";
import { announce } from "./ui";

export interface DNode {
  id: string;
  rotulo: string;
  natureza?: string;
  classe?: string;
  procedencia?: string;
  /** id de nó do grafo */
  no?: string | null;
  selo?: string | null;
  detalhes?: string;
  importancia?: string | null;
  grupo?: string;
  forma?: string | null;
}
export interface DEdge {
  id: string;
  de: string;
  para: string;
  rotulo?: string;
  procedencia?: string;
  classe?: string;
  detalhes?: string;
}
export interface DiagramData {
  id: string;
  titulo?: string;
  direcao?: "LR" | "TB" | string;
  distribuicao?: string;
  nos: DNode[];
  arestas: DEdge[];
  rotuloLista?: string;
}

/** Vista (câmera): retângulo em unidades do layout e tamanho em px no zoom em que foi calculada. */
export interface View {
  x: number;
  y: number;
  w: number;
  h: number;
  largura: number;
  altura: number;
  zoomBase?: number;
  cheia?: boolean;
}

export interface DiagramApi {
  id: string;
  wrap: HTMLElement;
  region: HTMLElement;
  svg: SVGSVGElement | null;
  layout: LayoutResult | null;
  zoom: number;
  view: View | null;
  nodes: Map<string, { g: SVGGElement; n: DNode }>;
  edges: Map<string, { path: SVGPathElement; label: SVGGElement | null; a: DEdge }>;
  select: (id: string | null) => void;
  setZoom: (z: number) => void;
  setView: (v: View | null) => void;
  /** quando o layout muda ou a largura pede recálculo da câmera, o roteiro reaplica o estado */
  reapply?: () => void;
  onResize?: () => void;
  // estado do roteiro
  step: StepState | null;
  block: string;
  speed: number;
  paused: boolean;
  animations: Set<Animation>;
  tween: { finish: () => void } | null;
  /** muda a cada desenho novo (as camadas do roteiro dependem da geometria) */
  drawn: number;
}

const PROC = T.blocks.provenance;
const ROT_MAX = 180;
const ROT_LINE = 15;

let meter: CanvasRenderingContext2D | null = null;
export function measureText(text: string, weight = 500): number {
  if (!meter) meter = document.createElement("canvas").getContext("2d");
  if (!meter) return text.length * 7;
  meter.font = `${weight} 14px ${getComputedStyle(document.body).fontFamily}`;
  return meter.measureText(text).width;
}

/** Quebra o rótulo em até 3 linhas de no máximo `max` px, por palavras; a última leva reticências se faltar espaço. */
function wrapNode(text: string, max: number): string[] {
  const lines: string[] = [];
  let cur = "";
  for (const w of String(text).split(/\s+/)) {
    const t = cur ? `${cur} ${w}` : w;
    if (measureText(t) <= max || !cur) cur = t;
    else {
      lines.push(cur);
      cur = w;
    }
  }
  if (cur) lines.push(cur);
  if (lines.length > 3) {
    lines.length = 3;
    lines[2] = lines[2].replace(/\s*\S*$/, "") + "…";
  }
  return lines;
}

const edgeWidth = (t: string) => measureText(t, 400) * 0.86;
interface EdgeLabel extends LabelSize {
  linhas: string[];
}
function wrapEdge(text: string): EdgeLabel {
  const lines: string[] = [];
  let cur = "";
  for (const w of String(text).split(/\s+/)) {
    const t = cur ? `${cur} ${w}` : w;
    if (edgeWidth(t) <= ROT_MAX || !cur) cur = t;
    else {
      lines.push(cur);
      cur = w;
    }
  }
  if (cur) lines.push(cur);
  if (lines.length > 3) {
    lines.length = 3;
    lines[2] += "…";
  }
  const fit = (l: string) => {
    while (l.length > 1 && edgeWidth(l) > ROT_MAX) l = l.slice(0, -2) + "…";
    return l;
  };
  const ls = lines.map(fit);
  return { linhas: ls, largura: Math.ceil(Math.max(...ls.map(edgeWidth)) + 12), altura: ls.length * ROT_LINE + 5 };
}

interface DrawnNode extends DNode {
  linhas: string[];
  sub: string;
  largura: number;
  altura: number;
}
interface Drawn {
  L: LayoutResult;
  direction: "LR" | "TB";
  nodes: DrawnNode[];
  edges: DEdge[];
  labels: (EdgeLabel | null)[];
  positions: (Pt | null)[];
  edgeText: string[];
  stamp: number;
}

let stamp = 0;
function compute(d: DiagramData, width: number): Drawn {
  const direction = (d.direcao || "LR") === "LR" && width < 640 ? "TB" : ((d.direcao || "LR") as "LR" | "TB");
  const ids = new Set(d.nos.map((n) => n.id));
  const edges = d.arestas.filter((a) => ids.has(a.de) && ids.has(a.para));
  const nodes: DrawnNode[] = d.nos.map((n) => {
    const lines = wrapNode(n.rotulo, 196);
    const sub = [n.natureza, n.procedencia ? PROC[n.procedencia] : null, n.selo].filter(Boolean).join(" · ");
    const w = Math.max(96, Math.min(220, Math.max(...lines.map((l) => measureText(l)), sub ? measureText(sub, 400) * 0.86 : 0) + 28));
    return { ...n, linhas: lines, sub, largura: Math.ceil(w), altura: 20 + lines.length * 18 + (sub ? 16 : 0) };
  });
  const edgeText = edges.map((a) => [a.rotulo, a.procedencia && a.procedencia !== "verificado" ? `(${PROC[a.procedencia]})` : null].filter(Boolean).join(" "));
  const labels = edgeText.map((t) => (t ? wrapEdge(t) : null));
  const hasLabel = labels.some(Boolean);
  const L = layout({
    nos: nodes.map((n) => ({ id: n.id, largura: n.largura, altura: n.altura, grupo: n.grupo })),
    arestas: edges.map((a) => ({ de: a.de, para: a.para })),
    direcao: direction,
    distribuicao: d.distribuicao === "grupos" ? "grupos" : "camadas",
    rotulos: labels,
    espacoCamada: direction === "LR" ? 64 : 56,
    espacoNo: hasLabel ? (direction === "TB" ? 40 : 32) : 24,
  });
  const positions = placeLabels(L, labels, { direcao: direction });
  return { L, direction, nodes, edges, labels, positions, edgeText, stamp: ++stamp };
}

const clamp = (z: number) => Math.max(0.3, Math.min(3, z));

export function Diagram({ data, blockId }: { data: DiagramData; blockId?: string }) {
  const ctx = useContext(CanvasCtx);
  const mobile = useMobile();
  const uid = useId().replace(/:/g, "");
  const wrapRef = useRef<HTMLDivElement>(null);
  const regionRef = useRef<HTMLDivElement>(null);
  const [drawn, setDrawn] = useState<Drawn | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [layer, setLayer] = useState(false);
  const [native, setNative] = useState(false);
  const apiRef = useRef<DiagramApi | null>(null);
  const block = blockId ?? data.id;
  const dataRef = useRef(data);
  dataRef.current = data;
  const mobileRef = useRef(mobile);
  mobileRef.current = mobile;

  if (!apiRef.current) {
    apiRef.current = {
      id: data.id,
      wrap: null as never,
      region: null as never,
      svg: null,
      layout: null,
      zoom: 1,
      view: null,
      nodes: new Map(),
      edges: new Map(),
      select: () => undefined,
      setZoom: () => undefined,
      setView: () => undefined,
      step: null,
      block,
      speed: 1,
      paused: false,
      animations: new Set(),
      tween: null,
      drawn: 0,
    };
  }
  const api = apiRef.current;
  api.block = block;

  const applyView = () => {
    const svg = api.svg;
    const L = api.layout;
    if (!svg || !L) return;
    const v = api.view;
    const f = v ? api.zoom / (v.zoomBase || 1) : api.zoom;
    svg.setAttribute("viewBox", v ? `${v.x} ${v.y} ${v.w} ${v.h}` : `0 0 ${L.largura} ${L.altura}`);
    svg.setAttribute("width", String(Math.round((v ? v.largura : L.largura) * f)));
    svg.setAttribute("height", String(Math.round((v ? v.altura : L.altura) * f)));
  };
  const fitZoom = (inFull?: boolean) => {
    const L = api.layout;
    if (!L) return 1;
    const w = (api.region.clientWidth || api.wrap.clientWidth) - 4;
    const h = inFull ? api.region.clientHeight - 4 : Infinity;
    return Math.max(0.55, Math.min(1, w / L.largura, h / L.altura));
  };
  api.setZoom = (z) => {
    api.zoom = clamp(z);
    applyView();
  };
  api.setView = (v) => {
    api.view = v ? { ...v, zoomBase: v.zoomBase || api.zoom } : null;
    applyView();
  };

  const draw = () => {
    const r = regionRef.current;
    if (!r) return;
    const width = r.clientWidth || wrapRef.current?.clientWidth || 800;
    setDrawn(compute(dataRef.current, width));
  };

  // desenho inicial e redesenho quando a largura cruza o ponto em que o layout vira TB
  useEffect(() => {
    const r = regionRef.current!;
    api.wrap = wrapRef.current!;
    api.region = r;
    let last = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let first = true;
    const ro = new ResizeObserver(() => {
      const w = r.clientWidth;
      if (Math.abs(w - last) < 2) return;
      const crossed = w < 640 !== last < 640;
      last = w;
      clearTimeout(timer);
      if (first || crossed) {
        timer = setTimeout(draw, first ? 0 : 120);
        first = false;
      } else timer = setTimeout(() => api.onResize?.(), 120);
    });
    ro.observe(r);
    return () => {
      clearTimeout(timer);
      ro.disconnect();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // os dados mudaram (revisão nova ao vivo): refaz o layout
  const sig = useMemo(() => JSON.stringify([data.nos, data.arestas, data.direcao, data.distribuicao]), [data]);
  const firstSig = useRef(sig);
  useEffect(() => {
    if (firstSig.current === sig) return;
    firstSig.current = sig;
    draw();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sig]);

  // registro dos elementos desenhados, vista e seleção
  useLayoutEffect(() => {
    if (!drawn) return;
    const svg = regionRef.current!.querySelector<SVGSVGElement>("svg.dg-svg");
    api.svg = svg;
    api.layout = drawn.L;
    api.view = null;
    api.nodes = new Map();
    api.edges = new Map();
    const byId = new Map(drawn.nodes.map((n) => [n.id, n]));
    svg?.querySelectorAll<SVGGElement>("g[data-no]").forEach((g) => api.nodes.set(g.dataset.no!, { g, n: byId.get(g.dataset.no!)! }));
    const edgeById = new Map(drawn.edges.map((a) => [a.id, a]));
    svg?.querySelectorAll<SVGPathElement>("path[data-aresta]").forEach((p) => {
      const id = p.dataset.aresta!;
      api.edges.set(id, { path: p, label: svg.querySelector<SVGGElement>(`g.dg-rotulo[data-aresta="${CSS.escape(id)}"]`), a: edgeById.get(id)! });
    });
    // celular: abre o diagrama inteiro na largura (o que não cabe nem a 50% rola de lado)
    if (!api.drawn && mobileRef.current) api.zoom = fitZoom();
    api.drawn = drawn.stamp;
    applyView();
    if (api.step) api.reapply?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [drawn]);

  api.select = (id) => setSelected((cur) => (id && cur === id ? null : id));
  useEffect(() => {
    if (!selected) return;
    const n = api.nodes.get(selected)?.n;
    if (n) announce(`${n.rotulo}: ${T.reader.diagram.connections(drawn?.edges.filter((a) => a.de === selected || a.para === selected).length ?? 0)}`);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected]);

  // seleção: o resto fica atenuado (classes, sem refazer a árvore)
  useLayoutEffect(() => {
    const linked = new Set<string>(selected ? [selected] : []);
    for (const { path, label, a } of api.edges.values()) {
      const on = !!selected && (a.de === selected || a.para === selected);
      if (on) {
        linked.add(a.de);
        linked.add(a.para);
      }
      path.classList.toggle("conectada", on);
      path.classList.toggle("atenuada", !!selected && !on);
      label?.classList.toggle("atenuada", !!selected && !on);
    }
    for (const [id, { g }] of api.nodes) {
      g.classList.toggle("selecionado", id === selected);
      g.classList.toggle("atenuada", !!selected && !linked.has(id));
      g.setAttribute("aria-pressed", String(id === selected));
    }
  }, [selected, drawn, api]);

  // registro no documento (o roteiro e a exportação encontram o diagrama pelo id do bloco)
  useEffect(() => ctx?.diagrams?.register(block, api), [ctx?.diagrams, block, api]);

  // tela cheia: API do navegador no desktop; no celular, camada própria
  useEffect(() => {
    const on = () => setNative(document.fullscreenElement === wrapRef.current);
    document.addEventListener("fullscreenchange", on);
    return () => document.removeEventListener("fullscreenchange", on);
  }, []);
  const zoomBefore = useRef<number | null>(null);
  useEffect(() => {
    if (!layer) return;
    zoomBefore.current = api.zoom;
    document.documentElement.classList.add("dg-tela-cheia");
    document.dispatchEvent(new CustomEvent("kg-canvas-bars", { detail: { hide: true } }));
    let r2 = 0;
    const r1 = requestAnimationFrame(() => {
      r2 = requestAnimationFrame(() => {
        api.setZoom(fitZoom(true));
        api.region.scrollTo(0, 0);
        wrapRef.current?.querySelector<HTMLButtonElement>("[data-dg=tela]")?.focus();
      });
    });
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setLayer(false);
      }
    };
    document.addEventListener("keydown", esc, true);
    return () => {
      cancelAnimationFrame(r1);
      cancelAnimationFrame(r2);
      document.removeEventListener("keydown", esc, true);
      document.documentElement.classList.remove("dg-tela-cheia");
      document.dispatchEvent(new CustomEvent("kg-canvas-bars", { detail: { hide: false, restore: true } }));
      if (zoomBefore.current != null) api.setZoom(zoomBefore.current);
      zoomBefore.current = null;
      wrapRef.current?.querySelector<HTMLButtonElement>("[data-dg=tela]")?.focus();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [layer]);
  const toggleFull = () => {
    const w = wrapRef.current!;
    if (document.fullscreenElement === w) void document.exitFullscreen();
    else if (layer) setLayer(false);
    else if (w.requestFullscreen && !mobile) w.requestFullscreen().catch(() => setLayer(true));
    else setLayer(true);
  };
  const full = layer || native;

  // pinça amplia em torno dos dedos; toque duplo alterna ajustar/100%
  useEffect(() => {
    const r = regionRef.current!;
    let pinch: { d0: number; z0: number; fx: number; fy: number; mx: number; my: number } | null = null;
    let lastTap = 0;
    const dist = (t: TouchList) => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
    const start = (e: TouchEvent) => {
      if (e.touches.length !== 2 || !api.layout) return;
      const b = r.getBoundingClientRect();
      const mx = (e.touches[0].clientX + e.touches[1].clientX) / 2 - b.left;
      const my = (e.touches[0].clientY + e.touches[1].clientY) / 2 - b.top;
      pinch = { d0: dist(e.touches), z0: api.zoom, fx: (r.scrollLeft + mx) / api.zoom, fy: (r.scrollTop + my) / api.zoom, mx, my };
    };
    const move = (e: TouchEvent) => {
      if (!pinch || e.touches.length !== 2) return;
      e.preventDefault();
      api.setZoom((pinch.z0 * dist(e.touches)) / pinch.d0);
      r.scrollLeft = pinch.fx * api.zoom - pinch.mx;
      r.scrollTop = pinch.fy * api.zoom - pinch.my;
    };
    const end = (e: TouchEvent) => {
      if (pinch) {
        if (e.touches.length < 2) pinch = null;
        lastTap = 0;
        return;
      }
      if (e.touches.length || e.changedTouches.length !== 1) return;
      const now = Date.now();
      if (now - lastTap < 300) {
        lastTap = 0;
        const fit = fitZoom(wrapRef.current?.classList.contains("tela-cheia"));
        api.setZoom(Math.abs(api.zoom - fit) < 0.02 ? 1 : fit);
        announce(Math.abs(api.zoom - 1) < 0.02 ? T.reader.diagram.realSize : T.reader.diagram.fitted);
      } else lastTap = now;
    };
    const cancel = () => (pinch = null);
    r.addEventListener("touchstart", start, { passive: true });
    r.addEventListener("touchmove", move, { passive: false });
    r.addEventListener("touchend", end);
    r.addEventListener("touchcancel", cancel);
    return () => {
      r.removeEventListener("touchstart", start);
      r.removeEventListener("touchmove", move);
      r.removeEventListener("touchend", end);
      r.removeEventListener("touchcancel", cancel);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const markerId = `seta-${uid}`;
  const svg = useMemo(() => {
    if (!drawn) return null;
    const { L, nodes, edges, labels, positions, edgeText } = drawn;
    return (
      <svg
        className="dg-svg"
        data-largura={L.largura}
        data-altura={L.altura}
        viewBox={`0 0 ${L.largura} ${L.altura}`}
        role="group"
        aria-label={T.reader.diagram.svgLabel(data.titulo || T.diagram.label, nodes.length, edges.length)}
        onClick={() => apiRef.current?.select(null)}
      >
        <defs>
          <marker id={markerId} viewBox="0 0 10 10" refX={9} refY={5} markerWidth={7} markerHeight={7} orient="auto-start-reverse">
            <path d="M 0 0 L 10 5 L 0 10 z" className="dg-ponta" />
          </marker>
        </defs>
        {L.faixas.map((f) => (
          <g className="dg-faixa" key={f.grupo}>
            <rect x={f.x} y={f.y} width={f.largura} height={f.altura} rx={8} />
            <text x={f.x + 8} y={f.y + 16} className="dg-faixa-rotulo">
              {f.grupo}
            </text>
          </g>
        ))}
        <g className="dg-arestas">
          {L.arestas.map((r, k) => {
            const a = edges[k];
            return (
              <path
                key={a.id}
                d={r.d}
                className={["dg-aresta", a.classe, a.procedencia ? `proc-${a.procedencia}` : ""].filter(Boolean).join(" ")}
                markerEnd={`url(#${markerId})`}
                data-aresta={a.id}
                data-de={a.de}
                data-para={a.para}
              />
            );
          })}
        </g>
        <g className="dg-nos">
          {nodes.map((n) => {
            const p = L.posicoes[n.id];
            return (
              <g
                key={n.id}
                className={["dg-no", n.classe, n.importancia === "primaria" ? "primario" : "", n.procedencia ? `proc-${n.procedencia}` : ""].filter(Boolean).join(" ")}
                transform={`translate(${p.x} ${p.y})`}
                tabIndex={0}
                role="button"
                data-no={n.id}
                aria-label={`${n.rotulo}${n.sub ? ` (${n.sub})` : ""}`}
                onClick={(e) => {
                  e.stopPropagation();
                  apiRef.current?.select(n.id);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    apiRef.current?.select(n.id);
                  }
                  if (e.key === "Escape") apiRef.current?.select(null);
                }}
              >
                <rect width={n.largura} height={n.altura} rx={n.forma === "pilula" ? n.altura / 2 : 8} className="dg-caixa" />
                {n.linhas.map((l, i) => (
                  <text key={i} x={n.largura / 2} y={22 + i * 18} textAnchor="middle" className="dg-texto">
                    {l}
                  </text>
                ))}
                {n.sub && (
                  <text x={n.largura / 2} y={22 + n.linhas.length * 18} textAnchor="middle" className="dg-sub">
                    {n.sub}
                  </text>
                )}
                <text x={n.largura - 4} y={-5} textAnchor="end" className="dg-estado" />
              </g>
            );
          })}
        </g>
        <g className="dg-rotulos">
          {L.arestas.map((r, k) => {
            const q = labels[k];
            if (!q) return null;
            const a = edges[k];
            const pr = positions[k] ?? r.rotulo;
            const top = -q.altura / 2;
            return (
              <g key={a.id} className="dg-rotulo" data-aresta={a.id} transform={`translate(${pr.x} ${pr.y})`}>
                <title>{edgeText[k]}</title>
                <rect x={-q.largura / 2} y={top} width={q.largura} height={q.altura} rx={4} />
                <text textAnchor="middle">
                  {q.linhas.map((l, i) => (
                    <tspan key={i} x={0} y={top + 14 + i * ROT_LINE}>
                      {l}
                    </tspan>
                  ))}
                </text>
              </g>
            );
          })}
        </g>
      </svg>
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [drawn, markerId]);

  const sel = selected ? api.nodes.get(selected)?.n ?? drawn?.nodes.find((n) => n.id === selected) : undefined;
  const selCount = selected && drawn ? drawn.edges.filter((a) => a.de === selected || a.para === selected).length : 0;
  const labelOf = new Map(data.nos.map((n) => [n.id, n.rotulo]));
  const R = T.reader.diagram;

  return (
    <div ref={wrapRef} className={`diagrama${layer ? " tela-cheia" : ""}`} data-diagrama={block} role={layer ? "dialog" : undefined} aria-modal={layer ? true : undefined} aria-label={layer ? R.fullLabel(data.titulo || T.diagram.label) : undefined}>
      <div className="dg-barra" role="toolbar" aria-label={R.controls}>
        <button type="button" aria-label={R.zoomIn} title={R.zoomIn} onClick={() => api.setZoom(api.zoom * 1.25)}>
          +
        </button>
        <button type="button" aria-label={R.zoomOut} title={R.zoomOut} onClick={() => api.setZoom(api.zoom / 1.25)}>
          −
        </button>
        <button type="button" aria-label={R.fitWidth} title={R.fitWidth} onClick={() => api.setZoom(fitZoom(full))}>
          {R.fit}
        </button>
        <button type="button" className="dg-100" aria-label={R.realSizeLabel} title={R.realSizeLabel} onClick={() => api.setZoom(1)}>
          100%
        </button>
        <button type="button" data-dg="tela" aria-pressed={full} aria-label={layer ? R.closeFull : R.fullscreen} title={layer ? R.closeFull : R.fullscreen} onClick={toggleFull}>
          {layer ? R.close : R.fullscreen}
        </button>
      </div>
      <p className="dg-dica">{R.hint}</p>
      <div ref={regionRef} className="dg-regiao" role="region" tabIndex={0} aria-label={R.regionLabel(data.titulo || T.diagram.label)}>
        {svg}
      </div>
      <p className="dg-info" aria-live="polite">
        {sel && (
          <>
            <strong>{sel.rotulo}</strong> — {R.connections(selCount)}
            {sel.detalhes && <span>. {sel.detalhes}</span>}
            {sel.no && ctx && (
              <span>
                {" "}
                · <a href={nodeHref(ctx.project, ctx.idMap[sel.no] ?? sel.no)}>{R.openInGraph}</a>
              </span>
            )}
          </>
        )}
      </p>
      <details className="dg-lista">
        <summary>{data.rotuloLista || R.list}</summary>
        <ul>
          {data.nos.map((n) => {
            const out = data.arestas.filter((a) => a.de === n.id);
            return (
              <li key={n.id}>
                <strong>
                  <Hl text={n.rotulo} />
                </strong>
                {n.natureza ? ` (${n.natureza})` : ""}
                {n.selo ? ` — ${n.selo}` : ""}
                {n.procedencia && n.procedencia !== "verificado" && (
                  <Fragment>
                    {" — "}
                    <span className={`selo-proc proc-${n.procedencia}`}>{PROC[n.procedencia]}</span>
                  </Fragment>
                )}
                {n.detalhes && (
                  <div>
                    <Hl text={n.detalhes} />
                  </div>
                )}
                {n.no && ctx && <div><NodeRef ctx={ctx} id={n.no} /></div>}
                {out.length > 0 && (
                  <ul>
                    {out.map((a, i) => (
                      <li key={a.id + i}>
                        → {labelOf.get(a.para)}
                        {a.rotulo ? `: ${a.rotulo}` : ""}
                        {a.procedencia && a.procedencia !== "verificado" && (
                          <Fragment>
                            {" — "}
                            <span className={`selo-proc proc-${a.procedencia}`}>{PROC[a.procedencia]}</span>
                          </Fragment>
                        )}
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            );
          })}
        </ul>
      </details>
    </div>
  );
}
