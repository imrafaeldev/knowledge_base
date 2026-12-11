"""Armazém local da configuração: perfis independentes por harness, override explícito por projeto e revisão otimista.

Nenhum harness herda o perfil de outro. O override por projeto vale só para os papéis que ele define, e a resposta
diz a origem de cada papel.
"""

from contextlib import contextmanager
import copy
import fcntl
import json
import os
from pathlib import Path
import tempfile

from . import PAPEIS, HARNESSES, ErroHarness, capacidades, conferir_harness
from .. import segredos

CAMPOS = ("provedor", "modelo", "esforco")
ESCALONAMENTO_PADRAO = {"habilitado": False, "maxTentativas": 2, "maxPromocoes": 1}
PARALELISMO_PADRAO = 2


def dir_config():
    if os.environ.get("KG_CONFIG_DIR"):
        return Path(os.environ["KG_CONFIG_DIR"]).expanduser().resolve()
    base = os.environ.get("XDG_CONFIG_HOME") or (capacidades.home() / ".config")
    return Path(base) / "kg"


def caminho():
    return dir_config() / "harness.json"


def vazia():
    return {"versao": 1, "revisao": 0, "perfis": {}, "projetos": {}, "escalonamento": dict(ESCALONAMENTO_PADRAO),
            "paralelismo": PARALELISMO_PADRAO}


