/* Fontes com trecho, estado e links — componente único do painel do grafo e do leitor de canvases
 * (spec visualizador "Fontes no painel de detalhes" e conhecimento-canvas "Fontes do canvas").
 * O trecho só é carregado na primeira expansão (`/fonte.json`, item + índice, nunca um caminho);
 * no canvas avulso exportado as fontes ficam como texto, sem botão de expansão. */
(function () {
  "use strict";
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g,
    (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const local = (f) => f && (f.tipo === "codigo" || (f.tipo === "doc" && f.caminho));
  const ICONES = { confere: "confere", movida: "rota", alterada: "alerta", removida: "fechar", indisponivel: "ajuda" };
  const ROTULOS = { confere: "confere", movida: "movida", alterada: "alterada",
                     removida: "removida", indisponivel: "indisponível" };

  function linha(item, i, f, expandir) {
    let alvo;
    if (f.url) alvo = `<a href="${esc(f.url)}" target="_blank" rel="noopener noreferrer">${esc(f.url)}</a>`;
    else if (f.referencia) alvo = esc(f.referencia);
    else alvo = `<code>${esc(f.repo || "workspace")}:${esc(f.caminho)}${f.linhas ? ":" + f.linhas.join("-") : ""}</code>`;
    const commit = f.commit ? ` <small>@${esc(f.commit.slice(0, 8))}</small>` : "";
    const botao = expandir && local(f)
      ? ` <button type="button" class="fonta-botao" data-item="${esc(item)}" data-indice="${i}" aria-expanded="false">ver trecho</button>`
      : "";
    return `<li>${esc(f.tipo)}: ${alvo}${commit}${botao}<div class="fonta-corpo" hidden></div></li>`;
  }

  /** `<li>`s das fontes de um item; quem chama embrulha na sua própria `<ul>`. */
  function lista(item, fontes, opts) {
    const expandir = !opts || opts.expandir !== false;
    return (fontes || []).map((f, i) => linha(item, i, f, expandir)).join("");
  }

  /** Expansão com a resposta de `/fonte.json`: selo de estado com rótulo e ícone, trecho numerado e links. */
  function detalhe(d) {
    const icone = window.KG.icone;
    const selo = d.estado && d.estado !== "nao-local" && ROTULOS[d.estado]
      ? `<span class="selo ${esc(d.estado)}">${icone(ICONES[d.estado])} ${esc(ROTULOS[d.estado])}</span>` : "";
    const citadas = d.estado === "movida" ? d.linhasAtuais : (d.fonte || {}).linhas;
    const movida = d.estado === "movida" && d.linhasAtuais
      ? `<p class="meta">agora nas linhas ${d.linhasAtuais[0]}–${d.linhasAtuais[1]}</p>` : "";
    const corpo = (d.trecho || []).map((l) => {
      const citada = citadas && l.n >= citadas[0] && l.n <= citadas[1];
      return `<tr${citada ? ' class="citada"' : ""}><th scope="row">${l.n}</th><td><pre>${esc(l.texto)}</pre></td></tr>`;
    }).join("");
    const links = [
      d.editor ? `<a href="${esc(d.editor)}">abrir no editor</a>` : "",
      d.remoto ? `<a href="${esc(d.remoto)}" target="_blank" rel="noopener noreferrer">ver no remoto</a>` : "",
    ].filter(Boolean).join(" · ");
    return `<div class="fonta-detalhe">${selo}${movida}` +
      (corpo ? `<table class="fonta-trecho"><tbody>${corpo}</tbody></table>` : "") +
      (links ? `<p class="meta">${links}</p>` : "") + "</div>";
  }

  /** Ouvinte delegado: expande e carrega o trecho sob demanda (uma vez por fonte). */
  function ligar(container) {
    container.addEventListener("click", async (e) => {
      const botao = e.target.closest("button.fonta-botao");
      if (!botao) return;
      const corpo = botao.parentElement.querySelector(".fonta-corpo");
      const abrir = corpo.hidden;
      corpo.hidden = !abrir;
      botao.setAttribute("aria-expanded", String(abrir));
      botao.textContent = abrir ? "ocultar trecho" : "ver trecho";
      if (!abrir || corpo.dataset.pronto) return;
      botao.disabled = true;
      try {
        const q = new URLSearchParams({ item: botao.dataset.item, indice: botao.dataset.indice });
        const r = await fetch("fonte.json?" + q);
        const d = await r.json();
        if (!r.ok) throw new Error(d && d.mensagem ? d.mensagem : "erro " + r.status);
        corpo.innerHTML = detalhe(d);
        corpo.dataset.pronto = "1";
      } catch (err) { // sem trecho, o texto da fonte continua visível
        corpo.innerHTML = `<p class="vazio">${esc(String(err.message || err))}</p>`;
        corpo.hidden = true;
        botao.textContent = "ver trecho";
        botao.setAttribute("aria-expanded", "false");
      }
      botao.disabled = false;
    });
  }

  window.KGFontes = { lista, detalhe, ligar };
})();
