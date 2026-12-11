"""Impacto de uma Change sobre o grafo e conflitos entre Changes ativas. Análise determinística e só leitura.

Graus: `direto` (vínculo declarado), `transitivo` (dependência tipada no grafo), `inferido` (relação genérica, arquivo
compartilhado ou direção provável) e `desconhecido` (citado mas ausente). Cada resultado guarda o caminho e o motivo;
o que o grafo não sabe vira lacuna — o relatório nunca afirma cobertura completa quando há lacunas.
"""

import hashlib

from . import modelo
from .. import ciclo, fontes as mod_fontes
from ..busca import normalizar

PROFUNDIDADE_PADRAO = 3
PROFUNDIDADE_MAXIMA = 6
ENTIDADES_MAXIMAS = 300
ATIVOS = ("rascunho", "proposta", "aprovada", "em-implementacao", "verificada")
# tipo de relação → direções em que a mudança se propaga: (extremidade afetada, grau)
# "origem": mudar o destino afeta a origem; "destino": mudar a origem afeta o destino.
DIRECOES = {
    "depende-de": (("origem", "transitivo"),), "implementa": (("origem", "transitivo"),),
    "aplica-regra": (("origem", "transitivo"),), "decidido-por": (("origem", "transitivo"),),
    "consome": (("origem", "transitivo"),), "chama": (("origem", "transitivo"),),
    "persiste-em": (("origem", "transitivo"),),
    "expoe": (("origem", "transitivo"), ("destino", "inferido")),
    "publica": (("origem", "transitivo"), ("destino", "inferido")),
    "parte-de": (("destino", "inferido"),),
    "documentado-em": (("origem", "inferido"),),
    "relacionado-a": (("origem", "inferido"), ("destino", "inferido")),
    "substitui": (),
}
_FORCA = {"direto": 0, "transitivo": 1, "inferido": 2, "desconhecido": 3}


def _arquivo(fonte):
    """'repo:caminho' (ou 'caminho') de uma fonte local, em notação curta ou objeto."""
    if isinstance(fonte, str):
        try:
            fonte = mod_fontes.parse_fonte_texto(fonte)
        except Exception:  # noqa: BLE001 — fonte antiga malformada não derruba a análise
            return None
    if not mod_fontes.eh_local(fonte) or not fonte.get("caminho"):
        return None
    repo = fonte.get("repo")
    return f"{repo}:{fonte['caminho']}" if repo and repo != "workspace" else fonte["caminho"]


def requisitos_da_change(contrato, specs):
    """Para cada requisito afetado: operação, vínculos propostos e vigentes."""
    saida = {}
    for d in contrato["deltas"]:
        ref = modelo.ref_requisito(d["capacidade"], d["requisito"])
        vigente = modelo.requisito_de(specs.get(d["capacidade"]), d["requisito"]) or {}
        novo = d.get("conteudo") or {}
        item = saida.setdefault(ref, {"ref": ref, "operacoes": [], "nos": [], "fontes": []})
        item["operacoes"].append(d["operacao"])
        item["nos"] = list(dict.fromkeys(item["nos"] + novo.get("nos", []) + vigente.get("nos", [])))
        item["fontes"] = list(dict.fromkeys(item["fontes"] + [f for f in novo.get("fontes", [])
                                                              + vigente.get("fontes", []) if _arquivo(f)]))
    return saida


