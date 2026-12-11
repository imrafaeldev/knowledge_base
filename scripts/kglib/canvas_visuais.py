"""Padrões visuais, diagramas e roteiros do canvas (spec conhecimento-canvas/padroes-visuais e narrativas).

Cada padrão é uma tabela `padrao → (esquema dos dados, regras estruturais)`; as regras compartilhadas cobrem
referências, ciclos, árvores e intervalos de linhas. Registra-se no validador do núcleo ao ser importado.
"""

from . import canvas_dsl as d
from .canvas_dsl import em, invalido

PROCEDENCIAS = ("verificado", "inferido", "hipotetico")


def ent(obrig=None, opc=None):
    return d.objeto({"id": d.ident(), "rotulo": d.texto(200), **(obrig or {})},
                    {"detalhes": d.texto(2000), "procedencia": d.enum(*PROCEDENCIAS), **(opc or {})})


def rel(obrig=None, opc=None):
    base_opc = {"rotulo": d.texto(200), "detalhes": d.texto(2000), "procedencia": d.enum(*PROCEDENCIAS)}
    base_opc.update(opc or {})
    for k in obrig or {}:
        base_opc.pop(k, None)
    return d.objeto({"id": d.ident(), "de": d.ident(), "para": d.ident(), **(obrig or {})}, base_opc)


def eixo():
    return d.objeto({"rotulo": d.texto(120), "baixo": d.texto(80), "alto": d.texto(80)})


# ------------------------------------------------------------------ regras compartilhadas

def refs(relacoes, caminho, origens, destinos=None, auto=True):
    destinos = origens if destinos is None else destinos
    for i, r in enumerate(relacoes):
        for campo, validos in (("de", origens), ("para", destinos)):
            if r[campo] not in validos:
                invalido(em(em(caminho, i), campo), f"referência inexistente: {r[campo]}",
                         f"Use um id declarado neste visual: {', '.join(sorted(validos)) or '(nenhum)'}", "DSL_REFERENCIA_INVALIDA")
        if not auto and r["de"] == r["para"]:
            invalido(em(caminho, i), "ligação de um elemento a ele mesmo", "Remova a autoligação")


def aciclico(relacoes, caminho, de="de", para="para"):
    adj = {}
    for i, r in enumerate(relacoes):
        adj.setdefault(r[de], []).append((r[para], i))
    estado = {}

    def visitar(n):
        estado[n] = 1
        for (v, i) in adj.get(n, []):
            if estado.get(v) == 1:
                invalido(em(caminho, i), f"ciclo: a ligação {relacoes[i].get('id', '')} fecha um ciclo",
                         "Este padrão não aceita ciclos; remova a ligação ou use outro padrão")
            if v not in estado:
                visitar(v)
        estado[n] = 2
    for n in sorted(adj):
        if n not in estado:
            visitar(n)


def ids_globais(dados, caminho):
    vistos = {}

    def visitar(v, c):
        if isinstance(v, dict):
            if isinstance(v.get("id"), str):
                if v["id"] in vistos:
                    invalido(em(c, "id"), f"id duplicado no visual: {v['id']}", "Ids de entidades e relações são únicos no visual",
                             "DSL_ID_DUPLICADO")
                vistos[v["id"]] = c
            for k, x in v.items():
                visitar(x, em(c, k))
        elif isinstance(v, list):
            for i, x in enumerate(v):
                visitar(x, em(c, i))
    visitar(dados, caminho)


def ids(lista):
    return {x["id"] for x in lista}


# ------------------------------------------------------------------ padrões

def _anatomia(x, c, ctx):
    partes = x["partes"]
    validos = ids(partes)
    for i, p in enumerate(partes):
        if "pai" in p and p["pai"] not in validos:
            invalido(em(em(em(c, "partes"), i), "pai"), f"pai inexistente: {p['pai']}", "Use o id de outra parte", "DSL_REFERENCIA_INVALIDA")
    aciclico([{"de": p["pai"], "para": p["id"], "id": p["id"]} for p in partes if "pai" in p], em(c, "partes"))


