"""Geradores de blocos do canvas (spec conhecimento-canvas/integracao-agentes, "Geradores de blocos").

Cada gerador devolve blocos DSL prontos e válidos para o agente incluir no documento; nada é gravado. Os ids levam
um prefixo por chamada (padrão: o nome do gerador) para que o mesmo gerador possa ser usado duas vezes no documento.
Parâmetros inválidos falham com `ErroDSL` (codigo, caminho, dica), como a validação do canvas.
"""

import math

from . import armazenamento, busca, canvas, canvas_dsl, ciclo, modelo
from .canvas_dsl import ErroDSL, em

GERADORES = ("nos", "relacoes", "dados", "linha-tempo-tarefa", "modelo")
COMUNS = ("gerador", "prefixo")
PARAMETROS = {
    "nos": ("nos", "cartoes", "titulo"),
    "relacoes": ("no", "profundidade", "titulo"),
    "dados": ("colunas", "linhas", "unidade", "grafico", "titulo", "fontes", "procedencia"),
    "linha-tempo-tarefa": ("tarefa", "titulo"),
    "modelo": ("canvas",),
}
LIMITE_ARESTAS = 24
LIMITE_EVENTOS = 40
GRAFICOS = {"barras": (1, 12, 4), "linhas": (2, 24, 6)}  # categorias mínimas, máximas e séries máximas
PROCEDENCIAS = ("verificado", "inferido", "hipotetico")


def _erro(caminho, mensagem, dica, codigo="DSL_ESQUEMA_INVALIDO"):
    return ErroDSL(codigo, mensagem, caminho, dica)


def _cortar(texto, maximo):
    texto = " ".join(str(texto or "").split())
    return texto if len(texto) <= maximo else texto[:maximo - 1].rstrip() + "…"


def _slug(texto, padrao="x"):
    return modelo.slugificar(str(texto))[:40].strip("-") or padrao


def _prefixo(p, gerador):
    pref = p.get("prefixo", gerador)
    if not isinstance(pref, str) or not canvas_dsl.ID.match(pref) or len(pref) > 40:
        raise _erro("prefixo", f"prefixo inválido: {pref!r}", "Use minúsculas, dígitos, '-' ou '_' (até 40), começando por letra ou dígito")
    return pref


def _lista_ids(p, campo, minimo, maximo):
    v = p.get(campo)
    if not isinstance(v, list) or not minimo <= len(v) <= maximo:
        raise _erro(campo, f"'{campo}' deve ser uma lista com {minimo} a {maximo} ids de nós", "Ex.: [\"servico:enginex-wallet\"]")
    for i, x in enumerate(v):
        if not isinstance(x, str) or not canvas_dsl.ID_NO.match(x):
            raise _erro(em(campo, i), f"id de nó inválido: {x!r}", "Use o id do grafo no formato <tipo>:<slug>")
    return v


def _titulo(p):
    t = p.get("titulo")
    if t is None:
        return {}
    if not isinstance(t, str) or not t.strip() or len(t) > 200:
        raise _erro("titulo", "título inválido", "Use um texto de 1 a 200 caracteres")
    return {"titulo": t.strip()}


def _procedencia(item, agora):
    """`verificado` quando o item do grafo tem fonte e está ativo; `inferido` caso contrário (sem fonte própria, vencido,
    suspeito ou obsoleto: o fato não está confirmado agora)."""
    return "verificado" if item.get("fontes") and ciclo.status_efetivo(item, agora) == "ativo" else "inferido"


def _aviso_status(itens, agora, caminho):
    """Aviso de nível `gerador` com os itens do grafo que não estão ativos (suspeito, vencido ou obsoleto)."""
    fora = [(i["id"], ciclo.status_efetivo(i, agora)) for i in itens if ciclo.status_efetivo(i, agora) != "ativo"]
    if not fora:
        return []
    lista = ", ".join(f"{i} ({st})" for i, st in fora[:10]) + (f" e mais {len(fora) - 10}" if len(fora) > 10 else "")
    return [{"nivel": "gerador", "caminho": caminho, "mensagem": f"itens do grafo que não estão ativos: {lista}",
             "dica": "Revalide-os (kg_revalidar) antes de apoiar o canvas neles; no bloco gerado ficam como 'inferido'"}]


