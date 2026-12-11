"""DSL do canvas: contrato semântico validado antes de gravar ou exibir.

O validador é declarativo: cada campo tem uma regra (texto, inteiro, enum, lista, objeto, blocos) e um único
percurso recusa campos extras, monta o caminho do erro (`blocos[2].itens[0].rotulo`) e para no primeiro problema.
As changes seguintes registram tipos de bloco (`TIPOS_BLOCO`), campos de topo (`CAMPOS_TOPO`) e verificações do
documento inteiro (`VERIFICACOES`), sem alterar este núcleo.
"""

import json
import math
import re

from . import ErroKG
from .segredos import confirmado as segredo_confirmado, varrer

VERSAO = 1
LIMITE_BYTES = 512_000
PROFUNDIDADE_MAXIMA = 16
COLECAO_BRUTA_MAXIMA = 512  # barreira antes da validação detalhada; os tipos têm limites próprios menores
BLOCOS_MAXIMOS = 200
ID = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")
ID_NO = re.compile(r"^[a-z0-9-]+:[a-z0-9]+(?:-[a-z0-9]+)*$")
CAMPOS_SISTEMA = ("id", "revisao", "criadoEm", "atualizadoEm", "criadoPor", "atualizadoPor", "historico",
                  "estado", "divergencias", "impressoes", "apoioSuspeito")
CODIGOS = ("DSL_ESQUEMA_INVALIDO", "DSL_CAMPO_DO_SISTEMA", "DSL_ID_DUPLICADO", "DSL_REFERENCIA_INVALIDA",
           "DSL_LIMITE_EXCEDIDO", "DSL_VERSAO_NAO_SUPORTADA", "DSL_SEGREDO", "DSL_MARCADOR_PENDENTE",
           "DSL_EDITORIAL_ESTRITO")
MARCADOR = re.compile(r"\[\[preencher:\s*(.*?)\]\]", re.DOTALL)
NIVEL_EDITORIAL = "editorial"


class ErroDSL(ErroKG):
    """Erro acionável: código estável, caminho no documento e dica de correção."""

    def __init__(self, codigo, mensagem, caminho="", dica="", erros=None):
        self.codigo, self.mensagem, self.caminho, self.dica = codigo, mensagem, caminho, dica
        self.erros = erros  # lista de ocorrências quando um único erro cobre vários caminhos
        texto = mensagem + (f" [{caminho}]" if caminho else "") + (f" — {dica}" if dica else "")
        super().__init__(texto)

    def como_dict(self):
        r = {"codigo": self.codigo, "mensagem": self.mensagem, "caminho": self.caminho, "dica": self.dica}
        if self.erros:
            r["erros"] = self.erros
        return r


def em(base, parte):
    if isinstance(parte, int):
        return f"{base}[{parte}]"
    return f"{base}.{parte}" if base else parte


def invalido(caminho, mensagem, dica="", codigo="DSL_ESQUEMA_INVALIDO"):
    raise ErroDSL(codigo, mensagem, caminho, dica)


class Contexto:
    """Estado de um percurso: ids vistos, contagem de blocos, nós do grafo, avisos de qualidade."""

    def __init__(self, nos_existentes=None, tipos_relacao=None, canvases=None, canvas_id=None, metricas=None,
                 nos_info=None, canvases_info=None, dominios=None):
        self.ids_blocos = {}
        self.total_blocos = 0
        self.nos_existentes = nos_existentes
        self.tipos_relacao = tipos_relacao
        self.canvases = canvases  # {id do canvas: {ids das seções}}, para conferir links internos
        self.canvas_id = canvas_id  # id do canvas que está sendo gravado (links para ele mesmo)
        self.metricas = metricas  # {id da métrica: métrica} do catálogo do schema (spec medicoes), quando informado
        self.nos_info = nos_info or {}
        self.canvases_info = canvases_info or {}
        self.dominios = dominios
        self.titulos_nos = {}  # {id do nó: título}, para reconhecer menções aos nós do canvas no texto das seções
        self.avisos = []
        self.blocos = {}  # id → bloco, para verificações entre blocos (ex.: roteiro → diagrama)

    def aviso(self, caminho, mensagem, dica="", nivel="qualidade", codigo=None):
        a = {"nivel": nivel, "caminho": caminho, "mensagem": mensagem}
        if codigo:
            a["codigo"] = codigo
        if dica:
            a["dica"] = dica
        self.avisos.append(a)


