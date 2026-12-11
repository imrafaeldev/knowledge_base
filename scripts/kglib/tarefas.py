"""Ciclo de vida das tarefas e consolidação do que elas produziram (spec grafo-conhecimento/consolidacao).

Uma tarefa é a tag `tarefa-<id>` dos nós e canvases. O registro `tarefas` (chave de topo opcional do graph.json) guarda,
por id, o estado (`aberta` na primeira gravação com a tarefa; `encerrada` no encerramento), as datas e as sínteses.

O encerramento troca o andaime da tarefa (nós `pesquisa`/`conceito` que só se ligam dentro dela) por poucos nós de
síntese escritos pelo agente, numa única transação: os absorvidos continuam no arquivo como `obsoleto` com
`consolidadoEm: <síntese>`, suas arestas são redirecionadas para a síntese (cópias com o mesmo tipo, descrição, fontes e
ciclo; as originais ficam obsoletas) e as suspeitas que eles tinham propagado passam a citar a síntese.

Absorver não é fundir: vários nós viram um resumo, não "o mesmo nó com outro nome" (`fundidoEm`). Absorver também não é
invalidar: o conteúdo não mudou, então nada é propagado como suspeito.
"""

import copy

from . import ErroKG
from . import ciclo, fontes as mod_fontes, modelo
from .canvas_dsl import ErroDSL

PREFIXO = "tarefa-"
ESTADOS = ("aberta", "encerrada")
TIPOS_SINTESE = ("decisao", "fluxo", "conceito")
TIPOS_ABSORVIVEIS = ("pesquisa", "conceito")
GENERICA = "relacionado-a"  # relacoes.GENERICO: a única relação para fora que não impede a absorção
TAG_EXTRAIDO = "extraido"  # extracao.TAG: nós extraídos do código nunca entram na consolidação


def _erro(codigo, mensagem, caminho="", dica="", erros=None):
    return ErroDSL(codigo, mensagem, caminho, dica, erros)


# ------------------------------------------------------------------ identificação

def id_tarefa(tarefa):
    """(id, tag) da tarefa: 'IE-582', 'ie-582' e 'tarefa-ie-582' dão ('ie-582', 'tarefa-ie-582')."""
    tag = modelo.tag_tarefa(tarefa)
    if not tag:
        raise _erro("TAREFA_AUSENTE", "informe a tarefa", "tarefa",
                    "Use o id da tarefa (ex.: \"ie-582\"), o mesmo passado em 'tarefa' nas gravações")
    return tag[len(PREFIXO):], tag


def tags_de_tarefa(tags):
    """Tags `tarefa-<id>` de uma lista de tags (na ordem, sem repetir)."""
    if isinstance(tags, str):
        tags = [tags]
    saida = []
    for t in tags or []:
        t = modelo.slugificar(str(t))
        if t.startswith(PREFIXO) and len(t) > len(PREFIXO) and t not in saida:
            saida.append(t)
    return saida


def extraido(no):
    return TAG_EXTRAIDO in (no.get("tags") or [])


def consolidado(no):
    return bool(no.get("consolidadoEm"))


def registro(grafo):
    reg = grafo.get("tarefas")
    return reg if isinstance(reg, dict) else {}


def nos_da_tarefa(grafo, tag):
    """Ids dos nós com a tag da tarefa, sem os extraídos do código."""
    return {n["id"] for n in grafo["nos"] if tag in (n.get("tags") or []) and not extraido(n)}


# ------------------------------------------------------------------ registro

def _abrir(grafo, tid, em, por, sessao):
    entrada = {"estado": "aberta", "abertaEm": em, "abertaPor": por or modelo.AUTOR_DESCONHECIDO, "sinteses": []}
    if sessao:
        entrada["sessao"] = sessao
    grafo.setdefault("tarefas", {})[tid] = entrada
    return entrada


def aviso_encerrada(tid, entrada):
    return (f"a tarefa {tid} está encerrada (desde {entrada.get('encerradaEm')}); a gravação foi aceita, mas se o trabalho "
            f"é uma continuação, use uma tarefa nova (ex.: '{tid}-2') em vez de reabrir a encerrada")


def registrar_gravacao(grafo, tags, agora=None, por=None, sessao=None, avisar=None):
    """Gravação de nó ou canvas com estas tags: registra como `aberta` cada tarefa ainda sem registro e devolve um aviso
    para cada tarefa já `encerrada` em `avisar` (padrão: todas as tags de tarefa da gravação)."""
    agora = agora or ciclo.agora_dt()
    avisar = None if avisar is None else set(tags_de_tarefa(avisar))
    avisos = []
    for tag in tags_de_tarefa(tags):
        tid = tag[len(PREFIXO):]
        entrada = registro(grafo).get(tid)
        if entrada is None:
            _abrir(grafo, tid, ciclo.formatar(agora), por, sessao)
        elif entrada.get("estado") == "encerrada" and (avisar is None or tag in avisar):
            avisos.append(aviso_encerrada(tid, entrada))
    return avisos


