/* Gráficos estatísticos do kg: barras, linhas, área, pizza, dispersão e histograma.
 * Usado pelo leitor de canvases (bloco `visual`) e pelo inspector do grafo (painel.js).
 * SVG acessível: cada gráfico tem resumo por aria-label, legenda em texto e os dados numa tabela.
 * As partes puras (escala, percentuais, histograma) rodam no Node em tests/viewer/test_graficos.mjs. */
(function (raiz) {
  "use strict";

  const TIPOS = ["barras", "linhas", "area", "pizza", "dispersao", "histograma"];
  const NS = "http://www.w3.org/2000/svg";
  const NOME = { barras: "barras", linhas: "linhas", area: "área", pizza: "pizza", dispersao: "dispersão", histograma: "histograma" };
  const NOME_PROC = { verificado: "verificado", inferido: "inferido", hipotetico: "hipotético" };
  const NUM = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 2 });
  const PCT = new Intl.NumberFormat("pt-BR", { style: "percent", maximumFractionDigits: 1 });

  const fmt = (v) => (v == null ? "—" : NUM.format(Number(v) || 0));
  const fmtPct = (v) => PCT.format(v);
  const classe = (i) => "g-c" + ((i % 8) + 1);

  /** Escala com passo "redondo" (1, 2 ou 5 × 10ⁿ) cobrindo [min, max]. */
  function escalaBonita(min, max, alvo) {
    if (!Number.isFinite(min) || !Number.isFinite(max)) return { min: 0, max: 1, passo: 0.25 };
    if (min === max) { const d = Math.abs(min) || 1; min -= d / 2; max += d / 2; }
    const bruto = (max - min) / (alvo || 4);
    const mag = Math.pow(10, Math.floor(Math.log10(bruto)));
    const norma = bruto / mag;
    const passo = (norma <= 1 ? 1 : norma <= 2 ? 2 : norma <= 5 ? 5 : 10) * mag;
    return { min: Math.floor(min / passo) * passo, max: Math.ceil(max / passo) * passo, passo };
  }

  /** Fração de cada valor no total positivo (0 quando o total é zero). */
  function percentuais(valores) {
    const total = valores.reduce((soma, v) => soma + Math.max(0, Number(v) || 0), 0);
    return valores.map((v) => (total > 0 ? Math.max(0, Number(v) || 0) / total : 0));
  }

  /** Faixas de um histograma; todos os valores entram, inclusive o máximo. */
  function histograma(valores, bins) {
    const nums = valores.map(Number).filter(Number.isFinite);
    if (!nums.length) return [];
    const min = Math.min(...nums), max = Math.max(...nums);
    if (min === max) return [{ inicio: min, fim: max, quantidade: nums.length }];
    const n = Math.max(1, Math.min(20, bins || Math.ceil(Math.sqrt(nums.length))));
    const largura = (max - min) / n;
    const faixas = Array.from({ length: n }, (_, i) => ({ inicio: min + i * largura, fim: min + (i + 1) * largura, quantidade: 0 }));
    for (const v of nums) faixas[Math.min(n - 1, Math.floor((v - min) / largura))].quantidade += 1;
    return faixas;
  }

  // ------------------------------------------------------------------ DOM

  function el(tag, attrs, ...filhos) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v == null || v === false) continue;
      if (k === "class") e.className = v;
      else e.setAttribute(k, v === true ? "" : String(v));
    }
    for (const f of filhos.flat()) if (f != null && f !== false) e.append(f instanceof Node ? f : document.createTextNode(String(f)));
    return e;
  }

  function svg(tag, attrs, ...filhos) {
    const e = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs || {})) if (v != null && v !== false) e.setAttribute(k, v === true ? "" : String(v));
    for (const f of filhos.flat()) if (f != null && f !== false) e.append(f instanceof Node ? f : document.createTextNode(String(f)));
    return e;
  }

  const curto = (texto, max) => (texto.length > max ? texto.slice(0, Math.max(1, max - 1)) + "…" : texto);

  function vazio(mensagem) {
    return el("p", { class: "g-vazio", role: "note" }, mensagem || "Sem dados para o gráfico.");
  }

  function legenda(itens) {
    if (!itens.length) return null;
    return el("ul", { class: "g-legenda" }, itens.map((it) => el("li", null,
      el("span", { class: "g-amostra " + it.classe, "aria-hidden": "true" }),
      el("span", null, it.rotulo),
      it.valor ? el("span", { class: "g-valor-legenda" }, " " + it.valor) : null,
      it.procedencia ? el("span", { class: "g-proc" }, " — " + (NOME_PROC[it.procedencia] || it.procedencia)) : null)));
  }

  function tabela(cabecalho, linhas, rotulo) {
    const t = el("table", null,
      el("thead", null, el("tr", null, cabecalho.map((h) => el("th", { scope: "col" }, h)))),
      el("tbody", null, linhas.map((l) => el("tr", null, l.map((c, i) => el(i === 0 ? "th" : "td",
        { scope: i === 0 ? "row" : null }, c))))));
    return el("details", { class: "g-dados" }, el("summary", null, "Ver dados em tabela"),
      el("div", { class: "tabela", role: "region", tabindex: "0", "aria-label": rotulo || "Dados do gráfico" }, t));
  }

  function montar(tipo, grafico, itensLegenda, dadosTabela, opcoes) {
    const fig = el("figure", { class: "grafico grafico-" + tipo });
    fig.append(el("div", { class: "g-regiao", role: "region", tabindex: "0",
      "aria-label": (opcoes.rotulo || "Gráfico") + " (role para ver tudo)" }, grafico));
    const leg = legenda(itensLegenda || []);
    if (leg) fig.append(leg);
    if (dadosTabela) fig.append(dadosTabela);
    return fig;
  }

  function resumo(tipo, categorias, series, opcoes) {
    return `${opcoes.rotulo ? opcoes.rotulo + ": " : ""}gráfico de ${NOME[tipo]} com ${categorias} ` +
      `categoria${categorias === 1 ? "" : "s"} e ${series} série${series === 1 ? "" : "s"}; a legenda e a tabela trazem os dados.`;
  }

  /** Normaliza categorias/séries e devolve null sem par alinhado. `null` em um valor = sem medição naquela
   * categoria (gráficos de medições): a série fica se tiver ao menos um valor finito, e o desenho pula o buraco. */
  function normalizar(dados) {
    const categorias = Array.isArray(dados.categorias) ? dados.categorias.map(String) : [];
    if (!categorias.length) return null;
    const series = (Array.isArray(dados.series) ? dados.series : []).map((s, i) => ({
      rotulo: String((s && s.rotulo) || "Série " + (i + 1)),
      procedencia: s && s.procedencia,
      valores: (s && Array.isArray(s.valores) ? s.valores : []).map((v) => (v == null || v === "" ? null : Number(v))),
    })).filter((s) => s.valores.length === categorias.length && s.valores.some(Number.isFinite));
    if (!series.length) return null;
    return { categorias, series, unidade: dados.unidade ? String(dados.unidade) : "" };
  }

  const finitos = (valores) => valores.filter((v) => v != null && Number.isFinite(v));

  // ------------------------------------------------------------------ eixos e rótulos

  function eixosY(g, esc, caixa, largura, altura, unidade) {
    const y = (v) => caixa.top + altura * (1 - (v - esc.min) / (esc.max - esc.min || 1));
    const passos = Math.max(1, Math.min(20, Math.round((esc.max - esc.min) / esc.passo)));
    for (let k = 0; k <= passos; k++) {
      const v = Number((esc.min + k * esc.passo).toFixed(10));
      g.append(svg("line", { class: "g-grade", x1: caixa.left, x2: caixa.left + largura, y1: y(v), y2: y(v) }),
        svg("text", { class: "g-eixo", x: caixa.left - 8, y: y(v) + 4, "text-anchor": "end" }, fmt(v)));
    }
    g.append(svg("line", { class: "g-eixo-linha", x1: caixa.left, x2: caixa.left, y1: caixa.top, y2: caixa.top + altura }));
    if (unidade) g.append(svg("text", { class: "g-unidade", x: caixa.left, y: caixa.top - 8 }, unidade));
    return y;
  }

  function rotulosX(g, categorias, xs, y) {
    const girar = categorias.some((c) => c.length > 10) || categorias.length > 5;
    categorias.forEach((c, i) => {
      const x = xs[i];
      const t = svg("text", { class: "g-cat", x, y: y + (girar ? 2 : 14), "text-anchor": girar ? "end" : "middle",
        transform: girar ? `rotate(-28 ${x} ${y + 2})` : null }, curto(c, girar ? 20 : 14));
      t.append(svg("title", null, c));
      g.append(t);
    });
  }

  function marcar(serie) {
    return serie.procedencia === "inferido" || serie.procedencia === "hipotetico" ? " proc-" + serie.procedencia : "";
  }

  // ------------------------------------------------------------------ tipos de gráfico

  /** Barras deitadas para telas estreitas: o nome da categoria inteiro numa linha, a barra embaixo e o valor na ponta.
   *  O desenho tem a largura da tela (escala ~1), então o texto sai no tamanho real, sem girar nem cortar. */
  function barrasDeitadas(d, opcoes) {
    const W = opcoes.largura || 340;
    const valores = finitos(d.series.flatMap((s) => s.valores));
    if (!valores.length) return vazio("Sem valores medidos para desenhar.");
    const esc = escalaBonita(Math.min(0, ...valores), Math.max(0, ...valores), 4);
    const rotuloValor = (v) => fmt(v) + (d.unidade ? " " + d.unidade : "");
    const reserva = Math.min(110, Math.max(...valores.map((v) => rotuloValor(v).length)) * 7.6 + 10);
    const util = Math.max(80, W - reserva - 4);
    const x = (v) => 2 + util * (v - esc.min) / (esc.max - esc.min || 1);
    const barraH = 16, passo = barraH + 4, cab = 20, fim = 12;
    const blocoH = cab + d.series.length * passo + fim;
    const H = d.categorias.length * blocoH;
    const g = svg("svg", { class: "g-svg g-deitado", viewBox: `0 0 ${W} ${H}`, role: "img", "aria-label": resumo("barras", d.categorias.length, d.series.length, opcoes) });
    if (esc.min < 0) g.append(svg("line", { class: "g-eixo-linha", x1: x(0), x2: x(0), y1: 0, y2: H }));
    d.categorias.forEach((cat, i) => {
      const y0 = i * blocoH;
      const t = svg("text", { class: "g-cat", x: 2, y: y0 + 14 }, curto(cat, Math.floor(W / 8)));
      t.append(svg("title", null, cat));
      g.append(t);
      d.series.forEach((serie, j) => {
        const v = serie.valores[i];
        const y = y0 + cab + j * passo;
        if (v == null) { g.append(svg("text", { class: "g-valor", x: x(0) + 4, y: y + 12 }, "—")); return; }
        const a = x(Math.min(0, v)), b = x(Math.max(0, v));
        const r = svg("rect", { class: "g-barra " + classe(j) + marcar(serie), x: a, y, width: Math.max(v === 0 ? 0 : 2, b - a), height: barraH, rx: 2 });
        r.append(svg("title", null, `${cat} · ${serie.rotulo}: ${rotuloValor(v)}`));
        g.append(r, svg("text", { class: "g-valor", x: b + 6, y: y + 12 }, rotuloValor(v)));
      });
    });
    const leg = d.series.map((s, i) => ({ rotulo: s.rotulo, classe: classe(i), procedencia: s.procedencia }));
    const tabelaDados = tabela(["Categoria", ...d.series.map((s) => s.rotulo + (d.unidade ? " (" + d.unidade + ")" : ""))],
      d.categorias.map((c, i) => [c, ...d.series.map((s) => fmt(s.valores[i]))]), "Dados do gráfico de barras");
    return montar("barras", g, leg, tabelaDados, opcoes);
  }

  function barras(dados, opcoes) {
    const d = normalizar(dados);
    if (!d) return vazio();
    if (opcoes.deitado) return barrasDeitadas(d, opcoes);
    const W = opcoes.largura || 560, H = opcoes.altura || 280;
    const caixa = { top: 24, left: 56, largura: W - 72, altura: H - 76 };
    const valores = finitos(d.series.flatMap((s) => s.valores));
    if (!valores.length) return vazio("Sem valores medidos para desenhar.");
    const esc = escalaBonita(Math.min(0, ...valores), Math.max(0, ...valores), 4);
    const g = svg("svg", { class: "g-svg", viewBox: `0 0 ${W} ${H}`, role: "img", "aria-label": resumo("barras", d.categorias.length, d.series.length, opcoes) });
    const y = eixosY(g, esc, caixa, caixa.largura, caixa.altura, d.unidade);
    const banda = caixa.largura / d.categorias.length;
    const grupo = banda * 0.74, bw = grupo / d.series.length;
    d.categorias.forEach((cat, i) => {
      const inicio = caixa.left + banda * i + (banda - grupo) / 2;
      d.series.forEach((serie, j) => {
        const v = serie.valores[i];
        if (v == null) return;
        const zero = y(0), topo = y(v);
        const r = svg("rect", { class: "g-barra " + classe(j) + marcar(serie), x: inicio + bw * j + 1,
          y: Math.min(zero, topo), width: Math.max(1, bw - 2), height: v === 0 ? 0 : Math.max(1, Math.abs(topo - zero)), rx: 2 });
        r.append(svg("title", null, `${cat} · ${serie.rotulo}: ${fmt(v)}${d.unidade ? " " + d.unidade : ""}`));
        g.append(r);
      });
    });
    rotulosX(g, d.categorias, d.categorias.map((_, i) => caixa.left + banda * i + banda / 2), caixa.top + caixa.altura);
    const leg = d.series.map((s, i) => ({ rotulo: s.rotulo, classe: classe(i), procedencia: s.procedencia }));
    const tabelaDados = tabela(["Categoria", ...d.series.map((s) => s.rotulo + (d.unidade ? " (" + d.unidade + ")" : ""))],
      d.categorias.map((c, i) => [c, ...d.series.map((s) => fmt(s.valores[i]))]), "Dados do gráfico de barras");
    return montar("barras", g, leg, tabelaDados, opcoes);
  }

  function linhas(dados, opcoes, area) {
    const tipo = area ? "area" : "linhas";
    const d = normalizar(dados);
    if (!d) return vazio();
    const W = opcoes.largura || 560, H = opcoes.altura || 280;
    const caixa = { top: 24, left: 56, largura: W - 72, altura: H - 76 };
    const valores = finitos(d.series.flatMap((s) => s.valores));
    if (!valores.length) return vazio("Sem valores medidos para desenhar.");
    const esc = escalaBonita(area ? Math.min(0, ...valores) : Math.min(...valores),
      area ? Math.max(0, ...valores) : Math.max(...valores), 4);
    const g = svg("svg", { class: "g-svg", viewBox: `0 0 ${W} ${H}`, role: "img", "aria-label": resumo(tipo, d.categorias.length, d.series.length, opcoes) });
    const y = eixosY(g, esc, caixa, caixa.largura, caixa.altura, d.unidade);
    const xs = d.categorias.map((_, i) => caixa.left + (d.categorias.length === 1 ? caixa.largura / 2 : caixa.largura * i / (d.categorias.length - 1)));
    const base = y(Math.max(esc.min, Math.min(0, esc.max)));
    d.series.forEach((serie, j) => {
      // segmentos contíguos: um buraco (null) interrompe a linha e a área, em vez de ligar os pontos
      const segmentos = [];
      let atual = [];
      serie.valores.forEach((v, i) => {
        if (v == null) { if (atual.length) segmentos.push(atual); atual = []; return; }
        atual.push({ i, v });
      });
      if (atual.length) segmentos.push(atual);
      segmentos.forEach((seg) => {
        const pts = seg.map((p) => `${xs[p.i]} ${y(p.v)}`);
        if (area) {
          g.append(svg("path", { class: "g-area " + classe(j) + marcar(serie),
            d: `M ${xs[seg[0].i]} ${base} L ${pts.join(" L ")} L ${xs[seg[seg.length - 1].i]} ${base} Z` }));
        }
        if (seg.length > 1) g.append(svg("path", { class: "g-linha " + classe(j) + marcar(serie), d: `M ${pts.join(" L ")}` }));
        seg.forEach((p) => {
          const c = svg("circle", { class: "g-marca " + classe(j) + marcar(serie), cx: xs[p.i], cy: y(p.v), r: 3.2 });
          c.append(svg("title", null, `${d.categorias[p.i]} · ${serie.rotulo}: ${fmt(p.v)}${d.unidade ? " " + d.unidade : ""}`));
          g.append(c);
        });
      });
    });
    rotulosX(g, d.categorias, xs, caixa.top + caixa.altura);
    const leg = d.series.map((s, i) => ({ rotulo: s.rotulo, classe: classe(i), procedencia: s.procedencia }));
    const tabelaDados = tabela(["Categoria", ...d.series.map((s) => s.rotulo + (d.unidade ? " (" + d.unidade + ")" : ""))],
      d.categorias.map((c, i) => [c, ...d.series.map((s) => fmt(s.valores[i]))]), "Dados do gráfico de " + NOME[tipo]);
    return montar(tipo, g, leg, tabelaDados, opcoes);
  }

  function pizza(dados, opcoes) {
    const d = normalizar(dados);
    if (!d || d.series.length !== 1) return vazio("O gráfico de pizza usa exatamente uma série.");
    const valores = d.series[0].valores;
    if (!(valores.reduce((s, v) => s + v, 0) > 0)) return vazio("As fatias precisam somar mais que zero.");
    const pcts = percentuais(valores);
    const W = opcoes.largura || 560, H = opcoes.altura || 260;
    const r = Math.min(W, H) / 2 - 18, cx = W / 2, cy = H / 2;
    const g = svg("svg", { class: "g-svg", viewBox: `0 0 ${W} ${H}`, role: "img", "aria-label": resumo("pizza", d.categorias.length, 1, opcoes) });
    let ang = -Math.PI / 2;
    valores.forEach((v, i) => {
      const passo = pcts[i] * Math.PI * 2;
      let fatia;
      if (passo >= Math.PI * 2 - 1e-9) {
        fatia = svg("circle", { class: "g-fatia " + classe(i), cx, cy, r });
      } else {
        const x1 = cx + r * Math.cos(ang), y1 = cy + r * Math.sin(ang);
        const x2 = cx + r * Math.cos(ang + passo), y2 = cy + r * Math.sin(ang + passo);
        fatia = svg("path", { class: "g-fatia " + classe(i),
          d: `M ${cx} ${cy} L ${x1} ${y1} A ${r} ${r} 0 ${passo > Math.PI ? 1 : 0} 1 ${x2} ${y2} Z` });
      }
      fatia.append(svg("title", null, `${d.categorias[i]}: ${fmt(v)}${d.unidade ? " " + d.unidade : ""} (${fmtPct(pcts[i])})`));
      g.append(fatia);
      ang += passo;
    });
    const leg = d.categorias.map((c, i) => ({ rotulo: c, classe: classe(i),
      valor: `${fmt(valores[i])}${d.unidade ? " " + d.unidade : ""} · ${fmtPct(pcts[i])}`, procedencia: d.series[0].procedencia }));
    const tabelaDados = tabela(["Categoria", d.series[0].rotulo + (d.unidade ? " (" + d.unidade + ")" : ""), "Fração"],
      d.categorias.map((c, i) => [c, fmt(valores[i]), fmtPct(pcts[i])]), "Dados do gráfico de pizza");
    return montar("pizza", g, leg, tabelaDados, opcoes);
  }

  function dispersao(dados, opcoes) {
    const pontos = (Array.isArray(dados.pontos) ? dados.pontos : []).map((p, i) => ({
      rotulo: String((p && p.rotulo) || "Ponto " + (i + 1)),
      x: Number(p && p.x), y: Number(p && p.y), procedencia: p && p.procedencia,
    })).filter((p) => Number.isFinite(p.x) && Number.isFinite(p.y));
    if (!pontos.length) return vazio();
    const W = opcoes.largura || 560, H = opcoes.altura || 300;
    const caixa = { top: 24, left: 58, largura: W - 74, altura: H - 82 };
    const ex = escalaBonita(Math.min(...pontos.map((p) => p.x)), Math.max(...pontos.map((p) => p.x)), 4);
    const ey = escalaBonita(Math.min(...pontos.map((p) => p.y)), Math.max(...pontos.map((p) => p.y)), 4);
    const px = (v) => caixa.left + caixa.largura * (v - ex.min) / (ex.max - ex.min || 1);
    const py = (v) => caixa.top + caixa.altura * (1 - (v - ey.min) / (ey.max - ey.min || 1));
    const g = svg("svg", { class: "g-svg", viewBox: `0 0 ${W} ${H}`, role: "img",
      "aria-label": `${opcoes.rotulo ? opcoes.rotulo + ": " : ""}gráfico de dispersão com ${pontos.length} pontos; a tabela traz os valores.` });
    const passosY = Math.max(1, Math.min(20, Math.round((ey.max - ey.min) / ey.passo)));
    for (let k = 0; k <= passosY; k++) {
      const v = Number((ey.min + k * ey.passo).toFixed(10));
      g.append(svg("line", { class: "g-grade", x1: caixa.left, x2: caixa.left + caixa.largura, y1: py(v), y2: py(v) }),
        svg("text", { class: "g-eixo", x: caixa.left - 8, y: py(v) + 4, "text-anchor": "end" }, fmt(v)));
    }
    const passosX = Math.max(1, Math.min(20, Math.round((ex.max - ex.min) / ex.passo)));
    for (let k = 0; k <= passosX; k++) {
      const v = Number((ex.min + k * ex.passo).toFixed(10));
      g.append(svg("line", { class: "g-grade", x1: px(v), x2: px(v), y1: caixa.top, y2: caixa.top + caixa.altura }),
        svg("text", { class: "g-eixo", x: px(v), y: caixa.top + caixa.altura + 16, "text-anchor": "middle" }, fmt(v)));
    }
    g.append(svg("line", { class: "g-eixo-linha", x1: caixa.left, x2: caixa.left, y1: caixa.top, y2: caixa.top + caixa.altura }),
      svg("line", { class: "g-eixo-linha", x1: caixa.left, x2: caixa.left + caixa.largura, y1: caixa.top + caixa.altura, y2: caixa.top + caixa.altura }));
    if (dados.eixoX) g.append(svg("text", { class: "g-unidade", x: caixa.left + caixa.largura, y: caixa.top + caixa.altura + 34, "text-anchor": "end" }, dados.eixoX));
    if (dados.eixoY) g.append(svg("text", { class: "g-unidade", x: caixa.left, y: caixa.top - 8 }, dados.eixoY));
    pontos.forEach((p) => {
      const c = svg("circle", { class: "g-ponto " + classe(0) + (p.procedencia ? " proc-" + p.procedencia : ""), cx: px(p.x), cy: py(p.y), r: 5 });
      c.append(svg("title", null, `${p.rotulo}: ${fmt(p.x)} × ${fmt(p.y)}`));
      g.append(c);
    });
    const tabelaDados = tabela([dados.eixoX || "X", dados.eixoY || "Y", "Ponto", "Procedência"],
      pontos.map((p) => [fmt(p.x), fmt(p.y), p.rotulo, NOME_PROC[p.procedencia] || "não declarada"]), "Dados do gráfico de dispersão");
    return montar("dispersao", g, null, tabelaDados, opcoes);
  }

  function histogramaGrafico(dados, opcoes) {
    const valores = (Array.isArray(dados.valores) ? dados.valores : []).map(Number).filter(Number.isFinite);
    const faixas = histograma(valores, dados.bins);
    if (!faixas.length) return vazio();
    const W = opcoes.largura || 560, H = opcoes.altura || 280;
    const caixa = { top: 24, left: 56, largura: W - 72, altura: H - 76 };
    const esc = escalaBonita(0, Math.max(...faixas.map((f) => f.quantidade)), 4);
    const g = svg("svg", { class: "g-svg", viewBox: `0 0 ${W} ${H}`, role: "img",
      "aria-label": `${opcoes.rotulo ? opcoes.rotulo + ": " : ""}histograma de ${valores.length} valores em ${faixas.length} faixas; a tabela traz as contagens.` });
    const y = eixosY(g, esc, caixa, caixa.largura, caixa.altura, dados.unidade);
    const banda = caixa.largura / faixas.length;
    faixas.forEach((f, i) => {
      const topo = y(f.quantidade), base = y(0);
      const r = svg("rect", { class: "g-barra " + classe(0), x: caixa.left + banda * i + 0.5,
        y: Math.min(topo, base), width: Math.max(1, banda - 1), height: f.quantidade === 0 ? 0 : Math.max(1, Math.abs(base - topo)) });
      r.append(svg("title", null, `${fmt(f.inicio)}–${fmt(f.fim)}: ${f.quantidade}`));
      g.append(r);
    });
    const rotulos = faixas.map((f) => `${fmt(f.inicio)}–${fmt(f.fim)}`);
    rotulosX(g, rotulos, rotulos.map((_, i) => caixa.left + banda * i + banda / 2), caixa.top + caixa.altura);
    const leg = [{ rotulo: "Frequência" + (dados.unidade ? " (" + dados.unidade + ")" : ""), classe: classe(0), procedencia: dados.procedencia }];
    const tabelaDados = tabela(["Faixa", "Quantidade"],
      faixas.map((f, i) => [rotulos[i], String(f.quantidade)]), "Dados do histograma");
    return montar("histograma", g, leg, tabelaDados, opcoes);
  }

  function criar(tipo, dados, opcoes) {
    if (!dados || typeof dados !== "object") return vazio();
    const o = opcoes || {};
    try {
      if (tipo === "barras") return barras(dados, o);
      if (tipo === "linhas") return linhas(dados, o, false);
      if (tipo === "area") return linhas(dados, o, true);
      if (tipo === "pizza") return pizza(dados, o);
      if (tipo === "dispersao") return dispersao(dados, o);
      if (tipo === "histograma") return histogramaGrafico(dados, o);
      return vazio("Gráfico não suportado: " + tipo);
    } catch (e) {
      console.error(e);
      return vazio("Não foi possível desenhar o gráfico.");
    }
  }

  const api = { TIPOS, criar, escalaBonita, percentuais, histograma, fmt };  // fmt(null) devolve "—" (buraco)
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGGraficos = Object.assign(raiz.KGGraficos || {}, api);
})(typeof window !== "undefined" ? window : globalThis);
