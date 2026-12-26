//! Ingestão das séries oficiais de **Finanças Municipais (INE · NUTS 2024 · `2021–2025`, `cc-by`)**
//! cruzadas de forma determinística pelos 308 códigos DICO oficiais para os respetivos NIPCs municipais.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rusqlite::{Connection, params};
use serde_json::Value;

use crate::error::{NifrsError, Result};
use crate::ingest::common::IngestStats;
use crate::ingest::municipios_pt::lookup_municipio_by_dico;

#[derive(Default)]
struct MunYearAcc {
    dico: String,
    municipio_nome: String,
    receitas_total_eur: Option<f64>,
    receitas_correntes_eur: Option<f64>,
    receitas_capital_eur: Option<f64>,
    imi_eur: Option<f64>,
    imt_eur: Option<f64>,
    iuc_eur: Option<f64>,
    derrama_eur: Option<f64>,
    despesas_total_eur: Option<f64>,
    despesas_correntes_eur: Option<f64>,
    despesas_pessoal_eur: Option<f64>,
    despesas_capital_eur: Option<f64>,
    investimento_bens_cap_eur: Option<f64>,
    receitas_proprias_pct: Option<f64>,
    despesas_pessoal_pct: Option<f64>,
    racio_rec_desp_nf_pct: Option<f64>,
    peso_impostos_pct: Option<f64>,
    receita_nf_por_habitante_eur: Option<f64>,
}

/// Faz ingestão de um conjunto de ficheiros JSON da API INE (`varcd`, `path`) para `ine_financas_municipais`.
///
/// Regras validadas na Fase 0:
/// - `len(geocod) == 7` filtra exatamente os 308 municípios; `&geocod[3..7]` é o código DICO oficial.
/// - `0013908` (Receitas) e `0013909` (Despesas) têm `Potencia10 = 3` (Milhares €) → multiplicados por `1000.0`.
/// - Registos sem chave `"valor"` (sinal convencional `"o"`) são tratados como `None`.
pub fn ingest_ine_financas_municipais(
    conn: &mut Connection,
    series_files: &[(&str, &Path)],
) -> Result<IngestStats> {
    let mut acc: HashMap<(String, i64), MunYearAcc> = HashMap::new();
    let mut stats = IngestStats::default();

    for &(varcd, path) in series_files {
        if !path.is_file() {
            continue;
        }
        parse_ine_series_file(varcd, path, &mut acc, &mut stats)?;
    }

    if acc.is_empty() {
        return Err(NifrsError::Other(
            "Nenhum registo municipal válido encontrado nos ficheiros INE".into(),
        ));
    }

    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            r#"
            INSERT OR REPLACE INTO ine_financas_municipais (
                nif, dico, municipio_nome, ano,
                receitas_total_eur, receitas_correntes_eur, receitas_capital_eur,
                imi_eur, imt_eur, iuc_eur, derrama_eur,
                despesas_total_eur, despesas_correntes_eur, despesas_pessoal_eur,
                despesas_capital_eur, investimento_bens_cap_eur,
                receitas_proprias_pct, despesas_pessoal_pct,
                racio_rec_desp_nf_pct, peso_impostos_pct, receita_nf_por_habitante_eur
            ) VALUES (
                ?1, ?2, ?3, ?4,
                ?5, ?6, ?7,
                ?8, ?9, ?10, ?11,
                ?12, ?13, ?14,
                ?15, ?16,
                ?17, ?18,
                ?19, ?20, ?21
            )
            "#,
        )?;

        for ((nif, ano), m) in acc {
            stmt.execute(params![
                nif,
                m.dico,
                m.municipio_nome,
                ano,
                m.receitas_total_eur,
                m.receitas_correntes_eur,
                m.receitas_capital_eur,
                m.imi_eur,
                m.imt_eur,
                m.iuc_eur,
                m.derrama_eur,
                m.despesas_total_eur,
                m.despesas_correntes_eur,
                m.despesas_pessoal_eur,
                m.despesas_capital_eur,
                m.investimento_bens_cap_eur,
                m.receitas_proprias_pct,
                m.despesas_pessoal_pct,
                m.racio_rec_desp_nf_pct,
                m.peso_impostos_pct,
                m.receita_nf_por_habitante_eur,
            ])?;
            stats.rows_kept += 1;
        }
    }
    tx.commit()?;

    Ok(stats)
}

