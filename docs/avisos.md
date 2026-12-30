# Avisos do Portugal 2030 e do PRR

`nifrs aviso` mostra o que foi aprovado num aviso do Portugal 2030 ou do Plano de Recuperação e Resiliência (PRR). Usa as operações que a Agência para o Desenvolvimento e Coesão (AD&C) e a Estrutura de Missão Recuperar Portugal publicam no `dados.gov.pt`. Serve para conhecer o histórico de um apoio. Para saber que avisos estão abertos e com que regras, consulta as listas oficiais do [Portugal 2030](https://portugal2030.pt/avisos/) e do [PRR](https://recuperarportugal.gov.pt/candidaturas-prr/).

```bash
nifrs aviso MPr-2024-2
nifrs aviso 01/C05-i14.01/2025
nifrs aviso MPr-2024-2 --limit 50
nifrs aviso "inovação produtiva"
nifrs aviso "prr habitação"
nifrs aviso
nifrs aviso MPr-2024-2 --json
```

Com um código, o comando mostra o retrato do aviso. As maiúsculas e os zeros à esquerda do número são indiferentes. `PACS-2025-04` e `pacs-2025-4` são o mesmo aviso. No PRR podes colar o código como aparece nos documentos, por exemplo `"Aviso N.º 01/C05-i14.01/2025"`.

Com outro texto, procura na fonte, no código e na designação os avisos que contêm todos os termos, do ano mais recente para o mais antigo. Sem código nem texto, lista os avisos mais recentes. `--limit` define o número de entidades ou de avisos apresentados.

## Avisos previstos com histórico

Usa `--previstos` para consultar o Excel do [Plano Anual de Avisos do Portugal 2030](https://portugal2030.pt/plano-anual-de-avisos/). **As datas são previsões.** Antes de preparar uma candidatura, confirma a abertura, os prazos e as regras na [lista oficial de avisos](https://portugal2030.pt/avisos/).

```bash
nifrs aviso --previstos
nifrs aviso --previstos "internacionalização PME" --desde 2027-01-01
nifrs aviso --previstos "norte privada" --limit 20 --json
nifrs aviso --previstos --beneficiario 502286296 --desde 2027-01-01
nifrs aviso --previstos 8614 --todos-beneficiarios --json
nifrs aviso --previstos 8614
nifrs aviso MPr-2025-14 --limit 30
```

O ID identifica uma linha do plano nessa edição. Por exemplo, no Excel de 14 de setembro de 2026, o ID `8614` corresponde a «SICE – Internacionalização das PME – Operações em conjunto». O início previsto é 4 de janeiro de 2027. Para consultar as aprovações de 2025, usa o código histórico `MPr-2025-14` como no último comando.

- **Pesquisa.** Podes combinar termos do ID, nome, programa, data de início, fundo, região, tipo de beneficiário, natureza, modalidade e objetivo específico. Sem `--desde`, aparecem primeiro os inícios previstos a partir de hoje, depois os já passados e por fim as previsões sem data. Com `--desde AAAA-MM-DD`, a data é inclusiva e a lista segue a ordem cronológica. O limite aplica-se às previsões.
- **Dotação e apoio por operação.** A dotação prevista é para todo o aviso. Cada edição histórica mostra o número de operações aprovadas e a mediana do fundo por operação. Uma operação em consórcio conta uma vez. As aprovações de edições diferentes nunca se somam.
- **Beneficiários.** A previsão mostra até três entidades por edição, por ordem decrescente de fundo aprovado individual e, em caso de empate, por NIF. O retrato completo pelo código permite consultar mais entidades. Em algumas edições, a fonte identifica os beneficiários mas regista zero para todos os montantes individuais. Nesses casos, a ordem dos nomes não indica quem recebeu mais. A mediana continua a usar os montantes das operações.
- **Mesma designação.** Compara o programa e a designação sem distinguir acentos, maiúsculas, pontuação e palavras de ligação. Conserva o sentido do sinal `+`. Nos avisos de vários programas (`MPr`), compara o conjunto de programas indicado no plano com os programas das operações aprovadas. A coincidência do nome e dos programas não garante que as regras se mantenham.
- **Sugestões a confirmar.** Nos mesmos programas, uma designação pode prolongar outra. Ignorando números e marcas de edição, o conjunto mais curto tem de conter pelo menos duas palavras distintas e representar pelo menos dois terços do mais longo, sem substituir palavras. Num `MPr` com a mesma designação, uma edição com aprovações em apenas parte dos programas recebe uma indicação própria. Um programa estranho ao plano exclui a edição.
- **Sem histórico comparável.** A previsão continua na lista. Só se usam códigos do Portugal 2030 de anos anteriores ao início previsto, porque o ano do código não permite ordenar as edições dentro do mesmo ano. Sem data de início, o nifrs não sugere edições. Uma mudança de nome também pode impedir a comparação. Podes pesquisar outras edições sem `--previstos`.

### Do NIF ao plano

Para descobrir onde uma entidade já participou, usa `--beneficiario NIF` com `--previstos`. O motor procura o NIF na lista completa, incluindo operações em consórcio e participações sem montante individual discriminado. Só conserva as edições anteriores com a mesma designação normalizada e o mesmo conjunto de programas. Aplica o filtro antes de `--limit`.

Por exemplo, com o plano de 14 de setembro e as aprovações de 15 de dezembro de 2026, a consulta para a NERLEI (`502286296`) com início previsto a partir de janeiro de 2027 encontra as previsões `8541`, `8614` e `8610`. Na `8614`, há uma operação desta entidade em `MPr-2024-5` e uma em `MPr-2025-14`. A sugestão de 2023 tem apenas parte dos programas e fica de fora.

Com este filtro, `historico[].entidades` mostra apenas a entidade pedida. O campo `operacoes` conta os códigos de operação distintos dessa entidade na edição. Os totais e a mediana do aviso descrevem a edição inteira. A participação anterior não determina elegibilidade, e a ausência de resultados pode refletir a cobertura da base.

Para processar várias entidades localmente, a CLI também aceita `--todos-beneficiarios`. Esta opção devolve todas as entidades de cada entrada do histórico, inclusive nas sugestões. Usa `correspondencia == "mesma_designacao"` para limitar um cruzamento a edições comparáveis. As duas opções são mutuamente exclusivas. Sem ambas, mantêm-se os três exemplos habituais.

O filtro por NIF precisa das fontes de operações e de entidades do Portugal 2030. Se faltar uma delas, o nifrs explica a limitação e mantém disponível o plano sem o filtro. Uma consulta vazia com as fontes presentes significa apenas que não se encontrou uma participação comparável nessa edição.

### Dados e atualização

O plano e as aprovações são publicações independentes. O resultado indica a origem do plano e as duas datas quando conhecidas. Segue os IDs do Excel, cuja contagem pode diferir da página. A consulta é local. As bases anteriores continuam a servir para o histórico. Para obter o plano, instala uma base que já o inclua com `nifrs update` ou `nifrs update --full`.

Na construção de ambas as bases, `nifrs build --from-source` descobre o Excel na página oficial e valida o conteúdo antes de substituir a cópia local. Se o portal falhar, tenta a última cópia válida. Na ausência desta, avisa e prossegue sem o plano. A construção sem rede usa `pt2030_plano.xlsx` na pasta de cache. O ficheiro `pt2030_plano.source.json` guarda a ligação e a data da edição associadas ao SHA-256. Sem proveniência confirmada, indica-se a página do plano e a data pode ser desconhecida. O filtro `--only-explicit-licenses` exclui esta fonte, registada como `notspecified`.

## No terminal interativo

Abre `nifrs tui --previstos "SICE" --desde 2027-01-01` ou usa **F2** em `nifrs tui`. Se o terminal intercetar as teclas de função, o comando permite entrar diretamente no plano. O campo de pesquisa das entidades continua a aceitar NIF e nomes.

Para partir de uma entidade, abre `nifrs tui 502286296`. Na lista de resultados ou na ficha, usa **F3** para iniciar uma consulta das previsões com participações anteriores desse NIF. **Enter** abre a edição com o beneficiário já selecionado. Os totais e a mediana referem-se à edição inteira. Usa **Esc** para recuar ou **F2** para alternar entre a ficha e a consulta.

| Teclas | No plano |
|---|---|
| `/` e `d` | Editar a pesquisa ou a data mínima de início. Usa `Ctrl+U` para apagar o campo, `Enter` para aplicar ou `Esc` para cancelar. |
| `x` | Limpar a pesquisa, a data e o filtro por beneficiário. |
| `↑` e `↓` | Escolher a previsão ou, dentro do retrato, a entidade. |
| `←` e `→` | Percorrer as edições anteriores da previsão. |
| `PgUp` e `PgDn` | Percorrer o detalhe quando excede a altura da janela. |
| `Enter` | Abrir a edição histórica selecionada. Dentro do retrato, abrir a ficha da entidade no separador Portugal 2030. |
| `F2` | Alternar entre fichas e plano, mantendo a pesquisa e a edição selecionadas. |
| `Esc` e `q` | Recuar um nível ou sair da aplicação, fora da edição dos filtros. |

Na ficha de uma entidade, `3` mostra os projetos do Portugal 2030 e `4` mostra os do Portugal 2020. A [aplicação de computador](desktop.md) usa as mesmas consultas e acrescenta um calendário interativo.

## Na interface Web

Corre `nifrs serve` e abre **Avisos** em [`/ui`](http://127.0.0.1:8080/ui). O campo de pesquisa aceita os mesmos códigos e textos. Seleciona um aviso para abrir o retrato e uma entidade para abrir a sua ficha. Na ficha, cada projeto do Portugal 2030 e do PRR tem uma ligação para o aviso em que foi aprovado. A [demonstração pública](https://fabiocostagomes.github.io/nifrs/) inclui apenas os avisos das entidades de exemplo.

Com a API local ligada, escolhe **Avisos previstos** em **Consulta**. Indica o tema e, se quiseres, a data mínima de início previsto. Abre o código de uma edição para ver o retrato ou o nome de uma entidade para consultar a ficha. A ligação **Plano Anual de Avisos** no retrato devolve-te aos resultados com os mesmos filtros.

Para restringir as edições ao histórico de uma entidade, preenche **NIF do beneficiário** ou usa **Avisos previstos com histórico deste NIF** no separador **PT2030** da ficha. A coluna **Participação da entidade** mostra as operações desse NIF. A coluna **Operações da edição** inclui todos os beneficiários. **Limpar** recupera o plano completo.

## Conteúdo do retrato

Na [aplicação de computador](desktop.md#operações-de-financiamento), seleciona o total de operações no retrato para abrir a lista completa, ou escolhe a contagem de uma entidade para consultar a participação desse NIF. O campo `codigos_origem` reúne os códigos originais agrupados no retrato. Permite, por exemplo, recuperar os projetos de um aviso do PRR mesmo quando existem diferenças de maiúsculas, zeros ou separadores entre os registos.

O campo `operacoes_sem_atividade` conta as operações sem uma divisão CAE identificável. No Portugal 2030 usa-se a CAE da operação. No PRR usa-se a CAE dos beneficiários finais. O valor `0` da fonte não identifica uma atividade. Cada projeto conta uma vez em cada divisão aplicável e uma só vez na cobertura geral. Por isso, as percentagens por atividade podem somar mais de 100 %. A ausência de atividade é diferente da ausência de entidade. Um projeto pode ter um beneficiário identificado sem CAE conhecida.

- **Fundo aprovado.** É a parte financiada pelos fundos europeus. No Portugal 2030, a percentagem compara-a com o custo elegível aprovado.
- **Fundo por operação.** A mediana e os quartis descrevem melhor o apoio habitual do que a média, que alguns projetos muito grandes podem elevar.
- **Nota das aprovadas.** Cada aviso do PRR tem a sua escala, por exemplo até 5, 20 ou 100. Não compares notas de avisos diferentes sem confirmar a escala. Alguns programas, como o MAR 2030, não publicam notas.
- **Executado e pago.** Indicam que parte do fundo aprovado já foi executada e paga. O valor pago pode incluir adiantamentos.
- **Atividade.** No Portugal 2030 é o CAE da operação, que pode diferir da atividade principal da entidade. No PRR é o CAE indicado para a entidade.
- **Entidades.** Num projeto com vários beneficiários, cada um conta com a sua parte do fundo. A lista está ordenada por esse valor.
- **Outros avisos.** No Portugal 2030 são os do mesmo programa com a mesma designação. A comparação ignora a pontuação e as palavras de ligação. Um apoio que tenha mudado de nome não aparece. Nesse caso, pesquisa por texto. No PRR são os do mesmo investimento, que podem financiar apoios diferentes.

## Diferenças no PRR

A fonte do PRR não tem uma coluna com o aviso. O nifrs obtém-no do código do projeto, que começa pelo do aviso.

- **Designação.** A fonte só publica o nome do investimento. O aviso `01/C05-i14.01/2025`, «Reindustrializar», aparece como «Inovação Empresarial». Pesquisa pelo nome do investimento ou por parte do código, como `C05-i14`.
- **Contratos diretos.** Os projetos contratados diretamente com o beneficiário, como `C05-i16`, não passaram por um aviso e ficam de fora. São poucos, mas de valor elevado.
- **Entidades.** Contam apenas os beneficiários finais. O beneficiário intermediário, que gere o aviso, e os fornecedores não entram na lista.
- **Parcelas.** Na ficha, cada projeto conta uma vez por NIF e papel. Se a fonte repartir o valor da mesma participação por várias linhas, todas as parcelas entram nos totais contratados e pagos da entidade. Os totais do projeto podem incluir outros beneficiários. O ranking conta projetos distintos no papel selecionado. A comparação e a consulta em lote consideram o beneficiário final.
- **Valores que a fonte não publica.** O custo elegível, o fundo executado e o estado dos projetos ficam a `null` ou vazios em JSON.
- **Subvenções e empréstimos.** O fundo aprovado soma os dois. A fonte não esclarece se essa divisão corresponde às condições dadas a cada entidade.

## Limitações

- As fontes só contêm operações aprovadas. Não permitem calcular uma taxa de aprovação nem estimar a probabilidade de uma candidatura.
- A nota mais baixa entre as aprovadas não é a nota de corte do aviso.
- Um aviso sem resultados pode ainda não ter aprovações, pode não existir ou pode ter um código diferente. A base não distingue estes casos.
- Algumas operações não têm uma entidade identificada. Contam para os totais e estão em `operacoes_sem_entidade`. A AD&C publica alguns beneficiários com um código em vez do NIF, sobretudo em apoios à pesca. No PRR, os dados das pessoas singulares são omitidos, o que afeta sobretudo apoios pequenos e numerosos. O nifrs não mostra o nome dessas operações, porque pode identificar uma pessoa.
- O Portugal 2020 não identifica o aviso nos dados publicados e fica de fora.

A data indicada é a da publicação dos dados, que chegam com algum atraso. Corre `nifrs update` para receber a edição mais recente. O comando funciona com a base já instalada.

## Integrações

| Interface | Um aviso | Pesquisa |
|---|---|---|
| CLI com `--json` | `nifrs aviso MPr-2024-2` | `nifrs aviso "inovação produtiva"` |
| API HTTP | `/api/v1/funding-calls/MPr-2024-2` | `/api/v1/funding-calls?q=inovação` |
| MCP | `funding_call` com `aviso` | `funding_call` com `aviso` |

As três devolvem o mesmo. Um código devolve o objeto `FundingCall` e uma pesquisa devolve `FundingCalls`, descritos na [especificação](../crates/nifrs-cli/src/openapi.json). O campo `fonte` vale `pt2030` ou `prr`. Sem texto, a resposta traz os avisos mais recentes. `limit` vale 10 por omissão e vai até 200 na API e no MCP.

Para o plano, `nifrs aviso --previstos --json`, `GET /api/v1/funding-calls/planned` e a ferramenta MCP `planned_funding_calls` devolvem `PlannedFundingCalls`. A pesquisa usa `q` na API e `aviso` no MCP. Ambos aceitam `desde`, `beneficiario` (NIF coletivo em texto) e `limit`. Cada elemento de `historico` inclui `aviso.codigo` para abrir o retrato, `entidades` e `correspondencia` (`mesma_designacao`, `sugestao` ou `sugestao_programas`). Numa base sem o plano, a API devolve 503, a CLI termina com código 1 e o MCP indica erro. Uma pesquisa sem resultados devolve `total` igual a zero.

```bash
curl 'http://127.0.0.1:8080/api/v1/funding-calls/planned?q=PME&desde=2027-01-01&limit=5'
```

No endereço da API, codifica como `%2F` as barras dos códigos do PRR.

```bash
curl "http://127.0.0.1:8080/api/v1/funding-calls/01%2FC05-i14.01%2F2025?limit=5"
```

Um aviso sem operações devolve 404 na API. Na CLI e no MCP devolve `{"found": false, "aviso": "…"}`, com código de saída 0 na CLI.

Na ficha de uma entidade, `aviso_codigo` identifica o aviso de cada operação do Portugal 2030 e de cada projeto do PRR. O campo falta nos contratos diretos do PRR.