def _maquina(x, c, ctx):
    iniciais = [i for i, e in enumerate(x["estados"]) if e.get("inicial")]
    if len(iniciais) > 1:
        invalido(em(em(em(c, "estados"), iniciais[1]), "inicial"), "mais de um estado inicial", "Marque no máximo um estado como inicial")
    refs(x["transicoes"], em(c, "transicoes"), ids(x["estados"]))


def _explodida(x, c, ctx):
    total = sum(len(cam["partes"]) for cam in x["camadas"])
    if total > 30:
        invalido(em(c, "camadas"), f"{total} partes no total; máximo 30", "Divida em outro visual", "DSL_LIMITE_EXCEDIDO")


def _sequencia(x, c, ctx):
    refs(x["mensagens"], em(c, "mensagens"), ids(x["participantes"]))


def _causa(x, c, ctx):
    refs(x["ligacoes"], em(c, "ligacoes"), ids(x["fatores"]), auto=False)
    aciclico(x["ligacoes"], em(c, "ligacoes"))


def _antes_depois(x, c, ctx):
    refs(x["mudancas"], em(c, "mudancas"), ids(x["antes"]["itens"]), ids(x["depois"]["itens"]))


def _arvore(x, c, ctx):
    nos = {n["id"]: n for n in x["nos"]}
    if x["raiz"] not in nos:
        invalido(em(c, "raiz"), f"raiz inexistente: {x['raiz']}", "Use o id de um nó da árvore", "DSL_REFERENCIA_INVALIDA")
    ramos = x["ramos"]
    refs(ramos, em(c, "ramos"), set(nos), auto=False)
    pais, saidas = {}, {}
    for i, r in enumerate(ramos):
        if r["para"] == x["raiz"]:
            invalido(em(em(c, "ramos"), i), "ramo chegando na raiz", "A raiz não tem pai")
        if r["para"] in pais:
            invalido(em(em(c, "ramos"), i), f"o nó {r['para']} tem dois pais", "Numa árvore de decisão, cada nó tem um único pai")
        pais[r["para"]] = r["de"]
        saidas.setdefault(r["de"], []).append(r)
    alcancados, fila = {x["raiz"]}, [x["raiz"]]
    while fila:
        for r in saidas.get(fila.pop(), []):
            if r["para"] not in alcancados:
                alcancados.add(r["para"])
                fila.append(r["para"])
    for i, n in enumerate(x["nos"]):
        cn = em(em(c, "nos"), i)
        if n["id"] not in alcancados:
            invalido(cn, f"nó {n['id']} não é alcançado a partir da raiz", "Ligue-o à árvore ou remova-o")
        k = len(saidas.get(n["id"], []))
        if n["natureza"] == "decisao" and k < 2:
            invalido(cn, f"decisão {n['id']} com {k} saída(s)", "Uma decisão precisa de pelo menos 2 ramos")
        if n["natureza"] == "resultado" and k:
            invalido(cn, f"resultado {n['id']} com saídas", "Resultados são folhas; use 'decisao' se houver ramos")


def _fluxo(x, c, ctx):
    naturezas = {e["natureza"] for e in x["etapas"]}
    if not {"origem", "destino"} <= naturezas:
        invalido(em(c, "etapas"), "fluxo sem origem ou sem destino", "Declare ao menos uma etapa 'origem' e uma 'destino'")
    refs(x["fluxos"], em(c, "fluxos"), ids(x["etapas"]))


def _codigo(x, c, ctx):
    n = len(x["codigo"].split("\n"))
    for i, a in enumerate(x["anotacoes"]):
        ca = em(em(c, "anotacoes"), i)
        if a["inicio"] > a["fim"]:
            invalido(em(ca, "fim"), "fim antes do início", "Use linhas inclusivas com inicio <= fim")
        if a["fim"] > n:
            invalido(em(ca, "fim"), f"linha {a['fim']} fora do trecho", f"O trecho tem {n} linhas (base 1, inclusivas)")


