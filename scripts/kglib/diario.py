"""Diário de mudanças: um evento por item afetado em cada escrita (spec grafo-conhecimento/diario).

Arquivos mensais `data/<projeto>/diario/<AAAA-MM>.jsonl`, uma linha JSON por evento, só com acréscimos. O evento guarda
só NOMES de campos, nunca valores. A gravação acontece dentro da mesma trava e da mesma troca atômica do grafo (ou do
canvas): o evento é acrescentado com fsync depois que o novo conteúdo já está em disco temporário e antes da troca; se a
troca falhar, o evento é desfeito. Escrita que falha antes não deixa evento.

Ponto único de extensão para escritas derivadas (ex.: suspeita propagada): qualquer `armazenamento.transacao` gera os
eventos pela diferença entre o grafo antes e depois (`eventos_da_diferenca`); o item que não é o alvo direto da operação
sai como `manutencao` (ou `obsoletar`). Escritas fora do grafo chamam `acrescentar` com eventos de `evento()`.
"""

from collections import Counter
import fcntl
import json
import os
import re

from . import ErroKG
from . import armazenamento, autoria, ciclo
from .canvas_dsl import ErroDSL

OPERACOES = ("criar", "atualizar", "ligar", "revalidar", "obsoletar", "remover", "manutencao")
NATUREZAS = ("no", "aresta", "canvas")
SEM_DOMINIO = "sem-dominio"
NOME_MES = re.compile(r"^\d{4}-\d{2}\.jsonl$")
DURACAO = re.compile(r"^(\d+)\s*([hdw])$", re.IGNORECASE)
UNIDADE = {"h": 3600, "d": 86400, "w": 7 * 86400}

# bookkeeping que não vira "campo alterado": histórico, carimbos e contadores do ciclo
_CICLO_CAMPOS = ("status", "nivel", "divergencias")
_PROVENIENCIA = ("origem", "procedencia")


def pasta(raiz=None):
    return armazenamento.dir_conhecimento(raiz) / "diario"


# ------------------------------------------------------------------ gravação

def evento(operacao, id_, natureza, em, por=None, sessao=None, tarefa=None, campos=None, resultado=None):
    """Um evento do diário (chaves ausentes quando não se aplicam)."""
    e = {"em": em, "operacao": operacao, "id": id_, "natureza": natureza}
    if por:
        e["por"] = por
    if sessao:
        e["sessao"] = sessao
    if tarefa:
        e["tarefa"] = tarefa
    if campos is not None:
        e["campos"] = list(campos)
    if resultado:
        e["resultado"] = resultado
    return e


def _linha(e):
    return json.dumps(e, ensure_ascii=False, separators=(",", ":")) + "\n"


