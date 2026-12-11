import json
import shutil
import subprocess
import sys

from kg_apoio import AGORA, RAIZ_REAL, SCRIPT, WorkspaceTeste


class EstruturaTest(WorkspaceTeste):
    def test_grafo_inexistente_e_tratado_como_vazio(self):
        r = self.kg("buscar", "qualquer")
        self.assertIn("vazio", r.stdout)
        self.assertEqual(self.kg_json("saude")["nos"], 0)

    def test_no_valido_recebe_ciclo_inicial(self):
        self.criar_base()
        no = self.no("regra-negocio:saque-exige-kyc-aprovado")
        c = no["ciclo"]
        self.assertEqual((c["nivel"], c["sequenciaEstavel"], c["revisoes"], c["status"]), (0, 0, 0, "ativo"))
        self.assertEqual(c["criadoEm"], AGORA)
        self.assertEqual(c["proximaRevisao"], "2026-01-08T00:00:00Z")
        self.assertEqual(no["tags"], ["saque", "kyc"])

    def test_serializacao_estavel(self):
        self.criar_base()
        antes = self.bytes_grafo()
        self.kg("ligar", "servico:enginex-wallet", "aplica-regra", "regra-negocio:saque-exige-kyc-aprovado",
                "--descricao", "O serviço de saque valida o KYC antes de debitar o ledger.", "--proximidade", "0.9")
        self.kg("semear")
        self.kg("semear")
        depois_semear = self.bytes_grafo()
        self.kg("semear", agora="2026-01-02T00:00:00Z")
        self.assertEqual(depois_semear, self.bytes_grafo())
        sys.path.insert(0, str(SCRIPT.parent))
        from kglib import armazenamento
        texto = self.bytes_grafo().decode()
        self.assertEqual(armazenamento.serializar(json.loads(texto)), texto)
        self.assertNotEqual(antes, b"")

    def test_tipo_desconhecido_rejeitado(self):
        r = self.kg("adicionar-no", "--tipo", "banana", "--titulo", "X", "--resumo", "Y",
                    "--fonte", "conversa:sessão", esperar=1)
        self.assertIn("regra-negocio", r.stderr)
        self.assertFalse((self.dados / "graph.json").exists())

    def test_id_duplicado(self):
        self.criar_base()
        r = self.kg("adicionar-no", "--tipo", "servico", "--id", "servico:enginex-wallet", "--titulo", "w",
                    "--resumo", "w", "--fonte", "conversa:x", esperar=1)
        self.assertIn("atualizar-no", r.stderr)

    def test_resumo_longo_e_sem_fonte(self):
        r = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "a" * 281,
                    "--fonte", "conversa:x", esperar=1)
        self.assertIn("280", r.stderr)
        r = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "a", esperar=1)
        self.assertIn("fonte", r.stderr)

    def test_aresta_sem_descricao_ou_orfa(self):
        self.criar_base()
        antes = self.bytes_grafo()
        r = self.kg("ligar", "servico:enginex-wallet", "chama", "regra-negocio:saque-exige-kyc-aprovado",
                    "--descricao", "  ", esperar=1)
        self.assertIn("descricao", r.stderr)
        r = self.kg("ligar", "servico:enginex-wallet", "chama", "servico:inexistente", "--descricao", "x", esperar=1)
        self.assertIn("destino inexistente", r.stderr)
        r = self.kg("ligar", "servico:enginex-wallet", "gosta-de", "regra-negocio:saque-exige-kyc-aprovado",
                    "--descricao", "x", esperar=1)
        self.assertIn("depende-de", r.stderr)
        self.assertEqual(antes, self.bytes_grafo())

    def test_proximidade_padrao_e_id_deterministico(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Ledger", "--resumo", "Livro razão.",
                "--fonte", "conversa:sessão")
        self.kg("ligar", "conceito:ledger", "relacionado-a", "servico:enginex-wallet", "--descricao", "Base do wallet.")
        a = next(a for a in self.grafo()["arestas"] if a["origem"] == "conceito:ledger")
        self.assertEqual(a["proximidade"], 0.5)
        self.assertEqual(a["id"], "conceito:ledger|relacionado-a|servico:enginex-wallet")


