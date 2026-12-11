"""Operações do kg recebendo dicionários e devolvendo os dados do `--json` da CLI.

A CLI (`kg.py`) e o servidor MCP (`mcp.py`) chamam estas funções, então as validações, a trava e a escrita atômica são
as mesmas nos dois caminhos.
"""

import json
import math
from datetime import timedelta

from . import ErroKG
from .normas import servico as normas_servico
from . import apelidos, armazenamento, autoria, busca, canvas, ciclo, contexto as mod_contexto, diario, dominios, fontes, modelo, relacoes, relatorio_tarefa, segredos, similaridade, sobre_arquivo, tarefas


def _confirmavel(func):
    """Aplica `segredo_confirmado` (confirmação explícita do cliente) só à chamada de escrita em curso."""
    def interno(*args):
        p = args[-1]
        with segredos.confirmacao(p.get("segredo_confirmado") is True):
            return func(*args)
    interno.__name__ = func.__name__
    return interno


def _lista(valor):
    if valor is None:
        return None
    if isinstance(valor, str):
        valor = [valor]
    itens = []
    for v in valor:
        itens.extend(p.strip() for p in str(v).split(",") if p.strip())
    return itens or None


def _fontes(lista):
    return [fontes.parse_fonte_texto(f) if isinstance(f, str) else f for f in (lista or [])]


def _com_avisos(raiz, item, avisos=None):
    """Resposta de escrita: o item e, quando houver, `avisos` (fonte em código não commitado ou ignorado pelo git).
    Não é gravado."""
    avisos = list(avisos or []) + fontes.avisos_nao_commitado(item.get("fontes"), raiz)
    return dict(item, avisos=avisos) if avisos else item


# ------------------------------------------------------------------ grafo: leitura

def _ctx(p, operacao, **extra):
    """Contexto do diário (spec diario): operação, autor, sessão e tarefa da escrita, já resolvidos em `p`."""
    return {"operacao": operacao, "por": p.get("por"), "sessao": p.get("sessao"), "tarefa": (p.get("tarefa") or None), **extra}


def _com_tarefa(tags, tarefa):
    """Junta a tag da tarefa (se houver) às tags; None quando nada a filtrar/gravar."""
    t = modelo.tag_tarefa(tarefa)
    return (list(tags or []) + [t]) if t else tags


def textos_canvases(raiz):
    """Corpus de canvases da busca (formato de canvas/textos.json)."""
    return [busca.textos_canvas(d) for d in canvas.todos(raiz)]


def _sinonimos(raiz):
    try:
        return armazenamento.carregar_schema(raiz).get("sinonimos") or []
    except (OSError, ValueError):
        return []


def nada_a_registrar(raiz, p):
    """Declaração de fim de sessão sem conhecimento novo (spec protocolo-agentes, "Declaração de nada a registrar")."""
    from . import hooks

    return hooks.nucleo.nada_a_registrar(armazenamento.dir_conhecimento(raiz), p.get("motivo"),
                                        host=p.get("host"), sessao=p.get("sessao"))


def buscar(raiz, p, natureza=None):
    """Busca unificada (spec grafo-conhecimento/busca): envelope {resultados, termosAusentes, parcial, total}."""
    grafo = armazenamento.carregar(raiz)
    docs = canvas.todos(raiz)
    por = _lista(p.get("por"))
    resultado = busca.buscar_tudo(
        grafo, p.get("consulta") or "", canvases=[busca.textos_canvas(d) for d in docs], sinonimos=_sinonimos(raiz),
        por=por, autores_canvas={d["id"]: busca.autores(d) for d in docs} if por else None,
        limite=p.get("limite") or 20, natureza=natureza or _lista(p.get("natureza")), tipos=_lista(p.get("tipo")),
        tags=_com_tarefa(_lista(p.get("tag")), p.get("tarefa")), repos=_lista(p.get("repo")),
        status=_lista(p.get("status")), dominios=_lista(p.get("dominio")),
        incluir_obsoletos=bool(p.get("incluir_obsoletos")), modo=p.get("modo"))
    from . import uso

    ids = [x["id"] for x in resultado["resultados"]]
    uso.registrar(raiz, "devolvido", ids)
    termos = resultado.get("termosAusentes") or []
    if not resultado["resultados"] and not termos:
        from .busca import normalizar

        termos = [normalizar(t) for t in (p.get("consulta") or "").split() if normalizar(t)]
    uso.registrar_lacunas(raiz, termos)
    if p.get("reforco_uso"):
        schema = _schema_ou_none(raiz) or {}
        fator = (schema.get("busca") or {}).get("reforcoUso", 0)
        if fator:
            dados = uso.carregar(raiz)
            desde = (ciclo.agora_dt().date() - timedelta(days=29)).isoformat()
            contagens = {}
            for dia, itens in dados.get("dias", {}).items():
                if dia >= desde:
                    for item_id, contadores in itens.items():
                        contagens[item_id] = contagens.get(item_id, 0) + sum(contadores.get(k, 0) for k in ("lido", "devolvido", "usado"))
            for item in resultado["resultados"]:
                item["pontuacao"] = round(item["pontuacao"] + fator * math.log1p(contagens.get(item["id"], 0)), 6)
            resultado["resultados"].sort(key=lambda x: (-x["pontuacao"], x["id"]))
    return resultado


def _ids_resposta(valor):
    if isinstance(valor, dict):
        ids = {valor["id"]} if isinstance(valor.get("id"), str) else set()
        for chave, item in valor.items():
            if chave != "id":
                ids.update(_ids_resposta(item))
        return ids
    if isinstance(valor, list):
        return set().union(*(_ids_resposta(item) for item in valor)) if valor else set()
    return set()


