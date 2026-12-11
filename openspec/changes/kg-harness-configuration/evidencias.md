# Evidências — kg-harness-configuration

Registradas em 2026-11-27 no branch `kg/fase-0`. Comandos: `python3 -m unittest discover -s tests -p 'test_kg*.py'` e,
no navegador, `cd tests/viewer && node --test --test-concurrency=1 test_changes.mjs`.

| Requisito / cenário | Evidência |
|---|---|
| Perfis isolados | `test_kg_harness.PerfilTest.test_perfis_sao_isolados` |
| Servidor indisponível | `test_kg_harness.AbrirTest.test_servidor_que_nao_sobe_e_diagnosticado` |
| Esforço não suportado | `…test_esforco_nao_suportado_nao_grava`; `PainelTest.test_combinacao_invalida_nao_grava`; `test_changes.mjs` |
| Provedor misto | `…test_provedor_misto_no_opencode` |
| Agente de terceiros | `test_kg_harness.AdapterTest.test_agente_de_terceiro_e_preservado` |
| Falha de escrita | `…test_falha_no_meio_restaura_o_estado_anterior`; `…test_interrupcao_do_processo_e_recuperada` |
| Origem externa | `test_kg_harness.PainelTest.test_origem_externa_token_host_e_tipo_sao_recusados_sem_mutacao` |
| Escuta ampla | `…test_escuta_ampla_e_recusada_e_o_visualizador_continua_somente_leitura` |

## Capacidades conferidas (1.1)

Claude Code 2.1.332, Codex CLI 0.171.0 e OpenCode 2.4.2; tabela e limitações no README ("Modelos por harness").
Os adapters foram validados em pastas descartáveis e, com os harnesses reais, no E2E
(`../kg-openspec-migration/e2e-2026-11-27.md`). A configuração global dos harnesses não foi alterada.

## Limites

- Codex não tem comando `/kg:config`: o equivalente é a skill `$kg:config`.
- No Claude Code não há catálogo local: modelo e esforço por modelo só se confirmam na execução.

## Auditoria visual dispensada

Em 2026-11-27 o usuário dispensou o ciclo de UI (auditor sem saldo; ver `../kg-dual-representation/evidencias.md`). Não
há aprovação visual; valem os testes de segurança do painel e os testes de navegador.
