"""Modelo normativo (puro, sem disco): contrato da Change, requisitos, cenários, deltas, tarefas e invariantes.

A ordem canônica dos campos é a daqui; o hash da revisão é o da serialização TOON canônica do contrato. Estado de
execução (progresso, aprovação, evidências) não entra no contrato, então avançar uma tarefa não muda a revisão.
"""

import copy
import hashlib
import re

from . import ErroNorma
from .. import toon
from ..fontes import parse_fonte_texto
from ..modelo import slugificar

ESQUEMA = 1
ID_CHANGE = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")
ID_ITEM = re.compile(r"^[A-Za-z0-9]+(?:[-._][A-Za-z0-9]+)*$")
ID_NO = re.compile(r"^[a-z0-9-]+:[a-z0-9]+(?:-[a-z0-9]+)*$")
OPERACOES = ("adicionar", "modificar", "remover", "renomear")
NIVEIS = ("simples", "medio", "alto", "complexo")
PALAVRA_NORMATIVA = re.compile(r"\b(SHALL|MUST|DEVE|DEVEM)\b")
GATILHO = re.compile(r"^\W*(WHEN|QUANDO)\b", re.IGNORECASE)
RESULTADO = re.compile(r"^\W*(THEN|ENTÃO|ENTAO)\b", re.IGNORECASE)
CAMPOS_REQUISITO = ("enunciado", "cenarios", "nos", "fontes", "depende")
TEXTO_MAXIMO = 20_000
LIMITE_ITENS = 500


def erro(codigo, mensagem, caminho="", dica=""):
    return ErroNorma(codigo, mensagem, caminho, dica)


FASE_ID = re.compile(r"^F[0-9A-Za-z.-]{1,20}$")


def normalizar_fase(bruto, caminho="fase"):
    """Fase de planejamento {id, nome?}; None remove. Metadado operacional: fica no estado, fora do hash."""
    if bruto is None:
        return None
    if isinstance(bruto, str):
        bruto = {"id": bruto}
    if not isinstance(bruto, dict) or set(bruto) - {"id", "nome"}:
        raise erro("FASE_INVALIDA", "fase deve ser {id, nome?}", caminho, "Ex.: {\"id\": \"F2\", \"nome\": \"Operação\"}")
    fid = bruto.get("id")
    if not isinstance(fid, str) or not FASE_ID.match(fid):
        raise erro("FASE_INVALIDA", f"id de fase inválido: {fid!r}", f"{caminho}.id",
                   "Use F seguido de 1 a 20 letras, dígitos, '.' ou '-' (ex.: F2, F001, F2.1)")
    saida = {"id": fid}
    nome = bruto.get("nome")
    if nome is not None:
        if not isinstance(nome, str) or not nome.strip() or "\n" in nome or len(nome) > 120:
            raise erro("FASE_INVALIDA", "nome de fase inválido", f"{caminho}.nome", "Uma linha, até 120 caracteres")
        saida["nome"] = nome.strip()
    return saida


def sha(texto):
    return "sha256:" + hashlib.sha256(texto.encode("utf-8")).hexdigest()


def conferir_capacidade(cap, caminho="capacidade"):
    partes = cap.split("/") if isinstance(cap, str) else []
    if not partes or len(partes) > 6 or any(not ID_CHANGE.match(p) or len(p) > 80 for p in partes):
        raise erro("CAPACIDADE_INVALIDA", f"capacidade inválida: {cap!r}", caminho,
                   "Use segmentos kebab-case separados por '/', até 6 níveis (ex.: grafo/modelo)")
    return cap


def ref_requisito(cap, req):
    return f"{cap}#{req}"


def ref_cenario(cap, req, cen):
    return f"{cap}#{req}#{cen}"


# ------------------------------------------------------------------ coerção com diagnóstico localizado

