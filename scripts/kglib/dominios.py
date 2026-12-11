"""Inferência de domínio de nós sem classificação (spec grafo-conhecimento/modelo, "Inferência de domínio").

Quatro sinais, cada um uma distribuição de probabilidade sobre os domínios do schema (e uma força, de 0 a 1, que diz
quão decisivo ele é):

- repositório: repositórios das fontes do nó mapeados em `dominios[].repos` do schema (peso 0.45);
- vizinhos: domínios dos nós ligados por aresta ativa, ponderados pela proximidade da aresta; vizinho com domínio
  inferido vale metade de um declarado (peso 0.3);
- tarefa: domínios dos outros nós com a mesma tag `tarefa-<id>` (peso 0.3);
- texto: radicais de título, resumo e apelidos contra nome e descrição de cada domínio (peso 0.1).

A confiança de cada domínio é a soma ponderada dos sinais *presentes* (cada um multiplicado pela força), dividida pela soma
dos pesos dos sinais presentes: sinal ausente não derruba a confiança, mas um sinal fraco presente a dilui. O domínio só
é aplicado com confiança >= 0.6 e vantagem >= 0.2 sobre o segundo; senão o resultado traz só os candidatos.

Conflito repositório x tarefa: se o repositório e a tarefa apontam para domínios diferentes, a tarefa só prevalece com
maioria clara (>= 3 nós ponderados e >= 70% deles num domínio); então o repositório sai da conta. Sem vitória clara o nó
não é classificado (os dois domínios viram candidatos) e o agente decide. Um repositório ser dono do código não diz sobre
que assunto o nó é; a tarefa em curso diz.

Os números (pesos, limiares, `VIZINHOS_CERTEZA`, `TAREFA_CERTEZA`, `TEXTO_MAXIMO`) foram calibrados com
`tests/apoio/validar_dominios.py` sobre os nós do enginex que já têm domínio.
"""

import math

from . import busca, fontes as mod_fontes

PESOS = {"repo": 0.45, "vizinhos": 0.3, "tarefa": 0.3, "texto": 0.1}
LIMIAR_CONFIANCA = 0.6
VANTAGEM_MINIMA = 0.2
CONFIANCA_SUGESTAO = 0.25  # abaixo disso um domínio nem entra como candidato
VIZINHOS_CERTEZA = 2.0  # vizinhos "fortes" necessários para o sinal valer por inteiro
TAREFA_CERTEZA = 3.0  # nós da tarefa necessários para o sinal valer por inteiro
TEXTO_POR_TERMO = 0.25  # força do texto por radical casado do melhor domínio...
TEXTO_MAXIMO = 0.5  # ...limitada: o texto sozinho nunca aplica um domínio
TAREFA_VITORIA = 0.7  # participação mínima do domínio líder da tarefa para vencer o repositório (com força total)
PESO_INFERIDO = 0.5  # um vizinho (ou nó da tarefa) de domínio inferido vale metade

ORIGENS = ("declarado", "inferido", "nenhum")
TAG_EXTRAIDO = "extraido"
PREFIXO_TAREFA = "tarefa-"
MINIMO_RADICAL = 4
PARADAS = {"para", "como", "pela", "pelo", "pelas", "pelos", "esta", "este", "esse", "essa", "sobre", "entre",
           "mais", "muito", "quando", "cada", "todo", "toda", "todos", "todas", "sera", "sao", "ser", "uma", "uns"}


def ids_dominios(schema):
    return [d["id"] for d in (schema or {}).get("dominios", [])]


def mapa_repos(schema):
    """repositório → id do domínio (`dominios[].repos`)."""
    return {r: d["id"] for d in (schema or {}).get("dominios", []) for r in (d.get("repos") or [])}


def elegivel(no):
    """Nó que a inferência pode classificar: sem domínio, sem a escolha explícita de não ter, que não seja extraído
    (o domínio dos extraídos segue o do serviço dono) nem obsoleto."""
    return (not no.get("dominio") and no.get("dominioOrigem") != "nenhum" and TAG_EXTRAIDO not in no.get("tags", [])
            and no.get("ciclo", {}).get("status") != "obsoleto")


