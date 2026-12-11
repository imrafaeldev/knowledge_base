"""Orquestração: DAG, delegação pelo mecanismo nativo do harness, leases, retomada e escalonamento limitado.

O kg não executa modelos. Ele diz ao orquestrador o que está pronto, com qual agente e perfil, registra o despacho
com um lease, recebe o resultado com a configuração que de fato rodou (ou a declaração de que não dá para confirmar) e
impede repetir trabalho sem reconciliar o estado real. Nada aqui concede aprovação nem marca verificação.
"""

from datetime import timedelta
from fnmatch import fnmatchcase
import re
import secrets

from . import ErroNorma, conformidade, modelo, mudancas, repo
from .. import arquivos, ciclo, segredos
from ..harness import HARNESSES, adaptadores, capacidades, config

RESULTADOS = ("concluida", "falhou", "bloqueada")
CAUSAS = ("complexidade", "configuracao", "teste", "ambiente", "outro")
ESFORCOS = ("none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra")
# "fonte" que é o próprio pedido ou o relato do agente sobre si mesmo não mede o que rodou
FONTE_SEM_VALOR = re.compile(r"perfil|despacho|solicitad|pedido|configurad|kg:config|comoDelegar|lease|pacote|"
                             r"relatad[oa] pel|autorrelato|pr[oó]prio contexto|self[- ]report", re.IGNORECASE)
LEASE_MINUTOS = 60
MECANISMO = {
    "claude": "Use a ferramenta Agent com subagent_type='{agente}' e o pacote como prompt (não passe 'model' nem "
              "'effort': o perfil é o do agente).",
    "codex": "Chame spawn_agent com agent_type='{agente}' e o pacote como mensagem, sem sobrescrever modelo nem "
             "esforço; use um contexto novo (sem copiar o histórico completo).",
    # OpenCode 2.4.2: sem 'model', o subagente usa o modelo do agente mas perde a variante (roda 'default')
    "opencode": "Use a ferramenta subagent com agent='{agente}', o pacote em prompt e model='{modelo}' (é o perfil que "
                "o usuário configurou em kg:config; não use outro). O subagente roda em segundo plano: espere o "
                "<background-result> antes de registrar o resultado.",
}


def _como_delegar(harness, agente, perfil):
    modelo = f"{perfil['provedor']}/{perfil['modelo']}" + (f"#{perfil['esforco']}" if perfil.get("esforco") else "")
    return MECANISMO[harness].format(agente=agente, modelo=modelo)


# ------------------------------------------------------------------ escopo e prontidão

def _partes(escopo):
    return [p for p in escopo.strip().rstrip("/").split("/") if p not in ("", ".")]


def _prefixo_fixo(partes):
    saida = []
    for p in partes:
        if any(c in p for c in "*?["):
            break
        saida.append(p)
    return saida


def escopos_colidem(a, b):
    """Dois escopos (listas de caminhos ou padrões) podem tocar o mesmo recurso? Sem escopo = exclusivo."""
    if not a or not b:
        return True
    for x in a:
        for y in b:
            px, py = _partes(x), _partes(y)
            fx, fy = _prefixo_fixo(px), _prefixo_fixo(py)
            if len(fx) == len(px) and len(fy) == len(py):
                n = min(len(px), len(py))
                if px[:n] == py[:n]:
                    return True
                continue
            if fnmatchcase("/".join(px), "/".join(py)) or fnmatchcase("/".join(py), "/".join(px)):
                return True
            n = min(len(fx), len(fy))
            if fx[:n] == fy[:n]:
                return True  # padrão que alcança a mesma árvore: na dúvida, serializa
    return False


def _expirado(lease, agora):
    return ciclo.parse_data(lease["expira"]) <= ciclo.parse_data(agora)


