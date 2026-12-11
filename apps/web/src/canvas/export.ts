// Exportação do canvas aberto (exportar.js do viewer): HTML autocontido, SVG, PNG e Markdown, do documento inteiro, da
// seção atual ou de um bloco, e impressão/PDF. HTML, SVG e PNG partem do documento já renderizado: clonam o conteúdo,
// tiram os controles (índice, Foco, barras de diagrama e roteiro), abrem as seções e abas escondidas, trocam links
// internos por texto e embutem o CSS do app com o tema atual. O HTML continua legível sem JS; o SVG embrulha o mesmo HTML
// num <foreignObject> do tamanho do conteúdo e o PNG rasteriza esse SVG em escala 2. O Markdown vem do kg (rota
// /api/projects/<p>/canvas/<id>.md). O roteiro sai como vídeo WebM (exportar-video.js do viewer): o gravador dirige o
// player (reinicia a cena e toca até o fim) e, a cada quadro, rasteriza o SVG do diagrama num canvas de resolução fixa
// capturado por MediaRecorder; o SVG vai como imagem (sem foreignObject), com os estilos embutidos e o estado animado
// (opacidade, visibilidade) copiado dos valores computados.
import type { CanvasDoc } from "../api";
import { api } from "../api";
import { T } from "../i18n";

export type ExportFormat = "html" | "svg" | "png" | "md";
export type ExportScope = "documento" | "secao" | "bloco";

const MIN_WIDTH = 720;
const MAX_WIDTH = 1120;
const MIN_PART_WIDTH = 480;
const PNG_SCALE = 2;
const PNG_MAX_HEIGHT = 16000;

export const FORMATS: Record<ExportFormat, { ext: string; mime: string }> = {
  html: { ext: "html", mime: "text/html;charset=utf-8" },
  svg: { ext: "svg", mime: "image/svg+xml;charset=utf-8" },
  png: { ext: "png", mime: "image/png" },
  md: { ext: "md", mime: "text/markdown;charset=utf-8" },
};

// ------------------------------------------------------------------ funções puras

export const slug = (t: unknown) =>
  String(t ?? "")
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 60)
    .replace(/-+$/, "");

/** Nome de arquivo seguro: título (ou id) do canvas, mais o título da seção ou do bloco quando houver, e a extensão. */
export function fileName(title: string, format: ExportFormat, part?: string): string {
  return `${[slug(title) || "canvas", slug(part)].filter(Boolean).join("-")}.${FORMATS[format].ext}`;
}

type B = Record<string, any>; // eslint-disable-line @typescript-eslint/no-explicit-any

/** Bloco com o id dado, em qualquer profundidade (seções, abas, sanfonas e grades); undefined se não existir. */
export function findBlock(doc: CanvasDoc | undefined, id: string): B | undefined {
  const search = (list: B[] | undefined): B | undefined => {
    for (const b of list ?? []) {
      if (b.id === id) return b;
      const kids = [b.blocos, ...(b.abas ?? []).map((a: B) => a.blocos), ...(b.tipo === "sanfona" ? (b.itens ?? []).map((i: B) => i.blocos) : [])];
      for (const k of kids) {
        const r = search(k);
        if (r) return r;
      }
    }
    return undefined;
  };
  if (!doc) return undefined;
  return search(doc.blocos as B[]) ?? (doc.secoes ?? []).reduce<B | undefined>((r, s) => r ?? search(s.blocos as B[]), undefined);
}

/** Altura do PNG para um conteúdo de `height` px; erro acionável acima do limite do navegador. */
export function pngHeight(height: number): number {
  const px = Math.ceil(height) * PNG_SCALE;
  if (px > PNG_MAX_HEIGHT) throw new Error(`a imagem teria ${px} px de altura (máximo ${PNG_MAX_HEIGHT}); exporte uma seção por vez`);
  return px;
}