def _grafo_e_nos(raiz):
    grafo = armazenamento.carregar(raiz)
    return grafo, {n["id"]: n for n in grafo["nos"]}


def _no(nos, nid, caminho):
    if nid not in nos:
        raise _erro(caminho, f"nó inexistente no grafo: {nid}", "Busque o id com 'kg buscar' ou crie o nó", "DSL_REFERENCIA_INVALIDA")
    return nos[nid]


# ------------------------------------------------------------------ nos

def _gerar_nos(raiz, schema, p, pref, agora):
    ids = list(dict.fromkeys(_lista_ids(p, "nos", 1, 40)))
    _, nos = _grafo_e_nos(raiz)
    linhas, cartoes = [], []
    for i, nid in enumerate(ids):
        n = _no(nos, nid, em("nos", i))
        linhas.append([_cortar(n["titulo"], 1000), n["tipo"], _cortar(n["resumo"], 1000), ciclo.status_efetivo(n, agora)])
        cartoes.append({"titulo": _cortar(n["titulo"], 200), "texto": _cortar(n["resumo"], 2000), "no": nid, "rotulo": n["tipo"][:60]})
    blocos = [{"id": f"{pref}-tabela", "tipo": "tabela", "colunas": ["Título", "Tipo", "Resumo", "Status"],
               "linhas": linhas[:100], "legenda": "Recorte do grafo no momento da geração; o bloco 'grafo' abaixo é vivo."},
              {"id": f"{pref}-grafo", "tipo": "grafo", "nos": ids, "profundidade": 0}]
    if p.get("cartoes"):
        if len(cartoes) > 24:
            raise _erro("cartoes", f"{len(cartoes)} nós; cartões aceitam até 24", "Peça até 24 nós ou omita 'cartoes'", "DSL_LIMITE_EXCEDIDO")
        blocos.insert(1, {"id": f"{pref}-cartoes", "tipo": "cartoes", "itens": cartoes})
    blocos[0].update(_titulo(p))
    avisos = _aviso_status([nos[i] for i in ids], agora, "nos")
    return {"blocos": blocos, "nos": ids, "avisos": avisos}, ids


# ------------------------------------------------------------------ relacoes

def _gerar_relacoes(raiz, schema, p, pref, agora):
    centro = p.get("no")
    if not isinstance(centro, str) or not canvas_dsl.ID_NO.match(centro):
        raise _erro("no", f"id de nó inválido: {centro!r}", "Use o id do grafo no formato <tipo>:<slug>")
    prof = p.get("profundidade", 1)
    if isinstance(prof, bool) or not isinstance(prof, int) or prof not in (1, 2):
        raise _erro("profundidade", f"profundidade inválida: {prof!r}", "Use 1 ou 2 saltos")
    grafo, nos = _grafo_e_nos(raiz)
    _no(nos, centro, "no")
    viz = busca.vizinhos(grafo, centro, profundidade=prof, agora=agora)
    nivel = {centro: 0, **{v["no"]["id"]: v["profundidade"] for v in viz}}
    candidatas = [a for a in grafo["arestas"] if a["origem"] in nivel and a["destino"] in nivel
                  and a["ciclo"]["status"] != "obsoleto"]
    # específicas antes de 'relacionado-a'; depois as mais próximas do centro e as mais fortes
    candidatas.sort(key=lambda a: (a["tipo"] == "relacionado-a", max(nivel[a["origem"]], nivel[a["destino"]]),
                                   -a["proximidade"], a["id"]))
    avisos = []
    if len(candidatas) > LIMITE_ARESTAS:
        avisos.append({"nivel": "gerador", "caminho": "profundidade",
                       "mensagem": f"{len(candidatas)} relações; mantidas as {LIMITE_ARESTAS} mais específicas e próximas do nó",
                       "dica": "Use profundidade 1 ou outro nó para ver o restante"})
        candidatas = candidatas[:LIMITE_ARESTAS]
    usados = {centro} | {x for a in candidatas for x in (a["origem"], a["destino"])}
    ordem = [centro] + sorted(usados - {centro}, key=lambda n: (nivel[n], n))
    idx = {}
    for nid in ordem:
        base = f"{pref}-{_slug(nid.replace(':', '-'), 'no')}"[:60]
        nome, k = base, 2
        while nome in idx.values():
            nome, k = f"{base}-{k}", k + 1
        idx[nid] = nome
    dnos = [{"id": idx[nid], "rotulo": _cortar(nos[nid]["titulo"], 160), "natureza": nos[nid]["tipo"][:40], "no": nid,
             "detalhes": _cortar(nos[nid]["resumo"], 1000), "procedencia": _procedencia(nos[nid], agora),
             **({"importancia": "primaria"} if nid == centro else {})} for nid in ordem]
    arestas = [{"id": f"{pref}-a{i}", "de": idx[a["origem"]], "para": idx[a["destino"]], "rotulo": _cortar(a["descricao"], 160),
                "detalhes": _cortar(f"{a['tipo']}: {a['descricao']}", 1000), "procedencia": _procedencia(a, agora)}
               for i, a in enumerate(candidatas, 1)]
    bloco = {"id": f"{pref}-diagrama", "tipo": "diagrama", "nos": dnos, "arestas": arestas, **_titulo(p)}
    avisos += _aviso_status([nos[n] for n in ordem] + candidatas, agora, "no")
    return {"blocos": [bloco], "nos": ordem, "avisos": avisos}, ordem


