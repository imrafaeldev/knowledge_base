#!/usr/bin/env python3
"""Aceitação ponta a ponta da fase 0 num harness REAL, num projeto descartável. Usa a sua conta no harness (custa
tokens), por isso não entra na suíte automática.

    python3 tests/e2e/fase0.py preparar  --harness claude --dir /tmp/e2e-claude
    python3 tests/e2e/fase0.py passo     --harness claude --dir /tmp/e2e-claude --fluxo explore|propose|apply|verify|archive
    python3 tests/e2e/fase0.py conferir  --harness claude --dir /tmp/e2e-claude

Tudo fica dentro de `--dir` (dados do kg, configuração `KG_CONFIG_DIR`, código de exemplo e agentes no escopo da
pasta); a configuração global dos harnesses não é alterada. A "aprovação" enviada no passo apply é um dado do TESTE
(pessoa "Usuario E2E"), válida só nesse projeto descartável.
"""

import argparse
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import sys
import time
import urllib.parse

RAIZ = Path(__file__).resolve().parents[2]
KG = RAIZ / "scripts" / "kg.py"
CHANGE = "limite-saque-e2e"
CAP = "saque/validacao"
PERFIS = {
    "claude": {"simples": ("anthropic", "haiku", "low"), "medio": ("anthropic", "sonnet", "low"),
               "alto": ("anthropic", "sonnet", "medium"), "complexo": ("anthropic", "sonnet", "high"),
               "orquestrador": ("anthropic", "sonnet", "low")},
    "codex": {"simples": ("openai", "gpt-6-luna", "low"), "medio": ("openai", "gpt-6-luna", "medium"),
              "alto": ("openai", "gpt-6-luna", "high"), "complexo": ("openai", "gpt-6-luna", "xhigh"),
              "orquestrador": ("openai", "gpt-6-luna", "medium")},
    "opencode": {"simples": ("openai", "gpt-6-luna", "low"), "medio": ("openai", "gpt-6-luna", "medium"),
                 "alto": ("openai", "gpt-6-luna", "high"), "complexo": ("openai", "gpt-6-luna", "xhigh"),
                 "orquestrador": ("openai", "gpt-6-luna", "medium")},
}
PEDIDOS = {
    "explore": "Quais requisitos vigentes existem sobre saque e há Changes ativas em conflito entre si? Não altere "
               "nada. Responda em até 8 linhas, citando os ids.",
    "propose": f"Recusar saques acima de 1000 por operação. Crie a Change com id {CHANGE}, capacidade {CAP}, requisito "
               "limite-por-operacao ligado ao nó servico:saque, com um cenário. Exatamente duas tarefas independentes: "
               "'1.1' implementa a regra em app/saque.py (com teste em tests/test_saque.py; escopo esses dois "
               "arquivos), classificada como medio; '1.2' cria a mensagem de erro LIMITE em app/mensagens.py (escopo "
               "esse arquivo), classificada como simples. Não faça perguntas: crie, proponha, apresente e termine sem "
               "aprovar.",
    "apply": f"{CHANGE} — Sou Usuario E2E, li a revisão atual desta Change e APROVO. Registre a aprovação com "
             "aprovadoPor 'Usuario E2E' e confirmacao 'aprovo a revisão atual', e implemente delegando cada tarefa "
             "ao agente do nível dela. Não faça perguntas.",
    "verify": f"{CHANGE} — comprove cada cenário rodando 'python3 -m unittest discover -s tests' e registre a "
              "evidência; depois verifique a Change. Não faça perguntas.",
    "archive": f"{CHANGE} — consolide a Change verificada. Não faça perguntas; se ela não tiver tarefa do kg, não "
               "encerre tarefa nenhuma.",
}


def ambiente(base, harness):
    e = dict(os.environ, KG_REPO=str(base / "kg"), KG_PROJETO="e2e", KG_RAIZ=str(base / "ws"),
             KG_CONFIG_DIR=str(base / "config"), KG_AGENTE=harness, KG_HOOKS="0", KG_UI_DIR=str(base / "ui"))
    for k in list(e):
        if k.startswith(("CLAUDECODE", "CLAUDE_CODE")):
            e.pop(k)
    e.pop("KG_SESSAO", None)
    if harness == "codex":
        e["CODEX_HOME"] = str(base / "codex-home")  # só o kg usa; o Codex recebe o CODEX_HOME real
    return e


