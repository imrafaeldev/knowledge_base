"""Prompts do kg (spec conhecimento-canvas/integracao-agentes, "Prompts dos fluxos do kg").

Cada prompt lê a instrução de `skills/kg/prompts/<nome>.md` (fonte única, citada pela skill) e incorpora os dados do
kg como resources da mensagem. O host os oferece como comandos (`/kg-comecar` e afins). Nada aqui grava.
"""

import json
import re
from pathlib import Path

from . import ErroKG

FLUXOS = ("explore", "propose", "apply", "verify", "archive")
CAMPOS = ("kg-comecar", "kg-registrar", "kg-explicar", "kg-revisar-canvas") + tuple(f"kg-{f}" for f in FLUXOS)
_FLUXO_DESCRICAO = {
    "explore": "Investiga e discute sem editar código nem specs",
    "propose": "Cria uma Change em TOON + Canvas com tarefas classificadas",
    "apply": "Implementa a Change aprovada, delegando por nível",
    "verify": "Verifica a Change por evidências",
    "archive": "Consolida a Change verificada",
}


RAIZ_CODIGO = Path(__file__).resolve().parents[2]  # o repo do código: skills/ acompanha o servidor


def _arquivo(nome):
    """Caminho do texto do prompt; a skill é a fonte única (código, não dado do projeto)."""
    caminho = RAIZ_CODIGO / "skills" / "kg" / "prompts" / f"{nome}.md"
    if not caminho.is_file():
        raise ErroKG(f"prompt sem texto: {nome} (esperado em skills/kg/prompts/{nome}.md)")
    return caminho.read_text(encoding="utf-8")


def _argumentos(p, nome, obrigatorios):
    for campo in obrigatorios:
        if not (p.get(campo) or "").strip():
            raise ErroKG(f"argumento obrigatório ausente: {campo!r} (prompt {nome})")
    return {k: v for k, v in p.items() if isinstance(v, str) and v}


def _resource(uri, mime, texto):
    return {"type": "resource", "resource": {"uri": uri, "mimeType": mime, "text": texto}}


def listar():
    return {"prompts": [
        {"name": "kg-comecar", "description": "Monta o contexto da tarefa pelo kg antes de tocar no código",
         "arguments": [{"name": "descricao", "description": "a tarefa em uma frase", "required": True},
                       {"name": "tarefa", "description": "id da tarefa em andamento"}]},
        {"name": "kg-registrar", "description": "Grava o que a tarefa descobriu num lote atômico",
         "arguments": [{"name": "tarefa", "description": "id da tarefa", "required": True}]},
        {"name": "kg-explicar", "description": "Explica o assunto como canvas, ligado aos nós",
         "arguments": [{"name": "assunto", "description": "o que explicar", "required": True},
                       {"name": "nos", "description": "ids de nós citados, separados por vírgula"}]},
        {"name": "kg-revisar-canvas", "description": "Confere se o canvas continua dizendo a verdade",
         "arguments": [{"name": "id", "description": "id do canvas", "required": True}]},
        *({"name": f"kg-{f}", "description": _FLUXO_DESCRICAO[f],
           "arguments": [{"name": "pedido", "description": "o que fazer, ou o id da Change"},
                         {"name": "harness", "description": "claude, codex ou opencode"}]} for f in FLUXOS),
    ]}


def _mensagem(nome, texto, extra, resources):
    mensagens = [{"role": "user", "content": {"type": "text", "text": texto + (f"\n\n{extra}" if extra else "")}}]
    mensagens += [{"role": "user", "content": r} for r in resources]
    return {"description": f"Fluxo do kg: {nome}", "messages": mensagens}


