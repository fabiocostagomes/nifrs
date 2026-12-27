use serde::{Deserialize, Serialize};

use crate::error::{NifrsError, Result};
use crate::http::DadosGovClient;

pub const DADOS_GOV_API_BASE: &str = "https://dados.gov.pt/api/1/datasets";

#[derive(Debug, Clone, Deserialize)]
pub struct ApiDataset {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub license: Option<String>,
    pub last_modified: Option<String>,
    pub organization: Option<ApiOrg>,
    #[serde(default)]
    pub resources: Vec<ApiResource>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiOrg {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiResource {
    pub id: String,
    pub title: Option<String>,
    pub format: Option<String>,
    pub url: String,
    pub filesize: Option<u64>,
    pub last_modified: Option<String>,
}

/// Metadados resolvidos de um recurso específico a ingerir.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedResource {
    pub fonte_key: String,
    pub entidade_oficial: String,
    pub dataset_slug: String,
    pub resource_title: String,
    pub resource_url: String,
    pub license: String,
    pub last_modified: Option<String>,
    #[serde(default)]
    pub etag: Option<String>,
    pub filesize: Option<u64>,
    pub local_filename: String,
}

/// Verifica se a licença nos metadados do `dados.gov.pt` é explicitamente aberta (não `notspecified`).
pub fn is_explicit_open_license(license: &str) -> bool {
    let l = license.trim().to_lowercase();
    !l.is_empty() && l != "notspecified"
}

pub fn fetch_dataset(client: &DadosGovClient, slug: &str) -> Result<ApiDataset> {
    let url = format!("{DADOS_GOV_API_BASE}/{slug}/");
    client.get_json(&url)
}

/// Seleciona o primeiro recurso de um dataset que corresponda ao formato e substring no título/URL.
pub fn pick_resource<'a>(
    ds: &'a ApiDataset,
    format_hint: Option<&str>,
    name_contains: Option<&str>,
) -> Result<&'a ApiResource> {
    let fmt_lower = format_hint.map(|s| s.to_lowercase());
    let pat_lower = name_contains.map(|s| s.to_lowercase());

    // Ordena por last_modified desc para preferir sempre o recurso mais recente se houver vários
    let mut candidates: Vec<&ApiResource> = ds
        .resources
        .iter()
        .filter(|r| {
            let fmt_ok = match &fmt_lower {
                Some(f) => {
                    r.format
                        .as_deref()
                        .map(|rf| rf.to_lowercase().contains(f))
                        .unwrap_or(false)
                        || r.url.to_lowercase().ends_with(&format!(".{f}"))
                }
                None => true,
            };
            let name_ok = match &pat_lower {
                Some(p) => {
                    let filename = r.url.rsplit('/').next().unwrap_or(&r.url).to_lowercase();
                    r.title
                        .as_deref()
                        .map(|t| t.to_lowercase().contains(p))
                        .unwrap_or(false)
                        || filename.contains(p)
                }
                None => true,
            };
            fmt_ok && name_ok
        })
        .collect();

    candidates.sort_by(|a, b| b.last_modified.cmp(&a.last_modified));
    candidates.into_iter().next().ok_or_else(|| {
        NifrsError::ResourceNotFound(format!(
            "dataset={} format={:?} match={:?}",
            ds.slug, format_hint, name_contains
        ))
    })
}

pub fn build_resolved(
    fonte_key: &str,
    default_org: &str,
    ds: &ApiDataset,
    res: &ApiResource,
    local_filename: &str,
) -> ResolvedResource {
    ResolvedResource {
        fonte_key: fonte_key.to_string(),
        entidade_oficial: ds
            .organization
            .as_ref()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| default_org.to_string()),
        dataset_slug: ds.slug.clone(),
        resource_title: res
            .title
            .clone()
            .unwrap_or_else(|| local_filename.to_string()),
        resource_url: res.url.clone(),
        license: ds
            .license
            .clone()
            .unwrap_or_else(|| "notspecified".to_string()),
        last_modified: res
            .last_modified
            .clone()
            .or_else(|| ds.last_modified.clone()),
        etag: None,
        filesize: res.filesize,
        local_filename: local_filename.to_string(),
    }
}

/// Slugs permanentes confirmados na Fase 0 (`docs/phase0-fontes.md`).
pub mod slugs {
    pub const STARTUP: &str = "lista-de-empresas-reconhecidas-com-o-estatuto-de-startup";
    pub const PT2030_OPERACOES: &str = "datasets-pt2030-03-lista-de-operacoes-pt2030";
    pub const PT2030_ENTIDADES: &str = "datasets-pt2030-05-lista-de-entidades-pt2030";
    pub const PT2020_ALL: &str = "datasets-do-portugal-2020";
    pub const PRR_PROJETOS: &str = "dataset-estrutura-de-missao-prr-projetos-2";
    pub const PRR_ENTIDADES: &str = "dataset-estrutura-de-missao-prr-entidades-1";
    pub const PRR_CONTRATUALIZACAO: &str = "dataset-estrutura-de-missao-prr-contratualizacao-1";
    pub const PRR_CONTRATOS_PUBLICOS: &str = "dataset-estrutura-de-missao-prr-contratos-publicos";
    pub const BASE_ENTIDADES: &str = "contratos-publicos-portal-base-impic-entidades";
    pub const BASE_CONTRATOS: &str =
        "contratos-publicos-portal-base-impic-contratos-de-2012-a-2026";
    pub const BASE_MODIFICACOES: &str =
        "contratos-publicos-portal-base-impic-modificacoes-contratuais-de-2012-a-2026";
    pub const BASE_ANUNCIOS: &str = "contratos-publicos-portal-base-impic-anuncios-de-2012-a-2026";