class FontesTest(WorkspaceTeste):
    def test_hash_e_commit_registrados(self):
        self.criar_base()
        f = self.no("regra-negocio:saque-exige-kyc-aprovado")["fontes"][0]
        self.assertTrue(f["hash"].startswith("sha256:"))
        self.assertEqual(len(f["commit"]), 40)
        self.assertEqual(f["linhas"], [4, 8])

    def test_fonte_inexistente(self):
        r = self.kg("adicionar-no", "--tipo", "arquivo", "--titulo", "X", "--resumo", "Y",
                    "--fonte", "codigo:enginex-wallet:nao/existe.go", esperar=1)
        self.assertIn("nao/existe.go", r.stderr)

    def test_fonte_codigo_repo_na_raiz(self):
        repo = self.tmp / "crm-api"
        repo.mkdir()
        (repo / "service.json").write_text('{"name": "crm-api"}\n', encoding="utf-8")
        self.kg("adicionar-no", "--tipo", "servico", "--titulo", "crm-api",
                "--resumo", "API do CRM.", "--fonte", "codigo:crm-api:service.json")
        f = self.no("servico:crm-api")["fontes"][0]
        self.assertTrue(f["hash"].startswith("sha256:"))

    def test_fonte_env_proibida(self):
        r = self.kg("adicionar-no", "--tipo", "arquivo", "--titulo", "X", "--resumo", "Y",
                    "--fonte", "codigo:enginex-wallet:.env", esperar=1)
        self.assertIn(".env", r.stderr)

    def test_fonte_fora_do_workspace(self):
        r = self.kg("adicionar-no", "--tipo", "arquivo", "--titulo", "X", "--resumo", "Y",
                    "--fonte", "doc:../../etc/passwd", esperar=1)
        self.assertIn("fora do workspace", r.stderr)

    def test_acrescentar_fonte_sem_duplicar(self):
        self.criar_base()
        rid = "regra-negocio:saque-exige-kyc-aprovado"
        self.kg("atualizar-no", rid, "--fonte", "codigo:enginex-wallet:internal/withdraw/service.go:4-8")
        self.assertEqual(len(self.no(rid)["fontes"]), 1)
        self.kg("atualizar-no", rid, "--fonte", "pesquisa:https://example.com/kyc")
        self.assertEqual(len(self.no(rid)["fontes"]), 2)


class SegredosTest(WorkspaceTeste):
    def test_token_em_detalhes_rejeitado_sem_ecoar(self):
        token = "ghp_" + "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8"
        r = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "Y",
                    "--detalhes", f"use o token {token}", "--fonte", "conversa:x", esperar=1)
        self.assertIn("detalhes", r.stderr)
        self.assertNotIn(token, r.stderr)

    def test_segredo_confirmado_grava_e_validar_so_avisa(self):
        valor = "ghp_" + "Z9y8X7w6V5u4T3s2R1q0P9o8N7m6L5k4"
        args = ["adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "Y",
                "--detalhes", f"valor {valor}", "--fonte", "conversa:x"]
        r = self.kg(*args, esperar=1)
        self.assertIn("segredo-confirmado", r.stderr)
        self.assertNotIn(valor, r.stderr)
        self.kg(*args, "--segredo-confirmado")
        self.kg("validar")

    def test_padroes(self):
        from kglib.segredos import detectar
        positivos = [
            "-----BEGIN RSA PRIVATE KEY-----",
            "AKIAABCDEFGHIJKLMNOP",
            "password=Sup3rS3cret!",
            "DB_PASSWORD: enginexdev123",
            "DB_HOST=db\nDB_USER=app\nDB_NAME=wallet\n",
            "xoxb-1234567890-abcdef",
        ]
        negativos = [
            "o token: string é obrigatório",
            "password=<valor>",
            "secret = os.Getenv(\"X\")",
            "a senha é validada pelo enginex-auth",
            "token=accessToken",
            "Defina ENGINEX_WORKSPACE=~/src/enginex para o script.",
        ]
        for p in positivos:
            self.assertIsNotNone(detectar(p), p)
        for n in negativos:
            self.assertIsNone(detectar(n), n)