def _qualidade(lista_campo, rotulo="rotulo"):
    def regra(x, c, ctx):
        itens = x[lista_campo]
        d.volume(itens, em(c, lista_campo), ctx)
        d.rotulos_repetidos(itens, em(c, lista_campo), rotulo, ctx)
    return regra


POS = lambda: d.numero(0, 1, "Posições são conceituais, entre 0 e 1 (não são medidas nem pixels)")  # noqa: E731

# ------------------------------------------------------------------ gráficos estatísticos


def _serie(valor, maximo=24):
    return d.objeto({"id": d.ident(), "rotulo": d.texto(80), "valores": d.lista(valor, 1, maximo)},
                    {"procedencia": d.enum(*PROCEDENCIAS)})


def _categorias(minimo, maximo):
    return d.lista(d.texto(80, linha=True), minimo, maximo)


def _series_iguais(x, c, ctx):
    n = len(x["categorias"])
    for i, serie in enumerate(x["series"]):
        if len(serie["valores"]) != n:
            invalido(em(em(c, "series"), i), f"série com {len(serie['valores'])} valores para {n} categorias",
                     "Cada série precisa de um valor por categoria, na mesma ordem")
    d.rotulos_repetidos(x["categorias"], em(c, "categorias"), None, ctx)


# gráficos alimentados por medições do grafo (spec conhecimento-canvas/documento, "Gráfico alimentado por medições")
CONSULTA_MEDICOES = d.objeto(
    {"metrica": d.texto(60, linha=True)},
    {"alvos": d.lista(d.id_no(), 1, 24), "tarefa": d.texto(80, linha=True),
     "ambiente": d.lista(d.texto(40, linha=True), 1, 8),
     "desde": d.texto(40, linha=True), "ate": d.texto(40, linha=True),
     "agrupar": d.enum("alvo", "data")})


def _consulta_medicoes(b, c, ctx):
    """Valida a consulta: métrica no catálogo (senão a dica pede para declarar); a exclusividade o `_visual` já fez."""
    CONSULTA_MEDICOES(b["medicoes"], em(c, "medicoes"), ctx)
    m = b["medicoes"]
    if ctx.metricas is not None:
        if m["metrica"] not in ctx.metricas:
            invalido(em(c, "medicoes.metrica"), f"métrica desconhecida: {m['metrica']!r}",
                     f"Declare-a no catálogo (kg metricas adicionar) ou use uma de: {', '.join(sorted(ctx.metricas)) or 'nenhuma'}",
                     "DSL_METRICA_INEXISTENTE")
    for campo in ("desde", "ate"):
        if campo in m and not m[campo]:
            invalido(em(c, f"medicoes.{campo}"), f"'{campo}' não pode ser vazio", "Use uma data ISO ou remova o campo")



def _pizza(x, c, ctx):
    if not sum(x["series"][0]["valores"]) > 0:
        invalido(em(em(c, "series"), 0), "as fatias somam zero", "Use ao menos um valor maior que zero")


def _dispersao(x, c, ctx):
    d.volume(x["pontos"], em(c, "pontos"), ctx, 30)


