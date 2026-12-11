## Why

Toda afirmação do kg tem fonte com repositório, caminho, linhas, commit e hash, mas no visualizador a fonte é só um texto (`enginex-wallet:internal/withdraw/service.go:42-60`). Quem consulta não consegue ver o trecho, abrir o arquivo nem saber se o código ainda é o mesmo do registro. Para decidir se pode confiar num fato, a pessoa precisa sair do kg, achar o repositório e conferir à mão, exatamente o trabalho que o kg deveria poupar.

## What Changes

- **Prévia do trecho:** no inspector do grafo e na lista de fontes do canvas, cada fonte local (`codigo`, `doc`) pode ser expandida para mostrar o trecho citado (as linhas registradas, com algumas de contexto), com realce de sintaxe leve e numeração de linhas.
- **Estado da fonte agora:** ao lado de cada fonte, um indicador calculado na hora: `confere` (hash igual), `movida` (o bloco está em outras linhas), `alterada`, `removida` ou `indisponível` (repositório ausente nesta máquina).
- **Abrir no editor:** link para abrir o arquivo na linha citada no editor local (VS Code, Cursor, JetBrains ou nenhum, por `KG_EDITOR`).
- **Link permanente remoto:** quando o repositório tem remoto GitHub ou GitLab, link para o arquivo no commit gravado, com as linhas.
- O servidor local ganha uma rota só leitura que serve **apenas trechos de fontes citadas** no grafo ou nos canvases, limitada em tamanho e com segredos mascarados.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `grafo-conhecimento/visualizador`: o painel de detalhes mostra prévia, estado atual e links de cada fonte, servidos por uma rota restrita.
- `conhecimento-canvas/leitor`: as fontes do canvas ganham a mesma prévia, estado e links.

## Impact

- `scripts/kglib/servidor.py`: rota `GET /fonte.json?item=<id>&indice=<n>` (raiz e por projeto). Novo `scripts/kglib/fonte_previa.py` (resolução, recorte, estado via `fontes.verificar`, máscara via `segredos`, links de editor e remoto).
- Visualizador: `knowledge/viewer/painel.js` e um componente compartilhado de fonte usado também em `knowledge/viewer/leitor/app.js`; CSS em `app.css`/`canvas.css`.
- Variável de ambiente nova `KG_EDITOR` (padrão `vscode`).
- Garantia do visualizador mantida: continua só leitura; a rota nova não serve arquivos arbitrários.
- Testes: `tests/test_kg_servidor.py`, novo `tests/test_kg_fonte_previa.py`, `tests/viewer/test_viewer.mjs`, `tests/viewer/test_canvas.mjs`.
