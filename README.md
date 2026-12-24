# nifrs

Ferramenta open source em **100% Rust** para consultar informação pública oficial sobre **entidades coletivas e públicas em Portugal** a partir de um **NIF** ou nome, cruzando 6 conjuntos de dados abertos oficiais do portal [`dados.gov.pt`](https://dados.gov.pt).

## O que cruza

1. **PT2030** (AD&C) — Operações e Entidades PT2030 (com valores individuais por entidade em consórcios)
2. **PT2020 + MAR2020** (AD&C) — Operações e Beneficiários (quota proporcional por entidade)
3. **PRR** (Recuperar Portugal) — Projetos, Entidades (separando *Beneficiário Final*, *Intermediário* e *Fornecedor*), Contratualização e ligação a contratos do Portal BASE (`cd_base_gov`)
4. **Portal BASE** (IMPIC) — Totais históricos acumulados por entidade + contratos detalhados (`2024–2026` no MVP) como adjudicatário e adjudicante
5. **Subvenções & Doações** (IGF, 2020–2025) — Subvenções recebidas e concedidas
6. **Estatuto Startup Portugal** (Lei n.º 21/2023) — Empresas reconhecidas com estatuto de Startup/Scaleup

## Instalar ou compilar

### Opção 1 — Binário pré-compilado (Linux & macOS)
Descarrega o ficheiro `.tar.gz` da tua arquitetura em [Releases](https://github.com/fabiocostagomes/nifrs/releases/latest), extrai o executável `nifrs` para o teu `PATH` (ex.: `~/.local/bin/nifrs`) e corre `nifrs update`.

### Opção 2 — Compilar a partir do código-fonte (Rust)
```bash
cargo build --release
ln -sf "$(pwd)/target/release/nifrs" ~/.local/bin/nifrs
```

### 1. Obter os dados

**Modo rápido (snapshot pré-compilado nas GitHub Releases):**
```bash
# Snapshot compacto (Portal BASE 2024–2026 + totais históricos, ~187 MB)
nifrs update

# Snapshot completo com todos os contratos do Portal BASE (2012–2026, ~359 MB)
nifrs update --full
```

**Modo direto / reprodutível (descarrega diretamente do `dados.gov.pt` com TLS 1.2):**
```bash
nifrs build --from-source
```

### 2. Consultar

```bash
# Interface terminal interativa (TUI)
nifrs tui
nifrs tui "agua fastio"

# Consulta direta por NIF (atalho)
nifrs 500391670

# Saída estruturada em JSON
nifrs 500391670 --json

# Pesquisa full-text por nome (tolerante a acentos)
nifrs search "agua fastio"

# Estado, datas de atualização, licenças e integridade das fontes locais
nifrs status
```

### 3. Servidor MCP (`stdio`)

O mesmo binário expõe um servidor **Model Context Protocol** para assistentes de IA (`lookup_nif`, `search_entities` e `data_sources_status`):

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

### 4. API HTTP local / *self-hosted* + Interface Web offline (`axum`)

```bash
nifrs serve --host 127.0.0.1 --port 8080
```

Endpoints (com CORS ativo):
- `GET /ui` — interface web interativa offline (também disponível em demo no [GitHub Pages](https://fabiocostagomes.github.io/nifrs/))
- `GET /health`
- `GET /api/v1/status`
- `GET /api/v1/entities/{nif}?limit=15`
- `GET /api/v1/search?q={termo}&limit=20`

## Privacidade e RGPD

Por desenho, o `nifrs` destina-se exclusivamente à consulta de **pessoas coletivas e entidades públicas** (NIFs portugueses válidos iniciados por `5`, `6`, `71`/`72`/`77`/`78`/`79` e `90`/`91`/`98`/`99`). Todos os NIFs de pessoas singulares / Empresários em Nome Individual (`1`, `2`, `3`, `45`, `70`/`74`/`75`, `8`) são excluídos automaticamente durante a ingestão e rejeitados na consulta.

## Revisão de código

Os pull requests contra `main` são revistos pelo [CodeRabbit](https://www.coderabbit.ai/). Enquanto o repositório tiver menos de 10 estrelas, o review **não arranca sozinho**. Quem abrir o pull request, incluindo agentes, deve comentar:

```
@coderabbitai review
```

Para rever o pull request inteiro de novo:

```
@coderabbitai full review
```

Os reviews saem em português de Portugal. O Clippy continua a correr no CI.

## Roadmap

Consulta o [ROADMAP.md](./ROADMAP.md) e o levantamento técnico das fontes em [docs/phase0-fontes.md](./docs/phase0-fontes.md).

## Licenças

### Código
Licença dupla à tua escolha entre:
- [MIT License](./LICENSE-MIT)
- [Apache License, Version 2.0](./LICENSE-APACHE)

### Dados abertos
A licença do código **não altera** as licenças dos conjuntos de dados originais publicados no `dados.gov.pt` pelas respetivas entidades oficiais (AD&C, Recuperar Portugal, IMPIC, IGF e Startup Portugal / ARTE), cuja atribuição e proveniência são preservadas no `manifest.json` e em `nifrs status`.
