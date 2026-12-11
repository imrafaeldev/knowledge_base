"""Esquema de nós e arestas e operações de escrita sobre o grafo em memória."""

import copy
import json
import re

from . import ErroKG
from . import ciclo, dominios as mod_dominios, fontes as mod_fontes, similaridade
from . import apelidos as apelidos_mod
from . import medicoes
from .canvas_dsl import ErroDSL
from .segredos import exigir_sem_segredos, varrer

ID_NO = re.compile(r"^[a-z0-9-]+:[a-z0-9]+(?:-[a-z0-9]+)*$")
CAMPOS_EDITAVEIS_NO = ("titulo", "resumo", "detalhes", "tags")
# Valor de filtro para "nó sem domínio"; não pode ser um id do vocabulário.
SEM_DOMINIO = "sem-dominio"
ID_DOMINIO = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")
# Autor de itens anteriores à autoria obrigatória (completado pela manutenção; nunca inventado).
AUTOR_DESCONHECIDO = "desconhecido"


def dominios(schema):
    """Ids do vocabulário de domínios, na ordem do schema."""
    return [d["id"] for d in schema.get("dominios", [])]


def validar_schema(schema):
    """Confere o vocabulário de domínios do schema (ids kebab-case, únicos, sem o id reservado, `repos` sem repetição), `relacoes` e a
    configuração de propagação de suspeita (`ciclo.propagacao`, `ciclo.profundidadePropagacao`)."""
    erros_propagacao = ciclo.erros_config_propagacao(schema)
    if erros_propagacao:
        raise ErroKG("; ".join(erros_propagacao))
    maximo = (schema.get("relacoes") or {}).get("genericaMaxima") if isinstance(schema.get("relacoes"), dict) else None
    if "relacoes" in schema and not isinstance(schema["relacoes"], dict):
        raise ErroKG("schema: 'relacoes' deve ser um objeto")
    if maximo is not None and (isinstance(maximo, bool) or not isinstance(maximo, (int, float)) or not 0 <= maximo <= 1):
        raise ErroKG("schema: relacoes.genericaMaxima deve ser um número entre 0 e 1")
    vistos = set()
    for d in schema.get("dominios", []):
        did = d.get("id") if isinstance(d, dict) else None
        if not did or not ID_DOMINIO.match(did):
            raise ErroKG(f"schema: domínio com id inválido: {did!r} (use kebab-case)")
        if did == SEM_DOMINIO:
            raise ErroKG(f"schema: o id de domínio '{SEM_DOMINIO}' é reservado")
        if did in vistos:
            raise ErroKG(f"schema: domínio duplicado: {did}")
        if not (d.get("nome") or "").strip():
            raise ErroKG(f"schema: o domínio {did} exige 'nome'")
        vistos.add(did)
    erros_repos = mod_dominios.erros_repos(schema)
    if erros_repos:
        raise ErroKG("; ".join(erros_repos))
    medicoes.catalogo(schema)
    busca_cfg = schema.get("busca", {})
    if not isinstance(busca_cfg, dict):
        raise ErroKG("schema: 'busca' deve ser um objeto")
    reforco = busca_cfg.get("reforcoUso", 0)
    if isinstance(reforco, bool) or not isinstance(reforco, (int, float)) or not 0 <= reforco <= 1:
        raise ErroKG("schema: busca.reforcoUso deve ser um número entre 0 e 1")


def slugificar(texto):
    from .busca import normalizar

    return re.sub(r"[^a-z0-9]+", "-", normalizar(texto)).strip("-")


def tag_tarefa(tarefa):
    """Tag de tarefa ("tarefa-<id>") a partir do id/nome da tarefa; None se vazio."""
    base = slugificar(str(tarefa or ""))
    if base.startswith("tarefa-"):
        base = base[7:]
    return f"tarefa-{base}" if base else None


def id_aresta(origem, tipo, destino):
    return f"{origem}|{tipo}|{destino}"


def indice(grafo):
    return {n["id"]: n for n in grafo["nos"]}, {a["id"]: a for a in grafo["arestas"]}


def _tags(valor):
    if valor is None:
        return []
    if isinstance(valor, str):
        valor = valor.split(",")
    vistos = []
    for t in valor:
        t = slugificar(str(t))
        if t and t not in vistos:
            vistos.append(t)
    return vistos


APELIDOS_MAX = 12


def _chave(texto):
    from .busca import normalizar

    return " ".join(normalizar(texto).split())


def _apelidos(valor, titulo=""):
    """Lista de apelidos sem espaços sobrando, sem repetir (sem acento/maiúsculas) e sem o próprio título."""
    if valor is None:
        return []
    if isinstance(valor, str):
        valor = [valor]
    vistos, saida = {_chave(titulo)}, []
    for a in valor:
        a = " ".join(str(a).split())
        k = _chave(a)
        if a and k not in vistos:
            vistos.add(k)
            saida.append(a)
    return saida


def _validar_apelidos(apelidos):
    if not isinstance(apelidos, list) or not all(isinstance(a, str) for a in apelidos):
        raise ErroKG("'apelidos' deve ser uma lista de textos")
    if len(apelidos) > APELIDOS_MAX:
        raise ErroKG(f"{len(apelidos)} apelidos; máximo {APELIDOS_MAX}")
    vistos = set()
    for a in apelidos:
        if not 2 <= len(a.strip()) <= 80:
            raise ErroKG(f"apelido {a!r} com {len(a.strip())} caracteres; use de 2 a 80")
        if _chave(a) in vistos:
            raise ErroKG(f"apelido repetido: {a!r}")
        vistos.add(_chave(a))


def erros_sinonimos(schema):
    """Erros do vocabulário 'sinonimos' do schema (lista de grupos de 2 a 12 termos de uma palavra, sem repetir termo)."""
    from .busca import termos

    grupos = schema.get("sinonimos")
    if grupos is None:
        return []
    if not isinstance(grupos, list):
        return ["schema: 'sinonimos' deve ser uma lista de grupos"]
    erros = []
    donos = {}  # termo normalizado → grupo que já o tem (spec: nenhum termo em dois grupos)
    for i, g in enumerate(grupos):
        if not isinstance(g, list) or not 2 <= len(g) <= 12:
            erros.append(f"schema: sinonimos[{i}] deve ter de 2 a 12 termos")
            continue
        vistos = set()
        for t in g:
            ts = termos(t) if isinstance(t, str) else []
            if len(ts) != 1:
                erros.append(f"schema: sinonimos[{i}]: {t!r} deve ser uma única palavra")
            elif ts[0] in vistos:
                erros.append(f"schema: sinonimos[{i}]: termo repetido {t!r}")
            elif ts[0] in donos:
                erros.append(f"schema: {t!r} já está no grupo [{', '.join(donos[ts[0]])}] e não pode entrar em "
                             f"sinonimos[{i}]")
            else:
                vistos.add(ts[0])
                donos[ts[0]] = g
    return erros


