# Roadmap & Produto — `nifrs`

> Checklist viva para orientar o desenvolvimento do `nifrs` até estar completo.

## Decisões fechadas

- **Nome:** `nifrs`
- **Linguagem:** 100% Rust (Cargo workspace: `nifrs-core` + `nifrs-cli`)
- **Base de dados local:** SQLite com FTS5 + distribuição comprimida com Zstandard (`.zst`)
- **Licença do código:** `MIT OR Apache-2.0`
- **Privacidade / RGPD:** incluir apenas **pessoas coletivas e entidades públicas** (excluir NIFs de pessoas singulares / ENI)
- **Âmbito inicial do Portal BASE:** compacto (`2024–2026`) no MVP, expandindo para o histórico completo (`2012–2026`) numa fase posterior
- **Custo de operação:** 0,00 € (GitHub Actions + GitHub Releases em repositório público, nunca versionar dados no Git)

---

## Fase 0 — Descoberta e validação das fontes (`dados.gov.pt`)

- [x] Consultar a API do `dados.gov.pt` (com TLS 1.2 explícito) para catalogar os IDs/URLs permanentes das 6 fontes — ver [docs/phase0-fontes.md](./docs/phase0-fontes.md)
- [x] Verificar e documentar a **licença exata** de cada um dos 6 datasets (`cc-by`, `other-pd`, `other-at` e `notspecified`)
- [x] Inspecionar cabeçalhos, tipos e chaves relacionais reais de todos os ficheiros:
  - [x] PT2030 (Operações + Entidades — 100% correspondência, 0 órfãos)
  - [x] PT2020 + MAR2020 (Beneficiários + Operações + Regionalizadas — esquema unificado entre PT2020 e MAR2020)
  - [x] PRR (Projetos + Entidades + Contratualização + Contratos Públicos com `cd_base_gov`)
  - [x] Portal BASE (`entidades.json` com totais históricos + `contratos2024..2026.zip` em JSON *streaming*)
  - [x] Subvenções & Doações IGF (`2020–2025.ods` com cabeçalho de 2 linhas após notas)
  - [x] Estatuto Startup Portugal (`.json`, 688 registos)
- [x] Validar se o `dados.gov.pt` responde normalmente a partir dos runners do GitHub Actions (`ubuntu-latest`) — **validado (run `51594096697`)**: a firewall do `dados.gov.pt` descarta ligações dos datacenters Azure usados pelos runners públicos da GitHub; o mesmo binário funciona sem falhas a partir de Portugal → publicação movida para `./scripts/publish-snapshot.sh` (ou runner `self-hosted` em PT/UE) mantendo custo 0,00 € e GitHub Releases (`data-latest`)
- [x] Medir tamanho em disco e RAM do SQLite (e `.sqlite.zst`) — medido em MacBook Pro 2014 i5: `697.4 MB` SQLite → `116.0 MB` `.sqlite.zst` em `1m35s` (233.477 entidades, 2.038.527 registos, 603.382 filtrados RGPD, 0 órfãos)

---

## v0.1 — MVP (`core` + Ingestão + CLI + MCP)

### Núcleo (`nifrs-core`)
- [x] Normalização e validação de NIF português (9 dígitos, limpeza de espaços/prefixo `PT`, dígito de controlo Mod 11)
- [x] Filtro rigoroso de pessoas coletivas e entidades públicas (excluir prefixos de pessoas singulares/ENI)
- [x] Esquema SQLite relacional em 3 camadas:
  - [x] Camada canónica: `entidades`, `entidade_nomes` + índice `FTS5` (pesquisa por nome tolerante a acentos/maiúsculas)
  - [x] Camada por fonte: PRR, PT2030, PT2020/MAR2020, Portal BASE (com `base_contrato_partes` para adjudicante/adjudicatário/consórcios), Subvenções IGF e Startup Portugal
  - [x] Camada de proveniência: `fontes_sync` (URL oficial, data de atualização, SHA-256, contagem de registos, licença)
- [x] Prevenção explícita de dupla contagem em consórcios (distinguir valor da entidade vs. valor total do projeto)
- [x] `LEFT JOIN` nas relações entre ficheiros + relatório de integridade/registos órfãos na ingestão

