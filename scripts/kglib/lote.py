"""Lote atômico de escritas (spec grafo-conhecimento/modelo, "Lote atômico de escritas").

Valida todas as operações sobre uma cópia profunda do grafo, coletando cada erro com o caminho da operação; só se
nenhuma falhar a cópia substitui o grafo na mesma transação. Refs (`$nome`) permitem ligar criações do próprio lote e
a checagem final impede nós ilhados. `simular` devolve a resposta sem gravar.
"""

import copy
import re

from . import ErroKG, armazenamento, ciclo, fontes as mod_fontes, modelo, segredos, tarefas
from .canvas_dsl import ErroDSL

LIMITE_OPERACOES = 100
OPERACOES = ("criar_no", "atualizar_no", "ligar", "revalidar")
REF = re.compile(r"^\$[A-Za-z0-9-]+$")


class ErroLote(ErroDSL):
    """`LOTE_COM_ERROS`: todos os erros do lote, cada um com caminho, código, mensagem e dica."""

    def __init__(self, erros):
        super().__init__("LOTE_COM_ERROS", f"{len(erros)} erro(s) no lote; nada foi gravado",
                         "operacoes", "corrija cada erro pelo caminho e envie o lote de novo", erros=erros)


class ErroConsequencia(ErroDSL):
    """Ref cuja criação falhou: erro derivado, marcado para o agente não perder tempo nele primeiro."""
    consequencia = True


def _erro(i, e, campo=""):
    sub = getattr(e, "caminho", "") or campo
    erro = {"caminho": f"operacoes[{i}]" + (f".{sub}" if sub else ""),
            "codigo": getattr(e, "codigo", "KG_ERRO"), "mensagem": getattr(e, "mensagem", None) or str(e),
            "dica": getattr(e, "dica", "")}
    if getattr(e, "candidatos", None):
        erro["candidatos"] = e.candidatos
    if getattr(e, "consequencia", False):
        erro["consequencia"] = True
    return erro


def _lista(valor):
    if valor is None:
        return None
    return [valor] if isinstance(valor, str) else list(valor)


def _fontes(lista):
    return [mod_fontes.parse_fonte_texto(f) if isinstance(f, str) else f for f in (lista or [])]


def _fontes_do_lote(raiz, lista):
    """Valida cada fonte na leitura do lote, com o caminho por índice (spec: erro em operacoes[i].fontes[k])."""
    if lista is None:
        return None
    saida = []
    for k, f in enumerate(lista):
        try:
            saida.append(mod_fontes.normalizar(raiz, mod_fontes.parse_fonte_texto(f) if isinstance(f, str) else f))
        except ErroKG as e:
            raise ErroDSL("FONTE_INVALIDA", str(e), f"fontes[{k}]", "") from None
    return saida


def _com_tarefa(tags, tarefa):
    t = modelo.tag_tarefa(tarefa)
    return (list(tags or []) + [t]) if t else (list(tags or []) if tags else None)


def _resolver_ref(valor, refs, falhas, campo):
    """Devolve o id por trás de uma referência; ref inválida levanta o erro da spec."""
    if not (isinstance(valor, str) and valor.startswith("$")):
        return valor
    if valor in refs:
        return refs[valor]
    if valor in falhas:
        raise ErroConsequencia("LOTE_REFERENCIA_INVALIDA",
                               f"a criação referenciada por {valor!r} falhou; corrija-a antes", campo,
                               "erro derivado: resolva a operação que falhou e este some")
    raise ErroDSL("LOTE_REFERENCIA_INVALIDA",
                  f"referência {valor!r} não declarada antes do uso (declare em criar_no.ref)", campo, "")


