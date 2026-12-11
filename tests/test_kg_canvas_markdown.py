"""Canvas em Markdown (spec conhecimento-canvas/armazenamento, "Canvas em Markdown"): conversão, CLI, MCP e rota do servidor."""
import copy
import itertools
import json
import re
import shutil
import subprocess
import sys
import urllib.error
import urllib.request

from kg_apoio import RAIZ_REAL, SCRIPT, WorkspaceTeste
from test_kg_servidor import porta_livre

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import ErroKG, canvas_markdown  # noqa: E402
from kglib.canvas_dsl import TIPOS_BLOCO  # noqa: E402
from kglib.canvas_visuais import PADROES  # noqa: E402

FIXTURES = RAIZ_REAL / "tests" / "fixtures" / "canvas"
NOMES = ("nucleo", "visuais", "graficos", "leitura", "coreografia", "norma")
DOCS = {n: json.loads((FIXTURES / f"{n}.json").read_text(encoding="utf-8")) for n in NOMES}
ABERTURA_TAG = re.compile(r"(\\*)<(?!https?://|mailto:)(?=[A-Za-z/!?])")


def sem_codigo(md):
    """Texto fora de blocos de código (cercas e trechos inline de mesmo comprimento de crases), onde não pode haver HTML."""
    md = re.sub(r"^(`{3,}|~{3,}).*?^\1[ \t]*$", "", md, flags=re.S | re.M)
    return re.sub(r"(?<!`)(`+)(?!`).+?(?<!`)\1(?!`)", "", md)


def tem_html(md):
    """Há `<` que abre uma tag fora de código? Uma barra invertida ímpar antes dele o escapa; par, não."""
    return any(len(m.group(1)) % 2 == 0 for m in ABERTURA_TAG.finditer(sem_codigo(md))) or "<!--" in sem_codigo(md)


def com_id(nome):
    d = copy.deepcopy(DOCS[nome])
    d.update(id=nome, revisao=1)
    return d


def coletar(blocos, tipos, padroes):
    for b in blocos:
        tipos.add(b["tipo"])
        if b["tipo"] == "visual":
            padroes.add(b["padrao"])
        coletar(b.get("blocos", []), tipos, padroes)
        for x in b.get("abas", []) + [i for i in b.get("itens", []) if isinstance(i, dict) and "blocos" in i]:
            coletar(x["blocos"], tipos, padroes)


def img_cru(md):
    """Verificador independente e simples: números das linhas com `<img` que não está escapado (barras em número ímpar antes),
    nem dentro de cerca válida, nem de um trecho de código inline casado dentro do parágrafo (um contêiner `> ` é ignorado)."""
    cerca, paragrafo, achados = None, [], []

    def varrer():
        if not paragrafo:
            return
        texto = "\n".join(t for _, t in paragrafo)
        mascara = [True] * len(texto)  # True = fora de código
        pos = 0
        while pos < len(texto):
            m = re.compile(r"(?<!`)`+(?!`)").search(texto, pos)
            if not m:
                break
            barras = len(texto[:m.start()]) - len(texto[:m.start()].rstrip("\\"))
            n = len(m.group(0))
            if barras % 2:
                pos = m.end()
                continue
            f = re.compile(r"(?<!`)`{%d}(?!`)" % n).search(texto, m.end())
            if not f:
                pos = m.end()
                continue
            for i in range(m.start(), f.end()):
                mascara[i] = False
            pos = f.end()
        for m in re.finditer(r"<img", texto):
            barras = len(texto[:m.start()]) - len(texto[:m.start()].rstrip("\\"))
            if mascara[m.start()] and barras % 2 == 0:
                achados.append(paragrafo[0][0] + texto[:m.start()].count("\n"))
        paragrafo.clear()

    for n, linha in enumerate(md.split("\n"), 1):
        corpo = re.sub(r"^(?:\s*>)+", "", linha).strip()
        if cerca:
            if re.fullmatch(re.escape(cerca[0]) + "{%d,}" % len(cerca), corpo):
                cerca = None
            continue
        ab = re.match(r"^(`{3,}[^`]*|~{3,}.*)$", corpo)
        if ab:
            varrer()
            cerca = re.match(r"[`~]+", corpo).group(0)
        elif not corpo:
            varrer()
        else:
            paragrafo.append((n, linha))
    varrer()
    return achados


