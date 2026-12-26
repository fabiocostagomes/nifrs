# Levantamento de Novas Fontes Oficiais (`dados.gov.pt`, AT, UE, GLEIF & BdP)

Pesquisa técnica realizada diretamente contra APIs e servidores oficiais (inicialmente em `2026-12-24` e expandida em `2026-12-26`) para avaliar datasets adicionais gratuitos e oficiais indexáveis por **NIF/NIPC de pessoa coletiva ou entidade pública** (ou por CAE/município associado à entidade).

---

## Fontes já integradas

| Fonte | Entidade | Slug / Origem | Licença | Chave de cruzamento | Versão |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Benefícios Fiscais (2015–2025)** | Autoridade Tributária (AT) | Portal das Finanças (`BF_1_<ANO>_...xlsx`) + `dados.gov.pt` | `cc-by` | `nif` (pessoas coletivas/públicas) | `v0.3.0` |
| **Portal BASE — Modificações Contratuais (2012–2026)** | IMPIC | `contratos-publicos-portal-base-impic-modificacoes-contratuais-de-2012-a-2026` | `other-pd` | `id_contrato` (liga a `base_contratos`) | `v0.4.0` |
| **Portal BASE — Anúncios (2012–2026)** | IMPIC | `contratos-publicos-portal-base-impic-anuncios-de-2012-a-2026` | `other-pd` | `nif` da entidade adjudicante + `nAnuncio` | `v0.5.0` |
| **EU FTS — Fundos UE Diretos (2007–2025)** | Comissão Europeia | `ec.europa.eu/budget/financial-transparency-system` | `cc-by-4.0` | `VAT` / `Main registration number` (PT) | `v0.7.0` |
| **AT Consignação IRS/IVA (2015–2025)** | Autoridade Tributária (AT) | Portal das Finanças (`Listagem_entidades_autorizadas...`) | `other-pd` | `nif` (pessoas coletivas/públicas) | `v0.7.0` |
| **GLEIF — LEI Level 1 & Level 2 + BIC** | GLEIF | *Golden Copy* (`lei2.csv.zip`, `rr.csv.zip`, `bic-lei.csv.zip`) | `cc0-1.0` | `entity.registeredAs` (`RA000487`) | `v0.7.0` |
| **EU VIES (*on-demand*, opt-in)** | Comissão Europeia | `ec.europa.eu/taxation_customs/vies/rest-api` | serviço oficial | `PT{nif}` em tempo real (sem SQLite) | `v0.7.0` |
| **Central de Balanços — BPstat (Domain 169)** | Banco de Portugal | `bpstat.bportugal.pt/data/v1` (JSON-stat 2.0) | `other-at` | `cae` Rev.3 → Rev.4 (SNF) | `v0.7.0` |
| **Finanças Municipais (2021–2025, NUTS 2024)** | INE / DGAL | `www.ine.pt` (`0013908`..`0013899`) via `dados.gov.pt` | `cc-by` | DICO → NIPC (308 municípios) | `v0.7.0` |

---

## Histórico — Plano `v0.7.0` (concluído em 3 PRs: #6, #7, #8)

Princípios acordados:
- **UX limpa (divulgação progressiva):** apenas **1 separador novo** (`Fundos UE` para EU FTS); todas as restantes fontes integram-se contextualmente no cabeçalho, **Resumo** ou **Análise** (só visíveis quando aplicáveis à entidade consultada).
- **Atualização automática e *lean*:** peso extra estimado de ~10–20 MB em `data-latest` e ~1–2 min com cache ativo; incluir fallback resiliente para reutilizar cache local se um portal secundário estiver temporariamente indisponível durante o timer semanal.
- **Rebuild único de snapshots:** validar localmente em cada PR e correr um único rebuild/publicação de `data-latest` e `data-full` + release `v0.7.0` após o merge do PR 3.

### PR 1 — Fundos Europeus Diretos & Setor Social
1. **EU Financial Transparency System — FTS (`2007–2025`, Comissão Europeia)**
   - **Origem:** `https://ec.europa.eu/budget/financial-transparency-system/download/<ANO>_FTS_dataset_en.csv` (`2019–2025` em `data-latest`; `2007–2025` em `data-full`).
   - **Licença:** `CC BY 4.0` / Decisão 2011/833/UE.
   - **Chave:** `Main registration number of beneficiary` (`508633346`) e `VAT number of beneficiary` (`PT508633346`), filtrando em *streaming* `Beneficiary country = Portugal` + `parse_collective_nif`.
   - **Valor:** cobre todos os **fundos europeus de gestão direta** ausentes do PRR/PT2030/PT2020 (Horizonte Europa, Horizonte 2020, Erasmus+, CEF, LIFE, Digital Europe, contratos diretos da UE), com montante contratado/consumido, programa, acrónimo do projeto, coordenador, `NFPO`/`NGO` e morada+CP.
   - **UI:** novo separador `Fundos UE` + totais no Resumo/Rankings/Compare/Batch/MCP/API.
2. **Autoridade Tributária — Entidades Autorizadas à Consignação de IRS/IVA (`2015–2025`)**
   - **Origem:** `https://info.portaldasfinancas.gov.pt/pt/apoio_contribuinte/IRS/Documents/Listagem_entidades_autorizadas_a_beneficiar_da_consignacao_<ANO>.xlsx` (`.xls` em 2015; `.xlsx` em `2016–2025`).
   - **Licença:** publicação oficial AT (Portal das Finanças).
   - **Chave:** `nif` (apenas pessoas coletivas/públicas).
   - **UI:** badge/estatuto no cabeçalho e bloco compacto no Resumo (tal como o `Estatuto Startup`), sem criar separador dedicado.

