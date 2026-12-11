"""Codec TOON (Token-Oriented Object Notation) estrito e determinístico, só com a biblioteca padrão.

Subconjunto do TOON 4.4 suportado, e nada além dele (o decodificador recusa o resto com linha e motivo). A saída foi
conferida contra a implementação de referência `@toon-format/toon` 4.4.0 (fixtures em tests/fixtures/toon):

- delimitador vírgula; indentação de 2 espaços; sem tabulação, linha em branco ou espaço no fim da linha;
- objetos (`chave: valor`), arrays de primitivos (`chave[3]: a,b,c`), tabulares planos (`chave[2]{a,b}:`), em lista
  (`- item`) e array vazio (`chave: []`; `chave[0]:` também é lido); sem "key folding", expansão de caminhos,
  delimitadores alternativos nem cabeçalhos tabulares aninhados (`{a{b}}`);
- tipos preservados em ida e volta: texto, inteiro, real (sempre escrito com ponto decimal, ex.: `1.0`), booleano e nulo.

TOON não é YAML: não há âncoras, tipos implícitos além dos acima nem múltiplos documentos. Dado ambíguo (zero à
esquerda sem aspas, aspas soltas, contagem que não confere, chave repetida) é erro, nunca é adivinhado.
"""

from decimal import Decimal
import math
import re

from .canvas_dsl import ErroDSL

VERSAO = "4.4-subconjunto-kg"
LIMITE_BYTES = 2_000_000
PROFUNDIDADE_MAXIMA = 32
ITENS_MAXIMOS = 50_000

_CHAVE_SIMPLES = re.compile(r"^[A-Za-z_][A-Za-z0-9_.]*$")
_NUMERO = re.compile(r"^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?$")
_PARECE_NUMERO = re.compile(r"^-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$")
_ESCAPES = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t"}
_DESESCAPES = {"\\": "\\", '"': '"', "n": "\n", "r": "\r", "t": "\t"}
_RESERVADOS = ("true", "false", "null")


class ErroTOON(ErroDSL):
    """Erro de codificação ou leitura; `caminho` é `linha N` (leitura) ou o caminho do valor (escrita)."""

    def __init__(self, mensagem, caminho="", dica="", codigo="TOON_INVALIDO"):
        super().__init__(codigo, mensagem, caminho, dica)


# ------------------------------------------------------------------ escrita

def _primitivo(v):
    return v is None or isinstance(v, (bool, int, float, str))


def _conferir_texto(v, caminho):
    for c in v:
        if (ord(c) < 32 and c not in "\n\r\t") or 0xD800 <= ord(c) <= 0xDFFF:
            raise ErroTOON(f"caractere de controle ou substituto U+{ord(c):04X} não representável", caminho,
                           "Remova o caractere do texto")


def _precisa_aspas(s):
    return (not s or s != s.strip() or s in _RESERVADOS or bool(_PARECE_NUMERO.match(s.removeprefix("+")))
            or s.startswith(("-", "#")) or any(c in s for c in ':"\\[]{},\n\r\t'))


def _entre_aspas(s):
    return '"' + "".join(_ESCAPES.get(c, c) for c in s) + '"'


def _valor(v, caminho):
    if v is None:
        return "null"
    if v is True:
        return "true"
    if v is False:
        return "false"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, float):
        if not math.isfinite(v):
            raise ErroTOON("número não finito", caminho, "Use um número finito ou null")
        texto = format(Decimal(repr(v)), "f")
        return texto if "." in texto else texto + ".0"
    _conferir_texto(v, caminho)
    return _entre_aspas(v) if _precisa_aspas(v) else v


def _chave(k, caminho):
    if not isinstance(k, str):
        raise ErroTOON(f"chave não textual: {k!r}", caminho)
    _conferir_texto(k, caminho)
    return k if _CHAVE_SIMPLES.match(k) else _entre_aspas(k)


def _tabular(arr):
    if not arr or not all(isinstance(x, dict) and x for x in arr):
        return None
    campos = list(arr[0])
    if all(list(x) == campos and all(_primitivo(v) for v in x.values()) for x in arr):
        return campos
    return None


