"""Adapters nativos: geram os agentes dos cinco papéis e os comandos dos fluxos no formato de cada harness.

Só arquivos com a marca `kg-gerenciado` são reescritos ou removidos; um arquivo de mesmo nome sem a marca é de
terceiro e vira conflito. A aplicação grava um diário antes de tocar nos arquivos, guarda backup do que existia e
restaura tudo se algo falhar (inclusive depois de uma interrupção do processo).
"""

import difflib
import hashlib
import json
import os
from pathlib import Path
import shutil
import time

from . import PAPEIS, ErroHarness, capacidades, config, conferir_harness

REPO = Path(__file__).resolve().parents[3]
FLUXOS_DIR = REPO / "skills" / "kg" / "fluxos"
PAPEIS_DIR = REPO / "skills" / "kg" / "papeis"
MARCA = "kg-gerenciado"
FLUXOS = ("config", "explore", "propose", "apply", "verify", "archive")
HARNESSES_COM_COMANDOS = ("claude", "codex", "opencode")
DESCRICOES = {
    "config": "Abre o painel local de modelos e esforços por harness",
    "explore": "Investiga e discute uma ideia sem editar código nem specs",
    "propose": "Cria uma Change (TOON + Canvas) com tarefas classificadas",
    "apply": "Implementa a Change aprovada delegando cada tarefa ao nível configurado",
    "verify": "Verifica a Change por evidências, cenário a cenário",
    "archive": "Consolida a Change verificada nas specs e no conhecimento",
}
AVISOS = {
    "claude": ["Agentes e comandos novos valem em sessões abertas depois da aplicação: reinicie o Claude Code"],
    "codex": ["Reinicie as sessões do Codex para carregar papéis e skills",
              "Hooks novos ou alterados precisam de aprovação em /hooks (uma vez)"],
    "opencode": ["Recarregue o OpenCode ('opencode reload') ou reinicie o serviço"],
}


def ponto(nome, indice=0):
    """Ponto de interrupção dos testes de falha (substituído por eles)."""


def nome_agente(papel):
    return f"kg-{papel}"


def base(harness, escopo="usuario", projeto_dir=None):
    """Pasta de configuração do harness no escopo: do usuário ou do projeto (`<dir>/.claude` etc.)."""
    conferir_harness(harness)
    if escopo == "projeto":
        if not projeto_dir:
            raise ErroHarness("ESCOPO_INVALIDO", "o escopo 'projeto' exige o diretório do projeto", "projetoDir")
        return Path(projeto_dir).resolve() / {"claude": ".claude", "codex": ".codex", "opencode": ".opencode"}[harness]
    if escopo != "usuario":
        raise ErroHarness("ESCOPO_INVALIDO", f"escopo inválido: {escopo!r}", "escopo", "Use usuario ou projeto")
    h = capacidades.home()
    if harness == "claude":
        return Path(os.environ.get("CLAUDE_CONFIG_DIR") or h / ".claude")
    if harness == "codex":
        return capacidades.codex_home()
    return Path(os.environ.get("XDG_CONFIG_HOME") or h / ".config") / "opencode"


def _yaml(v):
    return json.dumps(v, ensure_ascii=False)  # string JSON é um escalar YAML (e uma string básica TOML) válido


def _md(frontmatter, corpo):
    linhas = ["---", f"# {MARCA}: gerado por 'kg config aplicar' ou 'kg instalar'; edições serão sobrescritas"]
    linhas += [f"{k}: {v}" for k, v in frontmatter]
    return "\n".join(linhas) + "\n---\n\n" + corpo.rstrip("\n") + "\n"


def instrucoes_papel(papel):
    comum = (PAPEIS_DIR / "comum.md").read_text(encoding="utf-8")
    proprio = (PAPEIS_DIR / ("orquestrador.md" if papel == "orquestrador" else "executor.md")).read_text(encoding="utf-8")
    return proprio.replace("{{papel}}", papel).rstrip("\n") + "\n\n" + comum