def analisar(contrato, revisao, hash_, specs, grafo, rastreio=None, profundidade=None, raiz=None):
    """Relatório de impacto da revisão: entidades afetadas, caminhos, arquivos, graus e lacunas."""
    profundidade = PROFUNDIDADE_PADRAO if profundidade is None else max(0, min(int(profundidade), PROFUNDIDADE_MAXIMA))
    nos = {n["id"]: n for n in grafo.get("nos", [])}
    vivos = {i for i, n in nos.items() if ciclo.status_efetivo(n, ciclo.agora_dt()) != "obsoleto"}
    entidades, lacunas, arquivos = {}, [], {}
    rastreio = rastreio or {}

    def registrar(ident, grau, caminho, motivo, requisito, tipo=None, titulo=None):
        e = entidades.get(ident)
        if e is None:
            if len(entidades) >= ENTIDADES_MAXIMAS:
                return False
            no = nos.get(ident)
            entidades[ident] = {"id": ident, "tipo": tipo or (no or {}).get("tipo", "desconhecido"),
                                "titulo": titulo or (no or {}).get("titulo"), "grau": grau, "caminho": caminho,
                                "motivo": motivo, "requisitos": [requisito],
                                "fontes": sorted({a for f in (no or {}).get("fontes", []) if (a := _arquivo(f))})}
            return True
        if requisito not in e["requisitos"]:
            e["requisitos"].append(requisito)
        if (_FORCA[grau], len(caminho)) < (_FORCA[e["grau"]], len(e["caminho"])):
            e.update(grau=grau, caminho=caminho, motivo=motivo)
            return True
        return False

    def arquivo(nome, grau, via, requisito):
        a = arquivos.setdefault(nome, {"arquivo": nome, "grau": grau, "via": [], "requisitos": []})
        if _FORCA[grau] < _FORCA[a["grau"]]:
            a["grau"] = grau
        if via not in a["via"]:
            a["via"].append(via)
        if requisito not in a["requisitos"]:
            a["requisitos"].append(requisito)

    adjacentes = {}
    truncado = False
    for a in grafo.get("arestas", []):
        if ciclo.status_efetivo(a, ciclo.agora_dt()) == "obsoleto":
            continue
        for lado, grau in DIRECOES.get(a["tipo"], (("origem", "inferido"),)):
            afetado, mudou = (a["origem"], a["destino"]) if lado == "origem" else (a["destino"], a["origem"])
            adjacentes.setdefault(mudou, []).append((afetado, grau, a))

    reqs = requisitos_da_change(contrato, specs)
    dependentes = {}
    for cap, s in specs.items():
        for r in s["requisitos"]:
            for d in r.get("depende", []):
                dependentes.setdefault(d, []).append((modelo.ref_requisito(cap, r["id"]), r["nome"]))
    for ref, info in reqs.items():
        rastro = rastreio.get(ref, {})
        declarados = list(dict.fromkeys(info["nos"] + rastro.get("nos", [])))
        fontes_req = list(dict.fromkeys(filter(None, [_arquivo(f) for f in info["fontes"] + rastro.get("fontes", [])])))
        if not declarados and not fontes_req:
            lacunas.append({"item": ref, "motivo": "requisito sem vínculo de implementação (nenhum nó nem fonte): "
                                                   "impacto desconhecido"})
        for nome in fontes_req:
            arquivo(nome, "direto", f"fonte do requisito {ref}", ref)
            if raiz is not None:
                repo, _, caminho = nome.rpartition(":")
                f = {"tipo": "codigo", "repo": repo, "caminho": caminho} if repo else {"tipo": "doc", "caminho": nome}
                if not mod_fontes.resolver(raiz, f).exists():
                    lacunas.append({"item": ref, "motivo": f"fonte ausente no workspace: {nome}"})
            for nid in sorted(vivos):
                if nid not in declarados and any(_arquivo(f) == nome for f in nos[nid].get("fontes", [])):
                    registrar(nid, "inferido", [f"{ref} → {nome}"], f"cita o mesmo arquivo do requisito: {nome}", ref)
        fila = []
        for nid in declarados:
            if nid not in nos:
                registrar(nid, "desconhecido", [ref], "nó citado pelo requisito não existe no grafo", ref)
                lacunas.append({"item": ref, "motivo": f"nó inexistente: {nid}"})
                continue
            registrar(nid, "direto", [ref], "vínculo declarado no requisito", ref)
            if nid not in vivos:
                lacunas.append({"item": ref, "motivo": f"nó obsoleto: {nid}"})
            if nid not in adjacentes and not any(nid in (a["origem"], a["destino"]) for a in grafo.get("arestas", [])):
                lacunas.append({"item": nid, "motivo": "nó sem relações no grafo: consumidores desconhecidos"})
            fila.append((nid, "direto", [ref, nid], 0))
        visitados = {}
        while fila:
            atual, grau, caminho, nivel = fila.pop(0)
            vizinhos = sorted(adjacentes.get(atual, []), key=lambda x: (_FORCA[x[1]], x[0], x[2]["id"]))
            if nivel >= profundidade:
                if any(v in vivos and v not in entidades for v, _, _ in vizinhos):
                    truncado = True
                continue
            for afetado, g, aresta in vizinhos:
                if afetado not in vivos or afetado in declarados:
                    continue
                novo_grau = max((grau, g), key=_FORCA.get)
                novo_grau = "transitivo" if novo_grau == "direto" else novo_grau
                chave = (_FORCA[novo_grau], nivel + 1)
                if afetado in visitados and visitados[afetado] <= chave:
                    continue
                visitados[afetado] = chave
                passo = caminho + [f"{aresta['tipo']}", afetado]
                registrar(afetado, novo_grau, passo,
                          f"{aresta['origem']} {aresta['tipo']} {aresta['destino']}: {aresta.get('descricao', '')}"[:300],
                          ref)
                fila.append((afetado, novo_grau, passo, nivel + 1))
        pendentes, vistos = [ref], {ref}
        while pendentes:
            alvo = pendentes.pop(0)
            for dep, nome in dependentes.get(alvo, []):
                if dep in vistos or dep in reqs:
                    continue
                vistos.add(dep)
                registrar(dep, "transitivo", [ref, "depende", dep], f"requisito vigente que depende de {alvo}", ref,
                          tipo="requisito", titulo=nome)
                pendentes.append(dep)
    for e in entidades.values():
        for nome in e["fontes"]:
            arquivo(nome, "transitivo" if e["grau"] == "direto" else e["grau"], f"fonte de {e['id']}",
                    e["requisitos"][0])
        if e["tipo"] != "requisito" and e["grau"] != "desconhecido" and not e["fontes"]:
            lacunas.append({"item": e["id"], "motivo": "nó afetado sem fonte: implementação não localizada"})
    for t in contrato["tarefas"]:
        if not t.get("escopo"):
            lacunas.append({"item": f"tarefa:{t['id']}", "motivo": "tarefa sem escopo de arquivos declarado"})
    if truncado:
        lacunas.append({"item": contrato["id"], "motivo": f"análise cortada na profundidade {profundidade}"})
    unicas = list({(x["item"], x["motivo"]): x for x in lacunas}.values())
    ordenadas = sorted(entidades.values(), key=lambda e: (_FORCA[e["grau"]], len(e["caminho"]), e["id"]))
    return {"change": contrato["id"], "revisao": revisao, "hash": hash_, "profundidade": profundidade,
            "entidades": ordenadas, "arquivos": sorted(arquivos.values(), key=lambda a: a["arquivo"]),
            "lacunas": unicas, "truncado": truncado, "completo": False if unicas else None,
            "aviso": "A análise cobre só o que o grafo e as specs conhecem; ausência de resultado não prova ausência "
                     "de impacto."}