def _escrever_array(saida, prefixo, arr, nivel, caminho):
    """`prefixo` é o início da linha de cabeçalho (indentação + hífen + chave); os filhos vão em `nivel`."""
    if nivel > PROFUNDIDADE_MAXIMA:
        raise ErroTOON("aninhamento profundo demais", caminho, codigo="TOON_LIMITE")
    n = len(arr)
    em_item = prefixo.endswith("- ")  # array que é, ele mesmo, um item de lista: sem chave e sem forma tabular
    if not n:
        saida.append(f"{prefixo}[0]:" if em_item else f"{prefixo}: []" if prefixo.strip() else "[]")
        return
    if all(_primitivo(x) for x in arr):
        saida.append(f"{prefixo}[{n}]: " + ",".join(_valor(x, f"{caminho}[{i}]") for i, x in enumerate(arr)))
        return
    campos = None if em_item else _tabular(arr)
    ind = "  " * nivel
    if campos:
        saida.append(f"{prefixo}[{n}]{{{','.join(_chave(c, caminho) for c in campos)}}}:")
        for i, linha in enumerate(arr):
            saida.append(ind + ",".join(_valor(linha[c], f"{caminho}[{i}].{c}") for c in campos))
        return
    saida.append(f"{prefixo}[{n}]:")
    for i, item in enumerate(arr):
        c = f"{caminho}[{i}]"
        if _primitivo(item):
            saida.append(f"{ind}- {_valor(item, c)}")
        elif isinstance(item, list):
            _escrever_array(saida, f"{ind}- ", item, nivel + 1, c)
        elif isinstance(item, dict):
            if not item:
                saida.append(f"{ind}-")
                continue
            for j, (k, v) in enumerate(item.items()):
                # primeiro campo na linha do hífen; os demais alinhados com ele (um nível abaixo do hífen)
                inicio = f"{ind}- " if j == 0 else "  " * (nivel + 1)
                _escrever_campo(saida, inicio, k, v, nivel + 1, c)
        else:
            raise ErroTOON(f"tipo não representável: {type(item).__name__}", c)


def _escrever_campo(saida, inicio, k, v, nivel, caminho):
    """Campo `k: v` cujo dono está no nível `nivel` (os filhos dele vão em `nivel + 1`)."""
    if nivel > PROFUNDIDADE_MAXIMA:
        raise ErroTOON("aninhamento profundo demais", caminho, codigo="TOON_LIMITE")
    c = f"{caminho}.{k}" if caminho else str(k)
    chave = _chave(k, c)
    if _primitivo(v):
        saida.append(f"{inicio}{chave}: {_valor(v, c)}")
    elif isinstance(v, list):
        _escrever_array(saida, inicio + chave, v, nivel + 1, c)
    elif isinstance(v, dict):
        saida.append(f"{inicio}{chave}:")
        for kk, vv in v.items():
            _escrever_campo(saida, "  " * (nivel + 1), kk, vv, nivel + 1, c)
    else:
        raise ErroTOON(f"tipo não representável: {type(v).__name__}", c)


def codificar(valor):
    """Serialização canônica (termina em quebra de linha). A ordem das chaves e dos itens é a recebida."""
    saida = []
    if isinstance(valor, dict):
        for k, v in valor.items():
            _escrever_campo(saida, "", k, v, 0, "")
    elif isinstance(valor, list):
        _escrever_array(saida, "", valor, 1, "")
    else:
        saida.append(_valor(valor, ""))
    texto = "\n".join(saida) + "\n" if saida else ""
    if len(texto.encode("utf-8")) > LIMITE_BYTES:
        raise ErroTOON(f"documento com mais de {LIMITE_BYTES} bytes", "", "Divida o conteúdo", "TOON_LIMITE")
    return texto


# ------------------------------------------------------------------ leitura