# ------------------------------------------------------------------ contexto (índices do grafo)

class Contexto:
    """Índices do grafo reutilizados entre inferências (lote); os nós são os mesmos dicionários do grafo, então
    domínios recém-aplicados aparecem nas inferências seguintes."""

    def __init__(self, grafo, schema):
        self.ignorar = set()  # nós classificados pela execução em curso (lote): nunca contam como vizinho nem da tarefa
        self.nos = {n["id"]: n for n in grafo["nos"]}
        self.vizinhas = {}
        for a in grafo["arestas"]:
            if a.get("ciclo", {}).get("status") == "obsoleto":
                continue
            self.vizinhas.setdefault(a["origem"], []).append((a, a["destino"]))
            self.vizinhas.setdefault(a["destino"], []).append((a, a["origem"]))
        self.por_tarefa = {}
        for n in grafo["nos"]:
            for t in n.get("tags", []):
                if t.startswith(PREFIXO_TAREFA):
                    self.por_tarefa.setdefault(t, []).append(n["id"])
        self.repos = mapa_repos(schema)
        self.texto = _indice_texto(schema)


def _peso_no(no):
    return PESO_INFERIDO if no.get("dominioOrigem") == "inferido" else 1.0


def _vivo(no):
    return no.get("ciclo", {}).get("status") != "obsoleto"


def _conta(outro, ctx):
    """O nó vizinho (ou da tarefa) entra na conta: tem domínio, está vivo e não foi classificado nesta execução."""
    return bool(outro.get("dominio")) and _vivo(outro) and outro["id"] not in ctx.ignorar


# ------------------------------------------------------------------ sinais
# cada sinal devolve (distribuição {domínio: p}, força, {domínio: detalhe}) ou None quando não há evidência

def _sinal_repo(no, ctx):
    por_dominio = {}
    for r in sorted(mod_fontes.repos(no)):
        if r in ctx.repos:
            por_dominio.setdefault(ctx.repos[r], []).append(r)
    total = sum(len(v) for v in por_dominio.values())
    if not total:
        return None
    dist = {d: len(v) / total for d, v in por_dominio.items()}
    detalhe = {d: ("repositório " if len(v) == 1 else "repositórios ") + ", ".join(v) for d, v in por_dominio.items()}
    return dist, 1.0, detalhe


def _sinal_vizinhos(no, ctx):
    soma, forca, citados = {}, 0.0, {}
    for aresta, outro_id in ctx.vizinhas.get(no["id"], []):
        outro = ctx.nos.get(outro_id)
        if outro is None or outro is no or not _conta(outro, ctx):
            continue
        peso = _peso_no(outro)
        d = outro["dominio"]
        soma[d] = soma.get(d, 0.0) + float(aresta.get("proximidade", 0.5)) * peso
        forca += peso
        citados.setdefault(d, []).append(outro_id)
    total = sum(soma.values())
    if not total:
        return None
    dist = {d: v / total for d, v in soma.items()}
    detalhe = {d: f"{len(v)} vizinho{'s' if len(v) > 1 else ''} em {d} ({', '.join(sorted(v)[:3])}"
                  f"{', …' if len(v) > 3 else ''})" for d, v in citados.items()}
    return dist, min(1.0, forca / VIZINHOS_CERTEZA), detalhe


def _sinal_tarefa(no, ctx):
    soma, forca, contagem = {}, 0.0, {}
    tags = [t for t in no.get("tags", []) if t.startswith(PREFIXO_TAREFA)]
    vistos = {no["id"]}
    for t in tags:
        for outro_id in ctx.por_tarefa.get(t, []):
            outro = ctx.nos.get(outro_id)
            if outro_id in vistos or outro is None or not _conta(outro, ctx):
                continue
            vistos.add(outro_id)
            peso = _peso_no(outro)
            d = outro["dominio"]
            soma[d] = soma.get(d, 0.0) + peso
            forca += peso
            contagem[d] = contagem.get(d, 0) + 1
    total = sum(soma.values())
    if not total:
        return None
    dist = {d: v / total for d, v in soma.items()}
    detalhe = {d: f"tarefa {', '.join(tags)}: {n} nó{'s' if n > 1 else ''} em {d}" for d, n in contagem.items()}
    return dist, min(1.0, forca / TAREFA_CERTEZA), detalhe


