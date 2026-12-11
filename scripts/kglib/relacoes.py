"""Sugestão do tipo de uma relação (spec grafo-conhecimento/modelo, "Sugestão de tipo de relação").

Determinística e sem dependências: combina três sinais normalizados em [0,1]

    confianca = 0.5 * tabela + 0.35 * verbo + 0.15 * frequencia

- tabela: o par de tipos de nó (origem, destino) costuma implicar um tipo de relação (serviço → tabela = persiste-em);
- verbo: verbos da descrição, em PT e EN, comparados pelo radical (`busca.radical`) e por prefixo;
- frequencia: parcela das arestas não genéricas do próprio grafo, para o mesmo par de tipos de nó, que usa o tipo.

Quando o verbo indica o sentido inverso ("é publicado por"), a sugestão é calculada com origem e destino trocados e
vem marcada com `inverter: True`: o tipo só vale ligando destino → origem.
"""

from collections import Counter

from . import busca

GENERICO = "relacionado-a"
SEM_VERBO_MAXIMO = 0.59  # sem verbo na descrição o candidato nunca chega ao limiar
LIMIAR = 0.6          # aviso ao ligar e anotação na leitura
MINIMO_LISTA = 0.2    # abaixo disto o candidato nem aparece em `sugestoesTipo`
MAXIMO = 3
PESOS = {"tabela": 0.5, "verbo": 0.35, "frequencia": 0.15}

# (tipo do nó de origem, tipo do nó de destino) -> {tipo de relação: força do sinal}. "*" casa qualquer tipo.
TABELA = {
    ("servico", "tabela"): {"persiste-em": 1.0},
    ("modulo", "tabela"): {"persiste-em": 0.8},
    ("fluxo", "tabela"): {"persiste-em": 0.6},
    ("arquivo", "tabela"): {"persiste-em": 0.6},
    ("endpoint", "tabela"): {"persiste-em": 0.7},
    ("servico", "evento"): {"publica": 0.6, "consome": 0.6},
    ("modulo", "evento"): {"publica": 0.6, "consome": 0.6},
    ("fluxo", "evento"): {"publica": 0.5, "consome": 0.5},
    ("endpoint", "evento"): {"publica": 0.6},
    ("servico", "endpoint"): {"expoe": 1.0, "chama": 0.5},
    ("modulo", "endpoint"): {"expoe": 0.8, "chama": 0.4},
    ("fluxo", "endpoint"): {"chama": 0.6},
    ("servico", "servico"): {"depende-de": 0.6, "chama": 0.5},
    ("modulo", "servico"): {"parte-de": 0.7, "depende-de": 0.4},
    ("arquivo", "servico"): {"parte-de": 0.8},
    ("arquivo", "modulo"): {"parte-de": 0.8},
    ("modulo", "modulo"): {"depende-de": 0.5, "parte-de": 0.4},
    ("servico", "modulo"): {"depende-de": 0.4},
    ("servico", "fluxo"): {"implementa": 0.6},
    ("modulo", "fluxo"): {"implementa": 0.6},
    ("servico", "conceito"): {"implementa": 0.5},
    ("modulo", "conceito"): {"implementa": 0.5},
    ("arquivo", "conceito"): {"implementa": 0.5},
    ("servico", "regra-negocio"): {"aplica-regra": 1.0},
    ("modulo", "regra-negocio"): {"aplica-regra": 1.0},
    ("fluxo", "regra-negocio"): {"aplica-regra": 1.0},
    ("endpoint", "regra-negocio"): {"aplica-regra": 1.0},
    ("arquivo", "regra-negocio"): {"aplica-regra": 0.8},
    ("decisao", "decisao"): {"substitui": 0.6},
    ("*", "decisao"): {"decidido-por": 1.0},
    ("*", "runbook"): {"documentado-em": 0.6},
    **{(o, "pesquisa"): {"documentado-em": 0.5} for o in ("servico", "modulo", "conceito", "regra-negocio", "fluxo", "endpoint", "evento", "tabela")},
}

