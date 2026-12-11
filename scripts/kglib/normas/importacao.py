"""Importador do OpenSpec (estrutura spec-driven): simulação, relatório, aplicação transacional, backup e reversão.

O importador não inventa requisitos, evidências nem aprovações. Tudo que não couber no modelo é preservado (os
arquivos originais são copiados byte a byte para `importacao/origem/`) e apontado no relatório com arquivo e linha.
Mudança arquivada importada é histórico, não verificação; tarefa marcada vira estado importado sem evidência.
"""

import hashlib
import json
from pathlib import Path
import re

from . import ErroNorma, apresentacao, conformidade, modelo, mudancas, repo
from .. import arquivos, armazenamento, ciclo, segredos, toon
from ..modelo import slugificar

AUSENTE = "(não informado na origem)"
_TITULO = re.compile(r"^(#{1,6})\s+(.*?)\s*$")
_CERCA = re.compile(r"^\s*(```|~~~)")
_REQ = re.compile(r"^Requirement:\s*(.+)$", re.IGNORECASE)
_CEN = re.compile(r"^Scenario:\s*(.+)$", re.IGNORECASE)
_PASSO = re.compile(r"^[-*]\s+(.*)$")
_NEGRITO = re.compile(r"^\*\*(WHEN|THEN|AND|GIVEN|QUANDO|ENTÃO|E|DADO)\*\*", re.IGNORECASE)
_TAREFA = re.compile(r"^\s*[-*]\s+\[( |x|X)\]\s+(.*)$")
_RENOME = re.compile(r"^\s*-\s*(FROM|TO):\s*`?(?:###\s*)?(?:Requirement:\s*)?(.*?)`?\s*$", re.IGNORECASE)
OPERACOES = {"ADDED": "adicionar", "MODIFIED": "modificar", "REMOVED": "remover", "RENAMED": "renomear"}


def _sha(dados):
    return "sha256:" + hashlib.sha256(dados if isinstance(dados, bytes) else dados.encode("utf-8")).hexdigest()


def _slug(texto, usados=()):
    base = slugificar(texto or "")[:72].strip("-") or "item"
    s, n = base, 2
    while s in usados:
        s, n = f"{base}-{n}", n + 1
    return s


def linhas_com_titulos(texto):
    """[(número, linha, nível do título ou 0, título)] ignorando '#' dentro de blocos de código."""
    saida, cerca = [], None
    for n, linha in enumerate(texto.split("\n"), 1):
        m = _CERCA.match(linha)
        if m:
            cerca = None if cerca == m.group(1) else cerca or m.group(1)
        t = None if cerca else _TITULO.match(linha)
        saida.append((n, linha, len(t.group(1)) if t else 0, t.group(2) if t else None))
    return saida


def secoes(texto, nivel=2):
    """{título: texto} das seções de um nível; a chave "" guarda o que vem antes da primeira."""
    saida, atual = {"": []}, ""
    for _, linha, n, titulo in linhas_com_titulos(texto):
        if n == nivel:
            atual = titulo
            saida.setdefault(atual, [])
            continue
        saida[atual].append(linha)
    return {k: "\n".join(v).strip() for k, v in saida.items()}


def _requisito_vazio(nome, linha):
    return {"nome": nome.strip(), "linha": linha, "enunciado": [], "cenarios": []}


def ler_requisitos(texto, arquivo, lacunas, mapeadas=()):
    """Requisitos e cenários de uma spec ou delta: {seção ## : [requisitos]}; o resto vira lacuna localizada.

    `mapeadas`: seções que quem chama já aproveita por inteiro (o propósito da spec), então não são lacuna."""
    blocos, secao, req, cen, soltas = {}, "", None, None, []

    def despejar():
        if soltas and secao not in mapeadas and any(x[1].strip() for x in soltas):
            conteudo = "\n".join(x[1] for x in soltas).strip()
            lacunas.append({"arquivo": arquivo, "linha": next(n for n, x in soltas if x.strip()),
                            "tipo": "conteudo-nao-mapeado", "texto": conteudo[:2000]})
        soltas.clear()

    for n, linha, nivel, titulo in linhas_com_titulos(texto):
        if nivel == 2:
            despejar()
            secao, req, cen = titulo, None, None
            blocos.setdefault(secao, [])
            continue
        if nivel == 3 and (m := _REQ.match(titulo)):
            despejar()
            req, cen = _requisito_vazio(m.group(1), n), None
            blocos.setdefault(secao, []).append(req)
            continue
        if nivel == 4 and req is not None and (m := _CEN.match(titulo)):
            despejar()
            cen = {"nome": m.group(1).strip(), "passos": [], "linha": n}
            req["cenarios"].append(cen)
            continue
        if nivel == 1:
            continue
        if nivel and nivel <= 3:
            despejar()
            req, cen = None, None
            soltas.append((n, linha))
            continue
        if cen is not None:
            corte = linha.strip()
            if not corte:
                continue
            if m := _PASSO.match(corte):
                cen["passos"].append(_NEGRITO.sub(r"\1", m.group(1)).strip())
            elif cen["passos"] and linha[:1] in (" ", "\t"):
                cen["passos"][-1] += " " + corte
            else:
                soltas.append((n, linha))
        elif req is not None:
            req["enunciado"].append(linha)
        else:
            soltas.append((n, linha))
    despejar()
    for lista in blocos.values():
        for r in lista:
            r["enunciado"] = "\n".join(r["enunciado"]).strip()
    return blocos