def _tipos_e_freq(raiz, grafo):
    """Vocabulário de relações do schema (None se ilegível) e contexto de sugestão do grafo, para anotar `tipoSugerido`."""
    try:
        tipos = armazenamento.carregar_schema(raiz).get("tiposRelacao")
    except (OSError, ValueError):
        tipos = None
    return tipos, relacoes.contexto(grafo)


def mostrar(raiz, p):
    grafo = armazenamento.carregar(raiz)
    natureza, item = modelo.obter_item(grafo, p["id"])
    agora = ciclo.agora_dt()
    dados = dict(item, natureza=natureza, statusEfetivo=ciclo.status_efetivo(item, agora), vencido=ciclo.esta_vencido(item, agora))
    if natureza == "no":
        tipos, ctx = _tipos_e_freq(raiz, grafo)
        sugerido = dominios.sugerir(grafo, item, _schema_ou_none(raiz) or {})
        if sugerido:  # calculado na leitura, nunca gravado
            dados["dominioSugerido"] = sugerido
        dados["relacoes"] = [
            {"id": a["id"], "tipo": a["tipo"], "direcao": "saida" if a["origem"] == item["id"] else "entrada",
             "outro": a["destino"] if a["origem"] == item["id"] else a["origem"],
             "descricao": a["descricao"], "proximidade": a["proximidade"], "status": ciclo.status_efetivo(a, agora),
             **relacoes.anotar(grafo, a, tipos, ctx)}
            for a in grafo["arestas"] if item["id"] in (a["origem"], a["destino"])
        ]
        dados["canvases"] = canvas.canvases_do_no(raiz, item["id"])
        if normas := normas_servico.especificacoes_do_no(raiz, item["id"]):  # requisitos vigentes que citam o nó
            dados["especificacoes"] = normas
        dados.update(tarefas.redirecionamento(grafo, item))  # absorvido → síntese; síntese → absorveu
        # calculado na leitura, nunca gravado: o agente que lê corrige na hora (funde ou declara distinto)
        if item["ciclo"]["status"] != "obsoleto":
            parecidos = similaridade.candidatos(grafo, item, similaridade.LIMIAR_LEITURA)
            if parecidos:
                dados["possiveisDuplicatas"] = parecidos
        sugeridos = apelidos.sugeridos(item.get("titulo", ""), existentes=item.get("apelidos") or [],
                                       sinonimos=_sinonimos(raiz))
        if sugeridos:
            dados["apelidosSugeridos"] = sugeridos
    from . import uso

    uso.registrar(raiz, "lido", [item["id"]], p.get("sessao"))
    return item, natureza, dados


def vizinhos(raiz, p):
    grafo = armazenamento.carregar(raiz)
    resultado = busca.vizinhos(grafo, p["id"], profundidade=p.get("profundidade") or 1,
                          relacoes=_lista(p.get("relacao")), proximidade_min=p.get("proximidade_min") or 0.0,
                          incluir_obsoletos=bool(p.get("incluir_obsoletos")), tipos_validos=_tipos_e_freq(raiz, grafo)[0])
    from . import uso

    uso.registrar(raiz, "devolvido", _ids_resposta(resultado))
    return resultado


def contexto(raiz, p):
    """Briefing de contexto da tarefa (spec grafo-conhecimento/contexto-agente): leitura pura, nada é gravado."""
    grafo = armazenamento.carregar(raiz)
    resultado = mod_contexto.montar(
        grafo, canvases=textos_canvases(raiz), sinonimos=_sinonimos(raiz), consulta=p.get("consulta"),
        arquivos=_lista(p.get("arquivo") or p.get("arquivos")), tarefa=p.get("tarefa"), orcamento=p.get("orcamento"),
        tipos_validos=_tipos_e_freq(raiz, grafo)[0], raiz=raiz)
    from . import uso

    uso.registrar(raiz, "devolvido", _ids_resposta(resultado))
    return resultado


def consultar_sobre_arquivo(raiz, p):
    return sobre_arquivo.consultar(raiz, p["caminho"], p.get("linhas"))


def pendentes(raiz, p):
    limite = p.get("limite")
    itens = busca.pendentes(armazenamento.carregar(raiz), janela_dias=p.get("janela_dias") or 0, tipos=_lista(p.get("tipo")),
                           tags=_com_tarefa(_lista(p.get("tag")), p.get("tarefa")), repos=_lista(p.get("repo")),
                           dominios=_lista(p.get("dominio")), limite=None, por=_lista(p.get("por")))
    from . import uso

    contagens = _contagens_uso(raiz, 30)
    itens.sort(key=lambda x: (x["status"] != "suspeito", -x["atrasoDias"], x["nivel"],
                              -contagens.get(x["id"], 0), x["id"]))
    for item in itens:
        item["usos30d"] = contagens.get(item["id"], 0)
    return itens[:limite] if limite else itens


def _contagens_uso(raiz, dias):
    from . import uso

    minimo = (ciclo.agora_dt().date() - timedelta(days=dias - 1)).isoformat()
    saida = {}
    for data, itens in uso.carregar(raiz).get("dias", {}).items():
        if data >= minimo:
            for identificador, contadores in itens.items():
                saida[identificador] = saida.get(identificador, 0) + sum(
                    contadores.get(k, 0) for k in ("devolvido", "lido", "usado"))
    return saida