def _dados_criacao(raiz, op, tarefa, nota_lote):
    """Mesma limpeza do `servico.adicionar_no`, com os padrões do lote."""
    dados = {k: v for k, v in op.items()
             if k not in ("op", "ref", "ilhado_permitido", "por", "sessao", "tarefa", "segredo_confirmado")
             and v is not None}
    dados["tags"] = _com_tarefa(_lista(op.get("tags")) or [], op.get("tarefa") or tarefa)
    dados["fontes"] = _fontes_do_lote(raiz, op.get("fontes"))
    if op.get("nota") or nota_lote:
        dados["nota"] = op.get("nota") or nota_lote
    return dados


def _dados_atualizacao(raiz, op, tarefa):
    """Mesma limpeza do `servico.atualizar_no`, com o padrão de tarefa do lote."""
    dados = {k: v for k, v in op.items()
             if k not in ("op", "id", "por", "sessao", "nota", "sem_dominio", "tarefa", "segredo_confirmado",
                          "ilhado_permitido", "distinto_de")
             and v is not None}
    if op.get("sem_dominio"):
        if op.get("dominio"):
            raise ErroKG("use dominio ou sem_dominio, não os dois")
        dados["remover_dominio"] = True
    if op.get("remover_fontes"):
        dados["remover_fontes"] = _fontes(op["remover_fontes"])
    if op.get("tags") or op.get("tarefa") or tarefa:
        dados["tags"] = _com_tarefa(_lista(op.get("tags")) or [], op.get("tarefa") or tarefa)
    if op.get("remover_tags"):
        dados["remover_tags"] = _lista(op["remover_tags"])
    dados["fontes"] = _fontes_do_lote(raiz, op.get("fontes"))
    return dados


