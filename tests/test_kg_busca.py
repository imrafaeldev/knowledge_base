import json
from pathlib import Path

from kg_apoio import WorkspaceTeste

FIXTURE = Path(__file__).resolve().parent / "fixtures" / "kg_busca.json"


class BuscaFixtureTest(WorkspaceTeste):
    """A mesma fixture é usada pelo teste do visualizador (paridade CLI × JS)."""

    def setUp(self):
        super().setUp()
        self.fx = json.loads(FIXTURE.read_text(encoding="utf-8"))
        (self.dados / "graph.json").write_text(json.dumps(self.fx["grafo"]), encoding="utf-8")

    def test_consultas_da_fixture(self):
        """Motor Python × valores esperados (ids, ordem, pontuação, trechos, seções, ausentes)."""
        from kglib import busca, ciclo

        agora = ciclo.parse_data(self.fx["agora"])
        for q in self.fx["consultas"]:
            with self.subTest(termos=q["termos"], filtros=q.get("filtros")):
                r = busca.buscar_tudo(self.fx["grafo"], q["termos"], canvases=self.fx["canvases"],
                                      sinonimos=self.fx["sinonimos"], agora=agora, **q.get("filtros", {}))
                rs = r["resultados"]
                self.assertEqual([x["id"] for x in rs], q["esperado"])
                self.assertEqual([x["pontuacao"] for x in rs], q["pontuacoes"])
                self.assertEqual([x["trecho"] for x in rs], q["trechos"])
                self.assertEqual([[[s["id"], s["trecho"]] for s in x["secoes"]] if x["natureza"] == "canvas" else None
                                  for x in rs], q["secoes"])
                self.assertEqual((r["termosAusentes"], r["parcial"], r["total"]),
                                 (q["termosAusentes"], q["parcial"], q["total"]))

    def test_cli_usa_o_mesmo_motor(self):
        """Pela CLI (só nós, sem canvases nem sinônimos no workspace): mesma ordem do motor sobre esse corpus."""
        from kglib import busca, ciclo

        mapa = {"tipos": "--tipo", "tags": "--tag", "repos": "--repo", "status": "--status", "dominios": "--dominio",
                "natureza": "--natureza"}
        agora = ciclo.parse_data(self.fx["agora"])
        for q in self.fx["consultas"]:
            args = ["buscar", *q["termos"].split()]
            for chave, valor in q.get("filtros", {}).items():
                if chave == "incluir_obsoletos":
                    args.append("--incluir-obsoletos")
                elif chave == "natureza":
                    for v in valor:
                        args += ["--natureza", v]
                else:
                    args += [mapa[chave], ",".join(valor)]
            with self.subTest(q["termos"]):
                cli = self.kg_json(*args, agora=self.fx["agora"])
                motor = busca.buscar_tudo(self.fx["grafo"], q["termos"], agora=agora, **q.get("filtros", {}))
                self.assertEqual(cli, motor)

    def test_saida_json_para_agentes(self):
        r = self.kg_json("buscar", "saque", "kyc", agora=self.fx["agora"])["resultados"][0]
        self.assertEqual(set(r) >= {"id", "tipo", "titulo", "resumo", "status", "vencido", "natureza", "trecho", "link"}, True)
        self.assertEqual(r["id"], "regra-negocio:saque-exige-kyc-aprovado")
        self.assertTrue(r["vencido"])

    def test_fixture_e_grafo_valido(self):
        self.assertEqual(self.kg_json("validar")["erros"], [])


class VizinhosTest(BuscaFixtureTest):
    def test_vizinhos_de_um_servico(self):
        v = self.kg_json("vizinhos", "servico:enginex-wallet", agora=self.fx["agora"])
        ids = [x["no"]["id"] for x in v]
        self.assertEqual(ids, ["regra-negocio:saque-exige-kyc-aprovado", "servico:enginex-payment",
                               "evento:wallet-debited", "conceito:operacao-de-credito"])
        self.assertEqual(v[0]["aresta"]["descricao"], "O wallet valida o KYC antes de debitar.")
        self.assertEqual(v[1]["aresta"]["direcao"], "entrada")

    def test_profundidade_e_filtros(self):
        v = self.kg_json("vizinhos", "servico:enginex-payment", "--profundidade", "2")
        self.assertIn("evento:wallet-debited", [x["no"]["id"] for x in v if x["profundidade"] == 2])
        v = self.kg_json("vizinhos", "servico:enginex-wallet", "--relacao", "publica")
        self.assertEqual([x["no"]["id"] for x in v], ["evento:wallet-debited"])
        v = self.kg_json("vizinhos", "servico:enginex-wallet", "--proximidade-min", "0.75")
        self.assertEqual(len(v), 2)
        self.assertNotIn("endpoint:post-wallet-withdraw-v1",
                         [x["no"]["id"] for x in self.kg_json("vizinhos", "servico:enginex-wallet")])

    def test_profundidade_invalida(self):
        r = self.kg("vizinhos", "servico:enginex-wallet", "--profundidade", "4", esperar=1)
        self.assertIn("entre 1 e 3", r.stderr)

    def test_mostrar(self):
        d = self.kg_json("mostrar", "servico:enginex-wallet")
        self.assertEqual(len(d["relacoes"]), 5)
        self.assertIn("aplica-regra", self.kg("mostrar", "servico:enginex-wallet").stdout)


