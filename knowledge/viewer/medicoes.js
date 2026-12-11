/* Resolução da consulta `medicoes` de um bloco visual (spec conhecimento-canvas/documento,
 * "Gráfico alimentado por medições"). Paridade verificada com o Python (`scripts/kglib/medicoes.py`)
 * pela fixture `tests/fixtures/kg_medicoes.json`. Só leitura: recebe o grafo e o schema já carregados. */
(function (raiz) {
  "use strict";

  const dia = (em) => String(em).slice(0, 10);
  const slug = (t) => String(t).normalize("NFD").replace(/[\u0300-\u036f]/g, "")
    .toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");

  function obterMetrica(schema, id) {
    return ((schema && schema.metricas) || []).find((m) => m.id === id) || null;
  }

  /** Séries por alvo com os filtros da consulta; nós obsoletos ficam de fora salvo incluir_obsoletos. */
  function consultar(consulta, g, schema) {
    const metrica = obterMetrica(schema, consulta.metrica);
    const alvos = consulta.alvos ? new Set([].concat(consulta.alvos)) : null;
    const ambientes = consulta.ambiente ? new Set([].concat(consulta.ambiente)) : null;
    const condicoes = Object.entries(consulta.condicoes || {});
    const desde = consulta.desde || null, ate = consulta.ate || null;
    const series = new Map();
    for (const no of (g.bruto.nos || [])) {
      const ciclo = no.ciclo || {};
      if (ciclo.status === "obsoleto" && !consulta.incluir_obsoletos) continue;
      if (consulta.tarefa && !(no.tags || []).includes("tarefa-" + String(consulta.tarefa).toLowerCase())) continue;
      for (const m of (no.medicoes || [])) {
        if (m.metrica !== consulta.metrica) continue;
        if (alvos && !alvos.has(m.alvo)) continue;
        if (ambientes && !ambientes.has(m.ambiente)) continue;
        if (condicoes.some(([k, v]) => (m.condicoes || {})[k] !== v)) continue;
        const d = dia(m.em);
        if (desde && d < desde) continue;
        if (ate && d > ate) continue;
        if (!series.has(m.alvo)) series.set(m.alvo, []);
        series.get(m.alvo).push({ ...m, no: no.id, fonte: m.fonte });
      }
    }
    return { metrica, series: [...series.entries()].sort((a, b) => (a[0] < b[0] ? -1 : 1))
      .map(([alvo, pontos]) => ({ alvo, pontos: pontos.sort((x, y) => (x.em < y.em ? -1 : 1)) })) };
  }

  const fmtValor = (v) => Array.isArray(v) ? v.join(",")
    : (v && typeof v === "object") ? Object.keys(v).sort().map((k) => k + ":" + v[k]).join("|")
    : String(v);
  const descrever = (c) => {
    const filtros = Object.entries(c).filter(([k, v]) => k !== "metrica" && v)
      .map(([k, v]) => `${k}=${fmtValor(v)}`).join(", ");
    return "métrica " + c.metrica + (filtros ? " com " + filtros : "");
  };

  /** Mesma saída do Python: categorias/séries/pontos por alvo (agrupar alvo) ou por dia (data, padrão). */
  function resolver(consulta, g, schema) {
    const r = consultar(consulta, g, schema);
    const metrica = r.metrica || { id: consulta.metrica, nome: consulta.metrica, unidade: "", sentido: "menor-melhor" };
    const base = { metrica: { id: metrica.id, nome: metrica.nome, unidade: metrica.unidade, sentido: metrica.sentido } };
    if (!r.series.length) {
      return { ...base, vazio: true, motivo: `a consulta (${descrever(consulta)}) não devolveu medições` };
    }
    if ((consulta.agrupar || "data") === "alvo") {
      const ultimos = r.series.map((s) => s.pontos[s.pontos.length - 1]);
      return { ...base, agrupar: "alvo", categorias: r.series.map((s) => s.alvo),
        series: [{ id: "ultimo", rotulo: "último valor", procedencia: "verificado",
          valores: ultimos.map((u) => u.valor), pontos: ultimos }] };
    }
    const porAlvo = r.series.map((s) => [s.alvo, new Map(s.pontos.map((p) => [dia(p.em), p]))]);
    const categorias = [...new Set(porAlvo.flatMap(([, dias]) => [...dias.keys()]))].sort();
    const series = porAlvo.map(([alvo, dias]) => ({ id: slug(alvo), rotulo: alvo, procedencia: "verificado",
      valores: categorias.map((d) => (dias.has(d) ? dias.get(d).valor : null)),
      pontos: categorias.filter((d) => dias.has(d)).map((d) => dias.get(d)) }));
    return { ...base, agrupar: "data", categorias, series };
  }

  const api = { consultar, resolver };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGCMedicoes = Object.assign(raiz.KGCMedicoes || {}, api);
})(typeof window !== "undefined" ? window : globalThis);