class ConversaoTest(WorkspaceTeste):
    def test_todo_tipo_de_bloco_e_padrao_registrado_tem_conversor(self):
        self.assertEqual(canvas_markdown.tipos_sem_conversor(), [])
        self.assertEqual(set(canvas_markdown.CONVERSORES), set(TIPOS_BLOCO))
        self.assertEqual(set(canvas_markdown.CONVERSORES_PADRAO), set(PADROES))

    def test_fixtures_cobrem_todos_os_tipos_sem_html_e_deterministicos(self):
        tipos, padroes = set(), set()
        for nome in NOMES:
            doc = com_id(nome)
            coletar(doc.get("blocos", []), tipos, padroes)
            for s in doc.get("secoes", []):
                coletar(s.get("blocos", []), tipos, padroes)
            md = canvas_markdown.exportar(doc)
            self.assertEqual(md, canvas_markdown.exportar(doc), "determinístico: " + nome)
            self.assertFalse(tem_html(md), nome)
            self.assertTrue(md.startswith("# " + doc["titulo"]), nome)
            self.assertTrue(md.endswith("\n") and not md.endswith("\n\n"), nome)
        self.assertEqual(set(TIPOS_BLOCO) - tipos, set(), "as fixtures devem exercitar todos os tipos")
        self.assertEqual(set(PADROES) - padroes, set(), "as fixtures devem exercitar todos os padrões")

    def test_blocos_de_texto_viram_markdown_equivalente(self):
        md = canvas_markdown.exportar(com_id("nucleo"))
        self.assertIn("| ", md)  # tabela GFM
        self.assertRegex(md, r"(?m)^```\w*$")  # código em cerca
        self.assertRegex(md, r"(?m)^- \[ \] ")  # checklist
        self.assertRegex(md, r"(?m)^1\. \*\*")  # etapas numeradas
        self.assertRegex(md, r"(?m)^> \*\*(Nota|Sucesso|Atenção|Perigo):\*\* ")  # aviso
        self.assertIn("## Fontes" if DOCS["nucleo"].get("fontes") else "## Nós do grafo citados", md)

    def test_html_no_texto_e_escapado_fora_do_codigo(self):
        doc = {"id": "x", "revisao": 1, "titulo": "T <b>x</b>", "blocos": [
            {"id": "a", "tipo": "markdown", "texto": "Veja <script>alert(1)</script> e <https://exemplo.com> e `<div>`\n\n"
                                                      "```html\n<p>fica no código</p>\n```"},
            {"id": "b", "tipo": "tabela", "colunas": ["a|b", "<i>"], "linhas": [["1\n2", "<br>"]]},
            {"id": "c", "tipo": "codigo", "codigo": "x = '<a>'\n```\nfim", "linguagem": "py"}]}
        md = canvas_markdown.exportar(doc)
        self.assertFalse(tem_html(md), md)
        self.assertIn("<https://exemplo.com>", md)
        self.assertIn("`<div>`", md)
        self.assertIn("<p>fica no código</p>", md)
        self.assertIn("x = '<a>'", md)
        self.assertIn("a\\|b", md)
        self.assertIn("````py", md, "a cerca cresce quando o código contém ```")

    def test_html_nao_escapa_por_barra_invertida_crases_desiguais_fonte_ou_linguagem(self):
        self.assertTrue(tem_html("<b>x</b>"), "o verificador enxerga tags")
        self.assertTrue(tem_html("\\\\<b>x"), "barra par não escapa")
        self.assertFalse(tem_html("\\<b>x"))
        doc = {"id": "x", "revisao": 1, "titulo": "T", "blocos": [
            {"id": "a", "tipo": "markdown", "texto": "barra \\<b>x</b> e \\\\<i>y</i>"},
            {"id": "b", "tipo": "markdown", "texto": "x ``` <img src=x onerror=alert(1)> `` y"},
            {"id": "c", "tipo": "codigo", "codigo": "a = 1", "linguagem": "py`x<b>", "arquivo": "a`b<i>.py"},
            {"id": "d", "tipo": "visual", "padrao": "codigo-anotado", "dados": {
                "codigo": "x", "linguagem": "```<u>", "anotacoes": [{"id": "n", "inicio": 1, "fim": 1, "texto": "t"}]}}],
            "fontes": [{"tipo": "pesquisa", "url": "<img src=x onerror=alert(1)>"}, {"tipo": "doc", "url": "https://ok.exemplo/a b<i>"},
                       {"tipo": "pesquisa", "url": "https://ok.exemplo/p"}, {"tipo": "codigo", "repo": "r`<s>", "caminho": "c.go"},
                       "pesquisa:<script>x</script>"]}
        md = canvas_markdown.exportar(doc)
        self.assertFalse(tem_html(md), md)
        self.assertIn("<https://ok.exemplo/p>", md, "URL http(s) segura vira autolink")
        self.assertIn("img src=x onerror=alert(1)", md, "o texto continua visível, só não é HTML")
        self.assertNotIn("<https://ok.exemplo/a b", md)
        self.assertRegex(md, r"(?m)^```pyxb$", "a linguagem é limpa de caracteres fora de [A-Za-z0-9_+.-]")
        self.assertNotIn("```<u>", md)

    def test_crase_escapada_cerca_invalida_e_codigo_indentado(self):
        def md(texto):
            return canvas_markdown.exportar({"id": "x", "revisao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "markdown", "texto": texto}]})

        # crase precedida de barra é literal: não abre código inline
        self.assertIn("esc \\` \\<img src=x onerror=2> `", md("esc \\` <img src=x onerror=2> `"))
        # duas barras escapam a si mesmas: a crase abre código de verdade
        self.assertIn("\\\\` <b> `", md("\\\\` <b> `"))
        # o mesmo vale para listas, títulos e células
        d = {"id": "x", "revisao": 1, "titulo": "T \\` <i> `", "blocos": [
            {"id": "l", "tipo": "lista", "itens": ["a \\` <b> `"]}, {"id": "t", "tipo": "tabela", "colunas": ["c \\` <u> `"], "linhas": [["1"]]}]}
        out = canvas_markdown.exportar(d)
        for tag in ("<i>", "<b>", "<u>"):
            self.assertIn("\\" + tag, out)
        # cerca de crases com crase na info string não é cerca: a linha seguinte é texto
        self.assertIn("```x`y\n\\<img src=x onerror=2>", md("```x`y\n<img src=x onerror=2>"))
        # cerca válida (e de til) continua protegendo o código
        self.assertIn("```js\n<b>x</b>\n```", md("```js\n<b>x</b>\n```"))
        self.assertIn("~~~\n<b>x</b>\n~~~", md("~~~\n<b>x</b>\n~~~"))
        # código indentado nunca é tratado como código: o `<` é escapado (a barra aparece, HTML nunca)
        self.assertIn("    \\<div>codigo\\</div>", md("    <div>codigo</div>\n\ntexto"))
        self.assertIn("    \\<i>x\\</i>", md("- item\n\n    <i>x</i>"))
        self.assertIn("a\n    \\<b>", md("a\n    <b>"))
        # trecho inline casado por parágrafo, mesmo com quebra de linha
        self.assertIn("`a\nb` \\<img src=x onerror=c> `c`", md("`a\nb` <img src=x onerror=c> `c`"))
        self.assertIn("`a\n\nb` \\<img>", md("`a\n\nb` <img>"), "linha em branco encerra o parágrafo: crases sem par são texto")

    def test_adversarial_nenhum_img_cru_em_blocos_de_texto(self):
        pecas = ["`", "``", "```", "\\`", "\\\\`", "\n", "\n\n", "    ", "> ", "- ", "1. ", "~~~", "<img src=x onerror=1>", "x "]
        combos = [c for n in (1, 2) for c in itertools.product(pecas, repeat=n)]
        combos += list(itertools.product(pecas, repeat=3))[::5]
        combos += list(itertools.product(pecas, repeat=4))[::97]
        self.assertGreater(len(combos), 600)
        for c in combos:
            t = "".join(c) + "<img src=x onerror=1>"
            doc = {"id": "x", "revisao": 1, "titulo": "T", "blocos": [
                {"id": "m", "tipo": "markdown", "texto": t}, {"id": "l", "tipo": "lista", "itens": [t]},
                {"id": "a", "tipo": "aviso", "texto": t}, {"id": "c", "tipo": "cartoes", "itens": [{"titulo": t, "texto": t}]},
                {"id": "e", "tipo": "etapas", "itens": [{"titulo": t, "texto": t}]},
                {"id": "t", "tipo": "tabela", "colunas": [t], "linhas": [[t]]}, {"id": "h", "tipo": "cabecalho", "texto": t},
                {"id": "d", "tipo": "destaque", "titulo": t, "subtitulo": t, "texto": t}]}
            md = canvas_markdown.exportar(doc)
            self.assertEqual(img_cru(md), [], f"{c!r}\n{md}")
        self.assertEqual(img_cru("a <img>"), [1], "o verificador enxerga o caso simples")
        self.assertEqual(img_cru("a \\<img>"), [])
        self.assertEqual(img_cru("```\n<img>\n```"), [])
        self.assertEqual(img_cru("```x`y\n<img>"), [2])

    def test_diagrama_lista_entidades_e_relacoes_com_procedencia(self):
        doc = {"id": "d", "revisao": 1, "titulo": "D", "secoes": [{"id": "s", "titulo": "S", "blocos": [
            {"id": "dg", "tipo": "diagrama", "titulo": "Fluxo", "nos": [
                {"id": "a", "rotulo": "API", "natureza": "serviço", "procedencia": "verificado"},
                {"id": "b", "rotulo": "Ledger", "detalhes": "Grava o débito", "procedencia": "inferido"}],
             "arestas": [{"de": "a", "para": "b", "rotulo": "débito", "procedencia": "hipotetico"}]}]}]}
        md = canvas_markdown.exportar(doc)
        self.assertIn("- **API** (serviço) _(verificado)_", md)
        self.assertIn("- **Ledger** _(inferido)_: Grava o débito", md)
        self.assertIn("- API → Ledger: débito _(hipotético)_", md)
        self.assertIn("[Ver no visualizador](http://127.0.0.1:8765/index.html#c=d&secao=s)", md)

    def test_base_invalida_e_recusada_com_codigo_e_dica(self):
        from kglib.canvas_dsl import ErroDSL
        doc = com_id("nucleo")
        for ruim in ("javascript:alert(1)", "ftp://x/", "http://", "http://a b/", "http://x/)[y](z", "http://x/<i>", "x.com", "http://x:abc/"):
            with self.assertRaises(ErroDSL, msg=ruim) as e:
                canvas_markdown.exportar(doc, base=ruim)
            self.assertEqual(e.exception.codigo, "CANVAS_BASE_INVALIDA")
            self.assertTrue(e.exception.dica)
        self.assertIn("https://kg.exemplo:8443/p/index.html#c=nucleo", canvas_markdown.exportar(doc, base="https://kg.exemplo:8443/p"))
        self.assertIn("http://[::1]:8765/index.html#c=nucleo", canvas_markdown.exportar(doc, base="http://[::1]:8765/"), "IPv6")
        for ruim in ("http://x/[a]", "http://[::1/", "http://x/]b"):
            with self.assertRaises(ErroDSL, msg=ruim):
                canvas_markdown.exportar(doc, base=ruim)

    def test_grafico_de_barras_com_duas_series_vira_tabela_com_unidade(self):
        doc = com_id("graficos")
        md = canvas_markdown.exportar(doc, secao="comparacao")
        linhas = md.splitlines()
        i = linhas.index("| Categoria | p95 (ms) | p50 (ms) |")
        self.assertEqual(linhas[i + 1], "| --- | --- | --- |")
        self.assertEqual(linhas[i + 2:i + 6], ["| Jul | 120 | 70 |", "| Ago | 104 | 64 |", "| Set | 96 | 58 |", "| Out | 90 | 54 |"])
        self.assertIn("p95: verificado", md, "procedência da série")
        self.assertIn("[Ver no visualizador](http://127.0.0.1:8765/index.html#c=graficos&secao=comparacao)", md)

    def test_procedencia_e_link_em_visuais_diagramas_e_recortes(self):
        md = canvas_markdown.exportar(com_id("visuais"), base="https://kg.exemplo/")
        self.assertIn("_(inferido)_", md)
        self.assertIn("_(hipotético)_", md)
        self.assertIn("https://kg.exemplo/index.html#c=visuais&secao=estrutura", md)
        self.assertNotIn("127.0.0.1", md)
        grafo = {"nos": [{"id": "servico:enginex-wallet", "titulo": "enginex-wallet"}], "arestas": []}
        doc = {"id": "g", "revisao": 1, "titulo": "G", "blocos": [{"id": "r", "tipo": "grafo", "nos": ["servico:enginex-wallet"]}]}
        md = canvas_markdown.exportar(doc, grafo=grafo)
        self.assertIn("- enginex-wallet (`servico:enginex-wallet`)", md)
        self.assertIn("## Nós do grafo citados", md)

    def test_secao_exporta_so_a_secao_e_inexistente_lista_as_secoes(self):
        doc = com_id("nucleo")
        ids = [s["id"] for s in doc["secoes"]]
        md = canvas_markdown.exportar(doc, secao=ids[1])
        self.assertTrue(md.startswith("## " + doc["secoes"][1]["titulo"]))
        self.assertNotIn("## " + doc["secoes"][0]["titulo"], md)
        self.assertIn(f"secao={ids[1]})", md)
        with self.assertRaises(ErroKG) as e:
            canvas_markdown.exportar(doc, secao="nao-existe")
        for i in ids:
            self.assertIn(i, str(e.exception))
        self.assertIn("seção inexistente", str(e.exception))


class CLIeMCPTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self.criar_base()
        self.kg("canvas", "criar", "--id", "graficos", "--de-json", "-", entrada=json.dumps(DOCS["graficos"]))

    def chamar(self, nome, argumentos):
        msg = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": nome, "arguments": argumentos}}
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=json.dumps(msg) + "\n", capture_output=True, text=True,
                           env=self.env, timeout=30)
        res = json.loads(r.stdout.splitlines()[0])["result"]
        return json.loads(res["content"][0]["text"]), res["isError"]

    def test_cli_imprime_markdown_e_json(self):
        md = self.kg("canvas", "exportar", "graficos", "--formato", "md").stdout
        self.assertTrue(md.startswith("# Gráficos do saque\n"))
        self.assertTrue(md.endswith("\n") and not md.endswith("\n\n"))
        self.assertIn("| Categoria | p95 (ms) | p50 (ms) |", md)
        self.assertIn("- enginex-wallet", md, "título do nó vindo do grafo")
        dados = self.kg_json("canvas", "exportar", "graficos")
        self.assertEqual((dados["id"], dados["formato"], dados["secao"], dados["markdown"]), ("graficos", "md", None, md))
        sec = self.kg("canvas", "exportar", "graficos", "--secao", "tendencia", "--base-url", "https://kg.exemplo/").stdout
        self.assertTrue(sec.startswith("## Tendência"))
        self.assertIn("https://kg.exemplo/index.html#c=graficos&secao=tendencia", sec)

    def test_cli_e_mcp_recusam_base_invalida(self):
        r = self.kg("canvas", "exportar", "graficos", "--base-url", "http://x/)[a](b", esperar=1)
        self.assertIn("URL do visualizador inválida", r.stderr)
        e, erro = self.chamar("canvas_exportar", {"id": "graficos", "base_url": "javascript:alert(1)"})
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "CANVAS_BASE_INVALIDA")
        self.assertTrue(e["dica"])

    def test_cli_secao_inexistente_lista_as_secoes(self):
        r = self.kg("canvas", "exportar", "graficos", "--secao", "nada", esperar=1)
        self.assertIn("comparacao", r.stderr)
        self.assertIn("tendencia", r.stderr)
        r = self.kg("canvas", "exportar", "nao-existe", esperar=1)
        self.assertIn("erro:", r.stderr)

    def test_mcp_canvas_exportar_igual_a_cli(self):
        dados, erro = self.chamar("canvas_exportar", {"id": "graficos", "formato": "md"})
        self.assertFalse(erro)
        self.assertEqual(dados["markdown"], self.kg("canvas", "exportar", "graficos").stdout)
        dados, erro = self.chamar("canvas_exportar", {"id": "graficos", "secao": "tendencia", "base_url": "https://kg.exemplo/"})
        self.assertEqual(dados["markdown"], self.kg("canvas", "exportar", "graficos", "--secao", "tendencia",
                                                    "--base-url", "https://kg.exemplo/").stdout)
        e, erro = self.chamar("canvas_exportar", {"id": "graficos", "secao": "nada"})
        self.assertTrue(erro)
        self.assertIn("tendencia", e["mensagem"])
        e, erro = self.chamar("canvas_exportar", {"id": "graficos", "formato": "pdf"})
        self.assertTrue(erro)
        self.assertIn("md", e["mensagem"])


class RotaTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        shutil.copytree(RAIZ_REAL / "knowledge" / "viewer", self.tmp / "knowledge" / "viewer")
        self.criar_base()
        self.kg("canvas", "criar", "--id", "graficos", "--de-json", "-", entrada=json.dumps(DOCS["graficos"]))
        self.porta = porta_livre()
        self.proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--porta", str(self.porta), "--host", "127.0.0.1"],
                                     env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.proc.stdout.readline()

    def tearDown(self):
        self.proc.terminate()
        self.proc.communicate(timeout=5)
        super().tearDown()

    def get(self, rota):
        with urllib.request.urlopen(f"http://127.0.0.1:{self.porta}{rota}", timeout=5) as r:
            return r.status, r.headers.get("Content-Type"), r.read().decode("utf-8")

    def test_rota_devolve_o_mesmo_markdown_da_cli(self):
        base = f"http://127.0.0.1:{self.porta}/"
        status, tipo, corpo = self.get("/canvas/graficos.md?base=" + base)
        self.assertEqual(status, 200)
        self.assertIn("text/markdown", tipo)
        self.assertEqual(corpo, self.kg("canvas", "exportar", "graficos", "--base-url", base).stdout)
        _, _, sec = self.get("/canvas/graficos.md?secao=tendencia&base=" + base)
        self.assertEqual(sec, self.kg("canvas", "exportar", "graficos", "--secao", "tendencia", "--base-url", base).stdout)
        self.assertEqual(self.get("/canvas/graficos.md")[2], self.kg("canvas", "exportar", "graficos").stdout, "base padrão")

    def test_rota_secao_inexistente_lista_as_secoes_e_canvas_inexistente_404(self):
        with self.assertRaises(urllib.error.HTTPError) as e:
            self.get("/canvas/graficos.md?secao=nada")
        self.assertEqual(e.exception.code, 404)
        texto = e.exception.read().decode("utf-8")
        self.assertIn("comparacao", texto)
        self.assertIn("tendencia", texto)
        with self.assertRaises(urllib.error.HTTPError) as e:
            self.get("/canvas/nao-existe.md")
        self.assertEqual(e.exception.code, 404)
        with self.assertRaises(urllib.error.HTTPError) as e:
            self.get("/canvas/graficos.md?base=javascript:alert(1)")
        self.assertEqual(e.exception.code, 400)

    def test_rota_somente_leitura(self):
        req = urllib.request.Request(f"http://127.0.0.1:{self.porta}/canvas/graficos.md", data=b"x", method="POST")
        with self.assertRaises(urllib.error.HTTPError) as e:
            urllib.request.urlopen(req, timeout=5)
        self.assertEqual(e.exception.code, 405)