def _leituras_uso(raiz, dias):
    from . import uso

    minimo = (ciclo.agora_dt().date() - timedelta(days=dias - 1)).isoformat()
    saida = {}
    for data, itens in uso.carregar(raiz).get("dias", {}).items():
        if data >= minimo:
            for identificador, contadores in itens.items():
                saida[identificador] = saida.get(identificador, 0) + contadores.get("lido", 0)
    return saida


def saude(raiz, p=None):
    from . import extracao

    schema = _schema_ou_none(raiz)
    dados = busca.saude(armazenamento.carregar(raiz), schema=schema)
    dados["extracao"] = extracao.situacao(raiz, schema) if schema is not None else extracao.situacao(raiz)
    dados["nadaARegistrar"] = _nada_a_registrar_por_agente(raiz)
    from . import uso

    telemetria = uso.carregar(raiz)
    agora = ciclo.agora_dt().date()
    usados30 = _contagens_uso(raiz, 30)
    lidos90 = _leituras_uso(raiz, 90)
    arestas = {}
    for aresta in armazenamento.carregar(raiz)["arestas"]:
        for identificador in (aresta["origem"], aresta["destino"]):
            arestas[identificador] = arestas.get(identificador, 0) + 1
    nao_obsoletos = [i for i in armazenamento.carregar(raiz)["nos"]
                     if ciclo.status_efetivo(i, ciclo.agora_dt()) != "obsoleto"]
    dados.update({
        "maisUsados": [{"id": i, "usos30d": n} for i, n in sorted(usados30.items(), key=lambda x: (-x[1], x[0]))[:10]],
        "nuncaConsultados": sorted(i["id"] for i in nao_obsoletos if not lidos90.get(i["id"])),
        "candidatosObsolescencia": sorted(
            i["id"] for i in nao_obsoletos
            if ciclo.status_efetivo(i, ciclo.agora_dt()) == "vencido"
            and (agora - ciclo.parse_data(i["ciclo"]["proximaRevisao"]).date()).days > 90
            and not lidos90.get(i["id"]) and arestas.get(i["id"], 0) <= 1),
        "lacunasFrequentes": [
            {"termo": termo, "buscas": quantidade} for termo, quantidade in sorted(
                ((termo, sum(v.get(termo, 0) for d, v in telemetria.get("lacunas", {}).items()
                             if d >= (agora - timedelta(days=89)).isoformat()))
                 for termo in {t for v in telemetria.get("lacunas", {}).values() for t in v}),
                key=lambda x: (-x[1], x[0]))[:10]],
    })
    return dados


def util(raiz, p):
    p = autoria.resolver(p)
    grafo = armazenamento.carregar(raiz)
    modelo.obter_item(grafo, p["id"])
    from . import uso

    return uso.avaliar(raiz, p)


def _nada_a_registrar_por_agente(raiz):
    """Declarações de sessão sem conhecimento novo, por agente (spec protocolo-agentes)."""
    caminho = armazenamento.dir_conhecimento(raiz) / "sessoes.jsonl"
    por_agente = {}
    if caminho.is_file():
        for linha in caminho.read_text(encoding="utf-8").splitlines():
            try:
                e = json.loads(linha)
            except ValueError:
                continue
            if e.get("autor"):
                por_agente[e["autor"]] = por_agente.get(e["autor"], 0) + 1
    return dict(sorted(por_agente.items()))


def _schema_ou_none(raiz):
    try:
        return armazenamento.carregar_schema(raiz)
    except (OSError, ValueError):
        return None


def manutencao(raiz, schema, p=None):
    """Manutenção mecânica (não exige autor). Padrão: completa a autoria, persiste vencidos, verifica fontes e valida.
    Com `inferir_dominios`, só aplica a inferência de domínio aos nós sem domínio (spec modelo, "inferência em lote") e
    devolve {classificados, semClassificacao}; o resto do grafo não muda. Com `duplicatas`, lista também os pares
    prováveis de quase duplicatas. Com `sinonimos`, só propõe grupos minerados (leitura, nada é gravado nem aplicado).
    Com `inferir_fases`, infere a fase das Changes pela motivação (simulação, salvo `aplicar`)."""
    p = p or {}
    agora = ciclo.agora_dt()
    if p.get("sinonimos"):
        return {"sinonimosSugeridos": _minerar_sinonimos(raiz, schema)}
    if p.get("inferir_fases"):
        from .normas import fases
        return fases.inferir(raiz, aplicar=p.get("aplicar") is True,
                             por=autoria.autor(p.get("por")) or "kg-manutencao", sessao=autoria.sessao_atual())
    if p.get("inferir_dominios"):
        with armazenamento.transacao(raiz, ciclo.formatar(agora), diario={"operacao": "manutencao"}) as grafo:
            return dominios.inferir_lote(grafo, schema, autoria.autor(p.get("por")) or "kg-manutencao",
                                         autoria.sessao_atual(), agora)
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario={"operacao": "manutencao"}) as grafo:
        origem = modelo.completar_origem(grafo)
        registradas = tarefas.registrar_existentes(grafo, canvas.todos(raiz))
        vencidos = busca.persistir_vencidos(grafo, agora)
        rel = busca.verificar_fontes(grafo, raiz, agora, schema)
        erros, avisos = modelo.validar_grafo(grafo, schema)
    dados = {"vencidosMarcados": vencidos, "fontes": rel, "propagadas": rel["propagadas"], "erros": erros, "avisos": avisos,
             "origemCompletada": origem, "tarefasRegistradas": registradas,
             "pendentes": len(busca.pendentes(armazenamento.carregar(raiz), agora))}
    if p.get("duplicatas"):
        dados["duplicatas"] = duplicatas(raiz, p)
    return dados


