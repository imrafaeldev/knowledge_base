"""Representação humana de uma Change: canvas.json derivado, com revisão/hash e referências aos itens normativos.

O canvas nunca é fonte normativa. Blocos `norma` citam itens por id (`delta:`, `requisito:`, `cenario:`, `tarefa:`,
`decisao:`, `no:`) e o conteúdo mostrado é sempre resolvido do contrato, do estado e das specs na hora da leitura.
A narrativa (blocos comuns) é livre para explicar, mas não cria requisitos.
"""

import copy
import json
import re

from . import ErroNorma, modelo
from .. import canvas_dsl, segredos
from ..canvas_dsl import em

ITENS_POR_BLOCO = 150


# ------------------------------------------------------------------ percurso

def blocos_norma(doc):
    """Todos os blocos `norma`, em qualquer profundidade, com o caminho."""
    achados = []

    def visitar(v, caminho):
        if isinstance(v, dict):
            if v.get("tipo") == "norma":
                achados.append((caminho, v))
                return
            for k, x in v.items():
                visitar(x, em(caminho, k))
        elif isinstance(v, list):
            for i, x in enumerate(v):
                visitar(x, em(caminho, i))

    visitar({k: doc[k] for k in ("blocos", "secoes") if k in doc}, "")
    return achados


def _partes(itens):
    return [itens[i:i + ITENS_POR_BLOCO] for i in range(0, len(itens), ITENS_POR_BLOCO)]


def _blocos_norma(prefixo, visao, itens):
    return [{"id": f"{prefixo}-{i + 1}" if i else prefixo, "tipo": "norma", "visao": visao, "itens": p}
            for i, p in enumerate(_partes(itens) or [[]])]


def gerar(contrato, revisao, hash_, nos_grafo=(), narrativa=None):
    """Canvas padrão e determinístico: só referências. `narrativa` (blocos comuns) entra numa seção própria."""
    deltas = [f"delta:{d['id']}" for d in contrato["deltas"]]
    reqs = list(dict.fromkeys(f"requisito:{d['capacidade']}#{d['requisito']}" for d in contrato["deltas"]))
    cenarios = [f"cenario:{c['ref']}" for c in modelo.cenarios_aplicaveis(contrato)]
    decisoes = [f"decisao:{d['id']}" for d in contrato["decisoes"]]
    tarefas = [f"tarefa:{t['id']}" for t in contrato["tarefas"]]
    citados = list(dict.fromkeys(n for d in contrato["deltas"] for n in (d.get("conteudo") or {}).get("nos", [])
                                 if n in set(nos_grafo)))[:60]
    secoes = [{"id": "visao-geral", "titulo": "Objetivo e escopo", "blocos": _blocos_norma("escopo", "escopo", [])}]
    if narrativa:
        secoes.append({"id": "narrativa", "titulo": "Explicação", "blocos": copy.deepcopy(narrativa)})
    if deltas:
        secoes.append({"id": "mudancas", "titulo": "Antes e depois", "blocos": _blocos_norma("deltas", "comparacao",
                                                                                            deltas)})
    if reqs or cenarios:
        secoes.append({"id": "requisitos", "titulo": "Requisitos e cenários",
                       "blocos": _blocos_norma("reqs", "requisitos", reqs + cenarios)})
    if decisoes:
        secoes.append({"id": "decisoes", "titulo": "Decisões", "blocos": _blocos_norma("dec", "decisoes", decisoes)})
    if tarefas:
        secoes.append({"id": "tarefas", "titulo": "Tarefas e fluxo",
                       "blocos": _blocos_norma("tarefas", "tarefas", tarefas)
                       + [{"id": "fluxo", "tipo": "norma", "visao": "fluxo", "itens": tarefas[:60]}]})
    secoes.append({"id": "progresso", "titulo": "Progresso", "blocos": _blocos_norma("progresso", "progresso", [])})
    secoes.append({"id": "impacto", "titulo": "Impacto e conflitos", "blocos": _blocos_norma("impacto", "impacto", [])
                   + ([{"id": "nos", "tipo": "norma", "visao": "grafo", "itens": [f"no:{n}" for n in citados[:40]]}]
                      if citados else [])})
    secoes.append({"id": "conformidade", "titulo": "Evidências e conformidade",
                   "blocos": _blocos_norma("conformidade", "conformidade", [])})
    doc = {"versao": 1, "titulo": contrato["titulo"][:200], "descricao": contrato["objetivo"][:600],
           "mudanca": {"id": contrato["id"], "revisao": revisao, "hash": hash_}, "secoes": secoes}
    if citados:
        doc["nos"] = citados[:64]
    return doc