# tipo de relação -> radicais/prefixos de verbos (PT e EN) e peso do sinal. Casam por prefixo do termo normalizado.
VERBOS = {
    "persiste-em": {"grav": 1.0, "persist": 1.0, "salv": 1.0, "armazen": 1.0, "escrev": 0.9, "insere": 0.9, "insert": 0.9,
                    "write": 0.9, "wrote": 0.9, "writes": 0.9, "store": 0.9, "storing": 0.9, "save": 1.0, "atualiza": 0.6, "update": 0.6},
    "publica": {"public": 1.0, "emit": 1.0, "dispar": 0.9, "produz": 0.9, "produc": 0.9, "envia": 0.5, "publish": 1.0,
                "send": 0.5, "notifica": 0.5},
    "consome": {"consom": 1.0, "consum": 1.0, "assin": 0.8, "escut": 0.8, "recebe": 0.7, "receb": 0.7, "subscrib": 0.8,
                "listen": 0.8, "reage": 0.6, "processa": 0.5},
    "chama": {"cham": 1.0, "invoc": 1.0, "invok": 1.0, "call": 1.0, "requisit": 0.8, "request": 0.8, "consulta": 0.7,
              "acessa": 0.6},
    "depende-de": {"depend": 1.0, "necessita": 0.8, "precisa": 0.8, "requer": 0.8, "require": 0.8, "need": 0.8},
    "implementa": {"implement": 1.0, "realiza": 0.7, "executa": 0.6, "materializa": 0.8},
    "aplica-regra": {"aplic": 1.0, "valida": 0.9, "validate": 0.9, "exig": 0.9, "enforc": 1.0, "respeita": 0.9,
                     "garante": 0.7, "verifica": 0.7, "checa": 0.7, "obedece": 0.9, "impoe": 0.8},
    "documentado-em": {"document": 1.0, "descrit": 0.8, "descrev": 0.7, "describ": 0.7, "detalhado": 0.8, "explicad": 0.8},
    "parte-de": {"parte": 1.0, "compoe": 0.9, "pertence": 1.0, "integra": 0.8, "faz parte": 1.0, "belong": 1.0, "part of": 1.0,
                 "contido": 0.8, "contain": 0.6},
    "expoe": {"expoe": 1.0, "expos": 1.0, "expose": 1.0, "disponibiliza": 0.9, "oferece": 0.8, "serve": 0.6},
    "decidido-por": {"decid": 1.0, "adota": 0.9, "adotou": 0.9, "escolh": 0.8, "definido": 0.6, "adopt": 0.9, "chose": 0.8,
                     "segue": 0.5, "conforme": 0.5},
    "substitui": {"substitu": 1.0, "replac": 1.0, "suplanta": 1.0, "supersed": 1.0, "troca": 0.6, "migra": 0.5},
}
# "por"/"by" depois de um particípio marca voz passiva: o sentido da relação é o inverso.
PASSIVAS = ("por", "pelo", "pela", "pelos", "pelas", "by")
PARTICIPIO = ("ado", "ada", "ados", "adas", "ido", "ida", "idos", "idas", "ed", "en", "ito", "ita", "to", "ta", "so", "sa")


def contexto(grafo):
    """Índices do grafo reaproveitáveis entre chamadas de `sugerir` (evita custo quadrático em lote):
    tipo de cada nó, frequência de tipos de relação por par de tipos de nó e tipos já ligando cada par de nós."""
    tipo_no = {n["id"]: n["tipo"] for n in grafo["nos"]}
    freq, existentes = {}, {}
    for a in grafo["arestas"]:
        existentes.setdefault((a["origem"], a["destino"]), set()).add(a["tipo"])
        if a["tipo"] == GENERICO or a["ciclo"]["status"] == "obsoleto":
            continue
        par = (tipo_no.get(a["origem"]), tipo_no.get(a["destino"]))
        freq.setdefault(par, Counter())[a["tipo"]] += 1
    return {"tipo_no": tipo_no, "freq": freq, "existentes": existentes}


def frequencias(grafo):
    """Para cada par de tipos de nó, a contagem de arestas ativas e não genéricas por tipo de relação."""
    return contexto(grafo)["freq"]


def _sinal_tabela(par):
    saida = {}
    for chave in (("*", par[1]), (par[0], par[1])):  # o par exato prevalece sobre o curinga
        saida.update(TABELA.get(chave, {}))
    return saida


