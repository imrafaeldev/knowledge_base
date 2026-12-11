"""Apelidos automáticos e sugeridos (spec grafo-conhecimento/modelo, "Apelidos" e "Apelidos sugeridos").

Só aplica o que é quase certo: título anterior, sigla explícita no título e expansão de sigla do léxico. Traduções
voltam como `apelidosSugeridos`, nunca gravadas: um apelido errado pesa como título na busca e prejudica o ranking.
O léxico é pequeno e auditável (pares PT↔EN do vocabulário de software e do domínio, mais frases feitas), sem
dependências; `busca` já dá aos apelidos o peso do título e expande os sinônimos do projeto.
"""

import re
from functools import lru_cache

SIGLA_EXPLICITA = re.compile(r"^(.{2,60}?)\s*\(([A-Z][A-Za-z0-9]{1,9})\)(.*)$")
SIGLA_SOLTA = re.compile(r"\b[A-Z]{2,6}\b")


def _norm(texto):
    """Chave do léxico: minúsculo, sem acento, espaços simples."""
    import unicodedata

    t = unicodedata.normalize("NFKD", texto or "").encode("ascii", "ignore").decode("ascii")
    return re.sub(r"\s+", " ", t.strip().lower())


# Pares PT↔EN (chave normalizada em qualquer direção). Domínio: carteira/apostas + vocabulário de software.
PARES = {
    "saque": "withdrawal", "carteira": "wallet", "aposta": "bet", "saldo": "balance", "jogador": "player",
    "usuario": "user", "pessoa": "person", "pagamento": "payment", "cobranca": "billing", "transferencia": "transfer",
    "deposito": "deposit", "limite": "limit", "regra": "rule", "regra de negocio": "business rule", "servico": "service",
    "modulo": "module", "arquivo": "file", "evento": "event", "tabela": "table", "fila": "queue", "topico": "topic",
    "mensagem": "message", "notificacao": "notification", "conta": "account", "transacao": "transaction",
    "idempotencia": "idempotency", "chave": "key", "segredo": "secret", "senha": "password", "token": "token",
    "autenticacao": "authentication", "autorizacao": "authorization", "permissao": "permission", "papel": "role",
    "sessao": "session", "configuracao": "config", "implantacao": "deployment", "build": "build",
    "teste": "test", "cobertura": "coverage", "erro": "error", "falha": "failure", "excecao": "exception",
    "repeticao": "retry", "tentativa": "attempt", "latencia": "latency", "disponibilidade": "availability",
    "saude": "health", "monitoramento": "monitoring", "metrica": "metric", "registro": "log", "auditoria": "audit",
    "rastreamento": "tracing", "rota": "route", "requisicao": "request", "resposta": "response",
    "carga": "payload", "lote": "batch", "banco de dados": "database", "dados": "data", "migracao": "migration",
    "esquema": "schema", "indice": "index", "consulta": "query", "busca": "search", "filtro": "filter",
    "projeto": "project", "repositorio": "repository", "revisao": "review", "versao": "version", "release": "release",
    "recurso": "resource", "cota": "quota", "preco": "price", "custo": "cost", "taxa": "fee",
    "comissao": "commission", "apostador": "bettor", "cotacao": "odds", "banca": "book", "casa": "house",
    "cliente": "customer", "consumidor": "consumer", "produtor": "producer", "assinante": "subscriber",
    "administrador": "admin", "gerente": "manager", "dono": "owner", "data": "date", "hora": "hour", "dia": "day",
    "semana": "week", "mes": "month", "ano": "year", "intervalo": "interval", "prazo": "deadline", "atraso": "delay",
    "expiracao": "expiry", "documento": "document", "pagina": "page", "secao": "section", "cabecalho": "header",
    "texto": "text", "imagem": "image", "video": "video", "audio": "audio", "diagrama": "diagram", "grafico": "chart",
    "narrativa": "narrative", "roteiro": "storyboard", "vencido": "overdue", "suspeito": "stale",
    "revalidacao": "revalidation", "fonte": "source", "decisao": "decision", "pesquisa": "research",
    "fluxo": "flow", "conceito": "concept", "dominio": "domain",
    "vizinho": "neighbor", "grafo": "graph", "no": "node", "aresta": "edge", "snapshot": "snapshot",
    "consistencia": "consistency", "transacional": "transactional", "kyc": "kyc",
}
FRASES = {
    "withdrawal limits": "limites de saque", "business rule": "regra de negocio", "betting house": "casa de aposta",
    "player balance": "saldo do jogador", "payment flow": "fluxo de pagamento", "edge case": "caso de borda",
    "health check": "checagem de saude", "dead letter": "carta morta", "rate limit": "limite de taxa",
    "time out": "tempo esgotado", "retry queue": "fila de reprocessamento",
}
SIGLAS = {
    "KYC": "Know Your Customer", "AML": "Anti-Money Laundering", "API": "Application Programming Interface",
    "SDK": "Software Development Kit", "CLI": "Command Line Interface", "HTTP": "HyperText Transfer Protocol",
    "REST": "REpresentational State Transfer", "CRUD": "Create Read Update Delete", "ORM": "Object-Relational Mapping",
    "ACID": "Atomicity Consistency Isolation Durability", "RBAC": "Role-Based Access Control",
    "SLA": "Service Level Agreement", "TTL": "Time To Live", "TPS": "Transactions Per Second",
    "QPS": "Queries Per Second", "CQRS": "Command Query Responsibility Segregation", "PCI": "Payment Card Industry",
    "RTP": "Real-Time Payments", "GRPC": "gRPC", "KPI": "Key Performance Indicator",
}


