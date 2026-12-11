"""Adaptador do Claude Code (spec protocolo-agentes): eventos em JSON pelo stdin, saída JSON no stdout."""

import json

EDICOES = ("Edit", "Write", "MultiEdit", "NotebookEdit")


def normalizar(evento, entrada):
    """Evento comum do payload do Claude Code; None quando o evento não diz nada ao kg."""
    sessao, cwd = entrada.get("session_id"), entrada.get("cwd")
    ferramenta = entrada.get("tool_name") or ""
    if evento == "inicio":  # SessionStart (startup|resume|clear|compact)
        return {"evento": "inicio", "sessao": sessao, "cwd": cwd, "origem": entrada.get("source")}
    if evento == "editou":  # PostToolUse
        if ferramenta not in EDICOES:
            return None
        return {"evento": "editou", "sessao": sessao, "cwd": cwd, "ferramenta": ferramenta}
    if evento == "parada":  # Stop (SubagentStop não é instalado)
        return {"evento": "parada", "sessao": sessao, "cwd": cwd, "continuado": bool(entrada.get("stop_hook_active"))}
    return None


def neutro(evento):
    return "{}"


def formatar(evento, decisao):
    """`decisao`: texto do briefing (inicio) ou motivo da cobrança (parada); editou não tem saída."""
    if evento == "inicio":
        return json.dumps({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": decisao}},
                          ensure_ascii=False)
    if evento == "parada" and decisao:
        return json.dumps({"decision": "block", "reason": decisao}, ensure_ascii=False)
    return "{}"
