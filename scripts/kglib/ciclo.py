"""Ciclo de vida: expiração, revalidação e consolidação por níveis."""

from datetime import datetime, timedelta, timezone
import os

from . import ErroKG

STATUS = ("ativo", "vencido", "suspeito", "obsoleto")
RESULTADOS = ("inalterado", "alterado", "invalido")
# Causas de uma suspeita propagada (gravadas em ciclo.suspeitoPor). Só a de fonte é retirável: se a origem se confirma
# `inalterado`, foi alarme falso; quando a origem mudou de fato, só a revalidação do próprio dependente tira a suspeita.
CAUSA_FONTE = "fonte alterada"
CAUSAS_PROPAGACAO = (CAUSA_FONTE, "revalidado alterado", "revalidado invalido", "conteúdo atualizado")
DIRECOES_PROPAGACAO = ("origem", "destino", "ambos")
# Qual extremidade fica suspeita quando a outra muda (spec ciclo-de-vida, "Propagação de suspeita a dependentes").
PROPAGACAO_PADRAO = {t: "origem" for t in ("depende-de", "implementa", "aplica-regra", "decidido-por", "consome", "chama")}
# Relações genéricas demais para passar a suspeita ao nó vizinho (a aresta em si sempre fica suspeita).
SEM_PROPAGACAO = ("relacionado-a", "parte-de")
PROFUNDIDADE_PADRAO = 1
PREFIXO_DEPENDENCIA = "dependencia: "


def agora_dt():
    env = os.environ.get("KG_AGORA")
    if env:
        return parse_data(env)
    return datetime.now(timezone.utc).replace(microsecond=0)


def formatar(dt):
    return dt.astimezone(timezone.utc).replace(microsecond=0).strftime("%Y-%m-%dT%H:%M:%SZ")


def agora_iso():
    return formatar(agora_dt())


def parse_data(texto):
    try:
        dt = datetime.fromisoformat(texto.replace("Z", "+00:00"))
    except (ValueError, AttributeError):
        raise ErroKG(f"data inválida: {texto!r}")
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=timezone.utc)
    return dt


def _cfg(schema):
    return schema["ciclo"]


def nivel_maximo(schema):
    return len(_cfg(schema)["intervalosDias"]) - 1


def intervalo(schema, nivel):
    return timedelta(days=_cfg(schema)["intervalosDias"][nivel])


def novo_ciclo(schema, agora=None):
    agora = agora or agora_dt()
    return {
        "criadoEm": formatar(agora),
        "validadoEm": formatar(agora),
        "proximaRevisao": formatar(agora + intervalo(schema, 0)),
        "nivel": 0,
        "sequenciaEstavel": 0,
        "revisoes": 0,
        "status": "ativo",
        "historico": [],
    }


def esta_vencido(item, agora=None):
    c = item["ciclo"]
    if c["status"] == "obsoleto":
        return False
    return parse_data(c["proximaRevisao"]) <= (agora or agora_dt())


def status_efetivo(item, agora=None):
    c = item["ciclo"]
    if c["status"] in ("obsoleto", "suspeito"):
        return c["status"]
    return "vencido" if esta_vencido(item, agora) else "ativo"


def _registrar(item, schema, agora, resultado, por, nota, sessao=None):
    c = item["ciclo"]
    entrada = {"em": formatar(agora), "resultado": resultado}
    if por:
        entrada["por"] = por
    if sessao:
        entrada["sessao"] = sessao
    if nota:
        entrada["nota"] = nota
    c["historico"] = (c.get("historico", []) + [entrada])[-_cfg(schema)["historicoMaximo"]:]


def registrar_historico(item, schema, agora, resultado, por=None, nota=None, sessao=None):
    """Só acrescenta a entrada ao histórico, sem mexer em nível, status, divergências nem próxima revisão."""
    _registrar(item, schema, agora, resultado, por, nota, sessao)


def revalidar(item, resultado, schema, agora=None, por=None, nota=None, sessao=None):
    """Aplica a regra de consolidação ao bloco `ciclo` do item (nó ou aresta)."""
    if resultado not in RESULTADOS:
        raise ErroKG(f"resultado inválido: {resultado!r} (use {', '.join(RESULTADOS)})")
    agora = agora or agora_dt()
    c = item["ciclo"]
    c["revisoes"] = c.get("revisoes", 0) + 1
    c["validadoEm"] = formatar(agora)

    if resultado == "inalterado":
        c["sequenciaEstavel"] = c.get("sequenciaEstavel", 0) + 1
        if c["sequenciaEstavel"] >= _cfg(schema)["revisoesParaPromover"]:
            if c["nivel"] < nivel_maximo(schema):
                c["nivel"] += 1
            c["sequenciaEstavel"] = 0
    elif resultado == "alterado":
        c["nivel"] = max(0, c["nivel"] - _cfg(schema)["rebaixamentoPorAlteracao"])
        c["sequenciaEstavel"] = 0

    if resultado == "invalido":
        c["status"] = "obsoleto"
    else:
        c["status"] = "ativo"
        c["proximaRevisao"] = formatar(agora + intervalo(schema, c["nivel"]))
        c.pop("divergencias", None)
    # revalidado: qualquer suspeita propagada a este item foi resolvida pelo agente (a retirada não o toca mais)
    c.pop("suspeitoPor", None)
    c.pop("statusAntesSuspeita", None)
    _registrar(item, schema, agora, resultado, por, nota, sessao)


