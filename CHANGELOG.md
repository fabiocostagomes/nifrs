# Changelog

Todas as alterações relevantes do `nifrs` são documentadas neste ficheiro.

## [0.20.0] — 2026-12-31

Basta atualizar o executável. O esquema SQLite v11 mantém-se e as bases anteriores continuam a servir. As previsões do Plano Anual de Avisos, as ligações entre anúncios e a distinção entre um preço base de 0 € e um preço em falta dependem de uma base construída com esta versão. A [aplicação de computador](docs/desktop.md) compila-se a partir do repositório. Os pacotes publicados incluem só o comando `nifrs`.

- [Atos ligados de um anúncio](docs/desktop.md#seguir-os-atos-de-um-anúncio) no desktop. A ficha mostra a sequência de atos com a diferença de prazo e de preço base. A agenda e o calendário excluem os prazos com ato posterior e as ligações por confirmar.
- A construção da base guarda a referência ao anúncio anterior e conserva os preços base publicados como zero.
- [Anúncios da carteira](docs/desktop.md#contratação-e-análise) no desktop, com filtros por tipo de ato e por estado do prazo. Os prazos de anúncios e os fins estimados de contratos podem ser guardados num calendário.
- [Comparação de dois avisos com aprovações](docs/desktop.md#comparar-dois-avisos-com-aprovações) no desktop. Mostra os beneficiários em comum, as operações e os montantes por NIF, com CSV de todas as páginas. O retrato lê a lista completa dos avisos do PRR com mais de 10 000 beneficiários.
- [Comparação de entidades com referência fixa](docs/desktop.md#comparar-e-preparar-uma-reunião) no desktop, com relatório A4 e CSV. Na CLI, `nifrs compare --cobertura` indica quantos registos sustentam cada soma. A opção existe também na API e no MCP.
- As fichas distinguem um montante em falta de um zero publicado nos anúncios do BASE e nos fundos de gestão direta da UE.
- O início das operações do Portugal 2030 indica apenas a data efetiva. A data prevista fica no seu próprio campo, mesmo que a fonte não publique a efetiva.
- [Entidades de um setor e de um concelho](docs/desktop.md#entidades-de-um-setor-e-de-um-concelho) no desktop, com cruzamento de CAE, concelho e fonte. Na CLI, usa `nifrs grupo`.
- [Histórico de alterações](docs/desktop.md#histórico-de-alterações) no desktop com todas as páginas, filtros e resumo CSV. Na CLI, `nifrs watch history` consulta o histórico sem o alterar.
- [Agenda de conclusões](docs/desktop.md#agenda-de-conclusões) em Operações e Carteiras. Separa datas previstas, efetivas, ausentes e a confirmar. Permite exportar um calendário por projeto, com referência no CSV e sem informação dos participantes.
- [Pesquisa rápida](docs/desktop.md#pesquisa-rápida) no desktop com **Ctrl+Shift+K**. Abre fichas por NIF, nome, aviso, operação ou ID do BASE, sinaliza nomes repetidos e mantém os filtros da página de origem.
- [Fim estimado dos contratos](docs/desktop.md#rever-o-fim-estimado-dos-contratos) pelo prazo inicial ou pelo último prazo publicado. O detalhe sinaliza ambiguidades e os totais e o CSV aplicam o mesmo critério de duração.
- [Contratação por carteira](docs/desktop.md#contratação-da-carteira) no desktop, com compras, fornecimentos, contratos partilhados e relações entre membros. O total conta cada contrato uma vez e abre a mesma seleção no Portal BASE local.
- A Web local liga a ficha de cada entidade às operações de financiamento. Permite consultar um código exato, filtrar os participantes e seguir o aviso de origem.
- **F4** no terminal abre as operações da ficha ou um código exato, com acesso aos participantes, valores individuais e respetivas entidades.
- [Quotas do Portugal 2020](docs/operacoes.md#quotas-e-montantes-em-falta-no-quadro-2020) com cobertura do aprovado e do executado em separado. Uma participação incompleta deixa de receber o total da operação. Linhas do mesmo NIF numa operação contam uma vez nas fichas, rankings, setores e comparações.
- [Financiamento das carteiras](docs/desktop.md#financiamento-da-carteira) por entidade e por projeto. As operações em comum contam uma vez e os montantes representam as participações do grupo escolhido. No MAR 2020 a edição da participação corresponde à publicação das operações.

- As aprovações mostram a cobertura das atividades, com acesso às operações de cada divisão CAE. A API e o MCP reutilizam os totais da mesma edição nas consultas sucessivas de avisos.

- [Ficha de operação](docs/operacoes.md) na CLI, API e MCP para consultar os valores globais, os participantes coletivos e as parcelas individuais por papel. A ficha distingue dados publicados de estimativas proporcionais.

- [Operações de financiamento](docs/desktop.md#operações-de-financiamento) na aplicação de computador. As aprovações, a ficha de cada entidade e os contratos ligados ao PRR abrem os projetos correspondentes. A pesquisa distingue o montante global da participação selecionada e permite exportar todas as páginas para CSV.

- O histórico de cada contrato permite seguir o anúncio, as modificações e as referências ao PRR. Os atos da mesma data com valores divergentes têm um aviso. Corrigida a apresentação de códigos CPV que coincidiam com o formato de um NIF pessoal.

- [Pesquisa de contratos por comprador e fornecedor](docs/desktop.md#contratação-e-análise) com acesso a partir das relações entre entidades. Os totais anuais e a exportação CSV incluem todas as páginas da seleção, sem repetir contratos com vários fornecedores ou categorias.

- [Relatório imprimível e calendário](docs/desktop.md#relatório-e-calendário) na aplicação de computador. O relatório separa a mediana da edição das participações individuais. Os calendários distinguem as datas previstas dos lembretes pessoais e excluem notas e listas de entidades. As exportações locais preservam o ficheiro anterior se a gravação falhar.

- O PRR conta projetos distintos por NIF e papel na ficha, na comparação, na consulta em lote e nos rankings. As parcelas da mesma participação somam-se mesmo quando têm o mesmo valor. A correção funciona com a base instalada.

- [Carteiras privadas](docs/desktop.md#carteiras-privadas) por nome na aplicação de computador. As listas mantêm os NIFs ao mudar de base, identificam as entidades ausentes e permitem consultar fichas, comparar e cruzar avisos sem ativar o acompanhamento.

- Pesquisa de entidades por teclado, com indicação de nomes partilhados por vários NIFs nos resultados.
- A comparação de entidades distingue ausência de dados, falta de registos e totais a zero. Os períodos dão acesso às fontes, às datas de incorporação e aos avisos de atualização.
- [Do NIF ao plano](docs/avisos.md#do-nif-ao-plano) na CLI, TUI, Web, API e MCP. O filtro por beneficiário pesquisa as listas completas de aprovações comparáveis e preserva os totais por edição. Usa **F3** sobre uma entidade na TUI ou a ligação na ficha **PT2030** da Web local.
- [Cruzamentos](docs/desktop.md#cruzar-entidades-com-avisos) na aplicação de computador. Consulta as previsões a partir da ficha de uma entidade, do acompanhamento, da seleção de comparação ou de uma lista temporária de NIFs. A exportação CSV respeita os filtros e exclui notas privadas.
- [Avisos previstos com histórico](docs/avisos.md#avisos-previstos-com-histórico) no Portugal 2030. A CLI (`nifrs aviso --previstos`), a Web, a API e o MCP mostram previsões do Plano Anual e aprovações comparáveis por edição. As bases anteriores mantêm as consultas históricas. Para consultar as previsões é necessária uma base que inclua o plano.
- Na TUI, `F2` alterna entre o plano e a pesquisa de entidades. `nifrs tui --previstos` aceita uma pesquisa e a opção `--desde`.
- [Aplicação de computador](docs/desktop.md) em Electron, React e Rust com pesquisa geral, fichas de entidades, comparação, acompanhamento, dossiês, contratação pública, avisos previstos, aprovações, rankings e análise por setor e concelho. Em Linux, pode usar o tema ativo do Omarchy.
- [Beneficiários recorrentes](docs/desktop.md#beneficiários-recorrentes) na aplicação de computador. As previsões com duas ou mais edições comparáveis permitem cruzar os beneficiários por NIF, filtrar por participação e consultar as operações de cada edição.
- [Favoritos, notas privadas e lembretes](docs/desktop.md#favoritos-notas-privadas-e-lembretes) em Avisos previstos e Aprovações. A nova lista **Acompanhar → Avisos** mantém os dados no perfil local entre atualizações da base. As notificações mostram apenas o número de lembretes por tratar.

## [0.19.0] — 2026-12-28

Basta atualizar o executável. O esquema SQLite v11 mantém-se e a base instalada continua a servir.

- O [histórico dos avisos](docs/avisos.md) do Portugal 2030 e do PRR chega à interface Web, no separador **Avisos**. Podes pesquisar, abrir um aviso e passar às entidades apoiadas. Na ficha de cada entidade, os projetos têm uma ligação para o aviso em que foram aprovados.
- Os mesmos dados estão na API, em `/api/v1/funding-calls`, e na ferramenta MCP `funding_call`.
- `nifrs aviso` sem argumentos lista os avisos mais recentes.
- Nas respostas sobre uma entidade, `aviso_codigo` indica o aviso de cada operação do Portugal 2030 e de cada projeto do PRR.
- Ao ligar ou desligar a API local, as vistas de rankings, comparação e setores passam a atualizar os dados que mostram.
- Também podes instalar com o Cargo, com `cargo install nifrs-cli --locked`.

## [0.18.0] — 2026-12-28

Basta atualizar o executável. O esquema SQLite v11 mantém-se e a base instalada continua a servir.

- `nifrs aviso` mostra o [histórico de um aviso do Portugal 2030 ou do PRR](docs/avisos.md) a partir das operações aprovadas. Inclui o fundo por operação, as notas, as atividades, a parte já paga, as entidades e os avisos relacionados.
- O mesmo comando pesquisa avisos por texto, como em `nifrs aviso "inovação produtiva"`. No PRR, a pesquisa usa o nome do investimento, porque a fonte não publica o do aviso.

## [0.17.0] — 2026-12-28

Basta atualizar o executável. O esquema SQLite v11 mantém-se e a base instalada continua a servir. Esta versão prepara os [formatos definitivos da v1.0](docs/compatibilidade.md).

- `nifrs indicators` passa a usar nomes em português, como as restantes consultas. Os [nomes anteriores](docs/compatibilidade.md#nomes-em-transição) continuam na resposta até à v1.0.
- Todos os erros da API vêm em JSON, incluindo parâmetros inválidos, rotas inexistentes e métodos não suportados. Com `--json`, os erros da CLI seguem o mesmo formato em stderr.
- Quando uma entidade não consta da base, `indicators` e `market` respondem como as outras consultas. A API devolve 404 em vez de 400. A CLI e o MCP devolvem `"found": false`.
- A especificação OpenAPI descreve todos os campos de cada resposta e indica o esquema de cada comando com `--json` e de cada ferramenta MCP.
- Cada versão é comparada com a anterior antes da publicação. A verificação falha se um campo, uma rota ou uma ferramenta desaparecer ou mudar de tipo.
- Quem publica as bases pode guardar só a [cópia comprimida da base completa](docs/automacao.md#espaço-em-disco), com `KEEP_DB=false`.

## [0.16.1] — 2026-12-27

Atualiza o executável e corre `nifrs update` ou `nifrs update --full` para receber o novo índice. O esquema SQLite v11 mantém-se e as bases anteriores continuam a servir.

- As consultas de `nifrs market` ficam mais rápidas com as novas bases, sobretudo na primeira consulta à base completa.
- A comparação começa pela categoria de [maior valor com pelo menos três contratos](docs/mercado.md#comparação-com-entidades-semelhantes), em vez da mais frequente. Para obter a categoria anterior, usa `--cpv`.
- Os relatórios HTML e Markdown incluem a concentração por ano, a comparação e até dez entidades próximas.
- Cada elemento de `categorias` passa a indicar `valor_total`. A lista inclui até oito categorias, por valor.

## [0.16.0] — 2026-12-27

Basta atualizar o executável. O esquema SQLite v11 mantém-se e a base instalada continua a servir.

- A ficha na Web inclui uma [rede interativa de relações](docs/mercado.md#rede-de-relações) com contratos, parcerias em fundos, subvenções e grupo económico. É possível mostrar as ligações de cada entidade, ocultar tipos e usar o teclado. A mesma informação está disponível em tabela.
- `nifrs market` mostra a [concentração por ano](docs/mercado.md#concentração-por-ano), com o peso da principal contraparte e das três principais.
- O mesmo comando [compara a entidade com outras semelhantes](docs/mercado.md#comparação-com-entidades-semelhantes) na mesma categoria CPV e com um valor próximo. A opção `--cpv` escolhe outra categoria.
- Os dados estão também na API, em `/api/v1/entities/{nif}/market`, e na ferramenta MCP `entity_market`.

## [0.15.1] — 2026-12-27

Atualiza o executável e corre `nifrs update` ou `nifrs update --full` para receber os nomes corrigidos. O esquema SQLite v11 mantém-se.

- A importação descodifica entidades HTML (`&amp;`) e acentos corrompidos (`MecÃ¢nica`) nos nomes e nas descrições de contratos.
- Quando o nome preferido está cortado na origem e outro registo do mesmo NIF o confirma, a ficha usa o nome completo. A Medtronic Portugal deixa de aparecer como «ortugal, Lda.». As marcas e os nomes anteriores ficam como estavam.
- A ficha e o benchmark setorial indicam que o CAE vem do PRR e [pode diferir da atividade principal](README.md#cae-ine-e-sicae) registada no INE.
- Fechar o pipe antes do fim, por exemplo com `nifrs status | head -1`, deixa de provocar um erro interno. O processo termina com o código 141.
- `nifrs watch` não trata a correção de um nome como uma novidade.
- A [publicação das bases](docs/automacao.md#validações-e-recuperação) avisa quando há nomes mal codificados e fica suspensa acima de 100.

## [0.15.0] — 2026-12-27

- O [painel privado](docs/acompanhamento.md#histórico-privado-na-web) de `nifrs serve --watch` apresenta gráficos por data de deteção e fonte. Os filtros de entidade, período, fonte, tipo e montante aplicam-se ao histórico completo, com detalhe em páginas de 200 alterações.
- `nifrs serve --watch-edit` permite adicionar e remover entidades, sincronizar a lista e configurar avisos no navegador. A consulta habitual continua só de leitura.
- Cada entidade pode ter um mínimo para novos avisos. As restantes alterações continuam no histórico. Mantêm-se a base pública v11 e os históricos locais existentes.
- O resumo filtrado pode ser guardado em CSV ou HTML. Os testes em Chrome verificam os dois modos, as exportações e a confirmação de remoção.

## [0.14.1] — 2026-12-27

- `nifrs watch notify deliver` entrega avisos pendentes sem abrir a base principal. O [temporizador local opcional](docs/acompanhamento.md#entregar-avisos-sem-atualizar-a-base) verifica a fila todos os dias às 09h UTC. Assim, um resumo de domingo pode ser entregue na segunda-feira, mesmo com atualizações semanais ou mensais.
- `nifrs watch notify test` permite testar as notificações sem subscrever uma entidade. Em Windows, erros do PowerShell passam a sinalizar falhas de entrega.
- O acompanhamento verifica numa só consulta quais as entidades que já viram a edição. A preparação do histórico local passa a ser atómica. A base principal mantém o esquema SQLite v11.
- A ligação privada abre o histórico mesmo num separador que já tenha a interface aberta. Há testes automáticos em Chrome, de recuperação após interrupções e de desempenho com até 10 000 entidades.

## [0.14.0] — 2026-12-27

O [acompanhamento de entidades](docs/acompanhamento.md) passa a incluir alertas locais e uma vista privada na Web. A base principal mantém o esquema SQLite v11.

- `nifrs changes` distingue novas adjudicações como fornecedor, compras, alterações de contratos e modificações publicadas no BASE. O JSON inclui o campo `kind`.
- O histórico compara os indicadores públicos da ACSS, do CORDIS e do TED. A primeira leitura guarda a referência sem emitir alertas retroativos.
- `nifrs watch summary` agrupa as novidades dos últimos sete dias por entidade, fonte e tipo. `nifrs watch notify on` e `weekly` ativam avisos locais por sincronização ou por semana concluída. Por omissão estão desligados.
- `nifrs serve --watch` disponibiliza uma ligação privada de sessão para consultar o histórico por entidade e período. A API pública e o MCP continuam sem acesso ao histórico.

## [0.13.1] — 2026-12-27

A versão mantém o esquema SQLite v11. Quem já usa os dados da v0.13.0 só precisa de atualizar o executável.

- `nifrs update` volta a tentar obter o manifesto ou o pacote quando há uma falha transitória. Só instala uma nova base depois de verificar a integridade e o conteúdo.
- A [publicação das bases](docs/automacao.md#validações-e-recuperação) guarda a edição validada antes de iniciar o envio para uma publicação existente. Após uma interrupção, a próxima execução verifica os identificadores e os SHA-256 e reaproveita os anexos completos.
- A instalação local conserva a cópia anterior à primeira tentativa até concluir a operação. Uma alteração concorrente à publicação suspende a recuperação.
- A validação inclui falhas de rede e de publicação, atualizações a partir de várias versões, 14 consultas de desempenho e a chegada gradual dos ficheiros anuais de 2027.

## [0.13.0] — 2026-12-27

As bases compacta e completa passam a incluir [indicadores públicos](docs/indicadores.md) da ACSS, do CORDIS e do TED. O esquema SQLite v11 continua compatível. Atualiza os dados com `nifrs update` ou `nifrs update --full` para consultar as novas fontes.

- `nifrs indicators 508085888` mostra os atos e requisições aceites, as participações no Horizonte Europa e as referências de contratos com compradores estrangeiros. A CLI, a interface Web, a API e o MCP distinguem a edição pública da importação local. Cada edição local tem prioridade para o mesmo NIF e fonte.
- `nifrs status` e o manifesto apresentam o período, os NIF elegíveis, as correspondências e os registos por fonte. O diagnóstico verifica a coerência destes valores antes da instalação.
- A publicação automática verifica os catálogos, as edições e a cobertura e inclui [créditos e transformações](docs/reutilizacao.md) nas notas. Os indicadores de pagamentos da DGAL e os registos de produtores da APA continuam disponíveis apenas por importação local.
- O [estudo da DGAEP](docs/dgaep.md) identifica os campos úteis do SIOE e as condições por confirmar antes de os distribuir.

## [0.12.1] — 2026-12-27

A versão mantém o esquema SQLite v11 e dispensa uma nova transferência dos dados.

- As consultas de entidades com muitos contratos evitam ordenar os parceiros dentro de cada contrato. A ficha só copia as datas e os identificadores dos contratos que entram na seleção.
- A importação dos projetos e entidades do PRR lê o Excel linha a linha. A compactação escreve diretamente a base final num ficheiro temporário separado com `VACUUM INTO`.
- As construções simultâneas usam ficheiros temporários exclusivos. A substituição da base usa o mesmo bloqueio em `build` e `update`.
- `update` verifica o esquema, o índice de pesquisa, os resumos BASE e a correspondência com o manifesto antes de substituir a base anterior.
- Os temporizadores verificam as bases locais mesmo sem alterações nas fontes. A sincronização repõe a base de consulta anterior se a cópia falhar a verificação SHA-256.
- A [validação de versões](docs/automacao.md) inclui falhas simuladas de atualização e um comando para medir o tempo e o pico de memória da construção offline.

## [0.12.0] — 2026-12-27

As bases SQLite v11 continuam compatíveis. A primeira construção de cada variante inclui os novos resumos IGF.

- `nifrs doctor` verifica a integridade da base local e `status` mostra a idade dos dados. A atualização semanal e a mensal preservam a variante escolhida e coordenam a instalação com `nifrs update`.
- `watch` e `changes` permitem acompanhar entidades e consultar as diferenças detetadas entre edições. O histórico é privado e separado da base pública.
- `indicators` apresenta contratos por ano e papel e o tempo mediano entre anúncio e primeira assinatura. É possível importar localmente edições da DGAL, ACSS, APA, CORDIS e TED. Os pacotes públicos mantêm a cobertura anterior.
- A interface Web inclui favoritos, consultas recentes, evolução da cobertura, ligação a parceiros e gráficos anuais e de comparação. Os dossiês HTML e Markdown incluem os indicadores de contratação.
- A consulta de contratos reutiliza classificações. Os rankings globais da IGF passam a usar totais pré-calculados quando disponíveis. A verificação de versões compara os resultados e a latência de 12 consultas reais.
- A API fornece a especificação OpenAPI 3.1. O MCP ganha `entity_indicators` e `database_diagnostics`. A validação de versões verifica também a consistência das três interfaces.
- O empacotamento gera manifestos locais para Scoop e WinGet e valida o executável extraído no Windows.

## [0.11.1] — 2026-12-27

Mantém o esquema SQLite v11. Quem já instalou a base da v0.11.0 pode continuar a usá-la sem novo download.

- `nifrs build` procura os anos disponíveis até ao ano corrente e preserva o histórico. A opção `--full` inclui o detalhe BASE desde 2012. Os catálogos de contratos, modificações e anúncios usam identificadores estáveis.
- `--if-changed-from` compara as entradas com um manifesto anterior e evita repetir a importação e a compressão. As séries setoriais do INE passam a reutilizar a cache validada pela data de edição do catálogo.
- A publicação verifica o SQLite, o índice de pesquisa, os SHA-256 e a cobertura das fontes. Avisa sobre dados antigos, suspende perdas de cobertura relevantes e conserva os anexos anteriores até concluir a instalação local.
- O [guia de automação](docs/automacao.md) explica como atualizar os temporizadores, ensaiar uma publicação e comparar os resultados e tempos de 12 consultas entre versões.

## [0.11.0] — 2026-12-27

Atualiza o executável para usar as consultas otimizadas. As bases anteriores continuam legíveis. Para obter os rankings pré-calculados do Portal BASE, instala a base compacta com `nifrs update` ou a completa com `nifrs update --full`.

### Consultas e interface

- As fichas e as análises de entidades percorrem os contratos BASE uma vez. No teste com o IPO do Porto, a consulta da ficha na base compacta passou de 1,62 s para 321 ms e a análise na base completa passou de 3,00 s para 463 ms.
- A pesquisa por fonte e os rankings aplicam os filtros antes de carregar as fichas. Na base compacta, a pesquisa com `--fonte startup` passou de 111 ms para 0,73 ms.
- A ocultação de NIFs pessoais em texto reconhece também espaços inseparáveis, espaços finos e travessões Unicode.
- O servidor HTTP comprime as respostas com gzip, guarda as fichas e análises em cache e partilha o cálculo entre pedidos simultâneos. A TUI evita redesenhos em repouso e aguarda 80 ms antes de carregar uma ficha durante a navegação rápida.

### Base de dados e distribuição

- O esquema SQLite v11 guarda os totais por NIF, papel e ano e calcula o total histórico diretamente a partir dos contratos deduplicados. Nos testes com a base compacta, o ranking `nifrs top base` sem filtro de ano passou de cerca de 3 s para 5 ms com o novo esquema.
- A tabela `entidade_nomes` usa `WITHOUT ROWID`. Foram removidos índices redundantes e revistos os índices dos beneficiários do PT2020 e dos anúncios BASE. Na migração de teste, o conjunto das alterações poupou 109 MiB na base compacta.
- A importação usa leitores JSON tipados para o BASE, reutiliza entidades em memória e cria os índices secundários em lote. Numa amostra de dez ficheiros, a importação, a consolidação e a criação dos índices passaram de 269 s para 71 s.
- A criação dos pacotes usa compressão Zstandard em paralelo e calcula os SHA-256 numa só passagem. O comando `nifrs update` verifica os tamanhos e os dois SHA-256 antes de substituir a base local.

### Notas de compatibilidade e alterações semânticas

- **Deduplicação de partes BASE:** contratos com o mesmo `(id_contrato, nif, papel)` repetido deixam de ser somados duas vezes nos totais e `num_adjudicatarios` utiliza `COUNT(DISTINCT nif)`.
- **Desempate determinístico de nomes (`nome ASC`):** em reconstruções integrais para `v11`, empates exatos de prioridade e comprimento em `nome_principal` desempatam alfabeticamente (e `nomes_alternativos` usa ordenação determinística por `MIN(prioridade), length(nome), nome`), alterando a escolha de empates face à ordem física `rowid` da `v10`.
- A coluna `base_contrato_partes.designacao` fica a `NULL` nas novas bases v11. Para consultar as designações, usa `entidades` e `entidade_nomes`.

## [0.10.0] — 2026-12-27

### Pesquisa por CAE e dados do INE

- `nifrs sector 62010` apresenta os totais anuais de empresas, pessoal ao serviço, volume de negócios e valor acrescentado bruto em Portugal (CAE Rev. 3). Os valores confidenciais ficam assinalados e as contagens locais aparecem em separado.
- `nifrs 506811913 --ine-cae` consulta o CAE Rev. 4 de uma entidade no WebInq. `nifrs sector 62010 --ine-revisao 3` consulta as correspondências entre revisões. Estas consultas são opcionais, requerem Internet e preservam a base local. A ficha inclui uma ligação ao SICAE.

### Contratação pública e fichas de entidades

- O esquema v10 indexa todas as categorias CPV dos contratos e os convites do BASE por procedimento. A análise identifica os compradores e evita duplicações por lote.
- A ficha inclui a designação jurídica portuguesa e a data de criação disponíveis na GLEIF, além dos vínculos entre freguesias e municípios publicados pela DGAL.
- A consolidação mantém separados os CAE de operações PT2030 e os CAE divergentes do PRR. As sedes deixam de ser inferidas de regiões, localidades e locais de execução. Os filtros PME exigem uma indicação explícita e coerente no último ano com dados.

### Atualização

As bases anteriores continuam legíveis. Depois de atualizar o executável, usa `nifrs update` para obter a base compacta ou `nifrs update --full` para manter o histórico completo do BASE. As duas variantes já incluem os novos índices, as correções e as séries do INE.

## [0.9.0] — 2026-12-26

### Performance (`nifrs-core` + `nifrs serve`)
- **Esquema SQLite `v9` com índices compostos e retrocompatibilidade total `v1`–`v8`:**
  - Nova coluna pré-normalizada `entidades.sede_fold` (com flag `meta.sede_fold_ready = 1`) e índices parciais `idx_entidades_cae_nif` e `idx_entidades_sede_fold_nif`.
  - Novos índices de cobertura em `base_contratos(ano, id_contrato, preco_contratual)`, `base_contrato_partes`, `beneficios_fiscais`, `subvencoes`, `prr_entidades` e `pt2030_entidades`.
- **Consolidação de queries e afinação SQLite read-only:**
  - `PRAGMA`s otimizados (`query_only=ON`, `temp_store=MEMORY`, `cache_size=-65536`, `mmap_size=268435456`) e deteção única de capacidades de esquema (`SchemaCaps`).
  - `aggregate_cohort` consolidada numa única query (`WITH cohort AS MATERIALIZED` + `CROSS JOIN`), predicados B-tree por intervalo para prefixos CAE, `top base-mod` e `search --fonte base-mod` dirigidos a partir de `base_modificacoes` com `ROW_NUMBER()`, e junção de `load_base_signals_and_single_bidder`.
  - Sanitização de caracteres de controlo CP1252 C1 (`\u{0080}`–`\u{009F}`) na ingestão e leitura.
- **Pool de ligações read-only e cache HTTP em `nifrs serve`:**
  - Pool stdlib `DbPool` (até 8 ligações persistentes mantendo page cache + mmap quentes) e `ResponseCache` (chaves estruturadas `CacheKey`, TTL 300s, até 128 entradas) com invalidação automática por impressão digital `(len, mtime, ino)` quando `nifrs update`/`build` substitui a base em disco.
  - Ganhos medidos em base real de 1,6 GB (`348k` entidades): `sector 62` **3,98s → 162ms** frio / **0,6ms** cache (**24x–6600x**); `region Lisboa` **4,12s → 481ms** / **0,6ms**; `rankings?fonte=base-mod` **3,48s → 378ms** / **0,6ms**; `lookup_nif` **289ms → 167ms**; `analytics` **187ms → 100ms**.

### Design & UX (Web UI, Relatório HTML/PDF A4, TUI e CLI)
- **Web UI (`site/index.html` — DM Sans 100% offline, SIL OFL 1.1, zero CDNs):**
  - Redesign minimalista monocromático de alto contraste (**Noir** & **Alabaster**, contraste WCAG AA ≥ 4,5:1, persistido em `localStorage`), fonte variável **DM Sans** (`dm-sans-latin.woff2` + `dm-sans-latin-ext.woff2`, servida localmente por `nifrs serve`) com números tabulares sem monospace.
  - Subtração de ruído: header único de `54px` com os 4 modos integrados, sidebar de resultados condicional (visível apenas com 2+ correspondências), sugestões de NIF visíveis só no estado vazio, metadados numa linha tipográfica sem pills, ações condensadas em **`Relatório PDF` + `···`**, separadores e linhas vazias (`0`) ocultos automaticamente (com nota discreta no fundo) e rodapé reduzido a uma linha.
  - Faixa métrica arquitetónica clicável em `Resumo` (separando estritamente `PRR · Beneficiário Final` de `PRR · Intermediação`), grelha multi-linha suíça em *Setores & Concelhos*, correção estrutural de tabelas, filtros uniformes com `Papel` e `Imposto (AT)` contextuais, e Mobile `390px` com `0px` de overflow horizontal (Comparação com 1.ª coluna sticky e destaque do líder por linha).
  - Micro-visualizações SVG/CSS monocromáticas de precisão: barras de execução por papel PRR e por programa PT2030/PT2020/EU FTS, mix de procedimentos BASE (com deteção de contratos sem preço publicado), barras comparativas BPstat vs. marcador SNF com delta em `pp`, gráfico SVG agrupado de Finanças Municipais INE (Receitas vs. Despesas, distinguindo «sem dados» de zero) + barra de composição fiscal (`IMT/IMI/Derrama/IUC`), e barras proporcionais inline em Rankings/Parceiros/Concelhos/CAEs.
- **Relatório HTML/PDF A4 e Markdown (`nifrs-core::report`):**
  - Fonte **DM Sans** embutida offline em base64 (CSP `font-src data:; img-src 'none'`), filete preto editorial de `2px` no topo, faixa KPI arquitetónica, paginação A4 nativa (`@page { size: A4 }`, remoção de `section { break-inside: avoid-page }`, proteção `tr { break-inside: avoid }` e `thead { display: table-header-group }`), paridade completa de Sinais BASE no HTML e gráficos SVG inline monocromáticos.
  - Removida tag HTML `<tr>` que era emitida por engano na tabela Markdown; formatação pt-PT unificada (vírgula decimal, sem `-0,0%`); licença `DM-SANS-OFL.txt` incluída nos binários de distribuição (`.tar.gz` e `.zip`).
- **TUI (`ratatui`):**
  - Pesquisa com **debounce de 120 ms** (tanto FTS como carregamento de perfil) e **cache LRU de 64 perfis** em memória para revisitas instantâneas (`0 ms`).
  - Badges de contagem nos 10 separadores (modo compacto e ultra-compacto automático em terminais estreitos `80×24`), papel BASE dominante (incluindo entidades só com anúncios), período BASE dinâmico por intervalos reais, `Scrollbar` com altura exata (`Paragraph::line_count`), atalhos `g`/`G`/`Home`/`End`/`PgUp`/`PgDn`, modal de ajuda `?`, exportação segura sem sobrescrever ficheiros (`e`/`c`/`r`), e micro-barras Unicode (`█░`/`━┃─`) preservando percentagens reais acima de `100%` ou negativas.
- **CLI (`format.rs`):**
  - Cores ANSI conscientes de TTY e `NO_COLOR` (zero crates extra), divisórias Unicode finas (`━`/`─`), larguras de colunas dinâmicas para valores de milhares de milhões, formatação pt-PT unificada, sanitização CP1252 e tabela `nifrs compare` verdadeiramente lado-a-lado para 2–4 NIFs (com destaque do maior valor por linha).

## [0.8.0] — 2026-12-26

### Adicionado
- **Indicadores objetivos de contratação pública (Portal BASE — 100% compatível com snapshots `v1`–`v8`, sem alteração de esquema):**
  - Deteção factual de **ajustes diretos sucessivos** abaixo do limiar CCP (`20 000 €` bens/serviços; `30 000 €` empreitadas; excluindo critérios materiais) entre o mesmo par adjudicante↔adjudicatário no mesmo ano civil cuja soma ultrapassa esse limiar.
  - Identificação de **modificações contratuais com derrapagem relevante** (`Δ preço ≥ +25%` ou `Δ prazo ≥ +180 dias`, utilizando o último valor alterado por contrato sem dupla contagem).
  - Estatísticas de **concursos públicos com concorrente único** (`num_concorrentes = 1`) separadas por papel (adjudicatário vs. adjudicante) e **alertas factuais de concentração elevada** (`≥ 70%` do valor num único parceiro com `≥ 3` contratos).
  - Integrado no bloco `analise.indicadores_contratacao` em CLI (`nifrs <NIF>`, `nifrs analyze`), TUI (separador **`Análise`**), API HTTP, MCP e Web UI (zero novos separadores).
- **Dossiê / Relatório exportável por NIF (`nifrs-core::report`):**
  - Novo subcomando `nifrs report <NIF> [--format md|html] [--limit 15] [-o ficheiro]` que gera um relatório completo em **Markdown** (GFM) ou **HTML autónomo imprimível em PDF** (`@media print`, escape XSS rigoroso e zero dependências externas).
  - Novo endpoint HTTP `GET /api/v1/entities/{nif}/report?format=html|md&limit=15` (com `Content-Disposition`, `X-Content-Type-Options: nosniff` e `CSP`), 8.ª ferramenta MCP `generate_entity_report` e botões **"Relatório PDF/HTML"** e **"Relatório MD"** na Web UI.
- **Análise agregada por Setor (CAE) e Concelho/Sede:**
  - Novos subcomandos `nifrs sector [CAE] [--top 15]` e `nifrs region [CONCELHO] [--top 15]` (sem argumento listam os maiores setores/concelhos; com argumento agregam todas as fontes oficiais, top entidades, benchmark oficial BPstat por setor e Finanças Municipais INE por concelho, agrupando sedes sem acentos/maiúsculas).
  - Novos endpoints HTTP (`GET /api/v1/sectors`, `/api/v1/sectors/{cae}`, `/api/v1/regions`, `/api/v1/regions/{sede}`), 9.ª e 10.ª ferramentas MCP (`sector_summary` e `region_summary`) e modo **`Setores & Concelhos`** na Web UI (`/ui` + GitHub Pages).

## [0.7.0] — 2026-12-26

### Adicionado
- **6 novas fontes e funcionalidades oficiais gratuitas (esquema SQLite `v8`, 100% retrocompatível com `v1`–`v7`):**
  - **EU Financial Transparency System — EU FTS (`2019–2025` em `data-latest`; `2007–2025` em `data-full`, Comissão Europeia, `CC BY 4.0`):** ingestão em *streaming* RFC 4180 (filtrando `Beneficiary country = Portugal` + `parse_collective_nif` com prioridade `VAT` → `Main registration` + redação RGPD segura para IDs europeus `101xxxxxx`). Novo separador **`Fundos UE`** (único separador adicionado nesta versão) na TUI (`ratatui`, 10 separadores `1–9, 0`) e Web UI, ranking `top eu-fts`, filtro `search --fonte eu-fts`, co-beneficiários EU FTS em consórcios na **`Análise`**, `compare`, `batch`, CSV export, API HTTP e MCP.
  - **AT — Entidades Autorizadas à Consignação de IRS/IVA (`2015–2025`, Portal das Finanças):** ingestão de `.xls` (`2015`) e `.xlsx` (`2016–2025`) com validação `parse_collective_nif` e redação RGPD em texto livre. Integrado contextualmente como badge no cabeçalho e bloco compacto no **Resumo** (sem separador próprio) + `search --fonte consignacao`.
  - **GLEIF — Global Legal Entity Identifier (`Level 1` + `Level 2` + `BIC-LEI`, `CC0`):** ingestão em *streaming* de 1 passe diretamente dos ficheiros *Golden Copy* (`.csv.zip`, sem descomprimir os 4,9 GB do `lei2` para disco, < 100 MB RAM). Código LEI, estado legal, forma jurídica (`ELF`), BIC e morada legal no cabeçalho/Resumo; árvore de **Grupo Económico (GLEIF Level 2)** (empresa-mãe direta/última, subsidiárias PT e estrangeiras, fundos e sucursais) integrada no separador **`Análise`**, com proteção RGPD (`SOLE_PROPRIETOR` PT e estrangeiros excluídos).
  - **EU VIES — Validação de IVA Intracomunitário (*on-demand*, 100% *opt-in*):** consulta em tempo real à API REST oficial da Comissão Europeia (**nunca** persiste no SQLite; valida primeiro via `parse_collective_nif` e distingue `valid`, `invalid` e `unavailable`). Disponível via `nifrs <NIF> --vies`, `GET /api/v1/entities/{nif}/vies` (com cache TTL e semáforo de concorrência), 7.ª ferramenta MCP `validate_vat_vies` e botão **"Validar IVA UE"** na Web UI.
  - **Banco de Portugal — BPstat Central de Balanços (Domain 169, `2006–2025`):** benchmarks financeiros setoriais oficiais (Margem EBITDA, Autonomia Financeira, ROE, Endividamento, Peso dos Gastos com Pessoal, Margem Líquida, VN médio por empresa, prazos médios) cruzados automaticamente por **CAE** (incluindo correção de normalização de CAEs de 4 dígitos) e comparados com a **Média Nacional SNF** no separador **`Análise`**.
  - **INE — Finanças Municipais (`2021–2025`, NUTS 2024, `cc-by`):** execução orçamental das 308 câmaras municipais portuguesas (receitas, despesas, IMI/IMT/IUC/Derrama, % receitas próprias, % despesas com pessoal, rácio rec./desp. não financeiras e receita por habitante) cruzada de forma determinística via tabela auditada de 308 códigos DICO→NIPC, visível exclusivamente para entidades municipais no **Resumo** e **`Análise`** (zero ruído nas empresas privadas) + `search --fonte municipios`.
- **Cache condicional e fallback resiliente na sincronização:** sidecar `.meta` em JSON (`ETag` + `Last-Modified` + `Content-Length`, retrocompatível com `.meta` legado), rejeição de downloads de 0 bytes e fallback automático para a cache local caso um portal secundário externo falhe temporariamente.

## [0.6.0] — 2026-12-25

### Adicionado
- **Sinais analíticos de contratação pública (Portal BASE) & Rede de Parceiros (100% compatível com snapshots `v1`–`v5`, sem rebuild):**
  - **Indicadores de contratação por papel (Adjudicatário e Adjudicante):** distribuição de contratos e valor por tipo de procedimento (`Ajuste direto`, `Consulta prévia`, `Concursos`), variação média vs. preço base (`%`), médias de concorrentes e convidados, taxa de contratos modificados, contratos ecológicos, regimes especiais e concentração de clientes/fornecedores (`Top-1 %` e `Top-3 %` calculado por união exata de contratos sem dupla contagem em consórcios).
  - **Rede de parceiros:** principais compradores e fornecedores no Portal BASE, principais parceiros recorrentes em consórcios (PRR filtrando estritamente `Beneficiário Final` + PT2030 + PT2020/MAR2020) e principais concedentes em subvenções IGF.
  - **CLI:** novo comando `nifrs analyze <NIF> [--top 10] [--json]` e resumo analítico no perfil `nifrs <NIF>`.
  - **API HTTP:** novo endpoint `GET /api/v1/entities/{nif}/analytics?top=10` + inclusão do bloco `analise` em `GET /api/v1/entities/{nif}`.
  - **MCP:** 6.ª ferramenta `analyze_entity` (`nif`, `top` opcional `1..=50`).
  - **TUI (`ratatui`):** novo 9.º separador `8 Análise` (`9 Fontes`, teclas `1–9`).
  - **Web UI (`/ui` + GitHub Pages):** novo separador `Análise` (`1–9`) com cartões de indicadores e tabelas interativas de parceiros clicáveis para navegar diretamente para o perfil de cada entidade.

## [0.5.0] — 2026-12-25

### Adicionado
- **9.ª fonte oficial — Portal BASE: Anúncios de Contratação Pública (`2012–2026`, IMPIC, `other-pd`):**
  - Nova tabela `base_anuncios` (`schema_version = 5`), ingestão em *streaming* JSON (`anuncios<ANO>.json`), filtro RGPD estrito em `nifEntidade`, mascaração `[NIF-RGPD]` em texto livre, deduplicação de `tiposContrato`/`CPVs` e validação de URLs (`http://`/`https://`).
  - Integrado no perfil de entidade (CLI, TUI, MCP, API HTTP, Web UI com ligação direta ao Diário da República e exportação CSV), bem como em rankings (`nifrs top base-anuncios`).
- **Comparação lado-a-lado de entidades (`nifrs compare`):**
  - CLI (`nifrs compare <NIF1> <NIF2> [...]`), API HTTP (`GET /api/v1/compare?nifs=...`), 5.ª ferramenta MCP (`compare_entities`) e vista interativa **Comparação** na Web UI (`/ui` + GitHub Pages).
- **Enriquecimento em lote (`nifrs batch`):**
  - Lê NIFs de ficheiro `.txt`/`.csv` (com deteção automática de coluna `nif`/`nipc`) ou `stdin` e devolve `csv` (com proteção CWE-1236), `table` ou `json` com totais das 9 fontes e mascaração RGPD (`[NIF-RGPD]`).
- **Pesquisa avançada com filtros (`nifrs search`):**
  - Novos filtros `--sede` (tolerante a acentos), `--cae`, `--pme`, `--startup` e `--fonte` (`prr`, `pt2030`, `pt2020`, `base`, `base-mod`, `base-anuncios`, `igf`, `bf`, `startup`) — suporta pesquisa apenas por filtros sem termo textual, na CLI, API HTTP (`GET /api/v1/search`) e MCP (`search_entities`).
- **Web UI com Rankings interativos e Comparação:**
  - Novo seletor de modos **Entidades | Rankings | Comparação** em `site/index.html`, funcional tanto contra `nifrs serve` como em modo demonstração offline (GitHub Pages).
- **Suporte Windows nos binários pré-compilados:**
  - Novo target `x86_64-pc-windows-msvc` (`.zip` com `nifrs.exe`) em `.github/workflows/release.yml` e `crates/nifrs-cli/build.rs` para embutir `site/*` de forma portátil em Windows, Linux, macOS e `crates.io`.

## [0.4.1] — 2026-12-24

### Adicionado
- **Esquema SQLite `v4` — Campos analíticos Nível 1 (com retrocompatibilidade `v1`–`v3`):**
  - **Portal BASE (Contratos):** `preco_base`, `preco_estimado`, `variacao_vs_base_pct`, `data_decisao_adjudicacao`, `data_fecho`, `tipo_fim_contrato`, `fundamentacao`, `fundamento_ajuste_direto`, `criterios_materiais`, `regime`, `tipo_mec`, `id_anuncio`, `n_anuncio`, `acordo_quadro`, `centralizado`, `compra_conjunta`, `ecologico`, `num_concorrentes`, `num_convidados`, `causas_altera_preco`, `causas_altera_prazo`, `link_pecas` e `NUTsDesc` por parte (`adjudicante`/`adjudicatario`).
  - **Portal BASE (Modificações):** `subcontratados` (filtrados RGPD apenas para pessoas coletivas/entidades públicas) e `justif_nao_escrito`.
  - **PT2030:** `cofinanciamento_pct`, `custo_elegivel_executado`, `objetivo_estrategico`, `objetivo_especifico`, `aviso_designacao`, `nota_candidatura` (`> 0`) e `data_inicio_prevista`.
  - **PT2020 + MAR2020:** `natureza_investimento` e ingestão dos ficheiros regionalizados (`pt2020_regionalizadas.xlsx` e `mar2020_regionalizadas.xlsx`) para preencher `nuts2`, `distrito` e `concelho` predominantes por operação.
  - **PRR:** `nota_final_candidatura` (`> 0`).
  - **Enriquecimento de `entidades.sede`:** fallback ao nível da entidade via `base_contrato_partes.nuts_desc` (+14 074 entidades com localização).
  - **RGPD reforçado:** mascaração automática de eventuais NIFs pessoais válidos (Mod 11) em campos de texto livre do Portal BASE (`[NIF-RGPD]`).
  - **Interfaces:** exposição dos novos campos na CLI, TUI, MCP, API HTTP, Web UI (`/ui` + GitHub Pages) e CSV v4 (+6 colunas no fim mantendo os índices anteriores e proteção CWE-1236).

## [0.4.0] — 2026-12-24

### Adicionado
- **8.ª fonte oficial — Portal BASE: Modificações Contratuais (`2012–2026`, IMPIC, `other-pd`):**
  - Nova tabela `base_modificacoes` (`schema_version = 3`), ingestão em *streaming* JSON (`modcontrats<ANO>.json`), ligação direta a `base_contratos` respeitando o filtro RGPD.
  - Cálculo de desvio líquido de preço (`delta_preco`, `delta_preco_pct`) e de prazo (`delta_prazo_dias`) usando a última modificação por contrato (sem dupla contagem em múltiplas adendas).
  - Visualização na CLI, TUI, Web UI (`/ui` + GitHub Pages), API HTTP, MCP e exportação CSV.
- **Rankings e consultas analíticas agregadas:**
  - CLI: `nifrs top <fonte>` (`bf`, `base`, `base-mod`, `prr`, `pt2030`, `pt2020`, `igf`) com filtros `--ano`, `--imposto`, `--papel`, `--sede`, `--cae`, `--pme`, `--startup`, `--limit` e `--json`.
  - API HTTP: `GET /api/v1/rankings`.
  - MCP: 4.ª ferramenta `top_entities`.
- **Exportação completa na TUI:** `e` (JSON) e `c` (CSV) recarregam todos os registos da entidade sem truncamento aos 50 itens da vista.
- **Empacotamento e distribuição:** metadados completos de publicação para `crates.io` (`nifrs-core` + `nifrs-cli`), `contrib/aur/PKGBUILD` (`nifrs-bin`) e `contrib/homebrew/nifrs.rb`.
- Normalização adicional de categorias históricas (`2015–2018`) nos Benefícios Fiscais da AT.

## [0.3.0] — 2026-12-24

### Adicionado
- **7.ª fonte oficial — Benefícios Fiscais da Autoridade Tributária e Aduaneira (Art.º 15.º-A do EBF, `cc-by`):**
  - Ingestor em *streaming XML* (`quick-xml` + `zip`) para as 8 folhas de imposto (`IRC`, `IEC`, `ISV`, `IMT`, `IS`, `IUC`, `IVA`, `IMI`), `RETGS` e correção Art.º 92.º do CIRC (`2019–2025` por omissão; `--bf-years` suporta `2015–2025`).
  - Catálogo normalizado `beneficios_fiscais_tipos` + `beneficios_fiscais` (`schema_version = 2`), reparação de mojibake CP1252→UTF-8 e validador remoto `.meta` (`Last-Modified` + `Content-Length`).
  - Integração completa em CLI, TUI (8 separadores), MCP, API HTTP, Web UI (`/ui` + GitHub Pages) e snapshots `data-latest` / `data-full`.
- Neutralização de fórmulas CSV (`CWE-1236`) e deduplicação de anos na CLI de build.

## [0.2.1] — 2026-12-24

### Alterado
- Redesign minimalista da Web UI (`/ui` e GitHub Pages) com favicon SVG próprio e suporte móvel.
- Publicação da variante `data-full` (`nifrs update --full`) com todo o histórico do Portal BASE (`2012–2026`).
- Timer `systemd --user` em `contrib/systemd/` e `scripts/install-systemd-timer.sh`.

## [0.2.0] — 2026-12-24

### Adicionado
- Interface terminal interativa (`nifrs tui`) com `ratatui`, pesquisa incremental FTS5, destaque de consórcios e exportação JSON/CSV.
- API HTTP local (`nifrs serve` com `axum`) e Web UI embutida em `/ui`.
- Cross-compilation de binários Linux/macOS via GitHub Actions (`release.yml`).

## [0.1.0] — 2026-12-24

### Adicionado
- MVP em 100% Rust (`nifrs-core` + `nifrs-cli`): SQLite + FTS5, validação Mod 11 + filtro RGPD para pessoas coletivas/públicas.
- Ingestão de 6 fontes oficiais do `dados.gov.pt`: PRR, PT2030, PT2020/MAR2020, Portal BASE, Subvenções IGF e Estatuto Startup Portugal.
- CLI (`lookup`, `search`, `status`, `update`, `build`) e servidor MCP sobre `stdio` (`lookup_nif`, `search_entities`, `data_sources_status`).