### Ingestão e sincronização
- [x] Cliente HTTP em Rust com suporte explícito a TLS 1.2 (`keep-alive` + *retries* exponenciais)
- [x] Pipeline de ingestão em *streaming* / baixo consumo de RAM (`.xlsx` com fallback de cabeçalho ZIP, `.ods` via `quick-xml`, `.json` + `.zip` via `serde_json` streaming)
- [x] Modo direto local: `nifrs build --from-source`
- [x] Compressão `nifrs.sqlite.zst` + geração de `manifest.json` (versão, datas, SHA-256, licenças)
- [x] Modo snapshot rápido: `nifrs update` (descarrega e verifica o snapshot da GitHub Release `data-latest`)

### Interfaces v0.1 (`nifrs-cli`)
- [x] Consulta por NIF: `nifrs <NIF>` (resumo legível no terminal + flag `--json`)
- [x] Pesquisa por nome: `nifrs search <termo>` (via FTS5 + `--json`)
- [x] Comando de estado/fontes: `nifrs status` (mostra data, versão e atribuição de cada fonte local)
- [x] Servidor MCP via `stdio`: `nifrs mcp`
  - [x] Ferramenta MCP `lookup_nif`
  - [x] Ferramenta MCP `search_entities`
  - [x] Ferramenta MCP `data_sources_status`

### Automação (GitHub Actions)
- [x] Workflow de CI (`cargo fmt --check`, `cargo clippy`, `cargo test`)
- [x] Atualização incremental com temporizadores locais ou execução manual num runner próprio. A publicação compara as entradas com o manifesto anterior antes de construir a base.

---

## v0.2 — TUI Interativa

- [x] Interface terminal com `ratatui` (`nifrs tui [pesquisa]`)
- [x] Barra de pesquisa incremental por nome ou NIF (pesquisa ao digitar em ~2 ms via FTS5)
- [x] Vista de detalhe por entidade com 7 separadores (`1 Resumo`, `2 PRR`, `3 PT2030`, `4 PT2020`, `5 BASE`, `6 IGF`, `7 Fontes`)
- [x] Destaque visual para consórcios (`[CONSÓRCIO]` com valor da entidade vs. valor global do projeto) e alternância de papel no Portal BASE (`a`: adjudicatário vs. adjudicante)
- [x] Atalhos de teclado (`/`, `↑/↓`/`j/k`, `Enter`, `1–7`/`←/→`, `PgUp/PgDn`, `q`) e exportação rápida para JSON (`e`) e CSV (`c`) a partir da TUI

---

## v0.3 — Expansão de Dados, Distribuição e Interfaces Adicionais

