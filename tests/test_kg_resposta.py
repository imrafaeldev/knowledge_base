"""Leitura econômica (spec conhecimento-canvas/integracao-agentes, "respostas enxutas")."""

import base64
import json
import unittest

from kg_apoio import WorkspaceTeste
from kglib import resposta
from kglib.canvas_dsl import ErroDSL

CICLO = {"criadoEm": "2026-01-01T00:00:00Z", "validadoEm": "2026-01-01T00:00:00Z", "proximaRevisao": "2026-02-01T00:00:00Z",
         "nivel": 2, "sequenciaEstavel": 0, "revisoes": 1, "status": "ativo", "historico": [{"resultado": "criado"}]}
NO = {"id": "conceito:x", "tipo": "conceito", "titulo": "Cobrança por carteira", "resumo": "Como divide o valor.",
      "tags": [], "fontes": [], "ciclo": dict(CICLO)}


class RespostaUnidadeTest(unittest.TestCase):
    """Funções puras da camada (spec: projeção, compacto, truncamento, etag e cursores)."""

    def test_resposta_padrao_igual_a_atual(self):
        # sem opções, a camada só acrescenta o etag: o resto sai como sempre saiu
        self.assertEqual(resposta.aplicar_item(NO, {}), dict(NO, etag=resposta.etag(NO)))
        self.assertEqual(resposta.aplicar_itens([NO], {}), [NO])

    def test_projetar_campos(self):
        saida, ignorados = resposta.projetar(dict(NO, etag="e"), ["titulo", "resumo", "inexistente"])
        self.assertEqual(set(saida), {"id", "etag", "titulo", "resumo"})
        self.assertEqual(ignorados, ["inexistente"])

    def test_compacto_resume_o_ciclo(self):
        c = resposta.compactar(dict(NO, natureza="no", statusEfetivo="vencido"), agora="2026-03-01T00:00:00Z")
        self.assertEqual(c["ciclo"], {"status": "vencido", "nivel": 2, "validadoEm": "2026-01-01T00:00:00Z"})
        doc = resposta.compactar({"id": "c", "revisao": 3, "historico": [], "impressoes": [1], "secoes": []})
        self.assertNotIn("historico", doc)
        self.assertNotIn("impressoes", doc)

    def test_truncar_detalhes_e_blocos(self):
        no = dict(NO, detalhes="x" * 30)
        r = resposta.truncar(no, 10)
        self.assertEqual(len(r["detalhes"]), 10)
        self.assertEqual(r["truncados"]["detalhes"], {"truncado": True, "tamanhoOriginal": 30})
        doc = {"id": "c", "blocos": [{"tipo": "markdown", "texto": "y" * 30}],
               "secoes": [{"id": "s", "blocos": [{"tipo": "markdown", "texto": "z" * 30}]}]}
        r = resposta.truncar(doc, 10)
        self.assertEqual((len(r["blocos"][0]["texto"]), len(r["secoes"][0]["blocos"][0]["texto"])), (10, 10))
        self.assertEqual(r["secoes"][0]["blocos"][0]["truncados"]["texto"]["tamanhoOriginal"], 30)

    def test_etag_muda_com_o_conteudo_nao_com_a_leitura(self):
        e = resposta.etag(NO)
        self.assertEqual(e, resposta.etag(dict(NO)))  # estável (chaves ordenadas)
        self.assertNotEqual(e, resposta.etag(dict(NO, titulo="Outra cobrança")))
        # campos derivados da leitura não contam
        self.assertEqual(e, resposta.etag(dict(NO, statusEfetivo="vencido", relacoes=[], canvases=[],
                                               natureza="no", dominioSugerido=[], possiveisDuplicatas=[], apoioSuspeito=[])))

    def test_cursor_opaco_e_invalido(self):
        c = resposta.codificar_cursor({"posicao": 20, "assinatura": "a1"})
        self.assertEqual(json.loads(base64.urlsafe_b64decode(c + "=" * (-len(c) % 4))), {"posicao": 20, "assinatura": "a1"})
        with self.assertRaises(ErroDSL):
            resposta.decodificar_cursor("$$$")

    def test_paginar_total_da_consulta(self):
        itens = list(range(30))
        pagina, extras = resposta.paginar(itens[:20], 0, 20, None, "a1", total=30)
        self.assertEqual(pagina, list(range(20)))
        self.assertIn("proximoCursor", extras)
        pagina, extras = resposta.paginar(itens, 20, 20, None, "a1", total=30)
        self.assertEqual(pagina, list(range(20, 30)))
        self.assertNotIn("proximoCursor", extras)

    def test_paginar_com_grafo_alterado(self):
        itens = list(range(30))
        cursor = resposta.codificar_cursor({"posicao": 10, "assinatura": "antiga"})
        pagina, extras = resposta.paginar(itens, 10, 10, cursor, "nova")
        self.assertEqual(pagina, list(range(10, 20)))
        self.assertEqual(extras["grafoAlterado"], True)


