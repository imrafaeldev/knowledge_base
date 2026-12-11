import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from kglib import ciclo, inicio  # noqa: E402

AGORA = ciclo.parse_data("2026-11-30T12:00:00Z")


def ev(em, operacao, id_, natureza="no", por="opencode", tarefa=None):
    e = {"em": em, "operacao": operacao, "id": id_, "natureza": natureza, "por": por}
    if tarefa:
        e["tarefa"] = tarefa
    return e


class PainelTest(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        nos = [{"id": "servico:a", "titulo": "Serviço A", "dominio": "carteira"},
               {"id": "conceito:b", "titulo": "Conceito B", "dominio": "plataforma"}]
        arestas = [{"id": "servico:a|chama|conceito:b", "origem": "servico:a", "destino": "conceito:b", "tipo": "chama"}]
        (self.dir / "graph.json").write_text(json.dumps({"nos": nos, "arestas": arestas}), encoding="utf-8")
        (self.dir / "canvas").mkdir()
        (self.dir / "canvas" / "visao.json").write_text(json.dumps({"titulo": "Visão geral", "nos": ["servico:a"]}),
                                                        encoding="utf-8")
        eventos = [
            ev("2026-10-31T10:00:00Z", "criar", "servico:a"),                       # fora da janela de 14 dias
            ev("2026-11-20T09:00:00Z", "criar", "conceito:b"),                      # semana anterior
            ev("2026-11-21T09:00:00Z", "atualizar", "conceito:b"),                  # semana anterior
            ev("2026-11-28T09:00:00Z", "criar", "conceito:sumiu", tarefa="t-1"),    # removido depois
            ev("2026-11-29T09:00:00Z", "ligar", "servico:a|chama|conceito:b", "aresta", por="claude", tarefa="t-1"),
            ev("2026-11-30T08:00:00Z", "atualizar", "servico:a"),
            ev("2026-11-30T08:00:00Z", "manutencao", "servico:a"),
            ev("2026-11-30T09:00:00Z", "criar", "visao", "canvas"),
            ev("2026-11-30T13:00:00Z", "criar", "conceito:futuro"),                  # depois de agora
        ]
        (self.dir / "diario").mkdir()
        for mes in ("2026-10", "2026-11"):
            linhas = [json.dumps(e) for e in eventos if e["em"].startswith(mes)]
            (self.dir / "diario" / f"{mes}.jsonl").write_text("\n".join(linhas) + "\n", encoding="utf-8")
        self.p = inicio.painel(self.dir, agora=AGORA)

    def tearDown(self):
        shutil.rmtree(self.dir)

    def test_dias_da_janela_com_zeros(self):
        dias = self.p["porDia"]
        self.assertEqual([d["dia"] for d in (dias[0], dias[-1])], ["2026-11-17", "2026-11-30"])
        self.assertEqual(len(dias), 14)
        por_dia = {d["dia"]: d["eventos"] for d in dias}
        self.assertEqual(por_dia["2026-11-25"], 0)
        self.assertEqual(por_dia["2026-11-30"], 3)
        self.assertEqual(dias[-1]["porNatureza"], {"no": 2, "aresta": 0, "canvas": 1})

    def test_semana_contra_a_anterior(self):
        self.assertEqual(self.p["semana"], {"eventos": 5, "anterior": 2, "itens": 4, "criados": 2, "agentes": 2})
        self.assertEqual(self.p["porAgente"], [{"nome": "opencode", "eventos": 4}, {"nome": "claude", "eventos": 1}])
        self.assertEqual(self.p["porTarefa"], [{"nome": "t-1", "eventos": 2}])
        self.assertEqual(self.p["porDominio"][0], {"nome": "carteira", "eventos": 4})

    def test_recentes_com_titulo_e_link(self):
        r = {i["id"]: i for i in self.p["recentes"]}
        self.assertEqual(self.p["recentes"][0]["id"], "visao")
        self.assertEqual(r["visao"]["titulo"], "Visão geral")
        self.assertEqual(r["visao"]["link"], "index.html#c=visao")
        self.assertEqual(r["servico:a"]["operacoes"], ["atualizar", "manutencao"])
        self.assertEqual(r["servico:a"]["link"], "index.html#sel=servico%3Aa")
        aresta = r["servico:a|chama|conceito:b"]
        self.assertEqual((aresta["titulo"], aresta["tipo"]), ("Serviço A → chama → Conceito B", "chama"))
        self.assertTrue(r["conceito:sumiu"]["removido"])
        self.assertIsNone(r["conceito:sumiu"]["link"])
        self.assertNotIn("conceito:futuro", r)
        self.assertEqual(self.p["totais"], {"nos": 2, "arestas": 1, "canvases": 1})


if __name__ == "__main__":
    unittest.main()
