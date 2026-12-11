import json

from kg_apoio import RAIZ_REAL, WorkspaceTeste
import sys

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import relacoes  # noqa: E402


def grafo_de(*tipos):
    return {"nos": [{"id": f"{t}:n{i}", "tipo": t} for i, t in enumerate(tipos)], "arestas": []}


def sugerir(tipos, descricao, **kw):
    return relacoes.sugerir(grafo_de(*tipos), f"{tipos[0]}:n0", f"{tipos[1]}:n1", descricao, **kw)


class SugeridorTest(WorkspaceTeste):
    def test_servico_para_tabela_grava(self):
        s = sugerir(("servico", "tabela"), "o serviço grava o saldo após cada lançamento")
        self.assertEqual(s[0]["tipo"], "persiste-em")
        self.assertGreaterEqual(s[0]["confianca"], 0.6)

    def test_servico_para_evento_publica_ou_consome(self):
        self.assertEqual(sugerir(("servico", "evento"), "publica o evento de pagamento confirmado")[0]["tipo"], "publica")
        self.assertEqual(sugerir(("servico", "evento"), "consome os eventos de saque aprovado")[0]["tipo"], "consome")
        sem_verbo = sugerir(("servico", "evento"), "evento do domínio de pagamentos")
        self.assertIsNone(relacoes.forte(sem_verbo), "só o par de tipos não basta")

    def test_regra_negocio_e_decisao(self):
        r = sugerir(("servico", "regra-negocio"), "valida o KYC antes de debitar")
        self.assertEqual((r[0]["tipo"], relacoes.forte(r) is not None), ("aplica-regra", True))
        d = sugerir(("servico", "decisao"), "segue a decisão de usar Kafka")
        self.assertEqual(d[0]["tipo"], "decidido-por")

    def test_direcao_voz_passiva(self):
        # evento → servico "é publicado por": o sentido correto é servico publica evento
        s = sugerir(("evento", "servico"), "o evento é publicado por este serviço")
        self.assertEqual((s[0]["tipo"], s[0].get("inverter")), ("publica", True))
        # servico → evento com a mesma frase já está no sentido certo
        s = sugerir(("servico", "evento"), "o evento é publicado por este serviço")
        self.assertEqual((s[0]["tipo"], s[0].get("inverter")), ("publica", None))

    def test_frequencia_do_grafo_e_limites(self):
        def com_apoio(n):
            g = grafo_de("servico", "conceito")
            ciclo = {"status": "ativo"}
            for i in range(n):
                g["nos"].append({"id": f"conceito:x{i}", "tipo": "conceito"})
                g["arestas"].append({"id": f"servico:n0|implementa|conceito:x{i}", "origem": "servico:n0",
                                     "destino": f"conceito:x{i}", "tipo": "implementa", "ciclo": ciclo})
            return g
        sem = relacoes.sugerir(com_apoio(0), "servico:n0", "conceito:n1", "ligação qualquer")
        com = relacoes.sugerir(com_apoio(3), "servico:n0", "conceito:n1", "ligação qualquer")
        self.assertGreater(com[0]["confianca"], sem[0]["confianca"], "a frequência pesa")
        self.assertIsNone(relacoes.forte(com), "mas sem verbo nunca passa do limiar")
        self.assertLessEqual(len(sugerir(("servico", "evento"), "publica e consome")), 3)
        self.assertNotIn("relacionado-a", [x["tipo"] for x in com])
        self.assertEqual(relacoes.sugerir(com_apoio(0), "servico:n0", "inexistente:x", "x"), [])

    def test_verbo_explicito_vence_o_par_de_tipos(self):
        # "chama o endpoint": expoe só pelo par de tipos fica fraco; chama tem verbo
        s = sugerir(("servico", "endpoint"), "chama o endpoint de saque")
        self.assertEqual(s[0]["tipo"], "chama")
        self.assertIsNone(relacoes.forte(sugerir(("servico", "tabela"), "lê a tabela de saldos")))

    def test_voz_passiva_com_pelo_e_pela(self):
        for frase in ("é chamado pelo gateway", "é chamada pela fila", "chamados pelos jobs", "chamadas pelas rotinas"):
            s = sugerir(("servico", "servico"), frase)
            self.assertEqual((s[0]["tipo"], s[0].get("inverter")), ("chama", True), frase)
        s = sugerir(("servico", "servico"), "chama o gateway")
        self.assertEqual((s[0]["tipo"], s[0].get("inverter")), ("chama", None))

    def test_voz_ativa_com_direcao_errada(self):
        s = sugerir(("evento", "servico"), "o serviço publica este evento")
        self.assertEqual((s[0]["tipo"], s[0].get("inverter")), ("publica", True))

    def test_substantivos_nao_casam_verbo(self):
        self.assertEqual(sugerir(("servico", "regra-negocio"), "documento de aplicação")[0]["confianca"] < 0.6, True)
        self.assertEqual([x["tipo"] for x in sugerir(("servico", "conceito"), "documento sobre o conceito")
                          if x["tipo"] == "documentado-em"], [])
        self.assertEqual(sugerir(("servico", "tabela"), "gravidade do problema")[0]["confianca"] < 0.6, True)

    def test_exclui_tipo_que_ja_liga_o_par(self):
        g = grafo_de("servico", "tabela")
        g["arestas"].append({"id": "servico:n0|persiste-em|tabela:n1", "origem": "servico:n0", "destino": "tabela:n1",
                             "tipo": "persiste-em", "ciclo": {"status": "ativo"}})
        s = relacoes.sugerir(g, "servico:n0", "tabela:n1", "o serviço grava o saldo")
        self.assertNotIn("persiste-em", [x["tipo"] for x in s])