def atualizar(canvas, contrato, revisao, hash_, nos_grafo=()):
    """Regenera o canvas para uma revisão, conservando a narrativa (seção `narrativa`) da apresentação anterior."""
    narrativa = next((s.get("blocos") for s in (canvas or {}).get("secoes", []) if s.get("id") == "narrativa"), None)
    return gerar(contrato, revisao, hash_, nos_grafo, narrativa)


def situacao(canvas, revisao, hash_):
    """'atual', 'desatualizada' ou 'ausente' (só a revisão/hash vinculados; a cobertura é conferida em validar)."""
    if not canvas:
        return "ausente"
    m = canvas.get("mudanca") or {}
    return "atual" if m.get("revisao") == revisao and m.get("hash") == hash_ else "desatualizada"


def validar(canvas, contexto):
    """Problemas que impedem publicar `canvas` como apresentação completa da revisão de `contexto`.

    Devolve (problemas, avisos). `contexto`: contrato, revisao, hash, grafo e o que `resolver` precisa."""
    problemas, avisos = [], []

    def add(codigo, caminho, mensagem, dica=""):
        problemas.append({"codigo": codigo, "caminho": caminho, "mensagem": mensagem, **({"dica": dica} if dica else {})})

    if not isinstance(canvas, dict):
        return [{"codigo": "APRESENTACAO_INVALIDA", "caminho": "", "mensagem": "o canvas deve ser um objeto JSON"}], []
    contrato = contexto["contrato"]
    m = canvas.get("mudanca")
    if not isinstance(m, dict) or m.get("id") != contrato["id"]:
        add("APRESENTACAO_INVALIDA", "mudanca", "o canvas precisa declarar a Change em 'mudanca' {id, revisao, hash}")
    elif m.get("revisao") != contexto["revisao"] or m.get("hash") != contexto["hash"]:
        add("APRESENTACAO_DESATUALIZADA", "mudanca",
            f"o canvas cita a revisão {m.get('revisao')} e a atual é {contexto['revisao']}",
            "Regenere a apresentação para a revisão atual (kg change regenerar)")
    nos_grafo = {n["id"] for n in contexto["grafo"].get("nos", [])}
    conhecidos = modelo.itens_normativos(contrato)
    citados = set()
    for caminho, bloco in blocos_norma(canvas):
        for i, ref in enumerate(bloco.get("itens") or []):
            if not isinstance(ref, str):
                continue
            if ref.startswith("no:"):
                if ref[3:] not in nos_grafo:
                    add("REFERENCIA_NORMATIVA_INVALIDA", f"{caminho}.itens[{i}]", f"nó inexistente: {ref[3:]}")
            elif ref not in conhecidos:
                add("REFERENCIA_NORMATIVA_INVALIDA", f"{caminho}.itens[{i}]",
                    f"item inexistente ou de outra revisão: {ref}")
            citados.add(ref)
    faltando = [r for r, info in conhecidos.items() if info["obrigatorio"] and r not in citados]
    if faltando:
        add("COBERTURA_INCOMPLETA", "secoes",
            f"{len(faltando)} item(ns) normativo(s) sem referência no canvas: " + ", ".join(faltando[:20]),
            "Cite cada id num bloco 'norma'")
        problemas[-1]["itens"] = faltando
    for caminho, texto in _narrativa(canvas):
        if modelo.PALAVRA_NORMATIVA.search(texto):
            avisos.append({"caminho": caminho, "mensagem": "narrativa com palavra normativa: requisitos só vêm do "
                                                           "contrato (change.toon); o texto livre não cria obrigação"})
    try:
        canvas_dsl.validar_documento(canvas, nos_grafo)
    except canvas_dsl.ErroDSL as e:
        add(e.codigo, e.caminho, e.mensagem, e.dica)
    if not problemas:
        try:
            with segredos.confirmacao(True):  # o contrato já passou pela checagem de segredos ao ser gravado
                canvas_dsl.validar_documento(resolver(canvas, contexto), nos_grafo)
        except canvas_dsl.ErroDSL as e:
            if e.codigo == "DSL_LIMITE_EXCEDIDO":  # Change grande: o leitor mostra; o limite é de documentos autorais
                avisos.append({"caminho": e.caminho, "mensagem": "visão resolvida grande: " + e.mensagem})
            else:
                add(e.codigo, e.caminho, e.mensagem, e.dica)
    return problemas, avisos


