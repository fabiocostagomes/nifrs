# Compatibilidade das integrações

A API de consulta usa o prefixo `/api/v1`. A versão do programa, a versão da API HTTP e a versão do esquema SQLite evoluem separadamente. A [especificação OpenAPI 3.1](../crates/nifrs-cli/src/openapi.json) cobre as rotas JSON e os relatórios. Para a obter diretamente da versão instalada, executa `nifrs serve` e abre [a descrição local](http://127.0.0.1:8080/api/v1/openapi.json).

- Trata o NIF como uma cadeia de nove dígitos. Uma consulta direta de ficha inexistente devolve HTTP 404. Na comparação, verifica `found` antes de usar `summary`.
- Os campos obrigatórios de cada resposta estão em `required`. Aceita campos adicionais. Um campo opcional pode estar ausente. Um valor nulo indica ausência de informação. Os montantes são em euros e os prazos em dias.
- Uma evolução compatível pode acrescentar campos, rotas e valores às enumerações. A remoção de campos obrigatórios e as mudanças de tipo ou significado exigem uma nova versão da API ou um período de migração documentado. Antes da versão 1.0 do programa, este compromisso abrange os campos documentados na especificação. As tabelas SQLite internas podem mudar.
- Usa `--json` na CLI. Os textos, o HTML e a disposição do terminal podem mudar. `x-cli` e `x-mcp`, na especificação, associam cada comando e cada ferramenta ao esquema da resposta.
- Os comandos, os argumentos e as opções da CLI seguem a mesma regra, incluindo os valores por omissão. Uma opção que deixe de fazer falta é primeiro ocultada da ajuda e continua a funcionar durante pelo menos uma versão.
- No MCP, lê `result.isError` e o texto de `result.content`. O texto é o mesmo JSON da CLI e da API, exceto em `generate_entity_report`, que devolve Markdown ou HTML. `database_diagnostics` executa o diagnóstico rápido. Usa `nifrs doctor --deep` na CLI para verificar todo o SQLite.
- A validação VIES e as duas consultas individuais ao INE contactam serviços externos. As restantes consultas funcionam offline. A lista `watch` e o seu histórico estão disponíveis na CLI e, mediante opção explícita, na [sessão local](acompanhamento.md#histórico-privado-na-web) de `serve --watch` (leitura) ou `serve --watch-edit` (edição). A API pública e o MCP continuam sem acesso. Os dados importados voluntariamente para `*.indicators.sqlite` tornam-se consultáveis pela API e pelo MCP. Mantém o servidor em `127.0.0.1` se só quiseres acesso local. Os dossiês HTML e Markdown incluem apenas dados calculados a partir da base principal.

## Erros e entidades sem registo

| Situação | API | CLI com `--json` | MCP |
|---|---|---|---|
| Entidade sem registo na base | 404 e `error` | `{"found": false, "nif": "…"}`, código 0 | `{"found": false, "nif": "…"}` |
| Operação ausente | 404 e `error` | `{"found": false, "operacao": "…"}`, código 0 | Igual à CLI |
| Aviso sem operações aprovadas | 404 e `error` | `{"found": false, "aviso": "…"}`, código 0 | `{"found": false, "aviso": "…"}` |
| NIF ou parâmetro inválido | 400 e `error` | `{"error": "…"}` em stderr, código 1 | `isError` e uma mensagem |
| Rota ou método inexistente | 404 ou 405 e `error` | Mensagem de ajuda em stderr, código 2 | `isError` ou erro JSON-RPC |
| Falha na consulta ao INE | 502 e `error` | Campo `erro` no resultado | `isError` e uma mensagem |
| Base em falta | 503 e `error` | `{"error": "…"}` em stderr, código 1 | O servidor não arranca |

`report` não tem resultado em JSON e termina com erro se a entidade não constar da base. `doctor --json` escreve a falha em stdout, com `ok` a falso e código 1. Os textos das mensagens podem mudar.

## Nomes dos campos

Os dados das entidades usam nomes em português. O estado do programa e o histórico local (`status`, `doctor`, `update`, `build`, `watch` e `changes`) usam nomes em inglês. Mantêm-se como exceções `kind`, `found`, `summary`, `entries` e `rank`, já usados desde as primeiras versões.

### Nomes em transição

Na v0.17.0, `indicators` devolve os nomes novos e os anteriores, com os mesmos valores. Os anteriores estão assinalados com `deprecated` na especificação e saem na v1.0.

| Anterior | Novo | Campos de cada elemento, do anterior para o novo |
|---|---|---|
| `annual` | `anos` | `year` → `ano`, `role` → `papel`, `contracts` → `contratos`, `amount` → `valor_total` |
| `signing` | `prazos_assinatura` | `procedure` → `procedimento`, `notices` → `anuncios`, `median_days` → `mediana_dias` |
| `extra` | `fontes` | `source` → `fonte`, `edition` → `edicao`, `values` → `valores`, `origin` → `origem`, `attribution` → `atribuicao`, `license_url` → `licenca_url` |
| `notices` | `anuncios` | |
| `excluded` | `anuncios_excluidos` | |

O valor `public` de `origin` corresponde a `publica` em `origem`.

## Indicadores desde a v0.13.0

`status` pode incluir `indicator_coverage`. Cada elemento indica a fonte, o período, as entidades elegíveis e com correspondência, o número de observações e a percentagem de correspondência. A ausência do campo numa base antiga equivale a uma lista vazia. No resultado de `indicators`, cada elemento de `fontes` indica em `origem` se a fonte é `publica` ou `local`. As públicas incluem ainda `atribuicao` e `licenca_url`. Lê os [campos e limitações de cada fonte](indicadores.md) antes de combinar edições.

## Verificação

`scripts/check-release.sh` verifica as rotas locais, compara o estado com o binário anterior, confronta as respostas da CLI, da API e do MCP entre si e com a especificação e compara as 16 consultas de referência. Os testes usam uma base oficial com os dados do município de Ponte de Lima e arrancam o serviço em loopback numa porta temporária. As rotas VIES e INE com acesso à rede ficam de fora. Para repetir apenas a integração, executa o comando seguinte.

```bash
python3 -B scripts/check_interfaces.py target/release/nifrs data/nifrs.sqlite "$(command -v nifrs)"
```

Dois ficheiros descrevem os formatos e são gerados a partir do código. [`openapi.json`](../crates/nifrs-cli/src/openapi.json) contém as respostas e [`cli.json`](../crates/nifrs-cli/src/cli.json) contém os comandos e as opções. Os testes `openapi_matches_serialized_types` e `cli_matches_documented_commands` falham se divergirem. Depois de uma alteração intencional, regenera-os e compara-os com a última versão publicada.

```bash
NIFRS_UPDATE_CONTRACT=1 cargo test --workspace _matches_
python3 -B scripts/contract.py
```

O segundo comando falha se uma resposta perder um campo, mudar de tipo ou deixar de garantir um valor. Falha também se um comando ou uma opção desaparecer, passar a ser obrigatório, mudar o valor por omissão ou aceitar menos valores. Para mudar um nome, conserva o anterior como alternativa visível. Só podem sair os campos assinalados com `deprecated` e os comandos e opções já ocultos na versão anterior.

`cli.json` não inclui os limites numéricos, como os de `--days`, nem as dependências entre opções. Revê estas alterações à mão.

Com Chrome e Playwright, acrescenta `--web` para testar também a rede de relações, a concentração, a comparação e os avisos na interface.

## Acompanhamento na v0.14.0

O JSON de `changes` conserva os campos anteriores e acrescenta `kind`. Os tipos são `award`, `purchase`, `contract`, `contract_changed`, `amendment`, `indicator_added`, `indicator_changed`, `added` e `changed`. Os registos BASE antigos podem não distinguir o papel da entidade. Os novos incluem `adjudicatario` e `adjudicante` com valores 0 ou 1. Os identificadores de fonte dos indicadores públicos são `acss`, `cordis` e `ted`.

`watch summary --json` devolve `days`, `total` e `groups`. Cada grupo contém `nif`, `name`, `source`, `kind` e `count`. O total independe do limite de `changes`. A consulta privada da Web é interna à aplicação e fica fora da especificação OpenAPI.

## Avisos na v0.14.1

`watch notify test --json` e `watch notify deliver --json` devolvem `sent` com um valor booleano. O primeiro envia um aviso de teste e o segundo só tenta entregar avisos pendentes elegíveis. Um valor falso com código de saída zero indica que nada estava pronto para entrega. Se o comando do sistema falhar, o processo termina com erro e mantém os avisos pendentes para nova tentativa. A sincronização de dados continua a sinalizar falhas de entrega em stderr sem invalidar os dados já registados.

## Painel privado na v0.15.0

A base principal mantém o esquema v11 e o histórico local mantém a versão 1. Ao guardar um mínimo, o nifrs cria no histórico uma tabela opcional e um gatilho SQLite que filtra a entrada de novos avisos na fila. A v0.14.1 pode continuar a usar o histórico. Para voltar a incluir todas as alterações nos avisos, guarda zero antes de recuares de versão.

Os filtros e os resumos CSV e HTML pertencem ao painel local. Mantêm-se os formatos JSON da CLI, da API pública e do MCP. O modo `--watch` continua só de leitura. As operações de escrita exigem `--watch-edit`, a chave da sessão e a origem local respetiva.

## Nomes e CAE na v0.15.1

Os formatos JSON mantêm-se. O valor de `nome_principal` muda nas entidades com nomes mal codificados ou cortados na origem. Usa o NIF como chave e evita comparar nomes entre edições. O CAE vem do PRR e pode diferir da atividade principal registada no INE.

A CLI termina com o código 141 quando o leitor fecha o pipe antes do fim da resposta.

## Mercado na v0.16.0

O esquema SQLite e as respostas anteriores mantêm-se. A rota `/api/v1/entities/{nif}/market`, o comando `market` e a ferramenta MCP `entity_market` devolvem o mesmo objeto. `concentracao` tem um elemento por papel e `comparacao` pode estar vazia se não houver contratos na categoria pedida ou se a base for anterior ao esquema v10. Um código CPV inválido devolve HTTP 400. Lê os [critérios e limitações](mercado.md) antes de interpretar as medianas.

Na v0.16.1, a categoria usada sem `cpv` passa a ser a de maior valor com pelo menos três contratos. Indica `cpv` para obter sempre a mesma categoria. Cada elemento de `categorias` inclui `valor_total` e a lista está ordenada por valor, com as categorias de menos de três contratos no fim.

## Atos do Portal BASE

O leitor aceita as bases v11 anteriores. As novas construções preservam um preço base numérico igual a zero. Uma célula vazia, um valor negativo ou «Inexistente» continuam sem montante. O zero descreve a publicação, sem indicar que o fornecimento é gratuito. As bases anteriores podem ter um preço nulo nesses casos. A próxima construção com as mesmas entradas volta a importar os ficheiros.

A tabela opcional `base_anuncios_anteriores` conserva a referência de `anuncioAnterior` quando só há uma, com identificador numérico e número no formato série/ano. A referência pode pertencer a um ano ausente. A vista `base_anuncios_relacoes` só liga dois atos quando o ID e o número do anterior coincidem, o comprador é o mesmo e as datas de publicação são válidas e estritamente crescentes. Se um anúncio aparecer várias vezes, a última ocorrência aceite também substitui a referência anterior. Um número igual, por si só, não identifica um procedimento.

## Reconciliação por entidade

Numa base completa do esquema v11 ou posterior, compara os resultados de `batch` com consultas independentes por fonte. O teste lê os NIFs da tabela de entidades, por ordem, e verifica a identificação, os contadores, os valores e os dois indicadores lógicos. A tolerância de valores em euros é inferior a meio cêntimo. Os totais do BASE usam o histórico da fonte. As modificações usam o último preço disponível de cada contrato. A contagem de projetos do PRR agrupa as parcelas por beneficiário final e código.

```bash
python3 -B scripts/audit_batch.py target/release/nifrs data/nifrs.sqlite
```

Para uma amostra inicial, acrescenta `--limit 500`. A verificação completa pode demorar vários minutos. Mantém a base e o executável estáveis até terminar. A execução é local e em modo de leitura. Os NIFs seguem pela entrada padrão do processo. O relatório indica quantas entidades foram verificadas e quantas diferenças houve por indicador, sem listar NIFs ou montantes. O comando termina com erro se detetar diferenças. A concordância confirma a leitura da edição instalada e não certifica a cobertura das fontes oficiais.

### Conferir as fichas detalhadas

Para comparar a resposta da API com a base, executa a partir da raiz do projeto com o binário desta revisão e uma edição que inclua as fontes completas.

```bash
python3 -B scripts/audit_profiles.py target/release/nifrs data/nifrs.sqlite --limit 500
```

O verificador abre a API em `127.0.0.1` numa porta atribuída pelo sistema e termina o processo no fim. Confere o formato das respostas, 36 indicadores por NIF e o tamanho de nove listas. Procura repetições nas operações e nos contratos. Para o PRR, o mesmo projeto pode constar de dois papéis diferentes. A execução estimada do Portugal 2020 respeita as percentagens em falta. A parte histórica do BASE é comparada em separado do detalhe dos anos disponíveis.

Retira `--limit` para percorrer todas as fichas. Para repartir o trabalho, usa por exemplo `--offset 50000 --limit 50000` para o segundo grupo de 50 mil NIFs, ordenados por identificador na mesma base. O parâmetro `--per-list` controla a dimensão pedida por lista, entre 1 e 200, com 30 por omissão. O relatório agrega divergências por categoria, sem reproduzir fichas, montantes ou identificadores. Mantém a base e o binário inalterados durante a leitura.
