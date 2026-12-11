## Context

`leitor/exportar.js` clona o documento renderizado, limpa controles, embute o CSS do tema e gera HTML ou SVG (`foreignObject`). `leitor/exportar-video.js` já rasteriza o SVG em `<canvas>`. A DSL é validada no Python (`canvas_dsl.py`, `canvas_visuais.py`), que conhece todos os blocos.

## Goals / Non-Goals

**Goals:** formatos que se colam em qualquer ferramenta; Markdown igual para pessoas e agentes.

**Non-Goals:** PDF gerado no servidor (a impressão do navegador basta); DOCX; Markdown com imagens embutidas.

## Decisions

1. **Markdown no Python**, servido ao leitor por rota: o agente não tem navegador, e uma única implementação evita divergência. A conversão percorre a DSL validada, não o HTML renderizado.
2. **Equivalente textual para visuais** em vez de imagem: o Markdown precisa funcionar em PR e ticket sem anexos; a imagem sai pelo PNG.
3. **PNG por rasterização do SVG exportado** (mesma técnica do vídeo), escala 2, fundo do tema. Sem recursos externos no SVG, o canvas não fica "tainted".
4. **Escopo como recorte do DOM** já renderizado para html/svg/png (seção = o elemento da seção; bloco = o elemento do bloco), reaproveitando a limpeza existente.
5. **Impressão por `@media print`** com variáveis do tema claro, para não imprimir fundo escuro.

## Risks / Trade-offs

- [Blocos novos da DSL sem conversão] → teste que percorre todos os tipos registrados e falha se algum não tiver conversor.
- [PNG grande demais em documentos longos] → limite de 16 000 px de altura; acima disso o leitor sugere exportar por seção.

## Decisões da implementação

- **Escopo `bloco`** só existe pela ação "Exportar imagem" do bloco (PNG e SVG); o menu principal oferece documento e seção atual. Markdown por bloco não existe (a rota só aceita seção) e é recusado com erro anunciado; HTML de bloco é aceito pela API.
- **Link por bloco** aponta para a seção (`#c=<id>&secao=<id>`), pois o leitor não tem âncora de bloco.
- **URL base** configurável (`--base-url`, `base_url`, `?base=`), validada num único ponto (`canvas_markdown.validar_base`); o leitor envia o diretório da própria página, o que torna o Markdown baixado igual ao da CLI.
- **Sem HTML no Markdown:** escape de todo `<` de abertura de tag (e das barras que o antecedem) fora de código, com código inline casado pelo comprimento exato das crases; URLs de fontes só viram autolink se forem http(s) seguras; `linguagem` é limpa para não quebrar a cerca.
- **Impressão:** temas escuros usam as cores do Papel em `@media print`; `<details>` abrem em `beforeprint`.
- **Recorte do grafo** no leitor passa a omitir relações obsoletas, como o Markdown.