def _mais_antigo(itens, criado_em, autor, sessao_de):
    """(instante, autor, sessão) do item criado primeiro."""
    melhor = None
    for i in itens:
        try:
            em = ciclo.parse_data(criado_em(i))
        except (ErroKG, TypeError):  # data ilegível não decide nada (o validar_grafo a aponta)
            continue
        if melhor is None or em < melhor[0]:
            melhor = (em, autor(i), sessao_de(i))
    return melhor


def registrar_existentes(grafo, canvases=()):
    """Migração (`kg manutencao`): cada tag `tarefa-*` de nó não extraído ou de canvas sem registro entra como `aberta`,
    com `abertaEm` e `abertaPor` do nó mais antigo com a tag (sem nó, do canvas mais antigo). Devolve os ids registrados."""
    por_tag_nos, por_tag_canvas = {}, {}
    for n in grafo["nos"]:
        if not extraido(n):
            for tag in tags_de_tarefa(n.get("tags")):
                por_tag_nos.setdefault(tag, []).append(n)
    for c in canvases or []:
        for tag in tags_de_tarefa(c.get("tags")):
            por_tag_canvas.setdefault(tag, []).append(c)
    registrados = []
    for tag in sorted(set(por_tag_nos) | set(por_tag_canvas)):
        tid = tag[len(PREFIXO):]
        if tid in registro(grafo):
            continue
        achado = None
        if tag in por_tag_nos:
            achado = _mais_antigo(por_tag_nos[tag], lambda n: n["ciclo"]["criadoEm"],
                                  lambda n: modelo.origem_de(n).get("criadoPor"), lambda n: modelo.origem_de(n).get("sessao"))
        if achado is None and tag in por_tag_canvas:
            achado = _mais_antigo(por_tag_canvas[tag], lambda c: c.get("criadoEm"), lambda c: c.get("criadoPor"),
                                  lambda c: ((c.get("historico") or [{}])[0] or {}).get("sessao"))
        if achado is None:
            continue
        _abrir(grafo, tid, ciclo.formatar(achado[0]), achado[1], achado[2])
        registrados.append(tid)
    return registrados


def _texto(valor):
    return isinstance(valor, str) and bool(valor.strip())


def erros_registro(grafo):
    """(erros, avisos) do registro `tarefas` e do campo `consolidadoEm` dos nós (usado por `modelo.validar_grafo`)."""
    erros, avisos = [], []
    nos = {n.get("id"): n for n in grafo.get("nos", []) if isinstance(n, dict)}
    reg = grafo.get("tarefas")
    if reg is not None and not isinstance(reg, dict):
        erros.append("'tarefas' deve ser um objeto {id da tarefa: registro}")
        reg = None
    for tid, e in sorted((reg or {}).items()):
        rot = f"tarefa {tid}"
        if not isinstance(tid, str) or not modelo.ID_DOMINIO.match(tid):
            erros.append(f"{rot}: id inválido (use o id em kebab-case, sem o prefixo '{PREFIXO}')")
        if not isinstance(e, dict):
            erros.append(f"{rot}: o registro deve ser um objeto")
            continue
        estado = e.get("estado")
        if estado not in ESTADOS:
            erros.append(f"{rot}: estado inválido ({estado!r}); use {', '.join(ESTADOS)}")
        datas = {}
        for campo in ("abertaEm", "encerradaEm"):
            if campo in e:
                try:
                    datas[campo] = ciclo.parse_data(e[campo])
                except ErroKG as x:
                    erros.append(f"{rot}: '{campo}': {x}")
        if "abertaEm" not in e:
            erros.append(f"{rot}: sem 'abertaEm'")
        if estado == "encerrada" and "encerradaEm" not in e:
            erros.append(f"{rot}: encerrada sem 'encerradaEm'")
        if estado == "aberta" and "encerradaEm" in e:
            erros.append(f"{rot}: aberta não pode ter 'encerradaEm'")
        if "abertaEm" in datas and "encerradaEm" in datas and datas["encerradaEm"] < datas["abertaEm"]:
            erros.append(f"{rot}: encerradaEm anterior a abertaEm")
        for campo in ("abertaPor", "encerradaPor", "sessao", "sessaoEncerramento"):
            if campo in e and not _texto(e[campo]):
                erros.append(f"{rot}: '{campo}' deve ser um texto não vazio")
        specs = e.get("specs", [])
        if not isinstance(specs, list) or not all(_texto(s) for s in specs):
            erros.append(f"{rot}: 'specs' deve ser uma lista de capacidades (ex.: grafo-conhecimento/modelo)")
        elif len(set(specs)) != len(specs):
            erros.append(f"{rot}: 'specs' repete capacidades")
        sinteses = e.get("sinteses", [])
        if not isinstance(sinteses, list) or not all(isinstance(s, str) for s in sinteses):
            erros.append(f"{rot}: 'sinteses' deve ser uma lista de ids de nós")
            continue
        for s in sinteses:
            if s not in nos:
                erros.append(f"{rot}: síntese inexistente ({s})")
            elif PREFIXO + str(tid) not in (nos[s].get("tags") or []):
                avisos.append(f"{rot}: a síntese {s} não tem a tag {PREFIXO}{tid}")
    for nid, n in sorted(nos.items(), key=lambda x: str(x[0])):
        if "consolidadoEm" not in n:
            continue
        alvo = n["consolidadoEm"]
        if not isinstance(alvo, str) or alvo not in nos:
            erros.append(f"nó {nid}: 'consolidadoEm' cita nó inexistente ({alvo!r})")
            continue
        if alvo == nid:
            erros.append(f"nó {nid}: 'consolidadoEm' não pode citar o próprio nó")
            continue
        if consolidado(nos[alvo]):
            avisos.append(f"nó {nid}: consolidado em {alvo}, que também foi consolidado (em {nos[alvo]['consolidadoEm']})")
        if (n.get("ciclo") or {}).get("status") != "obsoleto":
            avisos.append(f"nó {nid}: consolidado em {alvo} mas com status {(n.get('ciclo') or {}).get('status')!r} "
                          f"(absorvidos ficam obsoletos; continua fora da busca)")
    if reg is not None or nos:
        for tag in sorted({t for n in nos.values() if not extraido(n) for t in tags_de_tarefa(n.get("tags"))}):
            if tag[len(PREFIXO):] not in (reg or {}):
                avisos.append(f"tarefa {tag[len(PREFIXO):]} sem registro — rode 'kg manutencao' para registrá-la")
    return erros, avisos


