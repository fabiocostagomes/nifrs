//! Desagregação do retrato de um setor ou concelho, com uma linha por NIF.
use rusqlite::{Row, params_from_iter};

use super::{CohortMeasure, CohortMember, Database, EntityCohort, ascii_prefix_upper_bound};
use crate::error::{NifrsError, Result};
use crate::nif::{fold_pt_text, redact_personal_nifs_in_text, sanitize_cp1252_control_chars};

fn measure(row: &Row<'_>, col: usize) -> rusqlite::Result<Option<CohortMeasure>> {
    let count = row.get::<_, Option<i64>>(col)?.unwrap_or(0);
    if count <= 0 {
        return Ok(None);
    }
    Ok(Some(CohortMeasure {
        registos: count as u64,
        valor_eur: row.get(col + 1)?,
        parcial: row.get(col + 2)?,
    }))
}

impl Database {
    /// O concelho é exato (sem distinguir acentos ou caixa) e a CAE é
    /// um prefixo literal. A interface passa os valores canónicos do retrato.
    pub fn cohort_members(&self, cae: Option<&str>, region: Option<&str>) -> Result<EntityCohort> {
        let mut filters = Vec::new();
        let mut args = Vec::new();
        if let Some(raw) = cae {
            let code = raw.trim();
            if !(2..=5).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_digit()) {
                return Err(NifrsError::Other(
                    "Indica um prefixo CAE de dois a cinco algarismos.".into(),
                ));
            }
            filters.push("(e.cae >= ? AND e.cae < ?)");
            args.push(code.to_owned());
            args.push(ascii_prefix_upper_bound(code).unwrap_or_else(|| format!("{code}ÿ")));
        }
        let location = if self.caps.use_concelho {
            "e.concelho_fold"
        } else if self.caps.use_sede_fold {
            "e.sede_fold"
        } else {
            "nullif(nifrs_fold(trim(coalesce(e.sede,''))), '')"
        };
        let region_clause = format!("{location} = ?");
        if let Some(raw) = region {
            let folded = fold_pt_text(raw.trim());
            if folded.is_empty() || folded.len() > 400 {
                return Err(NifrsError::Other(
                    "Indica o nome completo do concelho.".into(),
                ));
            }
            filters.push(&region_clause);
            args.push(folded);
        }
        if filters.is_empty() {
            return Err(NifrsError::Other(
                "Indica uma CAE, um concelho ou ambos.".into(),
            ));
        }
        let tx = self.conn.unchecked_transaction()?;
        let sql = self.cohort_sql(&filters.join(" AND "), true);
        let mut entidades = tx
            .prepare(&sql)?
            .query_map(params_from_iter(args), |row| {
                let name: String = row.get(5)?;
                Ok(CohortMember {
                    nif: row.get(0)?,
                    pme: row.get(1)?,
                    sede: row
                        .get::<_, Option<String>>(2)?
                        .map(|s| redact_personal_nifs_in_text(s.trim())),
                    cae: row.get(3)?,
                    is_startup: row.get(4)?,
                    nome_principal: redact_personal_nifs_in_text(&sanitize_cp1252_control_chars(
                        &name,
                    )),
                    base_fornecedor: measure(row, 6)?,
                    base_comprador: measure(row, 9)?,
                    prr_final: measure(row, 12)?,
                    pt2030: measure(row, 15)?,
                    pt2020: measure(row, 18)?,
                    eu_fts: measure(row, 21)?,
                    beneficios_fiscais: measure(row, 24)?,
                    igf_recebido: measure(row, 27)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        entidades.sort_unstable_by(|a, b| a.nif.cmp(&b.nif));
        let built_at = self.built_at()?;
        let result = tx.query_row(
            &format!(
                "SELECT count(*), count({location}), count(CASE WHEN length(e.cae)>=2 THEN 1 END),
                    count(CASE WHEN length(e.cae)>=2 THEN {location} END)
             FROM entidades e"
            ),
            [],
            |r| {
                Ok(EntityCohort {
                    built_at,
                    concelhos_normalizados: self.caps.use_concelho,
                    total_na_base: r.get(0)?,
                    com_sede: r.get(1)?,
                    com_cae: r.get(2)?,
                    com_sede_e_cae: r.get(3)?,
                    entidades,
                })
            },
        )?;
        tx.commit()?;
        Ok(result)
    }
}
