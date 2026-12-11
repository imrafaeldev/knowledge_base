// Aplicação do estado de um passo do roteiro a um diagrama (roteiro.js do viewer). O estado de cada passo vem da função
// pura `stateAtStep` e é aplicado por inteiro; a animação só interpola, a partir do estado anterior, as transições do
// passo atual (transferência, fade, câmera e comentários). Saltos, voltas e movimento reduzido aplicam o estado final.
// Trocar de passo, sair ou redesenhar finaliza as transições pendentes no estado do passo, sem quadros obsoletos.
import { announce } from "../components/ui";
import { type DiagramApi, type View, measureText } from "../components/Diagram";
import { T } from "../i18n";
import { type ScriptTarget, type StepState, diagramVisibility } from "./script";
import { reducedMotion } from "./storage";

const CAMERA_MARGIN = 28;
const MAX_SCALE = 2.5;
const SVG_NS = "http://www.w3.org/2000/svg";

export const NATURE_STATE = T.reader.script.states;

/** Finaliza tudo o que está em curso no diagrama: o que fica na tela é o estado final já aplicado. */
export function finishTransitions(api: DiagramApi) {
  for (const a of api.animations) {
    try {
      a.finish();
    } catch {
      a.cancel();
    }
  }
  api.animations = new Set();
  api.tween?.finish();
}

/** Fade por Web Animations: não altera classes; ao terminar vale o estilo do estado final. */
function fade(api: DiagramApi, target: Element, from: number, to: number, duration: number, done?: () => void) {
  if (!target.animate) {
    done?.();
    return;
  }
  const a = target.animate([{ opacity: from, visibility: "visible" }, { opacity: to, visibility: "visible" }], { duration, easing: "ease-in-out" });
  a.playbackRate = api.speed || 1;
  if (api.paused) a.pause();
  api.animations.add(a);
  a.onfinish = () => {
    api.animations.delete(a);
    done?.();
  };
  a.oncancel = a.onfinish;
}

/** Interpolação de câmera com relógio próprio: respeita pausa e velocidade do player. */
function animateCamera(api: DiagramApi, from: View, to: View, duration: number) {
  const t = { elapsed: 0, last: null as number | null, done: false, raf: 0, finish: () => undefined as void };
  const step = (f: number) => {
    const e = f < 0.5 ? 2 * f * f : 1 - Math.pow(-2 * f + 2, 2) / 2;
    const mix = (k: keyof View) => (from[k] as number) + ((to[k] as number) - (from[k] as number)) * e;
    api.setView({ x: mix("x"), y: mix("y"), w: mix("w"), h: mix("h"), largura: mix("largura"), altura: mix("altura"), zoomBase: to.zoomBase });
  };
  t.finish = () => {
    if (t.done) return;
    t.done = true;
    cancelAnimationFrame(t.raf);
    api.tween = null;
    api.setView(to.cheia ? null : to);
  };
  const frame = (now: number) => {
    if (t.done) return;
    if (t.last != null && !api.paused) t.elapsed += (now - t.last) * (api.speed || 1);
    t.last = now;
    const f = Math.min(1, t.elapsed / duration);
    if (f >= 1 || !api.svg?.isConnected) return t.finish();
    step(f);
    t.raf = requestAnimationFrame(frame);
  };
  api.tween = t;
  step(0);
  t.raf = requestAnimationFrame(frame);
}

// ------------------------------------------------------------------ câmera

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

