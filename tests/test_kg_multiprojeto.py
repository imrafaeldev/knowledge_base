"""Vários projetos no mesmo processo: raiz registrada, projeto por diretório, argumento 'projeto' no MCP e hooks."""

import json
import os
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import patch

import kg_apoio  # noqa: F401 — põe scripts/ no sys.path

from kglib import ErroKG, armazenamento, mcp
from kglib.hooks import nucleo


class MultiProjetoTeste(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="kg-multi-"))
        self.repo = self.tmp / "repo"
        self.ws_a = self.tmp / "ws-a"
        self.ws_b = self.tmp / "ws-b"
        for d in (self.repo, self.ws_a / "sub" / "dir", self.ws_b):
            d.mkdir(parents=True)
        self.runtime = self.tmp / "runtime"
        self.runtime.mkdir()
        self._env = patch.dict("os.environ", {"KG_REPO": str(self.repo), "KG_AGENTE": "teste",
                                              "XDG_RUNTIME_DIR": str(self.runtime), "KG_AGORA": "2026-01-01T00:00:00Z"})
        self._env.start()
        for nome in ("KG_PROJETO", "KG_RAIZ"):
            os.environ.pop(nome, None)
        armazenamento.criar_projeto("proj-a", self.ws_a)
        armazenamento.criar_projeto("proj-b", self.ws_b)
        self._cwd = os.getcwd()

    def tearDown(self):
        os.chdir(self._cwd)
        self._env.stop()
        shutil.rmtree(self.tmp)

    def mcp(self, nome, args):
        r = mcp.chamar_ferramenta(nome, args)
        return r["isError"], json.loads(r["content"][0]["text"])

    # ------------------------------------------------------------------ registro e resolução

    def test_criar_lista_e_rejeita_duplicado_ou_nome_invalido(self):
        self.assertEqual(armazenamento.listar_projetos(), ["proj-a", "proj-b"])
        self.assertEqual(armazenamento.raizes_registradas()["proj-a"], self.ws_a.resolve())
        with self.assertRaises(ErroKG):
            armazenamento.criar_projeto("proj-a")
        with self.assertRaises(ErroKG):
            armazenamento.criar_projeto("Proj A")
        with self.assertRaises(ErroKG):
            armazenamento.registrar_raiz("inexistente", self.ws_a)

    def test_projeto_e_raiz_pelo_diretorio_da_sessao(self):
        os.chdir(self.ws_a / "sub" / "dir")
        self.assertEqual(armazenamento.nome_projeto(), "proj-a")
        self.assertEqual(armazenamento.raiz_workspace(), self.ws_a.resolve())
        os.chdir(self.tmp)
        self.assertIsNone(armazenamento.projeto_do_diretorio(self.tmp))

    def test_raiz_mais_especifica_vence(self):
        interna = self.ws_a / "sub"
        armazenamento.criar_projeto("proj-c", interna)
        self.assertEqual(armazenamento.projeto_do_diretorio(interna / "dir"), "proj-c")
        self.assertEqual(armazenamento.projeto_do_diretorio(self.ws_a), "proj-a")

    def test_projeto_fixado_usa_a_raiz_dele(self):
        os.chdir(self.ws_a)
        with armazenamento.projeto("proj-b"):
            self.assertEqual(armazenamento.nome_projeto(), "proj-b")
            self.assertEqual(armazenamento.raiz_workspace(), self.ws_b.resolve())
        self.assertEqual(armazenamento.nome_projeto(), "proj-a")

    def test_kg_projetos_padrao_fica_explicito(self):
        os.chdir(self.ws_a)
        erro, r = self.mcp("kg_projetos", {})
        self.assertFalse(erro)
        self.assertEqual(r["padrao"], "proj-a")
        self.assertEqual([p["projeto"] for p in r["projetos"]], ["proj-a", "proj-b"])
        self.assertEqual(r["projetos"][1]["raiz"], str(self.ws_b.resolve()))

    # ------------------------------------------------------------------ MCP

    def test_todas_as_ferramentas_aceitam_projeto(self):
        ferramentas = mcp.responder({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})["result"]["tools"]
        sem = [f["name"] for f in ferramentas
               if f["name"] != "kg_projetos" and "projeto" not in f["inputSchema"]["properties"]]
        self.assertEqual(sem, [])

    def test_escrita_vai_para_o_projeto_pedido(self):
        os.chdir(self.ws_a)
        erro, _ = self.mcp("kg_nada_a_registrar", {"motivo": "teste", "host": "claude", "sessao": "s1",
                                                   "projeto": "proj-b"})
        self.assertFalse(erro)
        self.assertTrue((self.repo / "data" / "proj-b" / "sessoes.jsonl").is_file())
        self.assertFalse((self.repo / "data" / "proj-a" / "sessoes.jsonl").exists())
        self.assertIsNone(armazenamento.projeto_fixado(), "o projeto pedido não vaza para a próxima chamada")

    def test_projeto_inexistente_lista_os_existentes(self):
        erro, r = self.mcp("kg_buscar", {"consulta": "x", "projeto": "nao-existe"})
        self.assertTrue(erro)
        self.assertIn("proj-a, proj-b", r["mensagem"])

    def test_resource_de_outro_projeto_pela_uri(self):
        os.chdir(self.ws_a)
        r = mcp.responder({"jsonrpc": "2.0", "id": 1, "method": "resources/read",
                           "params": {"uri": "kg://proj-b/saude"}})
        self.assertIn("result", r, r)

    # ------------------------------------------------------------------ hooks

    def test_parada_aceita_declaracao_em_outro_projeto(self):
        dir_a = self.repo / "data" / "proj-a"
        dir_b = self.repo / "data" / "proj-b"
        nucleo.inicio("claude", "s9", self.ws_a, dir_a, str(self.ws_a))
        nucleo.editou("claude", "s9")
        nucleo.nada_a_registrar(dir_b, "registrado em outro projeto", host="claude", sessao="s9")
        self.assertIsNone(nucleo.parada("claude", "s9", dir_a))

    def test_parada_cobra_quando_nada_foi_feito_em_nenhum(self):
        dir_a = self.repo / "data" / "proj-a"
        nucleo.inicio("claude", "s10", self.ws_a, dir_a, str(self.ws_a))
        nucleo.editou("claude", "s10")
        self.assertIsNotNone(nucleo.parada("claude", "s10", dir_a))

    def test_briefing_cita_os_outros_projetos(self):
        dir_a = self.repo / "data" / "proj-a"
        texto = nucleo.briefing(self.ws_a, dir_a, str(self.ws_a))
        self.assertIn("outros projetos: proj-b", texto)


if __name__ == "__main__":
    unittest.main()