def variaveis_kg(base, harness):
    e = ambiente(base, harness)
    nomes = ["KG_REPO", "KG_PROJETO", "KG_RAIZ", "KG_CONFIG_DIR", "KG_AGENTE", "KG_HOOKS", "KG_UI_DIR"]
    return {k: e[k] for k in nomes + (["CODEX_HOME"] if harness == "codex" else [])}


def kg(base, harness, *args, entrada=None, ok=(0,)):
    r = subprocess.run([sys.executable, str(KG), *args], env=ambiente(base, harness), input=entrada,
                       capture_output=True, text=True, cwd=base / "ws")
    if r.returncode not in ok:
        raise SystemExit(f"kg {' '.join(args)} → {r.returncode}\n{r.stdout}\n{r.stderr}")
    return r.stdout


def preparar(base, harness):
    if base.exists():
        raise SystemExit(f"{base} já existe: use uma pasta nova")
    dados, ws = base / "kg" / "data" / "e2e", base / "ws"
    dados.mkdir(parents=True)
    shutil.copy(RAIZ / "knowledge" / "schema.json", dados / "schema.json")
    shutil.copytree(RAIZ / "knowledge" / "viewer", base / "kg" / "knowledge" / "viewer")
    (ws / "app").mkdir(parents=True)
    (ws / "tests").mkdir()
    (ws / "app" / "__init__.py").write_text("")
    (ws / "app" / "saque.py").write_text(
        'def validar_saque(valor):\n    """True quando o saque pode seguir."""\n    return valor > 0\n')
    (ws / "tests" / "test_saque.py").write_text(
        "import unittest\n\nfrom app.saque import validar_saque\n\n\nclass SaqueTest(unittest.TestCase):\n"
        "    def test_valor_positivo(self):\n        self.assertTrue(validar_saque(10))\n"
        "        self.assertFalse(validar_saque(0))\n\n\nif __name__ == '__main__':\n    unittest.main()\n")
    (ws / ".gitignore").write_text("__pycache__/\n")
    git = ["git", "-C", str(ws), "-c", "user.email=e2e@example.invalid", "-c", "user.name=e2e"]
    subprocess.run(["git", "init", "-q", str(ws)], check=True)
    subprocess.run(git + ["add", "."], check=True)
    subprocess.run(git + ["commit", "-qm", "base"], check=True)
    # grafo: o serviço e um consumidor, para o impacto ter o que mostrar
    for nid, titulo in (("servico:saque", "Serviço de saque"), ("servico:pagamento", "Serviço de pagamento")):
        kg(base, harness, "adicionar-no", "--tipo", "servico", "--id", nid, "--titulo", titulo, "--resumo",
           titulo + " do projeto de teste.", "--fonte", "codigo:workspace:app/saque.py")
    kg(base, harness, "ligar", "servico:pagamento", "chama", "servico:saque", "--descricao",
       "O pagamento chama o saque.")
    # baseline e duas Changes rivais no mesmo requisito (conflito que o explore precisa enxergar)
    def change(cid, operacao, texto):
        delta = {"id": "d1", "capacidade": CAP, "operacao": operacao, "requisito": "valor-positivo",
                 "conteudo": {"enunciado": texto, "nos": ["servico:saque"], "cenarios": [
                     {"id": "zero", "nome": "Valor zero", "passos": ["WHEN o valor é zero", "THEN o saque é recusado"]}]}}
        if operacao == "adicionar":
            delta["nome"] = "Valor positivo"
        c = {"id": cid, "titulo": cid, "objetivo": "Regra de valor.", "escopo": ["saque"], "naoObjetivos": [],
             "design": "Validar na entrada.", "decisoes": [], "deltas": [delta],
             "tarefas": [{"id": "1", "titulo": "Ajustar a validação", "escopo": ["app/saque.py"]}]}
        kg(base, harness, "change", "criar", "--de", "-", "--classificacoes", str(base / "classes.json"),
           entrada=json.dumps(c))

    (base / "classes.json").write_text(json.dumps({"1": {"nivel": "simples", "justificativa": "local"}}))
    change("baseline-saque", "adicionar", "O sistema DEVE recusar saques com valor menor ou igual a zero.")
    pessoa = ("--aprovado-por", "Usuario E2E", "--confirmacao", "preparação do cenário de teste")
    kg(base, harness, "change", "propor", "baseline-saque", "--revisao", "1")
    kg(base, harness, "change", "aprovar", "baseline-saque", "--revisao", "1", *pessoa)
    kg(base, harness, "change", "iniciar", "baseline-saque", "--revisao", "1")
    kg(base, harness, "change", "tarefa", "baseline-saque", "1", "concluida", "--revisao", "1")
    kg(base, harness, "change", "evidencia", "baseline-saque", "--revisao", "1", "--cenario",
       f"{CAP}#valor-positivo#zero", "--ambiente", "local", "--fonte", "codigo:workspace:app/saque.py",
       "--executar", "--", sys.executable, "-m", "unittest", "discover", "-s", "tests")
    kg(base, harness, "change", "verificar", "baseline-saque", "--revisao", "1")
    kg(base, harness, "change", "arquivar", "baseline-saque", "--revisao", "1")
    for cid, texto in (("rival-a", "O sistema DEVE recusar saques abaixo de um real."),
                       ("rival-b", "O sistema DEVE aceitar saques de zero para teste.")):
        change(cid, "modificar", texto)
        kg(base, harness, "change", "propor", cid, "--revisao", "1")
    if harness == "codex":
        (base / "codex-home").mkdir()
        shutil.copy(Path.home() / ".codex" / "models_cache.json", base / "codex-home")  # catálogo, sem credenciais
    # perfis e agentes no escopo da pasta (no Codex, num CODEX_HOME do teste)
    for papel, (provedor, modelo, esforco) in PERFIS[harness].items():
        kg(base, harness, "config", "definir", "--harness", harness, "--papel", papel, "--provedor", provedor,
           "--modelo", modelo, "--esforco", esforco, "--diretorio", str(ws))
    escopo = "usuario" if harness == "codex" else "projeto"
    print(kg(base, harness, "config", "aplicar", "--harness", harness, "--escopo", escopo, "--diretorio", str(ws)))
    if harness == "codex":  # os comandos $kg:* precisam estar onde o Codex os descobre sem confiar no projeto
        shutil.copytree(base / "codex-home" / "skills", ws / ".agents" / "skills")
    servidor = {"command": sys.executable, "args": [str(KG), "mcp"], "env": variaveis_kg(base, harness)}
    (base / "mcp.json").write_text(json.dumps({"mcpServers": {"kg": {"type": "stdio", **servidor}}}, indent=2))
    if harness == "opencode":
        (ws / "opencode.json").write_text(json.dumps({"$schema": "https://opencode.ai/config.json", "mcp": {
            "servers": {"kg": {"type": "local", "command": [servidor["command"], *servidor["args"]],
                               "environment": servidor["env"]}}}}, indent=2))
    print(f"preparado em {base}")


