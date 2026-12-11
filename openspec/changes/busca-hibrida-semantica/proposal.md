## Why

A busca unificada (BM25 com radicais, prefixo, tolerância a erro de digitação, apelidos e sinônimos) resolve bem quem sabe o nome das coisas, mas falha em perguntas em linguagem natural, que são como os agentes descrevem as tarefas: "como o saque é desfeito quando o pagamento falha?" não casa com um nó chamado "Estorno de retirada após recusa do PSP". Nesses casos a busca devolve `parcial` com `termosAusentes`, e o agente desiste do kg e vai varrer o código. Falta uma camada que case **significado**, sem abrir mão da busca atual nem das restrições do projeto (sem dependências, offline por padrão).

## What Changes

- **Busca híbrida** para agentes (CLI e MCP): `kg_buscar` aceita `modo` (`lexico`, padrão atual; `hibrido`; `auto`). Em `hibrido`, os resultados combinam o ranking BM25 com a similaridade semântica por **fusão de ranks recíprocos**. Em `auto`, a camada semântica só entra quando a busca léxica é parcial ou tem termos ausentes.
- **Duas fontes de semântica:**
  - **Embutida, sem dependências:** associações de termos aprendidas do próprio corpus (coocorrência em nós, apelidos, arestas e seções de canvas), que expandem a consulta com termos relacionados. Sempre disponível.
  - **Provedor de embeddings opcional**, configurado pelo ambiente: um comando local (`KG_EMBEDDINGS_CMD`) ou um endpoint compatível com `/v1/embeddings` (`KG_EMBEDDINGS_URL`, ex.: um servidor local de modelos). Os vetores ficam em cache local fora do versionamento, invalidado pelo hash do conteúdo.
- Endpoints fora de `localhost` exigem `KG_EMBEDDINGS_REMOTO=1`, porque o conteúdo do kg seria enviado para fora da máquina.
- Cada resultado informa `motivo` (`lexico`, `semantico` ou `ambos`) e, quando semântico, a similaridade e os termos associados que levaram a ele.
- `kg doutor` mostra a camada semântica ativa, o provedor e o estado do cache. O visualizador continua com a busca léxica (a paridade Python × JS vale para o modo `lexico`).

## Capabilities

### New Capabilities

- `grafo-conhecimento/busca-semantica`: camada semântica opcional da busca dos agentes, com associações do corpus, provedor de embeddings plugável e fusão com o ranking léxico.

### Modified Capabilities

(nenhuma)

## Impact

- Novos `scripts/kglib/semantica.py` (associações, cliente do provedor, cache, fusão) e alterações em `scripts/kglib/busca.py` (ponto de extensão do ranking), `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`, `scripts/kglib/instalacao.py` (`doutor`).
- Cache em `data/<projeto>/.semantica/` (ignorado no `.gitignore`).
- Depende do motor da mudança `busca-unificada`.
- Testes: novo `tests/test_kg_semantica.py` (provedor simulado por um comando de teste), `tests/test_kg_busca.py` (modo `lexico` inalterado).
