// Camadas sobre a tela (folhas móveis, diálogos): uma folha por vez e o botão Voltar do aparelho fechando a de cima.
// Mesmo modelo de movel.js do viewer:
// - enquanto houver camada aberta no celular, uma entrada-sentinela fica no topo do histórico; o Voltar a consome e
//   fecha a camada de cima em vez de sair da tela; fechar pela interface consome a sentinela (history.back);
// - folhas são exclusivas: abrir uma fecha a outra (`openSheet`); diálogos (`useLayer`) empilham por cima.
// Uso: a tela declara `<Sheet id="filters" …>` (components/ui.tsx); a barra inferior ou um botão chamam
// `openSheet("filters", botão)`; `useSheet()` diz qual está aberta. Trocar de tela fecha tudo (Shell).
import { useEffect, useRef, useSyncExternalStore } from "react";
import { liveHref, notifyRoute } from "./router";

export const MOBILE_QUERY = "(max-width: 767px)";
export const isMobile = () => typeof matchMedia === "function" && matchMedia(MOBILE_QUERY).matches;

interface Layer {
  id: string;
  close: () => void;
}

const stack: Layer[] = [];
let sentinel = false;
/** a sentinela ficou numa entrada abaixo da atual: uma navegação foi empilhada com a camada aberta */
let buried = false;
let sentinelLength = 0;
let ignorePop = 0;
let urlOnBack = "";

function pushSentinel() {
  if (!isMobile() || sentinel) return;
  try {
    history.pushState({ kgLayer: 1 }, "", location.href);
    sentinel = true;
    sentinelLength = history.length;
  } catch {
    /* sem histórico */
  }
}

function popSentinel() {
  // adiado: se outra camada abrir em seguida, a mesma sentinela continua valendo
  setTimeout(() => {
    if (!sentinel || stack.length) return;
    sentinel = false;
    if (!(history.state && history.state.kgLayer)) return;
    ignorePop++;
    urlOnBack = location.href;
    history.back();
  }, 0);
}

if (typeof window !== "undefined") {
  window.addEventListener("popstate", () => {
    if (ignorePop > 0) {
      ignorePop--;
      // a entrada de baixo guarda a URL de quando a camada abriu: o estado atual da tela prevalece
      if (urlOnBack && location.href !== urlOnBack) {
        history.replaceState(history.state, "", urlOnBack);
        notifyRoute();
      }
      return;
    }
    // Voltar que desfaz uma navegação empilhada sobre a sentinela (seleção ou filtro com `push`): a camada continua
    // aberta e a sentinela volta a valer, de modo que o próximo Voltar a feche
    if (buried && history.state && history.state.kgLayer) {
      buried = false;
      if (stack.length) {
        sentinel = true;
        sentinelLength = history.length;
      }
      return;
    }
    if (!sentinel) return;
    // trocar o hash também dispara popstate, mas cria uma entrada nova: não é o Voltar
    if (history.length !== sentinelLength || (history.state && history.state.kgLayer)) {
      sentinel = false;
      buried = history.length !== sentinelLength;
      return;
    }
    sentinel = false;
    // a entrada de baixo guarda a URL de quando a camada abriu: o estado atual da tela (seleção, filtros) prevalece
    if (liveHref && location.href !== liveHref) {
      history.replaceState(history.state, "", liveHref);
      notifyRoute();
    }
    stack[stack.length - 1]?.close();
    if (stack.length) pushSentinel();
  });
}

/** Registra uma camada aberta; devolve a função que a remove (sem tocar no histórico quando `fromBack`). */
export function openLayer(id: string, close: () => void): () => void {
  const layer = { id, close };
  stack.push(layer);
  pushSentinel();
  return () => {
    const i = stack.indexOf(layer);
    if (i < 0) return;
    stack.splice(i, 1);
    popSentinel();
  };
}

