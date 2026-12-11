// Mede o p95 do tempo de quadro durante um pan programático de 2 s (linha de base e escala).
import { HASH_AGORA, servir, abrirNavegador, grafoSintetico } from "./ajuda.mjs";

export async function medirPan(page, ms = 2000) {
  return page.evaluate((dur) => new Promise((ok) => {
    const cy = window.KGViewer.estado.cy;
    const deltas = [];
    let ant = null;
    const t0 = performance.now();
    function passo(t) {
      if (ant != null) deltas.push(t - ant);
      ant = t;
      cy.panBy({ x: 3, y: 1.5 });
      if (t - t0 < dur) requestAnimationFrame(passo);
      else {
        deltas.sort((a, b) => a - b);
        ok({ quadros: deltas.length, p95: deltas[Math.floor(deltas.length * 0.95)] || 0, media: deltas.reduce((s, x) => s + x, 0) / deltas.length });
      }
    }
    requestAnimationFrame(passo);
  }), ms);
}

if (process.argv[1] && process.argv[1].endsWith("medir_pan.mjs")) {
  const browser = await abrirNavegador();
  const srv = await servir(grafoSintetico(3000, 10000));
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const page = await ctx.newPage();
  await page.goto(srv.url + "index.html#" + HASH_AGORA);
  await page.waitForSelector("body[data-pronto='1']", { timeout: 60000 });
  await page.waitForTimeout(300);
  console.log(JSON.stringify(await medirPan(page)));
  await browser.close(); srv.fechar();
}
