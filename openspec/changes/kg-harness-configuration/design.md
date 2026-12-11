## Context

O usuário utiliza Codex, Claude Code e OpenCode e quer definir modelo, provedor e esforço por nível de tarefa, independentemente para cada harness, sem editar múltiplos arquivos manualmente.

Dependências: Nenhuma das novas Changes; reutiliza servidor, instalação e diagnóstico atuais. É pré-requisito para kg-agent-orchestration.

## Goals / Non-Goals

**Goals:** Criar /kg:config, que abre painel local no browser para configurar cinco agentes por harness. Configurar simples, medio, alto, complexo e orquestrador com provedor, modelo e esforço/variante conforme capacidades reais. Descobrir configurações/modelos disponíveis quando suportado; validar, visualizar diff e aplicar adapters nativos de forma idempotente, com backup. Preservar configurações de terceiros, não armazenar credenciais nem exigir API própria do KG.

**Non-Goals:** criar um novo harness, reescrever o KG inteiro ou introduzir dependência operacional de um provedor de LLM próprio. Nenhuma funcionalidade obrigatória da fase 0 é adiada.

## Decisions

1. Configuração global local separada de dados versionados dos projetos, com perfis independentes por harness. Possível override por projeto explícito e visível; não herdar perfil de outro harness silenciosamente. Segredos ficam no mecanismo nativo de autenticação do harness.

2. /kg:config usa CLI/MCP para iniciar ou reutilizar servidor loopback e abrir URL local. Adicionar rotas de escrita dedicadas somente em loopback, verificando Host/Origin e token de sessão/CSRF; não transformar rotas públicas de leitura do viewer em edição remota.

3. Cinco papéis fixos: simples, medio, alto, complexo e orquestrador. Registro de capacidades por adapter traduz modelo/provedor/esforço ao formato nativo e recusa combinações não suportadas. Identificadores reais são descobertos ou informados/validados, não inferidos por apelidos de marketing.

4. Reutilizar instalacao e doutor; preview, diff, validação, backup e rollback antes de aplicar arquivos gerenciados. Alteração preserva configurações e agentes alheios ao KG. Mostrar quando o harness exige reinício ou aprovação de hook.

5. Exemplos de presets do usuário, não defaults obrigatórios nem IDs de API garantidos: OpenAI simples Luna medium, medio Luna xhigh, alto Terra high, complexo Sol high, orquestrador Luna high; Anthropic simples Haiku high, medio Sonnet medium, alto Sonnet high, complexo Opus high, orquestrador Sonnet medium. OpenCode permite combinações de provedores que estiverem realmente habilitados.

## Risks / Trade-offs

- Nem todos os harnesses permitem escolher provedor e esforço por agente da mesma forma; apresentar incompatibilidade explícita e solução suportada, nunca simular suporte.
- O painel introduz escrita no produto atualmente predominantemente de leitura; delimitar superfície e executar ciclo obrigatório de UI.

## Migration Plan

Implementar incrementalmente respeitando as dependências. Manter APIs existentes compatíveis, usar fixtures e dados descartáveis e não alterar dados de projetos reais sem autorização. O cutover definitivo pertence a `kg-openspec-migration`.
