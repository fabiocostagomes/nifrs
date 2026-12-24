# nifrs

Ferramenta open source em **Rust** para consultar informação pública oficial sobre **entidades coletivas e públicas em Portugal** a partir de um **NIF** ou nome, cruzando datasets oficiais do portal [`dados.gov.pt`](https://dados.gov.pt).

> **Estado:** Em desenvolvimento inicial — consulta o [ROADMAP.md](./ROADMAP.md) para acompanhar o plano de versões.

## Fontes oficiais previstas

Os dados são obtidos exclusivamente de conjuntos de dados abertos oficiais publicados no `dados.gov.pt`:

1. **PT2030** (AD&C) — Operações e Entidades PT2030
2. **PT2020 + MAR2020** (AD&C) — Beneficiários e Projetos Regionalizados
3. **PRR** (Recuperar Portugal) — Projetos, Entidades e Contratualização
4. **Portal BASE** (IMPIC) — Entidades e Contratos Públicos
5. **Subvenções & Doações** (IGF) — Registos anuais de subvenções públicas
6. **Estatuto Startup Portugal** (Lei n.º 21/2023) — Entidades com estatuto de Startup/Scaleup

## Arquitetura

- **100% Rust** num único workspace (`nifrs-core` + `nifrs-cli`)
- Base de dados local **SQLite** com pesquisa *full-text* (**FTS5**), comprimida com **Zstandard (`.zst`)**
- Dois modos de obtenção de dados:
  - **Snapshot pronto** (via GitHub Releases) para utilização imediata e offline
  - **Ingestão direta (`--from-source`)** diretamente a partir do `dados.gov.pt` para reprodutibilidade total
- Interfaces previstas sobre o mesmo núcleo: **CLI** (com `--json`), servidor **MCP** (`stdio`), e futuramente **TUI** (`ratatui`) e API HTTP local

## Privacidade e RGPD

Por desenho, o `nifrs` destina-se exclusivamente à consulta de **pessoas coletivas e entidades públicas** (excluindo NIFs de pessoas singulares / Empresários em Nome Individual).

## Licenças

### Código
Este projeto tem licença dupla sob a tua escolha entre:

- [MIT License](./LICENSE-MIT)
- [Apache License, Version 2.0](./LICENSE-APACHE)

### Dados abertos
A licença do código **não altera** as licenças dos conjuntos de dados originais publicados no `dados.gov.pt` pelas respetivas entidades oficiais (AD&C, Recuperar Portugal, IMPIC, IGF e Startup Portugal), aos quais é sempre preservada a respetiva atribuição e proveniência.