class LigarRetiparTest(WorkspaceTeste):
    def base(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "tabela", "--titulo", "saldos", "--resumo", "Saldos por jogador.",
                "--fonte", "conversa:x")

    def liga_generica(self, desc="o serviço grava o saldo após cada lançamento"):
        return self.kg_json("ligar", "servico:enginex-wallet", "relacionado-a", "tabela:saldos", "--descricao", desc)

    def test_ligar_sugere_e_grava_o_tipo_pedido(self):
        self.base()
        r = self.liga_generica()
        self.assertEqual(r["tipo"], "relacionado-a")
        self.assertEqual(r["sugestoesTipo"][0]["tipo"], "persiste-em")
        self.assertGreaterEqual(r["sugestoesTipo"][0]["confianca"], 0.6)
        self.assertIn("persiste-em", r["aviso"])
        gravada = next(a for a in self.grafo()["arestas"] if a["destino"] == "tabela:saldos")
        self.assertEqual(gravada["tipo"], "relacionado-a")
        self.assertNotIn("sugestoesTipo", gravada)
        self.assertNotIn("aviso", gravada)

    def test_tipo_especifico_sem_aviso(self):
        self.base()
        r = self.kg_json("ligar", "servico:enginex-wallet", "aplica-regra", "regra-negocio:saque-exige-kyc-aprovado",
                         "--descricao", "Valida o KYC no saque.")
        self.assertNotIn("aviso", r)
        self.assertEqual(r["sugestoesTipo"], [])
        self.assertIn("sugestão de tipo", self.kg("ligar", "servico:enginex-wallet", "relacionado-a", "tabela:saldos",
                                                  "--descricao", "grava o saldo").stdout)

    def test_retipar_preserva_historico(self):
        self.base()
        self.liga_generica()
        antigo = "servico:enginex-wallet|relacionado-a|tabela:saldos"
        antes = next(a for a in self.grafo()["arestas"] if a["id"] == antigo)
        r = self.kg_json("retipar", antigo, "--tipo", "persiste-em", "--por", "claude")
        novo = "servico:enginex-wallet|persiste-em|tabela:saldos"
        self.assertEqual(r["id"], novo)
        arestas = {a["id"]: a for a in self.grafo()["arestas"]}
        self.assertNotIn(antigo, arestas)
        a = arestas[novo]
        for campo in ("descricao", "fontes", "proximidade", "origem", "destino"):
            self.assertEqual(a[campo], antes[campo])
        self.assertEqual(a["ciclo"]["historico"][:-1], antes["ciclo"]["historico"])
        self.assertEqual(a["ciclo"]["historico"][-1]["resultado"], "alterado")
        self.assertEqual(a["ciclo"]["historico"][-1]["nota"], "tipo: relacionado-a → persiste-em")
        self.assertEqual(a["ciclo"]["criadoEm"], antes["ciclo"]["criadoEm"])
        self.assertEqual(self.kg("validar").returncode, 0)

    def test_retipar_colisao_e_erros(self):
        self.base()
        self.liga_generica()
        self.kg("ligar", "servico:enginex-wallet", "persiste-em", "tabela:saldos", "--descricao", "Grava saldos.")
        antes = self.bytes_grafo()
        r = self.kg("retipar", "servico:enginex-wallet|relacionado-a|tabela:saldos", "--tipo", "persiste-em", esperar=1)
        self.assertIn("servico:enginex-wallet|persiste-em|tabela:saldos", r.stderr)
        self.kg("retipar", "servico:enginex-wallet|relacionado-a|tabela:saldos", "--tipo", "banana", esperar=1)
        self.kg("retipar", "servico:enginex-wallet|relacionado-a|tabela:nada", "--tipo", "chama", esperar=1)
        self.assertEqual(antes, self.bytes_grafo())


