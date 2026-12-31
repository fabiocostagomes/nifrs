# nifrs para computador

A aplicação reúne a pesquisa de entidades, a contratação pública, os fundos europeus e a análise por setor e concelho. Os resultados dependem da edição local do nifrs. A barra inferior indica a data da base e quantas entidades e fontes estão disponíveis.

## Começar

Em Linux, abre o atalho **nifrs** se estiver instalado. Para usar o pacote já compilado no projeto, executa `./desktop/abrir` na raiz. Podes indicar uma base com `./desktop/abrir --db=/caminho/nifrs.sqlite`.

- Em **Visão geral**, pesquisa por nome ou NIF. Usa **Ctrl+K** (**⌘K** no macOS) para selecionar o campo de pesquisa da vista atual. Se não existir, abre **Entidades**.
- Na pesquisa de entidades, usa **↑** e **↓** para escolher uma linha e **Enter** para abrir a ficha. **Esc** regressa à pesquisa. Em **Comparar**, **Enter** adiciona a entidade à seleção. Se o mesmo nome aparecer em vários NIFs nos resultados, a aplicação assinala a coincidência. Confirma o NIF antes de escolher.
- A barra lateral recolhe com as duas setas junto ao logótipo. Ao alternar entre áreas, manténs os filtros da sessão. Uma ligação para uma consulta específica substitui os filtros dessa área.
- Em **Fontes e dados**, pesquisa uma fonte ou organismo. O filtro **Com aviso** mostra as fontes assinaladas pelo diagnóstico. Abre o nome para distinguir a data de edição da data de incorporação e confirmar as exclusões por privacidade e as linhas sem correspondência. **Verificar base** executa o diagnóstico local. **Escolher base** valida outro ficheiro e **Reler base** volta a carregar a edição em uso.

### Pesquisa rápida

Usa **Ctrl+Shift+K** (**⌘⇧K** no macOS) ou a lupa da barra inferior a partir de qualquer secção. Fecha primeiro uma ficha ou um editor aberto. O atalho **Ctrl+K** mantém a pesquisa da vista atual.

- Para consultar uma entidade, escreve o nome ou cola um NIF coletivo, por exemplo `PT 502 286 296`. A validação do NIF é a mesma da consulta em lote. O nome pode estar associado a mais de um NIF. Confirma o identificador antes de abrir. Quando há mais de cinco resultados, **Ver mais em Entidades** aplica aí a nova pesquisa.
- Para encontrar uma previsão indica o número do plano, por exemplo `8614`. Para um aviso com aprovações usa `MPr-2024-5`. A pesquisa também reconhece palavras das duas designações.
- Para abrir uma operação, cola o código completo com a grafia publicada, como `01/C15-i05/2021.P25`. Para um contrato ou anúncio, escreve o identificador do Portal BASE com `#`, por exemplo `#10657232` ou `#365197`.
- Usa as setas para selecionar e **Enter** para abrir. **Esc** regressa à secção de origem com os filtros que tinhas. Seguir uma ligação explícita para outra secção aplica aí os filtros da ligação.

A pesquisa mostra até cinco resultados por categoria, sem histórico de consultas. Pesquisa os dados públicos locais. As notas, lembretes e carteiras privadas ficam fora da pesquisa.

## Entidades, comparação e acompanhamento

1. Pesquisa `508085888` e abre a ficha. Em **Resumo**, seleciona a CAE para consultar o setor. **Fundos** reúne PRR, Portugal 2030, Portugal 2020, MAR 2020 e fundos de gestão direta da UE. Nos projetos com código de aviso, segue a ligação até às aprovações. Usa **Voltar** ou **Esc** para recuperar a ficha anterior.
2. Em **Contratos**, alterna entre fornecedor, comprador, anúncios, modificações e análise. O resumo histórico pode abranger mais anos do que as listas de contratos. Em **AT e IGF**, consulta benefícios fiscais, subvenções e doações. **Relações**, **Mercado** e **Indicadores** mostram parceiros, grupos económicos, concentração por categoria, séries anuais e dados setoriais quando disponíveis.
3. Usa **Dossiê** para guardar a ficha em Markdown ou HTML imprimível. Em **Entidades**, limpa os filtros e usa **Enriquecer lista** para ler NIFs de um TXT ou CSV e guardar os resultados em CSV.
4. Adiciona a entidade à comparação e procura outra, por exemplo `500051070`. Em **Comparar**, as barras usam a mesma escala em cada linha e o valor absoluto de cada montante. Seleciona o período do indicador para ver as fontes que o sustentam. Os anos em falta interrompem o intervalo apresentado. A seleção de duas a dez entidades dura até fechares a aplicação ou releres a base.
5. Escolhe **Acompanhar** na ficha. A primeira leitura guarda uma referência local. **Acompanhar → Alterações → Sincronizar** compara os dados com a última observação e mostra as diferenças por data de deteção. A lista de entidades também dá acesso ao histórico de cada NIF. A remoção pede confirmação e elimina também o histórico local desse NIF.

A pesquisa mostra até 100 entidades por consulta. Refina os resultados por fonte, sede, CAE, estatuto PME, startup e CPV de fornecimento. A ficha apresenta até 200 registos detalhados por fonte. Os totais podem incluir mais registos. Na comparação, **Sem fonte** indica que faltam dados necessários à consulta. **Sem registos** indica que a fonte está presente e não há registos para a entidade nesse papel. **Sem valor** indica que há registos mas nenhum tem montante disponível. **Sem estimativa** aplica-se à quota do PT e MAR 2020 quando não é possível calculá-la. A cobertura de cada fonte pode ser parcial.

### Comparar e preparar uma reunião

Em **Comparar**, adiciona os NIFs um a um. Escolhe uma **Referência** para manter essa entidade à vista ao percorrer a tabela na horizontal. A escala mede o valor absoluto por linha e mantém o sinal dos valores. Cada fonte tem o seu universo e período. Evita somar linhas ou colunas. Um mesmo contrato pode figurar em várias entidades. A data do resumo histórico do BASE indica a edição, sem restringir os contratos a esse dia.

