"""Extração estrutural: endpoints, tabelas e eventos lidos do código e mantidos no grafo.

Os extratores (um módulo cada) só leem arquivos e devolvem `Item`s; esta orquestração é a única que toca no grafo:
cria ou atualiza os nós (tag `extraido`), liga o serviço dono a cada item, relocaliza fontes que se moveram e marca
como obsoleto o que sumiu do código — ou como suspeito, quando o extrator não pode afirmar que sumiu (itens não
interpretados ou dependência ausente no repositório): incerteza nunca obsoleta. Nós sem a tag `extraido` (escritos ou adotados por agentes) nunca têm título,
resumo, detalhes ou fontes reescritos; só ganham a fonte e as arestas que faltam.
"""

import copy
import json
import re

from .. import ErroKG, armazenamento, ciclo, fontes as mod_fontes, modelo
from ..segredos import detectar
from ._contrato import ErroExtracao, Item, NaoInterpretado, id_seguro
from . import migracoes_sql, rotas_go, topicos_kafka

__all__ = ["ErroExtracao", "Item", "NaoInterpretado", "id_seguro", "EXTRATORES", "configuracao", "executar", "situacao"]

EXTRATORES = {m.NOME: m for m in (rotas_go, migracoes_sql, topicos_kafka)}
EXTRATOR_DO_TIPO = {m.TIPO_NO: m.NOME for m in EXTRATORES.values()}
TAG = "extraido"
NOTA = "extração automática"
NOTA_SUMIU = "não encontrado na extração"
NOTA_PONTA = "nó de destino/origem não encontrado na extração"
POR_PADRAO = "kg extrair"
PROXIMIDADE = 0.7
IGNORAR_PADRAO = ["*_test.go", "vendor/", "mocks/", "testdata/", "node_modules/", ".*/", "_*/", "*.down.sql"]
DIAS_AVISO = 30
ARQUIVO_ESTADO = "extracao.json"
ROTULOS = {"expoe": "Exposta por", "persiste-em": "Persistida por", "publica": "Publicado por",
           "consome": "Consumido por", "relacionado-a": "Declarado em"}
DICA_CONFIGURAR = (
    'Acrescente ao schema.json dos dados: "extracao": {"extratores": ["rotas-go", "migracoes-sql", "topicos-kafka"], '
    '"repos": ["<repo>"]} — cada repo precisa de um nó servico:<repo> no grafo; opcionais: "ignorar" (padrões de '
    'arquivo) e "opcoes" por extrator.')


# ------------------------------------------------------------------ configuração

def _invalida(caminho, mensagem, dica=""):
    raise ErroExtracao("EXTRACAO_CONFIG_INVALIDA", mensagem, caminho, dica)


def _lista_textos(valor, caminho, vazia=True):
    if not isinstance(valor, list) or not all(isinstance(v, str) and v.strip() for v in valor):
        _invalida(caminho, "deve ser uma lista de textos não vazios")
    if not vazia and not valor:
        _invalida(caminho, "não pode ser vazia")
    if len(set(valor)) != len(valor):
        _invalida(caminho, "tem itens repetidos")
    return list(valor)


def _extratores(valor, caminho):
    nomes = _lista_textos(valor, caminho, vazia=False)
    for i, n in enumerate(nomes):
        if n not in EXTRATORES:
            _invalida(f"{caminho}[{i}]", f"extrator desconhecido: {n!r}", f"Conhecidos: {', '.join(EXTRATORES)}")
    return nomes


