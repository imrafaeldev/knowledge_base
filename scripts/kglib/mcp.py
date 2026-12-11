"""Servidor MCP do kg por stdio (JSON-RPC 2.0, uma mensagem por linha), só com a biblioteca padrão.

As ferramentas chamam `servico`, a mesma camada da CLI, e devolvem o mesmo JSON do `--json`. Nada além de mensagens do
protocolo é escrito no stdout; diagnósticos vão para o stderr.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import threading
import time
import traceback
import urllib.error
import urllib.request

from . import ErroKG, apelidos, armazenamento, autoria, modelo, resposta, servico
from . import mcp_prompts, mcp_recursos
from .normas import mcp as mcp_normas

PROTOCOLOS = ("2025-06-18", "2025-03-26", "2024-11-05")
VERSAO_SERVIDOR = "1.2.0"
SCRIPT = Path(__file__).resolve().parents[1] / "kg.py"

INSTRUCOES = (
    "kg é o grafo de conhecimento deste workspace. Antes de explorar código, use kg_contexto (e kg_buscar/kg_vizinhos para aprofundar); ao terminar, "
    "registre o que aprendeu com kg_adicionar_no e kg_ligar. Para explicar algo visualmente, crie um canvas com "
    "canvas_criar (DSL JSON, nunca HTML) ligado aos nós em 'nos'; corrija erros pelo 'codigo', 'caminho' e 'dica'. "
    "Atualize com canvas_atualizar enviando a revisão atual. canvas_abrir devolve a URL local do canvas. "
    "Há vários projetos (kg_projetos lista): sem 'projeto', vale o do diretório da sessão; passe 'projeto' em "
    "qualquer ferramenta para ler ou gravar em outro."
)

S = {"type": "string"}
I = {"type": "integer"}
B = {"type": "boolean"}
LS = {"type": "array", "items": {"type": "string"}}
POR = {"por": {"type": "string", "description": "quem escreve (padrão: $KG_AGENTE do servidor; sem os dois, AUTORIA_AUSENTE)"},
       "nota": {"type": "string", "description": "nota curta registrada no histórico"}}
CONF = {"segredo_confirmado": {"type": "boolean", "description":
        "só com sim explícito do cliente a ESTE segredo e destino, após avisar que pode ficar em histórico/diffs/backups; nunca por padrão"}}
DISTINTO = {"type": "array", "items": {"type": "string"}, "description":
            "ids de nós parecidos que são outro fato (exige 'nota' com a diferença); gravado nos dois nós"}
FONTES = {"type": "array", "items": {"anyOf": [{"type": "string"}, {"type": "object"}]},
          "description": "codigo:<repo>:<caminho>[:N-M] | doc:<caminho|url>[:N-M] | pesquisa:<url|ref> | conversa:<ref>"}
ECONOMICO = {
    "campos": {**LS, "description": "leitura econômica: só esses campos de topo, mais o id (inexistentes viram camposIgnorados)"},
    "formato": {"type": "string", "enum": ["completo", "compacto"],
                "description": "compacto omite ciclo.historico, impressoes e historico; ciclo vira {status, nivel, validadoEm}"},
    "max_caracteres": {"type": "integer",
                       "description": "corta detalhes e textos de blocos acima de N (com truncados/tamanhoOriginal)"},
}
CONDICIONAL = {"se_diferente_de":
               {"type": "string", "description": "etag já lido: se nada mudou, devolve só {inalterado: true, etag[, revisao]}"}}
PAGINA = {"cursor": {"type": "string", "description": "proximoCursor da página anterior, para continuar na mesma ordem"},
          "limite": {"type": "integer", "description": "tamanho da página (a resposta devolve proximoCursor quando há mais)"}}
SECAO = {"secao": {"anyOf": [{"type": "string"}, LS],
                   "description": "só essas seções, na ordem do documento; inexistente lista as seções do canvas"}}


def obj(props, obrig=()):
    return {"type": "object", "properties": props, "required": list(obrig), "additionalProperties": False}


def _schema():
    raiz = armazenamento.raiz_workspace()
    schema = armazenamento.carregar_schema(raiz)
    modelo.validar_schema(schema)
    return raiz, schema


def _com_por(p):
    """Escritas: autor do argumento ou de KG_AGENTE; sessão sempre a deste processo (não vem do cliente)."""
    p = dict(p)
    p["por"] = autoria.autor(p.get("por"))
    p["sessao"] = autoria.sessao_atual()
    return p


def _mostrar(p):
    """kg_mostrar: sempre com `etag`; aceita campos/formato/se_diferente_de/max_caracteres (spec 'respostas enxutas')."""
    raiz, _ = _schema()
    p = dict(p, sessao=autoria.sessao_atual())
    return _com_lacunas(resposta.aplicar_item(servico.mostrar(raiz, p)[2], resposta.opcoes_de(p)))


# lacunas de busca desta sessão (o processo MCP é a sessão): termos que a busca não achou, com prazo (spec 'Apelidos')
_LACUNAS = []
LACUNAS_MAX = 50
LACUNAS_EXPIRA = 30 * 60


def _registrar_lacunas(termos):
    """Guarda os termos ausentes de uma busca; no máximo 50 consultas, expiradas saem na próxima."""
    agora = time.time()
    vivas = [(t, em) for t, em in _LACUNAS if agora - em < LACUNAS_EXPIRA]
    _LACUNAS[:] = (vivas + [(t, agora) for t in termos])[-LACUNAS_MAX:]


def _sugestoes_lacunas(existentes=()):
    """Apelidos sugeridos pelas lacunas: o termo que faltou na busca desta sessão, com o motivo."""
    agora = time.time()
    ja = {apelidos._norm(x) for x in existentes if x}
    saida, vistos = [], set()
    for t, em in _LACUNAS:
        chave = apelidos._norm(t)
        if agora - em < LACUNAS_EXPIRA and chave and chave not in ja and chave not in vistos:
            saida.append({"apelido": t, "motivo": "termo ausente na busca desta sessão"})
            vistos.add(chave)
    return saida


def _com_lacunas(item):
    """Soma às sugestões do servico as lacunas da sessão (só na resposta, nunca gravado)."""
    sug = _sugestoes_lacunas(existentes=[item.get("titulo"), *(item.get("apelidos") or [])])
    if not sug:
        return item
    return dict(item, apelidosSugeridos=[*(item.get("apelidosSugeridos") or []), *sug])


def _adicionar(p):
    raiz, schema = _schema()
    return _com_lacunas(servico.adicionar_no(raiz, schema, _com_por(p)))


def _atualizar_no(p):
    raiz, schema = _schema()
    no, _mudou = servico.atualizar_no(raiz, schema, _com_por(p))
    return _com_lacunas(no)


def _canvas_obter(p):
    """canvas_obter: `etag`, `secao` (no servico), `se_diferente_de`, `campos`, `formato`, `max_caracteres`."""
    raiz, _ = _schema()
    return resposta.aplicar_item(servico.canvas_obter(raiz, dict(p, sessao=autoria.sessao_atual())),
                                 resposta.opcoes_de(p))


def _ler_paginado(fn, com_canvas=False, envelope=False, buscar_ate_fim=False, tirar_limite=False):
    """Listas (kg_buscar/kg_pendentes/canvas_listar/kg_vizinhos): `campos`/`formato` por item e páginas por `cursor`.

    Sem limite e sem cursor, a listagem sai inteira como sempre saiu. `buscar_ate_fim` (kg_buscar) busca até o fim da
    página pedida, porque a consulta corta no próprio limite; `tirar_limite` (kg_pendentes) busca tudo e corta aqui.
    """
    def chamar(p):
        raiz, _ = _schema()
        opcoes = resposta.opcoes_de(p)
        p = {k: v for k, v in p.items() if k not in opcoes}
        p["sessao"] = autoria.sessao_atual()
        if fn is servico.buscar:
            p["reforco_uso"] = True
        limite = p.get("limite")
        posicao, _ = (resposta.posicao_do_cursor(opcoes["cursor"], resposta.assinatura(raiz, com_canvas))
                      if opcoes.get("cursor") else (0, {}))
        if buscar_ate_fim:
            p["limite"] = posicao + (limite or 20)
        if tirar_limite:
            p["limite"] = None
        assinatura = resposta.assinatura(raiz, com_canvas)
        dados = fn(raiz, p)
        if envelope:
            if dados.get("termosAusentes"):
                _registrar_lacunas(dados["termosAusentes"])
            pagina, extras = resposta.paginar(dados["resultados"], posicao, limite, opcoes.get("cursor"), assinatura,
                                              total=dados.get("total"))
            return dict(dados, resultados=resposta.aplicar_itens(pagina, opcoes), **extras)
        pagina, extras = resposta.paginar(dados, posicao, limite, opcoes.get("cursor"), assinatura)
        pagina = resposta.aplicar_itens(pagina, opcoes)
        return dict(itens=pagina, **extras) if extras else pagina
    return chamar


def _ligar(p):
    raiz, schema = _schema()
    aresta, _mudou = servico.ligar(raiz, schema, _com_por(p))
    return aresta


def _retipar(p):
    raiz, schema = _schema()
    return servico.retipar(raiz, schema, _com_por(p))


def _ler(fn, schema=False, escrita=False):
    def chamar(p):
        raiz, sch = _schema()
        p = _com_por(p) if escrita else dict(p)
        return fn(raiz, sch, p) if schema else fn(raiz, p)
    return chamar


def _util(p):
    raiz, _ = _schema()
    return servico.util(raiz, _com_por(p))


def garantir_visualizador(porta, raiz, rota_indice="canvas/indice.json", cid=None):
    """(URL base, pid iniciado ou None) de um visualizador local que conhece `cid`; inicia um em 127.0.0.1."""
    base = f"http://127.0.0.1:{porta}/"

    def sondar():
        try:
            with urllib.request.urlopen(base + rota_indice, timeout=1.5) as r:
                dados = json.loads(r.read().decode("utf-8"))
                return "kg" if isinstance(dados, list) else "outro", dados
        except urllib.error.HTTPError:
            return "outro", None
        except (urllib.error.URLError, OSError, ValueError):
            return "nada", None

    estado, indice = sondar()
    iniciado = None
    if estado == "nada":
        proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--host", "127.0.0.1", "--porta", str(porta)],
                                cwd=str(raiz), env=dict(os.environ), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, start_new_session=True)
        iniciado = proc.pid
        for _ in range(50):
            time.sleep(0.1)
            estado, indice = sondar()
            if estado != "nada":
                break
    if estado != "kg":
        raise ErroKG(f"a porta {porta} não tem um visualizador do kg respondendo; escolha outra com 'porta'")
    if cid and not any(r.get("id") == cid for r in indice or []):
        raise ErroKG(f"o visualizador na porta {porta} não conhece {cid!r} (outro projeto?); use outra 'porta'")
    return base, iniciado


def canvas_abrir(p):
    porta = int(p.get("porta") or 8765)
    raiz, _ = _schema()
    cid = p.get("id")
    projeto = armazenamento.nome_projeto(raiz)
    # rota por projeto (/<projeto>/...): vale com ou sem KG_PROJETO no visualizador e para qualquer projeto
    base, iniciado = garantir_visualizador(porta, raiz, rota_indice=f"{projeto}/canvas/indice.json", cid=cid)
    base += f"{projeto}/"
    # leitura única: `foco` liga uma seção por vez; o legado `perfil` é convertido (guiado → foco)
    foco = p.get("foco") if p.get("foco") is not None else p.get("perfil") == "guiado"
    hash_ = "&".join(f"{k}={v}" for k, v in (("c", cid), ("secao", p.get("secao")), ("foco", "1" if foco else None)) if v)
    # o canvas abre encaixado ao lado do grafo (espaço único); sem id, o espaço mostra a lista de canvases na barra lateral
    return {"url": base + "index.html" + ("#" + hash_ if hash_ else ""), "servidorIniciado": bool(iniciado),
            "pid": iniciado, "porta": porta}


FERRAMENTAS = [
    ("kg_buscar", "Busca unificada em nós e canvases, por relevância (sem acento; tolera plural, prefixo e erro de digitação). "
     "Devolve {resultados, termosAusentes, parcial, total}; cada resultado tem natureza (no|canvas), trecho e link, e canvases "
     "trazem as seções que casaram. Use antes de explorar código; natureza=['no'] restringe a nós. `modo: auto` acrescenta a "
     "camada semântica (associações do corpus + embeddings de KG_EMBEDDINGS_CMD/URL) quando a léxica é parcial — cada resultado "
     "traz `motivo` (lexico|semantico|ambos), `similaridade` e `termosAssociados`. Leitura econômica: `campos` "
     "(só os pedidos, por item), `formato: compacto`, `max_caracteres` e páginas por `cursor`/`proximoCursor` quando há mais "
     "que o `limite`.",
     obj({"consulta": S, "limite": I, "modo": {"type": "string", "enum": ["lexico", "hibrido", "auto"],
          "description": "lexico (padrão, resultados atuais), hibrido (funde o semântico) ou auto (semântico só quando a léxica é parcial)"},
          "natureza": LS, "tipo": LS, "tag": LS, "tarefa": S, "repo": LS, "status": LS, "dominio": LS,
          "por": {**LS, "description": "só itens escritos (criados, atualizados ou revalidados) por estes agentes"},
          "incluir_obsoletos": B, **ECONOMICO, **PAGINA}),
     _ler_paginado(servico.buscar, envelope=True, buscar_ate_fim=True)),
    ("kg_contexto", "Briefing para começar uma tarefa, numa chamada só: nós relevantes (forma compacta), relações com descrição, "
     "seções de canvas, 'atencao' (vencidos/suspeitos: confirme na fonte), 'lacunas' (termos e arquivos sem conhecimento) e "
     "'omitidos' (ids para kg_mostrar), dentro de 'orcamento' tokens (padrão 3000). Informe ao menos um de consulta, arquivos, tarefa. "
     "Use como primeiro passo, no lugar de kg_buscar + kg_vizinhos + kg_mostrar.",
     obj({"consulta": S, "arquivos": {**LS, "description": "arquivos que vai tocar: 'repo/caminho' ou relativo ao workspace"},
          "tarefa": S, "orcamento": {"type": "integer", "description": "tokens estimados (caracteres/4): 500 a 20000, padrão 3000"}}),
     _ler(servico.contexto)),
    ("kg_sobre_arquivo", "Consulta nós, arestas e canvases que citam um arquivo ou diretório, com estado atual das fontes. "
     "Informe caminho como 'repo/caminho' ou relativo ao workspace e opcionalmente linhas como '40-80'; leitura pura.",
     obj({"caminho": S, "linhas": S}, ["caminho"]), _ler(servico.consultar_sobre_arquivo)),
    ("kg_mostrar", "Mostra um nó ou aresta completo, com relações e canvases que o citam. Nó sem domínio traz "
     "'dominioSugerido' (até dois candidatos com confiança e motivo; não grava nada); 'possiveisDuplicatas' lista quase "
     "gêmeos do nó (funda com kg_fundir ou declare outro fato com distinto_de); 'fundidoEm' indica o nó que o substituiu. "
     "Toda resposta traz `etag` do conteúdo gravado: guarde-o e, antes de reler, passe em `se_diferente_de` (devolve só "
     "{inalterado: true, etag} quando nada mudou). Leitura econômica: `campos` (só os pedidos), `formato: compacto` e "
     "`max_caracteres`.",
     obj({"id": S, **ECONOMICO, **CONDICIONAL}, ["id"]), _mostrar),
    ("kg_vizinhos", "Vizinhança de um nó até 3 saltos, com tipo, descrição e proximidade das arestas "
     "('tipoSugerido' marca relacionado-a com tipo melhor). Leitura econômica: `campos`, `formato: compacto` e páginas "
     "por `limite`/`cursor` (proximoCursor quando há mais).",
     obj({"id": S, "profundidade": I, "relacao": LS, "proximidade_min": {"type": "number"}, "incluir_obsoletos": B,
          **ECONOMICO, **PAGINA}, ["id"]),
     _ler_paginado(servico.vizinhos)),
    ("kg_pendentes", "Fila de revisão priorizada (suspeitos, depois mais atrasados). Leitura econômica: `campos`, "
     "`formato: compacto` e páginas por `limite`/`cursor`.",
     obj({"janela_dias": I, "tipo": LS, "tag": LS, "tarefa": S, "repo": LS, "dominio": LS, "limite": I,
          "por": {**LS, "description": "só itens escritos por estes agentes"}, **ECONOMICO, **PAGINA}),
     _ler_paginado(servico.pendentes, tirar_limite=True)),
     ("kg_saude", "Relatório de saúde do grafo: autoria, itens mais usados, sem leitura há 90 dias, candidatos à obsolescência e lacunas frequentes.",
      obj({}), _ler(servico.saude)),
     ("kg_util", "Registra uma avaliação local de utilidade. `enganoso` não altera o item e orienta conferir a fonte e revalidar.",
      obj({"id": S, "avaliacao": {"type": "string", "enum": ["util", "inutil", "enganoso"]},
           "motivo": {"type": "string", "maxLength": 280}, **POR}, ["id", "avaliacao", "motivo"]), _util),
    ("kg_manutencao", "Manutenção mecânica do grafo (não exige autor). Sem argumentos: completa a autoria, persiste vencidos, "
     "verifica fontes e valida. Com inferir_dominios=true: só aplica a inferência de domínio aos nós sem domínio e devolve "
     "{classificados: [{id, dominio, confianca, motivo}], semClassificacao: [{id, candidatos}]}. duplicatas=true acrescenta "
     "'duplicatas': os pares prováveis de nós duplicados, do mais similar. sinonimos=true propõe grupos minerados dos "
     "apelidos (leitura, nada é gravado nem aplicado). inferir_fases=true infere a fase das Changes pela menção "
     "'(F<n> <nome>)' na motivação, sem adivinhar nem sobrescrever: simulação, salvo aplicar=true; devolve "
     "{simulado, inferidas, mantidas, semFase}.",
     obj({"inferir_dominios": B, "duplicatas": B, "sinonimos": B, "inferir_fases": B, "aplicar": B,
          "limiar": {"type": "number", "description": "similaridade mínima dos pares (padrão 0.75)"}, "por": POR["por"]}),
     _ler(servico.manutencao, schema=True, escrita=True)),
    ("kg_sinonimos", "Sinônimos do projeto, mantidos por agentes: grupos de 2 a 12 termos (uma palavra cada, nenhum termo "
     "em dois grupos) que a busca expande (buscar 'carteira' acha 'wallet') e as sugestões de apelidos usam. acao=listar "
     "devolve os grupos; adicionar/remove gravam atomicamente no schema.json dos dados e falham sem alterar o arquivo "
     "quando inválido (termo já usado indica o grupo existente).",
     obj({"acao": {"type": "string", "enum": ["listar", "adicionar", "remover"]},
          "grupo": {**LS, "description": "termos do grupo: adicionar exige 2 a 12; remover acha o grupo que contém o termo"}},
         ["acao"]), _ler(servico.sinonimos, schema=True)),
    ("kg_metricas", "Catálogo de métricas (spec medicoes), mantido por agentes no schema.json dos dados: {id kebab-case, "
     "nome, unidade, sentido: menor-melhor|maior-melhor}. Toda medição usa uma métrica do catálogo e a mesma unidade. "
     "acao=listar devolve o catálogo; adicionar grava atomicamente e falha sem alterar o arquivo quando inválido.",
     obj({"acao": {"type": "string", "enum": ["listar", "adicionar"]}, "id": S, "nome": S, "unidade": S,
          "sentido": {"type": "string", "enum": ["menor-melhor", "maior-melhor"]}}, ["acao"]),
     _ler(servico.metricas, schema=True)),
    ("kg_medir", "Registra uma medição num nó (spec medicoes): número medido com métrica do catálogo, alvo (nó medido; "
     "padrão: o próprio nó), data 'em', ambiente e fonte (mesma notação das fontes de nós), podendo 'condicoes' "
     "(pares texto) e 'nota'. Idempotente pela chave (métrica, alvo, em, ambiente, condições): reenviar corrige o "
     "valor. Não revalida o nó; passa pela checagem de segredos. Use ao medir durações, contagens e taxas.",
     obj({"no": S, "metrica": S, "valor": {"type": "number"}, "em": S, "ambiente": S, "alvo": S,
          "condicoes": {"type": "object", "additionalProperties": {"type": "string"}}, "unidade": S, "nota": S,
          "fonte": {**FONTES, "description": "fonte da medição (mesma notação das fontes de nós): conversa:<ref> para benchmarks do agente"},
          **POR, **CONF}, ["no", "metrica", "valor", "em", "ambiente", "fonte"]),
     _ler(servico.medir, schema=True, escrita=True)),
    ("kg_medicoes", "Consulta séries de medições de todo o grafo (spec medicoes): por métrica (obrigatória), com filtros "
     "de alvos, tarefa, ambiente, condições e período (desde/ate, datas ISO). Cada série traz os pontos ordenados por "
     "data (com o nó portador e a fonte), o último valor, a variação absoluta e percentual desde a medição anterior e o "
     "melhor valor segundo o sentido da métrica. Medições de nós obsoletos ficam de fora, salvo incluir_obsoletos.",
     obj({"metrica": S, "alvos": LS, "tarefa": S, "ambiente": LS,
          "condicoes": {"type": "object", "additionalProperties": {"type": "string"}},
          "desde": S, "ate": S, "incluir_obsoletos": B}, ["metrica"]),
     _ler(servico.consultar_medicoes, schema=True)),
    ("kg_sessao", "Auditoria de uma sessão: nós, arestas e canvases que ela criou, atualizou ou revalidou, com operação e "
     "instante. Sem 'id', usa a sessão deste servidor.", obj({"id": S}), _ler(servico.sessao)),
    ("kg_mudancas", "O que mudou no kg num período, pelo diário de escritas: {periodo, eventos, resumo} com contagens por operação, "
     "tipo de nó e domínio e a lista de itens tocados (marcados 'removido' quando não existem mais). Use ao começar uma "
     "sessão, com 'desde' = a data da sua última. Padrão: últimos 7 dias.",
     obj({"desde": {"type": "string", "description": "duração (24h, 7d, 2w) ou data ISO"}, "ate": S, "dominio": LS, "tarefa": LS,
          "por": LS, "natureza": {"type": "array", "items": {"type": "string", "enum": ["no", "aresta", "canvas"]}},
          "operacao": LS}), _ler(servico.mudancas)),
    ("kg_adicionar_no", "Cria um nó (fato verificável e atômico, com fonte). Ligue-o depois com kg_ligar. "
     "Use 'apelidos' para sinônimos, siglas e o nome em outro idioma (entram na busca com peso de título). "
     "Sem 'dominio', o kg infere um (repositório das fontes, vizinhos, tarefa e texto) e grava dominioOrigem 'inferido'; "
     "a resposta traz 'dominioInferido' (com o motivo) ou, se os sinais empatam, 'dominioSugerido'. "
     "'sem_dominio' é a escolha explícita de não ter domínio (nunca inferido). "
     "Quase duplicata de um nó existente falha com NO_PROVAVEL_DUPLICADO (candidatos no erro): atualize o existente; "
     "se for outro fato, repita com distinto_de e nota. Semelhança moderada cria o nó com aviso e 'possiveisDuplicatas'.",
     obj({"tipo": S, "id": S, "titulo": S, "resumo": S, "detalhes": S, "dominio": S, "sem_dominio": B, "tags": LS, "apelidos": LS, "tarefa": S,
          "fontes": FONTES, "distinto_de": DISTINTO, **POR, **CONF},
         ["tipo", "titulo", "resumo", "fontes"]), _adicionar),
    ("kg_atualizar_no", "Atualiza um nó (conta como revalidação 'alterado'; só domínio, apelidos ou distinto_de não revalidam). "
     "'dominio' grava dominioOrigem 'declarado'; 'sem_dominio' grava a escolha explícita (dominioOrigem 'nenhum').",
     obj({"id": S, "titulo": S, "resumo": S, "detalhes": S, "dominio": S, "sem_dominio": B, "tags": LS, "tarefa": S, "remover_tags": LS,
          "apelidos": LS, "remover_apelidos": LS, "distinto_de": DISTINTO,
          "fontes": FONTES, "remover_fontes": FONTES, **POR, **CONF}, ["id"]), _atualizar_no),
    ("kg_fundir", "Funde um nó duplicado ('absorver') em outro ('manter') numa única escrita: arestas redirecionadas "
     "(mescladas com as equivalentes), fontes, tags e apelidos mesclados (o título absorvido vira apelido), absorvido "
     "obsoleto com 'fundidoEm' e aresta 'substitui'. Conta como revalidação 'alterado' do mantido.",
     obj({"manter": S, "absorver": S, **POR}, ["manter", "absorver"]), _ler(servico.fundir, schema=True, escrita=True)),
    ("kg_nada_a_registrar", "Declara o fim de uma sessão que não deixou conhecimento novo (o grafo não muda) e "
     "satisfaz a cobrança da parada. Use quando a sessão mexeu em código mas nada do que fez vale registro; o "
     "motivo (obrigatório, até 280 caracteres) diz por quê. `host` e `sessao` vêm do lembrete da cobrança, quando "
     "houver.",
     obj({"motivo": {**S, "description": "por que não há nada a registrar (obrigatório, até 280 caracteres)"},
          "host": {**S, "description": "host da sessão (claude, codex, opencode)"},
          "sessao": {**S, "description": "id da sessão no host"}}),
     _ler(servico.nada_a_registrar)),
    ("kg_registrar", "Lote atômico de escritas, tudo ou nada: valida todas as 'operacoes' (até 100) e grava numa só "
     "escrita, ou devolve TODOS os erros de uma vez, cada um com o caminho (ex.: operacoes[3].fontes[0]), código e "
     "dica. Ops: criar_no (aceita 'ref' '$nome' e 'ilhado_permitido'), atualizar_no, ligar, revalidar; ids de origem, "
     "destino e id aceitam refs do próprio lote. 'tarefa' e 'por' valem para todas as ops que não os declaram. "
     "segredo_confirmado conta só na operação que o declarar. Resposta compacta: criados, refs, alterados, "
     "revalidados e avisos. Use ao final da tarefa, no lugar de kg_adicionar_no + kg_ligar um a um; simular=true "
     "valida sem gravar.",
     obj({"operacoes": {"type": "array", "description": "lista de {op: criar_no|atualizar_no|ligar|revalidar, ...}"},
          "tarefa": S, "simular": B, "segredo_confirmado": {**B, "description": "só vale para as operações que também o declararem"},
          **POR, **CONF}, ["operacoes"]), _ler(servico.registrar, schema=True, escrita=True)),
    ("kg_ligar", "Cria ou atualiza uma aresta descrita (por que e como os nós se relacionam). Prefira um tipo específico: "
     "a resposta traz 'sugestoesTipo' (tipo, confianca, motivo) e um 'aviso' se 'relacionado-a' tem candidato forte; "
     "o tipo pedido é sempre o gravado.",
     obj({"origem": S, "tipo": S, "destino": S, "descricao": S, "proximidade": {"type": "number"}, "fontes": FONTES, **POR, **CONF},
         ["origem", "tipo", "destino", "descricao"]), _ligar),
    ("kg_retipar", "Troca o tipo de uma aresta (id <origem>|<tipo>|<destino>) preservando descrição, fontes, proximidade e "
     "histórico; acrescenta ao histórico uma entrada 'alterado' (não revalida). Use para aceitar 'tipoSugerido' quando a descrição confirma.",
     obj({"id": S, "tipo": S, **POR}, ["id", "tipo"]), _retipar),
    ("kg_revalidar", "Registra uma revalidação (inalterado, alterado ou invalido). Nó alterado/invalido torna suspeitos as "
     "arestas e os dependentes ('suspeitasPropagadas'); inalterado retira as suspeitas causadas por ele ('suspeitasRetiradas').",
     obj({"id": S, "resultado": {"type": "string", "enum": ["inalterado", "alterado", "invalido"]}, **POR}, ["id", "resultado"]),
     _ler(servico.revalidar, schema=True, escrita=True)),
    ("kg_extrair", "Extrai do código endpoints (rotas HTTP Go), tabelas (migrations SQL) e eventos (tópicos Kafka) dos "
     "repositórios em 'extracao' do schema e os mantém no grafo ligados ao serviço dono (tag 'extraido'; idempotente; "
     "nunca reescreve nós de agentes). Rode ao começar a trabalhar num repositório; simular=true só devolve o relatório.",
     obj({"repo": LS, "simular": B, **POR}), _ler(servico.extrair, schema=True, escrita=True)),
    ("kg_tarefa_dossie", "Dossiê de uma tarefa (tag tarefa-<id>), só leitura: nós por tipo com 'referenciadoDeFora' e "
     "'candidato' (pesquisa/conceito sem aresta específica para fora), os já absorvidos, os canvases da tarefa e as fontes "
     "reunidas. Leia antes de escrever a síntese e chamar kg_tarefa_encerrar.",
     obj({"tarefa": S}, ["tarefa"]), _ler(servico.tarefa_dossie)),
    ("kg_tarefa_vincular", "Liga uma tarefa a N nós, N canvases e N specs (e desliga com 'remover': {nos, canvases, specs}). "
     "Nós e canvases recebem/perdem a tag tarefa-<id>; specs (capacidades vigentes, ex.: grafo-conhecimento/modelo) "
     "ficam no registro da tarefa, sem tocar a spec normativa. Valida tudo antes de gravar e devolve todos os erros "
     "de uma vez em 'erros'; idempotente. simular=true só devolve o plano.",
     obj({"tarefa": S, "nos": LS, "canvases": LS, "specs": LS,
          "remover": obj({"nos": LS, "canvases": LS, "specs": LS}), "simular": B, **POR, **CONF}, ["tarefa"]),
     _ler(servico.tarefa_vincular, schema=True, escrita=True)),
    ("kg_tarefa_relatorio", "Gera relatório Markdown da tarefa com período, autores, decisões, regras/fluxos, conhecimento, "
     "fontes principais, canvases, pendentes e link para a página da tarefa. Use para publicar o resultado no PR.",
     obj({"tarefa": S, "base_url": S}, ["tarefa"]), _ler(servico.tarefa_relatorio)),
    ("kg_tarefa_encerrar", "Encerra a tarefa numa escrita atômica: cria as 'sinteses' (decisao, fluxo ou conceito escritos por "
     "você, com tipo, titulo, resumo, detalhes e fontes próprias opcionais) com a união das fontes dos absorvidos, "
     "redireciona as arestas dos nós em 'absorver' (ids, ou {id, sintese}; padrão: a primeira síntese) para a síntese, "
     "marca-os obsoletos com consolidadoEm e registra a tarefa como encerrada. Falha sem alterar nada se um absorvido é "
     "referenciado de fora por aresta específica. Sem síntese, só encerra (nada absorvido). simular=true não grava.",
     obj({"tarefa": S, "sinteses": {"type": "array", "items": {"type": "object"}},
          "absorver": {"type": "array", "items": {"anyOf": [{"type": "string"}, {"type": "object"}]}},
          "simular": B, **POR, **CONF}, ["tarefa"]),
     _ler(servico.tarefa_encerrar, schema=True, escrita=True)),
    ("canvas_criar", "Cria um canvas (DSL JSON semântica, nunca HTML/CSS/JS) ligado aos nós do grafo em 'nos'. "
     "Erros vêm com codigo, caminho e dica.",
     obj({"documento": {"type": "object"}, "id": S, "fontes": FONTES, "nos": LS, **POR, **CONF}, ["documento"]),
     _ler(servico.canvas_criar, schema=True, escrita=True)),
    ("canvas_obter", "Lê um canvas completo (inclui a revisão atual e 'apoioSuspeito': nós citados sob suspeita). "
     "Leitura econômica: `secao` (só as seções pedidas, na ordem do documento), `campos`, `formato: compacto`, "
     "`max_caracteres` e `se_diferente_de` com o `etag` já lido (devolve só {inalterado, etag, revisao} quando nada mudou).",
     obj({"id": S, **SECAO, **ECONOMICO, **CONDICIONAL}, ["id"]), _canvas_obter),
    ("canvas_atualizar", "Aplica um patch (campos de topo substituídos por inteiro; null remove) com a revisão atual.",
     obj({"id": S, "revisao": I, "patch": {"type": "object"}, "revisar": B, **POR, **CONF}, ["id", "revisao"]),
     _ler(servico.canvas_atualizar, schema=True, escrita=True)),
    ("canvas_listar", "Lista os canvases (opcionalmente os que citam um nó). Leitura econômica: `campos`, "
     "`formato: compacto` e páginas por `limite`/`cursor`.",
     obj({"no": S, "tag": LS, **ECONOMICO, **PAGINA}), _ler_paginado(servico.canvas_listar, com_canvas=True)),
    ("canvas_buscar", "Busca nos canvases (mesmo motor do kg_buscar), com trecho e seções que casaram.", obj({"consulta": S, "limite": I}), _ler(servico.canvas_buscar)),
    ("canvas_diff", "Diff estrutural entre duas revisões de um canvas (spec armazenamento): seções e blocos por id — "
     "adicionados, removidos, movidos e alterados, com os campos que mudaram e as palavras inseridas/removidas nos "
     "textos. Sem 'de'/'para', compara a revisão atual com a anterior. Use ao receber CANVAS_REVISAO_CONFLITANTE "
     "(o erro já traz o 'resumo' e os 'autores') para reaplicar sua mudança sem apagar a de ninguém.",
     obj({"id": S, "de": I, "para": I}, ["id"]), _ler(servico.canvas_diff)),
    ("canvas_remover", "Remove um canvas (exige a revisão atual).", obj({"id": S, "revisao": I, "por": POR["por"]}, ["id", "revisao"]),
     _ler(servico.canvas_remover, escrita=True)),
    ("canvas_validar", "Valida um documento sem gravar; devolve avisos de qualidade e editoriais (nivel, caminho, mensagem, dica). "
     "Com estrito=true os avisos editoriais viram erro: use antes de entregar. Marcadores [[preencher: ...]] são sempre erro.",
     obj({"documento": {"type": "object"}, "estrito": {"type": "boolean", "description": "avisos editoriais viram erros"},
          "id": {"type": "string", "description": "id do canvas, para links internos para ele mesmo"}}, ["documento"]),
     _ler(servico.canvas_validar, schema=True)),
    ("canvas_gerar", "Gera blocos DSL válidos sem gravar (ids com 'prefixo'): nos (tabela+grafo de 'nos'), relacoes (diagrama de 'no', "
     "'profundidade' 1-2), dados ('colunas','linhas','unidade','grafico' barras|linhas|nenhum), linha-tempo-tarefa ('tarefa'), "
     "modelo (esqueleto de 'canvas' com marcadores [[preencher: ...]] que bloqueiam a gravação até serem trocados). "
     "Inclua os blocos no documento e grave com canvas_criar/canvas_atualizar.",
     obj({"gerador": {"type": "string", "enum": ["nos", "relacoes", "dados", "linha-tempo-tarefa", "modelo"]}, "prefixo": S,
          "nos": LS, "cartoes": B, "no": S, "profundidade": I, "colunas": LS, "linhas": {"type": "array", "items": {"type": "array"}},
          "unidade": S, "grafico": {"type": "string", "enum": ["barras", "linhas", "nenhum"]}, "titulo": S, "fontes": FONTES,
          "procedencia": {"type": "string", "enum": ["verificado", "inferido", "hipotetico"]}, "tarefa": S, "canvas": S}, ["gerador"]),
     _ler(servico.canvas_gerar, schema=True)),
    ("canvas_deep", "Andamento de uma coleção deep (índice + páginas N1/N2/N3) e o que falta para revisar.",
     obj({"id": S}, ["id"]), _ler(servico.canvas_deep)),
    ("canvas_exportar", "Converte um canvas, ou uma seção, em Markdown sem HTML (textos, tabelas e código; visuais viram lista ou tabela "
     "com procedência e link para o visualizador; termina com fontes e nós citados). Use para publicar o resultado fora do kg, "
     "como no corpo de um PR. Devolve {id, revisao, formato, secao, markdown}; seção inexistente lista as seções.",
     obj({"id": S, "formato": {"type": "string", "enum": list(servico.FORMATOS_EXPORTACAO)}, "secao": S,
          "base_url": {"type": "string", "description": "URL do visualizador para os links (padrão http://127.0.0.1:8765/)"}}, ["id"]),
     _ler(servico.canvas_exportar)),
    ("canvas_abrir", "Garante o visualizador local (só 127.0.0.1) e devolve a URL do canvas aberto ao lado do grafo; não abre o navegador.",
     obj({"id": S, "porta": I, "secao": S, "foco": {"type": "boolean", "description": "abre mostrando uma seção por vez"},
          "perfil": {"type": "string", "enum": ["guiado", "explorar", "visao-geral"], "description": "depreciado: use foco"}}), canvas_abrir),
]
def _resumo_projeto(nome, raizes):
    d = armazenamento.repo_kg() / "data" / nome
    try:
        grafo = json.loads((d / "graph.json").read_text(encoding="utf-8"))
        nos, arestas = len(grafo.get("nos", [])), len(grafo.get("arestas", []))
    except (OSError, ValueError):
        nos = arestas = 0
    contar = lambda sub, padrao: len(list((d / sub).glob(padrao))) if (d / sub).is_dir() else 0  # noqa: E731
    return {"projeto": nome, "raiz": str(raizes[nome]) if nome in raizes else None, "nos": nos, "arestas": arestas,
            "canvases": contar("canvas", "*.json"), "changes": contar("changes", "*/change.toon"),
            "specs": contar("specs", "**/*.toon")}


def kg_projetos(p):
    """Projetos do kg nesta máquina e o padrão da sessão (o que vale quando a ferramenta não recebe 'projeto')."""
    raizes = armazenamento.raizes_registradas()
    with armazenamento.projeto(None):
        padrao = armazenamento.nome_projeto(armazenamento.raiz_workspace())
    nomes = armazenamento.listar_projetos()
    return {"padrao": padrao, "padraoExiste": padrao in nomes,
            "projetos": [_resumo_projeto(n, raizes) for n in nomes]}


FERRAMENTAS += mcp_normas.FERRAMENTAS
FERRAMENTAS.append(
    ("kg_projetos", "Lista os projetos do kg (data/<projeto>): raiz das fontes, nós, arestas, canvases, changes e specs, e o "
     "projeto padrão desta sessão. Qualquer ferramenta aceita 'projeto' para ler ou gravar em outro projeto.",
     obj({}), kg_projetos))
POR_NOME = {f[0]: f for f in FERRAMENTAS}
SEM_PROJETO = {"kg_projetos"}  # ferramentas que não recebem o argumento 'projeto'
PROJETO_ARG = {"type": "string", "description": "projeto em data/<projeto> (padrão: o do diretório da sessão; "
               "kg_projetos lista os existentes)"}


def _schema_com_projeto(nome, schema):
    if nome in SEM_PROJETO or "projeto" in schema.get("properties", {}):
        return schema
    return {**schema, "properties": {**schema.get("properties", {}), "projeto": PROJETO_ARG}}


def _projeto_pedido(argumentos):
    """(argumentos sem 'projeto', projeto validado ou None)."""
    argumentos = dict(argumentos or {})
    nome = argumentos.pop("projeto", None)
    if nome in (None, ""):
        return argumentos, None
    existentes = armazenamento.listar_projetos()
    if not isinstance(nome, str) or nome not in existentes:
        raise ErroKG(f"projeto inexistente: {nome!r} (existentes: {', '.join(existentes) or 'nenhum'}; veja kg_projetos)")
    return argumentos, nome


def chamar_ferramenta(nome, argumentos):
    if nome not in POR_NOME:
        return {"content": [{"type": "text", "text": json.dumps({"codigo": "MCP_FERRAMENTA_DESCONHECIDA",
                                                                 "mensagem": f"ferramenta desconhecida: {nome}"})}], "isError": True}
    try:
        argumentos, projeto = _projeto_pedido(argumentos) if nome not in SEM_PROJETO else (argumentos or {}, None)
        if projeto:
            with armazenamento.projeto(projeto):
                dados = POR_NOME[nome][3](argumentos)
        else:
            dados = POR_NOME[nome][3](argumentos)
    except ErroKG as e:
        erro = e.como_dict() if hasattr(e, "como_dict") else {"codigo": "KG_ERRO", "mensagem": str(e), "caminho": "", "dica": ""}
        return {"content": [{"type": "text", "text": json.dumps(erro, ensure_ascii=False)}], "isError": True, "structuredContent": erro}
    except (KeyError, TypeError, ValueError) as e:
        erro = {"codigo": "MCP_ARGUMENTO_INVALIDO", "mensagem": f"argumento inválido ou ausente: {e}", "caminho": "", "dica": "Confira o inputSchema"}
        return {"content": [{"type": "text", "text": json.dumps(erro, ensure_ascii=False)}], "isError": True, "structuredContent": erro}
    except Exception as e:  # noqa: BLE001 — o servidor não pode cair por causa de uma ferramenta
        traceback.print_exc(file=sys.stderr)
        erro = {"codigo": "MCP_ERRO_INTERNO", "mensagem": str(e), "caminho": "", "dica": ""}
        return {"content": [{"type": "text", "text": json.dumps(erro, ensure_ascii=False)}], "isError": True, "structuredContent": erro}
    resultado = {"content": [{"type": "text", "text": json.dumps(dados, ensure_ascii=False)}], "isError": False}
    resultado["structuredContent"] = dados if isinstance(dados, dict) else {"itens": dados}
    return resultado


# Assinaturas de resources (spec "Assinatura de resources"): o observador roda só enquanto há assinaturas.
_ASSINATURAS = {}  # uri → último conteúdo
_OBSERVADOR = None
_TRAVA_ESCRITA = threading.Lock()
MAX_ASSINATURAS = 100


def _notificar(metodo, params):
    with _TRAVA_ESCRITA:
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "method": metodo, "params": params}, ensure_ascii=False) + "\n")
        sys.stdout.flush()


def _projeto_da_uri(uri):
    """Projeto citado numa URI kg://<projeto>/..., se existir; senão None (vale o padrão e o erro de sempre)."""
    m = mcp_recursos.URI.match(uri) if isinstance(uri, str) else None
    return m.group(1) if m and m.group(1) in armazenamento.listar_projetos() else None


