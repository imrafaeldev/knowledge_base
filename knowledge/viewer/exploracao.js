/* Exploração do grafo: impacto, caminho e vizinhança a dois saltos (design.md D7 e D8).
 * Funções puras sobre os dados reais; rodam no navegador e no Node (testes). */
(function (raiz) {
  "use strict";

  const CATEGORIA = {
    "depende-de": "dependencia", chama: "dependencia", consome: "dependencia", "persiste-em": "dependencia",
    publica: "producao", expoe: "producao",
    "parte-de": "estrutura", implementa: "estrutura",
    "aplica-regra": "conhecimento", "decidido-por": "conhecimento", "documentado-em": "conhecimento",
    "relacionado-a": "contextual", substitui: "contextual",
  };

  // DO: mudança no destino afeta a origem; OD: mudança na origem afeta o destino.
  const PROPAGACAO = {
    "depende-de": "DO", chama: "DO", consome: "DO", "persiste-em": "DO", implementa: "DO",
    "aplica-regra": "DO", "decidido-por": "DO",
    "parte-de": "OD", "documentado-em": "OD",
    publica: "AMBOS", expoe: "AMBOS",
    "relacionado-a": "NENHUM", substitui: "NENHUM",
  };

  function tiposPadraoImpacto() {
    return Object.keys(PROPAGACAO).filter((t) => PROPAGACAO[t] !== "NENHUM");
  }

  function indice(grafo) {
    const nos = new Map(grafo.nos.map((n) => [n.id, n]));
    const arestasPorNo = new Map(grafo.nos.map((n) => [n.id, []]));
    for (const a of grafo.arestas) {
      if (arestasPorNo.has(a.origem)) arestasPorNo.get(a.origem).push(a);
      if (a.destino !== a.origem && arestasPorNo.has(a.destino)) arestasPorNo.get(a.destino).push(a);
    }
    return { nos, arestasPorNo };
  }

  function utilizavel(idx, a, incl) {
    if (!incl && a.ciclo && a.ciclo.status === "obsoleto") return false;
    const o = idx.nos.get(a.origem);
    const d = idx.nos.get(a.destino);
    if (!o || !d) return false;
    if (!incl && (o.ciclo.status === "obsoleto" || d.ciclo.status === "obsoleto")) return false;
    return a.origem !== a.destino;
  }

  function impacto(idx, id, opc) {
    const o = opc || {};
    const sentido = o.sentido === "dependencias" ? "dependencias" : "impactados";
    const prof = Math.max(1, Math.min(6, Math.floor(o.prof == null ? 3 : o.prof)));
    const permitidos = new Set(o.tipos || tiposPadraoImpacto());
    const incl = !!o.incluirObsoletos;

    function proximos(no) {
      const out = [];
      for (const a of idx.arestasPorNo.get(no) || []) {
        if (!permitidos.has(a.tipo) || !utilizavel(idx, a, incl)) continue;
        let p = PROPAGACAO[a.tipo] || "AMBOS";
        if (p === "NENHUM") p = "AMBOS";
        const eDest = a.destino === no;
        const eOrig = a.origem === no;
        if (sentido === "impactados") {
          if (eDest && (p === "DO" || p === "AMBOS")) out.push({ v: a.origem, a });
          if (eOrig && (p === "OD" || p === "AMBOS")) out.push({ v: a.destino, a });
        } else {
          if (eOrig && (p === "DO" || p === "AMBOS")) out.push({ v: a.destino, a });
          if (eDest && (p === "OD" || p === "AMBOS")) out.push({ v: a.origem, a });
        }
      }
      return out;
    }

    const nos = new Map();
    const visitados = new Set([id]);
    let fronteira = [id];
    let d = 0;
    while (fronteira.length && d < prof) {
      d++;
      const prox = [];
      for (const u of fronteira) {
        for (const e of proximos(u)) {
          if (visitados.has(e.v)) continue;
          visitados.add(e.v);
          nos.set(e.v, { prof: d, pred: u, aresta: e.a });
          prox.push(e.v);
        }
      }
      prox.sort();
      fronteira = prox;
    }
    let truncado = false;
    if (d >= prof) {
      for (const u of fronteira) {
        if (proximos(u).some((e) => !visitados.has(e.v))) { truncado = true; break; }
      }
    }
    return { raiz: id, sentido, prof, nos, truncado };
  }

  /** Cadeia de ids do nó até a raiz (ex.: C → A → B). */
  function cadeiaAteRaiz(res, id) {
    const out = [id];
    let atual = id;
    while (res.nos.has(atual)) { atual = res.nos.get(atual).pred; out.push(atual); }
    return out;
  }

  function procurar(idx, de, para, direcionado, incl) {
    function vizinhos(u) {
      const out = [];
      for (const a of idx.arestasPorNo.get(u) || []) {
        if (!utilizavel(idx, a, incl)) continue;
        if (a.origem === u) out.push({ v: a.destino, a, contra: false });
        else if (!direcionado && a.destino === u) out.push({ v: a.origem, a, contra: true });
      }
      return out;
    }
    const dist = new Map([[de, 0]]);
    let nivel = [de];
    const niveis = [nivel];
    while (nivel.length && !dist.has(para)) {
      const prox = [];
      for (const u of nivel) {
        for (const e of vizinhos(u)) {
          if (dist.has(e.v)) continue;
          dist.set(e.v, dist.get(u) + 1);
          prox.push(e.v);
        }
      }
      prox.sort();
      nivel = prox;
      if (nivel.length) niveis.push(nivel);
    }
    if (!dist.has(para)) return null;
    const melhor = new Map([[de, { score: 0 }]]);
    for (const lvl of niveis) {
      for (const u of lvl) {
        const bu = melhor.get(u);
        if (!bu) continue;
        for (const e of vizinhos(u)) {
          if (dist.get(e.v) !== dist.get(u) + 1) continue;
          const s = bu.score + (e.a.proximidade || 0);
          const bv = melhor.get(e.v);
          const melhora = !bv || s > bv.score + 1e-9 ||
            (Math.abs(s - bv.score) <= 1e-9 && (u < bv.pred || (u === bv.pred && e.a.id < bv.a.id)));
          if (melhora) melhor.set(e.v, { score: s, pred: u, a: e.a, contra: e.contra });
        }
      }
    }
    const passos = [];
    let atual = para;
    while (atual !== de) {
      const b = melhor.get(atual);
      passos.unshift({ aresta: b.a, de: b.pred, para: atual, contramao: b.contra });
      atual = b.pred;
    }
    return passos;
  }

  function caminho(idx, de, para, opc) {
    const incl = !!(opc && opc.incluirObsoletos);
    const vazio = { tipo: null, passos: [], nos: [] };
    if (!idx.nos.has(de) || !idx.nos.has(para)) return vazio;
    if (de === para) return { tipo: "direcionado", passos: [], nos: [de] };
    for (const dir of [true, false]) {
      const passos = procurar(idx, de, para, dir, incl);
      if (passos) return { tipo: dir ? "direcionado" : "nao-direcionado", passos, nos: [de, ...passos.map((p) => p.para)] };
    }
    return vazio;
  }

  /** Até `limite` entidades a dois saltos (sem os vizinhos diretos), com o vizinho intermediário. */
  function vizinhos2saltos(idx, id, limite) {
    const max = limite == null ? 10 : limite;
    const diretos = new Map();
    for (const a of idx.arestasPorNo.get(id) || []) {
      if (!utilizavel(idx, a, false)) continue;
      const v = a.origem === id ? a.destino : a.origem;
      const p = a.proximidade || 0;
      if (!diretos.has(v) || diretos.get(v) < p) diretos.set(v, p);
    }
    const cand = new Map();
    for (const [d, pd] of diretos) {
      for (const a of idx.arestasPorNo.get(d) || []) {
        if (!utilizavel(idx, a, false)) continue;
        const w = a.origem === d ? a.destino : a.origem;
        if (w === id || diretos.has(w)) continue;
        const s = pd * (a.proximidade || 0);
        const c = cand.get(w);
        if (!c || s > c.score || (s === c.score && d < c.via)) cand.set(w, { id: w, via: d, score: s });
      }
    }
    return [...cand.values()].sort((x, y) => y.score - x.score || (x.id < y.id ? -1 : 1)).slice(0, max);
  }

  const api = { CATEGORIA, PROPAGACAO, tiposPadraoImpacto, indice, impacto, cadeiaAteRaiz, caminho, vizinhos2saltos };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KG = raiz.KG || {};
  Object.assign(raiz.KG, api);
})(typeof window !== "undefined" ? window : globalThis);