def acrescentar(diretorio, eventos):
    """Acrescenta os eventos (arquivo do mês de cada `em`) com fsync, sob a trava do diário.

    `diretorio` é a pasta `diario/`. Devolve uma função `desfazer()` que apara o que foi acrescentado (usada se a troca
    do arquivo principal falhar depois). Em falha no meio da gravação, apara e propaga."""
    if not eventos:
        return lambda: None
    diretorio.mkdir(parents=True, exist_ok=True)
    por_mes = {}
    for e in eventos:
        por_mes.setdefault(e["em"][:7], []).append(_linha(e))
    feitos = []  # (caminho, tamanho antes, tamanho depois)
    with open(diretorio / ".diario.lock", "w") as trava:
        fcntl.flock(trava, fcntl.LOCK_EX)
        try:
            for mes in sorted(por_mes):
                caminho = diretorio / f"{mes}.jsonl"
                dados = "".join(por_mes[mes]).encode("utf-8")
                fd = os.open(caminho, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
                try:
                    antes = os.fstat(fd).st_size
                    feitos.append((caminho, antes, antes + len(dados)))
                    os.write(fd, dados)
                    os.fsync(fd)
                finally:
                    os.close(fd)
        except BaseException:
            _aparar(diretorio, feitos)
            raise
        finally:
            fcntl.flock(trava, fcntl.LOCK_UN)
    return lambda: _aparar(diretorio, feitos)


def _aparar(diretorio, feitos):
    """Remove o que foi acrescentado, se mais nada foi escrito depois (nunca corta linhas de outro escritor)."""
    with open(diretorio / ".diario.lock", "w") as trava:
        fcntl.flock(trava, fcntl.LOCK_EX)
        try:
            for caminho, antes, depois in reversed(feitos):
                try:
                    if caminho.stat().st_size == depois:
                        os.truncate(caminho, antes)
                        if antes == 0:
                            caminho.unlink()
                except OSError:
                    pass
        finally:
            fcntl.flock(trava, fcntl.LOCK_UN)


def _por_sessao(ctx):
    por = ctx.get("por") or autoria.autor(None)
    sessao = ctx.get("sessao") or autoria.sessao_atual()
    return por, sessao


def _por_id(grafo):
    return {**{n["id"]: ("no", n) for n in grafo.get("nos", [])},
            **{a["id"]: ("aresta", a) for a in grafo.get("arestas", [])}}


def _campos_alterados(antes, depois, operacao):
    campos = [k for k in sorted(set(antes) | set(depois))
              if k not in ("ciclo", "id") + _PROVENIENCIA and antes.get(k) != depois.get(k)]
    ca, cd = antes.get("ciclo") or {}, depois.get("ciclo") or {}
    campos += [k for k in _CICLO_CAMPOS if ca.get(k) != cd.get(k)]
    if operacao == "revalidar" and ca.get("validadoEm") != cd.get("validadoEm"):
        campos.append("validadoEm")
    if not campos and any(antes.get(k) != depois.get(k) for k in _PROVENIENCIA):
        campos.append("origem")
    return campos


def eventos_da_diferenca(antes, depois, ctx, em):
    """Eventos (um por item) da diferença entre dois grafos.

    `ctx`: operacao (padrão dos itens alterados), por, sessao, tarefa, alvo (id tocado diretamente; os demais itens
    alterados são escrita derivada), resultado (revalidações), substituicoes ({id antigo: id novo}, p.ex. retipar)."""
    por, sessao = _por_sessao(ctx)
    tarefa = ctx.get("tarefa")
    padrao = ctx.get("operacao") or "manutencao"
    alvo = ctx.get("alvo")
    subst = ctx.get("substituicoes") or {}
    a, d = _por_id(antes), _por_id(depois)
    saida = []

    def novo(op, id_, nat, campos=None, resultado=None):
        saida.append(evento(op, id_, nat, em, por, sessao, tarefa, campos, resultado))

    for id_ in sorted(set(a) | set(d)):
        if id_ in subst and id_ in a and id_ not in d:
            continue  # trocado de id: o evento sai no id novo
        if id_ not in a:
            nat, item = d[id_]
            antigo = next((k for k, v in subst.items() if v == id_), None)
            if antigo and antigo in a:
                novo(padrao, id_, nat, _campos_alterados(a[antigo][1], item, padrao))
            else:
                novo("criar" if nat == "no" else "ligar", id_, nat)
        elif id_ not in d:
            novo("remover", id_, a[id_][0])
        else:
            nat, item = d[id_]
            direto = alvo is None or id_ == alvo
            op = padrao if direto else "manutencao"
            if (item.get("ciclo") or {}).get("status") == "obsoleto" and (a[id_][1].get("ciclo") or {}).get("status") != "obsoleto" \
                    and not (direto and padrao == "revalidar"):
                op = "obsoletar"
            campos = _campos_alterados(a[id_][1], item, op)
            if campos:
                novo(op, id_, nat, campos, ctx.get("resultado") if id_ == alvo and op == "revalidar" else None)
    return saida


# ------------------------------------------------------------------ período e leitura

def _erro_periodo(valor, campo):
    return ErroDSL("DIARIO_PERIODO_INVALIDO", f"período inválido em '{campo}': {valor!r}", campo,
                   "Use uma duração (24h, 7d, 2w) ou uma data ISO (2026-11-20 ou 2026-11-20T09:00:00Z)")


def parse_periodo(valor, campo="desde", agora=None, fim=False):
    """Duração (`24h`, `7d`, `2w`) relativa a agora, ou data ISO. Data sem hora em `ate` vale até o fim do dia."""
    if valor in (None, ""):
        return None
    valor = str(valor).strip()
    m = DURACAO.match(valor)
    if m:
        from datetime import timedelta
        return (agora or ciclo.agora_dt()) - timedelta(seconds=int(m.group(1)) * UNIDADE[m.group(2).lower()])
    try:
        dt = ciclo.parse_data(valor)
    except ErroKG:
        raise _erro_periodo(valor, campo)
    if fim and re.fullmatch(r"\d{4}-\d{2}-\d{2}", valor):
        from datetime import timedelta
        dt += timedelta(days=1)
    return dt


def _arquivos(diretorio, desde, ate):
    if not diretorio.is_dir():
        return []
    minimo = desde.strftime("%Y-%m") if desde else ""
    maximo = ate.strftime("%Y-%m") if ate else "9999-99"
    return sorted(p for p in diretorio.iterdir() if NOME_MES.match(p.name) and minimo <= p.stem <= maximo)


def ler_eventos(diretorio, desde=None, ate=None):
    """Eventos do período, em ordem cronológica (empate: ordem de gravação). Linhas ilegíveis são ignoradas."""
    eventos = []
    for arquivo in _arquivos(diretorio, desde, ate):
        for linha in arquivo.read_text(encoding="utf-8").splitlines():
            try:
                e = json.loads(linha)
            except json.JSONDecodeError:
                continue
            if not isinstance(e, dict) or not isinstance(e.get("em"), str) or "id" not in e:
                continue
            try:
                quando = ciclo.parse_data(e["em"])
            except ErroKG:
                continue
            if (desde and quando < desde) or (ate and quando >= ate):
                continue
            eventos.append(e)
    eventos.sort(key=lambda e: e["em"])  # estável: preserva a ordem de gravação no empate
    return eventos


# ------------------------------------------------------------------ consulta e resumo

def _lista(valor):
    if valor is None:
        return None
    if isinstance(valor, str):
        valor = [valor]
    itens = []
    for v in valor:
        itens.extend(p.strip() for p in str(v).split(",") if p.strip())
    return itens or None


def _contexto(dir_dados):
    """Grafo e canvases atuais do projeto (para domínio, tipo e `removido`)."""
    try:
        grafo = json.loads((dir_dados / "graph.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        grafo = {}
    nos = {n["id"]: n for n in grafo.get("nos", [])}
    arestas = {a["id"]: a for a in grafo.get("arestas", [])}
    canvases = {}
    pasta_canvas = dir_dados / "canvas"
    if pasta_canvas.is_dir():
        for p in pasta_canvas.glob("*.json"):
            try:
                canvases[p.stem] = json.loads(p.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                canvases[p.stem] = {}
    return nos, arestas, canvases


def _dominios_do_evento(e, nos, arestas, canvases):
    nat, id_ = e.get("natureza"), e.get("id")
    if nat == "no":
        ids = [id_]
    elif nat == "aresta":
        a = arestas.get(id_)
        ids = [a["origem"], a["destino"]] if a else id_.split("|")[::2]
    else:
        ids = list((canvases.get(id_) or {}).get("nos") or [])
    doms = {(nos[i].get("dominio") or SEM_DOMINIO) for i in ids if i in nos}
    return doms


def _existe(e, nos, arestas, canvases):
    nat, id_ = e.get("natureza"), e.get("id")
    return id_ in {"no": nos, "aresta": arestas, "canvas": canvases}.get(nat, {})


def consultar(dir_dados, p=None, agora=None):
    """Mudanças do período: {periodo, eventos, resumo}. Filtros: desde, ate, dominio, tarefa, por, natureza, operacao."""
    p = p or {}
    agora = agora or ciclo.agora_dt()
    desde = parse_periodo(p.get("desde"), "desde", agora)
    ate = parse_periodo(p.get("ate"), "ate", agora, fim=True)
    if desde and ate and desde >= ate:
        raise ErroDSL("DIARIO_PERIODO_INVALIDO", "'desde' deve ser anterior a 'ate'", "desde", "Troque os limites do período")
    naturezas, operacoes = _lista(p.get("natureza")), _lista(p.get("operacao"))
    for valor, validos, campo in ((naturezas, NATUREZAS, "natureza"), (operacoes, OPERACOES, "operacao")):
        for v in valor or []:
            if v not in validos:
                raise ErroDSL("DIARIO_FILTRO_INVALIDO", f"{campo} desconhecida: {v!r}", campo, f"Use: {', '.join(validos)}")
    dominios, tarefas, autores = _lista(p.get("dominio")), _lista(p.get("tarefa")), _lista(p.get("por"))
    nos, arestas, canvases = _contexto(dir_dados)
    eventos = []
    for e in ler_eventos(dir_dados / "diario", desde, ate):
        if naturezas and e.get("natureza") not in naturezas:
            continue
        if operacoes and e.get("operacao") not in operacoes:
            continue
        if tarefas and e.get("tarefa") not in tarefas:
            continue
        if autores and e.get("por") not in autores:
            continue
        if dominios and not set(dominios) & _dominios_do_evento(e, nos, arestas, canvases):
            continue
        eventos.append(e)
    return {"periodo": {"desde": ciclo.formatar(desde) if desde else None, "ate": ciclo.formatar(ate) if ate else None},
            "eventos": eventos, "resumo": resumir(eventos, nos, arestas, canvases)}


def resumir(eventos, nos, arestas, canvases):
    por_operacao, por_natureza, por_tipo, por_dominio = Counter(), Counter(), Counter(), Counter()
    itens = {}
    for e in eventos:
        por_operacao[e["operacao"]] += 1
        por_natureza[e.get("natureza")] += 1
        chave = (e.get("natureza"), e["id"])
        item = itens.setdefault(chave, {"id": e["id"], "natureza": e.get("natureza"), "operacoes": [], "eventos": 0,
                                        "ultimo": e["em"]})
        item["eventos"] += 1
        item["ultimo"] = e["em"]
        if e["operacao"] not in item["operacoes"]:
            item["operacoes"].append(e["operacao"])
        if e.get("natureza") == "no":
            por_tipo[e["id"].split(":", 1)[0]] += 1
        for d in _dominios_do_evento(e, nos, arestas, canvases):
            por_dominio[d] += 1
    for (nat, id_), item in itens.items():
        item["removido"] = not _existe({"natureza": nat, "id": id_}, nos, arestas, canvases)
    return {"total": len(eventos), "porOperacao": dict(sorted(por_operacao.items())),
            "porNatureza": dict(sorted(por_natureza.items())), "porTipo": dict(sorted(por_tipo.items())),
            "porDominio": dict(sorted(por_dominio.items())),
            "itens": sorted(itens.values(), key=lambda i: (i["ultimo"], i["id"]), reverse=True)}