const svgWidth = (current: number, min: number) => Math.round(Math.min(MAX_WIDTH, Math.max(min, Number(current) || 0)));
const esc = (s: unknown) => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

// ------------------------------------------------------------------ snapshot do documento

// controles que não fazem sentido fora do leitor
const REMOVE = [".indice", ".indice-folha", ".foco-nav", ".continuar", ".secao-fim", ".dg-dica", ".dg-info", "[role=toolbar]", ".rt-opcoes", ".bloco-exportar", ".rt-comentarios", ".rt-marcador", ".aviso-ao-vivo", ".legenda-sem", "script", "iframe"].join(", ");
// numa imagem estática, <details> fechado só mostra o resumo: some o que é metadado ou alternativa textual
const REMOVE_STATIC = [".sobre", ".sobre-compacto", ".dg-lista", ".deep-evidencias", ".deep-alegacoes", ".deep-etapas", ".roteiro"].join(", ");
const isStatic = (f: string) => f === "svg" || f === "png";

function retag(x: Element, tag: string) {
  const n = x.ownerDocument.createElement(tag);
  if (x.className) n.className = x.className as string;
  if ((x as HTMLElement).title) n.title = (x as HTMLElement).title;
  n.append(...Array.from(x.childNodes));
  x.replaceWith(n);
}

/** Clona `origin` pronto para viver fora do leitor. */
function prepareClone(origin: HTMLElement, format: ExportFormat): HTMLElement {
  const c = origin.cloneNode(true) as HTMLElement;
  for (const x of c.querySelectorAll(REMOVE)) x.remove();
  if (isStatic(format)) for (const x of c.querySelectorAll(REMOVE_STATIC)) x.remove();
  // tela cheia, seleção e estado do roteiro não vão para o arquivo; o diagrama volta à vista completa
  c.classList.remove("tela-cheia");
  for (const x of c.querySelectorAll<HTMLElement>(".tela-cheia")) x.classList.remove("tela-cheia");
  for (const x of c.querySelectorAll("[class]")) {
    const keep = Array.from(x.classList).filter((k) => !/^rt-/.test(k) && !["selecionado", "atenuada", "conectada"].includes(k));
    if (keep.length !== x.classList.length) x.setAttribute("class", keep.join(" "));
  }
  for (const x of c.querySelectorAll("[data-estado]")) x.removeAttribute("data-estado");
  for (const x of c.querySelectorAll(".dg-estado")) x.textContent = "";
  for (const s of c.querySelectorAll<SVGSVGElement>("svg.dg-svg")) {
    const w = s.dataset.largura;
    const h = s.dataset.altura;
    if (w && h) {
      s.setAttribute("viewBox", `0 0 ${w} ${h}`);
      s.setAttribute("width", w);
      s.setAttribute("height", h);
    }
  }
  // abas: todos os painéis visíveis, cada um com o título da sua aba
  for (const list of c.querySelectorAll("[role=tablist]")) {
    for (const t of list.querySelectorAll("[role=tab]")) {
      const p = c.querySelector<HTMLElement>(`#${CSS.escape(t.getAttribute("aria-controls") || "")}`);
      if (!p) continue;
      p.hidden = false;
      for (const a of ["role", "aria-labelledby", "data-titulo"]) p.removeAttribute(a);
      const h = c.ownerDocument.createElement("h4");
      h.className = "aba-titulo";
      h.textContent = t.textContent;
      p.prepend(h);
    }
    list.remove();
  }
  // Foco mostra uma seção por vez; o arquivo leva o que o escopo pede, aberto
  for (const x of [c, ...Array.from(c.querySelectorAll<HTMLElement>(".secao[hidden], .abertura[hidden]"))]) if (x.matches(".secao, .abertura")) x.hidden = false;
  for (const x of [c, ...Array.from(c.querySelectorAll(".secao.atual"))]) x.classList.remove("atual");
  if (isStatic(format)) for (const d of c.querySelectorAll("details")) d.open = true;
  // links para o grafo, a galeria e outros canvases só funcionam dentro do kg
  for (const a of c.querySelectorAll("a[href]")) {
    if (a.namespaceURI === "http://www.w3.org/1999/xhtml" && !/^(https?:|mailto:)/i.test(a.getAttribute("href") ?? "")) retag(a, "span");
  }
  for (const b of c.querySelectorAll("button")) retag(b, "span");
  for (const x of c.querySelectorAll("[tabindex]")) x.removeAttribute("tabindex");
  for (const x of c.querySelectorAll("[aria-live]")) x.removeAttribute("aria-live");
  return c;
}

