import json
import unittest
from unittest.mock import patch

from kg_apoio import WorkspaceTeste
from kglib import ErroKG, medicoes, modelo

METRICA = {"id": "duracao-suite", "nome": "Duração da suíte", "unidade": "s", "sentido": "menor-melhor"}
WALLET = "servico:enginex-wallet"
REGRA = "regra-negocio:saque-exige-kyc-aprovado"
PONTO = {"no": REGRA, "alvo": WALLET, "metrica": METRICA["id"], "valor": 312.4, "em": "2026-11-19",
         "ambiente": "ci", "condicoes": {"commons": "v0.19.4"}, "fonte": "codigo:enginex-wallet:CLAUDE.md"}


class MedicoesTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self.criar_base()
        self.schema = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        self.schema["metricas"] = [METRICA]
        (self.dados / "schema.json").write_text(json.dumps(self.schema), encoding="utf-8")
        ambiente = patch.dict("os.environ", self.env)
        ambiente.start()
        self.addCleanup(ambiente.stop)

    def medir(self, **campos):
        return medicoes.registrar(self.tmp, dict(PONTO, **campos), "teste", "s-teste")

    def test_catalogo_e_integridade_do_grafo(self):
        self.assertIn("métrica duplicada", medicoes.erros_catalogo(dict(self.schema, metricas=[METRICA] * 2))[0])
        self.assertTrue(medicoes.erros_catalogo({"metricas": [{"id": "Nome Inválido", "sentido": "outro"}]}))
        self.medir()
        self.assertEqual(modelo.validar_grafo(self.grafo(), self.schema)[0], [])
        for campo, valor, mensagem in (("metrica", "tempo-suite", "métrica desconhecida"),
                                       ("alvo", "conceito:ausente", "alvo de medição inexistente"),
                                       ("unidade", "ms", "unidade"), ("valor", False, "número finito"),
                                       ("em", "2026-02-30", "data inválida"),
                                       ("fonte", {"tipo": "codigo", "repo": "x", "caminho": "a.py"}, "sem hash")):
            with self.subTest(campo=campo):
                g = self.grafo()
                next(n for n in g["nos"] if n["id"] == REGRA)["medicoes"][0][campo] = valor
                erros, _ = modelo.validar_grafo(g, self.schema)
                self.assertTrue(any("medicoes[0]" in e and mensagem in e for e in erros), erros)
        self.assertEqual(self.kg_json("validar")["erros"], [])

    def test_registro_idempotente_sem_revalidacao(self):
        ciclo = self.no(REGRA)["ciclo"]
        r = self.medir()["medicao"]
        self.assertEqual((r["alvo"], r["unidade"]), (WALLET, "s"))
        self.assertIn("hash", r["fonte"])
        self.medir(valor=311.9, em="2026-11-19T00:00:00Z")
        self.assertEqual([m["valor"] for m in self.no(REGRA)["medicoes"]], [311.9])
        self.assertEqual(self.no(REGRA)["ciclo"], ciclo)
        sem_alvo = {k: v for k, v in PONTO.items() if k != "alvo"}
        self.assertEqual(medicoes.registrar(self.tmp, sem_alvo, "teste", "s-teste")["medicao"]["alvo"], REGRA)

    def test_entrada_invalida_nao_grava(self):
        antes = self.bytes_grafo()
        for campos, mensagem in (({"metrica": "tempo-suite"}, "Válidas: duracao-suite"),
                                ({"unidade": "ms"}, "unidade"),
                                ({"valor": float("nan")}, "número finito"),
                                ({"condicoes": {"repeticoes": 7}}, "pares chave-valor"),
                                ({"nota": "token=abc123secretvalue"}, "possível segredo"),
                                ({"fonte": "codigo:enginex-wallet:nao-existe"}, "fonte não encontrada")):
            with self.subTest(campos=campos), self.assertRaisesRegex(ErroKG, mensagem):
                self.medir(**campos)
            self.assertEqual(self.bytes_grafo(), antes)


