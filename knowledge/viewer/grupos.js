/* Agrupamento semântico e agregação de arestas (design.md D6). Funções puras; só em memória. */
(function (raiz) {
  "use strict";

  function repoPrincipal(no) {
    const cont = new Map();
    for (const f of no.fontes || []) if (f.repo) cont.set(f.repo, (cont.get(f.repo) || 0) + 1);
    if (!cont.size) return "workspace";
    return [...cont].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))[0][0];
  }

  function frequenciaTags(nos) {
    const f = new Map();
    for (const n of nos) for (const t of n.tags || []) f.set(t, (f.get(t) || 0) + 1);
    return f;
  }

  function tagPrincipal(no, freq) {
    const tags = (no.tags || []).slice().sort((a, b) => (freq.get(b) || 0) - (freq.get(a) || 0) || (a < b ? -1 : 1));
    return tags.length ? tags[0] : "sem-tag";
  }

  /** Louvain (movimentação local) determinístico; arestas sem direção, peso = proximidade amortecida por hub. */
  function comunidades(ids, arestas) {
    const ordem = ids.slice().sort();
    const pos = new Map(ordem.map((id, i) => [id, i]));
    const n = ordem.length;
    const grau = new Array(n).fill(0);
    const validas = arestas.filter((a) => a.origem !== a.destino && pos.has(a.origem) && pos.has(a.destino));
    for (const a of validas) { grau[pos.get(a.origem)]++; grau[pos.get(a.destino)]++; }
    const adj = Array.from({ length: n }, () => new Map());
    for (const a of validas) {
      const i = pos.get(a.origem);
      const j = pos.get(a.destino);
      const w = (a.proximidade == null ? 0.5 : a.proximidade + 0.05) / Math.log2(1 + Math.max(grau[i], grau[j]));
      adj[i].set(j, (adj[i].get(j) || 0) + w);
      adj[j].set(i, (adj[j].get(i) || 0) + w);
    }
    const k = adj.map((m) => { let s = 0; for (const w of m.values()) s += w; return s; });
    const m2 = k.reduce((a, b) => a + b, 0);
    const com = Array.from({ length: n }, (_, i) => i);
    const tot = k.slice();
    if (m2 > 0) {
      for (let passada = 0; passada < 30; passada++) {
        let moveu = false;
        for (let i = 0; i < n; i++) {
          if (!adj[i].size) continue;
          const atual = com[i];
          const pesos = new Map();
          for (const [j, w] of adj[i]) pesos.set(com[j], (pesos.get(com[j]) || 0) + w);
          tot[atual] -= k[i];
          let melhor = atual;
          let ganho = (pesos.get(atual) || 0) - (tot[atual] * k[i]) / m2;
          for (const [c, w] of [...pesos].sort((a, b) => a[0] - b[0])) {
            const g = w - (tot[c] * k[i]) / m2;
            if (g > ganho + 1e-12) { ganho = g; melhor = c; }
          }
          tot[melhor] += k[i];
          if (melhor !== atual) { com[i] = melhor; moveu = true; }
        }
        if (!moveu) break;
      }
    }
    const menor = new Map();
    for (let i = 0; i < n; i++) if (!adj[i].size) continue; else if (!menor.has(com[i])) menor.set(com[i], ordem[i]);
    const out = new Map();
    for (let i = 0; i < n; i++) out.set(ordem[i], adj[i].size ? menor.get(com[i]) : "__isolados");
    return out;
  }

  /** Retorna Map id → { chave, rotulo } para o modo (dominio, repo, tipo, tag, comunidade). */
  function atribuirGrupo(modo, ids, ctx) {
    const out = new Map();
    const nos = ctx.nosPorId;
    if (modo === "dominio") {
      // nome vem do vocabulário do schema (ctx.nomeDominio); nós sem domínio ficam em "Sem domínio"
      for (const id of ids) {
        const d = nos.get(id).dominio || "sem-dominio";
        out.set(id, { chave: d, rotulo: ctx.nomeDominio ? ctx.nomeDominio(d) : d });
      }
    } else if (modo === "repo") {
      for (const id of ids) { const r = repoPrincipal(nos.get(id)); out.set(id, { chave: r, rotulo: r }); }
    } else if (modo === "tipo") {
      for (const id of ids) { const t = nos.get(id).tipo; out.set(id, { chave: t, rotulo: t }); }
    } else if (modo === "tag") {
      for (const id of ids) { const t = tagPrincipal(nos.get(id), ctx.freqTags); out.set(id, { chave: t, rotulo: t }); }
    } else if (modo === "comunidade") {
      const com = comunidades(ids, ctx.arestas);
      const grau = new Map();
      for (const a of ctx.arestas) for (const e of [a.origem, a.destino]) grau.set(e, (grau.get(e) || 0) + 1);
      const rep = new Map();
      for (const id of ids.slice().sort()) {
        const c = com.get(id);
        const r = rep.get(c);
        if (!r || (grau.get(id) || 0) > (grau.get(r) || 0)) rep.set(c, id);
      }
      for (const id of ids) {
        const c = com.get(id);
        out.set(id, { chave: c, rotulo: c === "__isolados" ? "Isolados" : "Comunidade · " + nos.get(rep.get(c)).titulo });
      }
    }
    return out;
  }

  /** Agrega arestas reais que cruzam grupos recolhidos; nunca cria relação sem aresta real. */
  function agregar(arestas, grupoDe, colapsados) {
    const reais = [];
    const agg = new Map();
    const alvo = (id) => { const g = grupoDe.get(id); return g && colapsados.has(g) ? g : id; };
    for (const a of arestas) {
      const o = alvo(a.origem);
      const d = alvo(a.destino);
      if (o === a.origem && d === a.destino) { reais.push(a); continue; }
      if (o === d) continue;
      const chave = `__agg__:${o}→${d}`;
      if (!agg.has(chave)) agg.set(chave, { id: chave, origem: o, destino: d, reais: [], tipos: new Set() });
      const e = agg.get(chave);
      e.reais.push(a.id);
      e.tipos.add(a.tipo);
    }
    return { reais, agregadas: [...agg.values()] };
  }

  /**
   * Layout de forças (Fruchterman-Reingold) para os membros de UM grupo, determinístico: semente em espiral
   * ordenada por grau (hub no centro), sem aleatoriedade. A gravidade mantém componentes desconexos juntos,
   * para que o grupo vire um bloco compacto. Retorna Map id → {x, y} centrado na origem.
   */
  function forcasLocais(ids, arestas, opcoes) {
    const o = opcoes || {};
    const ordem = ids.slice().sort();
    const n = ordem.length;
    const out = new Map();
    if (!n) return out;
    if (n === 1) { out.set(ordem[0], { x: 0, y: 0 }); return out; }
    const idx = new Map(ordem.map((id, i) => [id, i]));
    const pares = [];
    const grau = new Array(n).fill(0);
    for (const a of arestas) {
      const i = idx.get(a.origem), j = idx.get(a.destino);
      if (i == null || j == null || i === j) continue;
      pares.push([i, j]); grau[i]++; grau[j]++;
    }
    const k = (o.distancia || 80);
    const porGrau = ordem.map((_, i) => i).sort((a, b) => grau[b] - grau[a] || a - b);
    const x = new Float64Array(n), y = new Float64Array(n);
    porGrau.forEach((i, r) => { const ang = r * 2.399963, rad = k * 0.6 * Math.sqrt(r); x[i] = rad * Math.cos(ang); y[i] = rad * Math.sin(ang); });
    const iter = n > 300 ? 60 : n > 120 ? 150 : 300;
    // equilíbrio da nuvem: n·k²/R ≈ G·R → R ≈ k·√(n/G); G = 2,5 dá R ≈ 0,63·k·√n (bloco compacto)
    const gravidade = o.gravidade == null ? 2.5 : o.gravidade;
    const dx = new Float64Array(n), dy = new Float64Array(n);
    let temp = k * 1.5;
    const esfria = temp / (iter + 1);
    for (let it = 0; it < iter; it++) {
      dx.fill(0); dy.fill(0);
      for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) {
        let ex = x[i] - x[j], ey = y[i] - y[j];
        let d2 = ex * ex + ey * ey;
        if (d2 < 0.01) { ex = 0.1 * ((i * 7 + j) % 5 - 2) || 0.1; ey = 0.1; d2 = ex * ex + ey * ey; }
        const f = (k * k) / d2;
        dx[i] += ex * f; dy[i] += ey * f; dx[j] -= ex * f; dy[j] -= ey * f;
      }
      for (const [i, j] of pares) {
        const ex = x[i] - x[j], ey = y[i] - y[j];
        const d = Math.sqrt(ex * ex + ey * ey) || 0.01;
        const f = d / k;
        dx[i] -= ex * f; dy[i] -= ey * f; dx[j] += ex * f; dy[j] += ey * f;
      }
      for (let i = 0; i < n; i++) {
        dx[i] -= x[i] * gravidade; dy[i] -= y[i] * gravidade;
        const d = Math.sqrt(dx[i] * dx[i] + dy[i] * dy[i]) || 1;
        const passo = Math.min(d, temp);
        x[i] += (dx[i] / d) * passo; y[i] += (dy[i] / d) * passo;
      }
      temp = Math.max(1, temp - esfria);
    }
    let cx = 0, cy = 0;
    for (let i = 0; i < n; i++) { cx += x[i]; cy += y[i]; }
    cx /= n; cy /= n;
    for (let i = 0; i < n; i++) out.set(ordem[i], { x: x[i] - cx, y: y[i] - cy });
    return out;
  }

  /**
   * Empacota caixas {id, w, h} em fileiras centralizadas (prateleiras), maiores primeiro, mirando a proporção
   * largura/altura da tela. Retorna Map id → {x, y} do canto superior esquerdo; nunca há sobreposição.
   */
  function empacotar(caixas, opcoes) {
    const o = opcoes || {};
    const folga = o.folga == null ? 60 : o.folga;
    const prop = o.proporcao > 0 ? o.proporcao : 1.6;
    const lista = caixas.slice().sort((a, b) => b.h - a.h || b.w - a.w || (a.id < b.id ? -1 : 1));
    const area = lista.reduce((s, c) => s + (c.w + folga) * (c.h + folga), 0);
    const largura = Math.max(...lista.map((c) => c.w), Math.sqrt(area * prop));
    const fileiras = [];
    let atual = null;
    for (const c of lista) {
      if (!atual || (atual.w + c.w > largura && atual.itens.length)) { atual = { itens: [], w: 0, h: 0 }; fileiras.push(atual); }
      atual.itens.push(c);
      atual.w += c.w + (atual.itens.length > 1 ? folga : 0);
      atual.h = Math.max(atual.h, c.h);
    }
    const out = new Map();
    let yy = 0;
    const total = Math.max(0, ...fileiras.map((f) => f.w));
    for (const f of fileiras) {
      let xx = (total - f.w) / 2;
      for (const c of f.itens) { out.set(c.id, { x: xx, y: yy + (f.h - c.h) / 2 }); xx += c.w + folga; }
      yy += f.h + folga;
    }
    return out;
  }

  const api = { repoPrincipal, frequenciaTags, tagPrincipal, comunidades, atribuirGrupo, agregar, forcasLocais, empacotar };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KG = raiz.KG || {};
  Object.assign(raiz.KG, api);
})(typeof window !== "undefined" ? window : globalThis);