# ------------------------------------------------------------------ dados

def _numero(v, caminho):
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v):
        raise _erro(caminho, f"valor não numérico: {v!r}",
                    "Envie o número e a unidade separados: o número em 'linhas' (ex.: 312) e a unidade em 'unidade' (ex.: \"s\")")
    if abs(v) > 1e9:
        raise _erro(caminho, f"valor fora de -1e9..1e9: {v!r}", "Use uma unidade maior (ex.: milhões) e envie o número reduzido",
                    "DSL_LIMITE_EXCEDIDO")
    return v


def _gerar_dados(raiz, schema, p, pref, agora):
    colunas, linhas = p.get("colunas"), p.get("linhas")
    if not isinstance(colunas, list) or not 2 <= len(colunas) <= 12 or not all(isinstance(c, str) and c.strip() for c in colunas):
        raise _erro("colunas", "colunas deve ser uma lista de 2 a 12 textos (categoria e uma ou mais séries)",
                    "Ex.: [\"Suíte\", \"Duração\"]")
    if not isinstance(linhas, list) or not linhas:
        raise _erro("linhas", "linhas deve ser uma lista não vazia de linhas com um valor por coluna", "Ex.: [[\"wallet\", 312]]")
    grafico = p.get("grafico", "barras")
    if grafico not in (*GRAFICOS, "nenhum"):
        raise _erro("grafico", f"gráfico inválido: {grafico!r}", "Use 'barras', 'linhas' ou 'nenhum' (só a tabela)")
    unidade = p.get("unidade")
    if unidade is not None and (not isinstance(unidade, str) or not unidade.strip() or len(unidade) > 20 or "\n" in unidade):
        raise _erro("unidade", "unidade inválida", "Use um texto curto de uma linha (até 20 caracteres), ex.: \"ms\"")
    if len(linhas) > 100:
        raise _erro("linhas", f"{len(linhas)} linhas; a tabela aceita até 100", "Resuma ou divida os dados", "DSL_LIMITE_EXCEDIDO")
    if grafico != "nenhum":  # limites do gráfico conferidos antes de percorrer as células
        minimo, maximo, max_series = GRAFICOS[grafico]
        if not minimo <= len(linhas) <= maximo:
            raise _erro("linhas", f"{len(linhas)} linhas; o gráfico '{grafico}' aceita de {minimo} a {maximo}",
                        "Reduza as linhas ou use 'grafico': 'nenhum'", "DSL_LIMITE_EXCEDIDO")
        if len(colunas) - 1 > max_series:
            raise _erro("colunas", f"{len(colunas) - 1} séries; o gráfico '{grafico}' aceita até {max_series}",
                        "Reduza as colunas ou use 'grafico': 'nenhum'", "DSL_LIMITE_EXCEDIDO")
    categorias, series = [], [[] for _ in colunas[1:]]
    for i, linha in enumerate(linhas):
        c = em("linhas", i)
        if not isinstance(linha, list) or len(linha) != len(colunas):
            raise _erro(c, f"linha com {len(linha) if isinstance(linha, list) else 'formato inválido'}; esperado {len(colunas)} células",
                        "Cada linha tem a categoria e um valor numérico por série, na ordem de 'colunas'")
        rotulo = linha[0]
        if isinstance(rotulo, bool) or not isinstance(rotulo, (str, int, float)) or not str(rotulo).strip():
            raise _erro(em(c, 0), f"categoria inválida: {rotulo!r}", "Use um texto curto para a categoria")
        rotulo = str(rotulo).strip()
        if len(rotulo) > 80 or "\n" in rotulo:
            raise _erro(em(c, 0), "categoria com mais de 80 caracteres ou várias linhas", "Use um rótulo curto de uma linha")
        categorias.append(rotulo)
        for j, v in enumerate(linha[1:]):
            series[j].append(_numero(v, em(c, j + 1)))
    fontes = p.get("fontes")
    if fontes is not None and (not isinstance(fontes, list) or not all(isinstance(f, (str, dict)) for f in fontes)):
        raise _erro("fontes", "fontes deve ser uma lista", "Use a notação curta (codigo:<repo>:<caminho>, doc:..., pesquisa:..., conversa:...)")
    proc = p.get("procedencia") or ("verificado" if fontes else "inferido")
    if proc not in PROCEDENCIAS:
        raise _erro("procedencia", f"procedência inválida: {proc!r}", f"Use: {', '.join(PROCEDENCIAS)}")
    tabela = {"id": f"{pref}-tabela", "tipo": "tabela", "colunas": [_cortar(c, 120) for c in colunas], "linhas": [
        [c, *[s[i] for s in series]] for i, c in enumerate(categorias)], **_titulo(p)}
    if unidade:
        tabela["legenda"] = f"Unidade: {unidade.strip()}"
    blocos = [tabela]
    if grafico != "nenhum":
        vistos, dados_series = set(), []
        for j, nome in enumerate(colunas[1:]):
            sid = f"{pref}-{_slug(nome, 's')}"[:60]
            if sid in vistos:
                sid = f"{pref}-s{j + 1}"
            vistos.add(sid)
            dados_series.append({"id": sid, "rotulo": _cortar(nome, 80), "valores": series[j], "procedencia": proc})
        dados = {"categorias": categorias, "series": dados_series, **({"unidade": unidade.strip()} if unidade else {})}
        blocos.append({"id": f"{pref}-grafico", "tipo": "visual", "padrao": grafico, "dados": dados, **_titulo(p)})
    res = {"blocos": blocos}
    if fontes:
        res["fontes"] = fontes
    return res, None