class LeituraEconomicaTest(WorkspaceTeste):
    """CLI: as opções valem no caminho --json; sem elas, a resposta sai como sempre saiu."""

    def setUp(self):
        super().setUp()
        self.criar_base()
        doc = {"versao": 1, "titulo": "Fluxo de saque", "secoes": [
            {"id": "riscos", "titulo": "Riscos", "blocos": [{"id": "b1", "tipo": "markdown", "texto": "Risco de fraude."}]},
            {"id": "fluxo", "titulo": "Fluxo", "blocos": [{"id": "b2", "tipo": "markdown", "texto": "Saque exige KYC."}]},
        ]}
        (self.dados.parent / "c.json").write_text(json.dumps(doc))
        self.kg("canvas", "criar", "--de-json", str(self.dados.parent / "c.json"))

    def test_compatibilidade_sem_parametros(self):
        r = self.kg_json("mostrar", "servico:enginex-wallet")
        self.assertIn("ciclo", r)
        self.assertIn("historico", r["ciclo"])
        self.assertIn("relacoes", r)
        self.assertIn("etag", r)  # aditivo (spec: todo item lido traz etag)
        self.assertIsInstance(self.kg_json("vizinhos", "servico:enginex-wallet"), list)
        self.assertIsInstance(self.kg_json("pendentes"), list)
        self.assertIsInstance(self.kg_json("canvas", "listar"), list)
        b = self.kg_json("buscar", "saque")
        self.assertEqual(set(b), {"resultados", "termosAusentes", "parcial", "total"})

    def test_campos_e_compacto(self):
        r = self.kg_json("mostrar", "servico:enginex-wallet", "--formato", "compacto",
                         "--campos", "titulo", "--campos", "resumo", "--campos", "relacoes")
        self.assertEqual(set(r), {"id", "etag", "titulo", "resumo", "relacoes"})
        r = self.kg_json("mostrar", "servico:enginex-wallet", "--formato", "compacto")
        self.assertEqual(set(r["ciclo"]), {"status", "nivel", "validadoEm"})

    def test_se_diferente_de(self):
        e = self.kg_json("mostrar", "servico:enginex-wallet")["etag"]
        self.assertEqual(self.kg_json("mostrar", "servico:enginex-wallet", "--se-diferente-de", e),
                         {"inalterado": True, "etag": e})
        self.kg("atualizar-no", "servico:enginex-wallet", "--resumo", "Ledger financeiro da plataforma.")
        r = self.kg_json("mostrar", "servico:enginex-wallet", "--se-diferente-de", e)
        self.assertNotIn("inalterado", r)
        self.assertEqual(r["resumo"], "Ledger financeiro da plataforma.")
        ec = self.kg_json("canvas", "mostrar", "fluxo-de-saque")["etag"]
        self.assertEqual(self.kg_json("canvas", "mostrar", "fluxo-de-saque", "--se-diferente-de", ec),
                         {"inalterado": True, "etag": ec, "revisao": 1})

    def test_secao_una_varias_e_erro_com_a_lista(self):
        r = self.kg_json("canvas", "mostrar", "fluxo-de-saque", "--secao", "riscos")
        self.assertEqual([s["id"] for s in r["secoes"]], ["riscos"])
        self.assertEqual(set(r) & {"id", "titulo", "revisao", "estado", "fontes", "nos", "secoes"},
                         {"id", "titulo", "revisao", "estado", "secoes"})
        self.assertNotIn("blocos", r)
        r = self.kg_json("canvas", "mostrar", "fluxo-de-saque", "--secao", "fluxo", "--secao", "riscos")
        self.assertEqual([s["id"] for s in r["secoes"]], ["riscos", "fluxo"])  # ordem do documento
        erro = self.kg("canvas", "mostrar", "fluxo-de-saque", "--secao", "nao-existe", "--json", esperar=1)
        self.assertIn("seção inexistente: nao-existe", erro.stderr)
        self.assertIn("riscos", erro.stderr)

    def test_paginacao_busca_estavel_e_com_grafo_alterado(self):
        for i in range(3):
            self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:paginacao-{i}",
                    "--titulo", f"Paginacao de busca {i}", "--resumo", f"Cenario de paginação da busca numero {i}.",
                    "--fonte", "conversa:p")
            self.kg("ligar", f"conceito:paginacao-{i}", "depende-de", "servico:enginex-wallet",
                    "--descricao", "Cenario de paginação.")
        p1 = self.kg_json("buscar", "paginação", "--limite", "2")
        self.assertEqual(len(p1["resultados"]), 2)
        self.assertIn("proximoCursor", p1)
        p2 = self.kg_json("buscar", "paginação", "--limite", "2", "--cursor", p1["proximoCursor"])
        ids = [x["id"] for x in p1["resultados"]] + [x["id"] for x in p2["resultados"]]
        self.assertEqual(len(ids), len(set(ids)))  # sem repetir, na mesma ordem
        self.assertGreaterEqual(p2["total"], 3)
        self.assertNotIn("proximoCursor", p2)  # última página (total chegou ao fim)
        # escrita em outro instante muda o carimbo: a página segue, mas a resposta avisa
        self.kg("revalidar", "conceito:paginacao-0", "--resultado", "inalterado", agora="2026-01-05T00:00:00Z")
        p3 = self.kg_json("buscar", "paginação", "--limite", "2", "--cursor", p1["proximoCursor"])
        self.assertIs(p3.get("grafoAlterado"), True)

    def test_paginacao_das_listagens(self):
        # três vizinhos, pendentes na janela e dois canvases: cada listagem tem mais que uma página
        for i in range(3):
            self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:paginacao-{i}",
                    "--titulo", f"Paginacao de busca {i}", "--resumo", f"Cenario de paginação da busca numero {i}.",
                    "--fonte", "conversa:p")
            self.kg("ligar", f"conceito:paginacao-{i}", "depende-de", "servico:enginex-wallet",
                    "--descricao", "Cenario de paginação.")
        for i in range(2):
            doc = {"versao": 1, "titulo": f"Canvas paginação {i}", "blocos": [{"id": "a", "tipo": "markdown", "texto": "Oi"}]}
            (self.dados.parent / f"c{i}.json").write_text(json.dumps(doc))
            self.kg("canvas", "criar", "--de-json", str(self.dados.parent / f"c{i}.json"))
        casos = (("vizinhos", "servico:enginex-wallet", "--limite", "1"),
                 ("pendentes", "--janela-dias", "365", "--limite", "1"),
                 ("canvas", "listar", "--limite", "1"))
        for cmd in casos:
            r = self.kg_json(*cmd)
            self.assertIn("itens", r, cmd)
            self.assertIn("proximoCursor", r, cmd)
            r2 = self.kg_json(*cmd, "--cursor", r["proximoCursor"])
            self.assertEqual(len(r2["itens"]), 1)
            self.assertIsInstance(self.kg_json(*cmd[:len(cmd) - 2]), list)

    def test_max_caracteres(self):
        self.kg("atualizar-no", "servico:enginex-wallet", "--detalhes", "x" * 6000)
        r = self.kg_json("mostrar", "servico:enginex-wallet", "--max-caracteres", "1000")
        self.assertEqual(len(r["detalhes"]), 1000)
        self.assertEqual(r["truncados"]["detalhes"], {"truncado": True, "tamanhoOriginal": 6000})