def verificar_delegacao(harness, nivel, projeto, diretorio, cap=None):
    """O harness consegue mesmo delegar a este nível com o perfil configurado? (perfil, agente, problemas)."""
    problemas = []
    cap = cap or capacidades.descobrir(harness, diretorio)
    nome = adaptadores.nome_agente(nivel)
    if not cap["instalado"]:
        return None, nome, [f"{harness} não está instalado nesta máquina"]
    if not cap.get("delegacao", {}).get("suportada"):
        return None, nome, [f"{harness} não oferece delegação para agentes configurados"]
    perfil = config.resolver(harness, projeto).get(nivel)
    if not perfil:
        return None, nome, [f"sem perfil configurado para '{nivel}' em {harness} (abra kg:config)"]
    entrada = {k: perfil.get(k, "") for k in config.CAMPOS}
    erros, _ = capacidades.validar_papel(cap, entrada, f"{harness}.{nivel}")
    problemas += [e["mensagem"] for e in erros]
    relativo, esperado = adaptadores.agente(harness, nivel, perfil)
    do_projeto = adaptadores.base(harness, "projeto", diretorio) / relativo
    candidatos = [do_projeto, adaptadores.base(harness, "usuario") / relativo]
    # o Codex ignora a pasta do projeto enquanto ela não é confiável: ali o arquivo não vale
    ignorado = harness == "codex" and do_projeto.is_file() and not capacidades.codex_confia(diretorio)
    if ignorado:
        candidatos = candidatos[1:]
    instalado = next((c for c in candidatos if c.is_file()), None)  # o do projeto tem precedência no harness
    if instalado is None and ignorado:
        problemas.append(f"o Codex ignora {do_projeto}: o projeto não é confiável (confie nele no Codex, ou aplique "
                         "no escopo do usuário)")
    elif instalado is None:
        problemas.append(f"agente {nome} não instalado (kg config aplicar --harness {harness})")
    elif instalado.read_text(encoding="utf-8", errors="replace") != esperado:
        problemas.append(f"o agente em {instalado} difere do perfil configurado: aplique a configuração de novo")
    return entrada, nome, problemas


def _situacao_change(c):
    estado = c["estado"]
    if estado["estado"] != "em-implementacao":
        return f"a Change está '{estado['estado']}': aprove e inicie a implementação antes de delegar"
    try:
        mudancas.exigir_aprovacao(c)
    except ErroNorma as e:
        return e.mensagem
    return None


def _calcular(c, harness, projeto, diretorio, paralelismo, agora):
    estado, tarefas = c["estado"], c["contrato"]["tarefas"]
    em_execucao, bloqueadas, concluidas, candidatas = [], [], [], []
    for t in tarefas:
        op = estado["tarefas"][t["id"]]
        status = op.get("status", "pendente")
        if status == "concluida":
            concluidas.append(t["id"])
        elif op.get("lease"):
            vencido = _expirado(op["lease"], agora) or status == "reconciliar"
            item = {"tarefa": t["id"], "agente": op["lease"]["agente"], "harness": op["lease"]["harness"],
                    "expira": op["lease"]["expira"], "reconciliar": vencido}
            (bloqueadas if vencido else em_execucao).append(
                dict(item, motivo="lease vencido ou sessão interrompida: reconcilie antes de repetir") if vencido
                else item)
        elif faltam := mudancas.dependencias_pendentes(c, t):
            bloqueadas.append({"tarefa": t["id"], "motivo": "depende de: " + ", ".join(faltam)})
        elif status in ("bloqueada", "reconciliar"):
            bloqueadas.append({"tarefa": t["id"], "motivo": op.get("nota") or f"estado '{status}'"})
        elif status == "em-andamento":
            bloqueadas.append({"tarefa": t["id"], "motivo": "marcada em andamento fora do orquestrador"})
        elif not op.get("nivel"):
            bloqueadas.append({"tarefa": t["id"], "motivo": "sem classificação"})
        else:
            candidatas.append(t)
    prontas = []
    ocupados = [t.get("escopo", []) for t in tarefas if t["id"] in {x["tarefa"] for x in em_execucao}]
    ocupados += [t.get("escopo", []) for t in tarefas
                 if t["id"] in {x["tarefa"] for x in bloqueadas if x.get("reconciliar")}]
    cap = capacidades.descobrir(harness, diretorio) if candidatas else None
    for t in candidatas:
        nivel = estado["tarefas"][t["id"]]["nivel"]
        perfil, agente, problemas = verificar_delegacao(harness, nivel, projeto, diretorio, cap)
        if problemas:
            bloqueadas.append({"tarefa": t["id"], "nivel": nivel, "agente": agente, "delegacao": True,
                               "motivo": "delegação incompatível: " + "; ".join(problemas)})
            continue
        if len(prontas) + len(em_execucao) >= paralelismo:
            bloqueadas.append({"tarefa": t["id"], "motivo": f"limite de paralelismo ({paralelismo})", "aguarda": True})
            continue
        escopo = t.get("escopo", [])
        if any(escopos_colidem(escopo, o) for o in ocupados):
            bloqueadas.append({"tarefa": t["id"], "motivo": "escopo em uso por outra tarefa (sem escopo = exclusiva)",
                               "aguarda": True})
            continue
        ocupados.append(escopo)
        prontas.append({"tarefa": t["id"], "titulo": t["titulo"], "nivel": nivel, "agente": agente, "perfil": perfil,
                        "escopo": escopo, "comoDelegar": _como_delegar(harness, agente, perfil)})
    return {"prontas": prontas, "emExecucao": em_execucao, "bloqueadas": bloqueadas, "concluidas": concluidas}


