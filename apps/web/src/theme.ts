// Temas: os 8 do viewer, lembrados no navegador e aplicados em todas as telas por variáveis CSS.
//
// - As cores moram só em `themes.css`, um bloco `[data-tema="<id>"]` por tema, com os mesmos tokens do viewer
//   (`--sup-0…3`, `--texto`, `--azul`, `--st-*`, `--tipo-*`, `--dom-*`, `--est-*`…). CSS e componentes usam var(--…).
// - `applyTheme()` grava `data-tema` no <html> (antes da primeira pintura, em main.tsx); `setTheme(id)` troca e lembra.
// - `useTheme()` re-renderiza na troca; o cytoscape não lê variáveis CSS, então quem desenha no canvas chama
//   `palette()` dentro de um efeito que depende de `theme`.
// - Novo tema: acrescente o bloco em themes.css, a entrada em THEMES e o nome em i18n (`T.themes.names`).
import { useSyncExternalStore } from "react";
import { T } from "./i18n";

export interface ThemeInfo {
  id: string;
  scheme: "escuro" | "claro";
}

/** Ordem do seletor (escuros, depois claros), como em temas.js do viewer. */
export const THEMES: ThemeInfo[] = [
  { id: "grafite", scheme: "escuro" },
  { id: "forja", scheme: "escuro" },
  { id: "ultravioleta", scheme: "escuro" },
  { id: "acido", scheme: "escuro" },
  { id: "papel", scheme: "claro" },
  { id: "pergaminho", scheme: "claro" },
  { id: "algodao-doce", scheme: "claro" },
  { id: "maresia", scheme: "claro" },
];
export const DEFAULT_THEME = "grafite";

export const themeName = (id: string) => (T.themes.names[id] ?? T.themes.names[DEFAULT_THEME])[0];
export const themeHint = (id: string) => (T.themes.names[id] ?? T.themes.names[DEFAULT_THEME])[1];

const KEY = "kg.tema";
const known = (id: string | null | undefined) => (id && THEMES.some((t) => t.id === id) ? id : undefined);

/** Tema guardado; valores antigos do app ("claro", "escuro") viram papel e grafite. */
export function storedTheme(): string {
  try {
    const v = localStorage.getItem(KEY);
    if (v === "claro") return "papel";
    if (v === "escuro") return "grafite";
    return known(v) ?? DEFAULT_THEME;
  } catch {
    return DEFAULT_THEME;
  }
}

const listeners = new Set<() => void>();

/** Aplica o tema ao documento (também acerta a cor da barra do navegador). */
export function applyTheme(id: string = storedTheme()): string {
  const theme = known(id) ?? DEFAULT_THEME;
  document.documentElement.dataset.tema = theme;
  const bar = getComputedStyle(document.documentElement).getPropertyValue("--sup-1").trim();
  if (bar) document.querySelector('meta[name="theme-color"]')?.setAttribute("content", bar);
  listeners.forEach((l) => l());
  return theme;
}

export function setTheme(id: string) {
  try {
    localStorage.setItem(KEY, id);
  } catch {
    /* sem armazenamento: vale só nesta sessão */
  }
  applyTheme(id);
}

const subscribe = (cb: () => void) => {
  listeners.add(cb);
  return () => listeners.delete(cb);
};
const snapshot = () => document.documentElement.dataset.tema ?? DEFAULT_THEME;

/** Tema vigente; re-renderiza quem depende dele na troca. */
export function useTheme(): { theme: string; scheme: ThemeInfo["scheme"]; setTheme: (id: string) => void } {
  const theme = useSyncExternalStore(subscribe, snapshot, () => DEFAULT_THEME);
  return { theme, scheme: THEMES.find((t) => t.id === theme)?.scheme ?? "escuro", setTheme };
}

// ------------------------------------------------------------------ tipos de nó: forma e token de cor

/** Tipo da API (inglês) → sufixo do token `--tipo-*` do viewer. */
const TYPE_TOKEN: Record<string, string> = {
  service: "servico",
  module: "modulo",
  file: "arquivo",
  concept: "conceito",
  "business-rule": "regra-negocio",
  flow: "fluxo",
  endpoint: "endpoint",
  event: "evento",
  table: "tabela",
  decision: "decisao",
  research: "pesquisa",
  runbook: "runbook",
};

export const TYPE_SHAPE: Record<string, string> = {
  service: "round-hexagon",
  module: "round-octagon",
  file: "cut-rectangle",
  concept: "ellipse",
  "business-rule": "round-diamond",
  flow: "round-pentagon",
  endpoint: "rhomboid",
  event: "round-triangle",
  table: "barrel",
  decision: "round-tag",
  research: "concave-hexagon",
  runbook: "bottom-round-rectangle",
};

/** Cor do tipo para CSS (`var(--tipo-…)`). */
export const typeColor = (t: string) => `var(--tipo-${TYPE_TOKEN[t] ?? "outro"})`;

/** Cor do domínio para CSS, na ordem do vocabulário do schema (`--dom-1…8`, `--dom-nenhum`). */
export function domainColor(domains: string[], id?: string): string {
  const i = id ? domains.indexOf(id) : -1;
  return i < 0 ? "var(--dom-nenhum)" : `var(--dom-${(i % 8) + 1})`;
}

export const STATUS_VAR: Record<string, string> = {
  active: "var(--st-ativo)",
  expired: "var(--st-vencido)",
  suspect: "var(--st-suspeito)",
  obsolete: "var(--st-obsoleto)",
};

// ------------------------------------------------------------------ cores resolvidas para o cytoscape

export interface Palette {
  surface0: string;
  surface1: string;
  surface2: string;
  surface3: string;
  border: string;
  text1: string;
  text2: string;
  text3: string;
  edge: string;
  selection: string;
  path: string;
  out: string;
  in: string;
  recent: string;
  status: Record<string, string>;
  type: (t: string) => string;
  domain: (domains: string[], id?: string) => string;
}

/** Valor de um token do tema vigente (ex.: `cssToken("--ok")`), para quem desenha fora do CSS. */
export const cssToken = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/** Lê os tokens do tema vigente. Chame de dentro de efeitos que dependem de `useTheme().theme`. */
export function palette(): Palette {
  const cs = getComputedStyle(document.documentElement);
  const v = (name: string) => cs.getPropertyValue(name).trim();
  return {
    surface0: v("--sup-0"),
    surface1: v("--sup-1"),
    surface2: v("--sup-2"),
    surface3: v("--sup-3"),
    border: v("--borda-forte"),
    text1: v("--texto"),
    text2: v("--texto-2"),
    text3: v("--texto-3"),
    edge: v("--aresta"),
    selection: v("--est-selecao"),
    path: v("--est-caminho"),
    out: v("--est-saida"),
    in: v("--est-entrada"),
    recent: v("--st-vencido"),
    status: { active: v("--st-ativo"), expired: v("--st-vencido"), suspect: v("--st-suspeito"), obsolete: v("--st-obsoleto") },
    type: (t) => v(`--tipo-${TYPE_TOKEN[t] ?? "outro"}`),
    domain: (domains, id) => {
      const i = id ? domains.indexOf(id) : -1;
      return v(i < 0 ? "--dom-nenhum" : `--dom-${(i % 8) + 1}`);
    },
  };
}