class LeituraEconomicaMCPTest(WorkspaceTeste):
    """MCP: cada ferramenta de leitura com as opções econômicas (spec, 'testes de MCP por ferramenta')."""

    def setUp(self):
        super().setUp()
        from test_kg_mcp import DOC, MCPTest
        self.conversar = MCPTest.conversar.__get__(self)
        self.chamar = MCPTest.chamar.__get__(self)
        self.criar_base()
        self.chamar("canvas_criar", {"documento": dict(DOC, nos=["servico:enginex-wallet"]), "id": "carteira-saque"})

    def test_mostrar_campos_compacto_e_etag(self):
        r, erro = self.chamar("kg_mostrar", {"id": "servico:enginex-wallet"})
        self.assertFalse(erro)
        self.assertIn("etag", r)
        r, _ = self.chamar("kg_mostrar", {"id": "servico:enginex-wallet", "formato": "compacto",
                                          "campos": ["titulo", "resumo", "fontes", "relacoes"]})
        self.assertEqual(set(r), {"id", "etag", "titulo", "resumo", "fontes", "relacoes"})
        self.assertEqual(set(r["ciclo"]) if "ciclo" in r else set(), set())
        # leitura condicional
        r, _ = self.chamar("kg_mostrar", {"id": "servico:enginex-wallet", "se_diferente_de": r["etag"]})
        self.assertEqual(r, {"inalterado": True, "etag": r["etag"]})

    def test_buscar_campos_e_cursor(self):
        r, erro = self.chamar("kg_buscar", {"consulta": "saque", "campos": ["titulo"], "formato": "compacto"})
        self.assertFalse(erro)
        self.assertTrue(all(set(x) <= {"id", "titulo", "pontuacao", "natureza", "trecho", "link", "secoes"} for x in r["resultados"]))

    def test_vizinhos_e_pendentes_paginados(self):
        for i in range(3):
            self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:paginacao-{i}",
                    "--titulo", f"Paginacao de busca {i}", "--resumo", f"Cenario de paginação da busca numero {i}.",
                    "--fonte", "conversa:p")
            self.kg("ligar", f"conceito:paginacao-{i}", "depende-de", "servico:enginex-wallet",
                    "--descricao", "Cenario de paginação.")
        r, _ = self.chamar("kg_vizinhos", {"id": "servico:enginex-wallet", "limite": 1})
        self.assertIn("proximoCursor", r)
        self.assertEqual(len(r["itens"]), 1)
        r2, _ = self.chamar("kg_vizinhos", {"id": "servico:enginex-wallet", "cursor": r["proximoCursor"], "limite": 1})
        self.assertEqual(len(r2["itens"]), 1)
        r3, _ = self.chamar("kg_pendentes", {"limite": 1, "janela_dias": 365})
        self.assertIn("proximoCursor", r3)

    def test_canvas_obter_secao_etag_e_compacto(self):
        from test_kg_mcp import DOC
        c, _ = self.chamar("canvas_obter", {"id": "carteira-saque"})
        self.assertIn("etag", c)
        c2, _ = self.chamar("canvas_obter", {"id": "carteira-saque", "se_diferente_de": c["etag"]})
        self.assertEqual(c2, {"inalterado": True, "etag": c["etag"], "revisao": c["revisao"]})
        # canvas com seções
        doc = dict(DOC, secoes=[{"id": "riscos", "titulo": "Riscos", "blocos": []}])
        self.chamar("canvas_criar", {"documento": doc, "id": "com-secoes"})
        s, _ = self.chamar("canvas_obter", {"id": "com-secoes", "secao": "riscos"})
        self.assertEqual([x["id"] for x in s["secoes"]], ["riscos"])
        self.assertNotIn("blocos", s)
        e, erro = self.chamar("canvas_obter", {"id": "com-secoes", "secao": "nao-existe"})
        self.assertTrue(erro)
        self.assertIn("seção inexistente", e["mensagem"])

    def test_canvas_listar_paginado(self):
        from test_kg_mcp import DOC
        self.chamar("canvas_criar", {"documento": dict(DOC, titulo="Outro canvas"), "id": "outro"})
        r, _ = self.chamar("canvas_listar", {"limite": 1})
        self.assertIn("proximoCursor", r)
        self.assertEqual(len(r["itens"]), 1)