/** Todo o CSS de mesma origem do app (com @media e temas), como texto. */
function collectCss(doc: Document): string {
  const parts: string[] = [];
  for (const sheet of Array.from(doc.styleSheets)) {
    let rules: CSSRuleList;
    try {
      rules = sheet.cssRules;
    } catch {
      continue; // folha de outra origem
    }
    parts.push(Array.from(rules, (r) => r.cssText).join("\n"));
  }
  return parts.join("\n");
}

const CSS_EXTRA = `
.aba-titulo { margin: 16px 0 8px; font-size: 15px; }
.exportado-rodape { margin-top: 32px; padding-top: 12px; border-top: 1px solid var(--borda); color: var(--texto-3); font-size: 12px; }
html, body { height: auto !important; overflow: visible !important; }
`;
const CSS_EXTRA_SVG = `
.leitor { padding-bottom: 32px; }
.dg-regiao { overflow: hidden !important; max-height: none !important; }
.dg-svg { max-width: 100%; height: auto; }
`;

// ------------------------------------------------------------------ escopo

export interface ExportEnv {
  doc: CanvasDoc;
  project: string;
  /** elemento `.leitor` do documento aberto */
  root: HTMLElement;
  /** seção atual (escopo "seção atual") */
  section?: string;
  theme: string;
  noHighlights?: boolean;
}

export interface ExportTarget {
  scope: ExportScope;
  section?: string;
  block?: string;
  /** sufixo do nome do arquivo */
  part: string;
}

/** Resolve o escopo pedido. Sem seções, a seção é o documento. */
export function resolveTarget(env: ExportEnv, opts: { scope?: ExportScope; section?: string; block?: string }): ExportTarget {
  const scope = opts.scope ?? "documento";
  const doc = env.doc;
  if (scope === "bloco") {
    const b = findBlock(doc, opts.block ?? "");
    if (!b) throw new Error(`bloco não encontrado: ${opts.block}`);
    return { scope, block: b.id, part: b.titulo || b.id };
  }
  if (scope === "secao" && (doc.secoes ?? []).length) {
    const id = opts.section || env.section;
    const s = doc.secoes!.find((x) => x.id === id) ?? doc.secoes![0];
    return { scope, section: s.id, part: s.titulo ?? "" };
  }
  return { scope: "documento", part: "" };
}

function liveElement(env: ExportEnv, t: ExportTarget): HTMLElement {
  const q = (sel: string) => env.root.querySelector<HTMLElement>(sel);
  if (t.scope === "secao") return q(`[data-secao="${CSS.escape(t.section!)}"]`) ?? env.root;
  if (t.scope === "bloco") return q(`[data-bloco="${CSS.escape(t.block!)}"]`) ?? env.root;
  return env.root;
}

const wait = (ms: number) => new Promise((ok) => setTimeout(ok, ms));
void wait;

function wrapMain(env: ExportEnv, content: HTMLElement, t: ExportTarget): HTMLElement {
  const main = document.createElement("main");
  main.id = "principal";
  main.className = "leitor";
  main.dataset.tema = env.theme;
  if (env.noHighlights) main.classList.add("sem-destaques");
  if (t.scope === "documento" && content === env.root) return content;
  main.append(content);
  return main;
}