# ------------------------------------------------------------------ conflitos

def _chave_nome(nome):
    return " ".join(normalizar(nome or "").split())


def _perfil(contrato):
    """Resumo comparável dos deltas de uma Change."""
    ops, nomes, depende, arquivos, nos, textos = {}, {}, {}, set(), set(), {}
    for d in contrato["deltas"]:
        ref = modelo.ref_requisito(d["capacidade"], d["requisito"])
        ops.setdefault(ref, set()).add(d["operacao"])
        nome = d.get("novoNome") or d.get("nome")
        if nome:
            nomes[(d["capacidade"], _chave_nome(nome))] = ref
        c = d.get("conteudo") or {}
        for dep in c.get("depende", []):
            depende.setdefault(dep, set()).add(ref)
        arquivos |= {a for f in c.get("fontes", []) if (a := _arquivo(f))}
        nos |= set(c.get("nos", []))
        if c.get("enunciado"):
            textos[ref] = set(normalizar(c["enunciado"]).split())
    for t in contrato["tarefas"]:
        arquivos |= set(t.get("escopo", []))
    return {"ops": ops, "nomes": nomes, "depende": depende, "arquivos": arquivos, "nos": nos, "textos": textos}


def _identificar(tipo, alvo, a, b=None):
    partes = [tipo, alvo, *sorted(f"{x[0]}@{x[1]}" for x in (a, b) if x)]
    return "cf-" + hashlib.sha256("|".join(partes).encode("utf-8")).hexdigest()[:12]