def sessao(raiz, p):
    """Auditoria: o que a sessão `id` criou, atualizou ou revalidou (sem `id`: a sessão deste processo)."""
    sid = (p.get("id") or "").strip() or autoria.sessao_atual()
    return busca.atividade_sessao(armazenamento.carregar(raiz), canvas.todos(raiz), sid)


# ------------------------------------------------------------------ grafo: escrita

@_confirmavel
def adicionar_no(raiz, schema, p):
    p = autoria.resolver(p)
    # repassa o dicionário inteiro ao modelo, como a CLI sempre fez (campos extras também passam pela varredura de segredos)
    dados = {k: v for k, v in p.items() if k not in ("por", "sessao", "tarefa", "segredo_confirmado")}
    dados["tags"] = _com_tarefa(_lista(p.get("tags")) or [], p.get("tarefa"))
    dados["fontes"] = _fontes(p.get("fontes"))
    if p.get("distinto_de") is not None:
        dados["distinto_de"] = _lista(p["distinto_de"]) or []
    agora = ciclo.agora_dt()
    relatorio = {}  # dominioInferido / dominioSugerido: só na resposta (o domínio inferido fica no nó, com dominioOrigem)
    parecidos = []
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario=_ctx(p, "criar", alvo=dados.get("id"))) as grafo:
        no = modelo.adicionar_no(grafo, dados, schema, raiz, agora, por=p["por"], sessao=p["sessao"],
                                 relatorio=relatorio, candidatos=parecidos)
        avisos = tarefas.registrar_gravacao(grafo, no["tags"], agora, p["por"], p["sessao"])
    # semelhança moderada: o nó foi criado; aviso, candidatos e sugestões só na resposta
    avisos = list(avisos) + ([modelo.aviso_duplicatas(parecidos)] if parecidos else [])
    resposta = dict(_com_avisos(raiz, no, avisos), **relatorio, **({"possiveisDuplicatas": parecidos} if parecidos else {}))
    sugeridos = apelidos.sugeridos(no.get("titulo", ""), existentes=no.get("apelidos") or [], sinonimos=_sinonimos(raiz))
    if sugeridos:
        resposta["apelidosSugeridos"] = sugeridos
    return resposta


@_confirmavel
def atualizar_no(raiz, schema, p):
    p = autoria.resolver(p)
    dados = {k: v for k, v in p.items()
             if k not in ("id", "por", "sessao", "nota", "sem_dominio", "tarefa", "segredo_confirmado", "distinto_de")
             and v is not None}
    distintos = _lista(p.get("distinto_de")) or []
    if p.get("sem_dominio"):
        if p.get("dominio"):
            raise ErroKG("use --dominio ou --sem-dominio, não os dois")
        dados["remover_dominio"] = True
    if p.get("remover_fontes"):
        dados["remover_fontes"] = _fontes(p["remover_fontes"])
    if p.get("tags") or p.get("tarefa"):
        dados["tags"] = _com_tarefa(_lista(p.get("tags")) or [], p.get("tarefa"))
    if p.get("remover_tags"):
        dados["remover_tags"] = _lista(p["remover_tags"])
    dados["fontes"] = _fontes(p.get("fontes"))
    agora = ciclo.agora_dt()
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario=_ctx(p, "atualizar", alvo=p["id"])) as grafo:
        if distintos:  # antes da atualização: falha (nó inexistente, sem nota) sem alterar nada
            distinguidos = modelo.declarar_distintos(grafo, p["id"], distintos, schema, agora, p["por"], p.get("nota"),
                                                     p["sessao"])
        no, mudou, propagadas = modelo.atualizar_no(grafo, p["id"], dados, schema, raiz, agora, p["por"], p.get("nota"),
                                                    sessao=p["sessao"])
        # só as tarefas citadas nesta gravação (tags/tarefa) abrem registro ou geram aviso de tarefa encerrada
        avisos = tarefas.registrar_gravacao(grafo, dados.get("tags"), agora, p["por"], p["sessao"])
        mudou = mudou or bool(distintos and distinguidos)
    if propagadas:  # só na resposta (cópia), nunca gravado no nó
        no = dict(no, suspeitasPropagadas=propagadas)
    sugeridos = apelidos.sugeridos(no.get("titulo", ""), existentes=no.get("apelidos") or [], sinonimos=_sinonimos(raiz))
    if sugeridos:  # só na resposta (cópia), nunca gravado
        no = dict(no, apelidosSugeridos=sugeridos)
    if mudou:
        return _com_avisos(raiz, no, avisos), mudou
    return (dict(no, avisos=avisos) if avisos else no), mudou


@_confirmavel
def ligar(raiz, schema, p):
    p = autoria.resolver(p)
    agora = ciclo.agora_dt()
    relatorio = {}
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario=_ctx(p, "ligar")) as grafo:
        aresta, mudou = modelo.ligar(grafo, p["origem"], p["tipo"], p["destino"], p.get("descricao"), schema, raiz,
                                     p.get("proximidade"), _fontes(p.get("fontes")), agora, p["por"], p.get("nota"),
                                     sessao=p["sessao"], relatorio=relatorio)
        # sugestão de tipo: só acompanha a resposta (cópia), nunca é gravada nem muda o tipo pedido
        sugestoes, aviso = modelo.sugestoes_aresta(grafo, aresta, schema)
    resposta = dict(aresta, sugestoesTipo=sugestoes)
    if aviso:
        resposta["aviso"] = aviso
    if relatorio.get("dominiosInferidos"):  # só na resposta: a inferência fica gravada nos nós, com dominioOrigem
        resposta["dominioInferido"] = relatorio["dominiosInferidos"][0]
        if len(relatorio["dominiosInferidos"]) > 1:
            resposta["dominiosInferidos"] = relatorio["dominiosInferidos"]
    from . import uso

    uso.usados(raiz, [p["origem"], p["destino"]], p["sessao"])
    return (_com_avisos(raiz, resposta) if mudou else resposta), mudou


