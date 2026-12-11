/* Modo Mudanças: o que mudou num período, a partir do diário de escritas (spec visualizador-exploracao, "Modo Mudanças").
 * Parte pura (período, rota, marcas por nó, agrupamento por dia) roda no Node; `integrar(KG)` liga o controle do cabeçalho,
 * o painel de eventos e as marcas no grafo. Só leitura: a única requisição é GET diario.json (relativa, serve a raiz e /<projeto>/). */
(function (raiz) {
  "use strict";

  const PERIODOS = [
    { id: "24h", nome: "24 horas", ms: 24 * 3600000 },
    { id: "7d", nome: "7 dias", ms: 7 * 86400000 },
    { id: "30d", nome: "30 dias", ms: 30 * 86400000 },
  ];
  const PADRAO = "7d";
  const DATA = /^\d{4}-\d{2}-\d{2}$/;
  // forma do contorno (além da cor): criado = anel contínuo, alterado = tracejado, revalidado = pontilhado
  const MARCAS = [
    { id: "criado", nome: "criado", contorno: "contínuo" },
    { id: "alterado", nome: "alterado", contorno: "tracejado" },
    { id: "revalidado", nome: "revalidado", contorno: "pontilhado" },
  ];
  const OPERACAO_MARCA = { criar: "criado", revalidar: "revalidado", atualizar: "alterado", ligar: "alterado", obsoletar: "alterado", manutencao: "alterado" };
  const ROTULO_OP = { criar: "criou", atualizar: "atualizou", ligar: "ligou", revalidar: "revalidou", obsoletar: "obsoletou", remover: "removeu", manutencao: "manutenção em" };

  /** Período válido (24h, 7d, 30d ou data AAAA-MM-DD existente); "" quando inválido ou ausente. */
  function periodoValido(v) {
    if (PERIODOS.some((p) => p.id === v)) return v;
    if (typeof v === "string" && DATA.test(v) && !isNaN(new Date(v + "T00:00:00Z").getTime())
      && new Date(v + "T00:00:00Z").toISOString().slice(0, 10) === v) return v;
    return "";
  }

  const ehData = (v) => DATA.test(v || "");

  /** Instante inicial do período (Date). */
  function desdeDe(periodo, agora) {
    const p = PERIODOS.find((x) => x.id === periodo);
    return p ? new Date(agora.getTime() - p.ms) : new Date(periodo + "T00:00:00Z");
  }

  const iso = (d) => d.toISOString().replace(/\.\d+Z$/, "Z");

  /** URL relativa da rota do diário. `ate` só entra quando o relógio do visualizador foi fixado (`agora=` na URL). */
  function urlDiario(periodo, agora, fixo) {
    const q = new URLSearchParams({ desde: iso(desdeDe(periodo, agora)) });
    if (fixo) q.set("ate", iso(new Date(agora.getTime() + 1000)));
    return "diario.json?" + q.toString();
  }

  /** Ids de nó de uma aresta (`origem|tipo|destino`). */
  function pontasDe(id) {
    const p = String(id).split("|");
    return p.length === 3 ? [p[0], p[2]] : [];
  }

  /** Mapa id do nó → { criado, alterado, revalidado } com o que o período tocou. Aresta toca as duas pontas (alterado). */
  function marcasPorNo(eventos) {
    const m = new Map();
    const marcar = (id, marca) => { if (!m.has(id)) m.set(id, { criado: false, alterado: false, revalidado: false }); m.get(id)[marca] = true; };
    for (const e of eventos || []) {
      const marca = OPERACAO_MARCA[e.operacao];
      if (!marca) continue;
      if (e.natureza === "no") marcar(e.id, marca);
      else if (e.natureza === "aresta") for (const id of pontasDe(e.id)) marcar(id, "alterado");
    }
    return m;
  }

  /** Marca que decide o contorno do nó: criado > alterado > revalidado. */
  const marcaPrincipal = (m) => (m.criado ? "criado" : m.alterado ? "alterado" : m.revalidado ? "revalidado" : "");

  /** Eventos agrupados por dia (UTC, AAAA-MM-DD), do dia mais recente ao mais antigo; dentro do dia, do mais recente. */
  function agruparPorDia(eventos) {
    const dias = new Map();
    for (const e of [...(eventos || [])].reverse()) {
      const dia = String(e.em).slice(0, 10);
      if (!dias.has(dia)) dias.set(dia, []);
      dias.get(dia).push(e);
    }
    return [...dias].sort((a, b) => (a[0] < b[0] ? 1 : -1)).map(([dia, itens]) => ({ dia, eventos: itens }));
  }

  /** Itens distintos tocados, por marca (só nós). */
  function resumoDe(eventos) {
    const marcas = marcasPorNo(eventos);
    const r = { criado: 0, alterado: 0, revalidado: 0, nos: marcas.size, eventos: (eventos || []).length };
    for (const m of marcas.values()) for (const k of MARCAS) if (m[k.id]) r[k.id]++;
    return r;
  }

  const hora = (em) => String(em).slice(11, 16) + "Z";
  const nomePeriodo = (p) => (PERIODOS.find((x) => x.id === p) || { nome: "desde " + p }).nome;

  const api = { PERIODOS, PADRAO, MARCAS, OPERACAO_MARCA, ROTULO_OP, periodoValido, ehData, desdeDe, urlDiario, pontasDe, marcasPorNo, marcaPrincipal,
    agruparPorDia, resumoDe, hora, nomePeriodo };

  // ---------------------------------------------------------------- integração com o visualizador

  function integrar(KG) {
    const { $, esc, estado, lerFiltros } = KG;
    let pedido = 0;

    const periodoDaUrl = () => periodoValido(lerFiltros().mud);

    function nomeItem(e) {
      if (e.natureza === "no") return (estado.nosPorId.get(e.id) || {}).titulo || e.id;
      if (e.natureza === "canvas") return ((estado.canvases || []).find((c) => c.id === e.id) || {}).titulo || e.id;
      const [o, d] = pontasDe(e.id);
      const t = (id) => (estado.nosPorId.get(id) || {}).titulo || id;
      return o ? `${t(o)} → ${t(d)} (${e.id.split("|")[1]})` : e.id;
    }

    const removido = (e) => !!(estado.mudancas && estado.mudancas.removidos.has(e.natureza + ":" + e.id));

    function htmlEvento(e) {
      const marca = OPERACAO_MARCA[e.operacao] || "";
      const quem = [e.por, e.tarefa].filter(Boolean).map(esc).join(" · ");
      const rem = removido(e);
      const campos = e.campos && e.campos.length ? ` <small class="campos">(${esc(e.campos.join(", "))})</small>` : "";
      return `<li><button type="button" class="evento-mud" data-natureza="${esc(e.natureza)}" data-id="${esc(e.id)}" data-op="${esc(e.operacao)}"${rem ? ' aria-disabled="true"' : ""}>
        <span class="hora">${esc(hora(e.em))}</span>
        <span class="marca-mud ${marca}" aria-hidden="true"></span>
        <span class="txt"><span class="op">${esc(ROTULO_OP[e.operacao] || e.operacao)}${e.resultado ? " (" + esc(e.resultado) + ")" : ""}</span>
          <strong>${esc(nomeItem(e))}</strong>${rem ? ' <small class="selo">removido</small>' : ""}${campos}
          ${quem ? `<small class="quem">${quem}</small>` : ""}</span></button></li>`;
    }

    function htmlPainel() {
      const m = estado.mudancas;
      if (!m) return "";
      const cab = `<h2 id="mud-titulo">Mudanças · ${esc(nomePeriodo(m.periodo))}</h2>`;
      if (m.erro) return `${cab}<p class="vazio" role="alert">Não foi possível ler o diário: ${esc(m.erro)}.</p>`;
      if (m.carregando) return `${cab}<p class="vazio">Carregando…</p>`;
      if (!m.eventos.length) return `${cab}<p class="vazio" id="mud-vazio">Não houve mudanças neste período.</p>`;
      const r = resumoDe(m.eventos);
      const legenda = MARCAS.map((k) => `<li><span class="marca-mud ${k.id}" aria-hidden="true"></span>${esc(k.nome)} <strong>${r[k.id]}</strong> <small>(contorno ${k.contorno})</small></li>`).join("");
      const dias = agruparPorDia(m.eventos).map((g) => `<h3 class="dia-mud">${esc(g.dia)} <small>${g.eventos.length}</small></h3><ul class="eventos-mud" aria-label="Eventos de ${esc(g.dia)}">${g.eventos.map(htmlEvento).join("")}</ul>`).join("");
      return `${cab}<p class="resumo-mud">${r.eventos} eventos em ${r.nos} nós</p><ul class="legenda-mud" aria-label="Marcas no grafo">${legenda}</ul>${dias}`;
    }

    function atualizarPainel() {
      const el = $("#mudancas");
      const ativo = !!estado.mudancas;
      el.hidden = !ativo;
      el.innerHTML = htmlPainel();
      for (const b of el.querySelectorAll(".evento-mud")) b.addEventListener("click", () => irParaEvento(b.dataset.natureza, b.dataset.id));
    }

    function atualizarControle() {
      const p = periodoDaUrl();
      const btn = $("#btn-mudancas");
      btn.setAttribute("aria-pressed", p ? "true" : "false");
      $("#mud-periodo").hidden = !p;
      $("#mud-periodo").value = p ? (ehData(p) ? "data" : p) : PADRAO;
      $("#mud-data").hidden = !(p && ehData(p));
      if (p && ehData(p)) $("#mud-data").value = p;
    }

    /** Clique num evento: foca o nó (ou a relação) no grafo, ou abre o canvas. */
    function irParaEvento(natureza, id) {
      if (estado.mudancas && estado.mudancas.removidos.has(natureza + ":" + id)) { KG.anunciar("Este item foi removido e não existe mais."); return; }
      if (natureza === "canvas") {
        if (KG.espaco && (estado.canvases || []).some((c) => c.id === id)) KG.espaco.abrir(id);
        else KG.anunciar("Canvas não encontrado.");
        return;
      }
      let alvo = id;
      if (natureza === "aresta") {
        const existe = estado.grafo.arestas.some((a) => a.id === id);
        if (!existe) alvo = pontasDe(id).find((n) => estado.nosPorId.has(n)) || "";
        else if (!estado.cy.getElementById(id).length) alvo = pontasDe(id)[0];
      }
      if (!alvo || !(estado.nosPorId.has(alvo) || estado.cy.getElementById(alvo).length)) { KG.anunciar("O item não está mais no grafo."); return; }
      KG.selecionar(alvo, true);
    }

    async function carregar(periodo) {
      const meu = ++pedido;
      const f = lerFiltros();
      estado.mudancas = { periodo, eventos: [], marcas: new Map(), removidos: new Set(), carregando: true, erro: "" };
      atualizarPainel();
      try {
        const r = await fetch(urlDiario(periodo, estado.agora, !!f.agora), { cache: "no-store" });
        if (!r.ok) throw new Error(r.status === 404 ? "este servidor não oferece o diário (atualize o kg)" : "HTTP " + r.status);
        const d = await r.json();
        if (meu !== pedido) return;
        const itens = (d.resumo && d.resumo.itens) || [];
        estado.mudancas = { periodo, eventos: d.eventos || [], marcas: marcasPorNo(d.eventos), carregando: false, erro: "",
          removidos: new Set(itens.filter((i) => i.removido).map((i) => i.natureza + ":" + i.id)) };
      } catch (e) {
        if (meu !== pedido) return;
        estado.mudancas = { periodo, eventos: [], marcas: new Map(), removidos: new Set(), carregando: false, erro: e.message };
      }
      atualizarPainel();
      KG.renderizar(false);
      const m = estado.mudancas;
      KG.anunciar(m.erro ? "Não foi possível ler o diário de mudanças"
        : m.eventos.length ? `Mudanças ${nomePeriodo(periodo)}: ${m.eventos.length} eventos em ${m.marcas.size} nós` : "Nenhuma mudança neste período");
    }

    function desligar() {
      pedido++;
      estado.mudancas = null;
      atualizarPainel();
      KG.renderizar(false);
    }

    /** Lê o período da URL e leva o painel e o grafo a ele (carregando o diário só quando o período mudou). */
    function sincronizar() {
      const p = periodoDaUrl();
      atualizarControle();
      if (!p) { if (estado.mudancas) { desligar(); KG.anunciar("Modo Mudanças desligado"); } return; }
      if (!estado.mudancas || estado.mudancas.periodo !== p) return carregar(p);
    }

    function definir(periodo) {
      KG.reescrever((x) => { x.mud = periodo || ""; });
      return sincronizar();
    }

    function montar() {
      const btn = $("#btn-mudancas");
      for (const p of PERIODOS) $("#mud-periodo").insertAdjacentHTML("beforeend", `<option value="${p.id}">${esc(p.nome)}</option>`);
      $("#mud-periodo").insertAdjacentHTML("beforeend", '<option value="data">desde uma data…</option>');
      btn.addEventListener("click", () => {
        const ativando = !periodoDaUrl();
        definir(ativando ? PADRAO : "");
        if (ativando && KG.movel && KG.movel.ativo()) KG.movel.abrir("painel", btn);
      });
      $("#mud-periodo").addEventListener("change", () => {
        const v = $("#mud-periodo").value;
        if (v !== "data") return definir(v);
        const hoje = iso(estado.agora).slice(0, 10);
        $("#mud-data").value = $("#mud-data").value || hoje;
        return definir($("#mud-data").value);
      });
      $("#mud-data").addEventListener("change", () => { const v = periodoValido($("#mud-data").value); if (v) definir(v); });
      atualizarControle();
      return sincronizar();
    }

    /** Marcas e atenuação do grafo: ids por classe (sem eventos em nós visíveis, nada é atenuado). */
    function classesDoGrafo(cy) {
      const cls = { "mud-criado": new Set(), "mud-alterado": new Set(), "mud-revalidado": new Set(), "mud-fora": new Set() };
      const m = estado.mudancas;
      if (!m || m.carregando || !m.marcas.size) return cls;
      let marcados = 0;
      cy.nodes(":childless").forEach((n) => {
        const marca = m.marcas.get(n.id());
        if (marca) { cls["mud-" + marcaPrincipal(marca)].add(n.id()); marcados++; }
      });
      if (!marcados) return cls;
      cy.nodes(":childless").forEach((n) => { if (!m.marcas.has(n.id())) cls["mud-fora"].add(n.id()); });
      cy.edges().forEach((e) => {
        if (!(m.marcas.has(e.source().id()) && m.marcas.has(e.target().id()))) cls["mud-fora"].add(e.id());
      });
      return cls;
    }

    KG.mudancas = { montar, sincronizar, definir, classesDoGrafo, irParaEvento };
    return KG.mudancas;
  }

  api.integrar = integrar;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGMudancas = api;
})(typeof window !== "undefined" ? window : globalThis);
