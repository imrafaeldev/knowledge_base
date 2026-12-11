## ADDED Requirements

### Requirement: Fontes do canvas com trecho e estado
A lista de fontes de um canvas no leitor SHALL oferecer, para cada fonte local, a mesma expansão do painel de detalhes do grafo: trecho citado, estado atual e links de editor e remoto, obtidos da mesma rota só leitura. No canvas avulso sem servidor (arquivo exportado), as fontes MUST continuar visíveis como texto, sem expansão.

#### Scenario: Fonte de um canvas
- **WHEN** a pessoa expande a fonte `codigo:enginex-wallet:internal/withdraw/service.go:42-60` no canvas `carteira-saque`
- **THEN** vê o trecho e o estado atual da fonte, como no inspector do grafo