# ------------------------------------------------------------------ linha-tempo-tarefa

def _gerar_linha_tempo(raiz, schema, p, pref, agora):
    tag = modelo.tag_tarefa(p.get("tarefa"))
    if not tag:
        raise _erro("tarefa", "informe a tarefa", "Use o id da tarefa (ex.: \"ie-582\"); ela é a tag 'tarefa-<id>' dos nós")
    grafo, _ = _grafo_e_nos(raiz)
    itens = [n for n in grafo["nos"] if tag in n.get("tags", [])]
    if not itens:
        raise _erro("tarefa", f"nenhum nó com a tag {tag}", "Confira o id da tarefa; os nós a trazem em 'tags' (kg buscar --tarefa)",
                    "DSL_REFERENCIA_INVALIDA")
    eventos = []
    for n in itens:
        origem = n.get(modelo.campo_origem(n), {})
        por = origem.get("criadoPor")
        eventos.append((n["ciclo"]["criadoEm"], 0, n["id"], "Criação: " + n["titulo"],
                        f"{n['id']}" + (f" · por {por}" if por else ""), n))
        for h in n["ciclo"].get("historico", []):
            eventos.append((h["em"], 1, n["id"], f"Revalidação ({h['resultado']}): {n['titulo']}",
                            f"{n['id']} · por {h.get('por', 'desconhecido')}" + (f" · {h['nota']}" if h.get("nota") else "")
                            + (f" · sessão {h['sessao']}" if h.get("sessao") else ""), n))
    eventos.sort(key=lambda e: (e[0], e[1], e[2]))
    avisos = _aviso_status(itens, agora, "tarefa")
    total = len(eventos)
    if total > LIMITE_EVENTOS:
        revalidacoes = [e for e in eventos if e[1] == 1][:total - LIMITE_EVENTOS]  # primeiro as revalidações mais antigas
        descartadas = {id(e) for e in revalidacoes}
        eventos = [e for e in eventos if id(e) not in descartadas]
        cortou_criacoes = len(eventos) - LIMITE_EVENTOS
        eventos = eventos[-LIMITE_EVENTOS:]  # só sobra corte se as criações sozinhas passam do limite: saem as mais antigas
        avisos.append({"nivel": "gerador", "caminho": "tarefa",
                       "mensagem": f"{total - len(eventos)} registros omitidos (a linha do tempo aceita {LIMITE_EVENTOS} eventos)",
                       "dica": ("Foram omitidas as revalidações mais antigas"
                                + (f" e as {cortou_criacoes} criações mais antigas" if cortou_criacoes > 0 else "")
                                + "; use mais de um gerador com 'prefixo' ou outra tarefa para ver o restante")})
    evs = [{"id": f"{pref}-e{i}", "rotulo": _cortar(e[3], 200), "quando": e[0].replace("T", " ").rstrip("Z") + " UTC",
            "detalhes": _cortar(e[4] + (" · nó obsoleto" if ciclo.status_efetivo(e[5], agora) == "obsoleto" else ""), 2000),
            "procedencia": _procedencia(e[5], agora)} for i, e in enumerate(eventos, 1)]
    bloco = {"id": f"{pref}-linha-tempo", "tipo": "visual", "padrao": "linha-tempo", "dados": {"eventos": evs},
             "titulo": p.get("titulo") or f"Registros da tarefa {tag.removeprefix('tarefa-')}"}
    return {"blocos": [bloco], "tag": tag, "nos": [n["id"] for n in itens], "avisos": avisos}, [n["id"] for n in itens]


