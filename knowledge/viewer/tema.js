/* Tema: tokens CSS → JS, contraste WCAG, formas e ícones por tipo e selos de estado (design.md D2, D3, D4).
 * Único arquivo JS autorizado a conter literais de cor (os valores reais vêm dos blocos de tokens de app.css).
 * As partes puras rodam no Node (tests/viewer/test_tema.mjs).
 * Ícones: paths do Lucide (ISC, https://lucide.dev), copiados — ver vendor/VERSIONS.md. */
(function (raiz) {
  "use strict";

  // ---------------------------------------------------------------- contraste (WCAG 2.1)

  function rgb(cor) {
    let h = String(cor).trim().replace(/^#/, "");
    if (h.length === 3 || h.length === 4) h = h.split("").map((c) => c + c).join("");
    return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16));
  }

  function luminancia(cor) {
    const [r, g, b] = rgb(cor).map((v) => {
      const c = v / 255;
      return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }

  function contraste(a, b) {
    const [x, y] = [luminancia(a), luminancia(b)].sort((p, q) => q - p);
    return (x + 0.05) / (y + 0.05);
  }

  /** Mistura duas cores hex (t = fração de b). */
  function misturar(a, b, t) {
    const pa = rgb(a), pb = rgb(b);
    return "#" + pa.map((v, i) => Math.round(v + (pb[i] - v) * t).toString(16).padStart(2, "0")).join("");
  }

  /** Pares verificados pelo teste de contraste: [frente, fundo, mínimo, máximo?]. */
  const SUPERFICIES = ["--sup-0", "--sup-1", "--sup-2", "--sup-3"];
  const PARES_CONTRASTE = [
    ...["--texto", "--texto-2", "--texto-3"].flatMap((t) => SUPERFICIES.map((s) => [t, s, 4.5])),
    ...["--st-ativo", "--st-vencido", "--st-suspeito", "--st-obsoleto", "--foco", "--est-selecao", "--est-caminho", "--est-impacto"]
      .map((t) => [t, "--sup-0", 3]),
    ...["--st-ativo", "--st-vencido", "--st-suspeito", "--st-obsoleto"].map((t) => [t, "--sup-2", 3]),
    ...["--lente-1", "--lente-2", "--lente-3", "--lente-4", "--lente-5"].flatMap((t) => [[t, "--sup-0", 3], [t, "--sup-2", 3]]),
    ...["--dom-1", "--dom-2", "--dom-3", "--dom-4", "--dom-5", "--dom-6", "--dom-7", "--dom-8"].map((t) => [t, "--sup-0", 3]),
    ["--borda-controle", "--sup-1", 3],
    ["--foco", "--sup-1", 3],
    ["--foco", "--sup-2", 3],
    ["--texto-inverso", "--azul", 4.5],
    ["--grade", "--sup-0", 1, 1.3],
    ["--grade-forte", "--sup-0", 1, 1.3],
  ];

  // ---------------------------------------------------------------- formas e ícones por tipo (D3)

  const FORMA_TIPO = {
    servico: "round-hexagon", modulo: "round-octagon", arquivo: "cut-rectangle", conceito: "ellipse",
    "regra-negocio": "round-diamond", fluxo: "round-pentagon", endpoint: "rhomboid", evento: "round-triangle",
    tabela: "barrel", decisao: "round-tag", pesquisa: "concave-hexagon", runbook: "bottom-round-rectangle",
  };

  const P = {
    servidor: '<rect width="20" height="8" x="2" y="2" rx="2"/><rect width="20" height="8" x="2" y="14" rx="2"/><path d="M6 6h.01M6 18h.01"/>',
    pacote: '<path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"/><path d="M12 22V12"/><path d="m3.3 7 7.7 4.73a2 2 0 0 0 2 0L20.7 7"/><path d="m7.5 4.27 9 5.15"/>',
    documento: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M16 13H8M16 17H8M10 9H8"/>',
    atomo: '<circle cx="12" cy="12" r="1"/><path d="M20.2 20.2c2.04-2.03.02-7.36-4.5-11.9-4.54-4.52-9.87-6.54-11.9-4.5-2.04 2.03-.02 7.36 4.5 11.9 4.54 4.52 9.87 6.54 11.9 4.5Z"/><path d="M15.7 15.7c4.52-4.54 6.54-9.87 4.5-11.9-2.03-2.04-7.36-.02-11.9 4.5-4.52 4.54-6.54 9.87-4.5 11.9 2.03 2.04 7.36.02 11.9-4.5Z"/>',
    balanca: '<path d="m16 16 3-8 3 8c-.87.65-1.92 1-3 1s-2.13-.35-3-1Z"/><path d="m2 16 3-8 3 8c-.87.65-1.92 1-3 1s-2.13-.35-3-1Z"/><path d="M7 21h10M12 3v18M3 7h2c2 0 5-1 7-2 2 1 5 2 7 2h2"/>',
    fluxo: '<rect width="8" height="8" x="3" y="3" rx="2"/><path d="M7 11v4a2 2 0 0 0 2 2h4"/><rect width="8" height="8" x="13" y="13" rx="2"/>',
    plugue: '<path d="M12 22v-5M9 8V2M15 8V2"/><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"/>',
    raio: '<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>',
    tabela: '<path d="M12 3v18"/><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18M3 15h18"/>',
    marco: '<path d="M12 13v8M12 3v3"/><path d="M4 6a1 1 0 0 0-1 1v5a1 1 0 0 0 1 1h13a2 2 0 0 0 1.15-.37l3.43-2.31a1 1 0 0 0 0-1.64l-3.43-2.31A2 2 0 0 0 17 6z"/>',
    lupa: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
    terminal: '<path d="m4 17 6-6-6-6M12 19h8"/>',
    // interface
    mapa: '<path d="M14.1 5.55a2 2 0 0 0 1.79 0l3.66-1.83A1 1 0 0 1 21 4.62v12.76a1 1 0 0 1-.55.9l-4.56 2.27a2 2 0 0 1-1.79 0l-4.2-2.1a2 2 0 0 0-1.8 0l-3.65 1.83A1 1 0 0 1 3 19.38V6.62a1 1 0 0 1 .55-.9l4.56-2.27a2 2 0 0 1 1.79 0z"/><path d="M15 5.76v15M9 3.24v15"/>',
    mira: '<circle cx="12" cy="12" r="10"/><path d="M22 12h-4M6 12H2M12 6V2M12 22v-4"/>',
    rota: '<circle cx="6" cy="19" r="3"/><path d="M9 19h8.5a3.5 3.5 0 0 0 0-7h-11a3.5 3.5 0 0 1 0-7H15"/><circle cx="18" cy="5" r="3"/>',
    pulso: '<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>',
    camadas: '<path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65M22 12.65l-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/>',
    mais: '<path d="M5 12h14M12 5v14"/>',
    menos: '<path d="M5 12h14"/>',
    ajustar: '<path d="M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3M16 21h3a2 2 0 0 0 2-2v-3"/>',
    redefinir: '<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>',
    copiar: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
    voltar: '<path d="m12 19-7-7 7-7M19 12H5"/>',
    avancar: '<path d="M5 12h14M12 5l7 7-7 7"/>',
    fechar: '<path d="M18 6 6 18M6 6l12 12"/>',
    reticencias: '<circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/>',
    comando: '<path d="M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3"/>',
    menu: '<path d="M4 12h16M4 6h16M4 18h16"/>',
    painel: '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M15 3v18"/>',
    rede: '<rect x="16" y="16" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="9" y="2" width="6" height="6" rx="1"/><path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3M12 12V8"/>',
    garfo: '<circle cx="12" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><circle cx="18" cy="6" r="3"/><path d="M18 9v2c0 .6-.4 1-1 1H7c-.6 0-1-.4-1-1V9M12 12v3"/>',
    relogio: '<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>',
    alerta: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4M12 17h.01"/>',
    confere: '<path d="M20 6 9 17l-5-5"/>',
    chama: '<path d="M8.5 14.5A2.5 2.5 0 0 0 11 12c0-1.38-.5-2-1-3-1.07-2.14-.22-4.05 2-6 .5 2.5 2 4.9 4 6.5 2 1.6 3 3.5 3 5.5a7 7 0 1 1-14 0c0-1.15.43-2.29 1-3a2.5 2.5 0 0 0 2.5 2.5z"/>',
    alfinete: '<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>',
    baixar: '<path d="M12 3v12M7 10l5 5 5-5M5 21h14"/>',
    expandir: '<path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7"/>',
    ajuda: '<circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3M12 17h.01"/>',
    filtro: '<path d="M22 3H2l8 9.46V19l4 2v-8.54L22 3z"/>',
    olho: '<path d="M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0"/><circle cx="12" cy="12" r="3"/>',
    paleta: '<path d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z"/><path d="M13.5 6.5h.01M17.5 10.5h.01M6.5 12.5h.01M8.5 7.5h.01"/>',
    logo: '<circle cx="12" cy="12" r="3"/><circle cx="4" cy="5" r="2"/><circle cx="20" cy="5" r="2"/><circle cx="4" cy="19" r="2"/><circle cx="20" cy="19" r="2"/><path d="M5.6 6.2 9.8 10M18.4 6.2 14.2 10M5.6 17.8l4.2-3.8M18.4 17.8l-4.2-3.8"/>',
  };

  const ICONE_TIPO = {
    servico: "servidor", modulo: "pacote", arquivo: "documento", conceito: "atomo", "regra-negocio": "balanca",
    fluxo: "fluxo", endpoint: "plugue", evento: "raio", tabela: "tabela", decisao: "marco", pesquisa: "lupa", runbook: "terminal",
  };

  /** SVG inline para a interface (cor por currentColor via CSS). */
  function icone(nome, classe) {
    return `<svg class="${classe || "ico"}" viewBox="0 0 24 24" aria-hidden="true" focusable="false">${P[nome] || ""}</svg>`;
  }

  const SELO = { critico: "chama", suspeito: "alerta", vencido: "relogio" };

  const cacheImg = new Map();
  /** Imagem do nó (data URI): ícone do tipo no centro e, opcionalmente, um selo no canto superior direito. */
  function imagemNo(tipo, cor, selo, corSelo, fundoSelo, corDoc, marca) {
    const k = [tipo, cor, selo, corSelo, fundoSelo, corDoc, marca].join("|");
    if (cacheImg.has(k)) return cacheImg.get(k);
    const ic = P[ICONE_TIPO[tipo] || "atomo"];
    let svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" width="96" height="96">` +
      `<g transform="translate(13.2 13.2) scale(0.9)" fill="none" stroke="${cor}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${ic}</g>`;
    if (selo) {
      svg += `<circle cx="40" cy="8" r="7.2" fill="${fundoSelo}" stroke="${corSelo}" stroke-width="1.6"/>` +
        `<g transform="translate(35.2 3.2) scale(0.4)" fill="none" stroke="${corSelo}" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round">${P[SELO[selo]]}</g>`;
    }
    if (corDoc) {
      // nó explicado por canvas: selo de documento no canto inferior direito (o de saúde fica em cima)
      svg += `<circle cx="40" cy="40" r="7.2" fill="${fundoSelo}" stroke="${corDoc}" stroke-width="1.6"/>` +
        `<g transform="translate(35.2 35.2) scale(0.4)" fill="none" stroke="${corDoc}" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round">${P.documento}</g>`;
    }
    if (marca) {
      // faixa de risco de uma lente de qualidade: marca de exclamação no canto inferior esquerdo (sinal além da cor)
      svg += `<circle cx="8" cy="40" r="7.2" fill="${fundoSelo}" stroke="${marca}" stroke-width="1.6"/>` +
        `<path d="M8 35.6v5.2M8 44.4h.01" fill="none" stroke="${marca}" stroke-width="2.2" stroke-linecap="round"/>`;
    }
    svg += "</svg>";
    const uri = "data:image/svg+xml;utf8," + encodeURIComponent(svg);
    cacheImg.set(k, uri);
    return uri;
  }

  /** Ícone do tipo como SVG inline, colorido pelo token do tipo (palette, legenda). */
  function iconeTipo(tipo) {
    const t = FORMA_TIPO[tipo] ? tipo : "outro";
    return `<span class="ic-tipo" style="color:var(--tipo-${t})">${icone(ICONE_TIPO[tipo] || "atomo")}</span>`;
  }

  /** Ícone do tipo como data URI (inspector). */
  function imagemTipo(tipo, cor) { return imagemNo(tipo, cor, null); }

  // ---------------------------------------------------------------- leitura dos tokens no navegador

  const TIPOS = Object.keys(FORMA_TIPO);
  const CATS = ["dependencia", "producao", "estrutura", "conhecimento", "contextual", "agregada"];

  function lerTokens(doc) {
    const cs = getComputedStyle((doc || document).documentElement);
    const v = (n) => cs.getPropertyValue(n).trim();
    return {
      id: (doc || document).documentElement.dataset.tema || "grafite",
      sup: [v("--sup-0"), v("--sup-1"), v("--sup-2"), v("--sup-3")],
      borda: v("--borda"), bordaForte: v("--borda-forte"), aresta: v("--aresta"), grade: v("--grade"), gradeForte: v("--grade-forte"),
      texto: v("--texto"), texto2: v("--texto-2"), texto3: v("--texto-3"),
      azul: v("--azul"), cyan: v("--cyan"), violeta: v("--violeta"), foco: v("--foco"),
      status: { ativo: v("--st-ativo"), vencido: v("--st-vencido"), suspeito: v("--st-suspeito"), obsoleto: v("--st-obsoleto") },
      est: { canvas: v("--est-canvas"), selecao: v("--est-selecao"), caminho: v("--est-caminho"), impacto: v("--est-impacto"), busca: v("--est-busca"),
        saida: v("--est-saida"), entrada: v("--est-entrada"), hover: v("--est-hover") },
      tipo: Object.fromEntries(TIPOS.map((t) => [t, v("--tipo-" + t)]).concat([["outro", v("--tipo-outro")]])),
      cat: Object.fromEntries(CATS.map((c) => [c, v("--cat-" + c)])),
      dom: [1, 2, 3, 4, 5, 6, 7, 8].map((i) => v("--dom-" + i)),
      domNenhum: v("--dom-nenhum"),
      // lentes de qualidade (lentes.js): 1–4 em escala do recente/verificável ao antigo/frágil; 5 é a cor extra (sem revisão, autor desconhecido)
      lente: [1, 2, 3, 4, 5].map((i) => v("--lente-" + i)),
      fonteUi: v("--fonte-ui"),
    };
  }

  /** Relê os tokens do tema ativo para dentro do mesmo objeto KG.TEMA (os módulos guardam referências a ele e às suas partes). */
  function relerTema() {
    const novo = lerTokens(document), alvo = raiz.KG.TEMA;
    for (const [k, v] of Object.entries(novo)) {
      if (Array.isArray(v)) alvo[k].splice(0, alvo[k].length, ...v);
      else if (v && typeof v === "object") Object.assign(alvo[k], v);
      else alvo[k] = v;
    }
    cacheImg.clear();
    return alvo;
  }

  const api = { rgb, luminancia, contraste, misturar, PARES_CONTRASTE, FORMA_TIPO, ICONE_TIPO, ICONES: P, icone, iconeTipo, imagemNo,
    imagemTipo, lerTokens, relerTema, TIPOS };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KG = raiz.KG || {};
  Object.assign(raiz.KG, api);
  if (typeof document !== "undefined" && document.documentElement) {
    raiz.KG.TEMA = lerTokens(document);
  }
})(typeof window !== "undefined" ? window : globalThis);
