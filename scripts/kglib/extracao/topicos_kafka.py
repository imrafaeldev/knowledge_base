"""Extrator de tópicos Kafka em Go: constantes de tópico, produtores e consumidores.

- Constantes: `TopicX = "x.y"` (nome casando `padraoConstante`) declaram o tópico; aliases (`TopicX = pkg.TopicX`) e
  concatenações de constantes (`TopicX + DLQSuffix`) são resolvidos pela tabela de constantes do próprio repositório e
  dos repositórios em `constantesDe` (ex.: a biblioteca comum que define os tópicos).
- Uso: o campo `Topic:`/`Topics:` dentro de um literal cujo tipo lembra produtor (`ProducerConfig`, `Writer`…) ou
  consumidor (`ConsumerConfig`, `ReaderConfig`…), e chamadas `NewWriter`/`NewProducer`/`NewDLQProducer` (publica) e
  `NewReader`/`NewConsumer`/`Subscribe` (consome) com o tópico como argumento.
Só arquivos que importam Kafka (kafka-go, sarama, confluent ou a biblioteca comum, pelo caminho do import) ou que são
de um pacote Kafka entram. Uma chamada conta quando o receptor é o pacote Kafka (ou é local num pacote Kafka) ou quando o
argumento é uma constante de tópico de um pacote Kafka (`outbox.NewPublisher(..., commonskafka.TopicX)`); literais só
com receptor Kafka. Literais compostos (`XConfig{Topic: ...}`) exigem o tipo de um pacote Kafka.
Um tópico vindo de expressão não resolvida vai para `naoInterpretados`.
"""

import re

from ._contrato import Item, NaoInterpretado, id_seguro
from . import _lexico as lx

NOME = "topicos-kafka"
TIPO_NO = "evento"
RELACOES = ("publica", "consome", "relacionado-a")
OPCOES = {"constantesDe": "lista", "padraoConstante": "regex"}
PADRAO_CONSTANTE = r"^Topic|Topic$"

# `Nome = "x"` ou `Nome tipo = "x"` no início da linha (depois de `const`/`var` opcional): ancorado para não
# testar cada posição do arquivo
_CONST = re.compile(r"^[ \t]*(?:(?:const|var)[ \t]+)?([A-Za-z_]\w*)(?:[ \t]+[A-Za-z_][\w.]*)?[ \t]*=[ \t]*\"", re.M)
_ALIAS = re.compile(r"^[ \t]*(?:(?:const|var)[ \t]+)?([A-Za-z_]\w*)[ \t]*=[ \t]*([A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?)[ \t]*$", re.M)
_TERMO = r"(?:\"[^\"\n]*\"|`[^`]*`|[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?)"
_EXPR_SIMPLES = re.compile(_TERMO + r"(?:\s*\+\s*" + _TERMO + r")*\Z")
_LISTA = re.compile(r"\[\]string\s*\{")
_TOPICO = re.compile(r"[A-Za-z0-9._-]+\Z")
_EVENTOS = re.compile(r"[{}]|\bTopics?\s*:\s*|\b(NewWriter|NewReader|NewProducer|NewConsumer|NewDLQProducer|NewPublisher|"
                      r"NewSubscriber|Subscribe)\s*\(")
_PAPEL_TIPO = (("publica", re.compile(r"(?i)producer|writer|publisher")),
               ("consome", re.compile(r"(?i)consumer|reader|subscriber")))
_PAPEL_CHAMADA = {"NewWriter": "publica", "NewProducer": "publica", "NewDLQProducer": "publica", "NewPublisher": "publica",
                  "NewReader": "consome", "NewConsumer": "consome", "NewSubscriber": "consome",
                  "Subscribe": "consome"}
_INDICIOS = ("Topic", "kafka", "Kafka", "sarama")
_EH_KAFKA = re.compile(r"(?i)kafka|sarama")
_IMPORT_UNICO = re.compile(r'^import[ \t]+(?:([\w.]+)[ \t]+)?"([^"]+)"', re.M)
_IMPORT_BLOCO = re.compile(r"^import[ \t]*\((.*?)^\)", re.M | re.S)
_IMPORT_LINHA = re.compile(r'^[ \t]*(?:([\w.]+)[ \t]+)?"([^"]+)"', re.M)
_PACOTE = re.compile(r"^package[ \t]+(\w+)", re.M)


def _nome_pacote(caminho):
    partes = [x for x in caminho.split("/") if not re.fullmatch(r"v\d+", x)]
    nome = partes[-1]
    nome = nome[:-3] if nome.endswith("-go") else nome
    return nome.split("-")[-1].replace(".", "_")


