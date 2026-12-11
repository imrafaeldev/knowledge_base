"""Configuração dos harnesses (spec kg-harness-configuration), em HOME descartável com executáveis falsos."""

import http.client
import json
import os
from pathlib import Path
import threading
import tomllib
import unittest
from unittest.mock import patch

from normas_apoio import TOKEN_FALSO, NormasTeste

from kglib.harness import PAPEIS, adaptadores, capacidades, config, painel

HOSTS = ("claude", "codex", "opencode")


class HarnessTeste(NormasTeste):
    def setUp(self):
        super().setUp()
        self.harnesses_falsos()
        self.home = Path(os.environ["HOME"])
        self.projeto_dir = self.tmp / "projeto-cliente"
        self.projeto_dir.mkdir()

    def salvar(self, harness, papeis=None, **kw):
        return config.salvar(harness, papeis or self.perfil(harness), diretorio=self.projeto_dir, **kw)


class PerfilTest(HarnessTeste):
    def test_capacidades_descobertas_por_harness(self):
        c = {h: capacidades.descobrir(h, self.projeto_dir, True) for h in HOSTS}
        self.assertEqual([c[h]["versao"] for h in HOSTS], ["9.1.0", "9.2.0", "9.3.0"])
        self.assertEqual([p["id"] for p in c["claude"]["provedores"]], ["anthropic"])
        self.assertEqual(c["codex"]["provedores"][0]["modelos"][0]["esforcos"], ["low", "high", "xhigh"])
        self.assertEqual([p["id"] for p in c["opencode"]["provedores"]], ["prov-a", "prov-b"])
        self.assertEqual(c["codex"]["comandos"]["formato"], "$kg:<nome>")

    def test_catalogo_vazio_na_primeira_resposta_e_repetido(self):
        contador = self.tmp / "chamadas"
        arquivo = self.tmp / "oc-catalogo.json"
        (self.tmp / "bin" / "opencode").write_text(
            f'#!/bin/sh\nif [ "$1" = "api" ]; then if [ -f "{contador}" ]; then cat "{arquivo}"; else : > "{contador}"; '
            'echo \'{"data": []}\'; fi; else echo "opencode v9.3.0"; fi\n')
        capacidades._CACHE.clear()
        with patch.object(capacidades, "ESPERA_OPENCODE", 0):
            c = capacidades.descobrir("opencode", self.projeto_dir)
        self.assertEqual([p["id"] for p in c["provedores"]], ["prov-a", "prov-b"])

    def test_perfis_sao_isolados(self):
        for h in HOSTS:
            self.salvar(h)
        antes = config.mostrar()["perfis"]
        self.salvar("opencode", {"medio": {"provedor": "prov-b", "modelo": "m-pequeno", "esforco": "low"}})
        depois = config.mostrar()["perfis"]
        self.assertEqual((depois["claude"], depois["codex"]), (antes["claude"], antes["codex"]))
        self.assertEqual(depois["opencode"]["medio"]["modelo"], "m-pequeno")
        self.assertEqual(depois["opencode"]["alto"]["modelo"], "m-grande")

    def test_sem_heranca_entre_harnesses_e_override_explicito_por_projeto(self):
        self.salvar("claude")
        self.assertEqual(config.resolver("codex"), {})
        self.salvar("claude", {"alto": {"provedor": "anthropic", "modelo": "opus", "esforco": "high"}},
                    projeto="meu")
        r = config.resolver("claude", "meu")
        self.assertEqual((r["alto"]["modelo"], r["alto"]["origem"]), ("opus", "projeto:meu"))
        self.assertEqual(r["medio"]["origem"], "global")
        self.assertEqual(config.resolver("claude", "outro")["alto"]["modelo"], "sonnet")
        self.salvar("claude", {"alto": None}, projeto="meu")
        self.assertEqual(config.mostrar()["projetosComOverride"], [])

    def test_provedor_misto_no_opencode(self):
        self.salvar("opencode", self.perfil("opencode", simples={"provedor": "prov-b", "modelo": "m-pequeno",
                                                                 "esforco": "low"}))
        r = config.resolver("opencode")
        self.assertEqual({r["simples"]["provedor"], r["complexo"]["provedor"]}, {"prov-a", "prov-b"})

    def test_esforco_nao_suportado_nao_grava(self):
        self.salvar("codex")
        antes = config.caminho().read_bytes()
        e = self.erro("ESFORCO_NAO_SUPORTADO", self.salvar, "codex",
                      {"medio": {"provedor": "openai", "modelo": "gpt-mini", "esforco": "xhigh"}})
        self.assertIn("xhigh", e.mensagem)
        self.assertEqual(config.caminho().read_bytes(), antes)

    def test_combinacoes_recusadas_com_motivo(self):
        for harness, entrada, codigo in (
                ("codex", {"provedor": "openai", "modelo": "Luna", "esforco": "low"}, "MODELO_NAO_SUPORTADO"),
                ("codex", {"provedor": "anthropic", "modelo": "gpt-teste", "esforco": "low"}, "PROVEDOR_NAO_SUPORTADO"),
                ("claude", {"provedor": "openai", "modelo": "sonnet", "esforco": "low"}, "PROVEDOR_NAO_SUPORTADO"),
                ("claude", {"provedor": "anthropic", "modelo": "Sonnet 5", "esforco": "low"}, "MODELO_INVALIDO"),
                ("claude", {"provedor": "anthropic", "modelo": "gpt-teste", "esforco": "low"}, "MODELO_NAO_SUPORTADO"),
                ("claude", {"provedor": "anthropic", "modelo": "haiku", "esforco": "ultra"}, "ESFORCO_NAO_SUPORTADO"),
                ("opencode", {"provedor": "prov-c", "modelo": "m-fora", "esforco": ""}, "PROVEDOR_NAO_SUPORTADO"),
                ("opencode", {"provedor": "prov-a", "modelo": "m-grande", "esforco": ""}, "ESFORCO_AUSENTE")):
            with self.subTest(harness=harness, entrada=entrada):
                self.erro(codigo, self.salvar, harness, {"simples": entrada})
        self.salvar("claude", {"simples": {"provedor": "anthropic", "modelo": "claude-haiku-5-5", "esforco": "high"}})

    def test_credenciais_nao_sao_aceitas_nem_ecoadas(self):
        e = self.erro("CONFIG_CAMPO_PROIBIDO", self.salvar, "claude", {"simples": {
            "provedor": "anthropic", "modelo": "sonnet", "esforco": "low", "apiKey": "sk-segredo-123456"}})
        self.assertNotIn("sk-segredo", str(e))
        e = self.erro("CONFIG_SEGREDO", self.salvar, "opencode", {"simples": {
            "provedor": "prov-a", "modelo": TOKEN_FALSO, "esforco": ""}})
        self.assertNotIn("ghp_abc", str(e))
        self.assertFalse(config.caminho().exists())

    def test_revisao_otimista_arquivo_privado_e_politica(self):
        self.assertEqual(self.salvar("claude")["revisao"], 1)
        self.assertFalse(self.salvar("claude")["mudou"])
        self.erro("CONFIG_CONFLITANTE", self.salvar, "codex", revisao=0)
        self.assertEqual(config.caminho().stat().st_mode & 0o777, 0o600)
        config.salvar("claude", None, escalonamento={"habilitado": True}, paralelismo=3)
        self.assertTrue(config.ler()["escalonamento"]["habilitado"])
        self.erro("CONFIG_INVALIDA", config.salvar, "claude", None, escalonamento={"maxTentativas": 0})

    def test_sem_catalogo_aceita_entrada_explicita_sem_inventar_variante(self):
        (self.home / ".codex" / "models_cache.json").unlink()
        capacidades._CACHE.clear()
        r = self.salvar("codex", {"simples": {"provedor": "openai", "modelo": "qualquer-modelo", "esforco": "low"}})
        self.assertTrue(any("à mão" in a for a in r["avisos"]))


