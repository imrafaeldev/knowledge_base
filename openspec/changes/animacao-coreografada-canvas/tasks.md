## 1. Contrato e validação

- [x] 1.1 Acrescentar operações e campos de transição em `scripts/kglib/canvas_visuais.py`; verificar aceitação de roteiros antigos e novos em testes de `test_kg_canvas_visuais.py`.
- [x] 1.2 Validar alvos múltiplos, bloco de câmera, IDs de comentários, transições e limites de duração; verificar erros com código e caminho em testes positivos e negativos.

## 2. Estado e reprodução

- [x] 2.1 Expandir `roteiro-estado.js` para reconstruir visibilidade, câmera e comentários pelo predecessor existente; verificar saltos, ramos, conflitos e arestas com testes JavaScript.
- [x] 2.2 Implementar fade, ocultação acessível e comentários seguros no player; verificar restauração, cancelamento, pausa e velocidade com testes e inspeção do DOM.
- [x] 2.3 Implementar enquadramento e retorno à visão completa no diagrama, com resize e limites; verificar alvos individuais e múltiplos, elementos ocultos e saída do roteiro no navegador.
- [x] 2.4 Preservar versão estática e movimento reduzido; verificar comentários textuais, controles por teclado e estados finais sem animação.

## 3. Documentação e verificação integrada

- [x] 3.1 Atualizar guia da DSL e exemplos de coreografia incluindo zoom, fade e comentários; validar os exemplos com o validador.
- [x] 3.2 Executar `python3 -m unittest discover -s tests -p 'test_kg*.py'` e os testes JavaScript existentes, corrigindo regressões.
- [x] 3.3 Exercitar reprodução, salto, ramo, pausa, saída, 320 px, zoom de 200% e movimento reduzido no viewer; registrar evidências e eventuais limitações.