def _assinatura(uri):
    """Conteúdo atual do resource assinado, lido no projeto da própria URI."""
    with armazenamento.projeto(_projeto_da_uri(uri)):
        raiz, _ = _schema()
        return mcp_recursos.assinatura_valida(raiz, armazenamento.nome_projeto(raiz), uri)


def _observar():
    """A cada 2 s, compara o conteúdo assinado com o último; mudou, notifica; conjunto mudou, list_changed."""
    raiz, _ = _schema()
    conjunto = mcp_recursos.conjunto(raiz)
    while _ASSINATURAS:
        time.sleep(2)
        if not _ASSINATURAS:
            break
        try:
            atual = mcp_recursos.conjunto(raiz)
            if atual != conjunto:
                conjunto = atual
                _notificar("notifications/resources/list_changed", {})
            for uri in list(_ASSINATURAS):
                try:
                    texto = _assinatura(uri)
                except ErroKG:
                    continue  # apagado ou fora do projeto: sem conteúdo novo para anunciar
                if _ASSINATURAS.get(uri) != texto:
                    _ASSINATURAS[uri] = texto
                    _notificar("notifications/resources/updated", {"uri": uri})
        except Exception:  # noqa: BLE001 — o observador nunca derruba o servidor
            traceback.print_exc(file=sys.stderr)


