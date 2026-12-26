//! Ingestão dos benchmarks financeiros setoriais da Central de Balanços do Banco de Portugal
//! via **BPstat API v1 — Domain 169** (JSON-stat 2.0, 2 datasets: indicadores + rubricas).

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use rusqlite::{Connection, params};
use serde_json::Value;

use crate::error::{NifrsError, Result};
use crate::http::DadosGovClient;
use crate::ingest::common::IngestStats;

/// Código da categoria BPstat para o agregado nacional das Sociedades Não Financeiras (exc. sedes sociais).
pub const BPSTAT_TOTAL_SNF_CAT_ID: &str = "7588";

/// Normaliza um código CAE (4 ou 5 dígitos) para 5 dígitos com zero à esquerda (`"1111"` -> `"01111"`).
pub fn normalize_cae5(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    match digits.len() {
        4 => Some(format!("0{digits}")),
        5 => Some(digits),
        _ => None,
    }
}

/// Mapeia um código CAE Rev. 3 (4 ou 5 dígitos) para a categoria de setor correspondente no
/// Domain 169 da BPstat (CAE Rev. 4 — Sociedades Não Financeiras).
///
/// Devolve `None` para atividades fora do universo SNF (banca/seguros Secção K `64–66`,
/// Administração Pública Secção O `84`, famílias/organismos internacionais Secções T/U `97–99`).
pub fn map_cae_to_bpstat_sector(raw_cae: &str) -> Option<&'static str> {
    let cae5 = normalize_cae5(raw_cae)?;
    if cae5 == "70100" {
        return Some("7677"); // Atividades das sedes sociais
    }
    if cae5 == "41100" {
        // Promoção imobiliária transitou da Secção F (41100) para L (68120) em CAE Rev. 4
        return Some("7675");
    }
    if cae5.starts_with("452") || cae5 == "45402" {
        // Manutenção e reparação de veículos automóveis (452*) e motociclos (45402 -> 95320)
        // transitaram da Secção G para S em CAE Rev. 4
        return Some("7587");
    }
    let div: u16 = cae5[..2].parse().ok()?;
    match div {
        1..=3 => Some("7638"),             // Agricultura, floresta e pesca
        5..=9 => Some("7640"),             // Indústrias extrativas
        10..=33 => Some("7641"),           // Indústrias transformadoras
        35 => Some("7657"),                // Eletricidade, gás, vapor e ar condicionado
        36..=39 => Some("7658"),           // Água, saneamento e gestão de resíduos
        41..=43 => Some("7659"),           // Construção
        45..=47 => Some("7663"),           // Comércio por grosso e a retalho
        49..=53 => Some("7666"),           // Transportes e armazenagem
        55..=56 => Some("7669"),           // Alojamento e restauração
        58..=63 => Some("7584"),           // Informação e comunicação
        68 => Some("7675"),                // Atividades imobiliárias
        69..=75 | 77..=82 => Some("7586"), // Consultoria, científicas, técnicas e administrativas
        85..=88 | 90..=96 => Some("7587"), // Educação, saúde, serviços sociais/pessoais e outras
        64..=66 | 84 | 97..=99 => None,    // Fora do universo SNF
        _ => None,
    }
}

