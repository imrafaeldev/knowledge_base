"""Registro de tarefas, dossiê e encerramento com consolidação (spec grafo-conhecimento/consolidacao)."""

import copy
import json
import shutil
import subprocess
import sys

from kg_apoio import AGORA, RAIZ_REAL, SCRIPT, WorkspaceTeste

MEDICAO = "pesquisa:medicao-da-suite-wallet"
HIPOTESE = "pesquisa:hipotese-banco-compartilhado"
KYC = "conceito:regra-de-kyc-nos-testes"
DECISAO = "decisao:adotar-banco-compartilhado"
WALLET = "servico:enginex-wallet"
SINTESE = "decisao:otimizacoes-de-suites-adotadas"
DEPOIS = "2026-02-01T00:00:00Z"

PEDIDO = {
    "sinteses": [{"tipo": "decisao", "titulo": "Otimizações de suítes adotadas",
                  "resumo": "A suíte wallet compartilha o banco entre testes; a medição mostrou o banco recriado como gargalo.",
                  "detalhes": "Medição: 40 s por suíte. Hipótese confirmada: banco compartilhado corta o tempo pela metade.",
                  "fontes": ["conversa:encerramento-ie-582"]}],
    "absorver": [MEDICAO, HIPOTESE],
}


class TarefaBase(WorkspaceTeste):
    def montar(self):
        """Tarefa ie-582: duas pesquisas absorvíveis, um conceito que o serviço aplica (fica) e uma decisão (fica)."""
        self.criar_base()

        def novo(tipo, titulo, resumo, fonte, *extra):
            return self.kg_json("adicionar-no", "--tipo", tipo, "--titulo", titulo, "--resumo", resumo, "--fonte", fonte,
                                "--tarefa", "IE-582", *extra)

        novo("pesquisa", "Medição da suíte wallet", "A suíte wallet leva 40 s; o gargalo é o banco recriado por teste.",
             "conversa:medicao-wallet")
        novo("pesquisa", "Hipótese banco compartilhado", "Compartilhar o banco entre testes corta o tempo pela metade.",
             "codigo:enginex-wallet:internal/withdraw/service.go:4-8")
        novo("conceito", "Regra de KYC nos testes", "Os testes de saque dependem da regra de KYC aprovada.", "conversa:kyc-testes")
        novo("decisao", "Adotar banco compartilhado", "A suíte wallet passa a compartilhar o banco entre testes.",
             "conversa:decisao-banco")
        for origem, tipo, destino, desc in (
                (MEDICAO, "relacionado-a", WALLET, "A medição foi feita na suíte do serviço wallet."),
                (HIPOTESE, "relacionado-a", MEDICAO, "A hipótese nasceu da medição."),
                (DECISAO, "decidido-por", HIPOTESE, "A decisão se apoia na hipótese confirmada."),
                (WALLET, "aplica-regra", KYC, "O serviço aplica a regra de KYC exercitada nos testes.")):
            self.kg("ligar", origem, tipo, destino, "--descricao", desc)

    def encerrar(self, pedido=None, *extra, esperar=0, agora=DEPOIS):
        r = self.kg("tarefa", "encerrar", "ie-582", "--de-json", "-", "--json", *extra,
                    entrada=json.dumps(PEDIDO if pedido is None else pedido), esperar=esperar, agora=agora)
        return json.loads(r.stdout) if esperar == 0 else json.loads(r.stderr)

    def aresta(self, aid):
        return next((a for a in self.grafo()["arestas"] if a["id"] == aid), None)

    def validar(self):
        from kglib import modelo

        schema = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        return modelo.validar_grafo(self.grafo(), schema)


