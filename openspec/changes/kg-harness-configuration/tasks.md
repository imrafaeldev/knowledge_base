## 1. Implementação e verificação

- [x] 1.1 Mapear versões e capacidades verificáveis dos três harnesses, contratos nativos e limitações; criar fixtures de instalação.
- [x] 1.2 Implementar schema de configuração local, validação e resolução de perfil, armazenamento seguro e testes de isolamento.
- [x] 1.3 Implementar adapters Codex, Claude Code e OpenCode com preview, backup, rollback, idempotência e doutor; validar em ambientes descartáveis.
- [x] 1.4 Implementar /kg:config, servidor local seguro e painel de cinco agentes; executar ciclo UI obrigatório e testes de segurança.
  - 2026-11-27: auditoria visual dispensada pelo usuário (o auditor do `opencode-go` estava sem saldo); não houve aprovação visual. Valem os testes de navegador e o axe de `tests/viewer/test_changes.mjs`.
- [x] 1.5 Testar escolha de modelos, esforços inválidos, configuração de terceiros, reinício/reaplicação e documentação dos presets ilustrativos.

## 2. Gate de conclusão

- [x] 2.1 Executar testes de aceitação desta capacidade e suíte de regressão Python (`python3 -m unittest discover -s tests -p 'test_kg*.py'`); se alterar viewer, executar testes JS e ciclo de UI existente.
  - 2026-11-27: auditoria visual dispensada pelo usuário (o auditor do `opencode-go` estava sem saldo); não houve aprovação visual. Valem os testes de navegador e o axe de `tests/viewer/test_changes.mjs`.
  - 2026-11-27: Python 893 testes, 1 falha que já existia na main (`test_dados_do_enginex_ficam_registrados`, depende dos dados atuais do enginex).
- [x] 2.2 Conferir todos os requisitos e cenários, registrar evidências e resolver falhas antes de arquivar.
  - 2026-11-27: auditoria visual dispensada pelo usuário (o auditor do `opencode-go` estava sem saldo); não houve aprovação visual. Valem os testes de navegador e o axe de `tests/viewer/test_changes.mjs`.
