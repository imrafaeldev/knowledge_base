## Context

O kg é Python stdlib: `kglib/armazenamento.py` (trava + escrita atômica), `fontes.py` (hash por arquivo/bloco, relocalização), `segredos.py`, `modelo.py` (validação por exceção `ErroKG`, primeira falha) e `kg.py` (argparse, `--json`). O OpenCanvas resolve o mesmo problema com TypeScript + Zod, `~/.config/opencanvas` e um runtime Node. Aqui, nada disso entra: reescrevemos o contrato com as convenções do kg (pt-BR, dados versionados no repo, CLI como interface principal).

## Goals / Non-Goals

**Goals:**
- Validador declarativo em Python puro, com erros `codigo/caminho/dica` estáveis.
- Reusar fontes, hash, segredos, trava e serialização do kg, sem duplicar regras.
- Registro extensível de tipos de bloco e de campos de topo, para as changes seguintes (padrões visuais, roteiro, documentação profunda) plugarem validadores sem tocar no núcleo.

**Non-Goals:**
- Renderização (change `add-canvas-viewer`).
- Snapshots das revisões antigas: o histórico guarda só metadados; o git é o histórico de conteúdo.
- Migrações entre versões da DSL além de `versao: 1`.

## Decisions

1. **Campos em pt-BR.** O agente escreve `titulo`, `blocos`, `secoes`, como no `graph.json`. Alternativa: manter os nomes do OpenCanvas (`title`, `blocks`). Rejeitada porque misturaria dois idiomas no mesmo repositório e no mesmo protocolo de agentes.

2. **Mini-esquema declarativo próprio** (`canvas_dsl.py`): cada tipo de bloco é um dicionário `campo → regra` (`texto(max)`, `inteiro(min,max)`, `enum(...)`, `lista(regra, min, max)`, `objeto({...})`, `blocos`). Um único percurso valida, recusa campos extras e monta o caminho. Alternativa: JSON Schema + biblioteca. Rejeitada por introduzir dependência e mensagens genéricas.

3. **Registro de extensões.** `TIPOS_BLOCO` e `CAMPOS_TOPO` são dicionários públicos; `validar_extra` recebe funções de checagem semântica (referências, ciclos). As changes seguintes registram `visual`, `diagrama`, `roteiro`, `apresentacao`, `semantica` e `documentacao`.

4. **Erros.** `ErroDSL(ErroKG)` com `codigo`, `caminho`, `dica`. A CLI imprime `erro: <mensagem> [caminho] — dica` em texto e, com `--json`, um objeto JSON no stderr, mantendo `ErroKG` com o comportamento atual para os outros comandos. Os erros de armazenamento usam a mesma classe com códigos `CANVAS_*`.

5. **Armazenamento separado do grafo.** Um arquivo por canvas, em `data/<projeto>/canvas/`, com a trava própria `.canvas.lock`. A leitura do grafo (para validar `nos` e impressões) acontece dentro da trava do canvas, sem pegar a trava do grafo: a leitura é de um arquivo gravado atomicamente. Alternativa: canvases dentro do `graph.json`. Rejeitada porque infla o diff do grafo e mistura ciclos de vida diferentes.

6. **Impressão de nó** = `sha256` do JSON canônico de `{titulo, resumo, detalhes}`. Mudanças de domínio, tags ou ciclo não desatualizam um canvas.

7. **Estado do canvas** (`atual|desatualizado`) e `divergencias` são campos do sistema, gravados por `verificar` e zerados quando um patch reenvia `nos`/`fontes` (ou via `kg canvas atualizar --revisar`, que só recalcula).

8. **`kg mostrar` ganha só um rodapé** quando houver canvases citando o nó, preservando a saída em projetos sem canvas.

## Risks / Trade-offs

- [Validador próprio pode divergir do leitor JS] → o leitor é tolerante e os fixtures de teste são compartilhados entre os testes Python e os de navegador.
- [Arquivo por canvas cresce o repo] → o limite de 512 KB por documento e o histórico só de metadados contêm o tamanho.
- [Leitura do grafo sem a trava do grafo] → aceitável: o grafo é gravado com `os.replace`, então a leitura vê sempre uma versão completa.

## Migration Plan

Aditivo: projetos sem `canvas/` continuam idênticos. Rollback = remover o diretório `canvas/` e os módulos novos.