def _avisos_atencao(resultados):
    """Vencidos e suspeitos entre os resultados, destacados no texto do prompt (spec, cenário 'kg-comecar')."""
    pendentes = [r for r in resultados if r.get("status") in ("vencido", "suspeito")]
    if not pendentes:
        return ""
    linhas = [f"Atenção: confirme na fonte antes de se apoiar — {r['id']} ({r['status']})."
              for r in pendentes[:10]]
    return "\n".join(linhas) + ("\n(há mais; kg_mostrar traz todos)" if len(pendentes) > 10 else "")


def obter(raiz, schema, projeto, nome, p):
    """Resposta MCP de `prompts/get`: instrução lida do .md + dados do kg incorporados como resources."""
    from . import mcp_recursos, servico

    if nome not in CAMPOS:
        raise ErroKG(f"prompt desconhecido: {nome!r}. Oferecidos: {', '.join(CAMPOS)}")
    if nome[3:] in FLUXOS:
        caminho = RAIZ_CODIGO / "skills" / "kg" / "fluxos" / f"{nome[3:]}.md"
        harness = (p.get("harness") or "").strip() or "o harness em uso"
        pedido = (p.get("pedido") or "").strip()
        return _mensagem(nome, caminho.read_text(encoding="utf-8").replace("{{harness}}", harness),
                         f"Pedido do usuário: {pedido}" if pedido else "", [])
    texto = _arquivo(nome)
    base = f"kg://{projeto}"
    if nome == "kg-comecar":
        _argumentos(p, nome, ("descricao",))
        r = servico.buscar(raiz, {"consulta": p["descricao"], "limite": 5})
        resources = [_resource(f"{base}/no/{x['id']}", "text/markdown",
                               mcp_recursos.assinatura_valida(raiz, projeto, f"{base}/no/{x['id']}"))
                     for x in r["resultados"] if x.get("natureza") == "no"]
        avisos = _avisos_atencao(r["resultados"])
        extra = f"Tarefa: {p['descricao']}" + (f"\n{avisos}" if avisos else "")
        return _mensagem(nome, texto, extra, resources)
    if nome == "kg-registrar":
        _argumentos(p, nome, ("tarefa",))
        r = servico.buscar(raiz, {"consulta": "", "tarefa": p["tarefa"], "limite": 50})
        resources = [_resource(f"{base}/no/{x['id']}", "text/markdown",
                               mcp_recursos.assinatura_valida(raiz, projeto, f"{base}/no/{x['id']}"))
                     for x in r["resultados"] if x.get("natureza") == "no"]
        extra = f"Itens já gravados na tarefa {p['tarefa']}: {len(r['resultados'])}."
        return _mensagem(nome, texto, extra, resources)
    if nome == "kg-explicar":
        _argumentos(p, nome, ("assunto",))
        ids = [x.strip() for x in re.split(r"[,;\s]+", p.get("nos") or "") if x.strip()]
        resources = []
        for nid in ids:
            uri = f"{base}/no/{nid}"
            resources.append(_resource(uri, "text/markdown", mcp_recursos.assinatura_valida(raiz, projeto, uri)))
        canvases = servico.canvas_listar(raiz, {"no": ids[0]}) if ids else servico.canvas_listar(raiz, {})
        for c in (canvases or [])[:5]:
            uri = f"{base}/canvas/{c['id']}"
            resources.append(_resource(uri, "application/json", mcp_recursos.assinatura_valida(raiz, projeto, uri)))
        extra = f"Canvases que já citam o assunto: {len(canvases or [])}."
        return _mensagem(nome, texto, extra, resources)
    # kg-revisar-canvas
    _argumentos(p, nome, ("id",))
    cid = p["id"]
    uri = f"{base}/canvas/{cid}"
    doc = servico.canvas_obter(raiz, {"id": cid})
    resources = [_resource(uri, "application/json", json.dumps(doc, ensure_ascii=False, indent=1))]
    extra = (f"Estado: {doc.get('estado', 'atual')}."
             + (f" Divergências: {'; '.join(doc.get('divergencias', []))}." if doc.get("divergencias") else ""))
    return _mensagem(nome, texto, extra, resources)