def plano(raiz, cid, harness, projeto=None, diretorio=None):
    """O que pode ser delegado agora, e por que o resto não pode. Só leitura."""
    _conferir_harness(harness)
    b = repo.base(raiz)
    diretorio = diretorio or raiz
    agora = ciclo.formatar(ciclo.agora_dt())
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
    base = {"change": cid, "revisao": c["estado"]["revisao"], "estado": c["estado"]["estado"], "harness": harness,
            "paralelismo": config.ler()["paralelismo"]}
    if motivo := _situacao_change(c):
        return dict(base, bloqueio=motivo, prontas=[], emExecucao=[], bloqueadas=[], concluidas=[])
    r = _calcular(c, harness, projeto or b.name, diretorio, base["paralelismo"], agora)
    if not r["prontas"] and not r["emExecucao"] and any(x.get("delegacao") for x in r["bloqueadas"]):
        base["bloqueio"] = ("delegação incompatível: " + next(x["motivo"] for x in r["bloqueadas"]
                                                               if x.get("delegacao"))
                            + ". Não substitua o agente nem o modelo sem aprovação do usuário")
    return dict(base, **r)


def _conferir_harness(h):
    if h not in HARNESSES:
        raise ErroNorma("HARNESS_DESCONHECIDO", f"harness desconhecido: {h!r}", "harness",
                        "Use " + ", ".join(HARNESSES))


