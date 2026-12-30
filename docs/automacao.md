# Automação das bases do nifrs

Para instalar os dados, usa `nifrs update` ou `nifrs update --full`. A v0.19.0 mantém o esquema SQLite v11. As instruções de publicação abaixo destinam-se a quem mantém as bases no GitHub.

## Preparar os indicadores públicos

Os temporizadores e `scripts/publish-snapshot.sh` executam [a preparação](../scripts/refresh_indicators.py) sob o bloqueio da cache. Validam o catálogo europeu, a exportação da ACSS, o ZIP do CORDIS e a ligação dos resultados TED aos anúncios. O processo termina antes de publicar se um serviço falhar, uma edição recuar, os termos verificados mudarem ou a extração for incompleta. A última edição validada fica disponível para consulta.

Para reproduzir uma construção com as três fontes fora dos temporizadores, usa a mesma pasta nos dois comandos.

```bash
python3 -B scripts/refresh_indicators.py --cache-dir cache/release
nifrs build --from-source --cache-dir cache/release --output data/teste.sqlite --bundle-dir data/teste
```

O primeiro comando substitui `public-indicators-v1.json` de forma atómica apenas quando as edições mudam. O segundo inclui esse ficheiro se existir. Sem o primeiro comando, `--from-source` não renova estes três extratos. Uma cache antiga sem o ficheiro produz uma base sem esses indicadores. A publicação oficial exige os três. A impressão digital das entradas inclui a transformação e os metadados. As bases privadas `*.indicators.sqlite` ficam sempre de fora.

## Construir apenas quando há alterações

```bash
nifrs build --from-source --output data/teste.sqlite --bundle-dir data/teste
nifrs build --from-source --output data/teste.sqlite --bundle-dir data/teste \
  --if-changed-from data/teste/manifest.json --json
```

O segundo comando verifica as fontes e pode renovar a cache. Quando o esquema e o campo `inputs_sha256` coincidem, devolve `{"unchanged":true}` e deixa os destinos intactos, mesmo que não existam. Omite a opção para recriar ficheiros em falta. A primeira inclusão dos indicadores na v0.13.0 exige uma construção por variante.

O cálculo inclui o conteúdo das fontes e dos ficheiros auxiliares, a ordem de importação, a proveniência e as licenças. Se as regras de importação mudarem sem alteração do esquema, incrementa a revisão em `inputs_sha256` em `crates/nifrs-core/src/ingest/mod.rs`.

O ano corrente em UTC é o limite superior da pesquisa. O nifrs inclui as edições disponíveis no catálogo ou, em modo offline, na cache. Cada lista explícita de anos separados por vírgulas substitui a seleção da respetiva família.

| Fonte | Desde | Com `--full` | Opção | Variável de publicação |
|---|---:|---:|---|---|
| Portal BASE | 2024 | 2012 | `--base-years` | `BASE_YEARS` |
| IGF | 2020 | 2020 | `--igf-years` | `IGF_YEARS` |
| Benefícios fiscais | 2019 | 2015 | `--bf-years` | `BF_YEARS` |
| EU FTS | 2019 | 2007 | `--eu-fts-years` | `EU_FTS_YEARS` |
| Consignação IRS/IVA | 2015 | 2015 | `--consignacao-years` | `CONSIGNACAO_YEARS` |

## Ensaiar e publicar

Usa um sistema Unix com Bash, Cargo, Python 3.10+ com SQLite e FTS5, jq, GitHub CLI autenticada e acesso às fontes oficiais. A publicação requer permissão de escrita e uma API que forneça o SHA-256 dos anexos. Reserva espaço para a base atual, a nova, a cache e os ficheiros temporários.

```bash
DRY_RUN=true ./scripts/publish-snapshot.sh
DRY_RUN=true RELEASE_TAG=data-full ./scripts/publish-snapshot.sh
```

O ensaio consulta a publicação e pode atualizar a cache. Para testar toda a construção mesmo com entradas idênticas, acrescenta `FORCE_UPLOAD=true` ao ensaio. Retirar `DRY_RUN=true` autoriza a publicação e a instalação dos ficheiros. A opção `FORCE_UPLOAD` mantém todas as validações ativas.

