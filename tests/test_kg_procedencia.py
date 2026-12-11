"""Procedência: autoria obrigatória, sessão, bloco `origem`, fontes não commitadas e consultas por autor/sessão."""

import json
import subprocess

from kg_apoio import WorkspaceTeste

REGRA = "regra-negocio:saque-exige-kyc-aprovado"
ARESTA = "servico:enginex-wallet|aplica-regra|" + REGRA
SAQUE = "internal/withdraw/service.go"


class AutoriaTest(WorkspaceTeste):
    def test_escrita_sem_autor_falha_sem_alterar(self):
        self.env.pop("KG_AGENTE")
        r = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "r", "--fonte", "conversa:x",
                    "--json", esperar=1)
        e = json.loads(r.stderr)
        self.assertEqual(e["codigo"], "AUTORIA_AUSENTE")
        self.assertIn("KG_AGENTE", e["dica"])
        self.assertFalse((self.dados / "graph.json").exists(), "o grafo não muda")
        r = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "r", "--fonte", "conversa:x", esperar=1)
        self.assertIn("KG_AGENTE", r.stderr)
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "r", "--fonte", "conversa:x", "--por", "codex")
        antes = self.bytes_grafo()
        for args in (("atualizar-no", "conceito:x", "--resumo", "outro"),
                     ("revalidar", "conceito:x", "--resultado", "inalterado"),
                     ("ligar", "conceito:x", "relacionado-a", "conceito:x", "--descricao", "d"),
                     ("semear",)):
            r = self.kg(*args, "--json", esperar=1)
            self.assertEqual(json.loads(r.stderr)["codigo"], "AUTORIA_AUSENTE", args)
        self.assertEqual(self.bytes_grafo(), antes)

    def test_cli_usa_kg_sessao_ou_gera_uma_por_chamada(self):
        self.env.pop("KG_SESSAO")
        for t in ("A", "B"):
            self.kg("adicionar-no", "--tipo", "conceito", "--titulo", t, "--resumo", "r", "--fonte", "conversa:x")
        a, b = (self.no(f"conceito:{t}")["origem"]["sessao"] for t in ("a", "b"))
        self.assertRegex(a, r"^s-[0-9a-f]{8}$")
        self.assertNotEqual(a, b)
        self.env["KG_SESSAO"] = "s-host"
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "C", "--resumo", "r", "--fonte", "conversa:x")
        self.assertEqual(self.no("conceito:c")["origem"]["sessao"], "s-host")


    def test_retipar_exige_autor_e_registra_sessao(self):
        self.criar_base()
        self.env.pop("KG_AGENTE")
        antes = self.bytes_grafo()
        r = self.kg("retipar", ARESTA, "--tipo", "relacionado-a", "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "AUTORIA_AUSENTE")
        self.assertEqual(self.bytes_grafo(), antes)
        self.env.update(KG_AGENTE="codex", KG_SESSAO="s-rt")
        self.kg("retipar", ARESTA, "--tipo", "relacionado-a", agora="2026-01-04T00:00:00Z")
        nova = next(a for a in self.grafo()["arestas"] if a["tipo"] == "relacionado-a")
        self.assertEqual((nova["procedencia"]["atualizadoPor"], nova["procedencia"]["sessaoAtualizacao"]), ("codex", "s-rt"))
        self.assertEqual({k: nova["ciclo"]["historico"][-1][k] for k in ("resultado", "por", "sessao")},
                         {"resultado": "alterado", "por": "codex", "sessao": "s-rt"})


class OrigemTest(WorkspaceTeste):
    def test_criacao_por_agente(self):
        self.env.update(KG_AGENTE="claude", KG_SESSAO="s-7f3a")
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Pool de domínios", "--resumo", "Domínios por tenant.",
                "--fonte", "conversa:x")
        self.assertEqual(self.no("conceito:pool-de-dominios")["origem"], {"criadoPor": "claude", "sessao": "s-7f3a"})
        aresta = self.grafo()["arestas"][0]
        self.assertEqual(aresta["procedencia"], {"criadoPor": "claude", "sessao": "s-7f3a"})
        self.assertEqual(aresta["origem"], "servico:enginex-wallet", "'origem' da aresta continua sendo o nó de saída")

    def test_atualizacao_por_outro_agente(self):
        self.env.update(KG_AGENTE="claude", KG_SESSAO="s-7f3a")
        self.criar_base()
        self.env.update(KG_AGENTE="opencode", KG_SESSAO="s-91bc")
        self.kg("revalidar", REGRA, "--resultado", "inalterado", agora="2026-01-05T00:00:00Z")
        no = self.no(REGRA)
        self.assertEqual(no["origem"], {"criadoPor": "claude", "sessao": "s-7f3a", "atualizadoPor": "opencode",
                                        "atualizadoEm": "2026-01-05T00:00:00Z", "sessaoAtualizacao": "s-91bc"})
        self.assertEqual(no["ciclo"]["historico"][-1],
                         {"em": "2026-01-05T00:00:00Z", "resultado": "inalterado", "por": "opencode", "sessao": "s-91bc"})

    def test_conteudo_classificacao_aresta_e_propagacao(self):
        self.criar_base()
        self.env.update(KG_AGENTE="cursor", KG_SESSAO="s-c1")
        self.kg("atualizar-no", "servico:enginex-wallet", "--resumo", "Ledger e saldos.", agora="2026-01-02T00:00:00Z")
        o = self.no("servico:enginex-wallet")["origem"]
        self.assertEqual((o["criadoPor"], o["atualizadoPor"], o["sessaoAtualizacao"], o["atualizadoEm"]),
                         ("teste", "cursor", "s-c1", "2026-01-02T00:00:00Z"))
        self.env["KG_SESSAO"] = "s-c2"
        self.kg("atualizar-no", REGRA, "--apelido", "regra do KYC", agora="2026-01-03T00:00:00Z")
        no = self.no(REGRA)
        self.assertEqual(no["ciclo"]["historico"], [], "classificação não revalida")
        self.assertEqual((no["origem"]["atualizadoPor"], no["origem"]["sessaoAtualizacao"]), ("cursor", "s-c2"))
        self.kg("ligar", "servico:enginex-wallet", "aplica-regra", REGRA, "--descricao", "Outra descrição.", "--por", "codex")
        a = self.grafo()["arestas"][0]
        self.assertEqual((a["procedencia"]["criadoPor"], a["procedencia"]["atualizadoPor"]), ("teste", "codex"))
        self.assertEqual(a["ciclo"]["historico"][-1]["sessao"], "s-c2")
        self.env["KG_SESSAO"] = "s-c3"
        self.kg("revalidar", REGRA, "--resultado", "invalido")
        a = self.grafo()["arestas"][0]
        self.assertEqual((a["procedencia"]["sessaoAtualizacao"], a["ciclo"]["historico"][-1]["sessao"]), ("s-c3", "s-c3"))