class ConsultaMedicoesTest(WorkspaceTeste):
    """Séries por alvo: filtros, ordem, último/variação/melhor e obsoletos fora (spec "Consulta de séries")."""

    METRICA = {"id": "duracao-suite", "nome": "Duração da suíte", "unidade": "s", "sentido": "menor-melhor"}

    def setUp(self):
        super().setUp()
        self.criar_base()
        # o módulo resolve data/<projeto> pelo ambiente: KG_REPO/KG_PROJETO apontam para o workspace do teste
        ambiente = patch.dict("os.environ", self.env)
        ambiente.start()
        self.addCleanup(ambiente.stop)
        schema = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        schema["metricas"] = [self.METRICA, {"id": "contagem-testes", "nome": "Testes", "unidade": "t",
                                            "sentido": "maior-melhor"}]
        (self.dados / "schema.json").write_text(json.dumps(schema), encoding="utf-8")
        self.pontos = [
            ("2026-11-18", 330.0, "ci"), ("2026-11-19", 312.4, "ci"), ("2026-11-20", 300.0, "local"),
        ]
        for em, valor, ambiente in self.pontos:
            medicoes.registrar(self.tmp, {"no": "regra-negocio:saque-exige-kyc-aprovado", "metrica": "duracao-suite",
                                          "valor": valor, "em": em, "ambiente": ambiente,
                                          "fonte": "conversa:bench"}, "teste", "s-teste")
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:outro", "--titulo", "Conceito de apoio",
                "--resumo", "Apoio do teste de medições.", "--fonte", "conversa:outro")
        self.kg("ligar", "conceito:outro", "depende-de", "servico:enginex-wallet", "--descricao", "Apoio do teste.")
        medicoes.registrar(self.tmp, {"no": "conceito:outro", "metrica": "contagem-testes", "alvo": "servico:enginex-wallet",
                                      "valor": 7, "em": "2026-11-19", "ambiente": "ci",
                                      "fonte": "conversa:outro"}, "teste", "s-teste")

    def test_serie_com_variacao_e_melhor(self):
        from kglib import armazenamento

        g = armazenamento.carregar(self.tmp)
        schema = armazenamento.carregar_schema(self.tmp)
        r = medicoes.consultar(g, schema, {"metrica": "duracao-suite"})
        self.assertEqual([s["alvo"] for s in r["series"]], ["regra-negocio:saque-exige-kyc-aprovado"])
        s = r["series"][0]
        self.assertEqual([p["em"] for p in s["pontos"]], ["2026-11-18", "2026-11-19", "2026-11-20"])
        self.assertEqual((s["ultimo"], s["melhor"]), (300.0, 300.0))  # menor-melhor
        self.assertAlmostEqual(s["variacao"], -12.4, places=6)
        self.assertAlmostEqual(s["variacaoPercentual"], -12.4 / 312.4, places=6)
        self.assertEqual(s["pontos"][0]["no"], "regra-negocio:saque-exige-kyc-aprovado")
        self.assertEqual(s["pontos"][0]["fonte"]["referencia"], "bench")

    def test_filtros_de_ambiente_periodo_e_metrica(self):
        from kglib import armazenamento

        g = armazenamento.carregar(self.tmp)
        schema = armazenamento.carregar_schema(self.tmp)
        r = medicoes.consultar(g, schema, {"metrica": "duracao-suite", "ambiente": ["ci"]})
        self.assertEqual([p["em"] for p in r["series"][0]["pontos"]], ["2026-11-18", "2026-11-19"])
        r = medicoes.consultar(g, schema, {"metrica": "duracao-suite", "desde": "2026-11-19", "ate": "2026-11-19"})
        self.assertEqual([p["em"] for p in r["series"][0]["pontos"]], ["2026-11-19"])
        r = medicoes.consultar(g, schema, {"metrica": "contagem-testes"})
        self.assertEqual((r["series"][0]["alvo"], r["series"][0]["melhor"]), ("servico:enginex-wallet", 7))
        with self.assertRaisesRegex(ErroKG, "métrica desconhecida"):
            medicoes.consultar(g, schema, {"metrica": "nenhuma"})

    def test_obsoletos_fora_salvo_pedido(self):
        from kglib import armazenamento

        self.kg("revalidar", "regra-negocio:saque-exige-kyc-aprovado", "--resultado", "invalido")
        g = armazenamento.carregar(self.tmp)
        schema = armazenamento.carregar_schema(self.tmp)
        self.assertEqual(medicoes.consultar(g, schema, {"metrica": "duracao-suite"})["series"], [])
        self.assertEqual(len(medicoes.consultar(g, schema, {"metrica": "duracao-suite", "incluir_obsoletos": True})["series"]), 1)


