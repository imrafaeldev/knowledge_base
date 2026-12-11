"""Hooks de sessão (spec protocolo-agentes): briefing, registro de edição, cobrança na parada e declaração."""

import json
import subprocess
import sys
import time
from unittest.mock import patch

from kg_apoio import SCRIPT, WorkspaceTeste

from kglib import hooks
from kglib.hooks import nucleo

WALLET = "servico:enginex-wallet"


class HookTeste(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        import tempfile
        from pathlib import Path
        self.runtime = Path(tempfile.mkdtemp(prefix="kg-hooks-"))
        self.env = dict(self.env, XDG_RUNTIME_DIR=str(self.runtime))
        # chamadas ao nucleo dentro do processo enxergam o mesmo ambiente das chamadas pela CLI
        self._env = patch.dict("os.environ", {"XDG_RUNTIME_DIR": str(self.runtime),
                                              "KG_PROJETO": "teste", "KG_AGENTE": "teste"})
        self._env.start()
        self.criar_base()

    def tearDown(self):
        self._env.stop()
        super().tearDown()

    def hook(self, evento, host, entrada, env=None):
        r = subprocess.run([sys.executable, str(SCRIPT), "hook", evento, "--host", host],
                           input=json.dumps(entrada), capture_output=True, text=True, env=env or self.env, timeout=30)
        return r

    # ------------------------------------------------------------------ briefing

    def test_briefing_com_projeto_atencao_e_lembrete(self):
        self.kg("adicionar-no", "--tipo", "regra-negocio", "--id", "regra-negocio:vencida-do-teste",
                "--titulo", "Regra vencida", "--resumo", "Sobre saque.", "--fonte", "codigo:enginex-wallet:internal/withdraw/service.go:1-2",
                agora="2020-01-01T00:00:00Z")  # vencida hoje
        cwd = self.tmp / "enginex-projects" / "enginex-wallet"
        from kglib import ciclo
        texto = nucleo.briefing(self.tmp, self.dados, str(cwd), agora=ciclo.parse_data("2026-01-10T00:00:00Z"))
        linhas = texto.splitlines()
        self.assertLessEqual(len(linhas), 15)
        self.assertIn("kg — projeto teste", linhas[0])
        self.assertIn("vencidos/suspeitos com fonte em enginex-wallet", texto)
        self.assertIn("regra-negocio:vencida-do-teste", texto)
        self.assertIn("kg_nada_a_registrar", texto)  # lembrete do fluxo

    def test_briefing_sem_dados_nao_derruba(self):
        texto = nucleo.briefing(self.tmp, self.tmp / "data" / "projeto-inexistente", str(self.tmp),
                                agora=nucleo._agora())
        self.assertIn("kg — projeto", texto)
        self.assertIn("kg_nada_a_registrar", texto)

    def test_tarefas_recentes_no_briefing(self):
        from kglib import ciclo
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Coisa da IE-9", "--resumo", "r",
                "--fonte", "conversa:x", "--tarefa", "IE-9", agora="2026-01-05T00:00:00Z")
        agora = ciclo.parse_data("2026-01-10T00:00:00Z")  # dentro dos 7 dias do evento
        texto = nucleo.briefing(self.tmp, self.dados, str(self.tmp), agora=agora)
        self.assertIn("IE-9", texto)

    # ------------------------------------------------------------------ estado e cobrança

    def test_cobranca_unica_e_liberacoes(self):
        host, sessao = "claude", "sessao-teste"
        nucleo.editou(host, sessao)
        motivo = nucleo.parada(host, sessao, self.dados)
        self.assertIn("kg_nada_a_registrar", motivo)
        self.assertIn(host, motivo)
        self.assertIn(sessao, motivo)  # o agente precisa saber o que declarar
        self.assertIsNone(nucleo.parada(host, sessao, self.dados))  # cobrado uma vez por sessão
        self.assertIsNone(nucleo.parada(host, sessao, self.dados, continuado=True))  # turno continuado pelo hook
        self.assertIsNone(nucleo.parada(host, sessao, self.dados))
        # sessão só de leitura: nunca é cobrada
        self.assertIsNone(nucleo.parada("claude", "outra-sessao", self.dados))

    def test_declaracao_e_gravacao_liberam(self):
        nucleo.editou("codex", "s-decl")
        with patch.dict("os.environ", {"KG_AGENTE": "teste"}):
            nucleo.nada_a_registrar(self.dados, "correção de digitação sem conhecimento novo",
                                    host="codex", sessao="s-decl", agora=nucleo._agora())
        self.assertIsNone(nucleo.parada("codex", "s-decl", self.dados))
        linhas = (self.dados / "sessoes.jsonl").read_text(encoding="utf-8").strip().splitlines()
        e = json.loads(linhas[-1])
        self.assertEqual((e["host"], e["sessao"], e["motivo"], e["autor"]),
                         ("codex", "s-decl", "correção de digitação sem conhecimento novo", "teste"))
        # gravação do agente do host após o início também libera (diário como fonte)
        from kglib import ciclo
        nucleo.inicio("codex", "s-grav", self.tmp, self.dados, str(self.tmp),
                      agora=ciclo.parse_data("2026-01-05T00:00:00Z"))
        env_codex = dict(self.env, KG_AGENTE="codex", KG_AGORA="2026-02-01T00:00:00Z")
        subprocess.run([sys.executable, str(SCRIPT), "adicionar-no", "--tipo", "conceito", "--titulo", "Do codex",
                        "--resumo", "r", "--fonte", "conversa:x"], capture_output=True, text=True, env=env_codex,
                       check=True)
        nucleo.editou("codex", "s-grav")
        self.assertIsNone(nucleo.parada("codex", "s-grav", self.dados, agora=None))

    def test_declaracao_valida_o_motivo(self):
        for motivo in ("", "x" * 281):  # vazio e acima do limite
            with self.assertRaises(ValueError):
                nucleo.nada_a_registrar(self.dados, motivo)

    def test_compactar_preserva_o_estado(self):
        nucleo.editou("claude", "s-comp")
        nucleo.inicio("claude", "s-comp", self.tmp, self.dados, str(self.tmp), origem="compact")
        motivo = nucleo.parada("claude", "s-comp", self.dados)
        self.assertIn("kg_nada_a_registrar", motivo)  # compactar não zerou a edição nem cobrou antes
        self.assertIn("ids do kg", nucleo.compactar())

    # ------------------------------------------------------------------ CLI (adaptações por host)

    def test_fluxo_claude_pelo_cli(self):
        r = self.hook("inicio", "claude", {"session_id": "c1", "cwd": str(self.tmp), "source": "startup"})
        saida = json.loads(r.stdout)
        self.assertIn("additionalContext", saida["hookSpecificOutput"])
        r = self.hook("editou", "claude", {"session_id": "c1", "cwd": str(self.tmp), "tool_name": "Write"})
        self.assertEqual((r.returncode, r.stdout.strip()), (0, "{}"))
        r = self.hook("parada", "claude", {"session_id": "c1", "cwd": str(self.tmp), "stop_hook_active": False})
        block = json.loads(r.stdout)
        self.assertEqual(block["decision"], "block")
        self.assertIn("host=claude", block["reason"])
        r = self.hook("parada", "claude", {"session_id": "c1", "cwd": str(self.tmp), "stop_hook_active": True})
        self.assertEqual(json.loads(r.stdout), {})  # segunda parada segue

    def test_fluxo_codex_pelo_cli(self):
        r = self.hook("inicio", "codex", {"session_id": "k1", "cwd": str(self.tmp), "source": "resume"})
        self.assertIn("kg — projeto", r.stdout)  # texto puro como contexto de desenvolvedor
        self.hook("editou", "codex", {"session_id": "k1", "cwd": str(self.tmp), "tool_name": "apply_patch"})
        r = self.hook("parada", "codex", {"session_id": "k1", "cwd": str(self.tmp), "stop_hook_active": False})
        self.assertEqual(json.loads(r.stdout)["decision"], "block")
        # ferramenta que não é edição não marca
        self.hook("editou", "codex", {"session_id": "k2", "cwd": str(self.tmp), "tool_name": "shell"})
        r = self.hook("parada", "codex", {"session_id": "k2", "cwd": str(self.tmp)})
        self.assertEqual(json.loads(r.stdout), {})

    def test_editou_e_rapido_e_falha_e_silenciosa(self):
        inicio = time.perf_counter()
        r = self.hook("editou", "codex", {"session_id": "t", "cwd": str(self.tmp), "tool_name": "apply_patch"})
        self.assertLess(time.perf_counter() - inicio, 0.3, "editou precisa sair em milissegundos")
        r = self.hook("parada", "codex", {"session_id": "sem-edicao", "cwd": None})
        self.assertEqual((r.returncode, json.loads(r.stdout or '{}')), (0, {}))  # sessão sem edição segue
        r = subprocess.run([sys.executable, str(SCRIPT), "hook", "inicio", "--host", "codex"],
                           input="não é json", capture_output=True, text=True, env=self.env, timeout=30)
        self.assertEqual(r.returncode, 0)

    def test_kg_hooks_zero_tudo_neutro(self):
        env = dict(self.env, KG_HOOKS="0")
        r = self.hook("inicio", "claude", {"session_id": "z", "cwd": str(self.tmp)}, env=env)
        self.assertEqual(r.stdout.strip(), "{}")
        self.hook("editou", "claude", {"session_id": "z", "cwd": str(self.tmp), "tool_name": "Edit"}, env=env)
        r = self.hook("parada", "claude", {"session_id": "z", "cwd": str(self.tmp)}, env=env)
        self.assertEqual(json.loads(r.stdout), {})

    def test_subagentes_e_sessoes_filhas_fora(self):
        self.hook("editou", "opencode", {"sessao": "pai", "cwd": str(self.tmp), "ferramenta": "edit"})
        self.hook("editou", "opencode", {"sessao": "filha", "parent": "pai", "cwd": str(self.tmp), "ferramenta": "edit"})
        r = self.hook("parada", "opencode", {"sessao": "filha", "parent": "pai", "cwd": str(self.tmp)})
        self.assertEqual(r.stdout.strip(), "")  # filha: normalizador devolve nada
        r = self.hook("parada", "opencode", {"sessao": "pai", "cwd": str(self.tmp)})
        self.assertIn("kg_nada_a_registrar", r.stdout)

    # ------------------------------------------------------------------ MCP e saude

    def test_mcp_nada_a_registrar_e_saude(self):
        pedido = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                  "params": {"name": "kg_nada_a_registrar",
                             "arguments": {"motivo": "só leitura", "host": "opencode", "sessao": "mcp-1"}}}
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=json.dumps(pedido) + "\n",
                           capture_output=True, text=True, env=self.env, timeout=30)
        corpo = json.loads(r.stdout.splitlines()[0])["result"]
        self.assertFalse(corpo["isError"])
        registro = json.loads((self.dados / "sessoes.jsonl").read_text().strip())
        self.assertEqual((registro["host"], registro["sessao"]), ("opencode", "mcp-1"))
        s = json.loads(self.kg("saude", "--json").stdout)
        self.assertEqual(s["nadaARegistrar"], {"teste": 1})
        # sem motivo: erro de argumento
        pedido["params"]["arguments"] = {"motivo": ""}
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=json.dumps(pedido) + "\n",
                           capture_output=True, text=True, env=self.env, timeout=30)
        self.assertTrue(json.loads(r.stdout.splitlines()[0])["result"]["isError"])