@lru_cache(maxsize=1)
def _indice():
    """Chave normalizada → forma de exibição, nas duas direções, mais frases e grupos de sinônimos prontos."""
    indice = {}
    for pt, en in PARES.items():
        indice.setdefault(_norm(pt), pt)
        indice.setdefault(_norm(en), en)
    for en, pt in FRASES.items():
        indice.setdefault(_norm(en), en)
        indice.setdefault(_norm(pt), pt)
    return indice


def sigla_do_titulo(titulo):
    """Apelidos quando o título traz a sigla explícita: 'Know Your Customer (KYC)' → a sigla e a expressão."""
    m = SIGLA_EXPLICITA.match(titulo or "")
    if not m:
        return []
    expressao, sigla, _ = m.group(1).strip(), m.group(2).strip(), m.group(3).strip()
    if not expressao or sigla in expressao:
        return []
    # a sigla precisa casar com a expressão ('Know Your Customer (KYC)'), não com qualquer parêntese
    iniciais = "".join(p[0] for p in re.findall(r"[A-Za-z]+", expressao))
    if iniciais.upper() != sigla.upper():
        return []
    return [sigla, expressao]


def expansao_de_sigla(titulo):
    """Apelidos quando o título cita uma sigla com expansão conhecida no léxico ('KYC' → 'Know Your Customer')."""
    saida = []
    for sigla in SIGLA_SOLTA.findall(titulo or ""):
        expansao = SIGLAS.get(sigla)
        if expansao and _norm(expansao) not in _norm(titulo):
            saida.append(expansao)
    return saida


def gerados(titulo_novo, titulo_anterior=None, rejeitados=()):
    """Apelidos de alta precisão [(apelido, regra)] para gravar sem pedir nada ao agente.

    Título anterior conta quando mudou de verdade (distância de edição > 2: correção de digitação não vira apelido).
    Termos em `rejeitados` (remoção explícita) nunca voltam para o mesmo nó.
    """
    rejeitados = {_norm(r) for r in rejeitados or []}
    pares = []
    if titulo_anterior and titulo_novo and _norm(titulo_anterior) != _norm(titulo_novo):
        from .busca import distancia

        if distancia(_norm(titulo_anterior), _norm(titulo_novo), 3) > 2 and _norm(titulo_anterior) not in rejeitados:
            pares.append((titulo_anterior, "titulo-anterior"))
    for apelido in sigla_do_titulo(titulo_novo):
        if _norm(apelido) not in rejeitados:
            pares.append((apelido, "sigla-do-titulo"))
    for apelido in expansao_de_sigla(titulo_novo):
        if _norm(apelido) not in rejeitados:
            pares.append((apelido, "expansao-de-sigla"))
    return pares


def _contem(norm_titulo, norm_frase):
    return bool(re.search(rf"(?:^| ){re.escape(norm_frase)}(?: |$)", norm_titulo or ""))


def sugeridos(titulo, existentes=(), sinonimos=()):
    """Sugestões [{apelido, motivo}] de termos que alguém usaria para achar o nó, sem gravar nada.

    Traduções PT↔EN do léxico embutido (termo a termo e frases inteiras) e os grupos de `sinonimos` do projeto; nada
    do que o nó já tem (título ou apelido) é repetido. As sugestões só entram no grafo quando o agente as envia.
    """
    termos_titulo = re.findall(r"[A-Za-zÀ-ÿ0-9]+", titulo or "")
    existentes = {_norm(x) for x in [titulo] + list(existentes or []) if x} | {_norm(t) for t in termos_titulo}
    saida, vistos = [], set()

    def _add(termo, motivo):
        chave = _norm(termo)
        if not chave or chave in existentes or chave in vistos:
            return
        saida.append({"apelido": termo, "motivo": motivo})
        vistos.add(chave)

    norm_t = _norm(titulo)
    for en, pt in FRASES.items():
        for fonte, alvo in ((en, pt), (pt, en)):
            if _contem(norm_t, _norm(fonte)):
                _add(alvo, f"traducao de {fonte}")
    termos = re.findall(r"[A-Za-zÀ-ÿ0-9]+", titulo or "")
    # grupos de sinônimos do projeto primeiro: o motivo mais específico vence a tradução do léxico
    for termo in termos:
        chave = _norm(termo)
        for grupo in sinonimos or []:
            if chave in {_norm(t) for t in grupo}:
                for outro in grupo:
                    if _norm(outro) != chave:
                        _add(outro, f"sinonimo de projeto de {termo.lower()}")
    normais = {_norm(en) for en in PARES.values()}
    for termo in termos:
        chave = _norm(termo)
        if chave in PARES:
            _add(PARES[chave], f"traducao de {termo.lower()}")
        elif chave in normais:
            pt = next(p for p, en in PARES.items() if _norm(en) == chave)
            _add(pt, f"traducao de {termo.lower()}")
    return saida