def retipar(raiz, schema, p):
    p = autoria.resolver(p)
    agora = ciclo.agora_dt()
    ctx = _ctx(p, "atualizar")
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario=ctx) as grafo:
        nova = modelo.retipar(grafo, p["id"], p["tipo"], schema, agora, p["por"], p.get("nota"), sessao=p["sessao"])
        ctx["substituicoes"] = {p["id"]: nova["id"]}
        return nova


def revalidar(raiz, schema, p):
    p = autoria.resolver(p)
    agora = ciclo.agora_dt()
    ctx = _ctx(p, "revalidar", alvo=p["id"], resultado=p["resultado"])
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario=ctx) as grafo:
        item, propagadas, avisos, suspeitas = modelo.revalidar_item(grafo, p["id"], p["resultado"], schema, raiz, agora,
                                                                    p["por"], p.get("nota"), sessao=p["sessao"])
    from . import uso

    uso.usados(raiz, [p["id"]], p["sessao"])
    return {"item": item, "arestasObsoletas": propagadas, "suspeitasPropagadas": suspeitas["propagadas"],
            "suspeitasRetiradas": suspeitas["retiradas"],
            "avisos": avisos + fontes.avisos_nao_commitado(item.get("fontes"), raiz)}


def fundir(raiz, schema, p):
    """Funde `absorver` em `manter` numa única transação (spec grafo-conhecimento/modelo, "Fusão de nós")."""
    p = autoria.resolver(p)
    agora = ciclo.agora_dt()
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario=_ctx(p, "fundir", alvo=p["absorver"])) as grafo:
        return modelo.fundir(grafo, p["manter"], p["absorver"], schema, agora, p["por"], p.get("nota"), sessao=p["sessao"])


def duplicatas(raiz, p=None):
    """Pares prováveis de duplicatas em todo o grafo, do mais similar ao menos (somente leitura)."""
    p = p or {}
    limiar = p.get("limiar")
    limiar = similaridade.LIMIAR_LEITURA if limiar is None else float(limiar)
    if not 0 < limiar <= 1:
        raise ErroKG("limiar deve estar entre 0 (exclusive) e 1")
    return similaridade.pares(armazenamento.carregar(raiz), limiar)


def extrair(raiz, schema, p):
    """Extração estrutural (spec grafo-conhecimento/extracao-estrutural): endpoints, tabelas e eventos do código."""
    from . import extracao

    # escrita de agente: autor obrigatório (como adicionar-no); a simulação não grava e não exige
    if p.get("simular"):
        p = dict(p, por=autoria.autor(p.get("por")), sessao=(p.get("sessao") or "").strip() or autoria.sessao_atual())
    else:
        p = autoria.resolver(p)
    return extracao.executar(raiz, schema, repos=_lista(p.get("repo")), simular=bool(p.get("simular")),
                             agora=ciclo.agora_dt(), por=p["por"], sessao=p["sessao"])


def _minerar_sinonimos(raiz, schema):
    """Grupos propostos (sem aplicar): pares PT↔EN do léxico que aparecem como título/apelido em ao menos 3 nós."""
    import re

    grafo = armazenamento.carregar(raiz)
    ja_tem = {apelidos._norm(t) for g in schema.get("sinonimos") or [] for t in g}
    saida = []
    for pt, en in sorted(apelidos.PARES.items()):
        if apelidos._norm(pt) in ja_tem or apelidos._norm(en) in ja_tem:
            continue
        ids = []
        for no in grafo["nos"]:
            texto = apelidos._norm(" ".join([no.get("titulo") or "", *(no.get("apelidos") or [])]))
            if apelidos._contem(texto, apelidos._norm(pt)) and apelidos._contem(texto, apelidos._norm(en)):
                ids.append(no["id"])
        if len(ids) >= 3:
            saida.append({"grupo": [pt, en], "nos": ids})
    return saida


def sinonimos(raiz, schema, p):
    """Lista, adiciona ou remove grupos de 'sinonimos' do schema.json dos dados (spec "Sinônimos do projeto").

    Grupos têm de 2 a 12 termos de uma palavra e nenhum termo pode estar em dois grupos; inválido falha sem alterar
    o arquivo (a escrita é atômica, com trava própria).
    """
    acao = (p.get("acao") or "listar").strip()
    atual = list(schema.get("sinonimos") or [])
    if acao == "listar":
        return {"sinonimos": atual}
    if acao not in ("adicionar", "remover"):
        raise ErroKG(f"ação inválida: {acao!r} (use listar, adicionar ou remover)")
    termos = _lista(p.get("grupo")) or []
    if not termos:
        raise ErroKG("informe os termos do grupo (2 a 12, uma palavra cada)")
    norm = lambda t: apelidos._norm(t)
    if acao == "adicionar":
        for t in termos:
            dono = next((g for g in atual if norm(t) in {norm(x) for x in g}), None)
            if dono:
                raise ErroKG(f"termo {t!r} já está no grupo [{', '.join(dono)}]")
        grupos = atual + [termos]
        feitos = None
    else:
        dono = next((g for g in atual if any(norm(t) in {norm(x) for x in g} for t in termos)), None)
        if dono is None:
            raise ErroKG(f"nenhum grupo contém {', '.join(termos)}")
        grupos = [g for g in atual if g != dono]
        feitos = dono
    erros = modelo.erros_sinonimos({"sinonimos": grupos})
    if erros:
        raise ErroKG("; ".join(erros))
    armazenamento.trocar_sinonimos(raiz, grupos)
    return {"sinonimos": grupos, **({"removido": feitos} if feitos else {})}