# ------------------------------------------------------------------ modelo

# Chaves cujo valor é estrutura (ids, enums, referências internas, layout) e se copia como está.
MANTER = frozenset((
    "id", "tipo", "padrao", "variante", "importancia", "composicao", "densidade", "span", "nivel", "tendencia", "ordenada",
    "enfase", "apresentacao", "direcao", "distribuicao", "natureza", "procedencia", "tema", "versao", "de", "para", "pai",
    "bloco", "passo", "op", "papel", "inicial", "destaque", "foco", "perfil", "relacoes", "transicao", "duracao_ms",
    "profundidade", "bins", "linguagem", "inicio", "fim", "posicao", "estado", "alvo", "alvos"))
ROTEIRO_MANTER = ("no", "aresta")  # no roteiro, 'no' e 'aresta' apontam ids de diagrama (estrutura), não nós do grafo
TOPO_FORA = ("nos", "fontes", "tags", "documentacao")
NUMEROS_CONTEUDO = ("valores", "valor", "linhas")  # métrica, séries/histograma e células de tabela


def _marcador(caminho, original, quem):
    amostra = _cortar(str(original), 50).replace("]", ")").replace("[", "(")
    return f"[[preencher: {caminho} — {quem} (original: {amostra})]]"


def _esvaziar(v, caminho, chave="", roteiro=False, padrao=None):
    """Cópia do valor com textos e números de conteúdo trocados por marcadores; a estrutura (ids, tipos, refs) é mantida."""
    if isinstance(v, dict):
        padrao = v.get("padrao", padrao)
        saida = {}
        for k, x in v.items():
            if not caminho and k in TOPO_FORA:
                continue
            c = em(caminho, k)
            if k == "roteiro" and not caminho:
                saida[k] = _esvaziar(x, c, k, True, padrao)
            elif k in MANTER or (roteiro and k in ROTEIRO_MANTER):
                saida[k] = x
            elif padrao == "dispersao" and k in ("x", "y") and isinstance(x, (int, float)) and not isinstance(x, bool):
                saida[k] = _marcador(c, x, "valor numérico")
            else:
                saida[k] = _esvaziar(x, c, k, roteiro, padrao)
        return saida
    if isinstance(v, list):
        return [_esvaziar(x, em(caminho, i), chave, roteiro, padrao) for i, x in enumerate(v)]
    if isinstance(v, str):
        if chave in MANTER or chave == "raiz" or (roteiro and chave in ROTEIRO_MANTER):  # raiz: id (decisão) ou objeto (árvore)
            return v
        return _marcador(caminho, v, "texto" if chave != "codigo" else "trecho de código")
    if isinstance(v, (int, float)) and not isinstance(v, bool) and chave in NUMEROS_CONTEUDO:
        return _marcador(caminho, v, "valor numérico")
    return v


