# Operações de financiamento

A consulta local abre uma operação do Portugal 2030, do PRR, do Portugal 2020 ou do MAR 2020 pelo código completo. O aviso agrega várias operações. Por sua vez, cada operação pode ter vários participantes.

```sh
nifrs operacao COMPETE2030-FEDER-03125600
nifrs --json operacao '01/C15-i05/2021.P25'
```

Conserva as maiúsculas, as barras, os sinais `+` e os zeros do código da edição. No exemplo do Portugal 2030, consulta a participação da NERLEI com o comando seguinte.

```sh
nifrs --json operacao COMPETE2030-FEDER-03125600 \
  | jq '.participacoes[] | select(.nif == "502286296")'
```

## Abrir uma operação no terminal

Em `nifrs tui 502286296`, usa **F4** para escolher entre as participações da ficha. Começa na fonte do separador atual quando houver dados. A ficha inclui até 50 linhas por fonte e o mesmo projeto do PRR pode aparecer com vários papéis. Usa as setas ou **j/k** para selecionar uma linha, **Enter** para abrir a operação e **Enter** sobre um participante para consultar o respetivo NIF. **Esc** volta ao nível anterior e **F4** fecha a vista.

Em **F4**, a tecla **/** permite procurar outro código sem alterar a pesquisa de entidades. Se abrires **F4** diretamente no plano ou sem uma ficha, podes escrever o código logo de seguida. Usa **Ctrl+U** para limpar o campo e **Enter** para consultar. Os participantes surgem com os seus valores individuais e o número de parcelas agregadas. O traço indica que o montante é desconhecido.

## Abrir uma operação na Web local

Com `nifrs serve`, abre a ligação da interface Web local. Em **Operações**, cola o código completo e escolhe **Consultar**. Também podes procurar um NIF em **Entidades** e selecionar **Ver operação** nos separadores **PRR**, **PT2030** e **PT2020**. Nesse percurso, o NIF de origem aparece primeiro e **Voltar à entidade** devolve o foco à operação da ficha.

O filtro por NIF, nome ou papel atua sobre as participações. Os montantes globais acima da tabela mantêm-se. Clica numa entidade para consultar a sua ficha ou no código do aviso para explorar as restantes aprovações. As fichas de operações requerem a API local. A demonstração estática não carrega estes dados e a mudança de modo limpa a consulta.

## Consultar vários projetos

Na [aplicação de computador](desktop.md#operações-de-financiamento), a lista **Operações** agrega o apoio por fonte ou por NIF e permite exportar as linhas de todas as páginas. O CSV da ficha de uma operação tem outra unidade de análise. Cada linha corresponde a um participante e ao seu papel nesse projeto.

No ecrã **Aprovações**, o número de operações de um aviso abre a mesma lista. O filtro inclui as grafias publicadas do código desse aviso. Ao partir de um beneficiário do PRR, o papel inicial é **Beneficiário Final**. Há operações sem beneficiário identificado, pelo que a soma das linhas dos beneficiários pode ficar aquém do total do aviso.

A [agenda de conclusões](desktop.md#agenda-de-conclusões) permite selecionar um período por NIF ou carteira e separar datas efetivas de previsões. O calendário contém apenas as previsões sem data efetiva que passaram as verificações de datas.

## Como interpretar

O campo `aprovado` na raiz pertence à operação. O mesmo campo dentro de `participacoes` diz respeito ao participante. Por exemplo, na edição de 15 de dezembro de 2026, a operação acima tem 793 550,37 € aprovados e sete entidades. A participação da NERLEI tem 159 821,04 € aprovados. Os valores podem ter mais de duas casas decimais na fonte. Arredonda apenas ao apresentar.

- **Portugal 2030** apresenta os valores publicados por participante. Um zero publicado mantém-se zero, mesmo que o projeto tenha financiamento. O valor contratado pode incluir custos além do apoio.
- **PRR** separa os papéis. Dentro do mesmo projeto, soma as parcelas do mesmo NIF em cada papel e indica quantas são. O valor contratado por um intermediário, por um fornecedor e pelo beneficiário final pode referir-se à mesma verba. Somá-los duplicaria o financiamento. O aviso é extraído do início do código do projeto quando está presente. Há investimentos diretos sem aviso.
- **Portugal 2020** estima a parte de cada participante multiplicando o apoio pela percentagem publicada. Se faltar a percentagem, a estimativa fica ausente.
- **MAR 2020** identifica o beneficiário principal no próprio ficheiro de operações. Sem um ficheiro separado de participações, o importador atribui-lhe uma quota de 100 % quando o consegue identificar. A data dos participantes corresponde à edição das operações MAR. Tanto no Portugal 2020 como no MAR 2020, a ficha indica `quotas_estimadas`.
- **Cobertura** inclui os NIFs coletivos elegíveis presentes na edição local. Uma participação desconhecida nunca recebe o saldo do financiamento por diferença. O título livre é omitido quando falta um beneficiário coletivo identificado. No PRR, um intermediário ou fornecedor por si só é insuficiente para mostrar o título. Os totais do projeto continuam visíveis. A ausência de um registo de pagamento não prova que não houve pagamento.
- **Datas** de início e de conclusão mantêm-se separadas das respetivas previsões. A data de edição dos projetos pode diferir da dos participantes. Campos ausentes numa edição anterior ficam a `null`.

### Quotas e montantes em falta no quadro 2020

A ficha por NIF agrupa as linhas da mesma operação antes de aplicar o limite. Se uma linha não indicar a percentagem, não há estimativa para essa participação. Uma percentagem explícita de 0 % mantém o seu significado. O valor aprovado da operação continua visível mesmo que a parte do NIF seja desconhecida.

A resposta JSON em `pt2020` inclui `operacoes_sem_percentagem`, `operacoes_sem_aprovado_estimado` e `operacoes_sem_executado_estimado`. Os contadores de lacunas são opcionais e omitem-se quando valem zero, incluindo nos resumos de lote e de comparação. Os dois últimos já incluem a falta de percentagem. Não se somam estes indicadores. O dossiê e as fichas mostram a cobertura de cada soma quando incompleta e omitem a taxa de execução nesse caso. A cobertura refere-se a toda a seleção, incluindo as operações fora do detalhe apresentado.

Os totais numéricos agregam apenas as participações calculáveis e mantêm o valor numérico zero quando não há parcelas conhecidas. Nos resumos JSON de comparação e lote, `pt2020_sem_estimativa_count` conta as operações sem apoio aprovado individual estimável. Quando todas são desconhecidas, a célula do apoio no CSV de lote fica vazia. No Portugal 2030, os valores individuais publicados continuam a ser lidos diretamente, mesmo sem percentagem.

## Integrações locais

Com `nifrs serve`, usa `GET /api/v1/funding-operations/{codigo}`. Codifica cada barra como `%2F`, cada espaço como `%20` e cada sinal `+` como `%2B`. Por exemplo, `GET /api/v1/funding-operations/01%2FC15-i05%2F2021.P25`. No MCP, usa `funding_operation` com o argumento `codigo` sem codificação de URL.

As respostas de sucesso têm o esquema `FundingOperation` da [especificação local](../crates/nifrs-cli/src/openapi.json). Um código ausente devolve HTTP 404. Na CLI em JSON e no MCP devolve `{"found":false,"operacao":"…"}`. Um código inválido é um erro. A consulta não precisa de credenciais, de rede nem de ficheiros privados.
