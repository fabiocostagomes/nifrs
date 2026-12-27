<p align="center">
  <img src="./assets/banner.svg" alt="nifrs — terminal open data Portugal" width="880" />
</p>

<p align="center">
  <a href="https://github.com/fabiocostagomes/nifrs/actions/workflows/ci.yml"><img src="https://github.com/fabiocostagomes/nifrs/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/fabiocostagomes/nifrs/releases/latest"><img src="https://img.shields.io/github/v/release/fabiocostagomes/nifrs?color=87e5c4&labelColor=121517" alt="Release" /></a>
  <a href="https://fabiocostagomes.github.io/nifrs/"><img src="https://img.shields.io/badge/demo-GitHub%20Pages-87e5c4?labelColor=121517" alt="Demo Web" /></a>
  <a href="./LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-87e5c4?labelColor=121517" alt="License" /></a>
</p>

<p align="center">
  <strong>Consulta instantânea e offline de dados abertos oficiais de Portugal (<code>dados.gov.pt</code>) por NIF ou nome de entidade.</strong><br />
  100% Rust · SQLite + FTS5 · CLI · TUI (<code>ratatui</code>) · MCP (<code>stdio</code>) · API HTTP + Web UI (<code>/ui</code>) · Custo 0 €
</p>

---

## Demo online

Experimenta a interface web minimalista (com dados reais de exemplo e ligação opcional ao teu `nifrs serve` local):
**https://fabiocostagomes.github.io/nifrs/**

## Fontes oficiais cruzadas (`dados.gov.pt`, AT, UE, GLEIF, BdP & INE)

| Fonte | Entidade Oficial | O que inclui |
| :--- | :--- | :--- |
| **PRR** | Recuperar Portugal | Projetos, entidades (separa *Beneficiário Final*, *Intermediário* e *Fornecedor*), contratualização, CAE, sede e ligação ao Portal BASE (`cd_base_gov`) |
| **PT2030** | AD&C | Operações e entidades com valores individuais por beneficiário em consórcios |
| **PT2020 + MAR2020** | AD&C | Operações aprovadas e quota proporcional por beneficiário |
| **Fundos UE (EU FTS)** | Comissão Europeia | Fundos europeus de gestão direta (`2019–2025` em `data-latest`; `2007–2025` em `--full`): Horizonte Europa, Horizonte 2020, Erasmus+, CEF, LIFE, Digital Europe (`CC BY 4.0`) |
| **Portal BASE** | IMPIC | Totais históricos acumulados de sempre + contratos detalhados (`2024–2026` no snapshot compacto; **`2012–2026`** em `--full`) como adjudicatário e adjudicante |
| **Portal BASE — Modificações** | IMPIC | Modificações contratuais (`2024–2026` em `data-latest`; **`2012–2026`** em `--full`), derrapagens líquidas de preço e prazo e adendas ligadas por `id_contrato` (`other-pd`) |
| **Portal BASE — Anúncios** | IMPIC | Anúncios de procedimentos de contratação pública (`2024–2026` em `data-latest`; **`2012–2026`** em `--full`), preço base, prazos de propostas e ligação ao Diário da República (`other-pd`) |
| **Subvenções & Doações** | IGF | Registos anuais de subvenções recebidas e concedidas (`2020–2025`) |
| **Benefícios Fiscais** | Autoridade Tributária (AT) | Benefícios fiscais declarados ao abrigo do Art.º 15.º-A do EBF (`2019–2025` por omissão; suporta `2015–2025`), discriminados nos 8 impostos (`IRC`, `IEC`, `ISV`, `IMT`, `IS`, `IUC`, `IVA`, `IMI`), `RETGS` e correção Art.º 92.º CIRC (`cc-by`) |
| **Consignação IRS/IVA** | Autoridade Tributária (AT) | Listagem oficial de entidades autorizadas a beneficiar da consignação de IRS/IVA (`2015–2025`) |
| **Estatuto Startup** | Startup Portugal / ARTE | Empresas reconhecidas com estatuto de Startup/Scaleup (Lei n.º 21/2023) |
| **GLEIF (LEI L1 + L2)** | GLEIF | Código LEI, morada legal, estado, forma jurídica (`ELF`), BIC e árvore de grupo económico (empresa-mãe direta/última e subsidiárias PT/estrangeiras, `CC0`) |
| **Central de Balanços** | Banco de Portugal (BPstat) | Benchmarks financeiros setoriais oficiais por **CAE** (Margem EBITDA, Autonomia Financeira, ROE, Endividamento, VN médio) comparados com a Média Nacional SNF |
| **Finanças Municipais** | INE / DGAL | Receitas, despesas, impostos municipais (`IMI`/`IMT`/`IUC`/`Derrama`), % receitas próprias, % pessoal e receita por habitante dos 308 municípios (`2021–2025`, `cc-by`) |
| **EU VIES (*opt-in*)** | Comissão Europeia | Validação de IVA intracomunitário em tempo real (`--vies` / `/vies` / MCP `validate_vat_vies` — nunca persiste no SQLite) |

