<p align="center">
  <img src="https://raw.githubusercontent.com/fabiocostagomes/nifrs/main/assets/banner.svg" alt="nifrs — terminal open data Portugal" width="880" />
</p>

<p align="center">
  <a href="https://github.com/fabiocostagomes/nifrs/actions/workflows/ci.yml"><img src="https://github.com/fabiocostagomes/nifrs/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/fabiocostagomes/nifrs/releases/latest"><img src="https://img.shields.io/github/v/release/fabiocostagomes/nifrs?color=87e5c4&labelColor=121517" alt="Release" /></a>
  <a href="https://fabiocostagomes.github.io/nifrs/"><img src="https://img.shields.io/badge/demo-GitHub%20Pages-87e5c4?labelColor=121517" alt="Demo Web" /></a>
  <a href="https://github.com/fabiocostagomes/nifrs/blob/main/LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-87e5c4?labelColor=121517" alt="License" /></a>
</p>

<p align="center">
  <strong>Consulta instantânea e offline de dados abertos oficiais de Portugal (<code>dados.gov.pt</code>) por NIF ou nome de entidade.</strong><br />
  Motor em Rust · SQLite + FTS5 · CLI · TUI (<code>ratatui</code>) · MCP (<code>stdio</code>) · API HTTP + Web UI (<code>/ui</code>) · Desktop (Electron)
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
| **[Plano Anual de Avisos](https://portugal2030.pt/plano-anual-de-avisos/)** | Portugal 2030 | Datas e dotações previstas, programas, regiões, destinatários e comparação com edições anteriores (`notspecified`) |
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

## Pesquisa e interpretação dos dados

As bases a partir do esquema v10 incluem quatro enriquecimentos. A aplicação também lê bases anteriores. Para obter os campos corrigidos, reconstrói a base ou instala a distribuição mais recente.

- **Categorias de fornecimento**. O filtro `--cpv` pesquisa por prefixo do código ou por parte da descrição, sem distinguir acentos. Em «Análise», cada contrato conta uma vez por categoria e pode ter várias. O CPV descreve o objeto do contrato. O valor do contrato não é repartido pelas categorias.
- **Convites**. A lista inclui NIFs coletivos portugueses identificados em contratos aceites do BASE. Conta-se uma vez por procedimento e convidado, mesmo com vários lotes. Num procedimento conjunto pode haver vários compradores. O convite por si só não comprova proposta ou adjudicação.
- **Identificação jurídica**. A [lista ELF da GLEIF](https://www.gleif.org/en/lei-data/code-lists/iso-20275-entity-legal-forms-code-list) traduz os códigos portugueses ativos. A data de criação é a da entidade. Os campos desconhecidos ficam em branco.
- **Freguesias**. O [ficheiro da DGAL](https://portalautarquico.dgal.gov.pt/pt-PT/freguesias/) permite navegar entre a freguesia e o município por código INE e NIF. Cada um mantém os seus contratos. A correspondência segue a edição da lista indicada em `nifrs status`.

Na interface web local e na TUI, pesquisa por `cpv:material médico`, `cae:62` ou `freguesias:Porto`. Na CLI, combina `--fonte freguesias` e `--sede` com o nome exato do município ou o NIF da câmara. Os agregados municipais exigem uma correspondência inequívoca. As regiões NUTS do BASE, os locais de execução, as localidades de consignação e as cidades no EU FTS ficam separados da sede. O estatuto PME reflete a última indicação explícita do BASE, com o respetivo ano. Sem indicação ou com divergências nesse ano, o valor fica desconhecido e é excluído de ambos os filtros PME.

### CAE, INE e SICAE

`nifrs sector 62` e `nifrs sector 62010` mostram também as estatísticas anuais para Portugal no Sistema de Contas Integradas das Empresas do INE (CAE Rev. 3, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). Os indicadores são [empresas](https://dados.gov.pt/pt/datasets/empresas-n-o-4/), [pessoal ao serviço](https://dados.gov.pt/pt/datasets/pessoal-ao-servico-n-o-das-empresas-11), [volume de negócios](https://dados.gov.pt/pt/datasets/volume-de-negocios-eur-das-empresas-5/) e [valor acrescentado bruto](https://dados.gov.pt/pt/datasets/valor-acrescentado-bruto-eur-das-empresas-4/). O nifrs usa o total publicado para o nível exato pesquisado, de dois a cinco dígitos. Valores confidenciais ou em falta ficam sem valor numérico. Os totais anuais em `ine_portugal` são independentes da contagem de fichas locais e ficam disponíveis offline após a construção.

A pesquisa local por CAE e os agregados setoriais usam o código indicado no PRR quando é unívoco. O PRR não identifica a revisão. O código pode também diferir da atividade principal registada no INE. Numa amostra de 36 fichas (24 aleatórias e os 12 maiores fornecedores), em 27 de dezembro de 2026, 8 tinham no INE uma atividade claramente diferente. Confirma cada caso com a consulta por NIF antes de tirar conclusões sobre o setor ou o respetivo benchmark. Os códigos divergentes e os CAE de operações PT2030 ficam em `contexto.caes_prr` e `contexto.caes_operacoes_pt2030`. A cobertura da base é parcial.

- **Por NIF**, `nifrs 506811913 --ine-cae` ou «Mais ações → Consultar CAE no INE» enviam o NIF coletivo ao [WebInq](https://webinq.ine.pt/caeConsulta). A resposta inclui o nome, um CAE Rev. 4 e a designação quando publicada. Para confirmação oficial, o INE remete para o [SICAE](https://www.sicae.pt/consulta.aspx). A ligação abre uma consulta manual. O nifrs não importa CAE secundários.
- **Por código**, `nifrs sector 62010 --ine-revisao 3` consulta o [conversor do INE](https://webinq.ine.pt/cae?ver=3&cae=62010). Aceita cinco dígitos e a revisão de origem 3 ou 4. A designação e todas as correspondências aparecem separadas dos agregados locais. Em «Setores & Concelhos», escolhe a revisão depois de pesquisar o código completo.

A verificação individual e o conversor são opcionais, dependem do formato dos formulários públicos e não alteram a base. Uma falha do serviço preserva os resultados locais. A conversão de um CAE não fornece uma lista de empresas.

`nifrs build --from-source` procura as edições dos dois ficheiros adicionais, valida os dados antes de renovar a cache e tenta reutilizar a cópia anterior em caso de falha. Sem `--from-source`, usa a cache local. `--skip-gleif` omite o ELF. `--only-explicit-licenses` omite as duas listas, registadas conservadoramente sem licença específica.

**Reutilização dos dados**

- A Direção-Geral das Autarquias Locais (DGAL) exige menção expressa da fonte. Os [avisos legais do Portal Autárquico](https://portalautarquico.dgal.gov.pt/pt-PT/avisos-legais/) permitem uso pessoal ou público sem fins lucrativos ou ofensivos. Para uso comercial, recomenda-se obter autorização da DGAL ou excluir a lista de freguesias.
- A GLEIF declara que [os dados do seu site têm licença CC0](https://www.gleif.org/en/about/open-data) e identifica a [lista ELF](https://www.gleif.org/en/lei-data/code-lists/iso-20275-entity-legal-forms-code-list) como resultado da sua pesquisa. O nifrs extrai os códigos e as designações portuguesas das formas jurídicas. A norma ISO 20275 não é reproduzida.
- O manifesto regista `notspecified` para estas duas listas porque os ficheiros não indicam uma licença aberta própria. O filtro `--only-explicit-licenses` também exclui outras fontes sem licença aberta explícita.

## Instalação rápida

**Atualização para a v0.20.0** — Atualiza o executável pelo método de instalação que usaste. Com Homebrew, corre `brew upgrade fabiocostagomes/tap/nifrs`. A base v11 instalada continua a servir. As previsões do Plano Anual de Avisos dependem de uma base construída com esta versão. Se ainda não a atualizaste desde a v0.16.1, corre `nifrs update` ou `nifrs update --full` para acelerar as comparações. Se lês o JSON de `indicators`, consulta os [nomes em transição](https://github.com/fabiocostagomes/nifrs/blob/main/docs/compatibilidade.md#nomes-em-transição).

### Opção 1 — Homebrew (macOS & Linux)
```bash
brew install fabiocostagomes/tap/nifrs
nifrs update
```

### Opção 2 — Binário pré-compilado (Linux, macOS & Windows)
Descarrega o `.tar.gz` (Linux/macOS) ou `.zip` (Windows) da tua arquitetura em [Releases](https://github.com/fabiocostagomes/nifrs/releases/latest), coloca `nifrs` no teu `PATH` (ex.: `~/.local/bin/nifrs`) e obtém os dados:

```bash
# Snapshot compacto (BASE 2024–2026, EU FTS e benefícios fiscais 2019–2025)
nifrs update

# Snapshot completo (BASE 2012–2026, EU FTS 2007–2025, benefícios fiscais 2015–2025)
nifrs update --full
```

Consulta os tamanhos e as fontes de cada publicação em [data-latest](https://github.com/fabiocostagomes/nifrs/releases/tag/data-latest) e [data-full](https://github.com/fabiocostagomes/nifrs/releases/tag/data-full).

Em Windows x64, podes usar os [manifestos locais do WinGet ou do Scoop](https://github.com/fabiocostagomes/nifrs/blob/main/docs/distribuicao.md#windows-x64). O mesmo guia inclui a [construção do pacote para Arch Linux](https://github.com/fabiocostagomes/nifrs/blob/main/docs/distribuicao.md#arch-linux).

### Opção 3 — Cargo (Rust)
```bash
cargo install nifrs-cli --locked
nifrs update
```

O pacote chama-se `nifrs-cli` e instala o comando `nifrs`. A compilação inclui o SQLite e o Zstandard, por isso precisa de um compilador de C.

### Opção 4 — Compilar a partir do repositório (Rust)
```bash
cargo build --release
ln -sf "$(pwd)/target/release/nifrs" ~/.local/bin/nifrs
```

### Modo 100% direto / reprodutível (sem usar GitHub Releases)
```bash
# Descarrega diretamente da API oficial do dados.gov.pt (TLS 1.2) e constrói o SQLite localmente
nifrs build --from-source
```

O comando inclui os anos disponíveis até ao ano corrente. Por omissão, o detalhe do Portal BASE começa em 2024. Usa `nifrs build --from-source --full` para incluir o histórico desde 2012. Para escolher anos específicos, usa, por exemplo, `--base-years 2024,2025`.

Para evitar reconstruções quando as fontes estão iguais, usa `--if-changed-from` com um manifesto anterior. O [guia de automação](https://github.com/fabiocostagomes/nifrs/blob/main/docs/automacao.md) descreve a publicação, os alertas e a comparação de desempenho. Quem já mantém as duas publicações com systemd deve reinstalar os temporizadores com `./scripts/install-systemd-timer.sh --with-full` para que a atualização mensal também respeite a variante selecionada.

## Indicadores por entidade

Usa `nifrs indicators 506811913` para consultar a evolução anual dos contratos e os prazos entre o anúncio e a primeira assinatura. Experimenta `nifrs indicators 508085888` para consultar também os exames convencionados por área, as participações no Horizonte Europa e as referências do TED com compradores estrangeiros. O [guia de indicadores](https://github.com/fabiocostagomes/nifrs/blob/main/docs/indicadores.md) explica a cobertura, as limitações e a prioridade das importações locais.

## Relações, concentração e comparação

```bash
nifrs market 500051070
nifrs market 500051070 --cpv 452
```

O comando mostra a concentração por ano e compara a entidade com outras de valor próximo na mesma categoria de contratos. Na interface Web, a ficha inclui também uma rede interativa de relações. O [guia de relações e comparação](https://github.com/fabiocostagomes/nifrs/blob/main/docs/mercado.md) explica os critérios e as limitações.

[Compara duas a dez entidades](docs/desktop.md#comparar-e-preparar-uma-reunião) no computador e exporta um relatório imprimível ou uma folha de cálculo. No terminal, usa `nifrs compare 502790024 504527380 503933813`. Quando há montantes em falta, a tabela indica quantos registos contribuíram para cada soma.

O JSON habitual da comparação mantém-se. Para receber também as contagens de montantes em falta nos anúncios do BASE e nos fundos EU FTS usa `nifrs compare --cobertura 502790024 504527380 --json`, o parâmetro `cobertura=true` de `GET /api/v1/compare` ou o booleano `cobertura` da ferramenta MCP `compare_entities`. Nos fundos de gestão direta, a estimativa entra apenas quando falta o montante contratado. As contagens de montantes em falta na ficha por NIF são omitidas quando valem zero.

## Operações por entidade

`nifrs operacao COMPETE2030-FEDER-03125600` mostra o apoio global e a parte de cada entidade. Em `nifrs tui 502286296`, **F4** abre as operações da ficha e **/** permite consultar outro código. Na Web local, seleciona **Operações** ou **Ver operação** na ficha de uma entidade. O [guia de operações](docs/operacoes.md) explica os papéis no PRR, as estimativas do Portugal 2020 e MAR 2020 e os dados em falta nas fontes.

## Avisos previstos e histórico de aprovações

```bash
nifrs aviso MPr-2024-2
nifrs aviso 01/C05-i14.01/2025
nifrs aviso "inovação produtiva"
nifrs aviso
nifrs aviso --previstos "internacionalização PME" --desde 2027-01-01
nifrs aviso --previstos --beneficiario 502286296
```

O comando mostra as operações aprovadas num aviso, com o fundo habitual por projeto, as notas, as atividades, a parte já paga e as entidades com mais apoio. Com texto, procura avisos pela designação. Sem argumentos, lista os mais recentes. No PRR, a designação é a do investimento, porque a fonte não publica o nome do aviso. Não indica que avisos estão abertos. Os mesmos dados estão na API, no MCP e no separador **Avisos** da interface Web. O [guia dos avisos](https://github.com/fabiocostagomes/nifrs/blob/main/docs/avisos.md) explica as limitações.

Com `--previstos` ou em **Avisos → Avisos previstos**, consulta o Plano Anual do Portugal 2030. Cada previsão mostra as edições comparáveis, o número de operações aprovadas, a mediana do fundo por operação e exemplos de beneficiários. As sugestões precisam de confirmação. As datas são indicativas. O plano é atualizado na construção das bases e chega através de `nifrs update`.

Para [partir de um NIF](docs/avisos.md#do-nif-ao-plano), junta `--beneficiario` a `--previstos`. O nifrs procura a entidade nas listas completas das edições com a mesma designação e os mesmos programas. A participação passada não confirma elegibilidade.

Na TUI, usa **F2** ou arranca com `nifrs tui --previstos "SICE"`. As setas escolhem a previsão e a edição. **Enter** abre o retrato e, a partir dele, a ficha de uma entidade.

## Aplicação de computador

Na [aplicação de computador](docs/desktop.md), usa **Ctrl+K** para procurar uma entidade. Abre a ficha para consultar contratos, fundos, benefícios fiscais, relações e indicadores. Podes comparar até dez entidades, acompanhar alterações entre edições e exportar dossiês. A visão geral liga a contratação mensal no Portal BASE aos contratos publicados e reúne os rankings, as previsões do Portugal 2030 e os prazos para propostas. A aplicação usa Electron, React e o motor Rust e tem uma compilação própria.

Em **Avisos previstos** e **Aprovações**, podes [marcar favoritos, escrever notas privadas e agendar lembretes](docs/desktop.md#favoritos-notas-privadas-e-lembretes). Consulta tudo em **Acompanhar → Avisos**. Os dados ficam no perfil local da aplicação.

Em **Acompanhar → Cruzamentos**, [cruza uma lista de entidades com as previsões](docs/desktop.md#cruzar-entidades-com-avisos). Usa as entidades que acompanhas, a comparação, uma lista temporária ou [carteiras privadas](docs/desktop.md#carteiras-privadas) com até 500 NIFs cada. Na ficha de uma só entidade, escolhe **Avisos**. O CSV conserva as datas das fontes e as participações por edição. Podes também [imprimir o relatório ou guardar datas no calendário](docs/desktop.md#relatório-e-calendário).

Em **Carteiras → Financiamento**, [consulta o apoio por entidade e os projetos partilhados](docs/desktop.md#financiamento-da-carteira). Em **Operações**, pesquisa por código, título, aviso ou NIF. Abre uma operação para conferir o que cabe a cada participante.

A interface inclui a fonte JetBrains Mono. Em [Cores da aplicação](docs/desktop.md#cores-da-aplicação), escolhe o modo claro ou escuro, segue o sistema ou usa a paleta ativa do Omarchy em Linux.

Em **Contratos → Partes**, pesquisa pelo NIF do comprador, do fornecedor ou pelos dois. A contagem nas relações de uma entidade abre os [contratos entre as duas partes](docs/desktop.md#contratação-e-análise). **Totais** mostra a repartição anual e permite exportar todas as páginas para CSV.

## Acompanhar entidades

```bash
nifrs watch add 506811913
nifrs watch list
nifrs watch summary
nifrs changes --nif 506811913 --days 30 --limit 10 --json
nifrs watch history --source base --kind award --min-cents 100000 --limit 50 --json
```

A primeira leitura guarda uma referência local. Depois, o nifrs compara as edições e distingue adjudicações como fornecedor, compras, alterações de contratos e adendas do BASE. Também acompanha os indicadores públicos da ACSS, do CORDIS e do TED e as restantes fontes descritas no [guia de acompanhamento](https://github.com/fabiocostagomes/nifrs/blob/main/docs/acompanhamento.md). A data indica quando o nifrs detetou a novidade. Uma ampliação da cobertura pode trazer registos antigos.

`nifrs watch history` lê o histórico já guardado sem o alterar. Usa `nifrs watch sync` para incorporar uma nova edição primeiro. O exemplo seleciona adjudicações de pelo menos 1 000 € nos últimos 30 dias. `--offset 50` passa à segunda página. O resumo abrange todas as páginas da seleção. Na aplicação, [Acompanhar → Alterações](docs/desktop.md#histórico-de-alterações) permite guardar esse resumo em CSV.

`nifrs watch summary` resume os últimos sete dias. Para receber avisos locais opcionais usa `nifrs watch notify weekly` ou `nifrs watch notify on`. Os avisos começam desligados. Experimenta `nifrs watch notify test` e consulta a [entrega automática](https://github.com/fabiocostagomes/nifrs/blob/main/docs/acompanhamento.md#entregar-avisos-sem-atualizar-a-base) para receber o resumo semanal mesmo quando a próxima atualização ainda demora.

Com `nifrs serve --watch`, podes filtrar as alterações por entidade, período, fonte, tipo e montante, explorar os gráficos e exportar um resumo em CSV ou HTML. Para gerir a lista no navegador e definir um mínimo por entidade para novos avisos, usa `nifrs serve --watch-edit`. Ambos os modos exigem a ligação privada do terminal e só funcionam na própria máquina.

Cada base tem o seu próprio histórico, guardado ao lado do ficheiro principal em `nifrs.sqlite.watch.sqlite`. O histórico fica fora dos pacotes publicados. `nifrs watch remove 506811913` apaga a subscrição e o histórico dessa entidade.

## Utilização

```bash
# Interface terminal interativa (TUI com 10 separadores, debounce + cache LRU, ajuda '?', micro-barras e export JSON/CSV/HTML)
nifrs tui
nifrs tui "agua fastio"
nifrs tui --previstos "SICE" --desde 2027-01-01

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
nifrs region --top 400

# Todas as entidades da interseção, com indicadores por fonte
nifrs grupo --cae 62 --concelho Porto --json

# Pesquisa full-text por nome (tolerante a acentos) e/ou filtros estruturados
nifrs search "agua fastio"
nifrs search --sede Lisboa --startup --fonte bf
nifrs search --fonte eu-fts --limit 15
nifrs search --fonte consignacao --sede Porto
nifrs search --cpv "material medico"
nifrs search --cpv 722 --fonte base-convites
nifrs search --fonte freguesias --sede Barcelos --limit 200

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
nifrs doctor                 # Verificação local rápida, sem rede
nifrs doctor --deep --json   # Inclui PRAGMA quick_check
```

### Servidor MCP (`stdio`) para agentes de IA

O mesmo binário expõe as 17 ferramentas `database_diagnostics`, `entity_indicators`, `entity_market`, `funding_call`, `planned_funding_calls`, `lookup_nif`, `analyze_entity`, `generate_entity_report`, `sector_summary`, `region_summary`, `search_entities`, `compare_entities`, `top_entities`, `lookup_ine_cae`, `convert_ine_cae`, `validate_vat_vies` (estas três só a pedido, em tempo real) e `data_sources_status` sobre `stdio`.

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

Por omissão, o serviço escuta em `127.0.0.1`. O [guia de compatibilidade](https://github.com/fabiocostagomes/nifrs/blob/main/docs/compatibilidade.md) descreve as respostas, o acesso à rede e as opções de privacidade.

Em `/ui`, os favoritos e as últimas oito consultas bem-sucedidas ficam apenas no navegador. Podes limpar as consultas recentes e remover cada favorito. A demonstração usa uma lista independente. O resumo mostra a evolução da cobertura entre edições. Abre «Relações, concentração e comparação» numa ficha para explorar a rede de parceiros, os contratos anuais e os prazos de assinatura. Os relatórios HTML e Markdown incluem as séries, os prazos, a concentração e a comparação do Portal BASE.

- `GET /ui` — interface web minimalista 100% offline (Entidades, Rankings, Comparação, Setores & Concelhos e Avisos)
- `GET /health`
- `GET /api/v1/openapi.json` — especificação OpenAPI 3.1
- `GET /api/v1/status`
- `GET /api/v1/entities/{nif}/indicators`
- `GET /api/v1/entities/{nif}/market?cpv=452`
- `GET /api/v1/entities/{nif}?limit=15`
- `GET /api/v1/entities/{nif}/analytics?top=10`
- `GET /api/v1/entities/{nif}/report?format=html|md&limit=15`
- `GET /api/v1/entities/{nif}/ine-cae` (consulta por NIF no INE)
- `GET /api/v1/sectors/{cae}/ine/{revisao}` (correspondências entre as revisões 3 e 4)
- `GET /api/v1/search?cpv=722` e `GET /api/v1/search?fonte=freguesias&sede=Porto`
- `GET /api/v1/entities/{nif}/vies` *(validação IVA UE em tempo real, opt-in)*
- `GET /api/v1/sectors?limit=20` & `GET /api/v1/sectors/{cae}?top=15`
- `GET /api/v1/regions?limit=20` & `GET /api/v1/regions/{sede}?top=15`
- `GET /api/v1/funding-calls?q={termo}` & `GET /api/v1/funding-calls/{codigo}?limit=10`
- `GET /api/v1/funding-calls/planned?q={termo}&desde={AAAA-MM-DD}&beneficiario={NIF}&limit=10`
- `GET /api/v1/search?q={termo}&sede={sede}&startup=true&limit=20`
- `GET /api/v1/rankings?fonte=bf&ano=2025&imposto=IRC&limit=20`
- `GET /api/v1/compare?nifs=500391670,504615947`

## Privacidade e RGPD

Por desenho, o `nifrs` destina-se exclusivamente a **pessoas coletivas e entidades públicas** (NIFs portugueses válidos iniciados por `5`, `6`, `71`/`72`/`77`/`78`/`79` e `90`/`91`/`98`/`99`). Todos os NIFs de pessoas singulares / Empresários em Nome Individual (`1`, `2`, `3`, `45`, `70`/`74`/`75`, `8`) são excluídos automaticamente na ingestão e rejeitados na consulta.

## Documentação e Roadmap

- [CHANGELOG.md](https://github.com/fabiocostagomes/nifrs/blob/main/CHANGELOG.md) — histórico de alterações por versão
- [ROADMAP.md](https://github.com/fabiocostagomes/nifrs/blob/main/ROADMAP.md) — estado das versões e checklist do produto
- [docs/phase0-fontes.md](https://github.com/fabiocostagomes/nifrs/blob/main/docs/phase0-fontes.md) — catálogo técnico, licenças e peculiaridades reais dos datasets
- [docs/novas-fontes.md](https://github.com/fabiocostagomes/nifrs/blob/main/docs/novas-fontes.md) — avaliação de fontes futuras no `dados.gov.pt`
- [contrib/aur/PKGBUILD](https://github.com/fabiocostagomes/nifrs/blob/main/contrib/aur/PKGBUILD) & [contrib/homebrew/nifrs.rb](https://github.com/fabiocostagomes/nifrs/blob/main/contrib/homebrew/nifrs.rb) — receitas de empacotamento Arch/AUR e Homebrew

## Licenças

- **Código:** licença dupla à tua escolha entre [MIT](https://github.com/fabiocostagomes/nifrs/blob/main/LICENSE-MIT) e [Apache-2.0](https://github.com/fabiocostagomes/nifrs/blob/main/LICENSE-APACHE).
- **Dados abertos:** mantêm integralmente as licenças originais das respetivas entidades públicas no `dados.gov.pt` e Portal das Finanças (AD&C, Recuperar Portugal, IMPIC, IGF, Autoridade Tributária e Aduaneira e Startup Portugal / ARTE), com atribuição e proveniência preservadas em `manifest.json` e `nifrs status`.