def configuracao(schema):
    """Configuração normalizada de `extracao` no schema, ou None sem a seção. Erros: EXTRACAO_CONFIG_INVALIDA."""
    bruto = schema.get("extracao")
    if bruto is None:
        return None
    if not isinstance(bruto, dict):
        _invalida("extracao", "deve ser um objeto", DICA_CONFIGURAR)
    extras = set(bruto) - {"extratores", "repos", "ignorar", "opcoes"}
    if extras:
        _invalida(f"extracao.{sorted(extras)[0]}", "campo desconhecido", "Campos: extratores, repos, ignorar, opcoes")
    if "extratores" not in bruto or "repos" not in bruto:
        _invalida("extracao", "exige 'extratores' e 'repos'", DICA_CONFIGURAR)
    extratores = _extratores(bruto["extratores"], "extracao.extratores")
    for nome in extratores:
        m = EXTRATORES[nome]
        if m.TIPO_NO not in schema.get("tiposNo", []):
            _invalida("extracao.extratores", f"o extrator {nome} cria nós '{m.TIPO_NO}', ausente em tiposNo do schema")
        for r in m.RELACOES:
            if r not in schema.get("tiposRelacao", []):
                _invalida("extracao.extratores", f"o extrator {nome} usa a relação '{r}', ausente em tiposRelacao do schema")
    ignorar = IGNORAR_PADRAO + [p for p in _lista_textos(bruto.get("ignorar", []), "extracao.ignorar")
                                if p not in IGNORAR_PADRAO]
    opcoes = bruto.get("opcoes", {})
    if not isinstance(opcoes, dict):
        _invalida("extracao.opcoes", "deve ser um objeto com uma entrada por extrator")
    for nome, ops in opcoes.items():
        cam = f"extracao.opcoes.{nome}"
        if nome not in EXTRATORES:
            _invalida(cam, f"extrator desconhecido: {nome!r}", f"Conhecidos: {', '.join(EXTRATORES)}")
        if not isinstance(ops, dict):
            _invalida(cam, "deve ser um objeto")
        aceitas = EXTRATORES[nome].OPCOES
        for chave, valor in ops.items():
            if chave not in aceitas:
                _invalida(f"{cam}.{chave}", "opção desconhecida", f"Opções de {nome}: {', '.join(aceitas) or '(nenhuma)'}")
            if aceitas[chave] == "lista":
                _lista_textos(valor, f"{cam}.{chave}")
            elif aceitas[chave] == "regex":
                if not isinstance(valor, str):
                    _invalida(f"{cam}.{chave}", "deve ser uma expressão regular (texto)")
                try:
                    re.compile(valor)
                except re.error as e:
                    _invalida(f"{cam}.{chave}", f"expressão regular inválida: {e}")
    if not isinstance(bruto["repos"], list) or not bruto["repos"]:
        _invalida("extracao.repos", "deve ser uma lista não vazia de repositórios", DICA_CONFIGURAR)
    repos, vistos, servicos = [], set(), {}
    for i, r in enumerate(bruto["repos"]):
        cam = f"extracao.repos[{i}]"
        if isinstance(r, str):
            r = {"repo": r}
        if not isinstance(r, dict) or not isinstance(r.get("repo"), str) or not r["repo"].strip():
            _invalida(cam, "deve ser o nome do repositório ou {\"repo\": ..., \"servico\"?: ..., \"extratores\"?: [...]}")
        extras = set(r) - {"repo", "servico", "extratores", "ignorar"}
        if extras:
            _invalida(f"{cam}.{sorted(extras)[0]}", "campo desconhecido", "Campos: repo, servico, extratores, ignorar")
        if "/" in r["repo"] or r["repo"].startswith("."):
            _invalida(f"{cam}.repo", f"nome de repositório inválido: {r['repo']!r}", "Use o nome do diretório do repositório")
        if r["repo"] in vistos:
            _invalida(cam, f"repositório repetido: {r['repo']}")
        vistos.add(r["repo"])
        servico = r.get("servico") or f"servico:{modelo.slugificar(r['repo'])}"
        if not isinstance(servico, str) or not servico.startswith("servico:"):
            _invalida(f"{cam}.servico", "deve ser um id servico:<slug>")
        if servico in servicos:
            _invalida(f"{cam}.servico", f"o serviço {servico} já é dono de {servicos[servico]}",
                      "Cada repositório precisa de um serviço próprio: a extração obsoleta o que um repo não produz, "
                      "e dois repos no mesmo serviço se apagariam")
        servicos[servico] = r["repo"]
        proprios = _extratores(r["extratores"], f"{cam}.extratores") if "extratores" in r else extratores
        fora = [n for n in proprios if n not in extratores]
        if fora:
            _invalida(f"{cam}.extratores", f"extrator {fora[0]} não está em extracao.extratores")
        extra_ign = _lista_textos(r.get("ignorar", []), f"{cam}.ignorar")
        repos.append({"repo": r["repo"], "servico": servico, "extratores": proprios,
                      "ignorar": ignorar + [p for p in extra_ign if p not in ignorar]})
    for nome, ops in opcoes.items():
        for i, r in enumerate(ops.get("constantesDe", [])):
            if "/" in r or r.startswith("."):
                _invalida(f"extracao.opcoes.{nome}.constantesDe[{i}]", f"nome de repositório inválido: {r!r}")
    return {"extratores": extratores, "repos": repos, "ignorar": ignorar, "opcoes": opcoes}