# ------------------------------------------------------------------ vínculos (N nós, N canvases, N specs)

def specs_vinculadas(grafo, tid):
    """Capacidades ligadas explicitamente à tarefa no registro (ordem de gravação)."""
    return list((registro(grafo).get(tid) or {}).get("specs") or [])


def _lista_ids(valor, campo, ocorrencias):
    if valor is None:
        return []
    if isinstance(valor, str):
        valor = [valor]
    if not isinstance(valor, (list, tuple)):
        ocorrencias.append({"caminho": campo, "mensagem": "deve ser uma lista de ids"})
        return []
    saida = []
    for i, v in enumerate(valor):
        if not _texto(v):
            ocorrencias.append({"caminho": f"{campo}[{i}]", "mensagem": "id vazio"})
        elif v.strip() not in saida:
            saida.append(v.strip())
    return saida


def planejar_vinculo(grafo, tarefa, nos=None, canvases=None, specs=None, remover=None, docs=(), capacidades=None):
    """Valida o pedido de vínculo sem alterar nada e devolve o plano normalizado.

    Uma tarefa tem N nós, N canvases e N specs: nós e canvases pela tag `tarefa-<id>` (a mesma das gravações), specs
    pelo registro da tarefa (`specs`), porque a spec vigente é normativa e só muda por Change. `remover` aceita as
    mesmas chaves. Todos os erros saem de uma vez (`erros`), cada um com caminho."""
    tid, tag = id_tarefa(tarefa)
    remover = remover if isinstance(remover, dict) else {}
    ocorr = []
    pedido = {
        "nos": _lista_ids(nos, "nos", ocorr), "canvases": _lista_ids(canvases, "canvases", ocorr),
        "specs": _lista_ids(specs, "specs", ocorr),
        "removerNos": _lista_ids(remover.get("nos"), "remover.nos", ocorr),
        "removerCanvases": _lista_ids(remover.get("canvases"), "remover.canvases", ocorr),
        "removerSpecs": _lista_ids(remover.get("specs"), "remover.specs", ocorr),
    }
    if not any(pedido.values()) and not ocorr:
        raise _erro("VINCULO_VAZIO", "nada a vincular ou desvincular", "nos",
                    "Informe 'nos', 'canvases' ou 'specs' (e/ou 'remover': {nos, canvases, specs})")
    por_id = {n["id"]: n for n in grafo.get("nos", [])}
    for campo in ("nos", "removerNos"):
        for i, nid in enumerate(pedido[campo]):
            onde = f"{'remover.nos' if campo == 'removerNos' else 'nos'}[{i}]"
            if nid not in por_id:
                ocorr.append({"caminho": onde, "mensagem": f"nó inexistente: {nid}", "codigo": "NO_INEXISTENTE"})
            elif extraido(por_id[nid]) and campo == "nos":
                ocorr.append({"caminho": onde, "mensagem": f"nó extraído do código não entra em tarefa: {nid}",
                              "codigo": "NO_EXTRAIDO"})
    ids_docs = {c.get("id") for c in docs or []}
    for campo, rot in (("canvases", "canvases"), ("removerCanvases", "remover.canvases")):
        for i, cid in enumerate(pedido[campo]):
            if cid not in ids_docs:
                ocorr.append({"caminho": f"{rot}[{i}]", "mensagem": f"canvas inexistente: {cid}",
                              "codigo": "CANVAS_INEXISTENTE"})
    for campo, rot in (("specs", "specs"), ("removerSpecs", "remover.specs")):
        for i, cap in enumerate(pedido[campo]):
            if campo == "specs" and capacidades is not None and cap not in capacidades:
                ocorr.append({"caminho": f"{rot}[{i}]", "mensagem": f"spec vigente inexistente: {cap}",
                              "codigo": "SPEC_INEXISTENTE"})
    for a, b, rot in (("nos", "removerNos", "nós"), ("canvases", "removerCanvases", "canvases"),
                      ("specs", "removerSpecs", "specs")):
        for x in sorted(set(pedido[a]) & set(pedido[b])):
            ocorr.append({"caminho": "remover", "mensagem": f"{rot}: {x} pedido para vincular e desvincular"})
    if ocorr:
        raise _erro("VINCULO_INVALIDO", f"{len(ocorr)} problema(s) no vínculo da tarefa {tid}", ocorr[0]["caminho"],
                    "Corrija todos os itens em 'erros' e reenvie (nada foi gravado)", erros=ocorr)
    return dict(pedido, tarefa=tid, tag=tag)


