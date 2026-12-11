"""Extrator de rotas HTTP em Go: net/http (inclusive padrões "MÉTODO /rota" do Go 1.22), chi, gin e echo.

Acompanha prefixos de grupo: `r.Route("/api", func(r chi.Router) { ... })` pelo bloco de chaves e
`v1 := r.Group("/v1")` (gin/echo) pela variável. Quando o prefixo vem de uma expressão, a rota é registrada relativa e
marcada como parcial. Rotas cujo caminho é uma expressão vão para `naoInterpretados`.
"""

import hashlib
import re

from ._contrato import Item, NaoInterpretado, id_seguro
from . import _lexico as lx

NOME = "rotas-go"
TIPO_NO = "endpoint"
RELACOES = ("expoe",)
OPCOES = {"ignorarRotas": "lista"}

_METODOS = {
    "Get": "GET", "Post": "POST", "Put": "PUT", "Delete": "DELETE", "Patch": "PATCH", "Head": "HEAD",
    "Options": "OPTIONS", "Connect": "CONNECT", "Trace": "TRACE",
    "GET": "GET", "POST": "POST", "PUT": "PUT", "DELETE": "DELETE", "PATCH": "PATCH", "HEAD": "HEAD",
    "OPTIONS": "OPTIONS", "CONNECT": "CONNECT", "TRACE": "TRACE", "Any": "ANY",
}
_COM_METODO = ("Method", "MethodFunc", "Add")  # chi Method/MethodFunc, echo Add: (método, rota, handler)
_GENERICOS = ("Handle", "HandleFunc")  # net/http e chi: (rota, handler); gin: (método, rota, handler)
_TODOS = tuple(_METODOS) + _COM_METODO + _GENERICOS

_CHAMADA = re.compile(r"\.(" + "|".join(_TODOS) + r")\s*\(")
_EVENTOS = re.compile(r"[{}]|\.(Route|Group)\s*\(")
_NOVO_ROTEADOR = re.compile(
    r"\b(\w+)\s*:?=\s*&?(?:chi\.NewRouter|chi\.NewMux|gin\.New|gin\.Default|echo\.New|http\.NewServeMux|mux\.NewRouter)\s*\(")
_PARAM_ROTEADOR = re.compile(
    r"\b(\w+)\s+\*?(?:chi\.(?:Router|Mux)|gin\.(?:IRouter|IRoutes|Engine|RouterGroup)|echo\.(?:Echo|Group)|http\.ServeMux)\b")
_GRUPO_VAR = re.compile(r"\b(\w+)\s*:?=\s*([\w.]+)\.Group\s*\(")
_DERIVADO = re.compile(r"\b(\w+)\s*:?=\s*[\w.]+\.(?:With|Route|Group)\s*\(")
_PARAM_ROTA = re.compile(r"\{([A-Za-z_]\w*)(?::[^{}]*(?:\{[^{}]*\}[^{}]*)*)?\}|:([A-Za-z_]\w*)|\*([A-Za-z_]\w*)")
_PADRAO_HTTP = re.compile(r"^(?:([A-Z]+)\s+)?(/\S*)$")
_INDICIOS = (".Get(", ".Post(", ".Put(", ".Delete(", ".Patch(", ".GET(", ".POST(", ".PUT(", ".DELETE(", ".PATCH(",
             ".Handle(", ".HandleFunc(", ".Method(", ".MethodFunc(", ".Any(", ".Add(", ".Head(", ".HEAD(",
             ".Options(", ".OPTIONS(")


def canonica(rota):
    """Forma canônica da rota: parâmetros como `{nome}` (`:nome` do gin/echo, `{nome:regex}` do chi, `*nome`)."""
    return _PARAM_ROTA.sub(lambda m: "{" + (m.group(1) or m.group(2) or m.group(3)) + "}", rota)


def _juntar(prefixo, rota):
    if rota in ("", "/"):
        return prefixo or "/"
    if not prefixo:
        return rota
    return prefixo.rstrip("/") + "/" + rota.lstrip("/")


def _receptor(segs):
    """Nome do roteador que recebe a chamada (ignorando `.With(...)` do chi) ou None se a cadeia não é de roteador."""
    nomes = list(segs)
    while nomes and nomes[-1] == "With()":
        nomes.pop()
    if not nomes or any(s.endswith("()") or not s for s in nomes):
        return None
    return nomes[-1]


