/* Lentes de qualidade: o que a cor dos nós representa (tipo, confiança, idade, procedência, autor, cobertura).
 * Funções puras, sem DOM: faixa(no, lente, ctx) → { id, rotulo, ordem, risco, cor, valor }.
 * `cor` é uma chave simbólica ("lente:0", "status:vencido", "dom:3", "neutro", "tipo:servico"); corDaChave() a resolve
 * contra os tokens do tema ativo (KG.TEMA), então nenhuma cor é literal aqui. Roda no Node (tests/viewer/test_puras.mjs). */
(function (raiz) {
  "use strict";

  const LENTES = [
    { id: "tipo", nome: "Tipo", dica: "Cor pelo tipo do nó (padrão)" },
    { id: "confianca", nome: "Confiança", dica: "Status efetivo combinado ao nível de consolidação" },
    { id: "idade", nome: "Idade", dica: "Dias desde a última validação" },
    { id: "procedencia", nome: "Procedência", dica: "Proporção de fontes verificáveis (código e documentação)" },
    { id: "autor", nome: "Autor", dica: "Último agente que criou ou atualizou o nó" },
    { id: "cobertura", nome: "Cobertura", dica: "Lacunas: sem domínio, sem apelidos, sem canvas ou ilhado" },
  ];
  const IDS = LENTES.map((l) => l.id);
  const PADRAO = "tipo";
  // 7 cores próprias (--dom-1..7); --dom-8 fica fora das lentes, então "outros" (neutro) e "desconhecido" nunca colidem com um autor
  const MAX_AUTORES = 7;
  const FONTES_VERIFICAVEIS = ["codigo", "doc"];
  const MS_DIA = 86400000;

  const nomeLente = (id) => (LENTES.find((l) => l.id === id) || LENTES[0]).nome;
  const conhecida = (id) => (IDS.includes(id) ? id : PADRAO);

  // ---------------------------------------------------------------- campos derivados do nó

  function statusDe(no, ctx) {
    const be = ctx.statusEfetivo || (raiz.KGBusca && raiz.KGBusca.statusEfetivo);
    return be(no, ctx.agora);
  }

  /** Dias inteiros desde a última validação; null quando o nó não tem data. */
  function diasDesdeValidacao(no, agora) {
    const v = no.ciclo && no.ciclo.validadoEm;
    const t = v ? new Date(v).getTime() : NaN;
    if (isNaN(t)) return null;
    return Math.max(0, Math.floor((agora.getTime() - t) / MS_DIA));
  }

  /** Autor: origem.atualizadoPor, origem.criadoPor, o `por` da última entrada do histórico; senão null. */
  function autorDe(no) {
    const o = no.origem || {};
    if (o.atualizadoPor) return String(o.atualizadoPor);
    if (o.criadoPor) return String(o.criadoPor);
    const h = ((no.ciclo && no.ciclo.historico) || []).filter((e) => e && e.por);
    if (!h.length) return null;
    h.sort((a, b) => String(a.em || "").localeCompare(String(b.em || "")));
    return String(h[h.length - 1].por);
  }

  /** Fontes verificáveis (código e documentação) sobre o total; total 0 quando o nó não tem fontes. */
  function procedenciaDe(no) {
    const fs = no.fontes || [];
    const ok = fs.filter((f) => FONTES_VERIFICAVEIS.includes(f.tipo)).length;
    return { ok, total: fs.length, pct: fs.length ? Math.round((ok / fs.length) * 100) : 0 };
  }

  /** Lacunas de cobertura do nó, da mais grave à menos grave. */
  function lacunasDe(no, ctx) {
    const l = [];
    const grau = ctx.grau ? ctx.grau.get(no.id) : null;
    if (grau === 0) l.push("ilhado");
    if (!no.dominio) l.push("sem-dominio");
    if (!(ctx.canvasesPorNo && ctx.canvasesPorNo.has(no.id))) l.push("sem-canvas");
    if (!(no.apelidos && no.apelidos.length)) l.push("sem-apelidos");
    return l;
  }

  // ---------------------------------------------------------------- contexto

  /** Contexto calculado uma vez por troca de dados: agora, canvases, graus e o ranking de autores. */
  function criarContexto(nos, opcoes) {
    const o = opcoes || {};
    const ctx = { agora: o.agora || new Date(), canvasesPorNo: o.canvasesPorNo || new Map(), grau: o.grau || null, statusEfetivo: o.statusEfetivo || null, autores: [] };
    const cont = new Map();
    for (const n of nos) {
      const a = autorDe(n);
      if (a) cont.set(a, (cont.get(a) || 0) + 1);
    }
    ctx.autores = [...cont].sort((x, y) => y[1] - x[1] || (x[0] < y[0] ? -1 : 1)).slice(0, MAX_AUTORES).map(([a]) => a);
    return ctx;
  }

  // ---------------------------------------------------------------- definição das faixas

  const F = (id, rotulo, ordem, cor, risco) => ({ id, rotulo, ordem, cor, risco: !!risco });

  const FAIXAS_FIXAS = {
    confianca: [
      F("consolidado", "consolidado (ativo, nível 3+)", 0, "lente:0"),
      F("ativo", "ativo (nível 1–2)", 1, "lente:1"),
      F("sem-revisao", "ativo sem revisão (nível 0)", 2, "lente:4"),
      F("vencido", "vencido", 3, "status:vencido", true),
      F("suspeito", "suspeito", 4, "status:suspeito", true),
      F("obsoleto", "obsoleto", 5, "status:obsoleto"),
    ],
    idade: [
      F("0-7", "0–7 dias", 0, "lente:0"),
      F("8-30", "8–30 dias", 1, "lente:1"),
      F("31-90", "31–90 dias", 2, "lente:2"),
      F("90+", "mais de 90 dias", 3, "lente:3", true),
      F("sem-data", "sem validação", 4, "neutro", true),
    ],
    procedencia: [
      F("alta", "verificável (75% ou mais)", 0, "lente:0"),
      F("media", "mista (50–74%)", 1, "lente:1"),
      F("baixa", "pouco verificável (1–49%)", 2, "lente:2"),
      F("nenhuma", "sem fonte verificável (0%)", 3, "lente:3"),
      F("sem-fontes", "sem fontes", 4, "neutro"),
    ],
    cobertura: [
      F("ilhado", "ilhado (sem relações)", 0, "status:suspeito", true),
      F("sem-dominio", "sem domínio", 1, "status:vencido", true),
      F("sem-canvas", "sem canvas que o cite", 2, "neutro"),
      F("sem-apelidos", "sem apelidos", 3, "lente:1"),
      F("completo", "sem lacunas", 4, "lente:0"),
    ],
  };

  /** Faixas de uma lente, na ordem da legenda. As de `autor` e `tipo` dependem do contexto e dos dados. */
  function faixasDe(lente, ctx, nos) {
    if (lente === "autor") {
      const f = (ctx.autores || []).map((a, i) => F("autor:" + a, a, i, "dom:" + i));
      f.push(F("outros", "outros autores", f.length, "neutro"), F("desconhecido", "desconhecido", f.length + 1, "lente:4"));
      return f;
    }
    if (lente === "tipo") {
      return [...new Set((nos || []).map((n) => n.tipo))].sort().map((t, i) => F(t, t, i, "tipo:" + t));
    }
    return FAIXAS_FIXAS[lente] || [];
  }

  /** Nota da legenda sobre como ler a lente, quando a cor sozinha não conta a história toda. */
  const NOTAS = { cobertura: "a cor mostra a lacuna mais grave do nó; a contagem e o filtro valem para cada lacuna (um nó pode ter várias)" };
  const notaDe = (lente) => NOTAS[lente] || "";

  function achar(lente, id, ctx) {
    return faixasDe(lente, ctx).find((x) => x.id === id);
  }

  const plural = (n, um, varios) => `${n} ${n === 1 ? um : varios}`;

  /** Faixa do nó na lente: { id, rotulo, ordem, risco, cor, valor }. `valor` descreve o nó (painel de detalhes). */
  function faixa(no, lente, ctx) {
    // `ids`: todas as faixas a que o nó pertence (só a cobertura admite mais de uma: um nó pode ter várias lacunas)
    const com = (f, valor, ids) => ({ ...f, valor, ids: ids || [f.id] });
    if (lente === "tipo") return com(F(no.tipo, no.tipo, 0, "tipo:" + no.tipo), no.tipo);
    if (lente === "confianca") {
      const st = statusDe(no, ctx);
      const nivel = (no.ciclo && no.ciclo.nivel) || 0;
      const id = st !== "ativo" ? st : nivel >= 3 ? "consolidado" : nivel >= 1 ? "ativo" : "sem-revisao";
      return com(achar("confianca", id, ctx), `${st}, nível ${nivel} de consolidação`);
    }
    if (lente === "idade") {
      const d = diasDesdeValidacao(no, ctx.agora);
      if (d == null) return com(achar("idade", "sem-data", ctx), "sem data de validação");
      const id = d <= 7 ? "0-7" : d <= 30 ? "8-30" : d <= 90 ? "31-90" : "90+";
      return com(achar("idade", id, ctx), d === 0 ? "validado hoje" : `validado há ${plural(d, "dia", "dias")}`);
    }
    if (lente === "procedencia") {
      const p = procedenciaDe(no);
      if (!p.total) return com(achar("procedencia", "sem-fontes", ctx), "sem fontes registradas");
      const id = p.pct >= 75 ? "alta" : p.pct >= 50 ? "media" : p.pct >= 1 ? "baixa" : "nenhuma";
      return com(achar("procedencia", id, ctx), `${p.ok} de ${plural(p.total, "fonte", "fontes")} verificáveis (${p.pct}%)`);
    }
    if (lente === "autor") {
      const a = autorDe(no);
      const id = !a ? "desconhecido" : (ctx.autores || []).includes(a) ? "autor:" + a : "outros";
      const f = achar("autor", id, ctx);
      return com(f, a || "autor não registrado");
    }
    if (lente === "cobertura") {
      const l = lacunasDe(no, ctx);
      const rot = { ilhado: "ilhado", "sem-dominio": "sem domínio", "sem-canvas": "sem canvas", "sem-apelidos": "sem apelidos" };
      return com(achar("cobertura", l[0] || "completo", ctx), l.length ? l.map((x) => rot[x]).join(", ") : "sem lacunas", l.length ? l : ["completo"]);
    }
    throw new Error("lente desconhecida: " + lente);
  }

  // ---------------------------------------------------------------- cores (tokens do tema)

  /** Resolve a chave simbólica de uma faixa contra os tokens do tema (KG.TEMA). */
  function corDaChave(chave, T) {
    const [tipo, k] = String(chave).split(":");
    if (tipo === "lente") return T.lente[+k];
    if (tipo === "status") return T.status[k];
    if (tipo === "dom") return T.dom[+k % T.dom.length];
    if (tipo === "tipo") return T.tipo[k] || T.tipo.outro;
    if (chave === "sem-dominio") return T.domNenhum;
    return T.texto3;
  }

  const api = { LENTES, IDS, PADRAO, MAX_AUTORES, nomeLente, notaDe, conhecida, criarContexto, faixa, faixasDe, corDaChave,
    diasDesdeValidacao, autorDe, procedenciaDe, lacunasDe };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGLentes = api;
})(typeof window !== "undefined" ? window : globalThis);
