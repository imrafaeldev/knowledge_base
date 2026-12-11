# conhecimento-canvas/destaques-semanticos Specification

## Purpose
Permite ao agente marcar no canvas as expressões que carregam a explicação (conceito, mecanismo, evidência, risco, conclusão), para guiar a leitura sem alterar o texto nem usar cores livres.

## Requirements

### Requirement: Mapa de termos
O documento SHALL aceitar `semantica: {termos: [{texto, papel}]}`, com `papel` em `conceito`, `mecanismo`, `evidencia`, `risco` e `conclusao`. São até 24 termos únicos (ignorando maiúsculas e acentos), cada um com 2 a 120 caracteres, sem espaços nas pontas e sem quebras de linha. Nenhum outro campo é aceito no envelope nem nos termos. O patch `semantica` substitui o mapa inteiro, `null` remove o mapa e `termos: []` o esvazia.

#### Scenario: Termo duplicado
- **WHEN** o mapa traz "Ledger" como conceito e "ledger" como mecanismo
- **THEN** a validação falha com `DSL_ID_DUPLICADO` no segundo termo

### Requirement: Correspondência literal
O leitor SHALL destacar as ocorrências literais dos termos em títulos, leads, textos, Markdown, listas, cartões, etapas, comparações, tabelas e rótulos dos padrões visuais, ignorando maiúsculas e acentos e preferindo a frase mais longa quando houver sobreposição. A correspondência MUST respeitar limites de palavra (não marca pedaços de palavras) e MUST NOT ocorrer dentro de código, links e atributos. O texto persistido, a busca e a cópia do texto MUST permanecer inalterados.

#### Scenario: Frase mais longa vence
- **WHEN** os termos são "saque" (conceito) e "saque pendente" (risco) e o texto diz "um saque pendente bloqueia"
- **THEN** "saque pendente" é marcado como risco, e "saque" não é marcado de novo dentro dele

#### Scenario: Não marca dentro de palavra nem de código
- **WHEN** o termo é "kyc" e aparecem "kycStatus" no texto e "kyc" num bloco `codigo`
- **THEN** nenhuma das duas ocorrências é marcada

### Requirement: Legenda e marca não dependentes de cor
Cada papel SHALL ter cor e também uma marca não cromática (sublinhado de estilo próprio e rótulo acessível). O leitor SHALL mostrar uma legenda com os papéis usados no canvas e permitir desligar os destaques, com a escolha lembrada no navegador.

#### Scenario: Desligar destaques
- **WHEN** o usuário desliga os destaques
- **THEN** o texto aparece sem marcas e a preferência continua ao recarregar
