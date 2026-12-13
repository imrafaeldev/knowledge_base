/* kg:config — cinco papéis por harness, com validação, preview com diff, aplicação e reversão.
 * O token da sessão chega no fragmento da URL (nunca vai ao servidor na linha da requisição) e vira cabeçalho. */
(function () {
  "use strict";
  const NOMES = { codex: "Codex", claude: "Claude Code", opencode: "OpenCode" };
  const PAPEIS = { simples: "tarefas locais e reversíveis", medio: "implementação convencional",
    alto: "integração e refatoração", complexo: "arquitetura e invariantes", orquestrador: "coordena e delega" };
  const CAMPOS = ["provedor", "modelo", "esforco"];
  const painel = document.getElementById("cf-painel");
  const abas = document.getElementById("cf-abas");
  const status = document.getElementById("cf-status");
  const parametros = new URLSearchParams(location.hash.slice(1));
  const automatico = new URLSearchParams(location.search).get("auto") === "1";
  let wizard = automatico || parametros.get("wizard") === "1";
  let token = parametros.get("t") || "";
  try {
    if (token) sessionStorage.setItem("kg-config:t", token);
    else token = sessionStorage.getItem("kg-config:t") || "";
    if (wizard) sessionStorage.setItem("kg-config:wizard", "1");
    else wizard = sessionStorage.getItem("kg-config:wizard") === "1";
  } catch (e) { /* sem armazenamento: vale o token da URL */ }
  history.replaceState(null, "", location.pathname);

  let estado = null;
  let estadoSetup = null;
  let revisaoConfirmada = null;
  let atual = "codex";
  const rascunhos = {};   // harness → {override, papeis, sujo}
  const planos = {};      // harness → preview carregado
  const escopos = {};     // harness → onde aplicar (sobrevive ao recarregar o estado)
  let ocupado = false;

  function el(tag, attrs, ...filhos) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v == null || v === false) continue;
      if (k === "class") e.className = v;
      else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
      else e.setAttribute(k, v === true ? "" : String(v));
    }
    for (const f of filhos.flat()) if (f != null && f !== false) e.append(f instanceof Node ? f : document.createTextNode(String(f)));
    return e;
  }

  function dizer(texto, tipo) {
    status.textContent = texto;
    status.dataset.tipo = tipo || "";
  }

  async function api(rota, corpo) {
    const r = await fetch("api/" + rota, { method: corpo ? "POST" : "GET", cache: "no-store",
      headers: Object.assign({ "X-KG-Token": token }, corpo ? { "Content-Type": "application/json" } : {}),
      body: corpo ? JSON.stringify(corpo) : undefined });
    let dados = {};
    try { dados = await r.json(); } catch (e) { /* resposta sem JSON */ }
    if (!r.ok) { const e = new Error(dados.mensagem || "HTTP " + r.status); e.dados = dados; e.status = r.status; throw e; }
    return dados;
  }

  const copia = (o) => JSON.parse(JSON.stringify(o || {}));
  const info = () => estado.harnesses[atual];

  function rascunho(h) {
    if (!rascunhos[h]) {
      const d = estado.harnesses[h];
      const override = !wizard && Object.keys(d.override).length > 0;
      const origem = override ? d.efetivo : d.global;
      const papeis = {};
      for (const p of estado.papeis) papeis[p] = Object.fromEntries(CAMPOS.map((c) => [c, (origem[p] || {})[c] || ""]));
      rascunhos[h] = { override, papeis, sujo: false, erros: {} };
    }
    return rascunhos[h];
  }

  /** Papéis preenchidos; papel em branco que existia é removido ao salvar. */
  function corpoPapeis() {
    const r = rascunho(atual);
    const base = r.override ? info().override : info().global;
    const saida = {};
    for (const p of estado.papeis) {
      const v = r.papeis[p];
      if (v.provedor || v.modelo || v.esforco) {
        // no override, só vai o que difere do perfil global
        const g = info().global[p] || {};
        if (r.override && !info().override[p] && CAMPOS.every((c) => (g[c] || "") === v[c])) continue;
        saida[p] = v;
      } else if (base[p]) saida[p] = null;
    }
    return saida;
  }

  function campo(papel, nome, rotulo, controle, erro) {
    const id = `cf-${papel}-${nome}`;
    controle.id = id;
    if (erro) { controle.setAttribute("aria-invalid", "true"); controle.setAttribute("aria-describedby", `cf-${papel}-erro`); }
    return el("div", { class: "cf-campo" }, el("label", { for: id }, rotulo), controle);
  }

  function opcoes(valores, atualValor, vazio) {
    const lista = valores.slice();
    if (atualValor && !lista.some(([v]) => v === atualValor)) lista.push([atualValor, atualValor + " (não disponível)"]);
    return [el("option", { value: "" }, vazio), ...lista.map(([v, t]) => el("option", { value: v, selected: v === atualValor }, t))];
  }

  function linha(papel) {
    const r = rascunho(atual);
    const v = r.papeis[papel];
    const cap = info().capacidades;
    const prov = cap.provedores.find((p) => p.id === v.provedor);
    const modelo = prov && prov.modelos.find((m) => m.id === v.modelo);
    const esforcos = modelo ? modelo.esforcos : prov ? prov.esforcos : [];
    const erros = (r.erros[papel] || []);
    const mudar = (nome, valor) => {
      v[nome] = valor;
      if (nome === "provedor") { v.modelo = ""; v.esforco = ""; }
      if (nome === "modelo") {
        const p = cap.provedores.find((x) => x.id === v.provedor);
        const m = p && p.modelos.find((x) => x.id === valor);
        if (m && !m.esforcos.includes(v.esforco)) v.esforco = "";
      }
      r.sujo = true;
      delete r.erros[papel];
      delete planos[atual];
      const foco = document.activeElement && document.activeElement.id;
      desenhar();
      if (foco) { const x = document.getElementById(foco); if (x) x.focus(); }
    };
    const aoMudar = (nome) => (e) => mudar(nome, e.target.value.trim());
    const livreProvedor = !cap.provedores.length;
    const provedor = livreProvedor
      ? el("input", { type: "text", value: v.provedor, autocomplete: "off", onchange: aoMudar("provedor") })
      : el("select", { onchange: aoMudar("provedor") }, opcoes(cap.provedores.map((p) => [p.id, p.id]), v.provedor, "escolha"));
    let seletorModelo;
    if (livreProvedor || (prov && prov.entradaLivre)) {
      const lista = `cf-${papel}-lista`;
      seletorModelo = el("span", null,
        el("input", { type: "text", value: v.modelo, list: lista, autocomplete: "off", placeholder: "id ou apelido", onchange: aoMudar("modelo") }),
        el("datalist", { id: lista }, (prov ? prov.modelos : []).map((m) => el("option", { value: m.id }, m.nome))));
    } else {
      seletorModelo = el("select", { disabled: !prov, onchange: aoMudar("modelo") },
        opcoes((prov ? prov.modelos : []).map((m) => [m.id, m.nome]), v.modelo, "escolha"));
    }
    const campoModelo = seletorModelo.tagName === "SPAN" ? seletorModelo.firstChild : seletorModelo;
    campoModelo.id = `cf-${papel}-modelo`;
    const temErro = (c) => erros.some((e) => e.caminho.endsWith("." + c));
    if (temErro("modelo")) { campoModelo.setAttribute("aria-invalid", "true"); campoModelo.setAttribute("aria-describedby", `cf-${papel}-erro`); }
    const esforco = el("select", { disabled: !esforcos.length && !v.esforco, onchange: aoMudar("esforco") },
      opcoes(esforcos.map((x) => [x, x]), v.esforco, esforcos.length ? "escolha" : "não se aplica"));
    const origem = (info().efetivo[papel] || {}).origem;
    return el("fieldset", { class: "cf-papel", "data-papel": papel },
      el("legend", { class: "vh" }, "Papel " + papel),
      el("div", { class: "cf-nome" }, el("strong", null, papel), el("small", null, PAPEIS[papel]),
        r.override && origem ? el("small", null, " · vigente: " + (origem === "global" ? "global" : "deste projeto")) : null),
      campo(papel, "provedor", "Provedor", provedor, temErro("provedor")),
      el("div", { class: "cf-campo" }, el("label", { for: `cf-${papel}-modelo` }, "Modelo"), seletorModelo),
      campo(papel, "esforco", "Esforço / variante", esforco, temErro("esforco")),
      erros.length ? el("p", { class: "cf-erro", id: `cf-${papel}-erro` }, erros.map((e) => e.mensagem + (e.dica ? " — " + e.dica : "")).join("; ")) : null);
  }

  function marcarErros(problemas) {
    const r = rascunho(atual);
    r.erros = {};
    for (const p of problemas || []) {
      const papel = (p.caminho || "").split(".").slice(-2)[0];
      if (estado.papeis.includes(papel)) (r.erros[papel] = r.erros[papel] || []).push(p);
    }
  }

  async function executar(rotulo, fn) {
    if (ocupado) return;
    ocupado = true;
    for (const b of painel.querySelectorAll("button")) b.disabled = true;
    dizer(rotulo + "…");
    try {
      await fn();
    } catch (e) {
      const d = e.dados || {};
      marcarErros(d.erros || (d.caminho ? [d] : []));
      if (e.status === 409) { await carregar(false); }
      if (d.codigo === "PLANO_DESATUALIZADO") delete planos[atual];
      dizer(`Não foi possível ${rotulo.toLowerCase()}: ${e.message}` + (d.dica ? ` — ${d.dica}` : ""), "erro");
    } finally {
      ocupado = false;
      desenhar();
    }
  }

  const validar = () => executar("Validar", async () => {
    const preenchidos = Object.fromEntries(Object.entries(corpoPapeis()).filter(([, v]) => v));
    if (!Object.keys(preenchidos).length) { dizer("Nada preenchido para validar.", "erro"); return; }
    const r = await api("validar", { harness: atual, papeis: preenchidos });
    marcarErros(r.problemas);
    if (r.valido) dizer("Combinações suportadas." + (r.avisos.length ? " Avisos: " + r.avisos.join("; ") : ""), "ok");
    else dizer(`${r.problemas.length} combinação(ões) não suportada(s).`, "erro");
  });

  const salvar = () => executar("Salvar", async () => {
    const r = rascunho(atual);
    const papeis = corpoPapeis();
    if (!Object.keys(papeis).length) { dizer("Nada a salvar.", "ok"); r.sujo = false; return; }
    await api("salvar", { harness: atual, revisao: estado.revisao, override: r.override, papeis });
    delete rascunhos[atual];
    delete planos[atual];
    await carregar(false);
    dizer("Perfil salvo. Veja o preview e aplique para atualizar o harness.", "ok");
  });

  const escopo = () => escopos[atual] || "usuario";

  const previa = () => executar("Gerar o preview", async () => {
    const e = escopo();
    planos[atual] = await api("preview", { harness: atual, escopo: e });
    dizer("Preview pronto: nada foi escrito ainda.", "ok");
  });

  const aplicar = () => executar("Aplicar", async () => {
    const p = planos[atual];
    const forcar = !!(document.getElementById("cf-forcar") || {}).checked;
    const r = await api("aplicar", { harness: atual, escopo: p.escopo, plano: p.plano, forcar });
    delete planos[atual];
    await carregar(false);
    dizer((r.mudou ? `Aplicado: ${r.alterados.length} arquivo(s). ` : "Nada mudou: já estava aplicado. ") + r.avisos.join(" "), "ok");
  });

  const reverter = () => executar("Reverter", async () => {
    const r = await api("reverter", { harness: atual, escopo: escopo() });
    delete planos[atual];
    await carregar(false);
    dizer(`Revertido: ${r.revertidos.length} arquivo(s). ` + r.avisos.join(" "), "ok");
  });

  function desenhar() {
    if (!estado) return;
    const d = info();
    const r = rascunho(atual);
    const cap = d.capacidades;
    for (const b of abas.children) {
      const sel = b.dataset.h === atual;
      b.setAttribute("aria-selected", String(sel));
      b.tabIndex = sel ? 0 : -1;
    }
    painel.setAttribute("aria-labelledby", "cf-aba-" + atual);
    const alternar = el("input", { type: "checkbox", id: "cf-override", checked: r.override, onchange: (e) => {
      const marcado = e.target.checked;
      delete rascunhos[atual];
      const novo = rascunho(atual);
      novo.override = marcado;
      const origem = marcado ? d.efetivo : d.global;
      for (const p of estado.papeis) novo.papeis[p] = Object.fromEntries(CAMPOS.map((c) => [c, (origem[p] || {})[c] || ""]));
      desenhar();
      document.getElementById("cf-override").focus();
    } });
    const seletorEscopo = el("select", { id: "cf-escopo", onchange: (e) => { escopos[atual] = e.target.value; delete planos[atual]; desenhar(); document.getElementById("cf-escopo").focus(); } },
      el("option", { value: "usuario", selected: escopo() === "usuario" }, "minha conta"),
      el("option", { value: "projeto", selected: escopo() === "projeto" }, "só a pasta deste projeto"));
    const sit = d.situacao[escopo()] || {};
    const plano = planos[atual];
    const conflitos = plano ? plano.conflitos.length : 0;
    painel.replaceChildren(...[
      el("p", { class: "cf-meta" }, cap.instalado ? `${NOMES[atual]} ${cap.versao || "(versão desconhecida)"}` : `${NOMES[atual]} não encontrado nesta máquina`,
        ` · delegação: ${cap.delegacao.mecanismo} · comandos: ${cap.comandos.formato}`),
      cap.avisos.length ? el("ul", { class: "cf-lista" }, cap.avisos.map((a) => el("li", null, a))) : null,
      el("details", null, el("summary", null, "Limitações deste harness"), el("ul", { class: "cf-lista" }, cap.limitacoes.map((a) => el("li", null, a)))),
      el("section", { class: "cf-cartao", "aria-labelledby": "cf-t-perfil" },
        el("h2", { id: "cf-t-perfil" }, "Perfil dos cinco agentes"),
        !wizard ? el("label", { class: "cf-opcao" }, alternar, `Usar um perfil próprio no projeto “${estado.projeto}”`) : null,
        estado.papeis.map(linha),
        el("div", { class: "cf-acoes" },
          el("button", { type: "button", id: "cf-validar", onclick: validar }, "Validar"),
          !wizard ? el("button", { type: "button", id: "cf-salvar", class: "primario", onclick: salvar }, "Salvar perfil") : null,
          r.sujo ? el("span", { class: "cf-meta" }, "alterações não salvas") : null)),
      !wizard ? el("section", { class: "cf-cartao", "aria-labelledby": "cf-t-aplicar" },
        el("h2", { id: "cf-t-aplicar" }, "Aplicar no harness"),
        el("div", { class: "cf-acoes" }, el("label", { for: "cf-escopo" }, "Onde"), seletorEscopo,
          el("button", { type: "button", id: "cf-preview", onclick: previa, disabled: r.sujo }, "Ver preview"),
          el("button", { type: "button", id: "cf-aplicar", class: "primario", onclick: aplicar, disabled: !plano || r.sujo }, "Aplicar"),
          el("button", { type: "button", id: "cf-reverter", onclick: reverter, disabled: !sit.aplicado }, "Reverter última aplicação")),
        r.sujo ? el("p", { class: "cf-meta" }, "Salve o perfil antes do preview.") : null,
        el("p", { class: "cf-meta" }, `Situação: ${sit.estado || "desconhecida"} · ${sit.destino || ""}`),
        (sit.problemas || []).length ? el("ul", { class: "cf-lista" }, sit.problemas.map((p) => el("li", null, p))) : null,
        plano ? el("div", { id: "cf-plano" },
          conflitos ? el("label", { class: "cf-opcao" }, el("input", { type: "checkbox", id: "cf-forcar" }), `Substituir ${conflitos} arquivo(s) que não são do kg (com backup)`) : null,
          plano.arquivos.map((a) => el("details", { class: "cf-arquivo" },
            el("summary", null, el("span", { class: "cf-acao " + a.acao }, a.acao), " ", a.arquivo),
            a.diff ? el("pre", { tabindex: "0", "aria-label": "Diferenças de " + a.relativo }, a.diff) : el("p", { class: "cf-meta" }, "sem mudanças"))),
          el("ul", { class: "cf-lista cf-avisos" }, plano.avisos.map((a) => el("li", null, a)))) : null) : null,
    ].filter(Boolean));
    painel.hidden = false;
  }

  async function carregar(atualizarCatalogo) {
    estado = await api("estado" + (atualizarCatalogo ? "?atualizar=1" : ""));
    document.getElementById("cf-projeto").textContent = `projeto ${estado.projeto} · ${estado.diretorio} · ${estado.arquivo}`;
    for (const h of Object.keys(rascunhos)) if (!rascunhos[h].sujo) delete rascunhos[h];
  }

  function montarAbas() {
    const ids = Object.keys(NOMES);
    abas.replaceChildren(...ids.map((h) => el("button", { type: "button", role: "tab", id: "cf-aba-" + h, "data-h": h, "aria-controls": "cf-painel",
      onclick: () => { atual = h; dizer(""); desenhar(); } }, NOMES[h])));
    abas.addEventListener("keydown", (e) => {
      const passo = { ArrowRight: 1, ArrowLeft: -1, Home: -ids.indexOf(atual), End: ids.length - 1 - ids.indexOf(atual) }[e.key];
      if (passo === undefined) return;
      e.preventDefault();
      atual = ids[(ids.indexOf(atual) + passo + ids.length) % ids.length];
      desenhar();
      document.getElementById("cf-aba-" + atual).focus();
    });
    abas.hidden = false;
  }

  document.getElementById("cf-atualizar").addEventListener("click", () => executar("Atualizar os catálogos", async () => {
    await carregar(true);
    dizer("Catálogos atualizados.", "ok");
  }));
  const tipoBanco = document.getElementById("setup-tipo");
  const urlBanco = document.getElementById("setup-url");
  const exemploBanco = document.querySelector("#setup-exemplo code");
  const ajudaBanco = document.getElementById("setup-ajuda");

  function atualizarExemploBanco() {
    const { exemplo, ajuda } = tipoBanco.selectedOptions[0].dataset;
    urlBanco.placeholder = exemplo;
    exemploBanco.textContent = exemplo;
    ajudaBanco.textContent = ajuda || "";
    ajudaBanco.hidden = !ajuda;
  }

  tipoBanco.addEventListener("change", atualizarExemploBanco);
  atualizarExemploBanco();

  document.getElementById("setup-teste").addEventListener("submit", async (event) => {
    event.preventDefault();
    const form = event.currentTarget;
    const output = document.getElementById("setup-resultado");
    const button = form.querySelector("button");
    button.disabled = true;
    output.textContent = "Testando conexão…";
    try {
      const tipo = tipoBanco.value;
      const manter = document.getElementById("setup-manter").checked;
      await api("setup/testar", {
        url: urlBanco.value,
        token: document.getElementById("setup-token").value || null,
        manter, tipo,
      });
      output.textContent = tipo === "sqlite" && !manter
        ? "Teste concluído. Um arquivo SQLite novo será criado ao abrir o banco."
        : "Conexão verificada.";
    } catch (error) {
      output.textContent = error.message;
    } finally {
      button.disabled = false;
    }
  });
  document.getElementById("setup-confirmar").addEventListener("click", async (event) => {
    const output = document.getElementById("setup-salvar-status");
    const button = event.currentTarget;
    const url = urlBanco.value;
    const manter = document.getElementById("setup-manter").checked;
    if (!url && !manter) { output.textContent = "Informe a URL do banco antes de confirmar."; return; }
    const anterior = atual;
    const perfis = {};
    for (const h of Object.keys(rascunhos)) {
      if (!rascunhos[h].sujo) continue;
      atual = h;
      const papeis = corpoPapeis();
      if (Object.keys(papeis).length) perfis[h] = papeis;
    }
    atual = anterior;
    const dados = {
      url, token: document.getElementById("setup-token").value || null, manter,
      tipo: tipoBanco.value,
      revisao: estadoSetup.revisao, revisaoPerfis: estado?.revisao ?? estadoSetup.revisaoPerfis, perfis,
    };
    const revisao = JSON.stringify(dados);
    if (revisao !== revisaoConfirmada) {
      revisaoConfirmada = revisao;
      const resumo = Object.entries(perfis).flatMap(([h, papeis]) =>
        Object.entries(papeis).map(([p, v]) => `${h}/${p}: ${v ? v.provedor + "/" + v.modelo : "remover"}`));
      output.textContent = `Banco: ${manter ? "manter o atual" : dados.tipo}. Perfis: ${resumo.join(", ") || "nenhuma alteração"}. Confira e clique novamente para salvar.`;
      button.textContent = "Confirmar e salvar";
      return;
    }
    button.disabled = true;
    output.textContent = "Validando e salvando…";
    try {
      await api("setup/concluir", dados);
      urlBanco.value = "";
      document.getElementById("setup-token").value = "";
      try { sessionStorage.removeItem("kg-config:wizard"); } catch (e) { /* sessão sem armazenamento */ }
      revisaoConfirmada = null;
      for (const r of Object.values(rascunhos)) r.sujo = false;
      let pendentes;
      try {
        estadoSetup = await api("setup");
        pendentes = estadoSetup.pendentes || [];
      } catch (error) {
        output.textContent = "Configuração salva, mas não foi possível verificar o estado; reabra o painel.";
        return;
      }
      if (automatico && estadoSetup.concluido) {
        retomarAplicacao();
        return;
      }
      output.textContent = pendentes.length
        ? `Banco salvo. Complete os cinco papéis e aplique os perfis: ${pendentes.join(", ")}; depois verifique e conclua.`
        : "Configuração concluída. Reinicie o KG para usar o banco.";
      document.getElementById("setup-finalizar").hidden = pendentes.length === 0;
      wizard = false;
      try {
        await carregar(false);
        desenhar();
      } catch (error) {
        output.textContent += " Não foi possível atualizar os perfis; reabra o painel.";
      }
    } catch (error) {
      const details = (error.dados?.erros || []).map((e) => e.mensagem).filter(Boolean);
      output.textContent = [error.message, ...details].join(" — ");
      button.disabled = false;
      revisaoConfirmada = null;
      button.textContent = "Revisar configuração";
    }
  });
  document.getElementById("setup-finalizar").addEventListener("click", async (event) => {
    const button = event.currentTarget;
    const output = document.getElementById("setup-salvar-status");
    button.disabled = true;
    try {
      await api("setup/finalizar", {});
      if (automatico) retomarAplicacao();
      else output.textContent = "Configuração concluída. Reinicie o KG para usar o banco.";
      button.hidden = true;
    } catch (error) {
      output.textContent = `${error.message}${error.dados?.dica ? " — " + error.dados.dica : ""}`;
    } finally {
      button.disabled = false;
    }
  });
  window.addEventListener("beforeunload", (e) => {
    if (Object.values(rascunhos).some((r) => r.sujo)) e.preventDefault();
  });

  function retomarAplicacao() {
    document.getElementById("setup-salvar-status").textContent = "Configuração concluída. Iniciando o banco…";
    window.parent.postMessage({ type: "kg-setup-complete" }, location.origin);
  }

  (async () => {
    if (!token && !automatico) { dizer("Sessão sem token: abra o painel por “kg config abrir” (ou kg:config).", "erro"); return; }
    try {
      if (wizard) {
        estadoSetup = await api("setup");
        if (automatico && estadoSetup.concluido) {
          retomarAplicacao();
          return;
        }
        document.getElementById("setup-concluir").hidden = false;
        document.getElementById("setup-destino").textContent = `Credenciais: ${estadoSetup.arquivo} (permissão 0600).`;
        document.getElementById("setup-manter-label").hidden = !estadoSetup.configurado;
        if (!estadoSetup.concluido && estadoSetup.pendentes?.length) {
          wizard = false;
          document.getElementById("setup-confirmar").hidden = true;
          document.getElementById("setup-finalizar").hidden = false;
          document.getElementById("setup-salvar-status").textContent = `Aplique os perfis pendentes: ${estadoSetup.pendentes.join(", ")}.`;
        }
      }
    } catch (e) {
      dizer("Não foi possível abrir o painel: " + e.message, "erro");
      return;
    }
    try {
      dizer("Carregando os catálogos de modelos…");
      await carregar(false);
      montarAbas();
      desenhar();
      dizer("Escolha um harness. Cada um tem o próprio perfil.");
    } catch (e) {
      dizer("Não foi possível carregar os catálogos de modelos: " + e.message, "erro");
    }
    document.body.dataset.pronto = "1";
  })();
})();
