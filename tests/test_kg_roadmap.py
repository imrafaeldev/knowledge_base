"""Dados do roadmap (Change roadmap-por-fase, visualizador/roadmap#dados-do-roadmap)."""

import json
import shutil
import socket
import subprocess
import sys
import unittest
import urllib.request

from normas_apoio import CAP, NormasTeste, contrato, conteudo
from kg_apoio import RAIZ_REAL, SCRIPT

from kglib import roadmap
from kglib.normas import mudancas, servico


def com_requisito(cid, req, **extra):
    """Contrato com um requisito próprio, para várias Changes coexistirem sem conflito."""
    delta = {"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": req, "nome": req.title(),
             "conteudo": conteudo(f"O sistema DEVE tratar {req}.")}
    return contrato(cid, deltas=[delta], **extra)


class PainelRoadmapTest(NormasTeste):
    def montar(self):
        self.completar(com_requisito("base", "req-base"))
        self.criar(com_requisito("pronta", "req-pronta", dependencias=["base"]))
        self.criar(com_requisito("verificada", "req-verificada"))
        self.iniciar("verificada")
        self.concluir("verificada")
        mudancas.verificar(self.raiz, "verificada", self.revisao("verificada"), por="teste")
        self.criar(com_requisito("bloqueada", "req-bloqueada", dependencias=["verificada", "base"]))
        self.criar(com_requisito("nao-existe", "req-sumida"))
        self.criar(com_requisito("orfa", "req-orfa", dependencias=["nao-existe"]))
        shutil.rmtree(self.dados / "changes" / "nao-existe")  # dado importado ou pasta removida
        self.criar(com_requisito("cancelada", "req-cancelada"))
        mudancas.cancelar(self.raiz, "cancelada", "desistimos", por="teste")
        for cid, fase in (("base", {"id": "F2", "nome": "Operação"}), ("pronta", {"id": "F10"}),
                          ("verificada", {"id": "F2"}), ("bloqueada", {"id": "F10", "nome": "Piloto"})):
            servico.fase(self.raiz, self.p(id=cid, fase=fase))

    def changes(self, d):
        return {c["id"]: c for f in d["fases"] for c in f["changes"]}

    def test_c1_pronta_quando_dependencias_arquivadas(self):
        self.montar()
        c = self.changes(roadmap.painel(self.dados))["pronta"]
        self.assertEqual((c["pronta"], c["bloqueadaPor"], c["dependenciasAusentes"]), (True, [], []))

    def test_c2_bloqueada_por_dependencia_verificada_nao_arquivada(self):
        self.montar()
        cs = self.changes(roadmap.painel(self.dados))
        self.assertEqual((cs["bloqueada"]["pronta"], cs["bloqueada"]["bloqueadaPor"]), (False, ["verificada"]))
        self.assertFalse(cs["verificada"]["pronta"], "já iniciada não é 'pronta para começar'")
        self.assertFalse(cs["base"]["pronta"])
        self.assertEqual(cs["base"]["dependentes"], ["bloqueada", "pronta"])

    def test_c3_dependencia_inexistente(self):
        self.montar()
        c = self.changes(roadmap.painel(self.dados))["orfa"]
        self.assertEqual((c["pronta"], c["dependenciasAusentes"], c["bloqueadaPor"]), (False, ["nao-existe"], []))

    def test_c4_ordem_natural_das_fases_e_sem_fase_por_ultimo(self):
        self.montar()
        d = roadmap.painel(self.dados)
        self.assertEqual([(f["id"], f["nome"]) for f in d["fases"]],
                         [("F2", "Operação"), ("F10", "Piloto"), ("sem-fase", "Sem fase")])
        self.assertNotIn("cancelada", self.changes(d))
        self.assertIn("cancelada", self.changes(roadmap.painel(self.dados, incluir_canceladas=True)))
        self.assertEqual((d["totais"]["changes"], d["totais"]["prontas"]), (5, 1))

    def test_nao_le_o_grafo_nem_escreve(self):
        self.montar()
        (self.dados / "graph.json").unlink()
        antes = {p: p.read_bytes() for p in (self.dados / "changes").rglob("*") if p.is_file()}
        roadmap.painel(self.dados)
        depois = {p: p.read_bytes() for p in (self.dados / "changes").rglob("*") if p.is_file()}
        self.assertEqual(antes, depois)

    def test_projeto_sem_changes(self):
        d = roadmap.painel(self.dados)
        self.assertEqual((d["fases"], d["totais"]["changes"]), ([], 0))


class RotasRoadmapTest(NormasTeste):
    def setUp(self):
        super().setUp()
        shutil.copytree(RAIZ_REAL / "knowledge" / "viewer", self.tmp / "knowledge" / "viewer")
        self.criar(com_requisito("unica", "req-unica"))
        servico.fase(self.raiz, self.p(id="unica", fase={"id": "F1", "nome": "Core"}))
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.porta = s.getsockname()[1]
        self.proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--porta", str(self.porta)],
                                     env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.proc.stdout.readline()

    def tearDown(self):
        self.proc.terminate()
        self.proc.communicate(timeout=5)
        super().tearDown()

    def get(self, rota):
        with urllib.request.urlopen(f"http://127.0.0.1:{self.porta}{rota}", timeout=5) as r:
            return r.status, r.headers.get("Content-Type"), r.read().decode("utf-8")

    def test_roadmap_json_na_raiz_e_por_projeto_e_pagina_com_o_nome(self):
        _, tipo, corpo = self.get("/roadmap.json")
        self.assertIn("application/json", tipo)
        d = json.loads(corpo)
        self.assertEqual([(f["id"], [c["id"] for c in f["changes"]]) for f in d["fases"]], [("F1", ["unica"])])
        projeto = self.dados.name
        self.assertEqual(json.loads(self.get(f"/{projeto}/roadmap.json")[2])["fases"], d["fases"])
        _, tipo, html = self.get(f"/{projeto}/roadmap.html")
        self.assertIn("text/html", tipo)
        self.assertIn(f"<title>Roadmap — {projeto}</title>", html)


if __name__ == "__main__":
    unittest.main()