def medir(raiz, schema, p):
    """Registra uma medição num nó (spec grafo-conhecimento/medicoes): idempotente, sem revalidar o nó."""
    from . import medicoes

    p = autoria.resolver(p)
    dados = {k: v for k, v in p.items() if k not in ("por", "sessao", "segredo_confirmado")}
    return medicoes.registrar(raiz, dados, p["por"], p["sessao"])


def metricas(raiz, schema, p):
    """Lista ou acrescenta métricas ao catálogo do schema.json dos dados (spec "Catálogo de métricas")."""
    from . import medicoes

    acao = (p.get("acao") or "listar").strip()
    atual = list(schema.get("metricas") or [])
    if acao == "listar":
        return {"metricas": atual}
    if acao != "adicionar":
        raise ErroKG(f"ação inválida: {acao!r} (use listar ou adicionar)")
    nova = {"id": p.get("id"), "nome": p.get("nome"), "unidade": p.get("unidade"), "sentido": p.get("sentido")}
    if any(m.get("id") == nova["id"] for m in atual):
        raise ErroKG(f"métrica já declarada: {nova['id']!r} (nome: {next(m['nome'] for m in atual if m['id'] == nova['id'])!r})")
    proposto = atual + [nova]
    erros = medicoes.erros_catalogo({"metricas": proposto})
    if erros:
        raise ErroKG("; ".join(erros))
    armazenamento.trocar_chave(raiz, "metricas", proposto)
    return {"metricas": proposto}


def consultar_medicoes(raiz, schema, p):
    """Consulta séries de medições de todo o grafo (spec "Consulta de séries"); só leitura."""
    from . import medicoes

    return medicoes.consultar(armazenamento.carregar(raiz), schema,
                              {k: v for k, v in p.items() if k not in ("por", "sessao")})


def registrar(raiz, schema, p):
    """Lote atômico de escritas (spec grafo-conhecimento/modelo): valida tudo e grava tudo ou nada."""
    from . import lote

    if p.get("simular"):
        p = dict(p, por=autoria.autor(p.get("por")), sessao=(p.get("sessao") or "").strip() or autoria.sessao_atual())
    else:
        p = autoria.resolver(p)
    resultado = lote.aplicar(raiz, schema, {k: v for k, v in p.items() if k not in ("por", "sessao")},
                             por=p["por"], sessao=p["sessao"], agora=ciclo.agora_dt())
    from . import uso

    ids = set()
    if not p.get("simular"):
        for op in p.get("operacoes", []):
            if op.get("op") == "ligar":
                ids.update((op.get("origem"), op.get("destino")))
            elif op.get("op") == "revalidar":
                ids.add(op.get("id"))
        uso.usados(raiz, ids, p["sessao"])
    return resultado


# ------------------------------------------------------------------ tarefas

def tarefa_dossie(raiz, p):
    """Material para consolidar a tarefa (spec grafo-conhecimento/consolidacao, "Dossiê da tarefa"); só leitura."""
    return tarefas.dossie(armazenamento.carregar(raiz), canvas.todos(raiz), p.get("tarefa") or p.get("id"))


def _specs_vigentes(raiz):
    return relatorio_tarefa.specs_do_dir(armazenamento.dir_conhecimento(raiz))


def tarefa_relatorio(raiz, p):
    dados = relatorio_tarefa.montar(armazenamento.carregar(raiz), canvas.todos(raiz), p["tarefa"],
                                    specs=_specs_vigentes(raiz))
    return {"dados": dados, "markdown": relatorio_tarefa.markdown(
        dados, armazenamento.nome_projeto(raiz), p.get("base_url"))}


@_confirmavel
def tarefa_encerrar(raiz, schema, p):
    """Encerra a tarefa numa única transação: cria as sínteses, absorve os nós pedidos e registra o encerramento.
    `simular`: devolve o relatório sem gravar (não exige autor)."""
    if p.get("simular"):
        p = dict(p, por=autoria.autor(p.get("por")), sessao=(p.get("sessao") or "").strip() or autoria.sessao_atual())
    else:
        p = autoria.resolver(p)
    sinteses = p.get("sinteses")
    if isinstance(sinteses, list):
        sinteses = [dict(s, fontes=_fontes(s.get("fontes"))) if isinstance(s, dict) else s for s in sinteses]
    agora = ciclo.agora_dt()
    args = dict(sinteses=sinteses, absorver=p.get("absorver"), agora=agora, por=p["por"], sessao=p["sessao"],
                nota=p.get("nota"), canvases=canvas.todos(raiz))
    tarefa = p.get("tarefa") or p.get("id")
    if p.get("simular"):
        r = tarefas.encerrar(armazenamento.carregar(raiz), schema, raiz, tarefa, **args)
    else:
        with armazenamento.transacao(raiz, ciclo.formatar(agora)) as grafo:
            r = tarefas.encerrar(grafo, schema, raiz, tarefa, **args)
    r["simulado"] = bool(p.get("simular"))
    return r