function footer(env: ExportEnv): HTMLElement {
  const p = document.createElement("p");
  p.className = "exportado-rodape";
  const when = new Date().toISOString().replace("T", " ").replace(/:\d\d\.\d+Z$/, "Z");
  p.textContent = `Exportado do kg em ${when} · canvas ${env.doc.id} · revisão ${env.doc.revisao}`;
  return p;
}

function buildContent(env: ExportEnv, format: ExportFormat, t: ExportTarget): HTMLElement {
  const live = liveElement(env, t);
  const clone = prepareClone(live, format);
  const main = t.scope === "documento" ? clone : wrapMain(env, clone, t);
  if (t.scope === "documento") {
    main.id = "principal";
    main.dataset.tema = env.theme;
  }
  if (t.scope !== "bloco") main.append(footer(env));
  return main;
}

const targetWidth = (env: ExportEnv, t: ExportTarget) => svgWidth(liveElement(env, t).getBoundingClientRect().width, t.scope === "documento" ? MIN_WIDTH : MIN_PART_WIDTH);

/** HTML autocontido do escopo (string). */
export function buildHtml(env: ExportEnv, format: ExportFormat, t: ExportTarget): string {
  const main = buildContent(env, format, t);
  const css = collectCss(document) + CSS_EXTRA + (isStatic(format) ? CSS_EXTRA_SVG : "");
  const title = env.doc.titulo + (t.part ? ` — ${t.part}` : "");
  return (
    "<!doctype html>\n" +
    `<html lang="pt-BR" data-tema="${esc(env.theme)}">\n<head>\n<meta charset="utf-8">\n` +
    '<meta name="viewport" content="width=device-width, initial-scale=1">\n<meta name="generator" content="kg">\n' +
    `<title>${esc(title)}</title>\n<style>\n${css.replace(/<\/style/gi, "<\\/style")}\n</style>\n</head>\n` +
    `<body${env.noHighlights ? ' class="sem-destaques"' : ""}>\n${main.outerHTML}\n</body>\n</html>\n`
  );
}

/** SVG do escopo: o HTML exportado medido num quadro fora da tela e embrulhado num foreignObject. */
async function buildSvg(env: ExportEnv, t: ExportTarget): Promise<{ text: string; width: number; height: number }> {
  const width = targetWidth(env, t);
  const html = buildHtml(env, "svg", t);
  const frame = document.createElement("iframe");
  frame.setAttribute("aria-hidden", "true");
  frame.tabIndex = -1;
  frame.style.cssText = `position:fixed;left:-20000px;top:0;width:${width}px;height:200px;border:0;visibility:hidden;pointer-events:none`;
  try {
    const loaded = new Promise((ok) => frame.addEventListener("load", ok, { once: true }));
    frame.srcdoc = html;
    document.body.append(frame);
    await loaded;
    await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
    const d = frame.contentDocument!;
    const height = Math.ceil(Math.max(d.documentElement.scrollHeight, d.body.scrollHeight));
    const csBody = d.defaultView!.getComputedStyle(d.body);
    const bg = d.defaultView!.getComputedStyle(d.documentElement).backgroundColor;
    // no SVG não há <html>/<body>: o invólucro carrega o tema e o que o body herdaria
    const w = d.createElement("div");
    w.setAttribute("data-tema", d.documentElement.dataset.tema || "grafite");
    if (d.body.className) w.className = d.body.className;
    w.style.cssText =
      ["font-family", "font-size", "line-height", "color", "-webkit-font-smoothing"].map((p) => `${p}:${csBody.getPropertyValue(p)}`).join(";") +
      `;background:${bg};width:${width}px;min-height:${height}px;margin:0`;
    const style = d.createElement("style");
    style.textContent = Array.from(d.querySelectorAll("style"), (s) => s.textContent).join("\n");
    w.append(style, ...Array.from(d.body.childNodes, (n) => n.cloneNode(true)));
    const body = new XMLSerializer().serializeToString(w);
    const title = esc(env.doc.titulo + (t.part ? ` — ${t.part}` : ""));
    const text =
      `<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" ` +
      `viewBox="0 0 ${width} ${height}" role="img" aria-label="${title}"><title>${title}</title>` +
      `<foreignObject x="0" y="0" width="${width}" height="${height}">${body}</foreignObject></svg>\n`;
    return { text, width, height };
  } finally {
    frame.remove();
  }
}