class _Problemas(list):
    def add(self, caminho, mensagem, dica="", codigo="CONTRATO_INVALIDO"):
        self.append({"codigo": codigo, "caminho": caminho, "mensagem": mensagem, **({"dica": dica} if dica else {})})

    def levantar(self, codigo="CONTRATO_INVALIDO"):
        if self:
            primeiro = self[0]
            resto = f" (e mais {len(self) - 1}; veja 'erros')" if len(self) > 1 else ""
            raise ErroNorma(primeiro.get("codigo", codigo), primeiro["mensagem"] + resto, primeiro["caminho"],
                            primeiro.get("dica", ""), erros=list(self))


def _texto(p, v, caminho, obrigatorio=True, maximo=TEXTO_MAXIMO, linha=False):
    if v is None or (isinstance(v, str) and not v.strip()):
        if obrigatorio:
            p.add(caminho, "campo obrigatório ausente ou vazio", "Preencha o texto")
        return None
    if not isinstance(v, str):
        p.add(caminho, "esperado texto")
        return None
    v = v.replace("\r\n", "\n").strip()
    if len(v) > maximo:
        p.add(caminho, f"texto com {len(v)} caracteres; máximo {maximo}", "Resuma ou divida")
    if linha and "\n" in v:
        p.add(caminho, "esperada uma única linha")
    return v


def _lista(p, v, caminho, obrigatoria=False, minimo=0):
    if v is None:
        if obrigatoria:
            p.add(caminho, "campo obrigatório ausente", "Use uma lista (pode ser vazia quando permitido)")
        return []
    if not isinstance(v, list):
        p.add(caminho, "esperada uma lista")
        return []
    if len(v) < minimo:
        p.add(caminho, f"a lista precisa de ao menos {minimo} item(ns)")
    if len(v) > LIMITE_ITENS:
        p.add(caminho, f"lista com {len(v)} itens; máximo {LIMITE_ITENS}")
        return []
    return v


def _textos(p, v, caminho, obrigatoria=False, minimo=0, maximo=2000):
    return [t for i, x in enumerate(_lista(p, v, caminho, obrigatoria, minimo))
            if (t := _texto(p, x, f"{caminho}[{i}]", maximo=maximo)) is not None]


def _objeto(p, v, caminho, aceitos):
    if not isinstance(v, dict):
        p.add(caminho, "esperado um objeto")
        return {}
    for k in v:
        if k not in aceitos:
            p.add(f"{caminho}.{k}" if caminho else k, f"campo desconhecido: {k}", "Campos aceitos: " + ", ".join(aceitos))
    return v


def _ident(p, v, caminho, padrao=ID_ITEM):
    if not isinstance(v, str) or not padrao.match(v) or len(v) > 80:
        p.add(caminho, f"id inválido: {v!r}", "Use letras, dígitos, '-', '.' ou '_' (até 80)")
        return None
    return v


def _unicos(p, itens, caminho, chave="id"):
    vistos = set()
    for i, x in enumerate(itens):
        v = x.get(chave) if isinstance(x, dict) else x
        if v in vistos:
            p.add(f"{caminho}[{i}]", f"{chave} duplicado: {v}", codigo="ID_DUPLICADO")
        vistos.add(v)


def ciclo_em(grafo):
    """Um ciclo (lista de ids) no grafo de dependências {id: [ids]}, ou None."""
    estado, pilha = {}, []

    def visitar(n):
        estado[n] = 1
        pilha.append(n)
        for m in grafo.get(n, ()):
            if m not in grafo:
                continue
            if estado.get(m) == 1:
                return pilha[pilha.index(m):] + [m]
            if not estado.get(m) and (c := visitar(m)):
                return c
        estado[n] = 2
        pilha.pop()
        return None

    for n in grafo:
        if not estado.get(n) and (c := visitar(n)):
            return c
    return None


# ------------------------------------------------------------------ cenários e conteúdo de requisito

