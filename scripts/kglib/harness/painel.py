"""Painel local de configuração (`kg:config`): servidor próprio, só em loopback, separado do visualizador.

O visualizador continua somente leitura; as rotas de escrita existem apenas aqui. Proteções: escuta só em endereço
loopback; `Host` precisa ser o do próprio servidor (barra DNS rebinding); toda rota da API exige o token da sessão
(entregue no fragmento da URL, que o navegador não envia nem registra no servidor); escritas exigem ainda `Origin`
igual ao do painel e corpo `application/json`; nenhuma resposta tem CORS e nada do corpo vai para logs. O diretório do
projeto é o do processo, nunca vem do navegador.
"""

import hmac
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
import webbrowser
from urllib.parse import parse_qs, urlsplit

from . import HARNESSES, PAPEIS, ErroHarness, adaptadores, capacidades, config
from .. import ErroKG

REPO = Path(__file__).resolve().parents[3]
VIEWER = REPO / "knowledge" / "viewer"
SCRIPT = REPO / "scripts" / "kg.py"
LOOPBACK = ("127.0.0.1", "localhost", "::1")
CORPO_MAXIMO = 64 * 1024
OCIOSO_PADRAO = 30 * 60
ESTATICOS = {"/": ("config.html", "text/html"), "/config.js": ("config.js", "text/javascript"),
             "/config.css": ("config.css", "text/css")}
CSP = ("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; "
       "base-uri 'none'; form-action 'none'; frame-ancestors 'none'")


def estado(projeto, diretorio, atualizar=False):
    """Tudo que o painel mostra: configuração, capacidades e situação aplicada de cada harness."""
    dados = config.ler()
    harnesses = {}
    for h in HARNESSES:
        cap = capacidades.descobrir(h, diretorio, atualizar)
        escopos = {}
        for escopo in ("usuario", "projeto"):
            try:
                escopos[escopo] = adaptadores.situacao(h, escopo, diretorio)
            except (ErroKG, OSError, ValueError) as e:
                escopos[escopo] = {"estado": "erro", "problemas": [str(e)]}
        proprio = ((((dados["projetos"].get(projeto) or {}).get("perfis") or {}).get(h) or {}).get("papeis") or {})
        harnesses[h] = {"capacidades": cap, "global": config.resolver(h, None, dados),
                        "override": proprio, "efetivo": config.resolver(h, projeto, dados), "situacao": escopos}
    return {"revisao": dados["revisao"], "projeto": projeto, "diretorio": str(diretorio), "papeis": list(PAPEIS),
            "arquivo": str(config.caminho()), "harnesses": harnesses, "escalonamento": dados["escalonamento"],
            "paralelismo": dados["paralelismo"]}


def _acao(nome, corpo, projeto, diretorio):
    harness = corpo.get("harness")
    do_projeto = projeto if corpo.get("override") else None
    escopo = corpo.get("escopo") or "usuario"
    if nome == "validar":
        return config.validar(harness, corpo.get("papeis"), diretorio)
    if nome == "salvar":
        if not isinstance(corpo.get("revisao"), int):
            raise ErroHarness("REVISAO_AUSENTE", "informe a revisão carregada", "revisao")
        return config.salvar(harness, corpo.get("papeis"), do_projeto, corpo["revisao"], diretorio,
                             corpo.get("escalonamento"), corpo.get("paralelismo"))
    if nome == "preview":
        return adaptadores.preview(harness, projeto, escopo, diretorio)
    if nome == "aplicar":
        if not corpo.get("plano"):
            raise ErroHarness("PLANO_AUSENTE", "veja o preview antes de aplicar", "plano")
        return adaptadores.aplicar(harness, projeto, escopo, diretorio, corpo["plano"], corpo.get("forcar") is True)
    if nome == "reverter":
        return adaptadores.reverter(harness, escopo, diretorio, corpo.get("forcar") is True)
    return None


