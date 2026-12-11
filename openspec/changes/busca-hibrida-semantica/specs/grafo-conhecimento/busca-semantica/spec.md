## Purpose

Permitir que agentes encontrem conhecimento do kg por significado, quando os termos da pergunta não coincidem com os do registro, sem mudar a busca léxica nem exigir dependências ou rede.

## ADDED Requirements

### Requirement: Modos de busca
A busca dos agentes SHALL aceitar `modo`: `lexico` (padrão; comportamento atual, resultados idênticos), `hibrido` (combina o ranking léxico com o semântico por fusão de ranks recíprocos com constante 60) e `auto` (usa `lexico` e só aplica a camada semântica quando o resultado léxico é parcial ou tem termos ausentes). Cada resultado MUST trazer `motivo` (`lexico`, `semantico` ou `ambos`); resultados com motivo semântico MUST trazer `similaridade` e, se vieram de associações, os `termosAssociados`. Filtros (natureza, tipo, domínio, status, tarefa) MUST valer igualmente para os resultados semânticos.

#### Scenario: Pergunta em linguagem natural
- **WHEN** o agente busca, em modo `auto`, "como o saque é desfeito quando o pagamento falha" e a busca léxica é parcial
- **THEN** o nó "Estorno de retirada após recusa do PSP" aparece entre os resultados com `motivo: semantico` e a similaridade

#### Scenario: Modo padrão inalterado
- **WHEN** o agente busca sem informar `modo`
- **THEN** os resultados, a ordem e as pontuações são iguais aos da busca léxica atual

### Requirement: Associações do corpus
O sistema SHALL calcular, sem dependências externas, associações entre radicais de termos a partir da coocorrência nos documentos do corpus (nós com apelidos e arestas, e seções de canvas), por informação mútua pontual normalizada, mantendo para cada termo até 8 associados com valor ≥ 0.3. Na camada semântica embutida, cada termo da consulta MUST ser expandido pelos associados, com peso proporcional à associação. As associações MUST ser recalculadas quando o corpus muda e MUST ser determinísticas.

#### Scenario: Expansão por coocorrência
- **WHEN** "estorno" e "reversal" aparecem juntos em vários nós e o agente busca "reversal de saque" em modo `hibrido`
- **THEN** a consulta é expandida com "estorno", e o resultado indica `termosAssociados` com "estorno"

### Requirement: Provedor de embeddings opcional
Quando `KG_EMBEDDINGS_CMD` (comando que recebe textos em JSON pelo stdin e devolve vetores) ou `KG_EMBEDDINGS_URL` (endpoint compatível com `/v1/embeddings`, com `KG_EMBEDDINGS_MODELO`) estiver definido, a camada semântica SHALL usar a similaridade de cosseno entre o vetor da consulta e os vetores dos documentos, além das associações. Os vetores dos documentos MUST ficar em cache local fora do versionamento, indexados pelo hash do texto e pelo modelo, e só os documentos novos ou alterados MUST ser enviados ao provedor. Um endpoint cujo host não seja `localhost`/`127.0.0.1` MUST ser recusado, a menos que `KG_EMBEDDINGS_REMOTO=1`. Falha ou tempo esgotado do provedor (5 s) MUST fazer a busca seguir só com as associações, com o aviso `provedorIndisponivel`.

#### Scenario: Provedor local
- **WHEN** `KG_EMBEDDINGS_URL=http://127.0.0.1:11434/v1/embeddings` está definido e o agente busca em modo `hibrido`
- **THEN** a busca usa os vetores do cache, pede ao provedor só os documentos novos e combina a similaridade com o ranking léxico

#### Scenario: Endpoint remoto sem consentimento
- **WHEN** `KG_EMBEDDINGS_URL` aponta para um host externo e `KG_EMBEDDINGS_REMOTO` não está definido
- **THEN** o provedor não é chamado, nada é enviado, e a resposta traz um aviso explicando a variável necessária

#### Scenario: Provedor fora do ar
- **WHEN** o provedor não responde em 5 segundos
- **THEN** a busca devolve resultados léxicos e por associações, com o aviso `provedorIndisponivel`
