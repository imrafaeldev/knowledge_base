"""Consulta reversa por arquivo, estado não persistente e hook Claude."""

import json
import time
from pathlib import Path
from unittest.mock import patch

from kg_apoio import RAIZ_REAL, WorkspaceTeste
from kglib import ErroKG, armazenamento, sobre_arquivo


class SobreArquivoTeste(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self._env = patch.dict("os.environ", {"KG_REPO": str(self.tmp), "KG_RAIZ": str(self.tmp),
                                              "KG_PROJETO": "teste"})
        self._env.start()
        self.criar_base()

    def tearDown(self):
        self._env.stop()
        super().tearDown()

    def test_consulta_ordena_sobreposicao_e_aceita_diretorio(self):
        arquivo = "enginex-wallet/internal/withdraw/service.go"
        dados = sobre_arquivo.consultar(self.tmp, arquivo, "4-8")
        self.assertFalse(dados["semConhecimento"])
        self.assertEqual(dados["resultados"][0]["id"], "regra-negocio:saque-exige-kyc-aprovado")
        self.assertEqual(dados["resultados"][0]["fontes"][0]["estado"], "confere")
        diretorio = sobre_arquivo.consultar(self.tmp, "enginex-wallet/internal/withdraw")
        self.assertTrue(diretorio["resultados"])
        raiz_repo = sobre_arquivo.consultar(self.tmp, "enginex-wallet")
        self.assertTrue(raiz_repo["resultados"])

    def test_estado_alterado_pede_confirmacao_sem_gravar_grafo(self):
        caminho = self.tmp / "enginex-projects" / "enginex-wallet" / "internal" / "withdraw" / "service.go"
        antes = self.bytes_grafo()
        caminho.write_text("package withdraw\n\n// Regra nova.\nfunc Outra() {}\n", encoding="utf-8")
        resultado = sobre_arquivo.consultar(self.tmp, "enginex-wallet/internal/withdraw/service.go", "4-8")
        no = next(r for r in resultado["resultados"] if r["natureza"] == "no")
        self.assertTrue(no["confirmar"])
        self.assertEqual(no["fontes"][0]["estado"], "alterada")
        self.assertEqual(self.bytes_grafo(), antes)

    def test_caminho_vazio_e_traversal_sao_rejeitados(self):
        for caminho in ("", "../fora", "repo/../../fora"):
            with self.assertRaises(ErroKG):
                sobre_arquivo.consultar(self.tmp, caminho)

    def test_cli_e_mcp_expoem_consulta(self):
        cli = self.kg_json("sobre", "enginex-wallet/internal/withdraw/service.go", "--linhas", "4-8")
        self.assertTrue(cli["resultados"])
        mcp, erro = self._mcp("kg_sobre_arquivo", {"caminho": "enginex-wallet/internal/withdraw/service.go"})
        self.assertFalse(erro)
        self.assertTrue(mcp["resultados"])

    def test_hook_injeta_uma_vez_por_arquivo_e_sessao(self):
        arquivo = self.tmp / "enginex-projects" / "enginex-wallet" / "internal" / "withdraw" / "service.go"
        evento = {"session_id": "s1", "tool_name": "Read", "tool_input": {"file_path": str(arquivo)}}
        with patch.dict("os.environ", {"XDG_RUNTIME_DIR": str(self.tmp / "runtime")}):
            primeira = sobre_arquivo.hook(self.tmp, json.dumps(evento))
            segunda = sobre_arquivo.hook(self.tmp, json.dumps(evento))
            edicao = sobre_arquivo.hook(self.tmp, json.dumps({**evento, "session_id": "s2", "tool_name": "Edit"}))
        self.assertIn("additionalContext", json.loads(primeira)["hookSpecificOutput"])
        self.assertEqual(segunda, "")
        resposta_edicao = json.loads(edicao)["hookSpecificOutput"]
        self.assertEqual(resposta_edicao["hookEventName"], "PreToolUse")
        self.assertLessEqual(len(resposta_edicao["additionalContext"].splitlines()), 12)
        self.assertEqual(sobre_arquivo.hook(self.tmp, "{ inválido"), "")
        evento_invalido = {**evento, "tool_name": "Bash"}
        self.assertEqual(sobre_arquivo.hook(self.tmp, json.dumps(evento_invalido)), "")

    def test_tempo_no_grafo_enginex(self):
        with patch.dict("os.environ", {"KG_REPO": str(RAIZ_REAL), "KG_PROJETO": "enginex"}):
            grafo = armazenamento.carregar(RAIZ_REAL)
            fonte = next(f for n in grafo["nos"] for f in n.get("fontes", [])
                         if f.get("tipo") == "codigo" and f.get("caminho"))
            caminho = f"{fonte.get('repo')}/{fonte['caminho']}"
            inicio = time.perf_counter()
            sobre_arquivo.consultar(RAIZ_REAL, caminho)
            self.assertLess(time.perf_counter() - inicio, 0.5)

    def _mcp(self, nome, argumentos):
        from test_kg_mcp import MCPTest

        teste = MCPTest()
        teste.setUp()
        try:
            teste.criar_base()
            return teste.chamar(nome, argumentos, env={"KG_RAIZ": str(teste.tmp), "KG_REPO": str(teste.tmp),
                                                       "KG_PROJETO": "teste"})
        finally:
            teste.tearDown()
