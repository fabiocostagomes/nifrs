# Roteiro do nifrs

A v0.19.0 já permite consultar o [histórico dos avisos do Portugal 2030 e do PRR](docs/avisos.md) na CLI, na Web, na API e no MCP. O próximo marco é a estabilização das interfaces para a v1.0.

## Para a próxima versão

- [Plano Anual de Avisos](docs/avisos.md#avisos-previstos-com-histórico) ligado às aprovações e aos beneficiários identificados em edições comparáveis.
- [Aplicação de computador](docs/desktop.md) com fichas por NIF, comparação de entidades, análise de fontes e acompanhamento privado de avisos.
- [Cruzamentos de listas de NIFs com o plano](docs/desktop.md#cruzar-entidades-com-avisos) e exportação por edição.
- [Financiamento da carteira](docs/desktop.md#financiamento-da-carteira), projetos partilhados e [ficha de operação](docs/operacoes.md) com os valores de cada participante.

## Preparação da v1.0

- [ ] Manter os [formatos da v0.17.0](docs/compatibilidade.md) sem alterações durante algumas semanas e recolher opiniões antes de declarar a v1.0.
- [ ] Na v1.0, retirar os [nomes anteriores de `indicators`](docs/compatibilidade.md#nomes-em-transição) e publicar a regra de versões.

Antes de cada publicação, [verificar a compatibilidade da CLI, da API e do MCP](docs/compatibilidade.md#verificação) e [comparar o desempenho com a versão anterior](docs/automacao.md#antes-de-publicar-os-binários).

## Próximas validações

- [ ] Confirmar nos [registos dos temporizadores](docs/automacao.md#temporizadores) de **3 de janeiro de 2027** a primeira execução automática com as novas verificações nas duas variantes. Procurar `base verificada` ou, se só restar a [cópia comprimida](docs/automacao.md#espaço-em-disco), `pacote verificado`. Confirmar também que ambos os serviços terminaram com sucesso. Em caso de falha, seguir o [guia de recuperação](docs/automacao.md#validações-e-recuperação).
- [ ] Confirmar as condições de reutilização e o acesso repetível ao [SIOE da DGAEP](docs/dgaep.md) antes de o integrar.
- [ ] Manter os indicadores de [pagamentos da DGAL](docs/reutilizacao.md#dgal) e de [produtores da APA](docs/reutilizacao.md#apa) em consulta local até esclarecer as restrições de reutilização.

## Distribuição e automação

- [ ] Publicar `nifrs-bin` no [AUR](docs/distribuicao.md#arch-linux) com a chave SSH do mantenedor.

Já estão disponíveis a [fórmula Homebrew](contrib/homebrew/nifrs.rb), os [pacotes Rust no crates.io](docs/distribuicao.md#pacotes-rust) e os [manifestos para Windows](docs/distribuicao.md#windows-x64). O [ensaio em Windows x64](https://github.com/fabiocostagomes/nifrs/actions/runs/52103333026) confirmou a instalação, execução e remoção com WinGet e Scoop.

## Decisões fechadas

- O motor e a CLI são escritos em Rust. O workspace Cargo reúne `nifrs-core` e `nifrs-cli` sob a licença `MIT OR Apache-2.0`. A aplicação de computador usa Electron e React com o executável Rust local.
- A [política de privacidade e RGPD](README.md#privacidade-e-rgpd) limita a consulta a pessoas coletivas e entidades públicas. Excluem-se os NIF de pessoas singulares e de empresários em nome individual.
- A base local usa SQLite com FTS5 e é distribuída com compressão Zstandard (`.zst`).
- O MVP cobriu o Portal BASE de 2024 a 2026 (`data-latest`). A variante completa alargou o histórico a 2012–2026 (`data-full`). As duas variantes [incorporam os novos anos disponíveis](docs/automacao.md#construir-apenas-quando-há-alterações).
- O custo de operação mantém-se em 0,00 €. O repositório público usa GitHub Actions e GitHub Releases. As bases são publicadas por [temporizadores locais ou num executor próprio](docs/automacao.md#temporizadores). Os dados ficam sempre fora do Git.

## Histórico

O [registo de alterações](CHANGELOG.md) descreve cada versão. O [arquivo do roteiro](docs/historico-roteiro.md) conserva os marcos desde a validação das primeiras fontes até à v0.19.0, incluindo as medições e os ensaios de recuperação. Para avaliar novas integrações, consulta o [catálogo inicial](docs/phase0-fontes.md), o [levantamento de fontes](docs/novas-fontes.md) e a [análise das cinco fontes opcionais](docs/reutilizacao.md).
