/* Diferenças entre revisões e comparação lado a lado (spec conhecimento-canvas/leitor,
 * "visualização das diferenças entre revisões" e "comparação lado a lado de dois canvases").
 * O servidor calcula o diff (/canvas/<id>/diff.json); aqui só se exibe. Marcas nunca dependem de cor:
 * rótulo textual + atributos ARIA em cada mudança. */
(function (raiz) {
  "use strict";
  const KGC = raiz.KGC;  // no Node (testes puros) não há KGC: só as funções de alinhamento rodam sem DOM
  const el = (...a) => KGC.el(...a);
  const ROTULOS = { adicionado: "adicionado", removido: "removido", alterado: "alterado", igual: "igual" };

  const seloEstado = (estado, extra) => estado === "igual" ? null : el("span",
    { class: "diff-selo " + estado, "aria-label": "conteúdo " + ROTULOS[estado || "alterado"] }, extra || ROTULOS[estado || "alterado"]);

  function palavrasMarcadas(ops) {
    if (!ops || !ops.length) return null;
    return el("span", { class: "diff-palavras", "aria-label": "palavras inseridas e removidas" },
      ops.map((w) => w.op === "+" ? el("ins", null, w.texto) : el("del", null, w.texto)));
  }

  function fmtValor(v) {
    return typeof v === "string" ? v : JSON.stringify(v) ?? "—";
  }

  function campoDiff(c) {
    const linha = el("li", { class: "diff-campo" }, el("strong", null, c.campo), " ",
      el("del", { class: "diff-de", "aria-label": "antes" }, fmtValor(c.de)), " → ",
      el("ins", { class: "diff-para", "aria-label": "depois" }, fmtValor(c.para)));
    const palavras = palavrasMarcadas(c.palavras);
    if (palavras) linha.append(" ", palavras);
    return linha;
  }

  function itemDiff(rotulo, item) {
    const li = el("li", { class: "diff-item " + (item.estado || "alterado") },
      el("strong", null, `${rotulo} ${item.id}`), " ", seloEstado(item.estado) || "");
    if (item.movido || item.movida) {
      const m = item.movido || item.movida;
      li.append(el("span", { class: "diff-selo movido", "aria-label": "mudou de posição" }, `movido: ${m.de} → ${m.para}`));
    }
    if (item.campos && item.campos.length) li.append(el("ul", { class: "diff-campos" }, item.campos.map(campoDiff)));
    return li;
  }

  /** Painel com as diferenças entre duas revisões (o corpo do documento NÃO é renderizado de novo: o diff lista). */
  async function painel(id, de, para) {
    const diff = await KGC.obterJSON(`canvas/${encodeURIComponent(id)}/diff.json?de=${de}&para=${para}`);
    const linhas = [];
    if (diff.topo.length) linhas.push(el("li", { class: "diff-item topo" }, "Campos de topo:",
      el("ul", { class: "diff-campos" }, diff.topo.map(campoDiff))));
    linhas.push(...diff.blocos.map((b) => itemDiff("bloco", b)));
    for (const s of diff.secoes) {
      const li = itemDiff("seção", s);
      if (s.titulo) li.prepend(el("span", { class: "diff-titulo" }, s.titulo + " "), " ");
      if (s.blocos && s.blocos.length) li.append(el("ul", { class: "diff-blocos" }, s.blocos.map((b) => itemDiff("bloco", b))));
      linhas.push(li);
    }
    return el("section", { class: "diff", "aria-label": `Diferenças entre as revisões ${de} e ${para}` },
      el("h2", null, `O que mudou de r${de} para r${para}`),
      el("p", { class: "meta" }, diff.para.por ? `última edição: ${diff.para.por}` : ""),
      linhas.length ? el("ol", { class: "diff-lista" }, linhas)
        : el("p", { class: "vazio", role: "note" }, "Nada mudou entre essas revisões."));
  }

  /** Linhas de um canvas para a comparação lado a lado: [{id, titulo, el}] alinhadas pelo id/título. */
  function linhasDoc(doc) {
    const secoes = (doc.secoes && doc.secoes.length ? doc.secoes : null) ||
      [{ id: "documento", titulo: doc.titulo, blocos: doc.blocos || [] }];
    return secoes.map((s) => ({ id: s.id, titulo: s.titulo, chave: (s.titulo || "").toLowerCase() }));
  }

  /** Alinhamento por id exato, senão por título normalizado; o que sobra vira "só deste canvas". */
  function alinhar(a, b) {
    const la = linhasDoc(a), lb = linhasDoc(b);
    const chavesB = new Map(lb.map((x) => [x.id || x.chave, x]));
    const usadas = new Set();
    const pares = [];
    for (const x of la) {
      const y = chavesB.get(x.id) || lb.find((z) => z.chave === x.chave && !usadas.has(z));
      if (y) { usadas.add(y); pares.push([x, y]); } else pares.push([x, null]);
    }
    for (const y of lb) if (!usadas.has(y)) pares.push([null, y]);
    return pares;
  }

  const sumarioDoc = (doc) => el("div", { class: "cmp-sumario" },
    el("h2", null, doc.titulo), el("p", { class: "meta" }, `revisão ${doc.revisao} · ${(doc.secoes || doc.blocos || []).length} seções`));

  /** Dois canvases em colunas alinhadas; em `.compacto` (tela estreita) alterna por abas. */
  async function comparar(a, b, acaoVoltar) {
    const [da, db] = await Promise.all([
      KGC.obterJSON(`canvas/${encodeURIComponent(a)}.json`), KGC.obterJSON(`canvas/${encodeURIComponent(b)}.json`),
    ]);
    const pares = alinhar(da, db);
    const coluna = (doc, lado) => el("div", { class: "cmp-col cmp-" + lado, "aria-label": lado === "esq" ? a : b },
      sumarioDoc(doc), pares.map(([x, y]) => {
        const item = lado === "esq" ? x : y;
        if (!item) return el("div", { class: "cmp-linha cmp-so outro", "aria-label": "seção só no outro canvas" }, "—");
        const soAqui = (lado === "esq" && !y) || (lado === "dir" && !x);
        return el("div", { class: "cmp-linha" + (soAqui ? " cmp-so" : "") },
          el("h3", null, item.titulo, soAqui ? " " : null, soAqui ? el("span", { class: "diff-selo adicionado" },
            lado === "esq" ? "só neste canvas" : "só no outro") : null));
      }));
    const colEsq = coluna(da, "esq"), colDir = coluna(db, "dir");
    // rolagem sincronizada: as duas colunas compartilham o offset enquanto o mouse/ativo estiver em uma delas
    let travando = false;
    const sincronizar = (origem, alvo) => (e) => {
      if (travando) return;
      travando = true;
      alvo.scrollTop = origem.scrollTop;
      requestAnimationFrame(() => { travando = false; });
    };
    colEsq.addEventListener("scroll", sincronizar(colEsq, colDir));
    colDir.addEventListener("scroll", sincronizar(colDir, colEsq));
    const abas = el("div", { class: "cmp-abas", role: "tablist" },
      el("button", { type: "button", role: "tab", class: "ativa", "aria-selected": "true" }, da.titulo),
      el("button", { type: "button", role: "tab", "aria-selected": "false" }, db.titulo));
    const botoes = [...abas.children];
    const mostrar = (i) => {
      botoes.forEach((bt, j) => { bt.classList.toggle("ativa", i === j); bt.setAttribute("aria-selected", String(i === j)); });
      colEsq.classList.toggle("oculta", i === 1);
      colDir.classList.toggle("oculta", i === 0);
    };
    botoes[0].addEventListener("click", () => mostrar(0));
    botoes[1].addEventListener("click", () => mostrar(1));
    mostrar(0);  // no compacto (abas) a segunda coluna já vem oculta; no desktop o CSS ignora
    const voltar = el("button", { type: "button", class: "cmp-voltar" }, "← Voltar ao canvas");
    voltar.addEventListener("click", acaoVoltar);
    return el("section", { class: "cmp", "aria-label": `Comparação entre ${a} e ${b}` },
      el("header", { class: "cmp-topo" }, abas, voltar),
      el("div", { class: "cmp-corpo" }, colEsq, colDir));
  }

  const api = { painel, comparar, alinhar, linhasDoc };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (KGC) KGC.diferencas = api;
})(typeof window !== "undefined" ? window : globalThis);
