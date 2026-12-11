## 1. Implementação e verificação

- [x] 1.1 Implementar índice de vínculos normativos e algoritmo de impacto com limites, caminhos, lacunas e testes de grafo.
- [x] 1.2 Implementar comparação de deltas e detecção de conflitos com resolução/rebase explícitos; testar casos concorrentes e falsos positivos.
- [x] 1.3 Modelar evidências, matriz de cobertura, critérios de verificação e invalidação por revisão/hash; integrar fontes e execução de testes com segurança.
- [x] 1.4 Integrar bloqueios aos estados e arquivamento, relatórios MCP/CLI e blocos Canvas de impacto/conformidade.
- [x] 1.5 Testar regressões, fontes ausentes, drift, falha de testes e auditoria; atualizar skill/README.

## 2. Gate de conclusão

- [x] 2.1 Executar testes de aceitação desta capacidade e suíte de regressão Python (`python3 -m unittest discover -s tests -p 'test_kg*.py'`); se alterar viewer, executar testes JS e ciclo de UI existente.
  - 2026-11-27: Python 893 testes, 1 falha que já existia na main (`test_dados_do_enginex_ficam_registrados`, depende dos dados atuais do enginex).
- [x] 2.2 Conferir todos os requisitos e cenários, registrar evidências e resolver falhas antes de arquivar.
