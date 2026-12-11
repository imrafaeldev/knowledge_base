import copy
import json
import sys
import unittest

from kg_apoio import RAIZ_REAL, sem_editoriais

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import canvas_dsl  # noqa: E402
from kglib.canvas_dsl import ErroDSL  # noqa: E402

BASE = json.loads((RAIZ_REAL / "tests" / "fixtures" / "canvas" / "graficos.json").read_text(encoding="utf-8"))
PADROES = {"barras", "linhas", "area", "pizza", "dispersao", "histograma"}


def bloco(doc, bid):
    for s in doc["secoes"]:
        for b in s["blocos"]:
            if b["id"] == bid:
                return b
    raise KeyError(bid)


class GraficosTest(unittest.TestCase):
    def falha(self, mutar):
        doc = copy.deepcopy(BASE)
        mutar(doc)
        with self.assertRaises(ErroDSL) as ctx:
            canvas_dsl.validar_documento(doc)
        return ctx.exception

    def test_fixture_valida_com_os_seis_graficos(self):
        self.assertEqual(sem_editoriais(canvas_dsl.validar_documento(copy.deepcopy(BASE))), [])
        padroes = {b["padrao"] for s in BASE["secoes"] for b in s["blocos"] if b["tipo"] == "visual"}
        self.assertEqual(padroes, PADROES)

    def test_comprimento_das_series(self):
        e = self.falha(lambda d: bloco(d, "g-linhas")["dados"]["series"][0]["valores"].append(1))
        self.assertEqual(e.caminho, "secoes[1].blocos[0].dados.series[0]")
        self.assertIn("5 categorias", e.mensagem)

    def test_pizza(self):
        e = self.falha(lambda d: bloco(d, "g-pizza")["dados"]["series"].append(
            {"id": "outra", "rotulo": "Outra", "valores": [1, 1, 1, 1]}))
        self.assertEqual(e.caminho, "secoes[0].blocos[1].dados.series")
        e = self.falha(lambda d: bloco(d, "g-pizza")["dados"]["series"][0].update(valores=[0, 0, 0, 0]))
        self.assertEqual(e.caminho, "secoes[0].blocos[1].dados.series[0]")
        self.assertIn("zero", e.mensagem)
        e = self.falha(lambda d: bloco(d, "g-pizza")["dados"]["series"][0].update(valores=[-1, 0, 0, 0]))
        self.assertEqual(e.caminho, "secoes[0].blocos[1].dados.series[0].valores[0]")

    def test_dispersao_e_histograma(self):
        e = self.falha(lambda d: bloco(d, "g-dispersao")["dados"]["pontos"][0].pop("x"))
        self.assertEqual(e.caminho, "secoes[1].blocos[2].dados.pontos[0].x")
        e = self.falha(lambda d: bloco(d, "g-histograma")["dados"].update(bins=21))
        self.assertEqual(e.caminho, "secoes[1].blocos[3].dados.bins")

    def test_ids_das_series_sao_unicos(self):
        e = self.falha(lambda d: bloco(d, "g-barras")["dados"]["series"][1].update(id="p95"))
        self.assertEqual(e.codigo, "DSL_ID_DUPLICADO")
        self.assertEqual(e.caminho, "secoes[0].blocos[0].dados.series[1].id")

    def test_barras_aceita_negativos(self):
        doc = copy.deepcopy(BASE)
        bloco(doc, "g-barras")["dados"]["series"][0]["valores"][0] = -20
        self.assertEqual(sem_editoriais(canvas_dsl.validar_documento(doc)), [])


class GraficosDeMedicoesTest(unittest.TestCase):
    """`visual` com consulta `medicoes` (spec conhecimento-canvas/documento, "Gráfico alimentado por medições")."""

    NOS = {"servico:enginex-wallet", "servico:enginex-payment"}
    METRICAS = {"duracao-suite": {"id": "duracao-suite", "nome": "Duração", "unidade": "s", "sentido": "menor-melhor"}}

    def doc(self):
        return copy.deepcopy(BASE)

    def validar(self, doc, nos=None, metricas=None):
        return canvas_dsl.validar_documento(doc, nos_existentes=nos, metricas=metricas)

    def test_bloco_com_consulta_valida(self):
        doc = self.doc()
        bloco(doc, "g-barras").pop("dados")
        bloco(doc, "g-barras")["medicoes"] = {"metrica": "duracao-suite", "agrupar": "alvo", "tarefa": "ie-582"}
        self.assertEqual(sem_editoriais(self.validar(doc, nos=self.NOS, metricas=self.METRICAS)), [])
        bloco(doc, "g-barras")["medicoes"].update(alvos=["servico:enginex-wallet"], ambiente=["ci"], desde="2026-11-01",
                                                  ate="2026-11-30")
        self.assertEqual(sem_editoriais(self.validar(doc, nos=self.NOS, metricas=self.METRICAS)), [])

    def test_dois_campos_ao_mesmo_tempo_falha(self):
        doc = self.doc()
        bloco(doc, "g-barras")["medicoes"] = {"metrica": "duracao-suite"}
        with self.assertRaises(ErroDSL) as ctx:
            self.validar(doc)
        e = ctx.exception
        self.assertEqual((e.codigo, e.caminho), ("DSL_ESQUEMA_INVALIDO", "secoes[0].blocos[0]"))
        self.assertIn("não os dois", e.mensagem)

    def test_sem_dados_e_sem_medicoes_falha(self):
        doc = self.doc()
        bloco(doc, "g-barras").pop("dados")
        with self.assertRaises(ErroDSL) as ctx:
            self.validar(doc)
        self.assertIn("sem 'dados' nem 'medicoes'", ctx.exception.mensagem)

    def test_padrao_sem_suporte_a_medicoes(self):
        doc = self.doc()
        bloco(doc, "g-pizza").pop("dados")
        bloco(doc, "g-pizza")["medicoes"] = {"metrica": "duracao-suite"}
        with self.assertRaises(ErroDSL) as ctx:
            self.validar(doc)
        self.assertIn("não aceita 'medicoes'", ctx.exception.mensagem)

    def test_metrica_fora_do_catalogo_e_alvo_inexistente(self):
        doc = self.doc()
        bloco(doc, "g-barras").pop("dados")
        bloco(doc, "g-barras")["medicoes"] = {"metrica": "tempo-suite", "alvos": ["servico:enginex-wallet"]}
        with self.assertRaises(ErroDSL) as ctx:
            self.validar(doc, nos=self.NOS, metricas=self.METRICAS)
        e = ctx.exception
        self.assertEqual((e.codigo, e.caminho), ("DSL_METRICA_INEXISTENTE", "secoes[0].blocos[0].medicoes.metrica"))
        self.assertIn("kg metricas adicionar", e.dica)
        bloco(doc, "g-barras")["medicoes"].update(metrica="duracao-suite", alvos=["servico:enginex-gateway"])
        with self.assertRaises(ErroDSL) as ctx:
            self.validar(doc, nos=self.NOS, metricas=self.METRICAS)
        self.assertEqual(ctx.exception.codigo, "DSL_REFERENCIA_INVALIDA")

    def test_metrica_obrigatoria_na_consulta(self):
        doc = self.doc()
        bloco(doc, "g-barras").pop("dados")
        bloco(doc, "g-barras")["medicoes"] = {"agrupar": "alvo"}
        with self.assertRaises(ErroDSL) as ctx:
            self.validar(doc)
        self.assertEqual(ctx.exception.caminho, "secoes[0].blocos[0].medicoes.metrica")