def _handler(fonte, args):
    if not args:
        return None
    ini, fim = args[-1]
    texto = " ".join(fonte.texto[ini:fim].split())
    if texto.startswith("func"):
        return "função anônima"
    return texto if len(texto) <= 80 else texto[:79] + "…"


def _texto_arg(fonte, arg):
    return " ".join(fonte.texto[arg[0]:arg[1]].split())


def _literal_puro(fonte, arg):
    """Valor do argumento quando ele é só um literal de texto; None se é uma expressão."""
    lit = lx.literal_em(fonte, arg[0])
    if lit is None:
        return None
    valor, _, fim = lit
    return valor if not fonte.mascara[fim:arg[1]].strip() else None


def _analisar_chamada(fonte, nome, args):
    """Devolve (metodo, rota, args_handler) para uma chamada reconhecida, 'dinamica' se a rota é expressão, ou None."""
    if not args:
        return None
    if nome in _METODOS:
        rota = _literal_puro(fonte, args[0])
        if rota is None:
            return "dinamica"
        if not rota.startswith("/"):
            return None
        return _METODOS[nome], rota, args[1:]
    if nome in _COM_METODO or nome in _GENERICOS:
        primeiro = _literal_puro(fonte, args[0])
        if primeiro is not None and re.fullmatch(r"[A-Z]+", primeiro) and len(args) >= 2:
            rota = _literal_puro(fonte, args[1])
            if rota is None:
                return "dinamica"
            return (primeiro, rota, args[2:]) if rota.startswith("/") else None
        if nome in _COM_METODO:
            return "dinamica" if primeiro is None or len(args) >= 2 else None
        if primeiro is None:
            return "dinamica"
        m = _PADRAO_HTTP.match(primeiro)
        if not m:
            return None
        return (m.group(1) or "ANY"), m.group(2), args[1:]
    return None


def _roteadores(fonte):
    m = fonte.mascara
    nomes = {x.group(1) for x in _NOVO_ROTEADOR.finditer(m)}
    nomes |= {x.group(1) for x in _PARAM_ROTEADOR.finditer(m)}
    nomes |= {x.group(1) for x in _DERIVADO.finditer(m)}
    return nomes


def _rotas_arquivo(fonte, rel, repo, ignorar_rotas):
    m = fonte.mascara
    roteadores = _roteadores(fonte)
    chamadas = []
    for c in _CHAMADA.finditer(m):
        segs = lx.cadeia_antes(m, c.start())
        receptor = _receptor(segs)
        # só roteadores conhecidos: variável criada por um construtor de roteador, `Group`/`Route`/`With`, parâmetro
        # tipado como roteador, ou o `http` (DefaultServeMux) em Handle/HandleFunc — `client.Get("/x")` não é rota
        if receptor == "http":
            if c.group(1) not in _GENERICOS:
                continue
        elif receptor not in roteadores:
            continue
        args, _ = lx.argumentos(m, c.end())
        analise = _analisar_chamada(fonte, c.group(1), args)
        if analise is None:
            continue
        chamadas.append((c.start(), c, receptor, args, analise))

    # prefixos: pilha de blocos `{}` e variáveis de grupo
    eventos = [(e.start(), "evento", e) for e in _EVENTOS.finditer(m)] + [(c[0], "rota", c) for c in chamadas]
    eventos.sort(key=lambda e: (e[0], e[1] != "evento"))
    pilha, pendente, var_prefixo = [("", False)], None, {}
    itens, nao = [], []
    for pos, natureza, dado in eventos:
        if natureza == "evento":
            e = dado
            if e.group(0) == "{":
                pilha.append(pendente or pilha[-1])
                pendente = None
            elif e.group(0) == "}":
                if len(pilha) > 1:
                    pilha.pop()
            else:
                args, _ = lx.argumentos(m, e.end())
                segs = lx.cadeia_antes(m, e.start())
                receptor = _receptor(segs)
                base = var_prefixo.get(receptor, pilha[-1])
                if not args:
                    continue
                lit = _literal_puro(fonte, args[0])
                if lit is None and m[args[0][0]:args[0][1]].strip().startswith("func"):
                    continue  # chi Group(func(r chi.Router) {...}): sem prefixo
                novo = (_juntar(base[0], lit), base[1]) if lit is not None else (base[0], True)
                if e.group(1) == "Route":
                    pendente = novo
                else:
                    # gin/echo: `v1 := r.Group("/v1")` — procura a atribuição que termina nesta chamada
                    linha_ini = fonte.inicios[fonte.linha(e.start()) - 1]
                    atrib = re.search(r"\b(\w+)\s*:?=\s*[\w.]+$", m[linha_ini:e.start()].rstrip())
                    if atrib:
                        var_prefixo[atrib.group(1)] = novo
            continue
        _, c, receptor, args, analise = dado
        linha = fonte.linha(c.start())
        if analise == "dinamica":
            nao.append(NaoInterpretado(NOME, rel, linha, fonte.trecho(linha),
                                       "rota montada a partir de uma expressão, não de um literal"))
            continue
        metodo, rota, args_handler = analise
        prefixo, parcial = var_prefixo.get(receptor, pilha[-1])
        completa = canonica(_juntar(prefixo, rota))
        if any(lx.casa_inteiro(completa, p) for p in ignorar_rotas):
            continue
        lit = lx.literal_em(fonte, _arg_rota(fonte, args))
        linha_fim = fonte.linha(lit[1]) if lit else linha
        slug = id_seguro(completa) or "raiz"
        handler = _handler(fonte, args_handler)
        titulo = f"{metodo} {completa}"
        resumo = f"Rota HTTP {titulo}" + (f", tratada por {handler}" if handler else "") + "."
        if parcial:
            resumo += " Rota parcial: o prefixo do grupo não foi resolvido."
        itens.append(Item(
            tipo=TIPO_NO, chave=f"endpoint:{id_seguro(repo)}-{metodo.lower()}-{slug}", titulo=titulo, resumo=resumo,
            caminho=rel, linhas=[linha, max(linha, linha_fim)], relacao="expoe",
            descricao=f"{repo} expõe a rota {titulo}" + (f" ({handler})" if handler else "") + f" em {rel}.",
            extrator=NOME, extra={"metodo": metodo, "rota": completa, **({"rotaParcial": True} if parcial else {})}))
    return itens, nao


