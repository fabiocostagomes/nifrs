# Reutilização dos indicadores públicos e locais

Revisão de 27 de dezembro de 2026. A [preparação automática](../scripts/refresh_indicators.py) seleciona campos de três fontes para as duas variantes públicas da v0.13.0. O [importador local](indicadores.md) admite cinco. A licença MIT ou Apache-2.0 do programa aplica-se ao código. Cada conjunto de dados conserva as suas próprias condições.

| Origem | Âmbito avaliado | Decisão para uma distribuição pública que admita uso comercial |
|---|---|---|
| ACSS | Exames Convencionados por Área MCDT | Elegível com atribuição CC BY 4.0, menção das transformações e do período abrangido. |
| CORDIS | Participação das organizações portuguesas no Horizonte Europa | Elegível para os campos factuais abrangidos pela política de reutilização da Comissão. Verificar exceções e direitos de terceiros na edição. |
| TED | Referências de contratos provenientes de anúncios do suplemento do Jornal Oficial da UE | Elegível para dados factuais de anúncios sem reserva específica. Verificar a origem dos registos e a cobertura da extração. |
| DGAL | PDF anual dos prazos médios de pagamento dos municípios | Manter local. Os termos do portal restringem as finalidades e exigem referência à fonte. |
| APA | PDF dos produtores nacionais enquadrados | Manter local. A lista contém também registos de pessoas singulares. Falta esclarecer a reutilização do extrato e validar a correspondência dos campos. |

## ACSS

