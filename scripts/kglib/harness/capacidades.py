"""O que cada harness instalado suporta, descoberto localmente (sem inventar modelos nem esforços).

Contratos conferidos em Claude Code 2.1.332, Codex CLI 0.171.0 e OpenCode 2.4.2:

- Claude Code: agente em `agents/<nome>.md` (frontmatter `model`, `effort`); provedor sempre Anthropic; não há
  catálogo local de modelos, então aceita os apelidos do CLI ou um id `claude-*`; esforços do `--effort`.
- Codex: papel em `agents/<nome>.toml` (`model`, `model_reasoning_effort`, `model_provider`), delegado por
  `spawn_agent` com `agent_type`; o catálogo vem de `models_cache.json`; não há comandos `/`, só skills (`$kg:<nome>`).
- OpenCode: agente em `agents/<nome>.md` com `model: provedor/modelo#variante`; o catálogo vem do próprio servidor
  (`opencode api GET /api/model`).
"""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time
import tomllib
from urllib.parse import quote

from . import conferir_harness

ESFORCOS_CLAUDE = ("low", "medium", "high", "xhigh", "max")
APELIDOS_CLAUDE = ("opus", "sonnet", "haiku", "fable")
ESFORCOS_CODEX_SEM_CATALOGO = ("minimal", "low", "medium", "high", "xhigh")
ID_CLAUDE = re.compile(r"^claude-[a-z0-9][a-z0-9.-]*$")
ID_MODELO = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.:/-]{0,127}$")
ID_PROVEDOR = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$")
VALIDADE_CACHE = 300
TENTATIVAS_OPENCODE = 4
ESPERA_OPENCODE = 1.5
_CACHE = {}


def home():
    return Path(os.environ.get("HOME") or Path.home())


def codex_home():
    return Path(os.environ.get("CODEX_HOME") or (home() / ".codex"))


def codex_confia(diretorio):
    """O Codex só carrega `.codex/` (papéis e hooks) de projeto marcado como confiável no config.toml do usuário."""
    try:
        config = tomllib.loads((codex_home() / "config.toml").read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError):
        return False
    diretorio = Path(diretorio).resolve()
    confiaveis = {Path(p) for p, v in (config.get("projects") or {}).items()
                  if isinstance(v, dict) and v.get("trust_level") == "trusted"}
    return any(p in confiaveis for p in (diretorio, *diretorio.parents))


def _versao(binario):
    caminho = shutil.which(binario)
    if not caminho:
        return None, None
    try:
        r = subprocess.run([caminho, "--version"], capture_output=True, text=True, timeout=20, stdin=subprocess.DEVNULL)
    except (OSError, subprocess.TimeoutExpired):
        return caminho, None
    m = re.search(r"\d+\.\d+\.\d+", r.stdout + r.stderr)
    return caminho, m.group(0) if m else None


def _base(harness, binario):
    caminho, versao = _versao(binario)
    return {"harness": harness, "instalado": caminho is not None, "versao": versao, "provedores": [],
            "limitacoes": [], "avisos": []}


def _claude(_diretorio):
    c = _base("claude", "claude")
    c.update(
        provedores=[{"id": "anthropic", "catalogo": False, "entradaLivre": True,
                     "padraoModelo": ID_CLAUDE.pattern, "esforcos": list(ESFORCOS_CLAUDE),
                     "modelos": [{"id": a, "nome": f"{a} (apelido do CLI)", "esforcos": list(ESFORCOS_CLAUDE)}
                                 for a in APELIDOS_CLAUDE]}],
        delegacao={"suportada": True, "mecanismo": "ferramenta Agent com subagent_type kg-<nivel>"},
        comandos={"formato": "/kg:<nome>", "local": "commands/kg/<nome>.md"},
        limitacoes=["O provedor é sempre Anthropic (Bedrock/Vertex são escolhidos pelo ambiente, não por agente)",
                    "Não há catálogo local: a existência do modelo e o suporte a cada esforço não são verificáveis "
                    "antes da execução"])
    return c