# ------------------------------------------------------------------ fontes

def _commit(raiz, repo, cache):
    if repo not in cache:
        cache[repo] = mod_fontes.commit_head(mod_fontes.dir_repo(raiz, {"tipo": "codigo", "repo": repo}))
    return cache[repo]


def _fonte(raiz, repo, repo_dir, item, cache_linhas, cache_commit):
    caminho = repo_dir / item.caminho
    linhas = cache_linhas.get(caminho)
    if linhas is None:
        linhas = cache_linhas[caminho] = caminho.read_text(encoding="utf-8", errors="replace").splitlines()
    ini, fim = item.linhas
    f = {"tipo": "codigo", "repo": repo, "caminho": item.caminho, "linhas": [ini, fim],
         "hash": mod_fontes.hash_bloco(linhas[ini - 1:fim])}
    commit = _commit(raiz, repo, cache_commit)
    if commit:
        f["commit"] = commit
    return f


def _assinatura(f):
    return (f.get("tipo"), f.get("repo"), f.get("caminho"), tuple(f.get("linhas") or ()), f.get("hash"),
            f.get("url"), f.get("referencia"))


def _reconciliar(atuais, novas, repo):
    """Troca as fontes de código do `repo` pelas `novas`, reaproveitando as que não mudaram (commit preservado).

    Devolve (fontes, mudou_conteudo, relocalizou). Uma fonte com o mesmo arquivo e hash em outra linha é relocalizada.
    """
    do_repo = [f for f in atuais if f.get("tipo") == "codigo" and f.get("repo") == repo]
    outras = [f for f in atuais if not (f.get("tipo") == "codigo" and f.get("repo") == repo)]
    livres = list(do_repo)
    resultado, mudou, relocalizou = [], False, False
    for n in novas:
        igual = next((f for f in livres if _assinatura(f) == _assinatura(n)), None)
        if igual is not None:
            livres.remove(igual)
            resultado.append(igual)
            continue
        movida = next((f for f in livres if f.get("caminho") == n["caminho"] and f.get("hash") == n["hash"]), None)
        if movida is not None:
            livres.remove(movida)
            resultado.append(dict(movida, linhas=n["linhas"], **({"commit": n["commit"]} if n.get("commit") else {})))
            relocalizou = True
            continue
        resultado.append(n)
        mudou = True
    if livres:
        mudou = True
    if not mudou and not relocalizou and sorted(map(_assinatura, do_repo)) == sorted(map(_assinatura, resultado)):
        return atuais, False, False
    # ordem canônica para que a reexecução compare igual
    chave = lambda f: (f.get("repo") or "", f.get("caminho") or "", tuple(f.get("linhas") or ()))  # noqa: E731
    return outras + sorted(resultado, key=chave), mudou, relocalizou


def _mesmo_conjunto(a, b):
    return sorted(map(_assinatura, a)) == sorted(map(_assinatura, b))


# ------------------------------------------------------------------ escrita no grafo

def _criar(item, schema, agora, autoria):
    """Ciclo, proveniência (`origem` nos nós, `procedencia` nas arestas) e a nota "extração automática"."""
    item["ciclo"] = ciclo.novo_ciclo(schema, agora)
    item[modelo.campo_origem(item)] = modelo.origem_nova(autoria["por"], autoria["sessao"])
    ciclo.registrar_historico(item, schema, agora, "criado", autoria["por"], NOTA, autoria["sessao"])


def _tocar(item, agora, autoria):
    modelo.tocar(item, autoria["por"], autoria["sessao"], agora)


def _revalidar(item, resultado, schema, agora, autoria, nota):
    """`ciclo.revalidar` com autor e sessão no histórico e na proveniência."""
    ciclo.revalidar(item, resultado, schema, agora, por=autoria["por"], nota=nota, sessao=autoria["sessao"])
    _tocar(item, agora, autoria)


