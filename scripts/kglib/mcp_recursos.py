"""Resources do kg (spec conhecimento-canvas/integracao-agentes, "Resources do kg" e "Assinatura de resources").

URIs estáveis para anexar conteúdo do kg à conversa do host: nós e arestas em Markdown legível, canvases e seções em
JSON (a DSL com a revisão) e a saúde do grafo. `listar` pagina; `templates` publica os modelos. Puro: quem chama
responde ao host. A assinatura (subscribe) vive no processo do servidor (`mcp.py`), que observa o disco.
"""

import json
import re

from . import ErroKG, armazenamento, ciclo

FORMATOS = ("kg://<projeto>/no/<id>", "kg://<projeto>/aresta/<id>", "kg://<projeto>/canvas/<id>",
            "kg://<projeto>/canvas/<id>/secao/<secao>", "kg://<projeto>/saude")
MAX_RECURSOS_PAGINA = 200
URI = re.compile(r"^kg://([a-z0-9-]+)/([a-z]+)(?:/(.+))?$")

_TIPOS = {"no", "aresta", "canvas", "saude"}


def _erro_uri(uri):
    raise ErroKG(f"URI de resource inválida: {uri!r}. Formatos aceitos: {' | '.join(FORMATOS)}")


def parse_uri(uri, projeto):
    """(tipo, alvo, secao) da URI, conferindo o projeto ativo; outra pasta é erro, como um caminho absoluto errado."""
    if not isinstance(uri, str):
        _erro_uri(uri)
    m = URI.match(uri)
    if not m or m.group(2) not in _TIPOS:
        _erro_uri(uri)
    if m.group(1) != projeto:
        raise ErroKG(f"URI de projeto inexistente: {uri!r} (o padrão é {projeto!r}; veja a ferramenta kg_projetos)")
    tipo, resto = m.group(2), m.group(3)
    if tipo == "saude":  # sem id: kg://<projeto>/saude
        if resto:
            _erro_uri(uri)
        return "saude", "saude", None
    if not resto:
        _erro_uri(uri)
    partes = resto.split("/")
    if tipo == "canvas" and len(partes) == 3 and partes[1] == "secao":
        return "canvas", partes[0], partes[2]
    if len(partes) != 1:
        _erro_uri(uri)
    return tipo, partes[0], None


def _fonte(f):
    resto = f.get("repo") or f.get("caminho") or f.get("url") or f.get("referencia") or ""
    linhas = f":{f['linhas'][0]}-{f['linhas'][1]}" if f.get("linhas") else ""
    return f"- {f['tipo']}:{resto}{linhas}"


def _markdown_no(no, relacoes):
    c = no.get("ciclo") or {}
    linhas = [f"# {no.get('titulo')}", "",
              f"tipo: **{no.get('tipo')}** · status efetivo: **{ciclo.status_efetivo(no)}** · nível: {c.get('nivel', 0)}",
              f"próxima revisão: {c.get('proximaRevisao')}"]
    if no.get("resumo"):
        linhas += ["", no["resumo"]]
    if no.get("detalhes"):
        linhas += ["", "## Detalhes", "", no["detalhes"]]
    if no.get("fontes"):
        linhas += ["", "## Fontes", *[f"{_fonte(f)}" for f in no["fontes"]]]
    if relacoes:
        linhas += ["", "## Relações", *[f"- {r}" for r in relacoes]]
    return "\n".join(linhas) + "\n"


def _relacoes_no(grafo, no_id):
    saida = []
    for a in grafo["arestas"]:
        if no_id not in (a["origem"], a["destino"]):
            continue
        seta = "→" if a["origem"] == no_id else "←"
        outro = a["destino"] if a["origem"] == no_id else a["origem"]
        saida.append(f"{seta} **{a['tipo']}** {outro} ({a.get('proximidade')}): {a.get('descricao')}")
    return saida


def _markdown_aresta(a, nos):
    c = a.get("ciclo") or {}
    linhas = [f"# {a['origem']} → {a['tipo']} → {a['destino']}", "",
              f"status efetivo: **{ciclo.status_efetivo(a)}** · proximidade: {a.get('proximidade')}",
              a.get("descricao") or ""]
    for papel, rotulo in (("origem", "Origem"), ("destino", "Destino")):
        no = nos.get(a[papel])
        linhas += ["", f"## {rotulo}", f"- {a[papel]}: {no.get('titulo') if no else '?'}"]
    if a.get("fontes"):
        linhas += ["", "## Fontes", *[f"{_fonte(f)}" for f in a["fontes"]]]
    return "\n".join(linhas) + "\n"


