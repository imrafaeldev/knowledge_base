## Why

O enginex já tem 29 canvases e 237 nós, mas quem chega não sabe por onde começar: a galeria lista canvases por data, a busca exige saber o que procurar, e nada diz "para entender carteira, leia isto, depois isto". O conhecimento existe, mas falta a ordem de leitura. Quem conhece o assunto e pode montar essa ordem são os agentes que escreveram os canvases, e eles só têm meios de criar documentos isolados.

## What Changes

- **Trilha** é um canvas com o campo `trilha`: uma sequência de 2 a 30 passos, cada um apontando para um canvas (opcionalmente uma seção) ou um nó do grafo, com o motivo de ler aquele passo e o tempo estimado. A trilha tem introdução (blocos normais) e público (`iniciante`, `intermediario`, `avancado`).
- Agentes criam e atualizam trilhas com as mesmas ferramentas de canvas (`canvas_criar`/`canvas_atualizar`), com validação das referências, revisão otimista e detecção de desatualização: a trilha fica desatualizada quando um passo aponta para canvas removido, seção inexistente ou nó obsoleto.
- **No visualizador (só leitura):** seção "Trilhas" na barra lateral e na página de projetos, com título, domínio, público, número de passos e tempo total; ao abrir uma trilha, um condutor fixo mostra o passo atual, o motivo, "anterior/próximo" e o progresso, abrindo cada passo no espaço de trabalho (canvas encaixado ou nó focado).
- O progresso de cada pessoa fica no navegador, como o checklist local, e "continuar de onde parou" retoma o passo.
- A skill orienta os agentes a manter uma trilha por domínio e a acrescentar a ela os canvases novos que forem centrais.

## Capabilities

### New Capabilities

- `conhecimento-canvas/trilhas`: sequências de leitura escritas por agentes sobre canvases e nós, com condutor e progresso no visualizador.

### Modified Capabilities

(nenhuma)

## Impact

- `scripts/kglib/canvas_dsl.py` (campo de topo `trilha` e validação de referências), `scripts/kglib/canvas.py` (`verificar`, `resumo`: tipo trilha), índice de canvases servido ao visualizador.
- Visualizador: novo `knowledge/viewer/trilhas.js` (lista e condutor), integração em `painel.js`, `espaco.js`, `estado.js` (`#t=<id>&passo=<n>`), página `/projetos/`.
- `skills/kg/canvas.md` e `skills/kg/SKILL.md`: contrato e uso das trilhas.
- Testes: `tests/test_kg_canvas.py`, novo `tests/viewer/test_trilhas.mjs`.