# ------------------------------------------------------------------ regras

def texto(maximo=2000, minimo=1, linha=False):
    def regra(v, c, ctx):
        if not isinstance(v, str):
            invalido(c, "esperado texto", "Use uma string JSON")
        if minimo and not v.strip():
            invalido(c, "texto vazio", "Preencha o campo ou remova-o se for opcional")
        if len(v) > maximo:
            invalido(c, f"texto com {len(v)} caracteres; máximo {maximo}", "Resuma ou divida o conteúdo",
                     "DSL_LIMITE_EXCEDIDO")
        if linha and ("\n" in v or v != v.strip()):
            invalido(c, "texto deve ter uma linha, sem espaços nas pontas", "Remova quebras de linha e espaços extras")
    regra.descricao = "texto"
    return regra


def texto_ou_numero(maximo=60):
    base = texto(maximo)

    def regra(v, c, ctx):
        if isinstance(v, bool) or not isinstance(v, (str, int, float)):
            invalido(c, "esperado texto ou número")
        if isinstance(v, str):
            base(v, c, ctx)
    return regra


def inteiro(minimo, maximo):
    def regra(v, c, ctx):
        if isinstance(v, bool) or not isinstance(v, int):
            invalido(c, "esperado número inteiro", f"Use um inteiro entre {minimo} e {maximo}")
        if not minimo <= v <= maximo:
            invalido(c, f"valor {v} fora de {minimo}..{maximo}", f"Use um inteiro entre {minimo} e {maximo}")
    return regra


def numero(minimo, maximo, dica=""):
    def regra(v, c, ctx):
        if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v):
            invalido(c, "esperado número finito", dica or f"Use um número entre {minimo} e {maximo}")
        if not minimo <= v <= maximo:
            invalido(c, f"valor {v} fora de {minimo}..{maximo}", dica or f"Use um número entre {minimo} e {maximo}")
    return regra


def booleano():
    def regra(v, c, ctx):
        if not isinstance(v, bool):
            invalido(c, "esperado true ou false")
    return regra


def enum(*valores):
    def regra(v, c, ctx):
        if v not in valores:
            invalido(c, f"valor inválido: {v!r}", f"Use: {', '.join(valores)}")
    return regra


def ident():
    def regra(v, c, ctx):
        if not isinstance(v, str) or not ID.match(v):
            invalido(c, f"id inválido: {v!r}", "Use minúsculas, dígitos, '-' ou '_' (até 64), começando por letra ou dígito")
    return regra


def id_no():
    """Id de nó do grafo; a existência é conferida quando o contexto conhece o grafo."""
    def regra(v, c, ctx):
        if not isinstance(v, str) or not ID_NO.match(v):
            invalido(c, f"id de nó inválido: {v!r}", "Use o id do grafo no formato <tipo>:<slug>")
        if ctx.nos_existentes is not None and v not in ctx.nos_existentes:
            invalido(c, f"nó inexistente no grafo: {v}", "Crie o nó com 'kg adicionar-no' ou corrija o id",
                     "DSL_REFERENCIA_INVALIDA")
    return regra


def lista(item, minimo=0, maximo=64, unicos=False):
    def regra(v, c, ctx):
        if not isinstance(v, list):
            invalido(c, "esperada uma lista", "Use um array JSON")
        if len(v) < minimo:
            invalido(c, f"lista com {len(v)} itens; mínimo {minimo}", "Acrescente itens ou remova o campo")
        if len(v) > maximo:
            invalido(c, f"lista com {len(v)} itens; máximo {maximo}", "Reduza ou divida os itens", "DSL_LIMITE_EXCEDIDO")
        vistos = set()
        for i, x in enumerate(v):
            item(x, em(c, i), ctx)
            if unicos:
                chave = json.dumps(x, sort_keys=True)
                if chave in vistos:
                    invalido(em(c, i), f"valor repetido: {x!r}", "Remova a repetição", "DSL_ID_DUPLICADO")
                vistos.add(chave)
    regra.maximo = maximo
    return regra