def _contexto_kafka(texto):
    """(apelidos dos pacotes Kafka importados no arquivo, se o próprio arquivo é de um pacote Kafka)."""
    imports = [(a, c) for a, c in _IMPORT_UNICO.findall(texto)]
    for bloco in _IMPORT_BLOCO.findall(texto):
        imports += _IMPORT_LINHA.findall(bloco)
    apelidos = {a or _nome_pacote(c) for a, c in imports if _EH_KAFKA.search(c) and a not in ("_", ".")}
    pacote = _PACOTE.search(texto)
    return apelidos, bool(pacote and _EH_KAFKA.search(pacote.group(1)))


def _constantes(repo_dir, ignorar, cache):
    """(textos, aliases, declaracoes) do repositório: nome → valor, nome → referência, [(nome, valor, rel, linha)]."""
    chave = ("constantes", str(repo_dir), tuple(ignorar))
    if cache is not None and chave in cache:
        return cache[chave]
    textos, aliases, declaracoes = {}, {}, []
    for rel in lx.arquivos(repo_dir, (".go",), ignorar):
        caminho = repo_dir / rel
        bruto = caminho.read_text(encoding="utf-8", errors="replace")
        if "=" not in bruto:
            continue
        fonte = lx.ler(caminho, lx.mascarar_go, cache)
        m = fonte.mascara
        for c in _CONST.finditer(m):
            lit = lx.literal_em(fonte, c.end() - 1)
            if not lit or fonte.mascara[lit[2]:].split("\n", 1)[0].strip() not in ("", ")"):
                continue  # só `Nome = "literal"` sozinho na linha
            nome, valor = c.group(1), lit[0]
            textos.setdefault(nome, set()).add(valor)
            declaracoes.append((nome, valor, rel, fonte.linha(c.start())))
        for a in _ALIAS.finditer(m):
            if a.group(2) not in ("nil", "true", "false", "iota"):
                aliases.setdefault(a.group(1), set()).add(a.group(2).split(".")[-1])
    resultado = (textos, aliases, declaracoes)
    if cache is not None:
        cache[chave] = resultado
    return resultado


class _Resolvedor:
    def __init__(self, tabelas):
        self.tabelas = tabelas  # [(textos, aliases)] em ordem de prioridade (o próprio repositório primeiro)

    def nome(self, nome, profundidade=0):
        if profundidade > 5:
            return None
        for textos, aliases in self.tabelas:
            if nome in textos:
                valores = textos[nome]
                return next(iter(valores)) if len(valores) == 1 else None  # ambíguo: não chuta
            alvo = next(iter(aliases[nome])) if len(aliases.get(nome, ())) == 1 else None
            if alvo and alvo != nome:
                return self.nome(alvo, profundidade + 1)
            # `TopicX = pkg.TopicX`: o mesmo nome vem de outra tabela (a biblioteca comum)
        return None

    def expressao(self, fonte, ini, fim):
        """Valor de um literal, constante (`X`, `pkg.X`) ou concatenação deles; None se não resolve."""
        texto = fonte.mascara[ini:fim]
        partes, pos = [], ini
        for pedaco in texto.split("+"):
            p_ini = pos + len(pedaco) - len(pedaco.lstrip())
            p = pedaco.strip()
            pos += len(pedaco) + 1
            if not p:
                return None
            if p[0] in "\"`":
                lit = lx.literal_em(fonte, p_ini)
                if not lit:
                    return None
                partes.append(lit[0])
            elif re.fullmatch(r"[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?", p):
                valor = self.nome(p.split(".")[-1])
                if valor is None:
                    return None
                partes.append(valor)
            else:
                return None
        return "".join(partes)


def _tipo_antes(m, pos):
    """Tipo de um literal composto cujo `{` está em `pos`, qualificado (ex.: `kafka.ProducerConfig{` → kafka.ProducerConfig)."""
    j = pos - 1
    while j >= 0 and m[j] in " \t":
        j -= 1
    k = j
    while k >= 0 and (m[k].isalnum() or m[k] in "_."):
        k -= 1
    return m[k + 1:j + 1]


def _fim_valor(m, pos):
    prof, i = 0, pos
    while i < len(m):
        c = m[i]
        if c in "([{":
            prof += 1
        elif c in ")]}":
            if prof == 0:
                return i
            prof -= 1
        elif c in ",\n" and prof == 0:
            return i
        i += 1
    return i