def _validar_campos_no(no, schema):
    if not ID_NO.match(no.get("id", "")):
        raise ErroKG(f"id inválido: {no.get('id')!r} (formato <tipo>:<slug-kebab-case>)")
    tipo = no.get("tipo")
    if tipo not in schema["tiposNo"]:
        raise ErroKG(f"tipo de nó desconhecido: {tipo!r}. Válidos: {', '.join(schema['tiposNo'])}")
    if not no["id"].startswith(tipo + ":"):
        raise ErroKG(f"o id {no['id']!r} deve começar com o tipo '{tipo}:'")
    if not (no.get("titulo") or "").strip():
        raise ErroKG("o nó exige 'titulo'")
    resumo = (no.get("resumo") or "").strip()
    if not resumo:
        raise ErroKG("o nó exige 'resumo'")
    if len(resumo) > schema["resumoMaximo"]:
        raise ErroKG(f"resumo com {len(resumo)} caracteres; máximo {schema['resumoMaximo']}")
    if not no.get("fontes"):
        raise ErroKG("o nó exige ao menos uma fonte")
    if "apelidos" in no:
        _validar_apelidos(no["apelidos"])
    if "dominio" in no and no["dominio"] not in dominios(schema):
        validos = ", ".join(dominios(schema)) or "(nenhum definido no schema.json)"
        raise ErroKG(f"domínio desconhecido: {no['dominio']!r}. Válidos: {validos}")
    erro_origem = mod_dominios.validar_origem(no)
    if erro_origem:
        raise ErroKG(erro_origem)


# ------------------------------------------------------------------ proveniência

def campo_origem(item):
    """Nome do bloco de proveniência: 'origem' nos nós; nas arestas 'procedencia', porque 'origem' já é o nó de saída."""
    return "procedencia" if "destino" in item else "origem"


def origem_de(item):
    """Bloco de proveniência do item ({} quando ausente)."""
    o = item.get(campo_origem(item))
    return o if isinstance(o, dict) else {}


def _origem_nova(por, sessao):
    o = {"criadoPor": por or AUTOR_DESCONHECIDO}
    if sessao:
        o["sessao"] = sessao
    return o


def _tocar(item, por, sessao, agora):
    """Registra no bloco de proveniência quem mudou o item, quando e em qual sessão."""
    o = item.setdefault(campo_origem(item), {"criadoPor": AUTOR_DESCONHECIDO})
    o["atualizadoPor"] = por or AUTOR_DESCONHECIDO
    o["atualizadoEm"] = ciclo.formatar(agora or ciclo.agora_dt())
    if sessao:
        o["sessaoAtualizacao"] = sessao
    else:
        o.pop("sessaoAtualizacao", None)


def completar_origem(grafo):
    """Migração: itens sem proveniência recebem criadoPor 'desconhecido' e nenhuma sessão. Devolve os ids completados."""
    completados = []
    for item in grafo["nos"] + grafo["arestas"]:
        if campo_origem(item) not in item:
            item[campo_origem(item)] = {"criadoPor": AUTOR_DESCONHECIDO}
            completados.append(item["id"])
    return completados


def validar_campos_no(no, schema):
    """Valida os campos de um nó montado fora de `adicionar_no` (ex.: pela extração estrutural)."""
    _validar_campos_no(no, schema)


def origem_nova(por, sessao):
    """Bloco de proveniência de um item criado fora de `adicionar_no`/`ligar` (ex.: pela extração estrutural)."""
    return _origem_nova(por, sessao)


def tocar(item, por, sessao, agora):
    """Versão pública de `_tocar`: registra quem mudou o item, quando e em qual sessão."""
    _tocar(item, por, sessao, agora)


def aplicar_dominio(no, dominio, origem, por, sessao, agora):
    """Grava `dominio` e `dominioOrigem` no nó. Classificação não é conteúdo: não revalida nem propaga suspeita; só o
    bloco de proveniência registra quem classificou e quando."""
    no["dominio"] = dominio
    no["dominioOrigem"] = origem
    _tocar(no, por, sessao, agora)


class ErroDuplicata(ErroDSL):
    """`NO_PROVAVEL_DUPLICADO`: além de código, caminho e dica, traz os `candidatos` (id, título, similaridade)."""

    def __init__(self, mensagem, candidatos, dica):
        super().__init__("NO_PROVAVEL_DUPLICADO", mensagem, "titulo", dica)
        self.candidatos = candidatos

    def como_dict(self):
        return dict(super().como_dict(), candidatos=self.candidatos)


def _ids_distintos(valor):
    if valor is None:
        return []
    if isinstance(valor, str):
        valor = valor.split(",")
    if not isinstance(valor, list):
        raise ErroDSL("DSL_ESQUEMA_INVALIDO", "'distinto_de' deve ser uma lista de ids de nós", "distinto_de")
    return list(dict.fromkeys(str(v).strip() for v in valor if str(v).strip()))


def _resumo_candidatos(candidatos):
    return ", ".join(f"{c['id']} ({c['similaridade']})" for c in candidatos)


def verificar_duplicatas(grafo, no, distinto_de=()):
    """Candidatos a duplicata do nó novo (ainda fora do grafo). Similaridade >= LIMIAR_RECUSA falha com
    NO_PROVAVEL_DUPLICADO; devolve os candidatos da faixa de aviso (>= LIMIAR_AVISO). Ids em `distinto_de` são ignorados."""
    candidatos = similaridade.candidatos(grafo, no, similaridade.LIMIAR_AVISO, ignorar=distinto_de)
    fortes = [c for c in candidatos if c["similaridade"] >= similaridade.LIMIAR_RECUSA]
    if fortes:
        ids = [c["id"] for c in fortes]
        raise ErroDuplicata(
            f"o nó {no['id']!r} parece duplicar {_resumo_candidatos(fortes)}; nada foi gravado", candidatos,
            f"Atualize o existente com kg_atualizar_no (kg atualizar-no {ids[0]}), acrescentando fontes e apelidos. "
            f"Se for outro fato, repita a criação com distinto_de: {json.dumps(ids, ensure_ascii=False)} e uma nota dizendo a diferença")
    return candidatos


def aviso_duplicatas(candidatos):
    return (f"possível duplicata: {_resumo_candidatos(candidatos)} — confira com kg_mostrar; se for o mesmo fato, "
            f"funda com kg_fundir; se não, registre com kg_atualizar_no/distinto_de")


RESULTADO_DISTINCAO = "distinto"  # entrada de histórico da distinção declarada (não revalida: ciclo intacto)


