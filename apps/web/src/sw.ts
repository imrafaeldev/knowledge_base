// Service worker do kg (estratégia injectManifest do vite-plugin-pwa).
// - Pré-carrega o app (lista injetada em `self.__WB_MANIFEST` no build) e abre offline.
// - API (`/api/…`) e dados do viewer (`/live/…`): rede primeiro, com 4 s de espera; a cópia de cada resposta boa fica
//   guardada com o horário em `x-kg-salvo-em`. Sem rede, devolve a cópia marcada com `x-kg-cache: 1` — é o que o
//   aviso "sem rede / dados guardados em <data>" (offline.ts) lê.
// - O painel de configuração (`/api/estado`, com token) e as rotas de escrita nunca são guardados.
// Os tipos de service worker não estão no `lib` do projeto (DOM); as interfaces mínimas abaixo bastam.

interface ExtendableEvent extends Event {
  waitUntil(p: Promise<unknown>): void;
}
interface FetchEvent extends ExtendableEvent {
  readonly request: Request;
  respondWith(r: Response | Promise<Response>): void;
}
interface WorkerScope {
  __WB_MANIFEST: (string | { url: string; revision: string | null })[];
  registration: { scope: string };
  clients: { claim(): Promise<void> };
  skipWaiting(): Promise<void>;
  addEventListener(type: "install" | "activate", fn: (e: ExtendableEvent) => void): void;
  addEventListener(type: "fetch", fn: (e: FetchEvent) => void): void;
  addEventListener(type: "message", fn: (e: MessageEvent) => void): void;
}

const sw = self as unknown as WorkerScope;
const VERSION = "v2";
const APP_CACHE = `kg-app-${VERSION}`;
const DATA_CACHE = "kg-dados";
const CACHE_HEADER = "x-kg-cache";
const SAVED_HEADER = "x-kg-salvo-em";
const NETWORK_TIMEOUT = 4000;

const base = new URL(sw.registration.scope);
// sem repetições: `cache.addAll` recusa a lista inteira se um endereço aparecer duas vezes
const manifest = [...new Set((self as unknown as WorkerScope).__WB_MANIFEST.map((e) => new URL(typeof e === "string" ? e : e.url, base).href))];
const indexUrl = new URL("index.html", base).href;

sw.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(APP_CACHE)
      .then((cache) => cache.addAll(manifest))
      .then(() => sw.skipWaiting()),
  );
});

sw.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k.startsWith("kg-app-") && k !== APP_CACHE).map((k) => caches.delete(k))))
      .then(() => sw.clients.claim()),
  );
});

sw.addEventListener("message", (event) => {
  if ((event.data as { type?: string } | null)?.type === "SKIP_WAITING") void sw.skipWaiting();
});

/** Rotas cujos dados valem guardar: leitura da API (menos o painel de configuração) e os JSON do viewer. */
function isData(url: URL): boolean {
  if (url.origin !== base.origin) return false;
  if (url.pathname.startsWith("/api/")) return !/^\/api\/(estado|ping|validar|salvar|preview|aplicar|reverter)\b/.test(url.pathname);
  return url.pathname.startsWith("/live/") && url.pathname.endsWith(".json");
}

/** Rede ou `null` se ela não responder a tempo (ou falhar). */
function withTimeout(p: Promise<Response>, ms: number): Promise<Response | null> {
  return Promise.race([p.catch(() => null), new Promise<null>((resolve) => setTimeout(() => resolve(null), ms))]);
}

async function fromCache(request: Request): Promise<Response | undefined> {
  const hit = await caches.match(request, { cacheName: DATA_CACHE } as CacheQueryOptions);
  if (!hit) return undefined;
  const headers = new Headers(hit.headers);
  headers.set(CACHE_HEADER, "1");
  return new Response(hit.body, { status: hit.status, statusText: hit.statusText, headers });
}

async function networkFirst(request: Request): Promise<Response> {
  const network = fetch(request).then(async (response) => {
    // guarda só JSON bom: a resposta do SPA para rota inexistente (text/html) não é dado
    if (response.ok && (response.headers.get("content-type") ?? "").includes("json")) {
      const copy = response.clone();
      const headers = new Headers(copy.headers);
      headers.set(SAVED_HEADER, new Date().toISOString());
      const body = await copy.blob();
      const cache = await caches.open(DATA_CACHE);
      headers.delete("content-encoding");
      headers.delete("content-length");
      await cache.put(request, new Response(body, { status: copy.status, statusText: copy.statusText, headers })).catch(() => {});
    }
    return response;
  });
  const response = await withTimeout(network, NETWORK_TIMEOUT);
  if (response) return response;
  const cached = await fromCache(request);
  if (cached) return cached;
  // sem cópia: espera a rede (que pode ainda responder) ou deixa o erro chegar ao app
  return network;
}

async function appShell(request: Request): Promise<Response> {
  const network = fetch(request);
  const response = await withTimeout(network, NETWORK_TIMEOUT);
  if (response) return response;
  const cached = await caches.match(indexUrl, { cacheName: APP_CACHE } as CacheQueryOptions);
  return cached ?? network;
}

sw.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET") return;
  const url = new URL(request.url);
  // Bootstrap and setup are session-specific and must never be served from cache.
  if (url.pathname.includes("/sync/") || url.pathname.endsWith("/offline")) return;
  if (url.origin === base.origin && (url.pathname === "/api/bootstrap" || url.pathname.startsWith("/api/setup") || url.pathname.startsWith("/api/auth/") || url.pathname === "/setup" || url.searchParams.has("setup-transition"))) return;
  if (request.cache === "no-store" && isData(url)) return;
  if (isData(url)) {
    event.respondWith(networkFirst(request));
    return;
  }
  if (url.origin !== base.origin) return;
  if (request.mode === "navigate" && !url.pathname.startsWith("/api/") && !url.pathname.startsWith("/live/")) {
    event.respondWith(appShell(request));
    return;
  }
  if (manifest.includes(url.href)) {
    event.respondWith(caches.match(request, { cacheName: APP_CACHE, ignoreVary: true } as CacheQueryOptions).then((hit) => hit ?? fetch(request)));
  }
});