def _codex(_diretorio):
    c = _base("codex", "codex")
    config = {}
    try:
        config = tomllib.loads((codex_home() / "config.toml").read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError):
        pass
    modelos = []
    try:
        cache = json.loads((codex_home() / "models_cache.json").read_text(encoding="utf-8"))
        for m in cache.get("models", []):
            if m.get("visibility") == "hide" or not m.get("slug"):
                continue
            modelos.append({"id": m["slug"], "nome": m.get("display_name") or m["slug"],
                            "esforcos": [e["effort"] for e in m.get("supported_reasoning_levels", []) if "effort" in e]})
    except (OSError, ValueError, TypeError):
        pass
    if modelos:
        openai = {"id": "openai", "catalogo": True, "entradaLivre": False, "modelos": modelos, "esforcos": []}
    else:
        openai = {"id": "openai", "catalogo": False, "entradaLivre": True, "modelos": [],
                  "esforcos": list(ESFORCOS_CODEX_SEM_CATALOGO)}
        c["avisos"].append("catálogo do Codex indisponível (models_cache.json): informe o id do modelo")
    c["provedores"] = [openai]
    for nome in sorted(config.get("model_providers") or {}):
        c["provedores"].append({"id": nome, "catalogo": False, "entradaLivre": True, "modelos": [],
                                "esforcos": list(ESFORCOS_CODEX_SEM_CATALOGO)})
    c.update(delegacao={"suportada": c["instalado"], "mecanismo": "spawn_agent com agent_type kg-<nivel>"},
             comandos={"formato": "$kg:<nome>", "local": "skills/kg-<nome>/SKILL.md"},
             limitacoes=["Codex não tem comandos '/' personalizados: os fluxos são skills invocadas com $kg:<nome>",
                         "A skill não troca o modelo da sessão principal: o perfil do orquestrador vale quando ele é "
                         "delegado ou quando a sessão é aberta com esse modelo"])
    return c


def _opencode(diretorio):
    c = _base("opencode", "opencode")
    provedores = {}
    if c["instalado"]:
        consulta = f"/api/model?location%5Bdirectory%5D={quote(str(diretorio), safe='')}"
        try:
            for tentativa in range(TENTATIVAS_OPENCODE):
                # num diretório ainda não aberto o servidor responde vazio enquanto carrega os provedores
                r = subprocess.run(["opencode", "api", "GET", consulta], capture_output=True, text=True, timeout=45,
                                   stdin=subprocess.DEVNULL)
                catalogo = json.loads(r.stdout).get("data", [])
                if catalogo:
                    break
                if tentativa + 1 < TENTATIVAS_OPENCODE:
                    time.sleep(ESPERA_OPENCODE)
            for m in catalogo:
                if not m.get("enabled", True):
                    continue
                provedores.setdefault(m["providerID"], []).append(
                    {"id": m["id"], "nome": m.get("name") or m["id"],
                     "esforcos": [v["id"] for v in m.get("variants", []) if "id" in v]})
        except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired):
            provedores = {}
    if provedores:
        c["provedores"] = [{"id": p, "catalogo": True, "entradaLivre": False, "esforcos": [],
                            "modelos": sorted(m, key=lambda x: x["id"])} for p, m in sorted(provedores.items())]
    else:
        c["provedores"] = []
        c["avisos"].append("catálogo do OpenCode indisponível: informe provedor e modelo; variantes não são "
                           "verificáveis, então deixe o esforço em branco")
    c.update(delegacao={"suportada": c["instalado"], "mecanismo": "ferramenta subagent com kg-<nivel> e o model do perfil"},
             comandos={"formato": "/kg:<nome>", "local": "commands/kg:<nome>.md"},
             entradaLivreGeral=not provedores,
             limitacoes=["Na 2.4.2 o subagente não aplica a variante do agente: o kg manda o orquestrador passá-la no "
                         "parâmetro model", "'opencode run' não executa comandos /: use-os na interface (ou pela API)",
                         "Depois de aplicar, recarregue o serviço ('opencode reload')"])
    return c


