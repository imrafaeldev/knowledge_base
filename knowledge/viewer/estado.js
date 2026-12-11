/* Estado compartilhado, constantes e leitura/escrita da URL (design.md D10). */
(function () {
  "use strict";
  window.KG = window.KG || {};

  const B = window.KGBusca;
  const STATUS = ["ativo", "vencido", "suspeito", "obsoleto"];
  const STATUS_PADRAO = ["ativo", "vencido", "suspeito"];
  const LIMITE_PADRAO = 600;
  const HUB_PADRAO = 12;
  const FOLHAS_COLAPSO = 30;
  const GRUPOS = ["nenhum", "dominio", "repo", "tipo", "tag", "comunidade"];
  const LAYOUTS = ["forcas", "concentrico", "hierarquico", "dominio"];
  const CORES = ["tipo", "dominio"];
  const CAMADAS = ["regioes", "grade"];
  // regiões de domínio são opt-in: no layout de forças os domínios se entremeiam e as manchas viram ruído
  const CAMADAS_PADRAO = ["grade"];
  const MODOS = ["foco", "impacto", "caminho"];
  const SENTIDOS = ["impactados", "dependencias"];
  // Cores derivadas dos tokens CSS (tema.js); nenhum literal aqui; relidos a cada troca de tema.
  const TEMA = window.KG.TEMA;
  const COR_STATUS = TEMA.status;
  const PALETA = TEMA.dom;
  const COR_CAT = TEMA.cat;
  const SETA_CAT = { dependencia: "triangle", producao: "triangle-backcurve", estrutura: "diamond", conhecimento: "vee", contextual: "triangle-tee" };
  const NOME_CAT = { dependencia: "dependência", producao: "produção", estrutura: "estrutura", conhecimento: "conhecimento", contextual: "contextual" };

  const $ = (sel) => document.querySelector(sel);
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  const estado = {
    grafo: { nos: [], arestas: [] },
    schema: null,
    nosPorId: new Map(),
    arestasPorNo: new Map(),
    idx: null,
    grau: new Map(),
    freqTags: new Map(),
    corTipo: {},
    forcados: new Set(),
    posModo: new Map(),
    posicoes: new Map(),
    fixados: new Set(),
    cy: null,
    agora: new Date(),
    contagemRecriacoes: 0,
    hubInfo: new Map(),
    ocultos: new Map(),
    membrosGrupo: new Map(),
    grupoInfo: new Map(),
    busca: null,
    mudancas: null, // modo Mudanças ativo: { periodo, eventos, marcas, removidos, carregando, erro } (mudancas.js)
    hover: "",
    cacheModo: null,
    teste: /[?&]teste=1/.test(location.search),
  };

  // ---------------------------------------------------------------- preferências do navegador

  function prefLer(chave, padrao) {
    try {
      const v = localStorage.getItem("kg-viewer:" + chave);
      return v == null ? padrao : JSON.parse(v);
    } catch (e) { return padrao; }
  }
  function prefEscrever(chave, valor) {
    try { localStorage.setItem("kg-viewer:" + chave, JSON.stringify(valor)); } catch (e) { /* sem armazenamento */ }
  }

  // ---------------------------------------------------------------- filtros e exploração ↔ URL

  function lerFiltros() {
    const p = new URLSearchParams(location.hash.slice(1));
    const lista = (k) => (p.get(k) ? p.get(k).split(",").filter(Boolean) : []);
    const num = (k, padrao) => (p.has(k) && p.get(k) !== "" && !isNaN(+p.get(k)) ? +p.get(k) : padrao);
    const prof = Math.floor(num("prof", 3));
    return {
      status: p.has("status") ? lista("status") : STATUS_PADRAO.slice(),
      tipos: lista("tipos"),
      rel: lista("rel"),
      tags: lista("tags"),
      repos: lista("repos"),
      dominios: lista("dominios"),
      nivelMin: num("nivelMin", 0),
      nivelMax: num("nivelMax", 5),
      prox: num("prox", 0),
      vence: num("vence", null),
      limite: num("limite", LIMITE_PADRAO),
      sel: p.get("sel") || "",
      agora: p.get("agora") || "",
      grupo: GRUPOS.includes(p.get("grupo")) ? p.get("grupo") : "nenhum",
      gcol: lista("gcol"),
      hub: Math.max(2, Math.floor(num("hub", HUB_PADRAO))),
      recolhidos: lista("recolhidos"),
      expandidos: lista("expandidos"),
      modo: MODOS.includes(p.get("modo")) ? p.get("modo") : "foco",
      sentido: SENTIDOS.includes(p.get("sentido")) ? p.get("sentido") : "impactados",
      prof: prof >= 1 && prof <= 6 ? prof : 3,
      relImpacto: p.has("relImpacto") ? lista("relImpacto") : null,
      de: p.get("de") || "",
      para: p.get("para") || "",
      layout: LAYOUTS.includes(p.get("layout")) ? p.get("layout") : "forcas",
      cor: CORES.includes(p.get("cor")) ? p.get("cor") : "tipo",
      // lente de qualidade (lentes.js): o que a cor dos nós representa; a faixa só vale fora da lente "tipo"
      lente: window.KGLentes.IDS.includes(p.get("lente")) ? p.get("lente") : window.KGLentes.PADRAO,
      faixa: window.KGLentes.IDS.includes(p.get("lente")) && p.get("lente") !== window.KGLentes.PADRAO ? p.get("faixa") || "" : "",
      // modo Mudanças (mudancas.js): período do diário (24h, 7d, 30d ou AAAA-MM-DD); vazio = modo desligado
      mud: window.KGMudancas.periodoValido(p.get("mud")),
      rep: Math.max(0.5, Math.min(3, num("rep", 1))),
      repInter: Math.max(1, Math.min(3, num("repInter", 1))),
      // "-" desliga todas; valores desconhecidos caem no padrão
      // canvas encaixado no espaço único (espaco.js)
      c: p.get("c") || "",
      t: p.get("t") || "",
      passo: Math.max(1, Math.floor(num("passo", 1))),
      // leitura do canvas: Foco (o legado perfil=guiado também liga o Foco; perfilLegado só é repassado ao leitor)
      foco: p.get("foco") === "1" || p.get("perfil") === "guiado",
      perfilLegado: p.get("perfil") || "",
      secao: p.get("secao") || "",
      camadas: !p.has("camadas") ? CAMADAS_PADRAO.slice() : p.get("camadas") === "-" ? []
        : (lista("camadas").filter((c) => CAMADAS.includes(c)).length ? lista("camadas").filter((c) => CAMADAS.includes(c)) : CAMADAS_PADRAO.slice()),
    };
  }

  function escreverFiltros(f) {
    const p = new URLSearchParams();
    const statusPadrao = f.status.length === STATUS_PADRAO.length && STATUS_PADRAO.every((s) => f.status.includes(s));
    if (!statusPadrao) p.set("status", f.status.join(","));
    for (const k of ["tipos", "rel", "tags", "repos", "dominios"]) if (f[k].length) p.set(k, f[k].join(","));
    if (f.nivelMin > 0) p.set("nivelMin", f.nivelMin);
    if (f.nivelMax < 5) p.set("nivelMax", f.nivelMax);
    if (f.prox > 0) p.set("prox", f.prox);
    if (f.vence != null) p.set("vence", f.vence);
    if (f.limite !== LIMITE_PADRAO) p.set("limite", f.limite);
    if (f.sel) p.set("sel", f.sel);
    if (f.agora) p.set("agora", f.agora);
    if (f.grupo !== "nenhum") p.set("grupo", f.grupo);
    if (f.gcol.length) p.set("gcol", f.gcol.join(","));
    if (f.hub !== HUB_PADRAO) p.set("hub", f.hub);
    if (f.recolhidos.length) p.set("recolhidos", f.recolhidos.join(","));
    if (f.expandidos.length) p.set("expandidos", f.expandidos.join(","));
    if (f.modo !== "foco") p.set("modo", f.modo);
    if (f.modo === "impacto") {
      if (f.sentido !== "impactados") p.set("sentido", f.sentido);
      if (f.prof !== 3) p.set("prof", f.prof);
      if (f.relImpacto) p.set("relImpacto", f.relImpacto.join(","));
    }
    if (f.modo === "caminho") {
      if (f.de) p.set("de", f.de);
      if (f.para) p.set("para", f.para);
    }
    if (f.layout && f.layout !== "forcas") p.set("layout", f.layout);
    if (f.cor && f.cor !== "tipo") p.set("cor", f.cor);
    if (f.lente && f.lente !== window.KGLentes.PADRAO) {
      p.set("lente", f.lente);
      if (f.faixa) p.set("faixa", f.faixa);
    }
    if (f.mud) p.set("mud", f.mud);
    if (f.rep !== 1) p.set("rep", String(Math.round(f.rep * 10) / 10));
    if (f.repInter !== 1) p.set("repInter", String(Math.round(f.repInter * 10) / 10));
    const cam = f.camadas || CAMADAS_PADRAO;
    if (cam.length !== CAMADAS_PADRAO.length || !CAMADAS_PADRAO.every((c) => cam.includes(c))) p.set("camadas", cam.join(",") || "-");
    if (f.c) {
      p.set("c", f.c);
      if (f.foco) p.set("foco", "1");
      if (f.secao) p.set("secao", f.secao);
    }
    if (f.t) { p.set("t", f.t); p.set("passo", f.passo || 1); }
    const novo = p.toString();
    // preserva o estado da entrada (a sentinela das camadas móveis) e lembra a URL vigente para o Voltar do sistema
    if (location.hash.slice(1) !== novo) history.replaceState(history.state, "", location.pathname + location.search + (novo ? "#" + novo : ""));
    window.KG.urlVigente = location.href;
  }

  // Cytoscape não aceita aspas nem system-ui em font-family; o canvas de medição usa a mesma lista.
  const familiaFonte = () => (estado.teste ? "DejaVu Sans, sans-serif" : "Helvetica Neue, Helvetica, Arial, sans-serif");

  Object.assign(window.KG, {
    familiaFonte, B, STATUS, STATUS_PADRAO, LIMITE_PADRAO, HUB_PADRAO, FOLHAS_COLAPSO, GRUPOS, MODOS, SENTIDOS, COR_STATUS, PALETA,
    LAYOUTS, CORES, CAMADAS, CAMADAS_PADRAO, TEMA,
    COR_CAT, SETA_CAT, NOME_CAT, $, esc, estado, prefLer, prefEscrever, lerFiltros, escreverFiltros,
  });
})();