class _Handler(BaseHTTPRequestHandler):
    server_version = "kg-config"
    sys_version = ""
    token = ""
    projeto = ""
    diretorio = None

    def log_message(self, *args):  # nada de corpo, cabeçalho ou token em log
        pass

    def _responder(self, status, corpo, tipo="application/json"):
        dados = corpo if isinstance(corpo, bytes) else json.dumps(corpo, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", f"{tipo}; charset=utf-8")
        self.send_header("Content-Length", str(len(dados)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Security-Policy", CSP)
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("X-Frame-Options", "DENY")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(dados)

    def _erro(self, status, codigo, mensagem):
        self._responder(status, {"codigo": codigo, "mensagem": mensagem})

    def _origens(self):
        porta = self.server.server_address[1]
        return [f"127.0.0.1:{porta}", f"localhost:{porta}", f"[::1]:{porta}"]

    def _barrar(self, escrita):
        """True quando a requisição foi recusada (e já respondida)."""
        self.server.ultima = time.monotonic()
        if self.headers.get("Host") not in self._origens():
            self._erro(403, "HOST_RECUSADO", "cabeçalho Host inesperado")
            return True
        rota = urlsplit(self.path).path
        if rota.startswith("/api/") and not hmac.compare_digest(
                (self.headers.get("X-KG-Token") or "").encode(), self.token.encode()):
            self._erro(403, "SESSAO_INVALIDA", "sessão local inválida: abra o painel por 'kg config abrir'")
            return True
        if escrita:
            if self.headers.get("Origin") not in [f"http://{o}" for o in self._origens()]:
                self._erro(403, "ORIGEM_RECUSADA", "escrita de outra origem recusada")
                return True
            if self.headers.get("Sec-Fetch-Site") not in (None, "same-origin"):
                self._erro(403, "ORIGEM_RECUSADA", "escrita de outra origem recusada")
                return True
            if (self.headers.get("Content-Type") or "").split(";")[0].strip() != "application/json":
                self._erro(415, "TIPO_RECUSADO", "use application/json")
                return True
        return False

    def do_GET(self):
        if self._barrar(False):
            return
        rota = urlsplit(self.path)
        if rota.path in ESTATICOS:
            nome, tipo = ESTATICOS[rota.path]
            return self._responder(200, (VIEWER / nome).read_bytes(), tipo)
        if rota.path == "/api/ping":
            return self._responder(200, {"kg": "config", "projeto": self.projeto, "diretorio": str(self.diretorio)})
        if rota.path == "/api/estado":
            try:
                atualizar = parse_qs(rota.query).get("atualizar") == ["1"]
                return self._responder(200, estado(self.projeto, self.diretorio, atualizar))
            except ErroKG as e:
                return self._responder(400, e.como_dict() if hasattr(e, "como_dict") else {"mensagem": str(e)})
        self._erro(404, "NAO_ENCONTRADO", "rota inexistente")

    do_HEAD = do_GET

    def do_POST(self):
        if self._barrar(True):
            return
        try:
            tamanho = int(self.headers.get("Content-Length") or 0)
        except ValueError:
            tamanho = -1
        if not 0 < tamanho <= CORPO_MAXIMO:
            return self._erro(413, "CORPO_RECUSADO", "corpo ausente ou grande demais")
        try:
            corpo = json.loads(self.rfile.read(tamanho).decode("utf-8"))
            if not isinstance(corpo, dict):
                raise ValueError
        except (ValueError, UnicodeDecodeError):
            return self._erro(400, "JSON_INVALIDO", "corpo JSON inválido")
        nome = urlsplit(self.path).path.removeprefix("/api/")
        try:
            r = _acao(nome, corpo, self.projeto, self.diretorio)
        except ErroKG as e:
            status = 409 if getattr(e, "codigo", "") in ("CONFIG_CONFLITANTE", "PLANO_DESATUALIZADO") else 422
            return self._responder(status, e.como_dict() if hasattr(e, "como_dict") else {"mensagem": str(e)})
        except Exception as e:  # noqa: BLE001 — o painel não cai nem vaza detalhes internos
            return self._erro(500, "ERRO_INTERNO", type(e).__name__)
        if r is None:
            return self._erro(404, "NAO_ENCONTRADO", "rota inexistente")
        self._responder(200, r)

    def do_OPTIONS(self):
        self._erro(405, "METODO_RECUSADO", "sem CORS: o painel só atende a própria origem")

    do_PUT = do_DELETE = do_PATCH = do_OPTIONS


def criar_servidor(projeto, diretorio, porta=0, host="127.0.0.1", token=None):
    if host not in LOOPBACK:
        raise ErroHarness("ESCUTA_RECUSADA", f"o painel de configuração não escuta em {host}", "host",
                          "Só endereços loopback (127.0.0.1); o visualizador de leitura é outro servidor")
    handler = type("Painel", (_Handler,), {"token": token or secrets.token_urlsafe(32), "projeto": projeto,
                                           "diretorio": Path(diretorio)})
    servidor = ThreadingHTTPServer(("127.0.0.1" if host == "localhost" else host, porta), handler)
    servidor.token = handler.token
    servidor.ultima = time.monotonic()
    return servidor


def _arquivo_sessao():
    return config.dir_config() / "painel.json"


def servir(projeto, diretorio, porta=0, host="127.0.0.1", ocioso=OCIOSO_PADRAO):
    """Atende até ficar `ocioso` segundos sem requisições. Anuncia porta e token num arquivo privado."""
    servidor = criar_servidor(projeto, diretorio, porta, host)
    porta = servidor.server_address[1]
    config.gravar_privado(_arquivo_sessao(), json.dumps(
        {"pid": os.getpid(), "porta": porta, "token": servidor.token, "projeto": projeto,
         "diretorio": str(Path(diretorio))}) + "\n")

    def vigiar():
        while time.monotonic() - servidor.ultima < ocioso:
            time.sleep(min(5, ocioso))
        servidor.shutdown()

    threading.Thread(target=vigiar, daemon=True).start()
    try:
        servidor.serve_forever()
    finally:
        servidor.server_close()
        sessao = _sessao()
        if sessao and sessao.get("pid") == os.getpid():
            _arquivo_sessao().unlink(missing_ok=True)


def _sessao():
    try:
        return json.loads(_arquivo_sessao().read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def _responde(sessao, projeto, diretorio):
    if not sessao or sessao.get("projeto") != projeto or sessao.get("diretorio") != str(diretorio):
        return False
    pedido = urllib.request.Request(f"http://127.0.0.1:{sessao['porta']}/api/ping",
                                    headers={"X-KG-Token": sessao["token"]})
    try:
        with urllib.request.urlopen(pedido, timeout=2) as r:
            return json.loads(r.read()).get("kg") == "config"
    except (urllib.error.URLError, OSError, ValueError):
        return False


def abrir(projeto, diretorio, navegador=True):
    """Reaproveita ou inicia o painel e tenta abri-lo. Falha com diagnóstico: nunca declara sucesso sem resposta."""
    diretorio = Path(diretorio).resolve()
    sessao = _sessao()
    iniciado = False
    if not _responde(sessao, projeto, diretorio):
        config.dir_config().mkdir(parents=True, exist_ok=True)
        registro = config.dir_config() / "painel.log"
        with open(registro, "wb") as saida:
            proc = subprocess.Popen([sys.executable, str(SCRIPT), "config", "painel", "--projeto", projeto,
                                     "--diretorio", str(diretorio)], stdin=subprocess.DEVNULL, stdout=saida,
                                    stderr=saida, start_new_session=True, env=dict(os.environ))
        iniciado = True
        limite = time.monotonic() + 10
        while time.monotonic() < limite:
            sessao = _sessao()
            if sessao and sessao.get("pid") == proc.pid and _responde(sessao, projeto, diretorio):
                break
            if proc.poll() is not None:
                break
            time.sleep(0.1)
        if not _responde(sessao, projeto, diretorio):
            motivo = registro.read_text(encoding="utf-8", errors="replace").strip()[-600:]
            if proc.poll() is None:
                proc.terminate()
            raise ErroHarness("PAINEL_INDISPONIVEL", "não foi possível iniciar o painel de configuração"
                              + (f": {motivo}" if motivo else " (sem resposta em 10 s)"), str(registro),
                              "Rode 'kg config painel' no terminal para ver o erro")
    url = f"http://127.0.0.1:{sessao['porta']}/#t={sessao['token']}"
    aberto = False
    if navegador and (os.environ.get("BROWSER") or os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")
                      or sys.platform == "darwin"):
        try:
            aberto = webbrowser.open(url)
        except webbrowser.Error:
            aberto = False
    return {"url": url, "aberto": aberto, "servidorIniciado": iniciado, "porta": sessao["porta"],
            **({} if aberto else {"aviso": "o navegador não foi aberto: abra a URL à mão nesta máquina"})}