PADROES = {
    "anatomia": (d.objeto({"partes": d.lista(ent(opc={"pai": d.ident()}), 1, 30)}), [_anatomia, _qualidade("partes")]),
    "matriz": (d.objeto({"eixos": d.objeto({"x": eixo(), "y": eixo()}), "itens": d.lista(ent({"x": POS(), "y": POS()}), 1, 24)}),
               [_qualidade("itens")]),
    "maquina-estados": (d.objeto({"estados": d.lista(ent(opc={"inicial": d.booleano()}), 1, 24),
                                  "transicoes": d.lista(rel({"rotulo": d.texto(200)}, {"condicao": d.texto(300)}), 0, 48)}),
                        [_maquina, _qualidade("estados")]),
    "vista-explodida": (d.objeto({"camadas": d.lista(ent({"partes": d.lista(ent(), 0, 30)}), 2, 12)}), [_explodida]),
    "sequencia": (d.objeto({"participantes": d.lista(ent(), 2, 12),
                            "mensagens": d.lista(rel({"rotulo": d.texto(200)}, {"natureza": d.enum("pedido", "resposta", "evento")}), 1, 48)}),
                  [_sequencia]),
    "causa-efeito": (d.objeto({"fatores": d.lista(ent({"natureza": d.enum("causa", "efeito")}), 2, 30),
                               "ligacoes": d.lista(rel(), 1, 48)}), [_causa, _qualidade("fatores")]),
    "espectro": (d.objeto({"eixo": eixo(), "itens": d.lista(ent({"posicao": POS()}), 1, 24)}), [_qualidade("itens")]),
    "antes-depois": (d.objeto({"antes": d.objeto({"id": d.ident(), "rotulo": d.texto(120), "itens": d.lista(ent(), 1, 20)}),
                               "depois": d.objeto({"id": d.ident(), "rotulo": d.texto(120), "itens": d.lista(ent(), 1, 20)}),
                               "mudancas": d.lista(rel(), 0, 30)}), [_antes_depois]),
    "arvore-decisao": (d.objeto({"raiz": d.ident(), "nos": d.lista(ent({"natureza": d.enum("decisao", "resultado")}), 1, 30),
                                 "ramos": d.lista(rel({"rotulo": d.texto(200)}), 0, 48)}), [_arvore]),
    "fluxo-dados": (d.objeto({"etapas": d.lista(ent({"natureza": d.enum("origem", "transformacao", "destino")}), 2, 30),
                              "fluxos": d.lista(rel({"rotulo": d.texto(200)}), 1, 48)}), [_fluxo, _qualidade("etapas")]),
    "codigo-anotado": (d.objeto({"codigo": d.texto(20000),
                                 "anotacoes": d.lista(d.objeto({"id": d.ident(), "inicio": d.inteiro(1, 100000),
                                                                "fim": d.inteiro(1, 100000), "texto": d.texto(1000)},
                                                               {"detalhes": d.texto(2000), "procedencia": d.enum(*PROCEDENCIAS)}), 1, 30)},
                                {"linguagem": d.texto(40, linha=True), "arquivo": d.texto(300, linha=True)}), [_codigo]),
    "linha-tempo": (d.objeto({"eventos": d.lista(ent({"quando": d.texto(80)}), 1, 40)}), [_qualidade("eventos")]),
    # gráficos estatísticos (medidos ou inferidos, nunca inventados)
    "barras": (d.objeto({"categorias": _categorias(1, 12),
                         "series": d.lista(_serie(d.numero(-1e9, 1e9)), 1, 4)},
                        {"unidade": d.texto(20, linha=True)}), [_series_iguais, _qualidade("series")]),
    "linhas": (d.objeto({"categorias": _categorias(2, 24),
                         "series": d.lista(_serie(d.numero(-1e9, 1e9)), 1, 6)},
                        {"unidade": d.texto(20, linha=True)}), [_series_iguais, _qualidade("series")]),
    "area": (d.objeto({"categorias": _categorias(2, 24),
                       "series": d.lista(_serie(d.numero(-1e9, 1e9)), 1, 6)},
                      {"unidade": d.texto(20, linha=True)}), [_series_iguais, _qualidade("series")]),
    "pizza": (d.objeto({"categorias": _categorias(1, 8),
                        "series": d.lista(_serie(d.numero(0, 1e9), 8), 1, 1)},
                       {"unidade": d.texto(20, linha=True)}), [_series_iguais, _pizza]),
    "dispersao": (d.objeto({"pontos": d.lista(ent({"x": d.numero(-1e12, 1e12), "y": d.numero(-1e12, 1e12)}), 1, 60)},
                           {"eixoX": d.texto(80, linha=True), "eixoY": d.texto(80, linha=True)}), [_dispersao]),
    "histograma": (d.objeto({"valores": d.lista(d.numero(-1e12, 1e12), 1, 200)},
                            {"bins": d.inteiro(1, 20), "unidade": d.texto(20, linha=True),
                             "procedencia": d.enum(*PROCEDENCIAS)}), []),
}


