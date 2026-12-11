/* Estado de um passo do roteiro (spec conhecimento-canvas/narrativas, "Passo reconstruível" e "Estado e acessibilidade
 * das novas operações"). Puro.
 * O caminho até um passo segue os ramos: o predecessor de um passo é o passo anterior que o oferece como opção de
 * `ramificar`; sem isso, é o passo imediatamente anterior. O estado é a dobra das operações ao longo desse caminho:
 * o estado final (visibilidade, câmera, comentários) não depende de animação; as transições do passo atual vêm à parte,
 * para o player interpolar. */
(function (raiz) {
  "use strict";

  const chave = (alvo) => alvo.bloco + ":" + (alvo.no != null ? "no:" + alvo.no : "aresta:" + alvo.aresta);

  function predecessor(cena, i) {
    for (let j = 0; j < i; j++) {
      for (const op of cena.passos[j].operacoes || []) {
        if (op.op === "ramificar" && op.opcoes.some((o) => o.passo === cena.passos[i].id)) return j;
      }
    }
    return i - 1;
  }

  function caminho(cena, i) {
    const out = [];
    let k = i;
    const vistos = new Set();
    while (k >= 0 && !vistos.has(k)) { vistos.add(k); out.unshift(k); k = predecessor(cena, k); }
    return out;
  }

  /** Próximo passo linear (null no fim de um ramo ou quando o passo atual pede uma escolha). */
  function proximo(cena, i) {
    if ((cena.passos[i].operacoes || []).some((op) => op.op === "ramificar")) return null;
    const j = i + 1;
    return j < cena.passos.length && predecessor(cena, j) === i ? j : null;
  }

  function indicePasso(roteiro, passoId) {
    for (let c = 0; c < roteiro.cenas.length; c++) {
      const i = roteiro.cenas[c].passos.findIndex((p) => p.id === passoId);
      if (i >= 0) return { cena: c, passo: i };
    }
    return null;
  }

  /** Blocos que a cena revela progressivamente: neles, o que não foi revelado fica esmaecido durante a reprodução.
   * Um `revelar` que só desfaz um `ocultar` da mesma cena não conta: restaurar um elemento não deve esmaecer o resto. */
  function blocosComRevelacao(cena) {
    const ocultados = new Set();
    for (const p of cena.passos) for (const op of p.operacoes || []) if (op.op === "ocultar") ocultados.add(chave(op.alvo));
    const s = new Set();
    for (const p of cena.passos) for (const op of p.operacoes || []) if (op.op === "revelar" && !ocultados.has(chave(op.alvo))) s.add(op.alvo.bloco);
    return s;
  }

  const FADE_PADRAO_MS = 400;
  const CAMERA_PADRAO_MS = 800;
  /** Duração efetiva de uma transição de visibilidade ou comentário: só `fade` anima. */
  const duracaoFade = (op) => (op.transicao === "fade" ? (op.duracao_ms != null ? op.duracao_ms : FADE_PADRAO_MS) : 0);

  function estadoNoPasso(roteiro, c, i) {
    const cena = roteiro.cenas[c];
    const st = { cena: c, passo: i, caminho: caminho(cena, i), revelados: new Set(), estados: new Map(), foco: new Set(),
      transferencias: [], explicacoes: [], opcoes: [], blocosRevelacao: blocosComRevelacao(cena),
      // última intenção explícita (revelar → true, ocultar → false) por alvo; sem ela vale a regra legada
      visibilidade: new Map(),
      // transições de visibilidade do passo atual: chave → {visivel, duracao}; a última operação no alvo vence
      transicoes: new Map(),
      // câmera por bloco: {alvos: [alvo]} enquadra, {tudo: true} ajusta o diagrama inteiro à tela, ausência = vista normal;
      // `animacaoCamera`: bloco → duração no passo
      camera: new Map(), animacaoCamera: new Map(),
      // comentários vivos (id → {id, alvo, texto, entrada}); `comentariosSaindo`: removidos neste passo com fade
      comentarios: new Map(), comentariosSaindo: [],
      duracaoMaxima: 0 };
    for (const k of st.caminho) {
      const atual = k === i;
      const enquadrados = new Set();
      for (const op of cena.passos[k].operacoes || []) {
        if (op.op === "revelar" || op.op === "ocultar") {
          const ch = chave(op.alvo), visivel = op.op === "revelar";
          if (visivel) st.revelados.add(ch);
          st.visibilidade.set(ch, visivel);
          if (atual) { st.transicoes.delete(ch); st.transicoes.set(ch, { alvo: op.alvo, visivel, duracao: duracaoFade(op) }); }
        } else if (op.op === "enquadrar" || op.op === "enquadrar-tudo") {
          const bloco = op.op === "enquadrar" ? op.alvos[0].bloco : op.bloco;
          if (op.op === "enquadrar") { st.camera.set(bloco, { alvos: op.alvos.slice(), comentarios: [] }); enquadrados.add(bloco); }
          else { st.camera.set(bloco, { tudo: true }); enquadrados.delete(bloco); }
          if (atual) st.animacaoCamera.set(bloco, op.duracao_ms != null ? op.duracao_ms : CAMERA_PADRAO_MS);
        } else if (op.op === "comentar") {
          st.comentarios.delete(op.id);
          st.comentarios.set(op.id, { id: op.id, alvo: op.alvo, chave: chave(op.alvo), texto: op.texto, entrada: atual ? duracaoFade(op) : 0 });
          if (atual) st.comentariosSaindo = st.comentariosSaindo.filter((x) => x.id !== op.id);
        } else if (op.op === "remover-comentario") {
          const vivo = st.comentarios.get(op.id);
          st.comentarios.delete(op.id);
          if (atual && vivo && duracaoFade(op)) st.comentariosSaindo.push({ ...vivo, entrada: 0, saida: duracaoFade(op) });
        }
        else if (op.op === "transformar") { st.revelados.add(chave(op.alvo)); st.estados.set(chave(op.alvo), op.estado); }
        else if (atual && op.op === "focar") st.foco.add(chave(op.alvo));
        else if (atual && op.op === "transferir") st.transferencias.push({ de: op.de, para: op.para, rotulo: op.rotulo || "" });
        else if (atual && op.op === "explicar") st.explicacoes.push({ texto: op.texto, procedencia: op.procedencia || null });
        else if (atual && op.op === "ramificar") st.opcoes = op.opcoes.slice();
      }
      // o quadro considera os comentários vivos ao fim do passo do `enquadrar` e não muda até outra operação de câmera
      for (const bloco of enquadrados) {
        st.camera.get(bloco).comentarios = [...st.comentarios.values()].filter((x) => x.alvo.bloco === bloco)
          .map((x) => ({ id: x.id, alvo: x.alvo, texto: x.texto }));
      }
    }
    for (const t of st.transferencias) { st.revelados.add(chave(t.de)); st.revelados.add(chave(t.para)); }
    const duracoes = [...[...st.transicoes.values()].map((t) => t.duracao), ...st.animacaoCamera.values(),
      ...[...st.comentarios.values()].map((x) => x.entrada), ...st.comentariosSaindo.map((x) => x.saida)];
    st.duracaoMaxima = Math.max(0, ...duracoes);
    st.proximo = proximo(cena, i);
    st.anterior = i > 0 ? predecessor(cena, i) : null;
    return st;
  }

  /**
   * Visibilidade final de nós e arestas de um diagrama num estado (null = fora do roteiro, tudo visível).
   * "escondido": retirado por `ocultar` (some da tela, da interação e da acessibilidade);
   * "esmaecido": ainda não revelado num bloco com `revelar` (regra legada); "visivel".
   * A intenção explícita prevalece; uma extremidade escondida suprime a aresta sem apagar a intenção própria dela.
   * @param {string[]} nos ids dos nós  @param {{id, de, para}[]} arestas
   */
  function visibilidadeDiagrama(st, bloco, nos, arestas) {
    const out = { nos: new Map(), arestas: new Map() };
    const k = (tipo, id) => `${bloco}:${tipo}:${id}`;
    const revelando = !!st && st.blocosRevelacao.has(bloco);
    for (const id of nos) {
      let v = "visivel";
      if (st && st.visibilidade.get(k("no", id)) === false) v = "escondido";
      else if (revelando && !st.revelados.has(k("no", id))) v = "esmaecido";
      out.nos.set(id, v);
    }
    for (const a of arestas) {
      const de = out.nos.get(a.de), para = out.nos.get(a.para);
      let v = "visivel";
      if (de === "escondido" || para === "escondido" || (st && st.visibilidade.get(k("aresta", a.id)) === false)) v = "escondido";
      else if (revelando && !st.revelados.has(k("aresta", a.id)) && !(de === "visivel" && para === "visivel")) v = "esmaecido";
      out.arestas.set(a.id, v);
    }
    return out;
  }

  const api = { chaveAlvo: chave, predecessor, caminho, proximo, indicePasso, estadoNoPasso, visibilidadeDiagrama,
    FADE_PADRAO_MS, CAMERA_PADRAO_MS };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGC = raiz.KGC || {};
  Object.assign(raiz.KGC, api);
})(typeof window !== "undefined" ? window : globalThis);