### PR 2 — Identidade Societária (GLEIF) & Validação IVA UE (*on-demand*)
3. **GLEIF — Global Legal Entity Identifier (`Level 1` + `Level 2`)**
   - **Origem:** API REST (`https://api.gleif.org/api/v1/lei-records?filter[entity.legalAddress.country]=PT`) ou *Golden Copy* `.csv.zip` (`https://goldencopy.gleif.org/api/v2/golden-copies/publishes/latest`), filtrando apenas Portugal (~19 241 entidades).
   - **Licença:** `CC0` (Domínio Público).
   - **Chave:** `entity.registeredAs` (`RA000487` = IRN/RNPC Portugal → NIPC de 9 dígitos exato).
   - **Valor:** código **LEI**, morada legal completa + código postal, estado legal (`ACTIVE`/`INACTIVE`), forma jurídica (`ELF`) e **árvore de grupo económico (`Level 2` — empresa-mãe direta e última / subsidiárias)**.
   - **UI:** LEI + morada + estado no cabeçalho/Resumo e grupo económico integrado no separador **Análise** (sem novo separador).
4. **EU VIES — Validação de IVA Intracomunitário (*on-demand*, 100% *opt-in*)**
   - **Origem:** API REST oficial gratuita da Comissão Europeia (`https://ec.europa.eu/taxation_customs/vies/rest-api/ms/PT/vat/{nif}`).
   - **Arquitetura:** **não** entra no SQLite; só consulta a rede quando explicitamente pedido (`nifrs <NIF> --vies`, `GET /api/v1/entities/{nif}/vies`, ferramenta MCP opcional ou botão *"Validar IVA UE"* na Web UI).

### PR 3 — Benchmarks Financeiros Setoriais & Finanças Municipais
5. **Banco de Portugal — BPstat API (Central de Balanços / Quadros do Setor por CAE)**
   - **Origem:** `https://bpstat.bportugal.pt/data/v1/` (gratuita, sem API key, formato JSON-stat — *Domain 169*: `Indicadores económicos e financeiros anuais das empresas`).
   - **Chave:** cruzamento automático pelo código **CAE** (e classe de dimensão PME/Grande) já presente em `entidades`.
   - **Valor:** rácios financeiros oficiais do setor (margem EBITDA, autonomia financeira, liquidez geral, rendibilidade dos capitais próprios, endividamento) como substituto gratuito e oficial às IES individuais pagas.
   - **UI:** bloco **"Benchmark do Setor (Banco de Portugal · CAE)"** dentro do separador **Análise** (só mostrado quando a entidade tem CAE).
6. **Finanças Municipais (INE via `dados.gov.pt`)**
   - **Origem:** séries anuais `cc-by` do INE no `dados.gov.pt` (receitas, despesas, proporção de receitas próprias, proporção de despesas com pessoal, rácio receitas/despesas não financeiras e peso fiscal das 308 câmaras municipais).
   - **Chave:** mapeamento oficial dos 308 municípios para o respetivo NIPC municipal (`50...` em `entidades`).
   - **UI:** bloco **"Finanças Municipais (INE)"** no **Resumo / Análise**, exibido exclusivamente para entidades municipais (zero ruído nas empresas privadas).

---

## Candidatos Tier 2 (avaliação futura)

- **TED (Tenders Electronic Daily — `data.europa.eu`, CSV anuais):** contratação pública europeia acima dos limiares UE; útil para detetar contratos ganhos por empresas portuguesas noutros Estados-Membros.
- **DGAEP (`entidades-nas-administracoes-publicas`, `.xlsx` no `dados.gov.pt`):** classificação institucional/tutela das entidades da Administração Pública.
- **EU Consolidated Financial Sanctions List (`data.europa.eu`, XML/CSV com feed RSS):** flag de *compliance/due diligence* (baixa sobreposição em PT, cruzamento sobretudo por nome).

---

## Fontes investigadas e descartadas (ou bloqueadas em Portugal)

- **Contas individuais de empresas (IES — Balanço / DR por NIF):** em Portugal não são dados abertos gratuitos (acesso pago por certidão no IRN/Portal da Empresa).
- **Listas de Devedores ao Fisco (AT) e Segurança Social:** sem dump open-data e sujeitas a regras estritas da CNPD/LGT/RGPD (obrigação de remoção imediata após regularização — incompatível com arquivamento em snapshots offline `.sqlite.zst`).
- **Insolvências (Citius) & Atos Societários (`publicacoes.mj.pt`):** consulta web interativa sem API oficial nem download em massa (e Citius inclui pessoas singulares).
- **EU State Aid Transparency (eAidRegister / TAM):** pesquisa web interativa por NIF português, sem exportação pública em massa pela Comissão Europeia.
- **IAPMEI PME Líder / PME Excelência:** listagens públicas em Excel omitem frequentemente a coluna NIF, exigindo *fuzzy matching* por nome.
- **IFAP (Apoios agrícolas / REAP / Compromissos Agroambientais):** no `dados.gov.pt` são apenas camadas geográficas (`WMS`/`WFS`), sem tabela de beneficiários por NIF.
- **Beneficiários municipais / Segurança Social / INE (agregados):** dados estatísticos agregados ou de pessoas singulares (fora do âmbito RGPD do `nifrs`).
