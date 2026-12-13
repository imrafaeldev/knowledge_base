## Context

O `kg-store` já reconhece URLs `postgres://` e `postgresql://` e usa SQLx com TLS; a CLI habilita a feature PostgreSQL e aceita `KG_DATABASE_URL`. As migrações PostgreSQL já existem. Compatibilidade real com os serviços e seus modos de conexão ainda não foi verificada.

## Goals / Non-Goals

**Goals:**
- Reutilizar a camada PostgreSQL e verificar os fluxos exigidos na spec em ambos os provedores.
- Tornar erros úteis sem revelar dados sensíveis.

**Non-Goals:**
- Provisionar projetos, gerenciar contas ou usar APIs de autenticação, storage e realtime do Supabase.
- Migrar automaticamente dados entre bancos ou prometer compatibilidade com todo modo de pool de cada provedor.

## Decisions

1. Usar URLs PostgreSQL e o backend existente, corrigindo incompatibilidades comprovadas na camada compartilhada. Alternativa: drivers específicos por provedor, que duplicariam funcionalidade sem evidência de necessidade.
2. Exigir conexões seguras conforme configuração do provedor e documentar endpoints e parâmetros realmente testados. Não assumir que conexões diretas e todos os poolers suportam as mesmas operações.
3. Criar testes de integração opt-in com bancos dedicados e variáveis de ambiente separadas para cada provedor; testes comuns não exigem credenciais nem rede. Testes reais só podem ser declarados aprovados quando executados nos dois serviços.
4. Não registrar URLs com credenciais, inclusive em erros e saídas de testes. Documentar exemplos com placeholders e uso de variáveis de ambiente.

## Risks / Trade-offs

- [Poolers podem ter restrições de sessão ou comandos preparados] → Verificar cada endpoint documentado e excluir explicitamente os não validados.
- [Testes podem alterar dados remotos] → Usar apenas bancos dedicados e avisar que migrações e testes escrevem neles.
- [TLS, rede e credenciais variam por ambiente] → Falhar com diagnóstico sanitizado; não desabilitar verificação para fazer testes passarem.
- [Credenciais ou serviços indisponíveis] → Registrar a validação real como pendente, sem inferir compatibilidade a partir de PostgreSQL local.

## Migration Plan

Não há migração automática entre bancos. Para adoção, configurar um banco dedicado, fornecer sua URL segura e executar a inicialização normal; para voltar atrás, restaurar a configuração anterior, preservando o banco remoto. A transferência de dados existentes exige procedimento separado e backup.