def _assinar(uri):
    """Aceita a assinatura (limite MAX_ASSINATURAS) e liga o observador sob demanda."""
    global _OBSERVADOR
    if not isinstance(uri, str):
        raise ErroKG("informe a 'uri' do resource (veja resources/list)")
    if uri not in _ASSINATURAS and len(_ASSINATURAS) >= MAX_ASSINATURAS:
        raise ErroKG(f"limite de {MAX_ASSINATURAS} assinaturas; cancele uma com resources/unsubscribe")
    _ASSINATURAS[uri] = _assinatura(uri)
    if _OBSERVADOR is None or not _OBSERVADOR.is_alive():
        _OBSERVADOR = threading.Thread(target=_observar, daemon=True)
        _OBSERVADOR.start()
    return {}


def _recurso_ou_prompt(metodo, params):
    """resources/list|templates|read|subscribe|unsubscribe e prompts/list|get (spec 'Resources' e 'Prompts').

    read e subscribe atendem a URI de qualquer projeto existente; list, templates e prompts usam o projeto padrão."""
    if metodo in ("resources/read", "resources/subscribe"):
        with armazenamento.projeto(_projeto_da_uri(params.get("uri"))):
            return _recurso_ou_prompt_no_projeto(metodo, params)
    return _recurso_ou_prompt_no_projeto(metodo, params)


