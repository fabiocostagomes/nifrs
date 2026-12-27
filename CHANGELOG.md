# Changelog

Todas as alterações relevantes do `nifrs` são documentadas neste ficheiro.

## [Por lançar]

### Performance (`nifrs-core` + `nifrs-cli`)

- **Motor de consultas BASE em passagem única (`nifrs-core::query::base_fast`):** consolida as 8–10 passagens SQL de `lookup_nif` e `entity_analytics` numa única leitura com somas compensadas (`KahanSum`), limiares CCP exatos em micro-euros inteiros (`i128`), `BinaryHeap` limitado, `prepare_cached`, `PRAGMA mmap_size` e cache de `SchemaCaps` (`lookup_nif` de grandes entidades **5×–6,5×** mais rápido).
- **Pesquisa, rankings e agregações:** pesquisa filtrada dirigida por fonte seletiva (`search --fonte startup` **152×** mais rápido), `LEFT JOIN entidades` diferido com fallback seguro para NIFs órfãos, `top bf` sem salto para `idx_bf_tipo` (**15×** mais rápido) e eliminação de trabalho duplicado em `compare_nifs` (**9,6×**) e `region_summary` (**8×**).
- **Normalização e redação RGPD (`nif.rs`):** validação Mod 11 em stack (`[u8; 9]`), `clean_entity_name` em passagem única, caminho rápido ASCII em `fold_pt_text` (**7,6×**), `sanitize_cp1252_cow` e redação RGPD com suporte a espaços inseparáveis (`U+00A0`), espaços finos e travessões Unicode.
- **Servidor HTTP (`nifrs serve`), TUI (`ratatui`) e perfil `release`:** compressão gzip (`tower-http`), cache `Bytes` zero-copy com *singleflight* cancel-safe e partilha de erros para `/api/v1/entities/{nif}` e `/analytics` (**-79%** de tráfego HTTP e revisitas em **~3 ms**), `render_entity_report` em `spawn_blocking`, redesenho sob procura na TUI (`0%` CPU em idle, `Arc<EntityProfile>` e debounce de 80 ms na navegação) e `[profile.release]` com `lto = "thin"`, `codegen-units = 1` e `strip = "symbols"` (binário **18 MB → 14 MB**).
- **Esquema SQLite `v11` (100% retrocompatível com `v1`–`v10` via `SchemaCaps`):**
  - Nova tabela materializada `base_nif_papel_ano_resumo WITHOUT ROWID` com rollup `ano = 0` reconstruído atomicamente via `SAVEPOINT`: rankings `top base` passam de segundos para **~5 ms** (**568×–888×** face ao baseline).
  - `entidade_nomes WITHOUT ROWID` (eliminando `idx_entidade_nomes_nif`), remoção de `idx_bf_tipo`, índices cobridores em `pt2020_beneficiarios` e `base_anuncios` (`top base-anuncios` **28×** mais rápido) e omissão de `base_contrato_partes.designacao`, poupando **109 MB (-6,0%)** na base compacta.
- **Pipeline de ingestão (`nifrs build`) e empacotamento (`create_bundle` / `nifrs update`):**
  - Carga em massa com `PRAGMA journal_mode = MEMORY` + criação diferida dos índices secundários, desserializadores JSON tipados sem `serde_json::Value` nos contratos BASE, `EntityUpsertCache` com limite de memória e `finalize_canonical_and_fts` em passagem agrupada (**3,8×** mais rápido no pipeline de ingestão; `base_contratos` **6,5×**).
  - Compressão Zstd multi-thread (`zstdmt`) e cálculo SHA-256 em passagem única (`create_bundle` a **~60 MB/s**), ficheiros temporários exclusivos (`create_new`) com limpeza RAII, publicação serializada e reversível de `(nifrs.sqlite.zst, manifest.json)` e limites estritos de tamanho no download e na descompressão.

### Notas de compatibilidade e alterações semânticas

