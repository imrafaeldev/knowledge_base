import json
import shutil
import socket
import subprocess
import sys
import unittest
import urllib.error
import urllib.request

from kg_apoio import RAIZ_REAL, SCRIPT, WorkspaceTeste


def porta_livre():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class ServidorTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        shutil.copytree(RAIZ_REAL / "knowledge" / "viewer", self.tmp / "knowledge" / "viewer")
        self.criar_base()
        self.porta = porta_livre()
        self.proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--porta", str(self.porta)],
                                     env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.linha = self.proc.stdout.readline()

    def tearDown(self):
        self.proc.terminate()
        self.proc.communicate(timeout=5)
        super().tearDown()

    def get(self, rota):
        with urllib.request.urlopen(f"http://127.0.0.1:{self.porta}{rota}", timeout=5) as r:
            return r.status, r.headers.get("Content-Type"), r.read().decode("utf-8")

    def test_serve_pagina_e_grafo_atual(self):
        self.assertIn(f"http://127.0.0.1:{self.porta}/", self.linha)
        status, _, html = self.get("/")
        self.assertEqual(status, 200)
        self.assertIn("Grafo de conhecimento", html)
        _, tipo, corpo = self.get("/graph.json")
        self.assertIn("application/json", tipo)
        self.assertEqual(len(json.loads(corpo)["nos"]), 2)
        # reflete mudanças sem reiniciar
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Novo", "--resumo", "r", "--fonte", "conversa:x")
        self.assertEqual(len(json.loads(self.get("/graph.json")[2])["nos"]), 3)
        self.assertIn("tiposNo", self.get("/schema.json")[2])

    def test_diario_json_na_raiz_e_por_projeto_so_leitura(self):
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Novo", "--resumo", "r", "--fonte", "conversa:x",
                agora="2026-01-01T10:00:00Z")
        status, tipo, corpo = self.get("/diario.json?desde=2020-01-01")
        self.assertEqual(status, 200)
        self.assertIn("application/json", tipo)
        r = json.loads(corpo)
        self.assertEqual([(e["operacao"], e["id"]) for e in r["eventos"]],
                         [("criar", "servico:enginex-wallet"), ("criar", "regra-negocio:saque-exige-kyc-aprovado"),
                          ("ligar", "servico:enginex-wallet|aplica-regra|regra-negocio:saque-exige-kyc-aprovado"),
                          ("criar", "conceito:novo")])
        self.assertEqual(r["resumo"]["porOperacao"], {"criar": 3, "ligar": 1})
        # filtro pelo período: nada nas últimas 24 h de hoje (os eventos são de 2026-01-01)
        outro = json.loads(self.get("/diario.json?desde=2026-01-01T09:00:00Z&ate=2026-01-02")[2])
        self.assertEqual([e["id"] for e in outro["eventos"]], ["conceito:novo"])
        # por projeto: mesma resposta
        self.assertEqual(json.loads(self.get("/teste/diario.json?desde=2020-01-01")[2]), r)
        # período inválido: 400 com código e dica
        with self.assertRaises(urllib.error.HTTPError) as ctx:
            self.get("/diario.json?desde=ontem")
        self.assertEqual(ctx.exception.code, 400)
        self.assertEqual(json.loads(ctx.exception.read())["codigo"], "DIARIO_PERIODO_INVALIDO")
        # só leitura
        req = urllib.request.Request(f"http://127.0.0.1:{self.porta}/diario.json", data=b"{}", method="POST")
        with self.assertRaises(urllib.error.HTTPError) as ctx:
            urllib.request.urlopen(req, timeout=5)
        self.assertEqual(ctx.exception.code, 405)
        self.assertEqual(len(json.loads(self.get("/diario.json?desde=2020-01-01")[2])["eventos"]), 4)

    def test_relatorio_tarefa_na_raiz_e_por_projeto(self):
        self.kg("adicionar-no", "--tipo", "decisao", "--titulo", "Decisão IE-582",
                "--resumo", "Manter o caminho.", "--fonte", "conversa:ie582", "--tarefa", "IE-582")
        indice = json.loads(self.get("/tarefas.json")[2])
        self.assertEqual(indice[0]["tarefa"], "ie-582")
        _, tipo, dados = self.get("/tarefa/ie-582.json")
        self.assertIn("application/json", tipo)
        self.assertEqual(json.loads(dados)["decisoes"][0]["titulo"], "Decisão IE-582")
        _, tipo, md = self.get("/tarefa/ie-582.md")
        self.assertIn("text/markdown", tipo)
        self.assertIn("# Tarefa ie-582", md)
        self.assertEqual(self.get("/teste/tarefa/ie-582.json")[2], dados)
        self.assertEqual(self.get("/teste/tarefa/ie-582.md")[2], md)
        with self.assertRaises(urllib.error.HTTPError) as ctx:
            self.get("/tarefa/nao-existe.json")
        self.assertEqual(ctx.exception.code, 404)
        self.assertEqual(json.loads(ctx.exception.read())["codigo"], "TAREFA_DESCONHECIDA")

    def test_tarefas_raiz_agrega_projetos_sem_projeto_padrao(self):
        self.kg("adicionar-no", "--tipo", "decisao", "--titulo", "Decisão do app",
                "--resumo", "Manter o fluxo.", "--fonte", "conversa:app", "--tarefa", "multi-repo")
        outro = self.tmp / "data" / "outro"
        outro.mkdir(parents=True)
        shutil.copy(RAIZ_REAL / "knowledge" / "schema.json", outro / "schema.json")
        no = json.loads(json.dumps(self.grafo()["nos"][0]))
        no.update(id="conceito:outro", tipo="conceito", titulo="Conhecimento do app",
                  tags=["tarefa-multi-repo"])
        (outro / "graph.json").write_text(json.dumps({
            "versaoEsquema": 1, "geradoEm": None, "nos": [no], "arestas": []
        }), encoding="utf-8")

        env = dict(self.env)
        env.pop("KG_PROJETO")
        porta = porta_livre()
        proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--host", "127.0.0.1",
                                 "--porta", str(porta)], env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, text=True)
        try:
            self.assertIn("Visualizador em", proc.stdout.readline())
            with urllib.request.urlopen(f"http://127.0.0.1:{porta}/tarefa/multi-repo.json", timeout=5) as r:
                dados = json.loads(r.read())
            self.assertEqual(dados["contagens"]["nos"], 2)
            self.assertEqual({n["projeto"] for n in dados["recorte"]["nos"]}, {"teste", "outro"})
            with urllib.request.urlopen(f"http://127.0.0.1:{porta}/tarefas.json", timeout=5) as r:
                indice = json.loads(r.read())
            self.assertIn("multi-repo", [t["tarefa"] for t in indice])
        finally:
            proc.terminate()
            proc.communicate(timeout=5)

    def test_somente_leitura(self):
        req = urllib.request.Request(f"http://127.0.0.1:{self.porta}/graph.json", data=b"{}", method="POST")
        with self.assertRaises(urllib.error.HTTPError) as ctx:
            urllib.request.urlopen(req, timeout=5)
        self.assertEqual(ctx.exception.code, 405)

    def test_home_lista_todos_os_projetos(self):
        outro = self.tmp / "data" / "outro"
        outro.mkdir(parents=True)
        shutil.copy(RAIZ_REAL / "knowledge" / "schema.json", outro / "schema.json")
        (outro / "graph.json").write_text(
            '{"versaoEsquema": 1, "geradoEm": null, "nos": [], "arestas": []}', encoding="utf-8")
        _, _, corpo = self.get("/projetos.json")
        nomes = {p["projeto"] for p in json.loads(corpo)}
        self.assertTrue({"teste", "outro"} <= nomes)
        _, _, home = self.get("/projetos/")
        self.assertIn("Escolha um projeto", home)
        _, _, grafo = self.get("/outro/graph.json")
        self.assertEqual(json.loads(grafo)["nos"], [])
        _, _, inicio = self.get("/outro/")
        self.assertIn("<title>Início — outro</title>", inicio)
        self.assertIn('<span id="in-projeto">outro</span>', inicio)
        self.assertIn('data-lista-projetos="1"', inicio)  # pela rota do projeto, há a lista para voltar
        _, _, viewer = self.get("/outro/index.html")
        self.assertIn("<title>Grafo de conhecimento — outro</title>", viewer)
        self.assertIn('id="btn-filtros"', viewer)
        self.assertEqual(len(json.loads(self.get("/graph.json")[2])["nos"]), 2)
        resumo = {p["projeto"]: p for p in json.loads(corpo)}
        self.assertEqual({k: resumo["outro"][k] for k in ("vencidos", "suspeitos", "mudancas7d", "changesAbertas")},
                         {"vencidos": 0, "suspeitos": 0, "mudancas7d": 0, "changesAbertas": 0})
        self.assertEqual(resumo["teste"]["mudancas7d"], 3)  # criar_base: dois nós e uma aresta

    def test_raiz_do_projeto_e_a_tela_inicial_e_o_grafo_fica_em_index(self):
        _, tipo, inicio = self.get("/")
        self.assertIn("text/html", tipo)
        self.assertIn("<title>Início — teste</title>", inicio)
        self.assertIn('src="inicio.js"', inicio)
        self.assertNotIn("data-lista-projetos", inicio)  # com KG_PROJETO não há outra lista
        self.assertIn('location.replace("index.html" + location.hash)', inicio)  # links antigos com #… vão ao grafo
        self.assertIn('id="btn-filtros"', self.get("/index.html")[2])
        self.assertIn('id="nav-inicio"', self.get("/index.html")[2])

    def test_inicio_json_resume_a_atividade_na_raiz_e_por_projeto(self):
        _, tipo, corpo = self.get("/inicio.json")
        self.assertIn("application/json", tipo)
        d = json.loads(corpo)
        self.assertEqual(d["totais"], {"nos": 2, "arestas": 1, "canvases": 0})
        self.assertEqual(len(d["porDia"]), 14)
        self.assertEqual(d["porDia"][-1]["porNatureza"], {"no": 2, "aresta": 1, "canvas": 0})
        self.assertEqual(sum(x["eventos"] for x in d["porDia"][:-1]), 0)
        self.assertEqual(d["semana"], {"eventos": 3, "anterior": 0, "itens": 3, "criados": 2, "agentes": 1})
        self.assertEqual(d["porAgente"], [{"nome": "teste", "eventos": 3}])
        aresta = next(i for i in d["recentes"] if i["natureza"] == "aresta")
        self.assertEqual(aresta["titulo"], "enginex-wallet → aplica-regra → Saque exige KYC aprovado")
        self.assertEqual(aresta["link"], "index.html#sel=servico%3Aenginex-wallet")
        self.assertEqual(json.loads(self.get("/teste/inicio.json")[2]), d)
        req = urllib.request.Request(f"http://127.0.0.1:{self.porta}/inicio.json", data=b"{}", method="POST")
        with self.assertRaises(urllib.error.HTTPError) as ctx:
            urllib.request.urlopen(req, timeout=5)
        self.assertEqual(ctx.exception.code, 405)

    def test_porta_ocupada(self):
        r = self.kg("servir", "--porta", str(self.porta), esperar=1)
        self.assertIn("--porta", r.stderr)
        self.assertIn("em uso", r.stderr)


