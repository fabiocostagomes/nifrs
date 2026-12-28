//! Extrato de distribuição preparado por scripts/refresh_indicators.py.
//! Nunca abrir nem copiar a base de indicadores privados do utilizador.
use super::{BuildOptions, PlannedFile, SourceJob, common::IngestStats};
use crate::{
    catalog::ResolvedResource,
    error::{NifrsError, Result},
    nif::{NifParseOutcome, parse_collective_nif},
};
use chrono::NaiveDate;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const FILE: &str = "public-indicators-v1.json";
const SOURCES: [&str; 3] = ["acss", "cordis", "ted"];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Edition {
    sha256: String,
    date: String,
    period: String,
    rows: u64,
    values: BTreeMap<String, Vec<Record>>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum Record {
    Exam {
        ano: String,
        area: String,
        atos: u64,
        requisicoes: u64,
    },
    Project {
        projeto: String,
        papel: String,
    },
    Contract {
        anuncio: String,
        data: String,
        pais_comprador: String,
        contrato: String,
    },
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

impl Record {
    fn valid(&self, source: &str) -> bool {
        match self {
            Self::Exam { ano, area, .. } => {
                source == "acss"
                    && ano.len() == 4
                    && digits(ano)
                    && (2..=90).contains(&area.chars().count())
                    && area
                        .chars()
                        .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-'))
            }
            Self::Project { projeto, papel } => {
                source == "cordis"
                    && digits(projeto)
                    && (6..=12).contains(&projeto.len())
                    && matches!(
                        papel.as_str(),
                        "coordinator" | "participant" | "associatedPartner" | "thirdParty"
                    )
            }
            Self::Contract {
                anuncio,
                data,
                pais_comprador,
                contrato,
            } => {
                source == "ted"
                    && anuncio.split_once('-').is_some_and(|(n, y)| {
                        (6..=8).contains(&n.len())
                            && digits(n)
                            && y.len() == 4
                            && digits(y)
                            && data.starts_with(y)
                    })
                    && data.parse::<NaiveDate>().is_ok()
                    && pais_comprador != "PRT"
                    && pais_comprador.len() == 3
                    && pais_comprador.bytes().all(|b| b.is_ascii_uppercase())
                    && contrato.strip_prefix("CON-").is_some_and(digits)
            }
        }
    }
}

fn invalid(key: &str) -> NifrsError {
    NifrsError::Other(format!("Extrato público inválido ou incompleto ({key})"))
}

pub(super) fn plan(opts: &BuildOptions, planned: &mut Vec<PlannedFile>) -> Result<()> {
    let path = opts.cache_dir.join(FILE);
    if !path.try_exists()? {
        return Ok(());
    }
    let editions: BTreeMap<String, Edition> = serde_json::from_slice(&std::fs::read(&path)?)?;
    if !editions.keys().map(String::as_str).eq(SOURCES) {
        return Err(invalid(FILE));
    }
    for (key, edition) in editions {
        let (org, title, url, license) = match key.as_str() {
            "acss" => (
                "ACSS, I.P.",
                "Exames Convencionados por Área MCDT",
                "https://transparencia.sns.gov.pt/api/explore/v2.1/catalog/datasets/exames-convencionados-e-area-mcdt/exports/csv?select=data,nif,area_mcdt,atos_aceites,requisicoes_aceites",
                "CC BY 4.0",
            ),
            "cordis" => (
                "União Europeia · CORDIS",
                "Participações de organizações portuguesas",
                "https://cordis.europa.eu/data/cordis-HORIZONprojects-csv.zip",
                "COM_REUSE",
            ),
            "ted" => (
                "União Europeia · TED",
                "Referências de contratos com compradores estrangeiros",
                "https://publications.europa.eu/webapi/rdf/sparql",
                "TED · avisos do JOUE",
            ),
            _ => return Err(invalid(&key)),
        };
        if edition.date.parse::<NaiveDate>().is_err()
            || edition.sha256.len() != 64
            || !edition.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || edition.rows == 0
            || edition.values.is_empty()
            || edition.period.is_empty()
            || edition.period.len() > 64
            || edition.period.chars().any(char::is_control)
        {
            return Err(invalid(&key));
        }
        let meta = ResolvedResource {
            fonte_key: key.clone(),
            entidade_oficial: org.into(),
            dataset_slug: key,
            resource_title: format!("{title} · {}", edition.period),
            resource_url: url.into(),
            license: license.into(),
            last_modified: Some(edition.date.clone()),
            etag: None,
            filesize: None,
            local_filename: FILE.into(),
        };
        planned.push(PlannedFile {
            meta,
            sha256: edition.sha256.clone(),
            path: path.clone(),
            job: SourceJob::PublicIndicators(Box::new(edition)),
        });
    }
    Ok(())
}

impl Edition {
    pub(super) fn fingerprint(&self) -> Result<String> {
        Ok(hex::encode(Sha256::digest(serde_json::to_vec(self)?)))
    }

    pub(super) fn ingest(
        &self,
        conn: &mut Connection,
        meta: &ResolvedResource,
    ) -> Result<IngestStats> {
        let source = &meta.fonte_key;
        let tx = conn.transaction()?;
        tx.execute_batch("
            CREATE TABLE IF NOT EXISTS public_indicators (
                nif TEXT NOT NULL, source TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(nif,source)
            ) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS indicator_coverage (
                source TEXT PRIMARY KEY, period TEXT NOT NULL, eligible INTEGER NOT NULL,
                matched INTEGER NOT NULL CHECK(matched BETWEEN 1 AND eligible)
            ) WITHOUT ROWID;")?;
        let mut matched = 0u64;
        let mut stats = IngestStats {
            rows_total: self.rows,
            ..Default::default()
        };
        {
            let mut insert = tx.prepare(
                "INSERT INTO public_indicators SELECT nif,?2,?3 FROM entidades WHERE nif=?1",
            )?;
            for (nif, records) in &self.values {
                if !matches!(parse_collective_nif(nif), NifParseOutcome::Accepted{nif:ref valid,..} if valid==nif)
                    || records.is_empty()
                    || !records.iter().all(|record| record.valid(source))
                {
                    return Err(invalid(source));
                }
                if insert.execute(params![nif, source, serde_json::to_string(records)?])? == 1 {
                    matched += 1;
                    stats.rows_kept += records.len() as u64;
                }
            }
        }
        if matched == 0 || stats.rows_kept > self.rows {
            return Err(invalid(source));
        }
        tx.execute(
            "INSERT INTO indicator_coverage VALUES(?1,?2,?3,?4)",
            params![source, self.period, self.values.len() as u64, matched],
        )?;
        tx.commit()?;
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bundle::create_bundle,
        ingest::{build_database, build_if_changed},
        query::Database,
    };
    use serde_json::json;

    #[test]
    fn edition_is_atomic_private_overrides_are_local_and_old_snapshots_still_work() {
        let root = std::env::temp_dir().join(format!("nifrs-public-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let db_path = root.join("sample.sqlite");
        let opts = BuildOptions {
            cache_dir: root.clone(),
            output_db: db_path.clone(),
            from_source: false,
            ..Default::default()
        };
        std::fs::write(
            root.join("startup.json"),
            br#"[{"titularNipc":"506811913","titularFirma":"A"}]"#,
        )
        .unwrap();
        let edition = |record: serde_json::Value| json!({"date":"2026-01-01","period":"2025","rows":2,"sha256":"a".repeat(64),"values":{"506811913":[record]}});
        let mut data = json!({
            "acss":edition(json!({"ano":"2025","area":"Teste","atos":5,"requisicoes":3})),
            "cordis":edition(json!({"projeto":"101004829","papel":"participant"})),
            "ted":edition(json!({"anuncio":"00129163-2025","data":"2025-02-26","pais_comprador":"ITA","contrato":"CON-0001"}))
        });
        let file = root.join(FILE);
        let write =
            |v: &serde_json::Value| std::fs::write(&file, serde_json::to_vec(v).unwrap()).unwrap();
        build_database(&opts).unwrap();
        assert!(
            Database::open_readonly(&db_path)
                .unwrap()
                .indicator_coverage()
                .unwrap()
                .is_empty()
        );
        data["acss"]["values"]["500391670"] = data["acss"]["values"]["506811913"].clone();
        write(&data);
        build_database(&opts).unwrap();
        let (_, _, manifest) = create_bundle(&db_path, &root.join("bundle")).unwrap();
        let c = &manifest.indicator_coverage[0];
        assert_eq!(
            (c.matched_entities, c.eligible_entities, c.match_pct),
            (1, 2, 50.0)
        );
        assert!(build_if_changed(&opts, &manifest).unwrap().is_none());
        let hash = crate::http::sha256_file(&db_path).unwrap();
        let mut bad = data.clone();
        bad["cordis"]["values"]["506811913"][0]["contacto"] = json!("privado");
        write(&bad);
        assert!(build_database(&opts).is_err());
        bad = data.clone();
        bad["acss"]["values"]["123456789"] = data["acss"]["values"]["506811913"].clone();
        write(&bad);
        assert!(build_database(&opts).is_err());
        assert_eq!(crate::http::sha256_file(&db_path).unwrap(), hash);
        data["acss"]["values"]["506811913"][0]["atos"] = json!(7);
        write(&data);
        assert!(build_if_changed(&opts, &manifest).unwrap().is_some());
        let db = Database::open_readonly(&db_path).unwrap();
        assert_eq!(db.diagnose(true).unwrap().indicator_coverage.len(), 3);
        let report = db.indicators("506811913").unwrap();
        assert_eq!(report.fontes.len(), 3);
        assert_eq!(report.fontes[0].valores[0]["atos"], 7);
        assert!(
            report
                .fontes
                .iter()
                .all(|e| e.origem == "publica" && e.licenca_url.is_some())
        );
        let local = Connection::open(root.join("sample.sqlite.indicators.sqlite")).unwrap();
        local.execute_batch("CREATE TABLE editions(source,edition,url); CREATE TABLE indicators(source,nif,payload);
            INSERT INTO editions VALUES('acss','privada','local');
            INSERT INTO indicators VALUES('acss','506811913','[1]');").unwrap();
        let report = db.indicators("506811913").unwrap();
        assert_eq!(report.fontes.len(), 3);
        assert_eq!(report.fontes[0].origem, "local");
        assert_eq!(report.fontes[0].valores, json!([1]));
        assert!(
            db.contract_indicators("506811913")
                .unwrap()
                .fontes
                .is_empty()
        );
        drop(local);
        drop(db);
        Connection::open(&db_path)
            .unwrap()
            .execute("DELETE FROM public_indicators WHERE source='ted'", [])
            .unwrap();
        assert!(
            Database::open_readonly(&db_path)
                .unwrap()
                .diagnose(false)
                .is_err()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