/** PNG (Blob) do escopo: o SVG rasterizado em escala 2, com o fundo do tema. */
async function buildPng(env: ExportEnv, t: ExportTarget): Promise<Blob> {
  const { text, width, height } = await buildSvg(env, t);
  const h = pngHeight(height);
  const img = new Image();
  img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(text)}`;
  await img.decode();
  const c = document.createElement("canvas");
  c.width = width * PNG_SCALE;
  c.height = h;
  c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
  return new Promise((ok, fail) => {
    try {
      c.toBlob((b) => (b ? ok(b) : fail(new Error("o navegador não gerou o PNG"))), "image/png");
    } catch (e) {
      fail(e);
    }
  });
}

async function buildMarkdown(env: ExportEnv, t: ExportTarget): Promise<string> {
  if (t.scope === "bloco") throw new Error("o Markdown não é gerado por bloco; exporte a seção");
  return api.canvasMarkdown(env.project, env.doc.id!, { section: t.scope === "secao" ? t.section : undefined, base: `${location.origin}/${encodeURIComponent(env.project)}` });
}

export function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

/** Gera e baixa o canvas aberto no formato pedido. Devolve o nome do arquivo. */
export async function exportCanvas(env: ExportEnv, format: ExportFormat, opts: { scope?: ExportScope; section?: string; block?: string }): Promise<string> {
  const t = resolveTarget(env, opts);
  let blob: Blob;
  if (format === "png") blob = await buildPng(env, t);
  else if (format === "md") blob = new Blob([await buildMarkdown(env, t)], { type: FORMATS.md.mime });
  else blob = new Blob([format === "svg" ? (await buildSvg(env, t)).text : buildHtml(env, "html", t)], { type: FORMATS[format].mime });
  const name = fileName(env.doc.titulo || env.doc.id || "canvas", format, t.part);
  download(blob, name);
  return name;
}

// ------------------------------------------------------------------ vídeo (WebM) do roteiro

const V = T.reader.script.video;
const VIDEO_WIDTH = 1280;
const VIDEO_HEIGHT = 720;
const VIDEO_BITRATE = 4000000;
const VIDEO_MIMES = ["video/webm;codecs=vp9", "video/webm;codecs=vp8", "video/webm"];

/** Primeiro tipo WebM que o MediaRecorder aceita; null quando não há suporte. */
export function pickMime(MR: { isTypeSupported?: (t: string) => boolean } | undefined): string | null {
  if (!MR || typeof MR.isTypeSupported !== "function") return null;
  return VIDEO_MIMES.find((m) => MR.isTypeSupported!(m)) ?? null;
}

/** Nome de arquivo seguro derivado do título do canvas e da cena. */
export function videoFileName(title: string, scene: string): string {
  const parts = [slug(title), slug(scene)].filter(Boolean);
  return `${parts.length ? parts.join("-") : "roteiro"}.webm`;
}

/** Ajusta w×h dentro de W×H, centralizado e sem distorção. */
export function fitIn(w: number, h: number, W: number, H: number) {
  if (!(w > 0) || !(h > 0)) return { scale: 1, x: 0, y: 0, width: W, height: H };
  const scale = Math.min(W / w, H / h);
  const width = w * scale;
  const height = h * scale;
  return { scale, x: (W - width) / 2, y: (H - height) / 2, width, height };
}

/** CSS autocontido do diagrama: regras de `.dg-`/`.rt-` com `var(--x)` resolvidas. */
export function diagramCss(rules: { selector: string; body: string }[], resolve: (name: string) => string): string {
  const swap = (body: string) =>
    body.replace(/var\(\s*(--[\w-]+)\s*(?:,\s*([^)]*))?\)/g, (_, name: string, fallback?: string) => resolve(name) || (fallback ?? "").trim() || "inherit");
  return rules
    .filter((r) => /\.(dg|rt)-/.test(r.selector))
    .map((r) => `${r.selector} { ${swap(r.body)} }`)
    .join("\n");
}

function collectRules(): { selector: string; body: string }[] {
  const out: { selector: string; body: string }[] = [];
  const visit = (list: CSSRuleList) => {
    for (const r of Array.from(list)) {
      if (r instanceof CSSStyleRule) out.push({ selector: r.selectorText, body: r.style.cssText });
      else if (r instanceof CSSMediaRule && window.matchMedia(r.conditionText || "all").matches) visit(r.cssRules);
    }
  };
  for (const sheet of Array.from(document.styleSheets)) {
    try {
      visit(sheet.cssRules);
    } catch {
      /* folha de outra origem */
    }
  }
  return out;
}

/** Imagem decodificada do SVG no estado atual: clone com estilo embutido e o estado animado fixado inline. */
async function svgFrame(svg: SVGSVGElement, css: string) {
  const box = svg.getBoundingClientRect();
  const clone = svg.cloneNode(true) as SVGSVGElement;
  const orig = [svg, ...Array.from(svg.querySelectorAll("*"))] as SVGElement[];
  const copy = [clone, ...Array.from(clone.querySelectorAll("*"))] as SVGElement[];
  for (let i = 0; i < orig.length; i++) {
    const cs = getComputedStyle(orig[i]);
    copy[i].style.opacity = cs.opacity;
    copy[i].style.visibility = cs.visibility;
    if (cs.display === "none") copy[i].style.display = "none";
  }
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  clone.setAttribute("width", String(box.width));
  clone.setAttribute("height", String(box.height));
  clone.removeAttribute("class");
  // as regras do app começam em `.leitor`: o conteúdo vai num grupo com essa classe para casarem
  const holder = document.createElementNS("http://www.w3.org/2000/svg", "g");
  holder.setAttribute("class", "leitor");
  holder.style.fontFamily = getComputedStyle(svg).fontFamily; // a imagem não herda a fonte da página
  holder.append(...Array.from(clone.childNodes));
  const style = document.createElementNS("http://www.w3.org/2000/svg", "style");
  style.textContent = css;
  clone.append(style, holder);
  const img = new Image();
  img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(clone))}`;
  await img.decode();
  return { img, width: box.width, height: box.height };
}