fn parse_ine_series_file(
    varcd: &str,
    path: &Path,
    acc: &mut HashMap<(String, i64), MunYearAcc>,
    stats: &mut IngestStats,
) -> Result<()> {
    let f = File::open(path)?;
    let root: Value = serde_json::from_reader(BufReader::new(f))?;
    let item = match &root {
        Value::Array(arr) => arr.first().ok_or_else(|| {
            NifrsError::Other(format!("Array JSON INE vazio em {}", path.display()))
        })?,
        obj @ Value::Object(_) => obj,
        _ => {
            return Err(NifrsError::Other(format!(
                "JSON INE inválido em {}",
                path.display()
            )));
        }
    };

    let dados = item
        .get("Dados")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            NifrsError::Other(format!("JSON INE sem objeto 'Dados' em {}", path.display()))
        })?;

    for (year_str, rows_val) in dados {
        let Some(ano) = year_str.trim().parse::<i64>().ok() else {
            continue;
        };
        let Some(rows) = rows_val.as_array() else {
            continue;
        };

        for row in rows {
            let Some(geocod) = row.get("geocod").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            // Apenas códigos municipais de 7 caracteres (`len == 7` -> exatamente 308 municípios)
            if geocod.len() != 7 || !geocod.is_ascii() {
                continue;
            }
            let dico = &geocod[3..7];
            let Some((nif, nome_ine)) = lookup_municipio_by_dico(dico) else {
                continue;
            };

            let val_opt = parse_ine_value(row.get("valor"));
            let Some(val) = val_opt else {
                continue;
            };

            stats.rows_total += 1;
            let entry = acc
                .entry((nif.to_string(), ano))
                .or_insert_with(|| MunYearAcc {
                    dico: dico.to_string(),
                    municipio_nome: nome_ine.to_string(),
                    ..Default::default()
                });

            let dim3 = row
                .get("dim_3")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");

            match varcd {
                // Receitas em Milhares € (`Potencia10 = 3`) -> converter para EUR
                "0013908" => {
                    let eur = (val * 1000.0).round();
                    match dim3 {
                        "R" => entry.receitas_total_eur = Some(eur),
                        "R1" => entry.receitas_correntes_eur = Some(eur),
                        "R2" => entry.receitas_capital_eur = Some(eur),
                        "R11" => entry.iuc_eur = Some(eur),
                        "R12" => entry.imt_eur = Some(eur),
                        "R13" => entry.imi_eur = Some(eur),
                        "R14" => entry.derrama_eur = Some(eur),
                        _ => {}
                    }
                }
                // Despesas em Milhares € (`Potencia10 = 3`) -> converter para EUR
                "0013909" => {
                    let eur = (val * 1000.0).round();
                    match dim3 {
                        "D" => entry.despesas_total_eur = Some(eur),
                        "D1" => entry.despesas_correntes_eur = Some(eur),
                        "D11" => entry.despesas_pessoal_eur = Some(eur),
                        "D2" => entry.despesas_capital_eur = Some(eur),
                        "D21" => entry.investimento_bens_cap_eur = Some(eur),
                        _ => {}
                    }
                }
                "0013902" => entry.receitas_proprias_pct = Some(val),
                "0013906" => entry.despesas_pessoal_pct = Some(val),
                "0013900" => entry.racio_rec_desp_nf_pct = Some(val),
                "0013903" => entry.peso_impostos_pct = Some(val),
                "0013899" => entry.receita_nf_por_habitante_eur = Some(val),
                _ => {}
            }
        }
    }

    Ok(())
}

fn parse_ine_value(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() || trimmed == "-" || trimmed == ".." {
                return None;
            }
            trimmed.parse::<f64>().ok().filter(|x| x.is_finite())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::init_schema;
    use std::fs;

    #[test]
    fn ingests_ine_municipal_series_scaling_thousands_to_eur_and_filtering_nuts() {
        let dir = std::env::temp_dir().join(format!("nifrs_ine_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let rec_path = dir.join("0013908.json");
        let desp_path = dir.join("0013909.json");
        let prop_path = dir.join("0013902.json");

        // Montemor-o-Novo (DICO 0706, geocod 1C40706) + linha NUTS agregada 'PT' (deve ser ignorada)
        fs::write(
            &rec_path,
            r#"[{"IndicadorCod":"0013908","Dados":{"2025":[
                {"geocod":"PT","geodsg":"Portugal","dim_3":"R","valor":"12000000"},
                {"geocod":"1C40706","geodsg":"Montemor-o-Novo","dim_3":"R","valor":"25000"},
                {"geocod":"1C40706","geodsg":"Montemor-o-Novo","dim_3":"R13","valor":"3200"},
                {"geocod":"1C40706","geodsg":"Montemor-o-Novo","dim_3":"R14","sinal_conv":"o"}
            ]}}]"#,
        )
        .unwrap();
        fs::write(
            &desp_path,
            r#"[{"IndicadorCod":"0013909","Dados":{"2025":[
                {"geocod":"1C40706","geodsg":"Montemor-o-Novo","dim_3":"D","valor":"23500"},
                {"geocod":"1C40706","geodsg":"Montemor-o-Novo","dim_3":"D11","valor":"9400"}
            ]}}]"#,
        )
        .unwrap();
        fs::write(
            &prop_path,
            r#"[{"IndicadorCod":"0013902","Dados":{"2025":[
                {"geocod":"1C40706","geodsg":"Montemor-o-Novo","valor":"38.4"}
            ]}}]"#,
        )
        .unwrap();

        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let stats = ingest_ine_financas_municipais(
            &mut conn,
            &[
                ("0013908", rec_path.as_path()),
                ("0013909", desp_path.as_path()),
                ("0013902", prop_path.as_path()),
            ],
        )
        .unwrap();
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(stats.rows_kept, 1);
        let (nif, rec, imi, derrama, desp, prop): (
            String,
            f64,
            f64,
            Option<f64>,
            f64,
            f64,
        ) = conn
            .query_row(
                "SELECT nif, receitas_total_eur, imi_eur, derrama_eur, despesas_total_eur, receitas_proprias_pct FROM ine_financas_municipais WHERE dico = '0706' AND ano = 2025",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .unwrap();
        assert_eq!(nif, "506609553");
        assert!((rec - 25_000_000.0).abs() < 1e-6);
        assert!((imi - 3_200_000.0).abs() < 1e-6);
        assert_eq!(derrama, None);
        assert!((desp - 23_500_000.0).abs() < 1e-6);
        assert!((prop - 38.4).abs() < 1e-6);
    }
}