def _descricao_papel(papel):
    if papel == "orquestrador":
        return "Orquestrador do kg: lê o DAG da Change e delega cada tarefa pronta ao agente do nível dela"
    return f"Executor kg de tarefas de nível {papel}: implementa uma tarefa de uma Change aprovada e devolve evidências"


def agente(harness, papel, e):
    """(caminho relativo à base, conteúdo) do agente de um papel com o perfil `e`."""
    nome, descricao = nome_agente(papel), _descricao_papel(papel)
    corpo = instrucoes_papel(papel)
    if harness == "claude":
        campos = [("name", nome), ("description", _yaml(descricao)), ("model", e["modelo"])]
        if e.get("esforco"):
            campos.append(("effort", e["esforco"]))
        return f"agents/{nome}.md", _md(campos, corpo)
    if harness == "opencode":
        modelo = f"{e['provedor']}/{e['modelo']}" + (f"#{e['esforco']}" if e.get("esforco") else "")
        campos = [("description", _yaml(descricao)), ("mode", "all" if papel == "orquestrador" else "subagent"),
                  ("model", _yaml(modelo))]
        return f"agents/{nome}.md", _md(campos, corpo)
    linhas = [f"# {MARCA}: gerado por 'kg config aplicar'; edições serão sobrescritas", f"name = {_yaml(nome)}",
              f"description = {_yaml(descricao)}", f"model = {_yaml(e['modelo'])}"]
    if e.get("esforco"):
        linhas.append(f"model_reasoning_effort = {_yaml(e['esforco'])}")
    if e.get("provedor") and e["provedor"] != "openai":
        linhas.append(f"model_provider = {_yaml(e['provedor'])}")
    linhas.append(f"developer_instructions = {_yaml(corpo)}")
    return f"agents/{nome}.toml", "\n".join(linhas) + "\n"


def texto_fluxo(nome):
    return (FLUXOS_DIR / f"{nome}.md").read_text(encoding="utf-8")


def comando(harness, nome, perfil=None):
    """(caminho relativo à base, conteúdo) do comando/skill nativo `kg:<nome>`."""
    corpo = texto_fluxo(nome)
    descricao = DESCRICOES[nome]
    orquestrador = (perfil or {}).get("orquestrador")
    corpo = corpo.replace("{{harness}}", harness)
    if harness == "claude":
        campos = [("description", _yaml(descricao))]
        if nome == "apply" and orquestrador:
            campos.append(("model", orquestrador["modelo"]))
            if orquestrador.get("esforco"):
                campos.append(("effort", orquestrador["esforco"]))
        return f"commands/kg/{nome}.md", _md(campos, corpo + "\nPedido do usuário: $ARGUMENTS")
    if harness == "opencode":
        campos = [("description", _yaml(descricao))]
        if nome == "apply" and orquestrador:
            campos.append(("agent", nome_agente("orquestrador")))
        if nome == "explore":
            campos.append(("agent", "plan"))
        return f"commands/kg:{nome}.md", _md(campos, corpo + "\nPedido do usuário: $ARGUMENTS")
    campos = [("name", _yaml(f"kg:{nome}")), ("description", _yaml(descricao + f". Use quando o usuário pedir $kg:{nome} "
                                                                  f"ou /kg:{nome}."))]
    return f"skills/kg-{nome}/SKILL.md", _md(campos, corpo + "\nO pedido do usuário está na mensagem que invocou "
                                                             "esta skill.")


def arquivos_comandos(harness, perfil=None):
    return dict(comando(harness, n, perfil) for n in FLUXOS)


def arquivos_agentes(harness, perfil):
    return dict(agente(harness, p, perfil[p]) for p in PAPEIS if p in perfil)