/** Suporte do navegador à gravação WebM; `reason` é o motivo mostrado quando não há. */
export function videoSupport(): { ok: true; mime: string } | { ok: false; reason: string } {
  if (typeof MediaRecorder === "undefined") return { ok: false, reason: V.noRecorder };
  if (!HTMLCanvasElement.prototype.captureStream) return { ok: false, reason: V.noCapture };
  const mime = pickMime(MediaRecorder);
  return mime ? { ok: true, mime } : { ok: false, reason: V.noWebm };
}

/** O que o gravador precisa do player: o diagrama da cena e como conduzir e observar a reprodução. */
export interface VideoDriver {
  /** invólucro `.diagrama` e SVG do diagrama onde o roteiro toca */
  wrap: () => HTMLElement | null;
  svg: () => SVGSVGElement | null;
  /** pausa e volta ao primeiro passo da cena atual */
  rewind: () => void;
  play: () => void;
  state: () => { connected: boolean; active: boolean; playing: boolean; branches: boolean };
}
/** Pedidos do usuário durante a gravação: `stop` encerra e baixa o parcial; `cancel` descarta. */
export interface VideoControl {
  stop: boolean;
  cancel: boolean;
}
export interface VideoResult {
  /** null quando a gravação foi cancelada */
  blob: Blob | null;
  branches: boolean;
  stopped: boolean;
}

