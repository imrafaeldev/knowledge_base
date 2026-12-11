"""Conformidade por evidência (requisito/cenário → implementação → prova) e drift das specs vigentes.

Sem prova não há aprovação: um cenário sem evidência fica `nao-verificado`, evidência de outra revisão ou de fonte
que mudou fica `desatualizado` (salvo se uma prova válida registrada depois a supera), e exceção manual (com
justificativa e aprovação humana) aparece como exceção, nunca como prova. O detector de drift só relata: ele não altera requisitos.
"""

import secrets
import subprocess

from . import ErroNorma, modelo
from .. import ciclo, fontes as mod_fontes, segredos

TIPOS = ("teste", "inspecao", "excecao")
RESULTADOS = ("aprovado", "falhou")
ESTADOS = ("aprovado", "falhou", "nao-verificado", "desatualizado")
SAIDA_MAXIMA = 4000
AGENTES = ("claude", "codex", "opencode", "cursor", "orquestrador", "agente", "assistente", "ia", "kg", "llm", "bot")


def aprovacao_humana(aprovado_por, confirmacao, agente, caminho="aprovadoPor"):
    """Aprovação só vale com o nome da pessoa e a resposta dela; o agente não aprova o próprio trabalho."""
    nome = (aprovado_por or "").strip()
    if not nome:
        raise ErroNorma("APROVACAO_HUMANA_AUSENTE", "informe quem aprovou (a pessoa)", caminho,
                        "Pergunte ao usuário e registre o nome e a resposta dele")
    baixo = nome.lower()
    if baixo == (agente or "").strip().lower() or baixo in AGENTES or baixo.startswith(("kg-", "kg_", "gpt-", "claude-")):
        raise ErroNorma("APROVACAO_NAO_HUMANA", f"'{nome}' é um agente: a aprovação precisa ser de uma pessoa", caminho,
                        "Mostre a revisão ao usuário e peça a decisão; o orquestrador não aprova")
    frase = (confirmacao or "").strip()
    if len(frase) < 2:
        raise ErroNorma("APROVACAO_SEM_CONFIRMACAO", "registre a resposta da pessoa em 'confirmacao'", "confirmacao",
                        "Copie o que o usuário respondeu ao aprovar")
    segredos.exigir_sem_segredos({"texto": frase}, "confirmação")
    return nome, frase[:1000]


def _fonte_texto(raiz, texto):
    """Notação curta; um caminho simples de arquivo existente no workspace vale como `codigo:workspace:<caminho>`."""
    if texto.split(":", 1)[0] not in mod_fontes.TIPOS:
        caminho, _, linhas = texto.rpartition(":") if texto.rsplit(":", 1)[-1].replace("-", "").isdigit() \
            else (texto, "", "")
        alvo = (raiz / caminho).resolve()
        if alvo.is_file() and raiz.resolve() in alvo.parents:
            texto = f"codigo:workspace:{caminho}" + (f":{linhas}" if linhas else "")
    return mod_fontes.parse_fonte_texto(texto)


def _normalizar_fontes(raiz, lista):
    saida = []
    for i, f in enumerate(lista or []):
        try:
            f = _fonte_texto(raiz, f) if isinstance(f, str) else {k: v for k, v in f.items()
                                                                             if k not in ("hash", "commit", "em")}
            saida.append(mod_fontes.normalizar(raiz, f))
        except ErroNorma:
            raise
        except Exception as e:  # noqa: BLE001 — erro de fonte vira diagnóstico localizado
            raise ErroNorma("EVIDENCIA_FONTE_INVALIDA", str(e), f"fontes[{i}]",
                            "Cite um arquivo existente: caminho relativo ao workspace, codigo:<repo>:<caminho>[:N-M] "
                            "ou doc:<caminho>")
    return saida