- **Deduplicação de partes BASE:** contratos com o mesmo `(id_contrato, nif, papel)` repetido deixam de ser somados duas vezes nos totais e `num_adjudicatarios` utiliza `COUNT(DISTINCT nif)`.
- **Desempate determinístico de nomes (`nome ASC`):** em reconstruções integrais para `v11`, empates exatos de prioridade e comprimento em `nome_principal` desempatam alfabeticamente (e `nomes_alternativos` usa ordenação determinística por `MIN(prioridade), length(nome), nome`), alterando a escolha de empates face à ordem física `rowid` da `v10`.
- **`base_contrato_partes.designacao`:** mantida a `NULL` em novas bases `v11` (nunca era lida internamente; as designações continuam integralmente disponíveis em `entidades` e `entidade_nomes`).

## [0.10.0] — 2026-12-27

### Pesquisa por CAE e dados do INE

- `nifrs sector 62010` apresenta os totais anuais de empresas, pessoal ao serviço, volume de negócios e valor acrescentado bruto em Portugal (CAE Rev. 3). Os valores confidenciais ficam assinalados e as contagens locais aparecem em separado.
- `nifrs 506811913 --ine-cae` consulta o CAE Rev. 4 de uma entidade no WebInq. `nifrs sector 62010 --ine-revisao 3` consulta as correspondências entre revisões. Estas consultas são opcionais, requerem Internet e preservam a base local. A ficha inclui uma ligação ao SICAE.

### Contratação pública e fichas de entidades

- O esquema v10 indexa todas as categorias CPV dos contratos e os convites do BASE por procedimento. A análise identifica os compradores e evita duplicações por lote.
- A ficha inclui a designação jurídica portuguesa e a data de criação disponíveis na GLEIF, além dos vínculos entre freguesias e municípios publicados pela DGAL.
- A consolidação mantém separados os CAE de operações PT2030 e os CAE divergentes do PRR. As sedes deixam de ser inferidas de regiões, localidades e locais de execução. Os filtros PME exigem uma indicação explícita e coerente no último ano com dados.

### Atualização

As bases anteriores continuam legíveis. Depois de atualizar o executável, usa `nifrs update` para obter a base compacta ou `nifrs update --full` para manter o histórico completo do BASE. As duas variantes já incluem os novos índices, as correções e as séries do INE.

## [0.9.0] — 2026-12-26

### Performance (`nifrs-core` + `nifrs serve`)
- **Esquema SQLite `v9` com índices compostos e retrocompatibilidade total `v1`–`v8`:**
  - Nova coluna pré-normalizada `entidades.sede_fold` (com flag `meta.sede_fold_ready = 1`) e índices parciais `idx_entidades_cae_nif` e `idx_entidades_sede_fold_nif`.
  - Novos índices de cobertura em `base_contratos(ano, id_contrato, preco_contratual)`, `base_contrato_partes`, `beneficios_fiscais`, `subvencoes`, `prr_entidades` e `pt2030_entidades`.
- **Consolidação de queries e afinação SQLite read-only:**
  - `PRAGMA`s otimizados (`query_only=ON`, `temp_store=MEMORY`, `cache_size=-65536`, `mmap_size=268435456`) e deteção única de capacidades de esquema (`SchemaCaps`).
  - `aggregate_cohort` consolidada numa única query (`WITH cohort AS MATERIALIZED` + `CROSS JOIN`), predicados B-tree por intervalo para prefixos CAE, `top base-mod` e `search --fonte base-mod` dirigidos a partir de `base_modificacoes` com `ROW_NUMBER()`, e junção de `load_base_signals_and_single_bidder`.
  - Sanitização de caracteres de controlo CP1252 C1 (`\u{0080}`–`\u{009F}`) na ingestão e leitura.
