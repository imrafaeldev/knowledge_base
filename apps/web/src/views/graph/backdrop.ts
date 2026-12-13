// Desenho por quadro fora do React (fundo.js e minimapa.js do viewer): grade técnica e regiões de domínio atrás do
// grafo, e o minimapa. Os dois leem as posições do cytoscape e as cores do tema (via motor) a cada mudança de visão.
import type { NodeSingular } from "cytoscape";
import { domainToken, type GraphEngine } from "./engine";
import type { GraphIndex } from "./model";
import type { LayerId } from "./state";

function fitCanvas(canvas: HTMLCanvasElement): CanvasRenderingContext2D | null {
  const ratio = window.devicePixelRatio || 1;
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  if (!w || !h) return null;
  if (canvas.width !== Math.round(w * ratio) || canvas.height !== Math.round(h * ratio)) {
    canvas.width = Math.round(w * ratio);
    canvas.height = Math.round(h * ratio);
  }
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return ctx;
}

const alpha = (hex: string, a: number) => {
  const m = hex.match(/^#([0-9a-f]{6})/i);
  return m ? `#${m[1]}${Math.round(a * 255).toString(16).padStart(2, "0")}` : hex;
};

/** Grade técnica (acompanha pan e zoom) e regiões de domínio (união de discos em volta dos nós de cada domínio). */
export function drawBackdrop(canvas: HTMLCanvasElement, engine: GraphEngine, idx: GraphIndex | null, layers: LayerId[]) {
  const ctx = fitCanvas(canvas);
  if (!ctx) return;
  const cy = engine.cy;
  const T = engine.colors;
  const z = cy.zoom();
  const pan = cy.pan();
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  if (layers.includes("grade")) {
    let step = 40 * z;
    while (step < 14) step *= 5;
    const ox = pan.x % (step * 5);
    const oy = pan.y % (step * 5);
    for (const strong of [false, true]) {
      ctx.strokeStyle = strong ? T.gridStrong : T.grid;
      ctx.beginPath();
      for (let k = -5; k * step + ox < w + step; k++) {
        if ((k % 5 === 0) !== strong) continue;
        const x = Math.round(k * step + ox) + 0.5;
        ctx.moveTo(x, 0);
        ctx.lineTo(x, h);
      }
      for (let k = -5; k * step + oy < h + step; k++) {
        if ((k % 5 === 0) !== strong) continue;
        const y = Math.round(k * step + oy) + 0.5;
        ctx.moveTo(0, y);
        ctx.lineTo(w, y);
      }
      ctx.stroke();
    }
  }
  if (layers.includes("regioes") && idx) {
    const byDomain = new Map<string, { x: number; y: number }[]>();
    cy.nodes(":childless").forEach((n) => {
      const node = idx.nodes.get(n.id());
      if (!node?.domain) return;
      if (!byDomain.has(node.domain)) byDomain.set(node.domain, []);
      byDomain.get(node.domain)!.push((n as NodeSingular).renderedPosition());
    });
    const r = Math.max(18, 70 * z);
    ctx.font = `600 ${Math.max(11, Math.min(18, 16 * z))}px ${T.font}`;
    ctx.textAlign = "center";
    for (const [d, points] of byDomain) {
      if (points.length < 2) continue;
      const color = T.get(domainToken(idx.domains, d));
      ctx.beginPath();
      for (const p of points) {
        ctx.moveTo(p.x + r, p.y);
        ctx.arc(p.x, p.y, r, 0, Math.PI * 2);
      }
      ctx.fillStyle = alpha(color, 0.08);
      ctx.fill("nonzero");
      let top = Infinity;
      let cx = 0;
      for (const p of points) {
        top = Math.min(top, p.y);
        cx += p.x;
      }
      ctx.fillStyle = alpha(color, 0.7);
      ctx.fillText(idx.domainName(d), cx / points.length, top - r + 14);
    }
  }
}

/** Minimapa: todos os nós como pontos e o retângulo da visão atual. Devolve a transformação para cliques. */
export function drawMinimap(canvas: HTMLCanvasElement, engine: GraphEngine): ((x: number, y: number) => { x: number; y: number }) | null {
  const ctx = fitCanvas(canvas);
  if (!ctx) return null;
  const cy = engine.cy;
  const T = engine.colors;
  const nodes = cy.nodes(":childless");
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  ctx.fillStyle = alpha(T.sup1, 0.92);
  ctx.fillRect(0, 0, w, h);
  if (!nodes.length) return null;
  const bb = nodes.boundingBox();
  const ext = cy.extent();
  const x1 = Math.min(bb.x1, ext.x1);
  const y1 = Math.min(bb.y1, ext.y1);
  const x2 = Math.max(bb.x2, ext.x2);
  const y2 = Math.max(bb.y2, ext.y2);
  const pad = 6;
  const s = Math.min((w - pad * 2) / Math.max(1, x2 - x1), (h - pad * 2) / Math.max(1, y2 - y1));
  const ox = pad + ((w - pad * 2) - (x2 - x1) * s) / 2;
  const oy = pad + ((h - pad * 2) - (y2 - y1) * s) / 2;
  const toMini = (x: number, y: number) => ({ x: ox + (x - x1) * s, y: oy + (y - y1) * s });
  nodes.forEach((n) => {
    const node = n as NodeSingular;
    const p = toMini(node.position().x, node.position().y);
    ctx.fillStyle = node.selected() ? T.est.selection : node.hasClass("esmaecido") ? alpha(T.text3, 0.35) : (node.data("border") as string) || T.text3;
    const r = node.selected() ? 3 : 1.6;
    ctx.beginPath();
    ctx.arc(p.x, p.y, r, 0, Math.PI * 2);
    ctx.fill();
  });
  const a = toMini(ext.x1, ext.y1);
  const b = toMini(ext.x2, ext.y2);
  ctx.strokeStyle = T.est.selection;
  ctx.lineWidth = 1.5;
  ctx.strokeRect(a.x, a.y, b.x - a.x, b.y - a.y);
  ctx.fillStyle = alpha(T.est.selection, 0.08);
  ctx.fillRect(a.x, a.y, b.x - a.x, b.y - a.y);
  return (mx, my) => ({ x: x1 + (mx - ox) / s, y: y1 + (my - oy) / s });
}
