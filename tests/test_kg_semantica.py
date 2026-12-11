"""Camada semântica da busca (spec grafo-conhecimento/busca-semantica): associações NPMI, provedor plugável e fusão RRF."""

import json
from pathlib import Path
from unittest.mock import patch

from kg_apoio import RAIZ_REAL, SCRIPT, WorkspaceTeste

from kglib import busca, semantica

STUB = str(RAIZ_REAL / "tests" / "apoio" / "embeddings_stub.py")
ESTORNO = "regra-negocio:estorno-retirada-recusa-psp"


def grafo_semantico():
    """Nós onde 'estorno' e 'reversal' coocorrem (>= 3 documentos) e um nó só com a linguagem do registro."""
    ciclo = {"criadoEm": "2026-01-01T00:00:00Z", "validadoEm": "2026-01-01T00:00:00Z", "proximaRevisao":
             "2026-06-01T00:00:00Z", "nivel": 0, "sequenciaEstavel": 0, "revisoes": 0, "status": "ativo", "historico": []}
    no = lambda id, titulo, resumo: {"id": id, "tipo": "regra-negocio", "titulo": titulo, "resumo": resumo,
                                     "tags": [], "fontes": [{"tipo": "conversa", "referencia": "t"}], "ciclo": dict(ciclo)}
    return {"nos": [
        no(ESTORNO, "Estorno de retirada após recusa do PSP",
           "A retirada é desfeita quando o PSP recusa o pagamento; o saldo volta ao jogador."),
        no("regra-negocio:fluxo-reversal-1", "Fluxo de reversal (1)", "O reversal devolve o valor do estorno ao jogador."),
        no("regra-negocio:fluxo-reversal-2", "Fluxo de reversal (2)", "O reversal do estorno passa pelo ledger."),
        no("regra-negocio:fluxo-reversal-3", "Fluxo de reversal (3)", "Cada reversal de estorno gera um evento."),
        no("servico:psp", "PSP", "O provedor de pagamento recusa saques duplicados."),
    ], "arestas": []}


def corpus_de(grafo):
    return busca.corpus(grafo, [])


class AssociacoesTest(WorkspaceTeste):
    def test_npmi_deterministico_e_com_limites(self):
        grafo = grafo_semantico()
        a1, a2 = semantica.associacoes(corpus_de(grafo)), semantica.associacoes(corpus_de(grafo))
        self.assertEqual(a1, a2)  # determinístico
        self.assertIn("estorno", [t for t, _ in a1["reversal"]])
        self.assertTrue(all(v >= semantica.MIN_NPMI for ys in a1.values() for _, v in ys))
        self.assertTrue(all(len(ys) <= semantica.MAX_ASSOCIADOS for ys in a1.values()))
        # o corpus mudou: as associações são recalculadas (cache por assinatura)
        grafo["nos"].append(dict(grafo["nos"][1], id="regra-negocio:novo", titulo="Novo", resumo="Sobre estorno e reversal."))
        a3 = semantica.associacoes(corpus_de(grafo))
        self.assertNotEqual(a1, a3)

    def test_minimo_de_coocorrencias(self):
        # 'psp' e 'estorno' coocorrem em menos de MIN_COCORRENCIA documentos: sem associação
        ciclo = {"criadoEm": "2026-01-01T00:00:00Z", "validadoEm": "2026-01-01T00:00:00Z", "proximaRevisao":
                 "2026-06-01T00:00:00Z", "nivel": 0, "sequenciaEstavel": 0, "revisoes": 0, "status": "ativo", "historico": []}
        no = lambda id, r: {"id": id, "tipo": "conceito", "titulo": id, "resumo": r, "tags": [], "ciclo": dict(ciclo)}
        grafo = {"nos": [no("conceito:1", "estorno psp"), no("conceito:2", "estorno"), no("conceito:3", "psp")], "arestas": []}
        assoc = semantica.associacoes(corpus_de(grafo))
        self.assertNotIn("psp", [t for t, _ in assoc.get("estorno", [])])