def pacote(c, tid, specs):
    """Contexto mínimo para o executor: a tarefa, os requisitos e cenários dela, decisões e resultados anteriores."""
    contrato, estado = c["contrato"], c["estado"]
    t = mudancas.tarefa_de(c, tid)
    aplicaveis = {x["ref"]: x for x in modelo.cenarios_aplicaveis(contrato)}
    cenarios = [aplicaveis[r] for r in t.get("cenarios", []) if r in aplicaveis] or list(aplicaveis.values())
    refs = list(dict.fromkeys(x["requisito"] for x in cenarios))
    requisitos = []
    for ref in refs:
        cap, rid = ref.split("#", 1)
        d = next(d for d in contrato["deltas"] if (d["capacidade"], d["requisito"]) == (cap, rid) and d.get("conteudo"))
        vigente = modelo.requisito_de(specs.get(cap), rid) or {}
        requisitos.append({"ref": ref, "nome": d.get("nome") or vigente.get("nome") or rid,
                           "enunciado": d["conteudo"]["enunciado"], "nos": d["conteudo"].get("nos", []),
                           "fontes": d["conteudo"].get("fontes", [])})
    anteriores = [{"tarefa": x, "resumo": estado["tarefas"][x].get("resumo")} for x in t["depende"]]
    return {"change": contrato["id"], "revisao": estado["revisao"], "hash": estado["hash"],
            "objetivo": contrato["objetivo"], "naoObjetivos": contrato["naoObjetivos"],
            "tarefa": {k: t.get(k) for k in ("id", "titulo", "descricao", "escopo", "criterios") if t.get(k)},
            "requisitos": requisitos,
            "cenarios": [{"ref": x["ref"], "nome": x["cenario"]["nome"], "passos": x["cenario"]["passos"]}
                         for x in cenarios],
            "decisoes": contrato["decisoes"], "dependenciasConcluidas": anteriores,
            "arquivosNovos": "arquivo do escopo que ainda não existe deve ser criado: o escopo é onde você pode escrever",
            "retorno": {"resultado": list(RESULTADOS), "causa": list(CAUSAS),
                        "configuracaoEfetiva": "{provedor, modelo, esforco, fonte} lidos do harness, ou null",
                        "evidencias": [{"cenario": cenarios[0]["ref"] if cenarios else "<ref de cenarios[]>",
                                        "tipo": "teste", "resultado": "aprovado | falhou", "ambiente": "local",
                                        "comando": "<o comando que você rodou>",
                                        "fontes": ["<arquivo testado, relativo ao workspace>"]}],
                        "regrasDeEvidencia": "só cenários de cenarios[]; tipo teste (comando e fontes) ou inspecao "
                                             "(justificativa e fontes); verificação que não rodou não é evidência",
                        "resumo": "o que foi feito e o que ficou pendente"}}


def despachar(raiz, cid, tid, harness, revisao, projeto=None, diretorio=None, minutos=LEASE_MINUTOS, por=None,
              sessao=None):
    """Abre o lease de uma tarefa pronta. Repetir o pedido na mesma sessão devolve o mesmo despacho."""
    _conferir_harness(harness)
    if not isinstance(minutos, int) or not 1 <= minutos <= 24 * 60:
        raise ErroNorma("LEASE_INVALIDO", "minutos deve ser de 1 a 1440", "minutos")
    pedido = mudancas.Pedido(raiz, por, sessao)
    diretorio = diretorio or raiz
    with arquivos.transacao(pedido.base) as lote:
        c = repo.ler_change(pedido.base, cid)
        mudancas._exigir_revisao(c, revisao, pedido.base)
        mudancas.tarefa_de(c, tid)
        op = c["estado"]["tarefas"][tid]
        specs = mudancas.specs_efetivas(pedido.base, c["contrato"])
        if motivo := _situacao_change(c):
            raise ErroNorma("DELEGACAO_BLOQUEADA", motivo, "estado")
        lease = op.get("lease")
        if lease:
            if lease["harness"] == harness and lease["sessao"] == pedido.sessao \
                    and not _expirado(lease, pedido.agora) and op["status"] == "despachada":
                return {"change": cid, "tarefa": tid, "lease": lease["token"], "agente": lease["agente"],
                        "perfil": lease["perfil"], "jaDespachada": True, "pacote": pacote(c, tid, specs),
                        "comoDelegar": _como_delegar(harness, lease["agente"], lease["perfil"])}
            raise ErroNorma("TAREFA_DESPACHADA", f"a tarefa {tid} já tem despacho de {lease['agente']} "
                            f"(expira {lease['expira']})", "tarefa",
                            "Aguarde o resultado; se a sessão caiu, use kg orquestrar retomar e reconcilie")
        # avalia a tarefa contra o que está de fato em execução (outras candidatas não reservam vaga nem escopo)
        isolada = dict(c, contrato=dict(c["contrato"], tarefas=[
            t for t in c["contrato"]["tarefas"] if t["id"] == tid or c["estado"]["tarefas"][t["id"]].get("lease")]))
        r = _calcular(isolada, harness, projeto or pedido.base.name, diretorio, config.ler()["paralelismo"],
                      pedido.agora)
        pronta = next((x for x in r["prontas"] if x["tarefa"] == tid), None)
        if pronta is None:
            motivo = next((x for x in r["bloqueadas"] if x["tarefa"] == tid), {})
            codigo = "DELEGACAO_INCOMPATIVEL" if motivo.get("delegacao") else "TAREFA_NAO_DELEGAVEL"
            raise ErroNorma(codigo, f"a tarefa {tid} não pode ser delegada: "
                            + motivo.get("motivo", f"estado '{op.get('status')}'"), "tarefa",
                            "Resolva o bloqueio; não substitua o agente ou o modelo em silêncio")
        tentativa = len(op.get("tentativas", [])) + 1
        expira = ciclo.formatar(ciclo.parse_data(pedido.agora) + timedelta(minutes=minutos))
        op["lease"] = {"token": "ls-" + secrets.token_hex(8), "agente": pronta["agente"], "harness": harness,
                       "nivel": pronta["nivel"], "perfil": pronta["perfil"], "em": pedido.agora, "expira": expira,
                       "sessao": pedido.sessao, "tentativa": tentativa}
        op.update(status="despachada", atualizadoEm=pedido.agora, atualizadoPor=pedido.por)
        mudancas.registrar(c["estado"], pedido, "despachar", tarefa=tid, agente=pronta["agente"], harness=harness)
        repo.gravar_change(lote, c)
        saida = {"change": cid, "tarefa": tid, "lease": op["lease"]["token"], "agente": pronta["agente"],
                 "perfil": pronta["perfil"], "expira": expira, "pacote": pacote(c, tid, specs),
                 "comoDelegar": pronta["comoDelegar"]}
    return saida


