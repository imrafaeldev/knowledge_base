# Knowledge Base

Grafo de conhecimento para agentes, com CLI e servidor MCP em Rust e interface
web em React.

## Executar localmente

Com Rust 1.88+ e Node.js 22+, execute a partir da raiz do repositório:

```sh
npm --prefix apps/web ci
npm --prefix apps/web run build
cargo run --locked -p kg-cli -- --database-url sqlite:knowledge-base.db \
  project create knowledge-base --root .
cargo run --locked -p kg-cli -- --database-url sqlite:knowledge-base.db serve
```

Abra <http://127.0.0.1:7420>. O banco SQLite é criado localmente. Use `kg mcp`
para servir pelo protocolo MCP via stdio e `kg --help` para ver os comandos.

## Contexto para agentes

Use `kg context "assunto" --file caminho --budget 1000` ou `kg_context`.
O [guia de contexto](docs/contexto-kg.md) detalha quarentena, grupos,
deltas por `etag`, conflitos, ranking adaptativo e benchmarks. A descoberta Git
usa `KG_AUTO_ROOTS`. Consultas conjuntas exigem pares explícitos em `KG_CONTEXT_LINKS`.

## Configuração inicial

No primeiro uso sem banco configurado, `kg serve` mostra o assistente
automaticamente na interface web, mesmo se o SQLite padrão já existir e
estiver vazio. Um banco com projetos ou uma URL explícita permite entrar
direto na aplicação. Ao concluir o assistente, a aplicação abre usando o
banco escolhido. Faça a configuração inicial na máquina que executa o KG.
Depois de concluída, a aplicação pode ser acessada pela rede.

Após `kg install` em um terminal interativo, o assistente também pode ser
executado na CLI. Para reabri-lo, execute `kg wizard`; para abrir diretamente
o painel local, execute `kg wizard --web`. Comandos não interativos não
solicitam respostas.

O assistente testa a conexão antes de salvar. Para um arquivo SQLite novo,
verifica a possibilidade de escrita no diretório ancestral; o arquivo e as
migrações são criados quando o banco for aberto. Em caso de banco remoto na
CLI, forneça a URL em `KG_SETUP_DATABASE_URL` e o token Turso, quando
necessário, em `KG_SETUP_DATABASE_TOKEN`; não inclua credenciais no comando.
Na interface web, o exemplo muda conforme o banco selecionado e a URL fica
visível durante a edição. O token Turso é digitado em um campo com máscara.

O endereço e o token escolhidos são armazenados em `setup.json` no diretório
privado de configuração do usuário (`KG_CONFIG_DIR`, ou `XDG_CONFIG_HOME/kg`,
ou `~/.config/kg`), com permissão 0600. O assistente recusa salvá-los dentro
de um repositório Git. `--database-url` e `KG_DATABASE_URL` continuam tendo
prioridade sobre essa configuração. A troca de banco **não migra dados**.

Os perfis escolhidos precisam ter os cinco papéis preenchidos e ser aplicados
aos arquivos de agentes de cada harness. O assistente mostra a prévia antes
de aplicar e não substitui arquivos de terceiros sem autorização. Se algum
perfil ficar pendente, reabra `kg wizard --web`, complete-o e aplique-o no
painel; em seguida, selecione **Verificar perfis e concluir**. Enquanto houver
perfis pendentes, o novo banco ainda não se torna a configuração ativa.
A configuração de modelos não garante acesso a um modelo ou provedor.
Neon e Supabase ainda não foram validados neste projeto com
bancos reais; use apenas endpoints verificados no seu ambiente.

## PostgreSQL gerenciado: Neon e Supabase

Configure a URL PostgreSQL em `KG_DATABASE_URL` ou no assistente do KG. Use
um banco dedicado ao KG e mantenha as credenciais fora do repositório e da
linha de comando.

