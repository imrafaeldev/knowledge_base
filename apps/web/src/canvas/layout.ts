// Layout em camadas para diagramas (layout.js do viewer): ciclos quebrados por DFS determinística, camadas pelo caminho
// mais longo, ordenação por baricentro, coordenadas por empilhamento e arestas em curvas. Puro e determinístico.

export interface LayoutNodeIn {
  id: string;
  largura: number;
  altura: number;
  grupo?: string;
}
export interface LayoutEdgeIn {
  de: string;
  para: string;
}
export interface LabelSize {
  largura: number;
  altura: number;
}
export interface LayoutInput {
  nos: LayoutNodeIn[];
  arestas: LayoutEdgeIn[];
  direcao?: "LR" | "TB";
  distribuicao?: "camadas" | "grupos";
  espacoCamada?: number;
  espacoNo?: number;
  margem?: number;
  /** na ordem de `arestas`: tamanho do rótulo de cada aresta (null = sem rótulo) */
  rotulos?: (LabelSize | null)[];
}

export interface Pt {
  x: number;
  y: number;
}
export interface LayoutPos {
  x: number;
  y: number;
  largura: number;
  altura: number;
  camada: number;
}
export interface LayoutRoute {
  de: string;
  para: string;
  tipo: string;
  d: string;
  rotulo: Pt;
  inicio?: Pt;
  fim?: Pt;
  c1?: Pt;
  c2?: Pt;
}
export interface LayoutBand {
  grupo: string;
  x: number;
  y: number;
  largura: number;
  altura: number;
}
export interface LayoutResult {
  posicoes: Record<string, LayoutPos>;
  largura: number;
  altura: number;
  arestas: LayoutRoute[];
  faixas: LayoutBand[];
  vaos: number[];
  camadas: string[][];
}

interface MC {
  m: number;
  c: number;
}
interface Geo {
  laco?: boolean;
  s: MC;
  c1: MC;
  c2: MC;
  e: MC;
  rot?: MC | null;
}
interface RouteKind {
  tipo: "laco" | "vizinha" | "arco" | "direta";
  lado?: number;
  lo?: number;
  hi?: number;
  faixa?: number;
}
type LNode = LayoutNodeIn & { i: number; rank: number };