def _configuracao_efetiva(solicitada, efetiva):
    """Compara o que rodou com o que foi pedido; sem fonte, não se afirma nada."""
    if not efetiva:
        return {"situacao": "nao-confirmada", "motivo": "o harness não informou o modelo e o esforço usados"}
    if not isinstance(efetiva, dict) or not (efetiva.get("modelo") and efetiva.get("fonte")):
        raise ErroNorma("CONFIGURACAO_INVALIDA", "configuracaoEfetiva exige modelo e fonte (de onde a leu), ou null",
                        "configuracaoEfetiva")
    limpa = {k: str(efetiva[k])[:200] for k in ("provedor", "modelo", "esforco", "fonte") if efetiva.get(k)}
    # um valor que não é nome de esforço nem variante pedida (ex.: marcador interno "2") não prova nada
    estranho = None
    if limpa.get("esforco") and limpa["esforco"] != solicitada.get("esforco") and limpa["esforco"] not in ESFORCOS:
        estranho = limpa.pop("esforco")
    circular = FONTE_SEM_VALOR.search(limpa["fonte"])
    pedido = solicitada["modelo"]
    obtido = limpa["modelo"].split("/")[-1].split("#")[0]
    # apelidos (sonnet, haiku...) são confirmados pelo id completo que o harness devolve (claude-sonnet-5-5)
    mesmo_modelo = obtido == pedido or (pedido in capacidades.APELIDOS_CLAUDE and f"-{pedido}-" in f"-{obtido}-")
    diferencas = [] if mesmo_modelo else [f"modelo {obtido} em vez de {pedido}"]
    if limpa.get("provedor") and limpa["provedor"] != solicitada["provedor"]:
        diferencas.append(f"provedor {limpa['provedor']} em vez de {solicitada['provedor']}")
    if limpa.get("esforco") and solicitada.get("esforco") and limpa["esforco"] != solicitada["esforco"]:
        diferencas.append(f"esforço {limpa['esforco']} em vez de {solicitada['esforco']}")
    if circular:
        # repetir o pedido não confirma nada; um relato diferente do pedido é dúvida, não prova de troca
        return {"situacao": "nao-confirmada", "motivo": "a fonte informada não é um metadado do harness: "
                + limpa["fonte"] + (f" (relatou {'; '.join(diferencas)})" if diferencas else ""), "relatado": limpa}
    if diferencas:
        return {"situacao": "divergente", "motivo": "; ".join(diferencas), **limpa}
    parcial = solicitada.get("esforco") and not limpa.get("esforco")
    motivo = (f"valor de esforço não reconhecido, desconsiderado: {estranho}" if estranho
              else "esforço não informado pelo harness")
    return {"situacao": "parcial" if parcial else "confirmada", **({"motivo": motivo} if parcial else {}), **limpa}


