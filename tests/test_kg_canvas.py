import json
import sys

from kg_apoio import RAIZ_REAL, WorkspaceTeste

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import canvas_dsl  # noqa: E402
from kglib.canvas_dsl import ErroDSL  # noqa: E402

FIXTURES = RAIZ_REAL / "tests" / "fixtures" / "canvas"


def doc(**extra):
    base = {"versao": 1, "titulo": "Fluxo de saque", "blocos": [{"id": "intro", "tipo": "markdown", "texto": "Olá"}]}
    base.update(extra)
    return base


def erro(documento, **kw):
    try:
        canvas_dsl.validar_documento(documento, **kw)
    except ErroDSL as e:
        return e
    raise AssertionError("esperava ErroDSL")


class DSLTest(WorkspaceTeste):
    def test_minimo_valido(self):
        self.assertIsInstance(canvas_dsl.validar_documento(doc()), list)

    def test_todos_os_blocos_do_nucleo(self):
        d = json.loads((FIXTURES / "nucleo.json").read_text(encoding="utf-8"))
        tipos = set()

        def coletar(bs):
            for b in bs:
                tipos.add(b["tipo"])
                coletar(b.get("blocos", []))
                for a in b.get("abas", []) + [i for i in b.get("itens", []) if isinstance(i, dict) and "blocos" in i]:
                    coletar(a["blocos"])
        coletar(d.get("blocos", []))
        for s in d.get("secoes", []):
            coletar(s.get("blocos", []))
        nucleo = {"markdown", "cabecalho", "destaque", "aviso", "lista", "checklist", "tabela", "codigo", "metrica",
                  "cartoes", "etapas", "comparacao", "abas", "sanfona", "arvore", "grade", "grafo"}
        self.assertEqual(nucleo - tipos, set())
        canvas_dsl.validar_documento(d)

    def test_campo_desconhecido(self):
        e = erro(doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "x", "estilo": "color:red"}]))
        self.assertEqual((e.codigo, e.caminho), ("DSL_ESQUEMA_INVALIDO", "blocos[0].estilo"))
        self.assertIn("texto", e.dica)

    def test_campo_do_sistema(self):
        e = erro(doc(revisao=7))
        self.assertEqual((e.codigo, e.caminho), ("DSL_CAMPO_DO_SISTEMA", "revisao"))

    def test_tipo_desconhecido(self):
        e = erro(doc(blocos=[{"id": "a", "tipo": "video"}]))
        self.assertEqual(e.caminho, "blocos[0].tipo")
        self.assertIn("markdown", e.dica)

    def test_tabela_irregular(self):
        e = erro(doc(blocos=[{"id": "t", "tipo": "tabela", "colunas": ["a", "b"], "linhas": [["1", "2", "3"]]}]))
        self.assertEqual(e.caminho, "blocos[0].linhas[0]")
        self.assertIn("2", e.dica)

    def test_id_duplicado_em_filho(self):
        e = erro(doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "x"},
                             {"id": "abas", "tipo": "abas", "abas": [
                                 {"id": "um", "titulo": "Um", "blocos": [{"id": "a", "tipo": "markdown", "texto": "y"}]},
                                 {"id": "dois", "titulo": "Dois", "blocos": [{"id": "b", "tipo": "markdown", "texto": "z"}]}]}]))
        self.assertEqual(e.codigo, "DSL_ID_DUPLICADO")
        self.assertEqual(e.caminho, "blocos[1].abas[0].blocos[0].id")

    def test_documento_vazio(self):
        e = erro({"versao": 1, "titulo": "x", "blocos": []})
        self.assertEqual(e.codigo, "DSL_ESQUEMA_INVALIDO")
        self.assertIn("bloco", e.dica)

    def test_limites(self):
        grande = doc(blocos=[{"id": "m", "tipo": "markdown", "texto": "x" * 20000}] +
                     [{"id": f"m{i}", "tipo": "markdown", "texto": "y" * 19000} for i in range(30)])
        self.assertEqual(erro(grande).codigo, "DSL_LIMITE_EXCEDIDO")
        self.assertEqual(erro(doc(blocos=[{"id": "m", "tipo": "metrica", "rotulo": "x", "valor": float("nan")}])).codigo,
                         "DSL_ESQUEMA_INVALIDO")
        muitos = doc(blocos=[{"id": f"b{i}", "tipo": "markdown", "texto": "x"} for i in range(201)])
        self.assertEqual(erro(muitos).codigo, "DSL_LIMITE_EXCEDIDO")

    def test_versao(self):
        self.assertEqual(erro(doc(versao=2)).codigo, "DSL_VERSAO_NAO_SUPORTADA")

    def test_segredo_sem_valor(self):
        token = "ghp_" + "a1B2" * 9
        e = erro(doc(blocos=[{"id": "c", "tipo": "codigo", "codigo": f"export T={token}"}]))
        self.assertEqual((e.codigo, e.caminho), ("DSL_SEGREDO", "blocos[0].codigo"))
        self.assertNotIn(token, str(e))

    def test_grafo_referencia(self):
        e = erro(doc(blocos=[{"id": "g", "tipo": "grafo", "nos": ["servico:nao-existe"]}]), nos_existentes=set())
        self.assertEqual((e.codigo, e.caminho), ("DSL_REFERENCIA_INVALIDA", "blocos[0].nos[0]"))

    def test_trilha_valida_e_erros_de_referencia_com_caminho(self):
        passos = [{"id": "inicio", "canvas": "alvo", "secao": "visao", "porque": "Contextualiza o tema.", "minutos": 5},
                  {"id": "decisao", "no": "conceito:decisao", "porque": "Resume a decisão."}]
        args = {"canvases": {"alvo": {"visao"}}, "canvas_id": "trilha",
                "canvases_info": {"alvo": {"id": "alvo"}}, "nos_existentes": {"conceito:decisao"},
                "nos_info": {"conceito:decisao": {"ciclo": {"status": "ativo"}}}, "dominios": {"carteira"}}
        self.assertIsInstance(canvas_dsl.validar_documento(doc(trilha={
            "publico": "iniciante", "dominio": "carteira", "passos": passos}), **args), list)
        casos = [
            ({"id": "x", "canvas": "alvo", "no": "conceito:decisao", "porque": "x"}, "DSL_ESQUEMA_INVALIDO", "trilha.passos[0]"),
            ({"id": "x", "canvas": "alvo", "secao": "sumida", "porque": "x"}, "DSL_REFERENCIA_INVALIDA", "trilha.passos[0].secao"),
            ({"id": "x", "canvas": "trilha", "porque": "x"}, "DSL_REFERENCIA_INVALIDA", "trilha.passos[0].canvas"),
            ({"id": "x", "no": "conceito:obsoleto", "porque": "x"}, "DSL_REFERENCIA_INVALIDA", "trilha.passos[0].no"),
        ]
        for passo, codigo, caminho in casos:
            trilha = {"publico": "intermediario", "passos": [passo, {"id": "fim", "canvas": "alvo", "porque": "x"}]}
            contexto = dict(args, nos_existentes={"conceito:decisao", "conceito:obsoleto"},
                            nos_info={"conceito:obsoleto": {"ciclo": {"status": "obsoleto"}}},
                            canvases_info={"alvo": {"id": "alvo"}, "trilha": {"id": "trilha", "trilha": {}}})
            e = erro(doc(trilha=trilha), **contexto)
            self.assertEqual((e.codigo, e.caminho), (codigo, caminho))
        e = erro(doc(trilha={"publico": "iniciante", "passos": [
            {"id": "x", "canvas": "alvo", "porque": "x"}, {"id": "x", "no": "conceito:decisao", "porque": "x"}]}), **args)
        self.assertEqual((e.codigo, e.caminho), ("DSL_ID_DUPLICADO", "trilha.passos[1].id"))
        e = erro(doc(trilha={"publico": "iniciante", "dominio": "inexistente", "passos": passos}), **args)
        self.assertEqual((e.codigo, e.caminho), ("DSL_REFERENCIA_INVALIDA", "trilha.dominio"))

    def test_avisos_de_qualidade(self):
        avisos = canvas_dsl.validar_documento(doc(blocos=[{"id": "c", "tipo": "cartoes", "itens": [
            {"titulo": "Ledger"}, {"titulo": "ledger"}]}]))
        caminhos = [a["caminho"] for a in avisos]
        self.assertIn("blocos[0].itens[1]", caminhos)
        self.assertIn("nos", caminhos)


