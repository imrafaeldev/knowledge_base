"""Diff estrutural entre revisões (spec conhecimento-canvas/armazenamento, "Diff estrutural")."""

import sys
import unittest

from kg_apoio import RAIZ_REAL

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import canvas_diff as cd  # noqa: E402


def doc(revisao, titulo="T", blocos=(), secoes=()):
    d = {"versao": 1, "titulo": titulo, "revisao": revisao, "atualizadoEm": f"2026-11-0{revisao}T00:00:00Z",
         "atualizadoPor": f"agente-{revisao}"}
    if blocos:
        d["blocos"] = list(blocos)
    if secoes:
        d["secoes"] = list(secoes)
    return d


B = lambda bid, texto, tipo="markdown": {"id": bid, "tipo": tipo, "texto": texto}
S = lambda sid, titulo, blocos=(): {"id": sid, "titulo": titulo, "blocos": list(blocos)}


class DiffTest(unittest.TestCase):
    def test_campos_de_topo_com_palavras(self):
        r1 = doc(1, titulo="Fluxo de saque")
        r2 = doc(2, titulo="Fluxo de saque e kyc")
        diff = cd.comparar(r1, r2)
        self.assertEqual(diff["topo"][0]["campo"], "titulo")
        self.assertIn({"op": "+", "texto": "e kyc"}, diff["topo"][0]["palavras"])
        self.assertEqual(diff["resumo"], ["titulo: Fluxo de saque e kyc"])
        self.assertEqual((diff["de"]["revisao"], diff["para"]["por"]), (1, "agente-2"))

    def test_blocos_adicionados_removidos_alterados(self):
        r1 = doc(1, blocos=[B("a", "v1"), B("b", "fica")])
        r2 = doc(2, blocos=[B("b", "fica"), B("c", "novo")])
        itens = {i["id"]: i for i in cd.comparar(r1, r2)["blocos"]}
        self.assertEqual(itens["a"]["estado"], "removido")
        self.assertEqual(itens["c"]["estado"], "adicionado")
        self.assertEqual(itens["b"]["estado"], "igual")
        r3 = doc(3, blocos=[B("b", "fica"), B("c", "novo texto")])
        itens = {i["id"]: i for i in cd.comparar(r2, r3)["blocos"]}
        self.assertEqual(itens["c"]["estado"], "alterado")
        self.assertEqual(itens["c"]["campos"][0]["campo"], "texto")
        self.assertIn({"op": "+", "texto": "texto"}, itens["c"]["campos"][0]["palavras"])

    def test_blocos_movidos(self):
        r1 = doc(1, blocos=[B("a", "x"), B("b", "y")])
        r2 = doc(2, blocos=[B("b", "y"), B("a", "x")])
        itens = {i["id"]: i for i in cd.comparar(r1, r2)["blocos"]}
        self.assertEqual(itens["a"]["estado"], "igual")
        self.assertEqual(itens["a"]["movido"], {"de": 1, "para": 2})
        self.assertEqual(itens["b"]["movido"], {"de": 2, "para": 1})
        self.assertEqual(cd.resumo({"blocos": [itens["a"], itens["b"]], "topo": [], "secoes": []}),
                         ["bloco a movido para a posição 2", "bloco b movido para a posição 1"])

    def test_secoes_com_blocos_de_dentro(self):
        r1 = doc(1, secoes=[S("riscos", "Riscos", [B("b1", "risco alto")]), S("fluxo", "Fluxo")])
        r2 = doc(2, secoes=[S("fluxo", "Fluxo"), S("riscos", "Riscos e limites", [B("b1", "risco controlado")])])
        diff = cd.comparar(r1, r2)
        secoes = {s["id"]: s for s in diff["secoes"]}
        self.assertEqual(secoes["riscos"]["estado"], "alterado")
        self.assertEqual(secoes["riscos"]["campos"][0]["campo"], "titulo")
        b1 = {b["id"]: b for b in secoes["riscos"]["blocos"]}["b1"]
        self.assertEqual(b1["campos"][0]["campo"], "texto")
        self.assertEqual(secoes["fluxo"]["movida"], {"de": 2, "para": 1})
        self.assertTrue(any("seção riscos alterado" in x for x in diff["resumo"]))

    def test_secao_adicionada_e_removida(self):
        r1 = doc(1, secoes=[S("a", "A")])
        r2 = doc(2, secoes=[S("a", "A"), S("b", "B", [B("x", "y")])])
        _ = r1
        secoes = {s["id"]: s for s in cd.comparar(r1, r2)["secoes"]}
        self.assertEqual(secoes["b"]["estado"], "adicionado")
        self.assertEqual(secoes["b"]["blocos"][0]["estado"], "adicionado")
        r3 = doc(3, secoes=[S("a", "A", [B("x", "y")])])
        secoes = {s["id"]: s for s in cd.comparar(r2, r3)["secoes"]}
        self.assertEqual(secoes["b"]["estado"], "removido")
        self.assertEqual(secoes["b"]["blocos"][0]["estado"], "removido")
        self.assertEqual(secoes["b"]["titulo"], "B")  # removida mostra o que era

    def test_autores_intermediarios(self):
        d = doc(5)
        d["historico"] = [{"revisao": 2, "por": "cursor", "em": "e", "nota": "n"},
                          {"revisao": 3, "por": "codex", "em": "e", "nota": None}]
        self.assertEqual([a["por"] for a in cd.autores_intermediarios(d, 1)], ["cursor", "codex"])
        self.assertEqual([a["por"] for a in cd.autores_intermediarios(d, 2)], ["codex"])
        self.assertEqual(cd.autores_intermediarios(d, 5), [])