def montar_evidencia(raiz, contrato, estado, dados, por, sessao, agora, executado=None):
    """Evidência validada e carimbada com a revisão avaliada. `executado` vem do comando rodado pela CLI."""
    aplicaveis = {c["ref"]: c for c in modelo.cenarios_aplicaveis(contrato)}
    ref = dados.get("cenario")
    if ref not in aplicaveis:
        raise ErroNorma("CENARIO_NAO_APLICAVEL", f"cenário fora desta revisão: {ref!r}", "cenario",
                        "Use um destes: " + ", ".join(sorted(aplicaveis)[:10]))
    tipo = dados.get("tipo")
    if tipo not in TIPOS:
        raise ErroNorma("EVIDENCIA_INVALIDA", f"tipo inválido: {tipo!r}", "tipo", "Use: " + ", ".join(TIPOS))
    tarefa = dados.get("tarefa")
    if tarefa and tarefa not in {t["id"] for t in contrato["tarefas"]}:
        raise ErroNorma("EVIDENCIA_INVALIDA", f"tarefa inexistente: {tarefa}", "tarefa")
    ev = {"id": "ev-" + secrets.token_hex(4), "cenario": ref, "tipo": tipo, "revisao": estado["revisao"],
          "hash": estado["hash"], "por": por, "sessao": sessao, "em": agora,
          "origem": "executado" if executado else "declarado"}
    if tarefa:
        ev["tarefa"] = tarefa
    textos = {k: dados.get(k) for k in ("ambiente", "comando", "saida", "justificativa", "commit") if dados.get(k)}
    for k, v in textos.items():
        if not isinstance(v, str):
            raise ErroNorma("EVIDENCIA_INVALIDA", f"'{k}' deve ser texto", k)
    if "saida" in textos:
        textos["saida"] = textos["saida"][-SAIDA_MAXIMA:]
    segredos.exigir_sem_segredos(textos, "evidência")
    ev.update(textos)
    if tipo == "excecao":
        if not textos.get("justificativa"):
            raise ErroNorma("EVIDENCIA_INCOMPLETA", "exceção exige justificativa", "justificativa")
        nome, frase = aprovacao_humana(dados.get("aprovadoPor"), dados.get("confirmacao"), por)
        ev.update(aprovadoPor=nome, confirmacao=frase, resultado="excecao")
        return ev
    resultado = dados.get("resultado")
    if resultado not in RESULTADOS:
        raise ErroNorma("EVIDENCIA_INVALIDA", f"resultado inválido: {resultado!r}", "resultado",
                        "Use: " + ", ".join(RESULTADOS))
    ev["resultado"] = resultado
    if not textos.get("ambiente"):
        raise ErroNorma("EVIDENCIA_INCOMPLETA", "informe o ambiente avaliado", "ambiente", "Ex.: local, ci")
    ev["fontes"] = _normalizar_fontes(raiz, dados.get("fontes"))
    if tipo == "teste":
        if not textos.get("comando"):
            raise ErroNorma("EVIDENCIA_INCOMPLETA", "evidência de teste exige o comando executado", "comando")
        if not ev["fontes"] and not textos.get("commit"):
            raise ErroNorma("EVIDENCIA_INCOMPLETA", "cite a fonte testada (arquivo/linhas) ou o commit", "fontes")
    else:
        if not textos.get("justificativa") or not ev["fontes"]:
            raise ErroNorma("EVIDENCIA_INCOMPLETA", "inspeção exige justificativa e ao menos uma fonte",
                            "justificativa" if not textos.get("justificativa") else "fontes")
    if executado:
        ev["codigoSaida"] = executado["codigoSaida"]
    return ev


def montar_evidencias(raiz, contrato, estado, lista, tarefa, por, sessao, agora):
    """As evidências de uma tarefa; em vez de parar no primeiro erro, devolve todos de uma vez, com o índice."""
    novas, erros = [], []
    if lista is not None and not isinstance(lista, list):
        raise ErroNorma("EVIDENCIA_INVALIDA", "evidencias deve ser uma lista", "evidencias")
    for i, dados in enumerate(lista or []):
        try:
            if not isinstance(dados, dict):
                raise ErroNorma("EVIDENCIA_INVALIDA", "cada evidência é um objeto", "")
            novas.append(montar_evidencia(raiz, contrato, estado, dict(dados, tarefa=tarefa), por, sessao, agora))
        except ErroNorma as e:
            erros.append({"codigo": e.codigo, "mensagem": e.mensagem, "dica": e.dica,
                          "caminho": f"evidencias[{i}]" + (f".{e.caminho}" if e.caminho else "")})
    if erros:
        p = erros[0]
        raise ErroNorma(p["codigo"], p["mensagem"] + (f" (e mais {len(erros) - 1}; veja 'erros')"
                        if len(erros) > 1 else ""), p["caminho"], p["dica"], erros=erros)
    return novas