def _cenarios(p, v, caminho, estrito):
    saida = []
    for i, c in enumerate(_lista(p, v, caminho)):
        onde = f"{caminho}[{i}]"
        c = _objeto(p, c, onde, ("id", "nome", "obrigatorio", "passos"))
        nome = _texto(p, c.get("nome"), f"{onde}.nome", linha=True, maximo=300)
        cid = c.get("id") or (slugificar(nome)[:80].strip("-") if nome else None)
        cid = _ident(p, cid, f"{onde}.id")
        passos = _textos(p, c.get("passos"), f"{onde}.passos", obrigatoria=True, minimo=1)
        if estrito and passos and not (any(GATILHO.match(x) for x in passos) and any(RESULTADO.match(x) for x in passos)):
            p.add(f"{onde}.passos", "o cenário precisa de um passo WHEN/QUANDO e um THEN/ENTÃO", codigo="CENARIO_INVALIDO")
        obrig = c.get("obrigatorio", True)
        if not isinstance(obrig, bool):
            p.add(f"{onde}.obrigatorio", "esperado true ou false")
        saida.append({"id": cid, "nome": nome, "obrigatorio": bool(obrig), "passos": passos})
    _unicos(p, saida, caminho)
    return saida


def _conteudo(p, v, caminho, estrito=True):
    v = _objeto(p, v, caminho, CAMPOS_REQUISITO)
    enunciado = _texto(p, v.get("enunciado"), f"{caminho}.enunciado")
    if estrito and enunciado and not PALAVRA_NORMATIVA.search(enunciado):
        p.add(f"{caminho}.enunciado", "enunciado sem palavra normativa (SHALL, MUST, DEVE ou DEVEM)",
              "Escreva o que o produto DEVE fazer", "ENUNCIADO_NAO_NORMATIVO")
    cenarios = _cenarios(p, v.get("cenarios"), f"{caminho}.cenarios", estrito)
    if estrito and not cenarios:
        p.add(f"{caminho}.cenarios", "o requisito precisa de ao menos um cenário de aceitação", codigo="CENARIO_AUSENTE")
    nos = _textos(p, v.get("nos"), f"{caminho}.nos")
    for i, n in enumerate(nos):
        if not ID_NO.match(n):
            p.add(f"{caminho}.nos[{i}]", f"id de nó inválido: {n!r}", "Use <tipo>:<slug>", "REFERENCIA_INVALIDA")
    fontes = _textos(p, v.get("fontes"), f"{caminho}.fontes")
    for i, f in enumerate(fontes):
        try:
            parse_fonte_texto(f)
        except Exception as e:  # noqa: BLE001 — qualquer notação inválida vira diagnóstico localizado
            p.add(f"{caminho}.fontes[{i}]", str(e), codigo="REFERENCIA_INVALIDA")
    depende = _textos(p, v.get("depende"), f"{caminho}.depende")
    for i, d in enumerate(depende):
        if d.count("#") != 1:
            p.add(f"{caminho}.depende[{i}]", f"referência de requisito inválida: {d!r}",
                  "Use <capacidade>#<requisito>", "REFERENCIA_INVALIDA")
    return {"enunciado": enunciado, "cenarios": cenarios, "nos": list(dict.fromkeys(nos)),
            "fontes": list(dict.fromkeys(fontes)), "depende": list(dict.fromkeys(depende))}


def hash_requisito(nome, conteudo):
    return sha(toon.codificar({"nome": nome, **{k: conteudo.get(k) or ([] if k != "enunciado" else "")
                                                for k in CAMPOS_REQUISITO}}))


# ------------------------------------------------------------------ contrato da Change

CAMPOS_CONTRATO = ("esquema", "id", "titulo", "motivacao", "objetivo", "escopo", "naoObjetivos", "design",
                   "dependencias", "decisoes", "deltas", "tarefas", "origem")
OBRIGATORIOS = ("id", "titulo", "objetivo", "escopo", "naoObjetivos", "design", "decisoes", "deltas", "tarefas")
CAMPOS_DELTA = ("id", "capacidade", "operacao", "requisito", "nome", "novoNome", "motivo", "base", "conteudo",
                "cenariosRemovidos")