class EscritaTest(WorkspaceTeste):
    def test_atualizar_no_conta_como_alterado(self):
        self.criar_base()
        rid = "regra-negocio:saque-exige-kyc-aprovado"
        self.kg("atualizar-no", rid, "--resumo", "Saque exige KYC aprovado e conta ativa.", "--nota", "conta ativa")
        c = self.no(rid)["ciclo"]
        self.assertEqual(c["revisoes"], 1)
        self.assertEqual(c["historico"][-1]["resultado"], "alterado")
        r = self.kg("atualizar-no", rid, "--resumo", "Saque exige KYC aprovado e conta ativa.")
        self.assertIn("nada mudou", r.stdout)
        self.assertEqual(self.no(rid)["ciclo"]["revisoes"], 1)

    def test_de_json_pelo_stdin(self):
        dados = {"tipo": "fluxo", "titulo": "Fluxo de saque", "resumo": "Do pedido ao débito.",
                 "detalhes": "1. pede\n2. valida", "fontes": ["codigo:enginex-wallet:CLAUDE.md"]}
        self.kg("adicionar-no", "--de-json", "-", entrada=json.dumps(dados))
        self.assertEqual(self.no("fluxo:fluxo-de-saque")["detalhes"], "1. pede\n2. valida")

    def test_escritas_concorrentes(self):
        procs = [
            subprocess.Popen([sys.executable, str(SCRIPT), "adicionar-no", "--tipo", "conceito",
                              "--titulo", f"Conceito {i}", "--resumo", "r", "--fonte", "conversa:x"],
                             env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            for i in range(12)
        ]
        for p in procs:
            _, erro = p.communicate()
            self.assertEqual(p.returncode, 0, erro)
        ids = {n["id"] for n in self.grafo()["nos"]}
        self.assertEqual(ids, {f"conceito:conceito-{i}" for i in range(12)})


class ValidarTest(WorkspaceTeste):
    def test_grafo_valido(self):
        self.criar_base()
        r = self.kg("validar")
        self.assertIn("Grafo válido", r.stdout)

    def test_aresta_orfa_editada_a_mao(self):
        self.criar_base()
        g = self.grafo()
        g["nos"] = [n for n in g["nos"] if n["id"] != "servico:enginex-wallet"]
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        r = self.kg("validar", esperar=1)
        self.assertIn("origem ausente (servico:enginex-wallet)", r.stdout)
        self.assertIn("servico:enginex-wallet|aplica-regra", r.stdout)

    def test_ilhado_e_aviso(self):
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Solto", "--resumo", "r", "--fonte", "conversa:x")
        d = self.kg_json("validar")
        self.assertEqual(d["erros"], [])
        self.assertTrue(any("ilhado" in a for a in d["avisos"]))


class TarefaTest(WorkspaceTeste):
    def test_tarefa_marca_no_e_filtra_busca(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Fila de saque", "--resumo", "Resumo da fila.",
                "--tarefa", "PROJ-12", "--fonte", "pesquisa:ref-1", "--json")
        no = self.no("conceito:fila-de-saque")
        self.assertIn("tarefa-proj-12", no["tags"])
        achados = self.kg_json("buscar", "fila", "--tarefa", "proj-12")["resultados"]
        self.assertEqual([r["id"] for r in achados], ["conceito:fila-de-saque"])
        self.assertEqual(self.kg_json("buscar", "saque", "--tarefa", "outra")["resultados"], [])
        self.kg("atualizar-no", "regra-negocio:saque-exige-kyc-aprovado", "--tarefa", "PROJ-12")
        self.assertIn("tarefa-proj-12", self.no("regra-negocio:saque-exige-kyc-aprovado")["tags"])


POOL = ("--tipo", "conceito", "--id", "conceito:pool-de-dominios", "--titulo", "Pool de domínios por tenant",
        "--resumo", "Cada tenant tem um pool de domínios com um ativo e reservas prontas para troca.")
GEMEO = ("--tipo", "conceito", "--id", "conceito:pool-dominios-tenant", "--titulo", "Pool de domínios do tenant",
         "--resumo", "Cada tenant tem um pool de domínios: um ativo e reservas prontas para a troca.")
# similaridade 0.79 com POOL: criado com aviso e apontado na leitura (>= 0.75)
PARECIDO = ("--tipo", "conceito", "--id", "conceito:pool-de-reserva", "--titulo", "Pool de domínios de reserva",
            "--resumo", "Cada tenant tem domínios de reserva prontos para troca do ativo.")
# similaridade 0.72 com POOL: criado com aviso, mas abaixo do limiar de leitura
MODERADO = ("--tipo", "conceito", "--id", "conceito:dominios-de-reserva", "--titulo", "Domínios de reserva do tenant",
            "--resumo", "Reservas prontas assumem quando o domínio ativo do tenant cai.")


def erro_json(r):
    return json.loads(r.stderr)


class DuplicatasTest(WorkspaceTeste):
    def test_mesmo_conceito_com_outro_slug_e_recusado(self):
        self.kg("adicionar-no", *POOL, "--fonte", "conversa:a")
        antes = self.bytes_grafo()
        r = self.kg("adicionar-no", *GEMEO, "--fonte", "conversa:b", "--json", esperar=1)
        e = erro_json(r)
        self.assertEqual(e["codigo"], "NO_PROVAVEL_DUPLICADO")
        self.assertEqual(e["candidatos"][0]["id"], "conceito:pool-de-dominios")
        self.assertEqual(e["candidatos"][0]["titulo"], "Pool de domínios por tenant")
        self.assertGreaterEqual(e["candidatos"][0]["similaridade"], 0.85)
        self.assertIn("kg_atualizar_no", e["dica"])
        self.assertIn("distinto_de", e["dica"])
        self.assertEqual(self.bytes_grafo(), antes, "a recusa não altera o grafo")
        texto = self.kg("adicionar-no", *GEMEO, "--fonte", "conversa:b", esperar=1).stderr
        self.assertIn("parece duplicar conceito:pool-de-dominios", texto)

    def test_fato_distinto_declarado(self):
        self.kg("adicionar-no", *POOL, "--fonte", "conversa:a")
        antes = self.bytes_grafo()
        e = erro_json(self.kg("adicionar-no", *GEMEO, "--fonte", "conversa:b", "--distinto-de", "conceito:pool-de-dominios",
                              "--json", esperar=1))
        self.assertEqual((e["codigo"], e["caminho"]), ("DISTINCAO_SEM_NOTA", "nota"))
        e = erro_json(self.kg("adicionar-no", *GEMEO, "--fonte", "conversa:b", "--distinto-de", "conceito:nao-existe",
                              "--nota", "x", "--json", esperar=1))
        self.assertEqual(e["codigo"], "NO_NAO_ENCONTRADO")
        self.assertEqual(self.bytes_grafo(), antes)
        no = self.kg_json("adicionar-no", *GEMEO, "--fonte", "conversa:b", "--distinto-de", "conceito:pool-de-dominios",
                          "--nota", "este é o pool do tenant de homologação")
        self.assertNotIn("possiveisDuplicatas", no)
        novo, velho = self.no("conceito:pool-dominios-tenant"), self.no("conceito:pool-de-dominios")
        self.assertEqual(novo["distintoDe"], ["conceito:pool-de-dominios"])
        self.assertEqual(velho["distintoDe"], ["conceito:pool-dominios-tenant"])
        self.assertIn("homologação", novo["ciclo"]["historico"][-1]["nota"])
        # a distinção é classificação: o existente não é revalidado, mas registra quem mudou
        self.assertEqual((velho["ciclo"]["revisoes"], velho["ciclo"]["nivel"]), (0, 0))
        self.assertEqual(velho["ciclo"]["historico"][-1]["resultado"], "distinto")
        self.assertEqual(velho["origem"]["atualizadoPor"], "teste")
        # o par não volta a ser apontado
        self.assertNotIn("possiveisDuplicatas", self.kg_json("mostrar", "conceito:pool-de-dominios"))
        self.assertEqual(self.kg_json("manutencao", "--duplicatas")["duplicatas"], [])
        self.assertEqual(self.kg_json("validar")["erros"], [])

    def test_semelhanca_moderada_cria_com_aviso(self):
        from kglib import similaridade
        self.kg("adicionar-no", *POOL, "--fonte", "conversa:a")
        no = self.kg_json("adicionar-no", *MODERADO, "--fonte", "conversa:b")
        self.assertEqual(no["id"], "conceito:dominios-de-reserva")
        s = no["possiveisDuplicatas"][0]["similaridade"]
        self.assertTrue(similaridade.LIMIAR_AVISO <= s < similaridade.LIMIAR_RECUSA, s)
        self.assertEqual(no["possiveisDuplicatas"][0]["id"], "conceito:pool-de-dominios")
        self.assertTrue(any("possível duplicata: conceito:pool-de-dominios" in a for a in no["avisos"]))
        gravado = self.no("conceito:dominios-de-reserva")
        self.assertNotIn("possiveisDuplicatas", gravado)
        self.assertNotIn("avisos", gravado)
        texto = self.kg("adicionar-no", *PARECIDO, "--fonte", "conversa:c").stdout
        self.assertIn("aviso: possível duplicata", texto)

    def test_tipos_incompativeis_nao_se_comparam(self):
        self.kg("adicionar-no", *POOL, "--fonte", "conversa:a")
        no = self.kg_json("adicionar-no", "--tipo", "servico", "--id", "servico:pool-de-dominios", "--titulo", POOL[5],
                          "--resumo", POOL[7], "--fonte", "conversa:b")
        self.assertNotIn("possiveisDuplicatas", no)
        e = erro_json(self.kg("adicionar-no", "--tipo", "decisao", "--id", "decisao:pool-de-dominios", "--titulo", POOL[5],
                              "--resumo", POOL[7], "--fonte", "conversa:b", "--json", esperar=1))
        self.assertEqual(e["codigo"], "NO_PROVAVEL_DUPLICADO")

    def test_obsoleto_nao_bloqueia(self):
        self.kg("adicionar-no", *POOL, "--fonte", "conversa:a")
        self.kg("revalidar", "conceito:pool-de-dominios", "--resultado", "invalido")
        self.kg("adicionar-no", *GEMEO, "--fonte", "conversa:b")

    def test_mostrar_traz_possiveis_duplicatas_sem_gravar(self):
        self.kg("adicionar-no", *POOL, "--fonte", "conversa:a")
        self.kg("adicionar-no", *PARECIDO, "--fonte", "conversa:b")
        self.kg("adicionar-no", *MODERADO, "--fonte", "conversa:c")
        antes = self.bytes_grafo()
        d = self.kg_json("mostrar", "conceito:pool-de-dominios")
        self.assertEqual([x["id"] for x in d["possiveisDuplicatas"]], ["conceito:pool-de-reserva"])
        self.assertGreaterEqual(d["possiveisDuplicatas"][0]["similaridade"], 0.75)
        self.assertIn("possível duplicata: conceito:pool-de-reserva", self.kg("mostrar", "conceito:pool-de-dominios").stdout)
        self.assertEqual(self.bytes_grafo(), antes, "mostrar não grava o grafo")
        # 0.72 com o pool fica abaixo do limiar de leitura; 0.76 com o de reserva, não
        self.assertEqual([x["id"] for x in self.kg_json("mostrar", "conceito:dominios-de-reserva")["possiveisDuplicatas"]],
                         ["conceito:pool-de-reserva"])
        # distinção declarada depois, na atualização: classificação, não revalida
        self.kg("atualizar-no", "conceito:pool-de-dominios", "--distinto-de", "conceito:pool-de-reserva",
                "--nota", "reserva é outro conceito")
        self.assertNotIn("possiveisDuplicatas", self.kg_json("mostrar", "conceito:pool-de-dominios"))
        self.assertEqual(self.no("conceito:pool-de-dominios")["ciclo"]["revisoes"], 0)
        self.assertEqual(self.no("conceito:pool-de-reserva")["distintoDe"], ["conceito:pool-de-dominios"])
        e = erro_json(self.kg("atualizar-no", "conceito:pool-de-dominios", "--distinto-de", "conceito:dominios-de-reserva",
                              "--json", esperar=1))
        self.assertEqual(e["codigo"], "DISTINCAO_SEM_NOTA")

    def test_manutencao_lista_pares_ordenados(self):
        self.kg("adicionar-no", *POOL, "--fonte", "conversa:a")
        self.kg("adicionar-no", *PARECIDO, "--fonte", "conversa:b")
        self.kg("adicionar-no", *MODERADO, "--fonte", "conversa:c")
        d = self.kg_json("manutencao", "--duplicatas")
        self.assertEqual([(p["a"]["id"], p["b"]["id"]) for p in d["duplicatas"]],
                         [("conceito:pool-de-dominios", "conceito:pool-de-reserva"),
                          ("conceito:dominios-de-reserva", "conceito:pool-de-reserva")])
        sims = [p["similaridade"] for p in d["duplicatas"]]
        self.assertEqual(sims, sorted(sims, reverse=True))
        d = self.kg_json("manutencao", "--duplicatas", "--limiar", "0.6")
        self.assertEqual(len(d["duplicatas"]), 3)
        self.assertNotIn("duplicatas", self.kg_json("manutencao"))
        texto = self.kg("manutencao", "--duplicatas").stdout
        self.assertIn("possíveis duplicatas: 2", texto)
        self.assertIn("conceito:pool-de-dominios  ~  conceito:pool-de-reserva", texto)


class FusaoTest(WorkspaceTeste):
    def preparar(self):
        self.criar_base()
        self.kg("adicionar-no", *POOL, "--fonte", "conversa:a", "--tag", "dominios", "--apelido", "domain pool")
        self.kg("adicionar-no", *GEMEO, "--fonte", "conversa:b", "--fonte", "codigo:enginex-wallet:CLAUDE.md",
                "--tag", "tenant", "--apelido", "pool por tenant", "--distinto-de", "conceito:pool-de-dominios",
                "--nota", "achei que era outro")
        w, a, b = "servico:enginex-wallet", "conceito:pool-de-dominios", "conceito:pool-dominios-tenant"
        self.kg("ligar", b, "depende-de", w, "--descricao", "O pool vive no ledger.")
        self.kg("ligar", w, "relacionado-a", b, "--descricao", "Wallet usa o pool.", "--proximidade", "0.8",
                "--fonte", "conversa:aresta-b")
        self.kg("ligar", w, "relacionado-a", a, "--descricao", "Wallet consulta o pool.", "--proximidade", "0.4",
                "--fonte", "conversa:aresta-a")
        self.kg("ligar", a, "relacionado-a", b, "--descricao", "Parecidos.")
        return w, a, b

    def test_fundir_dois_nos(self):
        w, a, b = self.preparar()
        r = self.kg_json("fundir", a, b, "--nota", "mesmo fato", agora="2026-01-03T00:00:00Z")
        g = self.grafo()
        ids = [x["id"] for x in g["arestas"]]
        self.assertEqual(len(ids), len(set(ids)), "sem ids de aresta duplicados")
        arestas = {x["id"]: x for x in g["arestas"]}
        nos = {n["id"]: n for n in g["nos"]}
        # arestas do absorvido passaram ao mantido; a equivalente foi mesclada
        self.assertEqual(r["arestasMovidas"], [{"de": f"{b}|depende-de|{w}", "para": f"{a}|depende-de|{w}"}])
        self.assertEqual(r["arestasMescladas"], [{"de": f"{w}|relacionado-a|{b}", "para": f"{w}|relacionado-a|{a}"}])
        self.assertEqual(r["arestasObsoletas"], [f"{a}|relacionado-a|{b}"])
        movida = arestas[f"{a}|depende-de|{w}"]
        self.assertEqual((movida["origem"], movida["descricao"]), (a, "O pool vive no ledger."))
        self.assertIn(f"redirecionada de {b}|depende-de|{w}", movida["ciclo"]["historico"][-1]["nota"])
        self.assertEqual(movida["ciclo"]["revisoes"], 0, "redirecionar não revalida a aresta")
        self.assertEqual(movida["procedencia"]["atualizadoPor"], "teste")
        mesclada = arestas[f"{w}|relacionado-a|{a}"]
        self.assertEqual(mesclada["proximidade"], 0.8)
        self.assertEqual(sorted(f["referencia"] for f in mesclada["fontes"]), ["aresta-a", "aresta-b"])
        restantes_b = sorted(x for x in ids if b in x.split("|"))
        self.assertEqual(restantes_b, [f"{a}|relacionado-a|{b}", f"{a}|substitui|{b}"])
        self.assertEqual(arestas[f"{a}|relacionado-a|{b}"]["ciclo"]["status"], "obsoleto")
        self.assertEqual(arestas[f"{a}|substitui|{b}"]["ciclo"]["status"], "ativo")
        self.assertEqual(r["substitui"], f"{a}|substitui|{b}")
        # mantido: fontes, tags, apelidos mesclados; conta como revalidação 'alterado'
        m, x = nos[a], nos[b]
        self.assertEqual(len(m["fontes"]), 3)
        self.assertEqual(m["tags"], ["dominios", "tenant"])
        self.assertEqual(m["apelidos"], ["domain pool", "Pool de domínios do tenant", "pool por tenant"])
        h = m["ciclo"]["historico"][-1]
        self.assertEqual((h["resultado"], h["por"], h["sessao"]), ("alterado", "teste", "s-teste"))
        self.assertIn(f"fusão de {b} em {a}", h["nota"])
        self.assertIn("mesmo fato", h["nota"])
        self.assertEqual(m["ciclo"]["revisoes"], 1)
        self.assertEqual(m["ciclo"]["validadoEm"], "2026-01-03T00:00:00Z")
        self.assertNotIn("distintoDe", m)
        # absorvido: obsoleto, aponta o destino, não foi apagado
        self.assertEqual((x["ciclo"]["status"], x["fundidoEm"]), ("obsoleto", a))
        self.assertNotIn("distintoDe", x)
        self.assertEqual(x["origem"]["atualizadoPor"], "teste")
        d = self.kg_json("mostrar", b)
        self.assertEqual(d["fundidoEm"], a)
        self.assertNotIn("possiveisDuplicatas", d)
        self.assertIn(f"FUNDIDO EM: {a}", self.kg("mostrar", b).stdout)
        self.assertEqual(self.kg_json("validar")["erros"], [])
        self.assertEqual([n["id"] for n in self.kg_json("buscar", "pool", "dominios")["resultados"]], [a])

    def test_fusao_de_no_inexistente_ou_obsoleto_nao_altera(self):
        w, a, b = self.preparar()
        antes = self.bytes_grafo()
        e = erro_json(self.kg("fundir", a, "conceito:nao-existe", "--json", esperar=1))
        self.assertEqual((e["codigo"], e["caminho"]), ("NO_NAO_ENCONTRADO", "absorver"))
        self.assertIn("conceito:nao-existe", e["mensagem"])
        e = erro_json(self.kg("fundir", "conceito:nao-existe", b, "--json", esperar=1))
        self.assertEqual((e["codigo"], e["caminho"]), ("NO_NAO_ENCONTRADO", "manter"))
        e = erro_json(self.kg("fundir", a, a, "--json", esperar=1))
        self.assertEqual(e["codigo"], "FUSAO_MESMO_NO")
        self.assertEqual(self.bytes_grafo(), antes)
        self.kg("fundir", a, b)
        antes = self.bytes_grafo()
        e = erro_json(self.kg("fundir", a, b, "--json", esperar=1))
        self.assertEqual((e["codigo"], e["caminho"]), ("FUSAO_NO_OBSOLETO", "absorver"))
        self.assertIn(f"fundido em {a}", e["mensagem"])
        e = erro_json(self.kg("fundir", b, w, "--json", esperar=1))
        self.assertEqual((e["codigo"], e["caminho"]), ("FUSAO_NO_OBSOLETO", "manter"))
        self.assertIn(a, e["dica"])
        self.assertEqual(self.bytes_grafo(), antes)

    def test_no_extraido_nao_e_absorvido(self):
        w, a, b = self.preparar()
        g = self.grafo()
        for n in g["nos"]:
            if n["id"] == b:
                n["tags"].append("extraido")
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        antes = self.bytes_grafo()
        e = erro_json(self.kg("fundir", a, b, "--json", esperar=1))
        self.assertEqual((e["codigo"], e["caminho"]), ("FUSAO_NO_EXTRAIDO", "absorver"))
        self.assertIn(f"kg fundir {b} {a}", e["dica"])
        self.assertEqual(self.bytes_grafo(), antes)
        # no sentido inverso o extraído fica (e mantém a tag); o nó do agente é absorvido
        self.kg("fundir", b, a)
        self.assertIn("extraido", self.no(b)["tags"])
        self.assertEqual(self.no(a)["fundidoEm"], b)
class ConfigPropagacaoTest(WorkspaceTeste):
    """Spec ciclo-de-vida, "Propagação de suspeita a dependentes" (configuração no schema)."""

    def com_ciclo(self, **ciclo):
        caminho = self.dados / "schema.json"
        s = json.loads(caminho.read_text(encoding="utf-8"))
        s["ciclo"].update(ciclo)
        caminho.write_text(json.dumps(s), encoding="utf-8")

    def test_semente_declara_o_padrao(self):
        from kglib import ciclo
        semente = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))["ciclo"]
        self.assertEqual(semente["propagacao"], ciclo.PROPAGACAO_PADRAO)
        self.assertEqual(semente["profundidadePropagacao"], ciclo.PROFUNDIDADE_PADRAO)
        self.criar_base()
        self.assertIn("Grafo válido", self.kg("validar").stdout)

    def test_sem_configuracao_vale_o_padrao(self):
        from kglib import ciclo
        self.assertEqual(ciclo.config_propagacao({"ciclo": {}}), (ciclo.PROPAGACAO_PADRAO, 1))
        self.assertEqual(ciclo.config_propagacao({"ciclo": {"propagacao": {"chama": "ambos"}, "profundidadePropagacao": 2}}),
                         ({"chama": "ambos"}, 2))

    def test_tipo_desconhecido_falha(self):
        self.criar_base()
        self.com_ciclo(propagacao={"aplica-regra": "origem", "usa-muito": "origem"})
        r = self.kg("validar", esperar=1)
        self.assertIn("ciclo.propagacao: tipo de relação desconhecido: 'usa-muito'", r.stderr)

    def test_configuracoes_invalidas(self):
        for ciclo_cfg, trecho in (
                ({"propagacao": {"chama": "lado"}}, "direção inválida 'lado'"),
                ({"propagacao": ["chama"]}, "ciclo.propagacao deve ser um objeto"),
                ({"propagacao": {"relacionado-a": "ambos"}}, "'relacionado-a' não propaga"),
                ({"propagacao": {"parte-de": "origem"}}, "'parte-de' não propaga"),
                ({"profundidadePropagacao": -1}, "profundidadePropagacao deve ser um inteiro >= 0"),
                ({"profundidadePropagacao": True}, "profundidadePropagacao deve ser um inteiro >= 0"),
                ({"profundidadePropagacao": "1"}, "profundidadePropagacao deve ser um inteiro >= 0")):
            with self.subTest(ciclo_cfg):
                shutil.copy(RAIZ_REAL / "knowledge" / "schema.json", self.dados / "schema.json")
                self.com_ciclo(**ciclo_cfg)
                self.assertIn(trecho, self.kg("validar", esperar=1).stderr)
        shutil.copy(RAIZ_REAL / "knowledge" / "schema.json", self.dados / "schema.json")
        self.com_ciclo(propagacao={}, profundidadePropagacao=0)  # vazio e zero desligam a propagação, mas são válidos
        self.kg("validar")

    def test_campos_de_suspeita_no_ciclo(self):
        self.criar_base()
        regra = "regra-negocio:saque-exige-kyc-aprovado"
        ok = {"id": regra, "causa": "fonte alterada", "em": "2026-01-01T00:00:00Z"}
        for campos, trecho in (({"suspeitoPor": [dict(ok, id="conceito:nao-existe")]}, "cita item inexistente (conceito:nao-existe)"),
                               ({"suspeitoPor": "x"}, "deve ser uma lista de {id, causa, em}"),
                               ({"suspeitoPor": [regra]}, "[0] deve ser um objeto com 'id', 'causa' e 'em'"),
                               ({"suspeitoPor": [dict(ok, causa="palpite")]}, "[0]: causa inválida ('palpite')"),
                               ({"suspeitoPor": [dict(ok, em="ontem")]}, "[0].em: data inválida"),
                               ({"suspeitoPor": [dict(ok, por="")]}, "[0].por deve ser um texto não vazio"),
                               ({"suspeitoPor": [ok, ok]}, "[1]: origem repetida"),
                               ({"statusAntesSuspeita": "talvez"}, "'ciclo.statusAntesSuspeita' inválido ('talvez')")):
            with self.subTest(campos):
                g = self.grafo()
                for n in g["nos"]:
                    if n["id"] == "servico:enginex-wallet":
                        n["ciclo"].pop("suspeitoPor", None)
                        n["ciclo"].pop("statusAntesSuspeita", None)
                        n["ciclo"].update(campos)
                (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
                erros = self.kg_json("validar", esperar=1)["erros"]
                self.assertTrue(any(trecho in e for e in erros), erros)
        self.kg("revalidar", regra, "--resultado", "alterado")  # grava suspeitoPor/statusAntesSuspeita válidos
        self.kg("revalidar", "servico:enginex-wallet", "--resultado", "inalterado")
        self.kg("revalidar", regra, "--resultado", "alterado")
        self.assertEqual(self.kg_json("validar")["erros"], [])
