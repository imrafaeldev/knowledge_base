/* Busca unificada (nós, canvases e seções): espelho de scripts/kglib/busca.py — mantenha os dois alinhados.
 * A paridade (ids, ordem, pontuação, trechos, seções e termos ausentes) é verificada por tests/viewer/test_viewer.mjs
 * com tests/fixtures/kg_busca.json. Spec: grafo-conhecimento/busca; decisões em busca-unificada/design.md (D1–D6). */
(function (raiz) {
  "use strict";

  const CONFIG = {
    pesos: {
      no: { titulo: 5, apelidos: 5, tags: 4, id: 3, resumo: 2, detalhes: 1, arestas: 1 },
      canvas: { titulo: 5, tags: 4, descricao: 2, conteudo: 1 },
      secao: { titulo: 3, conteudo: 1 },
    },
    expansao: { exato: 1.0, sinonimo: 0.8, prefixo: 0.6, correcao: 0.4 },
    b: 0.75,
    k1: 1.2,
    bonusExato: 1.5,
    centralidade: 0.05,
    trecho: 160,
    trechoAntes: 40,
    secoesMax: 3,
  };

  const CAMPOS_TRECHO = {
    no: ["resumo", "detalhes", "arestas", "apelidos", "titulo", "tags"],
    canvas: ["descricao", "conteudo", "titulo", "tags"],
    secao: ["conteudo", "titulo"],
  };

  // radical: plurais PT/EN (design D3). [sufixo, troca, tamanho mínimo]
  const REGRAS_RADICAL = [
    ["coes", "cao", 5], ["oes", "ao", 5], ["aes", "ao", 5], ["ais", "al", 5], ["eis", "el", 5],
    ["ies", "y", 5], ["gens", "gem", 5], ["ores", "or", 5], ["ares", "ar", 5], ["sses", "ss", 5],
  ];

  function normalizar(texto) {
    return (texto || "").normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
  }

  function termos(consulta) {
    return normalizar(consulta).match(/[a-z0-9]+/g) || [];
  }

  function radical(t) {
    if (t.length < 4) return t;
    for (const [suf, troca, minimo] of REGRAS_RADICAL) {
      if (t.endsWith(suf)) return t.length >= minimo ? t.slice(0, -suf.length) + troca : t;
    }
    if (t.endsWith("s") && !t.endsWith("ss") && !t.endsWith("us") && !t.endsWith("is")) return t.slice(0, -1);
    return t;
  }

  const RADICAIS = new Map();
  function radicalCache(t) {
    let r = RADICAIS.get(t);
    if (r === undefined) { r = radical(t); RADICAIS.set(t, r); }
    return r;
  }

  function radicais(texto) {
    return termos(texto).map(radicalCache);
  }

  /** Radicais contados (Map) e o total de termos. */
  function contar(texto) {
    const cont = new Map();
    const ts = termos(texto);
    for (const t of ts) {
      const r = radicalCache(t);
      cont.set(r, (cont.get(r) || 0) + 1);
    }
    return { cont, total: ts.length };
  }

  /** Distância OSA (Damerau restrita) limitada: devolve limite + 1 quando passa do limite. */
  function distancia(a, b, limite) {
    const la = a.length, lb = b.length;
    if (Math.abs(la - lb) > limite) return limite + 1;
    let ant2 = null;
    let ant = Array.from({ length: lb + 1 }, (_, j) => j);
    for (let i = 1; i <= la; i++) {
      const atual = new Array(lb + 1).fill(0);
      atual[0] = i;
      let menor = i;
      for (let j = 1; j <= lb; j++) {
        const custo = a[i - 1] === b[j - 1] ? 0 : 1;
        let v = Math.min(ant[j] + 1, atual[j - 1] + 1, ant[j - 1] + custo);
        if (ant2 !== null && i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) v = Math.min(v, ant2[j - 2] + 1);
        atual[j] = v;
        menor = Math.min(menor, v);
      }
      if (menor > limite) return limite + 1;
      ant2 = ant;
      ant = atual;
    }
    return ant[lb] <= limite ? ant[lb] : limite + 1;
  }

  function arredondar(x) {
    return Math.floor(x * 10000 + 0.5) / 10000;
  }

  // ---------------------------------------------------------------- ciclo e filtros

  function paraData(v) {
    return v instanceof Date ? v : new Date(v);
  }

  function estaVencido(item, agora) {
    const c = item.ciclo;
    if (c.status === "obsoleto") return false;
    return new Date(c.proximaRevisao) <= paraData(agora || new Date());
  }

  function statusEfetivo(item, agora) {
    const s = item.ciclo.status;
    if (s === "obsoleto" || s === "suspeito") return s;
    return estaVencido(item, agora) ? "vencido" : "ativo";
  }

  function repos(item) {
    const r = new Set();
    for (const f of item.fontes || []) if (f.repo) r.add(f.repo);
    return r;
  }

  const SEM_DOMINIO = "sem-dominio";

  /** Domínio do nó para filtros e contagens ("sem-dominio" quando ausente). */
  function dominioDe(no) {
    return no.dominio || SEM_DOMINIO;
  }

  function intersecta(lista, conjunto) {
    for (const x of lista) if (conjunto.has(x)) return true;
    return false;
  }

  function passaFiltros(no, agora, f) {
    const st = statusEfetivo(no, agora);
    if (f.status && f.status.length) {
      if (!f.status.includes(st)) return false;
    } else if ((st === "obsoleto" || no.consolidadoEm) && !f.incluir_obsoletos) {
      return false;
    }
    if (f.tipos && f.tipos.length && !f.tipos.includes(no.tipo)) return false;
    if (f.tags && f.tags.length && !intersecta(f.tags, new Set(no.tags || []))) return false;
    if (f.repos && f.repos.length && !intersecta(f.repos, repos(no))) return false;
    if (f.dominios && f.dominios.length && !f.dominios.includes(dominioDe(no))) return false;
    return true;
  }

  function cmp(a, b) {
    return a < b ? -1 : a > b ? 1 : 0;
  }

  // ---------------------------------------------------------------- corpus

  function mapaSinonimos(grupos) {
    const mapa = new Map();
    for (const g of grupos || []) {
      const membros = [];
      for (const termo of g) {
        const ts = radicais(termo);
        if (ts.length === 1 && !membros.includes(ts[0])) membros.push(ts[0]);
      }
      for (const m of membros) {
        if (!mapa.has(m)) mapa.set(m, new Set());
        for (const x of membros) if (x !== m) mapa.get(m).add(x);
      }
    }
    const saida = new Map();
    for (const [k, v] of mapa) saida.set(k, [...v].sort(cmp));
    return saida;
  }

  function documento(natureza, id, textos) {
    const contagens = {}, tamanhos = {};
    for (const campo of Object.keys(CONFIG.pesos[natureza])) {
      const { cont, total } = contar(textos[campo] || "");
      contagens[campo] = cont;
      tamanhos[campo] = total;
    }
    return { natureza, id, textos, contagens, tamanhos };
  }

  /** Monta o corpus em memória. canvases: lista no formato de canvas/textos.json. */
  function corpus(grafo, canvases, sinonimos, incluirObsoletos) {
    // absorvidos por uma síntese de tarefa (consolidadoEm) ficam fora como os obsoletos (paridade com busca.py)
    const nosAtivos = grafo.nos.filter((n) => incluirObsoletos || (n.ciclo.status !== "obsoleto" && !n.consolidadoEm));
    const desc = new Map(grafo.nos.map((n) => [n.id, []]));
    const grau = new Map(grafo.nos.map((n) => [n.id, 0]));
    for (const a of grafo.arestas) {
      const obsoleta = a.ciclo.status === "obsoleto";
      for (const ext of [a.origem, a.destino]) {
        if (!desc.has(ext)) continue;
        if (!obsoleta) grau.set(ext, grau.get(ext) + 1);
        if (!obsoleta || incluirObsoletos) desc.get(ext).push(a.descricao || "");
      }
    }
    const docs = [];
    for (const n of nosAtivos) {
      const d = documento("no", n.id, {
        titulo: n.titulo || "",
        apelidos: (n.apelidos || []).join(" · "),
        tags: (n.tags || []).join(" "),
        id: n.id,
        resumo: n.resumo || "",
        detalhes: n.detalhes || "",
        arestas: desc.get(n.id).join(" · "),
      });
      d.item = n;
      d.grau = grau.get(n.id);
      d.nivel = n.ciclo.nivel;
      const slug = n.id.includes(":") ? n.id.slice(n.id.indexOf(":") + 1) : n.id;
      d.exatos = [radicais(n.titulo || ""), radicais(slug)].concat((n.apelidos || []).map(radicais));
      docs.push(d);
    }
    for (const c of canvases || []) {
      const secoes = c.secoes || [];
      const conteudo = [c.texto || ""].concat(secoes.map((s) => s.texto || "")).join(" ").replace(/^ +| +$/g, "");
      const d = documento("canvas", c.id, {
        titulo: c.titulo || "", tags: (c.tags || []).join(" "), descricao: c.descricao || "", conteudo,
      });
      d.item = c;
      d.grau = 0;
      d.nivel = 0;
      d.exatos = [radicais(c.titulo || ""), radicais(c.id)];
      d.secoes = secoes.map((s) => documento("secao", s.id || "", { titulo: s.titulo || "", conteudo: s.texto || "" }));
      docs.push(d);
    }
    const vocab = new Set();
    const medias = new Map();
    for (const natureza of Object.keys(CONFIG.pesos)) {
      let alvos = natureza === "secao" ? docs.flatMap((d) => d.secoes || []) : docs;
      alvos = alvos.filter((d) => d.natureza === natureza);
      for (const campo of Object.keys(CONFIG.pesos[natureza])) {
        const tams = alvos.map((d) => d.tamanhos[campo]).filter((t) => t > 0);
        medias.set(natureza + "|" + campo, tams.length ? tams.reduce((x, y) => x + y, 0) / tams.length : 0);
      }
      for (const d of alvos) for (const cont of Object.values(d.contagens)) for (const t of cont.keys()) vocab.add(t);
    }
    return { docs, vocab: [...vocab].sort(cmp), medias, sinonimos: mapaSinonimos(sinonimos), incluirObsoletos: !!incluirObsoletos };
  }

  // ---------------------------------------------------------------- pontuação

  function bissecta(lista, x) {
    let lo = 0, hi = lista.length;
    while (lo < hi) {
      const m = (lo + hi) >> 1;
      if (lista[m] < x) lo = m + 1; else hi = m;
    }
    return lo;
  }

  /** [[termo do vocabulário, peso]] em ordem do termo, para o termo q (já em radical). Design D4. */
  function expandir(cp, q) {
    const pesos = CONFIG.expansao;
    const vocab = cp.vocab;
    const exp = new Map();
    const por = (t, w) => { if (w > (exp.get(t) || 0)) exp.set(t, w); };
    const i = bissecta(vocab, q);
    if (i < vocab.length && vocab[i] === q) por(q, pesos.exato);
    for (const s of cp.sinonimos.get(q) || []) {
      const j = bissecta(vocab, s);
      if (j < vocab.length && vocab[j] === s) por(s, pesos.sinonimo);
    }
    if (q.length >= 3) {
      for (let j = i; j < vocab.length && vocab[j].startsWith(q); j++) if (vocab[j] !== q) por(vocab[j], pesos.prefixo);
    }
    if (q.length >= 4) {
      const k = q.length <= 7 ? 1 : 2;
      for (let j = bissecta(vocab, q[0]); j < vocab.length && vocab[j][0] === q[0]; j++) {
        const t = vocab[j];
        if (t !== q && Math.abs(t.length - q.length) <= k && distancia(q, t, k) <= k) por(t, pesos.correcao);
      }
    }
    return [...exp.entries()].sort((a, b) => cmp(a[0], b[0]));
  }

  function tfn(doc, exp, medias) {
    const natureza = doc.natureza;
    const b = CONFIG.b;
    let total = 0;
    for (const [campo, peso] of Object.entries(CONFIG.pesos[natureza])) {
      const cont = doc.contagens[campo];
      if (!cont.size) continue;
      let tf = 0;
      for (const [t, w] of exp) {
        const n = cont.get(t);
        if (n) tf += w * n;
      }
      if (tf > 0) {
        const media = medias.get(natureza + "|" + campo) || 1;
        total += peso * tf / (1 - b + b * doc.tamanhos[campo] / media);
      }
    }
    return total;
  }

  function saturar(idf, v) {
    const k1 = CONFIG.k1;
    return idf * v * (k1 + 1) / (v + k1);
  }

  function prepararConsulta(cp, consulta) {
    const vistos = new Set(), qs = [];
    for (const t of termos(consulta)) {
      const r = radical(t);
      if (vistos.has(r)) continue;
      vistos.add(r);
      qs.push({ termo: t, radical: r, exp: expandir(cp, r) });
    }
    return qs;
  }

  function mesmaLista(a, b) {
    return a.length === b.length && a.every((x, i) => x === b[i]);
  }

  /** Candidatos que casam com ao menos um termo (sem filtros). Design D1/D5. */
  function pontuar(cp, consulta) {
    const qs = prepararConsulta(cp, consulta);
    const docs = cp.docs;
    const vazia = !(consulta || "").trim();
    if (!qs.length) {
      return { termos: qs, candidatos: vazia ? docs.map((d) => ({ doc: d, cobertura: 0, cobertos: [], pontuacao: 0 })) : [] };
    }
    const nDocs = docs.length;
    const tfns = qs.map((q) => {
      const linha = docs.map((d) => (q.exp.length ? tfn(d, q.exp, cp.medias) : 0));
      const df = linha.filter((v) => v > 0).length;
      q.idf = Math.log(1 + (nDocs - df + 0.5) / (df + 0.5));
      return linha;
    });
    const alvo = qs.map((q) => q.radical);
    const cands = [];
    docs.forEach((d, i) => {
      const cobertos = [];
      for (let j = 0; j < qs.length; j++) if (tfns[j][i] > 0) cobertos.push(j);
      if (!cobertos.length) return;
      let s = 0;
      for (const j of cobertos) s += saturar(qs[j].idf, tfns[j][i]);
      if (d.exatos.some((e) => mesmaLista(e, alvo))) s *= CONFIG.bonusExato;
      if (d.natureza === "no") s *= 1 + CONFIG.centralidade * Math.log(1 + d.grau);
      cands.push({ doc: d, cobertura: cobertos.length, cobertos, pontuacao: arredondar(s) });
    });
    return { termos: qs, candidatos: cands };
  }

  // ---------------------------------------------------------------- trechos (em code points, como o Python)

  const PALAVRA = new Map();
  function ehPalavra(c) {
    let v = PALAVRA.get(c);
    if (v === undefined) { v = /^[a-z0-9]+$/.test(normalizar(c)); PALAVRA.set(c, v); }
    return v;
  }

  function palavras(cps) {
    const marcas = cps.map(ehPalavra);
    const saida = [];
    let ini = null;
    for (let i = 0; i <= cps.length; i++) {
      const m = i < cps.length && marcas[i];
      if (m && ini === null) ini = i;
      else if (!m && ini !== null) {
        saida.push([ini, i, radicalCache(normalizar(cps.slice(ini, i).join("")))]);
        ini = null;
      }
    }
    return { palavras: saida, marcas };
  }

  function cortar(n, iniAlvo, marcas) {
    const tam = CONFIG.trecho;
    if (n <= tam) return [0, n];
    let ini = Math.max(0, iniAlvo - CONFIG.trechoAntes);
    while (ini > 0 && ini < n && marcas[ini - 1] && marcas[ini]) ini++;
    while (ini > 0 && ini < iniAlvo && !marcas[ini]) ini++;
    let fim = Math.min(n, ini + tam);
    while (fim > ini && fim < n && marcas[fim - 1] && marcas[fim]) fim--;
    return [ini, fim];
  }

  /** Segmentos [{t, m}] do trecho (m = palavra casada) — a página monta o destaque sem HTML. */
  function segmentosTrecho(texto, alvos) {
    const cps = Array.from((texto || "").replace(/[ \t\n\r\f\v]+/g, " ").replace(/^ +| +$/g, ""));
    const { palavras: ps, marcas } = palavras(cps);
    const casadas = ps.filter((p) => alvos.has(p[2]));
    const [ini, fim] = cortar(cps.length, casadas.length ? casadas[0][0] : 0, marcas);
    const segs = [];
    let pos = ini;
    for (const [a, b] of casadas) {
      if (a < ini || b > fim) continue;
      segs.push({ t: cps.slice(pos, a).join(""), m: false });
      segs.push({ t: cps.slice(a, b).join(""), m: true });
      pos = b;
    }
    segs.push({ t: cps.slice(pos, fim).join(""), m: false });
    // mesmo strip(" ") do Python sobre o corpo, depois as reticências
    const primeiro = segs.find((s) => s.t !== "");
    if (primeiro && !primeiro.m) primeiro.t = primeiro.t.replace(/^ +/, "");
    const ultimo = [...segs].reverse().find((s) => s.t !== "");
    if (ultimo && !ultimo.m) ultimo.t = ultimo.t.replace(/ +$/, "");
    const saida = segs.filter((s) => s.t !== "");
    if (ini > 0) saida.unshift({ t: "…", m: false });
    if (fim < cps.length) saida.push({ t: "…", m: false });
    return saida;
  }

  function textoTrecho(segs) {
    return segs.map((s) => (s.m ? "«" + s.t + "»" : s.t)).join("");
  }

  function escolherTrecho(doc, qs) {
    const natureza = doc.natureza;
    let melhor = null, melhorN = 0;
    for (const campo of CAMPOS_TRECHO[natureza]) {
      const cont = doc.contagens[campo];
      const n = qs.filter((q) => q.exp.some(([t]) => cont.has(t))).length;
      if (n > melhorN) { melhor = campo; melhorN = n; }
    }
    if (melhor === null) {
      const campo = { no: "resumo", canvas: "descricao", secao: "conteudo" }[natureza];
      return { segs: segmentosTrecho(doc.textos[campo] || "", new Set()), campo };
    }
    const alvos = new Set();
    for (const q of qs) for (const [t] of q.exp) alvos.add(t);
    return { segs: segmentosTrecho(doc.textos[melhor], alvos), campo: melhor };
  }

  // ---------------------------------------------------------------- seleção

  const FILTROS_DE_NO = ["tipos", "repos", "status", "dominios"];

  function passa(doc, agora, f) {
    const natureza = doc.natureza;
    if (f.natureza && f.natureza.length && !f.natureza.includes(natureza)) return false;
    if (natureza === "canvas") {
      if (FILTROS_DE_NO.some((k) => f[k] && f[k].length)) return false;
      return !(f.tags && f.tags.length) || intersecta(f.tags, new Set(doc.item.tags || []));
    }
    return passaFiltros(doc.item, agora, { tipos: f.tipos, tags: f.tags, repos: f.repos, status: f.status,
      dominios: f.dominios, incluir_obsoletos: true });
  }

  function secoesCasadas(cp, doc, qs) {
    if (!qs.length) return [];
    const lista = [];
    (doc.secoes || []).forEach((s, idx) => {
      let cobertos = 0, total = 0;
      for (const q of qs) {
        const v = q.exp.length ? tfn(s, q.exp, cp.medias) : 0;
        if (v > 0) { cobertos++; total += saturar(q.idf, v); }
      }
      if (cobertos) lista.push([cobertos, arredondar(total), idx, s]);
    });
    lista.sort((a, b) => b[0] - a[0] || b[1] - a[1] || a[2] - b[2]);
    return lista.slice(0, CONFIG.secoesMax).map(([, , , s]) => {
      const { segs } = escolherTrecho(s, qs);
      return { id: s.id, titulo: s.textos.titulo, trecho: textoTrecho(segs), segmentos: segs,
        link: "#c=" + doc.id + "&secao=" + s.id };
    });
  }

  function resultado(cp, cand, qs, agora) {
    const doc = cand.doc;
    const { segs, campo } = escolherTrecho(doc, qs);
    const base = { pontuacao: cand.pontuacao, trecho: textoTrecho(segs), segmentos: segs, campoTrecho: campo, cobertura: cand.cobertura };
    if (doc.natureza === "no") {
      const no = doc.item;
      return { natureza: "no", id: no.id, tipo: no.tipo, titulo: no.titulo, resumo: no.resumo,
        status: statusEfetivo(no, agora), vencido: estaVencido(no, agora), nivel: no.ciclo.nivel,
        dominio: no.dominio || null, ...base, link: "#sel=" + no.id };
    }
    const c = doc.item;
    return { natureza: "canvas", id: c.id, titulo: c.titulo || "", resumo: c.descricao || "", estado: c.estado || "atual",
      tags: c.tags || [], nos: c.nos || [], ...base, link: "#c=" + c.id, secoes: secoesCasadas(cp, doc, qs) };
  }

  /** Filtros + regra "todos os termos primeiro, parciais quando faltar", sem montar trechos (facetas da página). */
  function selecionarDocs(pontuados, filtros, agora) {
    const f = filtros || {};
    agora = agora || new Date();
    const nq = pontuados.termos.length;
    let cands = pontuados.candidatos.filter((c) => passa(c.doc, agora, f));
    const maxcob = cands.reduce((m, c) => Math.max(m, c.cobertura), 0);
    if (nq && maxcob === nq) cands = cands.filter((c) => c.cobertura === nq);
    const cobertos = new Set();
    for (const c of cands) for (const j of c.cobertos) cobertos.add(j);
    cands = cands.slice().sort((a, b) => b.cobertura - a.cobertura || b.pontuacao - a.pontuacao
      || b.doc.nivel - a.doc.nivel || cmp(a.doc.id, b.doc.id));
    return { cands, cobertos, parcial: !!nq && maxcob < nq };
  }

  /** Aplica filtros e a regra "todos os termos primeiro, parciais quando faltar"; monta o envelope. */
  function selecionar(cp, pontuados, filtros, limite, agora) {
    agora = agora || new Date();
    const qs = pontuados.termos;
    const sel = selecionarDocs(pontuados, filtros, agora);
    let cands = sel.cands;
    const total = cands.length;
    if (limite != null && limite !== Infinity) cands = cands.slice(0, limite);
    return {
      resultados: cands.map((c) => resultado(cp, c, qs, agora)),
      termosAusentes: qs.filter((_, j) => !sel.cobertos.has(j)).map((q) => q.termo),
      parcial: sel.parcial,
      total,
    };
  }

  // corpus memorizado por grafo (o visualizador monta uma vez por carga)
  const MEMO = new WeakMap();
  function corpusDe(grafo, canvases, sinonimos, incluirObsoletos) {
    let porGrafo = MEMO.get(grafo);
    if (!porGrafo) { porGrafo = new Map(); MEMO.set(grafo, porGrafo); }
    const chave = incluirObsoletos ? "com" : "sem";
    const atual = porGrafo.get(chave);
    if (atual && atual.canvases === canvases && atual.sinonimos === sinonimos) return atual.cp;
    const cp = corpus(grafo, canvases, sinonimos, incluirObsoletos);
    porGrafo.set(chave, { canvases, sinonimos, cp });
    return cp;
  }

  function filtrosDe(o) {
    const f = {};
    for (const k of ["natureza", "tipos", "tags", "repos", "status", "dominios"]) if (o[k] && o[k].length) f[k] = o[k];
    return f;
  }

  /** Busca unificada. opcoes: canvases, sinonimos, agora, limite (padrão 20; null/Infinity = todos),
   *  incluir_obsoletos e os filtros natureza, tipos, tags, repos, status, dominios. */
  function buscarTudo(grafo, consulta, opcoes) {
    const o = opcoes || {};
    const obsoletos = !!o.incluir_obsoletos || (o.status || []).includes("obsoleto");
    const cp = corpusDe(grafo, o.canvases || null, o.sinonimos || null, obsoletos);
    return selecionar(cp, pontuar(cp, consulta), filtrosDe(o), o.limite === undefined ? 20 : o.limite, o.agora);
  }

  /** Atalho: só nós, como lista (mesma pontuação da busca unificada sobre o mesmo corpus). */
  function buscar(grafo, consulta, opcoes) {
    return buscarTudo(grafo, consulta, { ...(opcoes || {}), natureza: ["no"] }).resultados;
  }

  /** Tarefa = tag com prefixo "tarefa-" (convenção do kg; a skill marca os nós com ela). */
  const ehTarefa = (t) => t.startsWith("tarefa-");
  const nomeTarefa = (t) => (ehTarefa(t) ? t.slice(7) : t);

  const api = {
    CONFIG, ehTarefa, nomeTarefa, normalizar, termos, radical, radicais, distancia, arredondar,
    corpus, corpusDe, pontuar, selecionar, selecionarDocs, buscarTudo, buscar, segmentosTrecho, textoTrecho,
    statusEfetivo, estaVencido, repos, dominioDe, SEM_DOMINIO,
  };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGBusca = api;
})(typeof window !== "undefined" ? window : globalThis);