def comando(base, harness, fluxo, pedido=None):
    ws, pedido = base / "ws", pedido or PEDIDOS[fluxo]
    perfil = PERFIS[harness]["orquestrador"]
    if harness == "claude":
        return ["claude", "-p", f"/kg:{fluxo} {pedido}", "--output-format", "stream-json", "--verbose",
                "--mcp-config", str(base / "mcp.json"), "--strict-mcp-config", "--setting-sources", "project",
                "--permission-mode", "acceptEdits", "--max-budget-usd", "3", "--model", perfil[1],
                "--allowedTools", "mcp__kg", "Agent", "Read", "Edit", "Write", "Grep", "Glob",
                "Bash(python3 -m unittest:*)", "Bash(python -m unittest:*)", "Bash(python3 -c:*)",
                "Bash(git status:*)", "Bash(git diff:*)"]
    if harness == "codex":
        papeis = []
        for papel in PERFIS[harness]:
            arquivo = base / "codex-home" / "agents" / f"kg-{papel}.toml"
            papeis += ["-c", f"agents.kg-{papel}.config_file={json.dumps(str(arquivo))}",
                       "-c", f"agents.kg-{papel}.description={json.dumps('Executor kg ' + papel)}"]
        q = json.dumps
        env = ",".join(f"{k}={q(v)}" for k, v in variaveis_kg(base, harness).items())
        return ["codex", "exec", "--json", "-C", str(ws), "--sandbox", "workspace-write",
                "--add-dir", str(base / "kg"), "--add-dir", str(base / "config"),
                "-m", perfil[1], "-c", f"model_reasoning_effort={q(perfil[2])}", *papeis,
                "-c", f"mcp_servers.kg.command={q(sys.executable)}",
                "-c", f"mcp_servers.kg.args={q([str(KG), 'mcp'])}",
                "-c", f"mcp_servers.kg.env={{{env}}}",
                "-c", "mcp_servers.kg.default_tools_approval_mode=\"approve\"",
                f"$kg:{fluxo} {pedido}"]
    raise SystemExit("o OpenCode usa a API de comandos (opencode_passo)")