- **Pool de ligações read-only e cache HTTP em `nifrs serve`:**
  - Pool stdlib `DbPool` (até 8 ligações persistentes mantendo page cache + mmap quentes) e `ResponseCache` (chaves estruturadas `CacheKey`, TTL 300s, até 128 entradas) com invalidação automática por impressão digital `(len, mtime, ino)` quando `nifrs update`/`build` substitui a base em disco.
  - Ganhos medidos em base real de 1,6 GB (`348k` entidades): `sector 62` **3,98s → 162ms** frio / **0,6ms** cache (**24x–6600x**); `region Lisboa` **4,12s → 481ms** / **0,6ms**; `rankings?fonte=base-mod` **3,48s → 378ms** / **0,6ms**; `lookup_nif` **289ms → 167ms**; `analytics` **187ms → 100ms**.

### Design & UX (Web UI, Relatório HTML/PDF A4, TUI e CLI)
- **Web UI (`site/index.html` — DM Sans 100% offline, SIL OFL 1.1, zero CDNs):**
  - Redesign minimalista monocromático de alto contraste (**Noir** & **Alabaster**, contraste WCAG AA ≥ 4,5:1, persistido em `localStorage`), fonte variável **DM Sans** (`dm-sans-latin.woff2` + `dm-sans-latin-ext.woff2`, servida localmente por `nifrs serve`) com números tabulares sem monospace.
  - Subtração de ruído: header único de `54px` com os 4 modos integrados, sidebar de resultados condicional (visível apenas com 2+ correspondências), sugestões de NIF visíveis só no estado vazio, metadados numa linha tipográfica sem pills, ações condensadas em **`Relatório PDF` + `···`**, separadores e linhas vazias (`0`) ocultos automaticamente (com nota discreta no fundo) e rodapé reduzido a uma linha.
  - Faixa métrica arquitetónica clicável em `Resumo` (separando estritamente `PRR · Beneficiário Final` de `PRR · Intermediação`), grelha multi-linha suíça em *Setores & Concelhos*, correção estrutural de tabelas, filtros uniformes com `Papel` e `Imposto (AT)` contextuais, e Mobile `390px` com `0px` de overflow horizontal (Comparação com 1.ª coluna sticky e destaque do líder por linha).
  - Micro-visualizações SVG/CSS monocromáticas de precisão: barras de execução por papel PRR e por programa PT2030/PT2020/EU FTS, mix de procedimentos BASE (com deteção de contratos sem preço publicado), barras comparativas BPstat vs. marcador SNF com delta em `pp`, gráfico SVG agrupado de Finanças Municipais INE (Receitas vs. Despesas, distinguindo «sem dados» de zero) + barra de composição fiscal (`IMT/IMI/Derrama/IUC`), e barras proporcionais inline em Rankings/Parceiros/Concelhos/CAEs.
- **Relatório HTML/PDF A4 e Markdown (`nifrs-core::report`):**
  - Fonte **DM Sans** embutida offline em base64 (CSP `font-src data:; img-src 'none'`), filete preto editorial de `2px` no topo, faixa KPI arquitetónica, paginação A4 nativa (`@page { size: A4 }`, remoção de `section { break-inside: avoid-page }`, proteção `tr { break-inside: avoid }` e `thead { display: table-header-group }`), paridade completa de Sinais BASE no HTML e gráficos SVG inline monocromáticos.
  - Removida tag HTML `<tr>` que era emitida por engano na tabela Markdown; formatação pt-PT unificada (vírgula decimal, sem `-0,0%`); licença `DM-SANS-OFL.txt` incluída nos binários de distribuição (`.tar.gz` e `.zip`).
- **TUI (`ratatui`):**
  - Pesquisa com **debounce de 120 ms** (tanto FTS como carregamento de perfil) e **cache LRU de 64 perfis** em memória para revisitas instantâneas (`0 ms`).
  - Badges de contagem nos 10 separadores (modo compacto e ultra-compacto automático em terminais estreitos `80×24`), papel BASE dominante (incluindo entidades só com anúncios), período BASE dinâmico por intervalos reais, `Scrollbar` com altura exata (`Paragraph::line_count`), atalhos `g`/`G`/`Home`/`End`/`PgUp`/`PgDn`, modal de ajuda `?`, exportação segura sem sobrescrever ficheiros (`e`/`c`/`r`), e micro-barras Unicode (`█░`/`━┃─`) preservando percentagens reais acima de `100%` ou negativas.