# Terminações de substantivos/adjetivos: "aplicação", "documento", "validade" não são o verbo.
NAO_VERBO = ("cao", "coes", "mento", "mentos", "dade", "dades", "ade", "ades", "ivo", "ivos", "idor", "idores", "cia", "cias")


def _casa(termo, raiz):
    if termo == raiz or busca.radical(termo) == raiz:
        return True
    if termo.endswith(NAO_VERBO) or not termo.startswith(raiz):
        return False
    return len(raiz) >= 5 or len(termo) <= len(raiz) + 4  # radical curto não pode virar uma palavra longa qualquer


def _sinal_verbos(descricao):
    """{tipo: (peso, passivo)} a partir dos verbos da descrição: o maior peso e se o casamento é voz passiva
    ("publicado por/pelo/pela"), cujo sujeito ainda não se sabe qual dos nós é."""
    tokens = busca.termos(descricao)
    texto = " ".join(tokens)
    saida = {}
    for tipo, lexico in VERBOS.items():
        for i, t in enumerate(tokens):
            for raiz, peso in lexico.items():
                if peso <= 0 or " " in raiz or not _casa(t, raiz):
                    continue
                seguinte = tokens[i + 1] if i + 1 < len(tokens) else ""
                passivo = seguinte in PASSIVAS and t.endswith(PARTICIPIO)
                antigo = saida.get(tipo)
                if antigo is None or peso > antigo[0] or (peso == antigo[0] and passivo and not antigo[1]):
                    saida[tipo] = (peso, passivo)
        for raiz, peso in lexico.items():  # expressões ("faz parte")
            if " " in raiz and peso > 0 and raiz in texto and tipo not in saida:
                saida[tipo] = (peso, False)
    return saida


def _motivo(tabela, verbo, frequencia, par, inverso):
    partes = []
    if tabela:
        partes.append(f"par de tipos {par[0]} → {par[1]}")
    if verbo:
        partes.append("verbo da descrição" + (" (sentido inverso)" if inverso else ""))
    if frequencia:
        partes.append(f"{round(frequencia * 100)}% das relações do grafo entre esses tipos")
    return "; ".join(partes)


def _candidatos(par, verbos, contagem, direto):
    """Pontua os tipos para o par (já na orientação considerada). Sem sinal de verbo a confiança fica abaixo do limiar:
    o par de tipos e a frequência sozinhos só dão candidato fraco."""
    tabela = _sinal_tabela(par)
    total = sum(contagem.values())
    saida = {}
    for tipo in set(tabela) | {t for t, (p, inv) in verbos.items() if inv != direto} | set(contagem):
        v = verbos.get(tipo)
        peso_verbo = v[0] if v and (v[1] != direto) else 0.0
        f = contagem[tipo] / total if total else 0.0
        t = tabela.get(tipo, 0.0)
        conf = PESOS["tabela"] * t + PESOS["verbo"] * peso_verbo + PESOS["frequencia"] * f
        if not peso_verbo:
            conf = min(conf, SEM_VERBO_MAXIMO)
        if conf > 0:
            saida[tipo] = (conf, _motivo(t, peso_verbo, f, par, not direto))
    return saida