def _radicais_uteis(texto):
    return {r for r in busca.radicais(texto) if len(r) >= MINIMO_RADICAL and r not in PARADAS}


def _indice_texto(schema):
    """Radicais de nome e descrição de cada domínio e o idf de cada radical (raro entre os domínios pesa mais)."""
    doms = (schema or {}).get("dominios", [])
    radicais = {d["id"]: _radicais_uteis(f"{d.get('nome', '')} {d.get('descricao', '')}") for d in doms}
    df = {}
    for rs in radicais.values():
        for r in rs:
            df[r] = df.get(r, 0) + 1
    n = max(len(doms), 1)
    return {"radicais": radicais, "idf": {r: math.log(1 + n / c) for r, c in df.items()}}


def _sinal_texto(no, ctx):
    indice = ctx.texto
    if not indice["radicais"]:
        return None
    nos_radicais = _radicais_uteis(" ".join([no.get("titulo", ""), no.get("resumo", ""), *no.get("apelidos", [])]))
    soma, casados = {}, {}
    for d, rs in indice["radicais"].items():
        comuns = sorted(nos_radicais & rs)
        if comuns:
            soma[d] = sum(indice["idf"][r] for r in comuns)
            casados[d] = comuns
    total = sum(soma.values())
    if not total:
        return None
    dist = {d: v / total for d, v in soma.items()}
    melhor = max(len(v) for v in casados.values())
    detalhe = {d: "texto: " + ", ".join(v[:4]) for d, v in casados.items()}
    return dist, min(TEXTO_MAXIMO, TEXTO_POR_TERMO * melhor), detalhe


SINAIS = (("repo", _sinal_repo), ("vizinhos", _sinal_vizinhos), ("tarefa", _sinal_tarefa), ("texto", _sinal_texto))


# ------------------------------------------------------------------ inferência

def decidir(primeiro, segundo):
    """Regra dupla de aplicação: confiança do melhor >= 0.6 e vantagem >= 0.2 sobre o segundo (comparados com 4 casas)."""
    primeiro, segundo = round(primeiro, 4), round(segundo, 4)
    return primeiro >= LIMIAR_CONFIANCA and round(primeiro - segundo, 4) >= VANTAGEM_MINIMA


def _topo(dist):
    """Domínio líder de uma distribuição; None se houver empate no topo."""
    ordem = sorted(dist.items(), key=lambda kv: -kv[1])
    if not ordem or (len(ordem) > 1 and abs(ordem[0][1] - ordem[1][1]) < 1e-9):
        return None
    return ordem[0][0]


def _confiancas(presentes, ids):
    denominador = sum(PESOS[nome] for nome, *_ in presentes)
    return {d: sum(PESOS[nome] * dist.get(d, 0.0) * forca for nome, dist, forca, _ in presentes) / denominador
            for d in ids}