def aplicar(raiz, schema, lote, por=None, sessao=None, agora=None):
    """Aplica o lote e devolve a resposta compacta (criados, refs, alterados, revalidados, avisos).

    Levanta `ErroLote` com todos os erros quando alguma operação falha; com `simular`, valida e devolve sem gravar.
    """
    lote = lote or {}
    ops = lote.get("operacoes")
    if not isinstance(ops, list) or not ops:
        raise ErroDSL("DSL_ESQUEMA_INVALIDO", "'operacoes' deve ser uma lista não vazia de operações", "operacoes")
    if len(ops) > LIMITE_OPERACOES:
        raise ErroDSL("DSL_ESQUEMA_INVALIDO", f"lote com {len(ops)} operações; o limite é {LIMITE_OPERACOES}",
                      "operacoes", "divida em lotes menores")
    agora = agora or ciclo.agora_dt()
    por = lote.get("por") or por
    tarefa, nota_lote = lote.get("tarefa"), lote.get("nota")
    grafo = copy.deepcopy(armazenamento.carregar(raiz))
    refs, falhas, erros = {}, set(), []
    criados, alterados, revalidados, avisos = [], [], [], []
    criacoes = []  # (índice, id, motivo de ilhado_permitido?)

    for i, op in enumerate(ops):
        if not isinstance(op, dict) or op.get("op") not in OPERACOES:
            erros.append({"caminho": f"operacoes[{i}]", "codigo": "DSL_ESQUEMA_INVALIDO",
                          "mensagem": f"operação inválida (use uma de: {', '.join(OPERACOES)})", "dica": ""})
            continue
        nome = op["op"]
        try:
            with segredos.confirmacao(op.get("segredo_confirmado") is True):
                if nome == "criar_no":
                    ref = op.get("ref")
                    if ref is not None:
                        if not isinstance(ref, str) or not REF.match(ref):
                            raise ErroDSL("LOTE_REFERENCIA_INVALIDA",
                                          f"ref inválida: {ref!r} (use $ seguido de letras, números ou hífen)", "ref", "")
                        if ref in refs or ref in falhas:
                            raise ErroDSL("LOTE_REFERENCIA_INVALIDA", f"ref {ref!r} declarada duas vezes", "ref", "")
                    parecidos = []
                    no = modelo.adicionar_no(grafo, _dados_criacao(raiz, op, tarefa, nota_lote), schema, raiz, agora, por=por,
                                             sessao=sessao, candidatos=parecidos)
                    criados.append(no["id"])
                    criacoes.append((i, no["id"], op.get("ilhado_permitido")))
                    if ref:
                        refs[ref] = no["id"]
                    avisos += tarefas.registrar_gravacao(grafo, no["tags"], agora, por, sessao)
                    if parecidos:
                        avisos.append(modelo.aviso_duplicatas(parecidos))
                    avisos += mod_fontes.avisos_nao_commitado(no.get("fontes"), raiz)
                elif nome == "atualizar_no":
                    no_id = _resolver_ref(op.get("id"), refs, falhas, "id")
                    nota = op.get("nota") or nota_lote
                    dados = _dados_atualizacao(raiz, op, tarefa)
                    if _lista(op.get("distinto_de")):
                        modelo.declarar_distintos(grafo, no_id, _lista(op.get("distinto_de")), schema, agora, por,
                                                  nota, sessao)
                    no, _, _ = modelo.atualizar_no(grafo, no_id, dados, schema, raiz, agora, por, nota, sessao=sessao)
                    alterados.append(no_id)
                    avisos += tarefas.registrar_gravacao(grafo, dados.get("tags"), agora, por, sessao)
                    avisos += mod_fontes.avisos_nao_commitado(no.get("fontes"), raiz)
                elif nome == "ligar":
                    origem = _resolver_ref(op.get("origem"), refs, falhas, "origem")
                    destino = _resolver_ref(op.get("destino"), refs, falhas, "destino")
                    modelo.ligar(grafo, origem, op.get("tipo"), destino, op.get("descricao"), schema, raiz,
                                op.get("proximidade"), _fontes_do_lote(raiz, op.get("fontes")) or [], agora, por,
                                op.get("nota") or nota_lote, sessao=sessao)
                else:  # revalidar
                    resultado = op.get("resultado")
                    if resultado not in ("inalterado", "alterado", "invalido"):
                        raise ErroDSL("DSL_ESQUEMA_INVALIDO", f"resultado inválido: {resultado!r}", "resultado",
                                      "use inalterado, alterado ou invalido")
                    iid = _resolver_ref(op.get("id"), refs, falhas, "id")
                    item, _, op_avisos, _ = modelo.revalidar_item(grafo, iid, resultado, schema, raiz, agora, por,
                                                                 op.get("nota") or nota_lote, sessao=sessao)
                    revalidados.append({"id": iid, "resultado": resultado})
                    avisos += op_avisos
        except ErroKG as e:
            erros.append(_erro(i, e))
            if nome == "criar_no" and op.get("ref"):
                falhas.add(op["ref"])

    # nenhum nó criado no lote termina ilhado (contando arestas do lote e as já existentes)
    ligados = {p for a in grafo["arestas"] if a["ciclo"]["status"] != "obsoleto" for p in (a["origem"], a["destino"])}
    nos = {n["id"]: n for n in grafo["nos"]}
    for i, nid, permitido in criacoes:
        if nid in ligados:
            continue
        if permitido:
            ciclo.registrar_historico(nos[nid], schema, agora, "criado", por, f"ilhado permitido: {permitido}", sessao)
            continue
        erros.append({"caminho": f"operacoes[{i}]", "codigo": "NO_ILHADO",
                      "mensagem": f"o nó {nid} terminaria o lote sem aresta alguma",
                      "dica": "ligue-o no próprio lote (origem/destino) ou declare ilhado_permitido com o motivo"})

    if erros:
        raise ErroLote(erros)
    resposta = {"criados": criados, "refs": refs, "alterados": alterados, "revalidados": revalidados, "avisos": avisos}
    if lote.get("simular"):
        return resposta
    with armazenamento.transacao(raiz, ciclo.formatar(agora),
                                  diario={"operacao": "registrar", "por": por, "sessao": sessao,
                                          "tarefa": tarefa or None}) as atual:
        # a cópia validada vira o grafo gravado: mesma transação, tudo ou nada
        atual.clear()
        atual.update(grafo)
    return resposta