def divergencias_proprias(item):
    """Divergências do próprio item (fontes), sem as `dependencia: <id>` vindas de propagação."""
    return [d for d in item["ciclo"].get("divergencias", []) if not d.startswith(PREFIXO_DEPENDENCIA)]


def marcar_suspeito(item, divergencias, agora=None):
    """Suspeita por fonte própria: troca as divergências de fonte e preserva as `dependencia: <id>` já registradas."""
    c = item["ciclo"]
    if c["status"] == "obsoleto":
        return False
    agora = agora or agora_dt()
    herdadas = [d for d in c.get("divergencias", []) if d.startswith(PREFIXO_DEPENDENCIA)]
    c["status"] = "suspeito"
    c["proximaRevisao"] = formatar(agora)
    c["divergencias"] = list(divergencias) + [d for d in herdadas if d not in divergencias]
    return True


# ------------------------------------------------------------------ propagação de suspeita

def config_propagacao(schema):
    """(mapa tipo → extremidade que fica suspeita, profundidade): `ciclo.propagacao` do schema ou o padrão embutido."""
    cfg = (schema or {}).get("ciclo") or {}
    mapa = cfg.get("propagacao")
    mapa = dict(PROPAGACAO_PADRAO) if mapa is None else dict(mapa)
    return mapa, cfg.get("profundidadePropagacao", PROFUNDIDADE_PADRAO)


def erros_config_propagacao(schema):
    """Erros de `ciclo.propagacao` e `ciclo.profundidadePropagacao` (ausentes = padrão)."""
    cfg = (schema or {}).get("ciclo") or {}
    erros = []
    if "propagacao" in cfg:
        mapa = cfg["propagacao"]
        if not isinstance(mapa, dict):
            return ["schema: ciclo.propagacao deve ser um objeto {tipoRelacao: origem|destino|ambos}"]
        tipos = (schema or {}).get("tiposRelacao") or []
        for tipo, direcao in mapa.items():
            if tipo not in tipos:
                erros.append(f"schema: ciclo.propagacao: tipo de relação desconhecido: {tipo!r}. Válidos: {', '.join(tipos)}")
            elif tipo in SEM_PROPAGACAO:
                erros.append(f"schema: ciclo.propagacao: '{tipo}' não propaga suspeita para nós; remova-o")
            elif direcao not in DIRECOES_PROPAGACAO:
                erros.append(f"schema: ciclo.propagacao.{tipo}: direção inválida {direcao!r} "
                             f"(use {', '.join(DIRECOES_PROPAGACAO)})")
    if "profundidadePropagacao" in cfg:
        p = cfg["profundidadePropagacao"]
        if isinstance(p, bool) or not isinstance(p, int) or p < 0:
            erros.append(f"schema: ciclo.profundidadePropagacao deve ser um inteiro >= 0 (recebido {p!r})")
    return erros


def ids_suspeito_por(item):
    """Ids das origens das suspeitas propagadas ao item."""
    return [e.get("id") for e in item["ciclo"].get("suspeitoPor", []) if isinstance(e, dict)]


def _suspeitar(item, origem_id, agora, por, sessao, causa):
    """Marca um item como suspeito por dependência de `origem_id`; False se nada mudou (obsoleto, ou já marcado por
    essa origem com causa igualmente forte).

    O registro fica em `ciclo.suspeitoPor` ({id, causa, em, por?, sessao?}) e na divergência `dependencia: <id>`; não
    escreve no histórico (não é revalidação). Preserva nível, sequência estável e próxima revisão e guarda o status
    anterior para a retirada. Uma suspeita retirável (fonte alterada) vira não retirável se a origem se confirmar
    alterada."""
    c = item["ciclo"]
    if c["status"] == "obsoleto":
        return False
    entrada = {"id": origem_id, "causa": causa, "em": formatar(agora)}
    if por:
        entrada["por"] = por
    if sessao:
        entrada["sessao"] = sessao
    lista = c.get("suspeitoPor", [])
    existente = next((e for e in lista if e.get("id") == origem_id), None)
    if existente:
        if existente.get("causa") != CAUSA_FONTE or causa == CAUSA_FONTE:
            return False
        lista[lista.index(existente)] = entrada
        return True
    if c["status"] != "suspeito":
        c["statusAntesSuspeita"] = c["status"]
        c["status"] = "suspeito"
    elif not lista and not divergencias_proprias(item) and "statusAntesSuspeita" not in c:
        # suspeito legado, sem divergência que o explique: a retirada não pode torná-lo ativo
        c["statusAntesSuspeita"] = "suspeito"
    c["suspeitoPor"] = lista + [entrada]
    texto = PREFIXO_DEPENDENCIA + origem_id
    if texto not in c.get("divergencias", []):
        c["divergencias"] = c.get("divergencias", []) + [texto]
    return True