CAMPOS_TAREFA = ("id", "titulo", "descricao", "obrigatoria", "depende", "cenarios", "escopo", "criterios")


def _delta(p, d, i, estrito):
    onde = f"deltas[{i}]"
    d = _objeto(p, d, onde, CAMPOS_DELTA)
    op = d.get("operacao")
    if op not in OPERACOES:
        p.add(f"{onde}.operacao", f"operação inválida: {op!r}", "Use: " + ", ".join(OPERACOES))
    try:
        cap = conferir_capacidade(d.get("capacidade"), f"{onde}.capacidade")
    except ErroNorma as e:
        p.add(e.caminho, e.mensagem, e.dica, e.codigo)
        cap = d.get("capacidade")
    nome = _texto(p, d.get("nome"), f"{onde}.nome", obrigatorio=op == "adicionar", linha=True, maximo=300)
    req = d.get("requisito") or (slugificar(nome)[:80].strip("-") if nome and op == "adicionar" else None)
    req = _ident(p, req, f"{onde}.requisito")
    saida = {"id": _ident(p, d.get("id") or f"d{i + 1}", f"{onde}.id"), "capacidade": cap, "operacao": op,
             "requisito": req}
    if op == "adicionar":
        saida["nome"] = nome
    if op == "renomear":
        saida["novoNome"] = _texto(p, d.get("novoNome"), f"{onde}.novoNome", linha=True, maximo=300)
    if op == "remover":
        saida["motivo"] = _texto(p, d.get("motivo"), f"{onde}.motivo")
    elif d.get("motivo"):
        saida["motivo"] = _texto(p, d.get("motivo"), f"{onde}.motivo")
    base = d.get("base")
    if base is not None and op != "adicionar":
        b = _objeto(p, base, f"{onde}.base", ("revisao", "hash"))
        if not isinstance(b.get("revisao"), int) or not isinstance(b.get("hash"), str):
            p.add(f"{onde}.base", "base inválida: precisa de revisao (inteiro) e hash")
        saida["base"] = {"revisao": b.get("revisao"), "hash": b.get("hash")}
    if op in ("adicionar", "modificar"):
        if d.get("conteudo") is None:
            p.add(f"{onde}.conteudo", "campo obrigatório ausente: o requisito completo (enunciado e cenários)")
        else:
            saida["conteudo"] = _conteudo(p, d.get("conteudo"), f"{onde}.conteudo", estrito)
    elif d.get("conteudo") is not None:
        p.add(f"{onde}.conteudo", f"'{op}' não aceita conteúdo", "Use um delta 'modificar' para mudar o requisito")
    if d.get("cenariosRemovidos"):
        saida["cenariosRemovidos"] = _textos(p, d.get("cenariosRemovidos"), f"{onde}.cenariosRemovidos")
    return saida


def _tarefa(p, t, i):
    onde = f"tarefas[{i}]"
    t = _objeto(p, t, onde, CAMPOS_TAREFA)
    obrig = t.get("obrigatoria", True)
    if not isinstance(obrig, bool):
        p.add(f"{onde}.obrigatoria", "esperado true ou false")
    saida = {"id": _ident(p, t.get("id"), f"{onde}.id"),
             "titulo": _texto(p, t.get("titulo"), f"{onde}.titulo", maximo=1000),
             "obrigatoria": bool(obrig),
             "depende": _textos(p, t.get("depende"), f"{onde}.depende"),
             "cenarios": _textos(p, t.get("cenarios"), f"{onde}.cenarios"),
             "escopo": _textos(p, t.get("escopo"), f"{onde}.escopo", maximo=400),
             "criterios": _textos(p, t.get("criterios"), f"{onde}.criterios")}
    for j, e in enumerate(saida["escopo"]):
        if e.startswith("/") or ".." in e.split("/"):
            p.add(f"{onde}.escopo[{j}]", f"escopo fora do workspace: {e}", "Use caminhos relativos", "CAMINHO_INVALIDO")
    if t.get("descricao"):
        saida["descricao"] = _texto(p, t.get("descricao"), f"{onde}.descricao")
    return saida