- Por omissão, `data-latest` usa `data/nifrs.sqlite` e `data/bundle`. A variante `data-full` usa `data/nifrs-full.sqlite` e `data/bundle-full`. Podes indicar `OUT_DB` e `BUNDLE_DIR`.
- As execuções que partilham `CACHE_DIR` (por omissão `cache/release`) usam o mesmo bloqueio local. Evita publicar a mesma variante em simultâneo noutra máquina.
- `SYNC_LOCAL_DB=true` também sincroniza a base de consulta do utilizador. Os dois serviços só substituem a variante correspondente, reconhecida pelos primeiros anos BASE, AT e EU FTS. O semanal instala a compacta se o destino estiver vazio. O mensal atualiza uma base completa já selecionada com `nifrs update --full`. Uma base desconhecida, com fontes adicionais ou ligada por um link simbólico é preservada.
- `ONLY_EXPLICIT=true` exclui as fontes sem licença aberta explícita. Confirma o impacto na cobertura antes de mudar a seleção de fontes ou anos.

### Espaço em disco

A base completa descomprimida ocupa cerca de 3,5 GB e só serve para verificar a edição publicada. Com `KEEP_DB=false`, o publicador apaga-a no fim e guarda o pacote de 600 MB, que contém a mesma base. Nas execuções sem novidades, confere o SHA-256 do pacote em vez do da base. O serviço mensal já usa esta opção. A construção seguinte continua a precisar de cerca de 8 GB livres, para a base em preparação e a sua cópia compactada.

Para voltar a ter a base descomprimida, corre `zstd -d data/bundle-full/nifrs.sqlite.zst -o data/nifrs-full.sqlite`.

As compilações de desenvolvimento acumulam-se em `target/debug`. Se faltar espaço, `cargo clean --profile dev` apaga-as sem afetar o executável usado pelos temporizadores.

## Plano Anual de Avisos

