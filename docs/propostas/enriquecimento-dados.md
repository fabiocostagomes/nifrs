# Que dados vale a pena acrescentar ao nifrs?

Estudo de 27 de dezembro de 2026 · [Inventário de fontes já integradas](../novas-fontes.md)

> Os valores abaixo foram medidos nas bases v9, antes das correções. O [guia de pesquisa](../../README.md#pesquisa-e-interpretação-dos-dados) descreve a implementação v10. As quatro propostas da primeira fase foram integradas. As séries nacionais por CAE Rev. 3 do INE ficaram disponíveis na análise de setor.

**Começaria pelas categorias dos contratos, formas jurídicas, freguesias e convites para contratação pública.** Em conjunto, estas quatro opções dão mais contexto a **78 087 fichas existentes** e identificam **4 047 NIFs adicionais** face à base compacta. Só exigem dois novos ficheiros externos, cerca de 1,9 MB no total. O trabalho mais delicado é contar os convites sem os repetir por lote ou por contrato.

## Cobertura medida

Cada linha conta NIFs coletivos distintos. «Novos» significa ausentes da respetiva base na data do ensaio. São candidatos à inclusão, sujeitos a validação de qualidade e das condições de redistribuição. As fontes sobrepõem-se.

| Informação | Já na compacta | Novos na compacta | Novos na completa¹ | Manutenção prevista |
|---|---:|---:|---:|---|
| [BASE · Categorias de fornecimento (CPV)](https://dados.gov.pt/pt/datasets/contratos-publicos-portal-base-impic-contratos-de-2012-a-2026/) | 51 594 | 0 | 0 | Muito baixa, consulta local |
| [BASE · Entidades convidadas](https://dados.gov.pt/pt/datasets/contratos-publicos-portal-base-impic-contratos-de-2012-a-2026/) | 40 189 | 3 499 | 3 458 | Baixa após adaptar a importação |
| [GLEIF · Formas jurídicas](https://www.gleif.org/en/lei-data/code-lists/iso-20275-entity-legal-forms-code-list) | 17 024 | 0 | 0 | Muito baixa, CSV por versão |
| [APA · Produtores e embaladores](https://apambiente.pt/residuos/lista-de-produtores) | ≈ 10 764 | ≈ 1 593 | ≈ 1 544 | Média a alta, PDF mensal |
| [DGAL · Freguesias](https://portalautarquico.dgal.gov.pt/pt-PT/freguesias/) | 2 710 | 548 | 493 | Baixa, XLSX com ligação variável |
| [SNS · Exames convencionados](https://transparencia.sns.gov.pt/explore/assets/exames-convencionados-e-area-mcdt/view/) | 1 932 | 321 | 306 | Baixa, exportação CSV da API |
| [CORDIS · Horizonte Europa e Horizonte 2020](https://cordis.europa.eu/projects/en) | 1 374 | 54 | 25 | Baixa a média, dois ZIP de CSV |

¹ A compacta tem 347 967 entidades e a completa 356 704. Em ambas as colunas de novos NIFs, comparei **as mesmas amostras**, incluindo só 2024–2026 do BASE. Uma leitura dos convites desde 2012 poderá encontrar mais entidades. A tabela mede o alcance de cada funcionalidade, sem estimar espaço adicional no SQLite ou tempo de construção.

## Primeira fase

### 1. Mostrar o que cada fornecedor vende ao Estado

O CPV é a classificação do objeto de um contrato público. Em 711 046 dos 711 148 contratos locais, o campo começa por um código CPV. Dos 51 594 fornecedores com categoria observável, **40 498 não têm CAE** na ficha.

Mostraria as três categorias mais frequentes em «Análise», pesquisáveis por código e descrição. Por exemplo, a B. Braun Medical aparece sem CAE. Em 1 574 contratos em que consta como adjudicatária, o primeiro CPV é «Material médico de consumo». A categoria dá contexto à ficha sem presumir a atividade principal da empresa.

Contar contratos distintos por categoria e indicar o período. O [importador](../../crates/nifrs-core/src/ingest/base.rs) guarda até três CPV por contrato. Usar o primeiro para um resumo simples e identificar esse critério. Para pesquisa exaustiva, importar todos. Evitar atribuir o montante integral a cada categoria ou a cada membro de um consórcio.

### 2. Traduzir a forma jurídica e mostrar a data de criação

O [CSV ELF 1.6 da GLEIF](https://www.gleif.org/lei-data/code-lists/iso-20275-entity-legal-forms-code-list/2026-02-19-elf-code-list-v1.6.csv) ocupa 758 kB e contém 32 códigos ativos de Portugal. Aplicando o [critério de seleção do LEI da ficha](../../crates/nifrs-core/src/query.rs), 17 024 entidades têm uma forma traduzível. Só os códigos `USOG` e `DFE5` cobrem 16 176 delas. Mostraria «Sociedade por Quotas» ou «Sociedade Anónima» e manteria o código nos detalhes.

O SQLite já tem a data de criação da entidade em 14 218 fichas. Distingui-la da data de emissão do LEI. Manter a forma em branco quando o código for genérico ou desconhecido. Verificar trimestralmente se a GLEIF publicou uma versão nova.

### 3. Ligar juntas de freguesia, municípios e contratos

O Excel da [DGAL de 17/12/2026](https://portalautarquico.dgal.gov.pt/pt-PT/freguesias/) tem 3 258 pares distintos de NIF e código INE. Os primeiros quatro dígitos de todos os códigos encontram correspondência na [tabela municipal local](../../crates/nifrs-core/src/ingest/municipios_pt.rs). Confirmei também os 308 pares código/NIF com a [lista de municípios de 13/11/2026](https://portalautarquico.dgal.gov.pt/pt-PT/municipios/).

Isto permitiria pesquisar as juntas de um concelho e abrir os seus contratos. Das 2 710 juntas já conhecidas, 1 067 têm a sede em branco. Guardar o concelho numa coluna territorial própria. Manter a câmara e cada junta como entidades independentes, com a divisão administrativa datada. Evitar aplicar uma reorganização atual ao histórico.

Uma verificação mensal da página basta para detetar um ficheiro novo. A ligação diz «xls» mas o conteúdo é XLSX. Importar NIF, código INE, freguesia e município. Excluir nomes de titulares de cargos e contactos pessoais.

### 4. Distinguir convite, proposta e adjudicação

Os ZIP do BASE já têm `idprocedimento` e `entidadesConvidadas[].NIPCEntidade`. Hoje fica apenas a contagem de convidados. Restringindo a contratos que passaram os filtros da base, país `PRT` e NIF coletivo válido, encontrei **294 909 pares distintos de procedimento e convidado**, em 129 545 procedimentos. Abrangem 43 688 entidades.

Uma ficha poderia responder a «Quem convidou esta empresa e quantas vezes?». Guardar um par por procedimento e NIF. Um convite não prova apresentação de proposta. A lista de concorrentes é texto menos estruturado e tem falhas de cobertura. Evitaria publicar uma taxa de sucesso com estes dados.

## Informação que melhora a fiabilidade da ficha

Antes de usar os campos atuais para classificar mais empresas, mostraria a origem e o significado de cada valor. A [regra atual de consolidação](../../crates/nifrs-core/src/schema.rs) permite verificar estes três casos.

| Campo | Resultado do ensaio | Alteração proposta |
|---|---|---|
| CAE | Há 48 962 fichas com CAE. Em 10 034, o único suporte usado é o CAE de uma operação PT2030. Em 1 149 destas há vários códigos possíveis. Também há 2 643 NIFs com vários códigos no PRR. | Separar atividade da entidade, atividade indicada no projeto e revisão da classificação. Sinalizar divergências. |
| Sede | Das 76 122 fichas preenchidas, 14 074 recorrem à descrição NUTS do BASE. «Grande Lisboa» é uma região. | Separar município, localidade, região e local de execução. Restringir os rankings municipais a ligações inequívocas. |
| PME | A base compacta marca 2 596 fichas como «Não PME». Em 1 961 só há valores omissos nas respetivas linhas de adjudicatário. Nas outras 635 há pelo menos um «Sim». Não encontrei um «Não» explícito nessas linhas. | Tratar as omissões como desconhecidas. Mostrar «PME indicada no BASE» com data e fonte quando houver evidência. |

**Exemplo verificável.** O Município de Ponte de Lima (506811913) aparece com `02400` na compacta. O PRR contém `2400` e `84113` para o mesmo NIF. A [consulta individual do INE](https://webinq.ine.pt/caeConsulta) devolveu `84113` na revisão 4. Uma ação «Consultar CAE no INE» seria útil nas 299 005 fichas sem código e nos casos contraditórios. Testei o formulário público por NIF. Para manter as pesquisas locais, abrir a consulta apenas por opção do utilizador. O próprio INE remete para o SICAE para efeitos legais.

## Outras opções por público

- **Fornecedores de municípios.** O [prazo médio de pagamentos da DGAL](https://portalautarquico.dgal.gov.pt/pt-PT/financas-locais/endividamento/municipios/prazo-medio-de-pagamentos/) é mais informativo do que tentar deduzir pagamentos a partir do fecho de contratos. Em dezembro de 2025 havia 299 valores disponíveis e nove em falta. Consegui relacionar os 308 nomes com a tabela municipal usando cinco equivalências explícitas. Os 299 municípios com valor têm 27 132 fornecedores distintos no BASE compacto. Mostrar o indicador na ficha do comprador, datado. É uma média municipal. A lista trimestral de setembro de 2026 só inclui prazos superiores a 60 dias e indica 25 municípios sem informação validada. A ausência nessa lista não permite atribuir um prazo.
- **Empresas industriais e distribuição.** A [APA](https://apambiente.pt/residuos/lista-de-produtores) identifica registos relativos a embalagens, pneus, pilhas, eletrónica e outros fluxos. Extraí 12 306 NIFs coletivos em novembro e 12 357 em dezembro de 2026. A extração experimental do PDF usa o NIF e o número de registo na mesma linha. Há texto repartido por linhas e números de comprimentos diferentes. Validaria uma amostra manual antes de automatizar. A presença na lista comprova um registo no período, sem avaliar o desempenho ambiental da empresa.
- **Saúde.** A [exportação da ACSS](https://transparencia.sns.gov.pt/api/explore/v2.1/catalog/datasets/exames-convencionados-e-area-mcdt/exports/csv?select=data,nif,area_mcdt,atos_aceites,requisicoes_aceites) permite mostrar o volume de exames convencionados por prestador. As 291 967 linhas entre janeiro de 2015 e outubro de 2026 reduzem-se a 15 190 combinações de NIF coletivo, ano e área. Separar atos de requisições, sem os converter em receita. Atualizar mensalmente e admitir revisões.
- **Investigação.** Os ficheiros [Horizonte Europa](https://cordis.europa.eu/data/cordis-HORIZONprojects-csv.zip) e [Horizonte 2020](https://cordis.europa.eu/data/cordis-h2020projects-csv.zip) somam cerca de 94 MB. Filtrar `organization.csv` por país PT e `vatNumber`. Encontrei 7 945 pares NIF/projeto em 4 957 projetos. Só 405 pares coincidem diretamente com `project_id` no EU FTS compacto. Usaria o CORDIS para papéis, parceiros e ligações a projetos. Não somaria os montantes aos do FTS, pois a ausência de identificador comum não exclui duplicados.

## Dois resultados possíveis sem novas fontes

- **Tempo entre anúncio e assinatura.** Encontrei 97 773 contratos ligados a 58 402 [anúncios](https://dados.gov.pt/pt/datasets/contratos-publicos-portal-base-impic-anuncios-de-2012-a-2026/) com identificador, número e adjudicante coincidentes e datas por ordem cronológica. Mostrar a mediana de dias até à primeira assinatura por anúncio, separada por tipo de procedimento. Indicar quantos anúncios ficaram de fora.
- **Novidades por NIF.** Comparar duas atualizações locais para destacar novos contratos, adendas e alterações a projetos seguidos pelo utilizador. Usar identificadores estáveis das fontes. Uma linha ausente pode resultar da janela temporal do pacote compacto ou de uma correção.

## Como manter a atualização simples

Reutilizar os leitores CSV, ZIP e XLSX, a cache e o registo de proveniência existentes. Validar cabeçalhos, NIFs, duplicados e variações de cobertura antes de substituir a última versão válida. Se falhar uma fonte secundária, mostrar a data efetiva da cópia reutilizada. Evitar que a falha impeça a atualização das restantes fontes.

Antes de incluir novos dados nas distribuições públicas, confirmar as condições por recurso e registar a atribuição. O BASE indica domínio público. O campo de licença do conjunto do SNS estava vazio. Consultar os [termos do SNS](https://transparencia.sns.gov.pt/pages/termos-e-condicoes/), do [CORDIS](https://cordis.europa.eu/about/legal) e da APA. A [GLEIF](https://www.gleif.org/en/about/open-data) declara CC0 para os dados do seu site. A [DGAL](https://portalautarquico.dgal.gov.pt/pt-PT/avisos-legais/) exige atribuição e exclui fins lucrativos ou ofensivos.

**Fontes que deixaria de fora.** A [DGAEP](https://dados.gov.pt/pt/datasets/entidades-nas-administracoes-publicas/) publica contagens por subsetor nesse conjunto. O [Excel PME Líder 2025](https://www.iapmei.pt/pt/saber-mais/qualificacao-e-certificacao/pme-lider-e-pme-excelencia/pme-lider/edicoes-pme-lider/) tem um código do programa e não inclui NIF. Nenhuma destas duas listas resolve a identificação exata das entidades.

### Método

Leitura dos dois SQLite locais de 27/12/2026, do arquivo BASE de 2024–2026 já descarregado e dos recursos oficiais indicados acima. A comparação usou NIFs portugueses normalizados, dígito de controlo e prefixos do [filtro do projeto](../../crates/nifrs-core/src/nif.rs). Excluí correspondências aproximadas por nome. A comparação municipal dos prazos, feita num universo fechado de 308 nomes, está identificada separadamente e não entra nos totais. Os números medem cobertura potencial na data do ensaio. As periodicidades de verificação são propostas de manutenção.
