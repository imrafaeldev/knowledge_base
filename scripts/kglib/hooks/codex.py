"""Adaptador do Codex (spec protocolo-agentes): saída sempre JSON; SessionStart aceita texto puro como contexto."""

import json

EDICOES = ("apply_patch",)


def normalizar(evento, entrada):
    """Evento comum do payload do Codex (`hook_event_name`, `session_id`, `cwd`, `source`)."""
    sessao, cwd = entrada.get("session_id"), entrada.get("cwd")
    ferramenta = entrada.get("tool_name") or ""
    if evento == "inicio":
        return {"evento": "inicio", "sessao": sessao, "cwd": cwd, "origem": entrada.get("source")}
    if evento == "editou":  # apply_patch (matchers Edit|Write na instalação)
        if ferramenta not in EDICOES:
            return None
        return {"evento": "editou", "sessao": sessao, "cwd": cwd, "ferramenta": ferramenta}
    if evento == "parada":  # Stop da sessão principal (SubagentStop não é instalado)
        return {"evento": "parada", "sessao": sessao, "cwd": cwd, "continuado": bool(entrada.get("stop_hook_active"))}
    return None


def neutro(evento):
    return "{}"


def formatar(evento, decisao):
    if evento == "inicio":
        return decisao or ""  # texto puro é contexto de desenvolvedor no SessionStart
    if evento == "parada" and decisao:
        return json.dumps({"decision": "block", "reason": decisao}, ensure_ascii=False)
    return "{}"