def objeto(obrigatorios=None, opcionais=None, verificar=None):
    obrig = dict(obrigatorios or {})
    opc = dict(opcionais or {})

    def regra(v, c, ctx):
        if not isinstance(v, dict):
            invalido(c, "esperado um objeto", "Use um objeto JSON")
        aceitos = list(obrig) + list(opc)
        for k in v:
            if k not in obrig and k not in opc:
                invalido(em(c, k), f"campo desconhecido: {k}", f"Campos aceitos: {', '.join(aceitos)}")
        for k, r in obrig.items():
            if k not in v:
                invalido(em(c, k), f"campo obrigatório ausente: {k}", f"Campos obrigatórios: {', '.join(obrig)}")
            r(v[k], em(c, k), ctx)
        for k, r in opc.items():
            if k in v:
                r(v[k], em(c, k), ctx)
        if verificar:
            verificar(v, c, ctx)
    regra.campos = (obrig, opc)
    return regra


def ids_unicos(itens, caminho, campo="id", rotulo="id"):
    vistos = set()
    for i, x in enumerate(itens):
        valor = x.get(campo) if isinstance(x, dict) else None
        if valor in vistos:
            invalido(em(em(caminho, i), campo), f"{rotulo} duplicado: {valor}", f"Use {rotulo}s únicos neste conjunto",
                     "DSL_ID_DUPLICADO")
        vistos.add(valor)


def _normal(t):
    from .busca import normalizar
    return " ".join(normalizar(str(t)).split())


def rotulos_repetidos(itens, caminho, campo, ctx):
    vistos = {}
    for i, x in enumerate(itens):
        v = x.get(campo) if isinstance(x, dict) else x
        if not isinstance(v, str):
            continue
        n = _normal(v)
        if n in vistos:
            ctx.aviso(em(caminho, i), f"rótulo repetido: {v!r} (igual ao item {vistos[n]})")
            return
        vistos[n] = i


def volume(itens, caminho, ctx, limite=12):
    if len(itens) > limite:
        ctx.aviso(caminho, f"{len(itens)} itens; considere dividir (mais de {limite} prejudica a leitura)")


# ------------------------------------------------------------------ blocos

COMUNS = {
    "titulo": texto(200),
    "importancia": enum("primaria", "secundaria", "apoio"),
    "composicao": enum("auto", "linha", "grade", "pilha", "foco", "dividida", "assimetrica"),
    "densidade": enum("compacta", "confortavel", "espacosa"),
    "span": inteiro(1, 4),
}

# tipo → {"obrigatorios": {...}, "opcionais": {...}, "verificar": fn(bloco, caminho, ctx)}
TIPOS_BLOCO = {}


def registrar_bloco(tipo, obrigatorios=None, opcionais=None, verificar=None, comuns=True):
    TIPOS_BLOCO[tipo] = {"obrigatorios": dict(obrigatorios or {}), "opcionais": dict(opcionais or {}),
                         "verificar": verificar, "comuns": comuns}


def blocos(minimo=0, maximo=BLOCOS_MAXIMOS):
    return lista(validar_bloco, minimo, maximo)


def validar_bloco(b, c, ctx):
    if not isinstance(b, dict):
        invalido(c, "esperado um bloco (objeto)")
    if "id" not in b:
        invalido(em(c, "id"), "bloco sem id", "Todo bloco precisa de um id estável")
    ident()(b["id"], em(c, "id"), ctx)
    if b["id"] in ctx.ids_blocos:
        invalido(em(c, "id"), f"id de bloco duplicado: {b['id']} (já usado em {ctx.ids_blocos[b['id']]})",
                 "Ids de blocos são únicos no documento, inclusive em filhos", "DSL_ID_DUPLICADO")
    tipo = b.get("tipo")
    if tipo not in TIPOS_BLOCO:
        invalido(em(c, "tipo"), f"tipo de bloco desconhecido: {tipo!r}", f"Use: {', '.join(sorted(TIPOS_BLOCO))}")
    ctx.ids_blocos[b["id"]] = c
    ctx.blocos[b["id"]] = b
    ctx.total_blocos += 1
    if ctx.total_blocos > BLOCOS_MAXIMOS:
        invalido(c, f"mais de {BLOCOS_MAXIMOS} blocos no documento", "Divida em seções ou em outro canvas",
                 "DSL_LIMITE_EXCEDIDO")
    d = TIPOS_BLOCO[tipo]
    opc = dict(COMUNS) if d["comuns"] else {}
    opc.update(d["opcionais"])
    obrig = {"id": lambda *a: None, "tipo": lambda *a: None, **d["obrigatorios"]}
    for k in obrig:
        opc.pop(k, None)
    objeto(obrig, opc)(b, c, ctx)
    if d["verificar"]:
        d["verificar"](b, c, ctx)