def _conteudo(r, arquivo, lacunas):
    ids = set()
    cenarios = []
    for c in r["cenarios"]:
        cid = _slug(c["nome"], ids)
        ids.add(cid)
        if not c["passos"]:
            lacunas.append({"arquivo": arquivo, "linha": c["linha"], "tipo": "cenario-sem-passos", "texto": c["nome"]})
        cenarios.append({"id": cid, "nome": c["nome"][:300], "obrigatorio": True,
                         "passos": [p[:2000] for p in c["passos"]] or [AUSENTE]})
    if not r["enunciado"]:
        lacunas.append({"arquivo": arquivo, "linha": r["linha"], "tipo": "requisito-sem-enunciado", "texto": r["nome"]})
    elif not modelo.PALAVRA_NORMATIVA.search(r["enunciado"]):
        lacunas.append({"arquivo": arquivo, "linha": r["linha"], "tipo": "enunciado-sem-palavra-normativa",
                        "texto": r["nome"]})
    if not cenarios:
        lacunas.append({"arquivo": arquivo, "linha": r["linha"], "tipo": "requisito-sem-cenario", "texto": r["nome"]})
    return {"enunciado": r["enunciado"][:20000] or AUSENTE, "cenarios": cenarios, "nos": [], "fontes": [],
            "depende": []}


def _itens_lista(texto):
    itens = []
    for linha in texto.split("\n"):
        if m := re.match(r"^(?:[-*]|\d+\.)\s+(.*)$", linha):
            itens.append(m.group(1).strip())
        elif itens and linha[:1] in (" ", "\t") and linha.strip():
            itens[-1] += " " + linha.strip()
    if not itens and texto.strip():
        itens = [" ".join(p.split()) for p in texto.split("\n\n") if p.strip()]
    return [i[:2000] for i in itens if i]


def ler_decisoes(design):
    corpo = secoes(design).get("Decisions") or secoes(design).get("Decisões") or ""
    if not corpo:
        return []
    saida = []
    if re.search(r"(?m)^###\s+", corpo):
        for titulo, texto in secoes(corpo, 3).items():
            if titulo:
                saida.append((titulo, texto or titulo))
    else:
        for item in re.split(r"(?m)^(?=\d+\.\s|[-*]\s)", corpo):
            item = re.sub(r"^(?:\d+\.|[-*])\s+", "", item.strip())
            if item:
                saida.append((re.split(r"(?<=[.:])\s", " ".join(item.split()))[0], item))
    return [{"id": f"dec{i + 1}", "titulo": " ".join(t.replace("*", "").split())[:300], "texto": x[:20000]}
            for i, (t, x) in enumerate(saida)]


def nao_objetivos(design):
    s = secoes(design)
    if "Non-Goals" in s:
        return _itens_lista(s["Non-Goals"])
    metas = s.get("Goals / Non-Goals", "")
    m = re.search(r"\*\*Non-Goals:?\*\*:?(.*)\Z", metas, re.S)
    return _itens_lista(m.group(1).strip()) if m else []


def ler_tarefas(texto, arquivo, lacunas):
    tarefas, usados, grupo, soltas = [], set(), "", []
    for n, linha, nivel, titulo in linhas_com_titulos(texto):
        if nivel:
            grupo = titulo
            continue
        if m := _TAREFA.match(linha):
            corpo = m.group(2).strip()
            num = re.match(r"^(\d+(?:\.\d+)*)\.?\s+(.*)$", corpo)
            tid = num.group(1) if num and num.group(1) not in usados else f"t{len(tarefas) + 1}"
            usados.add(tid)
            tarefas.append({"id": tid, "titulo": (num.group(2) if num else corpo), "grupo": grupo,
                            "feita": m.group(1) in "xX"})
        elif linha.strip():
            if tarefas and linha[:1] in (" ", "\t"):
                tarefas[-1]["titulo"] += " " + linha.strip()
            else:
                soltas.append((n, linha))
    if soltas:
        lacunas.append({"arquivo": arquivo, "linha": soltas[0][0], "tipo": "conteudo-nao-mapeado",
                        "texto": "\n".join(x[1] for x in soltas)[:2000]})
    return tarefas


# ------------------------------------------------------------------ leitura da origem

def ler_origem(pasta):
    """Todos os arquivos do OpenSpec: {caminho relativo: bytes}. Links simbólicos para fora são recusados."""
    pasta = Path(pasta)
    if not pasta.is_dir() or not ((pasta / "specs").is_dir() or (pasta / "changes").is_dir()):
        raise ErroNorma("ORIGEM_INVALIDA", f"{pasta} não parece um diretório openspec (specs/ ou changes/)", "origem")
    saida = {}
    for p in sorted(pasta.rglob("*")):
        if not p.is_file():
            continue
        try:
            p.resolve().relative_to(pasta.resolve())
        except ValueError:
            raise ErroNorma("ORIGEM_INVALIDA", f"link simbólico para fora da origem: {p}", "origem")
        saida[p.relative_to(pasta).as_posix()] = p.read_bytes()
    return saida


def _texto(origem, caminho, lacunas):
    dados = origem.get(caminho)
    if dados is None:
        return None
    try:
        return dados.decode("utf-8").replace("\r\n", "\n")
    except UnicodeDecodeError:
        lacunas.append({"arquivo": caminho, "linha": 1, "tipo": "arquivo-nao-utf8",
                        "texto": "preservado em importacao/origem, não interpretado"})
        return None