def executar(raiz, comando, diretorio=None, timeout=900):
    """Roda o comando de teste (lista de argumentos, sem shell) dentro do workspace e devolve saída e código."""
    if not comando:
        raise ErroNorma("EVIDENCIA_INCOMPLETA", "informe o comando depois de '--'", "comando")
    cwd = (raiz / diretorio).resolve() if diretorio else raiz.resolve()
    if cwd != raiz.resolve() and raiz.resolve() not in cwd.parents:
        raise ErroNorma("CAMINHO_INVALIDO", "o diretório do teste precisa ficar dentro do workspace", "dir")
    try:
        r = subprocess.run(list(comando), cwd=cwd, capture_output=True, text=True, errors="replace", timeout=timeout)
        codigo, saida = r.returncode, (r.stdout + ("\n" + r.stderr if r.stderr else ""))
    except subprocess.TimeoutExpired:
        codigo, saida = -1, f"tempo esgotado depois de {timeout}s"
    except OSError as e:
        codigo, saida = -1, f"falha ao executar: {e}"
    saida = saida[-SAIDA_MAXIMA:]
    if segredos.varrer({"saida": saida}):
        saida = "(saída omitida: contém o que parece um segredo)"
    return {"codigoSaida": codigo, "saida": saida, "comando": " ".join(comando),
            "resultado": "aprovado" if codigo == 0 else "falhou"}


def _fontes_mudaram(raiz, ev):
    for f in ev.get("fontes", []):
        if not mod_fontes.eh_local(f):
            continue
        situacao, _ = mod_fontes.verificar(raiz, dict(f))
        if situacao in ("alterada", "removida", "indisponivel"):
            return f"fonte {situacao}: {f.get('repo', 'workspace')}:{f.get('caminho')}"
    return None


def matriz(raiz, contrato, estado):
    """Matriz de rastreabilidade e conformidade da revisão atual."""
    linhas = []
    for item in modelo.cenarios_aplicaveis(contrato):
        todas = [e for e in estado.get("evidencias", []) if e["cenario"] == item["ref"]]
        atuais = [e for e in todas if e["revisao"] == estado["revisao"] and e["hash"] == estado["hash"]]
        ultimas = {}
        for e in atuais:
            if e["tipo"] != "excecao":
                ultimas[(e["tipo"], e.get("ambiente"), e.get("comando"))] = e
        validas, vencidas = [], []
        for e in ultimas.values():
            motivo = _fontes_mudaram(raiz, e)
            (vencidas if motivo else validas).append((e, motivo))
        # A fonte de uma prova mudou: ela precisa ser refeita, a menos que uma prova válida (fontes intactas) desta
        # revisão tenha sido registrada depois dela. Isso destrava cenários cujo comando antigo deixou de existir
        # (arquivo renomeado), sem aceitar prova envelhecida quando não há nada mais novo que a substitua.
        superadas = {e["id"] for e, _ in vencidas if any(v.get("em", "") > e.get("em", "") for v, _ in validas)}
        vencidas = [(e, m) for e, m in vencidas if e["id"] not in superadas]
        motivo = None
        if any(e["resultado"] == "falhou" for e, _ in validas):
            situacao, motivo = "falhou", "há resultado de verificação com falha"
        elif vencidas:
            situacao, motivo = "desatualizado", vencidas[0][1]
        elif validas:
            situacao = "aprovado"
        elif any(e["tipo"] != "excecao" for e in todas):
            situacao, motivo = "desatualizado", "as evidências são de outra revisão"
        else:
            situacao, motivo = "nao-verificado", "sem evidência"
        excecao = next((e for e in reversed(atuais) if e["tipo"] == "excecao"), None)
        linha = {"ref": item["ref"], "requisito": item["requisito"], "delta": item["delta"],
                 "obrigatorio": item["cenario"].get("obrigatorio", True), "estado": situacao,
                 "tarefas": [t["id"] for t in contrato["tarefas"] if item["ref"] in t.get("cenarios", [])],
                 "evidencias": [{**{k: e[k] for k in ("id", "tipo", "resultado", "por", "em", "revisao", "origem",
                                                     "ambiente", "comando", "fontes") if k in e},
                                 **({"superada": True} if e["id"] in superadas else {})} for e in todas]}
        if motivo:
            linha["motivo"] = motivo
        if excecao and situacao in ("nao-verificado", "desatualizado"):
            linha["excecao"] = {k: excecao[k] for k in ("id", "justificativa", "aprovadoPor", "confirmacao", "em")}
        linhas.append(linha)
    pendentes = [t["id"] for t in contrato["tarefas"] if t.get("obrigatoria", True)
                 and estado["tarefas"].get(t["id"], {}).get("status") != "concluida"]
    sem_prova = [x["ref"] for x in linhas if x["obrigatorio"] and x["estado"] != "aprovado" and not x.get("excecao")]
    resumo = {e: sum(x["estado"] == e for x in linhas) for e in ESTADOS}
    resumo["excecoes"] = sum(bool(x.get("excecao")) for x in linhas)
    return {"change": contrato["id"], "revisao": estado["revisao"], "hash": estado["hash"], "cenarios": linhas,
            "resumo": resumo, "tarefasPendentes": pendentes, "semProva": sem_prova,
            "verificavel": not pendentes and not sem_prova}


