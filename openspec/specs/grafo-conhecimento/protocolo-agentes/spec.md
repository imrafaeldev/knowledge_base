# grafo-conhecimento/protocolo-agentes Specification

## Purpose
Torna o grafo de conhecimento parte obrigatória do fluxo de trabalho de todos os agentes do workspace (Claude Code, OpenCode e Codex). A ideia é que cada sessão comece consultando o que já se sabe e termine registrando o que aprendeu.

## Requirements

### Requirement: AGENTS.md canônico na raiz
O workspace MUST ter um `AGENTS.md` na raiz com o protocolo do grafo. O protocolo cobre: quando consultar, como consultar (com exemplos de comando), quando e como revalidar, o que registrar, o que nunca registrar, e os critérios de qualidade de nós e arestas. O documento MUST ser escrito em pt-BR, com os comandos prontos para copiar.

#### Scenario: Agente novo no workspace
- **WHEN** um agente Codex ou OpenCode inicia uma sessão em `/home/rafael/enginex`
- **THEN** o `AGENTS.md` carregado automaticamente contém o protocolo completo do grafo

### Requirement: Compatibilidade com Claude Code
O workspace MUST ter um `CLAUDE.md` na raiz que importa o `AGENTS.md` (via `@AGENTS.md`), sem duplicar seu conteúdo. Assim, existe uma única fonte de verdade para as três ferramentas.

#### Scenario: Claude Code carrega o protocolo
- **WHEN** uma sessão do Claude Code inicia no workspace
- **THEN** o protocolo do `AGENTS.md` está no contexto por meio da importação no `CLAUDE.md`

### Requirement: Consulta obrigatória antes de explorar
O protocolo MUST instruir o agente a buscar no grafo os termos da tarefa e a navegar pela vizinhança dos nós relevantes antes de abrir arquivos, rodar buscas amplas ou ler documentação. Também MUST instruir o agente a usar os nós encontrados como ponto de partida, indo direto às fontes citadas.

#### Scenario: Tarefa sobre saque
- **WHEN** o agente recebe uma tarefa sobre regras de saque
- **THEN** o primeiro passo descrito pelo protocolo é a busca `saque` no grafo, seguida da vizinhança dos resultados, antes de qualquer `grep` nos repos

### Requirement: Revalidação oportunista
O protocolo MUST instruir o agente a revalidar todo item `vencido` ou `suspeito` em que ele se apoiar durante a tarefa, conferindo as fontes e registrando o resultado (`inalterado`, `alterado` ou `invalido`) com uma nota curta. Ao começar a trabalhar em um repo, o agente MUST consultar a fila de pendências desse repo e revalidar até 3 itens quando o custo for baixo.

#### Scenario: Agente usa nó vencido
- **WHEN** uma busca retorna um nó com `vencido: true`, e o agente usa essa informação
- **THEN** o protocolo exige conferir a fonte e registrar a revalidação antes de concluir a tarefa

### Requirement: Alimentação obrigatória ao final
O protocolo MUST instruir o agente a registrar, antes de encerrar a tarefa, todo conhecimento não trivial obtido. Isso inclui regras de negócio, fluxos entre serviços, contratos (endpoints, eventos, tabelas), decisões técnicas, armadilhas encontradas e o resultado de pesquisas relevantes. Todo nó novo MUST ser ligado por ao menos uma aresta descrita a um nó existente, para evitar ilhas.

#### Scenario: Descoberta de regra de negócio
- **WHEN** o agente descobre, no código do `enginex-bonus`, que o rollover é calculado só sobre apostas liquidadas
- **THEN** o protocolo exige criar um nó `regra-negocio` com fonte de código e uma aresta `aplica-regra` do serviço ou módulo para a regra, com descrição

#### Scenario: Pesquisa externa relevante
- **WHEN** o agente pesquisa a documentação de uma biblioteca e chega a uma conclusão aplicável ao projeto
- **THEN** o protocolo exige criar um nó `pesquisa` com fonte `pesquisa` (URL e data) ligado ao nó de código ou conceito afetado

### Requirement: Critérios de qualidade e exclusões
O protocolo MUST definir que nós são fatos verificáveis e atômicos, com resumo autossuficiente, e que arestas descrevem *por que* e *como* os nós se relacionam, não apenas *que* se relacionam. O protocolo MUST proibir registrar segredos, dados pessoais, conteúdo de `.env`, especulação sem fonte e informação trivial deduzível do nome do arquivo. A proibição de segredos é reforçada pela validação da CLI.

#### Scenario: Agente tenta registrar suposição
- **WHEN** o agente tem uma hipótese ainda não confirmada no código
- **THEN** o protocolo orienta não registrar, ou registrar como `pesquisa` explicitamente marcada como hipótese com a tag `hipotese`

### Requirement: Integração com o OpenSpec
O protocolo MUST orientar que, ao arquivar uma change do OpenSpec, as decisões e as regras de negócio dela sejam registradas no grafo como nós `decisao` ou `regra-negocio`, com fonte `doc` apontando para os artefatos da change.

#### Scenario: Change arquivada
- **WHEN** uma change que define uma regra de negócio é arquivada
- **THEN** o grafo passa a conter um nó dessa regra, com fonte no `proposal.md` ou `design.md` arquivado