def interpretar(origem):
    """Modelo intermediário da origem: specs, changes, lacunas e quais arquivos foram interpretados."""
    lacunas, usados = [], set()
    specs, changes = {}, []
    for caminho in sorted(origem):
        partes = caminho.split("/")
        if partes[0] == "specs" and partes[-1] == "spec.md" and len(partes) > 2:
            cap = "/".join(_slug(p) if not modelo.ID_CHANGE.match(p) else p for p in partes[1:-1])
            texto = _texto(origem, caminho, lacunas)
            if texto is None:
                continue
            usados.add(caminho)
            blocos = ler_requisitos(texto, caminho, lacunas, ("Purpose", "Propósito"))
            s = secoes(texto)
            reqs = [r for lista in blocos.values() for r in lista]
            specs[cap] = {"arquivo": caminho, "proposito": s.get("Purpose", s.get("Propósito", "")),
                          "requisitos": [(r["nome"], _conteudo(r, caminho, lacunas)) for r in reqs]}
    pastas = {}
    for caminho in origem:
        partes = caminho.split("/")
        if partes[0] != "changes" or len(partes) < 3:
            continue
        arquivada = partes[1] == "archive"
        if arquivada and len(partes) < 4:
            continue
        nome = partes[2] if arquivada else partes[1]
        pastas.setdefault((arquivada, nome), []).append(caminho)
    for (arquivada, nome), caminhos in sorted(pastas.items()):
        raiz = f"changes/{'archive/' if arquivada else ''}{nome}/"
        cid = nome if modelo.ID_CHANGE.match(nome) and len(nome) <= 80 else _slug(nome)
        textos = {c[len(raiz):]: _texto(origem, c, lacunas) for c in sorted(caminhos)}
        proposta, design, tarefas_md = (textos.get(x) or "" for x in ("proposal.md", "design.md", "tasks.md"))
        usados |= {raiz + x for x in ("proposal.md", "design.md", "tasks.md", ".openspec.yaml") if x in textos}
        deltas = []
        for rel, texto in textos.items():
            partes = rel.split("/")
            if partes[0] != "specs" or partes[-1] != "spec.md" or len(partes) < 3 or texto is None:
                continue
            usados.add(raiz + rel)
            cap = "/".join(p if modelo.ID_CHANGE.match(p) else _slug(p) for p in partes[1:-1])
            if any(re.match(r"^##\s+RENAMED", x) for x in texto.split("\n")):
                renome = {}
                corpo = secoes(texto).get("RENAMED Requirements", "")
                for linha in corpo.split("\n"):
                    if m := _RENOME.match(linha):
                        renome[m.group(1).upper()] = m.group(2).strip()
                        if len(renome) == 2:
                            deltas.append({"cap": cap, "op": "renomear", "nome": renome["FROM"], "novo": renome["TO"],
                                           "arquivo": raiz + rel})
                            renome = {}
            antes = len(lacunas)
            blocos = ler_requisitos(texto, raiz + rel, lacunas)
            # a seção RENAMED é lida acima; o texto dela não é lacuna
            lacunas[antes:] = [x for x in lacunas[antes:] if not x["texto"].lstrip().startswith("- FROM:")]
            for secao, lista in blocos.items():
                op = OPERACOES.get(secao.split()[0].upper()) if secao else None
                for r in lista:
                    if op is None:
                        lacunas.append({"arquivo": raiz + rel, "linha": r["linha"], "tipo": "delta-sem-operacao",
                                        "texto": r["nome"]})
                    elif op in ("adicionar", "modificar"):
                        deltas.append({"cap": cap, "op": op, "nome": r["nome"], "arquivo": raiz + rel,
                                       "conteudo": _conteudo(r, raiz + rel, lacunas)})
                    elif op == "remover":
                        deltas.append({"cap": cap, "op": op, "nome": r["nome"], "arquivo": raiz + rel,
                                       "motivo": r["enunciado"] or AUSENTE})
        for rel in textos:
            if raiz + rel not in usados and textos[rel] is not None:
                lacunas.append({"arquivo": raiz + rel, "linha": 1, "tipo": "arquivo-nao-mapeado",
                                "texto": "preservado em importacao/origem"})
        meta = {}
        for linha in (textos.get(".openspec.yaml") or "").split("\n"):
            if m := re.match(r"^([A-Za-z][\w-]*):\s*(.*?)\s*$", linha):
                meta[m.group(1)] = m.group(2)
        changes.append({"id": cid, "pasta": raiz.rstrip("/"), "arquivada": arquivada, "proposta": proposta,
                        "design": design, "tarefas": ler_tarefas(tarefas_md, raiz + "tasks.md", lacunas),
                        "deltas": deltas, "metadados": meta,
                        "hash": _sha("".join(f"{c}\0{_sha(origem[c])}\0" for c in sorted(caminhos)))})
    for caminho in sorted(origem):
        if caminho.split("/")[0] in ("specs", "changes"):
            if caminho not in usados and caminho.split("/")[0] == "specs":
                lacunas.append({"arquivo": caminho, "linha": 1, "tipo": "arquivo-nao-mapeado",
                                "texto": "preservado em importacao/origem"})
        else:
            lacunas.append({"arquivo": caminho, "linha": 1, "tipo": "arquivo-nao-mapeado",
                            "texto": "preservado em importacao/origem"})
    return {"specs": specs, "changes": changes, "lacunas": lacunas, "interpretados": usados}


