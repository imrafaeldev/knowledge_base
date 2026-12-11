# Evidências — kg-impact-conformance

Registradas em 2026-11-27 no branch `kg/fase-0`. Comandos: `python3 -m unittest discover -s tests -p 'test_kg*.py'` e,
no navegador, `cd tests/viewer && node --test --test-concurrency=1 test_changes.mjs`.

| Requisito / cenário | Evidência |
|---|---|
| Dependência transitiva | `test_kg_impacto.ImpactoTest.test_dependencia_transitiva_com_caminho_e_razao` |
| Grafo incompleto | `…test_grafo_incompleto_expoe_a_lacuna_sem_inventar_entidades` |
| Alterações incompatíveis | `test_kg_impacto.ConflitoTest.test_remocao_contra_modificacao_sinaliza_ambas_e_impede_consolidar` |
| Aviso inferido | `…test_mesmo_arquivo_e_requisitos_diferentes_e_so_aviso` |
| Teste falha | `test_kg_impacto.ConformidadeTest.test_teste_que_falha_impede_verificar_e_arquivar_ate_passar` |
| Evidência ausente | `…test_tarefa_concluida_sem_evidencia_fica_nao_verificado` |
| Fonte mudou | `…test_fonte_mudou_desatualiza_e_bloqueia_o_arquivo` |
| Alteração fora da Change | `test_kg_impacto.DriftTest.test_mudanca_fora_da_change_sinaliza_e_conserva_o_requisito` |

## Limites

- Evidência registrada pelo MCP é **declarada** pelo agente; só `kg change evidencia --executar` captura comando e
  código de saída. No E2E, as três harnesses registraram evidência declarada.
- Drift compara hash das fontes: mudança no arquivo citado acusa o requisito mesmo quando o comportamento continua
  atendido (visto no E2E); quem lê decide.
- O impacto cobre só o que o grafo e as specs conhecem; a similaridade de texto é um sinal simples (palavras em comum).