def gerenciado(caminho):
    try:
        inicio = caminho.read_text(encoding="utf-8")[:400]
    except (OSError, UnicodeDecodeError):
        return False
    return f"# {MARCA}" in inicio


def _hash(texto):
    return "sha256:" + hashlib.sha256(texto.encode("utf-8")).hexdigest()


def _chave(harness, destino):
    return f"{harness}@{destino}"


def _desejados(harness, projeto, diretorio, verificar=True):
    perfil = config.resolver(harness, projeto)
    faltando = [p for p in PAPEIS if p not in perfil]
    if faltando:
        raise ErroHarness("PERFIL_INCOMPLETO", f"{harness}: configure os papéis {', '.join(faltando)}", "papeis",
                          "Aplicar exige os cinco agentes")
    avisos = []
    if verificar:
        r = config.validar(harness, {p: {k: perfil[p].get(k, "") for k in config.CAMPOS} for p in PAPEIS}, diretorio)
        if not r["valido"]:
            p = r["problemas"][0]
            raise ErroHarness(p["codigo"], p["mensagem"], p["caminho"], p.get("dica", ""), erros=r["problemas"])
        avisos = r["avisos"]
    return {**arquivos_agentes(harness, perfil), **arquivos_comandos(harness, perfil)}, perfil, avisos


def planejar(destino, desejados):
    """Ações por arquivo: criar, atualizar, inalterado ou conflito (arquivo de terceiro com o mesmo nome)."""
    plano = []
    for relativo, texto in sorted(desejados.items()):
        alvo = destino / relativo
        atual = alvo.read_text(encoding="utf-8", errors="replace") if alvo.is_file() else None
        if atual == texto:
            acao = "inalterado"
        elif atual is None:
            acao = "conflito" if alvo.exists() or alvo.is_symlink() else "criar"
        else:
            acao = "atualizar" if gerenciado(alvo) and not alvo.is_symlink() else "conflito"
        diff = "" if acao == "inalterado" else "".join(difflib.unified_diff(
            (atual or "").splitlines(True), texto.splitlines(True), f"atual/{relativo}", f"novo/{relativo}"))
        plano.append({"arquivo": str(alvo), "relativo": relativo, "acao": acao, "diff": diff[:20000]})
    return plano


def _assinatura(plano, desejados):
    corpo = "".join(f"{p['arquivo']}|{p['acao']}|{_hash(desejados[p['relativo']])}\n" for p in plano)
    return _hash(corpo)[:23]


def preview(harness, projeto=None, escopo="usuario", projeto_dir=None):
    destino = base(harness, escopo, projeto_dir)
    desejados, _, avisos = _desejados(harness, projeto, projeto_dir)
    plano = planejar(destino, desejados)
    return {"harness": harness, "escopo": escopo, "destino": str(destino), "arquivos": plano,
            "plano": _assinatura(plano, desejados), "avisos": avisos + _confianca(harness, escopo, projeto_dir)
            + AVISOS[harness],
            "conflitos": [p["arquivo"] for p in plano if p["acao"] == "conflito"]}


def _confianca(harness, escopo, projeto_dir):
    if harness == "codex" and escopo == "projeto" and not capacidades.codex_confia(projeto_dir):
        return ["Este projeto não está marcado como confiável no Codex: enquanto não estiver, ele ignora os papéis "
                "em .codex/ (confie no projeto pelo Codex ou aplique no escopo do usuário)"]
    return []


# ------------------------------------------------------------------ aplicação, recuperação e reversão

def _diario():
    return config.dir_config() / "aplicacao-pendente.json"


def _manifestos():
    c = config.dir_config() / "aplicacoes.json"
    return json.loads(c.read_text(encoding="utf-8")) if c.is_file() else {}


def _gravar_manifestos(m):
    config.gravar_privado(config.dir_config() / "aplicacoes.json", json.dumps(m, ensure_ascii=False, indent=2) + "\n")