md = lambda maximo=20000: texto(maximo)  # noqa: E731  Markdown é texto; o leitor sanitiza


def _tabela(b, c, ctx):
    largura = len(b["colunas"])
    for i, linha in enumerate(b["linhas"]):
        if len(linha) != largura:
            invalido(em(em(c, "linhas"), i), f"linha com {len(linha)} células; esperado {largura}",
                     f"Cada linha precisa ter {largura} células, como 'colunas'")


def _checklist(b, c, ctx):
    ids_unicos(b["itens"], em(c, "itens"), rotulo="id de item")
    rotulos_repetidos(b["itens"], em(c, "itens"), "rotulo", ctx)
    volume(b["itens"], em(c, "itens"), ctx, 20)


def _com_itens(campo):
    def verificar(b, c, ctx):
        rotulos_repetidos(b["itens"], em(c, "itens"), campo, ctx)
        volume(b["itens"], em(c, "itens"), ctx)
    return verificar


def _abas(b, c, ctx):
    ids_unicos(b["abas"], em(c, "abas"), rotulo="id de aba")
    rotulos_repetidos(b["abas"], em(c, "abas"), "titulo", ctx)


def _sanfona(b, c, ctx):
    ids_unicos(b["itens"], em(c, "itens"), rotulo="id de item")


def _comparacao(b, c, ctx):
    rotulos_repetidos(b["colunas"], em(c, "colunas"), "titulo", ctx)


def _grafo(b, c, ctx):
    for i, r in enumerate(b.get("relacoes", [])):
        if ctx.tipos_relacao is not None and r not in ctx.tipos_relacao:
            invalido(em(em(c, "relacoes"), i), f"tipo de relação desconhecido: {r!r}",
                     f"Use: {', '.join(ctx.tipos_relacao)}")


def no_arvore(v, c, ctx):
    objeto({"rotulo": texto(200)}, {"detalhes": texto(1000), "filhos": lista(no_arvore, 0, 24)})(v, c, ctx)


registrar_bloco("markdown", {"texto": md()})
registrar_bloco("cabecalho", {"texto": texto(200, linha=True)}, {"nivel": inteiro(1, 4)})
registrar_bloco("destaque", {"titulo": texto(200)}, {"subtitulo": texto(300), "texto": md(2000)})
registrar_bloco("aviso", {"texto": md(4000)}, {"variante": enum("info", "sucesso", "atencao", "perigo")})
registrar_bloco("lista", {"itens": lista(texto(500), 1, 64)}, {"ordenada": booleano()}, _com_itens(None))
registrar_bloco("checklist", {"itens": lista(objeto({"id": ident(), "rotulo": texto(300)}, {"detalhes": texto(1000)}),
                                             1, 100)}, verificar=_checklist)
registrar_bloco("tabela", {"colunas": lista(texto(120), 1, 12), "linhas": lista(lista(texto_ou_numero(1000), 0, 12), 0, 100)},
                {"legenda": texto(300)}, _tabela)
registrar_bloco("codigo", {"codigo": texto(20000)}, {"linguagem": texto(40, linha=True), "arquivo": texto(300, linha=True)})
registrar_bloco("metrica", {"rotulo": texto(120), "valor": texto_ou_numero(60)},
                {"variacao": texto(40), "contexto": texto(300), "tendencia": enum("alta", "baixa", "estavel")})
registrar_bloco("cartoes", {"itens": lista(objeto({"titulo": texto(200)}, {"texto": md(2000), "no": id_no(),
                                                                         "rotulo": texto(60)}), 1, 24)},
                verificar=_com_itens("titulo"))
registrar_bloco("etapas", {"itens": lista(objeto({"titulo": texto(200)}, {"texto": md(2000)}), 1, 24)},
                verificar=_com_itens("titulo"))
registrar_bloco("comparacao", {"colunas": lista(objeto({"titulo": texto(200)}, {"itens": lista(texto(500), 0, 24),
                                                                              "texto": md(2000), "destaque": booleano()}),
                                                2, 4)}, verificar=_comparacao)