/// Descarrega todas as páginas JSON-stat de um dataset da BPstat API e grava como um array JSON local.
pub fn download_bpstat_dataset_pages(
    client: &DadosGovClient,
    first_page_url: &str,
    dest: &Path,
) -> Result<String> {
    let mut pages: Vec<Value> = Vec::new();
    let mut next_url = Some(first_page_url.to_string());
    let mut guard = 0usize;

    while let Some(url) = next_url {
        guard += 1;
        if guard > 40 {
            return Err(NifrsError::Other(
                "Paginação BPstat excedeu o limite de segurança (40 páginas)".into(),
            ));
        }
        let page: Value = client.get_json(&url)?;
        if !page.get("id").is_some_and(Value::is_array)
            || !page.get("size").is_some_and(Value::is_array)
            || !page.get("dimension").is_some_and(Value::is_object)
        {
            return Err(NifrsError::Other(format!(
                "Resposta JSON-stat inválida da BPstat em {url}"
            )));
        }
        next_url = page
            .get("extension")
            .and_then(|e| e.get("next_page"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                if s.starts_with("https://bpstat.bportugal.pt/") {
                    Ok(s.to_string())
                } else {
                    Err(NifrsError::Other(format!(
                        "URL de paginação BPstat fora do domínio oficial: {s}"
                    )))
                }
            })
            .transpose()?;
        pages.push(page);
    }

    if pages.is_empty() {
        return Err(NifrsError::Other("Dataset BPstat vazio".into()));
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension("download.tmp");
    let serialized = serde_json::to_vec(&pages)?;
    fs::write(&tmp, &serialized)?;
    fs::rename(&tmp, dest)?;

    crate::http::sha256_file(dest)
}

/// Consulta `obs_updated_at` do domínio 169 da BPstat para validação leve de cache.
pub fn fetch_bpstat_domain_updated_at(client: &DadosGovClient, meta_url: &str) -> Option<String> {
    let v: Value = client.get_json(meta_url).ok()?;
    v.get("obs_updated_at")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[derive(Default)]
struct SectorYearAcc {
    setor_nome: String,
    // Indicadores diretos ds1 (dim 23)
    num_empresas: Option<i64>,
    num_pessoas: Option<i64>,
    autonomia_financeira_pct: Option<f64>,
    rendibilidade_ativo_pct: Option<f64>,
    rendibilidade_cp_pct: Option<f64>,
    cobertura_gastos_fin: Option<f64>,
    financiamentos_ativo_pct: Option<f64>,
    financiamentos_passivo_pct: Option<f64>,
    prazo_medio_receb_dias: Option<f64>,
    prazo_medio_pag_dias: Option<f64>,
    pct_cp_negativo: Option<f64>,
    pct_rl_negativo: Option<f64>,
    pct_gastos_fin_gt_ebitda: Option<f64>,
    // Rubricas ds2 (dim 48, em Milhares €) para derivação exata de margens/endividamento
    vendas_k: Option<f64>,
    ebitda_k: Option<f64>,
    resultado_liquido_k: Option<f64>,
    gastos_pessoal_k: Option<f64>,
    ativo_k: Option<f64>,
    passivo_k: Option<f64>,
    gastos_fin_k: Option<f64>,
    financiamentos_k: Option<f64>,
}

/// Ingere os ficheiros JSON-stat consolidados do Domain 169 da BPstat (`indicators` + opcional `rubricas`).
pub fn ingest_bpstat_domain169(
    conn: &mut Connection,
    indicators_path: &Path,
    rubricas_path: Option<&Path>,
) -> Result<IngestStats> {
    let mut acc: HashMap<(String, i64), SectorYearAcc> = HashMap::new();
    let mut stats = IngestStats::default();

    let ind_pages = read_json_pages(indicators_path)?;
    for page in &ind_pages {
        decode_jsonstat_page(page, "23", &mut acc, &mut stats)?;
    }

    if let Some(rub_path) = rubricas_path
        && rub_path.is_file()
    {
        let rub_pages = read_json_pages(rub_path)?;
        for page in &rub_pages {
            decode_jsonstat_page(page, "48", &mut acc, &mut stats)?;
        }
    }

    if acc.is_empty() {
        return Err(NifrsError::Other(format!(
            "Nenhum indicador BPstat válido encontrado em {}",
            indicators_path.display()
        )));
    }

    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            r#"
            INSERT OR REPLACE INTO bpstat_setor_benchmarks (
                cae_cat_id, setor_nome, ano, num_empresas, num_pessoas,
                autonomia_financeira_pct, rendibilidade_ativo_pct, rendibilidade_cp_pct,
                cobertura_gastos_fin, financiamentos_ativo_pct, financiamentos_passivo_pct,
                prazo_medio_receb_dias, prazo_medio_pag_dias,
                pct_cp_negativo, pct_rl_negativo, pct_gastos_fin_gt_ebitda,
                margem_ebitda_pct, margem_liquida_pct, peso_gastos_pessoal_pct,
                endividamento_pct, custo_financiamento_pct, volume_negocios_medio_eur
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8,
                ?9, ?10, ?11,
                ?12, ?13,
                ?14, ?15, ?16,
                ?17, ?18, ?19,
                ?20, ?21, ?22
            )
            "#,
        )?;

        for ((cae_cat_id, ano), s) in acc {
            let margem_ebitda_pct = ratio_pct(s.ebitda_k, s.vendas_k);
            let margem_liquida_pct = ratio_pct(s.resultado_liquido_k, s.vendas_k);
            let peso_gastos_pessoal_pct = ratio_pct(s.gastos_pessoal_k, s.vendas_k);
            let endividamento_pct = ratio_pct(s.passivo_k, s.ativo_k);
            let custo_financiamento_pct = ratio_pct(s.gastos_fin_k, s.financiamentos_k);
            let volume_negocios_medio_eur = match (s.vendas_k, s.num_empresas) {
                (Some(vk), Some(ne)) if ne > 0 => Some(((vk * 1000.0) / ne as f64).round()),
                _ => None,
            };

            let setor_nome = if s.setor_nome.is_empty() {
                cae_cat_id.clone()
            } else {
                s.setor_nome
            };

            stmt.execute(params![
                cae_cat_id,
                setor_nome,
                ano,
                s.num_empresas,
                s.num_pessoas,
                s.autonomia_financeira_pct.map(round2),
                s.rendibilidade_ativo_pct.map(round2),
                s.rendibilidade_cp_pct.map(round2),
                s.cobertura_gastos_fin.map(round2),
                s.financiamentos_ativo_pct.map(round2),
                s.financiamentos_passivo_pct.map(round2),
                s.prazo_medio_receb_dias.map(round1),
                s.prazo_medio_pag_dias.map(round1),
                s.pct_cp_negativo.map(round2),
                s.pct_rl_negativo.map(round2),
                s.pct_gastos_fin_gt_ebitda.map(round2),
                margem_ebitda_pct,
                margem_liquida_pct,
                peso_gastos_pessoal_pct,
                endividamento_pct,
                custo_financiamento_pct,
                volume_negocios_medio_eur,
            ])?;
            stats.rows_kept += 1;
        }
    }
    tx.commit()?;

    Ok(stats)
}