def extrair(repo_dir, config):
    cache = config.get("_cache")
    ignorar = config["ignorar"]
    repo = config.get("_repo") or repo_dir.name
    padrao = re.compile(config.get("padraoConstante") or PADRAO_CONSTANTE)
    proprias = _constantes(repo_dir, ignorar, cache)
    tabelas = [proprias[:2]] + [_constantes(d, ignorar, cache)[:2] for d in config.get("_dirsConstantes", [])]
    resolver = _Resolvedor(tabelas)
    itens, nao = [], []

    def item(topico, papel, rel, linha, detalhe):
        titulo = topico
        acao = {"publica": f"{repo} publica no tópico {topico}", "consome": f"{repo} consome o tópico {topico}",
                "relacionado-a": f"{repo} declara o tópico {topico}"}[papel]
        itens.append(Item(
            tipo=TIPO_NO, chave=f"evento:{id_seguro(topico)}", titulo=titulo, resumo=f"Tópico Kafka {topico}.",
            caminho=rel, linhas=[linha, linha], relacao=papel, descricao=f"{acao} ({detalhe}, {rel}).", extrator=NOME))

    for nome, valor, rel, linha in proprias[2]:
        if padrao.search(nome) and _TOPICO.match(valor) and id_seguro(valor):
            item(valor, "relacionado-a", rel, linha, f"constante {nome}")

    for rel in lx.arquivos(repo_dir, (".go",), ignorar):
        caminho = repo_dir / rel
        bruto = caminho.read_text(encoding="utf-8", errors="replace")
        if not any(i in bruto for i in _INDICIOS):
            continue
        fonte = lx.ler(caminho, lx.mascarar_go, cache)
        m = fonte.mascara
        pilha = []
        apelidos, pacote_kafka = _contexto_kafka(fonte.texto)
        if not apelidos and not pacote_kafka:
            continue  # arquivo sem Kafka: `strings.NewReader`, `bus.Subscribe` etc. não são tópicos

        def de_kafka(qualificador):
            """O receptor/pacote é Kafka: um pacote Kafka importado, ou nada (chamada local) dentro de um pacote Kafka."""
            return qualificador in apelidos if qualificador else pacote_kafka

        def usar(ini, fim, papel, origem):
            linha = fonte.linha(lx.pular_espacos(m, ini))
            valor = resolver.expressao(fonte, ini, fim)
            if valor is None or not _TOPICO.match(valor) or not id_seguro(valor):
                nao.append(NaoInterpretado(NOME, rel, linha, fonte.trecho(linha),
                                           f"tópico de {origem} vem de uma expressão não resolvida"))
                return
            item(valor, papel, rel, linha, origem)

        for e in _EVENTOS.finditer(m):
            t = e.group(0)
            if t == "{":
                pilha.append(_tipo_antes(m, e.start()))
            elif t == "}":
                if pilha:
                    pilha.pop()
            elif e.group(1):
                qualificador, metodo = None, False
                if e.start() > 0 and m[e.start() - 1] == ".":
                    segs = lx.cadeia_antes(m, e.start() - 1)
                    metodo = len(segs) != 1 or segs[0].endswith("()")
                    qualificador = None if metodo else segs[0]
                # receptor Kafka (pacote importado ou chamada local num pacote Kafka); senão só vale um argumento que
                # seja constante de tópico de um pacote Kafka (`outbox.NewPublisher(..., commonskafka.TopicX)`)
                receptor_kafka = not metodo and de_kafka(qualificador)
                papel = _PAPEL_CHAMADA[e.group(1)]
                args, _ = lx.argumentos(m, e.end())
                for ini, fim in args:
                    # só argumentos que parecem tópico: literal com nome de tópico ou expressão com constante de tópico
                    texto = m[ini:fim].strip()
                    if not _EXPR_SIMPLES.match(texto):
                        continue  # literal composto, chamada etc.: o campo Topic dentro dele é tratado à parte
                    nomes = re.findall(r"(?<![\w.])(?:[A-Za-z_]\w*\.)?([A-Za-z_]\w*)", texto) if texto[:1] not in "\"`" else []
                    if texto[:1] in "\"`":
                        lit = lx.literal_em(fonte, ini)
                        parece = receptor_kafka and bool(lit) and bool(_TOPICO.match(lit[0]))
                    elif receptor_kafka:
                        parece = any(padrao.search(n) for n in nomes)
                    else:
                        parece = any(q in apelidos and padrao.search(n)
                                     for q, n in re.findall(r"(?<![\w.])([A-Za-z_]\w*)\.([A-Za-z_]\w*)", texto))
                    if parece:
                        usar(ini, fim, papel, f"chamada {e.group(1)}")
            else:
                qualificado = pilha[-1] if pilha else ""
                qualificador, _, tipo = qualificado.rpartition(".")
                papel = next((p for p, rx in _PAPEL_TIPO if rx.search(tipo)), None)
                if not papel or not de_kafka(qualificador):
                    continue
                if t.startswith("Topics"):
                    lista = _LISTA.match(m, e.end())
                    if not lista:
                        continue
                    ini_lista = lista.end()
                    args, _ = lx.argumentos(m, ini_lista)  # `}` fecha como `)`
                    for ini, fim in args:
                        usar(ini, fim, papel, f"campo Topics de {tipo}")
                else:
                    usar(e.end(), _fim_valor(m, e.end()), papel, f"campo Topic de {tipo}")
    return itens, nao