registrar_bloco("abas", {"abas": lista(objeto({"id": ident(), "titulo": texto(120), "blocos": blocos(1, 40)}), 2, 8)},
                verificar=_abas)
registrar_bloco("sanfona", {"itens": lista(objeto({"id": ident(), "titulo": texto(200), "blocos": blocos(1, 40)}), 1, 24)},
                verificar=_sanfona)
registrar_bloco("arvore", {"raiz": no_arvore})
registrar_bloco("grade", {"blocos": blocos(1, 12)})
registrar_bloco("grafo", {"nos": lista(id_no(), 1, 40, unicos=True)},
                {"profundidade": inteiro(0, 2), "relacoes": lista(texto(60), 0, 20, unicos=True)}, _grafo)


# ------------------------------------------------------------------ documento

def _secao(v, c, ctx):
    objeto({"id": ident(), "titulo": texto(200)},
           {"lead": texto(600), "pergunta": texto(300), "blocos": blocos(0, BLOCOS_MAXIMOS)})(v, c, ctx)
    bl = v.get("blocos", [])
    if len(bl) == 1 and bl[0].get("tipo") == "cabecalho" and _normal(bl[0].get("texto", "")) == _normal(v["titulo"]):
        ctx.aviso(c, "seção com um único bloco que só repete o título")


def _fonte(v, c, ctx):
    if isinstance(v, str):
        if not v.strip():
            invalido(c, "fonte vazia")
        return
    if not isinstance(v, dict) or v.get("tipo") not in ("codigo", "doc", "pesquisa", "conversa"):
        invalido(c, "fonte inválida", "Use a notação curta (codigo:<repo>:<caminho>[:N-M], doc:..., pesquisa:..., "
                                      "conversa:...) ou um objeto com 'tipo'")


CAMPOS_TOPO = {
    "versao": inteiro(1, 1),
    "titulo": texto(200, linha=True),
    "descricao": texto(600),
    "tema": enum("grafite", "papel", "forja", "ultravioleta", "acido", "pergaminho", "algodao-doce", "maresia"),
    "blocos": blocos(0, BLOCOS_MAXIMOS),
    "secoes": lista(_secao, 1, 24),
    "nos": lista(id_no(), 0, 64, unicos=True),
    "fontes": lista(_fonte, 0, 64),
    "tags": lista(texto(40, linha=True), 0, 20, unicos=True),
}
OBRIGATORIOS_TOPO = ("versao", "titulo")
# verificações do documento inteiro, depois do esquema: fn(doc, ctx)
VERIFICACOES = []


def _limites(valor, caminho, profundidade=0):
    if profundidade > PROFUNDIDADE_MAXIMA:
        invalido(caminho, "aninhamento profundo demais", f"Reduza para até {PROFUNDIDADE_MAXIMA} níveis",
                 "DSL_LIMITE_EXCEDIDO")
    if isinstance(valor, list):
        if len(valor) > COLECAO_BRUTA_MAXIMA:
            invalido(caminho, f"coleção com {len(valor)} itens", "Divida a coleção", "DSL_LIMITE_EXCEDIDO")
        for i, x in enumerate(valor):
            _limites(x, em(caminho, i), profundidade + 1)
    elif isinstance(valor, dict):
        for k, x in valor.items():
            _limites(x, em(caminho, k), profundidade + 1)


def tamanho_bytes(doc):
    try:
        return len(json.dumps(doc, ensure_ascii=False, allow_nan=False, sort_keys=True).encode("utf-8"))
    except (ValueError, TypeError) as e:
        raise ErroDSL("DSL_ESQUEMA_INVALIDO", f"valor que não é JSON: {e}", "", "Remova NaN, infinito e valores não serializáveis")


def _bloco_de_codigo(v):
    return isinstance(v, dict) and (v.get("tipo") == "codigo" or (v.get("tipo") == "visual" and v.get("padrao") == "codigo-anotado"))


