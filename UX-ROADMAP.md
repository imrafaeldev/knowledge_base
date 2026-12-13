# Roadmap de evolução da experiência — Knowledge Base

Sequência recomendada, não calendário nem autorização. O [backlog](ACTIONABLES.md) define aceites, dependências e esforço. A [arquitetura proposta](INFORMATION-ARCHITECTURE.md#sitemap-proposto) é o alvo; as rotas atuais são a camada de compatibilidade.

## 1. Corrigir destinos e estados enganosos

**Entregas independentes:** **NAV-03** (destino do Diário), **SEA-01** (atribuição de resultados e falha), **SEA-02** (histórico da Busca), **SEA-03** (escopo e duplicação), **PRO-01/S** (entrada para criar/importar), **IA-01** (atalhos do Início). **EDT-02** pode seguir em paralelo, mantendo confirmações já existentes.

**Saída:** teste atravessa evento → entidade → Voltar; 503 nunca atribui dados antigos a outro termo/projeto; duas consultas confirmadas formam histórico útil; instalação vazia oferece próximo passo. Conferir captions e testes com fixtures, sem migração nem alteração de identidade.

## 2. Estabelecer o contrato de navegação e mover os destinos por grupo

**Fundação em paralelo:** **NAV-04**, **UI-01** e **GRA-01**. Depois, **NAV-01**, **NAV-02**, **IA-03** e **NAV-05**. **NAV-06** e **CAN-01** usam o contrato comum, sem esperar todos os fluxos de escrita. **IA-02** conecta a fila e o Diário depois que seus destinos estão corretos.

**Saída:** mesma entidade em destinos antigos e novos; mobile mantém cinco posições estáveis; nenhum item crítico precisa de hover; notebook ganha espaço para investigar; usuário distingue instalação, projeto e registro. Antes de reduzir entradas antigas, executar casos de `#sel=`, `#c=`, `#t=`, IDs codificados, compare e volta de folhas.

## 3. Fazer do Grafo uma ferramenta de investigação e fechar o ciclo de confiança

**Ordem:** **GRA-02** antes de **GRA-03**, **GRA-04** e **GRA-05**; **GOV-01** após linguagem comum e contrato de mutação. **GOV-03** corrige ambiguidade do Roadmap em paralelo. Não inventar entidades de grupo nem igualar prontidão de dependências a autorização.

**Saída:** encontrar nó → explicar dependência direta/transitiva → abrir relação/fonte → voltar ao recorte; obter a mesma informação por mapa ou lista; distinguir vencido, suspeito e sem revisão; revalidar com precondição e recuperar fila, ou ter handoff CLI claro enquanto ação web não existir.

## 4. Aproximar autoria e governança das entidades

**Entregas:** **EDT-01**, **EDT-04** e **SET-01** independentes; **EDT-03**, **EDT-05** e **GOV-02** reutilizam contrato contextual, confirmações e fila. Só promover a opção Formulário de **PRO-01/L** quando requisitos de autorização, raiz e persistência do projeto forem aprovados.

**Saída:** criar nó, relação, Canvas e tarefa enfileira sem duplicar e indica quando chega ao servidor. Alterar/inativar/fechar/cancelar explica efeito. Change sempre identifica revisão e o que falta para avançar; Specs só mudam pelo fluxo de consolidação. O setup preserva dados de instalações existentes e permite reabrir com segurança.

## 5. Consolidar qualidade e validar as opções de evolução

**Entregas:** **UI-02**, **UI-03**, **PERF-01** e **GRA-06**. Medir cedo e repetir nas fases que alteram casca/Grafo; a ordem aqui indica decisão de adoção de cada proposta, não proibição de coletar baseline antes.

**Saída:** validar variantes de estado nos temas/dispositivos, documentar acessibilidade e custo do primeiro carregamento. Salvar vistas nomeadas apenas após validar recorrência; não trocar consistência de cache offline por redução de tamanho do bundle sem evidência.

## Como acompanhar sem métricas inventadas

| Pergunta | Medição proposta | Comparação verificável |
| --- | --- | --- |
| Quem chega ao projeto encontra uma próxima ação? | Proporção que encontra Buscar, cria/importa projeto ou inicia trilha; tempo e erro de destino | Mesma tarefa em instalação vazia e projeto desconhecido, antes/depois, separado por viewport |
| A busca preserva contexto? | Abertura correta, taxa de Back que restaura termo/facetas, respostas atribuídas ao termo errado | Fixture controlada com resultado, timeout/503, nenhum resultado e dois projetos; meta funcional de zero falsa atribuição |
| O grafo ajuda a compreender? | Tarefas completadas com direção correta, retorno ao recorte, abertura de fonte; cliques e tempo; palco em CSS px | Cadeia conhecida e amostra densa acordada; comparar mapa/lista e desktop/mobile, reportar discrepâncias |
| Escrita e revisão são previsíveis? | Ações repetidas, compreensão de confirmado/local, conflitos recuperados e decisões erradas de estado | Fluxo offline/reconexão, duas abas e revisão concorrente; nenhum avanço de estado sem precondição |
| O uso ficou equivalente? | Cobertura teclado/leitor de tela, foco, contraste e reflow | Matriz com Chromium Firefox Safari, móvel físico, zoom, temas, movimento reduzido; registrar limitações separadas de falhas |

## Governança de execução

- Defeitos localizados podem virar Changes pequenas por épico; navegação e nova capacidade de escrita devem ter contratos separados. Uma Change de UI não é autorização para alterar regras de acesso, revisão, aplicação de perfis ou consolidação.
- Antes de `kg:propose`, confirmar baseline, autoridade, Changes ativas e escopo. Propor deltas e cenários de aceite por ID do backlog. Aprovação é explícita para uma revisão; execução e registro de evidência vêm depois; arquivar só conforme o KG. Os documentos e canvases desta auditoria são material de investigação, não Specs vigentes.
- Use tarefas de execução para separar UX, contrato de rota, integração e verificação quando houver dependência real. O dossiê da auditoria liga evidência e canvases; não cria dívida em tarefas de implementação já abertas.