def inferir(grafo, no, schema, ctx=None, sem_sinais=()):
    """Infere o domínio de `no` sem ler o domínio que ele tem (serve à validação cruzada) nem gravar nada.

    Devolve {dominio, confianca, motivo, candidatos, sinais, conflito}: `dominio` só vem preenchido quando passa dos
    limiares (confiança >= 0.6 e vantagem >= 0.2 sobre o segundo); `candidatos` traz até dois {dominio, confianca,
    motivo} com confiança >= 0.25; `sinais` diz quais sinais tinham evidência; `conflito` é True quando repositório e
    tarefa discordam (e a tarefa não venceu com maioria clara). `sem_sinais` desliga sinais (ex.: ("vizinhos",) simula
    a criação do nó, que ainda não tem arestas)."""
    ids = ids_dominios(schema)
    vazio = {"dominio": None, "confianca": 0.0, "motivo": None, "candidatos": [], "sinais": [], "conflito": False}
    if not ids:
        return vazio
    ctx = ctx or Contexto(grafo, schema)
    presentes = []
    for nome, sinal in SINAIS:
        if nome in sem_sinais:
            continue
        r = sinal(no, ctx)
        if r is not None and r[1] > 0:
            presentes.append((nome, *r))
    if not presentes:
        return vazio
    por_nome = {nome: (dist, forca, detalhe) for nome, dist, forca, detalhe in presentes}
    conflito, prefixo, em_conflito = False, "", []
    if "repo" in por_nome and "tarefa" in por_nome:
        topo_repo, topo_tarefa = _topo(por_nome["repo"][0]), _topo(por_nome["tarefa"][0])
        if topo_repo and topo_tarefa and topo_repo != topo_tarefa:
            dist_t, forca_t, _ = por_nome["tarefa"]
            if forca_t >= 1.0 and dist_t[topo_tarefa] >= TAREFA_VITORIA:
                # maioria clara na tarefa: o repositório sai da conta e o motivo registra a divergência
                prefixo = f"{por_nome['repo'][2][topo_repo]} diverge; "
                presentes = [p for p in presentes if p[0] != "repo"]
            else:
                conflito, em_conflito = True, [topo_repo, topo_tarefa]
    confianca = _confiancas(presentes, ids)
    ordem = sorted(ids, key=lambda d: (-confianca[d], ids.index(d)))

    def motivo(d):
        texto = "; ".join(detalhe[d] for _, dist, _, detalhe in presentes if dist.get(d))
        return prefixo + texto if prefixo and texto else texto

    # num conflito os dois lados viram candidatos, mesmo o mais fraco: quem decide é o agente
    escolhidos = sorted(em_conflito, key=ordem.index) if conflito else [d for d in ordem[:2] if round(confianca[d], 4) >= CONFIANCA_SUGESTAO]
    candidatos = [{"dominio": d, "confianca": busca.arredondar(confianca[d]), "motivo": motivo(d)} for d in escolhidos]
    resultado = dict(vazio, candidatos=candidatos, sinais=[nome for nome, *_ in presentes], conflito=conflito)
    segundo = confianca[ordem[1]] if len(ordem) > 1 else 0.0
    if candidatos and not conflito and decidir(confianca[ordem[0]], segundo):
        resultado.update(dominio=candidatos[0]["dominio"], confianca=candidatos[0]["confianca"],
                         motivo=candidatos[0]["motivo"])
    return resultado


def sugerir(grafo, no, schema):
    """`dominioSugerido` de um nó sem domínio (até dois candidatos), calculado na leitura e nunca gravado; [] quando o
    nó já tem domínio, escolheu não ter, é extraído ou obsoleto, ou não há candidato."""
    if not elegivel(no):
        return []
    return inferir(grafo, no, schema)["candidatos"]


# ------------------------------------------------------------------ lote

PASSADAS_MAXIMAS = 5


