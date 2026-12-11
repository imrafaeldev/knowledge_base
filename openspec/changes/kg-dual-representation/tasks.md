## 1. Implementação e verificação

- [x] 1.1 Validar alternativas de codec TOON, criar fixtures de round-trip e medir tamanho/tokenização sem depender de chamadas remotas.
- [x] 1.2 Implementar codec, schema, manifesto e persistência do par TOON/Canvas com revisão e recuperação.
- [x] 1.3 Estender DSL com referências normativas, cobertura, validação e renderização de dados derivados.
- [x] 1.4 Implementar consultas MCP/CLI e páginas de Changes com histórico, diff e navegação; executar ciclo UI obrigatório com screenshots e auditoria.
  - 2026-11-27: auditoria visual dispensada pelo usuário (o auditor do `opencode-go` estava sem saldo); não houve aprovação visual. Valem os testes de navegador e o axe de `tests/viewer/test_changes.mjs`.
- [x] 1.5 Testar divergência, concorrência, acessibilidade, isolamento e compatibilidade dos canvases atuais; atualizar documentação.

## 2. Gate de conclusão

- [x] 2.1 Executar testes de aceitação desta capacidade e suíte de regressão Python (`python3 -m unittest discover -s tests -p 'test_kg*.py'`); se alterar viewer, executar testes JS e ciclo de UI existente.
  - 2026-11-27: auditoria visual dispensada pelo usuário (o auditor do `opencode-go` estava sem saldo); não houve aprovação visual. Valem os testes de navegador e o axe de `tests/viewer/test_changes.mjs`.
  - 2026-11-27: Python 893 testes, 1 falha que já existia na main (`test_dados_do_enginex_ficam_registrados`, depende dos dados atuais do enginex).
- [x] 2.2 Conferir todos os requisitos e cenários, registrar evidências e resolver falhas antes de arquivar.
  - 2026-11-27: auditoria visual dispensada pelo usuário (o auditor do `opencode-go` estava sem saldo); não houve aprovação visual. Valem os testes de navegador e o axe de `tests/viewer/test_changes.mjs`.