def _suspeitar(item, divergencia, agora, autoria):
    """Marca suspeito (o agente revalida na leitura) sem mexer de novo no que já está assim."""
    c = item["ciclo"]
    if c["status"] == "suspeito" and c.get("divergencias") == [divergencia]:
        return False
    ciclo.marcar_suspeito(item, [divergencia], agora)
    _tocar(item, agora, autoria)
    return True


def _truncar(texto, maximo):
    if len(texto) <= maximo:
        return texto
    return texto[: maximo - 1].rsplit(" ", 1)[0].rstrip(",;:") + "…"


def _resumo(base, destino, arestas, maximo):
    """Resumo do nó: o texto do extrator mais os serviços ligados pelas arestas extraídas ativas."""
    grupos = {}
    for a in arestas:
        if a["destino"] == destino and a.get(TAG) and a["ciclo"]["status"] != "obsoleto" and a["tipo"] in ROTULOS:
            grupos.setdefault(a["tipo"], []).append(a["origem"].split(":", 1)[1])
    partes = [f"{ROTULOS[t]}: {', '.join(sorted(grupos[t]))}." for t in ROTULOS if t in grupos]
    return _truncar(" ".join([base] + partes), maximo)


PRIORIDADE_DOMINIO = ("publica", "expoe", "persiste-em", "consome", "relacionado-a")


def _herdar_dominio(no, dono):
    """Copia do serviço dono o domínio e o `dominioOrigem` (para o desconto "inferido vale metade" da inferência valer
    também para os extraídos). Devolve True se algo mudou."""
    antes = (no.get("dominio"), no.get("dominioOrigem"))
    no["dominio"] = dono["dominio"]
    if dono.get("dominioOrigem"):
        no["dominioOrigem"] = dono["dominioOrigem"]
    else:
        no.pop("dominioOrigem", None)
    return antes != (no.get("dominio"), no.get("dominioOrigem"))


def _ajustar_dominio(no, arestas, nos):
    """Domínio (e origem do domínio) do nó extraído = o do serviço dono (para eventos, quem publica antes de quem consome
    ou declara).

    Devolve True se mudou. Sem serviço classificado, mantém o domínio atual."""
    donos = {}
    for a in arestas:
        if a["destino"] == no["id"] and a.get(TAG) and a["ciclo"]["status"] != "obsoleto":
            donos.setdefault(a["tipo"], []).append(a["origem"])
    for tipo in PRIORIDADE_DOMINIO:
        for origem in sorted(donos.get(tipo, [])):
            dono = nos.get(origem) or {}
            if dono.get("dominio"):
                return _herdar_dominio(no, dono)
    return False


def _base(resumo):
    """Parte do resumo escrita pelo extrator (antes de "Publicado por: …" e afins)."""
    cortes = [i for i in (resumo.find(f" {r}:") for r in ROTULOS.values()) if i >= 0]
    return resumo[:min(cortes)] if cortes else resumo


def _obsoletar(grafo, item, schema, agora, autoria, nota):
    _revalidar(item, "invalido", schema, agora, autoria, nota)


