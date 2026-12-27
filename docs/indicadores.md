# Indicadores por entidade

`nifrs indicators 506811913` mostra os contratos por ano e papel e o tempo mediano até à primeira assinatura por tipo de procedimento. Usa `--json`, o recurso HTTP `GET /api/v1/entities/506811913/indicators` ou a ferramenta MCP `entity_indicators` para obter os mesmos dados.

O prazo começa na data de publicação do anúncio. O cálculo exige a coincidência do identificador, do número do anúncio e do NIF do comprador. Conta uma vez cada anúncio, pela primeira assinatura válida. Exclui datas inválidas ou anteriores à publicação. A cobertura depende dos anos presentes e os anúncios recentes podem ainda estar abertos. Este indicador não mede prazos de pagamento.

## Indicadores distribuídos

Com a v0.13.0 e uma base atualizada, experimenta `nifrs indicators 508085888`. A consulta funciona offline. Na primeira edição, este NIF reúne informação das três fontes. A presença de dados depende do período e dos identificadores publicados.

| Fonte | O que aparece em `extra[].values` | Como interpretar |
|---|---|---|
| [ACSS](https://transparencia.sns.gov.pt/explore/dataset/exames-convencionados-e-area-mcdt/) | `ano`, `area`, `atos`, `requisicoes` | Atos e requisições aceites por área MCDT são duas medidas distintas. Na primeira edição o ano de 2026 só vai até outubro. |
| [CORDIS](https://cordis.europa.eu/projects) | `projeto`, `papel` | Participações distintas de organizações portuguesas por projeto e papel no Horizonte Europa. Uma participação não permite inferir um financiamento. |
| [TED](https://data.ted.europa.eu/) | `anuncio`, `data`, `pais_comprador`, `contrato` | Referências em anúncios de resultados com fornecedor português e comprador estrangeiro. O país é o do comprador. Uma adjudicação pode aparecer em vários anúncios. |

A interface Web mostra estas séries na ficha e liga aos projetos e anúncios correspondentes. A CLI, a API e o MCP indicam a origem, a edição e os [créditos e condições de reutilização](reutilizacao.md). A ausência de uma fonte na ficha pode dever-se à falta de um identificador utilizável ou à seleção da base.

### Medir a cobertura

`nifrs status` e a secção de cobertura da interface Web apresentam o período de cada extrato. Em JSON, `indicator_coverage` inclui os NIF coletivos distintos validados na fonte (`eligible_entities`), os que já existiam na variante instalada (`matched_entities`) e a percentagem correspondente (`match_pct`, arredondada a uma casa decimal). Por exemplo, 90 em 100 significa que se conseguiram ligar 90 entidades ao extrato. A métrica não estima a percentagem de toda a atividade económica conhecida.

`observations` conta os registos agregados ou deduplicados dessas entidades. No manifesto, `rows_kept` corresponde a essa contagem. `rows_total` conta linhas da exportação ACSS, participações com país PT no CORDIS ou linhas da consulta inicial ao TED. A seleção de NIF ocorre antes da importação SQLite. A diferença entre estes contadores inclui também agregações, duplicados e entidades ausentes. As importações locais não alteram estas métricas.

## Importação opcional

Para consultar outra edição ou acrescentar a DGAL e a APA, usa uma base de indicadores separada junto do SQLite escolhido. Quando existe uma observação local para o mesmo NIF e fonte, a consulta dá prioridade à edição local (`origin: local`). Para os restantes pares mantém a pública (`origin: public`). As publicações automáticas nunca incluem os ficheiros locais.

Usa o caminho indicado por `nifrs status` em `--db`. O exemplo usa uma cópia local de trabalho. O script requer Python 3.10+ e, para PDF, `pdftotext` do Poppler. Guarda apenas entidades coletivas validadas e presentes nessa base. Consulta as [condições de reutilização de cada fonte e os modelos de atribuição](reutilizacao.md) antes de partilhar resultados. A API e o MCP da mesma base também conseguem consultar estes dados.

| Fonte | Ficheiro a indicar | Interpretação |
|---|---|---|
| [DGAL](https://portalautarquico.dgal.gov.pt/pt-PT/financas-locais/endividamento/municipios/prazo-medio-de-pagamentos/) | PDF anual dos 308 municípios | Prazo médio em dezembro. N.d. fica sem valor. As listas trimestrais parciais são recusadas. |
| [ACSS](https://transparencia.sns.gov.pt/explore/dataset/exames-convencionados-e-area-mcdt/) | [CSV de exames](https://transparencia.sns.gov.pt/api/explore/v2.1/catalog/datasets/exames-convencionados-e-area-mcdt/exports/csv?select=data,nif,area_mcdt,atos_aceites,requisicoes_aceites) | Atos e requisições aceites por ano e área. Um ano incompleto cobre só os meses publicados. |
| [CORDIS](https://cordis.europa.eu/data/cordis-HORIZONprojects-csv.zip) | ZIP Horizonte Europa com `organization.csv` | Projeto, acrónimo e papel. Os montantes não são somados aos fundos FTS. |
| [APA](https://apambiente.pt/residuos/lista-de-produtores) | PDF mensal de produtores nacionais | Extração experimental. Apenas NIF e número de registo na mesma linha. A ausência pode resultar da disposição do PDF. |
| [TED](https://data.ted.europa.eu/) | CSV da [consulta SPARQL](../scripts/ted.sparql) | Referências a contratos com proponente de Portugal e comprador de outro país. A consulta depende da cobertura dos identificadores, das moradas e das ligações entre contrato e proposta. Uma referência pode repetir-se entre publicações. |

```bash
db=data/nifrs.sqlite
python3 -B scripts/import_indicators.py --db "$db" --edition 2025-12 dgal municipios.pdf
python3 -B scripts/import_indicators.py --db "$db" --edition 2015-01/2026-10 acss exames.csv
python3 -B scripts/import_indicators.py --db "$db" --edition 2026-11 cordis horizonte.zip
python3 -B scripts/import_indicators.py --db "$db" --edition 2026-12 apa nacionais.pdf
curl -fsSG 'https://publications.europa.eu/webapi/rdf/sparql' --data-urlencode 'query@scripts/ted.sparql' -H 'Accept: text/csv' -o ted.csv
python3 -B scripts/import_indicators.py --db "$db" --edition "$(date +%F)" ted ted.csv
nifrs --db "$db" indicators 506811913
```

Indica a edição real de cada ficheiro. A importação substitui uma fonte de cada vez em transação e recusa perdas de mais de 10% das entidades. O importador recusa respostas TED com 10 000 ou mais linhas por risco de truncagem. A importação local só usa a primeira consulta. A publicação automática verifica também o tipo e a data do anúncio. A apresentação de um indicador não comprova que a informação esteja completa. A consulta HTTP pode conservar a resposta anterior em cache durante cinco minutos. Para retirar as importações locais e voltar às edições públicas, move o ficheiro com sufixo `.indicators.sqlite` para fora da pasta da base.