def sugerir(grafo, origem, destino, descricao, tipos_validos=None, ctx=None, ignorar=None, excluir=()):
    """Até três candidatos `{tipo, confianca, motivo[, inverter]}`, do mais confiante ao menos.

    `tipos_validos` (vocabulário do schema) filtra os candidatos; `ctx` reaproveita `contexto(grafo)` em lote;
    `ignorar` é a aresta (dict) que está sendo avaliada, para não contar na frequência; `excluir` lista tipos que não
    devem aparecer (o tipo já escolhido). Nunca sugere o tipo genérico nem um tipo que já liga o mesmo par de nós
    (a troca colidiria). Confiança ≥ LIMIAR exige verbo na descrição.
    """
    ctx = ctx or contexto(grafo)
    tipo_no = ctx["tipo_no"]
    if origem not in tipo_no or destino not in tipo_no:
        return []
    par = (tipo_no[origem], tipo_no[destino])
    contagem = ctx["freq"].get(par, Counter())
    if ignorar and ignorar["tipo"] != GENERICO and ignorar["ciclo"]["status"] != "obsoleto" and \
            (tipo_no.get(ignorar["origem"]), tipo_no.get(ignorar["destino"])) == par:
        contagem = Counter(contagem)
        contagem[ignorar["tipo"]] -= 1
    troca = (par[1], par[0])
    contagem_troca = ctx["freq"].get(troca, Counter())
    verbos = _sinal_verbos(descricao)
    # O sujeito da frase não é conhecido: só o par de tipos diz em que sentido o verbo vale. Se só o par original comporta
    # o tipo, o sentido é direto; se só o par trocado comporta, é inverso. Sem apoio dos dois, a voz decide (passiva = inverso).
    direta, invertida = _sinal_tabela(par), _sinal_tabela(troca)
    verbos = {t: (peso, (t in invertida and t not in direta) or (passivo and not (t in direta and t not in invertida)))
              for t, (peso, passivo) in verbos.items()}
    candidatos = {}
    for direto, p, cont in ((True, par, contagem), (False, troca, contagem_troca)):
        for tipo, (conf, motivo) in _candidatos(p, verbos, cont, direto).items():
            if not direto:
                # no sentido inverso só vale quando o próprio verbo aponta para ele; tabela e frequência isoladas não bastam
                v = verbos.get(tipo)
                if not v or not v[1]:
                    continue
            if tipo not in candidatos or conf > candidatos[tipo]["confianca"]:
                candidatos[tipo] = {"tipo": tipo, "confianca": conf, "motivo": motivo, **({} if direto else {"inverter": True})}
    ja_ligados = ctx["existentes"].get((origem, destino), set())
    ja_ligados_inversos = ctx["existentes"].get((destino, origem), set())
    saida = []
    for c in candidatos.values():
        c["confianca"] = round(min(c["confianca"], 1.0), 2)
        if (c["tipo"] == GENERICO or c["tipo"] in excluir or c["confianca"] < MINIMO_LISTA
                or c["tipo"] in (ja_ligados_inversos if c.get("inverter") else ja_ligados)
                or (tipos_validos is not None and c["tipo"] not in tipos_validos)):
            continue
        saida.append(c)
    saida.sort(key=lambda c: (-c["confianca"], c["tipo"]))
    return saida[:MAXIMO]


def forte(sugestoes):
    """Melhor candidato com confiança ≥ LIMIAR, ou None."""
    if sugestoes and sugestoes[0]["confianca"] >= LIMIAR:
        return sugestoes[0]
    return None


def aviso(aresta, sugestoes):
    """Texto de aviso para aresta genérica com candidato forte; None caso contrário."""
    melhor = forte(sugestoes)
    if aresta["tipo"] != GENERICO or not melhor:
        return None
    if melhor.get("inverter"):
        return (f"'{GENERICO}' é genérico: a descrição sugere '{melhor['tipo']}' no sentido inverso "
                f"({aresta['destino']} → {aresta['origem']}), confiança {melhor['confianca']}; "
                f"considere ligar na direção oposta ({melhor['motivo']})")
    return (f"'{GENERICO}' é genérico: considere '{melhor['tipo']}' (confiança {melhor['confianca']}; {melhor['motivo']}). "
            f"Se a descrição confirma, troque com 'kg retipar {aresta['id']} --tipo {melhor['tipo']}'")


def anotar(grafo, aresta, tipos_validos=None, ctx=None):
    """Campos de leitura de uma aresta ativa: {tipoSugerido, confiancaSugestao[, inverterSugestao]} ou {} (não grava nada)."""
    if aresta["tipo"] != GENERICO or aresta["ciclo"]["status"] == "obsoleto":
        return {}
    melhor = forte(sugerir(grafo, aresta["origem"], aresta["destino"], aresta["descricao"], tipos_validos, ctx, ignorar=aresta))
    if not melhor:
        return {}
    extra = {"tipoSugerido": melhor["tipo"], "confiancaSugestao": melhor["confianca"]}
    if melhor.get("inverter"):
        extra["inverterSugestao"] = True
    return extra