def _checar_distincao(nos, no_id, ids, nota):
    """Valida uma declaração de distinção (ids existentes, diferentes do próprio nó, com nota); devolve a nota."""
    nota = nota.strip() if isinstance(nota, str) else ""
    for d in ids:
        if d not in nos:
            raise ErroDSL("NO_NAO_ENCONTRADO", f"distinto_de cita um nó inexistente: {d!r}; nada foi alterado",
                          "distinto_de", "Use ids de nós existentes (veja kg_buscar)")
        if d == no_id:
            raise ErroDSL("DSL_REFERENCIA_INVALIDA", "um nó não pode ser distinto de si mesmo", "distinto_de")
    if ids and not nota:
        raise ErroDSL("DISTINCAO_SEM_NOTA", "distinto_de exige uma nota dizendo em que os fatos diferem", "nota",
                      "Repita com nota (--nota), ex.: \"outro serviço\" ou \"medição de outro dia\"")
    return nota


def _marcar_distinto(no, outro_id, schema, agora, por, nota, sessao):
    """Acrescenta `outro_id` a `distintoDe` do nó (classificação: sem revalidar) e registra a nota. True se mudou."""
    if outro_id in no.get("distintoDe", []):
        return False
    no["distintoDe"] = no.get("distintoDe", []) + [outro_id]
    ciclo.registrar_historico(no, schema, agora, RESULTADO_DISTINCAO, por, f"distinto de {outro_id}: {nota}", sessao)
    _tocar(no, por, sessao, agora)
    return True


def declarar_distintos(grafo, no_id, ids, schema, agora=None, por=None, nota=None, sessao=None):
    """Declara que o nó existente `no_id` e os nós `ids` são fatos distintos (gravado nos dois lados, sem revalidar):
    o par deixa de ser apontado como possível duplicata. Devolve os ids em que a distinção é nova."""
    nos, _ = indice(grafo)
    if no_id not in nos:
        raise ErroKG(f"nó não encontrado: {no_id!r}")
    ids = _ids_distintos(ids)
    nota = _checar_distincao(nos, no_id, ids, nota)
    agora = agora or ciclo.agora_dt()
    novos = []
    for d in ids:
        a = _marcar_distinto(nos[no_id], d, schema, agora, por, nota, sessao)
        b = _marcar_distinto(nos[d], no_id, schema, agora, por, nota, sessao)
        if a or b:
            novos.append(d)
    return novos


def adicionar_no(grafo, dados, schema, raiz, agora=None, por=None, sessao=None, relatorio=None, fontes_prontas=None,
                 candidatos=None, duplicatas=True):
    """Cria o nó. Sem `dominio` e sem `sem_dominio`, infere o domínio (spec modelo, "Inferência de domínio"); se passar
    dos limiares grava `dominio` e `dominioOrigem: inferido`. `relatorio` (dict opcional) recebe `dominioInferido` ou
    `dominioSugerido` só para a resposta. `fontes_prontas`: fontes já normalizadas (com hash) somadas às de `dados` sem
    recalcular (ex.: a união das fontes dos nós absorvidos por uma síntese de tarefa). Com `duplicatas` (padrão),
    compara-o com os existentes: quase duplicata óbvia falha com NO_PROVAVEL_DUPLICADO sem alterar o grafo; semelhança
    moderada cria o nó e acrescenta os candidatos à lista `candidatos` (quando dada; nunca gravados). `dados["distinto_de"]`
    (com `dados["nota"]`) declara fatos distintos: esses candidatos são ignorados e a distinção fica em `distintoDe` nos
    dois nós."""
    nos, _ = indice(grafo)
    tipo = dados.get("tipo")
    no_id = dados.get("id") or (f"{tipo}:{slugificar(dados.get('titulo', ''))}" if tipo else None)
    if no_id in nos:
        raise ErroKG(f"o nó {no_id!r} já existe; use 'atualizar-no' em vez de recriá-lo")
    distinto_de = _ids_distintos(dados.get("distinto_de"))
    nota = _checar_distincao(nos, no_id, distinto_de, dados.get("nota"))
    no = {
        "id": no_id,
        "tipo": tipo,
        "titulo": (dados.get("titulo") or "").strip(),
        "resumo": (dados.get("resumo") or "").strip(),
        "tags": _tags(dados.get("tags")),
        "fontes": [],
    }
    if dados.get("detalhes"):
        no["detalhes"] = dados["detalhes"].strip()
    if dados.get("dominio") and dados.get("sem_dominio"):
        raise ErroKG("use dominio ou sem_dominio, não os dois")
    if dados.get("dominio"):
        no["dominio"] = dados["dominio"].strip()
        no["dominioOrigem"] = "declarado"
    elif dados.get("sem_dominio"):
        no["dominioOrigem"] = "nenhum"
    apelidos = _apelidos(dados.get("apelidos"), no["titulo"])
    # apelidos automáticos (spec modelo, "Apelidos gerados automaticamente"): sigla do título e expansão do léxico
    origem, rejeitados = {}, list(no.get("apelidosRejeitados") or [])
    for apelido, regra in apelidos_mod.gerados(no["titulo"], rejeitados=rejeitados):
        if 2 <= len(apelido.strip()) <= 80 and _chave(apelido) not in {_chave(a) for a in apelidos}:
            apelidos.append(apelido)
            origem[apelido] = regra
    if apelidos:
        no["apelidos"] = apelidos
    if origem:
        no["apelidosOrigem"] = origem
    _validar_campos_no({**no, "fontes": dados.get("fontes") or fontes_prontas}, schema)
    exigir_sem_segredos({k: v for k, v in dados.items() if k != "fontes"}, f"nó {no_id}")
    for f in dados.get("fontes") or []:
        exigir_sem_segredos(f, f"fonte do nó {no_id}")
    parecidos = verificar_duplicatas(grafo, no, distinto_de) if duplicatas else []
    no["fontes"] = mod_fontes.mesclar(list(fontes_prontas or []), [mod_fontes.normalizar(raiz, f) for f in dados.get("fontes") or []])
    no["ciclo"] = ciclo.novo_ciclo(schema, agora)
    no["origem"] = _origem_nova(por, sessao)
    if distinto_de:
        agora = agora or ciclo.agora_dt()
        no["distintoDe"] = list(distinto_de)
        # nota de criação (como a da extração): não conta como revalidação
        ciclo.registrar_historico(no, schema, agora, "criado", por, f"distinto de {', '.join(distinto_de)}: {nota}", sessao)
        for d in distinto_de:
            _marcar_distinto(nos[d], no_id, schema, agora, por, nota, sessao)
    if mod_dominios.elegivel(no):
        r = mod_dominios.inferir(grafo, no, schema)
        if r["dominio"]:
            no["dominio"], no["dominioOrigem"] = r["dominio"], "inferido"
            if relatorio is not None:
                relatorio["dominioInferido"] = {k: r[k] for k in ("dominio", "confianca", "motivo")}
        elif r["candidatos"] and relatorio is not None:
            relatorio["dominioSugerido"] = r["candidatos"]
    if candidatos is not None:
        candidatos.extend(parecidos)
    grafo["nos"].append(no)
    return no


