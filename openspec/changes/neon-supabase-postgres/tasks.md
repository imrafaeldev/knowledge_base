## 1. Diagnóstico e implementação

- [x] 1.1 Examinar inicialização, migrações, erros e testes PostgreSQL existentes; registrar quais endpoints de cada provedor serão verificados.
- [x] 1.2 Ajustar a camada PostgreSQL compartilhada apenas onde houver incompatibilidades demonstradas; verificar com testes automatizados de conexão, persistência e atomicidade.
- [x] 1.3 Sanitizar mensagens e logs de erros de conexão para não revelar credenciais; verificar com testes que usem credenciais fictícias.

## 2. Validação e documentação

- [x] 2.1 Criar testes opt-in para Neon e Supabase com variáveis separadas e bancos dedicados, cobrindo inicialização, gravação, reinício/leitura e rollback; verificar que a suíte padrão não requer rede ou segredos.
- [ ] 2.2 Executar os testes nos dois provedores e registrar endpoints, resultados e limitações; se faltarem credenciais, deixar a tarefa pendente.
- [ ] 2.3 Documentar configuração, TLS, exemplos sem segredos, bancos de teste dedicados e apenas os modos validados; revisar as instruções contra os resultados reais.
- [x] 2.4 Executar os testes existentes dos backends e da CLI para verificar ausência de regressão em SQLite, Turso e PostgreSQL.

## Evidências

- PostgreSQL 18 local descartável: a suíte de integração conferiu migrações, gravação, releitura com nova conexão e rollback com `sslmode=verify-full`. O teste recusou um hostname ausente do certificado. `cargo test --workspace` conferiu CLI, SQLite e o código compartilhado, sem serviços remotos.
- Alvos da próxima rodada: Neon direto e Supabase direto ou pooler de sessão em rede IPv4. Os endpoints hospedados exigem URLs de bancos dedicados. A conexão Turso real também está pendente.
- SQLx 0.8 ignora `channel_binding=require`. URLs que o exigem usam um cliente PostgreSQL que aplica SCRAM-SHA-256-PLUS. Em PostgreSQL 18 local com certificado ECDSA P-384, a integração confirmou migração, persistência e rollback com a opção obrigatória. Uma conexão com hostname incompatível e uma autenticação sem channel binding foram recusadas. O assistente mostrou uma mensagem segura para senha incorreta.