def _visual(b, c, ctx):
    padrao = b["padrao"]
    if "dados" in b and "medicoes" in b:
        invalido(c, "use 'dados' ou 'medicoes', não os dois", "Apague um dos campos: números digitados ou consulta")
    if "medicoes" in b:
        if padrao not in ("barras", "linhas", "area"):
            invalido(c, f"padrão {padrao!r} não aceita 'medicoes' (use barras, linhas ou area)",
                     "Mude o 'padrao' ou use 'dados' com os valores digitados")
        _consulta_medicoes(b, c, ctx)
        return
    if "dados" not in b:
        invalido(c, "bloco visual sem 'dados' nem 'medicoes'", "Declare os números em 'dados' ou a consulta em 'medicoes'")
    esquema, regras = PADROES[padrao]
    esquema(b["dados"], em(c, "dados"), ctx)
    ids_globais(b["dados"], em(c, "dados"))
    for r in regras:
        r(b["dados"], em(c, "dados"), ctx)


d.registrar_bloco("visual", {"padrao": d.enum(*PADROES)},
                  {"dados": lambda v, c, ctx: None, "medicoes": lambda v, c, ctx: None,
                   "titulo": d.texto(200), "importancia": d.enum("primaria", "secundaria", "apoio"),
                   "apresentacao": d.objeto({}, {"densidade": d.enum("compacta", "confortavel", "espacosa"),
                                                 "enfase": d.enum("equilibrada", "foco")})},
                  _visual, comuns=False)


# ------------------------------------------------------------------ diagrama

def id_aresta(a):
    return a.get("id") or f"{a['de']}->{a['para']}"


def _diagrama(b, c, ctx):
    nos = b["nos"]
    d.ids_unicos(nos, em(c, "nos"), rotulo="id de nó")
    validos = ids(nos)
    vistos = {}
    for i, a in enumerate(b.get("arestas", [])):
        ca = em(em(c, "arestas"), i)
        for campo in ("de", "para"):
            if a[campo] not in validos:
                invalido(em(ca, campo), f"nó inexistente no diagrama: {a[campo]}", "Use o id de um nó deste diagrama",
                         "DSL_REFERENCIA_INVALIDA")
        k = id_aresta(a)
        if k in vistos or k in validos:
            invalido(ca, f"aresta repetida: {k}", "Dê um 'id' próprio a arestas com a mesma origem e destino", "DSL_ID_DUPLICADO")
        vistos[k] = ca
    d.volume(nos, em(c, "nos"), ctx, 24)
    d.rotulos_repetidos(nos, em(c, "nos"), "rotulo", ctx)


d.registrar_bloco("diagrama", {"nos": d.lista(d.objeto({"id": d.ident(), "rotulo": d.texto(160)},
                                                      {"natureza": d.texto(40, linha=True), "grupo": d.texto(60, linha=True),
                                                       "importancia": d.enum("primaria", "secundaria", "apoio"),
                                                       "no": d.id_no(), "detalhes": d.texto(1000),
                                                       "procedencia": d.enum(*PROCEDENCIAS)}), 1, 60)},
                  {"arestas": d.lista(d.objeto({"de": d.ident(), "para": d.ident()},
                                               {"id": d.ident(), "rotulo": d.texto(160), "detalhes": d.texto(1000),
                                                "procedencia": d.enum(*PROCEDENCIAS)}), 0, 120),
                   "direcao": d.enum("LR", "TB"), "distribuicao": d.enum("camadas", "grupos")},
                  _diagrama)


# ------------------------------------------------------------------ roteiro

ESTADOS = ("ocioso", "ativo", "sucesso", "atencao", "erro", "concluido")