def atualizar_no(grafo, no_id, dados, schema, raiz, agora=None, por=None, nota=None, sessao=None):
    """Atualiza o nó; devolve (nó, mudou, suspeitasPropagadas). Mudança de conteúdo conta como revalidação `alterado`
    e propaga a suspeita aos dependentes; só domínio ou apelidos não revalidam nem propagam."""
    nos, _ = indice(grafo)
    if no_id not in nos:
        raise ErroKG(f"nó não encontrado: {no_id!r}")
    no = nos[no_id]
    exigir_sem_segredos({k: v for k, v in dados.items() if k != "fontes"}, f"nó {no_id}")
    novo = dict(no)
    for campo in ("titulo", "resumo", "detalhes"):
        if dados.get(campo) is not None:
            novo[campo] = dados[campo].strip()
    if dados.get("tags") is not None:
        novo["tags"] = _tags(no.get("tags", []) + _tags(dados["tags"]))
    if dados.get("remover_tags"):
        remover = set(_tags(dados["remover_tags"]))
        novo["tags"] = [t for t in novo.get("tags", []) if t not in remover]
    if dados.get("fontes"):
        for f in dados["fontes"]:
            exigir_sem_segredos(f, f"fonte do nó {no_id}")
        novas = [mod_fontes.normalizar(raiz, f) for f in dados["fontes"]]
        novo["fontes"] = mod_fontes.mesclar(no.get("fontes", []), novas)
    if dados.get("remover_fontes"):
        novo["fontes"] = _remover_fontes(novo.get("fontes", []), dados["remover_fontes"], no_id)
    # Domínio e apelidos são classificação, não conteúdo: mudá-los sozinhos não revalida
    # (spec modelo, "Atualização e mesclagem").
    # "sem domínio" fica gravado como escolha (dominioOrigem 'nenhum'): a inferência não a desfaz depois.
    if dados.get("remover_dominio"):
        novo.pop("dominio", None)
        novo["dominioOrigem"] = "nenhum"
    elif dados.get("dominio"):
        dominio = dados["dominio"].strip()
        # reenviar o mesmo domínio não promove inferido → declarado: só grava quando muda ou o nó não tinha domínio
        if dominio != no.get("dominio"):
            novo["dominio"] = dominio
            novo["dominioOrigem"] = "declarado"
    apelidos = list(no.get("apelidos", [])) + _apelidos(dados.get("apelidos"))
    rejeitados = list(no.get("apelidosRejeitados") or [])
    origem = dict(no.get("apelidosOrigem") or {})
    if dados.get("remover_apelidos"):
        remover = {_chave(a) for a in _apelidos(dados["remover_apelidos"])}
        apelidos = [a for a in apelidos if _chave(a) not in remover]
        # remoção é memória: o termo não volta a ser gerado para este nó (spec modelo, "Apelidos")
        rejeitados = sorted({*rejeitados, *{_chave(a) for a in dados["remover_apelidos"] if isinstance(a, str)}})
    # apelidos automáticos: título anterior (quando muda de verdade) e siglas do título novo
    for apelido, regra in apelidos_mod.gerados(novo["titulo"], titulo_anterior=no.get("titulo"), rejeitados=rejeitados):
        if 2 <= len(apelido.strip()) <= 80 and _chave(apelido) not in {_chave(a) for a in apelidos}:
            apelidos.append(apelido)
            origem[apelido] = regra
    origem = {a: r for a, r in origem.items() if _chave(a) in {_chave(x) for x in apelidos}}
    apelidos = _apelidos(apelidos, novo["titulo"])
    if apelidos:
        novo["apelidos"] = apelidos
    else:
        novo.pop("apelidos", None)
    if origem:
        novo["apelidosOrigem"] = origem
    else:
        novo.pop("apelidosOrigem", None)
    if rejeitados:
        novo["apelidosRejeitados"] = rejeitados
    else:
        novo.pop("apelidosRejeitados", None)
    _validar_campos_no(novo, schema)
    mudou = any(novo.get(k) != no.get(k) for k in (*CAMPOS_EDITAVEIS_NO, "fontes"))
    mudou_classificacao = any(novo.get(k) != no.get(k)
                              for k in ("dominio", "dominioOrigem", "apelidos", "apelidosOrigem", "apelidosRejeitados"))
    if not mudou and not mudou_classificacao:
        return no, False, []
    no.clear()
    no.update(novo)
    propagadas = []
    if mudou:
        agora = agora or ciclo.agora_dt()
        ciclo.revalidar(no, "alterado", schema, agora, por=por, nota=nota or "conteúdo atualizado", sessao=sessao)
        propagadas = ciclo.propagar_suspeita(grafo, no_id, schema, agora, por=por, sessao=sessao, causa="conteúdo atualizado")
    _tocar(no, por, sessao, agora)
    return no, True, propagadas


def _remover_fontes(atuais, remover, no_id):
    """Remove fontes pela referência (tipo, repo, caminho ou url/referência). Sem linhas na referência, remove todas as
    fontes daquele arquivo; com linhas, só a que tem exatamente esse intervalo."""
    def ref(f):
        return (f.get("tipo"), f.get("repo") or None, f.get("caminho"), f.get("url"), f.get("referencia"))

    def linhas(valor):
        if isinstance(valor, str):
            partes = [int(x) for x in valor.split("-")]
            return partes * 2 if len(partes) == 1 else partes
        return list(valor or [])

    def casa(f, alvo):
        return ref(f) == ref(alvo) and (not alvo.get("linhas") or linhas(f.get("linhas")) == linhas(alvo["linhas"]))

    restantes = [f for f in atuais if not any(casa(f, a) for a in remover)]
    faltando = [ref(a) for a in remover if not any(casa(f, a) for f in atuais)]
    if faltando:
        raise ErroKG(f"fonte não encontrada no nó {no_id}: {sorted(map(str, faltando))[0]}")
    if not restantes:
        raise ErroKG(f"o nó {no_id} ficaria sem fontes; acrescente a nova fonte antes de remover a antiga")
    return restantes


