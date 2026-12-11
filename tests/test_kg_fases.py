"""Inferência de fase das Changes existentes (Change roadmap-por-fase, changes#inferencia-de-fase-das-changes-existentes)."""

import unittest

from normas_apoio import NormasTeste, contrato

from kglib.normas import fases, servico


class InferirFasesTest(NormasTeste):
    def montar(self):
        self.criar(contrato("com-fase", motivacao="Backlog (F2 Operação universal). Base: CORE §4."))
        self.criar(contrato("sem-mencao", motivacao="Rebaseline da governança."))
        self.criar(contrato("achado", motivacao="Cleanup explícito de containers (F04) pendente."))
        self.criar(contrato("duas-fases", motivacao="Implementação (F2 Operação) e validação (F5 Qualidade)."))
        self.criar(contrato("ja-definida", motivacao="Backlog (F3 AI Engine)."))
        servico.fase(self.raiz, self.p(id="ja-definida", fase={"id": "F1"}))

    def test_c1_simulacao_relata_e_nao_grava(self):
        self.montar()
        antes = {cid: self.estado(cid) for cid in ("com-fase", "sem-mencao")}
        r = fases.inferir(self.raiz)
        self.assertTrue(r["simulado"])
        self.assertEqual(r["inferidas"], [{"id": "com-fase", "fase": {"id": "F2", "nome": "Operação universal"}}])
        self.assertEqual({cid: self.estado(cid) for cid in antes}, antes)

    def test_c2_sem_mencao_fica_sem_fase(self):
        self.montar()
        r = fases.inferir(self.raiz, aplicar=True, por="teste")
        sem = {x["id"]: x["motivo"] for x in r["semFase"]}
        self.assertEqual(set(sem), {"sem-mencao", "achado", "duas-fases"})
        self.assertIn("mais de uma fase", sem["duas-fases"])
        for cid in sem:
            self.assertNotIn("fase", self.estado(cid))
        self.assertEqual(self.estado("com-fase")["fase"], {"id": "F2", "nome": "Operação universal"})
        self.assertFalse(r["simulado"])

    def test_c3_nao_sobrescreve_e_relata_divergencia(self):
        self.montar()
        r = fases.inferir(self.raiz, aplicar=True, por="teste")
        self.assertEqual(r["mantidas"], [{"id": "ja-definida", "fase": {"id": "F1"},
                                          "inferida": {"id": "F3", "nome": "AI Engine"}}])
        self.assertEqual(self.estado("ja-definida")["fase"], {"id": "F1"})

    def test_pela_manutencao(self):
        from kglib import servico as servico_grafo
        self.montar()
        r = servico_grafo.manutencao(self.raiz, {}, {"inferir_fases": True})
        self.assertTrue(r["simulado"])
        self.assertNotIn("fase", self.estado("com-fase"))


if __name__ == "__main__":
    unittest.main()
