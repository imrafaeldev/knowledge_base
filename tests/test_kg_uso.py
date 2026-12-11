import json
import os
import subprocess
import sys
from datetime import date
from unittest.mock import patch

from kg_apoio import SCRIPT, WorkspaceTeste


class UsoTest(WorkspaceTeste):
    def chamar(self, nome, argumentos):
        entrada = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                             "params": {"name": nome, "arguments": argumentos}})
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=entrada + "\n", capture_output=True, text=True,
                           env=self.env, timeout=30)
        res = json.loads(r.stdout)["result"]
        return json.loads(res["content"][0]["text"]), res["isError"]

    def chamar_varias(self, *chamadas):
        mensagens = [json.dumps({"jsonrpc": "2.0", "id": i + 1, "method": "tools/call",
                                 "params": {"name": nome, "arguments": args}})
                     for i, (nome, args) in enumerate(chamadas)]
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input="\n".join(mensagens) + "\n",
                           capture_output=True, text=True, env=self.env, timeout=30)
        return [json.loads(json.loads(l)["result"]["content"][0]["text"]) for l in r.stdout.splitlines()]

    def test_contadores_poda_desligamento_e_avaliacao(self):
        from kglib import uso

        with patch.dict(os.environ, self.env):
            self._test_contadores(uso)

    def _test_contadores(self, uso):
        caminho = self.dados / ".uso" / "uso.json"
        with patch.dict(os.environ, {"KG_TELEMETRIA": "0"}):
            uso.registrar(self.tmp, "lido", ["no:desligado"])
        self.assertFalse(caminho.exists())

        with patch.object(uso, "_hoje", return_value="2026-11-25"):
            uso.registrar(self.tmp, "devolvido", ["no:a", "no:a"])
            uso.registrar(self.tmp, "lido", ["no:a"], "sessao-teste")
            uso.registrar_lacunas(self.tmp, ["chargeback", "chargeback"])
        dados = json.loads(caminho.read_text())
        self.assertEqual(dados["dias"]["2026-11-25"]["no:a"], {"devolvido": 1, "lido": 1})
        self.assertEqual(dados["lacunas"]["2026-11-25"]["chargeback"], 1)
        uso._LIDOS.clear()
        with patch.object(uso, "_hoje", return_value="2026-11-25"):
            uso.usados(self.tmp, ["no:a"], "sessao-teste")
        self.assertEqual(json.loads(caminho.read_text())["dias"]["2026-11-25"]["no:a"]["usado"], 1)

        with patch.object(uso, "_hoje", return_value="2026-11-25"):
            resposta = uso.avaliar(self.tmp, {"id": "no:a", "avaliacao": "enganoso", "motivo": "fonte mudou",
                                               "por": "teste", "sessao": "sessao-teste"})
        self.assertIn("kg revalidar no:a", resposta["orientacao"])
        dados = json.loads(caminho.read_text())
        self.assertEqual(dados["avaliacoes"][-1]["por"], "teste")
        self.assertEqual(dados["avaliacoes"][-1]["sessao"], "sessao-teste")

        dados["dias"]["2026-05-20"] = {"no:velho": {"lido": 1}}
        caminho.write_text(json.dumps(dados))
        with patch.object(uso, "_hoje", return_value="2026-11-25"):
            uso.registrar(self.tmp, "lido", ["no:b"])
        self.assertNotIn("2026-05-20", json.loads(caminho.read_text())["dias"])

    def test_mcp_lido_e_usado_e_avaliacao_nao_muda_grafo(self):
        self.criar_base()
        # As duas chamadas compartilham o processo MCP e a sessão de leituras.
        resultados = self.chamar_varias(
            ("kg_mostrar", {"id": "regra-negocio:saque-exige-kyc-aprovado"}),
            ("kg_ligar", {"origem": "servico:enginex-wallet", "tipo": "parte-de",
                          "destino": "regra-negocio:saque-exige-kyc-aprovado", "descricao": "Leitura de telemetria."}),
        )
        self.assertEqual(resultados[0]["id"], "regra-negocio:saque-exige-kyc-aprovado")
        uso = json.loads((self.dados / ".uso" / "uso.json").read_text())
        contador = uso["dias"][next(iter(uso["dias"]))]["regra-negocio:saque-exige-kyc-aprovado"]
        self.assertEqual((contador["lido"], contador["usado"]), (1, 1))

        antes = self.bytes_grafo()
        avaliacao, erro = self.chamar("kg_util", {"id": "regra-negocio:saque-exige-kyc-aprovado",
                                                 "avaliacao": "enganoso", "motivo": "verificar fonte"})
        self.assertFalse(erro)
        self.assertIn("kg_revalidar", avaliacao["orientacao"])
        self.assertEqual(antes, self.bytes_grafo())

    def test_busca_sem_resultado_registra_termos_nao_consulta(self):
        self.criar_base()
        self.chamar("kg_buscar", {"consulta": "chargeback não existe"})
        dados = json.loads((self.dados / ".uso" / "uso.json").read_text())
        termos = set().union(*[set(v) for v in dados["lacunas"].values()])
        self.assertIn("chargeback", termos)
        self.assertNotIn("chargeback não existe", termos)

    def test_reforco_opcional_so_muda_busca_de_agente(self):
        from kglib import armazenamento, servico

        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Saque",
                "--resumo", "O saque é uma operação financeira.", "--fonte", "conversa:saque")
        with patch.dict(os.environ, self.env):
            base = servico.buscar(self.tmp, {"consulta": "saque"})
            igual = servico.buscar(self.tmp, {"consulta": "saque", "reforco_uso": True})
            self.assertEqual(base["resultados"], igual["resultados"])
            dados = armazenamento.carregar_schema(self.tmp)
            dados["busca"] = {"reforcoUso": 1}
            (self.dados / "schema.json").write_text(json.dumps(dados), encoding="utf-8")
            ids = [x["id"] for x in base["resultados"]]
            self.assertGreaterEqual(len(ids), 2)
            caminho = self.dados / ".uso" / "uso.json"
            caminho.parent.mkdir(parents=True, exist_ok=True)
            caminho.write_text(json.dumps({"dias": {date.today().isoformat(): {ids[-1]: {"usado": 10000}}},
                                           "avaliacoes": [], "lacunas": {}}), encoding="utf-8")
            reforcada = servico.buscar(self.tmp, {"consulta": "saque", "reforco_uso": True})
            normal = servico.buscar(self.tmp, {"consulta": "saque"})
        self.assertEqual(reforcada["resultados"][0]["id"], ids[-1])
        self.assertEqual([x["id"] for x in normal["resultados"]], ids)

    def test_schema_valida_o_fator_de_reforco(self):
        from kglib import ErroKG, modelo

        dados = {"busca": {"reforcoUso": 2}}
        with self.assertRaisesRegex(ErroKG, "busca.reforcoUso"):
            modelo.validar_schema(dados)