def normalizar_contrato(bruto, estrito=True):
    """Contrato na forma canônica, ou ErroNorma com todos os caminhos inválidos. `estrito=False` (importação) aceita
    requisitos sem palavra normativa ou cenário, que o importador relata como lacunas."""
    p = _Problemas()
    if not isinstance(bruto, dict):
        raise erro("CONTRATO_INVALIDO", "o contrato da Change deve ser um objeto", "", "Envie change.toon ou JSON")
    _objeto(p, bruto, "", CAMPOS_CONTRATO)
    for campo in OBRIGATORIOS:
        if campo not in bruto:
            p.add(campo, f"campo obrigatório ausente: {campo}")
    p.levantar()
    if bruto.get("esquema", ESQUEMA) != ESQUEMA:
        p.add("esquema", f"esquema {bruto.get('esquema')!r} não suportado", f"Use {ESQUEMA}")
    cid = _ident(p, bruto.get("id"), "id", ID_CHANGE)
    c = {"esquema": ESQUEMA, "id": cid, "titulo": _texto(p, bruto.get("titulo"), "titulo", linha=True, maximo=200)}
    if bruto.get("motivacao"):
        c["motivacao"] = _texto(p, bruto.get("motivacao"), "motivacao")
    c["objetivo"] = _texto(p, bruto.get("objetivo"), "objetivo")
    c["escopo"] = _textos(p, bruto.get("escopo"), "escopo", obrigatoria=True, minimo=1)
    c["naoObjetivos"] = _textos(p, bruto.get("naoObjetivos"), "naoObjetivos", obrigatoria=True)
    c["design"] = _texto(p, bruto.get("design"), "design", obrigatorio=False, maximo=100_000) or ""
    deps = _textos(p, bruto.get("dependencias"), "dependencias")
    for i, d in enumerate(deps):
        if not ID_CHANGE.match(d) or d == cid:
            p.add(f"dependencias[{i}]", f"dependência inválida: {d!r}", "Cite o id de outra Change",
                  "REFERENCIA_INVALIDA")
    c["dependencias"] = list(dict.fromkeys(deps))
    c["decisoes"] = []
    for i, d in enumerate(_lista(p, bruto.get("decisoes"), "decisoes", obrigatoria=True)):
        d = _objeto(p, d, f"decisoes[{i}]", ("id", "titulo", "texto"))
        c["decisoes"].append({"id": _ident(p, d.get("id") or f"dec{i + 1}", f"decisoes[{i}].id"),
                              "titulo": _texto(p, d.get("titulo"), f"decisoes[{i}].titulo", linha=True, maximo=300),
                              "texto": _texto(p, d.get("texto"), f"decisoes[{i}].texto")})
    _unicos(p, c["decisoes"], "decisoes")
    c["deltas"] = [_delta(p, d, i, estrito)
                   for i, d in enumerate(_lista(p, bruto.get("deltas"), "deltas", obrigatoria=True))]
    _unicos(p, c["deltas"], "deltas")
    vistos = {}
    for i, d in enumerate(c["deltas"]):
        chave = (d["capacidade"], d["requisito"])
        ops = vistos.setdefault(chave, [])
        if ops and sorted(ops + [d["operacao"]]) != ["modificar", "renomear"]:
            p.add(f"deltas[{i}]", f"mais de um delta para {chave[0]}#{chave[1]}",
                  "Só 'renomear' e 'modificar' podem coexistir no mesmo requisito", "DELTA_REPETIDO")
        ops.append(d["operacao"])
    c["tarefas"] = [_tarefa(p, t, i) for i, t in enumerate(_lista(p, bruto.get("tarefas"), "tarefas", obrigatoria=True))]
    _unicos(p, c["tarefas"], "tarefas")
    ids = {t["id"] for t in c["tarefas"]}
    for i, t in enumerate(c["tarefas"]):
        for j, d in enumerate(t["depende"]):
            if d not in ids:
                p.add(f"tarefas[{i}].depende[{j}]", f"tarefa inexistente: {d}", codigo="REFERENCIA_INVALIDA")
    if ciclo := ciclo_em({t["id"]: t["depende"] for t in c["tarefas"]}):
        p.add("tarefas", "dependências em ciclo: " + " → ".join(map(str, ciclo)), codigo="DEPENDENCIA_CICLICA")
    if "origem" in bruto and bruto["origem"] is not None:
        c["origem"] = copy.deepcopy(bruto["origem"])
    p.levantar()
    return c