/** Mantém uma camada registrada enquanto `open` for verdadeiro (diálogos, menus, busca em tela cheia). */
export function useLayer(id: string, open: boolean, close: () => void) {
  const closeRef = useRef(close);
  closeRef.current = close;
  useEffect(() => {
    if (!open) return;
    return openLayer(id, () => closeRef.current());
  }, [id, open]);
}

// ------------------------------------------------------------------ folhas (uma por vez)

export type SheetHeight = "full" | "half";

interface SheetState {
  open: string | null;
  height: SheetHeight;
  /** folhas que a tela atual declarou (a barra inferior só mostra botão para elas) */
  available: string[];
}

let state: SheetState = { open: null, height: "full", available: [] };
/** Passo do Voltar antes de fechar uma folha (movel.js: detalhes em altura cheia com seleção voltam à meia altura). */
const backSteps = new Map<string, (height: SheetHeight) => boolean>();
let opener: HTMLElement | null = null;
let release: (() => void) | null = null;
const listeners = new Set<() => void>();

function set(next: Partial<SheetState>) {
  state = { ...state, ...next };
  listeners.forEach((l) => l());
}

/** Abre a folha `id` (fecha a que estiver aberta); `from` recebe o foco de volta ao fechar. */
export function openSheet(id: string, from?: HTMLElement | null, height: SheetHeight = "full") {
  if (from) opener = from;
  if (state.open === id) {
    if (state.height !== height) set({ height });
    return;
  }
  release?.();
  release = openLayer(`sheet:${id}`, () => {
    if (backSteps.get(id)?.(state.height)) return;
    closeSheet({ fromBack: true });
  });
  set({ open: id, height });
}

export function setSheetHeight(height: SheetHeight) {
  if (state.open && state.height !== height) set({ height });
}

/** Fecha a folha aberta; o foco volta ao botão que a abriu. */
export function closeSheet(opts: { fromBack?: boolean; keepFocus?: boolean } = {}) {
  if (!state.open) return;
  const r = release;
  release = null;
  if (opts.fromBack) {
    // a sentinela já foi consumida pelo Voltar: só tira a camada da pilha
    const i = stack.findIndex((l) => l.id === `sheet:${state.open}`);
    if (i >= 0) stack.splice(i, 1);
  } else {
    r?.();
  }
  set({ open: null, height: "full" });
  if (!opts.keepFocus && opener?.isConnected) opener.focus({ preventScroll: true });
  opener = null;
}

/** Fecha todas as camadas sem mexer no histórico (troca de tela). */
export function resetLayers() {
  release = null;
  stack.splice(0, stack.length);
  sentinel = false;
  buried = false;
  if (state.open) set({ open: null, height: "full" });
}

/** A folha `id` trata o Voltar antes de fechar: `step` devolve true se já resolveu (ex.: reduzir à meia altura). */
export function useSheetBack(id: string, step: (height: SheetHeight) => boolean) {
  const ref = useRef(step);
  ref.current = step;
  useEffect(() => {
    backSteps.set(id, (height) => ref.current(height));
    return () => {
      backSteps.delete(id);
    };
  }, [id]);
}

export function registerSheet(id: string): () => void {
  if (!state.available.includes(id)) set({ available: [...state.available, id] });
  return () => {
    if (state.open === id) closeSheet({ keepFocus: true });
    set({ available: state.available.filter((s) => s !== id) });
  };
}

const subscribe = (cb: () => void) => {
  listeners.add(cb);
  return () => listeners.delete(cb);
};
const snapshot = () => state;

export function useSheet(): SheetState {
  return useSyncExternalStore(subscribe, snapshot, snapshot);
}

// ------------------------------------------------------------------ celular ou desktop

export function useMedia(query: string): boolean {
  return useSyncExternalStore(
    (cb) => {
      const m = matchMedia(query);
      m.addEventListener("change", cb);
      return () => m.removeEventListener("change", cb);
    },
    () => matchMedia(query).matches,
    () => false,
  );
}

export const useMobile = () => useMedia(MOBILE_QUERY);