class AdapterTest(HarnessTeste):
    def aplicar(self, harness, **kw):
        return adaptadores.aplicar(harness, None, "projeto", self.projeto_dir, **kw)

    def pasta(self, harness):
        return adaptadores.base(harness, "projeto", self.projeto_dir)

    def test_formato_nativo_dos_cinco_agentes(self):
        for h in HOSTS:
            self.salvar(h)
            self.aplicar(h)
        claude = (self.pasta("claude") / "agents" / "kg-alto.md").read_text()
        self.assertIn("name: kg-alto\n", claude)
        self.assertIn("model: sonnet\neffort: medium\n", claude)
        codex = tomllib.loads((self.pasta("codex") / "agents" / "kg-alto.toml").read_text())
        self.assertEqual((codex["name"], codex["model"], codex["model_reasoning_effort"]),
                         ("kg-alto", "gpt-teste", "high"))
        self.assertNotIn("model_provider", codex)
        self.assertIn("kg_sobre_arquivo", codex["developer_instructions"])
        oc = (self.pasta("opencode") / "agents" / "kg-orquestrador.md").read_text()
        self.assertIn('model: "prov-a/m-grande#high"', oc)
        self.assertIn("mode: all", oc)
        for h in HOSTS:
            self.assertEqual(len(list((self.pasta(h) / "agents").glob("kg-*"))), 5)

    def test_comandos_nativos_com_os_nomes_reais(self):
        for h in HOSTS:
            self.salvar(h)
            self.aplicar(h)
        for nome in adaptadores.FLUXOS:
            self.assertTrue((self.pasta("claude") / "commands" / "kg" / f"{nome}.md").is_file())
            self.assertTrue((self.pasta("opencode") / "commands" / f"kg:{nome}.md").is_file())
            skill = (self.pasta("codex") / "skills" / f"kg-{nome}" / "SKILL.md").read_text()
            self.assertIn(f'name: "kg:{nome}"', skill)
        apply = (self.pasta("claude") / "commands" / "kg" / "apply.md").read_text()
        self.assertIn("model: sonnet\neffort: medium\n", apply)
        self.assertIn('harness: "claude"', apply)
        self.assertIn("agent: kg-orquestrador", (self.pasta("opencode") / "commands" / "kg:apply.md").read_text())
        self.assertIn("agent: plan", (self.pasta("opencode") / "commands" / "kg:explore.md").read_text())

    def test_preview_diff_idempotencia_e_plano_desatualizado(self):
        self.salvar("claude")
        p = adaptadores.preview("claude", None, "projeto", self.projeto_dir)
        self.assertEqual({a["acao"] for a in p["arquivos"]}, {"criar"})
        self.assertIn("+model: sonnet", next(a["diff"] for a in p["arquivos"] if "kg-alto" in a["arquivo"]))
        self.assertFalse(self.pasta("claude").exists(), "preview não escreve")
        self.assertTrue(self.aplicar("claude", plano=p["plano"])["mudou"])
        r = self.aplicar("claude")
        self.assertEqual((r["mudou"], r["alterados"], r["backups"]), (False, [], []))
        self.erro("PLANO_DESATUALIZADO", self.aplicar, "claude", plano=p["plano"])

    def test_agente_de_terceiro_e_preservado(self):
        meu = self.pasta("claude") / "agents" / "meu-agente.md"
        meu.parent.mkdir(parents=True)
        meu.write_text("---\nname: meu-agente\n---\nmeu\n")
        homonimo = meu.with_name("kg-medio.md")
        homonimo.write_text("---\nname: kg-medio\n---\nfeito à mão\n")
        self.salvar("claude")
        e = self.erro("ARQUIVO_DE_TERCEIRO", self.aplicar, "claude")
        self.assertEqual(e.extra["conflitos"], [str(homonimo)])
        self.assertEqual(homonimo.read_text(), "---\nname: kg-medio\n---\nfeito à mão\n")
        self.assertFalse((meu.parent / "kg-alto.md").exists(), "nada é aplicado pela metade")
        r = self.aplicar("claude", forcar=True)
        self.assertEqual(Path(r["backups"][0]).read_text(), "---\nname: kg-medio\n---\nfeito à mão\n")
        self.assertEqual(meu.read_text(), "---\nname: meu-agente\n---\nmeu\n")
        adaptadores.reverter("claude", "projeto", self.projeto_dir)
        self.assertEqual(homonimo.read_text(), "---\nname: kg-medio\n---\nfeito à mão\n")
        self.assertFalse((meu.parent / "kg-alto.md").exists())

    def test_perfil_incompleto_ou_que_deixou_de_ser_valido_nao_aplica(self):
        self.salvar("claude", {"alto": self.perfil("claude")["alto"]})
        self.erro("PERFIL_INCOMPLETO", self.aplicar, "claude")
        self.salvar("codex")
        (self.home / ".codex" / "models_cache.json").write_text(json.dumps({"models": [
            {"slug": "outro", "supported_reasoning_levels": [{"effort": "low"}]}]}))
        capacidades._CACHE.clear()
        self.erro("MODELO_NAO_SUPORTADO", self.aplicar, "codex")
        self.assertFalse(self.pasta("codex").exists())

    def test_falha_no_meio_restaura_o_estado_anterior(self):
        self.salvar("claude")
        self.aplicar("claude")
        antes = {p: p.read_text() for p in self.pasta("claude").rglob("*.md")}
        self.salvar("claude", self.perfil("claude", **{p: {"provedor": "anthropic", "modelo": "opus",
                                                           "esforco": "high"} for p in PAPEIS}))

        def ponto(nome, i=0):
            if i == 3:
                raise OSError("disco cheio")

        with patch.object(adaptadores, "ponto", ponto):
            e = self.erro("APLICACAO_FALHOU", self.aplicar, "claude")
        self.assertTrue(e.extra["restaurado"])
        self.assertEqual({p: p.read_text() for p in self.pasta("claude").rglob("*.md")}, antes)
        self.assertEqual(list(self.pasta("claude").rglob("*.tmp-kg")), [])

    def test_interrupcao_do_processo_e_recuperada(self):
        self.salvar("claude")

        class Morte(BaseException):
            pass

        def ponto(nome, i=0):
            if i == 4:
                raise Morte()

        with patch.object(adaptadores, "ponto", ponto), self.assertRaises(Morte):
            self.aplicar("claude")
        s = adaptadores.situacao("claude", "projeto", self.projeto_dir)
        self.assertEqual(s["estado"], "interrompido")
        r = self.aplicar("claude")
        self.assertTrue(r["recuperado"]["restaurados"])
        self.assertEqual(adaptadores.situacao("claude", "projeto", self.projeto_dir)["estado"], "ok")

    def test_doutor_aponta_divergencias_e_reverter_respeita_edicao(self):
        self.salvar("claude")
        self.aplicar("claude")
        arquivo = self.pasta("claude") / "agents" / "kg-alto.md"
        arquivo.write_text(arquivo.read_text() + "editado\n")
        s = adaptadores.situacao("claude", "projeto", self.projeto_dir)
        self.assertEqual(s["estado"], "divergente")
        self.assertTrue(s["avisos"])
        self.erro("EDITADO_DEPOIS", adaptadores.reverter, "claude", "projeto", self.projeto_dir)
        adaptadores.reverter("claude", "projeto", self.projeto_dir, forcar=True)
        self.assertEqual(list(self.pasta("claude").rglob("*.md")), [])

    def test_aviso_de_reinicio_e_de_hook(self):
        self.salvar("codex")
        avisos = " ".join(self.aplicar("codex")["avisos"])
        self.assertIn("/hooks", avisos)
        self.assertIn("Reinicie", avisos)

    def test_instalar_e_desinstalar_cuidam_so_do_que_e_do_kg(self):
        meu = self.home / ".claude" / "commands" / "kg" / "explore.md"
        meu.parent.mkdir(parents=True)
        meu.write_text("meu comando\n")
        r = self.kg("instalar", "--alvos", "claude,codex,opencode")
        self.assertIn("pertence ao usuário", r.stdout)
        self.assertEqual(meu.read_text(), "meu comando\n")
        self.assertTrue((self.home / ".claude" / "commands" / "kg" / "propose.md").is_file())
        self.assertTrue((self.home / ".config" / "opencode" / "commands" / "kg:apply.md").is_file())
        self.assertTrue((self.home / ".codex" / "skills" / "kg-verify" / "SKILL.md").is_file())
        self.kg("desinstalar", "--alvos", "claude,codex,opencode")
        self.assertEqual(meu.read_text(), "meu comando\n")
        self.assertFalse((self.home / ".claude" / "commands" / "kg" / "propose.md").exists())
        self.assertEqual(list((self.home / ".codex" / "skills").glob("kg-*")), [])

    def test_cli_config(self):
        args = ("--harness", "claude", "--diretorio", str(self.projeto_dir))
        for papel in PAPEIS:
            self.kg("config", "definir", *args, "--papel", papel, "--provedor", "anthropic", "--modelo", "sonnet",
                    "--esforco", "low")
        self.kg("config", "preview", *args, "--escopo", "projeto")
        self.kg("config", "aplicar", *args, "--escopo", "projeto")
        r = self.kg_json("config", "mostrar")
        self.assertEqual(r["perfis"]["claude"]["simples"]["modelo"], "sonnet")
        self.assertEqual(r["perfis"]["codex"], {})