def aplicar_vinculo_grafo(grafo, plano, agora=None, por=None, sessao=None):
    """Aplica nós e specs do plano no grafo (dentro da transação de quem chama); canvases ficam com quem chama, porque
    cada canvas tem arquivo e revisão próprios. Registra a tarefa como `aberta` se ainda não tem registro."""
    agora = agora or ciclo.agora_dt()
    tid, tag = plano["tarefa"], plano["tag"]
    if tid not in registro(grafo):
        _abrir(grafo, tid, ciclo.formatar(agora), por, sessao)
    entrada = registro(grafo)[tid]
    avisos = []
    if entrada.get("estado") == "encerrada" and (plano["nos"] or plano["canvases"] or plano["specs"]):
        avisos.append(aviso_encerrada(tid, entrada))
    por_id = {n["id"]: n for n in grafo["nos"]}
    nos_add, nos_rem = [], []
    for nid in plano["nos"]:
        n = por_id[nid]
        if tag not in (n.get("tags") or []):
            n["tags"] = [*(n.get("tags") or []), tag]
            modelo.tocar(n, por, sessao, agora)
            nos_add.append(nid)
    for nid in plano["removerNos"]:
        n = por_id[nid]
        if tag in (n.get("tags") or []):
            n["tags"] = [t for t in n["tags"] if t != tag]
            modelo.tocar(n, por, sessao, agora)
            nos_rem.append(nid)
    atuais = list(entrada.get("specs") or [])
    specs_add = [c for c in plano["specs"] if c not in atuais]
    specs_rem = [c for c in plano["removerSpecs"] if c in atuais]
    novas = [c for c in atuais if c not in specs_rem] + specs_add
    if novas != atuais:
        if novas:
            entrada["specs"] = novas
        else:
            entrada.pop("specs", None)
    return {"tarefa": tid, "nos": {"vinculados": nos_add, "desvinculados": nos_rem},
            "specs": {"vinculadas": specs_add, "desvinculadas": specs_rem, "atuais": novas}, "avisos": avisos}


# ------------------------------------------------------------------ dossiê

def _outro(a, nid):
    return a["destino"] if a["origem"] == nid else a["origem"]


def _resumo_aresta(a, nid):
    return {"id": a["id"], "tipo": a["tipo"], "direcao": "saida" if a["origem"] == nid else "entrada",
            "outro": _outro(a, nid), "descricao": a["descricao"]}


def _ativas_por_no(grafo, ids):
    por_no = {}
    for a in grafo["arestas"]:
        if a["ciclo"]["status"] == "obsoleto":
            continue
        for ext in {a["origem"], a["destino"]}:
            if ext in ids:
                por_no.setdefault(ext, []).append(a)
    return por_no


def _bloqueios(no_id, arestas, da_tarefa):
    """Arestas ativas de tipo específico que ligam o nó a um nó fora da tarefa (impedem a absorção)."""
    return [a for a in arestas if _outro(a, no_id) not in da_tarefa and a["tipo"] != GENERICA]


def _citados(doc):
    from . import canvas

    return canvas.nos_citados(doc)