def _alvo(v, c, ctx):
    d.objeto({"bloco": d.ident()}, {"no": d.ident(), "aresta": d.texto(140, linha=True)})(v, c, ctx)
    if ("no" in v) == ("aresta" in v):
        invalido(c, "alvo precisa de 'no' ou de 'aresta' (um dos dois)", "Ex.: {\"bloco\":\"fluxo\",\"no\":\"api\"}")


def _alvo_no(v, c, ctx):
    _alvo(v, c, ctx)
    if "no" not in v:
        invalido(c, "este alvo precisa ser um nó", "Use {\"bloco\":...,\"no\":...}")


DURACAO_MAXIMA_MS = 5000


def _duracao():
    return d.inteiro(0, DURACAO_MAXIMA_MS)


def _com_transicao(v, c, ctx):
    """`duracao_ms` só tem sentido com `transicao: "fade"`; sem transição explícita a mudança é instantânea."""
    if "duracao_ms" in v and v.get("transicao") != "fade":
        invalido(em(c, "duracao_ms"), "duracao_ms sem transicao \"fade\"",
                 "Declare \"transicao\": \"fade\" ou remova duracao_ms (sem fade a mudança é instantânea)")


TRANSICAO = {"transicao": d.enum("fade", "instantanea"), "duracao_ms": _duracao()}

OPERACOES = {
    "revelar": d.objeto({"op": d.enum("revelar"), "alvo": _alvo}, TRANSICAO, _com_transicao),
    "ocultar": d.objeto({"op": d.enum("ocultar"), "alvo": _alvo}, TRANSICAO, _com_transicao),
    "enquadrar": d.objeto({"op": d.enum("enquadrar"), "alvos": d.lista(_alvo, 1, 24)}, {"duracao_ms": _duracao()}),
    "enquadrar-tudo": d.objeto({"op": d.enum("enquadrar-tudo"), "bloco": d.ident()}, {"duracao_ms": _duracao()}),
    "comentar": d.objeto({"op": d.enum("comentar"), "id": d.ident(), "alvo": _alvo, "texto": d.texto(300)},
                         TRANSICAO, _com_transicao),
    "remover-comentario": d.objeto({"op": d.enum("remover-comentario"), "id": d.ident()}, TRANSICAO, _com_transicao),
    "focar": d.objeto({"op": d.enum("focar"), "alvo": _alvo}),
    "transferir": d.objeto({"op": d.enum("transferir"), "de": _alvo_no, "para": _alvo_no}, {"rotulo": d.texto(120)}),
    "transformar": d.objeto({"op": d.enum("transformar"), "alvo": _alvo, "estado": d.enum(*ESTADOS)}),
    "ramificar": d.objeto({"op": d.enum("ramificar"),
                           "opcoes": d.lista(d.objeto({"rotulo": d.texto(80), "passo": d.ident()}), 2, 6)}),
    "explicar": d.objeto({"op": d.enum("explicar"), "texto": d.texto(1000)}, {"procedencia": d.enum(*PROCEDENCIAS)}),
}


def _operacao(v, c, ctx):
    if not isinstance(v, dict) or v.get("op") not in OPERACOES:
        invalido(em(c, "op"), f"operação desconhecida: {v.get('op') if isinstance(v, dict) else v!r}",
                 f"Use: {', '.join(OPERACOES)}")
    OPERACOES[v["op"]](v, c, ctx)


PASSO = d.objeto({"id": d.ident(), "explicacao": d.texto(1000), "operacoes": d.lista(_operacao, 0, 20)})
CENA = d.objeto({"id": d.ident(), "passos": d.lista(PASSO, 1, 40)}, {"titulo": d.texto(200)})
d.CAMPOS_TOPO["roteiro"] = d.objeto({"cenas": d.lista(CENA, 1, 12)})