class PainelTest(HarnessTeste):
    def setUp(self):
        super().setUp()
        self.servidor = painel.criar_servidor("teste", self.projeto_dir)
        self.porta = self.servidor.server_address[1]
        threading.Thread(target=self.servidor.serve_forever, daemon=True).start()

    def tearDown(self):
        self.servidor.shutdown()
        self.servidor.server_close()
        super().tearDown()

    def pedir(self, metodo, rota, corpo=None, token=True, origem=True, host=None, cabecalhos=None):
        c = http.client.HTTPConnection("127.0.0.1", self.porta, timeout=30)
        h = {"Host": host or f"127.0.0.1:{self.porta}"}
        if token:
            h["X-KG-Token"] = self.servidor.token if token is True else token
        if metodo == "POST":
            h["Content-Type"] = "application/json"
            if origem:
                h["Origin"] = f"http://127.0.0.1:{self.porta}" if origem is True else origem
        h.update(cabecalhos or {})
        dados = corpo if isinstance(corpo, (bytes, type(None))) else json.dumps(corpo).encode()
        c.request(metodo, rota, dados, h)
        r = c.getresponse()
        texto = r.read()
        c.close()
        return r.status, dict(r.getheaders()), texto

    def salvar_pelo_painel(self, **kw):
        corpo = {"harness": "claude", "revisao": config.ler()["revisao"], "papeis": self.perfil("claude")}
        return self.pedir("POST", "/api/salvar", corpo, **kw)

    def test_fluxo_completo_pelo_painel(self):
        status, _, texto = self.pedir("GET", "/api/estado")
        self.assertEqual(status, 200)
        self.assertEqual(set(json.loads(texto)["harnesses"]), set(HOSTS))
        self.assertEqual(self.salvar_pelo_painel()[0], 200)
        status, _, texto = self.pedir("POST", "/api/preview", {"harness": "claude", "escopo": "projeto"})
        plano = json.loads(texto)["plano"]
        status, _, texto = self.pedir("POST", "/api/aplicar", {"harness": "claude", "escopo": "projeto"})
        self.assertEqual((status, json.loads(texto)["codigo"]), (422, "PLANO_AUSENTE"))
        status, _, _ = self.pedir("POST", "/api/aplicar", {"harness": "claude", "escopo": "projeto", "plano": plano})
        self.assertEqual(status, 200)
        self.assertTrue((self.projeto_dir / ".claude" / "agents" / "kg-simples.md").is_file())
        self.assertEqual(self.pedir("POST", "/api/reverter", {"harness": "claude", "escopo": "projeto"})[0], 200)

    def test_combinacao_invalida_nao_grava(self):
        corpo = {"harness": "codex", "revisao": 0, "papeis": {"medio": {"provedor": "openai", "modelo": "gpt-mini",
                                                                        "esforco": "xhigh"}}}
        status, _, texto = self.pedir("POST", "/api/salvar", corpo)
        self.assertEqual((status, json.loads(texto)["codigo"]), (422, "ESFORCO_NAO_SUPORTADO"))
        self.assertFalse(config.caminho().exists())

    def test_origem_externa_token_host_e_tipo_sao_recusados_sem_mutacao(self):
        for kw in ({"origem": "http://mal.example"}, {"origem": False}, {"origem": "null"},
                   {"token": False}, {"token": "errado"}, {"host": "mal.example"},
                   {"host": f"192.168.0.10:{self.porta}"},
                   {"cabecalhos": {"Sec-Fetch-Site": "cross-site"}},
                   {"cabecalhos": {"Content-Type": "text/plain"}}):
            with self.subTest(**kw):
                status, cabecalhos, _ = self.salvar_pelo_painel(**kw)
                self.assertIn(status, (403, 415))
                self.assertNotIn("Access-Control-Allow-Origin", cabecalhos)
        status, cabecalhos, _ = self.pedir("OPTIONS", "/api/salvar")
        self.assertEqual(status, 405)
        self.assertNotIn("Access-Control-Allow-Origin", cabecalhos)
        self.assertEqual(self.pedir("GET", "/api/estado", token=False)[0], 403)
        self.assertEqual(self.pedir("GET", "/", token=False, host="mal.example")[0], 403)
        self.assertFalse(config.caminho().exists())

    def test_corpo_invalido_rotas_estaticas_e_cabecalhos(self):
        self.assertEqual(self.pedir("POST", "/api/salvar", b"{" )[0], 400)
        self.assertEqual(self.pedir("POST", "/api/salvar", b"[1]")[0], 400)
        self.assertEqual(self.pedir("POST", "/api/salvar", b" " * 70000)[0], 413)
        self.assertEqual(self.pedir("POST", "/api/nada", {})[0], 404)
        status, cabecalhos, _ = self.pedir("GET", "/", token=False)
        self.assertEqual(status, 200)
        self.assertIn("frame-ancestors 'none'", cabecalhos["Content-Security-Policy"])
        for rota in ("/../scripts/kg.py", "/app.js", "/graph.json", "/api/../config.html"):
            self.assertEqual(self.pedir("GET", rota)[0], 404, rota)

    def test_escuta_ampla_e_recusada_e_o_visualizador_continua_somente_leitura(self):
        for host in ("0.0.0.0", "192.168.0.2", "::"):
            self.erro("ESCUTA_RECUSADA", painel.criar_servidor, "teste", self.projeto_dir, 0, host)
        from kglib.servidor import criar_servidor

        viewer = painel.REPO
        with patch.dict(os.environ, {"KG_REPO": str(viewer)}):
            s = criar_servidor(self.raiz, 0, "127.0.0.1")
        threading.Thread(target=s.serve_forever, daemon=True).start()
        try:
            c = http.client.HTTPConnection("127.0.0.1", s.server_address[1], timeout=10)
            c.request("POST", "/api/salvar", b"{}", {"Content-Type": "application/json"})
            self.assertEqual(c.getresponse().status, 405)
            c.close()
        finally:
            s.shutdown()
            s.server_close()


class AbrirTest(HarnessTeste):
    def test_abrir_inicia_reaproveita_e_devolve_url(self):
        r = painel.abrir("teste", self.projeto_dir, navegador=False)
        try:
            self.assertTrue(r["servidorIniciado"])
            self.assertFalse(r["aberto"])
            self.assertRegex(r["url"], r"^http://127\.0\.0\.1:\d+/#t=[\w-]{30,}$")
            self.assertIn("abra a URL", r["aviso"])
            de_novo = painel.abrir("teste", self.projeto_dir, navegador=False)
            self.assertEqual((de_novo["porta"], de_novo["servidorIniciado"]), (r["porta"], False))
            self.assertEqual((config.dir_config() / "painel.json").stat().st_mode & 0o777, 0o600)
        finally:
            os.kill(json.loads((config.dir_config() / "painel.json").read_text())["pid"], 15)

    def test_servidor_que_nao_sobe_e_diagnosticado(self):
        with patch.object(painel, "SCRIPT", self.tmp / "nao-existe.py"):
            e = self.erro("PAINEL_INDISPONIVEL", painel.abrir, "teste", self.projeto_dir, False)
        self.assertIn("nao-existe.py", e.mensagem)


if __name__ == "__main__":
    unittest.main()
