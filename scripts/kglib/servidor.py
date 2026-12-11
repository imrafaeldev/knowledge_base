"""Servidor local (somente leitura) do visualizador."""

from collections import Counter
import errno
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import html
import json
import os
import re
from urllib.parse import parse_qs, urlsplit

from . import ErroKG
from .armazenamento import caminho_grafo, dir_conhecimento, grafo_vazio, repo_kg, serializar

ROTA_CANVAS = re.compile(r"^/canvas/([a-z0-9]+(?:-[a-z0-9]+)*)\.json$")
ROTA_CANVAS_MD = re.compile(r"^/canvas/([a-z0-9]+(?:-[a-z0-9]+)*)\.md$")
NOME_PROJETO = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]*$")
ROTA_NORMAS = re.compile(r"^/(changes|specs)/((?:[a-z0-9]+(?:-[a-z0-9]+)*)(?:/[a-z0-9]+(?:-[a-z0-9]+)*)*)\.json$")

PORTA_PADRAO = 8765
HOST_PADRAO = "0.0.0.0"  # todas as interfaces; use --host 127.0.0.1 para aceitar só conexões locais


def listar_projetos():
    """Nomes em data/<projeto>/ (diretórios com schema.json ou graph.json)."""
    from .armazenamento import listar_projetos as listar

    return listar()


def _dir_projeto(projeto):
    return repo_kg() / "data" / projeto


def resumo_projetos():
    resumos = []
    for nome in listar_projetos():
        d = _dir_projeto(nome)
        try:
            grafo = json.loads((d / "graph.json").read_text(encoding="utf-8"))
            nos, arestas = len(grafo.get("nos", [])), len(grafo.get("arestas", []))
        except (FileNotFoundError, json.JSONDecodeError):
            grafo, nos, arestas = {}, 0, 0
        indicadores = _indicadores_projeto(nome, d, grafo)
        tela = d / "canvas"
        canvases = len(list(tela.glob("*.json"))) if tela.is_dir() else 0
        from . import canvas
        docs = _docs_canvas_projeto(nome)
        trilhas = []
        for doc in docs:
            if doc.get("trilha"):
                r = canvas.resumo(doc, docs)
                trilhas.append({"id": r["id"], "titulo": r["titulo"], "descricao": r.get("descricao", ""),
                                **r["trilha"], "estado": r["estado"]})
        resumos.append({"projeto": nome, "nos": nos, "arestas": arestas, "canvases": canvases, **indicadores,
                        "trilhas": trilhas})
    return resumos


def _indicadores_projeto(nome, d, grafo):
    """Vencidos e suspeitos (status efetivo), Changes abertas e escritas nos últimos 7 dias, para a lista de projetos.
    Um indicador que não pode ser lido fica de fora (o cartão mostra só os que vieram)."""
    from datetime import timedelta
    from . import ciclo, diario

    agora = ciclo.agora_dt()
    saida = {}
    try:
        status = Counter(ciclo.status_efetivo(i, agora) for i in grafo.get("nos", []) + grafo.get("arestas", []))
        saida.update(vencidos=status.get("vencido", 0), suspeitos=status.get("suspeito", 0))
    except (KeyError, TypeError, ErroKG):
        pass
    try:
        saida["mudancas7d"] = len(diario.ler_eventos(d / "diario", agora - timedelta(days=7), None))
    except OSError:
        pass
    try:
        from . import armazenamento
        from .normas import mudancas, servico
        with armazenamento.projeto(nome):
            changes = servico.listar(repo_kg())
        saida["changesAbertas"] = sum(1 for c in changes if c["estado"] not in mudancas.FINAIS)
    except (ErroKG, OSError, ValueError, KeyError, StopIteration):
        pass
    return saida


def _docs_canvas_projeto(projeto):
    d = _dir_projeto(projeto) / "canvas"
    docs = []
    if d.is_dir():
        for f in sorted(d.glob("*.json")):
            try:
                docs.append(json.loads(f.read_text(encoding="utf-8")))
            except (OSError, json.JSONDecodeError):
                continue
    return docs


