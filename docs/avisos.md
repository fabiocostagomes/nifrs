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

## Na interface Web

Corre `nifrs serve` e abre **Avisos** em [`/ui`](http://127.0.0.1:8080/ui). O campo de pesquisa aceita os mesmos códigos e textos. Seleciona um aviso para abrir o retrato e uma entidade para abrir a sua ficha. Na ficha, cada projeto do Portugal 2030 e do PRR tem uma ligação para o aviso em que foi aprovado. A [demonstração pública](https://fabiocostagomes.github.io/nifrs/) inclui apenas os avisos das entidades de exemplo.

## Conteúdo do retrato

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

No endereço da API, codifica como `%2F` as barras dos códigos do PRR.

```bash
curl "http://127.0.0.1:8080/api/v1/funding-calls/01%2FC05-i14.01%2F2025?limit=5"
```

Um aviso sem operações devolve 404 na API. Na CLI e no MCP devolve `{"found": false, "aviso": "…"}`, com código de saída 0 na CLI.

Na ficha de uma entidade, `aviso_codigo` identifica o aviso de cada operação do Portugal 2030 e de cada projeto do PRR. O campo falta nos contratos diretos do PRR.