- **CLI (`format.rs`):**
  - Cores ANSI conscientes de TTY e `NO_COLOR` (zero crates extra), divisórias Unicode finas (`━`/`─`), larguras de colunas dinâmicas para valores de milhares de milhões, formatação pt-PT unificada, sanitização CP1252 e tabela `nifrs compare` verdadeiramente lado-a-lado para 2–4 NIFs (com destaque do maior valor por linha).

## [0.8.0] — 2026-12-26

### Adicionado
- **Indicadores objetivos de contratação pública (Portal BASE — 100% compatível com snapshots `v1`–`v8`, sem alteração de esquema):**
  - Deteção factual de **ajustes diretos sucessivos** abaixo do limiar CCP (`20 000 €` bens/serviços; `30 000 €` empreitadas; excluindo critérios materiais) entre o mesmo par adjudicante↔adjudicatário no mesmo ano civil cuja soma ultrapassa esse limiar.
  - Identificação de **modificações contratuais com derrapagem relevante** (`Δ preço ≥ +25%` ou `Δ prazo ≥ +180 dias`, utilizando o último valor alterado por contrato sem dupla contagem).
  - Estatísticas de **concursos públicos com concorrente único** (`num_concorrentes = 1`) separadas por papel (adjudicatário vs. adjudicante) e **alertas factuais de concentração elevada** (`≥ 70%` do valor num único parceiro com `≥ 3` contratos).
  - Integrado no bloco `analise.indicadores_contratacao` em CLI (`nifrs <NIF>`, `nifrs analyze`), TUI (separador **`Análise`**), API HTTP, MCP e Web UI (zero novos separadores).
- **Dossiê / Relatório exportável por NIF (`nifrs-core::report`):**
  - Novo subcomando `nifrs report <NIF> [--format md|html] [--limit 15] [-o ficheiro]` que gera um relatório completo em **Markdown** (GFM) ou **HTML autónomo imprimível em PDF** (`@media print`, escape XSS rigoroso e zero dependências externas).
  - Novo endpoint HTTP `GET /api/v1/entities/{nif}/report?format=html|md&limit=15` (com `Content-Disposition`, `X-Content-Type-Options: nosniff` e `CSP`), 8.ª ferramenta MCP `generate_entity_report` e botões **"Relatório PDF/HTML"** e **"Relatório MD"** na Web UI.
- **Análise agregada por Setor (CAE) e Concelho/Sede:**
  - Novos subcomandos `nifrs sector [CAE] [--top 15]` e `nifrs region [CONCELHO] [--top 15]` (sem argumento listam os maiores setores/concelhos; com argumento agregam todas as fontes oficiais, top entidades, benchmark oficial BPstat por setor e Finanças Municipais INE por concelho, agrupando sedes sem acentos/maiúsculas).
  - Novos endpoints HTTP (`GET /api/v1/sectors`, `/api/v1/sectors/{cae}`, `/api/v1/regions`, `/api/v1/regions/{sede}`), 9.ª e 10.ª ferramentas MCP (`sector_summary` e `region_summary`) e modo **`Setores & Concelhos`** na Web UI (`/ui` + GitHub Pages).

## [0.7.0] — 2026-12-26