def _gerar_modelo(raiz, schema, p, pref, agora):
    cid = p.get("canvas")
    if not isinstance(cid, str) or not cid:
        raise _erro("canvas", "informe o id do canvas de origem", "Use 'kg canvas listar' para ver os ids")
    try:
        doc = canvas.ler(raiz, cid)
    except ErroDSL as e:
        raise _erro("canvas", e.mensagem, e.dica, "DSL_REFERENCIA_INVALIDA" if e.codigo == "CANVAS_NAO_ENCONTRADO" else e.codigo)
    corpo = canvas._corpo(doc)
    esqueleto = _esvaziar(corpo, "")
    res = {"canvas": cid}
    for campo in ("blocos", "secoes"):
        if campo in esqueleto:
            res[campo] = esqueleto.pop(campo)
    res["blocos"] = res.get("blocos", [])
    res["topo"] = esqueleto
    res["marcadores"] = len(canvas_dsl.marcadores(res))
    avisos = []
    if "documentacao" in corpo:
        avisos.append({"nivel": "gerador", "caminho": "documentacao",
                       "mensagem": "o campo 'documentacao' (coleção deep) não é copiado para o modelo",
                       "dica": "Crie a coleção com o fluxo deep; o modelo cobre as seções e blocos"})
    if corpo.get("nos") or corpo.get("fontes"):
        avisos.append({"nivel": "gerador", "caminho": "nos",
                       "mensagem": "'nos', 'fontes' e 'tags' do canvas de origem não são copiados",
                       "dica": "Informe os nós e as fontes do documento novo; os marcadores descrevem o que preencher"})
    res["avisos"] = avisos
    return res, None


# ------------------------------------------------------------------ entrada

FUNCOES = {"nos": _gerar_nos, "relacoes": _gerar_relacoes, "dados": _gerar_dados,
           "linha-tempo-tarefa": _gerar_linha_tempo, "modelo": _gerar_modelo}


def gerar(raiz, schema, p):
    """Executa o gerador `p["gerador"]`; devolve {"gerador", "prefixo", "blocos", ..., "avisos"} sem gravar nada."""
    if not isinstance(p, dict):
        raise _erro("", "os parâmetros devem ser um objeto JSON", "Envie {\"gerador\": ..., ...}")
    g = p.get("gerador")
    if g not in GERADORES:
        raise _erro("gerador", f"gerador desconhecido: {g!r}", f"Use: {', '.join(GERADORES)}")
    aceitos = (COMUNS if g != "modelo" else COMUNS[:1]) + PARAMETROS[g]
    for k in p:
        if k not in aceitos:
            raise _erro(k, f"parâmetro desconhecido para '{g}': {k}", f"Parâmetros aceitos: {', '.join(aceitos[1:])}")
    pref = _prefixo(p, g) if g != "modelo" else g  # o modelo mantém os ids do canvas de origem e não aceita 'prefixo'
    res, ids_nos = FUNCOES[g](raiz, schema, p, pref, ciclo.agora_dt())
    res.setdefault("avisos", [])
    if g != "modelo":
        res["avisos"] += _validar_saida(raiz, schema, res["blocos"], ids_nos)
    return {"gerador": g, "prefixo": pref if g != "modelo" else None, **res}


def _validar_saida(raiz, schema, blocos, ids_nos):
    """Cada saída precisa passar pelo próprio validador do canvas (garantia contra blocos inválidos).

    Devolve os avisos de qualidade dos blocos (caminhos relativos a `blocos`); os editoriais dependem do documento
    final e ficam para a gravação."""
    _, nos, rels = canvas._contexto_grafo(raiz, schema)
    try:
        avisos = canvas_dsl.validar_documento({"versao": 1, "titulo": "gerado", "blocos": blocos}, set(nos), rels)
    except ErroDSL as e:
        raise ErroDSL(e.codigo, f"o bloco gerado é inválido: {e.mensagem}", e.caminho,
                      e.dica or "Ajuste os parâmetros (limites de linhas, colunas ou nós)") from e
    return [a for a in avisos if a["nivel"] == "qualidade" and a["caminho"] != "nos"]