function targetsBox(api: DiagramApi, targets: ScriptTarget[]): Box | null {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const a of targets) {
    let c: Box | null = null;
    if (a.no != null) {
      const p = api.layout?.posicoes[String(a.no)];
      if (p) c = { x: p.x, y: p.y, w: p.largura, h: p.altura };
    } else {
      const e = api.edges.get(String(a.aresta));
      try {
        const b = e?.path.getBBox();
        if (b && (b.width || b.height)) c = { x: b.x, y: b.y, w: b.width, h: b.height };
      } catch {
        c = null;
      }
    }
    if (!c) continue;
    x0 = Math.min(x0, c.x);
    y0 = Math.min(y0, c.y);
    x1 = Math.max(x1, c.x + c.w);
    y1 = Math.max(y1, c.y + c.h);
  }
  return x0 === Infinity ? null : { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

function fullView(api: DiagramApi): View {
  const L = api.layout!;
  return { x: 0, y: 0, w: L.largura, h: L.altura, largura: L.largura * api.zoom, altura: L.altura * api.zoom, zoomBase: api.zoom, cheia: true };
}

/** Enquadra a caixa na largura visível da região: escala limitada, sem afastar além da visão completa. */
function framedView(api: DiagramApi, box: Box, whole = false): View {
  const L = api.layout!;
  const margin = whole ? 4 : CAMERA_MARGIN;
  const visibleW = Math.max(160, (api.region ? api.region.clientWidth : 800) - 4);
  const maxH = Math.max(220, Math.round((window.innerHeight || 800) * 0.7));
  const bw = box.w + 2 * margin;
  const bh = box.h + 2 * margin;
  const fitAll = Math.min(visibleW / L.largura, maxH / L.altura);
  const s = whole ? Math.min(visibleW / bw, maxH / bh, 1) : Math.max(Math.min(visibleW / bw, maxH / bh, MAX_SCALE), Math.min(fitAll, MAX_SCALE));
  const width = Math.min(visibleW, Math.max(bw, Math.min(L.largura, visibleW / s)) * s);
  const height = Math.min(maxH, bh * s);
  const w = width / s;
  const h = height / s;
  const cx = box.x + box.w / 2;
  const cy = box.y + box.h / 2;
  return { x: cx - w / 2, y: cy - h / 2, w, h, largura: width, altura: height, zoomBase: api.zoom };
}

const currentView = (api: DiagramApi): View => (api.view ? { ...api.view } : fullView(api));

function cameraTarget(api: DiagramApi, block: string, st: StepState | null): View | null {
  const cam = st?.camera.get(block);
  if (!cam) return fullView(api);
  if (cam.tudo) return framedView(api, { x: 0, y: 0, w: api.layout!.largura, h: api.layout!.altura }, true);
  let box = targetsBox(api, cam.alvos ?? []);
  if (!box) return null;
  // comentários vivos no passo do enquadramento e ancorados na região entram no quadro, para não ficarem cortados
  const M = CAMERA_MARGIN;
  for (const p of placeComments(api, (cam.comentarios ?? []).map((c) => ({ c })))) {
    if (p.anchor.x < box.x - M || p.anchor.x > box.x + box.w + M || p.anchor.y < box.y - M || p.anchor.y > box.y + box.h + M) continue;
    const x0 = Math.min(box.x, p.x);
    const y0 = Math.min(box.y, p.y);
    box = { x: x0, y: y0, w: Math.max(box.x + box.w, p.x + p.largura) - x0, h: Math.max(box.y + box.h, p.y + p.altura) - y0 };
  }
  return framedView(api, box);
}

function applyCamera(api: DiagramApi, block: string, st: StepState | null, animate: boolean, target: View | null) {
  if (!target) {
    // sem geometria: mantém a visão anterior e avisa, sem quebrar a leitura
    announce(T.reader.script.noFrame);
    return;
  }
  const dur = st?.animacaoCamera.get(block);
  const from = currentView(api);
  const same = (["x", "y", "w", "h", "largura", "altura"] as const).every((k) => Math.abs(from[k] - target[k]) < 0.5);
  if (animate && dur && !same) animateCamera(api, from, target, dur);
  else api.setView(target.cheia ? null : target);
}

// ------------------------------------------------------------------ comentários

function wrapComment(text: string, max: number): string[] {
  const lines: string[] = [];
  let cur = "";
  for (const p of String(text).split(/\s+/).filter(Boolean)) {
    const t = cur ? `${cur} ${p}` : p;
    if (!cur || measureText(t, 400) * 0.93 <= max) cur = t;
    else {
      lines.push(cur);
      cur = p;
    }
  }
  if (cur) lines.push(cur);
  return lines;
}

function commentAnchor(api: DiagramApi, target: ScriptTarget) {
  if (target.no != null) {
    const p = api.layout?.posicoes[String(target.no)];
    return p ? { x: p.x + p.largura / 2, top: p.y, base: p.y + p.altura, width: p.largura as number | undefined } : null;
  }
  const e = api.edges.get(String(target.aresta));
  if (!e) return null;
  try {
    const m = e.path.getPointAtLength(e.path.getTotalLength() / 2);
    return { x: m.x, top: m.y - 6, base: m.y + 6, width: undefined as number | undefined };
  } catch {
    return null;
  }
}

interface Placed<C> {
  item: C;
  x: number;
  y: number;
  largura: number;
  altura: number;
  lines: string[];
  anchor: { x: number; y: number };
}

/** Posiciona comentários no layout: acima do alvo, abaixo ou ao lado, sem cobrir nós nem outros comentários. */
function placeComments<C extends { c: { id: string; alvo: ScriptTarget; texto: string } }>(api: DiagramApi, list: C[]): (Placed<C> & { c: C["c"] })[] {
  const L = api.layout!;
  const nodes = Object.values(L.posicoes).map((p) => ({ x: p.x, y: p.y, largura: p.largura, altura: p.altura }));
  const placed: { x: number; y: number; largura: number; altura: number }[] = [];
  type R = { x: number; y: number; largura: number; altura: number };
  const overlap = (r: R, o: R, gap: number) => r.x < o.x + o.largura + gap && o.x < r.x + r.largura + gap && r.y < o.y + o.altura + gap && o.y < r.y + r.altura + gap;
  const free = (r: R) => !placed.some((o) => overlap(r, o, 4)) && !nodes.some((o) => overlap(r, o, 2));
  const freeOfComments = (r: R) => !placed.some((o) => overlap(r, o, 4));
  const inside = (r: R) => r.x >= 2 && r.y >= 2 && r.x + r.largura <= L.largura - 2 && r.y + r.altura <= L.altura - 2;
  const out: (Placed<C> & { c: C["c"] })[] = [];
  for (const item of list) {
    const a = commentAnchor(api, item.c.alvo);
    if (!a) continue;
    const lines = wrapComment(item.c.texto, 200);
    const largura = Math.ceil(Math.min(216, Math.max(...lines.map((l) => measureText(l, 400) * 0.93)) + 16));
    const altura = 10 + lines.length * 17;
    const cx = Math.max(2, Math.min(L.largura - largura - 2, a.x - largura / 2));
    const mid = (a.top + a.base) / 2 - altura / 2;
    const half = a.width != null ? a.width / 2 : 6;
    const cands: { x: number; y: number }[] = [];
    for (let k = 0; k < 4; k++) {
      const d = k * (altura + 6);
      cands.push({ x: cx, y: a.top - altura - 10 - d }, { x: cx, y: a.base + 10 + d }, { x: a.x + half + 10 + k * 8, y: mid - k * (altura + 6) }, { x: a.x - half - 10 - largura - k * 8, y: mid - k * (altura + 6) });
    }
    const box = (c: { x: number; y: number }): R => ({ x: c.x, y: c.y, largura, altura });
    const chosen = cands.find((c) => inside(box(c)) && free(box(c))) ?? cands.find((c) => free(box(c))) ?? cands.find((c) => freeOfComments(box(c))) ?? cands[0];
    placed.push({ ...chosen, largura, altura });
    out.push({ ...(item as object), item, c: item.c, x: chosen.x, y: chosen.y, largura, altura, lines, anchor: { x: a.x, y: (a.top + a.base) / 2 } } as Placed<C> & { c: C["c"] });
  }
  return out;
}

/** Comentário em SVG (texto inerte, nunca HTML); o texto acessível fica na lista do player. */
function drawComment(p: { c: { id: string }; x: number; y: number; largura: number; altura: number; lines: string[] }): SVGGElement {
  const g = document.createElementNS(SVG_NS, "g");
  g.setAttribute("class", "rt-comentario");
  g.setAttribute("data-comentario", p.c.id);
  g.setAttribute("aria-hidden", "true");
  g.setAttribute("transform", `translate(${p.x} ${p.y})`);
  const r = document.createElementNS(SVG_NS, "rect");
  r.setAttribute("width", String(p.largura));
  r.setAttribute("height", String(p.altura));
  r.setAttribute("rx", "6");
  g.append(r);
  p.lines.forEach((l, i) => {
    const t = document.createElementNS(SVG_NS, "text");
    t.setAttribute("x", "8");
    t.setAttribute("y", String(18 + i * 17));
    t.textContent = l;
    g.append(t);
  });
  return g;
}

// ------------------------------------------------------------------ aplicação do estado

/** Aplica (ou limpa, com st null) o estado de um passo a um diagrama. `animate` interpola a partir do que está na tela. */
export function applyStep(api: DiagramApi, block: string, st: StepState | null, opts: { animate?: boolean } = {}) {
  const animate = !!opts.animate && !reducedMotion();
  finishTransitions(api);
  api.paused = false; // a pausa congela o passo em curso; um novo estado começa a correr
  api.step = st;
  api.block = block;
  if (!api.svg || !api.nodes.size) return;
  const key = (tipo: string, id: string) => `${block}:${tipo}:${id}`;
  const edges = [...api.edges.values()].map(({ a }) => a);
  const vis = diagramVisibility(st, block, [...api.nodes.keys()], edges);
  const transition = (tipo: string, id: string) => st?.transicoes.get(key(tipo, id)) ?? null;
  const nodeDuration = (id: string) => transition("no", id)?.duracao ?? 0;

  const setHidden = (els: Element[], hidden: boolean, duration: number) => {
    const before = els[0].classList.contains("rt-escondido");
    for (const x of els) {
      x.classList.toggle("rt-escondido", hidden);
      if (hidden) x.setAttribute("aria-hidden", "true");
      else x.removeAttribute("aria-hidden");
    }
    if (animate && duration && before !== hidden) for (const x of els) fade(api, x, hidden ? 1 : 0, hidden ? 0 : 1, duration);
  };

  for (const [id, { g }] of api.nodes) {
    const v = vis.nos.get(id);
    g.classList.toggle("rt-oculto", v === "esmaecido");
    setHidden([g], v === "escondido", nodeDuration(id));
    g.setAttribute("tabindex", v === "escondido" ? "-1" : "0");
    g.classList.toggle("rt-foco", !!st && st.foco.has(key("no", id)));
    const estado = st?.estados.get(key("no", id)) as string | undefined;
    for (const e of Object.keys(NATURE_STATE)) g.classList.toggle(`rt-${e}`, estado === e);
    const label = g.querySelector(".dg-estado");
    if (label) label.textContent = estado ? `● ${NATURE_STATE[estado] ?? estado}` : "";
    g.setAttribute("data-estado", estado || "");
  }
  for (const [id, { path, label, a }] of api.edges) {
    const v = vis.arestas.get(id);
    const transfers = !!st && st.transferencias.some((t) => t.de.bloco === block && t.de.no === a.de && t.para.no === a.para);
    // a aresta acompanha a própria transição ou, se mudou por causa de uma extremidade, a dela
    const t = transition("aresta", id);
    const dur = t ? t.duracao : Math.max(nodeDuration(a.de), nodeDuration(a.para));
    const els = [path, label].filter(Boolean) as Element[];
    setHidden(els, v === "escondido", dur);
    for (const x of els) {
      x.classList.toggle("rt-oculto", v === "esmaecido");
      x.classList.toggle("rt-foco", !!st && st.foco.has(key("aresta", id)));
      x.classList.toggle("rt-transfere", transfers);
    }
  }

  // comentários: os vivos de alvo visível; os que saem neste passo com fade somem animados
  for (const m of api.svg.querySelectorAll(".rt-comentarios")) m.remove();
  const layer = document.createElementNS(SVG_NS, "g");
  layer.setAttribute("class", "rt-comentarios");
  layer.setAttribute("aria-hidden", "true");
  api.svg.append(layer);
  const visible = (c: { alvo: ScriptTarget }) => c.alvo.bloco === block && (c.alvo.no != null ? vis.nos.get(String(c.alvo.no)) : vis.arestas.get(String(c.alvo.aresta))) !== "escondido";
  const items = st
    ? [
        ...[...st.comentarios.values()].filter(visible).map((c) => ({ c, from: 0, to: 1, dur: c.entrada, leaving: false })),
        ...st.comentariosSaindo.filter(visible).map((c) => ({ c, from: 1, to: 0, dur: c.saida ?? 0, leaving: true })),
      ]
    : [];
  for (const p of placeComments(api, items)) {
    const g = drawComment(p);
    layer.append(g);
    if (animate && p.item.dur) fade(api, g, p.item.from, p.item.to, p.item.dur, p.item.leaving ? () => g.remove() : undefined);
    else if (p.item.leaving) g.remove();
  }

  applyCamera(api, block, st, animate, cameraTarget(api, block, st));

  for (const m of api.svg.querySelectorAll(".rt-marcador")) m.remove();
  if (!st) return;
  for (const t of st.transferencias.filter((x) => x.de.bloco === block)) {
    const e = [...api.edges.values()].find(({ a }) => a.de === t.de.no && a.para === t.para.no);
    if (!e) continue;
    const length = e.path.getTotalLength();
    const dot = document.createElementNS(SVG_NS, "circle");
    dot.setAttribute("r", "6");
    dot.setAttribute("class", "rt-marcador");
    api.svg.append(dot);
    const at = (f: number) => {
      const p = e.path.getPointAtLength(length * f);
      dot.setAttribute("cx", String(p.x));
      dot.setAttribute("cy", String(p.y));
    };
    if (reducedMotion() || !length) {
      at(1);
      continue;
    }
    const dur = 900 / (api.speed || 1);
    const start = performance.now();
    const frame = (now: number) => {
      const f = Math.min(1, (now - start) / dur);
      at(f);
      if (f < 1 && dot.isConnected) requestAnimationFrame(frame);
    };
    at(0);
    requestAnimationFrame(frame);
  }
}

/** Pausa ou retoma as transições em curso de um diagrama. */
export function pauseTransitions(api: DiagramApi, paused: boolean) {
  api.paused = paused;
  for (const a of api.animations) {
    if (paused) a.pause();
    else a.play();
  }
}

export function setSpeed(api: DiagramApi, v: number) {
  api.speed = v;
  for (const a of api.animations) {
    if (a.updatePlaybackRate) a.updatePlaybackRate(v);
    else a.playbackRate = v;
  }
}
