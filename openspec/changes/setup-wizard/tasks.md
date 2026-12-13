## 1. Estado e configuração compartilhada

- [x] 1.1 Mapear precedência de banco, instalações existentes, destinos de credenciais e capacidades de harness; verificar o plano contra os fluxos CLI e web existentes.
- [x] 1.2 Implementar estado de bootstrap fora do banco e detecção de configuração existente, com proteção contra concorrência e gravação segura; testar primeira execução, instalação existente e falhas.
- [x] 1.3 Implementar seleção e teste dos backends existentes e aplicação confirmada sem migração de dados; testar SQLite e simular falhas dos serviços remotos sem segredos.
- [x] 1.4 Reutilizar validação e aplicação dos perfis existentes por harness e papel; testar modelos, esforços, incompatibilidade e configuração concorrente.

## 2. Interfaces

- [x] 2.1 Implementar wizard CLI interativo e reabertura explícita, preservando comandos não interativos; testar conclusão, cancelamento e ausência de terminal.
- [x] 2.2 Expor bootstrap web limitado e protegido mesmo sem banco ativo; testar acesso autorizado, rejeição de requisições de terceiros e ausência de segredos nas respostas.
- [x] 2.3 Implementar wizard web acessível e responsivo para banco e perfis, incluindo revisão, erros e reconfiguração; testar navegação por teclado e fluxos de primeira execução e falha.

## 3. Integração e documentação

- [x] 3.1 Testar estado compartilhado entre CLI e web, persistência após reinício, precedência explícita e preservação de instalações existentes.
- [ ] 3.2 Validar o fluxo de conexão real com Turso, Neon e Supabase somente com bancos de teste dedicados disponíveis; registrar limites e deixar pendências explícitas se faltarem credenciais.
- [x] 3.3 Documentar primeiro uso, reconfiguração, armazenamento de segredos, ausência de migração e modos de conexão efetivamente validados; revisar com os resultados dos testes.

O fluxo automático de `kg serve` foi exercitado no navegador com PostgreSQL
local. A revisão abriu durante o carregamento dos catálogos de modelos.
Uma URL inválida foi rejeitada, e a URL corrigida ativou PostgreSQL na mesma
porta após a confirmação.
Com SQLite e um catálogo OpenCode de teste, naveguei por teclado e apliquei
os cinco papéis antes da troca de banco. Recarregar a página recuperou a
transição após uma interrupção simulada no pedido para continuar.