- **Neon.** Copie a URL em **Connect** e mantenha `channel_binding=require`.
  Use `sslmode=verify-full` para verificar o certificado e o nome do servidor.
  A conexão com channel binding usa o cliente PostgreSQL com OpenSSL. Para
  compilar no Linux, instale os arquivos de desenvolvimento do OpenSSL.
  [Conexão segura no Neon](https://neon.com/docs/connect/connect-securely)
- **Supabase.** Em **Connect**, copie a URL direta ou, em redes somente IPv4,
  a URL do pooler em modo de sessão. Use `sslmode=verify-full` e
  `sslrootcert=/caminho/para/certificado.cer` com o certificado do painel.
  [Conexão PostgreSQL no Supabase](https://supabase.com/docs/guides/database/connecting-to-postgres)

```sh
export KG_DATABASE_URL='<url-postgresql-segura-do-provedor>'
cargo run --locked -p kg-cli -- migrate
cargo run --locked -p kg-cli -- serve
```

A inicialização aplica migrações e altera o banco informado; faça backup antes
de usar um banco existente. Uma URL apontando para outro banco não transfere
dados automaticamente. O comando `migrate` oculta a URL em sua saída.

**Estado da validação.** Migração, persistência e rollback foram exercitados
em PostgreSQL local com `sslmode=verify-full`. A validação com os endpoints hospedados do Neon e do
Supabase está pendente. O pooler compartilhado do Supabase em modo de
transação não aceita as instruções preparadas que o KG usa.
[Limitações do modo de transação](https://supabase.com/docs/guides/database/connecting-to-postgres#transaction-mode-limitations)

### Testes opt-in em bancos dedicados

Configure `KG_TEST_NEON_DATABASE_URL` ou `KG_TEST_SUPABASE_DATABASE_URL` no
ambiente, sem compartilhar seus valores, e execute respectivamente. Para o
Turso, configure também `KG_TEST_TURSO_DATABASE_URL` e
`KG_TEST_TURSO_DATABASE_TOKEN`:

```sh
cargo test -p kg-store postgres_backend::tests::neon -- --ignored
cargo test -p kg-store postgres_backend::tests::supabase -- --ignored
cargo test -p kg-store connection_tests::turso_dedicated_database -- --ignored
```

Os testes aplicam migrações, criam e removem um projeto de teste e verificam
persistência e rollback. Uma falha pode deixar dados de teste para trás. Use
somente bancos descartáveis dedicados, nunca produção. A suíte padrão não
executa esses testes nem exige credenciais dos provedores.

## Diagnóstico de carregamento

O seletor usa `GET /api/projects?light=true` para mostrar os projetos sem esperar
os indicadores; `GET /api/projects` mantém a resposta completa. Para investigar
latência no PostgreSQL, inicie o servidor com `KG_LOG=kg_store=debug,kg_server=debug`.
Os logs de leitura mostram tempo de espera pelo pool (`pool_ms`), consulta e
recebimento (`sql_ms`), decodificação (`decode_ms`) e quantidade de linhas. O
tempo de construção da resposta HTTP (`response_ms`) inclui o trabalho da rota
e a serialização, mas não o envio ao navegador. `json_encode_us` mede a
codificação final JSON separadamente por requisição; não inclui a construção
anterior dos valores JSON nem o envio pela rede. Na rota do grafo,
`graph_value_us` mede também a conversão do grafo em valor JSON.
Os logs não incluem os parâmetros das consultas.

## Cache de leitura e uso offline

Para usar o editor, abra um projeto no PWA e selecione **Editar → Baixar para
editar offline**. A tela de projetos também oferece **Disponibilizar offline**.
O primeiro download precisa de conexão. Instale ou abra o PWA em HTTPS ou
localhost para permitir o service worker. Use a mesma origem ao voltar.

- Use **Nova edição** ou abra o inspetor de um nó ou relação. O formulário
  guarda o rascunho no dispositivo e permite desfazer ou refazer durante a sessão.
  Campos estruturados, como fontes, blocos e contratos, usam JSON.
- **Salvar localmente** grava a operação no IndexedDB. A lista mostra pendências,
  conflitos e erros que precisam de correção. **Exportar pendências** salva
  um arquivo JSON com o rascunho e a fila. O arquivo pode conter dados privados.
- É possível editar nós, relações, tags, aliases, fontes, domínios, canvases,
  tarefas, medições e Changes e cadastrar métricas. Invalidar um nó ou relação
  preserva o histórico. Fechar uma tarefa e cancelar uma Change também seguem
  as regras do motor.
- Specs são alteradas pelos deltas do contrato. Em **Fluxo de Change**,
  confira a revisão antes de registrar uma decisão humana. Ações de fluxo
  usam a revisão, o hash e o estado vistos pelo usuário. A aprovação exige
  identificação e confirmação expressa. A consolidação depende da verificação.
- Reabra o projeto com rede para concluir envios. A aba recebe avisos por SSE,
  consulta o servidor a cada 30 segundos e tenta novamente após falhas.
  Operações independentes seguem em lotes. As dependentes aguardam confirmação.
  Se dois clientes alterarem o mesmo campo com valores diferentes, escolha
  a versão desejada. As outras alterações são mescladas automaticamente.
  Uma remoção concorrente ou colisão de ID exige revisar o registro.
- **Sair** desativa a reabertura offline e remove as cópias sem trabalho
  pendente. Cópias com fila ou rascunho continuam no dispositivo para a mesma
  conta. A proteção depende do perfil do navegador. Limpar dados do site
  ou perder o dispositivo pode destruir alterações ainda sem confirmação.

O armazenamento local mantém a versão confirmada separada das edições.
A busca textual roda em um Web Worker e pode ordenar os resultados de modo
diferente do servidor. A cópia inclui os canvases atuais e até 10 mil entradas
iniciais do diário. Relatórios derivados, como os totais da página inicial,
podem refletir o último download. Use **Atualizar cópia offline** para renová-los.
O PWA não baixa todos os arquivos-fonte nem o histórico completo de revisões.

### Servidor

A migração 3 cria uma identidade por banco e a geração de leitura. A migração 4
cria eventos ordenados por projeto, recibos de operações e posições dos
dispositivos em SQLite e PostgreSQL. Os gatilhos registram escritas do motor,
incluindo CLI e MCP. Os endpoints ficam em `/api/projects/{projeto}/sync/`
e incluem `status`, `pull`, `events`, `push` e `ack`. Escritas exigem origem
correspondente ao host, o cabeçalho `X-KG-Sync: 1` e a sessão configurada.
O servidor mantém eventos por 30 dias e recibos por 90 dias, com limpeza no
ack. Um cursor expirado exige nova cópia e preserva a fila. O reenvio usa
o mesmo ID e conteúdo para recuperar o recibo de um envio interrompido.

O cache HTTP mantém até 32 MiB de JSON em memória. Para PostgreSQL e Turso,
o segundo nível usa SQLite em `$XDG_CACHE_HOME/kg/http/responses.sqlite`
ou `~/.cache/kg/http/responses.sqlite`. O limite de conteúdo é 128 MiB
e 1.024 entradas. Use `KG_READ_CACHE_PATH` para escolher outro arquivo privado
ou uma string vazia para desativar o disco. Consultas de busca ficam em memória.
`KG_SEARCH_CACHE_MIB` controla o orçamento estimado dos índices de busca
(512 MiB por padrão). O cabeçalho `X-KG-Read-Cache` informa `miss`, `memory`
ou `sqlite`. Respostas têm ETag e aceitam If-None-Match.

O servidor reutiliza a verificação da revisão remota por até 750 ms.
Um push ou pull do PWA invalida essa verificação. Início, Changes e busca
também usam janelas de um minuto. A primeira busca constrói o índice do
projeto e pode ser significativamente mais lenta que as seguintes.

### Validação

Execute na raiz, com o Chromium do Playwright instalado.

```sh
cargo test --workspace
cargo build -p kg-cli
npm --prefix apps/web run build
apps/web/node_modules/.bin/vitest run --root apps/web
node apps/web/tests/offline.mjs
```

O teste no navegador cria um SQLite temporário, usa uma porta local livre
e valida recarga offline, edição concorrente, resolução por campo,
dependências e perda de resposta após a gravação. Veja as
[medições de desempenho](apps/web/tests/performance.md).
