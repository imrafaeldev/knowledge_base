"""Leitura, serialização determinística e escrita atômica do grafo."""

from contextlib import contextmanager
from contextvars import ContextVar
import copy
import fcntl
import json
import os
from pathlib import Path
import re
import tempfile

from . import ErroKG


def repo_kg():
    """Raiz do repositório que contém o código e `data/<projeto>/` (override: KG_REPO)."""
    env = os.environ.get("KG_REPO")
    if env:
        return Path(env).expanduser().resolve()
    return Path(__file__).resolve().parents[2]


_PROJETO = ContextVar("kg_projeto", default=None)
ARQUIVO_RAIZ = ".raiz"  # data/<projeto>/.raiz: raiz das fontes do projeto nesta máquina (fora do git)


def listar_projetos():
    """Nomes em data/<projeto>/ (diretórios com schema.json ou graph.json)."""
    data = repo_kg() / "data"
    if not data.is_dir():
        return []
    return sorted(p.name for p in data.iterdir() if p.is_dir()
                  and ((p / "schema.json").is_file() or (p / "graph.json").is_file()))


def raizes_registradas():
    """{projeto: raiz} dos projetos com `.raiz` apontando para um diretório existente."""
    saida = {}
    for nome in listar_projetos():
        try:
            texto = (repo_kg() / "data" / nome / ARQUIVO_RAIZ).read_text(encoding="utf-8").strip()
        except OSError:
            continue
        caminho = Path(texto).expanduser()
        if texto and caminho.is_absolute() and caminho.is_dir():
            saida[nome] = caminho.resolve()
    return saida


def registrar_raiz(nome, raiz):
    """Grava a raiz das fontes do projeto (machine-local; `.raiz` não vai para o git)."""
    caminho = Path(raiz).expanduser().resolve()
    if not caminho.is_dir():
        raise ErroKG(f"raiz inexistente: {caminho}")
    if nome not in listar_projetos():
        raise ErroKG(f"projeto inexistente: {nome!r} (existentes: {', '.join(listar_projetos()) or 'nenhum'})")
    (repo_kg() / "data" / nome / ARQUIVO_RAIZ).write_text(str(caminho) + "\n", encoding="utf-8")
    return caminho


SCHEMA_PADRAO = {
    "ciclo": {"historicoMaximo": 10, "intervalosDias": [7, 14, 30, 60, 120, 240], "rebaixamentoPorAlteracao": 2,
              "revisoesParaPromover": 2},
    "dominios": [],
    "proximidadePadrao": 0.5,
    "resumoMaximo": 280,
    "tiposNo": ["servico", "modulo", "arquivo", "conceito", "regra-negocio", "fluxo", "endpoint", "evento", "tabela",
                "decisao", "pesquisa", "runbook"],
    "tiposRelacao": ["depende-de", "chama", "publica", "consome", "persiste-em", "implementa", "aplica-regra",
                     "documentado-em", "parte-de", "expoe", "decidido-por", "substitui", "relacionado-a"],
    "versaoEsquema": 1,
}
NOME_PROJETO_VALIDO = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")


