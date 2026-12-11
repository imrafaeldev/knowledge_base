"""Extrator de tabelas em migrations SQL: `CREATE TABLE`, `ALTER TABLE` (inclusive `RENAME TO`) e `DROP TABLE`.

As migrations são lidas na ordem do nome do arquivo, cada uma só até o marcador de "down" (goose, sql-migrate,
dbmate); uma tabela apagada no fim da sequência não é extraída. O schema
vem do nome qualificado (`wallet.saldos`) ou do último `SET search_path` da sequência (`public` = sem schema),
e entra na chave para separar tabelas homônimas de bancos diferentes (`tabela:wallet-saldos`).
"""

import re

from ._contrato import Item, NaoInterpretado, id_seguro
from . import _lexico as lx

NOME = "migracoes-sql"
TIPO_NO = "tabela"
RELACOES = ("persiste-em",)
OPCOES = {"arquivos": "lista"}
ARQUIVOS_PADRAO = ["**/migrations/**/*.sql", "**/migrations/*.sql", "**/migration/*.sql"]

_NOME = r'((?:"[^"]+"|[\w$]+)(?:\s*\.\s*(?:"[^"]+"|[\w$]+))?)'
_COMANDOS = re.compile(
    r"\bSET\s+(?:SESSION\s+)?search_path\s*(?:TO|=)\s*([^;]+)"
    r"|\bCREATE\s+(?:(?:GLOBAL\s+|LOCAL\s+)?(TEMP|TEMPORARY)\s+|UNLOGGED\s+)?TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?" + _NOME +
    r"|\bALTER\s+TABLE\s+(?:IF\s+EXISTS\s+)?(?:ONLY\s+)?" + _NOME +
    r"|\bDROP\s+TABLE\s+(?:IF\s+EXISTS\s+)?((?:" + _NOME[1:-1] + r")(?:\s*,\s*(?:" + _NOME[1:-1] + r"))*)",
    re.I)
_IDENT = re.compile(r"[a-z_][a-z0-9_$]*\Z")
_PARTICAO = re.compile(r"\s*PARTITION\s+OF\b", re.I)
# goose, sql-migrate e dbmate guardam o "down" no mesmo arquivo do "up": o que vem depois do marcador desfaz a migration
_MARCADOR_DOWN = re.compile(r"^[ \t]*--[ \t]*(?:\+goose[ \t]+Down|\+migrate[ \t]+Down|migrate:down)\b", re.I | re.M)


def _inicio_de_comando(m, pos):
    j = pos - 1
    while j >= 0 and m[j] in " \t\r\n":
        j -= 1
    return j < 0 or m[j] == ";"


def _partes(nome):
    partes = [p.strip().strip('"').lower() for p in nome.split(".")]
    return (partes[0], partes[1]) if len(partes) == 2 else (None, partes[0])


def _fim_comando(m, pos):
    fim = m.find(";", pos)
    return len(m) if fim < 0 else fim


def extrair(repo_dir, config):
    estado = {}  # (schema, nome) → {"caminho", "linha", "viva"}
    nao = []
    padroes = config.get("arquivos") or ARQUIVOS_PADRAO
    # o search_path vale para as migrations seguintes (o executor roda a sequência na mesma sessão)
    schema_atual = None
    for rel in lx.arquivos(repo_dir, (".sql",), config["ignorar"], incluir=padroes):
        fonte = lx.ler(repo_dir / rel, lx.mascarar_sql, config.get("_cache"))
        m = fonte.mascara
        down = _MARCADOR_DOWN.search(fonte.texto)
        limite = down.start() if down else len(m)

        def nome_tabela(bruto, pos):
            schema, tabela = _partes(bruto)
            if not _IDENT.match(tabela) or (schema and not _IDENT.match(schema)):
                linha = fonte.linha(pos)
                nao.append(NaoInterpretado(NOME, rel, linha, fonte.trecho(linha), "nome de tabela não literal"))
                return None
            schema = schema or schema_atual
            return (None if schema == "public" else schema, tabela)

        for c in _COMANDOS.finditer(m, 0, limite):
            if c.group(1):
                # só o SET de sessão (início de comando); `SET search_path` de uma função não muda a sequência
                if _inicio_de_comando(m, c.start()):
                    caminhos = [x.strip().strip('"').lower() for x in c.group(1).split(",")]
                    schema_atual = next((x for x in caminhos if x not in ("pg_catalog", "pg_temp", "$user")), None)
                continue
            linha = fonte.linha(c.start())
            if c.group(3):
                if c.group(2):  # tabela temporária
                    continue
                if _PARTICAO.match(m, c.end()):
                    continue  # partição: a tabela-mãe já representa a estrutura
                chave = nome_tabela(c.group(3), c.start())
                if chave and not estado.get(chave, {}).get("viva"):
                    estado[chave] = {"caminho": rel, "linha": linha, "viva": True}
            elif c.group(4):
                chave = nome_tabela(c.group(4), c.start())
                if not chave:
                    continue
                comando = m[c.end():min(_fim_comando(m, c.end()), limite)]
                renomeia = re.search(r"\bRENAME\s+TO\s+(\"?[\w$]+\"?)", comando, re.I)
                if renomeia:
                    estado.pop(chave, None)
                    novo = (chave[0], renomeia.group(1).strip('"').lower())
                    estado[novo] = {"caminho": rel, "linha": linha, "viva": True}
                elif chave not in estado:
                    estado[chave] = {"caminho": rel, "linha": linha, "viva": True}
            elif c.group(5):
                for nome in re.split(r"\s*,\s*", c.group(5).strip()):
                    chave = nome_tabela(nome, c.start())
                    if chave and chave in estado:
                        estado[chave]["viva"] = False
    itens = []
    repo = config.get("_repo") or repo_dir.name
    for (schema, tabela), e in sorted(estado.items(), key=lambda x: (x[0][0] or "", x[0][1])):
        if not e["viva"]:
            continue
        titulo = f"{schema}.{tabela}" if schema else tabela
        itens.append(Item(
            tipo=TIPO_NO, chave=f"tabela:{id_seguro(titulo.replace('.', '-'))}", titulo=titulo,
            resumo=f"Tabela SQL {titulo}, definida nas migrations.", caminho=e["caminho"], linhas=[e["linha"], e["linha"]],
            relacao="persiste-em", descricao=f"{repo} persiste dados na tabela {titulo} (migration {e['caminho']}).",
            extrator=NOME))
    return itens, nao