class LeituraSaudeTest(WorkspaceTeste):
    def montar(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "tabela", "--titulo", "saldos", "--resumo", "Saldos por jogador.", "--fonte", "conversa:x")
        self.kg("ligar", "servico:enginex-wallet", "relacionado-a", "tabela:saldos", "--descricao", "o serviço grava o saldo")
        self.kg("ligar", "regra-negocio:saque-exige-kyc-aprovado", "relacionado-a", "tabela:saldos", "--descricao", "mencionada")

    def test_anotacao_na_leitura_nao_grava(self):
        self.montar()
        antes = self.bytes_grafo()
        viz = {v["no"]["id"]: v["aresta"] for v in self.kg_json("vizinhos", "servico:enginex-wallet")}
        self.assertEqual(viz["tabela:saldos"]["tipoSugerido"], "persiste-em")
        self.assertGreaterEqual(viz["tabela:saldos"]["confiancaSugestao"], 0.6)
        rel = {r["id"]: r for r in self.kg_json("mostrar", "servico:enginex-wallet")["relacoes"]}
        self.assertEqual(rel["servico:enginex-wallet|relacionado-a|tabela:saldos"]["tipoSugerido"], "persiste-em")
        # aresta específica e aresta genérica sem candidato forte não são anotadas
        sem = self.kg_json("mostrar", "regra-negocio:saque-exige-kyc-aprovado")["relacoes"]
        self.assertTrue(all("tipoSugerido" not in r for r in sem if r["tipo"] == "relacionado-a"))
        self.assertTrue(all("tipoSugerido" not in r for r in rel.values() if r["tipo"] != "relacionado-a"))
        self.assertEqual(antes, self.bytes_grafo())

    def test_saude_proporcao_generica_e_aviso(self):
        self.montar()  # 2 genéricas de 3 arestas ativas
        s = self.kg_json("saude")
        self.assertEqual(s["proporcaoGenerica"], 0.67)
        self.assertEqual(s["genericasCorrigiveis"], 1)
        self.assertTrue(any("limite" in a for a in s["avisos"]))
        self.assertIn("aviso:", self.kg("saude").stdout)
        schema = json.loads((self.dados / "schema.json").read_text())
        schema["relacoes"] = {"genericaMaxima": 0.9}
        (self.dados / "schema.json").write_text(json.dumps(schema))
        self.assertNotIn("avisos", self.kg_json("saude"))
        schema["relacoes"] = {"genericaMaxima": 2}
        (self.dados / "schema.json").write_text(json.dumps(schema))
        self.assertIn("genericaMaxima", self.kg("saude", esperar=1).stderr)

    def test_nao_anota_aresta_obsoleta_nem_tipo_que_colide(self):
        self.montar()
        self.kg("revalidar", "servico:enginex-wallet|relacionado-a|tabela:saldos", "--resultado", "invalido")
        rel = self.kg_json("mostrar", "servico:enginex-wallet")["relacoes"]
        self.assertTrue(all("tipoSugerido" not in r for r in rel))
        self.assertEqual(self.kg_json("saude")["genericasCorrigiveis"], 0)

    def test_saude_separa_sugestoes_invertidas(self):
        self.montar()
        self.kg("adicionar-no", "--tipo", "evento", "--titulo", "pago", "--resumo", "Pagamento confirmado.", "--fonte", "conversa:x")
        self.kg("ligar", "evento:pago", "relacionado-a", "servico:enginex-wallet", "--descricao", "o serviço publica este evento")
        s = self.kg_json("saude")
        self.assertEqual((s["genericasCorrigiveis"], s["genericasInvertidas"]), (1, 1))
        self.assertIn("direção oposta", " ".join(s["avisos"]))

    def test_vizinhos_servico_evento_publica(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "evento", "--titulo", "Pagamento confirmado", "--resumo", "Evento de pagamento.",
                "--fonte", "conversa:x")
        self.kg("ligar", "servico:enginex-wallet", "relacionado-a", "evento:pagamento-confirmado",
                "--descricao", "publica o evento de pagamento confirmado")
        antes = self.bytes_grafo()
        viz = {v["no"]["id"]: v["aresta"] for v in self.kg_json("vizinhos", "servico:enginex-wallet")}
        self.assertEqual(viz["evento:pagamento-confirmado"]["tipoSugerido"], "publica")
        self.assertEqual(antes, self.bytes_grafo())

    def test_retipar_nao_revalida_aresta_suspeita(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "tabela", "--titulo", "saldos", "--resumo", "Saldos.", "--fonte", "conversa:x")
        self.kg("ligar", "servico:enginex-wallet", "relacionado-a", "tabela:saldos", "--descricao", "grava o saldo")
        g = self.grafo()
        a = next(x for x in g["arestas"] if x["tipo"] == "relacionado-a")
        a["ciclo"].update(status="suspeito", divergencias=["fonte mudou"], proximaRevisao="2026-01-01T00:00:00Z")
        (self.dados / "graph.json").write_text(json.dumps(g, ensure_ascii=False, indent=2), encoding="utf-8")
        r = self.kg_json("retipar", a["id"], "--tipo", "persiste-em")
        c, antes = r["ciclo"], a["ciclo"]
        self.assertEqual((c["status"], c["divergencias"], c["proximaRevisao"], c["nivel"], c["revisoes"]),
                         ("suspeito", ["fonte mudou"], "2026-01-01T00:00:00Z", antes["nivel"], antes["revisoes"]))
        self.assertEqual(c["historico"][-1]["nota"], "tipo: relacionado-a → persiste-em")