def ligar(grafo, origem, tipo, destino, descricao, schema, raiz, proximidade=None,
          fontes=None, agora=None, por=None, nota=None, sessao=None, relatorio=None):
    """Cria ou atualiza a aresta; devolve (aresta, mudou). Uma aresta nova refaz a inferência de domínio dos nós das
    extremidades que ainda não têm domínio (nunca muda o domínio de quem já tem); `relatorio` (dict opcional) recebe
    `dominiosInferidos`: lista de {no, dominio, confianca, motivo}, só para a resposta."""
    nos, arestas = indice(grafo)
    if tipo not in schema["tiposRelacao"]:
        raise ErroKG(
            f"tipo de relação desconhecido: {tipo!r}. Válidos: {', '.join(schema['tiposRelacao'])}"
        )
    for papel, no_id in (("origem", origem), ("destino", destino)):
        if no_id not in nos:
            raise ErroKG(f"{papel} inexistente: {no_id!r}")
    if origem == destino:
        raise ErroKG("uma aresta não pode ligar um nó a ele mesmo")
    descricao = (descricao or "").strip()
    if not descricao:
        raise ErroKG("toda aresta exige 'descricao' explicando por que e como os nós se relacionam")
    if proximidade is None:
        proximidade = schema.get("proximidadePadrao", 0.5)
    try:
        proximidade = float(proximidade)
    except (TypeError, ValueError):
        raise ErroKG(f"proximidade inválida: {proximidade!r}")
    if not 0 <= proximidade <= 1:
        raise ErroKG("proximidade deve estar entre 0 e 1")
    exigir_sem_segredos({"descricao": descricao, "fontes": fontes or []}, f"aresta {origem}->{destino}")
    novas_fontes = [mod_fontes.normalizar(raiz, f) for f in (fontes or [])]
    aid = id_aresta(origem, tipo, destino)
    if aid in arestas:
        aresta = arestas[aid]
        novo = {
            "descricao": descricao,
            "proximidade": proximidade,
            "fontes": mod_fontes.mesclar(aresta.get("fontes", []), novas_fontes),
        }
        if all(aresta.get(k) == v for k, v in novo.items()):
            return aresta, False
        aresta.update(novo)
        ciclo.revalidar(aresta, "alterado", schema, agora, por=por, nota=nota or "relação atualizada", sessao=sessao)
        _tocar(aresta, por, sessao, agora)
        return aresta, True
    aresta = {
        "id": aid, "origem": origem, "destino": destino, "tipo": tipo,
        "descricao": descricao, "proximidade": proximidade,
        "fontes": mod_fontes.mesclar([], novas_fontes),
        "ciclo": ciclo.novo_ciclo(schema, agora),
        "procedencia": _origem_nova(por, sessao),
    }
    grafo["arestas"].append(aresta)
    _completar_dominio(grafo, (origem, destino), schema, agora, por, sessao, relatorio)
    return aresta, True


def _completar_dominio(grafo, ids, schema, agora, por, sessao, relatorio):
    ctx = mod_dominios.Contexto(grafo, schema)
    for no_id in ids:
        no = ctx.nos[no_id]
        if not mod_dominios.elegivel(no):
            continue
        r = mod_dominios.inferir(grafo, no, schema, ctx)
        if not r["dominio"]:
            continue
        aplicar_dominio(no, r["dominio"], "inferido", por, sessao, agora)
        if relatorio is not None:
            relatorio.setdefault("dominiosInferidos", []).append(
                {"no": no_id, **{k: r[k] for k in ("dominio", "confianca", "motivo")}})


def retipar(grafo, aresta_id, novo_tipo, schema, agora=None, por=None, nota=None, sessao=None):
    """Troca o tipo de uma aresta preservando descrição, fontes, proximidade e ciclo (o id muda: inclui o tipo).

    Não revalida: status, divergências e próxima revisão ficam como estavam (uma aresta suspeita continua suspeita);
    só acrescenta ao histórico uma entrada `alterado` com a nota "tipo: <antigo> → <novo>". Falha, sem alterar o grafo, se o tipo
    é desconhecido, se a aresta é obsoleta ou se já existe uma aresta com o id resultante.
    """
    _, arestas = indice(grafo)
    if aresta_id not in arestas:
        raise ErroKG(f"aresta não encontrada: {aresta_id!r}")
    if novo_tipo not in schema["tiposRelacao"]:
        raise ErroKG(f"tipo de relação desconhecido: {novo_tipo!r}. Válidos: {', '.join(schema['tiposRelacao'])}")
    antiga = arestas[aresta_id]
    if antiga["ciclo"]["status"] == "obsoleto":
        raise ErroKG(f"a aresta {aresta_id!r} é obsoleta; recrie-a com 'ligar' em vez de retipá-la")
    if antiga["tipo"] == novo_tipo:
        raise ErroKG(f"a aresta {aresta_id!r} já é do tipo {novo_tipo!r}")
    novo_id = id_aresta(antiga["origem"], novo_tipo, antiga["destino"])
    if novo_id in arestas:
        raise ErroKG(f"já existe a aresta {novo_id!r}; nada foi alterado (remova a duplicata ou mantenha a existente)")
    nova = copy.deepcopy(antiga)
    nova["id"], nova["tipo"] = novo_id, novo_tipo
    texto = f"tipo: {antiga['tipo']} → {novo_tipo}"
    agora = agora or ciclo.agora_dt()
    ciclo.registrar_historico(nova, schema, agora, "alterado", por, f"{texto}; {nota}" if nota else texto, sessao)
    _tocar(nova, por, sessao, agora)
    grafo["arestas"][grafo["arestas"].index(antiga)] = nova
    return nova


# ------------------------------------------------------------------ fusão de nós

TAG_EXTRAIDO = "extraido"  # mesma tag de extracao.TAG (nós e arestas mantidos pela extração estrutural)
RELACAO_FUSAO = "substitui"


def destino_fusao(nos, no_id):
    """Nó final de uma cadeia de fusões (A fundido em B, B fundido em C → C); None se `no_id` não foi fundido."""
    atual, vistos = no_id, {no_id}
    while (nos.get(atual) or {}).get("fundidoEm"):
        atual = nos[atual]["fundidoEm"]
        if atual in vistos:
            break
        vistos.add(atual)
    return atual if atual != no_id else None


def _sem_repetir_fontes(base, extras):
    """Fontes de `base` (preferidas) mais as de `extras` que ainda não estão nela."""
    chaves = {mod_fontes.chave(f) for f in base}
    return list(base) + [f for f in extras if mod_fontes.chave(f) not in chaves]


def _apelidos_fusao(mantido, absorvido, avisos):
    """Apelidos do mantido + título e apelidos do absorvido (sem repetir, sem o título do mantido, até APELIDOS_MAX)."""
    novos = [absorvido["titulo"]] + list(absorvido.get("apelidos", []))
    aceitos = []
    for a in novos:
        if not 2 <= len(" ".join(a.split())) <= 80:
            avisos.append(f"apelido não aproveitado (use de 2 a 80 caracteres): {a!r}")
        else:
            aceitos.append(a)
    todos = _apelidos(list(mantido.get("apelidos", [])) + aceitos, mantido["titulo"])
    if len(todos) > APELIDOS_MAX:
        avisos.extend(f"apelido não aproveitado (máximo {APELIDOS_MAX}): {a!r}" for a in todos[APELIDOS_MAX:])
        todos = todos[:APELIDOS_MAX]
    return todos


def _produzido_pela_extracao(grafo, no):
    return TAG_EXTRAIDO in no.get("tags", []) or any(
        a.get(TAG_EXTRAIDO) for a in grafo["arestas"] if no["id"] in (a["origem"], a["destino"]))