def _escrever(alvo, texto):
    alvo.parent.mkdir(parents=True, exist_ok=True)
    tmp = alvo.with_name(alvo.name + ".tmp-kg")
    tmp.write_text(texto, encoding="utf-8")
    os.replace(tmp, alvo)


def _restaurar(itens):
    """Volta cada arquivo ao que era antes (copia o backup ou remove o que foi criado)."""
    falhas = []
    for item in reversed(itens):
        alvo = Path(item["arquivo"])
        try:
            alvo.with_name(alvo.name + ".tmp-kg").unlink(missing_ok=True)
            if item["backup"]:
                alvo.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(item["backup"], alvo)
            elif alvo.is_file():
                alvo.unlink()
        except OSError as e:
            falhas.append(f"{alvo}: {e}" + (f" (backup em {item['backup']})" if item["backup"] else ""))
    return falhas


def recuperar():
    """Restaura uma aplicação interrompida. Devolve o que foi feito, ou None se não havia pendência."""
    d = _diario()
    if not d.is_file():
        return None
    pendente = json.loads(d.read_text(encoding="utf-8"))
    falhas = _restaurar(pendente["itens"])
    if falhas:
        raise ErroHarness("RECUPERACAO_FALHOU", "não foi possível restaurar: " + "; ".join(falhas), str(d),
                          "Restaure manualmente pelos backups listados e remova o diário")
    d.unlink()
    return {"restaurados": [i["arquivo"] for i in pendente["itens"]], "de": pendente["em"]}


def _transacao(harness, destino, mudancas):
    """Aplica {arquivo: texto|None} com backup e diário; qualquer falha restaura o estado anterior."""
    ts = time.strftime("%Y%m%d%H%M%S") + f"-{os.getpid()}-{time.time_ns() % 1_000_000:06d}"
    pasta = config.dir_config() / "backups" / f"{ts}-{harness}"
    itens = []
    for i, (alvo, _) in enumerate(mudancas):
        copia = None
        if alvo.is_file():
            pasta.mkdir(parents=True, exist_ok=True)
            copia = pasta / f"{i}-{alvo.name}"
            shutil.copy2(alvo, copia)
        itens.append({"arquivo": str(alvo), "backup": str(copia) if copia else None})
    config.gravar_privado(_diario(), json.dumps({"harness": harness, "destino": str(destino), "em": ts,
                                                 "itens": itens}, ensure_ascii=False) + "\n")
    try:
        for i, (alvo, texto) in enumerate(mudancas):
            ponto("antes-de-escrever", i)
            if texto is None:
                alvo.unlink(missing_ok=True)
            else:
                _escrever(alvo, texto)
    except Exception as e:  # noqa: BLE001 — qualquer falha restaura
        falhas = _restaurar(itens)
        if not falhas:
            _diario().unlink()
        raise ErroHarness("APLICACAO_FALHOU", f"falha ao aplicar: {e}", "",
                          "O estado anterior foi restaurado" if not falhas else
                          "Restauração incompleta; rode 'kg config doutor' e use os backups: " + "; ".join(falhas),
                          extra={"restaurado": not falhas, "backups": str(pasta)})
    _diario().unlink()
    return itens


