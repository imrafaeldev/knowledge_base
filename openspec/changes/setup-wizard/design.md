## Context

`kg install` roda antes de abrir o armazenamento e configura os hosts de agentes. O backend é selecionado por URL ao iniciar o processo. Já existe uma tela web de configuração de perfis por harness e infraestrutura de validação e aplicação em `kg-engine`; o orquestrador delega usando esses perfis, sem executar os modelos diretamente.

O argumento `--database-url` ou `KG_DATABASE_URL` prevalece sobre o endereço padrão SQLite. Turso também aceita `KG_DATABASE_TOKEN` e `KG_REPLICA_PATH`. O instalador atual pode gravar a URL fornecida na configuração MCP do host, inclusive em escopo de projeto; esse caminho deve ser revisto para não copiar credenciais. Perfis ficam em `harness.json` sob `KG_CONFIG_DIR` ou o diretório XDG do usuário, com revisão e trava; os harnesses de perfil são Codex, Claude e OpenCode, e os papéis são simples, medio, alto, complexo e orquestrador. A instalação de hosts também conhece Cursor, mas isso não implica suporte a perfis Cursor.

O servidor principal exige um `Kg` com banco aberto, e `kg_store::open` executa migrações. O painel local separado já usa loopback, token de sessão e validação de origem; é o ponto de partida para estudar um bootstrap web independente do banco, não uma autorização para expor gravações no servidor principal.

## Goals / Non-Goals

**Goals:**
- Compartilhar estado, validação e resultado entre wizard CLI e web, inclusive quando nenhum banco está configurado.
- Preservar precedência das configurações explícitas e evitar sobrescritas ou migração silenciosa de dados.

**Non-Goals:**
- Criar contas, provisionar bancos, comprar planos ou migrar dados entre backends.
- Instalar modelos ou garantir acesso a modelos e provedores externos.
- Alterar as regras de classificação e delegação de tarefas.

## Decisions

1. **Bootstrap fora do banco escolhido:** manter o estado mínimo de conclusão e a referência à configuração em armazenamento local ao usuário, independente do banco, para que o wizard web possa iniciar antes de uma conexão válida. Alternativa: gravar o marcador apenas no próprio banco, que não resolve a primeira conexão nem banco indisponível.
2. **Uma implementação de regras:** ambas as interfaces chamam a mesma lógica de seleção e validação de banco e reutilizam o fluxo existente de perfis e adapters. As interfaces são apresentações diferentes, não fontes independentes de verdade.
3. **Confirmação e preservação:** inspecionar a configuração vigente, apresentar alterações e confirmar antes de gravar; configurações existentes não são substituídas nem dados copiados sem ação explícita. Instalações anteriores não são automaticamente consideradas vazias apenas por não terem marcador.
4. **Segredos:** aceitar entrada protegida, nunca imprimir ou devolver segredos em respostas posteriores, e guardar credenciais somente em local privado ao usuário ou referenciá-las por variável de ambiente; informar destino e permissões antes de confirmar. Não inserir segredos em arquivos de projeto versionáveis. Reutilizar segredos existentes sem devolvê-los à interface.
5. **Primeiro acesso e automação:** iniciar o wizard na primeira execução interativa aplicável; em ambiente não interativo, manter os comandos existentes sem bloqueio e oferecer comando explícito de configuração. Configuração explícita de ambiente ou CLI continua tendo prioridade.
6. **Bootstrap web seguro:** restringir a superfície de configuração local ao mesmo nível de confiança da aplicação, exigir proteção contra requisições de terceiros e não expor credenciais; ao trocar de banco, exigir reinício ou reconexão controlada e comunicar o resultado.
7. **Neon e Supabase:** usar configuração PostgreSQL existente; mostrar como não verificados os modos ainda não testados pela Change `neon-supabase-postgres`, sem afirmar suporte a todos os poolers.

## Risks / Trade-offs

- [A web depende de um servidor que hoje abre o banco antes de servir] → disponibilizar bootstrap limitado sem exigir banco ativo; testar primeira execução e banco indisponível.
- [Interrupção durante gravações em múltiplos arquivos] → validar antes de aplicar, preservar os originais, reportar falhas e só marcar concluído após confirmação de todas as etapas.
- [Credenciais em configuração de host ou backups] → não replicar segredos em arquivos de projeto nem em logs; revisar os destinos existentes de instalação e suas permissões.
- [Um modelo não existe ou um harness não o suporta] → validar capacidades conhecidas, indicar limitações e permitir correção antes de aplicar; não alegar validação remota quando ela não ocorreu.
- [Conflito de configuração ou concorrência entre CLI e web] → detectar alteração desde a prévia e exigir atualização, sem sobrescrever o trabalho concorrente.

## Migration Plan

Identificar configurações existentes e oferecer revisão sem reescrevê-las. A adoção só ocorre após confirmação; nenhum dado é movido. Em falha, preservar configuração anterior e deixar o wizard pendente. Uma configuração explícita posterior pode ser revertida usando os backups existentes, sem apagar o banco de dados.