def marcadores(valor, caminho=""):
    """Marcadores `[[preencher: ...]]` em qualquer texto, exceto em blocos `codigo` e `codigo-anotado`: lista de {caminho, descricao} na ordem do documento."""
    achados = []
    if _bloco_de_codigo(valor):
        return achados  # blocos de código documentam a DSL (incluindo o próprio marcador)
    if isinstance(valor, str):
        for m in MARCADOR.finditer(valor):
            achados.append({"caminho": caminho, "descricao": " ".join(m.group(1).split())})
    elif isinstance(valor, list):
        for i, x in enumerate(valor):
            achados.extend(marcadores(x, em(caminho, i)))
    elif isinstance(valor, dict):
        for k, x in valor.items():
            achados.extend(marcadores(x, em(caminho, k)))
    return achados


MARCADORES_NO_TEXTO = 10  # caminhos e descrições citados na mensagem e na dica; todos vão em `erros`


def _exigir_sem_marcadores(corpo):
    achados = marcadores(corpo)
    if not achados:
        return
    vistos = achados[:MARCADORES_NO_TEXTO]
    resto = len(achados) - len(vistos)
    mais = f" (e mais {resto}; veja 'erros')" if resto else ""

    def curta(a):  # o marcador do modelo já começa pelo caminho de origem; não repete
        d = a["descricao"]
        return d.split(" — ", 1)[1] if " — " in d and d.startswith(a["caminho"]) else d
    raise ErroDSL("DSL_MARCADOR_PENDENTE",
                  f"{len(achados)} marcador(es) [[preencher: ...]] sem preencher: " + ", ".join(a["caminho"] for a in vistos) + mais,
                  achados[0]["caminho"],
                  "Substitua cada marcador pelo conteúdo real: " + "; ".join(f"{a['caminho']} = {curta(a)}" for a in vistos) + mais,
                  erros=achados)


def _trilha(v, caminho, ctx):
    if not isinstance(v, dict):
        invalido(caminho, "esperado um objeto", "Use um objeto com publico e passos")
    aceitos = {"publico", "dominio", "passos"}
    if set(v) - aceitos:
        invalido(em(caminho, sorted(set(v) - aceitos)[0]), "campo desconhecido", "Campos aceitos: publico, dominio, passos")
    if "publico" not in v:
        invalido(em(caminho, "publico"), "campo obrigatório ausente", "Use iniciante, intermediario ou avancado")
    enum("iniciante", "intermediario", "avancado")(v["publico"], em(caminho, "publico"), ctx)
    if "dominio" in v:
        texto(80, linha=True)(v["dominio"], em(caminho, "dominio"), ctx)
        if ctx.dominios is not None and v["dominio"] not in ctx.dominios:
            invalido(em(caminho, "dominio"), f"domínio inexistente: {v['dominio']}",
                     f"Use um domínio do schema: {', '.join(sorted(ctx.dominios)) or '(nenhum)'}",
                     "DSL_REFERENCIA_INVALIDA")
    if not isinstance(v.get("passos"), list) or not 2 <= len(v["passos"]) <= 30:
        invalido(em(caminho, "passos"), "a trilha deve ter de 2 a 30 passos", "Acrescente ou remova passos",
                 "DSL_LIMITE_EXCEDIDO")
    ids = set()
    for i, passo in enumerate(v["passos"]):
        c = em(em(caminho, "passos"), i)
        if not isinstance(passo, dict):
            invalido(c, "esperado um objeto", "Use id, porque e um alvo canvas ou no")
        if set(passo) - {"id", "canvas", "secao", "no", "porque", "minutos"}:
            invalido(em(c, sorted(set(passo) - {"id", "canvas", "secao", "no", "porque", "minutos"})[0]),
                     "campo desconhecido", "Use id, canvas, secao, no, porque e minutos")
        for campo, regra in (("id", ident()), ("porque", texto(280))):
            if campo not in passo:
                invalido(em(c, campo), "campo obrigatório ausente", f"Preencha {campo}")
            regra(passo[campo], em(c, campo), ctx)
        if passo["id"] in ids:
            invalido(em(c, "id"), f"id de passo duplicado: {passo['id']}", "Use ids únicos", "DSL_ID_DUPLICADO")
        ids.add(passo["id"])
        tem_canvas, tem_no = "canvas" in passo, "no" in passo
        if tem_canvas == tem_no:
            invalido(c, "cada passo deve apontar para exatamente um canvas ou nó", "Informe canvas ou no, nunca ambos")
        if "minutos" in passo:
            inteiro(1, 120)(passo["minutos"], em(c, "minutos"), ctx)
        if tem_canvas:
            ident()(passo["canvas"], em(c, "canvas"), ctx)
            alvo = passo["canvas"]
            if alvo == ctx.canvas_id or (ctx.canvases_info and alvo in ctx.canvases_info and ctx.canvases_info[alvo].get("trilha")):
                invalido(em(c, "canvas"), "uma trilha não pode ser passo de outra trilha",
                         "Aponte para um canvas de conteúdo", "DSL_REFERENCIA_INVALIDA")
            if ctx.canvases is not None and alvo not in ctx.canvases:
                invalido(em(c, "canvas"), f"canvas inexistente: {alvo}", "Confira o id com 'kg canvas listar'",
                         "DSL_REFERENCIA_INVALIDA")
            if "secao" in passo:
                ident()(passo["secao"], em(c, "secao"), ctx)
                secoes = (ctx.canvases or {}).get(alvo, set())
                if ctx.canvases is not None and passo["secao"] not in secoes:
                    invalido(em(c, "secao"), f"seção inexistente: {passo['secao']}",
                             f"Seções disponíveis: {', '.join(sorted(secoes)) or '(nenhuma)'}",
                             "DSL_REFERENCIA_INVALIDA")
        else:
            if "secao" in passo:
                invalido(em(c, "secao"), "seção só se aplica a passos de canvas", "Use canvas com secao ou remova secao")
            id_no()(passo["no"], em(c, "no"), ctx)
            no = ctx.nos_info.get(passo["no"])
            if no and no.get("ciclo", {}).get("status") == "obsoleto":
                invalido(em(c, "no"), f"nó obsoleto: {passo['no']}", "Aponte para um nó atual",
                         "DSL_REFERENCIA_INVALIDA")