# ------------------------------------------------------------------ plano

def _mapa(b):
    return repo._ler_json(b / "importacao" / "mapa.json", {"requisitos": {}, "changes": {}})


def _resolucao(resolucoes, chave, mapa_item, nativo, origem):
    """Escolha para um conflito: a informada agora ou a já registrada para o mesmo par de versões."""
    if chave in resolucoes:
        escolha = resolucoes[chave]
        if escolha not in ("manter", "origem"):
            raise ErroNorma("RESOLUCAO_INVALIDA", f"resolução inválida para {chave}: {escolha!r}", "resolucoes",
                            "Use 'manter' (fica o nativo) ou 'origem' (substitui)")
        return escolha
    anterior = (mapa_item or {}).get("resolucao")
    if anterior and anterior["hashNativo"] == nativo and anterior["hashOrigem"] == origem:
        return anterior["escolha"]
    return None


def _plano_specs(b, modelo_origem, mapa, resolucoes, agora):
    specs, conflitos, acoes, ids = {}, [], [], {}
    novas_chaves = dict(mapa["requisitos"])
    for cap, info in sorted(modelo_origem["specs"].items()):
        atual = repo.ler_spec(b, cap)
        spec = json.loads(json.dumps(atual)) if atual else modelo.spec_vazia(cap)
        if not atual or not spec.get("proposito"):
            spec["proposito"] = info["proposito"]
        operacoes = []
        usados = {r["id"] for r in spec["requisitos"]} | {r["id"] for r in spec["removidos"]}
        vistos = set()
        for nome, conteudo in info["requisitos"]:
            chave = f"{cap}::{nome}"
            if chave in vistos:
                conflitos.append({"chave": chave, "tipo": "nome-duplicado-na-origem",
                                  "mensagem": f"{cap}: requisito repetido na origem: {nome}", "exigeResolucao": False})
                continue
            vistos.add(chave)
            hash_origem = modelo.hash_requisito(nome, conteudo)
            item = mapa["requisitos"].get(chave)
            rid = item["id"] if item else _slug(nome, usados)
            usados.add(rid)
            ids[(cap, nome)] = rid
            existente = modelo.requisito_de(spec, rid)
            registro = {"id": rid, "hashOrigem": hash_origem, "hashImportado": hash_origem}
            escolha = None
            if item is None and existente is None:
                acao = "criar"
            elif existente is None:
                escolha = _resolucao(resolucoes, chave, item, "removido", hash_origem)
                if escolha is None:
                    conflitos.append({"chave": chave, "tipo": "removido-nativamente", "exigeResolucao": True,
                                      "mensagem": f"{cap}#{rid} foi removido no kg e continua na origem"})
                    continue
                acao = "criar" if escolha == "origem" else "manter"
                registro["resolucao"] = {"escolha": escolha, "hashNativo": "removido", "hashOrigem": hash_origem}
                if escolha == "origem":
                    spec["removidos"] = [r for r in spec["removidos"] if r["id"] != rid]
            else:
                nativo_mudou = existente["hash"] != (item or {}).get("hashImportado")
                if existente["hash"] == hash_origem:
                    acao = "manter"
                elif not nativo_mudou:
                    acao = "atualizar"
                else:
                    escolha = _resolucao(resolucoes, chave, item, existente["hash"], hash_origem)
                    if escolha is None:
                        conflitos.append({"chave": chave, "tipo": "modificado-nativamente", "exigeResolucao": True,
                                          "mensagem": f"{cap}#{rid} foi modificado no kg e difere da origem"})
                        continue
                    acao = "atualizar" if escolha == "origem" else "manter"
                    registro.update(hashImportado=(item or {}).get("hashImportado"),
                                    resolucao={"escolha": escolha, "hashNativo": existente["hash"],
                                               "hashOrigem": hash_origem})
                    if escolha == "origem":
                        registro["hashImportado"] = hash_origem
            novas_chaves[chave] = registro
            if acao == "manter":
                continue
            novo = {"id": rid, "nome": nome, "revisao": (existente["revisao"] + 1) if existente else 1,
                    "hash": hash_origem, **conteudo, "atualizadoPorChange": "importacao-openspec", "atualizadoEm": agora}
            if existente:
                spec["requisitos"][spec["requisitos"].index(existente)] = novo
            else:
                spec["requisitos"].append(novo)
            operacoes.append({"operacao": "adicionar" if acao == "criar" else "modificar", "requisito": rid,
                              "hashNovo": hash_origem})
            acoes.append({"tipo": "requisito", "acao": acao, "id": f"{cap}#{rid}", "arquivo": info["arquivo"],
                          "hash": hash_origem})
        for chave, item in mapa["requisitos"].items():
            if chave.startswith(cap + "::") and chave not in vistos and modelo.requisito_de(spec, item["id"]):
                conflitos.append({"chave": chave, "tipo": "removido-na-origem", "exigeResolucao": False,
                                  "mensagem": f"{cap}#{item['id']} saiu da origem; permanece no kg (remova por uma "
                                              "Change se for o caso)"})
        if operacoes:
            spec["revisao"] += 1
            spec["requisitos"].sort(key=lambda r: r["id"])
            spec["historico"].append({"revisao": spec["revisao"], "change": "importacao-openspec", "em": agora,
                                      "por": "importador", "operacoes": operacoes})
        if operacoes or not atual:
            specs[cap] = spec
    return specs, conflitos, acoes, novas_chaves, ids


