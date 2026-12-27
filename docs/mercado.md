# Relações, concentração e comparação

Na interface Web, abre uma ficha e seleciona «Relações, concentração e comparação». A rede funciona também na demonstração pública. A concentração e a comparação precisam de `nifrs serve`.

## Rede de relações

A rede mostra as principais entidades de cada tipo de ligação, até seis por tipo ou quatro em ecrãs estreitos.

| Ligação | Origem | Sentido da seta |
|---|---|---|
| Contratos | Portal BASE | Do comprador para o fornecedor |
| Parcerias em fundos | PRR, PT2030, PT2020 e EU FTS | Sem seta |
| Subvenções | IGF | De quem concede para quem recebe |
| Grupo económico | GLEIF | Da empresa-mãe para a subsidiária. Outras relações não têm seta |

Seleciona uma entidade para ler as ligações, mostrar as que faltam ou abrir a ficha. Seleciona um tipo na legenda para o ocultar. No teclado, usa as setas para mudar de entidade. A tabela por baixo da rede contém as mesmas ligações. A rede aceita até 60 entidades.

Uma parceria significa que as duas entidades participam no mesmo projeto. O valor é o do projeto e não o de uma transferência entre elas. As empresas estrangeiras do GLEIF sem NIF português aparecem na rede, mas não têm ficha.

## Concentração por ano

```bash
nifrs market 500051070
```

O comando mostra, por ano e por papel, o peso da principal contraparte e das três principais no valor dos contratos. Os totais do período coincidem com os de `nifrs analyze`.

- O valor total inclui os contratos sem contraparte identificada, como os celebrados com pessoas singulares, que o nifrs exclui. O campo `contratos_sem_contraparte` indica quantos são.
- Um contrato com vários compradores ou fornecedores conta pelo valor integral para cada um. Nas três principais, conta uma única vez.
- `parcial` assinala o ano em que a base foi construída. Os contratos desse ano ainda podem aumentar.

## Comparação com entidades semelhantes

A comparação usa as categorias dos contratos (CPV), porque o CAE pode não corresponder ao que a entidade vende ao Estado. Em cada papel, o nifrs escolhe o grupo CPV com mais valor entre os que têm pelo menos três contratos, para que um único contrato elevado não defina a categoria. Se nenhum tiver três, escolhe o de maior valor. Para escolher outra categoria, indica entre dois e oito algarismos.

```bash
nifrs market 500051070 --cpv 452
```

A posição ordena por valor todas as entidades coletivas identificadas nessa categoria, no período da base instalada. As entidades semelhantes cumprem estes critérios.

1. Têm pelo menos três contratos na categoria e no mesmo papel.
2. O valor total fica entre um décimo e dez vezes o da entidade consultada.
3. São as 20 com o valor mais próximo, em proporção.

O nifrs só apresenta medianas com cinco ou mais entidades semelhantes e se a entidade consultada também tiver pelo menos três contratos. Cada indicador inclui a mediana e os quartis (`q1` e `q3`), que delimitam a metade central.

Um contrato com vários códigos conta em cada categoria pelo valor integral. Por isso, as quotas de categorias diferentes não devem ser somadas. A semelhança baseia-se na categoria e no valor dos contratos públicos. Não significa que as entidades concorram entre si nem que uma diferença seja irregular.

## Integrações

Os mesmos dados estão em `nifrs market <NIF> --json`, em `GET /api/v1/entities/{nif}/market?cpv=452` e na ferramenta MCP `entity_market`. O nifrs calcula os resultados a pedido. Os relatórios HTML e Markdown incluem a concentração e a comparação na categoria inicial.

As bases publicadas a partir da v0.16.1 têm um índice próprio para estas consultas. Sem esse índice, o resultado é igual, mas a primeira consulta das entidades com mais contratos na base completa pode demorar mais de dez segundos. Corre `nifrs update --full` para o receber.