### Adicionado
- **6 novas fontes e funcionalidades oficiais gratuitas (esquema SQLite `v8`, 100% retrocompatível com `v1`–`v7`):**
  - **EU Financial Transparency System — EU FTS (`2019–2025` em `data-latest`; `2007–2025` em `data-full`, Comissão Europeia, `CC BY 4.0`):** ingestão em *streaming* RFC 4180 (filtrando `Beneficiary country = Portugal` + `parse_collective_nif` com prioridade `VAT` → `Main registration` + redação RGPD segura para IDs europeus `101xxxxxx`). Novo separador **`Fundos UE`** (único separador adicionado nesta versão) na TUI (`ratatui`, 10 separadores `1–9, 0`) e Web UI, ranking `top eu-fts`, filtro `search --fonte eu-fts`, co-beneficiários EU FTS em consórcios na **`Análise`**, `compare`, `batch`, CSV export, API HTTP e MCP.
  - **AT — Entidades Autorizadas à Consignação de IRS/IVA (`2015–2025`, Portal das Finanças):** ingestão de `.xls` (`2015`) e `.xlsx` (`2016–2025`) com validação `parse_collective_nif` e redação RGPD em texto livre. Integrado contextualmente como badge no cabeçalho e bloco compacto no **Resumo** (sem separador próprio) + `search --fonte consignacao`.
  - **GLEIF — Global Legal Entity Identifier (`Level 1` + `Level 2` + `BIC-LEI`, `CC0`):** ingestão em *streaming* de 1 passe diretamente dos ficheiros *Golden Copy* (`.csv.zip`, sem descomprimir os 4,9 GB do `lei2` para disco, < 100 MB RAM). Código LEI, estado legal, forma jurídica (`ELF`), BIC e morada legal no cabeçalho/Resumo; árvore de **Grupo Económico (GLEIF Level 2)** (empresa-mãe direta/última, subsidiárias PT e estrangeiras, fundos e sucursais) integrada no separador **`Análise`**, com proteção RGPD (`SOLE_PROPRIETOR` PT e estrangeiros excluídos).
  - **EU VIES — Validação de IVA Intracomunitário (*on-demand*, 100% *opt-in*):** consulta em tempo real à API REST oficial da Comissão Europeia (**nunca** persiste no SQLite; valida primeiro via `parse_collective_nif` e distingue `valid`, `invalid` e `unavailable`). Disponível via `nifrs <NIF> --vies`, `GET /api/v1/entities/{nif}/vies` (com cache TTL e semáforo de concorrência), 7.ª ferramenta MCP `validate_vat_vies` e botão **"Validar IVA UE"** na Web UI.
  - **Banco de Portugal — BPstat Central de Balanços (Domain 169, `2006–2025`):** benchmarks financeiros setoriais oficiais (Margem EBITDA, Autonomia Financeira, ROE, Endividamento, Peso dos Gastos com Pessoal, Margem Líquida, VN médio por empresa, prazos médios) cruzados automaticamente por **CAE** (incluindo correção de normalização de CAEs de 4 dígitos) e comparados com a **Média Nacional SNF** no separador **`Análise`**.
  - **INE — Finanças Municipais (`2021–2025`, NUTS 2024, `cc-by`):** execução orçamental das 308 câmaras municipais portuguesas (receitas, despesas, IMI/IMT/IUC/Derrama, % receitas próprias, % despesas com pessoal, rácio rec./desp. não financeiras e receita por habitante) cruzada de forma determinística via tabela auditada de 308 códigos DICO→NIPC, visível exclusivamente para entidades municipais no **Resumo** e **`Análise`** (zero ruído nas empresas privadas) + `search --fonte municipios`.
- **Cache condicional e fallback resiliente na sincronização:** sidecar `.meta` em JSON (`ETag` + `Last-Modified` + `Content-Length`, retrocompatível com `.meta` legado), rejeição de downloads de 0 bytes e fallback automático para a cache local caso um portal secundário externo falhe temporariamente.

## [0.6.0] — 2026-12-25