class FonteNaoCommitadaTest(WorkspaceTeste):
    def git(self, *args):
        repo = self.tmp / "enginex-projects" / "enginex-wallet"
        r = subprocess.run(["git", "-C", str(repo), "-c", "user.email=t@t", "-c", "user.name=t", *args],
                           capture_output=True, text=True, check=True)
        return r.stdout.strip()

    def arquivo(self, caminho=SAQUE):
        return self.tmp / "enginex-projects" / "enginex-wallet" / caminho

    def test_fonte_commitada_sem_marcacao(self):
        self.criar_base()
        self.assertNotIn("naoCommitado", self.no(REGRA)["fontes"][0])
        self.assertNotIn("avisos", self.kg_json("atualizar-no", REGRA, "--resumo", "Saque exige KYC."))

    def test_fato_sobre_codigo_em_edicao_e_commitado_depois(self):
        alvo = self.arquivo()
        alvo.write_text(alvo.read_text() + "\n// saldo em edição\n", encoding="utf-8")
        no = self.kg_json("adicionar-no", "--tipo", "regra-negocio", "--titulo", "Saldo", "--resumo", "Saldo do ledger.",
                          "--fonte", f"codigo:enginex-wallet:{SAQUE}")
        f = self.no("regra-negocio:saldo")["fontes"][0]
        self.assertIs(f["naoCommitado"], True)
        self.assertTrue(any("não commitado" in a and SAQUE in a for a in no["avisos"]))
        self.assertNotIn("avisos", self.no("regra-negocio:saldo"), "o aviso é da resposta, não é gravado")
        texto = self.kg("atualizar-no", "regra-negocio:saldo", "--resumo", "Saldo do ledger financeiro.").stdout
        self.assertIn("aviso: fonte em código não commitado", texto)
        antigo = f["commit"]
        rel = self.kg_json("verificar-fontes")
        self.assertEqual(rel["commitadas"], [])
        self.git("commit", "-qam", "saldo")
        rel = self.kg_json("verificar-fontes")
        f = self.no("regra-negocio:saldo")["fontes"][0]
        self.assertNotIn("naoCommitado", f)
        self.assertEqual(f["commit"], self.git("rev-parse", "HEAD"))
        self.assertNotEqual(f["commit"], antigo)
        self.assertEqual(rel["commitadas"], [{"id": "regra-negocio:saldo", "fonte": f"enginex-wallet:{SAQUE}",
                                              "commit": f["commit"]}])
        self.assertEqual(rel["suspeitos"], [])

    def test_arquivo_nao_rastreado_e_commit_com_outra_mudanca(self):
        novo = self.arquivo("internal/ledger/saldo.go")
        novo.parent.mkdir(parents=True)
        novo.write_text("package ledger\n", encoding="utf-8")
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Saldo", "--resumo", "r",
                "--fonte", "codigo:enginex-wallet:internal/ledger/saldo.go")
        self.assertIs(self.no("conceito:saldo")["fontes"][0]["naoCommitado"], True)
        novo.write_text("package ledger\n\nfunc Saldo() {}\n", encoding="utf-8")
        self.git("add", ".")
        self.git("commit", "-qm", "saldo")
        rel = self.kg_json("verificar-fontes")
        self.assertEqual([s["id"] for s in rel["suspeitos"]], ["conceito:saldo"])
        self.assertIs(self.no("conceito:saldo")["fontes"][0]["naoCommitado"], True, "conteúdo mudou: não confirma")

    def test_arquivo_ignorado_avisa_sem_marcar(self):
        (self.arquivo(".gitignore")).write_text("gerado/\n", encoding="utf-8")
        self.git("add", ".gitignore")
        self.git("commit", "-qm", "ignora gerado")
        gerado = self.arquivo("gerado/mock.go")
        gerado.parent.mkdir()
        gerado.write_text("package gerado\n", encoding="utf-8")
        no = self.kg_json("adicionar-no", "--tipo", "conceito", "--titulo", "Mock", "--resumo", "r",
                          "--fonte", "codigo:enginex-wallet:gerado/mock.go")
        self.assertNotIn("naoCommitado", self.no("conceito:mock")["fontes"][0], "ignorado não é 'commitado depois'")
        self.assertEqual(len(no["avisos"]), 1)
        self.assertIn("fonte ignorada pelo git: enginex-wallet:gerado/mock.go", no["avisos"][0])
        self.assertNotIn("avisos", self.no("conceito:mock"))
        self.assertEqual(self.kg_json("verificar-fontes")["commitadas"], [])

    def test_repositorio_sem_commits(self):
        repo = self.tmp / "enginex-projects" / "enginex-novo"
        repo.mkdir()
        subprocess.run(["git", "-C", str(repo), "init", "-q"], check=True)
        (repo / "main.go").write_text("package main\n", encoding="utf-8")
        no = self.kg_json("adicionar-no", "--tipo", "conceito", "--titulo", "Novo", "--resumo", "r",
                          "--fonte", "codigo:enginex-novo:main.go")
        f = self.no("conceito:novo")["fontes"][0]
        self.assertIs(f["naoCommitado"], True)
        self.assertNotIn("commit", f)
        self.assertTrue(any("não commitado" in a for a in no["avisos"]))
        git = ["git", "-C", str(repo), "-c", "user.email=t@t", "-c", "user.name=t"]
        subprocess.run(git + ["add", "."], check=True)
        subprocess.run(git + ["commit", "-qm", "init"], check=True)
        self.assertEqual(len(self.kg_json("verificar-fontes")["commitadas"]), 1)
        f = self.no("conceito:novo")["fontes"][0]
        self.assertNotIn("naoCommitado", f)
        self.assertEqual(len(f["commit"]), 40)

    def test_revalidar_recalcula_marcacao(self):
        self.criar_base()
        alvo = self.arquivo()
        alvo.write_text(alvo.read_text().replace("ErrKYCPendente", "ErrKYC"), encoding="utf-8")
        r = self.kg_json("revalidar", REGRA, "--resultado", "alterado")
        self.assertIs(self.no(REGRA)["fontes"][0]["naoCommitado"], True)
        self.assertTrue(any("não commitado" in a for a in r["avisos"]))
        self.git("commit", "-qam", "kyc")
        self.kg("revalidar", REGRA, "--resultado", "inalterado")
        self.assertNotIn("naoCommitado", self.no(REGRA)["fontes"][0])

    def test_canvas_com_fonte_nao_commitada_avisa(self):
        alvo = self.arquivo()
        alvo.write_text(alvo.read_text() + "\n// x\n", encoding="utf-8")
        doc = self.tmp / "doc.json"
        doc.write_text(json.dumps({"versao": 1, "titulo": "Saque", "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}]}),
                       encoding="utf-8")
        r = self.kg_json("canvas", "criar", "--de-json", str(doc), "--fonte", f"codigo:enginex-wallet:{SAQUE}")
        self.assertIs(r["canvas"]["fontes"][0]["naoCommitado"], True)
        self.assertTrue(any("não commitado" in a["mensagem"] for a in r["avisos"]))
        self.git("commit", "-qam", "x")
        self.kg("canvas", "verificar")
        c = self.kg_json("canvas", "mostrar", "saque")
        self.assertNotIn("naoCommitado", c["fontes"][0])
        self.assertEqual(c["fontes"][0]["commit"], self.git("rev-parse", "HEAD"))


class ConsultasTest(WorkspaceTeste):
    def preparar(self):
        self.env.update(KG_AGENTE="claude", KG_SESSAO="s-7f3a")
        self.criar_base()
        self.env.update(KG_AGENTE="codex", KG_SESSAO="s-91bc")
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Saque em lote", "--resumo", "Vários saques.",
                "--fonte", "conversa:x")
        self.kg("revalidar", REGRA, "--resultado", "inalterado", "--nota", "conferido", agora="2026-01-02T00:00:00Z")
        doc = self.tmp / "doc.json"
        doc.write_text(json.dumps({"versao": 1, "titulo": "Saque explicado",
                                   "blocos": [{"id": "a", "tipo": "markdown", "texto": "Como o saque funciona."}]}),
                       encoding="utf-8")
        self.kg("canvas", "criar", "--de-json", str(doc))

    def test_filtro_por_em_buscar_e_pendentes(self):
        self.preparar()
        ids = lambda *a: [r["id"] for r in self.kg_json("buscar", "saque", *a)["resultados"]]  # noqa: E731
        self.assertEqual(set(ids("--por", "claude")), {"servico:enginex-wallet", REGRA})
        self.assertEqual(set(ids("--por", "codex")), {"conceito:saque-em-lote", REGRA, "saque-explicado"},
                         "revalidar também é escrita do agente; canvases entram pelo autor")
        self.assertEqual(ids("--por", "cursor"), [])
        p = self.kg_json("pendentes", "--janela-dias", "30", "--por", "claude")
        self.assertEqual({i["id"] for i in p}, {"servico:enginex-wallet", REGRA, ARESTA})

    def test_saude_por_agente_e_sem_autoria(self):
        self.preparar()
        g = self.grafo()
        del next(n for n in g["nos"] if n["id"] == "conceito:saque-em-lote")["origem"]
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        s = self.kg_json("saude")
        self.assertEqual(s["porAgente"], {"claude": {"criados": 3, "revalidados": 0},
                                          "codex": {"criados": 0, "revalidados": 1}})
        self.assertEqual(s["semAutoria"], 1)
        self.assertIn("sem autoria: 1", self.kg("saude").stdout)

    def test_auditoria_de_uma_sessao(self):
        self.preparar()
        r = self.kg_json("sessao", "s-91bc")
        self.assertEqual(r["sessao"], "s-91bc")
        self.assertEqual([(i["natureza"], i["id"], i["operacao"], i["em"], i["por"]) for i in r["itens"]], [
            ("canvas", "saque-explicado", "criado", "2026-01-01T00:00:00Z", "codex"),
            ("no", "conceito:saque-em-lote", "criado", "2026-01-01T00:00:00Z", "codex"),
            ("no", REGRA, "revalidado", "2026-01-02T00:00:00Z", "codex"),
        ])
        self.assertEqual((r["itens"][2]["resultado"], r["itens"][2]["nota"]), ("inalterado", "conferido"))
        self.assertEqual(r["porOperacao"], {"criado": 2, "revalidado": 1})
        self.assertEqual(len(self.kg_json("sessao", "s-7f3a")["itens"]), 3)
        self.assertIn("Nada registrado", self.kg("sessao", "s-nada").stdout)
        self.assertIn(f"revalidado [no] {REGRA} por codex (inalterado) — conferido", self.kg("sessao", "s-91bc").stdout)


class MigracaoTest(WorkspaceTeste):
    def test_manutencao_completa_origem_desconhecida(self):
        self.criar_base()
        g = self.grafo()
        for item in g["nos"]:
            del item["origem"]
        for item in g["arestas"]:
            del item["procedencia"]
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        d = self.kg_json("validar")
        self.assertEqual(d["erros"], [])
        self.assertEqual(sum("rode 'kg manutencao'" in a for a in d["avisos"]), 3)
        m = self.kg_json("manutencao")
        self.assertEqual(sorted(m["origemCompletada"]), sorted(["servico:enginex-wallet", REGRA, ARESTA]))
        self.assertEqual(self.no(REGRA)["origem"], {"criadoPor": "desconhecido"})
        self.assertEqual(self.grafo()["arestas"][0]["procedencia"], {"criadoPor": "desconhecido"})
        d = self.kg_json("validar")
        self.assertEqual(d["erros"], [])
        self.assertFalse(any("manutencao" in a for a in d["avisos"]))
        self.assertEqual(self.kg_json("saude")["semAutoria"], 3)
        self.assertEqual(self.kg_json("manutencao")["origemCompletada"], [], "idempotente")

    def test_origem_malformada_e_erro(self):
        self.criar_base()
        g = self.grafo()
        g["nos"][0]["origem"] = {"sessao": "s-1"}
        g["arestas"][0]["procedencia"] = "claude"
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        d = self.kg_json("validar", esperar=1)
        self.assertTrue(any("sem 'criadoPor'" in e for e in d["erros"]))
        self.assertTrue(any("'procedencia' deve ser um objeto" in e for e in d["erros"]))