fn read_json_pages(path: &Path) -> Result<Vec<Value>> {
    let f = File::open(path)?;
    let root: Value = serde_json::from_reader(BufReader::new(f))?;
    match root {
        Value::Array(arr) => Ok(arr),
        obj @ Value::Object(_) => Ok(vec![obj]),
        _ => Err(NifrsError::Other(format!(
            "Formato JSON inesperado em {}",
            path.display()
        ))),
    }
}

fn decode_jsonstat_page(
    page: &Value,
    metric_dim_id: &str,
    acc: &mut HashMap<(String, i64), SectorYearAcc>,
    stats: &mut IngestStats,
) -> Result<()> {
    let ids: Vec<&str> = page
        .get("id")
        .and_then(Value::as_array)
        .ok_or_else(|| NifrsError::Other("JSON-stat BPstat sem array 'id'".into()))?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let sizes: Vec<usize> = page
        .get("size")
        .and_then(Value::as_array)
        .ok_or_else(|| NifrsError::Other("JSON-stat BPstat sem array 'size'".into()))?
        .iter()
        .filter_map(|v| v.as_u64().map(|n| n as usize))
        .collect();
    if ids.len() != sizes.len() || ids.is_empty() {
        return Err(NifrsError::Other(
            "Dimensões JSON-stat inconsistentes".into(),
        ));
    }

    let dim_obj = page
        .get("dimension")
        .and_then(Value::as_object)
        .ok_or_else(|| NifrsError::Other("JSON-stat BPstat sem objeto 'dimension'".into()))?;

    let pos_cae = ids
        .iter()
        .position(|&d| d == "52")
        .ok_or_else(|| NifrsError::Other("JSON-stat BPstat sem dimensão CAE '52'".into()))?;
    let pos_metric = ids
        .iter()
        .position(|&d| d == metric_dim_id)
        .ok_or_else(|| {
            NifrsError::Other(format!("JSON-stat BPstat sem dimensão '{metric_dim_id}'"))
        })?;
    let pos_date = ids
        .iter()
        .position(|&d| d == "reference_date")
        .ok_or_else(|| NifrsError::Other("JSON-stat BPstat sem 'reference_date'".into()))?;

    let cae_keys = extract_dim_index(dim_obj.get("52"))?;
    let cae_labels = extract_dim_labels(dim_obj.get("52"));
    let metric_keys = extract_dim_index(dim_obj.get(metric_dim_id))?;
    let date_keys = extract_dim_index(dim_obj.get("reference_date"))?;

    // Calcula strides em ordem row-major (C-order)
    let mut strides = vec![1usize; sizes.len()];
    for i in (0..sizes.len().saturating_sub(1)).rev() {
        strides[i] = strides[i + 1].saturating_mul(sizes[i + 1]);
    }

    let mut visit_obs = |flat_idx: usize, val: f64| {
        if !val.is_finite() {
            return;
        }
        stats.rows_total += 1;
        let idx_cae = (flat_idx / strides[pos_cae]) % sizes[pos_cae];
        let idx_metric = (flat_idx / strides[pos_metric]) % sizes[pos_metric];
        let idx_date = (flat_idx / strides[pos_date]) % sizes[pos_date];

        let Some(cae_id) = cae_keys.get(idx_cae) else {
            return;
        };
        let Some(metric_id) = metric_keys.get(idx_metric) else {
            return;
        };
        let Some(date_str) = date_keys.get(idx_date) else {
            return;
        };
        let Some(ano) = date_str.get(..4).and_then(|y| y.parse::<i64>().ok()) else {
            return;
        };

        let entry = acc
            .entry((cae_id.clone(), ano))
            .or_insert_with(|| SectorYearAcc {
                setor_nome: cae_labels
                    .get(cae_id)
                    .cloned()
                    .unwrap_or_else(|| cae_id.clone()),
                ..Default::default()
            });
        if entry.setor_nome.is_empty()
            && let Some(lbl) = cae_labels.get(cae_id)
        {
            entry.setor_nome = lbl.clone();
        }

        if metric_dim_id == "23" {
            match metric_id.as_str() {
                "3362" => entry.num_empresas = Some(val.round() as i64),
                "3361" => entry.num_pessoas = Some(val.round() as i64),
                "3367" => entry.autonomia_financeira_pct = Some(val),
                "3371" => entry.rendibilidade_ativo_pct = Some(val),
                "3466" => entry.rendibilidade_cp_pct = Some(val),
                "3375" => entry.cobertura_gastos_fin = Some(val),
                "3376" => entry.financiamentos_ativo_pct = Some(val),
                "3368" => entry.financiamentos_passivo_pct = Some(val),
                "3448" => entry.prazo_medio_receb_dias = Some(val),
                "3447" => entry.prazo_medio_pag_dias = Some(val),
                "3386" => entry.pct_cp_negativo = Some(val),
                "3420" => entry.pct_rl_negativo = Some(val),
                "3384" => entry.pct_gastos_fin_gt_ebitda = Some(val),
                _ => {}
            }
        } else {
            // Rubricas ds2 (dim 48, Milhares €)
            match metric_id.as_str() {
                "3977" => entry.vendas_k = Some(val),
                "3749" => entry.ebitda_k = Some(val),
                "3723" => entry.resultado_liquido_k = Some(val),
                "3731" => entry.gastos_pessoal_k = Some(val),
                "3689" => entry.ativo_k = Some(val),
                "3714" => entry.passivo_k = Some(val),
                "3750" => entry.gastos_fin_k = Some(val),
                "3715" => entry.financiamentos_k = Some(val),
                _ => {}
            }
        }
    };

    match page.get("value") {
        Some(Value::Object(map)) => {
            for (k, v) in map {
                if let (Ok(idx), Some(val)) = (k.parse::<usize>(), v.as_f64()) {
                    visit_obs(idx, val);
                }
            }
        }
        Some(Value::Array(arr)) => {
            for (idx, v) in arr.iter().enumerate() {
                if let Some(val) = v.as_f64() {
                    visit_obs(idx, val);
                }
            }
        }
        _ => {}
    }

    Ok(())
}