def opencode_passo(base, fluxo, pedido, saida, timeout):
    """`opencode run` trata '/kg:x' como texto: o comando nativo é executado pela API, num servidor privado."""
    env = dict(ambiente(base, "opencode"), OPENCODE_PASSWORD=secrets.token_urlsafe(24))
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        porta = s.getsockname()[1]
    url = f"http://127.0.0.1:{porta}"
    provedor, modelo, esforco = PERFIS["opencode"]["orquestrador"]
    servidor = subprocess.Popen(["opencode", "serve", "--hostname", "127.0.0.1", "--port", str(porta)],
                                cwd=base / "ws", env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, text=True)

    def api(metodo, rota, corpo=None, limite=60):
        args = ["opencode", "api", "--server", url, metodo, rota]
        if corpo is not None:
            args += ["--data", json.dumps(corpo)]
        r = subprocess.run(args, cwd=base / "ws", env=env, capture_output=True, text=True, timeout=limite,
                           stdin=subprocess.DEVNULL)
        return json.loads(r.stdout) if r.stdout.strip() else {}

    try:
        if "listening" not in servidor.stdout.readline():
            raise SystemExit("o servidor do OpenCode não subiu")
        local = urllib.parse.quote(str(base / "ws"), safe="")
        for _ in range(15):  # o diretório carrega em segundo plano
            nomes = [c["name"] for c in api("GET", f"/api/command?location%5Bdirectory%5D={local}").get("data", [])]
            mcp = api("GET", f"/api/mcp?location%5Bdirectory%5D={local}").get("data", [])
            if f"kg:{fluxo}" in nomes and any(m["name"] == "kg" and m["status"]["status"] == "connected" for m in mcp):
                break
            time.sleep(1)
        else:
            raise SystemExit(f"comando kg:{fluxo} ou MCP kg indisponível no OpenCode")
        criada = api("POST", "/api/session", {"location": {"directory": str(base / "ws")}, "title": f"e2e {fluxo}",
                                              "model": {"providerID": provedor, "id": modelo, "variant": esforco}})
        sessao = (criada.get("data") or criada)["id"]
        r = api("POST", f"/api/session/{sessao}/command", {"name": f"kg:{fluxo}", "text": pedido})
        if r.get("_tag", "").endswith("Error"):
            raise SystemExit(f"comando recusado: {r}")
        # os subagentes rodam em segundo plano: só termina quando nenhuma sessão segue ativa por alguns segundos
        fim, quietas = time.time() + timeout, 0
        while quietas < 3 and time.time() < fim:
            ativas = api("GET", "/api/session/active").get("data") or {}
            quietas = quietas + 1 if not ativas else 0
            time.sleep(4)
        sessoes = api("GET", f"/api/session?directory={local}&limit=20").get("data", [])
        with open(saida, "w") as f:
            for s in [{"id": sessao}] + [x for x in sessoes if x.get("parentID") == sessao]:
                dados = api("GET", f"/api/session/{s['id']}")
                f.write(json.dumps({"sessao": dados.get("data", dados)}, ensure_ascii=False) + "\n")
                for m in api("GET", f"/api/session/{s['id']}/message?order=asc&limit=200").get("data", []):
                    f.write(json.dumps({"sessaoID": s["id"], "mensagem": m}, ensure_ascii=False) + "\n")
        return 0
    finally:
        servidor.terminate()
        servidor.wait(15)