def _narrativa(canvas):
    def visitar(v, caminho):
        if isinstance(v, dict):
            if v.get("tipo") == "norma":
                return
            for k, x in v.items():
                if k not in ("id", "tipo", "no", "mudanca", "nos", "fontes"):
                    yield from visitar(x, em(caminho, k))
        elif isinstance(v, list):
            for i, x in enumerate(v):
                yield from visitar(x, em(caminho, i))
        elif isinstance(v, str):
            yield caminho, v

    yield from visitar({k: canvas[k] for k in ("blocos", "secoes") if k in canvas}, "")


# ------------------------------------------------------------------ resolução (dados vindos da fonte canônica)

def _c(texto, maximo=1000):
    t = " ".join(str(texto if texto is not None else "").split()) or "—"
    return t if len(t) <= maximo else t[:maximo - 1] + "…"


def _md(bid, texto):
    texto = texto.replace("[[preencher:", "[ [preencher:")
    return [{"id": f"{bid}-{i}" if i else bid, "tipo": "markdown", "texto": texto[p:p + 19000]}
            for i, p in enumerate(range(0, len(texto) or 1, 19000))]


def _vazio(bid, texto):
    return [{"id": bid, "tipo": "aviso", "variante": "info", "texto": texto}]


def _tabela(bid, colunas, linhas, vazio="Sem itens."):
    if not linhas:
        return _vazio(bid, vazio)
    return [{"id": f"{bid}-{i // 100}" if i else bid, "tipo": "tabela", "colunas": colunas,
             "linhas": [[_c(x) for x in linha] for linha in linhas[i:i + 100]]} for i in range(0, len(linhas), 100)]


def _requisito_md(nome, conteudo):
    partes = [f"**{nome}**", conteudo.get("enunciado") or ""]
    for c in conteudo.get("cenarios", []):
        partes.append(f"*Cenário: {c['nome']}*\n" + "\n".join(f"- {p}" for p in c.get("passos", [])))
    return "\n\n".join(p for p in partes if p)


_ROTULO_ESTADO = {"pendente": "pendente", "em-andamento": "em andamento", "despachada": "despachada",
                  "concluida": "concluída", "falhou": "falhou", "bloqueada": "bloqueada", "reconciliar": "reconciliar",
                  "aprovado": "aprovado", "nao-verificado": "não verificado", "desatualizado": "desatualizado",
                  "medio": "médio", "em-implementacao": "em implementação"}


_ROTULO_OPERACAO = {"adicionar": "Novo requisito", "modificar": "Requisito alterado", "renomear": "Requisito renomeado",
                    "remover": "Requisito removido"}


def _antes(ctx, delta):
    """Requisito de onde o delta parte: o guardado na consolidação (nenhum, se foi adicionado), ou o vigente."""
    consolidacao = ctx["estado"].get("consolidacao")
    if consolidacao:  # depois de arquivar, a spec vigente já é o "depois": nunca serve de "antes"
        return consolidacao.get("antes", {}).get(delta["id"]), False
    atual = modelo.requisito_de(ctx["specs"].get(delta["capacidade"]), delta["requisito"])
    divergente = bool(atual and delta.get("base") and atual["hash"] != delta["base"].get("hash"))
    return atual, divergente