export function layout(g: LayoutInput): LayoutResult {
  const LR = (g.direcao || "LR") === "LR";
  const espC = g.espacoCamada ?? 72;
  const espN = g.espacoNo ?? 24;
  const margem = g.margem ?? 16;
  const nos: LNode[] = g.nos.map((n, i) => ({ ...n, i, rank: 0 }));
  const porId = new Map(nos.map((n) => [n.id, n]));
  const arestas = g.arestas
    .map((a, k) => ({ de: a.de, para: a.para, rot: g.rotulos ? g.rotulos[k] : null }))
    .filter((a) => porId.has(a.de) && porId.has(a.para));

  // 1. quebra de ciclos: arestas de retorno da DFS (na ordem declarada) são invertidas só para o cálculo das camadas
  const saidas = new Map<string, number[]>(nos.map((n) => [n.id, []]));
  arestas.forEach((a, k) => {
    if (a.de !== a.para) saidas.get(a.de)!.push(k);
  });
  const marca = new Map<string, number>();
  const retorno = new Set<number>();
  const dfs = (id: string) => {
    marca.set(id, 1);
    for (const k of saidas.get(id)!) {
      const v = arestas[k].para;
      if (marca.get(v) === 1) retorno.add(k);
      else if (!marca.has(v)) dfs(v);
    }
    marca.set(id, 2);
  };
  for (const n of nos) if (!marca.has(n.id)) dfs(n.id);
  const dag = arestas
    .map((a, k) => (a.de === a.para ? null : retorno.has(k) ? { de: a.para, para: a.de } : { de: a.de, para: a.para }))
    .filter((a): a is { de: string; para: string } => !!a);

  // 2. camadas pelo caminho mais longo (ordem topológica de Kahn, estável pela ordem declarada)
  const grauE = new Map<string, number>(nos.map((n) => [n.id, 0]));
  const suc = new Map<string, string[]>(nos.map((n) => [n.id, []]));
  const pre = new Map<string, string[]>(nos.map((n) => [n.id, []]));
  for (const a of dag) {
    grauE.set(a.para, grauE.get(a.para)! + 1);
    suc.get(a.de)!.push(a.para);
    pre.get(a.para)!.push(a.de);
  }
  const camada = new Map<string, number>(nos.map((n) => [n.id, 0]));
  const fila = nos.filter((n) => grauE.get(n.id) === 0).map((n) => n.id);
  while (fila.length) {
    const u = fila.shift()!;
    for (const v of suc.get(u)!) {
      camada.set(v, Math.max(camada.get(v)!, camada.get(u)! + 1));
      grauE.set(v, grauE.get(v)! - 1);
      if (grauE.get(v) === 0) fila.push(v);
    }
  }
  let grupos: string[] | null = null;
  if (g.distribuicao === "grupos") {
    grupos = [];
    for (const n of nos) {
      const k = n.grupo || "—";
      if (!grupos.includes(k)) grupos.push(k);
    }
    for (const n of nos) n.rank = grupos.indexOf(n.grupo || "—");
  } else {
    for (const n of nos) n.rank = camada.get(n.id)!;
  }
  const nCamadas = Math.max(0, ...nos.map((n) => n.rank)) + 1;
  const camadas: LNode[][] = Array.from({ length: nCamadas }, () => []);
  for (const n of nos) camadas[n.rank].push(n);
  if (grupos) for (const c of camadas) c.sort((a, b) => camada.get(a.id)! - camada.get(b.id)! || a.i - b.i);

  // 3. ordenação por baricentro (passadas alternadas, desempate estável)
  const ordem = new Map<string, number>();
  const reindexar = () => camadas.forEach((c) => c.forEach((n, k) => ordem.set(n.id, k)));
  reindexar();
  const vizinhosDe = (id: string, lado: "pre" | "suc") => (lado === "pre" ? pre.get(id)! : suc.get(id)!);
  for (let passada = 0; passada < 4 && !grupos; passada++) {
    const descer = passada % 2 === 0;
    const seq = descer ? camadas.slice(1) : camadas.slice(0, -1).reverse();
    for (const c of seq) {
      const bc = new Map(
        c.map((n) => {
          const vs = vizinhosDe(n.id, descer ? "pre" : "suc");
          return [n.id, vs.length ? vs.reduce((s, v) => s + ordem.get(v)!, 0) / vs.length : ordem.get(n.id)!] as const;
        }),
      );
      c.sort((a, b) => bc.get(a.id)! - bc.get(b.id)! || ordem.get(a.id)! - ordem.get(b.id)! || a.i - b.i);
      c.forEach((n, k) => ordem.set(n.id, k));
    }
  }

  // 4. coordenadas: eixo principal por camada, eixo cruzado por empilhamento centralizado
  const princ = (n: LayoutNodeIn) => (LR ? n.largura : n.altura);
  const cruz = (n: LayoutNodeIn) => (LR ? n.altura : n.largura);
  const princR = (r: LabelSize) => (LR ? r.largura : r.altura);
  const cruzR = (r: LabelSize) => (LR ? r.altura : r.largura);
  const tamCamada = camadas.map((c) => Math.max(0, ...c.map(princ)));
  const extCamada = camadas.map((c) => c.reduce((s, n) => s + cruz(n), 0) + Math.max(0, c.length - 1) * espN);
  const extMax = Math.max(0, ...extCamada);
  const iniCruz = new Map<string, number>();
  camadas.forEach((c, k) => {
    let q = margem + (extMax - extCamada[k]) / 2;
    for (const n of c) {
      iniCruz.set(n.id, q);
      q += cruz(n) + espN;
    }
  });
  const centroCruz = (id: string) => iniCruz.get(id)! + cruz(porId.get(id)!) / 2;

  // 5a. tipo de rota
  const pos = (id: string) => {
    const n = porId.get(id)!;
    return camadas[n.rank].indexOf(n);
  };
  const naBorda = (id: string, lado: number) => (lado < 0 ? pos(id) === 0 : pos(id) === camadas[porId.get(id)!.rank].length - 1);
  const tipos: RouteKind[] = arestas.map((a) => {
    if (a.de === a.para) return { tipo: "laco" };
    const ra = porId.get(a.de)!.rank;
    const rb = porId.get(a.para)!.rank;
    if (rb === ra + 1) return { tipo: "vizinha" };
    if (rb === ra) return { tipo: "direta" };
    const pref = rb > ra ? -1 : 1;
    for (const lado of [pref, -pref]) {
      if (naBorda(a.de, lado) && naBorda(a.para, lado)) return { tipo: "arco", lado, lo: Math.min(ra, rb), hi: Math.max(ra, rb) };
    }
    return { tipo: "direta" };
  });
  const rotArco = arestas.filter((a, k) => tipos[k].tipo === "arco" && a.rot).map((a) => cruzR(a.rot!));
  const maxRotArco = Math.max(0, ...rotArco);
  const maxAltArco = Math.max(0, ...arestas.filter((a, k) => tipos[k].tipo === "arco" && a.rot).map((a) => a.rot!.altura));
  const maxRotVao = Math.max(0, ...arestas.filter((a, k) => (tipos[k].tipo === "vizinha" || tipos[k].tipo === "direta") && a.rot).map((a) => cruzR(a.rot!)));
  const passoFaixa = !maxRotArco ? 16 : LR ? maxRotArco + 8 : Math.max(28, maxAltArco + 8);
  const recuoArco = Math.max(22, maxRotArco / 2 + 12);
  const faixasArco: Record<string, { j: number; lo: number; hi: number }[]> = { "-1": [], "1": [] };
  arestas
    .map((_, k) => k)
    .filter((k) => tipos[k].tipo === "arco")
    .sort((x, y) => tipos[x].hi! - tipos[x].lo! - (tipos[y].hi! - tipos[y].lo!) || x - y)
    .forEach((k) => {
      const t = tipos[k];
      const ocupadas = faixasArco[String(t.lado)];
      let j = 0;
      while (ocupadas.some((o) => o.j === j && o.lo < t.hi! && t.lo! < o.hi)) j++;
      ocupadas.push({ j, lo: t.lo!, hi: t.hi! });
      t.faixa = j;
    });

  const FOLGA_VAO = 28;
  const vaos: number[] = Array.from({ length: Math.max(0, nCamadas - 1) }, () => espC);
  const noVao: { rot: LabelSize; ini: number; fim: number }[][] = vaos.map(() => []);
  arestas.forEach((a, k) => {
    if (!a.rot || tipos[k].tipo === "laco" || tipos[k].tipo === "arco") return;
    const ra = porId.get(a.de)!.rank;
    const rb = porId.get(a.para)!.rank;
    const lo = Math.min(ra, rb);
    const hi = Math.max(ra, rb);
    if (hi === lo) return;
    const meio = (centroCruz(a.de) + centroCruz(a.para)) / 2;
    const meia = cruzR(a.rot) / 2 + 4;
    noVao[lo + Math.floor((hi - lo - 1) / 2)].push({ rot: a.rot, ini: meio - meia, fim: meio + meia });
  });
  noVao.forEach((rs, k) => {
    if (!rs.length) return;
    const marcos = rs.flatMap((r) => [[r.ini, 1] as const, [r.fim, -1] as const]).sort((x, y) => x[0] - y[0] || x[1] - y[1]);
    let prof = 0;
    let fileiras = 1;
    for (const [, d] of marcos) {
      prof += d;
      fileiras = Math.max(fileiras, prof);
    }
    const passo = Math.max(...rs.map((r) => princR(r.rot))) + 8;
    vaos[k] = Math.max(espC, Math.ceil((fileiras > 1 ? fileiras + 0.5 : 1) * passo - 8 + FOLGA_VAO));
  });
  const posicoes: Record<string, LayoutPos> = {};
  const iniCamada: number[] = [];
  let p = margem;
  camadas.forEach((c, k) => {
    iniCamada.push(p);
    for (const n of c) {
      const off = (tamCamada[k] - princ(n)) / 2;
      const q = iniCruz.get(n.id)!;
      posicoes[n.id] = LR ? { x: p + off, y: q, largura: n.largura, altura: n.altura, camada: k } : { x: q, y: p + off, largura: n.largura, altura: n.altura, camada: k };
    }
    p += tamCamada[k] + (k < vaos.length ? vaos[k] : 0);
  });
  const totalPrinc = p + margem;
  let totalCruz = extMax + 2 * margem;

  // 5b. arestas: pontos nas bordas e curva de Bézier, em coordenadas (principal, cruzado)
  const xy = (m: number, c: number): Pt => (LR ? { x: m, y: c } : { x: c, y: m });
  const mc = (pt: Pt): MC => (LR ? { m: pt.x, c: pt.y } : { m: pt.y, c: pt.x });
  const caixa = (id: string) => {
    const P = posicoes[id];
    const n = porId.get(id)!;
    return { m: LR ? P.x : P.y, mt: princ(n), c: iniCruz.get(id)!, ct: cruz(n) };
  };
  const centro = (r: LayoutPos): Pt => ({ x: r.x + r.largura / 2, y: r.y + r.altura / 2 });
  const borda = (r: LayoutPos, alvo: Pt): Pt => {
    const c = centro(r);
    const dx = alvo.x - c.x;
    const dy = alvo.y - c.y;
    if (!dx && !dy) return c;
    const sx = dx ? r.largura / 2 / Math.abs(dx) : Infinity;
    const sy = dy ? r.altura / 2 / Math.abs(dy) : Infinity;
    const s = Math.min(sx, sy);
    return { x: c.x + dx * s, y: c.y + dy * s };
  };
  const porta = new Map<string, number>();
  const espalhar = (lado: string, extremo: "de" | "para", outro: "de" | "para") => {
    const gs = new Map<string, number[]>();
    arestas.forEach((a, k) => {
      if (tipos[k].tipo === "vizinha") {
        const id = a[extremo];
        if (!gs.has(id)) gs.set(id, []);
        gs.get(id)!.push(k);
      }
    });
    for (const [id, ks] of gs) {
      const ext = cruz(porId.get(id)!);
      const passo = ks.length > 1 ? Math.min(14, (ext * 0.6) / (ks.length - 1)) : 0;
      ks.slice()
        .sort((x, y) => centroCruz(arestas[x][outro]) - centroCruz(arestas[y][outro]) || x - y)
        .forEach((k, j) => porta.set(lado + k, (j - (ks.length - 1) / 2) * passo));
    }
  };
  espalhar("s", "de", "para");
  espalhar("e", "para", "de");
  const geo: Geo[] = arestas.map((a, idx) => {
    const t = tipos[idx];
    const A = caixa(a.de);
    const B = caixa(a.para);
    if (t.tipo === "laco") {
      const meio = A.m + A.mt / 2;
      const m = meio + 9;
      const c = A.c;
      const s = { m, c };
      const c1 = { m: m + 28, c: c - 40 };
      const c2 = { m: m - 40, c: c - 40 };
      const e = { m: m - 18, c };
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
      const lado = t.lado!;
      const s = { m: A.m + A.mt * (frente ? 0.75 : 0.25), c: lado < 0 ? A.c : A.c + A.ct };
      const e = { m: B.m + B.mt * (frente ? 0.25 : 0.75), c: lado < 0 ? B.c : B.c + B.ct };
      let base = lado < 0 ? Infinity : -Infinity;
      for (let k = t.lo!; k <= t.hi!; k++)
        for (const n of camadas[k]) {
          base = lado < 0 ? Math.min(base, iniCruz.get(n.id)!) : Math.max(base, iniCruz.get(n.id)! + cruz(n));
        }
      const apice = base + lado * (recuoArco + t.faixa! * passoFaixa);
      const ctrl = (apice - (0.25 * (s.c + e.c)) / 2) / 0.75;
      return { s, c1: { m: s.m, c: ctrl }, c2: { m: e.m, c: ctrl }, e, rot: a.rot ? { m: (s.m + e.m) / 2, c: apice } : null };
    }
    const PA = posicoes[a.de];
    const PB = posicoes[a.para];
    const cA = centro(PA);
    const cB = centro(PB);
    if (PB.camada > PA.camada) {
      const s = { m: A.m + A.mt, c: A.c + A.ct / 2 };
      const e = { m: B.m, c: B.c + B.ct / 2 };
      const k = Math.max(24, (e.m - s.m) / 2);
      return { s, c1: { m: s.m + k, c: s.c }, c2: { m: e.m - k, c: e.c }, e };
    }
    const s = mc(borda(PA, cB));
    const e = mc(borda(PB, cA));
    const c1 = { m: (s.m + e.m) / 2, c: (s.c + e.c) / 2 + 30 };
    return { s, c1, c2: c1, e };
  });

  // 5c. o que sai do retângulo dos nós (arcos, laços e os rótulos deles) amplia o desenho
  let minC = margem;
  let maxC = totalCruz - margem;
  const bezMC = (q: Geo, t: number) => {
    const u = 1 - t;
    return u * u * u * q.s.c + 3 * u * u * t * q.c1.c + 3 * u * t * t * q.c2.c + t * t * t * q.e.c;
  };
  geo.forEach((q, k) => {
    for (let i = 0; i <= 10; i++) {
      const v = bezMC(q, i / 10);
      minC = Math.min(minC, v);
      maxC = Math.max(maxC, v);
    }
    const r = arestas[k].rot;
    if (q.rot && r) {
      minC = Math.min(minC, q.rot.c - cruzR(r) / 2 - 2);
      maxC = Math.max(maxC, q.rot.c + cruzR(r) / 2 + 2);
    }
  });
  const desl = margem - minC;
  totalCruz = maxC + desl + margem;
  for (const id of Object.keys(posicoes)) {
    if (LR) posicoes[id].y += desl;
    else posicoes[id].x += desl;
  }
  const largura = LR ? totalPrinc : totalCruz;
  const altura = LR ? totalCruz : totalPrinc;

  const faixas: LayoutBand[] = grupos
    ? grupos.map((nome, k) => {
        const ini = iniCamada[k];
        return LR
          ? { grupo: nome, x: ini - espC / 4, y: 0, largura: tamCamada[k] + espC / 2, altura }
          : { grupo: nome, x: 0, y: ini - espC / 4, largura, altura: tamCamada[k] + espC / 2 };
      })
    : [];

  const r1 = (v: number) => Math.round(v * 10) / 10;
  const pt = (q: MC) => xy(q.m, q.c + desl);
  const rotas: LayoutRoute[] = geo.map((q, k) => {
    const a = arestas[k];
    const s = pt(q.s);
    const c1 = pt(q.c1);
    const c2 = pt(q.c2);
    const e = pt(q.e);
    const d = `M ${r1(s.x)} ${r1(s.y)} C ${r1(c1.x)} ${r1(c1.y)} ${r1(c2.x)} ${r1(c2.y)} ${r1(e.x)} ${r1(e.y)}`;
    const meio = q.rot ? pt(q.rot) : { x: 0.125 * s.x + 0.375 * c1.x + 0.375 * c2.x + 0.125 * e.x, y: 0.125 * s.y + 0.375 * c1.y + 0.375 * c2.y + 0.125 * e.y };
    const rotulo = { x: r1(meio.x), y: r1(meio.y) };
    return q.laco ? { de: a.de, para: a.para, tipo: "laco", d, rotulo } : { de: a.de, para: a.para, tipo: tipos[k].tipo, d, rotulo, inicio: s, fim: e, c1, c2 };
  });

  return { posicoes, largura: Math.ceil(largura), altura: Math.ceil(altura), arestas: rotas, faixas, vaos, camadas: camadas.map((c) => c.map((n) => n.id)) };
}