def aplicar(harness, projeto=None, escopo="usuario", projeto_dir=None, plano=None, forcar=False):
    """Valida, mostra o que muda e grava os agentes e comandos do harness. Idempotente."""
    destino = base(harness, escopo, projeto_dir)
    with config.trava():
        recuperado = recuperar()
        desejados, perfil, avisos = _desejados(harness, projeto, projeto_dir)
        acoes = planejar(destino, desejados)
        if plano and plano != _assinatura(acoes, desejados):
            raise ErroHarness("PLANO_DESATUALIZADO", "os arquivos ou o perfil mudaram depois do preview", "plano",
                              "Gere o preview de novo antes de aplicar")
        conflitos = [a["arquivo"] for a in acoes if a["acao"] == "conflito"]
        if conflitos and not forcar:
            raise ErroHarness("ARQUIVO_DE_TERCEIRO", "há arquivos de mesmo nome que o kg não gerencia: "
                              + ", ".join(conflitos), "arquivos",
                              "Renomeie-os, ou aplique com forcar=true para substituí-los (com backup)",
                              extra={"conflitos": conflitos})
        mudancas = [(Path(a["arquivo"]), desejados[a["relativo"]]) for a in acoes if a["acao"] != "inalterado"]
        manifestos = _manifestos()
        chave = _chave(harness, destino)
        anterior = manifestos.get(chave)
        itens = _transacao(harness, destino, mudancas) if mudancas else []
        manifesto = {"harness": harness, "escopo": escopo, "destino": str(destino), "projeto": projeto,
                     "revisaoConfig": config.ler()["revisao"],
                     "arquivos": {a["arquivo"]: _hash(desejados[a["relativo"]]) for a in acoes},
                     "papeis": {p: {k: perfil[p].get(k, "") for k in config.CAMPOS} for p in PAPEIS}}
        if mudancas:
            manifesto.update(em=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), reversao=itens,
                             anterior={k: v for k, v in (anterior or {}).items() if k != "anterior"} or None)
        else:
            manifesto.update({k: (anterior or {}).get(k) for k in ("em", "reversao", "anterior")})
        manifestos[chave] = manifesto
        _gravar_manifestos(manifestos)
    return {"harness": harness, "escopo": escopo, "destino": str(destino), "mudou": bool(mudancas),
            "alterados": [str(a) for a, _ in mudancas], "backups": [i["backup"] for i in itens if i["backup"]],
            "recuperado": recuperado, "avisos": avisos + _confianca(harness, escopo, projeto_dir)
            + (AVISOS[harness] if mudancas else [])}


def reverter(harness, escopo="usuario", projeto_dir=None, forcar=False):
    """Desfaz a última aplicação que mudou arquivos; recusa se algo foi editado depois (salvo `forcar`)."""
    destino = base(harness, escopo, projeto_dir)
    with config.trava():
        recuperar()
        manifestos = _manifestos()
        chave = _chave(harness, destino)
        m = manifestos.get(chave)
        if not m or not m.get("reversao"):
            raise ErroHarness("NADA_A_REVERTER", f"não há aplicação a reverter em {destino}", "destino")
        editados = [i["arquivo"] for i in m["reversao"] if Path(i["arquivo"]).is_file()
                    and _hash(Path(i["arquivo"]).read_text(encoding="utf-8")) != m["arquivos"].get(i["arquivo"])]
        if editados and not forcar:
            raise ErroHarness("EDITADO_DEPOIS", "arquivos editados depois da aplicação: " + ", ".join(editados),
                              "arquivos", "Reverta com forcar=true se quiser descartá-los")
        sem_backup = [i["backup"] for i in m["reversao"] if i["backup"] and not Path(i["backup"]).is_file()]
        if sem_backup:
            raise ErroHarness("BACKUP_AUSENTE", "backups não encontrados: " + ", ".join(sem_backup), "backups")
        mudancas = [(Path(i["arquivo"]), Path(i["backup"]).read_text(encoding="utf-8") if i["backup"] else None)
                    for i in m["reversao"]]
        _transacao(harness, destino, mudancas)
        if m.get("anterior"):
            manifestos[chave] = m["anterior"]
        else:
            manifestos.pop(chave)
        _gravar_manifestos(manifestos)
    return {"harness": harness, "destino": str(destino), "revertidos": [str(a) for a, _ in mudancas],
            "avisos": AVISOS[harness]}


