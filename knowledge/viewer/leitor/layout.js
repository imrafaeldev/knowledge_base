/* Layout em camadas para diagramas (design.md D1 de add-visual-patterns): ciclos quebrados por DFS determinística,
 * camadas pelo caminho mais longo, ordenação por baricentro, coordenadas por empilhamento e arestas em curvas.
 * Puro e determinístico; roda no navegador e no Node. */
(function (raiz) {
  "use strict";

  /**
   * @param {{nos: {id, largura, altura, grupo?}[], arestas: {de, para}[], direcao?: "LR"|"TB",
   *          distribuicao?: "camadas"|"grupos", espacoCamada?: number, espacoNo?: number, margem?: number,
   *          rotulos?: ({largura: number, altura: number}|null)[]}} g
   *   `rotulos` (na ordem de `arestas`) alarga cada vão entre camadas até caberem os rótulos das arestas que o cruzam;
   *   sem ele, todos os vãos medem `espacoCamada`.
   */
  function layout(g) {
    const LR = (g.direcao || "LR") === "LR";
    const espC = g.espacoCamada == null ? 72 : g.espacoCamada;
    const espN = g.espacoNo == null ? 24 : g.espacoNo;
    const margem = g.margem == null ? 16 : g.margem;
    const nos = g.nos.map((n, i) => ({ ...n, i }));
    const porId = new Map(nos.map((n) => [n.id, n]));
    const arestas = g.arestas.map((a, k) => ({ de: a.de, para: a.para, rot: g.rotulos ? g.rotulos[k] : null }))
      .filter((a) => porId.has(a.de) && porId.has(a.para));

    // 1. quebra de ciclos: arestas de retorno da DFS (na ordem declarada) são invertidas só para o cálculo das camadas
    const saidas = new Map(nos.map((n) => [n.id, []]));
    arestas.forEach((a, k) => { if (a.de !== a.para) saidas.get(a.de).push(k); });
    const marca = new Map();
    const retorno = new Set();
    function dfs(id) {
      marca.set(id, 1);
      for (const k of saidas.get(id)) {
        const v = arestas[k].para;
        if (marca.get(v) === 1) retorno.add(k);
        else if (!marca.has(v)) dfs(v);
      }
      marca.set(id, 2);
    }
    for (const n of nos) if (!marca.has(n.id)) dfs(n.id);
    const dag = arestas.map((a, k) => (a.de === a.para ? null : retorno.has(k) ? { de: a.para, para: a.de } : { de: a.de, para: a.para }))
      .filter(Boolean);

    // 2. camadas pelo caminho mais longo (ordem topológica de Kahn, estável pela ordem declarada)
    const grauE = new Map(nos.map((n) => [n.id, 0]));
    const suc = new Map(nos.map((n) => [n.id, []]));
    const pre = new Map(nos.map((n) => [n.id, []]));
    for (const a of dag) { grauE.set(a.para, grauE.get(a.para) + 1); suc.get(a.de).push(a.para); pre.get(a.para).push(a.de); }
    const camada = new Map(nos.map((n) => [n.id, 0]));
    const fila = nos.filter((n) => grauE.get(n.id) === 0).map((n) => n.id);
    while (fila.length) {
      const u = fila.shift();
      for (const v of suc.get(u)) {
        camada.set(v, Math.max(camada.get(v), camada.get(u) + 1));
        grauE.set(v, grauE.get(v) - 1);
        if (grauE.get(v) === 0) fila.push(v);
      }
    }
    let grupos = null;
    if (g.distribuicao === "grupos") {
      grupos = [];
      for (const n of nos) { const k = n.grupo || "—"; if (!grupos.includes(k)) grupos.push(k); }
      for (const n of nos) n.rank = grupos.indexOf(n.grupo || "—");
    } else {
      for (const n of nos) n.rank = camada.get(n.id);
    }
    const nCamadas = Math.max(0, ...nos.map((n) => n.rank)) + 1;
    const camadas = Array.from({ length: nCamadas }, () => []);
    for (const n of nos) camadas[n.rank].push(n);
    if (grupos) for (const c of camadas) c.sort((a, b) => camada.get(a.id) - camada.get(b.id) || a.i - b.i);

    // 3. ordenação por baricentro (passadas alternadas, desempate estável)
    const ordem = new Map();
    const reindexar = () => camadas.forEach((c) => c.forEach((n, k) => ordem.set(n.id, k)));
    reindexar();
    const vizinhosDe = (id, lado) => (lado === "pre" ? pre.get(id) : suc.get(id));
    for (let passada = 0; passada < 4 && !grupos; passada++) {
      const descer = passada % 2 === 0;
      const seq = descer ? camadas.slice(1) : camadas.slice(0, -1).reverse();
      for (const c of seq) {
        const bc = new Map(c.map((n) => {
          const vs = vizinhosDe(n.id, descer ? "pre" : "suc");
          return [n.id, vs.length ? vs.reduce((s, v) => s + ordem.get(v), 0) / vs.length : ordem.get(n.id)];
        }));
        c.sort((a, b) => bc.get(a.id) - bc.get(b.id) || ordem.get(a.id) - ordem.get(b.id) || a.i - b.i);
        c.forEach((n, k) => ordem.set(n.id, k));
      }
    }

    // 4. coordenadas: eixo principal por camada, eixo cruzado por empilhamento centralizado
    const princ = (n) => (LR ? n.largura : n.altura);
    const cruz = (n) => (LR ? n.altura : n.largura);
    const princR = (r) => (LR ? r.largura : r.altura);
    const cruzR = (r) => (LR ? r.altura : r.largura);
    const tamCamada = camadas.map((c) => Math.max(0, ...c.map(princ)));
    const extCamada = camadas.map((c) => c.reduce((s, n) => s + cruz(n), 0) + Math.max(0, c.length - 1) * espN);
    const extMax = Math.max(0, ...extCamada);
    // início de cada nó no eixo cruzado (não depende dos vãos)
    const iniCruz = new Map();
    camadas.forEach((c, k) => {
      let q = margem + (extMax - extCamada[k]) / 2;
      for (const n of c) { iniCruz.set(n.id, q); q += cruz(n) + espN; }
    });
    const centroCruz = (id) => iniCruz.get(id) + cruz(porId.get(id)) / 2;

    // 5a. tipo de rota: laço; "vizinha" (para frente, camada seguinte); "arco" (longa para frente ou de retorno, contorna
    // os nós por fora, numa faixa própria: as longas antes do eixo cruzado, as de retorno depois); "direta" (o resto)
    const pos = (id) => { const n = porId.get(id); return camadas[n.rank].indexOf(n); };
    const naBorda = (id, lado) => (lado < 0 ? pos(id) === 0 : pos(id) === camadas[porId.get(id).rank].length - 1);
    const tipos = arestas.map((a) => {
      if (a.de === a.para) return { tipo: "laco" };
      const ra = porId.get(a.de).rank, rb = porId.get(a.para).rank;
      if (rb === ra + 1) return { tipo: "vizinha" };
      if (rb === ra) return { tipo: "direta" };
      const pref = rb > ra ? -1 : 1;
      for (const lado of [pref, -pref]) {
        if (naBorda(a.de, lado) && naBorda(a.para, lado)) return { tipo: "arco", lado, lo: Math.min(ra, rb), hi: Math.max(ra, rb) };
      }
      return { tipo: "direta" };
    });
    // faixas dos arcos: os mais curtos por dentro; arcos que se sobrepõem no eixo principal não dividem faixa
    const rotArco = arestas.filter((a, k) => tipos[k].tipo === "arco" && a.rot).map((a) => cruzR(a.rot));
    const maxRotArco = Math.max(0, ...rotArco);
    // no LR o rótulo é baixo e as faixas o empilham; no TB ele é largo: as faixas ficam estreitas e o rótulo desliza
    // ao longo do arco (posicionarRotulos) para não cobrir o vizinho, em vez de alargar o desenho no celular
    const maxAltArco = Math.max(0, ...arestas.filter((a, k) => tipos[k].tipo === "arco" && a.rot).map((a) => a.rot.altura));
    const maxRotVao = Math.max(0, ...arestas.filter((a, k) => (tipos[k].tipo === "vizinha" || tipos[k].tipo === "direta") && a.rot).map((a) => cruzR(a.rot)));
    const passoFaixa = !maxRotArco ? 16 : LR ? maxRotArco + 8 : Math.max(28, maxAltArco + 8);
    const recuoArco = Math.max(22, maxRotArco / 2 + 12);
    const faixasArco = { "-1": [], "1": [] };
    arestas.map((a, k) => k).filter((k) => tipos[k].tipo === "arco")
      .sort((x, y) => (tipos[x].hi - tipos[x].lo) - (tipos[y].hi - tipos[y].lo) || x - y)
      .forEach((k) => {
        const t = tipos[k], ocupadas = faixasArco[t.lado];
        let j = 0;
        while (ocupadas.some((o) => o.j === j && o.lo < t.hi && t.lo < o.hi)) j++;
        ocupadas.push({ j, lo: t.lo, hi: t.hi });
        t.faixa = j;
      });

    // vão de cada par de camadas: cabe o maior rótulo das arestas que o cruzam por dentro (os arcos levam o rótulo
    // para fora), com folga dos dois lados, para o rótulo nunca invadir um nó; se os rótulos do vão não cabem lado a
    // lado no eixo cruzado (leque no celular, por exemplo), o vão ganha fileiras para eles se escalonarem
    const FOLGA_VAO = 28;
    const vaos = Array.from({ length: Math.max(0, nCamadas - 1) }, () => espC);
    const noVao = vaos.map(() => []);
    arestas.forEach((a, k) => {
      if (!a.rot || tipos[k].tipo === "laco" || tipos[k].tipo === "arco") return;
      const ra = porId.get(a.de).rank, rb = porId.get(a.para).rank;
      const lo = Math.min(ra, rb), hi = Math.max(ra, rb);
      if (hi === lo) return;
      // o rótulo nasce no meio da curva: no eixo cruzado, a meio caminho entre as duas pontas
      const meio = (centroCruz(a.de) + centroCruz(a.para)) / 2;
      const meia = cruzR(a.rot) / 2 + 4;
      noVao[lo + Math.floor((hi - lo - 1) / 2)].push({ rot: a.rot, ini: meio - meia, fim: meio + meia });
    });
    noVao.forEach((rs, k) => {
      if (!rs.length) return;
      // fileiras = maior número de rótulos que disputam o mesmo trecho do eixo cruzado
      const marcos = rs.flatMap((r) => [[r.ini, 1], [r.fim, -1]]).sort((x, y) => x[0] - y[0] || x[1] - y[1]);
      let prof = 0, fileiras = 1;
      for (const [, d] of marcos) { prof += d; fileiras = Math.max(fileiras, prof); }
      const passo = Math.max(...rs.map((r) => princR(r.rot))) + 8;
      // com mais de uma fileira, meia de folga: o primeiro rótulo costuma ficar no centro do vão, não numa fileira
      vaos[k] = Math.max(espC, Math.ceil((fileiras > 1 ? fileiras + 0.5 : 1) * passo - 8 + FOLGA_VAO));
    });
    const posicoes = {};
    const iniCamada = [];
    let p = margem;
    camadas.forEach((c, k) => {
      iniCamada.push(p);
      for (const n of c) {
        const off = (tamCamada[k] - princ(n)) / 2, q = iniCruz.get(n.id);
        posicoes[n.id] = LR ? { x: p + off, y: q, largura: n.largura, altura: n.altura, camada: k }
          : { x: q, y: p + off, largura: n.largura, altura: n.altura, camada: k };
      }
      p += tamCamada[k] + (k < vaos.length ? vaos[k] : 0);
    });
    let totalPrinc = p + margem;
    let totalCruz = extMax + 2 * margem;

    // 5b. arestas: pontos nas bordas e curva de Bézier, em coordenadas (principal, cruzado)
    const xy = (m, c) => (LR ? { x: m, y: c } : { x: c, y: m });
    const mc = (pt) => (LR ? { m: pt.x, c: pt.y } : { m: pt.y, c: pt.x });
    const caixa = (id) => { const P = posicoes[id]; const n = porId.get(id); return { m: LR ? P.x : P.y, mt: princ(n), c: iniCruz.get(id), ct: cruz(n) }; };
    const centro = (r) => ({ x: r.x + r.largura / 2, y: r.y + r.altura / 2 });
    function borda(r, alvo) {
      const c = centro(r);
      const dx = alvo.x - c.x, dy = alvo.y - c.y;
      if (!dx && !dy) return c;
      const sx = dx ? (r.largura / 2) / Math.abs(dx) : Infinity;
      const sy = dy ? (r.altura / 2) / Math.abs(dy) : Infinity;
      const s = Math.min(sx, sy);
      return { x: c.x + dx * s, y: c.y + dy * s };
    }
    // portas: as arestas para frente vizinhas que saem (ou chegam) pelo mesmo lado de um nó se espalham ao longo dele,
    // na ordem do outro extremo, em vez de convergirem num ponto só (o leque abre e os rótulos ganham espaço)
    const porta = new Map();
    function espalhar(lado, extremo, outro) {
      const grupos = new Map();
      arestas.forEach((a, k) => { if (tipos[k].tipo === "vizinha") { const id = a[extremo]; if (!grupos.has(id)) grupos.set(id, []); grupos.get(id).push(k); } });
      for (const [id, ks] of grupos) {
        const ext = cruz(porId.get(id));
        const passo = ks.length > 1 ? Math.min(14, (ext * 0.6) / (ks.length - 1)) : 0;
        ks.slice().sort((x, y) => centroCruz(arestas[x][outro]) - centroCruz(arestas[y][outro]) || x - y)
          .forEach((k, j) => porta.set(lado + k, (j - (ks.length - 1) / 2) * passo));
      }
    }
    espalhar("s", "de", "para");
    espalhar("e", "para", "de");
    const geo = arestas.map((a, idx) => {
      const t = tipos[idx];
      const A = caixa(a.de), B = caixa(a.para);
      if (t.tipo === "laco") {
        // laço no lado "antes" do eixo cruzado (em cima no LR, à esquerda no TB), no meio do nó: longe dos arcos (que
        // saem a 25% e 75%) e, com o rótulo, longe dos rótulos dos vãos vizinhos
        const meio = A.m + A.mt / 2, m = meio + 9, c = A.c;
        const s = { m, c }, c1 = { m: m + 28, c: c - 40 }, c2 = { m: m - 40, c: c - 40 }, e = { m: m - 18, c };
        // o rótulo fica além do quanto os rótulos dos vãos passam da largura do nó (no TB eles são mais largos que ele)
        const excesso = Math.max(0, maxRotVao / 2 - A.ct / 2 + 4);
        const topo = c - Math.max(30, excesso) - (a.rot ? cruzR(a.rot) / 2 + 2 : 0);
        return { laco: true, s, c1, c2, e, rot: { m: meio, c: topo } };
      }
      if (t.tipo === "vizinha") {
        const s = { m: A.m + A.mt, c: A.c + A.ct / 2 + (porta.get("s" + idx) || 0) };
        const e = { m: B.m, c: B.c + B.ct / 2 + (porta.get("e" + idx) || 0) };
        const k = Math.max(24, (e.m - s.m) / 2);
        return { s, c1: { m: s.m + k, c: s.c }, c2: { m: e.m - k, c: e.c }, e };
      }
      if (t.tipo === "arco") {
        const frente = B.m > A.m;
        const s = { m: A.m + A.mt * (frente ? 0.75 : 0.25), c: t.lado < 0 ? A.c : A.c + A.ct };
        const e = { m: B.m + B.mt * (frente ? 0.25 : 0.75), c: t.lado < 0 ? B.c : B.c + B.ct };
        let base = t.lado < 0 ? Infinity : -Infinity;
        for (let k = t.lo; k <= t.hi; k++) for (const n of camadas[k]) {
          base = t.lado < 0 ? Math.min(base, iniCruz.get(n.id)) : Math.max(base, iniCruz.get(n.id) + cruz(n));
        }
        const apice = base + t.lado * (recuoArco + t.faixa * passoFaixa);
        const ctrl = (apice - 0.25 * (s.c + e.c) / 2) / 0.75; // o meio da curva (t = 0,5) cai exatamente no ápice
        return { s, c1: { m: s.m, c: ctrl }, c2: { m: e.m, c: ctrl }, e, rot: a.rot ? { m: (s.m + e.m) / 2, c: apice } : null };
      }
      // direta: na mesma camada, ou longa sem lado livre para contornar
      const PA = posicoes[a.de], PB = posicoes[a.para];
      const cA = centro(PA), cB = centro(PB);
      if (PB.camada > PA.camada) {
        const s = { m: A.m + A.mt, c: A.c + A.ct / 2 }, e = { m: B.m, c: B.c + B.ct / 2 };
        const k = Math.max(24, (e.m - s.m) / 2);
        return { s, c1: { m: s.m + k, c: s.c }, c2: { m: e.m - k, c: e.c }, e };
      }
      const s = mc(borda(PA, cB)), e = mc(borda(PB, cA));
      const c1 = { m: (s.m + e.m) / 2, c: (s.c + e.c) / 2 + 30 };
      return { s, c1, c2: c1, e };
    });

    // 5c. o que sai do retângulo dos nós (arcos, laços e os rótulos deles) amplia o desenho
    let minC = margem, maxC = totalCruz - margem;
    const bezMC = (g, t) => { const u = 1 - t; return u * u * u * g.s.c + 3 * u * u * t * g.c1.c + 3 * u * t * t * g.c2.c + t * t * t * g.e.c; };
    geo.forEach((g, k) => {
      for (let i = 0; i <= 10; i++) { const v = bezMC(g, i / 10); minC = Math.min(minC, v); maxC = Math.max(maxC, v); }
      const r = arestas[k].rot;
      if (g.rot && r) { minC = Math.min(minC, g.rot.c - cruzR(r) / 2 - 2); maxC = Math.max(maxC, g.rot.c + cruzR(r) / 2 + 2); }
    });
    const desl = margem - minC;
    totalCruz = maxC + desl + margem;
    for (const id of Object.keys(posicoes)) { if (LR) posicoes[id].y += desl; else posicoes[id].x += desl; }
    const largura = LR ? totalPrinc : totalCruz;
    const altura = LR ? totalCruz : totalPrinc;

    const faixas = grupos ? grupos.map((nome, k) => {
      const ini = iniCamada[k];
      return LR ? { grupo: nome, x: ini - espC / 4, y: 0, largura: tamCamada[k] + espC / 2, altura }
        : { grupo: nome, x: 0, y: ini - espC / 4, largura, altura: tamCamada[k] + espC / 2 };
    }) : [];

    const r1 = (v) => Math.round(v * 10) / 10;
    const pt = (q) => xy(q.m, q.c + desl);
    const rotas = geo.map((g, k) => {
      const a = arestas[k];
      const s = pt(g.s), c1 = pt(g.c1), c2 = pt(g.c2), e = pt(g.e);
      const d = `M ${r1(s.x)} ${r1(s.y)} C ${r1(c1.x)} ${r1(c1.y)} ${r1(c2.x)} ${r1(c2.y)} ${r1(e.x)} ${r1(e.y)}`;
      const meio = g.rot ? pt(g.rot) : { x: 0.125 * s.x + 0.375 * c1.x + 0.375 * c2.x + 0.125 * e.x, y: 0.125 * s.y + 0.375 * c1.y + 0.375 * c2.y + 0.125 * e.y };
      const rotulo = { x: r1(meio.x), y: r1(meio.y) };
      // o laço não tem pontos ao longo da curva para o rótulo: ele fica no ápice, por fora do nó
      return g.laco ? { de: a.de, para: a.para, tipo: "laco", d, rotulo }
        : { de: a.de, para: a.para, tipo: tipos[k].tipo, d, rotulo, inicio: s, fim: e, c1, c2 };
    });

    return { posicoes, largura: Math.ceil(largura), altura: Math.ceil(altura), arestas: rotas, faixas, vaos,
      camadas: camadas.map((c) => c.map((n) => n.id)) };
  }

  function sobrepostos(posicoes) {
    const v = Object.entries(posicoes);
    const pares = [];
    for (let i = 0; i < v.length; i++) for (let j = i + 1; j < v.length; j++) {
      const a = v[i][1], b = v[j][1];
      if (a.x < b.x + b.largura && b.x < a.x + a.largura && a.y < b.y + b.altura && b.y < a.y + a.altura) pares.push([v[i][0], v[j][0]]);
    }
    return pares;
  }

  /**
   * Posições dos rótulos de aresta sem cobrir nós, outros rótulos nem (se der) as outras arestas. Para cada aresta,
   * tenta pontos ao longo da curva e deslocamentos para o lado; fica com o primeiro livre ou, se nenhum estiver, com o
   * de menor custo (área sobre nós e rótulos, mais um tanto por trecho de outra aresta coberto). Puro e determinístico.
   * @param {object} L resultado de layout()
   * @param {(number|{largura: number, altura: number}|null)[]} tamanhos largura (altura = opcoes.altura) ou tamanho de
   *   cada rótulo (null = aresta sem rótulo), na ordem de L.arestas
   * @param {{altura?: number, direcao?: "LR"|"TB"}} [opcoes]
   * @returns {({x: number, y: number}|null)[]} centro de cada rótulo
   */
  function posicionarRotulos(L, tamanhos, opcoes) {
    const o = opcoes || {};
    const LR = (o.direcao || "LR") === "LR";
    const folga = 3;
    const PESO_ARESTA = 40; // por ponto amostrado de outra aresta sob o rótulo: pesa menos que cobrir um nó
    const obst = Object.values(L.posicoes).map((p) => ({ x1: p.x - folga, y1: p.y - folga, x2: p.x + p.largura + folga, y2: p.y + p.altura + folga }));
    const colocados = [];
    const area = (a, b) => Math.max(0, Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1)) * Math.max(0, Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1));
    const bez = (r, t) => {
      const u = 1 - t, s = r.inicio, e = r.fim;
      return { x: u * u * u * s.x + 3 * u * u * t * r.c1.x + 3 * u * t * t * r.c2.x + t * t * t * e.x,
        y: u * u * u * s.y + 3 * u * u * t * r.c1.y + 3 * u * t * t * r.c2.y + t * t * t * e.y };
    };
    const amostras = L.arestas.map((r) => (r.c1 ? Array.from({ length: 19 }, (_, i) => bez(r, (i + 1) / 20)) : []));
    const custo = (r, k) => {
      // cobrir nó ou rótulo pesa bem mais que cruzar uma aresta (que ainda se lê por baixo do fundo do rótulo)
      let v = obst.concat(colocados).reduce((s, b) => s + 8 * area(r, b), 0);
      amostras.forEach((pts, j) => {
        if (j === k) return;
        for (const p of pts) if (p.x > r.x1 && p.x < r.x2 && p.y > r.y1 && p.y < r.y2) v += PESO_ARESTA;
      });
      return v;
    };
    const r1 = (v) => Math.round(v * 10) / 10;
    return L.arestas.map((r, k) => {
      const tam = tamanhos[k];
      if (tam == null) return null;
      const w = typeof tam === "number" ? tam : tam.largura;
      const alt = typeof tam === "number" ? (o.altura || 20) : tam.altura;
      const pontos = r.c1 ? [0.5, 0.38, 0.62, 0.28, 0.72, 0.2, 0.8].map((t) => bez(r, t)) : [r.rotulo];
      // primeiro perto da aresta, pelo lado do eixo cruzado; depois, ao longo do eixo principal
      const cruzado = LR ? [[0, -(alt / 2 + 6)], [0, alt / 2 + 6], [0, -(alt + 12)], [0, alt + 12]]
        : [[w / 2 + 8, 0], [-(w / 2 + 8), 0], [w + 16, 0], [-(w + 16), 0]];
      const principal = LR ? [[w / 2 + 8, 0], [-(w / 2 + 8), 0]] : [[0, alt + 6], [0, -(alt + 6)], [0, 2 * alt + 12], [0, -(2 * alt + 12)]];
      // no vertical, deslizar ao longo da própria aresta mantém claro de quem é o rótulo; só depois, para o lado
      const lado = LR ? [[0, 0], ...cruzado, ...principal] : [[0, 0], ...principal, ...cruzado];
      let melhor = null;
      busca: for (const [dx, dy] of lado) for (const p of pontos) {
        // dentro do desenho: um rótulo cortado na borda não serve
        const c = { x: Math.min(Math.max(p.x + dx, w / 2), Math.max(w / 2, L.largura - w / 2)),
          y: Math.min(Math.max(p.y + dy, alt / 2), Math.max(alt / 2, L.altura - alt / 2)) };
        const ret = { x1: c.x - w / 2, y1: c.y - alt / 2, x2: c.x + w / 2, y2: c.y + alt / 2 };
        const v = custo(ret, k);
        if (!melhor || v < melhor.v) melhor = { v, c, ret };
        if (v === 0) break busca; // o primeiro livre, na ordem de preferência (sobre a curva, depois para os lados)
      }
      colocados.push(melhor.ret);
      return { x: r1(melhor.c.x), y: r1(melhor.c.y) };
    });
  }

  const api = { layout, sobrepostos, posicionarRotulos };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGC = raiz.KGC || {};
  Object.assign(raiz.KGC, api);
})(typeof window !== "undefined" ? window : globalThis);