def _contrato(c, specs_resultantes, ids, lacunas):
    s = secoes(c["proposta"])
    por_que = s.get("Why") or s.get("Por quê") or ""
    mudancas_txt = _itens_lista(s.get("What Changes") or s.get("O que muda") or "")

    def falta(campo):
        lacunas.append({"arquivo": c["pasta"] + "/proposal.md", "linha": 1, "tipo": "campo-ausente", "texto": campo})
        return AUSENTE

    deltas, usados_delta, ids_locais = [], set(), dict(ids)
    for i, d in enumerate(sorted(c["deltas"], key=lambda x: (x["op"] != "renomear", x["cap"], x["nome"]))):
        spec = specs_resultantes.get(d["cap"])
        por_nome = {r["nome"]: r for r in (spec or {}).get("requisitos", [])}
        nomes = [d["nome"], d.get("novo")]
        achado = next((por_nome[n] for n in nomes if n in por_nome), None)
        rid = (achado or {}).get("id") or next((ids_locais[(d["cap"], n)] for n in nomes if (d["cap"], n) in ids_locais),
                                              None) or _slug(d["nome"])
        for n in filter(None, nomes):
            ids_locais.setdefault((d["cap"], n), rid)
        if (d["cap"], rid, d["op"]) in usados_delta:
            lacunas.append({"arquivo": d["arquivo"], "linha": 1, "tipo": "delta-repetido", "texto": d["nome"]})
            continue
        usados_delta.add((d["cap"], rid, d["op"]))
        item = {"id": f"d{i + 1}", "capacidade": d["cap"], "operacao": d["op"], "requisito": rid}
        if d["op"] == "adicionar":
            item["nome"] = d["nome"]
        if d["op"] == "renomear":
            item["novoNome"] = d["novo"]
        if d["op"] == "remover":
            item["motivo"] = d["motivo"]
        if d.get("conteudo"):
            item["conteudo"] = d["conteudo"]
        if d["op"] != "adicionar":
            if achado:
                item["base"] = {"revisao": achado["revisao"], "hash": achado["hash"]}
                if d["op"] == "modificar" and not c["arquivada"]:
                    novos = {x["id"] for x in d["conteudo"]["cenarios"]}
                    if omitidos := [x["id"] for x in achado.get("cenarios", []) if x["id"] not in novos]:
                        lacunas.append({"arquivo": d["arquivo"], "linha": 1, "tipo": "cenario-omitido-na-modificacao",
                                        "texto": f"{d['nome']}: {', '.join(omitidos)} (revisar antes de propor)"})
            elif not c["arquivada"]:
                lacunas.append({"arquivo": d["arquivo"], "linha": 1, "tipo": "delta-sem-alvo",
                                "texto": f"{d['op']} de requisito que não está na spec vigente: {d['nome']} "
                                         "(revisar antes de propor)"})
        deltas.append(item)
    tarefas = [{"id": t["id"], "titulo": t["titulo"][:1000], "obrigatoria": True, "depende": [], "cenarios": [],
                "escopo": [], "criterios": [], **({"descricao": t["grupo"]} if t["grupo"] else {})}
               for t in c["tarefas"]]
    primeira = next((p for p in por_que.split("\n\n") if p.strip()), "")
    bruto = {"id": c["id"], "titulo": c["id"].replace("-", " ").capitalize()[:200],
             "motivacao": por_que[:20000] or None,
             "objetivo": " ".join(primeira.split())[:20000] or falta("Why (objetivo)"),
             "escopo": mudancas_txt or [falta("What Changes (escopo)")], "naoObjetivos": nao_objetivos(c["design"]),
             "design": c["design"][:100000], "dependencias": [], "decisoes": ler_decisoes(c["design"]),
             "deltas": deltas, "tarefas": tarefas,
             "origem": {"formato": "openspec", "pasta": c["pasta"], "hash": c["hash"], "metadados": c["metadados"],
                        "arquivada": c["arquivada"]}}
    return modelo.normalizar_contrato({k: v for k, v in bruto.items() if v is not None}, estrito=False)


def _impressao_nativa(c):
    """O que, se mudar no kg, torna a Change importada 'modificada nativamente'."""
    e = c["estado"]
    return _sha(json.dumps([e["hash"], e["estado"], {k: v.get("status") for k, v in sorted(e["tarefas"].items())},
                            len(e.get("evidencias", [])), bool(e.get("aprovacao"))], sort_keys=True))