class ModosTest(WorkspaceTeste):
    def test_lexico_e_padrao_sao_identicos(self):
        self.criar_base()
        r1 = self.kg_json("buscar", "saque")
        r2 = self.kg_json("buscar", "saque", "--modo", "lexico")
        self.assertEqual(r1, r2)
        self.assertNotIn("motivo", r2["resultados"][0])

    def test_modo_invalido(self):
        self.criar_base()
        self.kg("buscar", "saque", "--modo", "semantico", esperar=2)  # argparse recusa antes de buscar

    def test_hibrido_expande_por_associacoes(self):
        # léxica: 'reversal' e 'saque' não aparecem no nó do estorno; a busca não o devolve
        r = busca.buscar_tudo(grafo_semantico(), "reversal saque", limite=10)
        self.assertFalse(any(x["id"] == ESTORNO for x in r["resultados"]))
        r = busca.buscar_tudo(grafo_semantico(), "reversal saque", limite=10, modo="hibrido")
        estorno = next(x for x in r["resultados"] if x["id"] == ESTORNO)
        self.assertEqual(estorno["motivo"], "semantico")
        self.assertIn("estorno", estorno["termosAssociados"])
        self.assertIn("similaridade", estorno)
        # quem casou nos dois rankings é 'ambos'
        ambos = next(x for x in r["resultados"] if x["id"] == "regra-negocio:fluxo-reversal-1")
        self.assertEqual(ambos["motivo"], "ambos")

    def test_auto_so_entra_quando_a_lexica_falta_alguma_coisa(self):
        grafo = grafo_semantico()
        completa = busca.buscar_tudo(grafo, "reversal fluxo", limite=10, modo="auto")
        self.assertFalse(completa["parcial"])  # todos os termos casam: auto nem mexeu
        self.assertNotIn("motivo", completa["resultados"][0])
        parcial = busca.buscar_tudo(grafo, "reversal de retirada", limite=10, modo="auto")
        estorno = [x for x in parcial["resultados"] if x["id"] == ESTORNO]
        self.assertTrue(estorno, "auto entra justamente quando a léxica é parcial")

    def test_filtros_valem_para_resultados_semanticos(self):
        grafo = grafo_semantico()
        sem_filtro = busca.buscar_tudo(grafo, "reversal saque", limite=10, modo="hibrido")
        self.assertTrue(any(x["id"] == ESTORNO for x in sem_filtro["resultados"]))
        r = busca.buscar_tudo(grafo, "reversal saque", limite=10, modo="hibrido", tipos=["servico"])
        self.assertFalse(any(x["id"] == ESTORNO for x in r["resultados"]),
                         "resultado semântico fora do filtro não entra")


class ProvedorTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self.contagem = self.tmp / "stub-contagem.jsonl"
        self.env_stub = dict(self.env, KG_EMBEDDINGS_CMD=f"python3 {STUB}",
                              KG_STUB_CONTAGEM=str(self.contagem))

    def _chamadas(self):
        return [json.loads(l) for l in self.contagem.read_text(encoding="utf-8").splitlines()] if \
            self.contagem.is_file() else []

    def test_provedor_por_comando_com_cache(self):
        grafo = grafo_semantico()
        with patch.dict("os.environ", self.env_stub):
            r = busca.buscar_tudo(grafo, "como o saque é desfeito quando o pagamento falha", limite=10, modo="hibrido")
        estorno = next(x for x in r["resultados"] if x["id"] == ESTORNO)
        self.assertEqual(estorno["motivo"], "ambos")  # associações e cosseno acharam junto da léxica parcial
        self.assertGreater(estorno["similaridade"], 0.5)
        cache = list((self.dados / ".semantica").glob("*.jsonl"))
        self.assertEqual(len(cache), 1)
        entradas = [json.loads(l) for l in cache[0].read_text(encoding="utf-8").splitlines()]
        self.assertEqual(len(entradas), len(grafo["nos"]) + 1)  # documentos + a consulta
        # segunda busca: tudo no cache, nada novo pedido ao provedor
        with patch.dict("os.environ", self.env_stub):
            busca.buscar_tudo(grafo, "como o saque é desfeito quando o pagamento falha", limite=10, modo="hibrido")
        pedidos = [t for chamada in self._chamadas() for t in chamada]
        self.assertEqual(len(pedidos), len(grafo["nos"]) + 1, "só os textos sem cache vão ao provedor")

    def test_endpoint_externo_sem_consentimento(self):
        env = dict(self.env, KG_EMBEDDINGS_URL="https://exemplo.com/v1/embeddings")
        with patch.dict("os.environ", env):
            r = busca.buscar_tudo(grafo_semantico(), "reversal de retirada", limite=10, modo="hibrido")
        self.assertIn("KG_EMBEDDINGS_REMOTO=1", r["avisos"][0])
        self.assertTrue(any(x["id"] == ESTORNO for x in r["resultados"]))  # segue com as associações

    def test_provedor_fora_do_ar_avisa_e_segue(self):
        env = dict(self.env, KG_EMBEDDINGS_URL="http://127.0.0.1:1/v1/embeddings")  # porta fechada: falha rápida
        with patch.dict("os.environ", env):
            r = busca.buscar_tudo(grafo_semantico(), "reversal de retirada", limite=10, modo="hibrido")
        self.assertIn("provedorIndisponivel", r["avisos"][0])
        self.assertTrue(any(x["id"] == ESTORNO for x in r["resultados"]))
        env = dict(self.env, KG_EMBEDDINGS_CMD="sleep 6")  # não responde em 5 s
        with patch.dict("os.environ", env):
            r = busca.buscar_tudo(grafo_semantico(), "reversal de retirada", limite=10, modo="hibrido")
        self.assertIn("provedorIndisponivel", r["avisos"][0])
        self.assertTrue(any(x["id"] == ESTORNO for x in r["resultados"]))

    def test_aquecer_pre_calcula_e_a_busca_nao_paga_latencia(self):
        grafo = grafo_semantico()
        with patch.dict("os.environ", self.env_stub):
            a = semantica.aquecer(grafo)
        self.assertEqual(a["vetores"], len(grafo["nos"]))
        with patch.dict("os.environ", self.env_stub):
            busca.buscar_tudo(grafo, "saque desfeito", limite=10, modo="hibrido")
        self.assertEqual(sum(len(c) for c in self._chamadas()), len(grafo["nos"]) + 1,
                         "a consulta foi a única novidade: documentos vieram do cache")
        with patch.dict("os.environ", self.env_stub):
            self.assertEqual(semantica.situacao(dir_dados=self.dados)["cache"], len(grafo["nos"]) + 1)


class InterfaceTest(WorkspaceTeste):
    def test_cli_e_situacao(self):
        self.criar_base()
        r = self.kg_json("buscar", "saque", "--modo", "auto")
        self.assertIn("resultados", r)
        situacao = json.loads(self.kg("semantica", "situacao", "--json").stdout)
        self.assertEqual((situacao["camada"], situacao["provedor"]), ("associacoes (embutida)", None))
        doutor = json.loads(self.kg("doutor", "--json", esperar=None).stdout)
        self.assertIn("camada", doutor["semantica"])

    def test_mcp_kg_buscar_com_modo(self):
        self.criar_base()
        import subprocess
        import sys
        pedido = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                  "params": {"name": "kg_buscar", "arguments": {"consulta": "saque", "modo": "auto"}}}
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=json.dumps(pedido) + "\n",
                           capture_output=True, text=True, env=self.env, timeout=30)
        corpo = json.loads(r.stdout.splitlines()[0])["result"]["structuredContent"]
        self.assertIn("resultados", corpo)