def _mesclar_repo(grafo, schema, raiz, cfg_repo, itens, agora, autoria, rel, ctx):
    repo, servico_id = cfg_repo["repo"], cfg_repo["servico"]
    nos, arestas = modelo.indice(grafo)
    servico = nos[servico_id]
    maximo = schema["resumoMaximo"]
    por_chave = {}
    for it in itens:
        por_chave.setdefault(it.chave, []).append(it)
    antes = {}  # id → (titulo, resumo, fontes, status) antes desta execução, para decidir o que mudou
    tocados = []

    def guardar(no):
        if no["id"] not in antes:
            antes[no["id"]] = (no["titulo"], no["resumo"], copy.deepcopy(no.get("fontes", [])), no["ciclo"]["status"])
            tocados.append(no["id"])

    arestas_produzidas = set()
    for chave in sorted(por_chave):
        grupo = por_chave[chave]
        primeiro = grupo[0]
        vistas, novas = set(), []
        for it in grupo:
            k = (it.caminho, tuple(it.linhas))
            if k not in vistas:
                vistas.add(k)
                novas.append(_fonte(raiz, repo, ctx["repo_dir"], it, ctx["linhas"], ctx["commits"]))
        achado = next((t for it in grupo for t in (it.titulo, it.resumo, it.descricao) if detectar(t)), None)
        if achado or not modelo.ID_NO.match(chave):
            rel["naoInterpretados"].append(NaoInterpretado(
                primeiro.extrator, primeiro.caminho, primeiro.linhas[0], primeiro.titulo,
                "possível segredo no texto extraído" if achado else f"id inválido: {chave}").como_dict())
            continue
        no = nos.get(chave)
        if no is None:
            no = {"id": chave, "tipo": primeiro.tipo, "titulo": primeiro.titulo,
                  "resumo": _truncar(primeiro.resumo, maximo), "tags": [TAG], "fontes": novas}
            if servico.get("dominio"):
                _herdar_dominio(no, servico)
            try:
                modelo.validar_campos_no(no, schema)
            except ErroKG as e:
                rel["naoInterpretados"].append(NaoInterpretado(
                    primeiro.extrator, primeiro.caminho, primeiro.linhas[0], primeiro.titulo, f"nó inválido: {e}").como_dict())
                continue
            _criar(no, schema, agora, autoria)
            grafo["nos"].append(no)
            nos[chave] = no
            rel["criados"].append(chave)
            ctx["criados"].add(chave)
        elif TAG in no.get("tags", []):
            guardar(no)
            no["titulo"] = primeiro.titulo
            no["fontes"], _, _ = _reconciliar(no.get("fontes", []), novas, repo)
            if not no.get("dominio") and servico.get("dominio"):
                _herdar_dominio(no, servico)
        else:
            # nó de agente: só acrescenta a fonte de um arquivo que ele ainda não cita
            citados = {(f.get("repo"), f.get("caminho")) for f in no.get("fontes", []) if f.get("tipo") == "codigo"}
            faltam = [f for f in novas if (repo, f["caminho"]) not in citados]
            if faltam:
                no["fontes"] = no.get("fontes", []) + faltam
                _tocar(no, agora, autoria)
                rel["atualizados"].append(chave)

        # arestas serviço → item, uma por relação
        relacoes = {}
        for it in grupo:
            if it.relacao:
                relacoes.setdefault(it.relacao, []).append(it)
        if "relacionado-a" in relacoes and ({"publica", "consome"} & set(relacoes)):
            del relacoes["relacionado-a"]  # quem publica ou consome já está ligado pelo uso
        for relacao in sorted(relacoes):
            sub = relacoes[relacao]
            aid = modelo.id_aresta(servico_id, relacao, chave)
            arestas_produzidas.add(aid)
            fontes_a = [f for f in novas if any((it.caminho, tuple(it.linhas)) == (f["caminho"], tuple(f["linhas"]))
                                                for it in sub)]
            descricao = sub[0].descricao if len(sub) == 1 else f"{sub[0].descricao[:-1]} e em mais {len(sub) - 1} ponto(s)."
            a = arestas.get(aid)
            if a is None:
                a = {"id": aid, "origem": servico_id, "destino": chave, "tipo": relacao, "descricao": descricao,
                     "proximidade": PROXIMIDADE, "fontes": fontes_a, TAG: True}
                _criar(a, schema, agora, autoria)
                grafo["arestas"].append(a)
                arestas[aid] = a
                rel["arestas"].append(aid)
            elif a.get(TAG):
                fontes_n, mudou, relocalizou = _reconciliar(a.get("fontes", []), fontes_a, repo)
                reativar = a["ciclo"]["status"] in ("obsoleto", "suspeito")
                a["fontes"] = fontes_n
                if mudou or reativar or a["descricao"] != descricao:
                    a["descricao"] = descricao
                    _revalidar(a, "alterado", schema, agora, autoria, NOTA)
                    rel["atualizados"].append(aid)
                elif relocalizou:
                    _tocar(a, agora, autoria)
                    rel["relocalizados"].append(aid)
            # aresta escrita por agente com o mesmo id: intocada

    # o que sumiu do código deste repositório — só o que pertence a um extrator ativo nele; com incerteza
    # (itens não interpretados ou dependência ausente), suspeito em vez de obsoleto
    ativos, incertos = set(cfg_repo["extratores"]), ctx["incertos"]
    adiados = set()

    def extrator_de(no_id):
        return EXTRATOR_DO_TIPO.get(no_id.split(":", 1)[0])

    def adiar(item, motivo):
        _suspeitar(item, f"{NOTA_SUMIU} em {repo}, mas {motivo}; confira no código", agora, autoria)
        adiados.add(item["id"])
        rel["obsolescenciaAdiada"].append(item["id"])

    for a in grafo["arestas"]:
        if not (a.get(TAG) and a["origem"] == servico_id and a["id"] not in arestas_produzidas
                and a["ciclo"]["status"] != "obsoleto"):
            continue
        ext = extrator_de(a["destino"])
        if ext not in ativos:
            continue
        if ext in incertos:
            adiar(a, incertos[ext])
            continue
        _obsoletar(grafo, a, schema, agora, autoria, NOTA_SUMIU)
        rel["obsoletos"].append(a["id"])
        if a["destino"] in nos and TAG in nos[a["destino"]].get("tags", []):
            guardar(nos[a["destino"]])
    for no in list(grafo["nos"]):
        if no["id"] in por_chave or TAG not in no.get("tags", []) or no["ciclo"]["status"] == "obsoleto":
            continue
        if not any(f.get("tipo") == "codigo" and f.get("repo") == repo for f in no.get("fontes", [])):
            continue
        ext = extrator_de(no["id"])
        if ext not in ativos:
            continue
        restantes = [f for f in no["fontes"] if not (f.get("tipo") == "codigo" and f.get("repo") == repo)]
        outro_produz = any(f.get("tipo") == "codigo" and f.get("repo") in ctx["repos_config"] for f in restantes)
        if ext in incertos:
            if not outro_produz:
                adiar(no, incertos[ext])
            continue  # mantém as fontes deste repositório até ter certeza
        guardar(no)
        if outro_produz:
            no["fontes"] = restantes  # outro repositório ainda produz o item (revalidado adiante como alterado)
            continue
        _obsoletar(grafo, no, schema, agora, autoria, NOTA_SUMIU)
        rel["obsoletos"].append(no["id"])
        for a in grafo["arestas"]:
            if no["id"] not in (a["origem"], a["destino"]) or a["ciclo"]["status"] == "obsoleto":
                continue
            if a.get(TAG):
                _obsoletar(grafo, a, schema, agora, autoria, f"propagado de {no['id']}")
                rel["obsoletos"].append(a["id"])
            else:  # aresta de agente: não obsoleta nem reativa sozinha; o agente revalida
                _suspeitar(a, f"{NOTA_PONTA}: {no['id']}", agora, autoria)
                rel["suspeitos"].append(a["id"])

    # resumo a partir das arestas e decisão sobre o que mudou
    for chave in sorted(ctx["criados"] & set(por_chave)):
        no = nos[chave]
        no["resumo"] = _resumo(_truncar(por_chave[chave][0].resumo, maximo), chave, grafo["arestas"], maximo)
        _ajustar_dominio(no, grafo["arestas"], nos)
    for nid in tocados:
        no = nos[nid]
        titulo, resumo, fontes_antes, status = antes[nid]
        if (no["ciclo"]["status"] == "obsoleto" and status != "obsoleto") or nid in adiados:
            continue  # já registrado como obsoleto ou suspeito
        dominio_mudou = _ajustar_dominio(no, grafo["arestas"], nos) and nid not in ctx["criados"]
        if nid in por_chave:
            no["resumo"] = _resumo(_truncar(por_chave[nid][0].resumo, maximo), nid, grafo["arestas"], maximo)
        else:
            no["resumo"] = _resumo(_base(no["resumo"]), nid, grafo["arestas"], maximo)
        mudou = (no["titulo"], no["resumo"]) != (titulo, resumo) or status in ("obsoleto", "suspeito")
        conteudo_fontes = not _mesmo_conjunto(
            [dict(f, linhas=None) for f in fontes_antes], [dict(f, linhas=None) for f in no["fontes"]])
        if nid in ctx["criados"]:
            continue  # criado nesta mesma execução (por outro repositório): não é uma revisão
        if mudou or conteudo_fontes:
            modelo.validar_campos_no(no, schema)
            _revalidar(no, "alterado", schema, agora, autoria, NOTA)
            rel["atualizados"].append(nid)
            continue
        if not _mesmo_conjunto(fontes_antes, no["fontes"]):
            rel["relocalizados"].append(nid)
        else:
            no["fontes"] = fontes_antes  # mesmas fontes: preserva a ordem gravada
        if dominio_mudou:
            rel["atualizados"].append(nid)  # classificação: não revalida, mas registra quem mudou
        if dominio_mudou or not _mesmo_conjunto(fontes_antes, no["fontes"]):
            _tocar(no, agora, autoria)