- [x] Histórico completo do Portal BASE (`2012–2026`) — medido em MacBook Pro 2014 i5: `2,08 GB` SQLite → `359,2 MB` `.sqlite.zst` (4.737.679 registos, 38 recursos, 0 órfãos); publicado como variante `data-full` acessível via `nifrs update --full`, mantendo `data-latest` compacto (`186,9 MB`)
- [x] API HTTP local / *self-hosted*: `nifrs serve` (com `axum` + CORS: `/health`, `/api/v1/status`, `/api/v1/entities/{nif}`, `/api/v1/search`)
- [x] Cross-compilation e publicação automática de binários pré-compilados nas GitHub Releases (Linux `x86_64`/`aarch64`, macOS Apple Silicon/Intel) em `.github/workflows/release.yml`
- [x] Preparação de empacotamento para `crates.io` (`nifrs-core` + `nifrs-cli`), Arch/AUR (`contrib/aur/PKGBUILD`) e Homebrew (`contrib/homebrew/nifrs.rb`)
- [x] Explorar novas fontes oficiais no `dados.gov.pt` — catálogo e avaliação documentados em [docs/novas-fontes.md](./docs/novas-fontes.md) (Modificações Contratuais e Anúncios do Portal BASE identificados como próximos candidatos fortes; IFAP apenas tem camadas WMS/WFS sem NIF tabular)
- [x] **7.ª fonte oficial — Benefícios Fiscais da Autoridade Tributária (AT)** (`Art.º 15.º-A do EBF`, `cc-by`): ingestão em *streaming XML* dos 8 impostos (`IRC`, `IEC`, `ISV`, `IMT`, `IS`, `IUC`, `IVA`, `IMI`), `RETGS` e correção Art.º 92.º do CIRC (`2019–2025` por omissão; `--bf-years` suporta `2015–2025`), catálogo normalizado em SQLite (`schema_version = 2`), integrado em CLI, TUI (8 separadores), MCP, `serve` e Web UI (`/ui` + GitHub Pages)
- [x] **8.ª fonte oficial — Portal BASE: Modificações Contratuais (`2012–2026`, `other-pd`):** tabela `base_modificacoes` (`schema_version = 3`), derrapagens líquidas de preço e prazo sem dupla contagem, integrado em CLI, TUI, MCP, `serve`, Web UI e exportação CSV completa
- [x] **Consultas analíticas e rankings (`v0.4.0`):** `nifrs top <fonte>`, `GET /api/v1/rankings` e ferramenta MCP `top_entities` com filtros por ano, imposto, papel, sede, CAE, PME e Startup
- [x] Página web estática gratuita no GitHub Pages (`site/index.html` + `.github/workflows/pages.yml` com modo demo + ligação direta a `nifrs serve`) e interface web offline embutida em `nifrs serve` (`GET /ui`)
- [x] Timer `systemd --user` semanal (`contrib/systemd/` + `scripts/install-systemd-timer.sh`) para manter `data-latest` atualizado automaticamente a custo 0,00 €

---

## v0.5 — 9.ª Fonte, Análise Avançada, Web UI Interativa e Windows

- [x] **Esquema `v4` (`v0.4.1`) — Campos analíticos Nível 1:** `preco_base`, `num_concorrentes`, `num_convidados`, `fundamento_ajuste_direto`, `regime`, `ecologico`, `subcontratados`, `cofinanciamento_pct`, `nota_candidatura`, `pt2020_regionalizadas`/`mar2020_regionalizadas`, enriquecimento de `sede` via `NUTsDesc` do BASE e redação RGPD em texto livre
- [x] **9.ª fonte oficial — Portal BASE: Anúncios (`2012–2026`, IMPIC, `other-pd`):** tabela `base_anuncios` (`schema_version = 5`), ingestão streaming JSON, exposição em CLI, TUI, CSV, MCP, HTTP, Web UI e ranking `base-anuncios`
- [x] **Comparação de entidades (`nifrs compare`):** CLI, `GET /api/v1/compare`, ferramenta MCP `compare_entities` e vista **Comparação** na Web UI
- [x] **Enriquecimento em lote (`nifrs batch`) + pesquisa com filtros (`nifrs search`):** leitura de `.txt`/`.csv`/`stdin` (saída `csv`/`table`/`json` com mascaração RGPD) e filtros `--sede`, `--cae`, `--pme`, `--startup` e `--fonte` em CLI, HTTP e MCP
- [x] **Web UI com Rankings interativos:** separador **Rankings** ligado a `GET /api/v1/rankings` (e cálculo local em modo demonstração)
- [x] **Suporte Windows (`x86_64-pc-windows-msvc`):** empacotamento `.zip` em `.github/workflows/release.yml` e `build.rs` portátil sem dependência de symlinks

---

## v0.6 — Sinais Analíticos de Contratação & Rede de Parceiros

- [x] **Indicadores analíticos Portal BASE (`EntityAnalytics`):** `%` de ajuste direto / consulta prévia / concurso (em contagem e valor), variação média vs. preço base, médias de concorrentes/convidados, taxa de modificações, contratos ecológicos e concentração `Top-1` / `Top-3` (sem dupla contagem em consórcios)
- [x] **Rede de parceiros multi-fonte:** top compradores e fornecedores no Portal BASE, co-beneficiários recorrentes em consórcios (PRR `Beneficiário Final`, PT2030, PT2020/MAR2020) e principais concedentes IGF
- [x] **Interfaces completas (zero alteração de schema SQLite):** `nifrs analyze <NIF> [--top N]`, `GET /api/v1/entities/{nif}/analytics`, 6.ª ferramenta MCP `analyze_entity`, 9.º separador `Análise` na TUI (`ratatui`) e na Web UI (`/ui` + GitHub Pages) com navegação clicável entre parceiros

