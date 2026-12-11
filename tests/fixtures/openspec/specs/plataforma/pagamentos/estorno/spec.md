## Purpose
Estornos.

## Requirements

### Requirement: Estorno após recusa
O sistema SHALL estornar o saque recusado pelo provedor.

#### Scenario: Recusa do PSP
- **WHEN** o PSP recusa o saque
- **THEN** o valor volta ao saldo
- **AND** o usuário é avisado