# ------------------------------------------------------------------ rastreabilidade e drift

def rastreio_consolidado(raiz, contrato, estado, grafo, agora):
    """{requisito: {change, em, nos, fontes}} gravado ao arquivar: o que provou e implementa cada requisito."""
    nos = {n["id"]: n for n in grafo.get("nos", [])}
    saida = {}
    for d in contrato["deltas"]:
        if d["operacao"] == "remover":
            continue
        ref = modelo.ref_requisito(d["capacidade"], d["requisito"])
        conteudo = d.get("conteudo") or {}
        provas = [f for e in estado.get("evidencias", []) if e["cenario"].startswith(ref + "#")
                  and e["revisao"] == estado["revisao"] and e["tipo"] != "excecao" for f in e.get("fontes", [])]
        declaradas = []
        for texto in conteudo.get("fontes", []):
            try:
                declaradas.append(mod_fontes.normalizar(raiz, mod_fontes.parse_fonte_texto(texto)))
            except Exception:  # noqa: BLE001 — fonte futura ou ausente fica registrada sem hash
                declaradas.append(mod_fontes.parse_fonte_texto(texto))
        dos_nos = [f for n in conteudo.get("nos", []) for f in nos.get(n, {}).get("fontes", [])
                   if mod_fontes.eh_local(f)]
        saida[ref] = {"change": contrato["id"], "em": agora, "nos": conteudo.get("nos", []),
                      "fontes": mod_fontes.mesclar([], [dict(f) for f in declaradas + provas + dos_nos])}
    return saida


def drift(raiz, specs, rastreio, grafo, agora=None):
    """Divergências entre as specs vigentes e as fontes ligadas a elas. Só relata; nunca altera requisito."""
    nos = {n["id"]: n for n in grafo.get("nos", [])}
    achados = []
    for cap, spec in sorted(specs.items()):
        for r in spec["requisitos"]:
            ref = modelo.ref_requisito(cap, r["id"])
            rastro = rastreio.get(ref, {})
            fontes = [dict(f) for f in rastro.get("fontes", [])]
            for nid in list(dict.fromkeys(r.get("nos", []) + rastro.get("nos", []))):
                no = nos.get(nid)
                if not no:
                    achados.append({"requisito": ref, "tipo": "divergencia", "contexto": f"nó ligado removido: {nid}",
                                    "acao": "Religue o requisito por uma Change ou restaure o nó"})
                    continue
                if ciclo.status_efetivo(no, agora or ciclo.agora_dt()) in ("suspeito", "obsoleto"):
                    achados.append({"requisito": ref, "tipo": "suspeita",
                                    "contexto": f"nó ligado {nid} está {no['ciclo'].get('status')}",
                                    "acao": "Confira a fonte do nó e revalide-o antes de confiar no requisito"})
                fontes += [dict(f) for f in no.get("fontes", [])]
            vistos = set()
            for f in fontes:
                if not mod_fontes.eh_local(f) or not f.get("hash"):
                    continue
                chave = (f.get("repo"), f.get("caminho"), str(f.get("linhas")), f["hash"])
                if chave in vistos:
                    continue
                vistos.add(chave)
                situacao, _ = mod_fontes.verificar(raiz, dict(f))
                if situacao in ("alterada", "removida", "indisponivel"):
                    achados.append({
                        "requisito": ref, "nome": r["nome"], "revisao": r["revisao"],
                        "tipo": "suspeita" if situacao == "indisponivel" else "divergencia",
                        "fonte": f"{f.get('repo', 'workspace')}:{f.get('caminho')}", "linhas": f.get("linhas"),
                        "situacao": situacao,
                        "contexto": f"fonte ligada ao requisito está {situacao}"
                                    + (f" (consolidado pela Change {rastro['change']})" if rastro.get("change") else ""),
                        "acao": "Compare o código com o requisito: se o comportamento mudou de propósito, abra uma "
                                "Change; se não, corrija o código. A spec não é reescrita automaticamente"})
    return {"achados": achados, "requisitos": sum(len(s["requisitos"]) for s in specs.values()),
            "semRastreio": sorted(modelo.ref_requisito(cap, r["id"]) for cap, s in specs.items() for r in s["requisitos"]
                                  if not r.get("nos") and not rastreio.get(modelo.ref_requisito(cap, r["id"]), {}).get("fontes"))}
