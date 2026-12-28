# Avisos do Portugal 2030

`nifrs aviso` mostra o que foi aprovado num aviso do Portugal 2030, a partir das operações que a Agência para o Desenvolvimento e Coesão (AD&C) publica no `dados.gov.pt`. Serve para conhecer o histórico de um apoio. Para saber que avisos estão abertos e com que regras, consulta a [lista oficial](https://portugal2030.pt/avisos/).

```bash
nifrs aviso MPr-2024-2
nifrs aviso MPr-2024-2 --limit 50
nifrs aviso "inovação produtiva"
nifrs aviso MPr-2024-2 --json
```

Com um código, o comando mostra o retrato do aviso. As maiúsculas e os zeros à esquerda do número são indiferentes. `PACS-2025-04` e `pacs-2025-4` são o mesmo aviso. Com outro texto, procura no código e na designação os avisos que contêm todos os termos, do ano mais recente para o mais antigo. `--limit` define o número de entidades ou de avisos apresentados.

## Conteúdo do retrato

- **Fundo aprovado.** É a parte financiada pelos fundos europeus. A percentagem compara-a com o custo elegível aprovado e a execução indica quanto desse fundo já foi executado.
- **Fundo por operação.** A mediana e os quartis descrevem melhor o apoio habitual do que a média, que alguns projetos muito grandes podem elevar.
- **Nota das aprovadas.** Alguns programas, como o MAR 2030, não publicam notas.
- **Atividade.** É o CAE da operação, que pode diferir da atividade principal da entidade.
- **Entidades.** Num projeto com vários beneficiários, cada um conta com a sua parte do fundo. A lista está ordenada por esse valor.
- **Outros avisos com a mesma designação.** Só inclui avisos do mesmo programa. A comparação ignora a pontuação e as palavras de ligação. Um apoio que tenha mudado de nome não aparece. Nesse caso, pesquisa por texto.

## Limitações

- A fonte só contém operações aprovadas. Não permite calcular uma taxa de aprovação nem estimar a probabilidade de uma candidatura.
- A nota mais baixa entre as aprovadas não é a nota de corte do aviso.
- Um aviso sem resultados pode ainda não ter aprovações, pode não existir ou pode ter um código diferente. A base não distingue estes casos.
- A AD&C publica alguns beneficiários com um código em vez do NIF, sobretudo em apoios à pesca. As operações em que nenhum beneficiário tem NIF contam para os totais e estão em `operacoes_sem_entidade`. O nifrs não mostra o nome dessas operações, porque pode identificar uma pessoa.
- O PRR e o Portugal 2020 não identificam o aviso nos dados publicados e ficam de fora.

A data indicada é a da publicação dos dados, que chegam com algumas semanas de atraso. Corre `nifrs update` para receber a edição mais recente. O comando funciona com a base já instalada.

## Integrações

Com `--json`, um código devolve o objeto `FundingCall` e uma pesquisa devolve `FundingCalls`, descritos na [especificação](../crates/nifrs-cli/src/openapi.json). Um aviso sem operações devolve `{"found": false, "aviso": "…"}`, com código de saída 0. Estes dados ainda não estão na API HTTP, no MCP nem na interface Web.
