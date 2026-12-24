# Fase 0 — Catálogo de Fontes, Licenças e Esquemas Reais (`dados.gov.pt`)

Levantamento validado diretamente contra a API do `dados.gov.pt` (com TLS 1.2 explícito) e os ficheiros oficiais descarregados em `2026-12-24`.

## 1. Catálogo de datasets e licenças oficiais

| Fonte | Entidade | Slug no `dados.gov.pt` | Licença na API | Ficheiros relevantes |
| :--- | :--- | :--- | :--- | :--- |
| **PT2030** | AD&C | `datasets-pt2030-03-lista-de-operacoes-pt2030`<br>`datasets-pt2030-05-lista-de-entidades-pt2030` | `notspecified` *(nota: `01-programa-fundo...` da mesma série tem `cc-by`)* | `03-datasets-operacoes-pt2030-*.xlsx` (20 MB)<br>`05-datasets-entidades-pt2030-*.xlsx` (3 MB) |
| **PT2020 + MAR2020** | AD&C | `datasets-do-portugal-2020` | `cc-by` | `14-lista-de-beneficiarios-pt2020-*.xlsx` (9 MB)<br>`01-lista-de-operacoes-pt2020-*.xlsx` (35 MB)<br>`02-operacoes-regionalizadas-pt2020-*.xlsx` (17 MB)<br>`06-lista-operacoes-mar2020-*.xlsx` (1,5 MB)<br>`07-operacoes-regionalizadas-mar2020-*.xlsx` (0,9 MB) |
| **PRR** | Recuperar Portugal | `dataset-estrutura-de-missao-prr-projetos-2`<br>`dataset-estrutura-de-missao-prr-entidades-1`<br>`dataset-estrutura-de-missao-prr-contratualizacao-1`<br>`dataset-estrutura-de-missao-prr-contratos-publicos` | `notspecified` | `listagem-de-projetos-prr-*.xlsx` (41 MB)<br>`listagem-de-entidades-prr-*.xlsx` (45 MB)<br>`prr-listagem-de-contratualizacao-*.xlsx` (39 KB)<br>`listagem-de-contratos-do-prr-*.xlsx` (898 KB) |
| **Portal BASE** | IMPIC | `contratos-publicos-portal-base-impic-entidades`<br>`contratos-publicos-portal-base-impic-contratos-de-2012-a-2026` | `other-pd` (Domínio Público) | `entidades.json` (50 MB)<br>`contratos2026.zip` (73 MB) / `contratos2025.zip` (74 MB) / `contratos2024.zip` (61 MB) |
| **Subvenções & Doações** | IGF | `listas-de-subvencoes-e-beneficios-publicos-e-de-doacoes-ano-{2020..2025}` | `other-pd` (2020, 2023–2025)<br>`other-at` (2021–2022) | `registos.subvencoes.ano.*.ods` (13–28 MB/ano)<br>`registos.doacoes.ano.*.ods` (~24 KB/ano) |
| **Startup Portugal** | ARTE / Startup Portugal | `lista-de-empresas-reconhecidas-com-o-estatuto-de-startup` | `notspecified` | `startup-portugal-certificate-*.json` (88 KB) |

### Nota sobre licenças `notspecified`
Vários organismos públicos portugueses (AD&C no PT2030, Recuperar Portugal no PRR e ARTE na lista de Startups) publicam os ficheiros no portal oficial de dados abertos `dados.gov.pt` sem preencher o campo de licença no backoffice (`notspecified`), apesar de a reutilização de documentos administrativos publicados em portais abertos ser enquadrada pela Lei n.º 26/2016 (LADA) e pela Diretiva Dados Abertos (UE 2019/1024).

- O `nifrs` preservará sempre a **atribuição oficial completa**, URL de origem, data de atualização e campo de licença no `manifest.json` e na saída CLI/MCP.
- Antes de publicar o snapshot central nas GitHub Releases, o utilizador decide se inclui todas as 6 fontes no snapshot (com atribuição explícita) ou se mantém as `notspecified` apenas via `--from-source`.

---

## 2. Descobertas técnicas críticas por fonte

### Rede / Cliente HTTP (`dados.gov.pt`)
- Requer **TLS 1.2 explícito** (a firewall descarta TLS 1.3).
- O host resolve para um único IPv4 (`62.28.186.180`) e devolve *timeouts* intermitentes em ligações consecutivas rápidas.
- **Implicação para `nifrs-core`:** usar um único `reqwest::Client` com *keep-alive*, TLS máximo 1.2, *backoff* exponencial e *retries* automáticos.

### 1. PT2030 (AD&C)
- `pt2030_operacoes.xlsx`: 27.001 operações (36 colunas), inclui **CAE**, fundo, programa, aviso, estado, datas e totais da operação.
- `pt2030_entidades.xlsx`: 40.235 linhas (11 colunas), com `Código da Operação`, `Nif entidade`, `Designação da entidade`, `Papel da entidade` (`Beneficiário Principal`: 27.001; `Outros Beneficiários`: 13.234), `Percentagem Beneficiário na Operação` e **valores individuais por entidade** (`Valor contratualizado`, `Fundo Aprovado`, `Fundo Executado`, `Fundo Pago`).
- **Cobertura relacional:** 27.001 / 27.001 (**100% de correspondência, 0 órfãos**).