def conflitos(alvo, outras, specs, resolucoes=None):
    """Conflitos da Change `alvo` com a baseline e com as `outras` ativas ({contrato, estado}).

    Conflito estrutural é `bloqueante` (rascunhos alheios só avisam); sobreposição de arquivos, nós ou texto é aviso
    para revisão, não prova de contradição."""
    contrato, estado = alvo["contrato"], alvo["estado"]
    eu = (contrato["id"], estado["revisao"])
    if estado["estado"] not in ATIVOS:
        return []  # arquivada ou cancelada não disputa mais nada
    meu = _perfil(contrato)
    saida = []
    resolucoes = resolucoes or {}

    def add(tipo, gravidade, alvo_ref, mensagem, outra=None, requisito=None):
        quem = (outra["contrato"]["id"], outra["estado"]["revisao"]) if outra else None
        cid = _identificar(tipo, alvo_ref, eu, quem)
        if outra and outra["estado"]["estado"] == "rascunho" and gravidade == "bloqueante":
            gravidade, mensagem = "aviso", mensagem + " (a outra Change ainda é rascunho)"
        item = {"id": cid, "tipo": tipo, "gravidade": gravidade, "mensagem": mensagem,
                "outras": [quem[0]] if quem else []}
        if requisito:
            item["requisito"] = requisito
        res = resolucoes.get(cid)
        if res:
            item["resolucao"] = res
        resolvido = bool(res and outra and res.get("precedente") == eu[0])
        item["bloqueia"] = gravidade == "bloqueante" and not resolvido
        saida.append(item)

    for d in contrato["deltas"]:
        if d["operacao"] == "adicionar":
            continue
        ref = modelo.ref_requisito(d["capacidade"], d["requisito"])
        vigente = modelo.requisito_de(specs.get(d["capacidade"]), d["requisito"])
        if vigente and (d.get("base") or {}).get("hash") != vigente["hash"]:
            add("baseline-divergente", "bloqueante", ref,
                f"{ref} mudou na baseline (revisão vigente {vigente['revisao']}): exige rebase", requisito=ref)
        elif not vigente and any(r["id"] == d["requisito"] for r in (specs.get(d["capacidade"]) or {}).get("removidos", [])):
            add("baseline-divergente", "bloqueante", ref, f"{ref} foi removido da baseline: exige rebase",
                requisito=ref)
    dependencias = {o["contrato"]["id"]: o["contrato"].get("dependencias", []) for o in [*outras, alvo]}

    def depende(a, b, vistos=()):
        return any(d == b or (d not in vistos and depende(d, b, (*vistos, d))) for d in dependencias.get(a, []))

    for outra in outras:
        if outra["contrato"]["id"] == eu[0] or outra["estado"]["estado"] not in ATIVOS:
            continue
        oid = outra["contrato"]["id"]
        if depende(eu[0], oid) or depende(oid, eu[0]):
            continue  # a ordem entre as duas está declarada: a dependente só avança depois do arquivo da outra
        dele = _perfil(outra["contrato"])
        comuns = sorted(set(meu["ops"]) & set(dele["ops"]))
        for ref in comuns:
            a, b = meu["ops"][ref], dele["ops"][ref]
            if "adicionar" in a or "adicionar" in b:
                add("identidade-duplicada", "bloqueante", ref, f"{oid} também usa a identidade {ref}", outra, ref)
            elif "remover" in a or "remover" in b:
                quem = "esta Change remove" if "remover" in a else f"{oid} remove"
                add("remocao-incompativel", "bloqueante", ref,
                    f"{ref}: {quem} um requisito que a outra altera (com {oid})", outra, ref)
            else:
                add("requisito-concorrente", "bloqueante", ref, f"{oid} altera o mesmo requisito {ref}", outra, ref)
        for chave in sorted(set(meu["nomes"]) & set(dele["nomes"])):
            if meu["nomes"][chave] != dele["nomes"][chave]:
                add("identidade-duplicada", "bloqueante", f"{chave[0]}:{chave[1]}",
                    f"{oid} usa o mesmo nome de requisito em {chave[0]}: {chave[1]!r}", outra)
        for ref, quem in sorted(dele["depende"].items()):
            if "remover" in meu["ops"].get(ref, ()):
                add("dependencia-removida", "bloqueante", ref,
                    f"esta Change remove {ref}, do qual {', '.join(sorted(quem))} ({oid}) depende", outra, ref)
        for ref, quem in sorted(meu["depende"].items()):
            if "remover" in dele["ops"].get(ref, ()):
                add("dependencia-removida", "bloqueante", ref,
                    f"{oid} remove {ref}, do qual {', '.join(sorted(quem))} depende", outra, ref)
        if arquivos := sorted(meu["arquivos"] & dele["arquivos"]):
            add("sobreposicao-arquivos", "aviso", ",".join(arquivos),
                f"{oid} cita os mesmos arquivos: {', '.join(arquivos[:5])} (sobreposição, não conflito comprovado)", outra)
        if comum := sorted(meu["nos"] & dele["nos"]):
            add("sobreposicao-nos", "aviso", ",".join(comum),
                f"{oid} cita os mesmos nós: {', '.join(comum[:5])}", outra)
        for ref, t in sorted(meu["textos"].items()):
            for ref2, t2 in sorted(dele["textos"].items()):
                if ref != ref2 and t and t2 and len(t & t2) / len(t | t2) >= 0.7:
                    add("texto-semelhante", "aviso", f"{ref}~{ref2}",
                        f"enunciados parecidos: {ref} e {ref2} ({oid}); confira se não se contradizem", outra, ref)
    saida.sort(key=lambda c: (not c["bloqueia"], c["tipo"], c["id"]))
    return saida
