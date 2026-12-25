# Levantamento de Novas Fontes Oficiais (`dados.gov.pt`)

Pesquisa realizada na API do `dados.gov.pt` (TLS 1.2) em `2026-12-24` para avaliar datasets adicionais indexáveis por **NIF de pessoa coletiva ou entidade pública**.

## Candidatos fortes (alta prioridade futura)

| Fonte | Entidade | Slug no `dados.gov.pt` | Licença | Chave de cruzamento | Valor acrescentado |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Portal BASE — Modificações Contratuais (2012–2026)** *(integrada em v0.4.0)* | IMPIC | `contratos-publicos-portal-base-impic-modificacoes-contratuais-de-2012-a-2026` | `other-pd` | `id_contrato` (liga diretamente a `base_contratos`) | Permite ver **derrapagens de preço e prazo** e adendas contratuais por empresa/entidade pública (~0,2–6,7 MB/ano em JSON). |
| **Portal BASE — Anúncios (2012–2026)** *(integrada em v0.5.0)* | IMPIC | `contratos-publicos-portal-base-impic-anuncios-de-2012-a-2026` | `other-pd` | `nif` da entidade adjudicante + `nAnuncio` | Permite acompanhar concursos públicos lançados ainda antes da adjudicação. |

## Fontes investigadas e descartadas (sem NIF tabular)

- **IFAP (Apoios agrícolas / REAP / Compromissos Agroambientais):** os datasets publicados no `dados.gov.pt` são camadas geográficas (`WMS`/`WFS` de parcelas), sem listagem tabular de beneficiários por NIF.
- **Beneficiários municipais / Segurança Social / INE:** dados estatísticos agregados ou ligados a pessoas singulares (fora do âmbito RGPD do `nifrs`).
