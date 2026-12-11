/* Índices, filtros e contagens (é o antigo calcularVisiveis, ampliado com contagem facetada). */
(function () {
  "use strict";
  const KG = window.KG;
  const { TEMA, estado, B } = KG;

  function indexar() {
    const g = estado.grafo;
    estado.nosPorId = new Map(g.nos.map((n) => [n.id, n]));
    estado.arestasPorNo = new Map(g.nos.map((n) => [n.id, []]));
    estado.grau = new Map(g.nos.map((n) => [n.id, 0]));
    for (const a of g.arestas) {
      for (const ext of [a.origem, a.destino]) {
        if (estado.arestasPorNo.has(ext)) {
          estado.arestasPorNo.get(ext).push(a);
          estado.grau.set(ext, estado.grau.get(ext) + 1);
        }
      }
    }
    estado.idx = KG.indice(g);
    estado.freqTags = KG.frequenciaTags(g.nos);
    // domínios: ordem do vocabulário define a cor (D7); "sem-dominio" por último
    estado.dominios = (estado.schema.dominios || []).map((d) => ({ ...d }));
    estado.lenteCtx = null; // contexto e faixas das lentes são refeitos a cada troca de dados
    estado.faixasLente = new Map();
    colorir();
    estado.dominioPorId = new Map(estado.dominios.map((d) => [d.id, d]));
    estado.corDominio = (id) => (estado.dominioPorId.get(id) || { cor: TEMA.domNenhum }).cor;
    estado.nomeDominio = (id) => (estado.dominioPorId.get(id) || { nome: "Sem domínio" }).nome;
    // saúde e relevância sobre os dados completos (D18)
    const graus = [...estado.grau.values()].sort((a, b) => a - b);
    const p90 = graus.length ? graus[Math.min(graus.length - 1, Math.floor(graus.length * 0.9))] : 0;
    estado.limiarAlto = Math.max(8, p90);
  }

  /** Estado de saúde e relevância de um nó (crítico, alto grau), sobre os dados completos. */
  function saudeNo(no) {
    const st = B.statusEfetivo(no, estado.agora);
    const alto = (estado.grau.get(no.id) || 0) >= estado.limiarAlto;
    const critico = alto && (st === "vencido" || st === "suspeito");
    return { st, alto, critico, selo: critico ? "critico" : st === "suspeito" ? "suspeito" : st === "vencido" ? "vencido" : null };
  }

  /** Contexto das lentes (agora, canvases, graus, ranking de autores), calculado uma vez por troca de dados. */
  function contextoLente() {
    if (!estado.lenteCtx) {
      estado.lenteCtx = window.KGLentes.criarContexto(estado.grafo.nos, { agora: estado.agora, canvasesPorNo: estado.canvasesPorNo, grau: estado.grau, statusEfetivo: B.statusEfetivo });
    }
    return estado.lenteCtx;
  }

  /** Faixa do nó na lente; o mapa de todos os nós é calculado uma vez por lente (não a cada quadro). */
  function faixaDoNo(no, lente) {
    if (!estado.faixasLente) estado.faixasLente = new Map();
    let m = estado.faixasLente.get(lente);
    if (!m) {
      const ctx = contextoLente();
      m = new Map(estado.grafo.nos.map((n) => [n.id, window.KGLentes.faixa(n, lente, ctx)]));
      estado.faixasLente.set(lente, m);
    }
    return m.get(no.id) || window.KGLentes.faixa(no, lente, contextoLente());
  }

  /** Faixas da lente na ordem da legenda, com a cor do tema ativo. */
  function faixasDaLente(lente) {
    const L = window.KGLentes;
    return L.faixasDe(lente, contextoLente(), estado.grafo.nos).map((x) => ({ ...x, corHex: L.corDaChave(x.cor, TEMA) }));
  }

  const lenteAtiva = (f) => !!f && !!f.lente && f.lente !== "tipo";

  /** Critérios de nó, cada um independente: permite contar facetas sem refazer o filtro inteiro. */
  function criterios(n, f) {
    const st = B.statusEfetivo(n, estado.agora);
    let vence = true;
    if (f.vence != null) {
      const limite = new Date(estado.agora.getTime() + f.vence * 86400000);
      vence = !(st === "obsoleto" || new Date(n.ciclo.proximaRevisao) > limite);
    }
    return {
      st,
      status: f.status.includes(st),
      tipos: !f.tipos.length || f.tipos.includes(n.tipo),
      tags: !f.tags.length || (n.tags || []).some((t) => f.tags.includes(t)),
      repos: !f.repos.length || [...B.repos(n)].some((r) => f.repos.includes(r)),
      dominios: !f.dominios || !f.dominios.length || f.dominios.includes(B.dominioDe(n)),
      faixa: !lenteAtiva(f) || !f.faixa || faixaDoNo(n, f.lente).ids.includes(f.faixa),
      resto: n.ciclo.nivel >= f.nivelMin && n.ciclo.nivel <= f.nivelMax && vence,
    };
  }

  function passaNo(n, f) {
    const c = criterios(n, f);
    return c.status && c.tipos && c.tags && c.repos && c.dominios && c.faixa && c.resto;
  }

  function passaAresta(a, f, visiveis) {
    if (!visiveis.has(a.origem) || !visiveis.has(a.destino)) return false;
    if (f.rel.length && !f.rel.includes(a.tipo)) return false;
    if (a.proximidade < f.prox) return false;
    const st = B.statusEfetivo(a, estado.agora);
    return st !== "obsoleto" || f.status.includes("obsoleto");
  }

  function calcularVisiveis(f) {
    let ids = estado.grafo.nos.filter((n) => passaNo(n, f)).map((n) => n.id);
    const total = ids.length;
    let cortado = false;
    if (ids.length > f.limite) {
      cortado = true;
      ids = ids.sort((a, b) => estado.grau.get(b) - estado.grau.get(a) || (a < b ? -1 : 1)).slice(0, f.limite);
    }
    const visiveis = new Set(ids);
    for (const id of estado.forcados) if (estado.nosPorId.has(id)) visiveis.add(id);
    const arestas = estado.grafo.arestas.filter((a) => passaAresta(a, f, visiveis));
    return { visiveis, arestas, total, cortado };
  }

  /** Motivo pelo qual um nó não está no canvas: filtro, limite, hub ou grupo recolhido. */
  function motivoOculto(id, f) {
    const no = estado.nosPorId.get(id);
    if (!no) return null;
    if (estado.ocultos.has(id)) return estado.ocultos.get(id);
    return passaNo(no, f) ? { tipo: "limite" } : { tipo: "filtro" };
  }

  /** Contagem facetada: quantos itens ficariam visíveis com cada valor, dados os demais filtros. */
  function contagens(f) {
    const res = { status: {}, tipos: {}, rel: {}, tags: {}, repos: {}, dominios: {}, faixa: {} };
    const comLente = lenteAtiva(f);
    const soma = (obj, k) => { obj[k] = (obj[k] || 0) + 1; };
    const ok = new Set();
    for (const n of estado.grafo.nos) {
      const c = criterios(n, f);
      const falhas = ["status", "tipos", "tags", "repos", "dominios", "faixa", "resto"].filter((k) => !c[k]);
      if (falhas.length === 0) {
        ok.add(n.id);
        soma(res.status, c.st); soma(res.tipos, n.tipo); soma(res.dominios, B.dominioDe(n));
        for (const t of n.tags || []) soma(res.tags, t);
        for (const r of B.repos(n)) soma(res.repos, r);
        if (comLente) for (const id of faixaDoNo(n, f.lente).ids) soma(res.faixa, id);
      } else if (falhas.length === 1) {
        const k = falhas[0];
        if (k === "status") soma(res.status, c.st);
        else if (k === "tipos") soma(res.tipos, n.tipo);
        else if (k === "tags") for (const t of n.tags || []) soma(res.tags, t);
        else if (k === "repos") for (const r of B.repos(n)) soma(res.repos, r);
        else if (k === "dominios") soma(res.dominios, B.dominioDe(n));
        else if (k === "faixa" && comLente) for (const id of faixaDoNo(n, f.lente).ids) soma(res.faixa, id);
      }
    }
    for (const a of estado.grafo.arestas) {
      if (!ok.has(a.origem) || !ok.has(a.destino) || a.proximidade < f.prox) continue;
      if (B.statusEfetivo(a, estado.agora) === "obsoleto" && !f.status.includes("obsoleto")) continue;
      soma(res.rel, a.tipo);
    }
    return res;
  }

  /** Cores por tipo e por domínio a partir do tema ativo; refeito a cada troca de tema. */
  function colorir() {
    // as cores por tipo vêm da lente "tipo" (lentes.js); as demais lentes resolvem a cor da faixa na hora de pintar
    estado.schema.tiposNo.forEach((t) => { estado.corTipo[t] = window.KGLentes.corDaChave("tipo:" + t, TEMA); });
    estado.dominios.forEach((d, i) => { d.cor = TEMA.dom[i % TEMA.dom.length]; });
  }

  /** Cor do nó na lente ativa (token do tema); para a lente tipo é a cor do tipo. */
  function corDoNo(no, lente) { return window.KGLentes.corDaChave(faixaDoNo(no, lente).cor, TEMA); }

  Object.assign(KG, { corDoNo, indexar, colorir, contextoLente, faixaDoNo, faixasDaLente, lenteAtiva, saudeNo, passaNo, passaAresta, calcularVisiveis, motivoOculto, contagens });
})();