/**
 * Posições dos rótulos de aresta sem cobrir nós, outros rótulos nem (se der) as outras arestas. Para cada aresta,
 * tenta pontos ao longo da curva e deslocamentos para o lado; fica com o primeiro livre ou o de menor custo.
 */
export function placeLabels(L: LayoutResult, sizes: (LabelSize | null)[], options: { direcao?: "LR" | "TB" } = {}): (Pt | null)[] {
  const LR = (options.direcao || "LR") === "LR";
  const folga = 3;
  const PESO_ARESTA = 40;
  type Rect = { x1: number; y1: number; x2: number; y2: number };
  const obst: Rect[] = Object.values(L.posicoes).map((p) => ({ x1: p.x - folga, y1: p.y - folga, x2: p.x + p.largura + folga, y2: p.y + p.altura + folga }));
  const colocados: Rect[] = [];
  const area = (a: Rect, b: Rect) => Math.max(0, Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1)) * Math.max(0, Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1));
  const bez = (r: LayoutRoute, t: number): Pt => {
    const u = 1 - t;
    const s = r.inicio!;
    const e = r.fim!;
    return {
      x: u * u * u * s.x + 3 * u * u * t * r.c1!.x + 3 * u * t * t * r.c2!.x + t * t * t * e.x,
      y: u * u * u * s.y + 3 * u * u * t * r.c1!.y + 3 * u * t * t * r.c2!.y + t * t * t * e.y,
    };
  };
  const amostras = L.arestas.map((r) => (r.c1 ? Array.from({ length: 19 }, (_, i) => bez(r, (i + 1) / 20)) : []));
  const custo = (r: Rect, k: number) => {
    let v = obst.concat(colocados).reduce((s, b) => s + 8 * area(r, b), 0);
    amostras.forEach((pts, j) => {
      if (j === k) return;
      for (const p of pts) if (p.x > r.x1 && p.x < r.x2 && p.y > r.y1 && p.y < r.y2) v += PESO_ARESTA;
    });
    return v;
  };
  const r1 = (v: number) => Math.round(v * 10) / 10;
  return L.arestas.map((r, k) => {
    const tam = sizes[k];
    if (tam == null) return null;
    const w = tam.largura;
    const alt = tam.altura;
    const pontos = r.c1 ? [0.5, 0.38, 0.62, 0.28, 0.72, 0.2, 0.8].map((t) => bez(r, t)) : [r.rotulo];
    const cruzado = LR
      ? [[0, -(alt / 2 + 6)], [0, alt / 2 + 6], [0, -(alt + 12)], [0, alt + 12]]
      : [[w / 2 + 8, 0], [-(w / 2 + 8), 0], [w + 16, 0], [-(w + 16), 0]];
    const principal = LR ? [[w / 2 + 8, 0], [-(w / 2 + 8), 0]] : [[0, alt + 6], [0, -(alt + 6)], [0, 2 * alt + 12], [0, -(2 * alt + 12)]];
    const lado = LR ? [[0, 0], ...cruzado, ...principal] : [[0, 0], ...principal, ...cruzado];
    let melhor: { v: number; c: Pt; ret: Rect } | null = null;
    busca: for (const [dx, dy] of lado) {
      for (const p of pontos) {
        const c = { x: Math.min(Math.max(p.x + dx, w / 2), Math.max(w / 2, L.largura - w / 2)), y: Math.min(Math.max(p.y + dy, alt / 2), Math.max(alt / 2, L.altura - alt / 2)) };
        const ret = { x1: c.x - w / 2, y1: c.y - alt / 2, x2: c.x + w / 2, y2: c.y + alt / 2 };
        const v = custo(ret, k);
        if (!melhor || v < melhor.v) melhor = { v, c, ret };
        if (v === 0) break busca;
      }
    }
    colocados.push(melhor!.ret);
    return { x: r1(melhor!.c.x), y: r1(melhor!.c.y) };
  });
}
