/* Gerado pelo kg (kg instalar --alvos opencode); não edite: `kg instalar` regrava e `kg desinstalar` apaga este arquivo.
 * Plugin fino da integração de sessão (spec protocolo-agentes): toda a decisão fica no núcleo
 * (`<python> <kg.py> hook <evento> --host opencode`), chamado pelo shell com o evento em JSON no stdin.
 * Erros são engolidos (o plugin nunca atrapalha a sessão); KG_DEBUG=1 ecoa no console. */
const PYTHON = {{PYTHON}};
const KG_PY = {{KG_PY}};
const TEMPO_LIMITE = 3000;

export const kgPlugin = async ({ client, directory, $ }) => {
  const briefings = new Map(); // sessão → briefing (calculado uma vez; recalculado após compactar)
  let viuTransform = false; // hosts sem o gancho de sistema: o briefing vira mensagem noReply (degradação)
  const cobrados = new Set(); // nesta execução do plugin; o estado real (uma vez por sessão) fica no núcleo

  /** Chama o núcleo com o evento; devolve a saída em texto, ou null. */
  const nucleo = async (tipo, payload) => {
    try {
      const r = await $`${PYTHON} ${KG_PY} hook ${tipo} --host opencode`
        .nothrow().timeout(TEMPO_LIMITE).text(JSON.stringify(payload));
      return r.code === 0 ? (r.stdout || "").trim() : null;
    } catch (e) {
      if (process.env.KG_DEBUG) console.error("[kg plugin]", tipo, e);
      return null;
    }
  };

  const id_de = (objeto) => objeto?.properties?.id ?? objeto?.id;
  const filha = (objeto) => Boolean(objeto?.properties?.parentID ?? objeto?.parentID); // subagente: sem cobrança (D6)

  const briefing = async (sessao) => {
    if (!briefings.has(sessao)) {
      briefings.set(sessao, (await nucleo("inicio", { sessao, cwd: directory })) || "");
    }
    return briefings.get(sessao);
  };

  /** Cobrança na parada: session.idle (depreciado) e session.status com estado ocioso, deduplicadas. */
  const cobranca = async (evento) => {
    const props = evento?.properties ?? evento ?? {};
    const id = id_de(props);
    if (!id || filha(props) || cobrados.has(id)) return;
    if (props.status && props.status !== "idle" && props.status !== "ocioso") return;
    const motivo = await nucleo("parada", { sessao: id, cwd: directory });
    if (motivo) {
      cobrados.add(id);
      try { await client.session.prompt(id, { text: motivo }); } catch (e) { /* sessão já fechada */ }
    }
  };

  return {
    "experimental.chat.system.transform": async ({ session, output }) => {
      const id = id_de(session);
      if (!id || filha(session)) return;
      viuTransform = true;
      const texto = await briefing(id);
      if (texto) output.system.push(texto);
    },
    "experimental.session.compacting": async ({ session, output }) => {
      const id = id_de(session);
      if (!id || filha(session)) return;
      const texto = await nucleo("compactar", { sessao: id, cwd: directory });
      if (texto) output.context.push(texto);
    },
    "session.created": async ({ properties }) => {
      const id = id_de({ properties });
      if (!id || filha(properties)) return;
      if (viuTransform) return; // o gancho de sistema cuida do briefing; sem ele, cai para a mensagem
      const texto = await briefing(id);
      if (texto) {
        try { await client.session.prompt(id, { text: texto, noReply: true }); } catch (e) { /* degrada */ }
      }
    },
    "session.compacted": async ({ properties }) => {
      const id = id_de({ properties });
      if (id) briefings.delete(id); // compactou: o briefing volta a ser calculado na próxima requisição
    },
    "tool.execute.after": async ({ tool, session }) => {
      const id = id_de(session);
      if (!id || filha(session)) return;
      if (["edit", "write", "patch", "multiedit"].includes(tool)) {
        await nucleo("editou", { sessao: id, cwd: directory, ferramenta: tool });
      }
    },
    "session.idle": cobranca,
    "session.status": cobranca,
  };
};

export default kgPlugin;