def _ler(raiz, tipo, alvo, secao):
    """(mimeType, texto) da URI; erros de leitura sobem (não encontrado, seção inexistente)."""
    from . import servico

    grafo = armazenamento.carregar(raiz)
    if tipo == "no":
        nos = {n["id"]: n for n in grafo["nos"]}
        if alvo not in nos:
            raise ErroKG(f"nó não encontrado: {alvo}")
        return "text/markdown", _markdown_no(nos[alvo], _relacoes_no(grafo, alvo))
    if tipo == "aresta":
        nos = {n["id"]: n for n in grafo["nos"]}
        aresta = next((a for a in grafo["arestas"] if a["id"] == alvo), None)
        if aresta is None:
            raise ErroKG(f"aresta não encontrada: {alvo}")
        return "text/markdown", _markdown_aresta(aresta, nos)
    if tipo == "saude":
        return "application/json", json.dumps(servico.saude(raiz), ensure_ascii=False, indent=1)
    # canvas: inteiro ou só a seção (mesma leitura do canvas_obter)
    if secao:
        doc = servico.canvas_obter(raiz, {"id": alvo, "secao": secao})
    else:
        doc = servico.canvas_obter(raiz, {"id": alvo})
    return "application/json", json.dumps(doc, ensure_ascii=False, indent=1)


def ler(raiz, projeto, uri):
    """Resposta MCP de `resources/read` para a URI (contents com uri, mimeType e text)."""
    tipo, alvo, secao = parse_uri(uri, projeto)
    mime, texto = _ler(raiz, tipo, alvo, secao)
    return {"contents": [{"uri": uri, "mimeType": mime, "text": texto}]}


def listar(raiz, projeto, cursor=None):
    """Canvases e nós não obsoletos (nome e descrição curta), paginados com `nextCursor`."""
    from . import canvas as mod_canvas

    offset = int(cursor) if cursor else 0
    itens = [{"uri": f"kg://{projeto}/canvas/{d['id']}", "name": d["titulo"],
              "description": (d.get("descricao") or "")[:120] or f"canvas r{d['revisao']}"}
             for d in mod_canvas.todos(raiz)]
    itens += [{"uri": f"kg://{projeto}/no/{n['id']}", "name": n.get("titulo", n["id"]),
               "description": (n.get("resumo") or "")[:120]}
              for n in armazenamento.carregar(raiz)["nos"]
              if (n.get("ciclo") or {}).get("status") != "obsoleto"]
    itens.sort(key=lambda x: x["uri"])
    pagina = itens[offset:offset + MAX_RECURSOS_PAGINA]
    saida = {"resources": pagina}
    if offset + MAX_RECURSOS_PAGINA < len(itens):
        saida["nextCursor"] = str(offset + MAX_RECURSOS_PAGINA)
    return saida


def templates(projeto):
    """Modelos de URI para o host autocompletar (`resources/templates/list`)."""
    return {"templates": [
        {"uriTemplate": f"kg://{projeto}/no/{{id}}", "name": "Nó do grafo", "mimeType": "text/markdown",
         "description": "Fato atômico com fonte: título, resumo, status, fontes e relações"},
        {"uriTemplate": f"kg://{projeto}/aresta/{{id}}", "name": "Aresta", "mimeType": "text/markdown",
         "description": "Relação descrita entre dois nós (id <origem>|<tipo>|<destino>)"},
        {"uriTemplate": f"kg://{projeto}/canvas/{{id}}", "name": "Canvas", "mimeType": "application/json",
         "description": "Documento visual completo, com a revisão atual"},
        {"uriTemplate": f"kg://{projeto}/canvas/{{id}}/secao/{{secao}}", "name": "Seção de canvas",
         "mimeType": "application/json", "description": "Só a seção pedida, na ordem do documento"},
        {"uriTemplate": f"kg://{projeto}/saude", "name": "Saúde do grafo", "mimeType": "application/json",
         "description": "Relatório de saúde: por status, nível, domínio e lacunas"},
    ]}


def assinatura_valida(raiz, projeto, uri):
    """Confere que a URI é legível antes de aceitar a assinatura (erro cedo em vez de notificar nada)."""
    tipo, alvo, secao = parse_uri(uri, projeto)
    mime, texto = _ler(raiz, tipo, alvo, secao)
    return texto


def conjunto(raiz):
    """Ids atuais (nós + canvases): mudar aqui é `list_changed` (spec "Assinatura de resources")."""
    from . import canvas as mod_canvas

    nos = {n["id"] for n in armazenamento.carregar(raiz)["nos"]}
    return nos | {d["id"] for d in mod_canvas.todos(raiz)}