Experimenta `502790024`, `504527380` e `503933813`. Na base de dezembro de 2026, a primeira entidade tem quatro anúncios sem preço base. A segunda tem montante contratado ou estimado em 52 de 53 registos EU FTS e consumido em 44. A terceira tem preço em 1394 de 1402 anúncios. Os valores conhecidos entram na soma, inclusive um zero publicado. Na ficha, a contagem abrange a seleção inteira, mesmo quando o detalhe mostra apenas as primeiras linhas.

**Exportar comparação** permite escolher entre dois ficheiros locais. Ambos incluem nome, NIF e dados da seleção. Guarda-os em local privado. As notas pessoais e os nomes das carteiras ficam de fora.

- **Relatório A4 · HTML** abre sem rede e permite imprimir ou guardar em PDF no navegador. Cada grupo inclui a referência e até duas outras entidades. A impressão pode variar com o tipo de letra e as margens do navegador.
- **Folha de cálculo · CSV** inclui uma linha por entidade e indicador, assinala a referência e conserva o valor numérico disponível sem o arredondamento da vista. Usa ponto e vírgula como separador e vírgula decimal. Quando falta o valor, o campo fica vazio e a coluna de cobertura indica o motivo. Um subtotal tem a indicação **Parcial** e o número de registos sem valor.

### Carteiras privadas

1. Abre **Carteiras → Nova carteira**. Dá um nome à lista e cola, por exemplo, `502286296,500330212,508085888`. Usa **Adicionar NIFs**, revê os nomes e só depois escolhe **Guardar carteira**. Podes juntar até 500 NIFs coletivos diferentes por carteira. O motor valida as novas entradas contra a edição em uso e assinala os registos rejeitados. **Cancelar** permite descartar as alterações.
2. Na ficha de uma entidade, **Carteira** permite criar uma lista ou acrescentar a entidade a uma já existente. Em **Acompanhar → Cruzamentos**, usa o ícone de pasta junto à origem para guardar a lista temporária, a seleção da comparação ou as entidades acompanhadas. Só são acrescentados os NIFs em falta.
3. Volta a **Carteiras** e abre a lista. Filtra por nome ou NIF, abre uma ficha, escolhe entidades para comparar ou usa **Cruzar avisos** para consultar a carteira completa. Para comparar, confirma ainda as entidades selecionadas noutras áreas.
4. **Editar carteira** permite mudar o nome, acrescentar NIFs e retirar linhas. **Apagar carteira** remove a lista após confirmação. Estas ações mantêm as outras carteiras, o acompanhamento, os avisos e as notas.
5. Ao mudar de base, os nomes são lidos de novo. Os NIFs ausentes ficam assinalados e são preservados na carteira. Quando voltares à edição anterior, as entidades ficam novamente disponíveis. **Atualizar carteiras** relê alterações feitas noutra janela.

### Financiamento da carteira

Em **Carteiras**, abre uma lista e escolhe **Financiamento**. Se indicares um nome ou NIF na pesquisa, os totais e as participações em comum são recalculados para as entidades visíveis. A edição das operações pode ser diferente da edição das participações. Ambas são indicadas no CSV.