class MedicoesPelaCliEMcpTest(WorkspaceTeste):
    """CLI kg medir/metricas/medicoes e as ferramentas kg_medir/kg_metricas/kg_medicoes."""

    def setUp(self):
        super().setUp()
        self.criar_base()
        from test_kg_mcp import MCPTest

        self.conversar = MCPTest.conversar.__get__(self)
        self.chamar = MCPTest.chamar.__get__(self)

    def test_cli_metricas_medir_e_medicoes(self):
        self.assertEqual(self.kg_json("metricas", "listar")["metricas"], [])
        self.kg("metricas", "adicionar", "duracao-suite", "--nome", "Duração da suíte", "--unidade", "s",
               "--sentido", "menor-melhor")
        self.kg("medir", "regra-negocio:saque-exige-kyc-aprovado", "--metrica", "duracao-suite", "--valor", "312.4",
               "--em", "2026-11-19", "--ambiente", "ci", "--fonte", "conversa:bench",
               "--condicao", "commons=v0.19.4")
        self.kg("medir", "regra-negocio:saque-exige-kyc-aprovado", "--metrica", "duracao-suite", "--valor", "300",
               "--em", "2026-11-20", "--ambiente", "ci", "--fonte", "conversa:bench2",
               "--condicao", "commons=v0.19.4")
        r = self.kg_json("medicoes", "duracao-suite", "--ambiente", "ci")
        s = r["series"][0]
        self.assertEqual((s["alvo"], s["ultimo"], s["melhor"]), ("regra-negocio:saque-exige-kyc-aprovado", 300.0, 300.0))
        self.assertAlmostEqual(s["variacao"], -12.4, places=6)
        # texto legível também sai
        texto = self.kg("medicoes", "duracao-suite").stdout
        self.assertIn("melhor 300", texto)
        erro = self.kg("medir", "regra-negocio:saque-exige-kyc-aprovado", "--metrica", "tempo-suite", "--valor", "1",
                       "--em", "2026-11-21", "--ambiente", "ci", "--fonte", "conversa:x", esperar=1)
        self.assertIn("Válidas: duracao-suite", erro.stderr)

    def test_mcp_medir_metricas_e_medicoes(self):
        m, erro = self.chamar("kg_metricas", {"acao": "adicionar", "id": "duracao-suite", "nome": "Duração da suíte",
                                              "unidade": "s", "sentido": "menor-melhor"})
        self.assertFalse(erro)
        r, erro = self.chamar("kg_medir", {"no": "regra-negocio:saque-exige-kyc-aprovado", "metrica": "duracao-suite",
                                          "valor": 312.4, "em": "2026-11-19", "ambiente": "ci",
                                          "fonte": "conversa:bench", "condicoes": {"commons": "v0.19.4"}, "por": "claude"})
        self.assertFalse(erro)
        self.assertEqual(r["medicao"]["valor"], 312.4)
        r, _ = self.chamar("kg_medicoes", {"metrica": "duracao-suite", "ambiente": ["ci"]})
        s = r["series"][0]
        self.assertEqual((s["ultimo"], s["melhor"]), (312.4, 312.4))
        # sem autor, a escrita é recusada
        e, erro = self.chamar("kg_medir", {"no": "regra-negocio:saque-exige-kyc-aprovado", "metrica": "duracao-suite",
                                           "valor": 300, "em": "2026-11-20", "ambiente": "ci",
                                           "fonte": "conversa:x"}, env={"KG_AGENTE": None})
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "AUTORIA_AUSENTE")
        # métrica repetida no catálogo falha indicando a existente
        e, erro = self.chamar("kg_metricas", {"acao": "adicionar", "id": "duracao-suite", "nome": "Outra",
                                             "unidade": "s", "sentido": "menor-melhor"})
        self.assertTrue(erro)
        self.assertIn("métrica já declarada", e["mensagem"])


class ParidadeMedicoesTest(unittest.TestCase):
    """A mesma fixture roda no leitor (knowledge/viewer/medicoes.js) — paridade Python × JS."""

    def test_resolver_contra_a_fixture(self):
        from pathlib import Path

        fx = json.loads((Path(__file__).parent / "fixtures" / "kg_medicoes.json").read_text(encoding="utf-8"))
        for caso in fx["casos"]:
            with self.subTest(caso=caso["nome"]):
                self.assertEqual(medicoes.resolver(fx["grafo"], fx["schema"], caso["consulta"]), caso["esperado"])