def _change_importada(c, contrato, pedido, grafo, lacunas):
    hash_ = modelo.hash_contrato(contrato)
    situacao = "arquivada" if c["arquivada"] else "rascunho"
    tarefas = {}
    for t in c["tarefas"]:
        op = {"status": "concluida" if t["feita"] else "pendente", "tentativas": [], "atualizadoEm": pedido.agora,
              "atualizadoPor": pedido.por}
        if t["feita"]:
            op.update(importada=True, evidencia="desconhecida")
        tarefas[t["id"]] = op
    estado = {"versao": 1, "id": contrato["id"], "estado": situacao, "revisao": 1, "hash": hash_,
              "criadoEm": pedido.agora, "criadoPor": pedido.por, "aprovacao": None, "verificacao": None,
              "consolidacao": None, "evidencias": [], "historico": [], "tarefas": tarefas,
              "importada": {"de": "openspec", "pasta": c["pasta"], "hash": c["hash"], "arquivada": c["arquivada"],
                            "conformidade": "desconhecida"}}
    mudancas.registrar(estado, pedido, "importar", para=situacao)
    novo = {"contrato": contrato, "estado": estado, "canvas": None,
            "manifesto": {"revisoes": [{"revisao": 1, "hash": hash_, "em": pedido.agora, "por": pedido.por}]}}
    proprias = [x for x in lacunas if x["arquivo"].startswith(c["pasta"] + "/")]
    texto = ("Change importada do OpenSpec (`" + c["pasta"] + "`). Não há aprovação nem verificação retroativas: tarefas "
             "marcadas são histórico sem evidência.")
    if proprias:
        texto += "\n\n**Itens que exigem revisão humana**\n" + "\n".join(
            f"- `{x['arquivo']}:{x['linha']}` {x['tipo']}: {' '.join(x['texto'].split())[:160]}" for x in proprias[:60])
        if len(proprias) > 60:
            texto += f"\n- e mais {len(proprias) - 60} no relatório da importação"
    novo["canvas"] = apresentacao.gerar(contrato, 1, hash_, [n["id"] for n in grafo["nos"]], [
        {"id": "importacao", "tipo": "markdown", "texto": texto[:19000].replace("[[preencher:", "[ [preencher:")}])
    return novo


def planejar(raiz, pasta, pedido, resolucoes=None):
    """Tudo que a importação faria, sem escrever. Devolve (relatório, escritas)."""
    b = repo.base(raiz)
    origem = ler_origem(pasta)
    m = interpretar(origem)
    mapa = _mapa(b)
    resolucoes = resolucoes or {}
    lacunas, erros = m["lacunas"], []
    for caminho, dados in origem.items():
        achados = segredos.varrer({"texto": dados.decode("utf-8", "replace")})
        if achados:
            erros.append({"arquivo": caminho, "codigo": "SEGREDO", "mensagem": f"possível segredo ({achados[0][1]}): "
                          "remova da origem ou confirme com o usuário (segredo_confirmado)"})
    specs, conflitos, acoes, chaves, ids = _plano_specs(b, m, mapa, resolucoes, pedido.agora)
    finais = {cap: specs.get(cap) or repo.ler_spec(b, cap) for cap in set(specs) | set(repo.capacidades(b))}
    grafo = armazenamento.carregar(raiz)
    changes, chaves_change = [], dict(mapa["changes"])
    usados = set()
    for c in m["changes"]:
        if c["id"] in usados:
            c = dict(c, id=_slug(c["id"] + "-arquivada", usados))
        usados.add(c["id"])
        item = mapa["changes"].get(c["pasta"])
        cid = item["id"] if item else c["id"]
        c = dict(c, id=cid)
        chave = c["pasta"]
        existente = repo.ler_change(b, cid) if repo.existe(b, cid) else None
        escolha = None
        if existente and not item:
            conflitos.append({"chave": chave, "tipo": "id-nativo-existente", "exigeResolucao": True,
                              "mensagem": f"já existe uma Change nativa '{cid}'"})
            if _resolucao(resolucoes, chave, None, _impressao_nativa(existente), c["hash"]) != "manter":
                continue
            chaves_change[chave] = {"id": cid, "hashOrigem": c["hash"], "impressao": None, "resolucao": {
                "escolha": "manter", "hashNativo": _impressao_nativa(existente), "hashOrigem": c["hash"]}}
            conflitos.pop()
            continue
        if existente:
            nativa = _impressao_nativa(existente)
            mudou_nativo = nativa != item.get("impressao")
            mudou_origem = c["hash"] != item["hashOrigem"]
            if not mudou_origem and not mudou_nativo:
                continue
            if mudou_nativo:
                escolha = _resolucao(resolucoes, chave, item, nativa, c["hash"])
                if escolha is None:
                    conflitos.append({"chave": chave, "tipo": "modificado-nativamente", "exigeResolucao": True,
                                      "mensagem": f"a Change {cid} foi modificada no kg depois da importação"})
                    continue
                chaves_change[chave] = dict(item, resolucao={"escolha": escolha, "hashNativo": nativa,
                                                             "hashOrigem": c["hash"]})
                if escolha == "manter":
                    continue
        try:
            contrato = _contrato(c, finais, ids, lacunas)
            novo = _change_importada(c, contrato, pedido, grafo, lacunas)
        except ErroNorma as e:
            erros.append({"arquivo": c["pasta"], "codigo": e.codigo, "mensagem": e.mensagem,
                          "erros": (e.erros or [])[:20]})
            continue
        if existente:
            # substitui pela origem como revisão nova, preservando o histórico anterior
            rev = existente["estado"]["revisao"] + 1
            novo["estado"].update(revisao=rev, historico=existente["estado"]["historico"] + novo["estado"]["historico"],
                                  criadoEm=existente["estado"]["criadoEm"], criadoPor=existente["estado"]["criadoPor"])
            novo["canvas"]["mudanca"]["revisao"] = rev
            novo["manifesto"]["revisoes"] = existente["manifesto"]["revisoes"] + [
                {"revisao": rev, "hash": novo["estado"]["hash"], "em": pedido.agora, "por": pedido.por}]
        chaves_change[chave] = {"id": cid, "hashOrigem": c["hash"], "impressao": _impressao_nativa(novo)}
        changes.append(novo)
        acoes.append({"tipo": "change", "acao": "atualizar" if existente else "criar", "id": cid,
                      "arquivo": c["pasta"], "hash": c["hash"], "arquivada": c["arquivada"]})
    snapshot = _sha("".join(f"{k}\0{_sha(v)}\0" for k, v in sorted(origem.items())))
    contagens = {
        "arquivos": len(origem), "capacidades": len(m["specs"]),
        "requisitos": sum(len(s["requisitos"]) for s in m["specs"].values()),
        "cenarios": sum(len(r[1]["cenarios"]) for s in m["specs"].values() for r in s["requisitos"]),
        "changesAtivas": sum(not c["arquivada"] for c in m["changes"]),
        "changesArquivadas": sum(c["arquivada"] for c in m["changes"]),
        "deltas": sum(len(c["deltas"]) for c in m["changes"]),
        "cenariosEmDeltas": sum(len((d.get("conteudo") or {}).get("cenarios", [])) for c in m["changes"]
                                for d in c["deltas"]),
        "tarefas": sum(len(c["tarefas"]) for c in m["changes"]),
        "tarefasConcluidas": sum(t["feita"] for c in m["changes"] for t in c["tarefas"])}
    relatorio = {
        "origem": str(pasta), "snapshot": snapshot, "contagens": contagens, "acoes": acoes, "conflitos": conflitos,
        "erros": erros, "lacunas": lacunas,
        "arquivos": [{"arquivo": k, "hash": _sha(v), "interpretado": k in m["interpretados"]}
                     for k, v in sorted(origem.items())],
        "aplicavel": not erros and not any(x["exigeResolucao"] for x in conflitos)}
    escritas = {"specs": specs, "changes": changes, "origem": origem, "snapshot": snapshot,
                "mapa": {"requisitos": chaves, "changes": chaves_change, "snapshot": snapshot}}
    return relatorio, escritas