def _grade(bid, blocos, **extra):
    """Até 12 blocos lado a lado (o leitor decide as colunas pela largura)."""
    return [{"id": f"{bid}-{i // 12}" if i else bid, "tipo": "grade", "blocos": blocos[i:i + 12], **extra}
            for i in range(0, len(blocos), 12)]


def _metrica(bid, rotulo, valor, contexto=None):
    return {"id": bid, "tipo": "metrica", "rotulo": rotulo, "valor": _c(valor, 60),
            **({"contexto": _c(contexto, 300)} if contexto else {})}


def _v_escopo(bid, itens, ctx):
    c = ctx["contrato"]
    saida = _md(bid, f"**Objetivo.** {c['objetivo']}")
    # importações do OpenSpec repetem o objetivo como motivação: mostrar duas vezes só cansa
    if c.get("motivacao") and _c(c["motivacao"], 10 ** 6) != _c(c["objetivo"], 10 ** 6):
        saida += _md(f"{bid}-motivacao", f"**Motivação.** {c['motivacao']}")
    lista = lambda xs, vazio: "\n".join(f"- {x}" for x in xs) or vazio  # noqa: E731
    limites = [{"id": f"{bid}-dentro", "tipo": "markdown", "titulo": f"No escopo ({len(c['escopo'])})",
                "texto": lista(c["escopo"], "_Nada declarado._")[:20000]},
               {"id": f"{bid}-fora", "tipo": "markdown", "titulo": f"Fora do escopo ({len(c['naoObjetivos'])})",
                "texto": lista(c["naoObjetivos"], "_Nenhum não objetivo declarado._")[:20000]}]
    saida += _grade(f"{bid}-limites", limites)
    if c.get("design"):
        saida.append({"id": f"{bid}-design-t", "tipo": "cabecalho", "texto": "Design", "nivel": 3})
        saida += _md(f"{bid}-design", c["design"])
    if c.get("dependencias"):
        saida += _md(f"{bid}-depende", "**Depende de:** " + ", ".join(f"`{d}`" for d in c["dependencias"]))
    return saida


def _v_comparacao(bid, itens, ctx):
    saida = []
    deltas = {d["id"]: d for d in ctx["contrato"]["deltas"]}
    for n, ref in enumerate(r for r in itens if r.startswith("delta:")):
        d = deltas.get(ref[6:])
        if not d:
            continue
        antes, divergente = _antes(ctx, d)
        op = d["operacao"]
        nome = d.get("novoNome") or d.get("nome") or (antes or {}).get("nome") or d["requisito"]
        titulo = f"{_ROTULO_OPERACAO.get(op, op)} · {nome} · {d['capacidade']}"
        saida.append({"id": f"{bid}-t{n}", "tipo": "cabecalho", "texto": _c(titulo, 200), "nivel": 3})
        if divergente:
            saida.append({"id": f"{bid}-d{n}", "tipo": "aviso", "variante": "atencao",
                          "texto": "A baseline mudou depois que este delta foi escrito: exige rebase explícito."})
        texto_antes = _requisito_md(antes["nome"], antes) if antes else "_Não existe na especificação vigente._"
        if ctx["estado"]["estado"] == "arquivada" and not ctx["estado"].get("consolidacao"):
            antes, divergente = None, False
            texto_antes = "_Mudança arquivada importada: a versão anterior não está disponível no kg._"
        if op == "adicionar":
            depois = _requisito_md(d["nome"], d["conteudo"])
        elif op == "modificar":
            renome = next((x["novoNome"] for x in ctx["contrato"]["deltas"] if x["operacao"] == "renomear"
                           and (x["capacidade"], x["requisito"]) == (d["capacidade"], d["requisito"])), None)
            depois = _requisito_md(renome or (antes or {}).get("nome") or d["requisito"], d["conteudo"])
            if d.get("cenariosRemovidos"):
                depois += "\n\nCenários removidos: " + ", ".join(d["cenariosRemovidos"])
        elif op == "renomear":
            texto_antes = f"**{antes['nome']}**" if antes else texto_antes
            depois = f"**{d['novoNome']}**\n\nMesma identidade (`{d['requisito']}`), histórico preservado."
        else:
            depois = f"_Removido._\n\nMotivo: {d.get('motivo', '')}"
        if len(texto_antes) <= 1900 and len(depois) <= 1900:
            saida.append({"id": f"{bid}-c{n}", "tipo": "comparacao", "colunas": [
                {"titulo": "Antes", "texto": texto_antes}, {"titulo": "Depois", "texto": depois, "destaque": True}]})
        else:
            saida += _md(f"{bid}-a{n}", "### Antes\n\n" + texto_antes) + _md(f"{bid}-p{n}", "### Depois\n\n" + depois)
    return saida or _vazio(bid, "Nenhum delta.")


