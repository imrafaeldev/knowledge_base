## Why

Algumas perguntas não cabem num canvas: "como funciona a persistência deste sistema, do conceito aos edge cases?". O modo deep do OpenCanvas organiza essas respostas numa coleção (um índice e páginas em três níveis de profundidade) com etapas de trabalho registradas, alegações qualificadas por evidência e uma revisão auditável que fica desatualizada quando algo muda. No kg, a mesma estrutura ganha um ganho natural: as alegações podem citar nós do grafo e as fontes têm o hash calculado pelo próprio kg, não pelo agente.

## What Changes

- Campo de topo `documentacao` no canvas, com dois papéis: `indice` (o plano da coleção) e `pagina` (uma página da coleção, com nível N1, N2 ou N3).
- O índice registra o pedido (resumo, público, escopo, perguntas), as **7 etapas** (descoberta, pesquisa, modelagem, narrativa, visual, composição e revisão), as fontes examinadas (no formato de fontes do kg, com hash), **alegações** qualificadas (`observada`, `inferida`, `incerta`, `hipotetica`) com regras de evidência, conceitos com pré-requisitos, capítulos, páginas, ligações entre páginas (aprofundar, resumir, relacionado, pré-requisito), cobertura das perguntas e a revisão (4 verificações e achados).
- O índice nasce `rascunho`. Para virar `revisado`, as etapas precisam estar concluídas, as 4 verificações aprovadas (inclusive a inspeção no navegador), nenhum achado bloqueante aberto e todas as páginas existentes e apontando de volta para o índice, com ao menos uma página em cada nível. O kg registra as revisões das páginas no momento da revisão.
- Estado efetivo calculado: **rascunho**, **revisado** ou **revisão desatualizada** (página ou índice alterado depois da revisão, ou fonte divergente).
- `kg canvas deep <indice>` mostra o andamento: etapas, páginas por nível, cobertura, lacunas, achados e o que falta para revisar.
- No leitor: página de índice com capítulos, páginas por nível, cobertura e alegações; nas páginas, trilha (índice › capítulo › página), anterior/próxima, links de aprofundamento e de fundamentos e painel de evidências por seção.

## Capabilities

### New Capabilities
- `conhecimento-canvas/documentacao-profunda`: coleções índice + páginas N1/N2/N3, etapas, alegações, revisão e estado efetivo, na CLI e no leitor.

### Modified Capabilities
<!-- nenhuma -->

## Impact

- `scripts/kglib/canvas_deep.py` (validação, regras de revisão, estado efetivo, relatório) registrado no núcleo; subcomando `kg canvas deep`.
- `knowledge/viewer/leitor/deep.js` e estilos.
- Fixture `tests/fixtures/canvas/deep/`; testes Python e de navegador.
