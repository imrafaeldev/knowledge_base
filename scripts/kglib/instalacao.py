"""Instalação do kg nos agentes (Claude Code, Codex, Cursor, OpenCode): servidor MCP e skill, com backup e reversão.

Uma entrada gerenciada é reconhecida pela variável `KG_GERENCIADO=1`; entradas `kg` criadas pelo usuário só são
substituídas com `forcar`. Skills gerenciadas têm um arquivo `.kg-gerenciado` com o hash do conteúdo instalado.
"""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

from . import ErroKG
from .harness import adaptadores

ALVOS = ("claude", "codex", "cursor", "opencode")
REPO = Path(__file__).resolve().parents[2]
SCRIPT = REPO / "scripts" / "kg.py"
SKILL = REPO / "skills" / "kg"
MARCA_SKILL = ".kg-gerenciado"
INICIO_TOML = "# >>> kg (gerenciado por 'kg instalar'; não edite entre estas marcas)"
FIM_TOML = "# <<< kg"


def home():
    return Path(os.environ.get("HOME") or Path.home())


def entrada(alvo, dados=None):
    env = {"KG_AGENTE": alvo, "KG_GERENCIADO": "1"}
    if dados:
        env["KG_PROJETO"] = dados  # projeto em data/<projeto>; sem isso, vale o nome do diretório onde o agente roda
    return {"command": sys.executable, "args": [str(SCRIPT), "mcp"], "env": env}


def config(alvo, projeto=None):
    h = home()
    if alvo == "claude":
        return Path(projeto).resolve() / ".mcp.json" if projeto else h / ".claude.json"
    return {"codex": h / ".codex" / "config.toml", "cursor": h / ".cursor" / "mcp.json",
            "opencode": h / ".config" / "opencode" / "opencode.json"}[alvo]


def dir_skill(alvo):
    h = home()
    return {"claude": h / ".claude" / "skills" / "kg", "codex": h / ".codex" / "skills" / "kg",
            "cursor": h / ".cursor" / "skills" / "kg"}.get(alvo)


def detectado(alvo):
    h = home()
    return {"claude": (h / ".claude").is_dir() or (h / ".claude.json").is_file(), "codex": (h / ".codex").is_dir(),
            "cursor": (h / ".cursor").is_dir(), "opencode": (h / ".config" / "opencode").is_dir()}[alvo]


def hash_skill(diretorio=SKILL):
    h = hashlib.sha256()
    for p in sorted(x for x in Path(diretorio).rglob("*") if x.is_file() and x.name != MARCA_SKILL):
        h.update(p.relative_to(diretorio).as_posix().encode() + b"\0" + p.read_bytes() + b"\0")
    return "sha256:" + h.hexdigest()


def _escrever(caminho, texto, simular, log, backups):
    caminho = Path(caminho)
    if caminho.is_file() and caminho.read_text(encoding="utf-8") == texto:
        return False
    if simular:
        log.append(f"  (simulação) alteraria {caminho}")
        return True
    caminho.parent.mkdir(parents=True, exist_ok=True)
    if caminho.is_file() and caminho not in backups:
        bak = caminho.with_name(caminho.name + ".bak-kg-" + time.strftime("%Y%m%d%H%M%S"))
        shutil.copy2(caminho, bak)
        backups.add(caminho)
        log.append(f"  backup: {bak}")
    tmp = caminho.with_name(caminho.name + ".tmp-kg")
    tmp.write_text(texto, encoding="utf-8")
    os.replace(tmp, caminho)
    return True


