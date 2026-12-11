"""Semeadura idempotente dos nós-âncora: serviços e seções da documentação técnica."""

import re

from . import ErroKG
from . import modelo

DOCS = "docs/documentacao-tecnica-da-plataforma-enginex"
RAIZ_PLATAFORMA = "conceito:plataforma-enginex"


def _limpar(texto):
    texto = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", texto)
    texto = re.sub(r"[*_`]+", "", texto)
    return " ".join(texto.split())


def _truncar(texto, maximo):
    if len(texto) <= maximo:
        return texto
    corte = texto[: maximo - 1].rsplit(" ", 1)[0]
    return corte.rstrip(",;:") + "…"


def extrair_markdown(caminho):
    """Retorna (titulo, primeiro_paragrafo) de um Markdown."""
    titulo, paragrafo, em_codigo = None, [], False
    for linha in caminho.read_text(encoding="utf-8", errors="replace").splitlines():
        s = linha.strip()
        if s.startswith("```"):
            em_codigo = not em_codigo
            continue
        if em_codigo:
            continue
        if s.startswith("# ") and titulo is None:
            titulo = _limpar(s[2:])
            continue
        if not s:
            if paragrafo:
                break
            continue
        if s.startswith(("#", "!", "<", "[!", "|", "- ", "* ", ">")) or re.match(r"\d+\. ", s):
            if paragrafo:
                break
            continue
        paragrafo.append(s)
    return titulo, _limpar(" ".join(paragrafo))


def _adicionar(grafo, dados, schema, raiz, agora, relatorio, autoria):
    nos, _ = modelo.indice(grafo)
    if dados["id"] in nos:
        relatorio["existentes"].append(dados["id"])
        return
    try:
        # âncoras derivadas de repositório/documento: o id já é a identidade (sem detecção de quase duplicatas)
        modelo.adicionar_no(grafo, dados, schema, raiz, agora, duplicatas=False, **autoria)
        relatorio["criados"].append(dados["id"])
    except ErroKG as e:
        relatorio["ignorados"].append(f"{dados['id']}: {e}")


def _ligar(grafo, origem, destino, descricao, schema, raiz, agora, relatorio, autoria):
    nos, arestas = modelo.indice(grafo)
    if origem not in nos or destino not in nos:
        return
    if modelo.id_aresta(origem, "parte-de", destino) in arestas:
        return
    modelo.ligar(grafo, origem, "parte-de", destino, descricao, schema, raiz,
                 proximidade=0.3, agora=agora, **autoria)
    relatorio["arestas"] += 1


def semear(grafo, schema, raiz, agora=None, por=None, sessao=None):
    relatorio = {"criados": [], "existentes": [], "ignorados": [], "arestas": 0}
    autoria = {"por": por, "sessao": sessao}
    tmax = schema["resumoMaximo"]

    indice_docs = raiz / DOCS / "index.md"
    if indice_docs.is_file():
        titulo, par = extrair_markdown(indice_docs)
        _adicionar(grafo, {
            "id": RAIZ_PLATAFORMA, "tipo": "conceito",
            "titulo": "Plataforma EngineX",
            "resumo": _truncar(par or titulo or "Plataforma EngineX.", tmax),
            "tags": ["ancora", "plataforma"],
            "fontes": [{"tipo": "doc", "caminho": f"{DOCS}/index.md"}],
        }, schema, raiz, agora, relatorio, autoria)

    projetos = raiz / "enginex-projects"
    for repo in sorted(p for p in projetos.iterdir() if p.is_dir()) if projetos.is_dir() else []:
        arquivo = next((n for n in ("CLAUDE.md", "README.md") if (repo / n).is_file()), None)
        if not arquivo:
            relatorio["ignorados"].append(f"servico:{repo.name}: sem CLAUDE.md nem README.md")
            continue
        _, par = extrair_markdown(repo / arquivo)
        nid = f"servico:{modelo.slugificar(repo.name)}"
        _adicionar(grafo, {
            "id": nid, "tipo": "servico", "titulo": repo.name,
            "resumo": _truncar(par or f"Repositório {repo.name} da plataforma EngineX.", tmax),
            "tags": ["ancora", "servico"],
            "fontes": [{"tipo": "codigo", "repo": repo.name, "caminho": arquivo}],
        }, schema, raiz, agora, relatorio, autoria)
        _ligar(grafo, nid, RAIZ_PLATAFORMA,
               f"{repo.name} é um dos repositórios que compõem a plataforma EngineX.",
               schema, raiz, agora, relatorio, autoria)

    secoes = raiz / DOCS
    for secao in sorted(p for p in secoes.iterdir() if p.is_dir()) if secoes.is_dir() else []:
        indice = secao / "index.md"
        if not indice.is_file():
            continue
        titulo, par = extrair_markdown(indice)
        nid = f"conceito:{modelo.slugificar(secao.name)}"
        _adicionar(grafo, {
            "id": nid, "tipo": "conceito", "titulo": titulo or secao.name,
            "resumo": _truncar(par or f"Seção '{titulo or secao.name}' da documentação técnica.", tmax),
            "tags": ["ancora", "documentacao"],
            "fontes": [{"tipo": "doc", "caminho": f"{DOCS}/{secao.name}/index.md"}],
        }, schema, raiz, agora, relatorio, autoria)
        _ligar(grafo, nid, RAIZ_PLATAFORMA,
               f"'{titulo or secao.name}' é uma seção da documentação técnica da plataforma.",
               schema, raiz, agora, relatorio, autoria)
    return relatorio