def resultado(raiz, cid, tid, lease, situacao, causa=None, configuracao=None, evidencias=None, resumo=None,
              aceitar_divergencia=None, por=None, sessao=None):
    """Registra o fim de uma tentativa: conclui, volta à fila, escalona (se a política permitir) ou bloqueia."""
    if situacao not in RESULTADOS:
        raise ErroNorma("RESULTADO_INVALIDO", f"resultado inválido: {situacao!r}", "resultado",
                        "Use " + ", ".join(RESULTADOS))
    if situacao != "concluida" and causa not in CAUSAS:
        raise ErroNorma("CAUSA_AUSENTE", "informe a causa da falha ou do bloqueio", "causa", "Use " + ", ".join(CAUSAS))
    if resumo:
        segredos.exigir_sem_segredos({"resumo": resumo}, "resumo")
    pedido = mudancas.Pedido(raiz, por, sessao)
    with arquivos.transacao(pedido.base) as lote:
        c = repo.ler_change(pedido.base, cid)
        t = mudancas.tarefa_de(c, tid)
        estado = c["estado"]
        op = estado["tarefas"][tid]
        anterior = next((x for x in op.get("tentativas", []) if x.get("lease") == lease), None)
        if anterior and anterior["resultado"] == "descartada":
            raise ErroNorma("LEASE_INVALIDO", "o despacho foi descartado: a Change ganhou uma revisão nova", "lease",
                            "Despache a tarefa de novo, já na revisão atual aprovada")
        if anterior:
            return {"change": cid, "tarefa": tid, "jaRegistrado": True, "status": op["status"], "tentativa": anterior}
        atual = op.get("lease")
        if not atual or atual["token"] != lease:
            raise ErroNorma("LEASE_INVALIDO", "o lease não é o despacho atual desta tarefa", "lease",
                            "A tarefa pode ter sido reconciliada, revisada ou redespachada")
        if motivo := _situacao_change(c):
            raise ErroNorma("DELEGACAO_BLOQUEADA", motivo, "estado")
        efetiva = _configuracao_efetiva(atual["perfil"], configuracao)
        tentativa = {"n": atual["tentativa"], "lease": lease, "agente": atual["agente"], "harness": atual["harness"],
                     "nivel": atual["nivel"], "perfilSolicitado": atual["perfil"], "configuracaoEfetiva": efetiva,
                     "inicio": atual["em"], "fim": pedido.agora, "resultado": situacao, "sessao": pedido.sessao,
                     "por": pedido.por, **({"causa": causa} if causa else {}),
                     **({"resumo": resumo[:4000]} if resumo else {})}
        aceito, motivo = True, None
        if efetiva["situacao"] == "divergente" and situacao == "concluida":
            if aceitar_divergencia:
                nome, frase = conformidade.aprovacao_humana(aceitar_divergencia.get("aprovadoPor"),
                                                            aceitar_divergencia.get("confirmacao"), pedido.por,
                                                            "aceitarDivergencia.aprovadoPor")
                tentativa["divergenciaAceita"] = {"por": nome, "confirmacao": frase}
            else:
                aceito, causa = False, "configuracao"
                motivo = ("o agente não rodou com o perfil pedido (" + efetiva["motivo"] + "): o resultado não é "
                          "aceito sem aprovação do usuário (aceitarDivergencia)")
                tentativa.update(resultado="recusada", causa=causa)
        novas = conformidade.montar_evidencias(raiz, c["contrato"], estado, evidencias, tid, pedido.por,
                                               pedido.sessao, pedido.agora)
        if aceito:
            estado["evidencias"] += novas
            tentativa["evidencias"] = [e["id"] for e in novas]
        escalonamento = None
        if situacao == "concluida" and aceito:
            op["status"] = "concluida"
            op["resumo"] = tentativa.get("resumo")
            op.pop("nota", None)
        else:
            op.update(_proximo_passo(op, causa, aceito))
            escalonamento = op.pop("_escalonamento", None)
            if escalonamento and escalonamento.get("de"):
                nivel = escalonamento["para"]
                op["historicoNivel"] = op.get("historicoNivel", []) + [
                    {"nivel": nivel, "motivo": escalonamento["motivo"], "em": pedido.agora, "por": pedido.por,
                     "origem": "escalonamento"}]
                op.update(nivel=nivel, origemNivel="escalonamento", justificativa=escalonamento["motivo"])
        op.pop("lease")
        op["tentativas"] = op.get("tentativas", []) + [tentativa]
        op.update(atualizadoEm=pedido.agora, atualizadoPor=pedido.por)
        mudancas.registrar(estado, pedido, "resultado", tarefa=tid, resultado=tentativa["resultado"],
                           causa=tentativa.get("causa"),
                           escalonamento=escalonamento if escalonamento and escalonamento.get("de") else None)
        repo.gravar_change(lote, c)
    return {"change": cid, "tarefa": tid, "aceito": aceito, "status": op["status"], "nivel": op.get("nivel"),
            "configuracaoEfetiva": efetiva, "escalonamento": escalonamento,
            **({"motivo": motivo} if motivo else {}), **({"orientacao": op["nota"]} if op.get("nota") else {})}