def dossie(grafo, canvases, tarefa, agora=None):
    """Material para consolidar a tarefa (só leitura): nós por tipo com `referenciadoDeFora` e `candidato`, os já
    absorvidos ou obsoletos, os canvases com a tag e as fontes reunidas (deduplicadas)."""
    agora = agora or ciclo.agora_dt()
    tid, tag = id_tarefa(tarefa)
    nos = {n["id"]: n for n in grafo["nos"]}
    da_tarefa = nos_da_tarefa(grafo, tag)
    docs = [c for c in canvases or [] if tag in (c.get("tags") or [])]
    entrada = registro(grafo).get(tid)
    if not da_tarefa and not docs and entrada is None:
        raise _erro("TAREFA_DESCONHECIDA", f"nenhum nó, canvas ou registro da tarefa {tid}", "tarefa",
                    f"Confira o id: os nós da tarefa trazem a tag {tag} (kg buscar --tarefa {tid})")
    sinteses = set((entrada or {}).get("sinteses") or [])
    por_no = _ativas_por_no(grafo, da_tarefa)
    por_tipo, candidatos, fora, fontes = {}, [], [], []
    for nid in sorted(da_tarefa):
        n = nos[nid]
        fontes = mod_fontes.mesclar(fontes, n.get("fontes") or [])
        status = ciclo.status_efetivo(n, agora)
        if status == "obsoleto" or consolidado(n):
            fora.append({"id": nid, "tipo": n["tipo"], "titulo": n["titulo"], "status": status,
                         "consolidadoEm": n.get("consolidadoEm")})
            continue
        arestas = por_no.get(nid, [])
        externas = [_resumo_aresta(a, nid) for a in arestas if _outro(a, nid) not in da_tarefa]
        bloqueios = _bloqueios(nid, arestas, da_tarefa)
        item = {"id": nid, "titulo": n["titulo"], "resumo": n["resumo"], "status": status, "nivel": n["ciclo"]["nivel"],
                "referenciadoDeFora": bool(externas), "candidato": False, "arestasExternas": externas,
                "arestasInternas": len(arestas) - len(externas)}
        if nid in sinteses:
            item["sintese"] = True
            item["motivo"] = "síntese da tarefa"
        elif n["tipo"] not in TIPOS_ABSORVIVEIS:
            item["motivo"] = f"tipo {n['tipo']} não é absorvível (só {', '.join(TIPOS_ABSORVIVEIS)})"
        elif bloqueios:
            item["motivo"] = "referenciado de fora por aresta específica: " + ", ".join(a["id"] for a in bloqueios)
        else:
            item["candidato"] = True
            candidatos.append(nid)
        por_tipo.setdefault(n["tipo"], []).append(item)
    lista_canvas = []
    for c in sorted(docs, key=lambda d: d.get("id") or ""):
        citados = _citados(c)
        lista_canvas.append({"id": c.get("id"), "titulo": c.get("titulo"), "revisao": c.get("revisao"),
                             "estado": c.get("estado", "atual"),
                             "citaCandidatos": [x for x in citados if x in candidatos]})
    outros = []
    for c in sorted(canvases or [], key=lambda d: d.get("id") or ""):
        if tag in (c.get("tags") or []):
            continue
        citados = [x for x in _citados(c) if x in candidatos]
        if citados:
            outros.append({"id": c.get("id"), "titulo": c.get("titulo"), "citaCandidatos": citados})
    return {
        "tarefa": tid, "tag": tag, "registro": copy.deepcopy(entrada),
        "total": len(da_tarefa), "porTipo": dict(sorted(por_tipo.items())), "candidatos": candidatos,
        "foraDoCaminho": fora, "canvases": lista_canvas, "outrosCanvasesQueCitamCandidatos": outros,
        "fontes": fontes, "totalFontes": len(fontes),
    }


# ------------------------------------------------------------------ encerramento

def _plano_sinteses(sinteses, nos, entrada):
    planos, vistos = [], set()
    registradas = set((entrada or {}).get("sinteses") or [])
    if not isinstance(sinteses, list):
        raise _erro("SINTESE_INVALIDA", "'sinteses' deve ser uma lista de nós", "sinteses",
                    "Envie [{\"tipo\": \"decisao\", \"titulo\": ..., \"resumo\": ..., \"detalhes\": ...}]")
    for i, s in enumerate(sinteses):
        caminho = f"sinteses[{i}]"
        if not isinstance(s, dict):
            raise _erro("SINTESE_INVALIDA", "cada síntese deve ser um objeto com tipo, título, resumo e detalhes", caminho)
        tipo = s.get("tipo")
        if tipo not in TIPOS_SINTESE:
            raise _erro("SINTESE_TIPO_INVALIDO", f"tipo de síntese inválido: {tipo!r}", f"{caminho}.tipo",
                        f"A síntese é uma {', '.join(TIPOS_SINTESE[:-1])} ou {TIPOS_SINTESE[-1]} que resume o que se aprendeu")
        sid = s.get("id") or f"{tipo}:{modelo.slugificar(s.get('titulo') or '')}"
        if sid in vistos:
            raise _erro("SINTESE_DUPLICADA", f"síntese repetida: {sid}", caminho, "Dê títulos (ou ids) diferentes às sínteses")
        vistos.add(sid)
        existente = sid in nos
        if existente and sid not in registradas:
            raise _erro("SINTESE_JA_EXISTE", f"o nó {sid!r} já existe e não é síntese desta tarefa", caminho,
                        "Escolha outro título ou 'id' para a síntese; um nó existente fica como está e é ligado à síntese")
        planos.append({"id": sid, "dados": s, "existente": existente, "caminho": caminho})
    return planos