def _remover(valor):
    if not isinstance(valor, dict):
        return valor
    return {k: _lista(v) if isinstance(v, (str, list, tuple)) else v for k, v in valor.items()}


@_confirmavel
def tarefa_vincular(raiz, schema, p):
    """Vincula/desvincula N nós, N canvases e N specs a uma tarefa. Valida tudo antes de gravar (todos os erros de uma
    vez); depois grava os canvases (cada um com sua revisão) e, numa transação do grafo, os nós e as specs do registro.
    `simular`: devolve o plano sem gravar."""
    if p.get("simular"):
        p = dict(p, por=autoria.autor(p.get("por")), sessao=(p.get("sessao") or "").strip() or autoria.sessao_atual())
    else:
        p = autoria.resolver(p)
    tarefa = p.get("tarefa") or p.get("id")
    docs = canvas.todos(raiz)
    specs = _specs_vigentes(raiz)
    plano = tarefas.planejar_vinculo(armazenamento.carregar(raiz), tarefa, nos=_lista(p.get("nos")),
                                     canvases=_lista(p.get("canvases")), specs=_lista(p.get("specs")),
                                     remover=_remover(p.get("remover")), docs=docs, capacidades=set(specs))
    tag = plano["tag"]
    por_id = {d["id"]: d for d in docs}
    canv_add = [c for c in plano["canvases"] if tag not in (por_id[c].get("tags") or [])]
    canv_rem = [c for c in plano["removerCanvases"] if tag in (por_id[c].get("tags") or [])]
    if p.get("simular"):
        return {"tarefa": plano["tarefa"], "simulado": True, "plano": {k: v for k, v in plano.items() if k != "tag"},
                "canvases": {"vincular": canv_add, "desvincular": canv_rem}}
    agora = ciclo.agora_dt()
    for cid, vincular in [*((c, True) for c in canv_add), *((c, False) for c in canv_rem)]:
        doc = canvas.ler(raiz, cid)
        atuais = list(doc.get("tags") or [])
        novas = [*atuais, tag] if vincular else [t for t in atuais if t != tag]
        canvas.atualizar(raiz, schema, cid, {"tags": novas}, doc["revisao"], agora=agora, por=p["por"],
                         nota=p.get("nota") or f"vínculo com a tarefa {plano['tarefa']}", sessao=p["sessao"])
    with armazenamento.transacao(raiz, ciclo.formatar(agora),
                                 diario=_ctx(dict(p, tarefa=plano["tarefa"]), "atualizar", alvo=plano["tarefa"])) as grafo:
        r = tarefas.aplicar_vinculo_grafo(grafo, plano, agora, p["por"], p["sessao"])
    r["canvases"] = {"vinculados": canv_add, "desvinculados": canv_rem}
    r["simulado"] = False
    return r


def _avisos_tarefa_canvas(raiz, tags, avisar, p):
    """Gravação de canvas com tag de tarefa: registra a tarefa (transação própria do grafo, depois do canvas gravado) e
    devolve, no formato de aviso de canvas, o aviso de tarefa encerrada."""
    if not tarefas.tags_de_tarefa(tags):
        return []
    agora = ciclo.agora_dt()
    with armazenamento.transacao(raiz, ciclo.formatar(agora)) as grafo:
        textos = tarefas.registrar_gravacao(grafo, tags, agora, p["por"], p["sessao"], avisar=avisar)
    return [{"caminho": "tags", "mensagem": t, "dica": "Use uma tarefa nova se o trabalho é uma continuação"} for t in textos]


# ------------------------------------------------------------------ canvases

@_confirmavel
def canvas_criar(raiz, schema, p):
    p = autoria.resolver(p)
    doc, avisos = canvas.criar(raiz, schema, p["documento"], cid=p.get("id"), fontes_extra=p.get("fontes"),
                               nos_extra=_lista(p.get("nos")), agora=ciclo.agora_dt(), por=p["por"], nota=p.get("nota"),
                               sessao=p["sessao"], tarefa=p.get("tarefa"))
    avisos = avisos + _avisos_tarefa_canvas(raiz, doc.get("tags"), None, p)
    from . import uso

    uso.usados(raiz, doc.get("nos") or [], p["sessao"])
    return {"canvas": doc, "avisos": avisos}


@_confirmavel
def canvas_atualizar(raiz, schema, p):
    p = autoria.resolver(p)
    try:  # tags que o patch acrescenta: só elas geram aviso de tarefa encerrada
        antes = set(canvas.ler(raiz, p["id"]).get("tags") or [])
    except ErroKG:
        antes = set()
    doc, avisos, mudou = canvas.atualizar(raiz, schema, p["id"], p.get("patch") or {}, p.get("revisao"), agora=ciclo.agora_dt(),
                                          por=p["por"], nota=p.get("nota"), revisar=bool(p.get("revisar")),
                                          sessao=p["sessao"], tarefa=p.get("tarefa"))
    avisos = avisos + _avisos_tarefa_canvas(raiz, doc.get("tags"), [t for t in doc.get("tags") or [] if t not in antes], p)
    from . import uso

    uso.usados(raiz, doc.get("nos") or [], p["sessao"])
    return {"canvas": doc, "avisos": avisos, "mudou": mudou}