def _v_requisitos(bid, itens, ctx):
    por_ref = {c["ref"]: c for c in modelo.cenarios_aplicaveis(ctx["contrato"])}
    reqs = {}
    for r in itens:
        if r.startswith("requisito:"):
            reqs.setdefault(r[10:], [])
        elif r.startswith("cenario:") and r[8:] in por_ref:
            reqs.setdefault(por_ref[r[8:]]["requisito"], []).append(por_ref[r[8:]]["cenario"])
    saida = []
    for n, (ref, cenarios) in enumerate(reqs.items()):
        cap, rid = ref.split("#", 1)
        deltas = [d for d in ctx["contrato"]["deltas"] if (d["capacidade"], d["requisito"]) == (cap, rid)]
        conteudo = next((d["conteudo"] for d in deltas if d.get("conteudo")), None)
        vigente = modelo.requisito_de(ctx["specs"].get(cap), rid)
        nome = next((d.get("novoNome") or d.get("nome") for d in deltas if d.get("novoNome") or d.get("nome")), None) \
            or (vigente or {}).get("nome") or rid
        enunciado = (conteudo or vigente or {}).get("enunciado") or "_Requisito removido por esta Change._"
        partes = [f"### {nome}", f"`{ref}`", enunciado]
        for c in cenarios:
            partes.append(f"**Cenário: {c['nome']}** (`{c['id']}`)\n" + "\n".join(f"- {p}" for p in c["passos"]))
        saida += _md(f"{bid}-r{n}", "\n\n".join(partes))
    return saida or _vazio(bid, "Nenhum requisito.")


def _v_decisoes(bid, itens, ctx):
    decisoes = {d["id"]: d for d in ctx["contrato"]["decisoes"]}
    citadas = [d for r in itens if r.startswith("decisao:") and (d := decisoes.get(r[8:]))]
    if not citadas:
        return _vazio(bid, "Nenhuma decisão.")
    # cada decisão é um cartão (id como rótulo); texto longo demais para um cartão volta a ser Markdown corrido
    if all(len(d["titulo"]) <= 200 and len(d["texto"]) <= 2000 for d in citadas):
        longas = any(len(d["texto"]) > 600 for d in citadas)
        return [{"id": f"{bid}-{i // 24}" if i else bid, "tipo": "cartoes",
                 **({"composicao": "pilha"} if longas else {}),
                 "itens": [{"titulo": d["titulo"], "texto": d["texto"], "rotulo": _c(d["id"], 60)}
                           for d in citadas[i:i + 24]]} for i in range(0, len(citadas), 24)]
    return _md(bid, "\n\n".join(f"### {d['titulo']}\n\n`{d['id']}`\n\n{d['texto']}" for d in citadas))


def _tarefas_citadas(itens, ctx):
    tarefas = {t["id"]: t for t in ctx["contrato"]["tarefas"]}
    return [tarefas[r[7:]] for r in itens if r.startswith("tarefa:") and r[7:] in tarefas]


def _v_tarefas(bid, itens, ctx):
    linhas = []
    for t in _tarefas_citadas(itens, ctx):
        op = ctx["estado"]["tarefas"].get(t["id"], {})
        status = op.get("status", "pendente")
        linhas.append([t["id"], t["titulo"], op.get("nivel") or "não classificada", op.get("justificativa") or "—",
                       _ROTULO_ESTADO.get(status, status), ", ".join(t["depende"]) or "—"])
    return _tabela(bid, ["ID", "Tarefa", "Nível", "Motivo do nível", "Estado", "Depende de"], linhas, "Nenhuma tarefa.")