def _proximo_passo(op, causa, aceito):
    """Depois de uma falha: tentar de novo, promover de nível (só por complexidade) ou bloquear."""
    politica = config.ler()["escalonamento"]
    feitas = len(op.get("tentativas", [])) + 1
    promocoes = sum(h["origem"] == "escalonamento" for h in op.get("historicoNivel", []))
    if not aceito or causa == "configuracao":
        return {"status": "bloqueada", "nota": "problema de configuração: corrija o perfil ou o agente; escalonar não "
                                               "resolve"}
    if causa == "ambiente":
        return {"status": "bloqueada", "nota": "problema de ambiente: resolva antes de tentar de novo"}
    if causa == "complexidade" and politica["habilitado"]:
        nivel = op.get("nivel")
        i = modelo.NIVEIS.index(nivel)
        if op.get("origemNivel") == "usuario":
            return {"status": "bloqueada", "nota": "o nível foi escolhido pelo usuário: peça a decisão antes de promover"}
        if promocoes < politica["maxPromocoes"] and i + 1 < len(modelo.NIVEIS) \
                and feitas < politica["maxTentativas"] + politica["maxPromocoes"]:
            para = modelo.NIVEIS[i + 1]
            return {"status": "pendente", "_escalonamento": {
                "de": nivel, "para": para,
                "motivo": f"falha por complexidade na tentativa {feitas} (promoção {promocoes + 1} de "
                          f"{politica['maxPromocoes']})"}}
        return {"status": "bloqueada", "nota": "limite de escalonamento atingido: reclassifique com o usuário"}
    if causa == "complexidade":
        return {"status": "bloqueada", "nota": "falha por complexidade com escalonamento desligado: reclassifique a "
                                               "tarefa (kg change classificar) com o motivo"}
    if feitas >= politica["maxTentativas"]:
        return {"status": "bloqueada", "nota": f"{feitas} tentativas sem sucesso (limite {politica['maxTentativas']})"}
    return {"status": "pendente"}