def _ler_json(caminho):
    if not caminho.is_file() or not caminho.read_text(encoding="utf-8").strip():
        return {}
    try:
        return json.loads(caminho.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise ErroKG(f"{caminho} não é JSON válido ({e}); corrija-o antes de instalar")


# ------------------------------------------------------------------ MCP por formato

def _toml(alvo, dados=None):
    e = entrada(alvo, dados)
    s = lambda v: json.dumps(v, ensure_ascii=False)  # noqa: E731 — string JSON é string básica TOML válida
    return "\n".join([INICIO_TOML, "[mcp_servers.kg]", f"command = {s(e['command'])}",
                      f"args = [{', '.join(s(a) for a in e['args'])}]", "startup_timeout_sec = 30.0", "",
                      "[mcp_servers.kg.env]", *(f"{k} = {s(v)}" for k, v in e["env"].items()), FIM_TOML])


_TABELA_KG = re.compile(r"^\[mcp_servers\.kg(\.[^\]]+)?\]\s*$")


def _sem_tabelas_kg(texto):
    saida, pular = [], False
    for linha in texto.splitlines():
        if linha.startswith("["):
            pular = bool(_TABELA_KG.match(linha.strip()))
        if not pular:
            saida.append(linha)
    return "\n".join(saida)


def _bloco_gerenciado(texto):
    i, f = texto.find(INICIO_TOML), texto.find(FIM_TOML)
    return (i, f + len(FIM_TOML)) if i >= 0 and f > i else None


def ler_mcp(alvo, projeto=None):
    """(estado, entrada atual) com estado em: ausente, gerenciado, usuario."""
    c = config(alvo, projeto)
    if alvo == "codex":
        texto = c.read_text(encoding="utf-8") if c.is_file() else ""
        b = _bloco_gerenciado(texto)
        if b:
            return "gerenciado", texto[b[0]:b[1]]
        return ("usuario", None) if re.search(r"^\[mcp_servers\.kg\]", texto, re.M) else ("ausente", None)
    dados = _ler_json(c)
    if alvo == "opencode":
        e = (dados.get("mcp") or {}).get("kg")
        if not e:
            return "ausente", None
        return ("gerenciado" if (e.get("environment") or {}).get("KG_GERENCIADO") == "1" else "usuario"), e
    e = (dados.get("mcpServers") or {}).get("kg")
    if not e:
        return "ausente", None
    return ("gerenciado" if (e.get("env") or {}).get("KG_GERENCIADO") == "1" else "usuario"), e


def desejado(alvo, dados=None):
    e = entrada(alvo, dados)
    if alvo == "codex":
        return _toml(alvo, dados)
    if alvo == "opencode":
        return {"type": "local", "command": [e["command"], *e["args"]], "enabled": True, "environment": e["env"]}
    if alvo == "claude":
        return {"type": "stdio", **e}
    return e


def instalar_mcp(alvo, projeto, forcar, simular, log, backups, kg_dados=None):
    c = config(alvo, projeto)
    estado, atual = ler_mcp(alvo, projeto)
    if estado == "usuario" and not forcar:
        log.append(f"  MCP: já existe uma entrada 'kg' do usuário em {c}; mantida (use --forcar para substituir)")
        return "mantido"
    if alvo == "codex":
        texto = c.read_text(encoding="utf-8") if c.is_file() else ""
        b = _bloco_gerenciado(texto)
        if b:
            texto = texto[:b[0]] + _toml(alvo, kg_dados) + texto[b[1]:]
        else:
            base = _sem_tabelas_kg(texto).rstrip("\n")
            texto = (base + "\n\n" if base else "") + _toml(alvo, kg_dados) + "\n"
    else:
        conf = _ler_json(c)
        chave = "mcp" if alvo == "opencode" else "mcpServers"
        conf.setdefault(chave, {})["kg"] = desejado(alvo, kg_dados)
        texto = json.dumps(conf, ensure_ascii=False, indent=2) + "\n"
    mudou = _escrever(c, texto, simular, log, backups)
    log.append(f"  MCP: {'registrado' if mudou else 'já registrado'} em {c}")
    return "registrado" if mudou else "ok"


def remover_mcp(alvo, projeto, simular, log, backups):
    c = config(alvo, projeto)
    estado, _ = ler_mcp(alvo, projeto)
    if estado != "gerenciado":
        log.append(f"  MCP: nada a remover em {c}" + (" (entrada do usuário mantida)" if estado == "usuario" else ""))
        return
    if alvo == "codex":
        texto = c.read_text(encoding="utf-8")
        i, f = _bloco_gerenciado(texto)
        novo = (texto[:i].rstrip("\n") + "\n" + texto[f:].lstrip("\n")).strip("\n")
        novo = novo + "\n" if novo else ""
    else:
        dados = _ler_json(c)
        chave = "mcp" if alvo == "opencode" else "mcpServers"
        dados[chave].pop("kg", None)
        if not dados[chave]:
            dados.pop(chave)
        novo = json.dumps(dados, ensure_ascii=False, indent=2) + "\n"
    _escrever(c, novo, simular, log, backups)
    log.append(f"  MCP: removido de {c}")


# ------------------------------------------------------------------ skill

def estado_skill(alvo):
    d = dir_skill(alvo)
    if not d:
        return "nao-se-aplica"
    if not (d / "SKILL.md").is_file():
        return "ausente"
    marca = d / MARCA_SKILL
    if not marca.is_file():
        return "usuario"
    return "atualizada" if marca.read_text(encoding="utf-8").strip() == hash_skill() and hash_skill(d) == hash_skill() else "desatualizada"


def instalar_skill(alvo, forcar, simular, log):
    d = dir_skill(alvo)
    if not d:
        return
    est = estado_skill(alvo)
    if est == "usuario" and not forcar:
        log.append(f"  skill: {d} pertence ao usuário; mantida (use --forcar para substituir)")
        return
    if est == "atualizada":
        log.append(f"  skill: já atualizada em {d}")
        return
    if simular:
        log.append(f"  (simulação) copiaria a skill para {d}")
        return
    if d.exists():
        shutil.rmtree(d)
    shutil.copytree(SKILL, d)
    (d / MARCA_SKILL).write_text(hash_skill() + "\n", encoding="utf-8")
    log.append(f"  skill: {'atualizada' if est == 'desatualizada' else 'instalada'} em {d}")


def remover_skill(alvo, simular, log):
    d = dir_skill(alvo)
    if not d or estado_skill(alvo) in ("ausente", "usuario", "nao-se-aplica"):
        return
    if simular:
        log.append(f"  (simulação) removeria {d}")
        return
    shutil.rmtree(d)
    log.append(f"  skill: removida de {d}")


# ------------------------------------------------------------------ hooks de sessão (protocolo-agentes)

def _comando_hook(evento, host):
    return f"{sys.executable} {SCRIPT} hook {evento} --host {host}"


def caminho_hooks(alvo, projeto=None):
    """Arquivo da integração de sessão: settings.json (Claude), hooks.json (Codex) ou o plugin (opencode)."""
    h = home()
    if alvo == "claude":
        return (Path(projeto).resolve() / ".claude" / "settings.json") if projeto else h / ".claude" / "settings.json"
    if alvo == "codex":
        if projeto:
            return Path(projeto).resolve() / ".codex" / "hooks.json"
        return Path(os.environ.get("CODEX_HOME") or (h / ".codex")) / "hooks.json"
    if projeto:
        return Path(projeto).resolve() / ".opencode" / "plugins" / "kg.js"
    return (Path(os.environ.get("XDG_CONFIG_HOME") or (h / ".config")) / "opencode" / "plugins" / "kg.js")


def _entrada_hook(evento, host, matcher=None, status=None):
    hook = {"type": "command", "command": _comando_hook(evento, host)}
    if status:
        hook["statusMessage"] = status
    entrada = {"hooks": [hook]}
    if matcher:
        entrada["matcher"] = matcher
    return entrada


def _hooks_desejados(alvo):
    """Entradas por evento (spec integracao-agentes, "Hooks e plugin de sessão instalados por host")."""
    if alvo == "claude":
        return {
            "SessionStart": [_entrada_hook("inicio", "claude")],
            "PostToolUse": [
                _entrada_hook("editou", "claude", matcher="Edit|Write|MultiEdit|NotebookEdit"),
                _entrada_sobre_arquivo("Read"),
            ],
            "PreToolUse": [_entrada_sobre_arquivo("Edit|Write")],
            "Stop": [_entrada_hook("parada", "claude")],
        }
    if alvo == "codex":
        return {
            "SessionStart": [_entrada_hook("inicio", "codex", status="kg: briefing")],
            "PostToolUse": [_entrada_hook("editou", "codex", matcher="Edit|Write", status="kg: edição")],
            "Stop": [_entrada_hook("parada", "codex", status="kg: cobrança de registro")],
        }
    return {}


def _entrada_sobre_arquivo(matcher):
    return {"matcher": matcher, "hooks": [{"type": "command", "command": f"{sys.executable} {SCRIPT} sobre --hook"}]}


def _e_do_kg(entrada):
    return any(("kg.py hook" in (h.get("command") or "") or "kg.py sobre --hook" in (h.get("command") or ""))
               for h in entrada.get("hooks", []) if isinstance(h, dict))


def instalar_hooks(alvo, projeto=None, simular=False, log=None, backups=None):
    """Acrescenta (ou substitui) as entradas do kg, preservando as de terceiros byte a byte nas outras chaves."""
    log, backups = log or [], backups or set()
    if alvo == "opencode":
        return _instalar_plugin(simular, log, backups)
    desejados = _hooks_desejados(alvo)
    if not desejados:
        return
    c = caminho_hooks(alvo, projeto)
    dados = _ler_json(c)
    hooks = dados.setdefault("hooks", {})
    mudou = False
    ja = _estado_hooks(alvo, projeto)
    for evento, entradas in desejados.items():
        lista = hooks.setdefault(evento, [])
        for nova in entradas:
            atual = next((e for e in lista if _e_do_kg(e) and e.get("matcher") == nova.get("matcher")), None)
            if atual is None:
                lista.append(nova)
                mudou = True
            elif atual != nova:
                lista[lista.index(atual)] = nova
                mudou = True
    if mudou:
        _escrever(c, json.dumps(dados, ensure_ascii=False, indent=2) + "\n", simular, log, backups)
        log.append(f"  hooks: {'atualizados' if ja != 'ausente' else 'instalados'} em {c}")
        if alvo == "codex":
            log.append("  hooks novos ou alterados só rodam depois de aprovados em /hooks (uma vez)")
    elif not simular:
        log.append(f"  hooks: já atuais em {c}")


def remover_hooks(alvo, projeto=None, simular=False, log=None, backups=None):
    """Remove só as entradas cujo comando é o do kg; as de terceiros ficam idênticas."""
    log, backups = log or [], backups or set()
    if alvo == "opencode":
        c = caminho_hooks(alvo, projeto)
        if c.is_file() and CABECALHO_PLUGIN in c.read_text(encoding="utf-8"):
            if simular:
                log.append(f"  (simulação) removeria {c}")
            else:
                c.unlink()
                log.append(f"  plugin: removido ({c})")
        return
    c = caminho_hooks(alvo, projeto)
    dados = _ler_json(c)
    hooks = dados.get("hooks") or {}
    mudou = False
    for evento, lista in list(hooks.items()):
        restantes = [e for e in lista if not _e_do_kg(e)]
        if len(restantes) != len(lista):
            mudou = True
            if restantes:
                hooks[evento] = restantes
            else:
                del hooks[evento]
    if not mudou:
        return
    if not hooks:
        dados.pop("hooks", None)
    if simular:
        log.append(f"  (simulação) removeria as entradas do kg em {c}")
    else:
        _escrever(c, json.dumps(dados, ensure_ascii=False, indent=2) + "\n", simular, log, backups)
        log.append(f"  hooks: entradas do kg removidas de {c}")


def _estado_hooks(alvo, projeto=None):
    if alvo == "opencode":
        c = caminho_hooks(alvo, projeto)
        return "instalado" if c.is_file() and CABECALHO_PLUGIN in c.read_text(encoding="utf-8") else "ausente"
    if alvo not in ("claude", "codex"):
        return "nao-se-aplica"
    dados = _ler_json(caminho_hooks(alvo, projeto))
    hooks = dados.get("hooks") or {}
    if all(any(_e_do_kg(e) for e in hooks.get(ev, [])) for ev in _hooks_desejados(alvo)):
        return "instalado"
    return "ausente" if not any(any(_e_do_kg(e) for e in lista) for lista in hooks.values()) else "incompleto"


CABECALHO_PLUGIN = "Gerado pelo kg (kg instalar"


def _instalar_plugin(simular, log, backups):
    modelo = (REPO / "scripts" / "kglib" / "hooks" / "plugin_opencode.js").read_text(encoding="utf-8")
    texto = modelo.replace("{{PYTHON}}", json.dumps(sys.executable)).replace("{{KG_PY}}", json.dumps(str(SCRIPT)))
    c = caminho_hooks("opencode")
    ja = _estado_hooks("opencode")
    if _escrever(c, texto, simular, log, backups):
        log.append(f"  plugin: {'atualizado' if ja != 'ausente' else 'instalado'} em {c}")
    elif not simular:
        log.append(f"  plugin: já atual em {c}")


def _ganchos_plugin():
    """Ganchos que a versão instalada do @opencode-ai/plugin oferece (best-effort; ausente = desconhecido)."""
    h = home()
    candidatos = [h / ".config" / "opencode" / "node_modules" / "@opencode-ai" / "plugin",
                  h / ".local" / "share" / "opencode" / "node_modules" / "@opencode-ai" / "plugin"]
    pacote = next((p for p in candidatos if (p / "package.json").is_file()), None)
    if pacote is None:
        return None
    versao = (json.loads((pacote / "package.json").read_text(encoding="utf-8")) or {}).get("version")
    texto = "\n".join((pacote / f).read_text(encoding="utf-8") for f in (Path("dist") / "index.d.ts", "index.d.ts")
                      if (pacote / f).is_file())
    precisos = {"prompt de sistema": "chat.system.transform", "compactação": "session.compacting",
                "pós-ferramenta": "tool.execute.after", "eventos de sessão": "session.idle"}
    faltando = [rotulo for rotulo, gancho in precisos.items() if gancho not in texto]
    return {"versao": versao, "faltando": faltando}


def _hook_responde(alvo):
    """O núcleo responde a um evento de exemplo do host (falha silenciosa conta como saída neutra)."""
    entrada = json.dumps({"session_id": "kg-doutor", "cwd": os.getcwd(), "hook_event_name": "SessionStart"})
    try:
        r = subprocess.run([sys.executable, str(SCRIPT), "hook", "inicio", "--host", alvo],
                           input=entrada, capture_output=True, text=True, timeout=10)
        return r.returncode == 0
    except (OSError, subprocess.TimeoutExpired):
        return False


def _sobre_responde():
    """Confere que o modo de hook por arquivo aceita um evento e sai sem bloquear."""
    evento = json.dumps({"session_id": "kg-doutor-sobre", "cwd": os.getcwd(), "tool_name": "Read",
                         "tool_input": {"file_path": "__kg_diagnostico_sem_arquivo__"}})
    try:
        r = subprocess.run([sys.executable, str(SCRIPT), "sobre", "--hook"], input=evento,
                           capture_output=True, text=True, timeout=10)
        return r.returncode == 0
    except (OSError, subprocess.TimeoutExpired):
        return False


# ------------------------------------------------------------------ comandos

def _alvos(pedidos):
    if not pedidos:
        alvos = [a for a in ALVOS if detectado(a)]
        if not alvos:
            raise ErroKG("nenhum agente detectado; use --alvos claude,codex,cursor,opencode")
        return alvos
    for a in pedidos:
        if a not in ALVOS:
            raise ErroKG(f"alvo desconhecido: {a!r}. Válidos: {', '.join(ALVOS)}")
    return list(dict.fromkeys(pedidos))


def instalar(alvos=None, projeto=None, forcar=False, simular=False, dados=None):
    if not (SKILL / "SKILL.md").is_file():
        raise ErroKG(f"skill não encontrada em {SKILL}")
    log, backups, resultado = [], set(), {}
    for a in _alvos(alvos):
        log.append(f"{a}:")
        resultado[a] = instalar_mcp(a, projeto if a == "claude" else None, forcar, simular, log, backups, dados)
        instalar_skill(a, forcar, simular, log)
        instalar_hooks(a, projeto, simular, log, backups)
        if a in adaptadores.HARNESSES_COM_COMANDOS:
            adaptadores.instalar_comandos(a, projeto if a == "claude" else None, forcar, simular, log)
    return {"alvos": resultado, "log": log, "simulacao": simular}


def desinstalar(alvos=None, projeto=None, simular=False):
    log, backups = [], set()
    for a in _alvos(alvos):
        log.append(f"{a}:")
        remover_mcp(a, projeto if a == "claude" else None, simular, log, backups)
        remover_skill(a, simular, log)
        remover_hooks(a, projeto, simular, log, backups)
        if a in adaptadores.HARNESSES_COM_COMANDOS:
            adaptadores.remover_gerenciados(a, projeto if a == "claude" else None, simular, log)
    return {"log": log, "simulacao": simular}


def mcp_responde():
    try:
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=json.dumps(
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}) + "\n",
            capture_output=True, text=True, timeout=15)
        resp = json.loads(r.stdout.splitlines()[0])
        return resp["result"]["serverInfo"]["name"] == "kg"
    except (subprocess.TimeoutExpired, ValueError, KeyError, IndexError, OSError):
        return False