const nextFrame = () => new Promise<void>((ok) => requestAnimationFrame(() => ok()));

/** Grava a reprodução do roteiro como WebM. Lança Error (mensagem em V.*) quando algo falha; nada é baixado. */
export async function recordVideo(drv: VideoDriver, ctl: VideoControl, mime: string, onStart: () => void): Promise<VideoResult> {
  const wrap = drv.wrap();
  if (!wrap) throw new Error(V.noDiagram);
  const canvas = document.createElement("canvas");
  canvas.width = VIDEO_WIDTH;
  canvas.height = VIDEO_HEIGHT;
  const c2d = canvas.getContext("2d")!;
  const css = diagramCss(collectRules(), (n) => getComputedStyle(wrap).getPropertyValue(n).trim());
  const background = getComputedStyle(wrap).getPropertyValue("--sup-0").trim() || getComputedStyle(document.body).backgroundColor || "#fff";
  const stream = canvas.captureStream(0);
  const track = stream.getVideoTracks()[0] as MediaStreamTrack & { requestFrame?: () => void };
  const chunks: Blob[] = [];
  let recorder: MediaRecorder | null = null;
  let running = false;
  try {
    recorder = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: VIDEO_BITRATE });
    recorder.ondataavailable = (e) => {
      if (e.data && e.data.size) chunks.push(e.data);
    };
    const ended = new Promise<void>((ok) => {
      recorder!.onstop = () => ok();
    });
    let frameError: unknown = null;
    const draw = async () => {
      const svg = drv.svg();
      if (!svg) return;
      const f = await svgFrame(svg, css);
      const d = fitIn(f.width, f.height, VIDEO_WIDTH, VIDEO_HEIGHT);
      c2d.fillStyle = background;
      c2d.fillRect(0, 0, VIDEO_WIDTH, VIDEO_HEIGHT);
      c2d.drawImage(f.img, d.x, d.y, d.width, d.height);
      track.requestFrame?.();
    };

    drv.rewind();
    await nextFrame();
    await nextFrame();
    await draw();
    recorder.start(1000);
    running = true;
    onStart();
    drv.play();
    const loop = (async () => {
      while (running) {
        try {
          await draw();
        } catch (e) {
          frameError = e;
          running = false;
          break;
        }
        await nextFrame();
      }
    })();
    // fim: o player terminou o caminho (pausou sozinho), o usuário pediu parada, saiu do roteiro ou o player sumiu
    await new Promise<void>((ok) => {
      const since = Date.now();
      let seenPlaying = false;
      const iv = setInterval(() => {
        const s = drv.state();
        if (s.playing) seenPlaying = true;
        if (!s.connected || !s.active) ctl.cancel = true;
        const finished = seenPlaying ? !s.playing : Date.now() - since > 3000;
        if (ctl.cancel || ctl.stop || finished || !running) {
          clearInterval(iv);
          ok();
        }
      }, 100);
    });
    const branches = drv.state().branches;
    if (!ctl.cancel && !ctl.stop) await draw().catch(() => undefined);
    running = false;
    await loop;
    if (frameError) throw frameError;
    if (recorder.state !== "inactive") recorder.stop();
    await ended;
    if (ctl.cancel) return { blob: null, branches, stopped: false };
    const blob = new Blob(chunks, { type: mime.split(";")[0] });
    if (!blob.size) throw new Error(V.empty);
    return { blob, branches, stopped: ctl.stop };
  } finally {
    running = false;
    try {
      if (recorder && recorder.state !== "inactive") recorder.stop();
    } catch {
      /* já parado */
    }
    stream.getTracks().forEach((t) => t.stop());
  }
}