    // Os slugs do IMPIC incluem o último ano e podem mudar. A API também aceita o ID.
    pub const BASE_CONTRATOS_ID: &str = "66d72d488ca4b7cb2de28712";
    pub const BASE_MODIFICACOES_ID: &str = "668d65dbcb1b953e80198435";
    pub const BASE_ANUNCIOS_ID: &str = "66d72fbc58cd7a63dae28712";

    pub fn igf_subvencoes(year: u16) -> String {
        format!("listas-de-subvencoes-e-beneficios-publicos-e-de-doacoes-ano-{year}")
    }

    pub fn at_beneficios_fiscais_slug(year: u16) -> String {
        format!("beneficios-fiscais-relativos-ao-periodo-de-tributacao-de-{year}")
    }
}

/// Base oficial no Portal das Finanças para as listas do Art.º 15.º-A do EBF.
pub const AT_BF_DOCUMENTS_BASE: &str = "https://info.portaldasfinancas.gov.pt/pt/dgci/divulgacao/Area_Beneficios_Fiscais/Listas_de_contribuintes_com_beneficios_fiscais/Documents";

/// Devolve `(url_oficial, nome_ficheiro_local)` para o ficheiro `.xlsx` de benefícios fiscais da AT.
/// Suporta os anos desde 2019 (padrão uniforme `BF_1_<ANO>...`) bem como `2015..=2018` (padrões históricos oficiais).
pub fn at_bf_url_and_filename(year: u16) -> Option<(String, String)> {
    let remote_name = match year {
        2019..=9999 => format!("BF_1_{year}_beneficiarios_por_tipo_de_imposto_e_beneficio.xlsx"),
        2018 => "BF_2018_lista_beneficiarios_por_tipo_de_imposto_e_beneficio.xlsx".to_string(),
        2017 => "BF_2017_lista_beneficiarios_por_tipo_de_imposto_e_beneficio.XLSX".to_string(),
        2016 => "BF_2016_lista_beneficiarios_tipo_imposto_beneficio.xlsx".to_string(),
        2015 => "BF_2015_Lista_beneficiarios_tipo_imposto_beneficio.XLSX".to_string(),
        _ => return None,
    };
    let url = format!("{AT_BF_DOCUMENTS_BASE}/{remote_name}");
    let local = format!("at_bf_{year}.xlsx");
    Some((url, local))
}

/// Base oficial da Comissão Europeia para os datasets anuais do EU Financial Transparency System (FTS).
pub const EU_FTS_BASE_URL: &str =
    "https://ec.europa.eu/budget/financial-transparency-system/download";

/// Devolve `(url_oficial, nome_ficheiro_local)` para um ano do EU FTS (desde 2007).
pub fn eu_fts_url_and_filename(year: u16) -> Option<(String, String)> {
    if !(2007..=9999).contains(&year) {
        return None;
    }
    let url = format!("{EU_FTS_BASE_URL}/{year}_FTS_dataset_en.csv");
    let local = format!("eu_fts_{year}.csv");
    Some((url, local))
}

/// Base oficial no Portal das Finanças para as listagens de entidades autorizadas à consignação de IRS/IVA.
pub const AT_CONSIGNACAO_DOCUMENTS_BASE: &str =
    "https://info.portaldasfinancas.gov.pt/pt/apoio_contribuinte/IRS/Documents";

/// Devolve `(url_oficial, nome_ficheiro_local)` para a lista anual da AT de Consignação IRS/IVA.
/// `2015` é publicado em `.xls` (BIFF8); a partir de 2016 em `.xlsx`.
pub fn at_consignacao_url_and_filename(year: u16) -> Option<(String, String)> {
    let ext = match year {
        2015 => "xls",
        2016..=9999 => "xlsx",
        _ => return None,
    };
    let remote = format!("Listagem_entidades_autorizadas_a_beneficiar_da_consignacao_{year}.{ext}");
    let url = format!("{AT_CONSIGNACAO_DOCUMENTS_BASE}/{remote}");
    let local = format!("at_consignacao_{year}.{ext}");
    Some((url, local))
}

/// Endpoint oficial do manifest *Golden Copy* mais recente da GLEIF (`CC0`).
pub const GLEIF_LATEST_URL: &str =
    "https://goldencopy.gleif.org/api/v2/golden-copies/publishes/latest";