def _plano_absorcao(absorver, planos, nos, da_tarefa, sinteses):
    if not isinstance(absorver, list):
        raise _erro("ABSORCAO_INVALIDA", "'absorver' deve ser uma lista de ids", "absorver",
                    "Use os ids marcados como candidatos no dossiê (kg tarefa dossie)")
    if absorver and not planos:
        raise _erro("SINTESE_AUSENTE", "absorver nós exige ao menos uma síntese", "sinteses",
                    "Escreva a síntese (decisao, fluxo ou conceito) a partir do dossiê; sem síntese, encerre sem absorver")
    ids_planos = [p["id"] for p in planos]
    alvos, vistos = {}, set()
    for j, item in enumerate(absorver):
        caminho = f"absorver[{j}]"
        if isinstance(item, dict):
            aid, sid = item.get("id"), item.get("sintese") or ids_planos[0]
        else:
            aid, sid = item, ids_planos[0]
        if not isinstance(aid, str) or aid not in nos:
            raise _erro("NO_NAO_ENCONTRADO", f"nó a absorver não encontrado: {aid!r}", caminho, "Use os ids do dossiê")
        if sid not in ids_planos:
            raise _erro("SINTESE_DESCONHECIDA", f"{aid} aponta para a síntese {sid!r}, que não está em 'sinteses'",
                        f"{caminho}.sintese", "Use o id de uma das sínteses enviadas (padrão: a primeira)")
        if aid in vistos:
            raise _erro("ABSORCAO_DUPLICADA", f"nó repetido em 'absorver': {aid}", caminho)
        vistos.add(aid)
        n = nos[aid]
        if aid in sinteses or aid in ids_planos:
            raise _erro("ABSORCAO_INVALIDA", f"{aid} é uma síntese e não pode ser absorvido", caminho)
        if extraido(n):
            raise _erro("ABSORCAO_EXTRAIDO", f"{aid} foi extraído do código e não é absorvível", caminho,
                        "Nós extraídos são mantidos pela extração; tire-o de 'absorver'")
        if aid not in da_tarefa:
            raise _erro("ABSORCAO_FORA_DA_TAREFA", f"{aid} não pertence à tarefa", caminho,
                        "Só nós com a tag da tarefa são absorvíveis; confira o dossiê")
        if n["tipo"] not in TIPOS_ABSORVIVEIS:
            raise _erro("ABSORCAO_TIPO_INVALIDO", f"{aid} é do tipo {n['tipo']}; só {', '.join(TIPOS_ABSORVIVEIS)} são absorvíveis",
                        caminho, "Mantenha o nó: ele é ligado à síntese no encerramento")
        if consolidado(n):
            if n["consolidadoEm"] != sid:
                raise _erro("ABSORCAO_JA_CONSOLIDADA", f"{aid} já foi consolidado em {n['consolidadoEm']}", caminho,
                            "Tire-o de 'absorver' ou aponte-o para a mesma síntese")
            continue  # idempotente: já absorvido por esta síntese
        if n["ciclo"]["status"] == "obsoleto":
            raise _erro("ABSORCAO_OBSOLETO", f"{aid} já está obsoleto", caminho, "Nós obsoletos já estão fora do caminho; tire-o de 'absorver'")
        alvos[aid] = sid
    return alvos


def _conferir_bloqueios(grafo, alvos, absorver, da_tarefa):
    por_no = _ativas_por_no(grafo, set(alvos))
    ocorrencias = []
    for aid in alvos:
        for a in _bloqueios(aid, por_no.get(aid, []), da_tarefa):
            ocorrencias.append({"no": aid, "aresta": a["id"], "tipo": a["tipo"], "outro": _outro(a, aid)})
    if not ocorrencias:
        return
    ocorrencias.sort(key=lambda o: (o["no"], o["aresta"]))
    primeira = ocorrencias[0]
    posicao = next((j for j, x in enumerate(absorver) if (x.get("id") if isinstance(x, dict) else x) == primeira["no"]), 0)
    raise _erro("ABSORCAO_REFERENCIADA",
                f"o nó {primeira['no']} não pode ser absorvido: a aresta {primeira['aresta']} ({primeira['tipo']}) o liga a "
                f"{primeira['outro']}, fora da tarefa; nada foi alterado", f"absorver[{posicao}]",
                "Tire o nó de 'absorver' (ele fica como conhecimento próprio, ligado à síntese) ou, se a aresta só "
                "registra proximidade, troque-a por 'relacionado-a' (kg retipar)", erros=ocorrencias)


def _transferir_suspeitas(item, alvos):
    """Entradas de `ciclo.suspeitoPor` (e divergências `dependencia: <id>`) que citam um absorvido passam a citar a
    síntese que o substitui: a suspeita continua retirável pela revalidação `inalterado` da síntese."""
    c = item["ciclo"]
    lista = c.get("suspeitoPor") or []
    if c["status"] == "obsoleto" or not any(e.get("id") in alvos for e in lista):
        return False
    nova = []
    for e in lista:
        e = dict(e)
        if e.get("id") in alvos:
            e["id"] = alvos[e["id"]]
        existente = next((x for x in nova if x.get("id") == e["id"]), None)
        if existente is None:
            nova.append(e)
        elif existente.get("causa") == ciclo.CAUSA_FONTE and e.get("causa") != ciclo.CAUSA_FONTE:
            nova[nova.index(existente)] = e  # fica a causa que não se retira sozinha
    c["suspeitoPor"] = nova
    divergencias = []
    for d in c.get("divergencias", []):
        if d.startswith(ciclo.PREFIXO_DEPENDENCIA) and d[len(ciclo.PREFIXO_DEPENDENCIA):] in alvos:
            d = ciclo.PREFIXO_DEPENDENCIA + alvos[d[len(ciclo.PREFIXO_DEPENDENCIA):]]
        if d not in divergencias:
            divergencias.append(d)
    if "divergencias" in c:
        c["divergencias"] = divergencias
    return True


def _juntar_descricao(atual, nova):
    return atual if nova in atual.split(" · ") else f"{atual} · {nova}"