def fundir(grafo, manter, absorver, schema, agora=None, por=None, nota=None, sessao=None):
    """Funde o nó `absorver` no nó `manter` (spec grafo-conhecimento/modelo, "Fusão de nós").

    Redireciona ao mantido as arestas do absorvido (mesclando com equivalentes já existentes, sem duplicar ids),
    mescla fontes, tags e apelidos (o título absorvido vira apelido), marca o absorvido como obsoleto com `fundidoEm`
    e cria a aresta `substitui` do mantido para o absorvido. Conta como revalidação `alterado` do mantido. Toda
    verificação acontece antes de qualquer mudança; o chamador grava numa única transação. O absorvido não é apagado:
    canvases e links antigos continuam resolvendo e `canvas.verificar` os marca como desatualizados.
    """
    nos, arestas = indice(grafo)
    nota = (nota or "").strip() if isinstance(nota, str) else ""
    if manter == absorver:
        raise ErroDSL("FUSAO_MESMO_NO", f"não é possível fundir {manter!r} nele mesmo", "absorver",
                      "Informe dois nós diferentes: kg fundir <manter> <absorver>")
    for papel, nid in (("manter", manter), ("absorver", absorver)):
        if nid not in nos:
            raise ErroDSL("NO_NAO_ENCONTRADO", f"nó a {papel} não encontrado: {nid!r}; nada foi alterado", papel,
                          "Confira o id com kg_buscar")
    for papel, nid in (("manter", manter), ("absorver", absorver)):
        no = nos[nid]
        if no["ciclo"]["status"] == "obsoleto":
            destino = destino_fusao(nos, nid)
            raise ErroDSL("FUSAO_NO_OBSOLETO",
                          f"o nó a {papel} ({nid}) já está obsoleto" + (f" (fundido em {destino})" if destino else "")
                          + "; nada foi alterado", papel,
                          f"Use o nó ativo {destino}" if destino else "Funda apenas nós ativos; reative-o antes com kg_revalidar")
    m, x = nos[manter], nos[absorver]
    if _produzido_pela_extracao(grafo, x):
        raise ErroDSL("FUSAO_NO_EXTRAIDO",
                      f"o nó {absorver} é mantido pela extração estrutural (tag '{TAG_EXTRAIDO}'), que o recriaria; "
                      "nada foi alterado", "absorver",
                      f"Mantenha o nó extraído e absorva o outro nele: kg fundir {absorver} {manter}")
    if RELACAO_FUSAO not in schema["tiposRelacao"]:
        raise ErroKG(f"o schema não tem o tipo de relação '{RELACAO_FUSAO}', exigido pela fusão")
    agora = agora or ciclo.agora_dt()
    texto = f"fusão de {absorver} em {manter}"
    movidas, mescladas, obsoletadas, avisos = [], [], [], []
    aid_fusao = id_aresta(manter, RELACAO_FUSAO, absorver)

    # 1. arestas do absorvido passam ao mantido
    for a in [a for a in grafo["arestas"] if absorver in (a["origem"], a["destino"])]:
        origem = manter if a["origem"] == absorver else a["origem"]
        destino = manter if a["destino"] == absorver else a["destino"]
        if origem == destino:  # aresta entre os dois: perde o sentido depois da fusão
            if a["id"] != aid_fusao and a["ciclo"]["status"] != "obsoleto":
                ciclo.revalidar(a, "invalido", schema, agora, por=por, nota=texto, sessao=sessao)
                _tocar(a, por, sessao, agora)
                obsoletadas.append(a["id"])
            continue
        novo_id = id_aresta(origem, a["tipo"], destino)
        existente = arestas.get(novo_id)
        if existente is None:
            nova = copy.deepcopy(a)
            nova.update(id=novo_id, origem=origem, destino=destino)
            ciclo.registrar_historico(nova, schema, agora, "alterado", por, f"{texto}: redirecionada de {a['id']}", sessao)
            _tocar(nova, por, sessao, agora)
            grafo["arestas"][grafo["arestas"].index(a)] = nova
            del arestas[a["id"]]
            arestas[novo_id] = nova
            movidas.append({"de": a["id"], "para": novo_id})
            continue
        # equivalente já existe: fica uma só (a extraída, senão a ativa, senão a existente), com as fontes das duas
        obsoleta = existente["ciclo"]["status"] == "obsoleto"
        if existente.get(TAG_EXTRAIDO) or not obsoleta or a["ciclo"]["status"] == "obsoleto":
            fica, sai = existente, a
        else:
            fica, sai = a, existente
        fundida = copy.deepcopy(fica)
        fundida.update(id=novo_id, origem=origem, destino=destino)
        fundida["fontes"] = _sem_repetir_fontes(fica.get("fontes", []), sai.get("fontes", []))
        fundida["proximidade"] = max(fica["proximidade"], sai["proximidade"])
        ciclo.registrar_historico(fundida, schema, agora, "alterado", por, f"{texto}: {a['id']} mesclada em {novo_id}", sessao)
        _tocar(fundida, por, sessao, agora)
        posicao = grafo["arestas"].index(existente)
        grafo["arestas"][posicao] = fundida
        grafo["arestas"].remove(a)
        del arestas[a["id"]]
        arestas[novo_id] = fundida
        mescladas.append({"de": a["id"], "para": novo_id})

    # 2. conteúdo de classificação e fontes
    novo = dict(m)
    novo["fontes"] = _sem_repetir_fontes(m.get("fontes", []), x.get("fontes", []))
    novo["tags"] = _tags(list(m.get("tags", [])) + list(x.get("tags", [])))
    apelidos = _apelidos_fusao(m, x, avisos)
    if apelidos:
        novo["apelidos"] = apelidos
    distintos = [d for d in m.get("distintoDe", []) if d != absorver]
    if distintos:
        novo["distintoDe"] = distintos
    else:
        novo.pop("distintoDe", None)
    _validar_campos_no(novo, schema)
    m.clear()
    m.update(novo)
    restantes_x = [d for d in x.get("distintoDe", []) if d != manter]
    if restantes_x:
        x["distintoDe"] = restantes_x
    else:
        x.pop("distintoDe", None)

    # 3. histórico: o mantido conta como alterado; o absorvido fica obsoleto apontando o destino
    resumo_arestas = ", ".join(f"{t['de']} → {t['para']}" for t in movidas + mescladas) or "nenhuma"
    extra = f"; {nota}" if nota else ""
    ciclo.revalidar(m, "alterado", schema, agora, por=por, nota=f"{texto}; arestas movidas: {resumo_arestas}{extra}",
                    sessao=sessao)
    _tocar(m, por, sessao, agora)
    x["fundidoEm"] = manter
    ciclo.revalidar(x, "invalido", schema, agora, por=por, nota=f"fundido em {manter}{extra}", sessao=sessao)
    _tocar(x, por, sessao, agora)

    # 4. aresta substitui (mantido → absorvido)
    substitui, _ = ligar(grafo, manter, RELACAO_FUSAO, absorver,
                         f"{x['titulo']} ({absorver}) registrava o mesmo fato e foi fundido em {manter}.", schema, None,
                         proximidade=0.9, agora=agora, por=por, nota=texto, sessao=sessao)
    return {"mantido": m, "absorvido": x, "arestasMovidas": movidas, "arestasMescladas": mescladas,
            "arestasObsoletas": obsoletadas, "substitui": substitui["id"], "avisos": avisos}