CAMPOS_TOPO["trilha"] = _trilha


def validar_documento(doc, nos_existentes=None, tipos_relacao=None, permitir_sistema=False, estrito=False,
                      canvases=None, canvas_id=None, titulos_nos=None, metricas=None,
                      nos_info=None, canvases_info=None, dominios=None):
    """Valida o documento do agente. Retorna a lista de avisos (qualidade e editoriais); levanta ErroDSL no primeiro erro.

    Marcadores `[[preencher: ...]]` são erro (DSL_MARCADOR_PENDENTE). Com `estrito`, os avisos editoriais também
    viram erro (DSL_EDITORIAL_ESTRITO, com todos em `erros`)."""
    if not isinstance(doc, dict):
        invalido("", "o canvas deve ser um objeto JSON", "Envie {\"versao\":1,\"titulo\":...,\"blocos\":[...]}")
    if tamanho_bytes(doc) > LIMITE_BYTES:
        invalido("", f"documento com mais de {LIMITE_BYTES} bytes", "Divida em vários canvases ou numa coleção deep",
                 "DSL_LIMITE_EXCEDIDO")
    _limites(doc, "")
    if not permitir_sistema:
        for campo in CAMPOS_SISTEMA:
            if campo in doc:
                invalido(campo, f"'{campo}' é atribuído pelo kg, não pelo agente",
                         "Remova o campo; o id vai em --id e a revisão em --revisao", "DSL_CAMPO_DO_SISTEMA")
    corpo = {k: v for k, v in doc.items() if k not in CAMPOS_SISTEMA}
    if "versao" in corpo and corpo["versao"] != VERSAO and isinstance(corpo["versao"], int) \
            and not isinstance(corpo["versao"], bool):
        invalido("versao", f"versão {corpo['versao']} não suportada", f"Use versao {VERSAO}", "DSL_VERSAO_NAO_SUPORTADA")
    _exigir_sem_marcadores(corpo)
    ctx = Contexto(nos_existentes, tipos_relacao, canvases, canvas_id, metricas,
                   nos_info=nos_info, canvases_info=canvases_info, dominios=dominios)
    ctx.titulos_nos = titulos_nos or {}
    objeto({k: CAMPOS_TOPO[k] for k in OBRIGATORIOS_TOPO},
           {k: r for k, r in CAMPOS_TOPO.items() if k not in OBRIGATORIOS_TOPO})(corpo, "", ctx)
    ids_unicos(corpo.get("secoes", []), "secoes", rotulo="id de seção")
    if not corpo.get("blocos") and not any(s.get("blocos") for s in corpo.get("secoes", [])):
        invalido("blocos", "documento sem blocos", "Inclua ao menos um bloco em 'blocos' ou numa seção")
    for verificar in VERIFICACOES:
        verificar(corpo, ctx)
    for campo, tipo in ([] if segredo_confirmado() else varrer({k: v for k, v in corpo.items() if k != "fontes"})):
        invalido(campo, f"possível segredo ({tipo})",
                 "Nada foi gravado. Pergunte ao cliente (sem repetir o valor) se quer guardar este segredo, avisando que o kg "
                 "pode ser versionado/sincronizado e o valor ficar em histórico e backups; com um sim claro, repita com "
                 "segredo_confirmado; senão remova o valor", "DSL_SEGREDO")
    if not corpo.get("nos"):
        ctx.aviso("nos", "canvas sem nós do grafo; ligue-o com 'nos' para que seja encontrado a partir do grafo")
    if estrito:
        editoriais = [a for a in ctx.avisos if a["nivel"] == NIVEL_EDITORIAL]
        if editoriais:
            primeiro = editoriais[0]
            raise ErroDSL("DSL_EDITORIAL_ESTRITO",
                          f"{len(editoriais)} aviso(s) editorial(is) no modo estrito; o primeiro: {primeiro['mensagem']}",
                          primeiro["caminho"], primeiro.get("dica", "Corrija os avisos editoriais ou valide sem 'estrito'"),
                          erros=editoriais)
    return ctx.avisos