fn extract_dim_index(dim: Option<&Value>) -> Result<Vec<String>> {
    let idx = dim
        .and_then(|d| d.get("category"))
        .and_then(|c| c.get("index"))
        .ok_or_else(|| NifrsError::Other("Dimensão JSON-stat sem category.index".into()))?;
    match idx {
        Value::Array(arr) => Ok(arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()),
        Value::Object(map) => {
            let mut pairs: Vec<(usize, String)> = map
                .iter()
                .filter_map(|(k, v)| v.as_u64().map(|pos| (pos as usize, k.clone())))
                .collect();
            pairs.sort_by_key(|(pos, _)| *pos);
            Ok(pairs.into_iter().map(|(_, k)| k).collect())
        }
        _ => Err(NifrsError::Other(
            "category.index JSON-stat com tipo inesperado".into(),
        )),
    }
}

fn extract_dim_labels(dim: Option<&Value>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(map) = dim
        .and_then(|d| d.get("category"))
        .and_then(|c| c.get("label"))
        .and_then(Value::as_object)
    {
        for (k, v) in map {
            if let Some(s) = v.as_str() {
                out.insert(k.clone(), s.trim().to_string());
            }
        }
    }
    out
}

fn ratio_pct(num: Option<f64>, den: Option<f64>) -> Option<f64> {
    match (num, den) {
        (Some(n), Some(d)) if d.abs() > 1e-6 => Some(round2((n / d) * 100.0)),
        _ => None,
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::init_schema;

    #[test]
    fn maps_cae_rev3_and_4digit_padded_to_bpstat_rev4_sectors() {
        // 4 dígitos sem zero à esquerda (ex.: 1111 -> 01111 Agricultura)
        assert_eq!(normalize_cae5("1111"), Some("01111".to_string()));
        assert_eq!(map_cae_to_bpstat_sector("1111"), Some("7638"));
        // Informação e comunicação (62010 -> 7584)
        assert_eq!(map_cae_to_bpstat_sector("62010"), Some("7584"));
        // Indústrias transformadoras (11071 -> 7641)
        assert_eq!(map_cae_to_bpstat_sector("11071"), Some("7641"));
        // Regras especiais Rev.3 -> Rev.4 (mudança de secção antes do agrupamento por divisão)
        assert_eq!(map_cae_to_bpstat_sector("41100"), Some("7675")); // Promoção imobiliária -> Imobiliário
        assert_eq!(map_cae_to_bpstat_sector("41200"), Some("7659")); // Construção de edifícios -> Construção
        assert_eq!(map_cae_to_bpstat_sector("45200"), Some("7587")); // Reparação automóvel -> Serviços
        assert_eq!(map_cae_to_bpstat_sector("45402"), Some("7587")); // Reparação motociclos -> Serviços
        assert_eq!(map_cae_to_bpstat_sector("45401"), Some("7663")); // Comércio motociclos -> Comércio
        // Regra especial: 70100 (sedes sociais) -> 7677
        assert_eq!(map_cae_to_bpstat_sector("70100"), Some("7677"));
        // Banca (64190) e Administração Pública (84113) ficam fora do universo SNF
        assert_eq!(map_cae_to_bpstat_sector("64190"), None);
        assert_eq!(map_cae_to_bpstat_sector("84113"), None);
    }

    #[test]
    fn decodes_bpstat_jsonstat_indicators_and_rubricas_to_derived_ratios() {
        let dir = std::env::temp_dir().join(format!("nifrs_bpstat_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let ind_path = dir.join("ind.json");
        let rub_path = dir.join("rub.json");

        // 2 indicadores (3362 num_empresas, 3367 autonomia_fin) x 1 setor (7584) x 1 ano (2025)
        let ind_json = r#"[{
            "id": ["23", "52", "reference_date"],
            "size": [2, 1, 1],
            "dimension": {
                "23": {"category": {"index": ["3362", "3367"]}},
                "52": {"category": {"index": ["7584"], "label": {"7584": "Informação e comunicação"}}},
                "reference_date": {"category": {"index": ["2025-12-31"]}}
            },
            "value": {"0": 1000.0, "1": 48.5}
        }]"#;
        // 4 rubricas (3977 vendas, 3749 ebitda, 3689 ativo, 3714 passivo) x 1 setor x 1 ano
        let rub_json = r#"[{
            "id": ["48", "52", "reference_date"],
            "size": [4, 1, 1],
            "dimension": {
                "48": {"category": {"index": ["3977", "3749", "3689", "3714"]}},
                "52": {"category": {"index": ["7584"], "label": {"7584": "Informação e comunicação"}}},
                "reference_date": {"category": {"index": ["2025-12-31"]}}
            },
            "value": {"0": 200000.0, "1": 40000.0, "2": 100000.0, "3": 51500.0}
        }]"#;

        fs::write(&ind_path, ind_json).unwrap();
        fs::write(&rub_path, rub_json).unwrap();

        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let stats = ingest_bpstat_domain169(&mut conn, &ind_path, Some(&rub_path)).unwrap();
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(stats.rows_kept, 1);
        let (nome, auto_fin, ebitda_m, endiv, vol_med): (String, f64, f64, f64, f64) = conn
            .query_row(
                "SELECT setor_nome, autonomia_financeira_pct, margem_ebitda_pct, endividamento_pct, volume_negocios_medio_eur FROM bpstat_setor_benchmarks WHERE cae_cat_id = '7584' AND ano = 2025",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(nome, "Informação e comunicação");
        assert!((auto_fin - 48.5).abs() < 1e-6);
        assert!((ebitda_m - 20.0).abs() < 1e-6);
        assert!((endiv - 51.5).abs() < 1e-6);
        assert!((vol_med - 200_000.0).abs() < 1e-6);
    }
}