def _redirecionar(grafo, schema, alvos, tid, agora, por, sessao):
    """Cada aresta ativa de um absorvido passa a ligar a síntese (mesmo tipo, direção, descrição, fontes e ciclo) e a
    original fica obsoleta; arestas entre absorvidos só ficam obsoletas."""
    nota_tarefa = f"consolidação da tarefa {tid}"
    redirecionadas = []
    por_id = {a["id"]: a for a in grafo["arestas"]}
    for a in list(grafo["arestas"]):
        if a["ciclo"]["status"] == "obsoleto" or not ({a["origem"], a["destino"]} & set(alvos)):
            continue
        origem, destino = alvos.get(a["origem"], a["origem"]), alvos.get(a["destino"], a["destino"])
        entre_absorvidos = a["origem"] in alvos and a["destino"] in alvos
        nova_id = None
        if not entre_absorvidos and origem != destino:
            nova_id = modelo.id_aresta(origem, a["tipo"], destino)
            existente = por_id.get(nova_id)
            if existente is None:
                nova = copy.deepcopy(a)
                nova.update({"id": nova_id, "origem": origem, "destino": destino})
                _transferir_suspeitas(nova, alvos)
                ciclo.registrar_historico(nova, schema, agora, "alterado", por, f"redirecionada de {a['id']} ({nota_tarefa})", sessao)
                modelo.tocar(nova, por, sessao, agora)
                grafo["arestas"].append(nova)
                por_id[nova_id] = nova
            else:
                existente["descricao"] = _juntar_descricao(existente["descricao"], a["descricao"])
                existente["fontes"] = mod_fontes.mesclar(existente.get("fontes", []),
                                                         [f for f in a.get("fontes", []) if mod_fontes.chave(f) not in
                                                          {mod_fontes.chave(x) for x in existente.get("fontes", [])}])
                existente["proximidade"] = max(existente["proximidade"], a["proximidade"])
                nota = f"recebeu {a['id']} ({nota_tarefa})"
                if existente["ciclo"]["status"] == "obsoleto":
                    ciclo.revalidar(existente, "alterado", schema, agora, por=por, nota=nota, sessao=sessao)
                else:
                    ciclo.registrar_historico(existente, schema, agora, "alterado", por, nota, sessao)
                modelo.tocar(existente, por, sessao, agora)
        nota = f"redirecionada para {nova_id} ({nota_tarefa})" if nova_id else f"entre nós absorvidos ({nota_tarefa})"
        ciclo.revalidar(a, "invalido", schema, agora, por=por, nota=nota, sessao=sessao)
        modelo.tocar(a, por, sessao, agora)
        redirecionadas.append({"de": a["id"], "para": nova_id})
    return redirecionadas