def doutor(projeto=None):
    relatorio, problemas = [], 0
    responde = mcp_responde()
    for a in ALVOS:
        try:
            est, atual = ler_mcp(a, projeto if a == "claude" else None)
        except ErroKG as e:
            est, atual = "invalido", str(e)
        aponta = None
        if est == "gerenciado":
            if a == "codex":
                m = re.search(r'^KG_PROJETO = "([^"]*)"', atual, re.M)
                aponta = atual.strip() == _toml(a, m.group(1) if m else None).strip()
            else:
                env = atual.get("environment" if a == "opencode" else "env") or {}
                aponta = atual == desejado(a, env.get("KG_PROJETO"))
        sk = estado_skill(a)
        instalado = est == "gerenciado" or sk in ("atualizada", "desatualizada")
        ok = not instalado or (aponta is not False and sk in ("atualizada", "nao-se-aplica") and responde)
        if est == "invalido":
            ok = False
        problemas += 0 if ok else 1
        dicas = []
        if aponta is False:
            dicas.append("o registro MCP aponta para outro checkout ou formato; rode 'kg instalar'")
        if sk == "desatualizada":
            dicas.append("skill desatualizada; rode 'kg instalar'")
        if instalado and not responde:
            dicas.append("'kg mcp' não respondeu a initialize")
        # integração de sessão (hooks/plugin; spec integracao-agentes, "Diagnóstico da integração de sessão")
        hk = _estado_hooks(a, projeto)
        hooks_info = {"estado": hk}
        if os.environ.get("KG_HOOKS") == "0":
            hooks_info.update({"estado": "desligado", "dica": "KG_HOOKS=0: briefing e cobrança estão desligados"})
        elif hk == "instalado":
            hooks_info["responde"] = _hook_responde(a)
            if a == "claude":
                hooks_info["sobreArquivoResponde"] = _sobre_responde()
            if a == "codex":
                hooks_info["dica"] = "hooks novos ou alterados precisam de aprovação em /hooks (uma vez)"
            if a == "opencode":
                ganchos = _ganchos_plugin()
                if ganchos is None:
                    hooks_info["dica"] = "versão do @opencode-ai/plugin não detectada; não pude conferir os ganchos"
                else:
                    hooks_info["versaoPlugin"] = ganchos["versao"]
                    if ganchos["faltando"]:
                        hooks_info["faltando"] = ganchos["faltando"]
                        hooks_info["dica"] = ("sem o gancho de compactação, o briefing não volta após compactar; "
                                              "o restante continua" if "compactação" in ganchos["faltando"]
                                              else "ganchos ausentes na versão do plugin: " + ", ".join(ganchos["faltando"]))
        elif a == "cursor":
            hooks_info["dica"] = "o ciclo de consultar/registrar depende só da skill"
        configuracao = None
        if a in adaptadores.HARNESSES_COM_COMANDOS:
            try:
                configuracao = adaptadores.situacao(a, "usuario")
            except (ErroKG, OSError, ValueError) as e:
                configuracao = {"estado": "erro", "problemas": [str(e)]}
            if configuracao.get("problemas"):
                dicas += [f"configuração de agentes: {p}" for p in configuracao["problemas"]]
        relatorio.append({"alvo": a, "detectado": detectado(a), "mcp": est, "apontaParaEsteCheckout": aponta,
                          "skill": sk, "hooks": hooks_info, "ok": ok, "dicas": dicas,
                          "agentes": configuracao["estado"] if configuracao else "nao-se-aplica",
                          "config": str(config(a, projeto if a == "claude" else None))})
    return {"alvos": relatorio, "mcpResponde": responde, "problemas": problemas}