def criar_projeto(nome, raiz=None, dominios=None):
    """Cria data/<nome>/ com schema.json padrão e grafo vazio; com `raiz`, registra a raiz das fontes."""
    if not isinstance(nome, str) or not NOME_PROJETO_VALIDO.match(nome):
        raise ErroKG(f"nome de projeto inválido: {nome!r} (use kebab-case minúsculo, como nas URIs kg://<projeto>/)")
    if nome in listar_projetos():
        raise ErroKG(f"o projeto {nome!r} já existe")
    d = repo_kg() / "data" / nome
    d.mkdir(parents=True, exist_ok=True)
    schema = dict(SCHEMA_PADRAO, dominios=list(dominios or []))
    (d / "schema.json").write_text(json.dumps(schema, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
                                   encoding="utf-8")
    if raiz:
        registrar_raiz(nome, raiz)
    return d


def projeto_do_diretorio(diretorio, raizes=None):
    """Projeto cuja raiz registrada contém o diretório (a mais específica), ou None."""
    try:
        d = Path(diretorio).resolve()
    except OSError:
        return None
    raizes = raizes_registradas() if raizes is None else raizes
    dentro = [(len(r.parts), nome) for nome, r in raizes.items() if d == r or r in d.parents]
    return max(dentro)[1] if dentro else None


def raiz_workspace():
    """Raiz das fontes (para resolver fontes `codigo:`/`doc:`).

    Projeto escolhido por chamada (`projeto(...)`) usa a raiz registrada dele. Senão: KG_RAIZ, a raiz registrada do
    projeto padrão (KG_PROJETO ou o do diretório atual) e, por fim, o diretório atual.
    """
    escolhido = _PROJETO.get()
    env = os.environ.get("KG_RAIZ")
    if escolhido:
        raizes = raizes_registradas()
        if escolhido in raizes:
            return raizes[escolhido]
    if env:
        return Path(env).resolve()
    cwd = Path.cwd().resolve()
    raizes = raizes_registradas()
    padrao = os.environ.get("KG_PROJETO") or projeto_do_diretorio(cwd, raizes)
    return raizes.get(padrao, cwd)


@contextmanager
def projeto(nome):
    """Fixa o projeto só neste contexto (o visualizador e o MCP atendem vários projetos no mesmo processo)."""
    token = _PROJETO.set(nome)
    try:
        yield
    finally:
        _PROJETO.reset(token)


def projeto_fixado():
    """Projeto escolhido no contexto atual (argumento `projeto` do MCP, rota do visualizador), ou None."""
    return _PROJETO.get()


def nome_projeto(raiz=None):
    return (_PROJETO.get() or os.environ.get("KG_PROJETO") or projeto_do_diretorio(raiz or Path.cwd())
            or (raiz or raiz_workspace()).name or "enginex")


def dir_conhecimento(raiz=None):
    return repo_kg() / "data" / nome_projeto(raiz)


def caminho_grafo(raiz=None):
    return dir_conhecimento(raiz) / "graph.json"


def grafo_vazio():
    return {"versaoEsquema": 1, "geradoEm": None, "nos": [], "arestas": []}


def carregar_schema(raiz=None):
    caminho = dir_conhecimento(raiz) / "schema.json"
    try:
        return json.loads(caminho.read_text(encoding="utf-8"))
    except FileNotFoundError:
        existentes = ", ".join(listar_projetos()) or "nenhum"
        raise ErroKG(f"esquema não encontrado: {caminho} (projeto '{caminho.parent.name}'; existentes: {existentes}; "
                     "passe 'projeto' na ferramenta ou use KG_PROJETO; crie com 'kg projetos criar')")
    except json.JSONDecodeError as e:
        raise ErroKG(f"esquema inválido ({caminho}): {e}")


def trocar_chave(raiz, chave, valor):
    """Troca uma chave de topo do schema.json numa escrita atômica com trava própria (spec 'Sinônimos do projeto').

    `valor` None remove a chave. Devolve o valor anterior; quem chama valida antes (a escrita falha sem alterar o
    arquivo). Só sinonimos e metricas usam hoje: o resto do schema não é editado por ferramenta.
    """
    caminho = dir_conhecimento(raiz) / "schema.json"
    with open(dir_conhecimento(raiz) / ".schema.lock", "w") as trava:
        fcntl.flock(trava, fcntl.LOCK_EX)
        try:
            schema = carregar_schema(raiz)
            anterior = schema.get(chave)
            if valor is None:
                schema.pop(chave, None)
            else:
                schema[chave] = valor
            gravar_atomico(caminho, json.dumps(schema, ensure_ascii=False, indent=2) + "\n")
            return anterior
        finally:
            fcntl.flock(trava, fcntl.LOCK_UN)


def trocar_sinonimos(raiz, grupos):
    return trocar_chave(raiz, "sinonimos", grupos)


def carregar(raiz=None):
    caminho = caminho_grafo(raiz)
    if not caminho.exists():
        return grafo_vazio()
    try:
        grafo = json.loads(caminho.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise ErroKG(f"graph.json não é JSON válido: {e}")
    grafo.setdefault("nos", [])
    grafo.setdefault("arestas", [])
    return grafo


def serializar(grafo):
    dados = dict(grafo)
    dados["nos"] = sorted(grafo.get("nos", []), key=lambda n: n["id"])
    dados["arestas"] = sorted(grafo.get("arestas", []), key=lambda a: a["id"])
    return json.dumps(dados, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def _sem_carimbo(grafo):
    dados = dict(grafo)
    dados.pop("geradoEm", None)
    return serializar(dados)


def gravar_atomico(caminho, conteudo, durante=None):
    """Grava via arquivo temporário e troca. `durante()` roda com o temporário já em disco, antes da troca (ex.: o evento
    do diário); pode devolver `desfazer()`, chamado se a troca falhar. Se `durante` falhar, nada é trocado."""
    caminho.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(prefix=".graph-", suffix=".tmp", dir=caminho.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(conteudo)
            f.flush()
            os.fsync(f.fileno())
        desfazer = durante() if durante else None
        try:
            os.replace(tmp, caminho)
        except BaseException:
            if desfazer:
                desfazer()
            raise
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise


@contextmanager
def transacao(raiz=None, agora=None, diario=None):
    """Bloqueia o grafo, recarrega dentro do lock e grava só se houve mudança.

    A mudança gera um evento por item no diário (`kglib.diario`), gravado na mesma trava e antes da troca atômica do
    graph.json. `diario` é o contexto da operação (operacao, por, sessao, tarefa, alvo, resultado, substituicoes); pode
    ser preenchido dentro do bloco `with`. Sem contexto, os eventos saem como `manutencao`."""
    from . import diario as mod_diario

    raiz = raiz or raiz_workspace()
    dir_k = dir_conhecimento(raiz)
    dir_k.mkdir(parents=True, exist_ok=True)
    with open(dir_k / ".graph.lock", "w") as trava:
        fcntl.flock(trava, fcntl.LOCK_EX)
        try:
            grafo = carregar(raiz)
            original = copy.deepcopy(grafo)
            antes = _sem_carimbo(original)
            ctx = diario if diario is not None else {}
            yield grafo
            if _sem_carimbo(grafo) != antes:
                if agora:
                    grafo["geradoEm"] = agora
                from . import ciclo
                eventos = mod_diario.eventos_da_diferenca(original, grafo, ctx, agora or ciclo.agora_iso())
                gravar_atomico(caminho_grafo(raiz), serializar(grafo),
                               durante=lambda: mod_diario.acrescentar(dir_k / "diario", eventos))
        finally:
            fcntl.flock(trava, fcntl.LOCK_UN)
