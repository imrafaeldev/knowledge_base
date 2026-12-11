"""Adaptador do opencode (spec protocolo-agentes): o plugin chama o núcleo com seu próprio JSON no stdin."""

EDICOES = ("edit", "write", "patch", "multiedit")


def normalizar(evento, entrada):
    """Payload do plugin ({tipo, sessao, cwd, ferramenta, parent}); sessão filha não é cobrada (decisão D6)."""
    if entrada.get("parent"):
        return None
    comum = {"evento": evento, "sessao": entrada.get("sessao"), "cwd": entrada.get("cwd")}
    if evento == "editou":
        if (entrada.get("ferramenta") or "") not in EDICOES:
            return None
        comum["ferramenta"] = entrada["ferramenta"]
    if evento == "parada":
        comum["continuado"] = bool(entrada.get("continuado"))
    return comum if evento in ("inicio", "editou", "parada", "compactar") else None


def neutro(evento):
    return ""


def formatar(evento, decisao):
    return decisao or ""  # texto puro: o plugin decide o que fazer (system prompt, prompt da sessão, contexto)