def propagar_suspeita(grafo, origem_id, schema, agora=None, por=None, sessao=None, causa=CAUSA_FONTE,
                      arestas_da_origem=True):
    """Propaga a suspeita de `origem_id` (nó que mudou) às arestas que tocam cada nó alcançado e aos nós dependentes.

    Anda até `ciclo.profundidadePropagacao` saltos; só passa ao nó vizinho pelas relações de `ciclo.propagacao`, na
    direção configurada; itens obsoletos são ignorados. `causa` (uma de CAUSAS_PROPAGACAO) decide se a suspeita pode ser
    retirada depois. `arestas_da_origem=False` não marca as arestas da própria origem (usado quando elas vão virar
    obsoletas). Devolve os ids marcados agora, na ordem em que foram marcados."""
    if causa not in CAUSAS_PROPAGACAO:
        raise ErroKG(f"causa de propagação inválida: {causa!r}")
    agora = agora or agora_dt()
    mapa, profundidade = config_propagacao(schema)
    nos = {n["id"]: n for n in grafo["nos"]}
    marcados, visitados, fronteira = [], {origem_id}, [origem_id]
    for _ in range(profundidade):
        proxima = []
        for nid in fronteira:
            for a in grafo["arestas"]:
                if nid not in (a["origem"], a["destino"]) or a["ciclo"]["status"] == "obsoleto":
                    continue
                da_origem = origem_id in (a["origem"], a["destino"])
                if (arestas_da_origem or not da_origem) and _suspeitar(a, origem_id, agora, por, sessao, causa):
                    marcados.append(a["id"])
                direcao = mapa.get(a["tipo"]) if a["tipo"] not in SEM_PROPAGACAO else None
                if a["destino"] == nid:
                    vizinho, passa = a["origem"], direcao in ("origem", "ambos")
                else:
                    vizinho, passa = a["destino"], direcao in ("destino", "ambos")
                if not passa or vizinho in visitados or vizinho not in nos:
                    continue
                visitados.add(vizinho)
                if nos[vizinho]["ciclo"]["status"] == "obsoleto":
                    continue
                if _suspeitar(nos[vizinho], origem_id, agora, por, sessao, causa):
                    marcados.append(vizinho)
                proxima.append(vizinho)
        fronteira = proxima
    return marcados


def retirar_suspeita(grafo, origem_id):
    """A origem se confirmou (`inalterado`): desfaz o alarme falso, isto é, tira `dependencia: <origem>` dos itens
    que ela marcou por fonte alterada (CAUSA_FONTE). Suspeitas de origem que mudou de fato (revalidada `alterado`/
    `invalido` ou com conteúdo atualizado) ficam até o próprio dependente ser revalidado.

    O item sem outra divergência volta ao status anterior à propagação (o prazo segue valendo por `status_efetivo`;
    um suspeito legado continua suspeito). Itens revalidados depois da propagação já não têm `suspeitoPor` e ficam
    como estão. Não escreve histórico. Devolve os ids que perderam a suspeita propagada."""
    texto = PREFIXO_DEPENDENCIA + origem_id
    retirados = []
    for item in grafo["nos"] + grafo["arestas"]:
        c = item["ciclo"]
        lista = c.get("suspeitoPor", [])
        if not any(e.get("id") == origem_id and e.get("causa") == CAUSA_FONTE for e in lista):
            continue
        c["suspeitoPor"] = [e for e in lista if e.get("id") != origem_id]
        c["divergencias"] = [d for d in c.get("divergencias", []) if d != texto]
        if not c["suspeitoPor"]:
            c.pop("suspeitoPor")
        if not c["divergencias"]:
            c.pop("divergencias")
            if c["status"] == "suspeito":
                c["status"] = c.get("statusAntesSuspeita") if c.get("statusAntesSuspeita") in ("ativo", "vencido", "suspeito") \
                    else "ativo"
        if "suspeitoPor" not in c:
            c.pop("statusAntesSuspeita", None)
        retirados.append(item["id"])
    return retirados