CHAVES_RELATORIO = ("criados", "atualizados", "relocalizados", "obsoletos", "obsolescenciaAdiada", "suspeitos",
                    "arestas", "naoInterpretados")


def _relatorio_repo():
    return {"itens": 0, **{k: [] for k in CHAVES_RELATORIO}, "dependenciasAusentes": []}


def _extrair_repo(raiz, cfg, cfg_repo, cache):
    """Roda os extratores ativos do repositório. Devolve (dir, itens, naoInterpretados, ausentes, incertos):
    `ausentes` = {dependência: diretório} não encontrados; `incertos` = {extrator: motivo} para os extratores que não
    podem afirmar que um item sumiu."""
    repo_dir = mod_fontes.dir_repo(raiz, {"tipo": "codigo", "repo": cfg_repo["repo"]})
    itens, nao, ausentes, incertos = [], [], {}, {}
    for nome in cfg_repo["extratores"]:
        m = EXTRATORES[nome]
        opcoes = dict(cfg["opcoes"].get(nome, {}))
        opcoes.update({"ignorar": cfg_repo["ignorar"], "_cache": cache, "_repo": cfg_repo["repo"]})
        faltam = []
        if "constantesDe" in opcoes:
            opcoes["_dirsConstantes"] = []
            for r in opcoes["constantesDe"]:
                if r == cfg_repo["repo"]:
                    continue
                d = mod_fontes.dir_repo(raiz, {"tipo": "codigo", "repo": r})
                if d.is_dir():
                    opcoes["_dirsConstantes"].append(d)
                else:
                    faltam.append(r)
                    ausentes[r] = str(d)
        i, n = m.extrair(repo_dir, opcoes)
        itens += i
        nao += n
        if faltam:
            incertos[nome] = f"a dependência {', '.join(faltam)} (constantesDe) não está no disco"
        elif n:
            incertos[nome] = f"o extrator {nome} não interpretou {len(n)} item(ns) neste repositório"
    return repo_dir, itens, nao, ausentes, incertos