### 2. PT2020 + MAR2020 (AD&C)
- `pt2020_operacoes.xlsx` (165.180 operações) e `mar2020_operacoes.xlsx` (10.198 operações) partilham **exatamente as mesmas 23 colunas** → um único parser serve ambos.
- `pt2020_beneficiarios.xlsx` (175.143 linhas): liga-se por `Código da Operação`, tem `NIF das Entidades Beneficiárias`, `Percentagem Beneficiário da operação` e `Principal` (`SIM`/`NÃO`).
- **Peculiaridades reais encontradas:**
  - NIFs em `pt2020_operacoes.xlsx` vêm com **~41 espaços em branco à direita** (exportação de largura fixa) → fazer `.trim()` sempre.
  - Em `mar2020_operacoes.xlsx`, pessoas singulares já vêm anonimizadas com códigos alfanuméricos (ex.: `AB0000776`).
  - Em `pt2020_regionalizadas.xlsx`, cabeçalhos têm **espaços indivisíveis (`\u{00A0}`)** no início e existe uma coluna extra com fórmula solta → normalizar cabeçalhos (trim de whitespace/NBSP).

### 3. PRR (Recuperar Portugal)
- `prr_projetos.xlsx`: 422.032 projetos (`cd_projeto` PK, `ds_projeto`, `sumario`, `valor_aprovado`, `valor_pago`, `subvencoes`, `emprestimos`, `cd_investimento`, datas).
- `prr_entidades.xlsx`: 852.566 linhas (`cd_projeto` FK, `nif_entidade`, `ds_entidade`, `papel_entidade`, **`atividade_economica` (CAE)**, **`localizacao_sede`**, `valor_contratado`, `valor_pago`).
- **Descobertas críticas:**
  - `papel_entidade` distingue **`Beneficiário Final`**, **`Beneficiário Intermediário`** (ex.: IAPMEI, ACSS — entidades públicas intermediárias) e **`Fornecedor`**. É obrigatório preservar e separar este papel para não confundir verbas geridas por intermediários com verbas recebidas como beneficiário final.
  - Mais de metade das linhas correspondem a pessoas singulares já anonimizadas pela Recuperar Portugal com IDs de 8 dígitos e `ds_entidade = "RGPD"` → o nosso filtro de pessoas coletivas (9 dígitos válidos) elimina-as naturalmente, reduzindo drasticamente o tamanho do SQLite.
- `prr_contratualizacao.xlsx` (208 linhas): contratos macro de investimento (`Código da Entidade` = NIF, `Código do investimento`).
- `prr_contratos.xlsx` (7.394 linhas): inclui **`cd_base_gov`** que liga diretamente contratos PRR aos contratos do Portal BASE!

### 4. Portal BASE (IMPIC)
- `entidades.json`: 219.561 entidades (`nifEntidade`, `desigEntidade`, `numContratos`, `totAdjudicatario`, `totValorContratIni`, `totAdjudicante`, `totAdjudicanteValorContratIni`, `descPais`, `AliasPais`).
  - **Grande vantagem:** já inclui os **totais históricos acumulados** por NIF para todo o Portal BASE, mesmo quando no MVP carregarmos apenas os detalhes dos contratos de `2024–2026`.
  - Distribuição de NIFs: `5`: 112.319, `6`: 1.868, `9`: 889, `7`: 158, `8`: 78, e `0` de `1`/`2`/`3` (o IMPIC já omite pessoas singulares de `entidades.json`; os `8` antigos serão filtrados).
- `contratos2026.zip`: **73 MB comprimido → 692 MB JSON descomprimido** (236.150 contratos num só ano!).
  - **Obrigatório usar *streaming* JSON** em Rust diretamente a partir do reader ZIP para manter o uso de RAM baixo (< 100 MB).
  - `adjudicante` e `adjudicatarios` são arrays de objetos com `nifEntContrato`, `descEntContrato`, `codPaisEntContrato`, `NUTsDesc`, **`adjudicatarioPME`** (`"Sim"`/`null`).
  - Em contratos com múltiplos lotes/adjudicatários, `descEntContrato` traz por vezes prefixos numerados (`"1 - MEO - ..."`), pelo que `entidades.json` tem prioridade para o nome canónico.

### 5. Subvenções & Doações (IGF, 2020–2025)
- Ficheiros `.ods` com **folhas de nomes variáveis** por ano (`LISTA_PRINCIPAL` em 2020 vs `Subv_2025` em 2025) → ler sempre a primeira folha por índice.
- **Cabeçalho em 2 linhas após preâmbulo de notas (linhas 0..8):**
  - Linha 9: `NIF (EO)`, `ENTIDADE OBRIGADA (EO)`, `NIF (B)`, `BENEFICIÁRIO (B)`, `MONTANTE...`, `DATA...`, `FINALIDADE`, `FUNDAMENTO LEGAL`
  - Linha 10: sub-colunas de `FUNDAMENTO LEGAL` (`TIPO DE ATO`, `N.º`, `DATA`)
  - Dados começam na **linha 11** (detetar dinamicamente a linha que começa por `NIF (`).
- **Formatos numéricos heterogéneos:** `'12.825,00'` em 2025 vs `'7 020,62 €'` em 2020 → usar valor numérico nativo da célula ODS quando disponível, com fallback de parser PT.
- **RGPD confirmado na prática:** `doacoes_2025.ods` e `subv_*.ods` contêm NIFs reais de pessoas singulares (`2xxxxxxxx`) → filtrados rigorosamente na ingestão.
- Beneficiários estrangeiros têm prefixo/letra `"E"` no campo `NIF (B)` (documentado na nota `b)` da IGF).

### 6. Estatuto Startup Portugal
- JSON simples (array de 688 objetos): `estatuto`, `titularNipc` (inteiro, ex. `516010085`), `titularFirma`, `titularNome`, `fileDate` (formato `"Feb 22, 2024 11:16:40 AM"`).