def simular(raiz, pasta, resolucoes=None):
    """Dry-run: nada é gravado (nem trava de escrita)."""
    pedido = mudancas.Pedido(raiz, "simulacao", "simulacao")
    with arquivos.leitura(repo.base(raiz)):
        relatorio, _ = planejar(raiz, pasta, pedido, resolucoes)
    return dict(relatorio, simulacao=True)


def aplicar(raiz, pasta, resolucoes=None, por=None, sessao=None, segredo_confirmado=False):
    """Importa numa única transação, com backup do que existia. Reimportar o mesmo conteúdo não muda nada."""
    pedido = mudancas.Pedido(raiz, por, sessao)
    with arquivos.transacao(pedido.base) as lote:
        b = pedido.base
        relatorio, e = planejar(raiz, pasta, pedido, resolucoes)
        erros = [x for x in relatorio["erros"] if not (segredo_confirmado and x["codigo"] == "SEGREDO")]
        pendentes = [x for x in relatorio["conflitos"] if x["exigeResolucao"]]
        if erros:
            raise ErroNorma("IMPORTACAO_COM_ERROS", f"{len(erros)} erro(s): {erros[0]['arquivo']}: "
                            f"{erros[0]['mensagem']}", "origem", "Veja o dry-run", erros=erros)
        if pendentes:
            raise ErroNorma("IMPORTACAO_EM_CONFLITO", f"{len(pendentes)} conflito(s) exigem resolução: "
                            f"{pendentes[0]['mensagem']}", "resolucoes",
                            "Repita com resolucoes={chave: 'manter'|'origem'}",
                            extra={"conflitos": pendentes})
        mapa_antes = _mapa(b)
        mapa_novo = e["mapa"]
        if not relatorio["acoes"] and mapa_novo == mapa_antes:
            return dict(relatorio, aplicado=True, mudou=False)
        ident = f"imp-{pedido.agora.replace(':', '').replace('-', '')}-{e['snapshot'][7:15]}"
        n = 2
        while (b / "importacao" / "backups" / ident).exists():
            ident, n = f"{ident.split('_')[0]}_{n}", n + 1
        for spec in e["specs"].values():
            repo.gravar_spec(lote, spec)
        for c in e["changes"]:
            repo.gravar_change(lote, c, contrato_mudou=True)
        for caminho, dados in e["origem"].items():
            lote.escrever(f"importacao/origem/{e['snapshot'][7:23]}/{caminho}", dados)
        lote.escrever("importacao/mapa.json", repo.dumps(mapa_novo))
        lote.escrever(f"importacao/relatorios/{ident}.json", repo.dumps(dict(relatorio, id=ident, em=pedido.agora,
                                                                             por=pedido.por, sessao=pedido.sessao)))
        # backup: o conteúdo anterior de tudo que o lote substitui, e o hash do que ele deixa
        manifesto = {"id": ident, "em": pedido.agora, "por": pedido.por, "snapshot": e["snapshot"], "arquivos": []}
        for relativo, novo in list(lote.ops.items()):
            if relativo.startswith("importacao/origem/"):
                continue
            atual = b / relativo
            existia = atual.is_file()
            if existia:
                lote.escrever(f"importacao/backups/{ident}/arquivos/{relativo}", atual.read_bytes())
            manifesto["arquivos"].append({"arquivo": relativo, "existia": existia,
                                          "depois": _sha(novo) if novo is not None else None})
        lote.escrever(f"importacao/backups/{ident}/manifesto.json", repo.dumps(manifesto))
    return dict(relatorio, aplicado=True, mudou=True, id=ident, backup=f"importacao/backups/{ident}")