def inferir_lote(grafo, schema, por, sessao, agora):
    """Aplica a inferência a todos os nós elegíveis. Em cada passada, todos os nós são avaliados contra o estado do início
    da passada e os resultados só são aplicados no fim dela, então a ordem dos nós não importa. Nós classificados por esta
    execução nunca contam como vizinhos nem como nós da tarefa dos demais (sem bola de neve); por isso a segunda passada
    só repete a primeira e o laço (até `PASSADAS_MAXIMAS`) termina quando nada mais muda. Devolve {classificados,
    semClassificacao}; só os classificados mudam (`dominio`, `dominioOrigem: inferido` e o bloco de proveniência; o ciclo
    não é tocado)."""
    from . import modelo

    if not ids_dominios(schema):
        from .canvas_dsl import ErroDSL
        raise ErroDSL("DOMINIOS_AUSENTES", "o schema não define 'dominios'; não há o que inferir", "dominios",
                      "Defina o vocabulário de domínios em schema.json (e, para o sinal mais forte, 'repos' em cada domínio)")
    ctx = Contexto(grafo, schema)
    classificados = []
    for _ in range(PASSADAS_MAXIMAS):
        achados = []
        for no in grafo["nos"]:
            if elegivel(no):
                r = inferir(grafo, no, schema, ctx)
                if r["dominio"]:
                    achados.append((no, r))
        if not achados:
            break
        for no, r in achados:
            modelo.aplicar_dominio(no, r["dominio"], "inferido", por, sessao, agora)
            ctx.ignorar.add(no["id"])
            classificados.append({"id": no["id"], "dominio": r["dominio"], "confianca": r["confianca"],
                                  "motivo": r["motivo"]})
    classificados.sort(key=lambda c: c["id"])
    sem = [{"id": no["id"], "candidatos": inferir(grafo, no, schema, ctx)["candidatos"]}
           for no in grafo["nos"] if elegivel(no)]
    return {"classificados": classificados, "semClassificacao": sorted(sem, key=lambda x: x["id"])}


def repos_sem_dominio(schema):
    """Repositórios deliberadamente sem domínio (`reposSemDominio` no schema): o aviso de repositório não mapeado os pula."""
    lista = (schema or {}).get("reposSemDominio")
    return set(lista) if isinstance(lista, list) else set()


def erros_repos(schema):
    """Erros de `dominios[].repos` (lista de nomes de repositório, sem repetição nem entre domínios) e de
    `reposSemDominio` (lista de nomes, sem repetição e fora de `dominios[].repos`)."""
    erros, donos = [], {}
    for d in schema.get("dominios", []):
        if not isinstance(d, dict) or "repos" not in d:
            continue
        repos = d["repos"]
        if not isinstance(repos, list) or not all(isinstance(r, str) and r.strip() for r in repos):
            erros.append(f"schema: dominios[{d.get('id')}].repos deve ser uma lista de nomes de repositório")
            continue
        for r in repos:
            if r in donos:
                onde = f"os domínios {donos[r]} e {d['id']}" if donos[r] != d["id"] else f"o domínio {d['id']} duas vezes"
                erros.append(f"schema: repositório repetido em dominios[].repos: {r!r} aparece em {onde}")
            else:
                donos[r] = d["id"]
    if "reposSemDominio" in schema:
        lista = schema["reposSemDominio"]
        if not isinstance(lista, list) or not all(isinstance(r, str) and r.strip() for r in lista):
            erros.append("schema: reposSemDominio deve ser uma lista de nomes de repositório")
        else:
            for i, r in enumerate(lista):
                if r in lista[:i]:
                    erros.append(f"schema: repositório repetido em reposSemDominio: {r!r}")
                if r in donos:
                    erros.append(f"schema: o repositório {r!r} está em reposSemDominio e em dominios[{donos[r]}].repos")
    return erros


def validar_origem(no):
    """Erro de `dominioOrigem` inválido (None quando ausente ou válido)."""
    if "dominioOrigem" in no and no["dominioOrigem"] not in ORIGENS:
        return f"'dominioOrigem' inválido: {no['dominioOrigem']!r}; use {', '.join(ORIGENS)}"
    return None


def repos_sem_mapa(grafo, schema):
    """Repositórios citados nas fontes dos nós que nenhum domínio mapeia nem `reposSemDominio` declara (só quando o schema
    usa o mapa)."""
    mapa = mapa_repos(schema)
    if not mapa:
        return {}
    deliberados = repos_sem_dominio(schema)
    citados = {}
    for no in grafo.get("nos", []):
        for r in mod_fontes.repos(no):
            if r not in mapa and r not in deliberados and r != "workspace":
                citados[r] = citados.get(r, 0) + 1
    return citados