/// Endpoint oficial do mapeamento `BIC <-> LEI` da GLEIF (`CC0`, ~366 KB `.csv.zip`).
pub const GLEIF_BIC_LEI_URL: &str = "https://mapping.gleif.org/api/v2/bic-lei/latest/download";

#[derive(Debug, Clone)]
pub struct GleifGoldenCopyInfo {
    pub publish_date: Option<String>,
    pub lei2_csv_url: String,
    pub lei2_size: Option<u64>,
    pub rr_csv_url: Option<String>,
    pub rr_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GleifLatestResponse {
    data: GleifLatestData,
}

#[derive(Debug, Deserialize)]
struct GleifLatestData {
    publish_date: Option<String>,
    lei2: Option<GleifDatasetNode>,
    rr: Option<GleifDatasetNode>,
}

#[derive(Debug, Deserialize)]
struct GleifDatasetNode {
    full_file: Option<GleifFullFile>,
}

#[derive(Debug, Deserialize)]
struct GleifFullFile {
    csv: Option<GleifFileEntry>,
}

#[derive(Debug, Deserialize)]
struct GleifFileEntry {
    url: String,
    size: Option<u64>,
}

/// Obtém os URLs oficiais mais recentes dos ficheiros Golden Copy CSV (`lei2` e `rr`) da GLEIF.
pub fn fetch_gleif_latest(client: &DadosGovClient) -> Result<GleifGoldenCopyInfo> {
    let resp: GleifLatestResponse = client.get_json(GLEIF_LATEST_URL)?;
    let lei2_csv = resp
        .data
        .lei2
        .and_then(|n| n.full_file)
        .and_then(|f| f.csv)
        .ok_or_else(|| {
            NifrsError::ResourceNotFound("GLEIF Golden Copy sem entrada lei2.full_file.csv".into())
        })?;
    let rr_csv = resp.data.rr.and_then(|n| n.full_file).and_then(|f| f.csv);

    Ok(GleifGoldenCopyInfo {
        publish_date: resp.data.publish_date,
        lei2_csv_url: lei2_csv.url,
        lei2_size: lei2_csv.size,
        rr_csv_url: rr_csv.as_ref().map(|r| r.url.clone()),
        rr_size: rr_csv.and_then(|r| r.size),
    })
}

/// Metadados do Domínio 169 da BPstat API (Banco de Portugal — Central de Balanços).
pub const BPSTAT_DOMAIN_169_META_URL: &str =
    "https://bpstat.bportugal.pt/data/v1/domains/169/?lang=PT";
/// Dataset de indicadores económico-financeiros anuais das empresas (Domain 169).
pub const BPSTAT_D169_INDICATORS_URL: &str = "https://bpstat.bportugal.pt/data/v1/domains/169/datasets/626d05f424a651dac45b8f81f6150ffd/?lang=PT&page_size=100";
/// Dataset de rubricas anuais de Balanço/DR das empresas (Domain 169, Milhares €).
pub const BPSTAT_D169_RUBRICAS_URL: &str = "https://bpstat.bportugal.pt/data/v1/domains/169/datasets/ff99fb59e7ab2b6801a86a2e089721dc/?lang=PT&page_size=100";

/// Indicadores oficiais de Finanças Municipais do INE (NUTS 2024, `2021–2025`, licença `cc-by`).
/// Cada tuplo é `(varcd, slug_dados_gov, local_filename)`.
pub const INE_FINANCAS_MUNICIPAIS_SERIES: &[(&str, &str, &str)] = &[
    (
        "0013908",
        "receitas-eur-das-camaras-municipais-1",
        "ine_financas_0013908.json",
    ),
    (
        "0013909",
        "despesas-eur-das-camaras-municipais-1",
        "ine_financas_0013909.json",
    ),
    (
        "0013902",
        "proporcao-de-receitas-proprias-no-total-de-receitas-das-camaras-municipais",
        "ine_financas_0013902.json",
    ),
    (
        "0013906",
        "proporcao-de-despesas-com-pessoal-no-total-de-despesas-das-camaras-municipais-1",
        "ine_financas_0013906.json",
    ),
    (
        "0013900",
        "relacao-entre-receitas-e-despesas-das-operacoes-nao-financeiras-das-camaras-municipais-1",
        "ine_financas_0013900.json",
    ),
    (
        "0013903",
        "proporcao-dos-impostos-nas-receitas-das-operacoes-nao-financeiras-das-camaras-municipais-1",
        "ine_financas_0013903.json",
    ),
    (
        "0013899",
        "receitas-das-operacoes-nao-financeiras-das-camaras-municipais-por-habitante-eur-hab-1",
        "ine_financas_0013899.json",
    ),
];

/// Devolve o URL oficial da API JSON multi-ano (`Dim1=T`) do INE para um `varcd`.
pub fn ine_json_indicator_url(varcd: &str) -> String {
    format!("https://www.ine.pt/ine/json_indicador/pindica.jsp?op=2&varcd={varcd}&Dim1=T&lang=PT")
}