def serializar_contrato(contrato):
    return toon.codificar(contrato)


def hash_contrato(contrato):
    return sha(serializar_contrato(contrato))


# ------------------------------------------------------------------ especificação vigente e deltas

def spec_vazia(cap):
    return {"esquema": ESQUEMA, "capacidade": cap, "proposito": "", "revisao": 0, "requisitos": [], "removidos": [],
            "historico": []}


def requisito_de(spec, req):
    return next((r for r in spec["requisitos"] if r["id"] == req), None) if spec else None


def preencher_bases(contrato, specs, anterior=None):
    """Completa a base dos deltas novos com a versão vigente; um delta que já existia conserva a base que tinha
    (revisar a Change não é rebase: baseline que andou continua apontada como divergente)."""
    antigas = {(d["capacidade"], d["requisito"], d["operacao"]): d.get("base") for d in (anterior or {}).get("deltas", [])}
    for d in contrato["deltas"]:
        if d["operacao"] == "adicionar" or d.get("base"):
            continue
        chave = (d["capacidade"], d["requisito"], d["operacao"])
        if antigas.get(chave):
            d["base"] = dict(antigas[chave])
            continue
        r = requisito_de(specs.get(d["capacidade"]), d["requisito"])
        if r:
            d["base"] = {"revisao": r["revisao"], "hash": r["hash"]}
    return contrato


def ordenar_deltas(deltas):
    """Ordem de aplicação: renomear, modificar, remover, adicionar (a identidade não muda ao renomear)."""
    ordem = {"renomear": 0, "modificar": 1, "remover": 2, "adicionar": 3}
    return sorted(enumerate(deltas), key=lambda x: (ordem.get(x[1]["operacao"], 9), x[0]))


