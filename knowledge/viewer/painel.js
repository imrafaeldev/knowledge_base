/* Painel de detalhes e bloco de modo (impacto e caminho) — design.md D1, D7, D8, D11. */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, esc, estado, B, NOME_CAT, TEMA, lerFiltros, prefLer, prefEscrever } = KG;
  const delegar = (nome) => (...a) => KG[nome](...a);
  window.KGFontes.ligar(document);
  const selecionar = delegar("selecionar");
  const renderizar = delegar("renderizar");
  const reescrever = delegar("reescrever");

  function mostrarPainelVazio() {
    $("#detalhes").innerHTML = '<p class="vazio">Selecione um nó ou uma relação para ver os detalhes.</p>';
  }

  function selo(st) {
    return `<span class="selo ${st}">${st}</span>`;
  }

  function data(iso) {
    return iso ? iso.replace("T", " ").replace(/:\d\dZ$/, "Z") : "—";
  }

  function secao(chave, titulo, html, abertoPadrao) {
    const prefs = prefLer("secoes", {});
    const aberto = prefs[chave] == null ? abertoPadrao !== false : prefs[chave];
    return `<details class="sec" data-sec="${esc(chave)}" ${aberto ? "open" : ""}><summary>${titulo}</summary>${html}</details>`;
  }

  function htmlFontes(fontes, item) {
    if (!fontes || !fontes.length) return "<p class=\"vazio\">Sem fontes.</p>";
    return `<ul class="fontes">${window.KGFontes.lista(item, fontes)}</ul>`;
  }

  function htmlCiclo(item) {
    const c = item.ciclo;
    const st = B.statusEfetivo(item, estado.agora);
    let h = `<table>
      <tr><th>Status</th><td>${selo(st)}</td></tr>
      <tr><th>Nível</th><td>${c.nivel} (sequência estável ${c.sequenciaEstavel}, ${c.revisoes} revisões)</td></tr>
      <tr><th>Validado em</th><td>${esc(data(c.validadoEm))}</td></tr>
      <tr><th>Próxima revisão</th><td>${esc(data(c.proximaRevisao))}</td></tr>
      <tr><th>Criado em</th><td>${esc(data(c.criadoEm))}</td></tr></table>`;
    if (c.divergencias && c.divergencias.length) {
      h += "<h4>Divergências nas fontes</h4><ul>" + c.divergencias.map((d) => `<li>${esc(d)}</li>`).join("") + "</ul>";
    }
    if (c.historico && c.historico.length) {
      h += "<h4>Histórico</h4><table><tr><th>Em</th><th>Resultado</th><th>Por / nota</th></tr>" +
        c.historico.slice().reverse().map((e) =>
          `<tr><td>${esc(data(e.em))}</td><td>${esc(e.resultado)}</td><td>${esc([e.por, e.nota].filter(Boolean).join(" — "))}</td></tr>`
        ).join("") + "</table>";
    }
    return h;
  }

  function htmlComando(item) {
    const st = B.statusEfetivo(item, estado.agora);
    if (st === "obsoleto") return "";
    const cmd = `kg revalidar '${item.id}' --resultado inalterado --nota "..."`;
    const alerta = st === "vencido" || st === "suspeito";
    return `<div class="comando ${alerta ? "alerta" : ""}">
      <strong>${alerta ? "Revalide antes de confiar neste item" : "Revalidar"}</strong>
      <code id="cmd-revalidar">${esc(cmd)}</code>
      <button type="button" id="copiar">Copiar comando</button>
      <small>Use <code>--resultado alterado</code> ou <code>invalido</code> conforme o caso.</small></div>`;
  }

  async function copiarTexto(texto) {
    try {
      await navigator.clipboard.writeText(texto);
    } catch (e) {
      const t = document.createElement("textarea");
      t.value = texto;
      document.body.appendChild(t);
      t.select();
      document.execCommand("copy");
      t.remove();
    }
  }

  function ligarCopiar() {
    const b = $("#copiar");
    if (!b) return;
    b.addEventListener("click", async () => {
      await copiarTexto($("#cmd-revalidar").textContent);
      b.textContent = "Copiado!";
      setTimeout(() => { b.textContent = "Copiar comando"; }, 1500);
    });
  }

  function itemRelacao(a, outro, seta) {
    const o = estado.nosPorId.get(outro);
    const st = B.statusEfetivo(a, estado.agora);
    return `<li><span class="rel" data-ir="${esc(outro)}">${seta} ${esc(a.tipo)} ${seta === "→" ? "→ " : "← "}${esc(o ? o.titulo : outro)}</span>
        <small>(${a.proximidade})</small> ${st !== "ativo" ? selo(st) : ""}
        <span class="rel-desc">${esc(a.descricao)}</span>
        <span class="rel" data-ir="${esc(a.id)}"><small>ver relação</small></span></li>`;
  }

  function agrupadoPorTipo(arestas, outroDe, seta) {
    if (!arestas.length) return "<p class=\"vazio\">Nenhuma.</p>";
    const por = new Map();
    for (const a of arestas) { if (!por.has(a.tipo)) por.set(a.tipo, []); por.get(a.tipo).push(a); }
    return [...por].sort((x, y) => (x[0] < y[0] ? -1 : 1)).map(([tipo, lista]) =>
      `<h5>${esc(tipo)} (${lista.length}) <small>${esc(NOME_CAT[KG.CATEGORIA[tipo]] || "")}</small></h5><ul>` +
      lista.sort((a, b) => b.proximidade - a.proximidade).map((a) => itemRelacao(a, outroDe(a), seta)).join("") + "</ul>").join("");
  }

  function htmlRelacoes(no) {
    const arestas = estado.arestasPorNo.get(no.id) || [];
    const saida = arestas.filter((a) => a.origem === no.id);
    const entrada = arestas.filter((a) => a.destino === no.id);
    return secao("rel-saida", `Relações de saída (${saida.length})`, agrupadoPorTipo(saida, (a) => a.destino, "→")) +
      secao("rel-entrada", `Relações de entrada (${entrada.length})`, agrupadoPorTipo(entrada, (a) => a.origem, "←"));
  }

  function htmlDoisSaltos(no) {
    const lista = KG.vizinhos2saltos(estado.idx, no.id, 10);
    if (!lista.length) return secao("dois-saltos", "A dois saltos (0)", "<p class=\"vazio\">Nenhuma.</p>", false);
    const itens = lista.map((x) => {
      const n = estado.nosPorId.get(x.id);
      const via = estado.nosPorId.get(x.via);
      return `<li><span class="rel" data-ir="${esc(x.id)}">${esc(n.titulo)}</span> <small>via ${esc(via ? via.titulo : x.via)}</small></li>`;
    }).join("");
    return secao("dois-saltos", `A dois saltos (${lista.length})`, `<ul>${itens}</ul>`);
  }

  /** Canvases que explicam o nó, no topo do inspector; cada um abre encaixado ao lado do grafo (espaco.js).
   * Sem canvas para o nó, nada é exibido e o inspector fica como antes. */
  function htmlCanvases(no) {
    const lista = (estado.canvasesPorNo && estado.canvasesPorNo.get(no.id)) || [];
    if (!lista.length) return "";
    const aberto = KG.espaco && KG.espaco.aberto();
    const itens = lista.map((c) => `<li><button type="button" class="canvas-item${aberto === c.id ? " ativo" : ""}" data-abrir-canvas="${esc(c.id)}"
      ${aberto === c.id ? 'aria-current="true"' : ""}>${KG.icone("documento")}<span>${esc(c.titulo)}</span>
      ${c.estado === "desatualizado" ? '<span class="selo suspeito">desatualizado</span>' : ""}</button></li>`).join("");
    return `<section class="canvases-no" data-sec="canvases" aria-label="Canvases que explicam este nó">
      <h4>Explicado em ${lista.length === 1 ? "1 canvas" : lista.length + " canvases"}</h4><ul>${itens}</ul></section>`;
  }

  function markdown(md) {
    if (!md) return "";
    return DOMPurify.sanitize(marked.parse(md));
  }

  function botoesAcao(no) {
    const hub = estado.hubInfo.get(no.id);
    const bHub = hub ? `<button type="button" data-acao="hub">${hub.colapsado ? "Expandir" : "Recolher"} vizinhança (${hub.folhas})</button>` : "";
    return `<div class="acoes" role="group" aria-label="Ações do nó">
      <button type="button" data-acao="focar">Focar</button>
      <button type="button" data-acao="impacto">Impacto</button>
      <button type="button" data-acao="dependencias">Dependências</button>
      <button type="button" data-acao="caminho">Caminho a partir daqui</button>
      <button type="button" data-acao="copiar-id">Copiar id</button>${bHub}</div>`;
  }

  function ligarNavegacao(id) {
    for (const el of document.querySelectorAll("#detalhes [data-ir]")) {
      el.addEventListener("click", () => selecionar(el.dataset.ir, true));
      el.tabIndex = 0;
      el.setAttribute("role", "link");
      el.addEventListener("keydown", (e) => { if (e.key === "Enter") selecionar(el.dataset.ir, true); });
    }
    for (const b of document.querySelectorAll("#detalhes [data-hist]")) b.addEventListener("click", () => navegarHistorico(+b.dataset.hist));
    for (const b of document.querySelectorAll("#detalhes [data-abrir-canvas]")) b.addEventListener("click", () => KG.espaco.abrir(b.dataset.abrirCanvas));
    for (const d of document.querySelectorAll("#detalhes details.sec")) {
      d.addEventListener("toggle", () => {
        const prefs = prefLer("secoes", {});
        prefs[d.dataset.sec] = d.open;
        prefEscrever("secoes", prefs);
      });
    }
    for (const b of document.querySelectorAll("#detalhes [data-acao]")) {
      b.addEventListener("click", async () => {
        const acao = b.dataset.acao;
        if (acao === "focar") selecionar(id, true);
        else if (acao === "impacto" || acao === "dependencias") KG.ativarImpacto(id, acao === "impacto" ? "impactados" : "dependencias");
        else if (acao === "caminho") KG.ativarCaminho(id);
        else if (acao === "hub") KG.alternarHub(id);
        else if (acao === "copiar-id") { await copiarTexto(id); b.textContent = "Copiado!"; setTimeout(() => { b.textContent = "Copiar id"; }, 1500); }
        else if (acao === "grupo") KG.alternarGrupo(b.dataset.gid);
        else if (acao === "impacto-grafo") KG.ativarImpacto(id, "impactados");
        else if (acao === "dependencias-grafo") KG.ativarImpacto(id, "dependencias");
      });
    }
  }

  // ---------------------------------------------------------------- inspector (D14)

  const ABAS = [["geral", "Visão geral"], ["relacoes", "Relações"], ["dependencias", "Dependências"], ["impacto", "Impacto"]];
  const historico = { pilha: [], i: -1, navegando: false };

  function registrarHistorico(id) {
    if (historico.navegando) { historico.navegando = false; return; }
    if (historico.pilha[historico.i] === id) return;
    historico.pilha = historico.pilha.slice(0, historico.i + 1).concat(id).slice(-20);
    historico.i = historico.pilha.length - 1;
  }

  function navegarHistorico(passo) {
    const j = historico.i + passo;
    if (j < 0 || j >= historico.pilha.length) return;
    historico.i = j;
    historico.navegando = true;
    selecionar(historico.pilha[j], true);
  }

  /** Cadeia de "parte-de" a partir do nó (maior proximidade, desempate por id), até 4 níveis. */
  function cadeiaParteDe(id) {
    const cadeia = [id];
    let atual = id;
    for (let k = 0; k < 4; k++) {
      const prox = (estado.arestasPorNo.get(atual) || []).filter((a) => a.origem === atual && a.tipo === "parte-de" && !cadeia.includes(a.destino))
        .sort((a, b) => b.proximidade - a.proximidade || (a.destino < b.destino ? -1 : 1))[0];
      if (!prox) break;
      cadeia.push(prox.destino);
      atual = prox.destino;
    }
    return cadeia;
  }

  function nomeCurto(id) { const n = estado.nosPorId.get(id); return n ? n.titulo : id; }

  function htmlPosicao(no) {
    const dom = B.dominioDe(no);
    const trilha = cadeiaParteDe(no.id).map((id, i) => (i ? '<span class="seta" aria-hidden="true">→</span>' : "") +
      (i === 0 ? `<strong>${esc(nomeCurto(id))}</strong>` : `<span class="rel" data-ir="${esc(id)}">${esc(nomeCurto(id))}</span>`)).join(" ");
    return `<h4>Posição no ecossistema</h4>
      <div class="trilha" id="posicao"><span class="selo dominio"><span class="cor" style="background:${estado.corDominio(no.dominio)}"></span>${esc(estado.nomeDominio(dom))}</span>
      <span class="seta" aria-hidden="true">·</span> ${trilha}</div>`;
  }

  /** Valor do nó na lente ativa (ex.: "validado há 41 dias"); a faixa de risco leva o sinal além da cor. */
  function htmlLente(no) {
    const f = lerFiltros();
    if (!KG.lenteAtiva(f)) return ""; // lente padrão (tipo): o inspector fica como sempre foi
    const lente = f.lente;
    const L = window.KGLentes;
    const fx = KG.faixaDoNo(no, lente);
    const cor = KG.corDoNo(no, lente);
    return `<p class="metrica-lente" id="valor-lente" data-lente="${esc(lente)}" data-faixa="${esc(fx.id)}"><span class="amostra" style="background:${cor}" aria-hidden="true"></span>
      <strong>Lente ${esc(L.nomeLente(lente))}:</strong> ${esc(fx.valor)} ${`<small>(${esc(fx.rotulo)}${fx.risco ? ", faixa de risco" : ""})</small>`}</p>`;
  }

  function htmlMetricas(no) {
    const arestas = estado.arestasPorNo.get(no.id) || [];
    const sai = arestas.filter((a) => a.origem === no.id).length;
    const s = KG.saudeNo(no);
    const m = (rot, val) => `<div class="metrica"><small>${rot}</small><strong>${val}</strong></div>`;
    return `<h4>Métricas</h4><div class="metricas">
      ${m("Relações de entrada", arestas.length - sai)}${m("Relações de saída", sai)}
      ${m("Nível de consolidação", no.ciclo.nivel)}${m("Próxima revisão", esc(data(no.ciclo.proximaRevisao).slice(0, 10)))}
      </div>${htmlLente(no)}${s.critico ? `<p class="selo critico" style="margin-top:6px">crítico: ${esc(s.st)} e altamente conectado (grau ≥ ${estado.limiarAlto})</p>`
        : s.alto ? `<p class="selo" style="margin-top:6px">altamente conectado (grau ≥ ${estado.limiarAlto})</p>` : ""}`;
  }

  /** Dados dos gráficos do inspector: relações por tipo, vizinhos por tipo de nó e revisões acumuladas. */
  function dadosGraficos(no) {
    if (!window.KGGraficos) return [];
    const arestas = estado.arestasPorNo.get(no.id) || [];
    const itens = [];
    if (arestas.length) {
      const porTipo = new Map();
      for (const a of arestas) {
        if (!porTipo.has(a.tipo)) porTipo.set(a.tipo, [0, 0]);
        porTipo.get(a.tipo)[a.destino === no.id ? 0 : 1] += 1;
      }
      const tipos = [...porTipo].sort((x, y) => (y[1][0] + y[1][1]) - (x[1][0] + x[1][1]) || (x[0] < y[0] ? -1 : 1));
      const topo = tipos.slice(0, 6);
      const resto = tipos.slice(6);
      if (resto.length) topo.push(["outras", [resto.reduce((s, [, v]) => s + v[0], 0), resto.reduce((s, [, v]) => s + v[1], 0)]]);
      itens.push({ tipo: "barras", titulo: "Relações por tipo", altura: 250, dados: {
        categorias: topo.map(([t]) => t),
        series: [{ rotulo: "Entrada", valores: topo.map(([, v]) => v[0]) },
          { rotulo: "Saída", valores: topo.map(([, v]) => v[1]) }],
        unidade: "relações",
      } });

      const vizinhos = new Map();
      for (const a of arestas) {
        const outro = a.origem === no.id ? a.destino : a.origem;
        const n = estado.nosPorId.get(outro);
        const tipo = n ? n.tipo : (outro.split(":")[0] || "outro");
        if (!vizinhos.has(tipo)) vizinhos.set(tipo, new Set());
        vizinhos.get(tipo).add(outro);
      }
      const lista = [...vizinhos].map(([t, set]) => [t, set.size]).sort((x, y) => y[1] - x[1] || (x[0] < y[0] ? -1 : 1));
      const fatias = lista.slice(0, 7);
      if (lista.length > 7) fatias.push(["outros", lista.slice(7).reduce((s, [, v]) => s + v, 0)]);
      itens.push({ tipo: "pizza", titulo: "Vizinhos por tipo de nó", altura: 240, dados: {
        categorias: fatias.map(([t]) => t),
        series: [{ rotulo: "Nós vizinhos", valores: fatias.map(([, v]) => v) }],
        unidade: "nós",
      } });
    }

    const todas = ((no.ciclo && no.ciclo.historico) || []).filter((e) => e && e.em)
      .sort((a, b) => String(a.em).localeCompare(String(b.em)));
    if (todas.length) {
      const data = (iso) => String(iso || "").slice(0, 10);
      const hist = todas.slice(-12);
      const inicio = todas.length - hist.length;
      itens.push({ tipo: "linhas", titulo: "Revisões acumuladas", altura: 220, dados: {
        categorias: [inicio ? "anteriores" : data((no.ciclo && no.ciclo.criadoEm) || hist[0].em), ...hist.map((e) => data(e.em))],
        series: [{ rotulo: "Revisões", valores: [inicio, ...hist.map((_, i) => inicio + i + 1)] }],
        unidade: "revisões",
      } });
    }
    return itens;
  }

  function montarGraficos(itens) {
    const alvo = document.getElementById("graficos-no");
    if (!alvo) return;
    for (const it of itens) {
      const titulo = document.createElement("h5");
      titulo.textContent = it.titulo;
      alvo.append(titulo, window.KGGraficos.criar(it.tipo, it.dados, { largura: 420, altura: it.altura, rotulo: it.titulo }));
    }
  }

  function htmlPrincipais(no) {
    const arestas = (estado.arestasPorNo.get(no.id) || []).slice().sort((a, b) => b.proximidade - a.proximidade || (a.id < b.id ? -1 : 1)).slice(0, 5);
    if (!arestas.length) return "";
    return `<h4>Principais relações</h4><ul class="principais">${arestas.map((a) => {
      const saida = a.origem === no.id;
      const outro = saida ? a.destino : a.origem;
      return `<li><span class="rel" data-ir="${esc(outro)}">${esc(nomeCurto(outro))}</span> <small>${saida ? "→" : "←"} ${esc(a.tipo)}</small></li>`;
    }).join("")}</ul>`;
  }

  function htmlAnalise(no, sentido) {
    const f = lerFiltros();
    const res = KG.impacto(estado.idx, no.id, { sentido, prof: 2, incluirObsoletos: f.status.includes("obsoleto") });
    const lista = [...res.nos].sort((a, b) => a[1].prof - b[1].prof || (nomeCurto(a[0]) < nomeCurto(b[0]) ? -1 : 1));
    const porProf = [1, 2].map((p) => lista.filter(([, i]) => i.prof === p));
    const item = ([id]) => `<li><span class="rel" data-ir="${esc(id)}">${esc(nomeCurto(id))}</span> <small>${esc(KG.cadeiaAteRaiz(res, id).map(nomeCurto).join(" → "))}</small></li>`;
    const titulo = sentido === "impactados" ? "Impactados por uma mudança neste nó" : "Do que este nó depende";
    return `<p class="vazio">${titulo} (profundidade 2).</p>
      <h5>Diretos (${porProf[0].length})</h5><ul data-analise="${sentido}-1">${porProf[0].map(item).join("") || '<li class="vazio">Nenhum.</li>'}</ul>
      <h5>A dois saltos (${porProf[1].length})</h5><ul data-analise="${sentido}-2">${porProf[1].map(item).join("") || '<li class="vazio">Nenhum.</li>'}</ul>
      ${res.truncado ? '<p class="aviso-modo">Há mais itens além da profundidade 2.</p>' : ""}
      <div class="acoes"><button type="button" data-acao="${sentido === "impactados" ? "impacto" : "dependencias"}-grafo">Ver no grafo</button></div>`;
  }

  function cabecalho(icone, titulo, metaHtml) {
    const pode = (p) => { const j = historico.i + p; return j >= 0 && j < historico.pilha.length; };
    return `<div class="insp-cab">${icone}<div class="tit"><h3>${esc(titulo)}</h3>${metaHtml}</div>
      <div class="insp-nav"><button type="button" class="icone fantasma" data-hist="-1" aria-label="Voltar à seleção anterior" title="Voltar" ${pode(-1) ? "" : "disabled"}>${KG.icone("voltar")}</button>
      <button type="button" class="icone fantasma" data-hist="1" aria-label="Avançar para a próxima seleção" title="Avançar" ${pode(1) ? "" : "disabled"}>${KG.icone("avancar")}</button></div></div>`;
  }

  function mostrarNo(no) {
    registrarHistorico(no.id);
    const s = KG.saudeNo(no);
    const tags = (no.tags || []).map((t) => `<span class="selo">${esc(t)}</span>`).join(" ");
    const arestas = estado.arestasPorNo.get(no.id) || [];
    const graficos = dadosGraficos(no);
    const ativa = ABAS.some(([k]) => k === prefLer("aba-inspector", "geral")) ? prefLer("aba-inspector", "geral") : "geral";
    const rotAba = (k, r) => (k === "relacoes" ? `${r} (${arestas.length})` : r);
    const abas = `<div class="abas" role="tablist" aria-label="Seções do inspector">${ABAS.map(([k, r]) =>
      `<button type="button" role="tab" id="aba-${k}" data-aba="${k}" aria-controls="painel-${k}" aria-selected="${k === ativa}" tabindex="${k === ativa ? 0 : -1}">${esc(rotAba(k, r))}</button>`).join("")}</div>`;
    const painel = (k, html) => `<div role="tabpanel" id="painel-${k}" aria-labelledby="aba-${k}" tabindex="0" ${k === ativa ? "" : "hidden"}>${html}</div>`;
    const icone = `<img alt="" src="${KG.imagemTipo(no.tipo, TEMA.tipo[no.tipo] || TEMA.tipo.outro)}">`;
    const meta = `<div class="meta"><span>${esc(no.tipo)}</span>·<code>${esc(no.id)}</code></div>
      <div class="meta"><span class="selo dominio"><span class="cor" style="background:${estado.corDominio(no.dominio)}"></span>${esc(estado.nomeDominio(B.dominioDe(no)))}</span>
      ${selo(s.st)}${s.critico ? '<span class="selo critico">crítico</span>' : ""}</div>
      ${(no.apelidos || []).length ? `<div class="meta apelidos" title="Apelidos: nomes alternativos que a busca também encontra">também: ${
        no.apelidos.map((a) => `<span class="apelido">${esc(a)}</span>`).join(", ")}</div>` : ""}`;
    $("#detalhes").innerHTML = `
      ${cabecalho(icone, no.titulo, meta)}
      ${botoesAcao(no)}
      ${htmlCanvases(no)}
      ${abas}
      ${painel("geral", `<p class="resumo">${esc(no.resumo)}</p>
        ${no.detalhes ? `<div class="md">${markdown(no.detalhes)}</div>` : ""}
        ${htmlComando(no)}
        ${htmlPosicao(no)}
        ${htmlMetricas(no)}
        ${graficos.length ? secao("graficos", "Gráficos", '<div id="graficos-no"></div>') : ""}
        ${tags ? `<h4>Tags</h4><div class="meta">${tags}</div>` : ""}
        ${htmlPrincipais(no)}
        ${secao("fontes", "Origem (fontes)", htmlFontes(no.fontes, no.id))}
        ${secao("ciclo", "Ciclo de vida", htmlCiclo(no))}`)}
      ${painel("relacoes", htmlRelacoes(no) + htmlDoisSaltos(no))}
      ${painel("dependencias", htmlAnalise(no, "dependencias"))}
      ${painel("impacto", htmlAnalise(no, "impactados"))}`;
    montarGraficos(graficos);
    ligarNavegacao(no.id);
    ligarAbas();
    ligarCopiar();
  }

  function ligarAbas() {
    const abas = [...document.querySelectorAll("#detalhes [role=tab]")];
    const ativar = (b, focar) => {
      for (const x of abas) {
        const sel = x === b;
        x.setAttribute("aria-selected", String(sel));
        x.tabIndex = sel ? 0 : -1;
        document.getElementById(x.getAttribute("aria-controls")).hidden = !sel;
      }
      prefEscrever("aba-inspector", b.dataset.aba);
      if (focar) b.focus();
    };
    abas.forEach((b, i) => {
      b.addEventListener("click", () => ativar(b, false));
      b.addEventListener("keydown", (e) => {
        const alvo = { ArrowRight: abas[(i + 1) % abas.length], ArrowLeft: abas[(i - 1 + abas.length) % abas.length], Home: abas[0], End: abas[abas.length - 1] }[e.key];
        if (alvo) { e.preventDefault(); ativar(alvo, true); }
      });
    });
  }

  function mostrarAresta(a) {
    const o = estado.nosPorId.get(a.origem);
    const d = estado.nosPorId.get(a.destino);
    const cat = NOME_CAT[KG.CATEGORIA[a.tipo]] || "contextual";
    $("#detalhes").innerHTML = `
      <div class="meta">relação · <code>${esc(a.id)}</code></div>
      <h3><span class="rel" data-ir="${esc(a.origem)}">${esc(o ? o.titulo : a.origem)}</span>
        → ${esc(a.tipo)} →
        <span class="rel" data-ir="${esc(a.destino)}">${esc(d ? d.titulo : a.destino)}</span></h3>
      <p class="meta">${esc(o ? o.titulo : a.origem)} → ${esc(a.tipo)} → ${esc(d ? d.titulo : a.destino)}</p>
      <p class="resumo">${esc(a.descricao)}</p>
      <div class="meta">categoria: ${esc(cat)} · proximidade ${a.proximidade}</div>
      ${htmlComando(a)}
      ${secao("fontes", "Fontes", htmlFontes(a.fontes, a.id))}
      ${secao("ciclo", "Ciclo de vida", htmlCiclo(a))}`;
    ligarNavegacao(a.id);
    ligarCopiar();
  }

  function mostrarAgregada(el) {
    const titulo = (id) => (estado.nosPorId.get(id) ? estado.nosPorId.get(id).titulo : (estado.grupoInfo.get(id) || {}).rotulo || id);
    const reais = el.data("reais").map((id) => estado.grafo.arestas.find((a) => a.id === id)).filter(Boolean);
    $("#detalhes").innerHTML = `
      <div class="meta">relações agregadas · <code>${esc(el.id())}</code></div>
      <h3>${esc(titulo(el.data("source")))} → ${esc(titulo(el.data("target")))}</h3>
      <p class="resumo">Agrega ${reais.length} relações reais (apenas visual, os dados não mudam).</p>
      <ul>${reais.map((a) => `<li><span class="rel" data-ir="${esc(a.id)}">${esc(titulo(a.origem))} → ${esc(a.tipo)} → ${esc(titulo(a.destino))}</span>
        <span class="rel-desc">${esc(a.descricao)}</span></li>`).join("")}</ul>`;
    ligarNavegacao(el.id());
  }

  function mostrarGrupo(gid) {
    const info = estado.grupoInfo.get(gid);
    const f = lerFiltros();
    const col = f.gcol.includes(gid);
    $("#detalhes").innerHTML = `
      <div class="meta">grupo · <code>${esc(gid)}</code></div>
      <h3>${esc(info.rotulo)}</h3>
      <p class="resumo">${info.membros.length} nós neste grupo (agrupamento visual).</p>
      <div class="acoes"><button type="button" data-acao="grupo" data-gid="${esc(gid)}">${col ? "Expandir" : "Recolher"} grupo</button></div>
      <ul>${info.membros.map((m) => `<li><span class="rel" data-ir="${esc(m)}">${esc(estado.nosPorId.get(m).titulo)}</span></li>`).join("")}</ul>`;
    ligarNavegacao(gid);
  }

  // ---------------------------------------------------------------- bloco de modo (impacto e caminho)

  function nomeNo(id) { const n = estado.nosPorId.get(id); return n ? n.titulo : id; }

  function mostrarModo(f) {
    const alvo = $("#modo");
    if (!alvo) return;
    const res = KG.resultadoModo(f);
    if (f.modo === "impacto" && res) alvo.innerHTML = htmlImpacto(f, res);
    else if (f.modo === "caminho" && f.de) alvo.innerHTML = htmlCaminho(f, res);
    else { alvo.innerHTML = ""; return; }
    ligarModo(f, res);
  }

  function htmlImpacto(f, res) {
    const padrao = KG.tiposPadraoImpacto();
    const ativos = new Set(f.relImpacto || padrao);
    const tipos = Object.keys(KG.PROPAGACAO).map((t) =>
      `<label><input type="checkbox" data-rel-impacto value="${esc(t)}" ${ativos.has(t) ? "checked" : ""}>${esc(t)}</label>`).join("");
    const lista = [...res.nos].sort((a, b) => a[1].prof - b[1].prof || (nomeNo(a[0]) < nomeNo(b[0]) ? -1 : 1));
    const diretos = lista.filter(([, i]) => i.prof === 1);
    const trans = lista.filter(([, i]) => i.prof > 1);
    const linha = ([id, info]) => {
      const cadeia = KG.cadeiaAteRaiz(res, id).map(nomeNo).join(" → ");
      const oculto = estado.nosPorId.get(id) && !KG.passaNo(estado.nosPorId.get(id), f) ? ' <span class="selo">oculto pelos filtros</span>' : "";
      return `<li><span class="rel" data-modo-ir="${esc(id)}">${esc(nomeNo(id))}</span> <small>prof. ${info.prof}</small>${oculto}<span class="rel-desc">${esc(cadeia)}</span></li>`;
    };
    const rotulo = res.sentido === "impactados" ? "Impactados por" : "Dependências de";
    return `<div class="modo-impacto"><h4>${rotulo} ${esc(nomeNo(res.raiz))}</h4>
      <div class="linha"><label>Sentido <select id="m-sentido"><option value="impactados" ${res.sentido === "impactados" ? "selected" : ""}>impactados</option>
        <option value="dependencias" ${res.sentido === "dependencias" ? "selected" : ""}>dependências</option></select></label>
        <label>Profundidade <input id="m-prof" type="number" min="1" max="6" value="${res.prof}"></label>
        <button type="button" id="m-sair">Sair</button></div>
      <details class="sec"><summary>Tipos de relação considerados</summary><div class="checks">${tipos}</div></details>
      ${res.truncado ? `<p class="aviso-modo">Resultado truncado pela profundidade máxima (${res.prof}).</p>` : ""}
      <h5 id="m-diretos">Diretos (${diretos.length})</h5><ul>${diretos.map(linha).join("") || "<li class=\"vazio\">Nenhum.</li>"}</ul>
      <h5 id="m-transitivos">Transitivos (${trans.length})</h5><ul>${trans.map(linha).join("") || "<li class=\"vazio\">Nenhum.</li>"}</ul></div>`;
  }

  function htmlCaminho(f, res) {
    let corpo = "";
    if (!f.para) {
      corpo = '<p class="vazio">Escolha o destino pela busca abaixo.</p>';
    } else if (res) {
      if (!res.tipo) corpo = '<p class="aviso-modo" id="m-sem-caminho">Não existe caminho entre as entidades.</p>';
      else {
        const aviso = res.tipo === "nao-direcionado" ? '<p class="aviso-modo">Não há caminho direcionado; exibindo caminho ignorando a direção.</p>' : "";
        const passos = res.passos.map((p) => {
          const setas = p.contramao ? `${esc(nomeNo(p.de))} ← ${esc(p.aresta.tipo)} ← ${esc(nomeNo(p.para))} <span class="selo">percorrida no sentido contrário</span>`
            : `${esc(nomeNo(p.de))} → ${esc(p.aresta.tipo)} → ${esc(nomeNo(p.para))}`;
          return `<li>${setas}</li>`;
        }).join("");
        corpo = `${aviso}<ol class="passos">${passos || "<li>Origem e destino são o mesmo nó.</li>"}</ol>`;
      }
    }
    return `<div class="modo-caminho"><h4>Caminho</h4>
      <p>De <span class="rel" data-modo-ir="${esc(f.de)}">${esc(nomeNo(f.de))}</span>${f.para ? ` até <span class="rel" data-modo-ir="${esc(f.para)}">${esc(nomeNo(f.para))}</span>` : ""}
        <button type="button" id="m-sair">Sair</button></p>
      <div class="busca-para"><input id="m-para" type="search" placeholder="até… (buscar destino)" autocomplete="off"><ol id="m-para-res" hidden></ol></div>
      ${corpo}</div>`;
  }

  function ligarModo(f, res) {
    const sair = $("#m-sair");
    if (sair) sair.addEventListener("click", () => { reescrever((x) => { x.modo = "foco"; x.de = ""; x.para = ""; }); renderizar(false); });
    for (const el of document.querySelectorAll("#modo [data-modo-ir]")) {
      el.addEventListener("click", () => selecionar(el.dataset.modoIr, true, { manterModo: true }));
    }
    const mud = () => {
      const sentido = $("#m-sentido").value;
      const prof = Math.max(1, Math.min(6, parseInt($("#m-prof").value, 10) || 3));
      const tipos = [...document.querySelectorAll("#modo [data-rel-impacto]:checked")].map((i) => i.value);
      const padrao = KG.tiposPadraoImpacto();
      const igual = tipos.length === padrao.length && padrao.every((t) => tipos.includes(t));
      reescrever((x) => { x.sentido = sentido; x.prof = prof; x.relImpacto = igual ? null : tipos; });
      renderizar(false);
    };
    for (const el of document.querySelectorAll("#m-sentido, #m-prof, #modo [data-rel-impacto]")) el.addEventListener("change", mud);
    const campo = $("#m-para");
    if (campo) {
      const lista = $("#m-para-res");
      campo.addEventListener("input", () => {
        const q = campo.value;
        if (!q.trim()) { lista.hidden = true; return; }
        const r = B.buscar(estado.grafo, q, KG.opcoesBusca({ limite: 8, incluir_obsoletos: f.status.includes("obsoleto") }));
        lista.hidden = false;
        lista.innerHTML = r.length ? r.map((x) => `<li tabindex="0" data-id="${esc(x.id)}">${esc(x.titulo)}<small>${esc(x.id)}</small></li>`).join("") : '<li class="nenhum">Nenhum resultado.</li>';
        for (const li of lista.querySelectorAll("li[data-id]")) {
          li.addEventListener("click", () => {
            reescrever((x) => { x.para = li.dataset.id; });
            renderizar(false);
            const r2 = KG.resultadoModo(lerFiltros());
            if (r2 && r2.nos.length) { const el = estado.cy.nodes().filter((n) => r2.nos.includes(n.id())); if (el.length) estado.cy.animate({ fit: { eles: el, padding: 70 } }, { duration: 250 }); }
          });
        }
      });
    }
  }

  Object.assign(KG, { historico, navegarHistorico, cadeiaParteDe, mostrarPainelVazio, selo, data, htmlFontes, htmlCiclo, htmlComando, ligarCopiar, markdown,
    mostrarNo, mostrarAresta, mostrarAgregada, mostrarGrupo, mostrarModo });
})();
