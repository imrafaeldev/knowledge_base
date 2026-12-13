import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { VitePWA } from "vite-plugin-pwa";

// `kg serve` listens here; the dev server proxies the API to it.
const api = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env.KG_API ?? "http://127.0.0.1:7420";

export default defineConfig({
  plugins: [
    react(),
    VitePWA({
      // service worker próprio (src/sw.ts): rede primeiro para /api e /live, com a data em que a cópia foi guardada
      strategies: "injectManifest",
      srcDir: "src",
      filename: "sw.ts",
      registerType: "autoUpdate",
      injectRegister: "auto",
      injectManifest: { globPatterns: ["**/*.{js,css,html,svg,png,woff2}"], rollupFormat: "iife" },
      manifest: {
        name: "kg — grafo de conhecimento",
        short_name: "kg",
        description: "O que os agentes sabem dos seus projetos: grafo, canvases, Changes e tarefas.",
        lang: "pt-BR",
        theme_color: "#0f141d",
        background_color: "#0f141d",
        display: "standalone",
        start_url: "/",
        icons: [
          { src: "icon-192.png", sizes: "192x192", type: "image/png" },
          { src: "icon-512.png", sizes: "512x512", type: "image/png" },
          { src: "icon-512.png", sizes: "512x512", type: "image/png", purpose: "maskable" },
        ],
      },
    }),
  ],
  server: { host: true, proxy: { "/api/bootstrap": { target: api, changeOrigin: true }, "/api": api, "/live": api } },
  clearScreen: false,
});
