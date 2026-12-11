// Plugin do opencode (change hooks-ciclo-agentes, tarefa 2.3): cliente e shell ($ ) simulados; nada de python.
// O modelo real (scripts/kglib/hooks/plugin_opencode.js) é materializado com caminhos falsos e importado como módulo.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const MODELO = readFileSync(join(import.meta.dirname, "..", "..", "scripts", "kglib", "hooks", "plugin_opencode.js"), "utf8");

/** Importa o plugin com os marcadores substituídos (caminhos falsos: quem responde é o $ simulado). */
async function carregarPlugin() {
  const dir = mkdtempSync(join(tmpdir(), "kg-plugin-"));
  const caminho = join(dir, "kg.js");
  writeFileSync(caminho, MODELO.replace("{{PYTHON}}", '"python3-fake"').replace("{{KG_PY}}", '"/fake/kg.py"'));
  const modulo = await import(pathToFileURL(caminho).href);
  return { plugin: modulo.kgPlugin, limpar: () => rmSync(dir, { recursive: true, force: true }) };
}

/** Núcleo simulado: responde como o real (briefing numerado, editou mudo, parada uma vez por sessão). */
function nucleoFake() {
  const estado = { briefings: 0, sessoes: {}, chamadas: [] };
  return {
    estado,
    $ (strings, ...vals) {
      const cmd = strings.reduce((acc, s, i) => acc + s + (vals[i] == null ? "" : String(vals[i])), "");
      const tipo = /hook (\w+)/.exec(cmd)?.[1];
      const obj = {
        nothrow: () => obj, timeout: () => obj,
        text: (entrada) => new Promise((ok) => {
          const p = JSON.parse(entrada);
          estado.chamadas.push([tipo, p]);
          if (tipo === "inicio") ok({ code: 0, stdout: `briefing nº ${++estado.briefings}` });
          else if (tipo === "editou") { estado.sessoes[p.sessao] = { editou: true, cobrado: false }; ok({ code: 0, stdout: "" }); }
          else if (tipo === "parada") {
            const s = estado.sessoes[p.sessao];
            const motivo = s && s.editou && !s.cobrado ? "registe ou declare kg_nada_a_registrar" : "";
            if (s) s.cobrado = Boolean(motivo);
            ok({ code: 0, stdout: motivo });
          } else if (tipo === "compactar") ok({ code: 0, stdout: "preserve os ids do kg" });
          else ok({ code: 0, stdout: "" });
        }),
      };
      return obj;
    },
  };
}

/** Cliente simulado: registra os prompts enviados à sessão. */
function clienteFake() {
  const prompts = [];
  return { prompts, session: { prompt: async (id, p) => { prompts.push([id, p]); } } };
}

test("plugin: briefing no system prompt e recálculo após compactação", async () => {
  const { plugin, limpar } = await carregarPlugin();
  const kg = nucleoFake();
  const client = clienteFake();
  const ganchos = await plugin({ client, directory: "/w", $: kg.$ });
  const output = { system: [] };
  await ganchos["experimental.chat.system.transform"]({ session: { properties: { id: "s1" } }, output });
  assert.deepEqual(output.system, ["briefing nº 1"]);
  // o transform registrou o gancho: uma sessão nova não recebe o briefing como mensagem
  await ganchos["session.created"]({ properties: { id: "s2" } });
  assert.deepEqual(client.prompts, []);
  // compactou: o briefing volta a ser calculado
  await ganchos["session.compacted"]({ properties: { id: "s1" } });
  await ganchos["experimental.chat.system.transform"]({ session: { properties: { id: "s1" } }, output: { system: [] } });
  assert.equal(kg.estado.chamadas.filter(([t]) => t === "inicio").length, 2);
  limpar();
});

test("plugin: sem o gancho de sistema, o briefing vira mensagem noReply na criação", async () => {
  const { plugin, limpar } = await carregarPlugin();
  const kg = nucleoFake();
  const client = clienteFake();
  const ganchos = await plugin({ client, directory: "/w", $: kg.$ });
  await ganchos["session.created"]({ properties: { id: "s1" } });
  assert.deepEqual(client.prompts, [["s1", { text: "briefing nº 1", noReply: true }]]);
  limpar();
});

test("plugin: edição marca e a parada cobra uma vez, por mensagem na sessão", async () => {
  const { plugin, limpar } = await carregarPlugin();
  const kg = nucleoFake();
  const client = clienteFake();
  const ganchos = await plugin({ client, directory: "/w", $: kg.$ });
  await ganchos["tool.execute.after"]({ tool: "edit", session: { properties: { id: "s1" } } });
  assert.deepEqual(kg.estado.chamadas.filter(([t]) => t === "editou").map(([, p]) => p.sessao), ["s1"]);
  await ganchos["tool.execute.after"]({ tool: "read", session: { properties: { id: "s1" } } }); // leitura não marca
  await ganchos["session.idle"]({ properties: { id: "s1" } });
  assert.deepEqual(client.prompts, [["s1", { text: "registe ou declare kg_nada_a_registrar" }]]);
  await ganchos["session.idle"]({ properties: { id: "s1" } }); // segunda ociosidade: nada novo
  assert.equal(client.prompts.length, 1);
  // status ocupado não cobra; ocioso sim
  await ganchos["tool.execute.after"]({ tool: "write", session: { properties: { id: "s2" } } });
  await ganchos["session.status"]({ properties: { id: "s2", status: "busy" } });
  assert.equal(client.prompts.length, 1);
  await ganchos["session.status"]({ properties: { id: "s2", status: "idle" } });
  assert.equal(client.prompts.length, 2);
  limpar();
});

test("plugin: sessão filha não recebe briefing nem cobrança; compactação pede contexto", async () => {
  const { plugin, limpar } = await carregarPlugin();
  const kg = nucleoFake();
  const client = clienteFake();
  const ganchos = await plugin({ client, directory: "/w", $: kg.$ });
  await ganchos["session.created"]({ properties: { id: "filha", parentID: "s1" } });
  await ganchos["tool.execute.after"]({ tool: "edit", session: { properties: { id: "filha", parentID: "s1" } } });
  await ganchos["session.idle"]({ properties: { id: "filha", parentID: "s1" } });
  assert.deepEqual(client.prompts, []);
  assert.deepEqual(kg.estado.chamadas.filter(([t]) => t !== "inicio"), []);
  const output = { context: [] };
  await ganchos["experimental.session.compacting"]({ session: { properties: { id: "s1" } }, output });
  assert.deepEqual(output.context, ["preserve os ids do kg"]);
  limpar();
});

test("plugin: falha do núcleo é engolida (a sessão segue)", async () => {
  const { plugin, limpar } = await carregarPlugin();
  const quebrado = (strings, ...vals) => { throw new Error("sem shell: " + vals.join(" ")); }; // falha síncrona
  const ganchos = await plugin({ client: clienteFake(), directory: "/w", $: quebrado });
  const output = { system: [] };
  await ganchos["experimental.chat.system.transform"]({ session: { properties: { id: "s1" } }, output });
  assert.deepEqual(output.system, []); // sem briefing, sem erro não tratado
  await ganchos["session.idle"]({ properties: { id: "s1" } });
  limpar();
});