class ViewerOfflineTest(WorkspaceTeste):
    def test_sem_recursos_externos(self):
        viewer = RAIZ_REAL / "knowledge" / "viewer"
        for nome in ("index.html", "app.js", "app.css", "busca.js"):
            texto = (viewer / nome).read_text(encoding="utf-8")
            self.assertNotRegex(texto, r"(src|href)=[\"']https?://", nome)
            self.assertNotIn("@import url(http", texto, nome)


class HostPadraoTest(unittest.TestCase):
    def test_padrao_escuta_em_todas_as_interfaces(self):
        sys.path.insert(0, str(SCRIPT.parent))
        from kglib import servidor
        self.assertEqual(servidor.HOST_PADRAO, "0.0.0.0")


class RotasDeRevisaoTest(WorkspaceTeste):
    """Instantâneos e diff (spec armazenamento, "Instantâneos de revisão" e "Diff estrutural")."""

    def setUp(self):
        super().setUp()
        shutil.copytree(RAIZ_REAL / "knowledge" / "viewer", self.tmp / "knowledge" / "viewer")
        self.criar_base()
        self.porta = porta_livre()
        self.proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--porta", str(self.porta)],
                                     env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.linha = self.proc.stdout.readline()

        def arq(nome, corpo):
            caminho = self.dados / f"{nome}.json"
            caminho.write_text(json.dumps(corpo, ensure_ascii=False))
            return str(caminho)
        self.arq = arq
        doc = {"versao": 1, "titulo": "Fluxo de saque", "secoes": [
            {"id": "riscos", "titulo": "Riscos", "blocos": [{"id": "b1", "tipo": "markdown", "texto": "Risco alto."}]}]}
        self.kg("canvas", "criar", "--de-json", self.arq("c", doc), "--id", "fluxo")
        self.kg("canvas", "atualizar", "fluxo", "--revisao", "1", "--de-json",
                self.arq("p1", {"secoes": [{"id": "riscos", "titulo": "Riscos e limites",
                                           "blocos": [{"id": "b1", "tipo": "markdown", "texto": "Risco controlado."}]}]}))
        self.kg("canvas", "atualizar", "fluxo", "--revisao", "2", "--de-json", self.arq("p2", {"titulo": "Fluxo do saque"}))

    def tearDown(self):
        self.proc.terminate()

    def get(self, rota):
        with urllib.request.urlopen(f"http://127.0.0.1:{self.porta}{rota}", timeout=5) as r:
            return r.status, r.headers.get("Content-Type"), r.read().decode("utf-8")

    def test_revisoes_e_revisao_por_numero(self):
        status, _, corpo = self.get("/teste/canvas/fluxo/revisoes.json")
        r = json.loads(corpo)
        self.assertEqual(r["atual"], 3)
        self.assertEqual([x["revisao"] for x in r["revisoes"]], [1, 2, 3])
        self.assertEqual([x["guardada"] for x in r["revisoes"]], [True, True, True])
        self.assertEqual(r["revisoes"][2]["por"], "teste")
        status, _, corpo = self.get("/teste/canvas/fluxo/revisao/1.json")
        self.assertEqual(json.loads(corpo)["titulo"], "Fluxo de saque")
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{self.porta}/teste/canvas/fluxo/revisao/9.json", timeout=5)
            self.fail("devia dar 404")
        except urllib.error.HTTPError as e:
            self.assertEqual(e.code, 404)
            self.assertIn("REVISAO_INEXISTENTE", e.read().decode("utf-8"))

    def test_diff_entre_revisoes(self):
        status, _, corpo = self.get("/teste/canvas/fluxo/diff.json?de=1&para=2")
        d = json.loads(corpo)
        self.assertEqual((d["de"]["revisao"], d["para"]["revisao"]), (1, 2))
        self.assertIn("seção riscos alterado (titulo)", d["resumo"])
        # padrão: atual (3) vs anterior (2)
        _, _, corpo = self.get("/teste/canvas/fluxo/diff.json")
        d = json.loads(corpo)
        self.assertEqual((d["de"]["revisao"], d["para"]["revisao"]), (2, 3))
        self.assertEqual(d["topo"][0]["campo"], "titulo")


