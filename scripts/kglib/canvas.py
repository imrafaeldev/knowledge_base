"""Armazenamento de canvases: um arquivo por canvas em data/<projeto>/canvas/, revisões otimistas e vínculo com o grafo."""

from contextlib import contextmanager
import copy
import fcntl
import hashlib
import json
import re
import shutil

from . import armazenamento, autoria, canvas_dsl, ciclo, diario, fontes as mod_fontes
from .canvas_dsl import CAMPOS_SISTEMA, ErroDSL
from .segredos import exigir_sem_segredos

ID_CANVAS = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")
HISTORICO_MAXIMO = 20
REVISOES_MAXIMAS = 10  # instantâneos guardados por canvas (spec armazenamento, "Instantâneos de revisão")
RESERVADOS = ("indice",)  # /canvas/indice.json é a rota do índice no servidor
# Campos que um patch pode trocar; as extensões acrescentam os seus via canvas_dsl.CAMPOS_TOPO.
PATCH_FIXOS = ("titulo", "descricao", "tema", "blocos", "secoes", "nos", "fontes", "tags")
# Ganchos das extensões: fn(doc_final, anterior, contexto) chamados antes de gravar (ex.: revisão deep).
ANTES_DE_GRAVAR = []
# fn(resumo, doc, todos) para enriquecer o resumo do índice (ex.: estado efetivo deep).
RESUMO_EXTRA = []


def erro(codigo, mensagem, dica="", caminho=""):
    return ErroDSL(codigo, mensagem, caminho, dica)


def dir_canvas(raiz=None):
    return armazenamento.dir_conhecimento(raiz) / "canvas"


def dir_revisoes(raiz, cid):
    """Instantâneos de revisões (canvas/.revisoes/<id>/<n>.json): o conteúdo de cada revisão anterior."""
    return dir_canvas(raiz) / ".revisoes" / cid


def _snapshot(raiz, doc):
    """Guarda o conteúdo da revisão atual como instantâneo e poda para as REVISOES_MAXIMAS mais recentes."""
    destino = dir_revisoes(raiz, doc["id"])
    destino.mkdir(parents=True, exist_ok=True)
    (destino / f"{doc['revisao']}.json").write_text(serializar(doc), encoding="utf-8")
    arquivos = sorted(destino.glob("*.json"), key=lambda p: int(p.stem), reverse=True)
    for velho in arquivos[REVISOES_MAXIMAS:]:
        velho.unlink()


def ler_revisao(raiz, cid, revisao):
    """O instantâneo da revisão `revisao` (erro com as revisões disponíveis quando não existe)."""
    if not isinstance(revisao, int) or revisao < 1:
        raise erro("DSL_ESQUEMA_INVALIDO", f"revisão inválida: {revisao!r}", "Use o número da revisão")
    caminho = dir_revisoes(raiz, cid) / f"{revisao}.json"
    if not caminho.is_file():
        atual = ler(raiz, cid)["revisao"] if _caminho(raiz, cid).is_file() else None
        guardadas = [int(p.stem) for p in dir_revisoes(raiz, cid).glob("*.json")] if dir_revisoes(raiz, cid).is_dir() else []
        raise erro("REVISAO_INEXISTENTE", f"revisão {revisao} de {cid} não guardada",
                    f"Guardadas: {', '.join(map(str, sorted(guardadas))) or 'nenhuma'}"
                    + (f"; a atual é {atual}" if atual else ""))
    return json.loads(caminho.read_text(encoding="utf-8"))


def _caminho(raiz, cid):
    if not isinstance(cid, str) or not ID_CANVAS.match(cid) or len(cid) > 80 or cid in RESERVADOS:
        raise erro("CANVAS_ID_INVALIDO", f"id de canvas inválido: {cid!r}",
                   "Use kebab-case (minúsculas, dígitos e '-'), até 80, diferente de " + ", ".join(RESERVADOS))
    return dir_canvas(raiz) / f"{cid}.json"