def retomar(raiz, cid, assumir=False, por=None, sessao=None):
    """Prepara a retomada: leases vencidos (ou de outra sessão, com `assumir`) passam a 'reconciliar'.

    Nada é redespachado: o orquestrador confere o estado real de cada uma e chama `reconciliar`."""
    pedido = mudancas.Pedido(raiz, por, sessao)
    with arquivos.transacao(pedido.base) as lote:
        c = repo.ler_change(pedido.base, cid)
        marcadas, vivas = [], []
        for t in c["contrato"]["tarefas"]:
            op = c["estado"]["tarefas"][t["id"]]
            lease = op.get("lease")
            if not lease:
                continue
            if op["status"] == "reconciliar" or _expirado(lease, pedido.agora) \
                    or (assumir and lease["sessao"] != pedido.sessao):
                if op["status"] != "reconciliar":
                    op.update(status="reconciliar", atualizadoEm=pedido.agora, atualizadoPor=pedido.por)
                    mudancas.registrar(c["estado"], pedido, "retomar", tarefa=t["id"])
                    marcadas.append(t["id"])
                continue
            vivas.append({"tarefa": t["id"], "sessao": lease["sessao"], "expira": lease["expira"]})
        if marcadas:
            repo.gravar_change(lote, c)
        pendentes = [{"tarefa": t["id"], "escopo": t.get("escopo", []), "lease": op["lease"],
                      "tentativas": len(op.get("tentativas", [])),
                      "conferir": "veja o que já existe no escopo (git status/diff, testes) antes de decidir entre "
                                  "'concluida' e 'refazer'"}
                     for t in c["contrato"]["tarefas"]
                     if (op := c["estado"]["tarefas"][t["id"]])["status"] == "reconciliar"]
        concluidas = [t["id"] for t in c["contrato"]["tarefas"]
                      if c["estado"]["tarefas"][t["id"]]["status"] == "concluida"]
    return {"change": cid, "revisao": c["estado"]["revisao"], "reconciliar": pendentes, "emExecucao": vivas,
            "concluidas": concluidas, "marcadas": marcadas}


def reconciliar(raiz, cid, tid, decisao, observado, revisao, evidencias=None, por=None, sessao=None):
    """Fecha um despacho interrompido a partir do que foi observado no workspace."""
    if decisao not in ("concluida", "refazer"):
        raise ErroNorma("DECISAO_INVALIDA", "decisao deve ser 'concluida' ou 'refazer'", "decisao")
    if not (observado or "").strip():
        raise ErroNorma("RECONCILIACAO_SEM_OBSERVACAO", "descreva o que foi observado no estado real", "observado")
    segredos.exigir_sem_segredos({"observado": observado}, "observação")
    pedido = mudancas.Pedido(raiz, por, sessao)
    with arquivos.transacao(pedido.base) as lote:
        c = repo.ler_change(pedido.base, cid)
        mudancas._exigir_revisao(c, revisao, pedido.base)
        t = mudancas.tarefa_de(c, tid)
        estado = c["estado"]
        op = estado["tarefas"][tid]
        if op.get("status") != "reconciliar" or not op.get("lease"):
            raise ErroNorma("NADA_A_RECONCILIAR", f"a tarefa {tid} não está aguardando reconciliação", "tarefa",
                            "Rode kg orquestrar retomar primeiro")
        mudancas.exigir_em_execucao(c, pedido, "reconciliar")
        lease = op["lease"]
        novas = conformidade.montar_evidencias(raiz, c["contrato"], estado, evidencias, tid, pedido.por,
                                               pedido.sessao, pedido.agora)
        if decisao == "concluida":
            if faltam := mudancas.dependencias_pendentes(c, t):
                raise ErroNorma("DEPENDENCIA_PENDENTE", "dependências pendentes: " + ", ".join(faltam), "tarefa")
            op["resumo"] = observado.strip()[:4000]
        estado["evidencias"] += novas
        op.pop("lease")
        op["tentativas"] = op.get("tentativas", []) + [{
            "n": lease["tentativa"], "lease": lease["token"], "agente": lease["agente"], "harness": lease["harness"],
            "nivel": lease["nivel"], "perfilSolicitado": lease["perfil"], "inicio": lease["em"], "fim": pedido.agora,
            "resultado": "reconciliada-" + decisao, "resumo": observado.strip()[:4000], "por": pedido.por,
            "sessao": pedido.sessao, "configuracaoEfetiva": {"situacao": "nao-confirmada",
                                                             "motivo": "sessão interrompida"},
            "evidencias": [e["id"] for e in novas]}]
        op.update(status="concluida" if decisao == "concluida" else "pendente", atualizadoEm=pedido.agora,
                  atualizadoPor=pedido.por)
        mudancas.registrar(estado, pedido, "reconciliar", tarefa=tid, decisao=decisao)
        repo.gravar_change(lote, c)
    return {"change": cid, "tarefa": tid, "status": op["status"]}
