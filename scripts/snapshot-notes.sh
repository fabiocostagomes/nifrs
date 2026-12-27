#!/usr/bin/env bash
set -euo pipefail

# Gera as notas a partir das fontes efetivamente incluídas no pacote.
manifest="${1:?Indica o manifesto do pacote}"
tag="${2:?Indica a etiqueta da publicação}"
update="nifrs update"
if [[ "$tag" == data-full ]]; then
  update+=" --full"
fi

jq -er '
  def years($prefix):
    [.sources[].fonte | select(startswith($prefix)) | ltrimstr($prefix)]
    | unique | if length == 0 then "sem dados" else join(", ") end;
  def mib: (. / 1048576 | round | tostring) + " MiB";
  "Base de dados do nifrs gerada em \(.built_at).",
  "",
  "- Esquema SQLite v\(.schema_version), gerado com o nifrs v\(.nifrs_version).",
  "- \(.total_entities) entidades coletivas e públicas. Os NIF de pessoas singulares são filtrados na importação.",
  "- SQLite de \(.sqlite_size_bytes | mib), comprimido para \(.zst_size_bytes | mib).",
  "- Contratos do Portal BASE por ano — \(years("base_contratos_")).",
  "- Subvenções da IGF — \(years("igf_subvencoes_")).",
  "- Doações da IGF — \(years("igf_doacoes_")).",
  "- Benefícios fiscais da AT — \(years("at_beneficios_fiscais_")).",
  "- Fundos europeus diretos (EU FTS) — \(years("eu_fts_")).",
  "- Consignação IRS/IVA da AT — \(years("at_consignacao_")).",
  "",
  "### Fontes e reutilização",
  "",
  ([.sources[].entidade_oficial] | unique | join(" · ")),
  "",
  "O ficheiro `manifest.json` identifica as fontes, as datas de atualização e as licenças de cada recurso. A licença do código não se estende aos dados.",
  "",
  ([.sources[] | select(.fonte | startswith("ine_setor_"))] |
    if length > 0 then
      "O nifrs seleciona e organiza por ano e CAE Rev. 3 os totais nacionais do Instituto Nacional de Estatística (INE), publicados sob [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).",
      "",
      (.[] | "- [\(.resource_title)](https://dados.gov.pt/pt/datasets/\(.dataset_slug)/)"),
      ""
    else empty end),
  (if (.indicator_coverage | length) > 0 then
    "### Indicadores públicos",
    "",
    "O nifrs seleciona entidades coletivas com correspondência na base. Cada percentagem compara os NIF encontrados com os NIF elegíveis no extrato, sem medir a cobertura de toda a atividade.",
    "",
    (. as $m | .indicator_coverage[] as $c |
      ($m.sources[] | select(.fonte == $c.source)) as $s |
      "- **\($c.source | ascii_upcase)** · edição \($s.last_modified) · \($c.period) · \($c.matched_entities) de \($c.eligible_entities) NIF (\($c.match_pct)%) · \($c.observations) registos."),
    "",
    "ACSS, I.P. · [Exames Convencionados por Área MCDT](https://transparencia.sns.gov.pt/explore/dataset/exames-convencionados-e-area-mcdt/) · [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Atos e requisições agregados separadamente por ano e área. O último ano pode ser parcial.",
    "",
    "União Europeia · [CORDIS](https://cordis.europa.eu/projects) · [Decisão 2011/833/UE](https://eur-lex.europa.eu/eli/dec/2011/833/oj). Participações distintas de organizações portuguesas por projeto e papel, sem montantes.",
    "",
    "União Europeia · [TED Open Data](https://data.ted.europa.eu/) · [Condições de reutilização](https://ted.europa.eu/en/legal-notice). Referências de fornecedores portugueses com compradores estrangeiros em anúncios de resultados. Cobertura parcial e possíveis repetições entre anúncios.",
    ""
  else empty end),
  (if any(.sources[]; .fonte == "dgal_freguesias") then
    "As [freguesias](https://portalautarquico.dgal.gov.pt/pt-PT/freguesias/) provêm da Direção-Geral das Autarquias Locais (DGAL). Os [avisos legais](https://portalautarquico.dgal.gov.pt/pt-PT/avisos-legais/) exigem menção da fonte e admitem uso pessoal ou público sem fins lucrativos ou ofensivos.",
    ""
  else empty end),
  (if any(.sources[]; .fonte == "gleif_elf") then
    "As designações das formas jurídicas portuguesas provêm da [lista ELF da GLEIF](https://www.gleif.org/en/lei-data/code-lists/iso-20275-entity-legal-forms-code-list). A GLEIF declara [CC0 para os dados publicados no seu site](https://www.gleif.org/en/about/open-data). O manifesto mantém `notspecified` para o CSV, que não indica uma licença própria.",
    ""
  else empty end)
' "$manifest"

printf '### Atualizar a base local\n\n```bash\n%s\n```\n' "$update"
