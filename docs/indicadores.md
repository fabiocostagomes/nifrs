# Indicadores por entidade

`nifrs indicators 506811913` mostra os contratos por ano e papel e o tempo mediano até à primeira assinatura por tipo de procedimento. Usa `--json`, o recurso HTTP `GET /api/v1/entities/506811913/indicators` ou a ferramenta MCP `entity_indicators` para obter os mesmos dados.

O prazo começa na data de publicação do anúncio. O cálculo exige a coincidência do identificador, do número do anúncio e do NIF do comprador. Conta uma vez cada anúncio, pela primeira assinatura válida. Exclui datas inválidas ou anteriores à publicação. A cobertura depende dos anos presentes e os anúncios recentes podem ainda estar abertos. Este indicador não mede prazos de pagamento.

## Importação opcional

Os dados seguintes ficam numa base de indicadores separada junto do SQLite escolhido. São para consulta local e não entram nas publicações automáticas. Usa o caminho indicado por `nifrs status` em `--db`. O exemplo usa uma cópia local de trabalho. O script requer Python 3.10+ e, para PDF, `pdftotext` do Poppler. Guarda apenas entidades coletivas validadas e presentes nessa base. Consulta as [condições de reutilização de cada fonte e os modelos de atribuição](reutilizacao.md) antes de partilhar resultados. A API e o MCP da mesma base também conseguem consultar estes dados.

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

Indica a edição real de cada ficheiro. A importação substitui uma fonte de cada vez em transação e recusa perdas de mais de 10% das entidades. A consulta TED tem um limite de 10 000 linhas. A apresentação de um indicador não comprova que a informação esteja completa. A consulta HTTP pode conservar a resposta anterior em cache durante cinco minutos. Para retirar todos os indicadores opcionais, move o ficheiro com sufixo `.indicators.sqlite` para fora da pasta da base.