def textos(doc):
    """Todos os textos legíveis do documento (para busca), sem metadados nem fontes."""
    saida = []

    def visitar(v, chave=""):
        if isinstance(v, str):
            if chave not in ("id", "tipo", "no", "variante", "composicao", "densidade", "importancia", "padrao",
                             "natureza", "procedencia", "linguagem", "hash", "commit"):
                saida.append(v)
        elif isinstance(v, dict):
            for k, x in v.items():
                if k in CAMPOS_SISTEMA or k == "fontes":
                    continue
                visitar(x, k)
        elif isinstance(v, list):
            for x in v:
                visitar(x, chave)
    visitar(doc)
    return saida


# ------------------------------------------------------------------ leitura (change add-canvas-viewer)

PAPEIS = ("conceito", "mecanismo", "evidencia", "risco", "conclusao")


def _termo(v, c, ctx):
    objeto({"texto": texto(120, linha=True), "papel": enum(*PAPEIS)})(v, c, ctx)
    if len(v["texto"]) < 2:
        invalido(em(c, "texto"), "termo com menos de 2 caracteres", "Use expressões de 2 a 120 caracteres")


def _semantica(v, c, ctx):
    objeto({"termos": lista(_termo, 0, 24)})(v, c, ctx)
    vistos = {}
    for i, t in enumerate(v["termos"]):
        n = _normal(t["texto"])
        if n in vistos:
            invalido(em(em(em(c, "termos"), i), "texto"), f"termo repetido: {t['texto']!r} (igual ao termo {vistos[n]})",
                     "Cada expressão aparece uma vez, com um único papel", "DSL_ID_DUPLICADO")
        vistos[n] = i


def _apresentacao(v, c, ctx):
    """`foco` liga a leitura uma seção por vez; `perfil` é legado (guiado → foco) e gera aviso."""
    objeto({}, {"foco": booleano(), "perfil": enum("guiado", "explorar", "visao-geral")})(v, c, ctx)
    if "foco" in v and "perfil" in v:
        invalido(em(c, "perfil"), "'perfil' e 'foco' juntos", "Use só 'foco' (o 'perfil' é legado)")
    if "perfil" in v:
        sugestao = {"guiado": '{"foco": true}', "visao-geral": '{} (o índice já resume as seções)', "explorar": "{}"}[v["perfil"]]
        ctx.aviso(em(c, "perfil"), f"'perfil' é legado; use apresentacao {sugestao}")


CAMPOS_TOPO["apresentacao"] = _apresentacao
CAMPOS_TOPO["semantica"] = _semantica


# extensões registradas ao importar o núcleo (padrões visuais, diagramas e roteiros)
from . import canvas_visuais  # noqa: E402,F401
from . import canvas_deep  # noqa: E402,F401
from . import canvas_editorial  # noqa: E402,F401
from . import canvas_norma  # noqa: E402,F401
