"""Extensão da DSL para o canvas de uma Change: campo `mudanca` e bloco `norma` (referências a itens normativos).

O bloco não carrega texto: o conteúdo é resolvido do contrato (change.toon), do estado e das specs na leitura
(`kglib.normas.apresentacao`). O armazém comum de canvases recusa `mudanca`, então `norma` só existe em Changes.
"""

from . import canvas_dsl

VISOES = ("escopo", "comparacao", "requisitos", "decisoes", "tarefas", "fluxo", "progresso", "impacto", "conformidade",
          "grafo")
PREFIXOS = ("delta:", "requisito:", "cenario:", "tarefa:", "decisao:", "no:")


def _item(v, c, ctx):
    canvas_dsl.texto(300, linha=True)(v, c, ctx)
    if not v.startswith(PREFIXOS):
        canvas_dsl.invalido(c, f"referência normativa inválida: {v!r}", "Use " + ", ".join(PREFIXOS),
                            "DSL_REFERENCIA_INVALIDA")


def _mudanca(v, c, ctx):
    canvas_dsl.objeto({"id": canvas_dsl.texto(80, linha=True), "revisao": canvas_dsl.inteiro(1, 1_000_000),
                       "hash": canvas_dsl.texto(80, linha=True)})(v, c, ctx)


def _exige_mudanca(doc, ctx):
    if "mudanca" not in doc and any(b.get("tipo") == "norma" for b in ctx.blocos.values()):
        canvas_dsl.invalido("mudanca", "blocos 'norma' só existem no canvas de uma Change",
                            "Publique com 'kg change publicar-canvas' (ou remova o bloco)", "DSL_REFERENCIA_INVALIDA")


canvas_dsl.registrar_bloco("norma", {"visao": canvas_dsl.enum(*VISOES),
                                     "itens": canvas_dsl.lista(_item, 0, 200, unicos=True)})
canvas_dsl.CAMPOS_TOPO["mudanca"] = _mudanca
canvas_dsl.VERIFICACOES.append(_exige_mudanca)