def _v_fluxo(bid, itens, ctx):
    tarefas = _tarefas_citadas(itens, ctx)[:60]
    if not tarefas:
        return _vazio(bid, "Nenhuma tarefa.")
    ids = {t["id"]: f"t{i}" for i, t in enumerate(tarefas)}
    nos = []
    for t in tarefas:
        op = ctx["estado"]["tarefas"].get(t["id"], {})
        nos.append({"id": ids[t["id"]], "rotulo": _c(f"{t['id']} · {t['titulo']}", 90),
                    "natureza": _c(op.get("nivel") or "sem nível", 40),
                    "detalhes": _c(f"Estado: {op.get('status', 'pendente')}. {t['titulo']}", 1000)})
    arestas = [{"de": ids[d], "para": ids[t["id"]]} for t in tarefas for d in t["depende"] if d in ids]
    return [{"id": bid, "tipo": "diagrama", "nos": nos, "arestas": arestas[:120], "direcao": "TB"}]


def _v_progresso(bid, itens, ctx):
    estado = ctx["estado"]
    tarefas = ctx["contrato"]["tarefas"]
    feitas = sum(estado["tarefas"].get(t["id"], {}).get("status") == "concluida" for t in tarefas)
    aprovacao = estado.get("aprovacao")
    pct = round(100 * feitas / len(tarefas)) if tarefas else 0
    return _grade(bid, [
        _metrica(f"{bid}-estado", "Estado", _ROTULO_ESTADO.get(estado["estado"], estado["estado"]),
                 f"revisão {ctx['revisao']}"),
        _metrica(f"{bid}-tarefas", "Tarefas concluídas", f"{feitas}/{len(tarefas)}",
                 f"{pct}% do plano" if tarefas else "nenhuma tarefa no plano"),
        _metrica(f"{bid}-aprovacao", "Aprovação", aprovacao["aprovadoPor"] if aprovacao else "pendente",
                 f"revisão {aprovacao['revisao']} em {aprovacao['em']}" if aprovacao
                 else "nenhuma aprovação válida para a revisão atual")])


def _v_impacto(bid, itens, ctx):
    r = ctx.get("impacto")
    if not r:
        return _vazio(bid, "Relatório de impacto indisponível nesta leitura.")
    linhas = [[e["id"], e.get("titulo") or "—", e["grau"], " → ".join(e.get("caminho", [])) or "—", e.get("motivo", "")]
              for e in r["entidades"]]
    conflitos = ctx.get("conflitos") or []
    bloqueantes = sum(1 for x in conflitos if x.get("bloqueia"))
    saida = _grade(f"{bid}-resumo", [
        _metrica(f"{bid}-r-ent", "Entidades alcançadas", len(r["entidades"]), f"profundidade {r['profundidade']}"),
        _metrica(f"{bid}-r-lac", "Lacunas", len(r["lacunas"]),
                 "requisitos sem ligação no grafo" if r["lacunas"] else "tudo ligado ao grafo"),
        _metrica(f"{bid}-r-con", "Conflitos bloqueantes", bloqueantes,
                 f"{len(conflitos)} detectado(s) no total" if conflitos else "nenhum conflito detectado")])
    saida += _tabela(f"{bid}-e", ["Entidade", "Título", "Grau", "Caminho", "Motivo"], linhas,
                    "Nenhuma entidade ligada a esta Change.")
    saida += _tabela(f"{bid}-l", ["Requisito ou item", "Lacuna"],
                     [[x["item"], x["motivo"]] for x in r["lacunas"]], "Nenhuma lacuna identificada.")
    saida += _tabela(f"{bid}-k", ["Conflito", "Gravidade", "Outras Changes", "Situação"],
                     [[x["mensagem"], x["gravidade"], ", ".join(x.get("outras", [])) or "baseline",
                       "bloqueia" if x.get("bloqueia") else "resolvido" if x.get("resolucao") else "aviso"]
                      for x in conflitos], "Nenhum conflito detectado.")
    saida.append({"id": f"{bid}-n", "tipo": "aviso", "variante": "info",
                  "texto": f"Revisão {r['revisao']}, profundidade {r['profundidade']}. A análise cobre só o que o grafo "
                           "conhece: não é garantia de cobertura completa."})
    return saida


