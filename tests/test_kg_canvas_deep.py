import copy
import json

from kg_apoio import RAIZ_REAL, WorkspaceTeste

DEEP = RAIZ_REAL / "tests" / "fixtures" / "canvas" / "deep"


def carregar(nome):
    return json.loads((DEEP / f"{nome}.json").read_text(encoding="utf-8"))


class DeepTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self.criar_base()
        # o grafo do teste usa ids próprios; adapta a fixture
        for no in ("regra-negocio:saque-exige-kyc",):
            self.kg("adicionar-no", "--tipo", "regra-negocio", "--id", no, "--titulo", "Saque exige KYC", "--resumo", "r", "--fonte", "conversa:x",
                    "--distinto-de", "regra-negocio:saque-exige-kyc-aprovado",
                    "--nota", "a base do fluxo deep é outra regra que a da fixture da busca")

    def enviar(self, nome, doc, *args, esperar=0):
        p = self.tmp / f"{nome}.json"
        p.write_text(json.dumps(doc, ensure_ascii=False), encoding="utf-8")
        r = self.kg(*args, "--de-json", str(p), "--json", esperar=esperar)
        return json.loads(r.stdout if esperar == 0 else r.stderr)

    def criar(self, cid, doc, esperar=0):
        return self.enviar(cid, doc, "canvas", "criar", "--id", cid, esperar=esperar)

    def montar(self, paginas=(1, 2, 3)):
        self.criar("deep-indice", carregar("indice"))
        for n in paginas:
            self.criar(f"deep-n{n}", carregar(f"n{n}"))

    def revisar(self, revisao, esperar=0, mutar=None):
        dd = copy.deepcopy(self.kg_json("canvas", "mostrar", "deep-indice")["documentacao"])
        dd["estado"] = "revisado"
        if mutar:
            mutar(dd)
        return self.enviar("p", {"documentacao": dd}, "canvas", "atualizar", "deep-indice", "--revisao", str(revisao), esperar=esperar)

    def test_fontes_com_hash_e_nasce_rascunho(self):
        r = self.criar("deep-indice", carregar("indice"))
        fontes = r["canvas"]["documentacao"]["fontes"]
        self.assertTrue(fontes[0]["fonte"]["hash"].startswith("sha256:"))
        self.assertEqual(fontes[1]["fonte"]["tipo"], "conversa")
        d = carregar("indice")
        d["documentacao"]["estado"] = "revisado"
        e = self.criar("outro-indice", d, esperar=1)
        self.assertEqual(e["codigo"], "DEEP_REVISAO_INCOMPLETA")

    def test_validacoes(self):
        casos = [
            (lambda dd: dd["etapas"].pop(), "DSL_ESQUEMA_INVALIDO", "documentacao.etapas"),
            (lambda dd: dd["alegacoes"][1].pop("nos"), "DSL_ESQUEMA_INVALIDO", "documentacao.alegacoes[1]"),
            (lambda dd: dd["alegacoes"][2].update(base=[], justificativa=None) or dd["alegacoes"][2].pop("justificativa"),
             "DSL_ESQUEMA_INVALIDO", "documentacao.alegacoes[2]"),
            (lambda dd: dd["alegacoes"][3].pop("lacuna"), "DSL_ESQUEMA_INVALIDO", "documentacao.alegacoes[3]"),
            (lambda dd: dd["alegacoes"][0].update(nos=["servico:nao-existe"]), "DSL_REFERENCIA_INVALIDA", "documentacao.alegacoes[0].nos[0]"),
            (lambda dd: dd["paginas"][0].update(capitulo="x"), "DSL_REFERENCIA_INVALIDA", "documentacao.paginas[0].capitulo"),
            (lambda dd: dd["ligacoes"][0]["para"].update(pagina="n9"), "DSL_REFERENCIA_INVALIDA", "documentacao.ligacoes[0].para.pagina"),
            (lambda dd: dd["cobertura"][0].update(pergunta="q-x"), "DSL_REFERENCIA_INVALIDA", "documentacao.cobertura[0].pergunta"),
            (lambda dd: dd["paginas"][1].update(canvas="deep-n1"), "DSL_ID_DUPLICADO", "documentacao.paginas[1].canvas"),
        ]
        for mutar, codigo, caminho in casos:
            with self.subTest(caminho):
                d = carregar("indice")
                mutar(d["documentacao"])
                e = self.criar("idx", d, esperar=1)
                self.assertEqual((e["codigo"], e["caminho"]), (codigo, caminho), e)

    def test_pagina_orfa_e_fora_do_plano(self):
        e = self.criar("deep-n1", carregar("n1"), esperar=1)
        self.assertEqual((e["codigo"], e["caminho"]), ("DSL_REFERENCIA_INVALIDA", "documentacao.indice"))
        self.criar("deep-indice", carregar("indice"))
        p = carregar("n1")
        p["documentacao"]["pagina"] = "n9"
        e = self.criar("deep-n9", p, esperar=1)
        self.assertEqual(e["caminho"], "documentacao.pagina")

    def test_revisao_incompleta_lista_o_que_falta(self):
        self.montar(paginas=(1, 2))
        e = self.revisar(1, esperar=1, mutar=lambda dd: dd["revisao"]["verificacoes"][3].update(estado="nao-executada"))
        self.assertEqual(e["codigo"], "DEEP_REVISAO_INCOMPLETA")
        self.assertIn("verificação navegador não executada", e["mensagem"])
        self.assertIn("página n3 não existe", e["mensagem"])
        self.assertIn("nenhuma página N3", e["mensagem"])
        idx = self.kg_json("canvas", "mostrar", "deep-indice")
        self.assertEqual((idx["revisao"], idx["documentacao"]["estado"]), (1, "rascunho"))
        rel = self.kg_json("canvas", "deep", "deep-indice")
        self.assertEqual(rel["faltando"], ["n3"])
        self.assertFalse(rel["podeRevisar"])
        self.assertIn("falta para revisar", self.kg("canvas", "deep", "deep-indice").stdout)

    def test_revisao_e_estado_efetivo(self):
        self.montar()
        e = self.revisar(1, esperar=1, mutar=lambda dd: dd["revisao"]["achados"].append(
            {"id": "b1", "severidade": "bloqueante", "motivo": "erro no N2", "estado": "aberto"}))
        self.assertIn("achado bloqueante aberto: b1", e["mensagem"])
        r = self.revisar(1)
        reg = r["canvas"]["documentacao"]["registro"]
        self.assertEqual(reg["revisaoIndice"], 2)
        self.assertEqual(reg["paginas"], {"deep-n1": 1, "deep-n2": 1, "deep-n3": 1})
        estado = lambda: {x["id"]: x.get("estadoDeep") for x in self.kg_json("canvas", "listar")}["deep-indice"]  # noqa: E731
        self.assertEqual(estado(), "revisado")
        self.assertEqual(self.kg_json("canvas", "deep", "deep-indice")["estadoEfetivo"], "revisado")
        # registro forjado pelo agente é ignorado: reenviar como revisado refaz a revisão
        dd = copy.deepcopy(r["canvas"]["documentacao"])
        dd["registro"]["revisaoIndice"] = 99
        r2 = self.enviar("p", {"documentacao": dd}, "canvas", "atualizar", "deep-indice", "--revisao", "2")
        self.assertEqual(r2["canvas"]["documentacao"]["registro"]["revisaoIndice"], 3)
        self.assertEqual(estado(), "revisado")
        # índice muda depois da revisão
        self.enviar("p", {"descricao": "nova"}, "canvas", "atualizar", "deep-indice", "--revisao", "3")
        self.assertEqual(estado(), "revisao-desatualizada", "índice mudou depois da revisão")
        self.revisar(4)
        self.assertEqual(estado(), "revisado")
        # página editada depois da revisão
        self.enviar("p", {"descricao": "mudou"}, "canvas", "atualizar", "deep-n2", "--revisao", "1")
        self.assertEqual(estado(), "revisao-desatualizada")
        self.assertIn("REVISÃO DESATUALIZADA", self.kg("canvas", "deep", "deep-indice").stdout)
        # voltar a rascunho limpa o registro
        dd = self.kg_json("canvas", "mostrar", "deep-indice")["documentacao"]
        dd["estado"] = "rascunho"
        r3 = self.enviar("p", {"documentacao": dd}, "canvas", "atualizar", "deep-indice", "--revisao", "5")
        self.assertNotIn("registro", r3["canvas"]["documentacao"])
        self.assertEqual(estado(), "rascunho")

    def test_deep_em_pagina_explica(self):
        self.montar(paginas=(1,))
        r = self.kg("canvas", "deep", "deep-n1", "--json", esperar=1)
        e = json.loads(r.stderr)
        self.assertEqual(e["codigo"], "DEEP_NAO_E_INDICE")
        self.assertIn("deep-indice", e["dica"])
        resumo = {x["id"]: x for x in self.kg_json("canvas", "listar")}
        self.assertEqual((resumo["deep-n1"]["papelDeep"], resumo["deep-n1"]["nivelDeep"]), ("pagina", 1))