### Adicionado
- **Sinais analíticos de contratação pública (Portal BASE) & Rede de Parceiros (100% compatível com snapshots `v1`–`v5`, sem rebuild):**
  - **Indicadores de contratação por papel (Adjudicatário e Adjudicante):** distribuição de contratos e valor por tipo de procedimento (`Ajuste direto`, `Consulta prévia`, `Concursos`), variação média vs. preço base (`%`), médias de concorrentes e convidados, taxa de contratos modificados, contratos ecológicos, regimes especiais e concentração de clientes/fornecedores (`Top-1 %` e `Top-3 %` calculado por união exata de contratos sem dupla contagem em consórcios).
  - **Rede de parceiros:** principais compradores e fornecedores no Portal BASE, principais parceiros recorrentes em consórcios (PRR filtrando estritamente `Beneficiário Final` + PT2030 + PT2020/MAR2020) e principais concedentes em subvenções IGF.
  - **CLI:** novo comando `nifrs analyze <NIF> [--top 10] [--json]` e resumo analítico no perfil `nifrs <NIF>`.
  - **API HTTP:** novo endpoint `GET /api/v1/entities/{nif}/analytics?top=10` + inclusão do bloco `analise` em `GET /api/v1/entities/{nif}`.
  - **MCP:** 6.ª ferramenta `analyze_entity` (`nif`, `top` opcional `1..=50`).
  - **TUI (`ratatui`):** novo 9.º separador `8 Análise` (`9 Fontes`, teclas `1–9`).
  - **Web UI (`/ui` + GitHub Pages):** novo separador `Análise` (`1–9`) com cartões de indicadores e tabelas interativas de parceiros clicáveis para navegar diretamente para o perfil de cada entidade.

## [0.5.0] — 2026-12-25

### Adicionado
- **9.ª fonte oficial — Portal BASE: Anúncios de Contratação Pública (`2012–2026`, IMPIC, `other-pd`):**
  - Nova tabela `base_anuncios` (`schema_version = 5`), ingestão em *streaming* JSON (`anuncios<ANO>.json`), filtro RGPD estrito em `nifEntidade`, mascaração `[NIF-RGPD]` em texto livre, deduplicação de `tiposContrato`/`CPVs` e validação de URLs (`http://`/`https://`).
  - Integrado no perfil de entidade (CLI, TUI, MCP, API HTTP, Web UI com ligação direta ao Diário da República e exportação CSV), bem como em rankings (`nifrs top base-anuncios`).
- **Comparação lado-a-lado de entidades (`nifrs compare`):**
  - CLI (`nifrs compare <NIF1> <NIF2> [...]`), API HTTP (`GET /api/v1/compare?nifs=...`), 5.ª ferramenta MCP (`compare_entities`) e vista interativa **Comparação** na Web UI (`/ui` + GitHub Pages).
- **Enriquecimento em lote (`nifrs batch`):**
  - Lê NIFs de ficheiro `.txt`/`.csv` (com deteção automática de coluna `nif`/`nipc`) ou `stdin` e devolve `csv` (com proteção CWE-1236), `table` ou `json` com totais das 9 fontes e mascaração RGPD (`[NIF-RGPD]`).
- **Pesquisa avançada com filtros (`nifrs search`):**
  - Novos filtros `--sede` (tolerante a acentos), `--cae`, `--pme`, `--startup` e `--fonte` (`prr`, `pt2030`, `pt2020`, `base`, `base-mod`, `base-anuncios`, `igf`, `bf`, `startup`) — suporta pesquisa apenas por filtros sem termo textual, na CLI, API HTTP (`GET /api/v1/search`) e MCP (`search_entities`).
- **Web UI com Rankings interativos e Comparação:**
  - Novo seletor de modos **Entidades | Rankings | Comparação** em `site/index.html`, funcional tanto contra `nifrs serve` como em modo demonstração offline (GitHub Pages).
- **Suporte Windows nos binários pré-compilados:**
  - Novo target `x86_64-pc-windows-msvc` (`.zip` com `nifrs.exe`) em `.github/workflows/release.yml` e `crates/nifrs-cli/build.rs` para embutir `site/*` de forma portátil em Windows, Linux, macOS e `crates.io`.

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