def caminho_estado(raiz):
    return armazenamento.dir_conhecimento(raiz) / ARQUIVO_ESTADO


def ler_estado(raiz):
    try:
        return json.loads(caminho_estado(raiz).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def executar(raiz, schema, repos=None, simular=False, agora=None, por=None, sessao=None):
    """Roda a extração configurada e devolve o relatório (`--json` de `kg extrair`).

    `repos` restringe a alguns repositórios de `extracao.repos`; `simular` devolve o relatório sem gravar. `por` e
    `sessao` já vêm resolvidos pelo `servico` (autor obrigatório fora da simulação).
    """
    agora = agora or ciclo.agora_dt()
    autoria = {"por": por or POR_PADRAO, "sessao": sessao}
    cfg = configuracao(schema)
    if cfg is None:
        return {"configurado": False, "simulado": bool(simular), "repos": {}, "ignorados": [],
                "mensagem": "a extração não está configurada neste projeto: o schema.json dos dados não tem 'extracao'; "
                            "nada foi alterado", "dica": DICA_CONFIGURAR}
    alvos = cfg["repos"]
    if repos:
        conhecidos = {r["repo"] for r in alvos}
        for r in repos:
            if r not in conhecidos:
                raise ErroExtracao("EXTRACAO_REPO_DESCONHECIDO", f"repositório fora de extracao.repos: {r!r}", "repo",
                                   f"Configurados: {', '.join(sorted(conhecidos))}")
        alvos = [r for r in alvos if r["repo"] in repos]
    rel = {"configurado": True, "simulado": bool(simular), "repos": {}, "ignorados": [],
           "totais": {}, "ultimaExecucao": None}
    previa = armazenamento.carregar(raiz)
    nos_previa, _ = modelo.indice(previa)
    cache = {}
    extraidos = []
    for cfg_repo in alvos:
        repo_dir = mod_fontes.dir_repo(raiz, {"tipo": "codigo", "repo": cfg_repo["repo"]})
        if cfg_repo["servico"] not in nos_previa:
            rel["ignorados"].append({"repo": cfg_repo["repo"], "motivo": f"sem o nó {cfg_repo['servico']} no grafo; "
                                     "crie o serviço (kg semear ou kg adicionar-no) antes de extrair"})
            continue
        if not repo_dir.is_dir():
            rel["ignorados"].append({"repo": cfg_repo["repo"], "motivo": f"diretório não encontrado: {repo_dir}"})
            continue
        extraidos.append((cfg_repo, *_extrair_repo(raiz, cfg, cfg_repo, cache)))
        for dep, d in extraidos[-1][4].items():
            if not any(i.get("dependencia") == dep for i in rel["ignorados"]):
                rel["ignorados"].append({"repo": dep, "dependencia": dep, "motivo": f"dependência (constantesDe) não "
                                         f"encontrada: {d}; tópicos que dependem dela ficam não interpretados e nada "
                                         "deles vira obsoleto"})

    def mesclar(grafo):
        nos, _ = modelo.indice(grafo)
        ctx_base = {"linhas": {}, "commits": {}, "criados": set(), "repos_config": {r["repo"] for r in cfg["repos"]}}
        for cfg_repo, repo_dir, itens, nao, ausentes, incertos in extraidos:
            r = _relatorio_repo()
            r["itens"] = len(itens)
            r["naoInterpretados"] = [n.como_dict() for n in nao]
            r["dependenciasAusentes"] = sorted(ausentes)
            if cfg_repo["servico"] not in nos:
                rel["ignorados"].append({"repo": cfg_repo["repo"], "motivo": f"sem o nó {cfg_repo['servico']} no grafo"})
                continue
            _mesclar_repo(grafo, schema, raiz, cfg_repo, itens, agora, autoria, r,
                          dict(ctx_base, repo_dir=repo_dir, incertos=incertos))
            for k in ("atualizados", "relocalizados", "obsoletos", "obsolescenciaAdiada", "suspeitos"):
                r[k] = sorted(set(r[k]))
            rel["repos"][cfg_repo["repo"]] = r

    if simular:
        mesclar(copy.deepcopy(previa))
    else:
        # lote: um evento do diário por item criado, alterado ou obsoletado (spec diario, "um evento por item afetado")
        ctx_diario = {"operacao": "atualizar", "por": autoria["por"], "sessao": autoria["sessao"]}
        with armazenamento.transacao(raiz, ciclo.formatar(agora), diario=ctx_diario) as grafo:
            mesclar(grafo)
            estado = ler_estado(raiz)
            estado["ultimaExecucao"] = ciclo.formatar(agora)
            estado.setdefault("repos", {}).update({r: ciclo.formatar(agora) for r in rel["repos"]})
            armazenamento.gravar_atomico(caminho_estado(raiz), json.dumps(estado, ensure_ascii=False, indent=2,
                                                                         sort_keys=True) + "\n")
        rel["ultimaExecucao"] = ciclo.formatar(agora)
    rel["totais"] = {k: sum(len(r[k]) for r in rel["repos"].values())
                     for k in CHAVES_RELATORIO}
    rel["totais"]["ignorados"] = len(rel["ignorados"])
    return rel


def situacao(raiz, schema=None, agora=None):
    """Estado da extração para `kg saude` e `kg doutor`: configurada, última execução e aviso de 30 dias."""
    agora = agora or ciclo.agora_dt()
    if schema is None:
        try:
            schema = armazenamento.carregar_schema(raiz)
        except Exception:  # noqa: BLE001 — diagnóstico não pode falhar por falta de projeto
            return {"configurada": False, "ultimaExecucao": None, "diasDesdeUltima": None, "aviso": None}
    configurada = isinstance(schema.get("extracao"), dict)
    ultima = ler_estado(raiz).get("ultimaExecucao") if configurada else None
    dias = None
    if ultima:
        try:
            dias = round((agora - ciclo.parse_data(ultima)).total_seconds() / 86400, 1)
        except Exception:  # noqa: BLE001
            ultima = None
    aviso = None
    if configurada and ultima is None:
        aviso = "a extração estrutural nunca rodou neste projeto; rode 'kg extrair' (MCP: kg_extrair)"
    elif configurada and dias is not None and dias > DIAS_AVISO:
        aviso = f"a última extração estrutural tem {int(dias)} dias (mais de {DIAS_AVISO}); rode 'kg extrair' (MCP: kg_extrair)"
    return {"configurada": configurada, "ultimaExecucao": ultima, "diasDesdeUltima": dias, "aviso": aviso}