O [registo da ACSS no dados.gov.pt](https://dados.gov.pt/datasets/exames-convencionados-por-area-mcdt-2) liga ao conjunto `exames-convencionados-e-area-mcdt` do SNS. O [catálogo europeu](https://data.europa.eu/data/datasets/649a5ecd078190f897e77151?locale=pt) identifica a licença das distribuições CSV e JSON. O campo de licença da [API de origem](https://transparencia.sns.gov.pt/api/explore/v2.1/catalog/datasets/exames-convencionados-e-area-mcdt) estava vazio na consulta. Para uma nova edição, voltar a confirmar que os recursos do catálogo apontam para o mesmo conjunto de dados.

A [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/deed.pt) permite partilha e adaptação, inclusive comercial. Conservar os créditos e avisos aplicáveis, ligar à licença, identificar as alterações e evitar restrições adicionais. Respeitar o contexto dos valores, em linha com os [termos do SNS, secção 7](https://transparencia.sns.gov.pt/pages/termos-e-condicoes/). Identificar meses em falta ou provisórios. Um total parcial não representa um ano completo.

Na primeira edição, o nifrs verificou 291 967 linhas e a continuidade dos 142 meses de janeiro de 2015 a outubro de 2026. A data de atualização do SNS era 18 de dezembro de 2026. Em cada execução, a preparação compara o total com `records_count` e confirma a ligação e a licença da distribuição no catálogo europeu. A data mais recente da edição pode ser posterior ao último mês observado.

> ACSS, I.P. · [Exames Convencionados por Área MCDT](https://dados.gov.pt/datasets/exames-convencionados-por-area-mcdt-2) · [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Edição [data], período [meses]. O nifrs selecionou entidades coletivas e somou separadamente atos e requisições por entidade, ano e área.

## CORDIS

A [ficha do Horizonte Europa](https://data.europa.eu/data/datasets/cordis-eu-research-projects-under-horizon-europe-2021-2027?locale=pt) identifica no [registo técnico](https://data.europa.eu/api/hub/search/datasets/cordis-eu-research-projects-under-horizon-europe-2021-2027) a distribuição `cordis-HORIZONprojects-csv.zip` com licença `COM_REUSE`. Aplica-se a [Decisão 2011/833/UE](https://eur-lex.europa.eu/eli/dec/2011/833/oj/eng). O [aviso do CORDIS](https://cordis.europa.eu/about/legal) distingue ainda o conteúdo editorial da UE dos materiais de terceiros.

A primeira publicação usa o ficheiro `organization.csv` datado de 27 de novembro de 2026 dentro do ZIP, com 4 203 participações de organizações com país PT antes da validação dos NIF. A data é a do ficheiro de organizações. A preparação verifica a distribuição, a licença no catálogo, a integridade desse membro do ZIP e os campos de participação. O extrato guarda apenas o projeto e o papel por NIF. O acrónimo fica reservado ao importador local. A participação num projeto não estabelece o montante recebido.

> União Europeia · [CORDIS, projetos do Horizonte Europa](https://data.europa.eu/data/datasets/cordis-eu-research-projects-under-horizon-europe-2021-2027?locale=pt) · edição [data] · [Decisão 2011/833/UE](https://eur-lex.europa.eu/eli/dec/2011/833/oj/eng). O nifrs filtrou organizações portuguesas e deduplicou participações por entidade, projeto e papel.

## TED

O [aviso legal do TED](https://ted.europa.eu/en/legal-notice) admite a reutilização comercial e não comercial dos anúncios publicados no suplemento do Jornal Oficial da UE, salvo indicação em contrário. A CC BY 4.0 referida para o conteúdo editorial do SIMAP tem um âmbito diferente. A [consulta SPARQL](../scripts/ted.sparql) usa o [serviço de dados abertos do TED](https://data.ted.europa.eu/).

Na extração de 27 de dezembro de 2026, 138 linhas da primeira consulta remeteram para 89 publicações. A [segunda consulta](../scripts/ted_notices.sparql) confirmou o número, o tipo e a data de cada anúncio e procurou indicações de direitos ou restrições nos grafos. Foram encontrados 88 anúncios de resultados e um anúncio de alteração, excluído. A verificação dos metadados não garante a ausência de exceções noutros documentos. Rever as condições ao alargar os campos ou o âmbito.

Uma resposta com 10 000 ou mais linhas suspende a preparação. A cobertura depende dos identificadores fiscais, das moradas e das ligações entre propostas e contratos. A mesma adjudicação pode aparecer em publicações distintas. O extrato público inclui o número e a data do anúncio, o identificador do contrato no anúncio e o país do comprador. A impressão digital usa os resultados ordenados e a verificação dos anúncios. A data de extração mantém-se enquanto o conteúdo for idêntico.

> União Europeia · [TED Open Data](https://data.ted.europa.eu/) · extração de [data] · [condições de reutilização](https://ted.europa.eu/en/legal-notice). O nifrs selecionou fornecedores de Portugal e compradores de outros países, agrupando referências distintas por entidade, publicação, contrato e país do comprador.

## DGAL

Para o [prazo médio de pagamentos](https://portalautarquico.dgal.gov.pt/pt-PT/financas-locais/endividamento/municipios/prazo-medio-de-pagamentos/), os [avisos legais da DGAL](https://portalautarquico.dgal.gov.pt/pt-PT/avisos-legais/) permitem uso pessoal ou público sem fins lucrativos ou ofensivos, com menção expressa da origem. Conservar a data de referência, a distinção entre zero e valor indisponível e a identificação da DGAL. Antes de admitir redistribuição comercial, obter termos específicos que a permitam. Esta revisão abrange apenas o novo indicador de pagamentos.

## APA

A [lista mensal de produtores](https://apambiente.pt/residuos/lista-de-produtores) estava publicamente acessível. Não foi identificada uma licença específica para o PDF. Os artigos 20.º e 21.º da [Lei n.º 26/2016, na redação da Lei n.º 68/2021](https://diariodarepublica.pt/dr/detalhe/lei/68-2021-170221042) preveem uma regra geral de reutilização dos documentos disponíveis na Internet e exceções, nomeadamente para documentos nominativos. A ausência de licença explícita, por si só, não decide a questão.

Manter a extração experimental em consulta local até confirmar as condições aplicáveis a um extrato constituído apenas por NIF coletivo e número de registo. Validar o alinhamento das colunas nos PDFs mensais, excluir nomes e contactos e evitar inferir ausência de registo quando falhar a leitura.

## Antes de publicar uma edição

1. Registar o recurso exato, entidade responsável, período, data de consulta, SHA-256 e condições aplicáveis à edição. Voltar a verificar os termos se mudar a origem, o formato ou a cobertura.
2. Verificar as exceções por registo, os NIFs, a correspondência com a entidade e os totais. Excluir dados pessoais e quaisquer campos fora do âmbito avaliado.
3. Preparar um extrato novo apenas com os campos aprovados. Um ficheiro local `*.indicators.sqlite` pode misturar as cinco fontes e edições diferentes.
4. Incluir créditos, ligações, avisos e descrição das transformações no pacote e junto dos resultados apresentados. Separar os dados de terceiros da licença do código.