def simular(specs, contrato, agora="", por=""):
    """Aplica os deltas sobre cópias das specs. Devolve (specs resultantes, problemas). Não altera a entrada.

    `specs` traz todas as capacidades vigentes (as dependências entre requisitos podem cruzar capacidades)."""
    p = _Problemas()
    novas = copy.deepcopy(specs)
    tocadas = {}
    for i, d in ordenar_deltas(contrato["deltas"]):
        onde = f"deltas[{i}]"
        cap, req, op = d["capacidade"], d["requisito"], d["operacao"]
        spec = novas.get(cap) or spec_vazia(cap)
        atual = requisito_de(spec, req)
        original = requisito_de(specs.get(cap), req)
        if op != "adicionar":
            if not atual or not original:
                p.add(f"{onde}.requisito", f"requisito inexistente na baseline: {cap}#{req}",
                      "Confira a spec vigente (kg spec mostrar) ou use 'adicionar'", "REQUISITO_INEXISTENTE")
                continue
            base = d.get("base") or {}
            if base.get("hash") != original["hash"] or base.get("revisao") != original["revisao"]:
                p.add(f"{onde}.base",
                      f"baseline divergente em {cap}#{req}: a Change parte da revisão {base.get('revisao')} e a vigente "
                      f"é {original['revisao']}", "Faça rebase explícito (kg change rebase)", "BASELINE_DIVERGENTE")
                continue
        operacao = {"operacao": op, "requisito": req}
        if op == "adicionar":
            if atual or any(r["id"] == req for r in spec["removidos"]):
                p.add(f"{onde}.requisito", f"identidade já usada em {cap}: {req}",
                      "Escolha outro id: identidades não são reaproveitadas", "ID_DUPLICADO")
                continue
            if any(_chave_nome(r["nome"]) == _chave_nome(d["nome"]) for r in spec["requisitos"]):
                p.add(f"{onde}.nome", f"já existe requisito com o nome {d['nome']!r} em {cap}", codigo="NOME_DUPLICADO")
                continue
            conteudo = d.get("conteudo") or {}
            novo = {"id": req, "nome": d["nome"], "revisao": 1, "hash": hash_requisito(d["nome"], conteudo),
                    **copy.deepcopy(conteudo), "atualizadoPorChange": contrato["id"], "atualizadoEm": agora}
            spec["requisitos"].append(novo)
            operacao["hashNovo"] = novo["hash"]
        elif op == "renomear":
            if any(r is not atual and _chave_nome(r["nome"]) == _chave_nome(d["novoNome"]) for r in spec["requisitos"]):
                p.add(f"{onde}.novoNome", f"já existe requisito com o nome {d['novoNome']!r} em {cap}",
                      codigo="NOME_DUPLICADO")
                continue
            operacao.update(nomeAnterior=atual["nome"], nomeNovo=d["novoNome"], hashAnterior=atual["hash"])
            atual["nome"] = d["novoNome"]
            _tocar(atual, contrato, agora, original)
            operacao["hashNovo"] = atual["hash"]
        elif op == "modificar":
            conteudo = copy.deepcopy(d.get("conteudo") or {})
            novos_ids = {c["id"] for c in conteudo.get("cenarios", [])}
            perdidos = [c["id"] for c in atual.get("cenarios", []) if c["id"] not in novos_ids]
            declarados = set(d.get("cenariosRemovidos") or [])
            if esquecidos := [c for c in perdidos if c not in declarados]:
                p.add(f"{onde}.conteudo.cenarios", "a modificação omite cenários vigentes: " + ", ".join(esquecidos),
                      "Copie-os no conteúdo ou declare-os em cenariosRemovidos", "CENARIO_OMITIDO")
                continue
            if fantasmas := sorted(declarados - set(perdidos)):
                p.add(f"{onde}.cenariosRemovidos", "cenários declarados como removidos que não saem: "
                      + ", ".join(fantasmas), codigo="REFERENCIA_INVALIDA")
                continue
            operacao["hashAnterior"] = atual["hash"]
            atual.update(conteudo)
            _tocar(atual, contrato, agora, original)
            operacao["hashNovo"] = atual["hash"]
        else:  # remover
            spec["requisitos"].remove(atual)
            spec["removidos"].append({"id": req, "nome": atual["nome"], "revisao": atual["revisao"],
                                      "hash": atual["hash"], "removidoPorChange": contrato["id"], "em": agora,
                                      "motivo": d.get("motivo", ""), "snapshot": copy.deepcopy(original)})
            operacao["hashAnterior"] = atual["hash"]
        novas[cap] = spec
        tocadas.setdefault(cap, []).append(operacao)
    # dependências entre requisitos no estado resultante: sem referência pendente e sem ciclo
    existentes = {ref_requisito(cap, r["id"]) for cap, s in novas.items() for r in s["requisitos"]}
    grafo = {ref_requisito(cap, r["id"]): r.get("depende", []) for cap, s in novas.items() for r in s["requisitos"]}
    for origem, deps in grafo.items():
        cap = origem.split("#")[0]
        for d in deps:
            if d not in existentes and (cap in tocadas or d.split("#")[0] in tocadas):
                p.add("deltas", f"{origem} depende de {d}, que não existe no resultado",
                      "Remova a dependência na mesma Change ou mantenha o requisito", "DEPENDENCIA_REMOVIDA")
    if ciclo := ciclo_em(grafo):
        if any(x.split("#")[0] in tocadas for x in ciclo):
            p.add("deltas", "dependências de requisitos em ciclo: " + " → ".join(ciclo), codigo="DEPENDENCIA_CICLICA")
    for cap, operacoes in tocadas.items():
        spec = novas[cap]
        spec["revisao"] += 1
        spec["requisitos"].sort(key=lambda r: r["id"])
        spec["historico"].append({"revisao": spec["revisao"], "change": contrato["id"], "em": agora, "por": por,
                                  "operacoes": operacoes})
    return {cap: novas[cap] for cap in tocadas}, list(p)