class RegistroTest(TarefaBase):
    def test_tarefa_aberta_implicitamente(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Pool de domínios", "--resumo", "Domínios por tenant.",
                "--fonte", "conversa:x", "--tarefa", "ie-600")
        reg = self.grafo()["tarefas"]["ie-600"]
        self.assertEqual(reg, {"estado": "aberta", "abertaEm": AGORA, "abertaPor": "teste", "sessao": "s-teste", "sinteses": []})
        # gravações seguintes não reabrem nem mudam a data
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Outro", "--resumo", "Outro.", "--fonte", "conversa:y",
                "--tarefa", "ie-600", agora=DEPOIS)
        self.assertEqual(self.grafo()["tarefas"]["ie-600"]["abertaEm"], AGORA)
        # atualizar acrescentando a tarefa a um nó existente também abre o registro
        self.kg("atualizar-no", WALLET, "--tarefa", "ie-601", agora=DEPOIS)
        self.assertEqual(self.grafo()["tarefas"]["ie-601"]["abertaEm"], DEPOIS)
        # tag passada diretamente conta como tarefa
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Por tag", "--resumo", "Por tag.", "--fonte", "conversa:z",
                "--tag", "tarefa-ie-602")
        self.assertIn("ie-602", self.grafo()["tarefas"])
        self.assertEqual(self.validar()[0], [])

    def test_gravacao_sem_tarefa_nao_cria_registro(self):
        self.criar_base()
        self.assertNotIn("tarefas", self.grafo())

    def test_gravacao_em_tarefa_encerrada(self):
        self.montar()
        self.encerrar({})  # encerra sem consolidar
        self.assertEqual(self.grafo()["tarefas"]["ie-582"]["estado"], "encerrada")
        no = self.kg_json("adicionar-no", "--tipo", "conceito", "--titulo", "Continuação", "--resumo", "Mais um achado.",
                          "--fonte", "conversa:c", "--tarefa", "ie-582")
        self.assertEqual(self.no("conceito:continuacao")["tags"], ["tarefa-ie-582"])  # gravado
        self.assertEqual(len(no["avisos"]), 1)
        self.assertIn("ie-582 está encerrada", no["avisos"][0])
        self.assertIn("tarefa nova", no["avisos"][0])
        r = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Texto", "--resumo", "x.", "--fonte", "conversa:t",
                    "--tarefa", "ie-582")
        self.assertIn("aviso: a tarefa ie-582 está encerrada", r.stdout)
        # atualizar citando a tarefa avisa; atualizar sem citá-la, não
        atualizado = self.kg_json("atualizar-no", KYC, "--tarefa", "ie-582")
        self.assertIn("encerrada", atualizado["avisos"][0])
        atualizado = self.kg_json("atualizar-no", KYC, "--resumo", "Os testes de saque exigem KYC aprovado.")
        self.assertNotIn("avisos", atualizado)

    def test_canvas_registra_e_avisa(self):
        self.criar_base()
        doc = {"versao": 1, "titulo": "Explicação", "tags": ["tarefa-ie-700"],
               "blocos": [{"id": "a", "tipo": "markdown", "texto": "Olá"}]}
        r = self.kg_json("canvas", "criar", "--de-json", "-", entrada=json.dumps(doc))
        self.assertEqual(self.grafo()["tarefas"]["ie-700"]["estado"], "aberta")
        self.assertFalse([a for a in r["avisos"] if "encerrada" in a["mensagem"]])
        self.kg("tarefa", "encerrar", "ie-700", "--json")
        doc2 = dict(doc, titulo="Outra explicação")
        r = self.kg_json("canvas", "criar", "--de-json", "-", entrada=json.dumps(doc2))
        avisos = [a for a in r["avisos"] if "encerrada" in a["mensagem"]]
        self.assertEqual(len(avisos), 1)
        self.assertEqual(avisos[0]["caminho"], "tags")
        # atualizar um canvas da tarefa sem mexer nas tags não avisa
        r = self.kg_json("canvas", "atualizar", "explicacao", "--revisao", "1", "--de-json", "-",
                         entrada=json.dumps({"descricao": "nova"}))
        self.assertFalse([a for a in r["avisos"] if "encerrada" in a["mensagem"]])

    def test_validar_registro_e_consolidado_em(self):
        from kglib import modelo

        self.montar()
        schema = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        base = self.grafo()
        self.assertEqual(modelo.validar_grafo(base, schema)[0], [])

        def erros(mudar):
            g = copy.deepcopy(base)
            mudar(g)
            return modelo.validar_grafo(g, schema)

        casos = {
            "estado inválido": lambda g: g["tarefas"]["ie-582"].update(estado="pausada"),
            "'abertaEm'": lambda g: g["tarefas"]["ie-582"].update(abertaEm="ontem"),
            "encerrada sem 'encerradaEm'": lambda g: g["tarefas"]["ie-582"].update(estado="encerrada"),
            "aberta não pode ter 'encerradaEm'": lambda g: g["tarefas"]["ie-582"].update(encerradaEm=AGORA),
            "encerradaEm anterior a abertaEm": lambda g: g["tarefas"]["ie-582"].update(
                estado="encerrada", encerradaEm="2025-01-01T00:00:00Z"),
            "síntese inexistente": lambda g: g["tarefas"]["ie-582"].update(sinteses=["decisao:nao-existe"]),
            "'sinteses' deve ser uma lista": lambda g: g["tarefas"]["ie-582"].update(sinteses="x"),
            "id inválido": lambda g: g["tarefas"].update({"IE 9": {"estado": "aberta", "abertaEm": AGORA}}),
            "'tarefas' deve ser um objeto": lambda g: g.update(tarefas=[]),
            "'consolidadoEm' cita nó inexistente": lambda g: g["nos"][0].update(consolidadoEm="decisao:nao-existe"),
            "não pode citar o próprio nó": lambda g: g["nos"][0].update(consolidadoEm=g["nos"][0]["id"]),
        }
        for trecho, mudar in casos.items():
            with self.subTest(trecho):
                e, _ = erros(mudar)
                self.assertTrue(any(trecho in x for x in e), e)
        # consolidado fora de obsoleto e tag sem registro são avisos
        _, avisos = erros(lambda g: g["nos"][1].update(consolidadoEm=g["nos"][0]["id"]))
        self.assertTrue(any("consolidado em" in a and "continua fora da busca" in a for a in avisos), avisos)
        e, avisos = erros(lambda g: g.pop("tarefas"))
        self.assertEqual(e, [])
        self.assertTrue(any("tarefa ie-582 sem registro" in a for a in avisos), avisos)