---

## v0.7 — Fundos Europeus Diretos, Setor Social, GLEIF, EU VIES, BPstat & Finanças Municipais

- [x] **EU FTS (`2019–2025` / `2007–2025`, `CC BY 4.0`):** fundos europeus de gestão direta (Horizonte Europa, Horizonte 2020, Erasmus+, CEF, LIFE, Digital Europe) com novo separador `Fundos UE` na TUI e Web UI, ranking `top eu-fts`, co-beneficiários em consórcios e filtro `search --fonte eu-fts`
- [x] **AT Consignação IRS/IVA (`2015–2025`):** badge no cabeçalho e bloco compacto no Resumo (sem separador próprio) + `search --fonte consignacao`
- [x] **GLEIF (`Level 1` + `Level 2` + `BIC-LEI`, `CC0`):** ingestão 1-passe em streaming do *Golden Copy*, LEI/morada legal/estado/BIC no cabeçalho/Resumo e árvore de **Grupo Económico** no separador `Análise`
- [x] **EU VIES (*on-demand*, 100% *opt-in*):** validação de IVA intracomunitário em tempo real (`nifrs <NIF> --vies`, `GET /api/v1/entities/{nif}/vies`, ferramenta MCP `validate_vat_vies`, botão **"Validar IVA UE"** na Web UI) — nunca persiste no SQLite
- [x] **Banco de Portugal — BPstat (Domain 169):** bloco **"Benchmark do Setor (Banco de Portugal · CAE)"** no separador `Análise` (com comparação frente à Média Nacional SNF e normalização de CAEs de 4 dígitos)
- [x] **INE — Finanças Municipais (`2021–2025`, NUTS 2024, `cc-by`):** execução orçamental dos 308 municípios (tabela estática auditada DICO→NIPC) visível exclusivamente em entidades municipais no Resumo e `Análise` + `search --fonte municipios`
- [x] **Cache condicional (`ETag` + `Last-Modified` + `Content-Length`) e fallback resiliente** para reutilizar a cache local se um portal secundário externo falhar temporariamente

---

## v0.8 — Inteligência de Contratação, Relatórios Exportáveis & Agregação Setorial/Territorial

- [x] **Indicadores objetivos de contratação pública (Portal BASE, zero alteração de esquema SQLite):** deteção factual de ajustes diretos sucessivos abaixo dos limiares CCP cuja soma anual os ultrapassa (`20 000 €` bens/serviços; `30 000 €` empreitadas; excluindo critérios materiais), modificações com derrapagem relevante (`Δ preço ≥ +25%` ou `Δ prazo ≥ +180d`), concursos públicos com `1` concorrente e concentrações elevadas (`≥ 70%`) — integrado no separador **`Análise`** (CLI, TUI, API HTTP, MCP e Web UI)
- [x] **Dossiê / Relatório exportável por NIF (`nifrs report <NIF> --format md|html`):** gera dossiê completo em Markdown ou HTML autónomo imprimível em PDF (`@media print`, escape XSS rigoroso) na CLI, `GET /api/v1/entities/{nif}/report`, MCP `generate_entity_report` e botões na Web UI
- [x] **Análise agregada por Setor (CAE) e Concelho (`nifrs sector` / `nifrs region`):** agregação multi-fonte de entidades, contratação BASE, fundos PRR/PT2030/EU FTS, benefícios fiscais AT, subvenções IGF, benchmark setorial BPstat e Finanças Municipais INE em CLI, API HTTP (`/api/v1/sectors`, `/api/v1/regions`), MCP (`sector_summary`, `region_summary`) e modo **`Setores & Concelhos`** na Web UI

---

## v0.9 — Performance Core/SQLite/HTTP & Redesign Editorial (Web UI, Relatório A4, TUI e CLI)