def _tocar(atual, contrato, agora, original):
    atual["hash"] = hash_requisito(atual["nome"], atual)
    if atual["hash"] != original["hash"]:
        atual["revisao"] = original["revisao"] + 1
    atual["atualizadoPorChange"] = contrato["id"]
    atual["atualizadoEm"] = agora


def _chave_nome(nome):
    from ..busca import normalizar
    return " ".join(normalizar(nome or "").split())


def itens_normativos(contrato, specs=None):
    """Itens que a apresentação precisa cobrir: {referência: {obrigatorio, tipo}} (spec 'Canvas vinculado')."""
    itens = {}
    for d in contrato["deltas"]:
        itens[f"delta:{d['id']}"] = {"tipo": "delta", "obrigatorio": True}
        itens[f"requisito:{ref_requisito(d['capacidade'], d['requisito'])}"] = {"tipo": "requisito", "obrigatorio": True}
        for c in (d.get("conteudo") or {}).get("cenarios", []):
            ref = ref_cenario(d["capacidade"], d["requisito"], c["id"])
            itens[f"cenario:{ref}"] = {"tipo": "cenario", "obrigatorio": c.get("obrigatorio", True)}
    for t in contrato["tarefas"]:
        itens[f"tarefa:{t['id']}"] = {"tipo": "tarefa", "obrigatorio": True}
    for d in contrato["decisoes"]:
        itens[f"decisao:{d['id']}"] = {"tipo": "decisao", "obrigatorio": True}
    return itens


def cenarios_aplicaveis(contrato):
    """Cenários que a conformidade precisa cobrir: os do conteúdo adicionado ou modificado."""
    saida = []
    for d in contrato["deltas"]:
        for c in (d.get("conteudo") or {}).get("cenarios", []):
            saida.append({"ref": ref_cenario(d["capacidade"], d["requisito"], c["id"]), "delta": d["id"],
                          "requisito": ref_requisito(d["capacidade"], d["requisito"]), "cenario": c})
    return saida


def diff_contratos(de, para):
    """Diferenças semânticas entre duas revisões do contrato, por seção e item."""
    saida = []
    for campo in CAMPOS_CONTRATO:
        a, b = (de or {}).get(campo), (para or {}).get(campo)
        if a == b:
            continue
        if campo in ("deltas", "tarefas", "decisoes"):
            ia = {x["id"]: x for x in a or []}
            ib = {x["id"]: x for x in b or []}
            for k in sorted(set(ia) | set(ib)):
                if ia.get(k) != ib.get(k):
                    tipo = "adicionado" if k not in ia else "removido" if k not in ib else "alterado"
                    campos = sorted(c for c in set(ia.get(k, {})) | set(ib.get(k, {}))
                                    if ia.get(k, {}).get(c) != ib.get(k, {}).get(c))
                    saida.append({"secao": campo, "id": k, "mudanca": tipo, "campos": campos,
                                  "antes": ia.get(k), "depois": ib.get(k)})
        else:
            saida.append({"secao": campo, "mudanca": "alterado", "antes": a, "depois": b})
    return saida