class CanvasCLITest(WorkspaceTeste):
    def escrever(self, nome, conteudo):
        p = self.tmp / nome
        p.write_text(json.dumps(conteudo, ensure_ascii=False), encoding="utf-8")
        return str(p)

    def arquivo(self, cid):
        return self.dados / "canvas" / f"{cid}.json"

    def criar(self, documento=None, *extra, **kw):
        return self.kg_json("canvas", "criar", "--de-json", self.escrever("doc.json", documento or doc()), *extra, **kw)

    def test_criar_com_autoria_e_id_derivado(self):
        self.criar_base()
        env_antes = dict(self.env)
        self.env["KG_AGENTE"] = "codex"
        r = self.criar(None, "--nota", "primeira versão", "--no", "servico:enginex-wallet")
        self.env = env_antes
        c = r["canvas"]
        self.assertEqual((c["id"], c["revisao"], c["criadoPor"], c["atualizadoPor"]), ("fluxo-de-saque", 1, "codex", "codex"))
        self.assertEqual(c["historico"], [{"revisao": 1, "em": "2026-01-01T00:00:00Z", "por": "codex", "sessao": "s-teste",
                                          "nota": "primeira versão"}])
        self.assertTrue(self.arquivo("fluxo-de-saque").is_file())
        self.assertIn("servico:enginex-wallet", c["impressoes"])
        # serialização determinística
        texto = self.arquivo("fluxo-de-saque").read_text(encoding="utf-8")
        self.assertEqual(texto, json.dumps(json.loads(texto), ensure_ascii=False, indent=2, sort_keys=True) + "\n")

    def test_trilha_aparece_no_indice_e_canvas_listar_retorna_referencias(self):
        self.criar_base()
        alvo = {"versao": 1, "titulo": "Canvas alvo", "secoes": [
            {"id": "visao", "titulo": "Visão", "blocos": [{"id": "intro", "tipo": "markdown", "texto": "Intro"}]}]}
        trilha = doc(titulo="Trilha de carteira", trilha={"publico": "iniciante", "dominio": "carteira", "passos": [
            {"id": "passo-1", "canvas": "canvas-alvo", "secao": "visao", "porque": "Comece pelo fluxo.", "minutos": 7},
            {"id": "passo-2", "no": "servico:enginex-wallet", "porque": "Entenda o serviço."}]})
        self.criar(alvo)
        self.kg_json("canvas", "criar", "--id", "trilha-carteira", "--de-json",
                     self.escrever("trilha.json", trilha))
        outra_trilha = doc(titulo="Trilha da regra", trilha={"publico": "avancado", "passos": [
            {"id": "passo-regra", "no": "regra-negocio:saque-exige-kyc-aprovado", "porque": "Leia a regra."},
            {"id": "passo-canvas", "canvas": "canvas-alvo", "porque": "Confira o fluxo."}]})
        self.kg_json("canvas", "criar", "--id", "trilha-regra", "--de-json",
                     self.escrever("outra-trilha.json", outra_trilha))
        indice = self.kg_json("canvas", "listar")
        resumo = next(c for c in indice if c["id"] == "trilha-carteira")
        self.assertEqual(resumo["tipo"], "trilha")
        self.assertEqual(resumo["trilha"], {"publico": "iniciante", "dominio": "carteira", "passos": 2, "minutos": 7})
        self.assertEqual(resumo["trilhasReferenciando"], [])
        alvo_resumo = next(c for c in indice if c["id"] == "canvas-alvo")
        self.assertEqual(alvo_resumo["trilhasReferenciando"], [
            {"id": "trilha-carteira", "titulo": "Trilha de carteira"},
            {"id": "trilha-regra", "titulo": "Trilha da regra"},
        ])
        por_no = self.kg_json("canvas", "listar", "--no", "servico:enginex-wallet")
        self.assertIn("trilha-carteira", [c["id"] for c in por_no])
        self.assertNotIn("trilha-regra", [c["id"] for c in por_no])

    def test_trilha_fica_desatualizada_quando_canvas_ou_secao_some(self):
        alvo = doc(secoes=[{"id": "visao", "titulo": "Visão",
                            "blocos": [{"id": "intro", "tipo": "markdown", "texto": "Intro"}]}])
        alvo.pop("blocos")
        trilha = doc(trilha={"publico": "iniciante", "passos": [
            {"id": "p1", "canvas": "alvo", "secao": "visao", "porque": "Comece aqui."},
            {"id": "p2", "canvas": "alvo", "porque": "Depois veja tudo."}]})
        self.criar(alvo, "--id", "alvo")
        self.kg_json("canvas", "criar", "--id", "trilha-x", "--de-json", self.escrever("t.json", trilha))
        patch = self.escrever("p.json", {"secoes": [{"id": "outra", "titulo": "Outra",
                                                       "blocos": [{"id": "intro", "tipo": "markdown", "texto": "Outro"}]}]})
        self.kg_json("canvas", "atualizar", "alvo", "--revisao", "1", "--de-json", patch)
        r = self.kg_json("canvas", "verificar")
        trilha_atualizada = next(x for x in r["desatualizados"] if x["id"] == "trilha-x")
        self.assertEqual(trilha_atualizada["divergencias"], ["passo 1: seção removida: visao (alvo)"])
        self.kg("canvas", "remover", "alvo", "--revisao", "2")
        r = self.kg_json("canvas", "verificar")
        trilha_atualizada = next(x for x in r["desatualizados"] if x["id"] == "trilha-x")
        self.assertIn("passo 1: canvas removido: alvo", trilha_atualizada["divergencias"])
        self.assertIn("passo 2: canvas removido: alvo", trilha_atualizada["divergencias"])

    def test_canvas_referenciado_desatualizado_sinaliza_passo_sem_invalidar_trilha(self):
        self.criar_base()
        alvo = doc(nos=["servico:enginex-wallet"])
        trilha = doc(trilha={"publico": "intermediario", "passos": [
            {"id": "p1", "canvas": "alvo", "porque": "Leia o serviço."},
            {"id": "p2", "no": "servico:enginex-wallet", "porque": "Veja o nó."}]})
        self.criar(alvo, "--id", "alvo")
        self.kg_json("canvas", "criar", "--id", "trilha-x", "--de-json", self.escrever("t.json", trilha))
        self.kg("atualizar-no", "servico:enginex-wallet", "--resumo", "Resumo atualizado.")
        r = self.kg_json("canvas", "verificar")
        self.assertIn("alvo", [x["id"] for x in r["desatualizados"]])
        self.assertNotIn("trilha-x", [x["id"] for x in r["desatualizados"]])
        indice = self.kg_json("canvas", "listar")
        resumo = next(c for c in indice if c["id"] == "trilha-x")
        self.assertEqual(resumo["estado"], "atual")
        self.assertEqual(resumo["passosCanvasDesatualizados"], [{"passo": 1, "canvas": "alvo"}])

    def test_no_obsoleto_em_passo_desatualiza_a_trilha(self):
        self.criar_base()
        trilha = doc(trilha={"publico": "iniciante", "passos": [
            {"id": "p1", "no": "servico:enginex-wallet", "porque": "Leia o serviço."},
            {"id": "p2", "no": "regra-negocio:saque-exige-kyc-aprovado", "porque": "Leia a regra."}]})
        self.kg_json("canvas", "criar", "--id", "trilha-no", "--de-json", self.escrever("t.json", trilha))
        grafo = self.grafo()
        no = next(n for n in grafo["nos"] if n["id"] == "servico:enginex-wallet")
        no["ciclo"]["status"] = "obsoleto"
        (self.dados / "graph.json").write_text(json.dumps(grafo, ensure_ascii=False), encoding="utf-8")
        r = self.kg_json("canvas", "verificar")
        desatualizada = next(x for x in r["desatualizados"] if x["id"] == "trilha-no")
        self.assertIn("passo 1: nó obsoleto: servico:enginex-wallet", desatualizada["divergencias"])

    def test_historico_com_sessao_e_autoria_obrigatoria(self):
        self.env.pop("KG_AGENTE")
        r = self.kg("canvas", "criar", "--de-json", self.escrever("doc.json", doc()), "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "AUTORIA_AUSENTE")
        self.assertFalse(self.arquivo("fluxo-de-saque").exists(), "nada de 'desconhecido' em escrita nova")
        self.env.pop("KG_SESSAO")
        c = self.criar(None, "--por", "codex")["canvas"]
        sessao = c["historico"][0]["sessao"]
        self.assertRegex(sessao, r"^s-[0-9a-f]{8}$")
        self.assertEqual((c["criadoPor"], c["historico"][0]["por"]), ("codex", "codex"))
        patch = self.escrever("p.json", {"descricao": "d"})
        r = self.kg("canvas", "atualizar", "fluxo-de-saque", "--revisao", "1", "--de-json", patch, "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "AUTORIA_AUSENTE")
        self.env["KG_SESSAO"] = "s-91bc"
        c = self.kg_json("canvas", "atualizar", "fluxo-de-saque", "--revisao", "1", "--de-json", patch, "--por", "cursor")["canvas"]
        self.assertEqual([(h["por"], h["sessao"]) for h in c["historico"]], [("codex", sessao), ("cursor", "s-91bc")])
        r = self.kg("canvas", "remover", "fluxo-de-saque", "--revisao", "2", "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "AUTORIA_AUSENTE")
        self.assertTrue(self.arquivo("fluxo-de-saque").exists())
        self.kg("canvas", "remover", "fluxo-de-saque", "--revisao", "2", "--por", "cursor")
        self.assertFalse(self.arquivo("fluxo-de-saque").exists())

    def test_id_ja_existe(self):
        self.criar()
        r = self.kg("canvas", "criar", "--de-json", self.escrever("d.json", doc()), "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "CANVAS_JA_EXISTE")
        self.assertIn("atualizar", json.loads(r.stderr)["dica"])

    def test_erro_json_e_texto(self):
        r = self.kg("canvas", "criar", "--de-json", self.escrever("d.json", doc(revisao=3)), "--json", esperar=1)
        e = json.loads(r.stderr)
        self.assertEqual(set(e), {"codigo", "mensagem", "caminho", "dica"})
        r = self.kg("canvas", "criar", "--de-json", self.escrever("d.json", doc(revisao=3)), esperar=1)
        self.assertTrue(r.stderr.startswith("erro: "))

    def test_revisao_otimista_e_conflito(self):
        self.criar()
        patch = self.escrever("p.json", {"descricao": "Como o saque valida o KYC."})
        a = self.kg_json("canvas", "atualizar", "fluxo-de-saque", "--revisao", "1", "--de-json", patch, "--por", "a")
        self.assertEqual(a["canvas"]["revisao"], 2)
        r = self.kg("canvas", "atualizar", "fluxo-de-saque", "--revisao", "1", "--de-json", patch, "--json", esperar=1)
        e = json.loads(r.stderr)
        self.assertEqual(e["codigo"], "CANVAS_REVISAO_CONFLITANTE")
        self.assertIn("2", e["mensagem"])

    def test_patch_invalido_nao_grava(self):
        self.criar()
        antes = self.arquivo("fluxo-de-saque").read_bytes()
        patch = self.escrever("p.json", {"blocos": [{"id": "a", "tipo": "markdown", "texto": "x"},
                                                    {"id": "a", "tipo": "markdown", "texto": "y"}]})
        r = self.kg("canvas", "atualizar", "fluxo-de-saque", "--revisao", "1", "--de-json", patch, "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "DSL_ID_DUPLICADO")
        self.assertEqual(self.arquivo("fluxo-de-saque").read_bytes(), antes)

    def test_patch_sem_mudanca_e_remocao_de_campo(self):
        self.criar(doc(descricao="d"))
        r = self.kg_json("canvas", "atualizar", "fluxo-de-saque", "--revisao", "1",
                         "--de-json", self.escrever("p.json", {"descricao": "d"}))
        self.assertFalse(r["mudou"])
        self.assertEqual(r["canvas"]["revisao"], 1)
        r = self.kg_json("canvas", "atualizar", "fluxo-de-saque", "--revisao", "1",
                         "--de-json", self.escrever("p.json", {"descricao": None}))
        self.assertNotIn("descricao", r["canvas"])
        r = self.kg("canvas", "atualizar", "fluxo-de-saque", "--revisao", "2", "--json",
                    "--de-json", self.escrever("p.json", {"titulo": None}), esperar=1)
        self.assertEqual(json.loads(r.stderr)["caminho"], "titulo")

    def test_fontes_com_hash(self):
        r = self.criar(None, "--fonte", "codigo:enginex-wallet:internal/withdraw/service.go:4-8")
        f = r["canvas"]["fontes"][0]
        self.assertTrue(f["hash"].startswith("sha256:"))
        self.assertEqual(f["linhas"], [4, 8])
        self.assertIn("commit", f)
        r = self.kg("canvas", "criar", "--id", "outro", "--de-json", self.escrever("d.json", doc()), "--json",
                    "--fonte", "codigo:enginex-wallet:.env", esperar=1)
        self.assertEqual(json.loads(r.stderr)["caminho"], "fontes[0]")

    def test_desatualizacao_por_no_e_por_fonte(self):
        self.criar_base()
        self.criar(doc(nos=["servico:enginex-wallet", "regra-negocio:saque-exige-kyc-aprovado"]),
                   "--fonte", "codigo:enginex-wallet:internal/withdraw/service.go:4-8")
        self.assertEqual(self.kg_json("canvas", "verificar")["desatualizados"], [])
        self.kg("atualizar-no", "servico:enginex-wallet", "--resumo", "Ledger financeiro e saldos.")
        rel = self.kg_json("canvas", "verificar")
        self.assertEqual(rel["desatualizados"][0]["divergencias"], ["nó alterado: servico:enginex-wallet"])
        c = self.kg_json("canvas", "mostrar", "fluxo-de-saque")
        self.assertEqual(c["estado"], "desatualizado")
        # fonte alterada
        alvo = self.tmp / "enginex-projects" / "enginex-wallet" / "internal" / "withdraw" / "service.go"
        alvo.write_text(alvo.read_text().replace("Aprovado", "Liberado"), encoding="utf-8")
        rel = self.kg_json("canvas", "verificar")
        self.assertTrue(any(d.startswith("fonte alterada") for d in rel["desatualizados"][0]["divergencias"]))
        # revisar recalcula e volta a atual
        r = self.kg_json("canvas", "atualizar", "fluxo-de-saque", "--revisao", str(c["revisao"]), "--revisar")
        self.assertEqual(r["canvas"]["estado"], "atual")
        self.assertEqual(self.kg_json("canvas", "verificar")["desatualizados"], [])

    def test_no_removido(self):
        self.criar_base()
        self.criar(doc(nos=["servico:enginex-wallet"]))
        g = self.grafo()
        g["nos"] = [n for n in g["nos"] if n["id"] != "servico:enginex-wallet"]
        g["arestas"] = []
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        rel = self.kg_json("canvas", "verificar")
        self.assertEqual(rel["desatualizados"][0]["divergencias"], ["nó removido: servico:enginex-wallet"])

    def test_no_fundido_desatualiza_canvas(self):
        self.criar_base()
        a, b = "conceito:fila-de-saque", "conceito:fila-saques-pendentes"
        self.kg("adicionar-no", "--tipo", "conceito", "--id", a, "--titulo", "Fila de saque",
                "--resumo", "Saques aguardam aprovação manual numa fila.", "--fonte", "conversa:a")
        self.kg("adicionar-no", "--tipo", "conceito", "--id", b, "--titulo", "Fila de saques pendentes",
                "--resumo", "Saques ficam numa fila até a aprovação manual.", "--fonte", "conversa:b",
                "--distinto-de", a, "--nota", "teste")
        self.criar(doc(nos=[b, "servico:enginex-wallet"]), "--id", "pelo-topo")
        self.criar(doc(blocos=[{"id": "g", "tipo": "grafo", "nos": [b]}]), "--id", "pelo-bloco")
        self.criar(doc(nos=[a]), "--id", "pelo-mantido")
        self.assertEqual(self.kg_json("canvas", "verificar")["desatualizados"], [])
        antes = {c: self.arquivo(c).read_bytes() for c in ("pelo-topo", "pelo-bloco", "pelo-mantido")}
        self.kg("fundir", a, b)
        self.assertEqual({c: self.arquivo(c).read_bytes() for c in antes}, antes, "a fusão não reescreve canvases")
        rel = self.kg_json("canvas", "verificar")
        por_id = {d["id"]: d["divergencias"] for d in rel["desatualizados"]}
        esperado = [f"nó fundido: {b} → {a} (troque a referência pelo nó mantido)"]
        self.assertEqual(por_id, {"pelo-topo": esperado, "pelo-bloco": esperado})
        self.assertEqual(self.kg_json("canvas", "mostrar", "pelo-topo")["estado"], "desatualizado")
        # o canvas continua válido (o absorvido existe) e volta a atual ao trocar a referência
        c = self.kg_json("canvas", "mostrar", "pelo-topo")
        self.kg_json("canvas", "atualizar", "pelo-topo", "--revisao", str(c["revisao"]),
                     "--de-json", self.escrever("p.json", {"nos": [a, "servico:enginex-wallet"]}))
        self.assertNotIn("pelo-topo", {d["id"] for d in self.kg_json("canvas", "verificar")["desatualizados"]})

    def test_listar_buscar_mostrar_no(self):
        self.criar_base()
        self.criar(doc(titulo="Validação de saque", tags=["Saque"], nos=["servico:enginex-wallet"]))
        self.criar(doc(titulo="Outro assunto"), "--id", "outro")
        ids = [r["id"] for r in self.kg_json("canvas", "listar", "--no", "servico:enginex-wallet")]
        self.assertEqual(ids, ["validacao-de-saque"])
        self.assertEqual([r["id"] for r in self.kg_json("canvas", "buscar", "validacao")], ["validacao-de-saque"])
        self.assertEqual([r["id"] for r in self.kg_json("canvas", "listar", "--tag", "saque")], ["validacao-de-saque"])
        d = self.kg_json("mostrar", "servico:enginex-wallet")
        self.assertEqual(d["canvases"][0]["id"], "validacao-de-saque")
        self.assertIn("canvas: validacao-de-saque", self.kg("mostrar", "servico:enginex-wallet").stdout)

    def test_mostrar_sem_canvases_inalterado(self):
        self.criar_base()
        texto = self.kg("mostrar", "servico:enginex-wallet").stdout
        self.assertNotIn("canvas", texto)
        self.assertEqual(self.kg_json("mostrar", "servico:enginex-wallet")["canvases"], [])

    def test_validar_sem_gravar_e_remover(self):
        r = self.kg_json("canvas", "validar", "--de-json", self.escrever("d.json", doc()))
        self.assertTrue(r["valido"])
        self.assertFalse((self.dados / "canvas" / "fluxo-de-saque.json").exists())
        self.criar()
        self.assertEqual(self.kg_json("canvas", "validar")[0]["valido"], True)
        r = self.kg("canvas", "remover", "fluxo-de-saque", "--revisao", "9", "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "CANVAS_REVISAO_CONFLITANTE")
        self.kg("canvas", "remover", "fluxo-de-saque", "--revisao", "1")
        self.assertFalse(self.arquivo("fluxo-de-saque").exists())

    def test_apoio_suspeito_calculado_na_leitura(self):
        """Spec conhecimento-canvas/armazenamento, "Apoio suspeito do canvas"."""
        self.criar_base()
        regra = "regra-negocio:saque-exige-kyc-aprovado"
        self.criar(doc(nos=["servico:enginex-wallet", regra]), "--id", "carteira-saque")
        # nada suspeito: lista vazia
        self.assertEqual(self.kg_json("canvas", "listar")[0]["apoioSuspeito"], [])
        self.assertEqual(self.kg_json("canvas", "mostrar", "carteira-saque")["apoioSuspeito"], [])
        antes = self.arquivo("carteira-saque").read_bytes()
        self.kg("revalidar", regra, "--resultado", "alterado")  # o wallet fica suspeito por propagação
        esperado = [{"id": "servico:enginex-wallet", "titulo": "enginex-wallet", "divergencias": ["dependencia: " + regra]}]
        r = self.kg_json("canvas", "listar")[0]
        self.assertEqual((r["apoioSuspeito"], r["estado"], r["revisao"]), (esperado, "atual", 1))
        c = self.kg_json("canvas", "mostrar", "carteira-saque")
        self.assertEqual((c["apoioSuspeito"], c["estado"], c["revisao"]), (esperado, "atual", 1))
        self.assertIn("apoio suspeito: servico:enginex-wallet", self.kg("canvas", "mostrar", "carteira-saque").stdout)
        self.assertIn("[APOIO SUSPEITO: servico:enginex-wallet]", self.kg("canvas", "listar").stdout)
        self.assertEqual(self.kg_json("canvas", "buscar", "saque")[0]["apoioSuspeito"], esperado)
        v = self.kg_json("canvas", "verificar")
        self.assertEqual((v["desatualizados"], v["apoioSuspeito"]), ([], [{"id": "carteira-saque", "nos": esperado}]))
        # leitura e verificação não regravam o canvas
        self.assertEqual(self.arquivo("carteira-saque").read_bytes(), antes)
        self.assertNotIn("apoioSuspeito", json.loads(antes))
        # é campo do sistema: o agente não o envia
        e = self.kg("canvas", "criar", "--id", "outro", "--de-json", self.escrever("x.json", doc(apoioSuspeito=[])), "--json",
                    esperar=1)
        self.assertEqual(json.loads(e.stderr)["codigo"], "DSL_CAMPO_DO_SISTEMA")
        # o agente confere o wallet e o apoio deixa de ser suspeito
        self.kg("revalidar", "servico:enginex-wallet", "--resultado", "inalterado")
        self.assertEqual(self.kg_json("canvas", "mostrar", "carteira-saque")["apoioSuspeito"], [])

    def test_canvas_nao_altera_grafo(self):
        self.criar_base()
        antes = self.bytes_grafo()
        self.criar(doc(nos=["servico:enginex-wallet"]))
        self.kg("canvas", "verificar")
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertEqual(self.kg_json("validar")["erros"], [])


class MarcadoresEEditorialTest(WorkspaceTeste):
    """Marcadores pendentes e inspeção editorial (change canvas-geradores-e-lint)."""

    def editoriais(self, documento, **kw):
        return [a for a in canvas_dsl.validar_documento(documento, **kw) if a.get("nivel") == "editorial"]

    def test_marcador_pendente_lista_todos_os_caminhos(self):
        d = doc(titulo="[[preencher: título do documento]]", blocos=[
            {"id": "a", "tipo": "markdown", "texto": "ok"},
            {"id": "b", "tipo": "lista", "itens": ["x", "[[preencher: valor da duração da suíte da wallet]]"]},
            {"id": "c", "tipo": "markdown", "texto": "[[preencher: texto]] e [[preencher:   outro   trecho ]]"}])
        e = erro(d)
        self.assertEqual((e.codigo, e.caminho), ("DSL_MARCADOR_PENDENTE", "titulo"))
        caminhos = [x["caminho"] for x in e.erros]
        self.assertEqual(caminhos, ["titulo", "blocos[1].itens[1]", "blocos[2].texto", "blocos[2].texto"])
        self.assertIn("blocos[1].itens[1] = valor da duração da suíte da wallet", e.dica)
        self.assertIn("outro trecho", e.dica)
        self.assertEqual(e.como_dict()["erros"][1]["descricao"], "valor da duração da suíte da wallet")

    def test_marcador_recusa_gravacao_e_validacao_mas_nao_grava(self):
        d = doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "[[preencher: x]]"}, {"id": "b", "tipo": "markdown", "texto": "[[preencher: y]]"}])
        arq = self.tmp / "d.json"
        arq.write_text(json.dumps(d), encoding="utf-8")
        r = self.kg("canvas", "criar", "--de-json", str(arq), "--json", esperar=1)
        e = json.loads(r.stderr)
        self.assertEqual(e["codigo"], "DSL_MARCADOR_PENDENTE")
        self.assertEqual([x["caminho"] for x in e["erros"]], ["blocos[0].texto", "blocos[1].texto"])
        self.assertFalse((self.dados / "canvas").exists() and list((self.dados / "canvas").glob("*.json")))
        r = self.kg("canvas", "validar", "--de-json", str(arq), "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "DSL_MARCADOR_PENDENTE")

    def test_data_relativa_avisa_sem_bloquear(self):
        d = doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "O teste passou a falhar ontem."},
                        {"id": "b", "tipo": "markdown", "texto": "Foi corrigido em 2026-11-12."},
                        {"id": "c", "tipo": "codigo", "codigo": "# today is a variable"}])
        av = self.editoriais(d)
        self.assertEqual([a["caminho"] for a in av], ["blocos[0].texto"])
        self.assertEqual(av[0]["codigo"], "EDITORIAL_DATA_RELATIVA")
        self.assertIn("ontem", av[0]["mensagem"])
        self.assertIn("data", av[0]["dica"])
        arq = self.tmp / "d.json"
        arq.write_text(json.dumps(d), encoding="utf-8")
        r = self.kg_json("canvas", "criar", "--de-json", str(arq))
        self.assertTrue(any(a["nivel"] == "editorial" and a["caminho"] == "blocos[0].texto" for a in r["avisos"]), "gravou com aviso")
        for frase in ("semana passada", "Recentemente o fluxo mudou", "last week we", "Yesterday it broke"):
            self.assertEqual(len(self.editoriais(doc(blocos=[{"id": "a", "tipo": "markdown", "texto": frase}]))), 1, frase)
        self.assertEqual(self.editoriais(doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "Houve um dia histórico"}])), [])
        # "hoje"/"today" significam "atualmente" e não são datas relativas; código (inline ou cercado) fica de fora
        for ok in ("Hoje o fluxo valida o KYC.", "Today it validates.", "Use `ontem` como chave.",
                   "Veja:\n```\nontem = 1\n```\nfim"):
            self.assertEqual(self.editoriais(doc(blocos=[{"id": "a", "tipo": "markdown", "texto": ok}])), [], ok)
        self.assertEqual(len(self.editoriais(doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "Quebrou `x` ontem."}]))), 1)
        self.assertEqual(len(self.editoriais(doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "yesterday"}]))), 1)

    def test_marcador_em_bloco_de_codigo_e_isento(self):
        d = doc(blocos=[{"id": "c", "tipo": "codigo", "codigo": "texto: [[preencher: algo]]"},
                        {"id": "v", "tipo": "visual", "padrao": "codigo-anotado", "dados": {
                            "codigo": "a [[preencher: b]]", "anotacoes": [{"id": "n", "inicio": 1, "fim": 1, "texto": "marcador"}]}}])
        canvas_dsl.validar_documento(d)
        d["blocos"].append({"id": "m", "tipo": "markdown", "texto": "[[preencher: x]]"})
        self.assertEqual(erro(d).caminho, "blocos[2].texto")

    def test_verificado_ignora_no_de_diagrama_do_roteiro(self):
        seq = {"id": "s", "tipo": "visual", "padrao": "sequencia", "dados": {
            "participantes": [{"id": "a", "rotulo": "A"}, {"id": "b", "rotulo": "B"}],
            "mensagens": [{"id": "m1", "de": "a", "para": "b", "rotulo": "pede", "procedencia": "verificado"}]}}
        diag = {"id": "d", "tipo": "diagrama", "nos": [{"id": "api", "rotulo": "API"}, {"id": "db", "rotulo": "DB"}]}
        roteiro = {"cenas": [{"id": "c", "passos": [{"id": "p", "explicacao": "x", "operacoes": [
            {"op": "revelar", "alvo": {"bloco": "d", "no": "api"}}]}]}]}
        av = self.editoriais(doc(blocos=[seq, diag], roteiro=roteiro))
        self.assertEqual([a["codigo"] for a in av], ["EDITORIAL_VERIFICADO_SEM_SUSTENTACAO"], "o 'no' do roteiro não sustenta")
        diag2 = {"id": "d", "tipo": "diagrama", "nos": [{"id": "api", "rotulo": "API", "no": "servico:enginex-wallet"}]}
        self.assertEqual(self.editoriais(doc(blocos=[seq, diag2]), nos_existentes={"servico:enginex-wallet"}), [])

    def test_secao_ancorada_por_mencao_a_fonte_ou_no_do_topo(self):
        def secao(sid, texto):
            return {"id": sid, "titulo": sid, "blocos": [{"id": f"b-{sid}", "tipo": "markdown", "texto": texto}]}
        d = doc(secoes=[secao("a", "Segundo o proposal.md, o saque exige KYC."), secao("b", "O serviço Enginex Wallet grava o ledger."),
                        secao("c", "O serviço servico:enginex-wallet decide."), secao("d", "Nada citado aqui."),
                        secao("e", "Veja DESIGN.MD para detalhes."), secao("specs", "Sem citação direta.")],
                fontes=["doc:openspec/changes/x/proposal.md", "doc:openspec/changes/x/design.md", "doc:openspec/changes/x/spec.md"], nos=["servico:enginex-wallet"])
        d.pop("blocos")
        av = [a["caminho"] for a in self.editoriais(d, nos_existentes={"servico:enginex-wallet"},
                                                    titulos_nos={"servico:enginex-wallet": "Enginex Wallet"})
              if a["codigo"] == "EDITORIAL_SECAO_SEM_ANCORA"]
        self.assertEqual(av, ["secoes[3]"])

    def test_verificado_sem_sustentacao(self):
        seq = {"id": "s", "tipo": "visual", "padrao": "sequencia", "dados": {
            "participantes": [{"id": "a", "rotulo": "A"}, {"id": "b", "rotulo": "B"}],
            "mensagens": [{"id": "m1", "de": "a", "para": "b", "rotulo": "pede", "procedencia": "verificado"},
                          {"id": "m2", "de": "b", "para": "a", "rotulo": "responde", "procedencia": "inferido"}]}}
        av = self.editoriais(doc(blocos=[seq]))
        self.assertEqual([(a["codigo"], a["caminho"]) for a in av], [("EDITORIAL_VERIFICADO_SEM_SUSTENTACAO", "blocos[0].dados.mensagens[0]")])
        self.assertIn("fonte", av[0]["dica"])
        self.assertEqual(self.editoriais(doc(blocos=[seq], fontes=["doc:README.md"])), [], "com fonte no canvas")
        self.assertEqual(self.editoriais(doc(blocos=[seq], nos=["servico:enginex-wallet"])), [], "com nó citado")
        com_no = {"id": "g", "tipo": "grafo", "nos": ["servico:enginex-wallet"]}
        self.assertEqual(self.editoriais(doc(blocos=[seq, com_no])), [], "nó citado em bloco grafo")

    def test_termo_de_leitura_ausente_e_modo_estrito(self):
        d = doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "O KYC é validado antes do saque."}],
                semantica={"termos": [{"texto": "kyc", "papel": "conceito"}, {"texto": "ledger", "papel": "mecanismo"}]})
        av = self.editoriais(d)
        self.assertEqual([(a["codigo"], a["caminho"]) for a in av], [("EDITORIAL_TERMO_AUSENTE", "semantica.termos[1].texto")])
        self.assertIn("ledger", av[0]["mensagem"])
        e = erro_estrito(d)
        self.assertEqual((e.codigo, e.caminho), ("DSL_EDITORIAL_ESTRITO", "semantica.termos[1].texto"))
        self.assertIn("ledger", e.mensagem)
        self.assertEqual([x["codigo"] for x in e.erros], ["EDITORIAL_TERMO_AUSENTE"])
        arq = self.tmp / "d.json"
        arq.write_text(json.dumps(d), encoding="utf-8")
        self.assertTrue(json.loads(self.kg("canvas", "validar", "--de-json", str(arq), "--json").stdout)["valido"])
        r = self.kg("canvas", "validar", "--de-json", str(arq), "--estrito", "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "DSL_EDITORIAL_ESTRITO")
        limpo = doc(blocos=[{"id": "a", "tipo": "markdown", "texto": "O KYC é validado."}], nos=["servico:enginex-wallet"],
                    semantica={"termos": [{"texto": "KYC", "papel": "conceito"}]})
        self.assertEqual(canvas_dsl.validar_documento(limpo, estrito=True), [])

    def test_secao_sem_ancora_so_em_documento_com_varias_secoes(self):
        def secao(sid, blocos):
            return {"id": sid, "titulo": sid, "blocos": blocos}
        md = {"id": "m1", "tipo": "markdown", "texto": "sem âncora"}
        grafo = {"id": "g1", "tipo": "grafo", "nos": ["servico:enginex-wallet"]}
        cod = {"id": "c1", "tipo": "codigo", "codigo": "x", "arquivo": "a.go"}
        unica = doc(blocos=None, secoes=[secao("a", [md])])
        unica.pop("blocos")
        self.assertEqual(self.editoriais(unica), [])
        d = doc(secoes=[secao("a", [md]), secao("b", [{**grafo}]), secao("c", [{**cod, "id": "c2"}]),
                        secao("d", [{"id": "m2", "tipo": "markdown", "texto": "veja doc:README.md:1-3"}]),
                        secao("e", [{"id": "m3", "tipo": "markdown", "texto": "nada"}])])
        d.pop("blocos")
        self.assertEqual([(a["codigo"], a["caminho"]) for a in self.editoriais(d)],
                         [("EDITORIAL_SECAO_SEM_ANCORA", "secoes[0]"), ("EDITORIAL_SECAO_SEM_ANCORA", "secoes[4]")])

    def test_metrica_sem_unidade_ou_contexto(self):
        def m(**k):
            return doc(blocos=[{"id": "m", "tipo": "metrica", "rotulo": "Duração", **k}])
        self.assertEqual([a["caminho"] for a in self.editoriais(m(valor=312))], ["blocos[0]"])
        self.assertEqual(len(self.editoriais(m(valor="1.019"))), 1)
        self.assertEqual(self.editoriais(m(valor="312 s")), [])
        self.assertEqual(self.editoriais(m(valor="97%")), [])
        self.assertEqual(self.editoriais(m(valor=312, contexto="p95 da API")), [])
        self.assertEqual(self.editoriais(m(valor="alta")), [])

    def test_link_interno_inexistente(self):
        d = doc(secoes=[{"id": "um", "titulo": "Um", "blocos": [{"id": "l", "tipo": "markdown", "texto":
                "[ok](#secao=dois) [ruim](#secao=tres) [outro](#c=outro&secao=x) [fora](#c=nada) "
                "[no](index.html#sel=servico:enginex-wallet) [no2](index.html#sel=servico:nao-existe) [web](https://x.dev/#c=nada)"}]},
                         {"id": "dois", "titulo": "Dois", "blocos": [{"id": "n", "tipo": "markdown", "texto": "[eu](#c=este&secao=um)"}]}])
        d.pop("blocos")
        av = [a for a in self.editoriais(d, nos_existentes={"servico:enginex-wallet"}, canvases={"outro": {"x"}}, canvas_id="este")
              if a["codigo"] == "EDITORIAL_LINK_INEXISTENTE"]
        msgs = " | ".join(a["mensagem"] for a in av)
        self.assertIn("seção inexistente: tres", msgs)
        self.assertIn("canvas inexistente: nada", msgs)
        self.assertIn("nó inexistente: servico:nao-existe", msgs)
        self.assertEqual(len(av), 3, msgs)
        self.assertTrue(all(a["caminho"] == "secoes[0].blocos[0].texto" and a["dica"] for a in av))
        av = self.editoriais(doc(blocos=[{"id": "l", "tipo": "markdown", "texto": "[x](#c=outro&secao=y)"}]),
                             canvases={"outro": {"x"}})
        self.assertIn("seção inexistente: y (canvas outro)", av[0]["mensagem"])

    def test_links_conferidos_na_gravacao_pelo_workspace(self):
        self.criar_base()
        arq = self.tmp / "d.json"
        arq.write_text(json.dumps(doc(blocos=[{"id": "l", "tipo": "markdown", "texto": "[x](#c=nao-existe)"}])), encoding="utf-8")
        r = self.kg_json("canvas", "criar", "--de-json", str(arq), "--id", "meu")
        self.assertTrue(any(a.get("codigo") == "EDITORIAL_LINK_INEXISTENTE" for a in r["avisos"]))
        arq.write_text(json.dumps(doc(blocos=[{"id": "l", "tipo": "markdown", "texto": "[eu](#c=meu) [no](index.html#sel=servico:enginex-wallet)"}])), encoding="utf-8")
        r = self.kg_json("canvas", "criar", "--de-json", str(arq), "--id", "outro")
        self.assertFalse(any(a.get("codigo") == "EDITORIAL_LINK_INEXISTENTE" for a in r["avisos"]))


def erro_estrito(documento):
    return erro(documento, estrito=True)


class InstantaneosDeRevisaoTest(WorkspaceTeste):
    """Instantâneos de revisão e conflito com diff (spec armazenamento, "Instantâneos de revisão")."""

    def arq(self, nome, corpo):
        caminho = self.dados / f"{nome}.json"
        caminho.write_text(json.dumps(corpo, ensure_ascii=False))
        return str(caminho)

    def setUp(self):
        super().setUp()
        self.criar_base()
        doc = {"versao": 1, "titulo": "Fluxo", "blocos": [{"id": "a", "tipo": "markdown", "texto": "v1"}]}
        self.kg("canvas", "criar", "--de-json", self.arq("c", doc), "--id", "fluxo")

    def revisoes(self):
        pasta = self.dados / "canvas" / ".revisoes" / "fluxo"
        return sorted(int(p.stem) for p in pasta.glob("*.json")) if pasta.is_dir() else []

    def test_guarda_a_anterior_e_poda_para_dez(self):
        for i in range(2, 14):  # 12 atualizações: os instantâneos 1..12 podam para os 10 mais recentes
            self.kg("canvas", "atualizar", "fluxo", "--revisao", str(i - 1), "--de-json",
                    self.arq(f"p{i}", {"titulo": f"v{i}"}))
        # a atual (13) fica no disco; guardadas ficam as 10 anteriores mais recentes: 3..12
        self.assertEqual(self.revisoes(), list(range(3, 13)))
        r12 = json.loads((self.dados / "canvas/.revisoes/fluxo/12.json").read_text(encoding="utf-8"))
        self.assertEqual((r12["titulo"], r12["revisao"]), ("v12", 12))

    def test_remover_apaga_os_instantaneos(self):
        self.kg("canvas", "atualizar", "fluxo", "--revisao", "1", "--de-json", self.arq("p1", {"titulo": "v2"}))
        self.assertEqual(self.revisoes(), [1])
        self.kg("canvas", "remover", "fluxo", "--revisao", "2")
        self.assertEqual(self.revisoes(), [])

    def test_conflito_traz_resumo_do_diff_e_autores(self):
        self.kg("canvas", "atualizar", "fluxo", "--revisao", "1", "--de-json",
                self.arq("p1", {"secoes": [{"id": "riscos", "titulo": "Riscos", "blocos": []}]}))
        r = self.kg("canvas", "atualizar", "fluxo", "--revisao", "1", "--de-json", self.arq("p2", {"titulo": "x"}),
                    "--json", esperar=1)
        e = json.loads(r.stderr)
        self.assertEqual(e["codigo"], "CANVAS_REVISAO_CONFLITANTE")
        self.assertIn("seção riscos adicionado", e["resumo"])
        self.assertEqual([a["por"] for a in e["autores"]], ["teste"])

    def test_diff_pela_cli_e_pelo_mcp(self):
        from test_kg_mcp import MCPTest

        self.kg("canvas", "atualizar", "fluxo", "--revisao", "1", "--de-json",
                self.arq("p1", {"secoes": [{"id": "riscos", "titulo": "Riscos e limites", "blocos": []}]}))
        d = self.kg_json("canvas", "diff", "fluxo")
        self.assertEqual((d["de"]["revisao"], d["para"]["revisao"]), (1, 2))
        self.assertIn("seção riscos adicionado", d["resumo"])
        self.conversar = MCPTest.conversar.__get__(self)
        chamar = MCPTest.chamar.__get__(self)
        r, erro = chamar("canvas_diff", {"id": "fluxo", "de": 1, "para": 2})
        self.assertFalse(erro)
        self.assertIn("seção riscos adicionado", r["resumo"])
        e, erro = chamar("canvas_diff", {"id": "fluxo", "de": 9, "para": 2})
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "KG_ERRO")  # 'de' depois de 'para'
        e, erro = chamar("canvas_diff", {"id": "fluxo", "de": 9, "para": 10})
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "REVISAO_INEXISTENTE")