def _recurso_ou_prompt_no_projeto(metodo, params):
    raiz, schema = _schema()
    projeto = armazenamento.nome_projeto(raiz)
    if metodo == "resources/list":
        return mcp_recursos.listar(raiz, projeto, params.get("cursor"))
    if metodo == "resources/templates/list":
        return mcp_recursos.templates(projeto)
    if metodo == "resources/read":
        return mcp_recursos.ler(raiz, projeto, params.get("uri"))
    if metodo == "resources/subscribe":
        return _assinar(params.get("uri"))
    if metodo == "resources/unsubscribe":
        _ASSINATURAS.pop(params.get("uri"), None)
        return {}
    if metodo == "prompts/list":
        return mcp_prompts.listar()
    if metodo == "prompts/get":
        return mcp_prompts.obter(raiz, schema, projeto, params.get("name"), params.get("arguments") or {})
    return None  # desconhecido dentro do namespace; quem chamou devolve -32601


def responder(msg):
    """Processa uma mensagem JSON-RPC; devolve a resposta (ou None para notificações)."""
    if not isinstance(msg, dict) or msg.get("jsonrpc") != "2.0" or "method" not in msg:
        return {"jsonrpc": "2.0", "id": msg.get("id") if isinstance(msg, dict) else None,
                "error": {"code": -32600, "message": "requisição inválida"}}
    mid, metodo, params = msg.get("id"), msg["method"], msg.get("params") or {}
    if mid is None:
        return None  # notificações (notifications/initialized, cancelled…) não têm resposta
    if metodo == "initialize":
        pedida = params.get("protocolVersion")
        res = {"protocolVersion": pedida if pedida in PROTOCOLOS else PROTOCOLOS[0],
               "capabilities": {"tools": {"listChanged": False},
                                "resources": {"subscribe": True, "listChanged": True},
                                "prompts": {"listChanged": False}},
               "serverInfo": {"name": "kg", "version": VERSAO_SERVIDOR}, "instructions": INSTRUCOES}
    elif metodo == "ping":
        res = {}
    elif metodo == "tools/list":
        res = {"tools": [{"name": n, "description": d, "inputSchema": _schema_com_projeto(n, s)}
                         for n, d, s, _ in FERRAMENTAS]}
    elif metodo == "tools/call":
        res = chamar_ferramenta(params.get("name"), params.get("arguments"))
    elif metodo.startswith(("resources/", "prompts/")):
        try:
            res = _recurso_ou_prompt(metodo, params)
        except ErroKG as e:
            return {"jsonrpc": "2.0", "id": mid, "error": {"code": -32602, "message": str(e),
                    "data": e.como_dict() if hasattr(e, "como_dict") else None}}
        if res is None:
            return {"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": f"método não suportado: {metodo}"}}
    else:
        return {"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": f"método não suportado: {metodo}"}}
    return {"jsonrpc": "2.0", "id": mid, "result": res}


def servir(entrada=None, saida=None):
    autoria.sessao_atual()  # a sessão nasce com o processo e vale para todas as escritas dele
    entrada = entrada or sys.stdin
    saida = saida or sys.stdout
    for linha in entrada:
        linha = linha.strip()
        if not linha:
            continue
        try:
            msg = json.loads(linha)
        except json.JSONDecodeError as e:
            resposta = {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": f"JSON inválido: {e}"}}
        else:
            if isinstance(msg, list):
                resposta = [r for r in (responder(m) for m in msg) if r is not None] or None
            else:
                resposta = responder(msg)
        if resposta is not None:
            with _TRAVA_ESCRITA:
                saida.write(json.dumps(resposta, ensure_ascii=False) + "\n")
                saida.flush()
    return 0