class SemearTest(WorkspaceTeste):
    def test_semear_idempotente(self):
        r = self.kg_json("semear")
        self.assertEqual(sorted(r["criados"]), ["conceito:plataforma-enginex", "conceito:servicos-referencia",
                                                "servico:enginex-wallet"])
        antes = self.bytes_grafo()
        r = self.kg_json("semear", agora="2026-02-01T00:00:00Z")
        self.assertEqual(r["criados"], [])
        self.assertEqual(antes, self.bytes_grafo())
        self.assertEqual(self.no("conceito:servicos-referencia")["titulo"], "Serviços — Referência")
        self.assertEqual(self.no("servico:enginex-wallet")["resumo"], "Ledger financeiro da plataforma.")
        d = self.kg_json("validar")
        # semear não classifica domínio: o único aviso esperado é o de serviço sem domínio
        self.assertEqual(d["erros"], [])
        self.assertEqual([a for a in d["avisos"] if not a.startswith("serviço sem domínio")], [])


class ConsolidadosForaDoCaminhoTest(WorkspaceTeste):
    """Nós absorvidos por uma síntese de tarefa (`consolidadoEm`) ficam fora da busca e da vizinhança padrão."""

    SINTESE = "decisao:fila-de-saques-adotada"
    ABSORVIDO = "pesquisa:medicao-da-fila-de-saques"

    def setUp(self):
        super().setUp()
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "pesquisa", "--titulo", "Medição da fila de saques",
                "--resumo", "A fila de saques acumula reservas quando o KYC demora.", "--fonte", "conversa:medicao",
                "--tarefa", "ie-582")
        self.kg("ligar", self.ABSORVIDO, "relacionado-a", "servico:enginex-wallet", "--descricao", "Medido na fila do wallet.")
        pedido = {"sinteses": [{"tipo": "decisao", "titulo": "Fila de saques adotada",
                                "resumo": "A fila de saques reserva o valor enquanto o KYC é confirmado."}],
                  "absorver": [self.ABSORVIDO]}
        self.kg("tarefa", "encerrar", "ie-582", "--de-json", "-", entrada=json.dumps(pedido))

    def ids(self, *args):
        return [r["id"] for r in self.kg_json("buscar", "fila", "saques", "--tipo", "pesquisa,decisao", *args)["resultados"]]

    def test_busca_depois_da_consolidacao(self):
        self.assertEqual(self.ids(), [self.SINTESE])
        self.assertEqual(set(self.ids("--incluir-obsoletos")), {self.SINTESE, self.ABSORVIDO})
        self.assertEqual(set(self.ids("--status", "obsoleto")), {self.ABSORVIDO})

    def test_vizinhanca_padrao(self):
        vizinhos = [v["no"]["id"] for v in self.kg_json("vizinhos", "servico:enginex-wallet")]
        self.assertIn(self.SINTESE, vizinhos)
        self.assertNotIn(self.ABSORVIDO, vizinhos)
        com = [v["no"]["id"] for v in self.kg_json("vizinhos", "servico:enginex-wallet", "--incluir-obsoletos")]
        self.assertIn(self.ABSORVIDO, com)

    def test_consolidado_fora_mesmo_sem_status_obsoleto(self):
        """`consolidadoEm` basta (ex.: absorvido revalidado depois): busca, vizinhança e pendentes o ignoram."""
        from kglib import busca, ciclo

        g = self.grafo()
        no = next(n for n in g["nos"] if n["id"] == self.ABSORVIDO)
        no["ciclo"]["status"] = "ativo"
        for a in g["arestas"]:
            a["ciclo"]["status"] = "ativo"
        agora = ciclo.parse_data("2027-01-01T00:00:00Z")  # tudo vencido: entraria em pendentes
        self.assertTrue(busca.fora_do_caminho(no))
        self.assertNotIn(self.ABSORVIDO, [r["id"] for r in busca.buscar(g, "fila saques", agora=agora)])
        self.assertIn(self.ABSORVIDO, [r["id"] for r in busca.buscar(g, "fila saques", agora=agora, incluir_obsoletos=True)])
        self.assertNotIn(self.ABSORVIDO, [v["no"]["id"] for v in busca.vizinhos(g, "servico:enginex-wallet", agora=agora)])
        self.assertNotIn(self.ABSORVIDO, [p["id"] for p in busca.pendentes(g, agora=agora)])

    def test_mostrar_indica_a_sintese(self):
        d = self.kg_json("mostrar", self.ABSORVIDO)
        self.assertEqual(d["redirecionaPara"]["id"], self.SINTESE)
        self.assertEqual(d["statusEfetivo"], "obsoleto")