def sugestoes_aresta(grafo, aresta, schema):
    """(sugestoesTipo, aviso) para uma aresta já presente no grafo; calculado, nunca gravado."""
    from . import relacoes

    sugestoes = relacoes.sugerir(grafo, aresta["origem"], aresta["destino"], aresta["descricao"], schema["tiposRelacao"],
                                 ignorar=aresta, excluir=(aresta["tipo"],))
    return sugestoes, relacoes.aviso(aresta, sugestoes)


def obter_item(grafo, item_id):
    nos, arestas = indice(grafo)
    if item_id in nos:
        return "no", nos[item_id]
    if item_id in arestas:
        return "aresta", arestas[item_id]
    raise ErroKG(f"item não encontrado: {item_id!r}")


def revalidar_item(grafo, item_id, resultado, schema, raiz, agora=None, por=None, nota=None, sessao=None):
    """Revalida nó ou aresta, recalcula hashes e propaga a mudança.

    Devolve (item, arestasObsoletas, avisos, suspeitas), com suspeitas = {"propagadas": [...], "retiradas": [...]}:
    nó `alterado`/`invalido` torna suspeitos as arestas e os dependentes (spec ciclo-de-vida); nó `inalterado`
    retira as suspeitas que só existiam por causa dele; `invalido` também marca as arestas do nó como obsoletas."""
    agora = agora or ciclo.agora_dt()
    natureza, item = obter_item(grafo, item_id)
    avisos = []
    if resultado != "invalido":
        atualizadas = []
        for f in item.get("fontes", []):
            if not mod_fontes.eh_local(f):
                atualizadas.append(f)
                continue
            estado, _ = mod_fontes.verificar(raiz, f)
            if estado in ("removida", "indisponivel"):
                avisos.append(f"fonte {estado}: {f.get('repo', '')}:{f['caminho']} (hash mantido)")
                atualizadas.append(f)
                continue
            try:
                atualizadas.append(mod_fontes.normalizar(raiz, f))
            except ErroKG as e:
                avisos.append(f"fonte não revalidada: {e}")
                atualizadas.append(f)
        item["fontes"] = atualizadas
    ciclo.revalidar(item, resultado, schema, agora, por=por, nota=nota, sessao=sessao)
    _tocar(item, por, sessao, agora)
    suspeitas = {"propagadas": [], "retiradas": []}
    if natureza == "no" and resultado in ("alterado", "invalido"):
        # antes de obsoletar as arestas: elas ainda levam aos dependentes, mas não ficam suspeitas (vão virar obsoletas)
        suspeitas["propagadas"] = ciclo.propagar_suspeita(grafo, item_id, schema, agora, por=por, sessao=sessao,
                                                          causa=f"revalidado {resultado}",
                                                          arestas_da_origem=resultado != "invalido")
    elif natureza == "no" and resultado == "inalterado":
        suspeitas["retiradas"] = ciclo.retirar_suspeita(grafo, item_id)
    propagadas = []
    if resultado == "invalido" and natureza == "no":
        for a in grafo["arestas"]:
            if item_id in (a["origem"], a["destino"]) and a["ciclo"]["status"] != "obsoleto":
                ciclo.revalidar(a, "invalido", schema, agora, por=por, nota=f"propagado de {item_id}", sessao=sessao)
                _tocar(a, por, sessao, agora)
                propagadas.append(a["id"])
    return item, propagadas, avisos, suspeitas


def graus(grafo):
    g = {n["id"]: 0 for n in grafo["nos"]}
    for a in grafo["arestas"]:
        for ext in (a["origem"], a["destino"]):
            if ext in g:
                g[ext] += 1
    return g


def validar_grafo(grafo, schema):
    """Retorna (erros, avisos) da validação completa de integridade."""
    erros, avisos = erros_sinonimos(schema) + ciclo.erros_config_propagacao(schema) + medicoes.erros_grafo(grafo, schema), []
    ids = {i.get("id") for i in grafo.get("nos", []) + grafo.get("arestas", [])}
    for campo in ("versaoEsquema", "nos", "arestas"):
        if campo not in grafo:
            erros.append(f"campo de topo ausente: {campo}")
    vistos = set()
    for no in grafo.get("nos", []):
        nid = no.get("id")
        if nid in vistos:
            erros.append(f"id de nó duplicado: {nid}")
        vistos.add(nid)
        try:
            _validar_campos_no(no, schema)
        except ErroKG as e:
            erros.append(f"nó {nid}: {e}")
        erros.extend(_validar_ciclo(no, schema, f"nó {nid}", ids))
        erros.extend(_validar_fontes(no, f"nó {nid}"))
        _validar_origem(no, f"nó {nid}", erros, avisos)
        for campo, tipo in varrer(no):
            avisos.append(f"nó {nid}: possível segredo no campo '{campo}' ({tipo}); confirme que o cliente autorizou guardá-lo")
    vistos_a = set()
    for a in grafo.get("arestas", []):
        aid = a.get("id")
        rot = f"aresta {aid}"
        if aid in vistos_a:
            erros.append(f"id de aresta duplicado: {aid}")
        vistos_a.add(aid)
        if aid != id_aresta(a.get("origem"), a.get("tipo"), a.get("destino")):
            erros.append(f"{rot}: id não corresponde a origem|tipo|destino")
        for papel in ("origem", "destino"):
            if a.get(papel) not in vistos:
                erros.append(f"{rot}: {papel} ausente ({a.get(papel)})")
        if a.get("tipo") not in schema["tiposRelacao"]:
            erros.append(f"{rot}: tipo de relação desconhecido ({a.get('tipo')})")
        if not (a.get("descricao") or "").strip():
            erros.append(f"{rot}: descrição vazia")
        p = a.get("proximidade")
        if not isinstance(p, (int, float)) or not 0 <= p <= 1:
            erros.append(f"{rot}: proximidade fora de [0,1]")
        erros.extend(_validar_ciclo(a, schema, rot, ids))
        erros.extend(_validar_fontes(a, rot))
        _validar_origem(a, rot, erros, avisos)
        for campo, tipo in varrer(a):
            avisos.append(f"{rot}: possível segredo no campo '{campo}' ({tipo}); confirme que o cliente autorizou guardá-lo")
    for no in grafo.get("nos", []):
        _validar_fusao_distincao(no, vistos, erros, avisos)
    if dominios(schema):
        for no in grafo.get("nos", []):
            if no.get("tipo") == "servico" and not no.get("dominio") and no.get("dominioOrigem") != "nenhum":
                avisos.append(f"serviço sem domínio: {no.get('id')} — classifique com 'kg atualizar-no --dominio'")
    for repo, n in sorted(mod_dominios.repos_sem_mapa(grafo, schema).items()):
        avisos.append(f"repositório sem domínio mapeado: {repo} ({n} nós) — acrescente-o a 'repos' de um domínio no schema.json")
    for nid, g in graus(grafo).items():
        if g == 0:
            avisos.append(f"nó ilhado (sem arestas): {nid} — ligue-o com 'kg ligar'")
    from . import tarefas  # registro de tarefas e `consolidadoEm` (spec grafo-conhecimento/consolidacao)

    erros_t, avisos_t = tarefas.erros_registro(grafo)
    return erros + erros_t, avisos + avisos_t