def ler():
    c = caminho()
    if not c.is_file():
        return vazia()
    try:
        dados = json.loads(c.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise ErroHarness("CONFIG_CORROMPIDA", f"{c} não é JSON válido: {e}", str(c), "Corrija ou remova o arquivo")
    return {**vazia(), **dados}


def gravar_privado(destino, texto):
    """Escrita atômica com permissão 0600 (a configuração é da pessoa, não do repositório)."""
    destino.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(prefix=".kg-", dir=destino.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(texto)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, destino)
    finally:
        if os.path.exists(tmp):
            os.unlink(tmp)


@contextmanager
def trava():
    d = dir_config()
    d.mkdir(parents=True, exist_ok=True)
    with open(d / ".harness.lock", "a") as t:
        fcntl.flock(t, fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(t, fcntl.LOCK_UN)


def _salvar(dados):
    gravar_privado(caminho(), json.dumps(dados, ensure_ascii=False, indent=2, sort_keys=True) + "\n")


def resolver(harness, projeto=None, dados=None):
    """{papel: {provedor, modelo, esforco, origem}} do harness: o override do projeto prevalece papel a papel."""
    conferir_harness(harness)
    dados = dados or ler()
    saida = {}
    for papel, e in ((dados["perfis"].get(harness) or {}).get("papeis") or {}).items():
        saida[papel] = dict(e, origem="global")
    if projeto:
        proprio = (((dados["projetos"].get(projeto) or {}).get("perfis") or {}).get(harness) or {}).get("papeis") or {}
        for papel, e in proprio.items():
            saida[papel] = dict(e, origem=f"projeto:{projeto}")
    return saida


def conferir_papeis(papeis):
    """Forma do que chega: só papéis conhecidos e só os campos do perfil (nada de chaves, tokens ou segredos)."""
    if not isinstance(papeis, dict) or not papeis:
        raise ErroHarness("CONFIG_INVALIDA", "informe ao menos um papel", "papeis",
                          "Papéis: " + ", ".join(PAPEIS))
    limpos = {}
    for papel, e in papeis.items():
        if papel not in PAPEIS:
            raise ErroHarness("CONFIG_INVALIDA", f"papel desconhecido: {str(papel)[:40]!r}", "papeis",
                              "Papéis: " + ", ".join(PAPEIS))
        if e is None:
            limpos[papel] = None
            continue
        if not isinstance(e, dict) or set(e) - set(CAMPOS) - {"origem"}:
            extras = sorted(set(e) - set(CAMPOS) - {"origem"}) if isinstance(e, dict) else []
            raise ErroHarness("CONFIG_CAMPO_PROIBIDO", f"campos não aceitos em {papel}: {', '.join(extras) or '?'}",
                              f"papeis.{papel}", "Só provedor, modelo e esforco; credenciais ficam no harness")
        item = {}
        for k in CAMPOS:
            v = e.get(k, "")
            if v is None:
                v = ""
            if not isinstance(v, str):
                raise ErroHarness("CONFIG_INVALIDA", f"{k} deve ser texto", f"papeis.{papel}.{k}")
            item[k] = v.strip()
        if segredos.varrer(item):
            raise ErroHarness("CONFIG_SEGREDO", f"o papel {papel} contém o que parece um segredo", f"papeis.{papel}",
                              "Nada foi gravado; autentique pelo próprio harness")
        limpos[papel] = item
    return limpos


def validar(harness, papeis, diretorio=None, cap=None):
    """{valido, problemas, avisos} dos papéis informados contra as capacidades do harness."""
    conferir_harness(harness)
    papeis = conferir_papeis(papeis)
    cap = cap or capacidades.descobrir(harness, diretorio)
    problemas, avisos = [], list(cap.get("avisos", []))
    for papel in PAPEIS:
        if papeis.get(papel):
            p, a = capacidades.validar_papel(cap, papeis[papel], f"{harness}.{papel}")
            problemas += p
            avisos += a
    return {"valido": not problemas, "problemas": problemas, "avisos": avisos,
            "faltando": [p for p in PAPEIS if not papeis.get(p)]}


def salvar(harness, papeis, projeto=None, revisao=None, diretorio=None, escalonamento=None, paralelismo=None):
    """Grava os papéis informados (None remove) só se todos forem suportados; não toca nos outros harnesses."""
    conferir_harness(harness)
    limpos = conferir_papeis(papeis) if papeis else {}
    if limpos and any(limpos.values()):
        r = validar(harness, {k: v for k, v in limpos.items() if v}, diretorio)
        if not r["valido"]:
            p = r["problemas"][0]
            raise ErroHarness(p["codigo"], p["mensagem"], p["caminho"], p.get("dica", ""), erros=r["problemas"])
    else:
        r = {"avisos": []}
    with trava():
        dados = ler()
        if revisao is not None and revisao != dados["revisao"]:
            raise ErroHarness("CONFIG_CONFLITANTE", f"a configuração mudou (revisão atual {dados['revisao']})",
                              "revisao", "Recarregue e reaplique a sua mudança",
                              extra={"revisaoAtual": dados["revisao"]})
        antes = copy.deepcopy(dados)
        if limpos:
            raiz = dados if not projeto else dados["projetos"].setdefault(projeto, {"perfis": {}})
            perfil = raiz.setdefault("perfis", {}).setdefault(harness, {"papeis": {}})
            for papel, e in limpos.items():
                if e is None:
                    perfil["papeis"].pop(papel, None)
                else:
                    perfil["papeis"][papel] = e
            if not perfil["papeis"]:
                raiz["perfis"].pop(harness)
            if projeto and not raiz["perfis"]:
                dados["projetos"].pop(projeto)
        if escalonamento is not None:
            e = {**dados["escalonamento"], **escalonamento}
            if set(e) != set(ESCALONAMENTO_PADRAO) or not isinstance(e["habilitado"], bool) or any(
                    not isinstance(e[k], int) or isinstance(e[k], bool) or not 0 <= e[k] <= 5
                    for k in ("maxTentativas", "maxPromocoes")) or e["maxTentativas"] < 1:
                raise ErroHarness("CONFIG_INVALIDA", "escalonamento: habilitado (true/false), maxTentativas 1 a 5, "
                                  "maxPromocoes 0 a 5", "escalonamento")
            dados["escalonamento"] = e
        if paralelismo is not None:
            if not isinstance(paralelismo, int) or isinstance(paralelismo, bool) or not 1 <= paralelismo <= 8:
                raise ErroHarness("CONFIG_INVALIDA", "paralelismo deve ser de 1 a 8", "paralelismo")
            dados["paralelismo"] = paralelismo
        if dados != antes:
            dados["revisao"] += 1
            _salvar(dados)
    return {"harness": harness, "projeto": projeto, "revisao": dados["revisao"], "mudou": dados != antes,
            "papeis": resolver(harness, projeto, dados), "avisos": r["avisos"]}


def mostrar(projeto=None):
    dados = ler()
    return {"arquivo": str(caminho()), "revisao": dados["revisao"], "projeto": projeto,
            "perfis": {h: resolver(h, projeto, dados) for h in HARNESSES},
            "projetosComOverride": sorted(dados["projetos"]), "escalonamento": dados["escalonamento"],
            "paralelismo": dados["paralelismo"]}