- [x] **Performance SQLite `v9`, queries e pool/cache HTTP (PR #10):** índices compostos + `entidades.sede_fold` (100% retrocompatível com `v1`–`v8`), `PRAGMA`s de leitura/cache/mmap, consolidação `aggregate_cohort` numa única passagem, `DbPool` read-only persistente e `ResponseCache` com invalidação automática por fingerprint (`sector 62`: **3,98s → 162ms** frio / **0,6ms** cache; `region Lisboa`: **4,12s → 481ms** / **0,6ms**)
- [x] **Redesign editorial Web UI & Relatório HTML/PDF A4 (PR #11):** layout Desktop & Mobile 390px sem quebras/overflow, Tema Claro/Escuro, Hero KPI Strip, badges nas 10 abas, micro-visualizações SVG/CSS puras 100% offline/CSP-safe (mix BASE, BPstat vs. SNF, Finanças Municipais INE Receitas vs. Despesas + impostos), paginação A4 limpa sem páginas vazias e remoção de `<tr>` residual em Markdown
- [x] **Polimento TUI (`ratatui`) & CLI (`format.rs`):** pesquisa TUI com debounce de 120 ms + cache LRU de 64 perfis, `Scrollbar`, atalhos `g`/`G`/`PgUp`/`PgDn`/`?`/`r` (relatório HTML/PDF), micro-barras Unicode, cores ANSI conscientes de TTY/`NO_COLOR`, larguras dinâmicas para valores de mil milhões e tabela `compare` lado-a-lado para 2–4 NIFs

---

## v0.10 — Indicadores do INE, contratação pública e fichas de entidades

- [x] Estatísticas nacionais por CAE Rev. 3 disponíveis offline, consulta opcional do CAE Rev. 4 por NIF e conversão de códigos entre as duas revisões.
- [x] Pesquisa por CPV e análise dos convites por procedimento do Portal BASE.
- [x] Formas jurídicas e datas de criação da GLEIF, ligação de freguesias a municípios e correções na atribuição de CAE, sede e estatuto PME.

---

## v0.11 — Desempenho das consultas e construção das bases

- [x] Cálculo dos totais e da análise de contratos BASE numa só leitura, com deduplicação por contrato, NIF e papel.
- [x] Rankings BASE por ano e por papel pré-calculados no esquema v11, com leitura das bases anteriores.
- [x] Compressão gzip e partilha de consultas simultâneas na API HTTP. A interface de terminal só redesenha o ecrã quando há alterações.
- [x] Criação de índices após a importação e compressão Zstandard em paralelo com o cálculo do SHA-256.

---

## v0.11.1 — Atualização e validação dos dados

- [x] Descoberta dos anos disponíveis para BASE, IGF, benefícios fiscais, EU FTS e consignação, com seleção manual opcional.
- [x] Comparação das entradas com o manifesto anterior antes de importar e comprimir.
- [x] Alertas de antiguidade e perda de cobertura, validação da base e reposição dos anexos anteriores em caso de falha.
- [x] [Comparação reproduzível de 12 consultas](docs/automacao.md#comparar-versões) na mesma base SQLite.

---

## v0.12.0 — Acompanhamento, indicadores e compatibilidade

- [x] Diagnóstico local, avisos de antiguidade e preservação da variante selecionada na sincronização automática.
- [x] Medições de regressão na validação de versões e otimizações nos contratos BASE e nos rankings IGF.
- [x] Acompanhamento privado de entidades e registo das alterações entre edições.
- [x] Evolução anual dos contratos, prazos de assinatura e [importação local opcional de cinco fontes](docs/indicadores.md).
- [x] Favoritos e consultas recentes na Web, evolução da cobertura, navegação entre parceiros, comparação visual e exportações HTML e Markdown.
- [x] [OpenAPI, novas ferramentas MCP e verificação das interfaces](docs/compatibilidade.md).
- [x] Geração de manifestos locais de instalação para Windows.

## v0.12.1 — Estabilidade e desempenho

- [x] Reduzir o trabalho nas consultas BASE com muitos contratos e testar compras conjuntas com participantes duplicados.
- [x] Medir o pico de memória e o tempo de construção offline, ler as maiores folhas do PRR por linha e compactar diretamente para um novo ficheiro.
- [x] Testar a recuperação perante erros de importação, cópias incompletas, manifestos incoerentes e pacotes truncados.
- [x] Verificar as bases das duas variantes nos temporizadores, mesmo quando as fontes não mudam.

## v0.13.0 — Indicadores públicos e qualidade dos dados

- [x] Distribuir [atos e requisições da ACSS, participações no CORDIS e referências do TED](docs/indicadores.md) nas duas variantes, com atribuição e proveniência.
- [x] Integrar a atualização no processo de publicação e verificar cada edição antes de substituir os pacotes.
- [x] Medir e apresentar a correspondência dos NIF por fonte e detetar quebras de cobertura.
- [x] [Estudar os dados públicos do SIOE da DGAEP](docs/dgaep.md) para classificar entidades e identificar a sua integração orgânica.

## v0.13.1 — Recuperação e compatibilidade

- [x] [Retomar a publicação de uma edição validada](docs/automacao.md#validações-e-recuperação) após uma interrupção e testar cada fase da troca dos anexos.
- [x] Repetir transferências após falhas transitórias e proteger os ficheiros locais quando falha a instalação.
- [x] Medir duas consultas de indicadores, com e sem correspondências nas três fontes públicas.
- [x] Testar a atualização a partir das versões 0.10.0, 0.11.0, 0.11.1, 0.12.0, 0.12.1 e 0.13.0.
- [x] Simular a passagem de 2026 para 2027 e a chegada separada dos novos ficheiros nas duas variantes.

## v0.14.0 — Alertas e histórico local

- [x] Distinguir adjudicações, compras, alterações de contratos e modificações publicadas no BASE.
- [x] Comparar os indicadores públicos da ACSS, do CORDIS e do TED sem avisos retroativos na migração.
- [x] Disponibilizar [resumos por entidade e notificações locais opcionais](docs/acompanhamento.md).
- [x] Consultar o histórico na Web em sessão privada de leitura e testar o isolamento face à API pública.

## v0.14.1 — Entrega e recuperação de avisos

- [x] [Separar a entrega dos avisos](docs/acompanhamento.md#entregar-avisos-sem-atualizar-a-base) da importação dos dados e testar a passagem de domingo para segunda-feira em UTC.
- [x] Testar o envio aos serviços nativos de Linux, macOS e Windows.
- [x] [Medir a sincronização e o resumo](docs/automacao.md#desempenho-do-acompanhamento) para 100, 1 000 e 10 000 entidades.
- [x] Testar o histórico em Chrome, incluindo filtros e a abertura da ligação privada num separador já aberto.
- [x] Interromper processos durante a escrita e a entrega, reabrir o histórico e verificar as alterações e os avisos pendentes.

## v0.15.0 — Painel privado de acompanhamento

- [x] [Gerir entidades e avisos no navegador](docs/acompanhamento.md#histórico-privado-na-web) com uma opção explícita de edição.
- [x] Filtrar por entidade, período, fonte, alteração e montante antes da paginação.
- [x] Mostrar a evolução das alterações em contratos e financiamentos e as cinco fontes mais frequentes.
- [x] Definir mínimos por entidade para novos avisos e preservar o histórico completo.
- [x] Exportar o resumo filtrado em CSV e HTML e testar os dois modos em Chrome.

## v0.15.1 — Qualidade dos nomes e do CAE

- [x] Reparar entidades HTML e acentos corrompidos na importação.
- [x] Substituir nomes cortados na origem quando outro registo do mesmo NIF o confirma.
- [x] Identificar o CAE como indicação do PRR, depois de comparar uma amostra com o INE.
- [x] Verificar a codificação dos nomes antes de publicar cada base.
- [x] Terminar sem erro interno quando o leitor fecha o pipe.

## v0.16.0 — Relações e comparação

- [x] [Explorar a rede de relações na Web](docs/mercado.md#rede-de-relações), com expansão, filtros por tipo, teclado e tabela equivalente.
- [x] Mostrar a concentração por ano e por papel, coerente com a análise existente.
- [x] Comparar entidades pela categoria CPV e pelo valor dos contratos, sem depender do CAE.
- [x] Disponibilizar os mesmos dados na CLI, na API e no MCP e testar a rede em Chrome.

## v0.16.1 — Consolidação da comparação

- [x] Acelerar `market` com um índice dos campos necessários, mantendo as bases anteriores utilizáveis.
- [x] Incluir `market` nas consultas de referência de desempenho.
- [x] Acrescentar a concentração e a comparação aos relatórios HTML e Markdown.
- [x] Escolher a categoria inicial pelo valor e exigir pelo menos três contratos.

## v0.17.0 — Preparação dos formatos definitivos

- [x] Descrever na especificação todos os campos da API, da CLI e do MCP, [a partir dos tipos do programa](docs/compatibilidade.md#verificação).
- [x] Impedir a publicação de uma versão que retire campos, rotas ou ferramentas sem transição.
- [x] Uniformizar os [erros e as entidades sem registo](docs/compatibilidade.md#erros-e-entidades-sem-registo) nas três interfaces.
- [x] Passar os nomes de `indicators` para português, com os anteriores disponíveis até à v1.0.
- [x] [Reduzir o espaço](docs/automacao.md#espaço-em-disco) ocupado pela publicação da base completa e pelas compilações.

## v0.18.0 — Histórico dos avisos

- [x] Mostrar na CLI o [histórico de um aviso](docs/avisos.md) do Portugal 2030 ou do PRR e pesquisar avisos por texto.

## v0.19.0 — Avisos em todas as interfaces

- [x] Disponibilizar o [histórico dos avisos](docs/avisos.md#integrações) na API e no MCP, com as mesmas respostas da CLI.
- [x] Pesquisar e consultar avisos [na interface Web](docs/avisos.md#na-interface-web) e abri-los a partir da ficha de uma entidade.

## Preparação da v1.0

- [x] [Comparar os comandos e as opções da CLI](docs/compatibilidade.md#verificação) com a versão anterior antes de cada publicação.
- [ ] Retirar os nomes anteriores de `indicators` e publicar a regra de versões.

## Próximas validações

- [ ] Confirmar nos registos de 3 de janeiro de 2027 a primeira execução automática das duas variantes com as novas verificações.
- [x] [Rever as condições das cinco fontes opcionais](docs/reutilizacao.md) e identificar as condições de atribuição e as restrições de cada uma.
- [ ] Confirmar as condições de reutilização e um acesso repetível ao SIOE antes de integrar a DGAEP. Manter os indicadores de pagamentos da DGAL e de produtores da APA em consulta local até esclarecer as restrições.
- [x] [Testar instalação, execução e remoção com WinGet e Scoop](https://github.com/fabiocostagomes/nifrs/actions/runs/52103333026) em Windows x64.
- [ ] Manter os formatos da v0.17.0 sem alterações durante algumas semanas e recolher opiniões antes de declarar a versão 1.0.

## Distribuição e automação

- [x] **Homebrew Tap (`fabiocostagomes/homebrew-tap`):** repositório criado com `Formula/nifrs.rb` (`brew install fabiocostagomes/tap/nifrs`) e suporte `--push-tap` em [scripts/update-packaging-sums.sh](./scripts/update-packaging-sums.sh)
- [x] Publicar [`nifrs-core`](https://crates.io/crates/nifrs-core) e [`nifrs-cli`](https://crates.io/crates/nifrs-cli) no crates.io. Ver [guia de distribuição](docs/distribuicao.md#pacotes-rust).
- [ ] Publicar `nifrs-bin` no AUR com a chave SSH do mantenedor. Ver [guia de distribuição](docs/distribuicao.md).
- [x] **Automação de snapshots (`systemd --user`):** timer semanal `nifrs-sync.timer` (`data-latest`) + timer mensal `nifrs-sync-full.timer` (`data-full`) em [contrib/systemd/](./contrib/systemd/) via `./scripts/install-systemd-timer.sh --with-full`