def _validar_fusao_distincao(no, ids, erros, avisos):
    """`fundidoEm` aponta um nó existente (e o fundido é obsoleto); `distintoDe` é uma lista de ids existentes."""
    rot = f"nó {no.get('id')}"
    if "fundidoEm" in no:
        alvo = no["fundidoEm"]
        if not isinstance(alvo, str) or alvo not in ids or alvo == no.get("id"):
            erros.append(f"{rot}: 'fundidoEm' aponta um nó inexistente ({alvo!r})")
        elif (no.get("ciclo") or {}).get("status") != "obsoleto":
            avisos.append(f"{rot}: fundido em {alvo} mas não está obsoleto")
    if "distintoDe" in no:
        lista = no["distintoDe"]
        if not isinstance(lista, list) or not all(isinstance(d, str) for d in lista):
            erros.append(f"{rot}: 'distintoDe' deve ser uma lista de ids")
        else:
            for d in lista:
                if d not in ids:
                    avisos.append(f"{rot}: 'distintoDe' cita um nó inexistente ({d})")


def _validar_origem(item, rot, erros, avisos):
    """Proveniência: ausente é aviso (dados anteriores à autoria; 'kg manutencao' completa); malformada é erro.
    'desconhecido' é aceito como autor (itens migrados)."""
    campo = campo_origem(item)
    if campo not in item:
        avisos.append(f"{rot}: sem '{campo}' (autoria) — rode 'kg manutencao' para completar")
        return
    o = item[campo]
    if not isinstance(o, dict):
        erros.append(f"{rot}: '{campo}' deve ser um objeto")
        return
    if not isinstance(o.get("criadoPor"), str) or not o["criadoPor"].strip():
        erros.append(f"{rot}: '{campo}' sem 'criadoPor'")
    for k in ("sessao", "atualizadoPor", "atualizadoEm", "sessaoAtualizacao"):
        if k in o and (not isinstance(o[k], str) or not o[k].strip()):
            erros.append(f"{rot}: '{campo}.{k}' deve ser um texto não vazio")
    if isinstance(o.get("atualizadoEm"), str) and o["atualizadoEm"].strip():
        try:
            ciclo.parse_data(o["atualizadoEm"])
        except ErroKG as e:
            erros.append(f"{rot}: '{campo}.atualizadoEm': {e}")


def _validar_fontes(item, rot):
    erros = []
    for f in item.get("fontes", []):
        if f.get("tipo") not in mod_fontes.TIPOS:
            erros.append(f"{rot}: fonte com tipo inválido ({f.get('tipo')})")
        elif mod_fontes.eh_local(f) and "hash" not in f:
            erros.append(f"{rot}: fonte local sem hash ({f.get('caminho')})")
    return erros


def _validar_ciclo(item, schema, rot, ids=None):
    c = item.get("ciclo")
    if not isinstance(c, dict):
        return [f"{rot}: bloco 'ciclo' ausente"]
    erros = []
    for campo in ("criadoEm", "validadoEm", "proximaRevisao", "nivel", "sequenciaEstavel",
                  "revisoes", "status", "historico"):
        if campo not in c:
            erros.append(f"{rot}: ciclo sem '{campo}'")
    if erros:
        return erros
    if c["status"] not in ciclo.STATUS:
        erros.append(f"{rot}: status inválido ({c['status']})")
    if not (isinstance(c["nivel"], int) and 0 <= c["nivel"] <= ciclo.nivel_maximo(schema)):
        erros.append(f"{rot}: nível fora da faixa ({c['nivel']})")
    if len(c["historico"]) > schema["ciclo"]["historicoMaximo"]:
        erros.append(f"{rot}: histórico acima do máximo")
    if "suspeitoPor" in c:
        erros.extend(_erros_suspeito_por(c["suspeitoPor"], rot, ids))
    if "statusAntesSuspeita" in c and c["statusAntesSuspeita"] not in ciclo.STATUS:
        erros.append(f"{rot}: 'ciclo.statusAntesSuspeita' inválido ({c['statusAntesSuspeita']!r})")
    try:
        if ciclo.parse_data(c["validadoEm"]) < ciclo.parse_data(c["criadoEm"]):
            erros.append(f"{rot}: validadoEm anterior a criadoEm")
        ciclo.parse_data(c["proximaRevisao"])
    except ErroKG as e:
        erros.append(f"{rot}: {e}")
    return erros


def _erros_suspeito_por(lista, rot, ids):
    """`ciclo.suspeitoPor`: lista de {id (item existente), causa, em, por?, sessao?}, sem origem repetida."""
    campo = f"{rot}: 'ciclo.suspeitoPor'"
    if not isinstance(lista, list):
        return [f"{campo} deve ser uma lista de {{id, causa, em}}"]
    erros, vistos = [], set()
    for i, e in enumerate(lista):
        if not isinstance(e, dict) or not isinstance(e.get("id"), str) or not e["id"]:
            erros.append(f"{campo}[{i}] deve ser um objeto com 'id', 'causa' e 'em'")
            continue
        if ids is not None and e["id"] not in ids:
            erros.append(f"{campo}[{i}] cita item inexistente ({e['id']})")
        if e["id"] in vistos:
            erros.append(f"{campo}[{i}]: origem repetida ({e['id']})")
        vistos.add(e["id"])
        if e.get("causa") not in ciclo.CAUSAS_PROPAGACAO:
            erros.append(f"{campo}[{i}]: causa inválida ({e.get('causa')!r}); use {', '.join(ciclo.CAUSAS_PROPAGACAO)}")
        try:
            ciclo.parse_data(e.get("em"))
        except ErroKG as x:
            erros.append(f"{campo}[{i}].em: {x}")
        for k in ("por", "sessao"):
            if k in e and (not isinstance(e[k], str) or not e[k].strip()):
                erros.append(f"{campo}[{i}].{k} deve ser um texto não vazio")
    return erros
