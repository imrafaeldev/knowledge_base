/* Exportação do roteiro como vídeo WebM (spec conhecimento-canvas/exportacao-video). O gravador dirige o player
 * (reinicia a cena e toca até o fim) e, a cada quadro, rasteriza o SVG do diagrama num canvas de resolução fixa
 * capturado por MediaRecorder. Sem dependências: o SVG vai como imagem (sem foreignObject), com os estilos
 * embutidos e o estado animado (opacidade, visibilidade) copiado dos valores computados. */
(function (raiz) {
  "use strict";

  const LARGURA = 1280, ALTURA = 720, BITRATE = 4000000;
  const MIMES = ["video/webm;codecs=vp9", "video/webm;codecs=vp8", "video/webm"];

  // ------------------------------------------------------------------ funções puras

  /** Primeiro tipo WebM que o MediaRecorder aceita; null quando não há suporte. */
  function escolherMime(MR) {
    if (!MR || typeof MR.isTypeSupported !== "function") return null;
    return MIMES.find((m) => MR.isTypeSupported(m)) || null;
  }

  const slug = (t) => String(t == null ? "" : t).normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase()
    .replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 60).replace(/-+$/, "");

  /** Nome de arquivo seguro derivado do título do canvas e da cena. */
  function nomeArquivo(titulo, cena) {
    const partes = [slug(titulo), slug(cena)].filter(Boolean);
    return (partes.length ? partes.join("-") : "roteiro") + ".webm";
  }

  /** Ajusta w×h dentro de W×H, centralizado e sem distorção. */
  function ajustarEm(w, h, W, H) {
    if (!(w > 0) || !(h > 0)) return { escala: 1, x: 0, y: 0, largura: W, altura: H };
    const escala = Math.min(W / w, H / h);
    const largura = w * escala, altura = h * escala;
    return { escala, x: (W - largura) / 2, y: (H - altura) / 2, largura, altura };
  }

  /** CSS autocontido do diagrama: regras de `.dg-`/`.rt-` com `var(--x)` resolvidas. `regras`: [{seletor, corpo}]. */
  function montarCss(regras, resolver) {
    const troca = (corpo) => corpo.replace(/var\(\s*(--[\w-]+)\s*(?:,\s*([^)]*))?\)/g, (_, nome, alternativa) => {
      const v = resolver(nome);
      return v ? v : (alternativa || "").trim() || "inherit";
    });
    return regras.filter((r) => /\.(dg|rt)-/.test(r.seletor)).map((r) => `${r.seletor} { ${troca(r.corpo)} }`).join("\n");
  }

  const api = { escolherMime, nomeArquivo, ajustarEm, montarCss, LARGURA, ALTURA };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGC = raiz.KGC || {};
  raiz.KGC.exportarVideo = api;
  if (typeof document === "undefined") return;

  // ------------------------------------------------------------------ rasterização

  function coletarRegras() {
    const out = [];
    const visitar = (lista) => {
      for (const r of lista) {
        if (r.selectorText != null && r.style) out.push({ seletor: r.selectorText, corpo: r.style.cssText });
        else if (r.cssRules && r.type === 4 && window.matchMedia(r.conditionText || "all").matches) visitar(r.cssRules);
      }
    };
    for (const folha of document.styleSheets) { try { visitar(folha.cssRules); } catch (e) { /* folha de outra origem */ } }
    return out;
  }

  function cssDoDiagrama(wrap) {
    const cs = getComputedStyle(wrap);
    return montarCss(coletarRegras(), (nome) => cs.getPropertyValue(nome).trim());
  }

  /** Imagem decodificada do SVG no estado atual: clone com estilo embutido e o estado animado fixado inline. */
  async function quadroSvg(svg, css) {
    const caixa = svg.getBoundingClientRect();
    const clone = svg.cloneNode(true);
    const orig = [svg, ...svg.querySelectorAll("*")], copia = [clone, ...clone.querySelectorAll("*")];
    for (let i = 0; i < orig.length; i++) {
      const cs = getComputedStyle(orig[i]);
      const est = copia[i].style;
      est.opacity = cs.opacity;
      est.visibility = cs.visibility;
      if (cs.display === "none") est.display = "none";
    }
    clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
    clone.setAttribute("width", String(caixa.width));
    clone.setAttribute("height", String(caixa.height));
    clone.removeAttribute("class");
    const estilo = document.createElementNS("http://www.w3.org/2000/svg", "style");
    estilo.textContent = css;
    clone.insertBefore(estilo, clone.firstChild);
    const img = new Image();
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(new XMLSerializer().serializeToString(clone));
    await img.decode();
    return { img, largura: caixa.width, altura: caixa.height };
  }
  api.quadroSvg = quadroSvg;

  // ------------------------------------------------------------------ gravação

  function suporte() {
    if (typeof MediaRecorder === "undefined") return { ok: false, motivo: "este navegador não tem MediaRecorder" };
    if (!HTMLCanvasElement.prototype.captureStream) return { ok: false, motivo: "este navegador não captura vídeo de canvas" };
    const mime = escolherMime(MediaRecorder);
    if (!mime) return { ok: false, motivo: "este navegador não grava WebM" };
    return { ok: true, mime };
  }

  function baixar(blob, nome) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url; a.download = nome;
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  }

  /** Botão "Exportar vídeo" (e, sem suporte, a nota que explica) para a barra do player.
   * `p`: {sec, est, ir, tocar, pausar, sair, roteiro, titulo}. Devolve uma lista de nós. */
  function criarBotaoVideo(p) {
    const { el, anunciar } = raiz.KGC;
    const sup = suporte();
    const botao = el("button", { type: "button", "data-rt": "video", "aria-label": "Exportar vídeo", title: "Exportar vídeo (WebM)" }, "⬇ Exportar vídeo");
    if (!sup.ok) {
      const motivo = "Exportar vídeo indisponível: " + sup.motivo + ".";
      botao.disabled = true;
      botao.title = motivo;
      return [botao, el("span", { class: "meta", "data-rt": "video-nota" }, motivo)];
    }
    let gravacao = null;

    botao.addEventListener("click", () => {
      if (gravacao) { gravacao.parar = true; return; }
      gravar().catch((e) => { anunciar("Falha ao gravar o vídeo: " + (e && e.message ? e.message : e)); });
    });

    async function gravar() {
      const { est, sec } = p;
      const salvo = { cena: est.cena, passo: est.passo, ativo: est.ativo };
      const g = gravacao = { parar: false, cancelar: false };
      botao.textContent = "■ Parar gravação";
      botao.setAttribute("aria-label", "Parar gravação");
      let fluxo = null, rec = null, ativo = false, erro = null;
      const pedacos = [];
      try {
        const canvas = document.createElement("canvas");
        canvas.width = LARGURA; canvas.height = ALTURA;
        const c2d = canvas.getContext("2d");
        const wrap = sec.previousElementSibling && sec.previousElementSibling.querySelector(".diagrama");
        if (!wrap) throw new Error("diagrama não encontrado");
        const css = cssDoDiagrama(wrap);
        const fundo = getComputedStyle(wrap).getPropertyValue("--sup-0").trim() || getComputedStyle(document.body).backgroundColor || "#fff";
        fluxo = canvas.captureStream(0);
        const trilha = fluxo.getVideoTracks()[0];
        rec = new MediaRecorder(fluxo, { mimeType: sup.mime, videoBitsPerSecond: BITRATE });
        rec.ondataavailable = (e) => { if (e.data && e.data.size) pedacos.push(e.data); };
        const encerrado = new Promise((ok) => { rec.onstop = ok; });
        let falhaQuadro = null;
        const desenhar = async () => {
          const alvo = sec.previousElementSibling && sec.previousElementSibling.querySelector(".dg-svg");
          if (!alvo) return;
          const q = await quadroSvg(alvo, css);
          const d = ajustarEm(q.largura, q.altura, LARGURA, ALTURA);
          c2d.fillStyle = fundo;
          c2d.fillRect(0, 0, LARGURA, ALTURA);
          c2d.drawImage(q.img, d.x, d.y, d.largura, d.altura);
          if (trilha.requestFrame) trilha.requestFrame();
        };

        p.pausar();
        p.ir(est.cena, 0, true);
        await desenhar();
        rec.start(1000);
        ativo = true;
        anunciar("Gravação iniciada. Mantenha esta aba visível até o fim.");
        p.tocar();
        const laco = (async () => {
          while (ativo) {
            try { await desenhar(); } catch (e) { falhaQuadro = e; ativo = false; break; }
            await new Promise((ok) => requestAnimationFrame(ok));
          }
        })();
        // fim: o player terminou o caminho (pausou sozinho), o usuário pediu parada, saiu do roteiro ou o player sumiu
        await new Promise((ok) => {
          const iv = setInterval(() => {
            if (!sec.isConnected || !est.ativo) g.cancelar = true;
            if (g.cancelar || g.parar || !est.tocando || !ativo) { clearInterval(iv); ok(); }
          }, 100);
        });
        const ramos = est.st && est.st.opcoes && est.st.opcoes.length > 0;
        if (!g.cancelar && !g.parar) await desenhar().catch(() => {});
        ativo = false;
        await laco;
        if (falhaQuadro) throw falhaQuadro;
        if (rec.state !== "inactive") rec.stop();
        await encerrado;
        const blob = new Blob(pedacos, { type: sup.mime.split(";")[0] });
        if (g.cancelar) anunciar("Gravação cancelada.");
        else if (!blob.size) throw new Error("o arquivo gravado ficou vazio");
        else {
          baixar(blob, nomeArquivo(p.titulo, p.roteiro.cenas[est.cena].titulo || p.roteiro.cenas[est.cena].id));
          anunciar(g.parar ? "Gravação interrompida; vídeo parcial baixado."
            : ramos ? "Vídeo baixado. Os caminhos de ramificação não foram incluídos." : "Vídeo baixado.");
        }
      } catch (e) {
        erro = e;
      } finally {
        ativo = false;
        try { if (rec && rec.state !== "inactive") rec.stop(); } catch (e) { /* já parado */ }
        if (fluxo) fluxo.getTracks().forEach((t) => t.stop());
        gravacao = null;
        botao.textContent = "⬇ Exportar vídeo";
        botao.setAttribute("aria-label", "Exportar vídeo");
        if (sec.isConnected) {
          p.pausar();
          if (salvo.ativo) p.ir(salvo.cena, salvo.passo); else p.sair();
        }
      }
      if (erro) anunciar("Falha ao gravar o vídeo: " + (erro && erro.message ? erro.message : erro) + ". Nenhum arquivo foi baixado.");
    }
    return [botao];
  }
  raiz.KGC.criarBotaoVideo = criarBotaoVideo;
})(typeof window !== "undefined" ? window : globalThis);