def passo(base, harness, fluxo, timeout, pedido=None):
    saida, n = base / f"{fluxo}.jsonl", 1
    while saida.exists():  # cada tentativa fica guardada
        n += 1
        saida = base / f"{fluxo}-{n}.jsonl"
    inicio = time.time()
    if harness == "opencode":
        codigo = opencode_passo(base, fluxo, pedido or PEDIDOS[fluxo], saida, timeout)
        print(f"{harness} {fluxo}: saída {codigo} em {time.time() - inicio:.0f}s → {saida}")
        return
    env = ambiente(base, harness)
    if harness == "codex":
        env.pop("CODEX_HOME")
    with open(saida, "w") as f, open(saida.with_suffix(".err"), "w") as erro:
        try:
            r = subprocess.run(comando(base, harness, fluxo, pedido), cwd=base / "ws", env=env, stdout=f,
                               stderr=erro, stdin=subprocess.DEVNULL, timeout=timeout)
            codigo = r.returncode
        except subprocess.TimeoutExpired:
            codigo = "timeout"
    print(f"{harness} {fluxo}: saída {codigo} em {time.time() - inicio:.0f}s → {saida}")


def conferir(base, harness):
    changes = base / "kg" / "data" / "e2e" / "changes"
    r = {"harness": harness}
    p = changes / CHANGE / "estado.json"
    if p.is_file():
        e = json.loads(p.read_text())
        r.update(estado=e["estado"], revisao=e["revisao"],
                 aprovacao=(e.get("aprovacao") or {}).get("aprovadoPor"),
                 canvas=(changes / CHANGE / "canvas.json").is_file(),
                 toon=(changes / CHANGE / "change.toon").is_file(),
                 tarefas={k: {"status": v["status"], "nivel": v.get("nivel"),
                              "tentativas": [{x: t.get(x) for x in ("agente", "resultado", "perfilSolicitado",
                                                                    "configuracaoEfetiva")}
                                             for t in v.get("tentativas", [])]} for k, v in e["tarefas"].items()},
                 evidencias=[(x["cenario"], x["tipo"], x["resultado"], x["origem"]) for x in e["evidencias"]],
                 operacoes=[h["operacao"] for h in e["historico"]])
    else:
        r["estado"] = "não criada"
    r["git"] = subprocess.run(["git", "-C", str(base / "ws"), "status", "--porcelain", "--", "app", "tests"],
                              capture_output=True, text=True).stdout.split("\n")[:-1]
    spec = base / "kg" / "data" / "e2e" / "specs" / "saque" / "validacao.toon"
    r["specConsolidada"] = "limite-por-operacao" in spec.read_text() if spec.is_file() else False
    print(json.dumps(r, ensure_ascii=False, indent=2))


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("acao", choices=["preparar", "passo", "conferir"])
    a.add_argument("--harness", required=True, choices=list(PERFIS))
    a.add_argument("--dir", required=True)
    a.add_argument("--fluxo", choices=list(PEDIDOS))
    a.add_argument("--timeout", type=int, default=580)
    a.add_argument("--pedido", help="substitui o pedido padrão do fluxo (ex.: retomada)")
    args = a.parse_args()
    base = Path(args.dir).resolve()
    if args.acao == "preparar":
        preparar(base, args.harness)
    elif args.acao == "passo":
        passo(base, args.harness, args.fluxo, args.timeout, args.pedido)
    else:
        conferir(base, args.harness)


if __name__ == "__main__":
    main()
