//! Diagnóstico local sem rede nem alterações à base de consulta.
use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::Serialize;

use super::{Database, DatabaseStatus, IndicatorCoverage};
use crate::error::{NifrsError, Result};
use crate::schema::SCHEMA_VERSION;

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct StatusReport {
    #[serde(flatten)]
    pub database: DatabaseStatus,
    pub schema_version: Option<u32>,
    pub variant: &'static str,
    pub snapshot_age_days: Option<i64>,
    pub source_age_days: BTreeMap<String, Option<i64>>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub indicator_coverage: Vec<IndicatorCoverage>,
}

/// Resultado de `doctor` e da ferramenta MCP `database_diagnostics`.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Diagnosis {
    pub ok: bool,
    pub version: &'static str,
    pub deep: bool,
    pub db_path: String,
    pub schema_version: Option<u32>,
    pub variant: &'static str,
    pub total_entities: u64,
    pub built_at: Option<String>,
    pub snapshot_age_days: Option<i64>,
    pub sources: usize,
    pub indicator_coverage: Vec<IndicatorCoverage>,
    pub warnings: Vec<String>,
}

fn date(value: &str) -> Option<NaiveDate> {
    DateTime::parse_from_rfc2822(value)
        .ok()
        .map(|d| d.date_naive())
        .or_else(|| value.get(..10)?.parse().ok())
}

fn annual(key: &str) -> Option<(&str, i32)> {
    let (family, suffix) = key.rsplit_once('_')?;
    if suffix.len() != 4 || !suffix.bytes().all(|n| n.is_ascii_digit()) {
        return None;
    }
    Some((family, suffix.parse().ok()?))
}

fn freshness<'a>(
    items: impl Iterator<Item = (&'a str, Option<&'a str>)>,
    today: NaiveDate,
) -> (BTreeMap<String, Option<i64>>, Vec<String>) {
    let mut ages = BTreeMap::new();
    let mut warnings = Vec::new();
    let mut latest = BTreeMap::new();
    for (name, stamp) in items {
        let age = stamp.and_then(date).map(|d| (today - d).num_days());
        ages.insert(name.to_owned(), age);
        if let Some((family, year)) = annual(name) {
            let last = latest.entry(family).or_insert(year);
            *last = (*last).max(year);
            if !family.starts_with("base_") || year != today.year() {
                continue;
            }
        }
        let limit = if matches!(name, "acss" | "cordis" | "ted")
            || ["base_", "prr_", "pt2030_", "gleif_lei"]
                .iter()
                .any(|k| name.starts_with(k))
        {
            90
        } else if ["ine_", "bpstat_", "dgal_", "startup", "gleif_elf"]
            .iter()
            .any(|k| name.starts_with(k))
        {
            450
        } else {
            continue;
        };
        match age {
            None => warnings.push(format!("{name} sem data de atualização válida")),
            Some(n) if n < 0 => warnings.push(format!("{name} tem uma data futura")),
            Some(n) if n > limit => warnings.push(format!("{name} sem atualização há {n} dias")),
            _ => {}
        }
    }
    for (family, year) in latest {
        let grace = if family.starts_with("base_") { 90 } else { 365 };
        if let Some(end) = NaiveDate::from_ymd_opt(year, 12, 31)
            && (today - end).num_days() > grace
        {
            warnings.push(format!("{family} sem edição posterior a {year}"));
        }
    }
    (ages, warnings)
}

impl Database {
    pub fn status_report(&self) -> Result<StatusReport> {
        let database = self.sources_status()?;
        let today = Utc::now().date_naive();
        let snapshot_age_days = database
            .built_at
            .as_deref()
            .and_then(date)
            .map(|d| (today - d).num_days());
        let (source_age_days, mut warnings) = freshness(
            database
                .sources
                .iter()
                .map(|s| (s.fonte.as_str(), s.last_modified.as_deref())),
            today,
        );
        let starts = ["base_contratos", "at_beneficios_fiscais", "eu_fts"].map(|prefix| {
            database
                .sources
                .iter()
                .filter_map(|s| annual(&s.fonte))
                .filter_map(|(family, year)| (family == prefix).then_some(year))
                .min()
        });
        let variant = match starts {
            [Some(2024), Some(2019), Some(2019)] => "data-latest",
            [Some(2012), Some(2015), Some(2007)] => "data-full",
            _ => "custom",
        };
        let limit = if variant == "data-full" { 45 } else { 14 };
        let update = if variant == "data-full" {
            "nifrs update --full"
        } else {
            "nifrs update"
        };
        if let Some(age) = snapshot_age_days {
            if age < 0 {
                warnings.push("A data da base é posterior à data do sistema".into());
            } else if age > limit && variant != "custom" {
                warnings.push(format!(
                    "Base gerada há {age} dias. Verifica as novidades com `{update}`."
                ));
            }
        } else {
            warnings.push("Data de construção desconhecida".into());
        }
        let schema_version = self.schema_version()?;
        if schema_version.is_some_and(|v| v < SCHEMA_VERSION) {
            warnings.push(format!(
                "Esquema anterior ao v{SCHEMA_VERSION}. Há otimizações disponíveis."
            ));
        }
        Ok(StatusReport {
            indicator_coverage: self.indicator_coverage()?,
            database,
            schema_version,
            variant,
            snapshot_age_days,
            source_age_days,
            warnings,
        })
    }