def serializar(doc):
    return json.dumps(doc, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def slug(titulo):
    from .modelo import slugificar
    return slugificar(titulo or "")[:80].strip("-") or "canvas"


@contextmanager
def trava(raiz):
    d = dir_canvas(raiz)
    d.mkdir(parents=True, exist_ok=True)
    with open(d / ".canvas.lock", "w") as t:
        fcntl.flock(t, fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(t, fcntl.LOCK_UN)


def ler(raiz, cid):
    caminho = _caminho(raiz, cid)
    if not caminho.is_file():
        raise erro("CANVAS_NAO_ENCONTRADO", f"canvas não encontrado: {cid}", "Liste os canvases com 'kg canvas listar'")
    try:
        return json.loads(caminho.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise erro("CANVAS_CORROMPIDO", f"{caminho.name} não é JSON válido: {e}")


def todos(raiz):
    d = dir_canvas(raiz)
    if not d.is_dir():
        return []
    docs = []
    for p in sorted(d.glob("*.json")):
        try:
            docs.append(json.loads(p.read_text(encoding="utf-8")))
        except json.JSONDecodeError:
            continue
    return docs


def _gravar(raiz, doc, eventos=()):
    """Grava o canvas e, na mesma troca atômica (sob a trava do canvas), os eventos do diário."""
    armazenamento.gravar_atomico(_caminho(raiz, doc["id"]), serializar(doc),
                                 durante=(lambda: diario.acrescentar(diario.pasta(raiz), list(eventos))) if eventos else None)


_SEM_CAMPO = ("revisao", "atualizadoEm", "atualizadoPor", "historico", "id")


def _campos_mudados(anterior, doc):
    """Nomes dos campos de topo que diferem entre duas versões do canvas (sem carimbos de revisão)."""
    return [k for k in sorted(set(anterior) | set(doc)) if k not in _SEM_CAMPO and anterior.get(k) != doc.get(k)]


def _evento(operacao, doc, agora, por, sessao, tarefa=None, campos=None):
    return diario.evento(operacao, doc["id"], "canvas", ciclo.formatar(agora), por, (sessao or "").strip() or autoria.sessao_atual(),
                         tarefa, campos)


# ------------------------------------------------------------------ grafo

def impressao_no(no):
    corpo = {k: no.get(k) for k in ("titulo", "resumo", "detalhes")}
    return "sha256:" + hashlib.sha256(json.dumps(corpo, ensure_ascii=False, sort_keys=True).encode("utf-8")).hexdigest()


def _contexto_grafo(raiz, schema):
    grafo = armazenamento.carregar(raiz)
    return grafo, {n["id"]: n for n in grafo["nos"]}, schema.get("tiposRelacao")


def _normalizar_fontes(raiz, lista):
    from . import ErroKG
    saida = []
    for i, f in enumerate(lista or []):
        try:
            f = mod_fontes.parse_fonte_texto(f) if isinstance(f, str) else f
            if any(k in f for k in ("hash", "commit", "em")):
                f = {k: v for k, v in f.items() if k not in ("hash", "commit")}
            exigir_sem_segredos(f, "fonte do canvas")
            saida.append(mod_fontes.normalizar(raiz, f))
        except ErroDSL:
            raise
        except ErroKG as e:
            codigo = "DSL_SEGREDO" if "segredo" in str(e) else "DSL_REFERENCIA_INVALIDA"
            raise ErroDSL(codigo, str(e), f"fontes[{i}]", "Confira o caminho, as linhas e o repo da fonte")
    return mod_fontes.mesclar([], saida)


def _corpo(doc):
    return {k: v for k, v in doc.items() if k not in CAMPOS_SISTEMA}


def _secoes_por_canvas(raiz):
    """{id do canvas: {ids das seções}}, para conferir links internos na inspeção editorial."""
    return {d["id"]: {s["id"] for s in d.get("secoes", []) if isinstance(s, dict) and "id" in s} for d in todos(raiz)
            if isinstance(d.get("id"), str)}


def _validar(raiz, schema, corpo, cid=None, estrito=False):
    if "mudanca" in corpo:
        raise ErroDSL("DSL_CAMPO_DO_SISTEMA", "'mudanca' é exclusivo do canvas de uma Change", "mudanca",
                      "Publique com 'kg change publicar-canvas' ou remova o campo")
    _, nos, rels = _contexto_grafo(raiz, schema)
    # O mapa é necessário para validar links Markdown e referências da trilha.
    consultar_canvases = "trilha" in corpo or "#c=" in json.dumps(corpo, ensure_ascii=False)
    docs = todos(raiz) if consultar_canvases else []
    mapa = {d["id"]: {s["id"] for s in d.get("secoes", []) if isinstance(s, dict) and "id" in s}
            for d in docs if isinstance(d.get("id"), str)} if consultar_canvases else None
    avisos = canvas_dsl.validar_documento(corpo, set(nos), rels, estrito=estrito, canvases=mapa, canvas_id=cid,
                                          titulos_nos={k: n.get("titulo", "") for k, n in nos.items()},
                                          metricas={m["id"]: m for m in schema.get("metricas") or []},
                                          nos_info=nos, canvases_info={d["id"]: d for d in docs if isinstance(d.get("id"), str)},
                                          dominios={d["id"] for d in schema.get("dominios") or [] if isinstance(d, dict) and "id" in d})
    return avisos, nos


def _vincular(doc, nos):
    doc["impressoes"] = {nid: impressao_no(nos[nid]) for nid in doc.get("nos", []) if nid in nos}
    doc["estado"] = "atual"
    doc.pop("divergencias", None)


def _registrar(doc, agora, por, nota, sessao=None):
    entrada = {"revisao": doc["revisao"], "em": ciclo.formatar(agora), "por": por,
               "sessao": (sessao or "").strip() or autoria.sessao_atual()}
    if nota:
        entrada["nota"] = nota
    doc["historico"] = (doc.get("historico", []) + [entrada])[-HISTORICO_MAXIMO:]


def _por(por):
    """Autor obrigatório (`por` ou KG_AGENTE); sem ele, AUTORIA_AUSENTE (nada de 'desconhecido' em escritas novas)."""
    return autoria.exigir(por)


# ------------------------------------------------------------------ operações

def _avisos_fontes(raiz, doc):
    """Avisos (formato DSL) das fontes do canvas apoiadas em código não commitado."""
    return [{"caminho": f"fontes[{i}]", "mensagem": m}
            for i, f in enumerate(doc.get("fontes", []) or []) for m in mod_fontes.avisos_nao_commitado([f], raiz)]


def validar(raiz, schema, documento, estrito=False, cid=None):
    """Valida sem gravar. Retorna os avisos; com `estrito`, os avisos editoriais viram erro (DSL_EDITORIAL_ESTRITO)."""
    corpo = dict(documento)
    if "fontes" in corpo:
        _normalizar_fontes(raiz, corpo["fontes"])
    avisos, _ = _validar(raiz, schema, corpo, cid=cid, estrito=estrito)
    return avisos


def criar(raiz, schema, documento, cid=None, fontes_extra=None, nos_extra=None, agora=None, por=None, nota=None,
          sessao=None, tarefa=None):
    agora = agora or ciclo.agora_dt()
    por = _por(por)
    if not isinstance(documento, dict):
        raise erro("DSL_ESQUEMA_INVALIDO", "o canvas deve ser um objeto JSON")
    corpo = copy.deepcopy(documento)
    for campo in CAMPOS_SISTEMA:
        if campo in corpo:
            raise ErroDSL("DSL_CAMPO_DO_SISTEMA", f"'{campo}' é atribuído pelo kg, não pelo agente", campo,
                          "Remova o campo; o id vai em --id e a revisão em --revisao")
    corpo.setdefault("versao", canvas_dsl.VERSAO)
    if fontes_extra:
        corpo["fontes"] = list(corpo.get("fontes", [])) + list(fontes_extra)
    if nos_extra:
        corpo["nos"] = list(dict.fromkeys(list(corpo.get("nos", [])) + list(nos_extra)))
    if "tags" in corpo:
        from .modelo import _tags
        corpo["tags"] = _tags(corpo["tags"])
    cid = cid or slug(corpo.get("titulo"))
    caminho = _caminho(raiz, cid)
    with trava(raiz):
        if caminho.exists():
            raise erro("CANVAS_JA_EXISTE", f"o canvas {cid!r} já existe", "Use 'kg canvas atualizar' com --revisao, ou outro --id")
        avisos, nos = _validar(raiz, schema, corpo, cid=cid)
        if "fontes" in corpo:
            corpo["fontes"] = _normalizar_fontes(raiz, corpo["fontes"])
        doc = dict(corpo)
        doc.update({"id": cid, "revisao": 1, "criadoEm": ciclo.formatar(agora), "atualizadoEm": ciclo.formatar(agora),
                    "criadoPor": por, "atualizadoPor": por})
        _vincular(doc, nos)
        for gancho in ANTES_DE_GRAVAR:
            gancho(raiz, schema, doc, None, agora, patch=None)
        _registrar(doc, agora, por, nota, sessao)
        _gravar(raiz, doc, [_evento("criar", doc, agora, por, sessao, tarefa)])
    return doc, avisos + _avisos_fontes(raiz, doc)


def campos_patch():
    return tuple(dict.fromkeys(PATCH_FIXOS + tuple(k for k in canvas_dsl.CAMPOS_TOPO if k not in ("versao",))))


def atualizar(raiz, schema, cid, patch, revisao, agora=None, por=None, nota=None, revisar=False, sessao=None,
              tarefa=None):
    """Aplica o patch (campos de topo substituídos por inteiro; null remove) com revisão otimista."""
    agora = agora or ciclo.agora_dt()
    por = _por(por)
    if not isinstance(patch, dict):
        raise erro("DSL_ESQUEMA_INVALIDO", "o patch deve ser um objeto JSON", "Envie só os campos que mudam")
    permitidos = campos_patch()
    for k in patch:
        if k in CAMPOS_SISTEMA:
            raise ErroDSL("DSL_CAMPO_DO_SISTEMA", f"'{k}' é atribuído pelo kg", k, "Remova o campo do patch")
        if k not in permitidos:
            raise ErroDSL("DSL_ESQUEMA_INVALIDO", f"campo desconhecido no patch: {k}", k,
                          f"Campos aceitos: {', '.join(permitidos)}")
    if revisao is None:
        raise erro("CANVAS_REVISAO_AUSENTE", "informe a revisão esperada", "Use --revisao <n> (veja 'kg canvas mostrar')")
    with trava(raiz):
        anterior = ler(raiz, cid)
        if anterior["revisao"] != revisao:
            raise _erro_conflito(raiz, cid, revisao, anterior)
        corpo = _corpo(anterior)
        for k, v in patch.items():
            if v is None:
                if k in canvas_dsl.OBRIGATORIOS_TOPO:
                    raise ErroDSL("DSL_ESQUEMA_INVALIDO", f"'{k}' é obrigatório e não pode ser removido", k)
                corpo.pop(k, None)
            else:
                corpo[k] = copy.deepcopy(v)
        if "tags" in patch and corpo.get("tags") is not None:
            from .modelo import _tags
            corpo["tags"] = _tags(corpo["tags"])
        avisos, nos = _validar(raiz, schema, corpo, cid=cid)
        if "fontes" in patch and corpo.get("fontes") is not None:
            corpo["fontes"] = _normalizar_fontes(raiz, corpo["fontes"])
        doc = dict(corpo)
        for k in CAMPOS_SISTEMA:
            if k in anterior:
                doc[k] = copy.deepcopy(anterior[k])
        if "nos" in patch or "fontes" in patch or revisar:
            if revisar and corpo.get("fontes"):
                corpo["fontes"] = doc["fontes"] = _normalizar_fontes(raiz, corpo["fontes"])
            _vincular(doc, nos)
        for gancho in ANTES_DE_GRAVAR:
            gancho(raiz, schema, doc, anterior, agora, patch=patch)
        if doc == anterior:
            return anterior, avisos, False
        _snapshot(raiz, anterior)  # spec armazenamento, "Instantâneos de revisão": conteúdo da anterior
        doc["revisao"] = anterior["revisao"] + 1
        doc["atualizadoEm"] = ciclo.formatar(agora)
        doc["atualizadoPor"] = por
        _registrar(doc, agora, por, nota or ("revisado" if revisar else None), sessao)
        _gravar(raiz, doc, [_evento("atualizar", doc, agora, por, sessao, tarefa, _campos_mudados(anterior, doc))])
    return doc, avisos + (_avisos_fontes(raiz, doc) if "fontes" in patch or revisar else []), True


def _erro_conflito(raiz, cid, revisao_pedida, atual, dica=None):
    """`CANVAS_REVISAO_CONFLITANTE` com o resumo do diff e os autores intermediários (spec "conflito com diff").

    Sem instantâneo da revisão pedida (canvas anterior à mudança), o erro traz só os autores: o diff usa o que existe.
    """
    from . import canvas_diff

    resumo = []
    try:
        resumo = canvas_diff.comparar(ler_revisao(raiz, cid, revisao_pedida), atual)["resumo"]
    except ErroDSL:
        pass
    return canvas_diff.ErroConflitoComDiff(
        f"revisão {revisao_pedida} desatualizada: a atual é {atual['revisao']}"
        + (f" ({', '.join(x['por'] for x in autores if x.get('por'))} mexeu depois)" if
           (autores := canvas_diff.autores_intermediarios(atual, revisao_pedida)) else ""),
        resumo, canvas_diff.autores_intermediarios(atual, revisao_pedida))


def remover(raiz, cid, revisao, por=None, sessao=None, tarefa=None, agora=None):
    por = _por(por)
    if revisao is None:
        raise erro("CANVAS_REVISAO_AUSENTE", "informe a revisão esperada", "Use --revisao <n>")
    with trava(raiz):
        doc = ler(raiz, cid)
        if doc["revisao"] != revisao:
            raise _erro_conflito(raiz, cid, revisao, doc, "Releia o canvas antes de removê-lo")
        evento = _evento("remover", doc, agora or ciclo.agora_dt(), por, sessao, tarefa)
        acrescentado = diario.acrescentar(diario.pasta(raiz), [evento])
        try:
            _caminho(raiz, cid).unlink()
            shutil.rmtree(dir_revisoes(raiz, cid), ignore_errors=True)
        except BaseException:
            acrescentado()
            raise
    return doc


def nos_citados(doc):
    """Ids de nós do grafo citados em qualquer parte do canvas (topo, cartões, blocos grafo/diagrama, alegações)."""
    citados = list(doc.get("nos", []))

    def visitar(v, chave=""):
        if isinstance(v, dict):
            if v.get("tipo") == "grafo" and isinstance(v.get("nos"), list):
                citados.extend(x for x in v["nos"] if isinstance(x, str))
            for k, x in v.items():
                if k in CAMPOS_SISTEMA or k == "fontes":
                    continue
                if k == "no" and isinstance(x, str):
                    citados.append(x)
                elif k == "nos" and chave == "alegacao" and isinstance(x, list):
                    citados.extend(i for i in x if isinstance(i, str))
                else:
                    visitar(x, "alegacao" if k == "alegacoes" else "")
        elif isinstance(v, list):
            for x in v:
                visitar(x, chave)
    visitar({k: v for k, v in doc.items() if k != "nos"})
    return [x for x in dict.fromkeys(citados) if canvas_dsl.ID_NO.match(x)]


def nos_do_grafo(raiz):
    """Nós do grafo por id, para calcular o apoio suspeito na leitura."""
    return {n["id"]: n for n in armazenamento.carregar(raiz)["nos"]}


def apoio_suspeito(doc, nos, agora=None):
    """Nós citados em `nos` do canvas cujo status efetivo é `suspeito`, com as divergências de cada um.

    Calculado na leitura (spec conhecimento-canvas/armazenamento, "Apoio suspeito do canvas"): não muda `estado`,
    revisão nem o arquivo do canvas."""
    agora = agora or ciclo.agora_dt()
    saida = []
    for nid in doc.get("nos", []):
        no = nos.get(nid)
        if no and ciclo.status_efetivo(no, agora) == "suspeito":
            saida.append({"id": nid, "titulo": no.get("titulo"), "divergencias": list(no["ciclo"].get("divergencias", []))})
    return saida


def resumo(doc, todos_docs=None, nos=None):
    """Resumo do índice; com os nós do grafo (`nos`), inclui `apoioSuspeito`."""
    r = {k: doc.get(k) for k in ("id", "titulo", "descricao", "revisao", "atualizadoEm", "atualizadoPor", "criadoPor")}
    r["tags"] = doc.get("tags", [])
    r["nos"] = doc.get("nos", [])
    r["citados"] = nos_citados(doc)
    r["estado"] = doc.get("estado", "atual")
    if doc.get("divergencias"):
        r["divergencias"] = doc["divergencias"]
    if nos is not None:
        r["apoioSuspeito"] = apoio_suspeito(doc, nos)
    r["secoes"] = len(doc.get("secoes", []))
    if doc.get("trilha"):
        trilha = doc["trilha"]
        r["tipo"] = "trilha"
        r["trilha"] = {
            "publico": trilha["publico"], "dominio": trilha.get("dominio"),
            "passos": len(trilha["passos"]),
            "minutos": sum(p.get("minutos", 0) for p in trilha["passos"]),
        }
        if todos_docs is not None:
            por_id = {d.get("id"): d for d in todos_docs}
            r["passosCanvasDesatualizados"] = [
                {"passo": i + 1, "canvas": p["canvas"]}
                for i, p in enumerate(trilha["passos"])
                if p.get("canvas") in por_id and por_id[p["canvas"]].get("estado") == "desatualizado"
            ]
    if todos_docs is not None:
        r["trilhasReferenciando"] = [
            {"id": trilha["id"], "titulo": trilha["titulo"]}
            for trilha in todos_docs if trilha.get("trilha") and any(
                passo.get("canvas") == doc.get("id")
                for passo in trilha["trilha"]["passos"])
        ]
    for extra in RESUMO_EXTRA:
        extra(r, doc, todos_docs)
    return r


def listar(raiz, no=None, tags=None):
    docs = todos(raiz)
    nos = nos_do_grafo(raiz)
    saida = []
    for d in docs:
        referencia_trilha = d.get("trilha") and any(p.get("no") == no for p in d["trilha"]["passos"])
        if no and no not in nos_citados(d) and not referencia_trilha:
            continue
        if tags and not set(tags) & set(d.get("tags", [])):
            continue
        saida.append(resumo(d, docs, nos))
    saida.sort(key=lambda r: (r.get("atualizadoEm") or "", r["id"]), reverse=True)
    return saida


def canvases_do_no(raiz, no_id):
    return [{"id": r["id"], "titulo": r["titulo"], "estado": r["estado"], "revisao": r["revisao"]}
            for r in listar(raiz, no=no_id)]


def verificar(raiz, agora=None):
    """Recalcula fontes locais e impressões dos nós; marca desatualizados (fonte ou nó alterado, nó removido ou fundido)
    e relocaliza blocos movidos. `apoioSuspeito` lista os canvases que citam nós sob suspeita e `citamConsolidados` os
    que citam nós absorvidos por uma síntese de tarefa (`consolidadoEm`); os dois são só informativos (não mudam estado
    nem arquivo)."""
    from .modelo import destino_fusao

    relatorio = {"desatualizados": [], "movidas": [], "indisponiveis": [], "atuais": 0, "apoioSuspeito": [],
                 "citamConsolidados": []}
    with trava(raiz):
        grafo = armazenamento.carregar(raiz)
        nos = {n["id"]: n for n in grafo["nos"]}
        docs = todos(raiz)
        canvases = {d["id"]: d for d in docs}
        for doc in docs:
            antes = serializar(doc)
            divergencias = []
            for f in doc.get("fontes", []):
                estado, novas = mod_fontes.verificar(raiz, f)
                rotulo = f"{f.get('repo', 'workspace')}:{f.get('caminho', '')}"
                if estado == "movida":
                    f["linhas"] = novas
                    relatorio["movidas"].append({"id": doc["id"], "fonte": rotulo, "linhas": novas})
                if estado in ("ok", "movida"):
                    mod_fontes.confirmar_commit(raiz, f)
                elif estado in ("alterada", "removida"):
                    divergencias.append(f"fonte {estado}: {rotulo}")
                elif estado == "indisponivel":
                    relatorio["indisponiveis"].append({"id": doc["id"], "fonte": rotulo})
            for nid in doc.get("nos", []):
                if nid not in nos:
                    divergencias.append(f"nó removido: {nid}")
                elif doc.get("impressoes", {}).get(nid) != impressao_no(nos[nid]):
                    divergencias.append(f"nó alterado: {nid}")
            # nó fundido citado em qualquer parte (topo, blocos grafo, cartões, alegações): o canvas aponta o mantido
            for nid in nos_citados(doc):
                destino = destino_fusao(nos, nid)
                if destino:
                    divergencias.append(f"nó fundido: {nid} → {destino} (troque a referência pelo nó mantido)")
            for i, passo in enumerate((doc.get("trilha") or {}).get("passos", []), 1):
                if "canvas" in passo:
                    alvo = canvases.get(passo["canvas"])
                    if not alvo:
                        divergencias.append(f"passo {i}: canvas removido: {passo['canvas']}")
                    elif passo.get("secao") and passo["secao"] not in {
                            s.get("id") for s in alvo.get("secoes", []) if isinstance(s, dict)}:
                        divergencias.append(f"passo {i}: seção removida: {passo['secao']} ({passo['canvas']})")
                elif "no" in passo:
                    no = nos.get(passo["no"])
                    if not no:
                        divergencias.append(f"passo {i}: nó removido: {passo['no']}")
                    elif ciclo.status_efetivo(no, agora) == "obsoleto":
                        divergencias.append(f"passo {i}: nó obsoleto: {passo['no']}")
            if divergencias:
                doc["estado"] = "desatualizado"
                doc["divergencias"] = divergencias
                relatorio["desatualizados"].append({"id": doc["id"], "divergencias": divergencias})
            else:
                doc["estado"] = "atual"
                doc.pop("divergencias", None)
                relatorio["atuais"] += 1
            if serializar(doc) != antes:
                depois = json.loads(antes)
                evento = _evento("manutencao", doc, agora or ciclo.agora_dt(), autoria.autor(None), None,
                                 campos=_campos_mudados(depois, doc))
                _gravar(raiz, doc, [evento])
            suspeitos = apoio_suspeito(doc, nos, agora)
            if suspeitos:
                relatorio["apoioSuspeito"].append({"id": doc["id"], "nos": suspeitos})
            consolidados = [{"id": nid, "consolidadoEm": nos[nid]["consolidadoEm"]} for nid in nos_citados(doc)
                            if nid in nos and nos[nid].get("consolidadoEm")]
            if consolidados:
                relatorio["citamConsolidados"].append({"id": doc["id"], "nos": consolidados})
    return relatorio


# extensões que dependem do armazenamento (documentação profunda)
from . import canvas_deep  # noqa: E402

ANTES_DE_GRAVAR.append(canvas_deep.antes_de_gravar)
RESUMO_EXTRA.append(canvas_deep.resumo_extra)
