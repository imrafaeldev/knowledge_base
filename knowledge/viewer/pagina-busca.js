/* Página de resultados (spec grafo-conhecimento/pagina-de-busca): busca unificada com cartão de destaque, trechos,
 * facetas e links profundos para o grafo (index.html#sel=…) e para os canvases (#c=…&secao=…).
 * Somente leitura e offline: lê graph.json, schema.json e canvas/textos.json. O texto dos dados nunca vira HTML:
 * tudo que vem dos dados entra por textContent. */
(function () {
  "use strict";
  const B = window.KGBusca;
  const KG = window.KG;
  const $ = (s) => document.querySelector(s);
  const PASSO = 20;
  const FACETAS = [
    ["natureza", "Natureza"], ["tipos", "Tipo"], ["dominios", "Domínio"], ["status", "Status"], ["tarefa", "Tarefa"],
  ];
  const NOME_NATUREZA = { no: "Nós", canvas: "Canvases" };
  const NOME_STATUS = { ativo: "ativo", vencido: "vencido", suspeito: "suspeito", obsoleto: "obsoleto" };

  const st = {
    grafo: null, schema: null, textos: [], nosPorId: new Map(), agora: new Date(), agoraParam: "",
    q: "", filtros: vazios(), limite: PASSO, cache: null,
  };

  function vazios() {
    return { natureza: [], tipos: [], dominios: [], status: [], tarefa: [] };
  }

  /** Elemento com atributos e filhos (texto sempre como nó de texto). */
  function el(tag, attrs, ...filhos) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) if (v != null && v !== false) e.setAttribute(k, v === true ? "" : v);
    for (const f of filhos.flat()) if (f != null && f !== false) e.append(f instanceof Node ? f : document.createTextNode(String(f)));
    return e;
  }

  function icone(nome) {
    const t = document.createElement("template");
    t.innerHTML = KG.icone(nome, "ico");  // SVG fixo do tema.js, sem dados
    return t.content.firstChild;
  }

  function iconeTipo(tipo) {
    const t = document.createElement("template");
    t.innerHTML = KG.iconeTipo(tipo);
    return t.content.firstChild;
  }

  /** Trecho com destaque: segmentos do motor, cada palavra casada num <mark> por textContent. */
  function trecho(segs, classe) {
    const p = el("p", { class: classe || "pb-trecho" });
    for (const s of segs || []) p.append(s.m ? el("mark", null, s.t) : document.createTextNode(s.t));
    return p;
  }

  // ---------------------------------------------------------------- URL

  function lerUrl() {
    const p = new URLSearchParams(location.search);
    st.q = p.get("q") || "";
    const f = vazios();
    for (const k of Object.keys(f)) f[k] = (p.get(k) || "").split(",").filter(Boolean);
    st.filtros = f;
    st.agoraParam = p.get("agora") || "";
    st.agora = st.agoraParam ? new Date(st.agoraParam) : new Date();
    st.limite = PASSO;
  }

  function urlAtual() {
    const p = new URLSearchParams();
    if (st.q) p.set("q", st.q);
    for (const [k, v] of Object.entries(st.filtros)) if (v.length) p.set(k, v.join(","));
    if (st.agoraParam) p.set("agora", st.agoraParam);
    const s = p.toString();
    return location.pathname + (s ? "?" + s : "");
  }

  function gravarUrl(empilhar) {
    const nova = urlAtual();
    if (nova === location.pathname + location.search) return;
    history[empilhar ? "pushState" : "replaceState"](null, "", nova);
  }

  /** Link para o visualizador do grafo a partir do fragmento do motor (#sel=… ou #c=…&secao=…). */
  function linkGrafo(frag) {
    return "index.html" + frag + (st.agoraParam ? "&agora=" + encodeURIComponent(st.agoraParam) : "");
  }

  // ---------------------------------------------------------------- busca

  function filtrosMotor(f) {
    return {
      natureza: f.natureza, tipos: f.tipos, dominios: f.dominios, status: f.status,
      tags: f.tarefa.map((t) => "tarefa-" + t),
    };
  }

  function pontuados() {
    const obsoletos = st.filtros.status.includes("obsoleto");
    const chave = st.q + "\u0000" + obsoletos;
    if (st.cache && st.cache.chave === chave) return st.cache;
    const cp = B.corpusDe(st.grafo, st.textos, st.schema.sinonimos || null, obsoletos);
    st.cache = { chave, cp, p: B.pontuar(cp, st.q) };
    return st.cache;
  }

  /** Valores de cada faceta num candidato (para contar). */
  function valores(doc) {
    const it = doc.item;
    const tags = it.tags || [];
    const tarefas = tags.filter(B.ehTarefa).map(B.nomeTarefa);
    if (doc.natureza === "canvas") return { natureza: ["canvas"], tipos: [], dominios: [], status: [], tarefa: tarefas };
    return { natureza: ["no"], tipos: [it.tipo], dominios: [B.dominioDe(it)], status: [B.statusEfetivo(it, st.agora)], tarefa: tarefas };
  }

  function contagens(p) {
    const saida = {};
    for (const [k] of FACETAS) {
      const outros = { ...st.filtros, [k]: [] };
      const { cands } = B.selecionarDocs(p, filtrosMotor(outros), st.agora);
      const c = new Map();
      for (const x of cands) for (const v of valores(x.doc)[k]) c.set(v, (c.get(v) || 0) + 1);
      saida[k] = c;
    }
    return saida;
  }

  // ---------------------------------------------------------------- render

  function nomeOpcao(k, v) {
    if (k === "natureza") return NOME_NATUREZA[v] || v;
    if (k === "dominios") {
      const d = (st.schema.dominios || []).find((x) => x.id === v);
      return d ? d.nome : v === B.SEM_DOMINIO ? "Sem domínio" : v;
    }
    if (k === "status") return NOME_STATUS[v] || v;
    return v;
  }

  function desenharFacetas(cont) {
    const corpo = $("#pb-facetas-corpo");
    corpo.replaceChildren();
    const ativos = Object.values(st.filtros).reduce((n, v) => n + v.length, 0);
    $("#pb-n-filtros").textContent = ativos ? String(ativos) : "";
    if (ativos) {
      const limpar = el("button", { type: "button", class: "link pb-limpar" }, "Limpar filtros");
      limpar.addEventListener("click", () => { st.filtros = vazios(); st.limite = PASSO; gravarUrl(true); executar(); });
      corpo.append(limpar);
    }
    for (const [k, rotulo] of FACETAS) {
      const c = cont[k];
      const opcoes = [...new Set([...c.keys(), ...st.filtros[k]])]
        .filter((v) => (c.get(v) || 0) > 0 || st.filtros[k].includes(v))
        .sort((a, b) => (c.get(b) || 0) - (c.get(a) || 0) || (a < b ? -1 : 1));
      if (!opcoes.length) continue;
      const fs = el("fieldset", { class: "pb-faceta", "data-faceta": k }, el("legend", null, rotulo));
      for (const v of opcoes) {
        const id = `pb-f-${k}-${v}`.replace(/[^a-zA-Z0-9_-]/g, "_");
        const cb = el("input", { type: "checkbox", id, value: v, checked: st.filtros[k].includes(v) });
        cb.addEventListener("change", () => {
          const lista = st.filtros[k];
          st.filtros[k] = cb.checked ? lista.concat(v) : lista.filter((x) => x !== v);
          st.limite = PASSO;
          gravarUrl(true);
          executar();
        });
        fs.append(el("label", { for: id, class: "pb-opcao" }, cb, el("span", { class: "pb-op-nome" }, nomeOpcao(k, v)),
          el("span", { class: "pb-op-n" }, String(c.get(v) || 0))));
      }
      corpo.append(fs);
    }
  }

  function seloStatus(r) {
    if (r.natureza === "canvas") return r.estado === "desatualizado" ? el("span", { class: "selo vencido" }, "desatualizado") : null;
    return r.status !== "ativo" ? el("span", { class: "selo " + r.status }, r.status) : null;
  }

  function itemResultado(r) {
    const selo = r.natureza === "no"
      ? el("span", { class: "pb-natureza" }, iconeTipo(r.tipo), r.tipo)
      : el("span", { class: "pb-natureza canvas" }, icone("documento"), "canvas");
    const li = el("li", { class: "pb-res", "data-id": r.id, "data-natureza": r.natureza,
      "data-dominio": r.natureza === "no" ? r.dominio || B.SEM_DOMINIO : null },
      el("div", { class: "pb-res-topo" }, selo, el("code", { class: "pb-id" }, r.id), seloStatus(r)),
      el("h3", { class: "pb-res-titulo" }, el("a", { href: linkGrafo(r.link), class: "pb-link" }, r.titulo)),
      trecho(r.segmentos));
    if (r.natureza === "canvas" && r.secoes.length) {
      li.append(el("ul", { class: "pb-secoes", "aria-label": "Seções que casaram" },
        r.secoes.map((s) => el("li", null, el("a", { href: linkGrafo(s.link), class: "pb-link pb-secao" }, "§ " + s.titulo),
          trecho(s.segmentos, "pb-trecho pb-trecho-secao")))));
    }
    return li;
  }

  function igualConsulta(no) {
    const alvo = B.radicais(st.q);
    if (!alvo.length) return false;
    const mesma = (ts) => ts.length === alvo.length && ts.every((t, i) => t === alvo[i]);
    const slug = no.id.slice(no.id.indexOf(":") + 1);
    return [no.titulo, slug, ...(no.apelidos || [])].some((x) => mesma(B.radicais(x)));
  }

  function desenharDestaque(env) {
    const box = $("#pb-destaque");
    box.replaceChildren();
    const [a, b] = env.resultados;
    const naturezaCanvas = st.filtros.natureza.length === 1 && st.filtros.natureza[0] === "canvas";
    const no = a && a.natureza === "no" ? st.nosPorId.get(a.id) : null;
    const mostra = no && !naturezaCanvas && (igualConsulta(no) || !b || a.pontuacao >= 1.5 * b.pontuacao);
    box.hidden = !mostra;
    if (!mostra) return;
    const dom = (st.schema.dominios || []).find((d) => d.id === no.dominio);
    const vizinhos = st.grafo.arestas
      .filter((x) => x.ciclo.status !== "obsoleto" && (x.origem === no.id || x.destino === no.id))
      .map((x) => ({ x, outro: st.nosPorId.get(x.origem === no.id ? x.destino : x.origem), saida: x.origem === no.id }))
      .filter((v) => v.outro && v.outro.ciclo.status !== "obsoleto")
      .sort((p, q) => q.x.proximidade - p.x.proximidade || (p.outro.id < q.outro.id ? -1 : 1))
      .slice(0, 6);
    const canvases = st.textos.filter((c) => (c.nos || []).includes(no.id));
    const status = B.statusEfetivo(no, st.agora);
    const partes = [
      el("div", { class: "pb-dest-topo" }, iconeTipo(no.tipo),
        el("div", null, el("h2", { class: "pb-dest-titulo" }, el("a", { href: linkGrafo("#sel=" + no.id) }, no.titulo)),
          el("div", { class: "pb-dest-meta" }, el("span", null, no.tipo), " · ", el("span", null, dom ? dom.nome : "Sem domínio"),
            status !== "ativo" ? [" ", el("span", { class: "selo " + status }, status)] : null))),
      el("p", { class: "pb-dest-resumo" }, no.resumo),
      (no.apelidos || []).length ? el("p", { class: "pb-dest-apelidos" }, "Também chamado de: ", no.apelidos.join(", ")) : null,
      vizinhos.length ? el("div", { class: "pb-dest-sec" }, el("h3", null, "Vizinhos"),
        el("ul", { class: "pb-dest-vizinhos" }, vizinhos.map((v) => el("li", null,
          el("span", { class: "pb-rel" }, (v.saida ? "→ " : "← ") + v.x.tipo),
          el("a", { href: linkGrafo("#sel=" + v.outro.id) }, v.outro.titulo))))) : null,
      canvases.length ? el("div", { class: "pb-dest-sec" }, el("h3", null, "Canvases"),
        el("ul", { class: "pb-dest-canvases" }, canvases.map((c) => el("li", null,
          el("a", { href: linkGrafo("#c=" + c.id) }, icone("documento"), c.titulo))))) : null,
      el("div", { class: "pb-dest-acoes" },
        el("a", { class: "pb-acao", href: linkGrafo("#sel=" + no.id) }, "Abrir no grafo"),
        el("a", { class: "pb-acao", href: linkGrafo("#sel=" + no.id + "&modo=foco") }, "Ver vizinhança")),
    ];
    box.append(...partes.filter(Boolean));
  }

  function desenharAviso(env) {
    const aviso = $("#pb-aviso");
    aviso.replaceChildren();
    const temFiltro = Object.values(st.filtros).some((v) => v.length);
    if (!env.total && st.q.trim()) {
      aviso.append(el("p", null, `Nenhum resultado para “${st.q.trim()}”.`));
      if (temFiltro) {
        const b = el("button", { type: "button", class: "link" }, "Remover os filtros");
        b.addEventListener("click", () => { st.filtros = vazios(); gravarUrl(true); executar(); });
        aviso.append(el("p", null, "Há filtros ativos. ", b));
      }
    } else if (env.parcial && env.total) {
      const p = el("p", null, "Nenhum resultado com todos os termos. ");
      if (env.termosAusentes.length) p.append("Faltando: ", ...env.termosAusentes.flatMap((t, i) => [i ? ", " : "", el("s", null, t)]));
      else p.append("Mostrando os que têm parte deles.");
      aviso.append(p);
    }
    aviso.hidden = !aviso.childNodes.length;
  }

  function executar() {
    const { cp, p } = pontuados();
    const env = B.selecionar(cp, p, filtrosMotor(st.filtros), st.limite, st.agora);
    const q = st.q.trim();
    $("#pb-total").textContent = q
      ? `${env.total} ${env.total === 1 ? "resultado" : "resultados"} para “${q}”`
      : `${env.total} ${env.total === 1 ? "item" : "itens"} no projeto`;
    desenharAviso(env);
    desenharDestaque(env);
    $("#pb-lista").replaceChildren(...env.resultados.map(itemResultado));
    $("#pb-mais").hidden = env.total <= env.resultados.length;
    desenharFacetas(contagens(p));
    document.title = (q ? q + " — " : "") + "Busca — Grafo de conhecimento";
    document.body.dataset.pronto = "1";
  }

  // ---------------------------------------------------------------- interação

  function links() {
    return [...document.querySelectorAll("#pb-destaque .pb-dest-titulo a, #pb-lista .pb-link")];
  }

  function montar() {
    for (const e of document.querySelectorAll("[data-ico]")) {
      e.replaceWith(icone(e.dataset.ico));
    }
    const voltar = $("#pb-voltar");
    voltar.setAttribute("href", "index.html" + (st.agoraParam ? "#agora=" + encodeURIComponent(st.agoraParam) : ""));
    const campo = $("#pb-q");
    campo.value = st.q;
    let espera = null;
    campo.addEventListener("input", () => {
      clearTimeout(espera);
      espera = setTimeout(() => { st.q = campo.value; st.limite = PASSO; gravarUrl(false); executar(); }, 120);
    });
    $("#pb-form").addEventListener("submit", (e) => {
      e.preventDefault();
      clearTimeout(espera);
      st.q = campo.value;
      st.limite = PASSO;
      gravarUrl(true);
      executar();
    });
    campo.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown") { const l = links(); if (l.length) { e.preventDefault(); l[0].focus(); } }
    });
    document.addEventListener("keydown", (e) => {
      const alvo = e.target;
      const digitando = alvo && (alvo.tagName === "INPUT" || alvo.tagName === "TEXTAREA");
      if (e.key === "/" && !digitando && !e.ctrlKey && !e.metaKey) { e.preventDefault(); campo.focus(); campo.select(); return; }
      if ((e.key === "ArrowDown" || e.key === "ArrowUp") && alvo && alvo.classList && (alvo.classList.contains("pb-link") || alvo.closest(".pb-dest-titulo"))) {
        const l = links();
        const i = l.indexOf(alvo);
        e.preventDefault();
        if (e.key === "ArrowDown" && i < l.length - 1) l[i + 1].focus();
        else if (e.key === "ArrowUp") (i > 0 ? l[i - 1] : campo).focus();
      }
    });
    $("#pb-mais").addEventListener("click", () => { st.limite += PASSO; executar(); });
    const btnF = $("#pb-btn-facetas");
    btnF.addEventListener("click", () => {
      const aberto = btnF.getAttribute("aria-expanded") !== "true";
      btnF.setAttribute("aria-expanded", String(aberto));
      document.body.classList.toggle("pb-facetas-abertas", aberto);
    });
    window.addEventListener("popstate", () => { lerUrl(); campo.value = st.q; executar(); });
    const seletor = window.KGTemas.seletor((id) => {
      document.documentElement.dataset.tema = id;
      try { localStorage.setItem(document.documentElement.dataset.temaChave, JSON.stringify(id)); } catch (e) { /* sem armazenamento */ }
    });
    $("#pb-tema").addEventListener("click", () => seletor.abrir());
  }

  async function iniciar() {
    lerUrl();
    const json = (u, padrao) => fetch(u, { cache: "no-store" }).then((r) => (r.ok ? r.json() : padrao)).catch(() => padrao);
    const [grafo, schema, textos] = await Promise.all([json("graph.json", null), json("schema.json", {}), json("canvas/textos.json", [])]);
    if (!grafo) { $("#pb-total").textContent = "Não foi possível carregar o grafo."; return; }
    st.grafo = grafo;
    st.schema = schema || {};
    st.textos = Array.isArray(textos) ? textos : [];
    st.nosPorId = new Map(grafo.nos.map((n) => [n.id, n]));
    montar();
    executar();
    if (!st.q) $("#pb-q").focus();
  }

  iniciar();
})();