    /// Confirma o esquema e o índice sem escrever. A verificação física é opcional.
    pub fn diagnose(&self, deep: bool) -> Result<Diagnosis> {
        let report = self.status_report()?;
        match report.schema_version {
            None | Some(0) => {
                return Err(NifrsError::Other(
                    "Versão do esquema ausente ou inválida".into(),
                ));
            }
            Some(v) if v > SCHEMA_VERSION => {
                return Err(NifrsError::Other(format!(
                    "Esquema v{v} mais recente do que o suportado. Atualiza o nifrs."
                )));
            }
            _ => {}
        }
        if report.database.total_entities == 0 || report.database.sources.is_empty() {
            return Err(NifrsError::Other(
                "Base sem entidades ou sem fontes registadas".into(),
            ));
        }
        let count: u64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM entidades_fts", [], |r| r.get(0))?;
        if count != report.database.total_entities {
            return Err(NifrsError::Other(
                "Contagem do índice FTS5 diferente da tabela de entidades".into(),
            ));
        }
        if report.schema_version.is_some_and(|v| v >= 11) && !self.is_base_resumo_ready()? {
            return Err(NifrsError::Other(
                "Rankings do Portal BASE incompletos".into(),
            ));
        }
        let keys = ["acss", "cordis", "ted"];
        let expected = report
            .database
            .sources
            .iter()
            .filter(|s| keys.contains(&s.fonte.as_str()))
            .count();
        if self.caps.has_public_indicators || expected != 0 {
            if expected != keys.len() || report.indicator_coverage.len() != expected {
                return Err(NifrsError::Other(
                    "Fontes de indicadores públicos incompletas".into(),
                ));
            }
            if self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM public_indicators i
                 LEFT JOIN entidades e USING(nif) LEFT JOIN indicator_coverage c USING(source)
                 WHERE e.nif IS NULL OR c.source IS NULL OR json_type(i.payload) != 'array'
                     OR json_array_length(i.payload) = 0)",
                [],
                |r| r.get::<_, bool>(0),
            )? {
                return Err(NifrsError::Other(
                    "Indicadores públicos inválidos ou sem correspondência".into(),
                ));
            }
            for coverage in &report.indicator_coverage {
                let (matched, observations): (u64, u64) = self.conn.query_row(
                    "SELECT count(*),coalesce(sum(json_array_length(payload)),0)
                     FROM public_indicators WHERE source=?1",
                    [&coverage.source],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                if !keys.contains(&coverage.source.as_str())
                    || matched == 0
                    || matched != coverage.matched_entities
                    || observations != coverage.observations
                    || matched > coverage.eligible_entities
                {
                    return Err(NifrsError::Other(format!(
                        "Cobertura incoerente em {}",
                        coverage.source
                    )));
                }
            }
        }
        if deep {
            let check: String = self
                .conn
                .query_row("PRAGMA quick_check", [], |r| r.get(0))?;
            if check != "ok" {
                return Err(NifrsError::Other(format!("Falha no SQLite — {check}")));
            }
        }
        Ok(Diagnosis {
            ok: true,
            version: crate::VERSION,
            deep,
            schema_version: report.schema_version,
            variant: report.variant,
            total_entities: report.database.total_entities,
            built_at: report.database.built_at,
            snapshot_age_days: report.snapshot_age_days,
            sources: report.database.sources.len(),
            db_path: report.database.db_path,
            indicator_coverage: report.indicator_coverage,
            warnings: report.warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_archive_from_stale_feeds() {
        let input = [
            ("base_contratos_2012", Some("2012-01-01")),
            ("base_contratos_2026", Some("2026-10-01")),
            ("gleif_lei", Some("Sun, 27 Dec 2026 01:20:25 GMT")),
            ("ine_setor_0013857", Some("2026-01-01")),
            ("prr_entidades", None),
        ];
        let (ages, w) = freshness(
            input.into_iter(),
            NaiveDate::from_ymd_opt(2027, 1, 2).unwrap(),
        );
        assert_eq!(ages["gleif_lei"], Some(6));
        assert_eq!(w.len(), 1);
        assert!(w[0].starts_with("prr_entidades"));
        let (_, w) = freshness(
            input.into_iter(),
            NaiveDate::from_ymd_opt(2027, 5, 1).unwrap(),
        );
        assert!(w.iter().any(|m| m.contains("posterior a 2026")));
        assert!(!w.iter().any(|m| m.contains("2012")));
    }

    #[test]
    fn doctor_reports_empty_data_incomplete_index_and_future_schema() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::schema::init_schema(&conn).unwrap();
        let db = Database::from_connection(conn, ":memory:".into()).unwrap();
        assert!(db.diagnose(false).is_err());
        db.conn.execute_batch("
            INSERT INTO entidades (nif,kind,nome_principal) VALUES ('506811913','pessoa_coletiva','Teste');
            INSERT INTO fontes_sync VALUES ('startup','','','','','','2026-01-01',NULL,1,1,0,0,'');
            INSERT INTO meta VALUES ('base_resumo_ready','1');
        ").unwrap();
        assert!(db.diagnose(false).unwrap_err().to_string().contains("FTS5"));
        db.conn
            .execute_batch(
                "INSERT INTO entidades_fts(nif,nome_principal) VALUES ('506811913','Teste');",
            )
            .unwrap();
        assert!(db.diagnose(true).is_ok());
        db.conn
            .execute_batch("UPDATE meta SET value='999' WHERE key='schema_version'")
            .unwrap();
        assert!(db.diagnose(false).unwrap_err().to_string().contains("999"));
    }
}