def _textos_canvas_projeto(projeto):
    """Corpus de canvases da busca (spec visualizador, 'Rotas de canvas somente leitura')."""
    from . import busca
    return [busca.textos_canvas(doc) for doc in _docs_canvas_projeto(projeto)]


def _tarefas_projeto(dados):
    try:
        grafo = json.loads((dados / "graph.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        grafo = grafo_vazio()
    tela = dados / "canvas"
    docs = []
    if tela.is_dir():
        for p in sorted(tela.glob("*.json")):
            try:
                docs.append(json.loads(p.read_text(encoding="utf-8")))
            except (OSError, json.JSONDecodeError):
                continue
    from .relatorio_tarefa import specs_do_dir

    return grafo, docs, specs_do_dir(dados)


def _indice_canvas_projeto(projeto):
    from . import canvas
    docs = _docs_canvas_projeto(projeto)
    try:
        grafo = json.loads((_dir_projeto(projeto) / "graph.json").read_text(encoding="utf-8"))
        nos = {n["id"]: n for n in grafo.get("nos", [])}
    except (OSError, json.JSONDecodeError):
        nos = {}
    saida = [canvas.resumo(doc, docs, nos) for doc in docs]
    saida.sort(key=lambda r: (r.get("atualizadoEm") or "", r["id"]), reverse=True)
    return saida


class _Handler(SimpleHTTPRequestHandler):
    raiz = None

    def log_message(self, *args):
        pass

    def end_headers(self):
        # estáticos (app.js, temas.js…) sem Cache-Control: o Safari do iPhone os guarda por heurística e
        # mistura index.html novo com JS velho (botões sem ouvinte). no-cache = revalida (304 se não mudou).
        if not any(h.lower().startswith(b"cache-control") for h in self._headers_buffer):
            self.send_header("Cache-Control", "no-cache")
        super().end_headers()

    def _json(self, corpo):
        dados = corpo.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(dados)))
        self.end_headers()
        self.wfile.write(dados)

    def _texto(self, status, corpo, tipo="text/plain"):
        dados = corpo.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", f"{tipo}; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(dados)))
        self.end_headers()
        self.wfile.write(dados)

    def _canvas_markdown(self, rota, pasta_canvas, caminho_grafo_json):
        """`/canvas/<id>.md?secao=&base=`: o canvas em Markdown (a mesma conversão da CLI e do MCP). Só leitura."""
        from . import canvas_markdown
        m = ROTA_CANVAS_MD.match(rota)
        arquivo = pasta_canvas / f"{m.group(1)}.json" if m and len(m.group(1)) <= 80 else None
        if not arquivo or not arquivo.is_file():
            return self.send_error(404, "canvas não encontrado")
        consulta = parse_qs(urlsplit(self.path).query)
        secao = (consulta.get("secao") or [None])[0] or None
        base = (consulta.get("base") or [None])[0] or None
        try:
            doc = json.loads(arquivo.read_text(encoding="utf-8"))
            grafo = json.loads(caminho_grafo_json.read_text(encoding="utf-8")) if caminho_grafo_json.is_file() else grafo_vazio()
            from . import ciclo
            texto = canvas_markdown.exportar(doc, secao=secao, base=base, grafo=grafo, agora=ciclo.agora_dt())
        except ErroKG as e:
            return self._texto(400 if getattr(e, "codigo", "") == "CANVAS_BASE_INVALIDA" else 404, str(e))
        except (OSError, ValueError):
            return self._texto(500, "falha ao converter o canvas")
        return self._texto(200, texto, "text/markdown")

    def _pagina(self, pagina):
        dados = pagina.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(dados)))
        self.end_headers()
        self.wfile.write(dados)

    def _redir_barra(self, rota):
        self.send_response(301)
        self.send_header("Location", rota + "/")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()

    def _projeto_da_rota(self, rota):
        """(projeto, resto) quando o primeiro segmento é um projeto; senão (None, None)."""
        primeiro, sep, resto = rota[1:].partition("/")
        if sep and primeiro and NOME_PROJETO.match(primeiro) and primeiro in listar_projetos():
            return primeiro, "/" + resto
        return None, None

    def _indice_projeto(self, projeto):
        viewer = repo_kg() / "knowledge" / "viewer"
        pagina = (viewer / "index.html").read_text(encoding="utf-8")
        nome = html.escape(projeto)
        return pagina.replace("Ecossistema EngineX", nome, 1) \
            .replace("<title>Grafo de conhecimento — EngineX</title>", f"<title>Grafo de conhecimento — {nome}</title>", 1)

    def _inicio_projeto(self, projeto, com_lista=True):
        """inicio.html (painel de atividade) com o nome do projeto; sem a lista de projetos quando há só um servido."""
        viewer = repo_kg() / "knowledge" / "viewer"
        pagina = (viewer / "inicio.html").read_text(encoding="utf-8")
        nome = html.escape(projeto)
        pagina = pagina.replace('<span id="in-projeto">projeto</span>', f'<span id="in-projeto">{nome}</span>', 1) \
            .replace("<title>Início — kg</title>", f"<title>Início — {nome}</title>", 1)
        return pagina if com_lista else pagina.replace(' data-lista-projetos="1"', "", 1)

    def _inicio_json(self, dir_dados):
        """`/inicio.json`: a atividade recente do projeto para a tela inicial. Só leitura."""
        from . import inicio
        try:
            return self._json(json.dumps(inicio.painel(dir_dados), ensure_ascii=False))
        except (OSError, ValueError):
            return self._texto(500, json.dumps({"codigo": "KG_ERRO", "mensagem": "falha ao ler o diário"}), "application/json")

    def _changes_projeto(self, projeto):
        """changes.html com o nome do projeto da rota (os dados já vêm de /<projeto>/changes/*.json)."""
        viewer = repo_kg() / "knowledge" / "viewer"
        pagina = (viewer / "changes.html").read_text(encoding="utf-8")
        nome = html.escape(projeto)
        return pagina.replace("<small>changes e specs</small>", f"<small>changes e specs · {nome}</small>", 1) \
            .replace("<title>Changes e specs — kg</title>", f"<title>Changes e specs — {nome}</title>", 1)

    def _roadmap_projeto(self, projeto):
        """roadmap.html com o nome do projeto da rota."""
        viewer = repo_kg() / "knowledge" / "viewer"
        pagina = (viewer / "roadmap.html").read_text(encoding="utf-8")
        nome = html.escape(projeto)
        return pagina.replace("<small>roadmap</small>", f"<small>roadmap · {nome}</small>", 1) \
            .replace("<title>Roadmap — kg</title>", f"<title>Roadmap — {nome}</title>", 1)

    def _roadmap_json(self, dir_dados):
        """`/roadmap.json`: as Changes do projeto em raias por fase (sem o graph.json). Só leitura."""
        from . import roadmap
        from .normas import ErroNorma
        try:
            return self._json(json.dumps(roadmap.painel(dir_dados), ensure_ascii=False))
        except (OSError, ValueError, ErroNorma):
            return self._texto(500, json.dumps({"codigo": "KG_ERRO", "mensagem": "falha ao ler as Changes"}),
                               "application/json")

    def _diario(self, dir_dados):
        """`/diario.json?desde=&ate=&dominio=&tarefa=&por=&natureza=&operacao=`: mudanças do período. Só leitura."""
        from . import diario
        consulta = parse_qs(urlsplit(self.path).query)
        p = {k: consulta[k] for k in ("desde", "ate", "dominio", "tarefa", "por", "natureza", "operacao") if k in consulta}
        for k in ("desde", "ate"):
            if k in p:
                p[k] = p[k][0]
        try:
            return self._json(json.dumps(diario.consultar(dir_dados, p), ensure_ascii=False))
        except ErroKG as e:
            corpo = json.dumps(e.como_dict() if hasattr(e, "como_dict") else {"codigo": "KG_ERRO", "mensagem": str(e)},
                               ensure_ascii=False)
            dados = corpo.encode("utf-8")
            self.send_response(400)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", str(len(dados)))
            self.end_headers()
            self.wfile.write(dados)

    def _tarefas(self, dados, tarefa=None, projeto=None, markdown=False):
        from . import relatorio_tarefa

        grafo, docs, specs = _tarefas_projeto(dados)
        if tarefa is None:
            return self._json(json.dumps(relatorio_tarefa.listar(grafo, docs, specs), ensure_ascii=False))
        try:
            resultado = relatorio_tarefa.montar(grafo, docs, tarefa, specs=specs)
            resultado = relatorio_tarefa._com_projeto(resultado, projeto) if projeto else resultado
            if markdown:
                consulta = parse_qs(urlsplit(self.path).query)
                base = (consulta.get("base") or [None])[0]
                texto = relatorio_tarefa.markdown(resultado, projeto or dados.name, base)
                return self._texto(200, texto, "text/markdown")
            return self._json(json.dumps(resultado, ensure_ascii=False))
        except ErroKG as e:
            corpo = e.como_dict() if hasattr(e, "como_dict") else {"codigo": "KG_ERRO", "mensagem": str(e)}
            return self._texto(404, json.dumps(corpo, ensure_ascii=False), "application/json")

    def _tarefas_todos_projetos(self, tarefa=None, markdown=False):
        from . import relatorio_tarefa

        projetos = [(nome, *_tarefas_projeto(_dir_projeto(nome))) for nome in listar_projetos()]
        try:
            if tarefa is None:
                return self._json(json.dumps(relatorio_tarefa.listar_multiplos(projetos), ensure_ascii=False))
            resultado = relatorio_tarefa.montar_multiplos(projetos, tarefa)
            if markdown:
                consulta = parse_qs(urlsplit(self.path).query)
                base = (consulta.get("base") or [None])[0]
                texto = relatorio_tarefa.markdown(resultado, resultado.get("projeto") or "", base)
                return self._texto(200, texto, "text/markdown")
            return self._json(json.dumps(resultado, ensure_ascii=False))
        except ErroKG as e:
            corpo = e.como_dict() if hasattr(e, "como_dict") else {"codigo": "KG_ERRO", "mensagem": str(e)}
            return self._texto(404, json.dumps(corpo, ensure_ascii=False), "application/json")

    @staticmethod
    def _rota_tarefa(rota):
        m = re.fullmatch(r"/tarefa/([a-z0-9]+(?:-[a-z0-9]+)*)\.(json|md)", rota)
        return (m.group(1), m.group(2) == "md") if m else (None, False)

    def _fonte(self, dir_dados):
        """`/fonte.json?item=&indice=`: trecho e estado de uma fonte citada. Só leitura e só em escuta local.

        A rota serve apenas fontes registradas no item (o cliente nunca envia caminho); fora de 127.0.0.1 recusa,
        salvo `KG_FONTES_REMOTAS=1` (risk do design: servidor exposto não vira leitor de código)."""
        from . import fonte_previa

        if self.server.server_address[0] not in ("127.0.0.1", "::1", "localhost") \
                and os.environ.get("KG_FONTES_REMOTAS") != "1":
            return self._texto(403, "fontes apenas em escuta local; use --host 127.0.0.1 (ou KG_FONTES_REMOTAS=1)")
        consulta = parse_qs(urlsplit(self.path).query)
        try:
            corpo = fonte_previa.previa(self.raiz, dir_dados, (consulta.get("item") or [None])[0],
                                        (consulta.get("indice") or [None])[0])
        except ErroKG as e:
            dados = json.dumps(e.como_dict() if hasattr(e, "como_dict") else {"codigo": "KG_ERRO", "mensagem": str(e)},
                               ensure_ascii=False).encode("utf-8")
            self.send_response(400)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", str(len(dados)))
            self.end_headers()
            self.wfile.write(dados)
            return True
        self._json(json.dumps(corpo, ensure_ascii=False))
        return True

    def _normas(self, rota, projeto=None):
        """`/changes/*.json` e `/specs/*.json`: leitura das Changes e specs vigentes (nenhuma escrita)."""
        if not (m := ROTA_NORMAS.match(rota)):
            return False
        from . import armazenamento
        from .normas import servico

        grupo, resto = m.group(1), m.group(2)
        consulta = parse_qs(urlsplit(self.path).query)

        def numero(nome):
            valor = (consulta.get(nome) or [""])[0]
            return int(valor) if valor.isdigit() and int(valor) > 0 else None

        try:
            with armazenamento.projeto(projeto or armazenamento.nome_projeto(self.raiz)):
                if grupo == "specs":
                    dados = servico.spec_listar(self.raiz) if resto == "indice" else \
                        servico.spec_obter(self.raiz, {"capacidade": resto})
                elif resto == "indice":
                    dados = servico.listar(self.raiz)
                elif resto.endswith("/diff"):
                    dados = servico.diff(self.raiz, {"id": resto[:-5], "de": numero("de"), "para": numero("para")})
                else:
                    dados = servico.visao(self.raiz, resto, numero("revisao"))
        except ErroKG as e:
            corpo = e.como_dict() if hasattr(e, "como_dict") else {"codigo": "KG_ERRO", "mensagem": str(e)}
            self._texto(404, json.dumps(corpo, ensure_ascii=False), "application/json")
            return True
        except (OSError, ValueError, KeyError, StopIteration):
            self._texto(500, json.dumps({"codigo": "KG_ERRO", "mensagem": "falha ao ler os dados"}), "application/json")
            return True
        self._json(json.dumps(dados, ensure_ascii=False))
        return True

    def _json_projeto(self, projeto, rota):
        if self._normas(rota, projeto):
            return True
        if rota == "/diario.json":
            self._diario(_dir_projeto(projeto))
        elif rota == "/inicio.json":
            self._inicio_json(_dir_projeto(projeto))
        elif rota == "/roadmap.json":
            self._roadmap_json(_dir_projeto(projeto))
        elif rota == "/tarefas.json":
            self._tarefas(_dir_projeto(projeto), projeto=projeto)
        elif (tarefa := self._rota_tarefa(rota))[0] is not None:
            self._tarefas(_dir_projeto(projeto), tarefa[0], projeto=projeto, markdown=tarefa[1])
        elif rota == "/fonte.json":
            self._fonte(_dir_projeto(projeto))
        elif rota == "/graph.json":
            caminho = _dir_projeto(projeto) / "graph.json"
            self._json(caminho.read_text(encoding="utf-8") if caminho.exists() else serializar(grafo_vazio()))
        elif rota == "/schema.json":
            self._json((_dir_projeto(projeto) / "schema.json").read_text(encoding="utf-8"))
        elif rota == "/canvas/indice.json":
            self._json(json.dumps(_indice_canvas_projeto(projeto), ensure_ascii=False))
        elif rota == "/canvas/textos.json":
            self._json(json.dumps(_textos_canvas_projeto(projeto), ensure_ascii=False))
        elif m := re.match(r"^/canvas/([a-z0-9]+(?:-[a-z0-9]+)*)/diff\.json$", rota):
            from . import canvas, canvas_diff

            try:
                atual = canvas.ler(self.raiz, m.group(1))
            except Exception:
                return self.send_error(404, "canvas não encontrado")
            consulta = parse_qs(urlsplit(self.path).query)
            de_n = int((consulta.get("de") or [atual["revisao"] - 1])[0])
            para_n = int((consulta.get("para") or [atual["revisao"]])[0])
            try:
                de = atual if de_n == atual["revisao"] else canvas.ler_revisao(self.raiz, m.group(1), de_n)
                para = atual if para_n == atual["revisao"] else canvas.ler_revisao(self.raiz, m.group(1), para_n)
            except ErroKG as e:
                return self._texto(404, json.dumps(e.como_dict(), ensure_ascii=False), tipo="application/json")
            self._json(json.dumps(canvas_diff.comparar(de, para), ensure_ascii=False))
        elif (m := re.match(r"^/canvas/([a-z0-9]+(?:-[a-z0-9]+)*)/revisao/(\d+)\.json$", rota)):
            from . import canvas

            try:
                self._json(json.dumps(canvas.ler_revisao(self.raiz, m.group(1), int(m.group(2))), ensure_ascii=False))
            except ErroKG as e:
                return self._texto(404, json.dumps(e.como_dict(), ensure_ascii=False), tipo="application/json")
        elif m := re.match(r"^/canvas/([a-z0-9]+(?:-[a-z0-9]+)*)/revisoes\.json$", rota):
            from . import canvas

            try:
                atual = canvas.ler(self.raiz, m.group(1))
            except Exception:
                return self.send_error(404, "canvas não encontrado")
            guardadas = sorted(int(p.stem) for p in canvas.dir_revisoes(self.raiz, m.group(1)).glob("*.json")) \
                if canvas.dir_revisoes(self.raiz, m.group(1)).is_dir() else []
            historico = {h.get("revisao"): h for h in atual.get("historico", [])}
            saida = [{"revisao": n, "guardada": n in guardadas or n == atual["revisao"],
                      "em": historico.get(n, {}).get("em") or (atual["atualizadoEm"] if n == atual["revisao"] else None),
                      "por": historico.get(n, {}).get("por") or (atual["atualizadoPor"] if n == atual["revisao"] else None)}
                     for n in range(1, atual["revisao"] + 1)]
            self._json(json.dumps({"atual": atual["revisao"], "revisoes": saida}, ensure_ascii=False))
        elif rota.startswith("/canvas/") and rota.endswith(".json"):
            m = ROTA_CANVAS.match(rota)
            arquivo = _dir_projeto(projeto) / "canvas" / f"{m.group(1)}.json" if m and len(m.group(1)) <= 80 else None
            if not arquivo or not arquivo.is_file():
                self.send_error(404, "canvas não encontrado")
            else:
                self._json(arquivo.read_text(encoding="utf-8"))
        elif rota.startswith("/canvas/") and rota.endswith(".md"):
            self._canvas_markdown(rota, _dir_projeto(projeto) / "canvas", _dir_projeto(projeto) / "graph.json")
        else:
            return False
        return True

    def do_GET(self):
        rota = self.path.split("?", 1)[0].split("#", 1)[0]
        if rota in ("/projetos", "/projetos/"):
            viewer = repo_kg() / "knowledge" / "viewer"
            return self._pagina((viewer / "home.html").read_text(encoding="utf-8"))
        if rota == "/projetos.json":
            return self._json(json.dumps(resumo_projetos(), ensure_ascii=False))
        if not os.environ.get("KG_PROJETO") and rota in ("/", "/index.html"):
            viewer = repo_kg() / "knowledge" / "viewer"
            return self._pagina((viewer / "home.html").read_text(encoding="utf-8"))
        if not os.environ.get("KG_PROJETO") and rota in ("/changes.html", "/roadmap.html"):
            # sem projeto na rota não há de quem mostrar Changes: escolha o projeto primeiro
            self.send_response(302)
            self.send_header("Location", "/projetos/")
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            return None
        projeto, resto = self._projeto_da_rota(rota)
        if projeto is None and rota[1:] and "/" not in rota[1:] \
                and NOME_PROJETO.match(rota[1:]) and rota[1:] in listar_projetos():
            return self._redir_barra(rota)
        if projeto is not None:
            # páginas montadas pelo servidor com o projeto da rota (não o arquivo estático)
            if resto in ("", "/"):
                return self._pagina(self._inicio_projeto(projeto))
            if resto == "/index.html":
                return self._pagina(self._indice_projeto(projeto))
            if resto == "/changes.html":
                return self._pagina(self._changes_projeto(projeto))
            if resto == "/roadmap.html":
                return self._pagina(self._roadmap_projeto(projeto))
            if self._json_projeto(projeto, resto):
                return None
            self.path = resto  # estático do visualizador (app.js, css, canvas.html…), relativo ao projeto
            return super().do_GET()
        if self._normas(rota):
            return None
        if rota == "/":
            # com KG_PROJETO a raiz é a tela inicial do projeto; o grafo fica em /index.html
            from . import armazenamento
            return self._pagina(self._inicio_projeto(armazenamento.nome_projeto(self.raiz), com_lista=False))
        if rota == "/inicio.json":
            return self._inicio_json(dir_conhecimento(self.raiz))
        if rota == "/roadmap.json":
            return self._roadmap_json(dir_conhecimento(self.raiz))
        if rota == "/roadmap.html":
            from . import armazenamento
            return self._pagina(self._roadmap_projeto(armazenamento.nome_projeto(self.raiz)))
        if rota == "/graph.json":
            caminho = caminho_grafo(self.raiz)
            corpo = caminho.read_text(encoding="utf-8") if caminho.exists() else serializar(grafo_vazio())
            return self._json(corpo)
        if rota == "/diario.json":
            return self._diario(dir_conhecimento(self.raiz))
        if rota == "/tarefas.json":
            return self._tarefas_todos_projetos()
        if (tarefa := self._rota_tarefa(rota))[0] is not None:
            return self._tarefas_todos_projetos(tarefa[0], markdown=tarefa[1])
        if rota == "/fonte.json":
            return self._fonte(dir_conhecimento(self.raiz))
        if rota == "/schema.json":
            return self._json((dir_conhecimento(self.raiz) / "schema.json").read_text(encoding="utf-8"))
        if rota == "/canvas/indice.json":
            from . import canvas
            return self._json(json.dumps(canvas.listar(self.raiz), ensure_ascii=False))
        if rota == "/canvas/textos.json":
            from . import servico
            return self._json(json.dumps(servico.textos_canvases(self.raiz), ensure_ascii=False))
        if rota.startswith("/canvas/") and rota.endswith(".json"):
            m = ROTA_CANVAS.match(rota)
            arquivo = dir_conhecimento(self.raiz) / "canvas" / f"{m.group(1)}.json" if m and len(m.group(1)) <= 80 else None
            if not arquivo or not arquivo.is_file():
                return self.send_error(404, "canvas não encontrado")
            return self._json(arquivo.read_text(encoding="utf-8"))
        if rota.startswith("/canvas/") and rota.endswith(".md"):
            return self._canvas_markdown(rota, dir_conhecimento(self.raiz) / "canvas", caminho_grafo(self.raiz))
        return super().do_GET()

    def do_POST(self):
        self.send_error(405, "visualizador somente leitura")

    do_PUT = do_DELETE = do_PATCH = do_POST


def criar_servidor(raiz, porta=PORTA_PADRAO, host=HOST_PADRAO):
    handler = type("Handler", (_Handler,), {"raiz": raiz})
    viewer = repo_kg() / "knowledge" / "viewer"
    if not (viewer / "index.html").is_file():
        raise ErroKG(f"visualizador não encontrado em {viewer}")
    try:
        return ThreadingHTTPServer((host, porta), partial(handler, directory=str(viewer)))
    except OSError as e:
        if e.errno == errno.EADDRINUSE:
            raise ErroKG(f"a porta {porta} já está em uso; escolha outra com --porta <n>")
        raise