def _verificar_roteiro(doc, ctx):
    roteiro = doc.get("roteiro")
    if not roteiro:
        return
    d.ids_unicos(roteiro["cenas"], "roteiro.cenas", rotulo="id de cena")
    passos = {}
    for i, cena in enumerate(roteiro["cenas"]):
        for j, p in enumerate(cena["passos"]):
            cp = f"roteiro.cenas[{i}].passos[{j}]"
            if p["id"] in passos:
                invalido(em(cp, "id"), f"id de passo duplicado: {p['id']}", "Ids de passos são únicos no roteiro", "DSL_ID_DUPLICADO")
            passos[p["id"]] = cp

    def diagrama(bid, c):
        b = ctx.blocos.get(bid)
        if not b or b.get("tipo") != "diagrama":
            invalido(c, f"bloco inexistente ou que não é diagrama: {bid}",
                     "O roteiro atua sobre blocos 'diagrama' do documento", "DSL_REFERENCIA_INVALIDA")
        return b

    def conferir(alvo, c):
        b = diagrama(alvo["bloco"], em(c, "bloco"))
        if "no" in alvo and alvo["no"] not in ids(b["nos"]):
            invalido(em(c, "no"), f"nó inexistente no diagrama {alvo['bloco']}: {alvo['no']}",
                     f"Nós do diagrama: {', '.join(n['id'] for n in b['nos'])}", "DSL_REFERENCIA_INVALIDA")
        if "aresta" in alvo and alvo["aresta"] not in {id_aresta(a) for a in b.get("arestas", [])}:
            invalido(em(c, "aresta"), f"aresta inexistente no diagrama {alvo['bloco']}: {alvo['aresta']}",
                     "Use o 'id' da aresta ou 'de->para'", "DSL_REFERENCIA_INVALIDA")

    comentarios = {}
    for i, cena in enumerate(roteiro["cenas"]):
        for j, p in enumerate(cena["passos"]):
            for k, op in enumerate(p["operacoes"]):
                if op["op"] == "comentar":
                    co = f"roteiro.cenas[{i}].passos[{j}].operacoes[{k}]"
                    if op["id"] in comentarios:
                        invalido(em(co, "id"), f"id de comentário duplicado: {op['id']} (já usado em {comentarios[op['id']][1]})",
                                 "Ids de comentários são únicos no roteiro", "DSL_ID_DUPLICADO")
                    comentarios[op["id"]] = (i, co)

    for i, cena in enumerate(roteiro["cenas"]):
        for j, p in enumerate(cena["passos"]):
            for k, op in enumerate(p["operacoes"]):
                co = f"roteiro.cenas[{i}].passos[{j}].operacoes[{k}]"
                for campo in ("alvo", "de", "para"):
                    if campo in op:
                        conferir(op[campo], em(co, campo))
                if op["op"] == "enquadrar":
                    blocos = op["alvos"][0]["bloco"]
                    for m, a in enumerate(op["alvos"]):
                        ca = em(em(co, "alvos"), m)
                        conferir(a, ca)
                        if a["bloco"] != blocos:
                            invalido(em(ca, "bloco"), f"alvo de outro diagrama: {a['bloco']} (o primeiro é {blocos})",
                                     "Um enquadramento aproxima elementos de um único diagrama", "DSL_REFERENCIA_INVALIDA")
                if op["op"] == "enquadrar-tudo":
                    diagrama(op["bloco"], em(co, "bloco"))
                if op["op"] == "remover-comentario" and comentarios.get(op["id"], (None,))[0] != i:
                    declarados = sorted(x for x, (ci, _) in comentarios.items() if ci == i)
                    invalido(em(co, "id"), f"comentário não declarado nesta cena: {op['id']}",
                             f"Comentários da cena: {', '.join(declarados) or '(nenhum)'}", "DSL_REFERENCIA_INVALIDA")
                for m, o in enumerate(op.get("opcoes", [])):
                    if o["passo"] not in passos:
                        invalido(em(em(em(co, "opcoes"), m), "passo"), f"passo inexistente: {o['passo']}",
                                 "Aponte para o id de um passo do roteiro", "DSL_REFERENCIA_INVALIDA")


d.VERIFICACOES.append(_verificar_roteiro)