## Instalação rápida

### Opção 1 — Homebrew (macOS & Linux)
```bash
brew install fabiocostagomes/tap/nifrs
nifrs update
```

### Opção 2 — Binário pré-compilado (Linux, macOS & Windows)
Descarrega o `.tar.gz` (Linux/macOS) ou `.zip` (Windows) da tua arquitetura em [Releases](https://github.com/fabiocostagomes/nifrs/releases/latest), coloca `nifrs` no teu `PATH` (ex.: `~/.local/bin/nifrs`) e obtém os dados:

```bash
# Snapshot compacto (~259 MB comprimido · BASE 2024–2026 + EU FTS 2019–2025 + AT BF/Consignação + GLEIF + BPstat + INE)
nifrs update

# Snapshot completo (~485 MB comprimido · 15 anos Portal BASE 2012–2026 + EU FTS 2007–2025 + AT BF/Consignação 2015–2025 + GLEIF + BPstat + INE)
nifrs update --full
```

### Opção 3 — Compilar a partir do código-fonte (Rust)
```bash
cargo build --release
ln -sf "$(pwd)/target/release/nifrs" ~/.local/bin/nifrs
```

### Modo 100% direto / reprodutível (sem usar GitHub Releases)
```bash
# Descarrega diretamente da API oficial do dados.gov.pt (TLS 1.2) e constrói o SQLite localmente
nifrs build --from-source
```

## Utilização

```bash
# Interface terminal interativa (TUI com 10 separadores, debounce + cache LRU, ajuda '?', micro-barras e export JSON/CSV/HTML)
nifrs tui
nifrs tui "agua fastio"

# Consulta direta por NIF (2–40 ms, 100% offline) e validação IVA UE opcional (--vies)
nifrs 500391670
nifrs 500100144 --vies
nifrs 500391670 --json

# Análise de contratação pública (BASE + indicadores objetivos), grupo económico (GLEIF), benchmark setorial (BdP) & rede de parceiros
nifrs analyze 500391670 --top 10

# Gerar dossiê exportável completo em Markdown ou HTML imprimível em PDF
nifrs report 504615947 --format html --output meo.html
nifrs report 500051070 --format md

# Análise agregada por Setor (CAE) e Concelho/Sede (sem argumento lista os maiores)
nifrs sector
nifrs sector 62 --top 10
nifrs region
nifrs region Lisboa --top 10

# Pesquisa full-text por nome (tolerante a acentos) e/ou filtros estruturados
nifrs search "agua fastio"
nifrs search --sede Lisboa --startup --fonte bf
nifrs search --fonte eu-fts --limit 15
nifrs search --fonte consignacao --sede Porto

# Comparação lado-a-lado de 2 a 10 entidades
nifrs compare 500391670 504615947 516010085

# Enriquecimento em lote (ficheiro .txt/.csv ou stdin → csv/table/json)
nifrs batch nifs.csv --format csv
printf "500391670\n504615947\n" | nifrs batch --format table

# Rankings agregados por fonte oficial com filtros
nifrs top bf --ano 2025 --imposto IRC --limit 15
nifrs top eu-fts --ano 2025 --limit 15
nifrs top base-mod --ano 2026 --limit 15
nifrs top base-anuncios --ano 2026 --limit 15
nifrs top prr --sede Lisboa --pme true --limit 10

# Proveniência, datas de atualização, licenças e integridade local
nifrs status
```

### Servidor MCP (`stdio`) para agentes de IA

O mesmo binário expõe as 10 ferramentas `lookup_nif`, `analyze_entity`, `generate_entity_report`, `sector_summary`, `region_summary`, `search_entities`, `compare_entities`, `top_entities`, `validate_vat_vies` (*opt-in* em tempo real) e `data_sources_status` sobre `stdio`:

```json
{
  "mcpServers": {
    "nifrs": {
      "command": "nifrs",
      "args": ["mcp"]
    }
  }
}
```

### API HTTP local + Interface Web offline (`axum`)

```bash
nifrs serve --host 127.0.0.1 --port 8080
```

Escuta **apenas em `127.0.0.1`** (local na tua máquina):
- `GET /ui` — interface web minimalista 100% offline (Entidades, Rankings, Comparação e Setores & Concelhos)
- `GET /health`
- `GET /api/v1/status`
- `GET /api/v1/entities/{nif}?limit=15`
- `GET /api/v1/entities/{nif}/analytics?top=10`
- `GET /api/v1/entities/{nif}/report?format=html|md&limit=15`
- `GET /api/v1/entities/{nif}/vies` *(validação IVA UE em tempo real, opt-in)*
- `GET /api/v1/sectors?limit=20` & `GET /api/v1/sectors/{cae}?top=15`
- `GET /api/v1/regions?limit=20` & `GET /api/v1/regions/{sede}?top=15`
- `GET /api/v1/search?q={termo}&sede={sede}&startup=true&limit=20`
- `GET /api/v1/rankings?fonte=bf&ano=2025&imposto=IRC&limit=20`
- `GET /api/v1/compare?nifs=500391670,504615947`

## Privacidade e RGPD

Por desenho, o `nifrs` destina-se exclusivamente a **pessoas coletivas e entidades públicas** (NIFs portugueses válidos iniciados por `5`, `6`, `71`/`72`/`77`/`78`/`79` e `90`/`91`/`98`/`99`). Todos os NIFs de pessoas singulares / Empresários em Nome Individual (`1`, `2`, `3`, `45`, `70`/`74`/`75`, `8`) são excluídos automaticamente na ingestão e rejeitados na consulta.

## Documentação e Roadmap

- [CHANGELOG.md](./CHANGELOG.md) — histórico de alterações por versão
- [ROADMAP.md](./ROADMAP.md) — estado das versões e checklist do produto
- [docs/phase0-fontes.md](./docs/phase0-fontes.md) — catálogo técnico, licenças e peculiaridades reais dos datasets
- [docs/novas-fontes.md](./docs/novas-fontes.md) — avaliação de fontes futuras no `dados.gov.pt`
- [contrib/aur/PKGBUILD](./contrib/aur/PKGBUILD) & [contrib/homebrew/nifrs.rb](./contrib/homebrew/nifrs.rb) — receitas de empacotamento Arch/AUR e Homebrew

## Licenças

- **Código:** licença dupla à tua escolha entre [MIT](./LICENSE-MIT) e [Apache-2.0](./LICENSE-APACHE).
- **Dados abertos:** mantêm integralmente as licenças originais das respetivas entidades públicas no `dados.gov.pt` e Portal das Finanças (AD&C, Recuperar Portugal, IMPIC, IGF, Autoridade Tributária e Aduaneira e Startup Portugal / ARTE), com atribuição e proveniência preservadas em `manifest.json` e `nifrs status`.