def encerrar(grafo, schema, raiz, tarefa, sinteses=None, absorver=None, agora=None, por=None, sessao=None, nota=None,
             canvases=()):
    """Encerra a tarefa consolidando-a (spec grafo-conhecimento/consolidacao, "Encerramento com consolidação").

    Valida tudo antes de alterar o grafo (qualquer erro sai sem mudança; dentro de `armazenamento.transacao` nada é
    gravado). Reaplicar o mesmo encerramento não muda nada: sínteses já registradas são reaproveitadas (só recebem
    fontes novas), absorvidos já consolidados nelas são pulados e não há aresta a redirecionar."""
    agora = agora or ciclo.agora_dt()
    em = ciclo.formatar(agora)
    tid, tag = id_tarefa(tarefa)
    nos = {n["id"]: n for n in grafo["nos"]}
    da_tarefa = nos_da_tarefa(grafo, tag)
    entrada = registro(grafo).get(tid)
    if not da_tarefa and entrada is None:
        raise _erro("TAREFA_DESCONHECIDA", f"nenhum nó ou registro da tarefa {tid}", "tarefa",
                    f"Confira o id: os nós da tarefa trazem a tag {tag} (kg tarefa dossie {tid})")
    sinteses_reg = set((entrada or {}).get("sinteses") or [])
    absorver = [] if absorver is None else absorver
    planos = _plano_sinteses([] if sinteses is None else sinteses, nos, entrada)
    alvos = _plano_absorcao(absorver, planos, nos, da_tarefa, sinteses_reg)
    _conferir_bloqueios(grafo, alvos, absorver, da_tarefa)

    # ---- a partir daqui o grafo muda (o pedido já foi validado)
    nota_hist = nota or f"síntese da tarefa {tid}"
    relatorio_sinteses = []
    for plano in planos:
        sid, s = plano["id"], plano["dados"]
        absorvidos_aqui = sorted(a for a, alvo in alvos.items() if alvo == sid)
        fontes_abs = []
        for aid in absorvidos_aqui:
            fontes_abs = mod_fontes.mesclar(fontes_abs, nos[aid].get("fontes") or [])
        if plano["existente"]:
            no = nos[sid]
            chaves = {mod_fontes.chave(f) for f in no.get("fontes", [])}
            novas = [f for f in fontes_abs if mod_fontes.chave(f) not in chaves]
            if novas:
                no["fontes"] = no.get("fontes", []) + novas
                modelo.tocar(no, por, sessao, agora)
        else:
            dados = {k: s[k] for k in ("tipo", "titulo", "resumo", "detalhes", "dominio", "apelidos") if s.get(k)}
            dados["id"] = sid
            dados["tags"] = [tag] + [t for t in (s.get("tags") or []) if t != tag]
            dados["fontes"] = list(s.get("fontes") or [])
            try:
                no = modelo.adicionar_no(grafo, dados, schema, raiz, agora, por=por, sessao=sessao, fontes_prontas=fontes_abs)
            except ErroDSL:
                raise
            except ErroKG as e:  # o erro do modelo ganha código e caminho da síntese
                raise _erro("SINTESE_INVALIDA", str(e), plano["caminho"],
                            "Corrija a síntese (título, resumo até o limite do schema, fontes) e reenvie")
            ciclo.registrar_historico(no, schema, agora, "criado", por,
                                      f"{nota_hist}; absorveu {len(absorvidos_aqui)} nó(s)", sessao)
            nos[sid] = no
            da_tarefa.add(sid)
        relatorio_sinteses.append({"id": sid, "criada": not plano["existente"], "absorveu": absorvidos_aqui,
                                   "fontes": len(nos[sid].get("fontes", []))})

    for aid, sid in sorted(alvos.items()):
        n = nos[aid]
        ciclo.revalidar(n, "invalido", schema, agora, por=por, nota=f"consolidado em {sid} (tarefa {tid})", sessao=sessao)
        n["consolidadoEm"] = sid
        modelo.tocar(n, por, sessao, agora)

    redirecionadas = _redirecionar(grafo, schema, alvos, tid, agora, por, sessao)
    transferidas = [i["id"] for i in grafo["nos"] + grafo["arestas"] if _transferir_suspeitas(i, alvos)]

    # a síntese fica ligada aos nós (mantidos da tarefa ou externos) que se ligavam aos absorvidos, pelas arestas
    # redirecionadas acima, com a descrição original; nenhuma aresta genérica nova é inventada
    ids_sinteses = [p["id"] for p in planos]
    ligadas = {sid: set() for sid in ids_sinteses}
    for a in grafo["arestas"]:
        if a["ciclo"]["status"] != "obsoleto":
            for sid in {a["origem"], a["destino"]} & set(ligadas):
                ligadas[sid].add(_outro(a, sid))
    for r in relatorio_sinteses:
        r["ligadaA"] = sorted(ligadas[r["id"]])

    reg = grafo.setdefault("tarefas", {})
    if tid not in reg:
        reg[tid] = {"estado": "aberta", "abertaEm": _abertura(grafo, tag, em), "abertaPor": por or modelo.AUTOR_DESCONHECIDO,
                    "sinteses": []}
        if sessao:
            reg[tid]["sessao"] = sessao
    entrada = reg[tid]
    if entrada.get("estado") != "encerrada":
        entrada["estado"] = "encerrada"
        entrada["encerradaEm"] = em
        entrada["encerradaPor"] = por or modelo.AUTOR_DESCONHECIDO
        if sessao:
            entrada["sessaoEncerramento"] = sessao
    entrada.setdefault("sinteses", [])
    for sid in ids_sinteses:
        if sid not in entrada["sinteses"]:
            entrada["sinteses"].append(sid)

    citam = []
    todos_absorvidos = set(alvos) | {n["id"] for n in grafo["nos"] if n.get("consolidadoEm") in ids_sinteses}
    for c in sorted(canvases or [], key=lambda d: d.get("id") or ""):
        citados = [x for x in _citados(c) if x in todos_absorvidos]
        if citados:
            citam.append({"id": c.get("id"), "revisao": c.get("revisao"),
                          "nos": [{"id": x, "consolidadoEm": nos[x].get("consolidadoEm")} for x in citados]})
    avisos = [f"a síntese {r['id']} ficou sem arestas: ligue-a com kg_ligar a um nó existente" for r in relatorio_sinteses
              if not r["ligadaA"]]
    if citam:
        avisos.append(f"{len(citam)} canvas(es) citam nós absorvidos ({', '.join(c['id'] for c in citam)}); o encerramento "
                      f"não muda canvases: troque as citações pela síntese com canvas_atualizar se o canvas for continuar em uso")
    return {"tarefa": tid, "registro": copy.deepcopy(entrada), "sinteses": relatorio_sinteses, "absorvidos": sorted(alvos),
            "arestasRedirecionadas": redirecionadas, "suspeitasTransferidas": transferidas,
            "canvasesQueCitamAbsorvidos": citam, "avisos": avisos}


def _abertura(grafo, tag, padrao):
    achado = _mais_antigo([n for n in grafo["nos"] if tag in (n.get("tags") or []) and not extraido(n)],
                          lambda n: n["ciclo"]["criadoEm"], lambda n: None, lambda n: None)
    return ciclo.formatar(achado[0]) if achado else padrao


# ------------------------------------------------------------------ leitura: redirecionamento

def redirecionamento(grafo, no):
    """Campos calculados para `kg_mostrar`: `redirecionaPara` (a síntese que substitui um nó absorvido) e `absorveu`
    (os nós que uma síntese absorveu). Nunca gravados."""
    extra = {}
    alvo = no.get("consolidadoEm")
    if alvo:
        s = next((n for n in grafo["nos"] if n["id"] == alvo), None)
        extra["redirecionaPara"] = {"id": alvo, "motivo": "consolidado",
                                    "titulo": s.get("titulo") if s else None, "resumo": s.get("resumo") if s else None}
    absorvidos = sorted(n["id"] for n in grafo["nos"] if n.get("consolidadoEm") == no["id"])
    if absorvidos:
        extra["absorveu"] = absorvidos
    return extra