_DESCOBRIR = {"claude": _claude, "codex": _codex, "opencode": _opencode}


def descobrir(harness, diretorio=None, atualizar=False):
    conferir_harness(harness)
    diretorio = Path(diretorio or Path.cwd()).resolve()
    chave = (harness, str(diretorio), os.environ.get("HOME"), os.environ.get("CODEX_HOME"), os.environ.get("PATH"))
    achado = _CACHE.get(chave)
    if achado and not atualizar and time.time() - achado[0] < VALIDADE_CACHE:
        return achado[1]
    c = _DESCOBRIR[harness](diretorio)
    if not c["avisos"]:  # uma descoberta que falhou não fica em cache: a próxima tenta de novo
        _CACHE[chave] = (time.time(), c)
    return c


def validar_papel(cap, entrada, caminho):
    """(problemas, avisos) de um papel {provedor, modelo, esforco} contra as capacidades descobertas."""
    problemas, avisos = [], []

    def add(codigo, campo, mensagem, dica=""):
        problemas.append({"codigo": codigo, "caminho": f"{caminho}.{campo}", "mensagem": mensagem,
                          **({"dica": dica} if dica else {})})

    provedor, modelo, esforco = (entrada.get(k) or "" for k in ("provedor", "modelo", "esforco"))
    if not provedor or not ID_PROVEDOR.match(provedor):
        add("PROVEDOR_INVALIDO", "provedor", f"provedor ausente ou inválido: {provedor!r}")
    if not modelo or not ID_MODELO.match(modelo):
        add("MODELO_INVALIDO", "modelo", f"modelo ausente ou inválido: {modelo!r}")
    if problemas:
        return problemas, avisos
    info = next((p for p in cap["provedores"] if p["id"] == provedor), None)
    if info is None:
        if cap.get("entradaLivreGeral"):
            avisos.append(f"{caminho}: provedor e modelo não verificados (catálogo indisponível)")
            if esforco:
                add("ESFORCO_NAO_VERIFICAVEL", "esforco", "sem catálogo não dá para confirmar a variante",
                    "Deixe o esforço em branco ou restaure o catálogo do harness")
            return problemas, avisos
        conhecidos = ", ".join(p["id"] for p in cap["provedores"])
        add("PROVEDOR_NAO_SUPORTADO", "provedor", f"{cap['harness']} não tem o provedor {provedor!r} habilitado",
            f"Disponíveis: {conhecidos}")
        return problemas, avisos
    m = next((x for x in info["modelos"] if x["id"] == modelo), None)
    if m is None:
        if not info["entradaLivre"]:
            add("MODELO_NAO_SUPORTADO", "modelo", f"{provedor} não oferece o modelo {modelo!r} neste {cap['harness']}",
                "Escolha um modelo do catálogo (kg config capacidades)")
            return problemas, avisos
        if info.get("padraoModelo") and not re.match(info["padraoModelo"], modelo):
            add("MODELO_NAO_SUPORTADO", "modelo", f"{modelo!r} não é um apelido nem um id válido de {provedor}",
                f"Use um apelido ({', '.join(x['id'] for x in info['modelos'])}) ou um id no padrão "
                f"{info['padraoModelo']}")
            return problemas, avisos
        avisos.append(f"{caminho}: o modelo {modelo} foi informado à mão; a disponibilidade só se confirma na execução")
    aceitos = m["esforcos"] if m else info["esforcos"]
    if esforco and esforco not in aceitos:
        add("ESFORCO_NAO_SUPORTADO", "esforco", f"{modelo} não aceita o esforço {esforco!r} no {cap['harness']}",
            "Aceitos: " + (", ".join(aceitos) or "nenhum (deixe em branco)"))
    elif not esforco and m and m["esforcos"]:
        add("ESFORCO_AUSENTE", "esforco", f"escolha o esforço de {modelo}", "Aceitos: " + ", ".join(m["esforcos"]))
    return problemas, avisos