1. Cria uma carteira de exemplo com `502286296,501668454,500971285`. Na edição de dezembro de 2026 do Portugal 2030, a NERLEI, a AIDA e a AEBRAGA acumulam 41 participações em 36 projetos distintos. **Por entidade** apresenta o apoio de cada uma. O número de projetos abre a lista individual. Usa **Todas as entidades** para regressar ao grupo.
2. Em **Por projeto**, ativa **Só projetos partilhados**. Neste exemplo há quatro projetos em que participam pelo menos duas entidades da seleção. Abre **Participações do grupo** em `COMPETE2030-FEDER-03125600` para consultar os três valores. A soma de 515 569,68 € diz respeito às entidades escolhidas. O código abre a ficha completa, com os sete participantes e o total da operação.
3. Experimenta outras fontes. No PRR escolhe entre **Beneficiário Final** e **Beneficiário Direto**. O resumo da carteira exclui contratos de fornecimento, parcerias e intermediação. Na ficha da entidade encontras os outros papéis. Portugal 2020 e MAR 2020 apresentam [estimativas individuais](operacoes.md#como-interpretar) em separado. Um travessão significa ausência de valor. Um zero publicado continua visível.
4. **Exportar CSV** em **Por entidade** cria uma linha por entidade, com o número de projetos e a cobertura dos valores. Em **Por projeto** cria uma linha por NIF e projeto, mesmo que haja vários pagamentos ou parcelas no mesmo papel. Cada exportação inclui a seleção completa, com os nomes e NIFs. O nome da carteira e as notas privadas ficam de fora. Se a carteira mudar durante a consulta, atualiza-a antes de exportar.

### Contratação da carteira

1. Em **Carteiras**, cria uma lista com `600011712`, `500649995` e `503257400`. Escolhe **Contratação**. **Fornecimentos** mostra contratos com membros da carteira como fornecedores. **Compras** faz a pesquisa do lado dos compradores.
2. **Vários membros no mesmo papel** exige pelo menos dois NIFs diferentes da lista no lado escolhido. **Entre membros da carteira** exige um comprador e um fornecedor diferentes, ambos da carteira. Em qualquer caso, o contrato também pode incluir entidades externas.
3. Na edição de dezembro de 2026, os três NIFs dão 47 contratos de fornecimento, dos quais 10 com as duas fornecedoras. Em **Entre membros da carteira**, o contrato `10540136` vale 13 527,54 € e conta uma vez. O preço por entidade é o do contrato completo. Somar as linhas duplicaria esse preço.
4. Alterna entre **Membros da carteira** e a outra parte dos contratos. A pesquisa por NIF ou nome filtra a tabela visível. O cabeçalho continua a descrever toda a seleção. As partes só incluem NIFs coletivos identificados na edição local.
5. Seleciona o número ao lado de uma entidade ou **Ver contratos** para toda a carteira. A lista mantém os critérios enquanto ajustas o CPV, as datas e as partes. **Totais** agrega os contratos por ano e **Exportar CSV** inclui toda a seleção, sem repetir o preço por participante. O ficheiro contém os NIFs e nomes públicos dos intervenientes e omite o nome privado da carteira.
6. Seleciona o nome da carteira para regressar à análise. O **×** retira o filtro da carteira. Se alguém editar ou remover a lista durante a consulta, a aplicação pede que a voltes a abrir.
7. Em **Compras → Todos os contratos**, **Ver anúncios** procura os membros no campo do comprador. Os anúncios podem ainda não ter contrato. A relação entre membros e a pesquisa na tabela de contratos não se aplicam aqui. Para experimentar, cria uma carteira com `500900469`, `508142156` e `509540716`. Na edição de dezembro de 2026, entre 31 de dezembro e 31 de janeiro de 2027, há 32 atos com prazo, incluindo alterações.

### Operações de financiamento

1. Em **Operações**, escolhe Portugal 2030, PRR ou PT e MAR 2020. Pesquisa parte do código, aviso ou título. Para procurar o código completo, usa `#COMPETE2030-FEDER-03125600` ou `#01/C15-i05/2021.P25`. Combina a pesquisa com o programa, investimento ou estado, consoante a fonte. **Repor** limpa os filtros dessa fonte.
2. Sem NIF, cada linha representa uma operação e mostra os respetivos valores globais. Indica um NIF coletivo para ver apenas as suas participações. Também podes abrir esta lista na ficha em **Fundos**. No PRR, confirma o papel selecionado. Cada consulta soma as parcelas do mesmo papel numa só linha por projeto. Para comparar papéis, muda de opção e mantém os montantes separados.
3. Em **Aprovações**, abre `MPr-2024-5` e seleciona o número de operações. Na edição de 15 de dezembro de 2026 aparecem 21 operações com um total aprovado de 32 088 229,71 €. Indica `502286296` para restringir o resultado à NERLEI. Também podes selecionar o número de operações diretamente na linha desse beneficiário no aviso.
4. A tabela mostra 100 linhas por página. A contagem e o total abrangem toda a seleção. Quando há montantes em falta, a aplicação diz quantas operações têm valor. **Exportar CSV** inclui a seleção completa e identifica o âmbito dos montantes na segunda coluna. Nas consultas por entidade inclui o NIF. Podes cancelar sem perder o ficheiro que já existia no destino.
5. No aviso, expande **Distribuição, execução e atividades**. Seleciona o número ao lado de uma divisão da CAE ou de **Sem atividade identificada** para ver os projetos correspondentes. O filtro aplica-se ao projeto. No PRR considera as atividades de todos os beneficiários finais, mesmo que indiques um único NIF para consultar a sua participação.

### Agenda de conclusões

Em **Operações**, escolhe uma fonte e usa **Conclusões**. Podes indicar um NIF, limitar a pesquisa a um aviso ou programa e combinar a data com os outros filtros. A agenda também está em **Carteiras → Financiamento**. Aí começa por agrupar os projetos em comum para apresentar uma única data por operação.

| Critério | O que a edição permite consultar |
| --- | --- |
| **Só data prevista** | A previsão tem uma data válida e a fonte não indica a conclusão efetiva. Uma previsão passada continua visível se não limitares o intervalo. |
| **Com data efetiva** | A fonte indica uma data de conclusão. A previsão original continua disponível na ficha. |
| **Datas a confirmar** | Há uma data inválida ou o marcador `9999-12-31`, a conclusão antecede o início registado ou a data efetiva é posterior à edição das operações. Abre o projeto para ler o motivo. |
| **Sem data de conclusão** | Não há data prevista nem efetiva no registo. Também abrange edições antigas sem essas colunas. |

Os limites são inclusivos. **Próximos 90 dias** começa hoje e inclui os 89 dias seguintes. **Limpar datas** mantém o critério. Os projetos com data válida aparecem por ordem cronológica. Em **Por entidade**, a carteira apresenta os membros com projetos na seleção e agrega as suas próprias participações. Os valores pertencem aos projetos selecionados e não representam pagamentos previstos nesse período.

Exemplo com a edição de dezembro de 2026. Em **Operações → Portugal 2030**, indica `502286296` e escolhe **Conclusões → Só data prevista**. De 30 de dezembro de 2026 até 31 de janeiro de 2027, encontras `PESSOAS-FSE+-01226400`. Com os mesmos critérios em **Carteiras → Financiamento**, podes rever os prazos de vários clientes. Para testar o aviso de inconsistência, procura `#COMPETE2030-FEDER-00009900` sem NIF em **Datas a confirmar**.

Com **Só data prevista**, usa **Exportar** e escolhe o formato.

- **Guardar CSV** inclui a seleção completa. Na carteira, **Por projeto** mantém uma linha por participação e **Por entidade** resume os projetos de cada NIF. As linhas de operação incluem as datas disponíveis e a referência usada no calendário.
- **Guardar calendário** cria um ficheiro `.ics` com um evento provisório de dia inteiro por projeto. Mesmo que seleciones uma carteira com vários participantes, o projeto aparece uma vez. Não há alarmes, tempo ocupado ou sincronização automática. Limita o intervalo antes de exportar se quiseres apenas datas futuras.
- O calendário inclui a fonte, a referência e as datas, sem nomes de entidades, NIFs, montantes, notas ou nome da carteira. Se o código puder confundir-se com um identificador pessoal, o evento usa uma referência abreviada. Procura essa referência no CSV por projeto. Conserva o CSV num local privado.

Uma previsão ultrapassada não prova atraso nem incumprimento. Confirma o calendário com a entidade e a fonte da operação. A verificação face à edição exige uma data da fonte. Se faltar, a agenda só pode conferir as datas disponíveis na operação.

### Ficha de operação

Procura `502286296` em **Entidades**. Em **Fundos**, seleciona `COMPETE2030-FEDER-03125600` na secção Portugal 2030. Compara o total aprovado com a linha destacada da entidade. Os campos de datas e condições distinguem início previsto, início efetivo, conclusão e financiamento. Podes abrir o aviso original ou a ficha de outro participante e regressar com **Voltar**.

A tabela pesquisa por nome, NIF ou papel. **Exportar CSV** inclui os registos filtrados com os montantes individuais, sem replicar o apoio global em cada linha. No PRR um NIF pode ter vários papéis. No Portugal 2020 e MAR 2020 os valores por entidade são estimativas. Consulta o [guia de operações](operacoes.md) para interpretar esses valores e a cobertura dos beneficiários.

### Entidades de um setor e de um concelho

Em **Setores** ou **Concelhos**, escolhe uma divisão ou um município e abre **Explorar entidades**. Para entrar diretamente num cruzamento, escolhe um dos grupos no fim do retrato. Por exemplo, no Porto escolhe a divisão 62 e depois **Portugal 2030 · aprovado**. O mesmo resultado está disponível em **Setores → 62 → Explorar entidades**, selecionando Porto e a mesma fonte.

A lista usa o concelho identificado na base e o prefixo CAE da entidade. O concelho da sede pode diferir do local de execução de um projeto. A CAE de uma operação também pode diferir da CAE da entidade. A cobertura indica quantas entidades têm cada um destes atributos locais. Em edições sem concelho normalizado a consulta usa a sede. A lista inicial inclui até 400 concelhos normalizados ou 200 sedes antigas.

- Filtra por nome, NIF, estatuto PME ou startup. Escolhe uma fonte para ordenar por valor e consultar o número de registos de cada NIF. O PRR considera projetos distintos como beneficiário final e reúne todas as parcelas do mesmo NIF. O Portugal 2020 e MAR usam a quota estimada. No BASE, o mesmo contrato pode constar de várias fichas.
- Uma entidade com registos pode não ter valor publicado. Uma soma parcial exclui parcelas sem valor. Zero é um valor conhecido. As contagens de indicadores tratam compras e fornecimentos do BASE em separado. Os totais de fontes diferentes não constituem uma medida única de financiamento.
- Abre o nome para consultar a ficha ou usa **+** para comparar. **Carteira** guarda a seleção completa até 500 entidades. **CSV** cobre todas as páginas, com a precisão disponível e uma coluna de cobertura por indicador. Se escolheres uma fonte, o ficheiro inclui só os indicadores dessa fonte. Confere os nomes e NIFs antes de partilhar o ficheiro.
- No terminal, `nifrs grupo --cae 62 --concelho Porto --json` devolve todos os membros da interseção e a cobertura da edição. Podes usar apenas um dos filtros. O nome é exato, sem distinguir acentos ou maiúsculas, e o prefixo é literal, incluindo zeros iniciais. A lista completa por município está disponível em `nifrs region --top 400`.

### Histórico de alterações

Em **Acompanhar → Entidades**, usa **Ver alterações** na linha do NIF ou abre **Alterações** para consultar a lista inteira. Ao entrar e ao selecionar **Sincronizar**, a aplicação compara a edição local com a última observação. Esta ação não descarrega dados. A deteção usa a hora da observação, que pode ser posterior à data do ato publicado. Os filtros e a paginação consultam apenas o histórico guardado.

- Seleciona o período de deteção, a entidade, a fonte, o tipo e o mínimo em euros. O mínimo é inclusivo e aceita até duas casas decimais. Zero inclui registos sem montante. O número de resultados abrange todas as páginas, com 50 alterações por página.
- O valor de referência é o maior dos valores de referência das linhas de uma mesma chave. O BASE usa o preço final ou, se não existir, o contratual. O PRR usa o contratado ou o pago. O Portugal 2030 usa o aprovado, o executado ou o pago, por esta ordem. No Portugal 2020 e MAR, o valor corresponde ao apoio aprovado ou executado da operação inteira. Um aumento de 100 € num registo de 10 000 € passa um filtro de 5 000 €.
- Abre uma alteração para ver a ficha e, quando aplicável, o contrato ou a operação na edição atual. Numa linha com dois valores conhecidos, o ecrã distingue o montante atual da variação. Uma chave com várias parcelas conserva cada linha de cada leitura separadamente, pois a fonte pode não fornecer uma correspondência entre parcelas.
- **Resumo CSV** inclui nome, NIF, fonte, tipo, contagem, período e mínimo para todas as páginas dos filtros ativos. O ficheiro permite identificar as entidades acompanhadas. Guarda-o em local privado. As notas, as opções de notificação e o detalhe dos valores observados ficam de fora.

## Contratação e análise

Na visão geral, seleciona um mês no gráfico para abrir os contratos publicados nesse período. Cada contrato contribui uma vez para o número e valor mensal, mesmo com vários fornecedores. O mês mais recente pode estar incompleto.

- **Contratos → Publicados** pesquisa por objeto, número, NIF de uma das partes, prefixo CPV ou data de publicação. Para abrir um identificador exato, antepõe `#` ao número. As listas têm páginas de 100 registos.
- Em **Partes**, indica o NIF do comprador, do fornecedor ou ambos. Os papéis têm de coincidir no mesmo contrato. Experimenta comprador `503692310` e fornecedor `PT 502 286 296`. A seta entre os campos inverte os papéis. Combina-os com uma palavra do objeto, um CPV ou um intervalo de datas. **Filtrar** junto a uma parte no detalhe fixa o seu NIF no papel certo. Nos anúncios podes filtrar apenas o comprador.
- Também podes abrir a ficha da NERLEI e selecionar **Relações**. A contagem junto a um comprador ou fornecedor abre a lista dos contratos entre ambos. Em **Contratos** na ficha, **Ver todos os contratos** abre os resultados do papel selecionado para além dos 200 que podem aparecer na ficha. **Ver todos os anúncios** inclui os registos sem prazo.
- **Totais** resume toda a pesquisa por ano, incluindo as páginas que ainda não abriste. Seleciona o ano para restringir o intervalo. Os contratos conjuntos contam uma vez e conservam o preço integral do contrato. O valor não é repartido pelas entidades. Em anúncios, o resumo usa o preço base. A contagem **Com preço** indica quantos valores estão disponíveis.
- **Totais → Exportar CSV** inclui toda a seleção num ficheiro UTF-8 delimitado por ponto e vírgula. Há uma linha por contrato ou anúncio, com nomes e NIFs das partes identificadas. As várias partes de cada papel ficam na mesma célula, separadas por `|`. Os preços em euros usam vírgula decimal. Uma célula de preço vazia significa que o valor é desconhecido. Podes cancelar durante a escrita.
- **Anúncios** usa a data limite para propostas e começa no dia de hoje. Podes limitar a lista por tipo de ato, desde procedimentos e concursos urgentes até alterações, prorrogações ou retificações. Cada ID representa um ato. Vários atos podem repetir um número ou referir-se à mesma compra. A soma de preços base não representa o valor adjudicado.
- Em **Todos os prazos**, limpa as duas datas para incluir os anúncios sem prazo. **Datas a confirmar** inclui prazos anteriores à publicação e datas inválidas ou sem publicação verificável. Esta opção e **Sem data limite** limpam o intervalo. **Totais** separa os três grupos. Com **Exportar CSV** levas também o número, o tipo de ato, a publicação e a classificação do prazo. A agenda inicial considera até 100 atos com datas utilizáveis. Confirma sempre a hora e a situação nas peças do procedimento.
- Em **Anúncios** e **A terminar**, **Totais → Guardar calendário** gera um ficheiro iCalendar de todas as páginas, com um evento provisório por identificador com data utilizável. O prazo estimado do contrato respeita a opção de cálculo selecionada. Os eventos ocupam o dia inteiro, deixam o horário livre e não têm alertas. Incluem a referência BASE e a data. Os nomes, NIFs, montantes e dados privados ficam de fora. A exportação não é uma subscrição. Ao receberes dados novos, verifica o que mudou antes de voltares a importar.
- No detalhe de um contrato, **Ver histórico** mostra adjudicação, assinatura, fecho, concorrência e alterações de preço e prazo. Em `#10657232`, compara o preço contratual com os dois aditamentos. A diferença usa o valor mais recente de cada coluna. Para atos do mesmo dia com valores distintos, o asterisco identifica que se usou a ordem de importação para desempatar. Confirma a sequência nos documentos do contrato antes de tirar conclusões.
- No histórico, **Anúncio 287/2024** leva ao anúncio original. Em **Ver procedimento**, podes voltar aos contratos desse anúncio e exportá-los em conjunto. O cruzamento usa o ID do anúncio. Se o número procurado ficar de fora de um intervalo de datas ou de outros filtros, podes repetir a pesquisa por ID exato sem esses filtros.
- A ligação a contratos públicos do PRR exige uma referência explícita ao ID do BASE. Vários registos do PRR podem corresponder ao mesmo contrato. Consulta os valores separadamente. No contrato `#10690126` há quatro referências. A categoria CPV mostra as descrições disponíveis e os códigos adicionais que constam do índice.
- Em **A terminar**, escolhe entre o prazo inicial e o último prazo conhecido. A data depende da duração usada no cálculo.
- **Rankings** mostra até 100 entidades em cada uma das nove classificações. Os filtros de ano, papel e imposto dependem da fonte. Em **Setores**, experimenta a CAE `62`. Em **Concelhos**, pesquisa `Porto`. A sede e a CAE têm cobertura parcial.

### Seguir os atos de um anúncio

Um procedimento pode ter vários anúncios, por exemplo quando o prazo é prorrogado. Com uma base que inclua as referências entre atos, pesquisa `#423530` em **Contratos → Anúncios**, limpa as datas e abre **Ver procedimento**. A tabela liga o anúncio à alteração `#420979`, que passou o prazo de 8 de setembro para 8 de outubro de 2029.

- Cada linha compara o prazo e o preço base com os do ato anterior indicado na fonte. A diferença entre prazos conta dias de calendário. Fica em branco se uma das datas faltar ou for incoerente. A tabela mostra até 100 atos.
- **Relação entre atos** filtra os anúncios com ato posterior, os últimos de uma série e as ligações a confirmar. **Sem ato posterior identificado** reúne os últimos atos e os anúncios sem ligações. O CSV inclui esta classificação.
- Uma ligação só é aceite se o número, o comprador e a ordem das datas de publicação coincidirem. Uma referência a um anúncio ausente da base ou publicado no mesmo dia fica **a confirmar**. Se dois atos seguirem o mesmo anúncio, só o mais recente encerra a série. Com a mesma data, ficam ambos por confirmar.
- A agenda da visão geral e **Guardar calendário** excluem os anúncios com ato posterior e as ligações a confirmar, mesmo que o ato seguinte fique fora da pesquisa. A lista e o CSV mantêm todos os atos.

A ausência de um ato posterior só se refere à edição local. As bases construídas antes desta versão não têm as referências. Nesse caso o filtro não aparece e a aplicação indica que não é possível verificar os atos posteriores.

### Rever o fim estimado dos contratos

1. Em **Contratos → A terminar**, pesquisa `#10437231` e escolhe **05-01-2027** nas duas datas. Com **Prazo inicial**, a estimativa era 5 de janeiro de 2026 e o contrato fica fora do intervalo. Ao escolheres **Último prazo conhecido**, passa para 5 de janeiro de 2027, com a duração indicada na modificação de 30 de dezembro de 2025.
2. **Só prazos alterados** mostra os contratos em que foi indicado um prazo diferente do inicial ou em que o prazo passou a estar disponível. O último prazo substitui a duração inicial por inteiro. Uma alteração só de preço conserva o prazo anterior. Sem modificações com duração publicada, **Último prazo conhecido** mantém o prazo inicial.
3. **Ver histórico** apresenta as duas estimativas quando é possível calculá-las. Uma data inválida ou em falta numa alteração de prazo impede ordenar os atos com segurança. Se o último dia tem prazos incompatíveis, se a duração é nula ou se o cálculo fica fora das datas válidas, confirma os documentos de origem. Estes casos ficam fora das estimativas revistas.
4. **Totais** e o CSV usam o mesmo critério e mantêm o preço contratual inicial. Na consulta com modificações, o CSV inclui também o fim inicial estimado, a duração aplicada e a data da modificação que indicou o prazo. **Repor** recupera o critério inicial, que também funciona em edições sem a fonte de modificações.

A lista soma dias de calendário à data de celebração. Aplica o mínimo de 180 dias à duração escolhida e exclui contratos com data de fecho registada. Uma alteração pode colocar um contrato acima ou abaixo do limite. Confirma o início efetivo, as suspensões e as condições de execução na documentação do contrato. A ausência de fecho na base local, por si só, não permite concluir que continua em vigor.

## Avisos e aprovações

Em **Avisos previstos**, pesquisa `SICE` ou o ID `8614` da edição de setembro de 2026. Escolhe o programa no topo e seleciona um mês no calendário. Um aviso com vários programas conta uma vez no calendário e aparece no filtro de cada programa. **Filtros** combina região, tipo de beneficiário, histórico e início mínimo.

Abre uma edição no histórico, por exemplo `MPr-2025-14`, e seleciona um beneficiário. Em **Aprovações**, também podes procurar diretamente pelo código, designação, fundo ou ano, incluindo o PRR. As datas do plano são indicativas. **Confirmar abertura** abre a lista oficial no navegador. O [guia dos avisos](avisos.md) explica os critérios de comparação e a diferença entre apoio por operação e por entidade.

### Cruzar entidades com avisos

Em **Visão geral**, pesquisa `502286296`, abre a NERLEI e escolhe **Avisos** na ficha. Com o plano de 14 de setembro e as aprovações de 15 de dezembro de 2026 aparecem três previsões. Seleciona o nome da previsão para consultar as datas indicativas e a dotação ou o código de uma edição para consultar as aprovações. **Voltar** recupera a ficha.

Para trabalhar com várias entidades, escolhe **Acompanhar → Cruzamentos**.

1. Seleciona **Acompanhadas**, **Comparação** ou uma das tuas **Carteiras**. Também podes ir diretamente de **Comparar** para **Cruzar avisos**.
2. Para uma análise pontual, escolhe **Colar NIFs**. Cola uma coluna de até 500 NIFs ou separa-os por vírgulas, pontos e vírgulas ou tabulações. Experimenta `502286296,500330212,508085888`. A aplicação indica quantos NIFs estão repetidos, são inválidos, foram excluídos por privacidade ou não constam da base. A lista temporária fica em memória até a limpares no **×** junto à seleção, releres a base ou fechares a aplicação. O acompanhamento de entidades mantém-se independente.
3. Pesquisa por NIF, nome, programa, ID ou código histórico. O filtro **Em duas ou mais edições** exige pelo menos duas participações do mesmo NIF em edições diferentes da mesma previsão. Na previsão `8614`, por exemplo, a NERLEI e a Cefamol participaram nas edições de 2024 e 2025. Abre o detalhe no fim da lista para consultar as entidades sem participação identificada no plano completo.
4. **Exportar CSV** inclui apenas os resultados visíveis, com uma linha por NIF, previsão e edição histórica, o número de operações distintas e as datas das fontes. O ficheiro usa UTF-8 e ponto e vírgula. Contém nomes e NIFs. Guarda-o num local adequado. Uma operação conjunta pode constar de várias linhas.

O motor cruza as listas completas de beneficiários, incluindo as participações sem montante individual discriminado. Só usa as edições com a mesma designação normalizada e os mesmos programas. A ausência de histórico pode resultar da cobertura da fonte ou de uma mudança de designação. Nunca permite concluir se uma entidade é elegível. Consulta os [critérios de comparação](avisos.md#do-nif-ao-plano).

### Relatório e calendário

- Na ficha de uma entidade em **Avisos**, ou em **Acompanhar → Cruzamentos**, usa **Relatório** depois de filtrar. O HTML abre sem rede e pode ser impresso em A4 ou guardado como PDF na janela de impressão do navegador. Mostra as previsões, a data das fontes, as operações e a mediana de toda a edição, seguidas das participações das entidades selecionadas. O relatório contém nomes e NIFs. Não inclui a pesquisa, o nome da carteira nem as notas privadas.
- **Calendário** nos cruzamentos e o ícone de calendário junto à ordenação de **Avisos previstos** guardam um ficheiro iCalendar (`.ics`) para os avisos visíveis. Filtra por mês ou pelos favoritos para reduzir a lista. Cada início e fim previsto aparece como um evento provisório de dia inteiro, sem bloquear a agenda. Se coincidirem, é criado um só evento. As datas em falta ficam de fora. O calendário não identifica os beneficiários.
- Em **Acompanhar → Avisos → Lembretes**, usa **Exportar lembretes** para guardar só os lembretes futuros dos resultados filtrados. O ficheiro inclui o título público, a referência e a hora, sem o texto da nota. A hora é gravada em UTC para que o calendário a apresente no fuso local. Cada evento ocupa 15 minutos, com disponibilidade livre e sem alerta adicional definido pelo nifrs.
- O nifrs só grava o ficheiro no destino escolhido. Importa-o no calendário que preferires. As importações são cópias estáticas. As alterações posteriores do plano e dos lembretes ficam no nifrs e a aplicação de calendário pode duplicar eventos ao reimportar. Confirma o destino antes de usar um calendário partilhado.

### Favoritos, notas privadas e lembretes

Abre uma previsão em **Avisos previstos** ou uma ficha em **Aprovações**. Podes usar cada ação de forma independente.

- **Favorito** marca ou desmarca o aviso. A estrela junto aos filtros mostra só os favoritos, incluindo no calendário. Retirar a estrela conserva a nota e os lembretes.
- **Nota** abre um editor de texto privado. Escreve até 8 000 caracteres e escolhe **Guardar** ou usa **Ctrl+Enter** (**⌘+Enter** no macOS). Para apagar a nota, escolhe **Limpar nota** e guarda.
- **Lembrete** propõe amanhã às 09:00. Podes escolher outra data e hora locais e adicionar até 32 lembretes por aviso. Se ainda estiverem no futuro, os atalhos incluem a véspera do início previsto e uma semana antes do fim previsto. Cada lembrete mantém a data escolhida, mesmo que o plano mude. Confirma sempre o prazo oficial.

Em **Acompanhar → Avisos**, pesquisa pelo nome, ID, código ou programa. A lista mostra primeiro os lembretes mais próximos, incluindo os que ficaram por tratar. Seleciona uma hora para a alterar ou escolhe **Concluir** para retirar só o primeiro lembrete vencido. Um aviso sai da lista quando ficar sem estrela, nota e lembretes.

Com o nifrs aberto, mesmo minimizado, o sistema pode apresentar uma notificação com o número de lembretes vencidos. Se a aplicação estiver fechada, os lembretes aparecem ao reabrir. **Visão geral** mostra o próximo lembrete e a barra inferior indica os que estão por tratar.

O mesmo ID pode voltar a aparecer noutro plano. O nifrs mantém cada previsão associada à sua edição. Se mudares de base, podes continuar a ler e editar os avisos assinalados como **Fora do plano atual**. Os avisos com aprovações são identificados pelo fundo e pelo código.

### Beneficiários recorrentes

Em **Avisos previstos**, abre **Filtros** e escolhe **Histórico → Duas ou mais edições comparáveis**. Seleciona uma previsão e abre **Beneficiários recorrentes** no histórico. O primeiro número indica quantas entidades têm aprovações em pelo menos duas edições. O segundo é o total de NIFs distintos nas edições comparadas.

Na previsão `8614` do plano de 14 de setembro de 2026, por exemplo, a base de aprovações de 15 de dezembro identifica 9 entidades em comum entre `MPr-2024-5` e `MPr-2025-14`, num total de 22. A sugestão de 2023 abrange apenas parte dos programas e fica fora da comparação.

- Seleciona um grupo ou **Todas** e pesquisa por NIF ou nome. Cada coluna mostra as operações distintas da entidade naquela edição. Uma operação conjunta pode constar de várias linhas.
- Abre uma entidade pelo nome ou consulta uma edição pelo código no cabeçalho. **Voltar** recupera a lista e a pesquisa.
- Só entram edições com a mesma designação normalizada e os mesmos programas. A comparação usa as listas completas, mesmo quando a fonte indica zero euros por entidade. Uma operação sem entidade identificada não permite cruzar NIFs. Se as listas estiverem incompletas, a aplicação avisa e omite a contagem.

### Comparar dois avisos com aprovações

Em **Aprovações**, escolhe **Comparar avisos** e seleciona o primeiro código. A aplicação limpa a pesquisa e o ano, mantendo o fundo. Procura o segundo aviso. Em alternativa, abre um retrato, expande **Avisos relacionados** e seleciona **Comparar** junto do código que te interessa. No Portugal 2030, os relacionados têm o mesmo programa e designação semelhante. No PRR têm o mesmo investimento. Esta escolha permite confrontar os beneficiários de dois avisos. As regras, os públicos e os territórios podem diferir. A seleção manual não altera o histórico automático de **Avisos previstos**.

- Compara `MPr-2024-5` com `MPr-2025-14`. Na edição de dezembro há 22 NIFs distintos, 9 presentes em ambos os avisos. Alterna entre **Operações** e **Montantes**. A mediana do cabeçalho refere-se às operações inteiras. A tabela usa o fundo atribuído a cada entidade, ou o contratado como beneficiário final no PRR. Quando a fonte publica zeros por entidade, o nifrs assinala a situação e mantém os valores da fonte. Um traço indica que o NIF não consta do aviso.
- Seleciona o nome para abrir a ficha ou um número na coluna do aviso para consultar as operações desse NIF. As parcelas do PRR contribuem para o montante. O mesmo projeto do NIF conta uma vez. Uma operação conjunta pode constar de vários NIFs.
- No PRR, experimenta `01/C06-i02/2022` e `03/C06-i02/2023`. Há 1795 NIFs nos dois avisos e 17 430 no conjunto da edição de dezembro. As listas têm páginas de 50 entidades. O retrato lê até 50 000 beneficiários por aviso. Se a lista estiver incompleta, a aplicação recusa o cruzamento.
- A pesquisa por NIF ou nome opera dentro do grupo escolhido. **CSV** guarda todas as páginas desse filtro, com uma linha por NIF e duas colunas por aviso. A ausência tem zero operações e montante em branco. Um zero publicado com participação fica numérico. O ícone de pasta permite **Guardar em carteira** uma seleção de até 500 entidades. Os mesmos controlos estão disponíveis nos beneficiários recorrentes de uma previsão.

## Cores da aplicação

O nifrs usa a mesma letra monoespaçada, JetBrains Mono, na barra lateral, nas pesquisas, nas tabelas e nas fichas. A fonte vem incluída na aplicação e funciona sem Internet. Mudar as cores mantém a tipografia e a disposição dos elementos.

Abre **Definições** na engrenagem do canto inferior direito ou usa **Ctrl+,** (**⌘,** no macOS). Em **Cores da aplicação**, escolhe com o rato ou com as setas e **Enter**. **Esc** fecha o menu sem alterar a seleção. A escolha fica guardada para o próximo arranque.

- **Claro** e **Escuro** usam as cores próprias do nifrs.
- **Sistema** acompanha o modo claro ou escuro do computador.
- **Omarchy** aparece em Linux quando o nifrs deteta uma paleta válida. O menu indica o nome do tema ativo, quando disponível. A aplicação acompanha as mudanças ao voltar à janela e a cada 30 segundos.

Sem uma escolha guardada, o nifrs usa **Omarchy** quando disponível e **Sistema** nos restantes casos. Em Linux, lê as cores de `~/.local/state/omarchy/current/theme/colors.toml` e verifica o contraste. Se a paleta deixar de estar disponível enquanto usas **Omarchy**, segue **Sistema** até voltar a conseguir lê-la. Mantém a tua escolha e deixa as definições do computador intactas.

## Dados e privacidade

A janela consulta o executável Rust através de uma interface isolada. O gráfico e a pesquisa transversal do Portal BASE usam um processo de trabalho do Electron com SQLite em modo de leitura. As consultas locais funcionam sem servidor e sem rede. Em **Resumo**, as verificações externas só enviam o NIF ao INE ou ao VIES quando escolhes o respetivo serviço. O resultado não é guardado.

O [acompanhamento de entidades](acompanhamento.md) usa o ficheiro privado `<base>.watch.sqlite` junto à base. As notificações de alterações são opcionais e dependem da sincronização. Cada caminho de base tem um histórico independente.

O primeiro pedido para guardar uma carteira cria `privado/carteiras.sqlite` no perfil da aplicação, com acesso reservado ao utilizador em Linux e macOS. O ficheiro contém os nomes das carteiras e os NIFs em texto simples, com identificadores, revisões e datas de alteração. Nunca armazena as fichas, a coluna original nem os resultados. As carteiras são independentes da base pública e não ativam o acompanhamento.

Os favoritos, notas e lembretes dos avisos ficam em `privado/avisos.sqlite` no perfil local da aplicação. Em Linux, por omissão, o caminho é `~/.config/nifrs-desktop/privado/avisos.sqlite`. O ficheiro tem permissões de leitura e escrita apenas para o utilizador em Linux e macOS. O conteúdo fica em texto simples. Quem tiver acesso ao perfil pode ler as notas. O nifrs mantém o texto fora das listas, notificações, dossiês e exportações. A aplicação não sincroniza estes dados entre computadores nem instala serviços em segundo plano.

A aplicação partilha o formato de dados com a CLI e a [TUI](avisos.md#no-terminal-interativo). A prioridade no arranque é o argumento `--db=...`, a variável `NIFRS_DB`, o último ficheiro escolhido e a base habitual. Antes de recorrer à base habitual, o lançador Linux e o arranque em desenvolvimento procuram `data/nifrs.sqlite` no projeto.

Uma edição anterior sem o plano mantém as consultas históricas. A construção e atualização da base continuam na CLI. O comando `nifrs update` instala a edição publicada, que pode ainda não incluir o plano. A aplicação não substitui nem atualiza a base por conta própria.

## Desenvolvimento

Usa Rust, Node.js 24 com npm e as dependências gráficas do Electron. Os comandos partem da raiz do repositório.

```bash
cargo build --locked --bin nifrs
cd desktop
npm ci
npm run check
npm test
npm start
```

Para criar o pacote para o sistema e a arquitetura da máquina, compila primeiro a versão otimizada. No iMac, podes prefixar cada compilação pesada com `imac-build`.

```bash
cargo build --locked --release --bin nifrs
cd desktop
npm ci
npm run package
./abrir
```

Em Linux, o pacote em `desktop/release/` precisa de todos os ficheiros da respetiva pasta. O lançador `desktop/abrir` usa esse pacote. O diretório de dados, as dependências e o pacote gerado ficam fora do Git.

## Validação

`npm test` valida os filtros, os parâmetros enviados ao Rust, o tema e uma base de contratação de teste. Inclui contratos com várias partes e códigos CPV, pesquisa de texto, datas, fechos e anúncios sem prazo. Para os avisos guardados, verifica a separação de edições, a privacidade da lista, os conflitos entre janelas e a entrega de cada lembrete uma única vez.

Em `desktop/`, executa as provas de integração com o pacote compilado. A primeira percorre o plano, o histórico e as fichas. Com `NIFRS_OLD_DB`, abre também uma base anterior sem plano. A segunda usa os exemplos da edição de dezembro de 2026, incluindo os dados de contratação, e cria uma cópia temporária da base para simular uma nova edição, testar o acompanhamento e validar as exportações. Reserva espaço para essa cópia. A terceira guarda favoritos, notas e lembretes, interceta as notificações e verifica o resultado após reiniciar e trocar de base. Todas usam perfis temporários e a janela em modo offline.

```bash
NIFRS_DB=/caminho/com-plano.sqlite NIFRS_OLD_DB=/caminho/anterior.sqlite npm run test:package -- ./abrir
```

As provas de integração verificam ainda a pesquisa rápida, os cálculos de participações, o calendário por projeto e a manutenção dos filtros ao regressar de uma ficha.

A segunda prova também verifica o carregamento da fonte e a mudança de cores. Em Linux, simula a troca e a ausência temporária da paleta do Omarchy numa pasta pessoal isolada.

A quarta prova, de cruzamentos, testa a navegação por teclado e o percurso entre previsão, edição e ficha. Verifica a separação da lista temporária, da comparação e do acompanhamento. Verifica ainda o CSV, o HTML e a impressão A4 sem pedidos externos, bem como as datas previstas no calendário. A prova de favoritos testa também a exportação de lembretes futuros sem o texto das notas. Usa duas cópias temporárias da base para simular a troca para uma edição parcial e confirmar que a aplicação assinala a falta da fonte.

A quinta prova exercita a criação e a edição de carteiras, o cancelamento sem escrita, a comparação, o reinício e a remoção com confirmação. Numa cópia da base muda o nome de uma entidade e retira outra. Confirma depois que o regresso à base completa recupera ambas.

Na mesma prova, uma carteira de três entidades permite conferir as participações e os projetos partilhados. O ensaio verifica os dois formatos CSV, o valor do grupo face ao da operação completa e a exportação de várias páginas.

A sexta prova percorre as operações por fonte, aviso e entidade. Confere a paginação, a diferença entre valores da operação e de cada participante, um projeto do PRR com 13 parcelas e o cancelamento de uma exportação em curso.

As provas seguintes cobrem a pesquisa rápida, o histórico de alterações numa base de ensaio, os filtros de grupo e as comparações. A comparação por NIF verifica a referência fixa, valores em falta, subtotais, ligação às fichas, relatório, CSV e recusa de exportar uma seleção desatualizada. A última prova cria uma carteira de ensaio a partir de dois avisos, abre as operações individuais e confirma a paginação e os CSV do PRR. As amostras de valores e de contagens usam a edição de dezembro de 2026.

Em Linux, o executável por omissão é `./abrir`. Nos outros sistemas, passa o caminho do executável do pacote depois de `--`. A prova dos anúncios adapta-se à base e, se existirem referências entre atos, verifica também as séries e a sua exclusão do calendário. As provas correm em série. Para repetir apenas uma, usa por exemplo `NIFRS_DB=/caminho/com-plano.sqlite node tests/crossings.mjs ./abrir`.

Para testar o plano em desenvolvimento, usa `NIFRS_DB=/caminho/com-plano.sqlite npm run smoke` depois de compilar o executável Rust de desenvolvimento.