class _Leitor:
    def __init__(self, texto):
        self.linhas = []  # (nivel, conteudo, numero)
        brutas = texto.split("\n")
        if brutas and brutas[-1] == "":
            brutas.pop()
        for n, linha in enumerate(brutas, 1):
            conteudo = linha.lstrip(" ")
            espacos = len(linha) - len(conteudo)
            if not conteudo:
                self.erro("linha em branco", n, "Remova linhas vazias")
            if conteudo[0] == "\t" or "\r" in linha:
                self.erro("tabulação na indentação ou retorno de carro", n, "Use 2 espaços e quebras de linha LF")
            if conteudo != conteudo.rstrip():
                self.erro("espaço no fim da linha", n)
            if espacos % 2:
                self.erro("indentação que não é múltipla de 2", n)
            self.linhas.append((espacos // 2, conteudo, n))
        self.i = 0
        self.itens = 0

    def erro(self, mensagem, n=None, dica=""):
        if n is None:
            n = self.linhas[min(self.i, len(self.linhas) - 1)][2] if self.linhas else 0
        raise ErroTOON(mensagem, f"linha {n}", dica)

    def contar(self, n, linha):
        self.itens += n
        if self.itens > ITENS_MAXIMOS:
            raise ErroTOON(f"mais de {ITENS_MAXIMOS} itens", f"linha {linha}", "Divida o documento", "TOON_LIMITE")

    def atual(self):
        return self.linhas[self.i] if self.i < len(self.linhas) else None

    # -------------------------------------------------------------- tokens

    def _fim_aspas(self, s, inicio, n):
        """Índice após a aspa de fechamento e o texto decodificado."""
        saida, j = [], inicio + 1
        while j < len(s):
            c = s[j]
            if c == "\\":
                if j + 1 >= len(s) or s[j + 1] not in _DESESCAPES:
                    self.erro("escape desconhecido", n, 'Escapes aceitos: \\\\ \\" \\n \\r \\t')
                saida.append(_DESESCAPES[s[j + 1]])
                j += 2
                continue
            if c == '"':
                return j + 1, "".join(saida)
            if ord(c) < 32:
                self.erro("caractere de controle dentro de texto", n)
            saida.append(c)
            j += 1
        self.erro("aspas sem fechamento", n)

    def primitivo(self, token, n):
        if token.startswith('"'):
            fim, texto = self._fim_aspas(token, 0, n)
            if fim != len(token):
                self.erro("conteúdo depois do texto entre aspas", n)
            return texto
        if not token:
            self.erro("valor vazio sem aspas", n, 'Use "" para texto vazio')
        if token != token.strip():
            self.erro("espaço em volta do valor", n)
        if token == "null":
            return None
        if token in ("true", "false"):
            return token == "true"
        if _NUMERO.match(token):
            if "." in token or "e" in token or "E" in token:
                valor = float(token)
                if not math.isfinite(valor):
                    self.erro("número fora do intervalo", n)
                return valor
            return int(token)
        if _PARECE_NUMERO.match(token):
            self.erro(f"número ambíguo: {token}", n, "Use aspas para texto com zero à esquerda")
        if token.startswith("-") or any(c in token for c in ':"\\[]{}'):
            self.erro(f"texto que exige aspas: {token[:40]}", n, "Coloque o texto entre aspas")
        _conferir_texto(token, f"linha {n}")
        return token

    def separar(self, s, n):
        """Valores separados por vírgula, respeitando aspas."""
        partes, j, inicio = [], 0, 0
        while j < len(s):
            if s[j] == '"' and j == inicio:
                j, _ = self._fim_aspas(s, j, n)
                if j < len(s) and s[j] != ",":
                    self.erro("esperada vírgula depois do texto entre aspas", n)
                continue
            if s[j] == ",":
                partes.append(s[inicio:j])
                inicio = j + 1
            j += 1
        partes.append(s[inicio:])
        return partes

    def chave(self, s, n):
        """(chave, resto) a partir do início de um campo."""
        if s.startswith('"'):
            fim, texto = self._fim_aspas(s, 0, n)
            return texto, s[fim:]
        j = 0
        while j < len(s) and s[j] not in ":[{":
            j += 1
        k = s[:j]
        if not _CHAVE_SIMPLES.match(k):
            self.erro(f"chave inválida: {k[:40]!r}", n, "Chaves fora de [A-Za-z0-9_.] vão entre aspas")
        return k, s[j:]

    # -------------------------------------------------------------- estrutura

    def objeto(self, nivel, destino=None):
        destino = {} if destino is None else destino
        while (linha := self.atual()) and linha[0] == nivel and not linha[1].startswith("- ") and linha[1] != "-":
            self.i += 1
            self.campo(destino, linha[1], nivel, linha[2])
        if (linha := self.atual()) and linha[0] > nivel:
            self.erro("indentação inesperada", linha[2])
        return destino

    def campo(self, destino, conteudo, nivel, n):
        k, resto = self.chave(conteudo, n)
        if k in destino:
            self.erro(f"chave repetida: {k}", n)
        self.contar(1, n)
        if resto.startswith("["):
            destino[k] = self.array(resto, nivel + 1, n)
        elif resto == ": []":
            destino[k] = []
        elif resto == ":":
            if nivel + 1 > PROFUNDIDADE_MAXIMA:
                raise ErroTOON("aninhamento profundo demais", f"linha {n}", codigo="TOON_LIMITE")
            destino[k] = self.objeto(nivel + 1)
        elif resto.startswith(": "):
            destino[k] = self.primitivo(resto[2:], n)
        else:
            self.erro("esperado ':' depois da chave", n)

    def array(self, resto, nivel, n):
        """`resto` começa em `[`; os filhos ficam em `nivel`."""
        if nivel > PROFUNDIDADE_MAXIMA:
            raise ErroTOON("aninhamento profundo demais", f"linha {n}", codigo="TOON_LIMITE")
        m = re.match(r"^\[(0|[1-9][0-9]*)\]", resto)
        if not m:
            self.erro("cabeçalho de array inválido", n, "Use [N] com o número de itens")
        total, resto = int(m.group(1)), resto[m.end():]
        self.contar(total, n)
        campos = None
        if resto.startswith("{"):
            campos, j = [], 1
            while True:
                if j >= len(resto):
                    self.erro("lista de campos sem fechamento", n)
                if resto[j] == '"':
                    j, nome = self._fim_aspas(resto, j, n)
                else:
                    ini = j
                    while j < len(resto) and resto[j] not in ",}":
                        j += 1
                    nome = resto[ini:j]
                    if not _CHAVE_SIMPLES.match(nome):
                        self.erro(f"campo tabular inválido: {nome!r}", n)
                if nome in campos:
                    self.erro(f"campo tabular repetido: {nome}", n)
                campos.append(nome)
                if j >= len(resto) or resto[j] not in ",}":
                    self.erro("lista de campos malformada", n)
                j += 1
                if resto[j - 1] == "}":
                    break
            resto = resto[j:]
        if not resto.startswith(":"):
            self.erro("esperado ':' no cabeçalho do array", n)
        resto = resto[1:]
        if resto:
            if campos or not resto.startswith(" "):
                self.erro("conteúdo inesperado no cabeçalho do array", n)
            valores = [self.primitivo(p, n) for p in self.separar(resto[1:], n)]
            if len(valores) != total:
                self.erro(f"array declara {total} itens e tem {len(valores)}", n)
            return valores
        saida = []
        if total == 0:
            if campos:
                self.erro("array vazio não tem campos", n)
            return saida
        for _ in range(total):
            linha = self.atual()
            if not linha or linha[0] != nivel:
                self.erro(f"array declara {total} itens e tem {len(saida)} (documento truncado?)", linha[2] if linha else n)
            self.i += 1
            conteudo, ln = linha[1], linha[2]
            if campos:
                celulas = self.separar(conteudo, ln)
                if len(celulas) != len(campos):
                    self.erro(f"linha tabular com {len(celulas)} células; esperado {len(campos)}", ln)
                saida.append({c: self.primitivo(v, ln) for c, v in zip(campos, celulas)})
                continue
            if conteudo == "-":
                saida.append({})
            elif conteudo.startswith("- "):
                saida.append(self.item(conteudo[2:], nivel, ln))
            else:
                self.erro("esperado item de lista iniciado por '- '", ln)
        if (linha := self.atual()) and linha[0] >= nivel:
            self.erro(f"itens além dos {total} declarados", linha[2])
        return saida

    def item(self, conteudo, nivel, n):
        if conteudo == "[]":
            return []
        if conteudo.startswith("["):
            if re.match(r"^\[[0-9]+\]\{", conteudo):
                self.erro("cabeçalho tabular sem chave só é válido na raiz", n)
            return self.array(conteudo, nivel + 1, n)
        # objeto: chave seguida de ':' ou '['; senão é primitivo
        if conteudo.startswith('"'):
            fim, _ = self._fim_aspas(conteudo, 0, n)
            e_objeto = conteudo[fim:fim + 1] in (":", "[")
        else:
            e_objeto = bool(re.match(r"^[A-Za-z_][A-Za-z0-9_.]*(:( |$)|\[)", conteudo))
        if not e_objeto:
            return self.primitivo(conteudo, n)
        destino = {}
        self.campo(destino, conteudo, nivel + 1, n)
        return self.objeto(nivel + 1, destino)


def decodificar(texto):
    """Valor de um documento TOON do subconjunto suportado; ErroTOON com a linha quando inválido ou truncado."""
    if not isinstance(texto, str):
        raise ErroTOON("o documento TOON deve ser texto")
    if len(texto.encode("utf-8", "surrogatepass")) > LIMITE_BYTES:
        raise ErroTOON(f"documento com mais de {LIMITE_BYTES} bytes", "", "Divida o conteúdo", "TOON_LIMITE")
    leitor = _Leitor(texto)
    if not leitor.linhas:
        return {}
    nivel, primeira, n = leitor.linhas[0]
    if nivel:
        leitor.erro("o documento começa indentado", n)
    if primeira == "[]":
        leitor.i = 1
        valor = []
    elif primeira.startswith("["):
        leitor.i = 1
        valor = leitor.array(primeira, 1, n)
    elif len(leitor.linhas) == 1 and not re.match(r'^([A-Za-z_][A-Za-z0-9_.]*|"(\\.|[^"\\])*")(:( |$)|\[)', primeira):
        leitor.i = 1
        valor = leitor.primitivo(primeira, n)
    else:
        valor = leitor.objeto(0)
    if leitor.atual():
        leitor.erro("conteúdo depois do fim do documento", leitor.atual()[2])
    return valor
