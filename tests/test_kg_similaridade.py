"""Similaridade entre nós (detecção de quase duplicatas): métrica, tipos compatíveis, candidatos e pares."""

import sys
import unittest

from kg_apoio import RAIZ_REAL

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import similaridade as sim  # noqa: E402


def no(nid, titulo, resumo, apelidos=None, status="ativo", **extra):
    n = {"id": nid, "tipo": nid.split(":", 1)[0], "titulo": titulo, "resumo": resumo, "ciclo": {"status": status}}
    if apelidos:
        n["apelidos"] = apelidos
    n.update(extra)
    return n


POOL = no("conceito:pool-de-dominios", "Pool de domínios por tenant",
          "Cada tenant tem um pool de domínios com um ativo e reservas prontas para troca.")


class MetricaTest(unittest.TestCase):
    def test_tipos_compativeis(self):
        for a, b in (("conceito", "pesquisa"), ("pesquisa", "decisao"), ("decisao", "conceito"), ("servico", "servico"),
                     ("endpoint", "endpoint")):
            self.assertTrue(sim.compativeis(a, b), (a, b))
        for a, b in (("servico", "conceito"), ("endpoint", "tabela"), ("regra-negocio", "conceito")):
            self.assertFalse(sim.compativeis(a, b), (a, b))

    def test_identicos_e_incompativeis(self):
        self.assertEqual(sim.similaridade(POOL, dict(POOL, id="conceito:outro-slug-bem-diferente")), 1.0)
        servico = dict(POOL, id="servico:pool-de-dominios", tipo="servico")
        self.assertEqual(sim.similaridade(POOL, servico), 0.0)
        pesquisa = dict(POOL, id="pesquisa:pool-de-dominios-2", tipo="pesquisa")
        self.assertGreater(sim.similaridade(POOL, pesquisa), 0.9)

    def test_simetrica_e_limitada(self):
        b = no("conceito:pool-dominios-tenant", "Pool de domínios do tenant", "O tenant mantém vários domínios; um fica ativo.")
        self.assertEqual(sim.similaridade(POOL, b), sim.similaridade(b, POOL))
        self.assertTrue(0 <= sim.similaridade(POOL, b) <= 1)

    def test_pesos_por_campo(self):
        # mesmo nome (peso 3) pesa mais que o mesmo resumo (peso 1)
        mesmo_nome = no("conceito:x", "Pool de domínios por tenant", "Texto sem nada em comum algum.")
        mesmo_resumo = no("conceito:y", "Outra coisa qualquer", POOL["resumo"])
        self.assertGreater(sim.similaridade(POOL, mesmo_nome), sim.similaridade(POOL, mesmo_resumo))
        v = sim.vetor(POOL)
        self.assertEqual((v["pool"], v["tenant"], v["reserva"]), (4, 4, 1))  # nome 3 (+1 do resumo); resumo 1

    def test_apelidos_entram_no_nome(self):
        a = no("conceito:a", "Domain pool", "Lista de domínios.")
        b = no("conceito:b", "Pool de domínios", "Lista de domínios.", apelidos=["domain pool"])
        c = no("conceito:c", "Pool de domínios", "Lista de domínios.")
        self.assertGreater(sim.similaridade(a, b), sim.similaridade(a, c))

    def test_palavras_funcionais_e_numeros(self):
        a = no("conceito:a", "Pool de domínios", "Reserva do ativo.")
        b = no("conceito:b", "Pool dos domínios", "Reserva para o ativo.")
        self.assertEqual(sim.similaridade(a, b), 1.0)
        um = no("conceito:conceito-1", "Conceito 1", "r")
        dois = no("conceito:conceito-2", "Conceito 2", "r")
        self.assertLess(sim.similaridade(um, dois), sim.LIMIAR_RECUSA)

    def test_bonus_de_slug(self):
        a = no("conceito:fila-de-saque", "Fila de saque", "Saques aguardam aprovação manual.")
        perto = no("conceito:fila-de-saques", "Fila assíncrona", "Pagamentos aguardam aprovação manual.")
        longe = dict(perto, id="conceito:pagamentos-pendentes-manuais")
        self.assertAlmostEqual(sim.similaridade(a, perto) - sim.similaridade(a, longe), sim.BONUS_SLUG, places=2)
        self.assertTrue(sim.slugs_proximos("conceito:pool-dominio", "conceito:pool-dominios"))
        self.assertFalse(sim.slugs_proximos("conceito:pool-de-dominios", "conceito:pool-dominios-tenant"))
        self.assertEqual(sim.similaridade(POOL, dict(POOL, id="conceito:pool-de-dominio")), 1.0)  # limitado a 1


class CandidatosTest(unittest.TestCase):
    def grafo(self):
        return {"nos": [
            POOL,
            no("pesquisa:pool-de-dominios-velho", POOL["titulo"], POOL["resumo"], status="obsoleto"),
            no("decisao:pool-por-tenant", POOL["titulo"], POOL["resumo"]),
            no("servico:pool", POOL["titulo"], POOL["resumo"]),
            no("conceito:saque", "Saque exige KYC", "Um saque só sai com KYC aprovado."),
            no("conceito:pool-declarado", POOL["titulo"], POOL["resumo"], distintoDe=["conceito:novo"]),
        ]}

    def test_candidatos_filtram_obsoletos_tipos_distintos_e_ignorados(self):
        novo = dict(POOL, id="conceito:novo")
        ids = [c["id"] for c in sim.candidatos(self.grafo(), novo)]
        self.assertEqual(ids, ["conceito:pool-de-dominios", "decisao:pool-por-tenant"])
        ids = [c["id"] for c in sim.candidatos(self.grafo(), dict(novo, distintoDe=["decisao:pool-por-tenant"]),
                                               ignorar=["conceito:pool-de-dominios"])]
        self.assertEqual(ids, [])
        c = sim.candidatos(self.grafo(), novo)[0]
        self.assertEqual(set(c), {"id", "titulo", "tipo", "similaridade"})

    def test_candidatos_nao_incluem_o_proprio_no(self):
        self.assertNotIn("conceito:pool-de-dominios", [c["id"] for c in sim.candidatos(self.grafo(), POOL)])

    def test_pares_ordenados_sem_repetir(self):
        pares = sim.pares(self.grafo(), 0.6)
        chaves = [(p["a"]["id"], p["b"]["id"]) for p in pares]
        self.assertEqual(len(chaves), len(set(chaves)))
        self.assertTrue(all(a < b for a, b in chaves))
        self.assertEqual([p["similaridade"] for p in pares], sorted((p["similaridade"] for p in pares), reverse=True))
        self.assertIn(("conceito:pool-de-dominios", "decisao:pool-por-tenant"), chaves)
        self.assertNotIn(("conceito:pool-de-dominios", "servico:pool"), chaves)
        self.assertFalse(any("conceito:saque" in k for k in chaves))
        self.assertEqual(sim.pares(self.grafo(), 1.01), [])


if __name__ == "__main__":
    unittest.main()