def reverter(raiz, ident, forcar=False, por=None, sessao=None):
    """Desfaz uma importação a partir do backup; recusa se algo mudou depois (salvo `forcar`)."""
    pedido = mudancas.Pedido(raiz, por, sessao)
    if not re.match(r"^imp-[A-Za-z0-9_-]+$", ident or ""):
        raise ErroNorma("IMPORTACAO_INEXISTENTE", f"id de importação inválido: {ident!r}", "id")
    with arquivos.transacao(pedido.base) as lote:
        b = pedido.base
        pasta = b / "importacao" / "backups" / ident
        manifesto = repo._ler_json(pasta / "manifesto.json")
        if manifesto is None:
            raise ErroNorma("IMPORTACAO_INEXISTENTE", f"backup não encontrado: {ident}", "id")
        if manifesto.get("revertido"):
            return {"id": ident, "jaRevertida": True}
        mudados = [a["arquivo"] for a in manifesto["arquivos"]
                   if a["depois"] and (b / a["arquivo"]).is_file() and _sha((b / a["arquivo"]).read_bytes()) != a["depois"]]
        if mudados and not forcar:
            raise ErroNorma("DADOS_MUDARAM", "há dados alterados depois da importação: " + ", ".join(mudados[:8]),
                            "arquivos", "Reverta com forcar=true só se puder descartar essas alterações")
        for a in manifesto["arquivos"]:
            if a["existia"]:
                lote.escrever(a["arquivo"], (pasta / "arquivos" / a["arquivo"]).read_bytes())
            else:
                lote.remover(a["arquivo"])
        lote.escrever(f"importacao/backups/{ident}/manifesto.json",
                      repo.dumps(dict(manifesto, revertido={"em": pedido.agora, "por": pedido.por})))
    _podar_vazios(pedido.base / "changes")
    _podar_vazios(pedido.base / "specs")
    return {"id": ident, "revertida": True, "arquivos": len(manifesto["arquivos"])}


def _podar_vazios(pasta):
    if pasta.is_dir():
        for d in sorted((x for x in pasta.rglob("*") if x.is_dir()), key=lambda x: -len(x.parts)):
            if not any(d.iterdir()):
                d.rmdir()


def conferir(raiz, pasta):
    """Comparação independente do parser: conta cabeçalhos e caixas nos Markdown e confronta com o que está no kg."""
    origem = ler_origem(pasta)
    b = repo.base(raiz)

    def contar(prefixo, padrao, filtro):
        return sum(1 for k, v in origem.items() if filtro(k)
                   for _, linha, nivel, _t in linhas_com_titulos(v.decode("utf-8", "replace").replace("\r\n", "\n"))
                   if linha.startswith(prefixo) and re.match(padrao, linha))

    def vigente(k):
        return k.startswith("specs/") and k.endswith("/spec.md")

    def tarefas(k):
        return k.startswith("changes/") and k.endswith("/tasks.md")

    def delta(k):
        return k.startswith("changes/") and "/specs/" in k and k.endswith("/spec.md")

    na_origem = {"requisitos": contar("###", r"###\s+Requirement:", vigente),
                 "cenarios": contar("####", r"####\s+Scenario:", vigente),
                 "cenariosEmDeltas": contar("####", r"####\s+Scenario:", delta),
                 "tarefas": contar("", r"\s*[-*]\s+\[[ xX]\]\s", tarefas),
                 "tarefasConcluidas": contar("", r"\s*[-*]\s+\[[xX]\]\s", tarefas)}
    with arquivos.leitura(b):
        mapa = _mapa(b)
        specs = repo.ler_specs(b)
        reqs = []
        for chave, item in mapa["requisitos"].items():
            r = modelo.requisito_de(specs.get(chave.split("::")[0]), item["id"])
            if r:
                reqs.append(r)
        changes = [repo.ler_change(b, i["id"]) for i in mapa["changes"].values() if repo.existe(b, i["id"])]
    no_kg = {"requisitos": len(reqs), "cenarios": sum(len(r["cenarios"]) for r in reqs),
             "cenariosEmDeltas": sum(len((d.get("conteudo") or {}).get("cenarios", [])) for c in changes
                                     for d in c["contrato"]["deltas"]),
             "tarefas": sum(len(c["contrato"]["tarefas"]) for c in changes),
             "tarefasConcluidas": sum(t.get("status") == "concluida" for c in changes
                                      for t in c["estado"]["tarefas"].values())}
    changes_origem = len({tuple(k.split("/")[:3 if k.startswith("changes/archive/") else 2]) for k in origem
                          if k.startswith("changes/") and len(k.split("/")) > (3 if k.startswith("changes/archive/") else 2)})
    na_origem["changes"], no_kg["changes"] = changes_origem, len(changes)
    diferencas = {k: {"origem": na_origem[k], "kg": no_kg[k]} for k in na_origem if na_origem[k] != no_kg[k]}
    snapshot = _sha("".join(f"{k}\0{_sha(v)}\0" for k, v in sorted(origem.items())))
    return {"origem": na_origem, "kg": no_kg, "diferencas": diferencas, "confere": not diferencas,
            "mesmoSnapshot": mapa.get("snapshot") == snapshot, "snapshot": snapshot}
