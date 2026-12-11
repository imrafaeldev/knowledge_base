// Estado de conexão: o app abre offline com as últimas respostas guardadas pelo service worker (src/sw.ts).
// O service worker marca as respostas servidas do armazenamento com `x-kg-cache` e `x-kg-salvo-em`.
import { useSyncExternalStore } from "react";

export interface ConnectionState {
  /** `navigator.onLine`: o navegador acredita ter rede. */
  online: boolean;
  /** Alguma resposta recente veio do armazenamento local (dados possivelmente antigos). */
  fromCache: boolean;
  /** Quando a resposta mais antiga em uso foi guardada (ISO). */
  savedAt?: string;
}

export const CACHE_HEADER = "x-kg-cache";
export const SAVED_HEADER = "x-kg-salvo-em";

let state: ConnectionState = { online: typeof navigator === "undefined" ? true : navigator.onLine, fromCache: false };
const listeners = new Set<() => void>();

function set(next: ConnectionState) {
  if (next.online === state.online && next.fromCache === state.fromCache && next.savedAt === state.savedAt) return;
  state = next;
  listeners.forEach((l) => l());
}

export const connection = () => state;

/** Chamado a cada resposta da API: registra se ela veio do armazenamento do service worker. */
export function noteResponse(headers: Headers) {
  if (headers.get(CACHE_HEADER)) {
    const saved = headers.get(SAVED_HEADER) ?? undefined;
    const older = state.savedAt && saved && state.savedAt < saved ? state.savedAt : (saved ?? state.savedAt);
    set({ ...state, fromCache: true, savedAt: older });
  } else {
    set({ ...state, fromCache: false, savedAt: undefined });
  }
}

/** Para os testes e para o botão "Atualizar" depois de a conexão voltar. */
export function resetConnection(online = true) {
  set({ online, fromCache: false });
}

if (typeof window !== "undefined") {
  window.addEventListener("online", () => set({ ...state, online: true }));
  window.addEventListener("offline", () => set({ ...state, online: false }));
}

const subscribe = (cb: () => void) => {
  listeners.add(cb);
  return () => listeners.delete(cb);
};

export function useConnection(): ConnectionState {
  return useSyncExternalStore(subscribe, connection, connection);
}

/** Qual aviso mostrar: sem rede, dados guardados com rede de volta, ou nenhum. */
export function connectionNotice(c: ConnectionState): "offline" | "stale" | "" {
  if (!c.online) return "offline";
  return c.fromCache ? "stale" : "";
}
