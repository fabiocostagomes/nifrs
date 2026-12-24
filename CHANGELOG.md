# Changelog

Todas as alterações relevantes do `nifrs` são documentadas neste ficheiro.

## [0.4.1] — 2026-12-24

### Adicionado
- **Esquema SQLite `v4` — Campos analíticos Nível 1 (com retrocompatibilidade `v1`–`v3`):**
  - **Portal BASE (Contratos):** `preco_base`, `preco_estimado`, `variacao_vs_base_pct`, `data_decisao_adjudicacao`, `data_fecho`, `tipo_fim_contrato`, `fundamentacao`, `fundamento_ajuste_direto`, `criterios_materiais`, `regime`, `tipo_mec`, `id_anuncio`, `n_anuncio`, `acordo_quadro`, `centralizado`, `compra_conjunta`, `ecologico`, `num_concorrentes`, `num_convidados`, `causas_altera_preco`, `causas_altera_prazo`, `link_pecas` e `NUTsDesc` por parte (`adjudicante`/`adjudicatario`).
  - **Portal BASE (Modificações):** `subcontratados` (filtrados RGPD apenas para pessoas coletivas/entidades públicas) e `justif_nao_escrito`.
  - **PT2030:** `cofinanciamento_pct`, `custo_elegivel_executado`, `objetivo_estrategico`, `objetivo_especifico`, `aviso_designacao`, `nota_candidatura` (`> 0`) e `data_inicio_prevista`.
  - **PT2020 + MAR2020:** `natureza_investimento` e ingestão dos ficheiros regionalizados (`pt2020_regionalizadas.xlsx` e `mar2020_regionalizadas.xlsx`) para preencher `nuts2`, `distrito` e `concelho` predominantes por operação.
  - **PRR:** `nota_final_candidatura` (`> 0`).
  - **Enriquecimento de `entidades.sede`:** fallback ao nível da entidade via `base_contrato_partes.nuts_desc` (+14 074 entidades com localização).
  - **RGPD reforçado:** mascaração automática de eventuais NIFs pessoais válidos (Mod 11) em campos de texto livre do Portal BASE (`[NIF-RGPD]`).
  - **Interfaces:** exposição dos novos campos na CLI, TUI, MCP, API HTTP, Web UI (`/ui` + GitHub Pages) e CSV v4 (+6 colunas no fim mantendo os índices anteriores e proteção CWE-1236).

## [0.4.0] — 2026-12-24

### Adicionado
- **8.ª fonte oficial — Portal BASE: Modificações Contratuais (`2012–2026`, IMPIC, `other-pd`):**
  - Nova tabela `base_modificacoes` (`schema_version = 3`), ingestão em *streaming* JSON (`modcontrats<ANO>.json`), ligação direta a `base_contratos` respeitando o filtro RGPD.
  - Cálculo de desvio líquido de preço (`delta_preco`, `delta_preco_pct`) e de prazo (`delta_prazo_dias`) usando a última modificação por contrato (sem dupla contagem em múltiplas adendas).
  - Visualização na CLI, TUI, Web UI (`/ui` + GitHub Pages), API HTTP, MCP e exportação CSV.
- **Rankings e consultas analíticas agregadas:**
  - CLI: `nifrs top <fonte>` (`bf`, `base`, `base-mod`, `prr`, `pt2030`, `pt2020`, `igf`) com filtros `--ano`, `--imposto`, `--papel`, `--sede`, `--cae`, `--pme`, `--startup`, `--limit` e `--json`.
  - API HTTP: `GET /api/v1/rankings`.
  - MCP: 4.ª ferramenta `top_entities`.
- **Exportação completa na TUI:** `e` (JSON) e `c` (CSV) recarregam todos os registos da entidade sem truncamento aos 50 itens da vista.
- **Empacotamento e distribuição:** metadados completos de publicação para `crates.io` (`nifrs-core` + `nifrs-cli`), `contrib/aur/PKGBUILD` (`nifrs-bin`) e `contrib/homebrew/nifrs.rb`.
- Normalização adicional de categorias históricas (`2015–2018`) nos Benefícios Fiscais da AT.

## [0.3.0] — 2026-12-24

### Adicionado
- **7.ª fonte oficial — Benefícios Fiscais da Autoridade Tributária e Aduaneira (Art.º 15.º-A do EBF, `cc-by`):**
  - Ingestor em *streaming XML* (`quick-xml` + `zip`) para as 8 folhas de imposto (`IRC`, `IEC`, `ISV`, `IMT`, `IS`, `IUC`, `IVA`, `IMI`), `RETGS` e correção Art.º 92.º do CIRC (`2019–2025` por omissão; `--bf-years` suporta `2015–2025`).
  - Catálogo normalizado `beneficios_fiscais_tipos` + `beneficios_fiscais` (`schema_version = 2`), reparação de mojibake CP1252→UTF-8 e validador remoto `.meta` (`Last-Modified` + `Content-Length`).
  - Integração completa em CLI, TUI (8 separadores), MCP, API HTTP, Web UI (`/ui` + GitHub Pages) e snapshots `data-latest` / `data-full`.
- Neutralização de fórmulas CSV (`CWE-1236`) e deduplicação de anos na CLI de build.

## [0.2.1] — 2026-12-24

### Alterado
- Redesign minimalista da Web UI (`/ui` e GitHub Pages) com favicon SVG próprio e suporte móvel.
- Publicação da variante `data-full` (`nifrs update --full`) com todo o histórico do Portal BASE (`2012–2026`).
- Timer `systemd --user` em `contrib/systemd/` e `scripts/install-systemd-timer.sh`.

## [0.2.0] — 2026-12-24

### Adicionado
- Interface terminal interativa (`nifrs tui`) com `ratatui`, pesquisa incremental FTS5, destaque de consórcios e exportação JSON/CSV.
- API HTTP local (`nifrs serve` com `axum`) e Web UI embutida em `/ui`.
- Cross-compilation de binários Linux/macOS via GitHub Actions (`release.yml`).

## [0.1.0] — 2026-12-24

### Adicionado
- MVP em 100% Rust (`nifrs-core` + `nifrs-cli`): SQLite + FTS5, validação Mod 11 + filtro RGPD para pessoas coletivas/públicas.
- Ingestão de 6 fontes oficiais do `dados.gov.pt`: PRR, PT2030, PT2020/MAR2020, Portal BASE, Subvenções IGF e Estatuto Startup Portugal.
- CLI (`lookup`, `search`, `status`, `update`, `build`) e servidor MCP sobre `stdio` (`lookup_nif`, `search_entities`, `data_sources_status`).