class ManutencaoTest(TarefaBase):
    def test_registra_tarefas_existentes(self):
        self.montar()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Mais tarde", "--resumo", "Depois.", "--fonte", "conversa:m",
                "--tarefa", "ie-999", agora=DEPOIS)
        # nó extraído com tag de tarefa não conta; canvas sozinho registra a tarefa dele
        g = self.grafo()
        g.pop("tarefas")
        extraido = copy.deepcopy(next(n for n in g["nos"] if n["id"] == KYC))
        extraido.update(id="conceito:extraido-x", tags=["extraido", "tarefa-ie-777"])
        g["nos"].append(extraido)
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        doc = {"versao": 1, "titulo": "Só canvas", "tags": ["tarefa-ie-888"], "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}]}
        (self.dados / "canvas").mkdir(exist_ok=True)
        (self.dados / "canvas" / "so-canvas.json").write_text(json.dumps(dict(
            doc, id="so-canvas", revisao=1, criadoEm="2025-12-01T00:00:00Z", atualizadoEm="2025-12-01T00:00:00Z",
            criadoPor="outro", atualizadoPor="outro", historico=[{"revisao": 1, "em": "2025-12-01T00:00:00Z", "por": "outro",
                                                                   "sessao": "s-velha"}])), encoding="utf-8")
        r = self.kg_json("manutencao", agora=DEPOIS, esperar=None)
        self.assertEqual(r["tarefasRegistradas"], ["ie-582", "ie-888", "ie-999"])
        reg = self.grafo()["tarefas"]
        self.assertEqual(reg["ie-582"], {"estado": "aberta", "abertaEm": AGORA, "abertaPor": "teste", "sessao": "s-teste",
                                         "sinteses": []})
        self.assertEqual(reg["ie-999"]["abertaEm"], DEPOIS)
        self.assertEqual((reg["ie-888"]["abertaEm"], reg["ie-888"]["abertaPor"], reg["ie-888"]["sessao"]),
                         ("2025-12-01T00:00:00Z", "outro", "s-velha"))
        self.assertNotIn("ie-777", reg)
        self.assertFalse([a for a in r["avisos"] if "sem registro" in a])
        # idempotente
        self.assertEqual(self.kg_json("manutencao", agora=DEPOIS, esperar=None)["tarefasRegistradas"], [])

    def test_dados_do_enginex_ficam_registrados(self):
        """Sobre uma cópia de data/enginex: toda tag tarefa-* de nó não extraído entra no registro."""
        real = RAIZ_REAL / "data" / "enginex"
        if not (real / "graph.json").is_file():
            self.skipTest("sem data/enginex")
        original = json.loads((real / "graph.json").read_text(encoding="utf-8"))
        tarefas_existentes = original.get("tarefas", {})
        shutil.copy(real / "graph.json", self.dados / "graph.json")
        shutil.copy(real / "schema.json", self.dados / "schema.json")
        self.kg("manutencao", "--json", esperar=None)
        g = self.grafo()
        tags = {t[len("tarefa-"):] for n in g["nos"] if "extraido" not in n.get("tags", [])
                for t in n.get("tags", []) if t.startswith("tarefa-")}
        self.assertTrue(tags)
        self.assertTrue(tags <= set(g["tarefas"]), tags - set(g["tarefas"]))
        self.assertTrue(all(g["tarefas"][tid] == entry for tid, entry in tarefas_existentes.items()))
        self.assertTrue(all(g["tarefas"][tid]["estado"] == "aberta" for tid in tags - set(tarefas_existentes)))


class DossieTest(TarefaBase):
    def test_dossie_da_tarefa_sem_alterar_o_grafo(self):
        self.montar()
        doc = {"versao": 1, "titulo": "IE-582 duração das suítes", "tags": ["tarefa-ie-582"], "nos": [MEDICAO],
               "blocos": [{"id": "a", "tipo": "markdown", "texto": "Medições"}]}
        self.kg("canvas", "criar", "--id", "ie582-duracao", "--de-json", "-", entrada=json.dumps(doc))
        doc2 = {"versao": 1, "titulo": "Outro", "nos": [HIPOTESE], "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}]}
        self.kg("canvas", "criar", "--id", "outro", "--de-json", "-", entrada=json.dumps(doc2))
        antes = self.bytes_grafo()
        d = self.kg_json("tarefa", "dossie", "ie-582")
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertEqual((d["tarefa"], d["tag"], d["total"], d["registro"]["estado"]), ("ie-582", "tarefa-ie-582", 4, "aberta"))
        self.assertEqual(sorted(d["porTipo"]), ["conceito", "decisao", "pesquisa"])
        por_id = {i["id"]: i for itens in d["porTipo"].values() for i in itens}
        self.assertEqual(d["candidatos"], [HIPOTESE, MEDICAO])
        self.assertTrue(por_id[MEDICAO]["referenciadoDeFora"])  # relacionado-a para fora: ainda candidato
        self.assertEqual(por_id[MEDICAO]["arestasExternas"][0]["outro"], WALLET)
        self.assertFalse(por_id[HIPOTESE]["referenciadoDeFora"])
        self.assertFalse(por_id[KYC]["candidato"])
        self.assertTrue(por_id[KYC]["referenciadoDeFora"])
        self.assertIn(f"{WALLET}|aplica-regra|{KYC}", por_id[KYC]["motivo"])
        self.assertFalse(por_id[DECISAO]["candidato"])
        self.assertIn("não é absorvível", por_id[DECISAO]["motivo"])
        self.assertEqual([c["id"] for c in d["canvases"]], ["ie582-duracao"])
        self.assertEqual(d["canvases"][0]["citaCandidatos"], [MEDICAO])
        self.assertEqual(d["outrosCanvasesQueCitamCandidatos"], [{"id": "outro", "titulo": "Outro", "citaCandidatos": [HIPOTESE]}])
        refs = sorted(f.get("referencia") or f.get("caminho") for f in d["fontes"])
        self.assertEqual(refs, ["decisao-banco", "internal/withdraw/service.go", "kyc-testes", "medicao-wallet"])
        self.assertEqual(d["totalFontes"], 4)
        # aceita a tag inteira e maiúsculas
        self.assertEqual(self.kg_json("tarefa", "dossie", "TAREFA-IE-582")["candidatos"], d["candidatos"])

    def test_tarefa_desconhecida(self):
        self.criar_base()
        r = self.kg("tarefa", "dossie", "ie-1", "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "TAREFA_DESCONHECIDA")

    def test_extraidos_ficam_fora(self):
        self.montar()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Extraído", "--resumo", "Do código.", "--fonte", "conversa:e",
                "--tag", "extraido", "--tarefa", "ie-582")
        d = self.kg_json("tarefa", "dossie", "ie-582")
        self.assertNotIn("conceito:extraido", {i["id"] for itens in d["porTipo"].values() for i in itens})
        e = self.encerrar(dict(PEDIDO, absorver=["conceito:extraido"]), esperar=1)
        self.assertEqual(e["codigo"], "ABSORCAO_EXTRAIDO")


class EncerramentoTest(TarefaBase):
    def test_encerrar_com_uma_decisao(self):
        self.montar()
        r = self.encerrar()
        self.assertFalse(r["simulado"])
        self.assertEqual(r["absorvidos"], [HIPOTESE, MEDICAO])
        self.assertEqual(r["sinteses"], [{"id": SINTESE, "criada": True, "absorveu": [HIPOTESE, MEDICAO], "fontes": 3,
                                          "ligadaA": [DECISAO, WALLET]}])
        s = self.no(SINTESE)
        self.assertEqual(s["tags"], ["tarefa-ie-582"])
        self.assertEqual(sorted(f.get("referencia") or f.get("caminho") for f in s["fontes"]),
                         ["encerramento-ie-582", "internal/withdraw/service.go", "medicao-wallet"])
        self.assertEqual((s["origem"]["criadoPor"], s["origem"]["sessao"]), ("teste", "s-teste"))
        self.assertEqual(s["ciclo"]["historico"][-1]["resultado"], "criado")
        for aid in (MEDICAO, HIPOTESE):
            n = self.no(aid)
            self.assertEqual((n["ciclo"]["status"], n["consolidadoEm"]), ("obsoleto", SINTESE))
            h = n["ciclo"]["historico"][-1]
            self.assertEqual((h["resultado"], h["por"], h["sessao"]), ("invalido", "teste", "s-teste"))
            self.assertTrue(n["fontes"], "o absorvido guarda as fontes")
        # aresta externa do absorvido passa a sair da síntese, com a mesma descrição; a original fica obsoleta
        nova = self.aresta(f"{SINTESE}|relacionado-a|{WALLET}")
        self.assertEqual(nova["descricao"], "A medição foi feita na suíte do serviço wallet.")
        self.assertEqual(nova["ciclo"]["status"], "ativo")
        self.assertIn(f"redirecionada de {MEDICAO}|relacionado-a|{WALLET}", nova["ciclo"]["historico"][-1]["nota"])
        self.assertEqual(self.aresta(f"{MEDICAO}|relacionado-a|{WALLET}")["ciclo"]["status"], "obsoleto")
        # aresta de nó mantido da tarefa também é redirecionada (preserva tipo e direção)
        self.assertEqual(self.aresta(f"{DECISAO}|decidido-por|{SINTESE}")["descricao"], "A decisão se apoia na hipótese confirmada.")
        # aresta entre absorvidos só fica obsoleta
        self.assertEqual(self.aresta(f"{HIPOTESE}|relacionado-a|{MEDICAO}")["ciclo"]["status"], "obsoleto")
        self.assertFalse([a for a in self.grafo()["arestas"] if a["origem"] == a["destino"]])
        # a síntese fica ligada só pelas arestas redirecionadas (descrição original); nenhuma aresta genérica nova
        self.assertFalse([a for a in self.grafo()["arestas"] if KYC in (a["origem"], a["destino"]) and SINTESE in (a["origem"], a["destino"])])
        self.assertEqual(r["avisos"], [])
        reg = self.grafo()["tarefas"]["ie-582"]
        self.assertEqual(reg, {"estado": "encerrada", "abertaEm": AGORA, "abertaPor": "teste", "sessao": "s-teste",
                               "encerradaEm": DEPOIS, "encerradaPor": "teste", "sessaoEncerramento": "s-teste",
                               "sinteses": [SINTESE]})
        self.assertEqual(self.validar()[0], [])
        # reconsolidar não muda nada
        antes = self.bytes_grafo()
        r2 = self.encerrar(agora="2026-03-01T00:00:00Z")
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertEqual((r2["absorvidos"], r2["arestasRedirecionadas"]), ([], []))
        self.assertFalse(r2["sinteses"][0]["criada"])

    def test_absorver_no_do_qual_outros_dependem(self):
        self.montar()
        antes = self.bytes_grafo()
        e = self.encerrar(dict(PEDIDO, absorver=[MEDICAO, KYC]), esperar=1)
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertEqual(e["codigo"], "ABSORCAO_REFERENCIADA")
        self.assertEqual(e["caminho"], "absorver[1]")
        self.assertIn(KYC, e["mensagem"])
        self.assertIn(f"{WALLET}|aplica-regra|{KYC}", e["mensagem"])
        self.assertEqual(e["erros"], [{"no": KYC, "aresta": f"{WALLET}|aplica-regra|{KYC}", "tipo": "aplica-regra", "outro": WALLET}])
        self.assertTrue(e["dica"])

    def test_validacoes_sem_alterar_o_grafo(self):
        self.montar()
        antes = self.bytes_grafo()
        casos = {
            "SINTESE_AUSENTE": {"absorver": [MEDICAO]},
            "SINTESE_TIPO_INVALIDO": dict(PEDIDO, sinteses=[dict(PEDIDO["sinteses"][0], tipo="pesquisa")]),
            "SINTESE_JA_EXISTE": dict(PEDIDO, sinteses=[dict(PEDIDO["sinteses"][0], id=DECISAO)]),
            "ABSORCAO_TIPO_INVALIDO": dict(PEDIDO, absorver=[DECISAO]),
            "ABSORCAO_FORA_DA_TAREFA": dict(PEDIDO, absorver=["regra-negocio:saque-exige-kyc-aprovado"]),
            "NO_NAO_ENCONTRADO": dict(PEDIDO, absorver=["pesquisa:nao-existe"]),
            "ABSORCAO_DUPLICADA": dict(PEDIDO, absorver=[MEDICAO, MEDICAO]),
            "SINTESE_DESCONHECIDA": dict(PEDIDO, absorver=[{"id": MEDICAO, "sintese": "decisao:outra"}]),
            "SINTESE_INVALIDA": dict(PEDIDO, sinteses=[dict(PEDIDO["sinteses"][0], resumo="")]),
        }
        for codigo, pedido in casos.items():
            with self.subTest(codigo):
                self.assertEqual(self.encerrar(pedido, esperar=1)["codigo"], codigo)
                self.assertEqual(self.bytes_grafo(), antes)

    def test_encerrar_sem_sintese_e_simular(self):
        self.montar()
        antes = self.bytes_grafo()
        r = self.kg("tarefa", "encerrar", "ie-582", "--de-json", "-", "--simular", "--json", entrada=json.dumps(PEDIDO),
                    esperar=0)
        sim = json.loads(r.stdout)
        self.assertTrue(sim["simulado"])
        self.assertEqual(sim["absorvidos"], [HIPOTESE, MEDICAO])
        self.assertEqual(self.bytes_grafo(), antes)
        # simulação não exige autor
        env = dict(self.env)
        env.pop("KG_AGENTE")
        p = subprocess.run([sys.executable, str(SCRIPT), "tarefa", "encerrar", "ie-582", "--simular", "--json"],
                           capture_output=True, text=True, env=env)
        self.assertEqual(p.returncode, 0, p.stderr)
        # sem síntese e sem absorver: só registra o encerramento
        r = self.kg_json("tarefa", "encerrar", "ie-582", agora=DEPOIS)
        self.assertEqual((r["sinteses"], r["absorvidos"], r["registro"]["estado"]), ([], [], "encerrada"))
        self.assertEqual(len(self.grafo()["nos"]), 6)

    def test_suspeita_do_absorvido_passa_para_a_sintese(self):
        """Absorvido obsoleto não deixa dependente com suspeitoPor sem saída: a suspeita passa a citar a síntese."""
        self.montar()
        arquivo = self.tmp / "enginex-projects" / "enginex-wallet" / "internal" / "withdraw" / "service.go"
        arquivo.write_text(arquivo.read_text(encoding="utf-8").replace("ErrKYCPendente", "ErrKYC"), encoding="utf-8")
        self.kg("verificar-fontes")
        self.assertEqual(self.no(DECISAO)["ciclo"]["suspeitoPor"][0]["id"], HIPOTESE)
        r = self.encerrar()
        self.assertIn(DECISAO, r["suspeitasTransferidas"])
        dec = self.no(DECISAO)["ciclo"]
        self.assertEqual([e["id"] for e in dec["suspeitoPor"]], [SINTESE])
        self.assertIn(f"dependencia: {SINTESE}", dec["divergencias"])
        self.assertNotIn(f"dependencia: {HIPOTESE}", dec["divergencias"])
        self.assertEqual(self.validar()[0], [])
        # a síntese confirmada (inalterado) retira a suspeita do dependente
        rv = self.kg_json("revalidar", SINTESE, "--resultado", "inalterado", agora=DEPOIS)
        self.assertIn(DECISAO, rv["suspeitasRetiradas"])
        self.assertEqual(self.no(DECISAO)["ciclo"]["status"], "ativo")

    def test_sintese_sem_arestas_avisa(self):
        self.montar()
        self.kg("adicionar-no", "--tipo", "pesquisa", "--titulo", "Nota solta", "--resumo", "Sem ligação.", "--fonte",
                "conversa:solta", "--tarefa", "ie-582")
        r = self.encerrar(dict(PEDIDO, absorver=["pesquisa:nota-solta"]))
        self.assertEqual(r["sinteses"][0]["ligadaA"], [])
        self.assertIn("ficou sem arestas", r["avisos"][0])

    def test_duas_sinteses(self):
        self.montar()
        segunda = {"tipo": "conceito", "titulo": "Gargalo do banco recriado", "resumo": "Recriar o banco por teste domina a suíte.",
                   "fontes": ["conversa:gargalo"]}
        pedido = {"sinteses": [PEDIDO["sinteses"][0], segunda],
                  "absorver": [HIPOTESE, {"id": MEDICAO, "sintese": "conceito:gargalo-do-banco-recriado"}]}
        r = self.encerrar(pedido)
        self.assertEqual(self.no(MEDICAO)["consolidadoEm"], "conceito:gargalo-do-banco-recriado")
        self.assertEqual(self.no(HIPOTESE)["consolidadoEm"], SINTESE)
        self.assertEqual(self.grafo()["tarefas"]["ie-582"]["sinteses"], [SINTESE, "conceito:gargalo-do-banco-recriado"])
        self.assertEqual(r["sinteses"][1]["absorveu"], [MEDICAO])
        self.assertEqual(self.validar()[0], [])


class MostrarECanvasTest(TarefaBase):
    def test_mostrar_redireciona_e_canvas_verificar(self):
        self.montar()
        doc = {"versao": 1, "titulo": "IE-582", "tags": ["tarefa-ie-582"], "nos": [MEDICAO, DECISAO],
               "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}]}
        self.kg("canvas", "criar", "--id", "ie582", "--de-json", "-", entrada=json.dumps(doc))
        r = self.encerrar()
        self.assertEqual(r["canvasesQueCitamAbsorvidos"], [{"id": "ie582", "revisao": 1,
                                                            "nos": [{"id": MEDICAO, "consolidadoEm": SINTESE}]}])
        self.assertTrue(r["avisos"])
        m = self.kg_json("mostrar", MEDICAO)
        self.assertEqual(m["redirecionaPara"]["id"], SINTESE)
        self.assertEqual(m["redirecionaPara"]["titulo"], "Otimizações de suítes adotadas")
        self.assertIn(f"CONSOLIDADO EM {SINTESE}", self.kg("mostrar", MEDICAO).stdout)
        self.assertEqual(self.kg_json("mostrar", SINTESE)["absorveu"], [HIPOTESE, MEDICAO])
        self.assertNotIn("redirecionaPara", self.kg_json("mostrar", DECISAO))
        rel = self.kg_json("canvas", "verificar")
        self.assertEqual(rel["citamConsolidados"], [{"id": "ie582", "nos": [{"id": MEDICAO, "consolidadoEm": SINTESE}]}])
        self.assertIn("cita nó consolidado: ie582", self.kg("canvas", "verificar").stdout)


class TarefaMCPTest(TarefaBase):
    def chamar(self, nome, argumentos, env=None):
        msg = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": nome, "arguments": argumentos}}
        ambiente = dict(self.env, KG_AGORA=DEPOIS, **(env or {}))
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=json.dumps(msg) + "\n", capture_output=True, text=True,
                           env=ambiente, timeout=30)
        res = json.loads(r.stdout.splitlines()[0])["result"]
        return json.loads(res["content"][0]["text"]), res["isError"]

    def test_dossie_e_encerrar_pelo_mcp(self):
        self.montar()
        d, erro = self.chamar("kg_tarefa_dossie", {"tarefa": "ie-582"})
        self.assertFalse(erro)
        self.assertEqual(d, self.kg_json("tarefa", "dossie", "ie-582", agora=DEPOIS))
        e, erro = self.chamar("kg_tarefa_encerrar", {"tarefa": "ie-582", **dict(PEDIDO, absorver=[KYC])})
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "ABSORCAO_REFERENCIADA")
        sim, erro = self.chamar("kg_tarefa_encerrar", {"tarefa": "ie-582", "simular": True, "por": "claude", **PEDIDO})
        self.assertFalse(erro)
        self.assertTrue(sim["simulado"])
        r, erro = self.chamar("kg_tarefa_encerrar", {"tarefa": "ie-582", "por": "claude", **PEDIDO})
        self.assertFalse(erro)
        self.assertEqual({k: v for k, v in r.items() if k != "simulado"}, {k: v for k, v in sim.items() if k != "simulado"})
        self.assertEqual(self.grafo()["tarefas"]["ie-582"]["encerradaPor"], "claude")
        self.assertEqual(self.no(SINTESE)["origem"]["criadoPor"], "claude")