As construções compacta e completa procuram automaticamente o [Excel do Portugal 2030](https://portugal2030.pt/plano-anual-de-avisos/). O ficheiro é pequeno e volta a ser validado mesmo que o endereço se mantenha. O conteúdo e a proveniência contam para a assinatura das entradas. A consulta de [avisos previstos](avisos.md#avisos-previstos-com-histórico) usa apenas a base local.

O plano cobre um período móvel. Uma edição posterior com menos avisos gera um aviso de cobertura, mas pode avançar se todas as linhas tiverem sido importadas e o plano não estiver vazio. Mantêm-se os controlos habituais se faltar a fonte, se a data for desconhecida ou se a contagem diminuir na mesma edição.

## Validações e recuperação

O script confirma os tamanhos e SHA-256 da base e do pacote, executa `PRAGMA quick_check` e verifica os metadados, os resumos BASE e as contagens de entidades e do índice FTS5. Recusa uma base vazia ou recursos repetidos. Uma descida nas contagens gera aviso. Salvo a exceção do plano descrita acima, a ausência de uma fonte anterior ou uma queda superior a 10% nas entidades, linhas lidas ou linhas mantidas por recurso suspende a publicação. A mesma regra vale para o número de NIF elegíveis e com correspondência em cada extrato público. Usa `ALLOW_COVERAGE_LOSS=true` apenas após confirmar uma redução intencional na comparação dos manifestos. Esta opção mantém as verificações de integridade e o controlo independente da cache na preparação dos extratos.

O publicador procura também nomes principais com entidades HTML ou acentos corrompidos. Um único caso gera aviso. Mais de 100 suspendem a publicação, porque indicam uma mudança na origem que a importação ainda não sabe reparar. Usa `ALLOW_BAD_NAMES=true` apenas depois de conferires os exemplos do aviso.

Os avisos de antiguidade são informativos. O limite é de 90 dias para o BASE corrente, PRR, PT2030, GLEIF LEI, ACSS, CORDIS e TED e de 450 dias para INE, BPstat, DGAL, Startup e GLEIF ELF. Para séries anuais, verifica-se a última edição depois de 90 dias do fim do ano no BASE ou 365 dias nas restantes séries.

Na primeira publicação, os anexos são verificados num rascunho. Nas seguintes, o script envia novos anexos com o prefixo `pending-`, confirma os SHA-256 no GitHub e guarda os anteriores com o prefixo `previous-pending-`. Troca primeiro o pacote, depois o manifesto. Se a atualização ou a instalação local falhar, tenta repor os anexos, as notas e os ficheiros anteriores.

### Se a publicação for interrompida

Desde a v0.13.1, ao atualizar uma publicação existente, o script guarda a edição validada numa pasta `.nifrs-publish-*` junto da base de saída. O ficheiro `publication.json` identifica a publicação de origem, os destinos, as opções de seleção e os ficheiros esperados. Antes da primeira troca de nomes, `swap.json` guarda os identificadores dos novos anexos. Mantém essa pasta e as cópias `.nifrs-install-*` até ao fim da recuperação.

1. Volta a executar o mesmo serviço na mesma máquina ou aguarda a próxima execução do temporizador. O publicador verifica primeiro se existe uma edição pendente. Um ensaio com `DRY_RUN=true` valida os ficheiros pendentes sem alterar a publicação nem as bases locais.
2. O publicador repete as verificações de integridade e cobertura, confirma a identidade da publicação e reutiliza os anexos completos. Um anexo interrompido é enviado novamente desde o início. Se a troca já começou, o publicador identifica cada ficheiro pelo ID e pelo SHA-256 antes de continuar. Os ficheiros anteriores mantêm-se disponíveis até a instalação local terminar.
3. A execução que conclui a recuperação termina nessa edição. A próxima execução normal procura alterações nas fontes. Se os IDs, os destinos ou a seleção mudaram, confere o diário e a pasta pendente antes de intervir. Uma publicação criada pela primeira vez e interrompida em rascunho continua a exigir revisão manual.

O GitHub troca um anexo de cada vez. Durante esse breve intervalo, uma atualização pode falhar. Se não existir um registo de recuperação válido, suspende os temporizadores e confirma os SHA-256 do pacote e do manifesto da mesma edição antes de repor os nomes `nifrs.sqlite.zst` e `manifest.json`. Confere as notas e os ficheiros locais e executa um ensaio antes de reativar os temporizadores.

### Transferências

`nifrs update` faz até três tentativas por recurso quando a ligação falha ou o servidor devolve HTTP 408, 429, 500, 502, 503 ou 504. As esperas são de um e dois segundos. Uma indicação `Retry-After` em segundos pode aumentá-las até 30 segundos. Para prazos superiores ou uma data absoluta, volta a tentar mais tarde. Cada tentativa usa um novo ficheiro temporário. Um erro de integridade, como um SHA-256 incorreto, interrompe a instalação.

No publicador, leituras da API e envios para nomes temporários também admitem até três tentativas em falhas transitórias. Uma resposta perdida ao mudar um nome exige consultar o estado dos anexos antes de repetir a operação.

## Temporizadores

Para instalar ou atualizar as duas unidades de utilizador, executa os comandos na cópia do repositório que irá publicar os dados. O instalador substitui as unidades com estes nomes. Guarda previamente eventuais personalizações.

```bash
./scripts/install-systemd-timer.sh --with-full
systemctl --user list-timers nifrs-sync.timer nifrs-sync-full.timer
journalctl --user -u nifrs-sync.service -u nifrs-sync-full.service -n 100
```

A base compacta é atualizada ao domingo e a completa no primeiro domingo do mês. Também podes iniciar manualmente o workflow de dados num runner próprio com acesso às fontes portuguesas.

Com `SYNC_LOCAL_DB=true`, cada execução confere o SHA-256 da base de publicação presente em disco e compara o diagnóstico de `nifrs doctor` com o manifesto. Isto também acontece quando as fontes não mudam. Procura no diário a mensagem `base verificada` com a variante, o número de entidades e o de fontes. Se a base de consulta for substituída, a cópia anterior só é descartada depois de conferir o SHA-256 da nova. A execução mensal preserva a escolha de quem usa a base compacta.

Na variante selecionada, a sincronização local executa `nifrs watch sync` se existir um histórico, mesmo quando o SHA-256 da base se mantém. Assim pode entregar um [aviso semanal](acompanhamento.md#notificações-opcionais) pendente. Para evitar que uma execução semanal ou mensal atrase os avisos, podes instalar o [temporizador de entrega local](acompanhamento.md#entregar-avisos-sem-atualizar-a-base). Uma falha do serviço gráfico não interrompe a publicação.

## Comparar versões

Guarda o executável anterior e usa a mesma base e a mesma máquina nas duas medições. O valor por omissão de `--db` é `data/nifrs.sqlite`.

```bash
python3 -B scripts/benchmark.py --binary /caminho/para/nifrs-anterior --output referencia.json
cargo build --locked --release --bin nifrs
python3 -B scripts/benchmark.py --baseline referencia.json --output atual.json
```

Cada uma das 16 consultas tem uma execução de aquecimento e cinco medições, incluindo o arranque da CLI. O script compara os SHA-256 da base e dos resultados JSON e devolve erro se o resultado mudar ou se a mediana aumentar mais de 25% **e** mais de 5 ms. Ajusta `--runs` e `--threshold` (percentagem) se necessário. As consultas incluem `indicators 508085888`, `indicators 506811913`, `market 506362299` e `market 500051070 --cpv 452`. Um binário anterior à v0.16.0 não tem o comando `market`. Se a lista de consultas mudou, mede de novo a referência com o mesmo script. A CI testa a lógica de comparação. As medições com dados reais são locais.

### Tempo e memória da construção

Em Linux e macOS, usa a mesma cache local sem atualizações em simultâneo. Cada comando cria uma base temporária e o respetivo pacote zstd, mede a execução completa e remove os ficheiros no fim. Usa `--work-dir` para escolher um volume com espaço suficiente para a base original e a compactada. Por omissão, usa `target`.

```bash
python3 -B scripts/benchmark_build.py --cache-dir cache/release --binary /caminho/para/nifrs-anterior > anterior.json
python3 -B scripts/benchmark_build.py --cache-dir cache/release > atual.json
```

Acrescenta `--full` aos dois comandos para medir a variante histórica. Confere `inputs_sha256` e as contagens antes de comparar `seconds` e `peak_rss_mib`. O pico mede a memória residente do processo. O estado da cache de disco e a carga da máquina podem alterar os tempos.

Na medição local de 27 de dezembro de 2026, num i5-4278U com 8 GB de RAM, a construção compacta com compressão passou de 261,2 s na v0.12.0 para 255,4 s na v0.12.1. O pico de memória residente passou de 2 220 MiB para 742 MiB. Foi uma execução por versão, com as mesmas 68 fontes em cache e 352 085 entidades. As contagens de cada fonte e o conteúdo das tabelas coincidiram, excluindo os instantes de construção e sincronização e a ordem física das linhas.

### Desempenho do acompanhamento

```bash
python3 -B scripts/benchmark_watch.py --binary /caminho/para/nifrs-anterior > watch-anterior.json
python3 -B scripts/benchmark_watch.py --binary target/release/nifrs > watch-atual.json
```

O ensaio cria bases temporárias com 100, 1 000 e 10 000 entidades fictícias e um contrato por entidade. Em cada edição altera todos os preços, sincroniza, repete a leitura sem mudar a edição e consulta o resumo completo em JSON. Verifica as contagens e o tipo de alteração. Inclui o arranque da CLI e exclui a preparação dos dados. Por omissão faz um aquecimento e cinco medições por dimensão. Ajusta `--sizes` e `--runs` para outros volumes. O tempo com dados reais pode variar conforme o número de contratos e fontes de cada entidade.

Resultados locais de 27 de dezembro de 2026 num i5-4278U com 8 GB de RAM. Cada célula indica a mediana em milissegundos para a v0.14.0 e a v0.14.1, por esta ordem.

| Entidades | Nova edição | Mesma edição | Resumo |
|---:|---:|---:|---:|
| 100 | 18,10 → 15,78 | 4,12 → 3,66 | 4,61 → 4,06 |
| 1 000 | 136,71 → 134,22 | 7,68 → 3,95 | 11,55 → 7,53 |
| 10 000 | 1 409,13 → 1 201,58 | 44,95 → 8,44 | 82,55 → 45,68 |

### Tempo de resposta do painel

Acrescenta `--panel --runs 7` aos dois comandos acima para medir também o pedido HTTP local da primeira página do histórico dos últimos sete dias. O tempo inclui a consulta, a geração da resposta e a transferência. Exclui o arranque do servidor e a apresentação no navegador. O ensaio verifica o total, a lista e o limite de 200 registos. A v0.15.0 inclui na mesma resposta as séries para o gráfico, os montantes de referência e as preferências de aviso.

Medianas locais de sete pedidos após um aquecimento, na mesma máquina e com uma alteração por entidade, em 27 de dezembro de 2026.

| Entidades | v0.14.1 | v0.15.0 |
|---:|---:|---:|
| 100 | 3,07 ms | 2,96 ms |
| 1 000 | 11,80 ms | 12,63 ms |
| 10 000 | 79,43 ms | 82,70 ms |

## Diagnóstico local

`nifrs status` mostra a idade da base e de cada fonte. Na CLI, API e MCP, o JSON preserva os campos existentes e inclui `variant`, `schema_version`, `snapshot_age_days`, `source_age_days` e `warnings`. As idades são calculadas em dias de calendário. Uma data desconhecida fica a `null`. Há um aviso se a base compacta tiver mais de 14 dias ou a completa mais de 45. Os limites permitem uma execução semanal ou mensal em atraso.

`nifrs doctor` abre a base só para leitura, verifica a versão do esquema, as fontes, a contagem FTS5 e a disponibilidade dos resumos do BASE no esquema v11. `--deep` acrescenta `PRAGMA quick_check` e pode demorar vários minutos. `--json` devolve `ok` e o diagnóstico mesmo em caso de erro. Uma falha devolve código 1. Os avisos de antiguidade são informativos. Nenhum dos comandos contacta o GitHub ou altera os dados.

## Antes de publicar os binários

Corre `./scripts/check-release.sh` antes de criar a tag. Por omissão compara o executável instalado com o novo binário em sete repetições por consulta. O script simula uma atualização entre versões num servidor local descartável, incluindo erros de tamanho, SHA-256 e contagem de entidades. Valida ainda a formatação, Clippy, os testes, a integridade da base e a [compatibilidade das interfaces](compatibilidade.md). Guarda os dois relatórios em `target/benchmark-*` e termina com erro se houver regressões. Podes indicar `PREVIOUS_NIFRS`, `BENCH_DB` e `BENCH_RUNS`. Mantém as bases reais fora da CI pública.

Usa a última versão publicada em `PREVIOUS_NIFRS` para [comparar o desempenho](#comparar-versões) e verificar as interfaces. Passa os caminhos das versões mais antigas como argumentos de `check-release.sh` apenas para testar a atualização. Cada executável cria uma base de teste isolada que o novo binário atualiza.

```bash
PREVIOUS_NIFRS=/caminho/0.19.0/nifrs ./scripts/check-release.sh \
  /caminho/0.13.1/nifrs /caminho/0.12.1/nifrs /caminho/0.11.1/nifrs
```

O teste `scripts/check_watch.py` verifica as alterações por NIF, os avisos simulados e a consulta privada em loopback. Aceita como segundo argumento um executável anterior com suporte a `watch` para ensaiar a migração. A CI também executa a opção `--web` com Chrome e Playwright. Para repetir o ensaio localmente, disponibiliza o módulo Node `playwright` e o Chrome e define `NIFRS_CHECK_WEB=1` ao executar `check-release.sh`. A CI usa duas bases sintéticas criadas com a compilação corrente e simula um erro temporário, uma interrupção a meio da transferência, um recurso inexistente e a falha persistente do servidor.
