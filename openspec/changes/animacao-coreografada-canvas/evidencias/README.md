# Evidências — roteiro coreografado (tarefa 3.3)

Exercitado no Chromium do Playwright com a fixture `tests/fixtures/canvas/coreografia.json`
(diagrama `pedido`, cena com ramo q3 → q4/q5 e retorno q6). Os cenários abaixo são cobertos por
`tests/viewer/test_canvas_coreografia.mjs` e `tests/viewer/test_canvas_puras.mjs`.

| Cenário | Verificação |
|---|---|
| Reprodução | Tocar inicia q1; o fade de saída mantém o elemento visível até terminar; a câmera de q2 interpola o `viewBox`. |
| Salto | Ir direto a q5 pelo índice de passos produz o mesmo retrato (visibilidade, `aria-hidden`, `tabindex`, comentários, `viewBox`, texto) que chegar por q1 → q2 → q3 → ramo. |
| Ramo | q4 e q5 a partir de q3; o comentário de alvo oculto (`c-fila` em q5) fica no estado e não aparece; voltar de q6 reconstrói q5. |
| Pausa | Pausar congela o `currentTime` das transições e não avança; avançar finaliza o passo anterior no estado final. |
| Velocidade | 0,5× e 2× alteram `playbackRate` das transições e o relógio da câmera; a reprodução automática espera o fade de 5000 ms (2500 ms a 2×) e volta ao intervalo de leitura (1300 ms a 2×) no passo seguinte. |
| Saída | "Ver completo" no meio de um fade de 2000 ms restaura o diagrama inteiro, sem animação pendente, comentário ou elemento escondido. |
| 320 px e zoom de 200% | Em 320 px e 640 px de CSS (1280 px a 200%) o quadro cabe na região, os alvos ficam inteiros na vista e não há rolagem horizontal; o quadro é recalculado ao redimensionar. |
| Movimento reduzido | Nenhuma animação (`document.getAnimations()` vazio); o estado final aparece de imediato. |
| Acessibilidade | axe sem violações sérias em q4; elementos ocultos com `visibility: hidden`, `aria-hidden` e `tabindex=-1`; comentários listados em texto no player e no "Roteiro em texto"; controles operáveis pelo teclado. |
| Segurança do texto | `<script>` em comentário aparece literal, sem elemento criado. |

Capturas (movimento reduzido): `q1-1280.png` (legado oculto, comentário), `q2-1280.png` (enquadramento de API e
fila), `q2-640.png` (zoom de 200%), `q4-320.png` (ramo do estoque em 320 px, dois comentários sem sobreposição),
`q5-1280.png` (enquadramento de um único nó com comentário).

## Limitações observadas

- O quadro inclui os comentários vivos no passo do `enquadrar` ancorados na região; comentários adicionados em
  passos posteriores, sem nova operação de câmera, podem ficar fora do quadro (a câmera só muda por operação de câmera).
- Comentários evitam sobrepor outros comentários, mas podem cobrir rótulos de arestas próximas.
- O marcador legado de `transferir` continua com a própria animação (não congela na pausa), como antes.
- Os botões de zoom manual multiplicam o enquadramento atual; o próximo passo recalcula o quadro.