def _v_conformidade(bid, itens, ctx):
    m = ctx.get("conformidade")
    if not m:
        return _vazio(bid, "Matriz de conformidade indisponível nesta leitura.")
    def prova(e):
        if e["tipo"] == "excecao":
            return f"exceção registrada por {e['por']}"
        return f"{'teste' if e['tipo'] == 'teste' else 'inspeção'} {e['resultado']} por {e['por']} ({e.get('origem')})"

    linhas = [[c["ref"], _ROTULO_ESTADO.get(c["estado"], c["estado"])
               + (" (exceção aprovada)" if c.get("excecao") else ""), c.get("motivo") or "—",
               "; ".join(prova(e) for e in c.get("evidencias", [])) or "nenhuma"] for c in m["cenarios"]]
    cen = m["cenarios"]
    if not cen:
        return _vazio(bid, "Nenhum cenário aplicável.")
    conta = lambda est: sum(1 for c in cen if c["estado"] == est)  # noqa: E731
    resumo = _grade(f"{bid}-resumo", [
        _metrica(f"{bid}-r-total", "Cenários aplicáveis", len(cen)),
        _metrica(f"{bid}-r-ok", "Com evidência aprovada", conta("aprovado"),
                 f"{round(100 * conta('aprovado') / len(cen))}% dos cenários"),
        _metrica(f"{bid}-r-exc", "Exceções aprovadas", sum(1 for c in cen if c.get("excecao"))),
        _metrica(f"{bid}-r-pend", "Sem verificação", len(cen) - conta("aprovado") - sum(
            1 for c in cen if c.get("excecao") and c["estado"] != "aprovado"))])
    return resumo + _tabela(bid, ["Cenário", "Estado", "Motivo", "Evidências"], linhas, "Nenhum cenário aplicável.")


def _v_grafo(bid, itens, ctx):
    nos = {n["id"] for n in ctx["grafo"].get("nos", [])}
    ids = [r[3:] for r in itens if r.startswith("no:") and r[3:] in nos][:40]
    return [{"id": bid, "tipo": "grafo", "nos": ids, "profundidade": 1}] if ids else _vazio(bid, "Nenhum nó ligado.")


_RESOLVEDORES = {"escopo": _v_escopo, "comparacao": _v_comparacao, "requisitos": _v_requisitos,
                 "decisoes": _v_decisoes, "tarefas": _v_tarefas, "fluxo": _v_fluxo, "progresso": _v_progresso,
                 "impacto": _v_impacto, "conformidade": _v_conformidade, "grafo": _v_grafo}


def resolver(canvas, ctx):
    """Canvas com cada bloco `norma` trocado por blocos comuns preenchidos pela fonte canônica."""
    doc = json.loads(json.dumps(canvas))

    def trocar(lista):
        saida = []
        for b in lista:
            if b.get("tipo") == "norma":
                saida += _RESOLVEDORES[b["visao"]](b["id"], b.get("itens", []), ctx)
                continue
            for k in ("blocos",):
                if isinstance(b.get(k), list):
                    b[k] = trocar(b[k])
            for k in ("abas", "itens"):
                if isinstance(b.get(k), list):
                    for x in b[k]:
                        if isinstance(x, dict) and isinstance(x.get("blocos"), list):
                            x["blocos"] = trocar(x["blocos"])
            saida.append(b)
        return saida

    if "blocos" in doc:
        doc["blocos"] = trocar(doc["blocos"])
    for s in doc.get("secoes", []):
        if "blocos" in s:
            s["blocos"] = trocar(s["blocos"])
    doc.pop("mudanca", None)
    return doc