class FonteJsonTest(WorkspaceTeste):
    """Rota /fonte.json (spec visualizador, "Trecho e estado das fontes"): só leitura, item+índice, escuta local."""

    def setUp(self):
        super().setUp()
        shutil.copytree(RAIZ_REAL / "knowledge" / "viewer", self.tmp / "knowledge" / "viewer")
        self.criar_base()
        self.porta = porta_livre()
        self.proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--porta", str(self.porta),
                                      "--host", "127.0.0.1"], env=self.env,
                                     stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.proc.stdout.readline()

    def tearDown(self):
        self.proc.terminate()
        self.proc.communicate(timeout=5)
        super().tearDown()

    def get(self, rota):
        with urllib.request.urlopen(f"http://127.0.0.1:{self.porta}{rota}", timeout=5) as r:
            return r.status, r.headers.get("Content-Type"), r.read().decode("utf-8")

    def test_previa_na_raiz_e_por_projeto(self):
        rota = "/fonte.json?item=regra-negocio:saque-exige-kyc-aprovado&indice=0"
        status, tipo, corpo = self.get(rota)
        self.assertEqual(status, 200)
        self.assertIn("application/json", tipo)
        d = json.loads(corpo)
        self.assertEqual(d["estado"], "confere")
        self.assertEqual(d["trecho"][0]["n"], 1)
        self.assertTrue(d["editor"].startswith("vscode://file/"))
        _, _, corpo = self.get("/teste" + rota)
        self.assertEqual(json.loads(corpo)["estado"], "confere")

    def test_erros_de_item_indice_e_caminho(self):
        for rota, trecho in (("/fonte.json?item=regra-negocio:saque-exige-kyc-aprovado&indice=9", "não há fonte"),
                             ("/fonte.json?item=inexistente&indice=0", "item não encontrado"),
                             ("/fonte.json?item=regra-negocio:saque-exige-kyc-aprovado", "informe 'item'")):
            try:
                self.get(rota)
                self.fail(f"devia dar 400: {rota}")
            except urllib.error.HTTPError as e:
                self.assertEqual(e.code, 400, rota)
                self.assertIn(trecho, e.read().decode("utf-8"))
        # fonte cujo caminho escapa do workspace: recusada sem ler o arquivo
        g = self.grafo()
        next(n for n in g["nos"] if n["id"] == "servico:enginex-wallet")["fontes"].append(
            {"tipo": "doc", "caminho": "../../qualquer.txt", "linhas": [1, 1]})
        (self.dados / "graph.json").write_text(json.dumps(g))
        try:
            self.get("/fonte.json?item=servico:enginex-wallet&indice=1")
            self.fail("devia dar 400")
        except urllib.error.HTTPError as e:
            self.assertEqual(e.code, 400)
            self.assertIn("fora do workspace", e.read().decode("utf-8"))

    def test_escuta_nao_local_recusa_a_rota(self):
        porta = porta_livre()
        proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--porta", str(porta)],
                                env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        try:
            proc.stdout.readline()
            rota = "/fonte.json?item=regra-negocio:saque-exige-kyc-aprovado&indice=0"
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{porta}{rota}", timeout=5)
                self.fail("devia dar 403")
            except urllib.error.HTTPError as e:
                self.assertEqual(e.code, 403)
                self.assertIn("escuta local", e.read().decode("utf-8"))
            # o resto do visualizador continua funcionando na mesma escuta
            with urllib.request.urlopen(f"http://127.0.0.1:{porta}/graph.json", timeout=5) as r:
                self.assertEqual(r.status, 200)
        finally:
            proc.terminate()
            proc.communicate(timeout=5)