def _desambiguar(itens, nao):
    """Rotas diferentes com o mesmo slug (`/a-b` × `/a/b`, `/u/{id}` × `/u/id`) ganham um sufixo estável do hash da rota
    canônica; se ainda assim colidirem, vão para `naoInterpretados`."""
    por_chave = {}
    for it in itens:
        por_chave.setdefault(it.chave, []).append(it)
    saida = []
    for chave, grupo in por_chave.items():
        rotas = {(it.extra["metodo"], it.extra["rota"]) for it in grupo}
        if len(rotas) == 1:
            saida += grupo
            continue
        for it in grupo:
            sufixo = hashlib.sha256(f"{it.extra['metodo']} {it.extra['rota']}".encode()).hexdigest()[:6]
            it.chave = f"{chave}-{sufixo}"
            saida.append(it)
    final = {}
    for it in saida:
        final.setdefault(it.chave, set()).add((it.extra["metodo"], it.extra["rota"]))
    ambiguas = {k for k, v in final.items() if len(v) > 1}
    for it in saida:
        if it.chave in ambiguas:
            nao.append(NaoInterpretado(NOME, it.caminho, it.linhas[0], it.titulo,
                                       f"id ambíguo mesmo com sufixo de hash: {it.chave}"))
    return [it for it in saida if it.chave not in ambiguas]


def _arg_rota(fonte, args):
    """Posição do argumento que é a rota (o segundo quando o primeiro é o método)."""
    primeiro = _literal_puro(fonte, args[0])
    if primeiro is not None and re.fullmatch(r"[A-Z]+", primeiro) and len(args) >= 2:
        return args[1][0]
    return args[0][0]


def extrair(repo_dir, config):
    itens, nao = [], []
    cache = config.get("_cache")
    ignorar_rotas = config.get("ignorarRotas") or []
    for rel in lx.arquivos(repo_dir, (".go",), config["ignorar"]):
        caminho = repo_dir / rel
        bruto = caminho.read_text(encoding="utf-8", errors="replace")
        if not any(i in bruto for i in _INDICIOS):
            continue
        fonte = lx.ler(caminho, lx.mascarar_go, cache)
        i, n = _rotas_arquivo(fonte, rel, config.get("_repo") or repo_dir.name, ignorar_rotas)
        itens += i
        nao += n
    return _desambiguar(itens, nao), nao
