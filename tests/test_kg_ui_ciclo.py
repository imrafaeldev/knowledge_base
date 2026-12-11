"""Ciclo opcional de UI: detecção, acionamento, reprovação, reauditoria, aprovação e falhas."""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))

from kglib import ErroKG, ui_ciclo


def relatorio(veredito, telas=(), achados=(), motivo="", resumo="r"):
    return {"veredito": veredito, "screenshots": list(telas),
            "achados": list(achados), "resumo": resumo, "motivo": motivo}


def tela(viewport="desktop 1440"):
    return {"arquivo": f"/tmp/{viewport.replace(' ', '-')}.png", "viewport": viewport}


def achado(sev="media"):
    return {"severidade": sev, "localizacao": "cabecalho",
            "evidencia": "logo desalinhada no screenshot", "correcao": "centralizar logo"}


class Deteccao(unittest.TestCase):
    def test_texto_visual(self):
        self.assertTrue(ui_ciclo.e_visual("ajustar layout do cabeçalho no mobile"))
        self.assertTrue(ui_ciclo.e_visual("fix CSS overflow on homepage"))
        self.assertTrue(ui_ciclo.e_visual("mudar cor do botão"))

    def test_arquivo_visual(self):
        self.assertTrue(ui_ciclo.e_visual("atualizar app", ["knowledge/viewer/app.css"]))
        self.assertTrue(ui_ciclo.e_visual("refatorar", ["viewer/Tela.tsx"]))

    def test_backend_isento(self):
        self.assertFalse(ui_ciclo.e_visual("otimizar query de migração do ledger"))
        self.assertFalse(ui_ciclo.e_visual("criar rollback da migration", ["db/migrate.sql"]))
        self.assertFalse(ui_ciclo.e_visual(""))

    def test_sinais_moveis_e_corte(self):
        self.assertTrue(ui_ciclo.e_visual("fileira corta chips no movel sem affordance de rolagem"))
        self.assertTrue(ui_ciclo.e_visual("texto cortado no cabeçalho"))

class Ciclo(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kg-ui-")
        os.environ["KG_UI_DIR"] = self.tmp

    def tearDown(self):
        os.environ.pop("KG_UI_DIR", None)

    def abrir(self, tarefa="arrumar-layout-menu", **kw):
        return ui_ciclo.abrir(tarefa, "alinhar menu no mobile", **kw)

    def test_abrir_recusa_tarefa_nao_visual(self):
        with self.assertRaises(ErroKG):
            ui_ciclo.abrir("otimizar-query-ledger", "acelerar query")

    def test_abrir_aceita_por_arquivo_visual(self):
        e = ui_ciclo.abrir("troca-x", "troca interna", arquivos=["knowledge/viewer/canvas.css"])
        self.assertEqual(e["status"], "em-implementacao")

    def test_fechar_bloqueado_sem_auditoria(self):
        self.abrir()
        ok, motivo = ui_ciclo.pode_fechar("arrumar-layout-menu")
        self.assertFalse(ok)
        self.assertIn("Muse", motivo)

    def test_reprovacao_correcao_reauditoria_aprovacao(self):
        self.abrir()
        e = ui_ciclo.registrar_auditoria("arrumar-layout-menu",
                                         relatorio("reprovado", [tela()], [achado()]))
        self.assertEqual((e["status"], e["ciclo"]), ("em-correcao", 2))
        ok, _ = ui_ciclo.pode_fechar("arrumar-layout-menu")
        self.assertFalse(ok)  # corrigiu mas ainda sem reauditoria aprovada
        e = ui_ciclo.registrar_auditoria("arrumar-layout-menu",
                                         relatorio("aprovado", [tela(), tela("mobile 390")], []))
        self.assertEqual(e["status"], "aprovado")
        ui_ciclo.registrar_testes("arrumar-layout-menu", True)
        ok, _ = ui_ciclo.pode_fechar("arrumar-layout-menu")
        self.assertTrue(ok)

    def test_fechar_exige_testes_ok(self):
        self.abrir()
        ui_ciclo.registrar_auditoria("arrumar-layout-menu", relatorio("aprovado", [tela()], []))
        ok, motivo = ui_ciclo.pode_fechar("arrumar-layout-menu")
        self.assertFalse(ok)
        self.assertIn("testes", motivo)

    def test_aprovacao_sem_screenshot_e_invalida(self):
        self.abrir()
        with self.assertRaises(ErroKG):
            ui_ciclo.registrar_auditoria("arrumar-layout-menu", relatorio("aprovado"))

    def test_aprovacao_com_achado_grave_e_invalida(self):
        self.abrir()
        with self.assertRaises(ErroKG):
            ui_ciclo.registrar_auditoria("arrumar-layout-menu",
                                         relatorio("aprovado", [tela()], [achado("alta")]))

    def test_bloqueada_nunca_aprova_e_exige_motivo(self):
        self.abrir()
        with self.assertRaises(ErroKG):
            ui_ciclo.registrar_auditoria("arrumar-layout-menu", relatorio("bloqueado", [tela()], []))
        e = ui_ciclo.registrar_auditoria("arrumar-layout-menu",
                                         relatorio("bloqueado", [], [], motivo="chrome sem GPU no CI"))
        self.assertEqual(e["status"], "bloqueado")
        ok, _ = ui_ciclo.pode_fechar("arrumar-layout-menu")
        self.assertFalse(ok)

    def test_limite_de_ciclos_vira_pendente_sem_aprovar(self):
        self.abrir(max_ciclos=2)
        ui_ciclo.registrar_auditoria("arrumar-layout-menu", relatorio("reprovado", [tela()], [achado()]))
        e = ui_ciclo.registrar_auditoria("arrumar-layout-menu", relatorio("reprovado", [tela()], [achado()]))
        self.assertEqual(e["status"], "pendente")
        ok, _ = ui_ciclo.pode_fechar("arrumar-layout-menu")
        self.assertFalse(ok)

    def test_limite_configuravel(self):
        e = self.abrir(max_ciclos=1)
        self.assertEqual(e["max_ciclos"], 1)

    def test_resumo_para_kg(self):
        self.abrir()
        ui_ciclo.registrar_auditoria("arrumar-layout-menu", relatorio("reprovado", [tela()], [achado()]))
        res = ui_ciclo.resumo_para_kg("arrumar-layout-menu")
        self.assertEqual(res["status"], "em-correcao")
        self.assertTrue(res["problemas"] and res["correcoes"])


if __name__ == "__main__":
    unittest.main()