def canvas_obter(raiz, p):
    """O canvas gravado mais `apoioSuspeito` (nós citados sob suspeita), calculado na leitura e nunca gravado.

    Com `secao` (um id ou vários), devolve só as seções pedidas, na ordem do documento (spec "leitura por seção")."""
    doc = canvas.ler(raiz, p["id"])
    from . import uso

    uso.registrar(raiz, "lido", [p["id"]], p.get("sessao"))
    doc = dict(doc, apoioSuspeito=canvas.apoio_suspeito(doc, canvas.nos_do_grafo(raiz)))
    pedidas = p.get("secao")
    if not pedidas:
        return doc
    ids = [pedidas] if isinstance(pedidas, str) else list(pedidas)
    existentes = [s["id"] for s in doc.get("secoes", []) if isinstance(s, dict) and "id" in s]
    faltando = [s for s in ids if s not in existentes]
    if faltando:
        raise ErroKG(f"seção inexistente: {', '.join(faltando)} (seções do canvas: {', '.join(existentes) or 'nenhuma'})")
    por_id = {s["id"]: s for s in doc.get("secoes", []) if isinstance(s, dict)}
    ordem = {sid: i for i, sid in enumerate(existentes)}
    saida = {k: doc[k] for k in ("id", "titulo", "revisao", "estado", "fontes", "nos") if k in doc}
    if doc.get("apoioSuspeito"):
        saida["apoioSuspeito"] = doc["apoioSuspeito"]
    saida["secoes"] = sorted((por_id[s] for s in dict.fromkeys(ids)), key=lambda s: ordem[s["id"]])
    return saida


def canvas_listar(raiz, p):
    return canvas.listar(raiz, no=p.get("no"), tags=_lista(p.get("tag")))


def canvas_buscar(raiz, p):
    """Mesmo motor com natureza=canvas; lista de resumos com pontuacao, trecho e secoesCasadas."""
    r = buscar(raiz, {"consulta": p.get("consulta") or "", "limite": p.get("limite") or 20,
                      "reforco_uso": True}, natureza=["canvas"])
    docs = canvas.todos(raiz)
    por_id = {d["id"]: d for d in docs}
    nos = canvas.nos_do_grafo(raiz)
    saida = []
    for x in r["resultados"]:
        item = canvas.resumo(por_id[x["id"]], docs, nos)
        item.update({"pontuacao": x["pontuacao"], "trecho": x["trecho"], "secoesCasadas": x["secoes"]})
        saida.append(item)
    return saida


def canvas_remover(raiz, p):
    doc = canvas.remover(raiz, p["id"], p.get("revisao"), por=autoria.exigir(p.get("por")),
                         sessao=(p.get("sessao") or "").strip() or None, tarefa=p.get("tarefa"))
    return {"removido": doc["id"], "revisao": doc["revisao"]}


def canvas_validar(raiz, schema, p):
    """Valida sem gravar. `estrito`: avisos editoriais viram erro; `id`: id do canvas (links para ele mesmo)."""
    return {"valido": True, "avisos": canvas.validar(raiz, schema, p["documento"], estrito=bool(p.get("estrito")),
                                                      cid=p.get("id"))}


def canvas_gerar(raiz, schema, p):
    """Blocos DSL prontos (nos, relacoes, dados, linha-tempo-tarefa, modelo); não grava nada."""
    from . import canvas_geradores
    return canvas_geradores.gerar(raiz, schema, p)


def canvas_deep(raiz, p):
    from . import canvas_deep as deep
    return deep.relatorio(raiz, p["id"])


FORMATOS_EXPORTACAO = ("md",)


def markdown_canvas(raiz, doc, secao=None, base=None):
    """Markdown de um canvas já lido (a rota do servidor e `canvas_exportar` usam esta função)."""
    from . import canvas_markdown
    return canvas_markdown.exportar(doc, secao=secao, base=base, grafo=armazenamento.carregar(raiz), agora=ciclo.agora_dt())


def canvas_exportar(raiz, p):
    """Canvas (ou uma seção) em Markdown, pronto para PR, ticket ou documento: {id, formato, secao, base, markdown}."""
    formato = p.get("formato") or "md"
    if formato not in FORMATOS_EXPORTACAO:
        raise ErroKG(f"formato de exportação desconhecido: {formato!r}; use: {', '.join(FORMATOS_EXPORTACAO)}")
    doc = canvas.ler(raiz, p["id"])
    texto = markdown_canvas(raiz, doc, p.get("secao") or None, p.get("base_url") or None)
    return {"id": doc["id"], "revisao": doc["revisao"], "formato": formato, "secao": p.get("secao") or None, "markdown": texto}


def canvas_verificar(raiz, p=None):
    return canvas.verificar(raiz, ciclo.agora_dt())


# ------------------------------------------------------------------ diário

def mudancas(raiz, p=None):
    """O que mudou no período (spec grafo-conhecimento/diario): {periodo, eventos, resumo}."""
    p = dict(p or {})
    if not p.get("desde"):
        p["desde"] = "7d"  # sem período, a última semana (o diário inteiro só com --desde de uma data antiga)
    return diario.consultar(armazenamento.dir_conhecimento(raiz), p)


def canvas_diff(raiz, p):
    """Diff estrutural entre duas revisões de um canvas (spec armazenamento, "Diff estrutural"); só leitura."""
    from . import canvas, canvas_diff as mod_diff

    cid = p["id"]
    atual = canvas.ler(raiz, cid)
    de_n = int(p.get("de") or (atual["revisao"] - 1))
    para_n = int(p.get("para") or atual["revisao"])
    if de_n > para_n:
        raise ErroKG("'de' deve ser uma revisão anterior ou igual a 'para'")
    de = atual if de_n == atual["revisao"] else canvas.ler_revisao(raiz, cid, de_n)
    para = atual if para_n == atual["revisao"] else canvas.ler_revisao(raiz, cid, para_n)
    return mod_diff.comparar(de, para)