def situacao(harness, escopo="usuario", projeto_dir=None, projeto=None):
    """Doutor da configuração: pendência de aplicação, arquivos alterados e perfil diferente do aplicado."""
    destino = base(harness, escopo, projeto_dir)
    m = _manifestos().get(_chave(harness, destino))
    r = {"harness": harness, "escopo": escopo, "destino": str(destino), "aplicado": bool(m), "problemas": []}
    if _diario().is_file():
        r["problemas"].append("há uma aplicação interrompida: rode 'kg config aplicar' ou 'kg config recuperar'")
    if not m:
        r["estado"] = "interrompido" if r["problemas"] else "nao-aplicado"
        return r
    for arquivo, esperado in m["arquivos"].items():
        p = Path(arquivo)
        if not p.is_file():
            r["problemas"].append(f"arquivo ausente: {arquivo}")
        elif _hash(p.read_text(encoding="utf-8", errors="replace")) != esperado:
            r["problemas"].append(f"arquivo alterado depois da aplicação: {arquivo}")
    atual = config.resolver(harness, m.get("projeto") if projeto is None else projeto)
    mudou = [p for p in PAPEIS if {k: atual.get(p, {}).get(k, "") for k in config.CAMPOS} != m["papeis"].get(p)]
    if mudou:
        r["problemas"].append("o perfil salvo difere do aplicado em: " + ", ".join(mudou))
    r.update(estado="ok" if not r["problemas"] else "divergente", aplicadoEm=m.get("em"), papeis=m["papeis"],
             avisos=AVISOS[harness])
    return r


# ------------------------------------------------------------------ integração com 'kg instalar'

def instalar_comandos(harness, projeto_dir=None, forcar=False, simular=False, log=None):
    """Instala (ou atualiza) os comandos kg:* do harness sem tocar em arquivos de terceiros."""
    log = log if log is not None else []
    destino = base(harness, "projeto" if projeto_dir else "usuario", projeto_dir)
    desejados = arquivos_comandos(harness, config.resolver(harness))
    acoes = planejar(destino, desejados)
    for a in acoes:
        if a["acao"] == "conflito" and not forcar:
            log.append(f"  comando: {a['arquivo']} pertence ao usuário; mantido (use --forcar para substituir)")
    mudancas = [(Path(a["arquivo"]), desejados[a["relativo"]]) for a in acoes
                if a["acao"] in ("criar", "atualizar") or (a["acao"] == "conflito" and forcar)]
    if not mudancas:
        log.append(f"  comandos kg:*: já atuais em {destino}")
    elif simular:
        log.append(f"  (simulação) gravaria {len(mudancas)} comando(s) kg:* em {destino}")
    else:
        with config.trava():
            _transacao(harness, destino, mudancas)
        log.append(f"  comandos kg:*: {len(mudancas)} gravado(s) em {destino}")
    return log


def remover_gerenciados(harness, projeto_dir=None, simular=False, log=None):
    """Remove só os agentes e comandos com a marca do kg."""
    log = log if log is not None else []
    destino = base(harness, "projeto" if projeto_dir else "usuario", projeto_dir)
    ficticio = {p: {"provedor": "x", "modelo": "x", "esforco": ""} for p in PAPEIS}
    relativos = list(arquivos_agentes(harness, ficticio)) + list(arquivos_comandos(harness))
    alvos = [destino / r for r in relativos if (destino / r).is_file() and gerenciado(destino / r)]
    if not alvos:
        return log
    if simular:
        log.append(f"  (simulação) removeria {len(alvos)} agente(s)/comando(s) kg em {destino}")
        return log
    with config.trava():
        _transacao(harness, destino, [(a, None) for a in alvos])
        manifestos = _manifestos()
        if manifestos.pop(_chave(harness, destino), None) is not None:
            _gravar_manifestos(manifestos)
    for a in alvos:
        pai = a.parent
        if pai != destino and pai.is_dir() and not any(pai.iterdir()):
            pai.rmdir()
    log.append(f"  agentes/comandos kg: {len(alvos)} removido(s) de {destino}")
    return log
